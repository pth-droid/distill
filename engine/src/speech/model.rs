//! The local speech model (AC-15): one file of about 2 GB each, downloaded once, by a job or by Settings, never by both at
//! the same time.

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use sha2::Digest;
use tokio::io::AsyncWriteExt;

use super::install::{failed, refused, SpeechError};
use super::Speech;
use crate::audio::{AudioError, LocalModel, LOCAL_MODELS};

type Say<'a> = &'a (dyn Fn(String) + Send + Sync);
type Cancelled<'a> = &'a (dyn Fn() -> bool + Send + Sync);

/// What the job and Settings share about the one download that may run.
#[derive(Default)]
pub(super) struct Shared {
    /// Held by the download that runs.
    download: Arc<tokio::sync::Mutex<()>>,
    running: AtomicBool,
    written: AtomicU64,
    /// Why the last download failed.
    error: std::sync::Mutex<Option<String>>,
}

impl Shared {
    fn error(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.error.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Marks the download as running until it is dropped, however it ends.
struct Running(Arc<Shared>);

impl Running {
    fn start(shared: &Arc<Shared>) -> Self {
        shared.written.store(0, Ordering::SeqCst);
        *shared.error() = None;
        shared.running.store(true, Ordering::SeqCst);
        Self(shared.clone())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.running.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone)]
pub struct Model {
    pub(super) path: PathBuf,
    /// None: this build never downloads (D6).
    pub(super) url: Option<String>,
    pub(super) size: u64,
    pub(super) sha256: String,
    /// The catalog entry: its name and the size the person reads.
    pub(super) spec: &'static LocalModel,
    /// The file is in the app's own folder, so Settings may remove it.
    pub(super) own: bool,
    pub(super) shared: Arc<Shared>,
}

impl Model {
    /// One of the speech models of this computer. Each has its own download.
    pub fn of(spec: &'static LocalModel) -> Self {
        static SHARED: OnceLock<[Arc<Shared>; LOCAL_MODELS.len()]> = OnceLock::new();
        let at = LOCAL_MODELS.iter().position(|model| model.id == spec.id).unwrap_or(0);
        Self {
            path: crate::audio::model_path(spec),
            url: (!cfg!(any(test, feature = "test-fixtures"))).then(|| spec.url.to_string()),
            size: spec.size,
            sha256: spec.sha256.to_string(),
            spec,
            own: std::env::var_os("DISTILL_MODEL_DIR").is_none(),
            shared: SHARED.get_or_init(Default::default)[at].clone(),
        }
    }

    fn ready(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|file| file.len() == self.size)
    }

    fn partial(&self) -> PathBuf {
        PathBuf::from(format!("{}.partial", self.path.display()))
    }

    fn percent(&self) -> u64 {
        (self.shared.written.load(Ordering::SeqCst) * 100 / self.size.max(1)).min(99)
    }

    /// The model file, downloaded first when it is not here.
    pub async fn ensure(&self, say: Say<'_>, cancelled: Cancelled<'_>) -> Result<PathBuf, AudioError> {
        if self.ready() {
            return Ok(self.path.clone());
        }
        let _one = match self.shared.download.clone().try_lock_owned() {
            Ok(one) => one,
            Err(_) => self.wait(say, cancelled).await?,
        };
        if self.ready() {
            return Ok(self.path.clone());
        }
        self.download(Running::start(&self.shared), say, cancelled).await
    }

    /// Another download runs: this one waits for it and passes its progress on.
    async fn wait(&self, say: Say<'_>, cancelled: Cancelled<'_>) -> Result<tokio::sync::OwnedMutexGuard<()>, AudioError> {
        let lock = self.shared.download.clone().lock_owned();
        tokio::pin!(lock);
        let mut said = None;
        loop {
            tokio::select! {
                one = &mut lock => return Ok(one),
                _ = tokio::time::sleep(Duration::from_millis(500)) => {
                    if cancelled() {
                        return Err(AudioError::cancelled());
                    }
                    let percent = self.percent();
                    if said != Some(percent) {
                        said = Some(percent);
                        say(format!("Downloading the local speech model: {percent}%"));
                    }
                }
            }
        }
    }

    async fn download(&self, _running: Running, say: Say<'_>, cancelled: Cancelled<'_>) -> Result<PathBuf, AudioError> {
        let result = self.fetch(say, cancelled).await;
        if let Err(error) = &result {
            let _ = std::fs::remove_file(self.partial());
            if error.code != "cancelled" {
                *self.shared.error() = Some(error.message.clone());
            }
        }
        result
    }

    async fn fetch(&self, say: Say<'_>, cancelled: Cancelled<'_>) -> Result<PathBuf, AudioError> {
        let missing = |message: &str| AudioError::new("missing_dependency", message);
        let temporary = |message: &str| AudioError::new("temporary", message);
        let url = self.url.as_ref().ok_or_else(|| missing("Test builds do not download the speech model."))?;
        let folder = self.path.parent().ok_or_else(|| missing("The local speech model folder is unavailable."))?;
        std::fs::create_dir_all(folder).map_err(|_| missing("The local speech model folder could not be created."))?;
        let partial = self.partial();
        let _ = std::fs::remove_file(&partial);
        // Only Qwen had an earlier file.
        let legacy = (self.spec.id == crate::audio::LOCAL_MODEL).then(crate::audio::legacy_model_path).flatten();
        say(crate::audio::download_message(self.spec, legacy.as_deref()));
        let network = |_| temporary("The local speech model could not be downloaded. Check the connection and retry.");
        let mut response = reqwest::Client::new()
            .get(url)
            .timeout(Duration::from_secs(3600))
            .send()
            .await
            .map_err(network)?;
        if !response.status().is_success() {
            return Err(temporary("The local speech model could not be downloaded. Retry later."));
        }
        let saved = |_| missing("The local speech model could not be saved.");
        let mut file = tokio::fs::File::create(&partial).await.map_err(saved)?;
        let (mut written, mut reported) = (0u64, 0u64);
        while let Some(chunk) =
            response.chunk().await.map_err(|_| temporary("The local speech model download was interrupted. Try again."))?
        {
            if cancelled() {
                return Err(AudioError::cancelled());
            }
            file.write_all(&chunk).await.map_err(saved)?;
            written += chunk.len() as u64;
            self.shared.written.store(written, Ordering::SeqCst);
            if written - reported >= self.size / 10 {
                reported = written;
                say(format!("Downloading the local speech model: {}%", self.percent()));
            }
        }
        file.flush().await.map_err(saved)?;
        drop(file);
        if written != self.size {
            return Err(temporary("The local speech model download is incomplete. Try again."));
        }
        let unchecked = || temporary("The local speech model could not be checked.");
        let copy = partial.clone();
        let hash = tokio::task::spawn_blocking(move || {
            let mut file = std::fs::File::open(&copy)?;
            let mut hasher = sha2::Sha256::new();
            let mut buffer = vec![0u8; 1_048_576];
            loop {
                let read = file.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
            }
            Ok::<String, std::io::Error>(format!("{:x}", hasher.finalize()))
        })
        .await
        .map_err(|_| unchecked())?
        .map_err(|_| unchecked())?;
        if hash != self.sha256 {
            return Err(temporary("The local speech model failed its integrity check. Try again."));
        }
        std::fs::rename(&partial, &self.path).map_err(|_| missing("The local speech model could not be installed."))?;
        say("Local speech model ready".into());
        Ok(self.path.clone())
    }

    /// What Settings shows.
    pub fn status(&self) -> Value {
        let (present, running) = (self.ready(), self.shared.running.load(Ordering::SeqCst));
        json!({
            "present": present,
            "size": self.size,
            "downloading": running,
            "percent": running.then(|| self.percent()),
            "own": self.own,
            "removable": self.own && !running && (self.path.is_file() || self.partial().is_file()),
            "error": if present || running { None } else { self.shared.error().clone() },
        })
    }

    /// Starts the download that Settings asks for, and returns at once. One that already runs is left to run.
    pub fn start_download(self) -> Result<(), SpeechError> {
        if self.ready() {
            return Ok(());
        }
        if self.url.is_none() {
            return Err(refused("Test builds do not download the speech model."));
        }
        let Ok(one) = self.shared.download.clone().try_lock_owned() else {
            return Ok(());
        };
        let running = Running::start(&self.shared);
        tokio::spawn(async move {
            let _one = one;
            if !self.ready() {
                let _ = self.download(running, &|_| {}, &|| false).await;
            }
        });
        Ok(())
    }

    /// Removes the app's model file and its partial download, and nothing else. Refused while a local transcription
    /// or a download runs.
    pub fn remove(&self, speech: &Speech) -> Result<Value, SpeechError> {
        if !self.own {
            return Err(refused("DISTILL_MODEL_DIR names the folder of the speech model, so Distill does not remove it."));
        }
        let _one = self
            .shared
            .download
            .try_lock()
            .map_err(|_| refused("The speech model is still downloading. Wait for it to finish."))?;
        let _files = speech.hold_files()?;
        for path in [self.path.clone(), self.partial()] {
            if let Err(error) = std::fs::remove_file(path) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    return Err(failed("The speech model could not be removed. Another program may be using it."));
                }
            }
        }
        *self.shared.error() = None;
        Ok(self.status())
    }
}
