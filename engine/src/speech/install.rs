//! Changes of the engine folders: asking GitHub, downloading, unpacking, checking, switching and removing.
//! Each change holds the files, and a folder gets its final name only when it is complete and checked (D3).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

use super::{archive, release, Kind, Slot, Source, Speech, State, Version, MANIFEST};

type Say<'a> = &'a (dyn Fn(String) + Send + Sync);

/// Why a request about the speech engine did not happen.
#[derive(Debug)]
pub struct SpeechError {
    /// The request was not allowed now; otherwise something failed while doing it.
    pub refused: bool,
    pub message: String,
}

pub(super) fn refused(message: &str) -> SpeechError {
    SpeechError { refused: true, message: message.into() }
}

pub(super) fn failed(message: &str) -> SpeechError {
    SpeechError { refused: false, message: message.into() }
}

const NOT_SAVED: &str = "The speech engine choice could not be saved. Check the free space on the disk.";

/// The files are held for one change.
pub(super) struct Change<'a> {
    _files: tokio::sync::RwLockWriteGuard<'a, ()>,
    changing: &'a AtomicBool,
}

impl Drop for Change<'_> {
    fn drop(&mut self) {
        self.changing.store(false, Ordering::SeqCst);
    }
}

/// A folder being made. Dropped, it goes away with whatever is left in it.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The Visual C++ runtime that `package.ps1` puts beside the program that came with Distill. Windows looks in the
/// program's own folder, and the author's package does not hold these files, so each engine folder gets a copy. A
/// development build has none beside it and uses the ones of Windows.
const RUNTIME: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/// Unpacks `package.tar.gz` in `staging` and makes one complete engine folder for each kind.
fn assemble(staging: &Path, version: Version, kinds: &[Kind], program: &Path, name: &OsStr) -> Result<(), String> {
    let disk = |_| "The speech engine could not be saved. Check the free space on the disk.".to_string();
    let package = staging.join("package");
    std::fs::create_dir(&package).map_err(disk)?;
    let file = std::fs::File::open(staging.join("package.tar.gz")).map_err(disk)?;
    let files = archive::unpack(std::io::BufReader::new(file), &package)?;
    let contract: Value = std::fs::read_to_string(package.join("contract.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    if contract["version"].as_str() != Some(&version.to_string()) {
        return Err("The package holds another version than its release says.".into());
    }
    for kind in kinds {
        let folder = staging.join(kind.folder());
        let mut manifest = serde_json::Map::new();
        // The graphics card module is never in the folder that the processor runs use (AC-11).
        let libraries = files.iter().filter(|file| *kind == Kind::Gpu || file.as_str() != archive::VULKAN);
        for (from, to) in libraries.map(|file| (package.join(file), folder.join(file))) {
            std::fs::create_dir_all(to.parent().expect("a file in the folder")).map_err(disk)?;
            let size = std::fs::copy(&from, &to).map_err(disk)?;
            manifest.insert(to.strip_prefix(&folder).expect("below the folder").to_string_lossy().to_string(), json!(size));
        }
        let size = std::fs::copy(program, folder.join(name)).map_err(disk)?;
        manifest.insert(name.to_string_lossy().to_string(), json!(size));
        for file in RUNTIME {
            let from = program.with_file_name(file);
            if from.is_file() {
                let size = std::fs::copy(from, folder.join(file)).map_err(disk)?;
                manifest.insert(file.to_string(), json!(size));
            }
        }
        std::fs::write(folder.join(MANIFEST), json!({ "files": manifest }).to_string()).map_err(disk)?;
    }
    let _ = std::fs::remove_dir_all(&package);
    let _ = std::fs::remove_file(staging.join("package.tar.gz"));
    Ok(())
}

/// How long a new engine folder waits for another program that has a file in it open.
const LET_GO: Duration = Duration::from_secs(5);

/// Renames an engine folder. Windows refuses it (access denied, sharing violation) while any program has a file in
/// the folder open, as a virus scanner can have for a moment after the check ran the new program. So a refusal is
/// final only when `LET_GO` has passed: a package that works is not thrown away and downloaded again for that.
async fn move_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    let end = std::time::Instant::now() + LET_GO;
    loop {
        match std::fs::rename(from, to) {
            Err(error) if matches!(error.raw_os_error(), Some(5 | 32)) && std::time::Instant::now() < end => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            done => return done,
        }
    }
}

/// Removes a leftover. It is renamed first, so a folder that is in use stays whole.
fn discard(path: &Path) {
    let Some(name) = path.file_name() else {
        return;
    };
    let away = path.with_file_name(format!("{}.old-{}", name.to_string_lossy(), crate::random_hex(4)));
    if std::fs::rename(path, &away).is_ok() && std::fs::remove_dir_all(&away).is_err() {
        let _ = std::fs::remove_file(&away);
    }
}

impl Speech {
    /// Holds the engine and model files for one change. Refused while a transcription or another change runs (AC-06).
    pub(super) fn hold_files(&self) -> Result<Change<'_>, SpeechError> {
        match self.locks.files.try_write() {
            Ok(files) => {
                self.locks.changing.store(true, Ordering::SeqCst);
                Ok(Change { _files: files, changing: &self.locks.changing })
            }
            Err(_) if self.locks.changing.load(Ordering::SeqCst) => {
                Err(refused("Another change of the speech engine is still running. Wait for it to end."))
            }
            Err(_) => Err(refused("Wait for the local transcription to finish, then try again.")),
        }
    }

    pub(super) fn change(&self) -> Result<Change<'_>, SpeechError> {
        if self.fixed {
            return Err(refused("DISTILL_TRANSCRIBE names the speech engine on this computer, so it cannot be changed here."));
        }
        self.hold_files()
    }

    fn source(&self) -> Result<&Source, SpeechError> {
        self.source.as_ref().ok_or_else(|| refused("Test builds do not download the speech engine."))
    }

    /// The release data of one version, or of the newest.
    async fn ask(&self, version: Option<Version>) -> Result<release::Release, SpeechError> {
        let source = self.source()?;
        let address = match version {
            Some(version) => format!("{}/tags/v{version}", source.api),
            None => format!("{}/latest", source.api),
        };
        let network = |_| failed("GitHub could not be asked for the release of the speech engine. Check the internet connection.");
        let response = crate::http_client()
            .get(address)
            .header("User-Agent", "distill")
            .header("Accept", "application/vnd.github+json")
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(network)?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            return Err(failed(&format!("GitHub did not give the release of the speech engine (HTTP {status}). Try again later.")));
        }
        let body: Value = response.json().await.map_err(network)?;
        let release = release::read(&body, &source.downloads).map_err(|message| failed(&message))?;
        if version.is_some_and(|wanted| wanted != release.version) {
            return Err(failed("GitHub gave the release data of another version."));
        }
        Ok(release)
    }

    /// Downloads the package and makes complete engine folders in a new folder beside the version folders (D3).
    /// Nothing that is in use is touched.
    async fn fetch(&self, release: &release::Release, kinds: &[Kind], say: Say<'_>) -> Result<Staging, SpeechError> {
        let program = self
            .built_in
            .clone()
            .ok_or_else(|| refused("The speech engine that came with Distill is missing. Reinstall the app."))?;
        let disk = |_| failed("The speech engine could not be saved. Check the free space on the disk.");
        let staging = Staging(self.root.join(format!("{}.new-{}", release.version, crate::random_hex(4))));
        std::fs::create_dir_all(&staging.0).map_err(disk)?;
        say(format!("Downloading speech engine {} (about {} MB)", release.version, (release.size / 1_000_000).max(1)));
        release::download(release, &staging.0.join("package.tar.gz"), say).await.map_err(|message| failed(&message))?;
        say("Unpacking the speech engine".into());
        let (folder, version, kinds, name) = (staging.0.clone(), release.version, kinds.to_vec(), self.program());
        tokio::task::spawn_blocking(move || assemble(&folder, version, &kinds, &program, &name))
            .await
            .map_err(|_| failed("The speech engine could not be unpacked."))?
            .map_err(|message| failed(&message))?;
        Ok(staging)
    }

    /// Gives a checked staging folder its final name. A folder with its final name is always complete.
    async fn keep(&self, staging: &Staging, version: Version, kind: Kind) -> Result<(), SpeechError> {
        let disk = |_| failed("The speech engine could not be saved. Another program may be using its folder.");
        let target = self.folder(version, kind);
        std::fs::create_dir_all(self.root.join(version.to_string())).map_err(disk)?;
        let old = target.with_extension(format!("old-{}", crate::random_hex(4)));
        let replaced = target.exists();
        if replaced {
            move_folder(&target, &old).await.map_err(disk)?;
        }
        if let Err(error) = move_folder(&staging.0.join(kind.folder()), &target).await {
            if replaced {
                let _ = std::fs::rename(&old, &target);
            }
            return Err(disk(error));
        }
        if replaced {
            let _ = std::fs::remove_dir_all(&old);
        }
        Ok(())
    }

    /// Only the versions in use and previous stay; anything else in the folder is left over (AC-04). Of the version
    /// that came with Distill only the graphics card folder is ever needed.
    fn prune(&self, state: &State) {
        let keep: Vec<String> = [Some(state.active), state.previous]
            .into_iter()
            .flatten()
            .map(|slot| self.version_of(slot).to_string())
            .collect();
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "state.json" {
                continue;
            }
            if !keep.contains(&name) {
                discard(&entry.path());
                continue;
            }
            let kinds: &[Kind] = if name == self.built_in_version.to_string() { &[Kind::Gpu] } else { &[Kind::Cpu, Kind::Gpu] };
            for inner in std::fs::read_dir(entry.path()).into_iter().flatten().flatten() {
                if !kinds.iter().any(|kind| inner.file_name() == kind.folder()) {
                    discard(&inner.path());
                }
            }
        }
    }

    fn note_problem(&self, problem: &str) {
        let _state = self.lock_state();
        let mut state = self.load();
        state.problem = Some(problem.to_string());
        let _ = self.save(&state);
    }

    /// Saves a new choice of version. The card option is read again: it may have been turned off meanwhile.
    fn switch_to(&self, active: Slot, previous: Slot, card_works: bool, problem: Option<String>) -> Result<State, SpeechError> {
        let _state = self.lock_state();
        let next = State { active, previous: Some(previous), graphics_card: card_works && self.load().graphics_card, problem };
        self.save(&next).map_err(|_| failed(NOT_SAVED))?;
        Ok(next)
    }

    /// What Settings shows (AC-01), with the newest release asked from GitHub. Only a click asks.
    pub async fn checked_status(&self) -> Value {
        let mut status = self.status();
        match self.ask(None).await {
            Ok(release) => {
                status["latest"] = json!(release.version.to_string());
                status["update_available"] = json!(release.version > self.version_of(self.effective().state.active));
            }
            Err(error) => status["latest_error"] = json!(error.message),
        }
        status
    }

    fn answer(&self, updated: bool) -> Value {
        let mut status = self.status();
        // The change that answers is over.
        status["changing"] = json!(false);
        status["updated"] = json!(updated);
        status
    }

    /// AC-02 to AC-04: downloads the newest package, checks it and makes it the version in use.
    pub async fn update(&self, say: Say<'_>) -> Result<Value, SpeechError> {
        let _change = self.change()?;
        let state = self.effective().state;
        say("Asking GitHub for the newest speech engine".into());
        let release = self.ask(None).await?;
        let in_use = self.version_of(state.active);
        if release.version <= in_use {
            return Ok(self.answer(false));
        }
        // With the graphics card on, the same download gives both folders.
        let kinds: &[Kind] = if state.graphics_card { &[Kind::Cpu, Kind::Gpu] } else { &[Kind::Cpu] };
        let staging = self.fetch(&release, kinds, say).await?;
        let program = |kind: Kind| staging.0.join(kind.folder()).join(self.program());
        say("Checking the new speech engine".into());
        if let Err(reason) = self.check(&program(Kind::Cpu), Kind::Cpu).await {
            let problem = format!(
                "Speech engine {} did not work on this computer: {reason} Distill keeps version {in_use}.",
                release.version
            );
            self.note_problem(&problem);
            return Err(failed(&problem));
        }
        // AC-13: the new version stays even when the card does not work with it.
        let mut problem = None;
        if state.graphics_card {
            say("Checking the graphics card with the new speech engine".into());
            if let Err(reason) = self.check(&program(Kind::Gpu), Kind::Gpu).await {
                problem = Some(format!("The graphics card was turned off for speech engine {}: {reason}", release.version));
            }
        }
        self.keep(&staging, release.version, Kind::Cpu).await?;
        if state.graphics_card && problem.is_none() {
            self.keep(&staging, release.version, Kind::Gpu).await?;
        }
        let next = self.switch_to(Slot::Downloaded(release.version), state.active, problem.is_none(), problem)?;
        drop(staging);
        self.prune(&next);
        Ok(self.answer(true))
    }

    /// AC-09, AC-10: "Use the graphics card". Turning it on needs the package of the version in use and a dedicated
    /// card that works with it. Turning it off only saves the choice, so it works at any time.
    pub async fn set_graphics_card(&self, on: bool, say: Say<'_>) -> Result<Value, SpeechError> {
        if !on {
            self.save_card(false, None).map_err(|_| failed(NOT_SAVED))?;
            return Ok(self.status());
        }
        let _change = self.change()?;
        let version = self.version_of(self.effective().state.active);
        let folder = self.folder(version, Kind::Gpu);
        let staging = if self.complete(&folder) {
            None
        } else {
            say("Asking GitHub for the graphics card files".into());
            let release = self.ask(Some(version)).await?;
            Some(self.fetch(&release, &[Kind::Gpu], say).await?)
        };
        let folder = staging.as_ref().map_or(folder, |staging| staging.0.join(Kind::Gpu.folder()));
        say("Checking the graphics card".into());
        if let Err(reason) = self.check(&folder.join(self.program()), Kind::Gpu).await {
            let problem = format!("The graphics card stays off: {reason}");
            let _ = self.save_card(false, Some(&problem));
            return Err(failed(&problem));
        }
        if let Some(staging) = &staging {
            self.keep(staging, version, Kind::Gpu).await?;
        }
        self.save_card(true, None).map_err(|_| failed(NOT_SAVED))?;
        let mut status = self.status();
        // The change that answers is over.
        status["changing"] = json!(false);
        Ok(status)
    }

    /// AC-04: back to the version before, at once and without a download.
    pub async fn use_previous(&self, say: Say<'_>) -> Result<Value, SpeechError> {
        let _change = self.change()?;
        let state = self.effective().state;
        let target = state.previous.ok_or_else(|| refused("There is no previous version of the speech engine to go back to."))?;
        // AC-13: the card is checked for this version too, with the files that are here.
        let mut problem = None;
        if state.graphics_card {
            let version = self.version_of(target);
            let folder = self.folder(version, Kind::Gpu);
            let checked = if self.complete(&folder) {
                say("Checking the graphics card".into());
                self.check(&folder.join(self.program()), Kind::Gpu).await
            } else {
                Err("its files for this version are not on this computer. Turn the option on again to download them.".into())
            };
            problem = checked.err().map(|reason| format!("The graphics card was turned off for speech engine {version}: {reason}"));
        }
        let next = self.switch_to(target, state.active, problem.is_none(), problem)?;
        self.prune(&next);
        Ok(self.answer(true))
    }
}
