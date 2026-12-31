//! Tests of the speech engine choice. The engine is a small program made from `testdata/speech_stub.rs`, and
//! GitHub is a server on this computer: no test uses the network.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

use super::device::says_the_clip;
use super::install::SpeechError;
use super::model::Model;
use super::*;
use crate::audio::AudioError;

/// The stub program, compiled once for the test run.
pub(crate) fn stub_engine() -> &'static Path {
    static STUB: OnceLock<PathBuf> = OnceLock::new();
    STUB.get_or_init(|| {
        let beside_tests = std::env::current_exe().unwrap().parent().unwrap().join(format!("speech-stub-{}", std::process::id()));
        std::fs::create_dir_all(&beside_tests).unwrap();
        let source = beside_tests.join("speech_stub.rs");
        std::fs::write(&source, include_str!("../testdata/speech_stub.rs")).unwrap();
        let program = beside_tests.join("stub.exe");
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let status = std::process::Command::new(rustc)
            .args(["--edition", "2021", "-C", "debuginfo=0", "-o"])
            .arg(&program)
            .arg(&source)
            .status()
            .expect("rustc runs");
        assert!(status.success(), "the stub engine did not compile");
        program
    })
}

/// The files of one engine folder: the program and a `transcribe.dll` that says how it behaves.
fn engine_folder(folder: &Path, mode: &str) -> PathBuf {
    std::fs::create_dir_all(folder).unwrap();
    let program = folder.join("transcribe-cli.exe");
    std::fs::copy(stub_engine(), &program).unwrap();
    std::fs::write(folder.join("transcribe.dll"), mode).unwrap();
    program
}

/// An installed download, as an update leaves it.
fn downloaded(speech: &Speech, version: &str, kind: Kind, mode: &str) -> PathBuf {
    let folder = speech.folder(Version::parse(version).unwrap(), kind);
    engine_folder(&folder, mode);
    let files: serde_json::Map<String, Value> = ["transcribe-cli.exe", "transcribe.dll"]
        .iter()
        .map(|name| (name.to_string(), json!(std::fs::metadata(folder.join(name)).unwrap().len())))
        .collect();
    std::fs::write(folder.join(MANIFEST), json!({ "files": files }).to_string()).unwrap();
    folder
}

struct Rig {
    folder: PathBuf,
    speech: Speech,
}

impl Rig {
    fn new(built_in_mode: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("distill-speech-{}", crate::random_hex(8)));
        let built_in = engine_folder(&folder.join("built-in"), built_in_mode);
        let model = folder.join("model.gguf");
        std::fs::write(&model, b"model").unwrap();
        let speech = Speech {
            root: folder.join("speech"),
            built_in: Some(built_in),
            built_in_version: Version::parse("0.6.0").unwrap(),
            fixed: false,
            model: Some(model),
            source: None,
            locks: Default::default(),
        };
        Self { folder, speech }
    }

    fn state(&self, state: Value) {
        std::fs::create_dir_all(&self.speech.root).unwrap();
        std::fs::write(self.speech.root.join("state.json"), state.to_string()).unwrap();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// What the pretend GitHub holds and what it was asked.
#[derive(Default)]
struct GitHub {
    releases: Vec<(String, Vec<u8>, Value)>,
    asked: usize,
    downloads: usize,
    fail_downloads: usize,
}

type Shared = std::sync::Arc<std::sync::Mutex<GitHub>>;

impl Rig {
    /// Starts the pretend GitHub and points the engine choice at it.
    async fn github(&mut self) -> Shared {
        use axum::extract::{Path as Route, State as Held};
        use axum::http::StatusCode;
        use axum::routing::get;
        let shared = Shared::default();
        let app = axum::Router::new()
            .route(
                "/releases/latest",
                get(|Held(shared): Held<Shared>| async move {
                    let mut github = shared.lock().unwrap();
                    github.asked += 1;
                    let body = github.releases.last().map(|release| release.2.clone()).unwrap_or(json!({"message": "Not Found"}));
                    axum::Json(body)
                }),
            )
            .route(
                "/releases/tags/{tag}",
                get(|Held(shared): Held<Shared>, Route(tag): Route<String>| async move {
                    let mut github = shared.lock().unwrap();
                    github.asked += 1;
                    match github.releases.iter().find(|release| format!("v{}", release.0) == tag) {
                        Some(release) => (StatusCode::OK, axum::Json(release.2.clone())),
                        None => (StatusCode::NOT_FOUND, axum::Json(json!({"message": "Not Found"}))),
                    }
                }),
            )
            .route(
                "/download/{version}",
                get(|Held(shared): Held<Shared>, Route(version): Route<String>| async move {
                    let mut github = shared.lock().unwrap();
                    github.downloads += 1;
                    if github.fail_downloads > 0 {
                        github.fail_downloads -= 1;
                        return (StatusCode::SERVICE_UNAVAILABLE, Vec::new());
                    }
                    let package = github.releases.iter().find(|release| release.0 == version).map(|release| release.1.clone());
                    (if package.is_some() { StatusCode::OK } else { StatusCode::NOT_FOUND }, package.unwrap_or_default())
                }),
            )
            .with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        self.speech.source = Some(Source { api: format!("{address}/releases"), downloads: format!("{address}/download/") });
        shared
    }

    /// Publishes a release whose engine behaves as `mode` says.
    fn publish(&self, github: &Shared, version: &str, mode: &str) {
        self.publish_package(github, version, archive::tests::package(version, mode));
    }

    fn publish_package(&self, github: &Shared, version: &str, package: Vec<u8>) {
        use sha2::Digest;
        let downloads = self.speech.source.as_ref().unwrap().downloads.clone();
        let release = json!({
            "tag_name": format!("v{version}"),
            "assets": [{
                "name": format!("transcribe-native-{version}-windows-x86_64-cpu-vulkan.tar.gz"),
                "size": package.len(),
                "digest": format!("sha256:{:x}", sha2::Sha256::digest(&package)),
                "browser_download_url": format!("{downloads}{version}"),
            }],
        });
        github.lock().unwrap().releases.push((version.to_string(), package, release));
    }

    async fn update(&self) -> Result<Value, SpeechError> {
        self.speech.update(&|_| {}).await
    }

    /// The names in the folder of the downloads, without the state file.
    fn folders(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.speech.root)
            .map(|entries| entries.map(|entry| entry.unwrap().file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        names.retain(|name| name != "state.json");
        names.sort();
        names
    }

    fn built_in_files(&self) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(self.folder.join("built-in"))
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_name() != "calls.log")
            .map(|entry| (entry.file_name().to_string_lossy().to_string(), std::fs::read(entry.path()).unwrap()))
            .collect();
        files.sort();
        files
    }
}

fn files_of(folder: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                names.push(path.strip_prefix(folder).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    names.retain(|name| name != "calls.log");
    names.sort();
    names
}

#[tokio::test]
async fn update_installs_the_newest_package_as_a_complete_folder_without_the_card_module() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "");
    // The author's package has no Visual C++ runtime: a computer without one needs the copy that came with Distill.
    let beside = rig.speech.built_in.as_ref().unwrap().with_file_name("msvcp140.dll");
    std::fs::write(&beside, b"runtime").unwrap();
    let before = rig.built_in_files();
    let status = rig.update().await.unwrap();
    assert_eq!(status["updated"], true);
    assert_eq!(shown(&status), ("0.7.0".into(), "downloaded".into(), json!("0.6.0")));
    let folder = rig.speech.folder(Version::parse("0.7.0").unwrap(), Kind::Cpu);
    assert_eq!(
        files_of(&folder),
        [
            "contract.json",
            "ggml-base.dll",
            "ggml-cpu-haswell.dll",
            "ggml-cpu-x64.dll",
            "ggml.dll",
            "installed.json",
            "licenses/LICENSE",
            "licenses/src/third_party/miniz/LICENSE",
            "msvcp140.dll",
            "transcribe-cli.exe",
            "transcribe.dll",
        ]
    );
    assert_eq!(std::fs::read(folder.join("msvcp140.dll")).unwrap(), b"runtime");
    assert_eq!(std::fs::read(folder.join("transcribe-cli.exe")).unwrap(), std::fs::read(stub_engine()).unwrap());
    assert_eq!(rig.folders(), ["0.7.0"], "no staging folder or download stays");
    assert_eq!(rig.built_in_files(), before, "the engine that came with Distill is not touched");
    // The new engine started, listed its devices and wrote the clip on the processor (AC-03).
    let calls = std::fs::read_to_string(folder.join("calls.log")).unwrap();
    assert!(calls.lines().next().unwrap().starts_with("--list-devices"), "{calls}");
    assert!(calls.contains("--batch-jsonl -q --backend cpu"), "{calls}");
}

#[tokio::test]
async fn update_asks_github_only_when_asked_and_does_not_download_a_version_that_is_not_newer() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.6.0", "");
    rig.speech.status();
    assert_eq!(github.lock().unwrap().asked, 0, "Settings alone does not ask GitHub");
    let status = rig.update().await.unwrap();
    assert_eq!((status["updated"].clone(), status["version"].clone()), (json!(false), json!("0.6.0")));
    assert_eq!(github.lock().unwrap().downloads, 0);
    let checked = rig.speech.checked_status().await;
    assert_eq!((checked["latest"].clone(), checked["update_available"].clone()), (json!("0.6.0"), json!(false)));
    rig.publish(&github, "0.8.0", "");
    let checked = rig.speech.checked_status().await;
    assert_eq!((checked["latest"].clone(), checked["update_available"].clone()), (json!("0.8.0"), json!(true)));
    assert_eq!(github.lock().unwrap().downloads, 0, "a check downloads nothing");
}

#[tokio::test]
async fn a_download_that_does_not_match_the_release_data_installs_nothing() {
    type Change = fn(&mut Value);
    let cases: [(&str, Change, &str); 4] = [
        ("wrong hash", |release| release["assets"][0]["digest"] = json!(format!("sha256:{}", "0".repeat(64))), "integrity check"),
        ("wrong size", |release| release["assets"][0]["size"] = json!(7), "integrity check"),
        ("no digest", |release| release["assets"][0]["digest"] = Value::Null, "SHA-256"),
        ("no package", |release| release["assets"] = json!([]), "Windows package"),
    ];
    for (label, change, says) in cases {
        let mut rig = Rig::new("");
        let github = rig.github().await;
        rig.publish(&github, "0.7.0", "");
        change(&mut github.lock().unwrap().releases[0].2);
        let error = rig.update().await.unwrap_err();
        assert!(error.message.contains(says), "{label}: {}", error.message);
        assert!(rig.folders().is_empty(), "{label}: {:?}", rig.folders());
        assert_eq!(rig.speech.status()["version"], "0.6.0", "{label}");
    }
}

#[tokio::test]
async fn a_package_with_an_unexpected_file_a_missing_file_or_another_version_installs_nothing() {
    let top = |name: &str| format!("{}/{name}", archive::TOP);
    let extra = {
        let names: Vec<String> = archive::REQUIRED.iter().map(|name| top(name)).chain([top("../evil.dll")]).collect();
        let entries: Vec<(&str, u8, &[u8])> = names.iter().map(|name| (name.as_str(), b'0', b"x".as_slice())).collect();
        archive::tests::tar_gz(&entries)
    };
    let short = archive::tests::tar_gz(&[(&top("transcribe.dll"), b'0', b"x")]);
    let other = archive::tests::package("0.9.0", "");
    for (label, package) in [("unexpected path", extra), ("missing files", short), ("another version inside", other)] {
        let mut rig = Rig::new("");
        let github = rig.github().await;
        rig.publish_package(&github, "0.7.0", package);
        assert!(rig.update().await.is_err(), "{label}");
        assert!(rig.folders().is_empty(), "{label}: {:?}", rig.folders());
        assert_eq!(rig.speech.status()["version"], "0.6.0", "{label}");
    }
}

#[tokio::test]
async fn a_download_that_drops_is_tried_again() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "");
    github.lock().unwrap().fail_downloads = 2;
    let said = std::sync::Mutex::new(Vec::new());
    rig.speech.update(&|message| said.lock().unwrap().push(message)).await.unwrap();
    assert_eq!(github.lock().unwrap().downloads, 3);
    assert!(said.lock().unwrap().iter().any(|message| message.contains("Trying again (2 of 3)")));
}

#[tokio::test]
async fn a_new_engine_that_does_not_work_leaves_the_version_in_use_and_settings_says_which() {
    for (mode, says) in [("broken", "did not start"), ("nocpu", "no processor"), ("fail", "test clip"), ("garbled", "test clip")] {
        let mut rig = Rig::new("");
        let github = rig.github().await;
        rig.publish(&github, "0.7.0", "");
        rig.update().await.unwrap();
        rig.publish(&github, "0.8.0", mode);
        let error = rig.update().await.unwrap_err();
        assert!(error.message.contains("0.8.0") && error.message.contains(says), "{mode}: {}", error.message);
        let status = rig.speech.status();
        assert_eq!(shown(&status), ("0.7.0".into(), "downloaded".into(), json!("0.6.0")), "{mode}");
        assert!(status["problem"].as_str().unwrap().contains("0.8.0"), "{mode}: {status}");
        assert_eq!(rig.folders(), ["0.7.0"], "{mode}");
    }
}

#[tokio::test]
async fn without_the_speech_model_a_new_engine_only_has_to_start_and_list_a_processor() {
    let mut rig = Rig::new("");
    rig.speech.model = None;
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "garbled");
    assert_eq!(rig.update().await.unwrap()["version"], "0.7.0");
    rig.publish(&github, "0.8.0", "nocpu");
    assert!(rig.update().await.is_err());
}

#[test]
fn the_clip_is_recognised_by_its_words_not_by_its_punctuation() {
    // What Qwen3-ASR wrote for the clip on 2026-12-23.
    assert!(says_the_clip("And so, my fellow Americans, ask not what your country can do for you; ask what you can do for your country."));
    assert!(says_the_clip("and so my fellow americans - ASK NOT what your country can do for you... ask what you can do for your country"));
    assert!(!says_the_clip("And so, my fellow Americans, ask not."));
    assert!(!says_the_clip(""));
}

#[tokio::test]
async fn going_back_switches_at_once_without_a_download_and_can_be_undone() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "");
    rig.update().await.unwrap();
    rig.publish(&github, "0.8.0", "");
    rig.update().await.unwrap();
    let counts = || {
        let github = github.lock().unwrap();
        (github.asked, github.downloads)
    };
    let before = counts();
    let status = rig.speech.use_previous(&|_| {}).await.unwrap();
    assert_eq!(shown(&status), ("0.7.0".into(), "downloaded".into(), json!("0.8.0")));
    let status = rig.speech.use_previous(&|_| {}).await.unwrap();
    assert_eq!(shown(&status), ("0.8.0".into(), "downloaded".into(), json!("0.7.0")));
    assert_eq!(counts(), before);
}

#[tokio::test]
async fn going_back_to_the_built_in_engine_is_possible_and_without_a_previous_version_it_is_refused() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    let error = rig.speech.use_previous(&|_| {}).await.unwrap_err();
    assert!(error.refused && error.message.contains("no previous version"), "{}", error.message);
    rig.publish(&github, "0.7.0", "");
    rig.update().await.unwrap();
    let status = rig.speech.use_previous(&|_| {}).await.unwrap();
    assert_eq!(shown(&status), ("0.6.0".into(), "built-in".into(), json!("0.7.0")));
}

#[tokio::test]
async fn at_most_two_downloaded_versions_stay() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    for version in ["0.7.0", "0.8.0", "0.9.0"] {
        rig.publish(&github, version, "");
        rig.update().await.unwrap();
    }
    assert_eq!(rig.folders(), ["0.8.0", "0.9.0"]);
    // From the built-in engine, the next download keeps only itself: the built-in one is the previous version.
    rig.speech.use_previous(&|_| {}).await.unwrap();
    std::fs::remove_dir_all(rig.speech.folder(Version::parse("0.8.0").unwrap(), Kind::Cpu)).unwrap();
    let status = rig.speech.status();
    assert_eq!(status["version"], "0.6.0");
    rig.publish(&github, "0.10.0", "");
    rig.update().await.unwrap();
    assert_eq!(rig.folders(), ["0.10.0"]);
    assert_eq!(rig.speech.status()["previous"], "0.6.0");
}

#[tokio::test]
async fn changes_are_refused_while_a_transcription_or_another_change_runs() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "");
    rig.update().await.unwrap();
    rig.publish(&github, "0.8.0", "");
    let downloads = github.lock().unwrap().downloads;
    {
        let _job = rig.speech.for_a_job(&|_| {}, &|| false).await.unwrap();
        for error in [rig.update().await.unwrap_err(), rig.speech.use_previous(&|_| {}).await.unwrap_err()] {
            assert!(error.refused && error.message.contains("local transcription"), "{}", error.message);
        }
    }
    {
        let _change = rig.speech.change().unwrap();
        for error in [rig.update().await.unwrap_err(), rig.speech.use_previous(&|_| {}).await.unwrap_err()] {
            assert!(error.refused && error.message.contains("Another change"), "{}", error.message);
        }
    }
    assert_eq!(github.lock().unwrap().downloads, downloads);
    assert_eq!(rig.update().await.unwrap()["version"], "0.8.0");
}

#[tokio::test]
async fn a_job_that_starts_during_a_change_waits_for_it_and_can_be_cancelled() {
    let rig = Rig::new("");
    let change = rig.speech.change().unwrap();
    let said = std::sync::Mutex::new(Vec::new());
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    let say = |message: String| said.lock().unwrap().push(message);
    let is_cancelled = || cancelled.load(std::sync::atomic::Ordering::SeqCst);
    {
        let waiting = rig.speech.for_a_job(&say, &is_cancelled);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(std::time::Duration::from_millis(400), &mut waiting).await.is_err(), "the job did not wait");
        assert!(said.lock().unwrap().iter().any(|message| message.starts_with("Waiting")));
        cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(waiting.await.is_none());
    }
    cancelled.store(false, std::sync::atomic::Ordering::SeqCst);
    let waiting = rig.speech.for_a_job(&say, &is_cancelled);
    tokio::pin!(waiting);
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut waiting).await.is_err());
    drop(change);
    assert!(waiting.await.is_some());
}

#[tokio::test]
async fn an_engine_named_by_distill_transcribe_and_a_test_build_change_nothing() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "");
    rig.speech.fixed = true;
    let error = rig.update().await.unwrap_err();
    assert!(error.refused && error.message.contains("DISTILL_TRANSCRIBE"), "{}", error.message);
    rig.speech.fixed = false;
    rig.speech.source = None;
    let error = rig.update().await.unwrap_err();
    assert!(error.refused && error.message.contains("do not download"), "{}", error.message);
    assert_eq!(github.lock().unwrap().downloads, 0);
}

fn engine_error(code: &str) -> AudioError {
    AudioError::new(code, "Local transcription stopped before finishing")
}

/// Which engine a job was given: the version folder or `built-in`, and the card number on the graphics card.
fn label(engine: &Engine) -> String {
    let text = engine.program.to_string_lossy().replace('\\', "/");
    let version = text.split("/speech/").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or("built-in");
    match engine.device {
        Device::Cpu => {
            assert!(!text.contains("/gpu/"), "the processor never runs beside the graphics card module: {text}");
            version.to_string()
        }
        Device::Card(index) => {
            assert!(text.contains("/gpu/"), "{text}");
            format!("{version} card {index}")
        }
    }
}

/// A job whose engines fail as listed: each version with the error code it gives, others succeed.
async fn job(speech: &Speech, failing: &[(&str, &str)]) -> (Result<String, AudioError>, Vec<String>, Vec<String>) {
    let tried = std::sync::Mutex::new(Vec::new());
    let said = std::sync::Mutex::new(Vec::new());
    let result = speech
        .transcribe(&|message| said.lock().unwrap().push(message), |engine| {
            let name = label(&engine);
            tried.lock().unwrap().push(name.clone());
            let code = failing.iter().find(|failure| failure.0 == name).map(|failure| failure.1.to_string());
            async move {
                match code {
                    Some(code) => Err(engine_error(&code)),
                    None => Ok(name),
                }
            }
        })
        .await;
    (result, tried.into_inner().unwrap(), said.into_inner().unwrap())
}

fn two_downloads() -> Rig {
    let rig = Rig::new("");
    downloaded(&rig.speech, "0.7.0", Kind::Cpu, "");
    downloaded(&rig.speech, "0.8.0", Kind::Cpu, "");
    rig.state(json!({"active": "0.8.0", "previous": "0.7.0"}));
    rig
}

#[tokio::test]
async fn a_job_that_fails_runs_again_with_the_previous_version_which_then_stays() {
    let rig = two_downloads();
    let (result, tried, said) = job(&rig.speech, &[("0.8.0", "provider_failed")]).await;
    assert_eq!(result.unwrap(), "0.7.0");
    assert_eq!(tried, ["0.8.0", "0.7.0"]);
    assert!(said.iter().any(|message| message.contains("0.8.0 failed") && message.contains("0.7.0")), "{said:?}");
    let status = rig.speech.status();
    assert_eq!(shown(&status), ("0.7.0".into(), "downloaded".into(), json!("0.8.0")));
    let problem = status["problem"].as_str().unwrap();
    assert!(problem.contains("0.8.0") && problem.contains("0.7.0"), "{problem}");
}

#[tokio::test]
async fn the_engine_that_came_with_distill_is_the_last_one_tried() {
    for code in ["provider_failed", "missing_dependency", "invalid_output"] {
        let rig = two_downloads();
        let (result, tried, _) = job(&rig.speech, &[("0.8.0", code), ("0.7.0", code)]).await;
        assert_eq!(result.unwrap(), "built-in", "{code}");
        assert_eq!(tried, ["0.8.0", "0.7.0", "built-in"], "{code}");
        assert_eq!(shown(&rig.speech.status()), ("0.6.0".into(), "built-in".into(), json!("0.8.0")), "{code}");
    }
}

#[tokio::test]
async fn when_every_version_fails_the_choice_stays_and_the_job_reports_the_error() {
    let rig = two_downloads();
    let failing = [("0.8.0", "provider_failed"), ("0.7.0", "provider_failed"), ("built-in", "invalid_output")];
    let (result, tried, _) = job(&rig.speech, &failing).await;
    assert_eq!(result.unwrap_err().code, "invalid_output");
    assert_eq!(tried.len(), 3);
    let status = rig.speech.status();
    assert_eq!(shown(&status), ("0.8.0".into(), "downloaded".into(), json!("0.7.0")));
    assert_eq!(status["problem"], Value::Null);
}

#[tokio::test]
async fn cancel_a_time_out_and_an_unsupported_language_do_not_start_a_fallback() {
    for code in ["cancelled", "timeout", "audio_failed"] {
        let rig = two_downloads();
        let (result, tried, _) = job(&rig.speech, &[("0.8.0", code)]).await;
        assert_eq!(result.unwrap_err().code, code);
        assert_eq!(tried, ["0.8.0"], "{code}");
        assert_eq!(rig.speech.status()["version"], "0.8.0");
    }
    let rig = two_downloads();
    let tried = std::sync::atomic::AtomicUsize::new(0);
    let result: Result<(), AudioError> = rig
        .speech
        .transcribe(&|_| {}, |_| {
            tried.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut error = engine_error("provider_failed");
            error.diagnostics = json!({"reason": UNSUPPORTED_LANGUAGE});
            async move { Err(error) }
        })
        .await;
    assert!(result.is_err());
    assert_eq!(tried.into_inner(), 1);
}

#[tokio::test]
async fn an_engine_named_by_distill_transcribe_has_no_fallback() {
    let mut rig = two_downloads();
    rig.speech.fixed = true;
    let (result, tried, _) = job(&rig.speech, &[("built-in", "provider_failed")]).await;
    assert!(result.is_err());
    assert_eq!(tried, ["built-in"]);
    rig.speech.built_in = None;
    let (result, tried, _) = job(&rig.speech, &[]).await;
    assert_eq!(result.unwrap_err().code, "missing_dependency");
    assert!(tried.is_empty());
}

const BUILT_IN: &str = "0.6.0";

fn cpu_folder(rig: &Rig, version: &str) -> PathBuf {
    rig.speech.folder(Version::parse(version).unwrap(), Kind::Cpu)
}

fn gpu_folder(rig: &Rig, version: &str) -> PathBuf {
    rig.speech.folder(Version::parse(version).unwrap(), Kind::Gpu)
}

fn card_is(rig: &Rig) -> (bool, String) {
    let status = rig.speech.status();
    (status["graphics_card"].as_bool().unwrap(), status["problem"].as_str().unwrap_or_default().to_string())
}

async fn card(rig: &Rig, on: bool) -> Result<Value, SpeechError> {
    rig.speech.set_graphics_card(on, &|_| {}).await
}

#[tokio::test]
async fn the_card_is_off_at_first_and_turning_it_on_downloads_the_package_of_the_version_in_use() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, BUILT_IN, "two-cards");
    rig.publish(&github, "0.7.0", "card");
    assert_eq!(card_is(&rig), (false, String::new()));
    let status = card(&rig, true).await.unwrap();
    assert_eq!(status["graphics_card"], true);
    assert_eq!(status["version"], BUILT_IN, "the version in use stays");
    let folder = gpu_folder(&rig, BUILT_IN);
    assert!(folder.join(archive::VULKAN).is_file() && folder.join("transcribe-cli.exe").is_file());
    assert!(!cpu_folder(&rig, BUILT_IN).exists(), "the processor runs keep the engine that came with Distill");
    // The dedicated card is number 1, after the built-in graphics, and the clip was written on it.
    let calls = std::fs::read_to_string(folder.join("calls.log")).unwrap();
    assert!(calls.contains("--backend vulkan --device 1"), "{calls}");
    assert_eq!(github.lock().unwrap().downloads, 1);

    card(&rig, false).await.unwrap();
    assert_eq!(card_is(&rig), (false, String::new()));
    card(&rig, true).await.unwrap();
    assert_eq!(github.lock().unwrap().downloads, 1, "the package is on this computer");
}

#[tokio::test]
async fn the_card_stays_off_without_a_dedicated_card_or_when_it_writes_the_clip_wrong() {
    for (mode, says) in [
        ("builtin-graphics", "only the built-in graphics"),
        ("", "no dedicated graphics card"),
        ("card card-garbled", "did not write the test clip"),
        ("card card-fails", "failed on the test clip"),
    ] {
        let mut rig = Rig::new("");
        let github = rig.github().await;
        rig.publish(&github, BUILT_IN, mode);
        let error = card(&rig, true).await.unwrap_err();
        assert!(!error.refused && error.message.contains(says), "{mode}: {}", error.message);
        let (on, problem) = card_is(&rig);
        assert!(!on && problem.contains(says), "{mode}: {problem}");
        assert!(rig.folders().is_empty(), "{mode}: {:?}", rig.folders());
    }
}

#[tokio::test]
async fn without_the_speech_model_a_listed_card_is_enough() {
    let mut rig = Rig::new("");
    rig.speech.model = None;
    let github = rig.github().await;
    rig.publish(&github, BUILT_IN, "card card-garbled");
    assert_eq!(card(&rig, true).await.unwrap()["graphics_card"], true);
}

#[tokio::test]
async fn the_card_download_is_checked_like_an_update_and_is_refused_during_a_transcription() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, BUILT_IN, "card");
    {
        let _job = rig.speech.for_a_job(&|_| {}, &|| false).await.unwrap();
        let error = card(&rig, true).await.unwrap_err();
        assert!(error.refused && error.message.contains("local transcription"), "{}", error.message);
    }
    github.lock().unwrap().releases[0].2["assets"][0]["digest"] = json!(format!("sha256:{}", "0".repeat(64)));
    let error = card(&rig, true).await.unwrap_err();
    assert!(error.message.contains("integrity check"), "{}", error.message);
    assert!(!card_is(&rig).0 && rig.folders().is_empty(), "{:?}", rig.folders());
}

/// A computer with the card turned on for the version in use: built-in graphics is number 0, the card number 1.
async fn with_card() -> (Rig, Shared) {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, BUILT_IN, "two-cards");
    card(&rig, true).await.unwrap();
    (rig, github)
}

/// What the engine of the card folder does from now on. Nine characters, so its size stays as installed.
fn card_becomes(rig: &Rig, mode: &str) {
    std::fs::write(gpu_folder(rig, BUILT_IN).join("transcribe.dll"), format!("{mode:9}")).unwrap();
}

#[tokio::test]
async fn with_the_option_on_a_job_runs_on_the_card_number_listed_for_that_job() {
    let (rig, _github) = with_card().await;
    let (result, tried, _) = job(&rig.speech, &[]).await;
    assert_eq!(result.unwrap(), "0.6.0 card 1");
    assert_eq!(tried, ["0.6.0 card 1"]);
    card_becomes(&rig, "card");
    let (result, _, _) = job(&rig.speech, &[]).await;
    assert_eq!(result.unwrap(), "0.6.0 card 0", "the number is read again for each job");
}

#[tokio::test]
async fn when_the_card_fails_the_job_runs_on_the_processor_and_the_option_turns_off() {
    // A card that hangs ends as a time-out: the processor can still do the job.
    for code in ["provider_failed", "timeout"] {
        let (rig, _github) = with_card().await;
        let (result, tried, said) = job(&rig.speech, &[("0.6.0 card 1", code)]).await;
        assert_eq!(result.unwrap(), "built-in", "{code}");
        assert_eq!(tried, ["0.6.0 card 1", "built-in"], "{code}");
        assert!(said.iter().any(|message| message.contains("processor")), "{said:?}");
        let (on, problem) = card_is(&rig);
        assert!(!on && problem.contains("graphics card failed"), "{problem}");
        let (_, tried, _) = job(&rig.speech, &[]).await;
        assert_eq!(tried, ["built-in"], "{code}");
    }
}

#[tokio::test]
async fn a_card_that_is_gone_or_has_no_files_turns_the_option_off() {
    for change in ["card gone", "files gone"] {
        let (rig, _github) = with_card().await;
        if change == "files gone" {
            std::fs::remove_file(gpu_folder(&rig, BUILT_IN).join(archive::VULKAN)).unwrap();
        } else {
            card_becomes(&rig, "");
        }
        let (result, tried, _) = job(&rig.speech, &[]).await;
        assert_eq!(result.unwrap(), "built-in", "{change}");
        assert_eq!(tried, ["built-in"], "{change}");
        let (on, problem) = card_is(&rig);
        assert!(!on && !problem.is_empty(), "{change}: {problem}");
    }
}

#[tokio::test]
async fn cancel_on_the_card_leaves_the_option_on() {
    let (rig, _github) = with_card().await;
    let (result, tried, _) = job(&rig.speech, &[("0.6.0 card 1", "cancelled")]).await;
    assert_eq!(result.unwrap_err().code, "cancelled");
    assert_eq!(tried, ["0.6.0 card 1"]);
    assert!(card_is(&rig).0);
}

#[tokio::test]
async fn after_the_card_and_the_engine_version_fail_both_reasons_are_said() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "card");
    rig.update().await.unwrap();
    card(&rig, true).await.unwrap();
    let (result, tried, _) = job(&rig.speech, &[("0.7.0 card 0", "provider_failed"), ("0.7.0", "provider_failed")]).await;
    assert_eq!(result.unwrap(), "built-in");
    assert_eq!(tried, ["0.7.0 card 0", "0.7.0", "built-in"]);
    let (on, problem) = card_is(&rig);
    assert!(!on && problem.contains("graphics card failed") && problem.contains("0.7.0 failed"), "{problem}");
}

#[tokio::test]
async fn an_update_with_the_option_on_checks_the_card_from_one_download() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, BUILT_IN, "card");
    card(&rig, true).await.unwrap();
    rig.publish(&github, "0.7.0", "card");
    let status = rig.update().await.unwrap();
    assert_eq!((status["version"].clone(), status["graphics_card"].clone()), (json!("0.7.0"), json!(true)));
    assert!(gpu_folder(&rig, "0.7.0").join(archive::VULKAN).is_file());
    assert!(!cpu_folder(&rig, "0.7.0").join(archive::VULKAN).exists());
    assert_eq!(github.lock().unwrap().downloads, 2);

    // A version whose card check fails: the update stays and the option turns off.
    rig.publish(&github, "0.8.0", "card card-garbled");
    // The new engine writes the clip correctly on the processor only.
    let status = rig.update().await.unwrap();
    assert_eq!((status["version"].clone(), status["graphics_card"].clone()), (json!("0.8.0"), json!(false)));
    let problem = status["problem"].as_str().unwrap();
    assert!(problem.contains("0.8.0") && problem.contains("did not write the test clip"), "{problem}");
    assert!(!gpu_folder(&rig, "0.8.0").exists());
}

#[tokio::test]
async fn after_a_go_back_the_card_is_checked_for_that_version_and_nothing_is_downloaded() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, "0.7.0", "card");
    rig.update().await.unwrap();
    card(&rig, true).await.unwrap();
    let downloads = github.lock().unwrap().downloads;
    // The version that came with Distill has no card files here: the change stays, the option turns off.
    let status = rig.speech.use_previous(&|_| {}).await.unwrap();
    assert_eq!((status["version"].clone(), status["graphics_card"].clone()), (json!(BUILT_IN), json!(false)));
    assert!(status["problem"].as_str().unwrap().contains("Turn the option on again"), "{status}");
    assert_eq!(github.lock().unwrap().downloads, downloads);
    // Back to 0.7.0 with the option on: its card folder is there and is checked.
    rig.publish(&github, BUILT_IN, "card");
    card(&rig, true).await.unwrap();
    let status = rig.speech.use_previous(&|_| {}).await.unwrap();
    assert_eq!((status["version"].clone(), status["graphics_card"].clone()), (json!("0.7.0"), json!(true)));
    std::fs::write(gpu_folder(&rig, BUILT_IN).join("calls.log"), "").unwrap();
    let status = rig.speech.use_previous(&|_| {}).await.unwrap();
    assert_eq!((status["version"].clone(), status["graphics_card"].clone()), (json!(BUILT_IN), json!(true)));
    let calls = std::fs::read_to_string(gpu_folder(&rig, BUILT_IN).join("calls.log")).unwrap();
    assert!(calls.contains("--list-devices") && calls.contains("--backend vulkan --device 0"), "{calls}");
}

/// Turns the card on while another program, such as a virus scanner, has a file of the new engine folder open: from
/// the check of the card until `hold` after the last run of the engine in that check.
#[cfg(windows)]
async fn card_while_a_file_is_open(rig: &Rig, hold: std::time::Duration) -> Result<Value, SpeechError> {
    use std::os::windows::fs::OpenOptionsExt;
    let root = rig.speech.root.clone();
    let holder = std::sync::Mutex::new(None);
    let answer = rig
        .speech
        .set_graphics_card(true, &|message| {
            if message != "Checking the graphics card" {
                return;
            }
            let staging = std::fs::read_dir(&root).unwrap().flatten().find(|entry| entry.file_name().to_string_lossy().contains(".new-")).unwrap();
            let folder = staging.path().join(Kind::Gpu.folder());
            // It lets others read the file, and nothing else.
            let file = std::fs::OpenOptions::new().read(true).share_mode(1).open(folder.join("transcribe.dll")).unwrap();
            *holder.lock().unwrap() = Some(std::thread::spawn(move || {
                let ran = || std::fs::read_to_string(folder.join("calls.log")).is_ok_and(|calls| calls.contains("--backend"));
                for _ in 0..600 {
                    if ran() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                std::thread::sleep(hold);
                drop(file);
            }));
        })
        .await;
    holder.into_inner().unwrap().expect("the card was checked").join().unwrap();
    answer
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_new_engine_folder_that_another_program_reads_for_a_moment_is_still_kept() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, BUILT_IN, "card");
    let status = card_while_a_file_is_open(&rig, std::time::Duration::from_millis(1500)).await.unwrap();
    assert_eq!(status["graphics_card"], json!(true), "{status}");
    assert!(gpu_folder(&rig, BUILT_IN).join("transcribe.dll").is_file());
    assert_eq!(github.lock().unwrap().downloads, 1);
}

/// The wait for the other program has an end.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_new_engine_folder_that_another_program_does_not_let_go_is_refused_and_nothing_half_made_stays() {
    let mut rig = Rig::new("");
    let github = rig.github().await;
    rig.publish(&github, BUILT_IN, "card");
    let error = card_while_a_file_is_open(&rig, std::time::Duration::from_secs(12)).await.unwrap_err();
    assert!(error.message.contains("Another program may be using its folder"), "{}", error.message);
    assert!(!gpu_folder(&rig, BUILT_IN).exists());
    assert!(!card_is(&rig).0);
}

#[tokio::test]
async fn an_engine_named_by_distill_transcribe_never_uses_the_card() {
    let (mut rig, _github) = with_card().await;
    rig.speech.fixed = true;
    let (_, tried, _) = job(&rig.speech, &[]).await;
    assert_eq!(tried, ["built-in"]);
    let error = card(&rig, true).await.unwrap_err();
    assert!(error.refused && error.message.contains("DISTILL_TRANSCRIBE"), "{}", error.message);
}

const WEIGHTS: &[u8] = b"the weights of a very small speech model";

/// A server of the model file that answers after a moment, and counts how often it is asked.
async fn model_server(body: &'static [u8]) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = asked.clone();
    let app = axum::Router::new().route(
        "/model",
        axum::routing::get(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                body
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/model", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, asked)
}

fn model(rig: &Rig, url: Option<String>) -> Model {
    use sha2::Digest;
    Model {
        path: rig.folder.join("models").join("model.gguf"),
        spec: &crate::audio::QWEN,
        url,
        size: WEIGHTS.len() as u64,
        sha256: format!("{:x}", sha2::Sha256::digest(WEIGHTS)),
        own: true,
        shared: Default::default(),
    }
}

fn model_files(rig: &Rig) -> Vec<String> {
    let folder = rig.folder.join("models");
    if folder.exists() { files_of(&folder) } else { Vec::new() }
}

async fn settled(model: &Model) -> Value {
    for _ in 0..500 {
        let status = model.status();
        if status["downloading"] == false {
            return status;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the download did not end");
}

#[tokio::test]
async fn a_job_and_settings_never_download_the_model_twice() {
    let rig = Rig::new("");
    let (url, asked) = model_server(WEIGHTS).await;
    let model = model(&rig, Some(url));
    let status = model.status();
    assert_eq!((status["present"].clone(), status["downloading"].clone()), (json!(false), json!(false)));
    assert_eq!(status["size"], WEIGHTS.len());
    model.clone().start_download().unwrap();
    assert_eq!(model.status()["downloading"], true, "Settings sees the download at once");
    model.clone().start_download().unwrap();
    let said = std::sync::Mutex::new(Vec::new());
    let say = |message: String| said.lock().unwrap().push(message);
    let (first, second) = tokio::join!(model.ensure(&say, &|| false), model.ensure(&say, &|| false));
    assert_eq!(std::fs::read(first.unwrap()).unwrap(), WEIGHTS);
    second.unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(model_files(&rig), ["model.gguf"]);
    assert_eq!(settled(&model).await["present"], true);
}

#[tokio::test]
async fn a_wrong_model_download_installs_nothing_and_settings_says_why() {
    let rig = Rig::new("");
    let (url, _) = model_server(b"the weights of another very small model!").await;
    let model = model(&rig, Some(url));
    model.clone().start_download().unwrap();
    let status = settled(&model).await;
    assert_eq!(status["present"], false);
    assert!(status["error"].as_str().is_some_and(|error| error.contains("integrity check")), "{status}");
    assert!(model_files(&rig).is_empty(), "{:?}", model_files(&rig));
    let error = model.ensure(&|_| {}, &|| false).await.unwrap_err();
    assert_eq!(error.code, "temporary");
}

#[tokio::test]
async fn a_cancelled_model_download_stops_and_leaves_nothing() {
    let rig = Rig::new("");
    let (url, _) = model_server(WEIGHTS).await;
    let model = model(&rig, Some(url));
    let error = model.ensure(&|_| {}, &|| true).await.unwrap_err();
    assert_eq!(error.code, "cancelled");
    assert!(model_files(&rig).is_empty());
    assert_eq!(model.status()["downloading"], false);
    // A build without a source never downloads.
    let none = self::model(&rig, None);
    assert!(none.ensure(&|_| {}, &|| false).await.is_err());
    assert!(none.clone().start_download().unwrap_err().refused);
}

#[tokio::test]
async fn removing_the_model_takes_only_the_model_and_its_partial_download() {
    let rig = Rig::new("");
    let model = model(&rig, None);
    let folder = rig.folder.join("models");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(&model.path, WEIGHTS).unwrap();
    std::fs::write(folder.join("model.gguf.partial"), b"half").unwrap();
    std::fs::write(folder.join("notes.txt"), b"mine").unwrap();
    {
        let _job = rig.speech.for_a_job(&|_| {}, &|| false).await.unwrap();
        let error = model.remove(&rig.speech).unwrap_err();
        assert!(error.refused && error.message.contains("local transcription"), "{}", error.message);
    }
    let mut foreign = model.clone();
    foreign.own = false;
    assert!(foreign.remove(&rig.speech).unwrap_err().message.contains("DISTILL_MODEL_DIR"));
    assert_eq!(foreign.status()["removable"], false);
    assert_eq!(model_files(&rig).len(), 3);
    assert_eq!(model.status()["removable"], true);
    let status = model.remove(&rig.speech).unwrap();
    assert_eq!((status["present"].clone(), status["removable"].clone()), (json!(false), json!(false)));
    assert_eq!(model_files(&rig), ["notes.txt"]);
}

#[tokio::test]
async fn the_model_is_not_removed_while_it_downloads() {
    let rig = Rig::new("");
    let (url, _) = model_server(WEIGHTS).await;
    let model = model(&rig, Some(url));
    model.clone().start_download().unwrap();
    let error = model.remove(&rig.speech).unwrap_err();
    assert!(error.refused && error.message.contains("still downloading"), "{}", error.message);
    assert_eq!(settled(&model).await["present"], true);
}

/// Manual: downloads the official package of the built-in version from GitHub (18 MB) into a temporary folder and
/// installs it with the program named by `DISTILL_TRANSCRIBE_LIVE`. With `DISTILL_MODEL_DIR` set, it also
/// transcribes the clip. `cargo test installs_the_real_package -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn installs_the_real_package() {
    let program = PathBuf::from(std::env::var("DISTILL_TRANSCRIBE_LIVE").expect("DISTILL_TRANSCRIBE_LIVE"));
    let folder = std::env::temp_dir().join(format!("distill-speech-live-{}", crate::random_hex(8)));
    let speech = Speech {
        root: folder.join("speech"),
        built_in: Some(program),
        // Older than the newest release, so that release is an update.
        built_in_version: Version::parse("0.5.0").unwrap(),
        fixed: false,
        model: crate::audio::LOCAL_MODELS
            .into_iter()
            .find(|model| crate::audio::model_ready(model))
            .map(crate::audio::model_path),
        source: Some(Source::author()),
        locks: Default::default(),
    };
    println!("speech model present: {}", speech.model.is_some());
    let status = speech.update(&|message| println!("{message}")).await.unwrap();
    println!("{status}");
    let version = Version::parse(status["version"].as_str().unwrap()).unwrap();
    for name in files_of(&speech.folder(version, Kind::Cpu)) {
        println!("  {name}");
    }
    // The graphics card: on a computer without a dedicated card it stays off and says why.
    match speech.set_graphics_card(true, &|message| println!("{message}")).await {
        Ok(status) => println!("card on: {status}"),
        Err(error) => println!("card: {}", error.message),
    }
    println!("{}", speech.use_previous(&|message| println!("{message}")).await.unwrap());
    std::fs::remove_dir_all(&folder).unwrap();
}

fn shown(status: &Value) -> (String, String, Value) {
    (
        status["version"].as_str().unwrap_or_default().to_string(),
        status["source"].as_str().unwrap_or_default().to_string(),
        status["previous"].clone(),
    )
}

#[test]
fn a_computer_without_downloads_uses_the_engine_that_came_with_distill() {
    let rig = Rig::new("");
    let status = rig.speech.status();
    assert_eq!(shown(&status), ("0.6.0".into(), "built-in".into(), Value::Null));
    assert_eq!(status["installed"], true);
    assert_eq!(status["graphics_card"], false);
    assert_eq!(status["problem"], Value::Null);
}

#[test]
fn a_saved_newer_download_is_in_use_and_the_built_in_one_is_the_previous_version() {
    let rig = Rig::new("");
    downloaded(&rig.speech, "0.7.0", Kind::Cpu, "");
    rig.state(json!({"active": "0.7.0", "previous": "built-in"}));
    assert_eq!(shown(&rig.speech.status()), ("0.7.0".into(), "downloaded".into(), json!("0.6.0")));
}

#[test]
fn a_newer_built_in_engine_wins_over_an_older_download() {
    let mut rig = Rig::new("");
    downloaded(&rig.speech, "0.7.0", Kind::Cpu, "");
    rig.state(json!({"active": "0.7.0", "previous": "built-in"}));
    for built_in in ["0.7.0", "0.8.0"] {
        rig.speech.built_in_version = Version::parse(built_in).unwrap();
        let status = rig.speech.status();
        assert_eq!(shown(&status), (built_in.to_string(), "built-in".into(), Value::Null));
        assert_eq!(status["problem"], Value::Null, "an update of Distill is not a problem");
    }
}

#[test]
fn a_damaged_download_falls_back_to_the_built_in_engine_and_says_so() {
    type Damage = fn(&Path);
    let cases: [(&str, Damage); 4] = [
        ("folder gone", |folder| std::fs::remove_dir_all(folder).unwrap()),
        ("a library gone", |folder| std::fs::remove_file(folder.join("transcribe.dll")).unwrap()),
        ("a file cut short", |folder| std::fs::write(folder.join("transcribe-cli.exe"), b"cut").unwrap()),
        ("no list of files", |folder| std::fs::remove_file(folder.join(MANIFEST)).unwrap()),
    ];
    for (label, damage) in cases {
        let rig = Rig::new("");
        let folder = downloaded(&rig.speech, "0.7.0", Kind::Cpu, "x");
        rig.state(json!({"active": "0.7.0", "previous": "built-in"}));
        damage(&folder);
        let status = rig.speech.status();
        assert_eq!(shown(&status), ("0.6.0".into(), "built-in".into(), Value::Null), "{label}");
        let problem = status["problem"].as_str().unwrap_or_default();
        assert!(problem.contains("0.7.0") && problem.contains("missing or damaged"), "{label}: {problem}");
    }
}

#[test]
fn a_damaged_state_file_falls_back_to_the_built_in_engine() {
    let rig = Rig::new("");
    downloaded(&rig.speech, "0.7.0", Kind::Cpu, "");
    for text in ["", "{", "[1]", "{\"active\": \"../../x\"}", "{\"active\": 7, \"previous\": false}"] {
        std::fs::create_dir_all(&rig.speech.root).unwrap();
        std::fs::write(rig.speech.root.join("state.json"), text).unwrap();
        assert_eq!(shown(&rig.speech.status()), ("0.6.0".into(), "built-in".into(), Value::Null), "{text}");
    }
}

#[test]
fn the_state_is_replaced_as_a_whole() {
    let rig = Rig::new("");
    let state = State {
        active: Slot::Downloaded(Version::parse("0.7.0").unwrap()),
        previous: Some(Slot::BuiltIn),
        graphics_card: true,
        problem: Some("A reason.".into()),
    };
    rig.speech.save(&state).unwrap();
    rig.speech.save(&state).unwrap();
    assert_eq!(rig.speech.load(), state);
    let names: Vec<_> = std::fs::read_dir(&rig.speech.root).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["state.json"]);
}

#[test]
fn an_engine_named_by_distill_transcribe_is_used_alone() {
    let mut rig = Rig::new("");
    rig.speech.fixed = true;
    downloaded(&rig.speech, "0.7.0", Kind::Cpu, "");
    rig.state(json!({"active": "0.7.0", "previous": "built-in", "graphics_card": true}));
    let status = rig.speech.status();
    assert_eq!(shown(&status), ("0.6.0".into(), "built-in".into(), Value::Null));
    assert_eq!(status["fixed"], true);
    assert_eq!(status["graphics_card"], false);
}
