//! FFmpeg and FFprobe: found when present, installed once when missing.
//!
//! Audio preparation needs both programs. The app does not ship them (each
//! build is over 100 MB). When neither the app folders nor PATH has them, the
//! pinned release below is downloaded, checked against its SHA-256 and unpacked
//! into the app's own config folder. Nothing else on the computer is touched.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};
use sha2::Digest;
use tokio::io::AsyncWriteExt;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Gyan's "essentials" Windows build, the same release `winget install Gyan.FFmpeg` uses.
pub const RELEASE: &str = "9.1";
const URL: &str = "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip";
const SHA256: &str = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";
const SIZE: u64 = 119_467_219;
const PROGRAMS: [&str; 2] = ["ffmpeg", "ffprobe"];
const ATTEMPTS: u32 = 3;
const PAUSE: Duration = if cfg!(test) { Duration::from_millis(10) } else { Duration::from_secs(3) };

static INSTALLING: AtomicBool = AtomicBool::new(false);
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug)]
pub struct InstallError {
    pub code: &'static str,
    pub message: String,
}

impl InstallError {
    fn new(code: &'static str, message: &str) -> Self {
        Self { code, message: message.into() }
    }

    pub fn cancelled(&self) -> bool {
        self.code == "cancelled"
    }
}

/// Where the app puts the programs it installs. It survives a reinstall of the app.
pub fn install_folder() -> PathBuf {
    crate::app_config_dir().join("tools").join("ffmpeg")
}

fn first_in(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    folders
        .iter()
        .map(|folder| folder.join(format!("{name}.exe")))
        .find(|candidate| candidate.is_file())
}

/// `DISTILL_FFMPEG` / `DISTILL_FFPROBE`, then `tools` beside the app, then PATH,
/// then the folder the app installed into.
pub fn find(name: &str) -> Option<PathBuf> {
    if let Ok(path) = std::env::var(format!("DISTILL_{}", name.to_uppercase())) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        if let Some(found) = first_in(&[folder.join("tools"), folder], name) {
            return Some(found);
        }
    }
    crate::locate(name).or_else(|| first_in(&[install_folder()], name))
}

/// Both programs are present.
pub fn ready() -> bool {
    PROGRAMS.iter().all(|name| find(name).is_some())
}

pub fn installing() -> bool {
    INSTALLING.load(Ordering::SeqCst)
}

pub fn status() -> Value {
    let folder = install_folder();
    json!({
        "ready": ready(),
        "installing": installing(),
        "installed_by_app": first_in(std::slice::from_ref(&folder), "ffmpeg").is_some(),
        "release": RELEASE,
        "download_mb": SIZE / 1_000_000,
    })
}

fn runs(path: &Path) -> bool {
    let mut command = std::process::Command::new(path);
    command.arg("-version");
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    matches!(command.output(), Ok(output) if output.status.success())
}

struct Installing;

impl Installing {
    fn start() -> Self {
        INSTALLING.store(true, Ordering::SeqCst);
        Self
    }
}

impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::SeqCst);
    }
}

/// Make sure both programs are there. Cheap when they are. Two callers at once
/// install once: the second waits and then finds them.
pub async fn ensure(
    say: impl Fn(String),
    cancelled: impl Fn() -> bool,
) -> Result<(), InstallError> {
    if ready() {
        return Ok(());
    }
    let _guard = LOCK.lock().await;
    if ready() {
        return Ok(());
    }
    // Browser-test builds must never download 115 MB because a fixture job asked for audio.
    if cfg!(feature = "test-fixtures") {
        return Err(InstallError::new("missing_dependency", "FFmpeg is not installed, and test builds do not download it."));
    }
    let _installing = Installing::start();
    let folder = install_folder();
    install(URL, SHA256, &folder, &say, &cancelled).await?;
    let installed: Vec<PathBuf> = PROGRAMS
        .iter()
        .filter_map(|name| first_in(std::slice::from_ref(&folder), name))
        .collect();
    let working = tokio::task::spawn_blocking({
        let installed = installed.clone();
        move || installed.len() == PROGRAMS.len() && installed.iter().all(|path| runs(path))
    })
    .await
    .unwrap_or(false);
    if !working {
        for path in &installed {
            let _ = std::fs::remove_file(path);
        }
        return Err(InstallError::new(
            "missing_dependency",
            "FFmpeg was downloaded but does not start on this computer. Install FFmpeg yourself, for example with winget install Gyan.FFmpeg, then try again.",
        ));
    }
    say("FFmpeg is ready".into());
    Ok(())
}

/// Download `url` into `folder`, check its SHA-256, and unpack `bin/ffmpeg.exe`
/// and `bin/ffprobe.exe` from it. Nothing is left in `folder` after a failure.
async fn install(
    url: &str,
    sha256: &str,
    folder: &Path,
    say: &impl Fn(String),
    cancelled: &impl Fn() -> bool,
) -> Result<(), InstallError> {
    let disk = |_| InstallError::new("missing_dependency", "FFmpeg could not be saved. Check the free space on the disk.");
    std::fs::create_dir_all(folder).map_err(disk)?;
    let archive = folder.join("ffmpeg.zip.partial");
    let _ = std::fs::remove_file(&archive);
    say(format!("FFmpeg was not found. Downloading it once (about {} MB)", SIZE / 1_000_000));
    // A connection can drop part way through a download this large: start again, a few times.
    let mut attempt = 1;
    let result = loop {
        let result = download_and_unpack(url, sha256, folder, &archive, say, cancelled).await;
        let _ = std::fs::remove_file(&archive);
        match &result {
            Err(error) if error.code == "temporary" && attempt < ATTEMPTS && !cancelled() => {
                attempt += 1;
                say(format!("The FFmpeg download failed. Trying again ({attempt} of {ATTEMPTS})"));
                tokio::time::sleep(PAUSE).await;
            }
            _ => break result,
        }
    };
    result
}

async fn download_and_unpack(
    url: &str,
    sha256: &str,
    folder: &Path,
    archive: &Path,
    say: &impl Fn(String),
    cancelled: &impl Fn() -> bool,
) -> Result<(), InstallError> {
    let network = || InstallError::new("temporary", "FFmpeg could not be downloaded. Check the internet connection and try again.");
    let disk = || InstallError::new("missing_dependency", "FFmpeg could not be saved. Check the free space on the disk.");
    let mut response = crate::http_client()
        .get(url)
        .header("User-Agent", "distill")
        .timeout(Duration::from_secs(1800))
        .send()
        .await
        .map_err(|_| network())?;
    if !response.status().is_success() {
        return Err(network());
    }
    let total = response.content_length().unwrap_or(SIZE).max(1);
    let mut file = tokio::fs::File::create(archive).await.map_err(|_| disk())?;
    let mut hasher = sha2::Sha256::new();
    let (mut written, mut reported) = (0u64, 0u64);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| InstallError::new("temporary", "The FFmpeg download was interrupted. Try again."))?
    {
        if cancelled() {
            return Err(InstallError::new("cancelled", "The FFmpeg download was cancelled."));
        }
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(|_| disk())?;
        written += chunk.len() as u64;
        if written - reported >= total / 10 {
            reported = written;
            say(format!("Downloading FFmpeg: {}%", (written * 100 / total).min(99)));
        }
    }
    file.flush().await.map_err(|_| disk())?;
    drop(file);
    if format!("{:x}", hasher.finalize()) != sha256.to_ascii_lowercase() {
        return Err(InstallError::new(
            "temporary",
            "The FFmpeg download failed its integrity check, so it was not installed. Try again later.",
        ));
    }
    say("Unpacking FFmpeg".into());
    let (archive, folder) = (archive.to_path_buf(), folder.to_path_buf());
    tokio::task::spawn_blocking(move || unpack(&archive, &folder))
        .await
        .map_err(|_| disk())?
}

/// Only `<anything>/bin/ffmpeg.exe` and `<anything>/bin/ffprobe.exe` are read out.
/// Each goes to a `.new` file first, so a broken archive never leaves half a pair.
fn unpack(archive: &Path, folder: &Path) -> Result<(), InstallError> {
    let broken = || InstallError::new("temporary", "The FFmpeg download is not a usable archive. Try again later.");
    let disk = || InstallError::new("missing_dependency", "FFmpeg could not be saved. Check the free space on the disk.");
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive).map_err(|_| disk())?).map_err(|_| broken())?;
    let mut pending: Vec<(PathBuf, PathBuf)> = Vec::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|_| broken())?;
        let Some(name) = entry.enclosed_name() else { continue };
        let Some(file_name) = name.file_name().and_then(|value| value.to_str()) else { continue };
        let program = file_name.to_ascii_lowercase();
        let in_bin = name.parent().and_then(Path::file_name).and_then(|value| value.to_str()) == Some("bin");
        let wanted = PROGRAMS.iter().any(|known| program == format!("{known}.exe"));
        if entry.is_dir() || !in_bin || !wanted || pending.iter().any(|(_, target)| target.ends_with(&program)) {
            continue;
        }
        let target = folder.join(&program);
        let temporary = folder.join(format!("{program}.new"));
        let mut out = std::fs::File::create(&temporary).map_err(|_| disk())?;
        std::io::copy(&mut entry, &mut out).map_err(|_| disk())?;
        pending.push((temporary, target));
    }
    if pending.len() != PROGRAMS.len() {
        for (temporary, _) in &pending {
            let _ = std::fs::remove_file(temporary);
        }
        return Err(InstallError::new("temporary", "The FFmpeg download does not hold ffmpeg and ffprobe. Try again later."));
    }
    for (temporary, target) in &pending {
        let _ = std::fs::remove_file(target);
        std::fs::rename(temporary, target).map_err(|_| disk())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_folder(label: &str) -> PathBuf {
        let mut bytes = [0u8; 6];
        getrandom::getrandom(&mut bytes).unwrap();
        let name: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let folder = std::env::temp_dir().join(format!("distill-ffmpeg-test-{label}-{name}"));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
        buffer.into_inner()
    }

    fn sha(data: &[u8]) -> String {
        format!("{:x}", sha2::Sha256::digest(data))
    }

    async fn serve(body: Vec<u8>) -> String {
        let app = axum::Router::new().route(
            "/ffmpeg.zip",
            axum::routing::get(move || {
                let body = body.clone();
                async move { body }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{address}/ffmpeg.zip")
    }

    fn real_layout() -> Vec<u8> {
        zip_of(&[
            ("ffmpeg-9.1-essentials_build/README.txt", b"readme"),
            ("ffmpeg-9.1-essentials_build/bin/ffmpeg.exe", b"FAKE-FFMPEG"),
            ("ffmpeg-9.1-essentials_build/bin/ffplay.exe", b"FAKE-FFPLAY"),
            ("ffmpeg-9.1-essentials_build/bin/ffprobe.exe", b"FAKE-FFPROBE"),
        ])
    }

    fn left_over(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn installs_ffmpeg_and_ffprobe_from_the_archive_and_nothing_else() {
        let folder = temp_folder("ok");
        let zip = real_layout();
        let url = serve(zip.clone()).await;
        let messages = std::sync::Mutex::new(Vec::new());
        install(&url, &sha(&zip), &folder, &|text| messages.lock().unwrap().push(text), &|| false)
            .await
            .unwrap();
        assert_eq!(left_over(&folder), ["ffmpeg.exe", "ffprobe.exe"]);
        assert_eq!(std::fs::read(folder.join("ffmpeg.exe")).unwrap(), b"FAKE-FFMPEG");
        assert_eq!(std::fs::read(folder.join("ffprobe.exe")).unwrap(), b"FAKE-FFPROBE");
        let messages = messages.lock().unwrap();
        assert!(messages.iter().any(|text| text.contains("Downloading it once")));
        assert!(messages.iter().any(|text| text == "Unpacking FFmpeg"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn replaces_an_older_copy() {
        let folder = temp_folder("replace");
        std::fs::write(folder.join("ffmpeg.exe"), b"OLD").unwrap();
        let zip = real_layout();
        let url = serve(zip.clone()).await;
        install(&url, &sha(&zip), &folder, &|_| {}, &|| false).await.unwrap();
        assert_eq!(std::fs::read(folder.join("ffmpeg.exe")).unwrap(), b"FAKE-FFMPEG");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn refuses_a_download_with_the_wrong_hash() {
        let folder = temp_folder("hash");
        let url = serve(real_layout()).await;
        let error = install(&url, &sha(b"something else"), &folder, &|_| {}, &|| false)
            .await
            .unwrap_err();
        assert!(error.message.contains("integrity check"), "{}", error.message);
        assert!(left_over(&folder).is_empty(), "{:?}", left_over(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn refuses_an_archive_without_ffprobe() {
        let folder = temp_folder("half");
        let zip = zip_of(&[("pack/bin/ffmpeg.exe", b"FAKE-FFMPEG")]);
        let url = serve(zip.clone()).await;
        let error = install(&url, &sha(&zip), &folder, &|_| {}, &|| false).await.unwrap_err();
        assert!(error.message.contains("ffmpeg and ffprobe"), "{}", error.message);
        assert!(left_over(&folder).is_empty(), "{:?}", left_over(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn ignores_programs_outside_a_bin_folder_and_paths_that_climb_out() {
        let folder = temp_folder("path");
        let zip = zip_of(&[
            ("pack/tools/ffmpeg.exe", b"WRONG-FOLDER"),
            ("../ffmpeg.exe", b"CLIMBS-OUT"),
            ("pack/bin/ffmpeg.exe", b"FAKE-FFMPEG"),
            ("pack/bin/ffprobe.exe", b"FAKE-FFPROBE"),
        ]);
        let url = serve(zip.clone()).await;
        install(&url, &sha(&zip), &folder, &|_| {}, &|| false).await.unwrap();
        assert_eq!(std::fs::read(folder.join("ffmpeg.exe")).unwrap(), b"FAKE-FFMPEG");
        assert_eq!(left_over(&folder), ["ffmpeg.exe", "ffprobe.exe"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn stops_and_cleans_up_when_cancelled() {
        let folder = temp_folder("cancel");
        let zip = real_layout();
        let url = serve(zip.clone()).await;
        let error = install(&url, &sha(&zip), &folder, &|_| {}, &|| true).await.unwrap_err();
        assert!(error.cancelled());
        assert!(left_over(&folder).is_empty(), "{:?}", left_over(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn tries_again_after_a_failed_download_and_gives_up_after_three() {
        let zip = real_layout();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let make_server = |fail_first: u32| {
            let (zip, calls) = (zip.clone(), calls.clone());
            async move {
                calls.store(0, Ordering::SeqCst);
                let app = axum::Router::new().route(
                    "/ffmpeg.zip",
                    axum::routing::get(move || {
                        let (zip, calls) = (zip.clone(), calls.clone());
                        async move {
                            if calls.fetch_add(1, Ordering::SeqCst) < fail_first {
                                return (axum::http::StatusCode::SERVICE_UNAVAILABLE, Vec::new());
                            }
                            (axum::http::StatusCode::OK, zip)
                        }
                    }),
                );
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let address = listener.local_addr().unwrap();
                tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
                format!("http://{address}/ffmpeg.zip")
            }
        };
        // The second try works.
        let folder = temp_folder("retry");
        let url = make_server(1).await;
        let messages = std::sync::Mutex::new(Vec::new());
        install(&url, &sha(&zip), &folder, &|text| messages.lock().unwrap().push(text), &|| false)
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(messages.lock().unwrap().iter().any(|text| text.contains("Trying again (2 of 3)")));
        assert_eq!(left_over(&folder), ["ffmpeg.exe", "ffprobe.exe"]);
        std::fs::remove_dir_all(&folder).unwrap();
        // Every try fails: three calls, then the error.
        let folder = temp_folder("giveup");
        let url = make_server(99).await;
        let error = install(&url, &sha(&zip), &folder, &|_| {}, &|| false).await.unwrap_err();
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(error.code, "temporary");
        assert!(left_over(&folder).is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn reports_a_missing_download() {
        let folder = temp_folder("gone");
        let error = install("http://127.0.0.1:9/ffmpeg.zip", "00", &folder, &|_| {}, &|| false)
            .await
            .unwrap_err();
        assert_eq!(error.code, "temporary");
        assert!(error.message.contains("internet connection"), "{}", error.message);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn finds_the_first_folder_that_holds_the_program() {
        let first = temp_folder("a");
        let second = temp_folder("b");
        std::fs::write(second.join("ffprobe.exe"), b"x").unwrap();
        assert_eq!(first_in(&[first.clone(), second.clone()], "ffprobe"), Some(second.join("ffprobe.exe")));
        assert_eq!(first_in(&[first.clone(), second.clone()], "ffmpeg"), None);
        std::fs::remove_dir_all(&first).unwrap();
        std::fs::remove_dir_all(&second).unwrap();
    }

    #[test]
    fn the_pinned_hash_is_a_sha256() {
        assert_eq!(SHA256.len(), 64);
        assert!(SHA256.chars().all(|character| character.is_ascii_hexdigit()));
        assert!(URL.contains(RELEASE) && URL.starts_with("https://github.com/GyanD/codexffmpeg/"));
    }

    /// Manual, downloads about 115 MB into a temporary config folder:
    /// `cargo test installs_the_real_release -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn installs_the_real_release() {
        let folder = temp_folder("real");
        install(URL, SHA256, &folder, &|text| println!("{text}"), &|| false).await.unwrap();
        assert!(runs(&folder.join("ffmpeg.exe")));
        assert!(runs(&folder.join("ffprobe.exe")));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
