//! Tests of the speech engine choice. The engine is a small program made from `testdata/speech_stub.rs`, and
//! GitHub is a server on this computer: no test uses the network.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

use super::*;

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
