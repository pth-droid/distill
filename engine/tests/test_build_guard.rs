//! Process-level check of the test-build guard (change `small-fixes`, item D).
//!
//! An engine built with the `test-fixtures` feature must refuse to start unless `DISTILL_DATA_DIR` and
//! `DISTILL_CONFIG_DIR` both name existing folders. These tests start that very binary (Cargo builds it with the
//! feature for this test, see `required-features` in `Cargo.toml`).
//!
//! It must also refuse to start without `DISTILL_TEST_FIXTURES=1`, the switch of the test hooks (credentials in
//! memory, no AI call, no network): without it the engine would use the real credential store.
//!
//! Safety of the check itself: every start except the one that tests the missing switch gets
//! `DISTILL_TEST_FIXTURES=1`, and every start gets a `LOCALAPPDATA` that points into a fresh scratch folder. If the
//! guard were broken, the engine would fall back to a library inside that scratch folder, never to the owner's
//! library, and the test would end it. The start without the switch has both folder variables set to scratch
//! folders, so even a broken guard would write only there, and the worker is off, so no job runs and no
//! credential is read or written (a start only opens the library).

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A fresh folder in the system's temporary folder, deleted with the value.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Scratch {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let folder = std::env::temp_dir().join(format!("distill-build-guard-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(folder.join("localappdata")).unwrap();
        std::fs::create_dir_all(folder.join("ui")).unwrap();
        Scratch(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The folders that exist in the scratch folder, as names, to see that a refusal created nothing.
    fn entries_of(&self, name: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.path(name))
            .map(|list| list.flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for _ in 0..30 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// A started engine that is stopped when the value goes, whatever the test does.
struct Started(Child);

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The engine with the safe environment, the test switch on, and the given values of the two folder variables.
fn engine(scratch: &Scratch, data: Option<&Path>, config: Option<&Path>) -> Started {
    engine_with_switch(scratch, Some("1"), data, config)
}

/// The same with the given value of `DISTILL_TEST_FIXTURES` (`None` removes it).
fn engine_with_switch(scratch: &Scratch, switch: Option<&str>, data: Option<&Path>, config: Option<&Path>) -> Started {
    let mut command = Command::new(env!("CARGO_BIN_EXE_distill-engine"));
    command
        .args(["--port", "0", "--ui"])
        .arg(scratch.path("ui"))
        .env("LOCALAPPDATA", scratch.path("localappdata"))
        .env_remove("DISTILL_TEST_FIXTURES")
        .env_remove("DISTILL_WORKER")
        .env_remove("DISTILL_DATA_DIR")
        .env_remove("DISTILL_CONFIG_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(switch) = switch {
        command.env("DISTILL_TEST_FIXTURES", switch);
    }
    if let Some(data) = data {
        command.env("DISTILL_DATA_DIR", data);
    }
    if let Some(config) = config {
        command.env("DISTILL_CONFIG_DIR", config);
    }
    Started(command.spawn().expect("the engine starts as a process"))
}

/// What a refused start leaves: the exit code (None when it was still running after the time given) and its stderr.
fn outcome(started: &mut Started, wait: Duration) -> (Option<i32>, String) {
    let limit = Instant::now() + wait;
    let code = loop {
        match started.0.try_wait().unwrap() {
            Some(status) => break Some(status.code().unwrap_or(-1)),
            None if Instant::now() > limit => break None,
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let mut errors = String::new();
    if code.is_some() {
        if let Some(mut pipe) = started.0.stderr.take() {
            pipe.read_to_string(&mut errors).unwrap();
        }
    }
    (code, errors)
}

const WAIT: Duration = Duration::from_secs(20);

fn assert_refused(started: &mut Started, names: &[&str], not: &[&str]) -> String {
    let (code, errors) = outcome(started, WAIT);
    assert!(matches!(code, Some(status) if status != 0), "the engine must exit with an error, it ended with {code:?}; stderr: {errors}");
    assert!(errors.contains("refusing to start"), "{errors}");
    for name in names {
        assert!(errors.contains(name), "the message names {name}: {errors}");
    }
    for name in not {
        assert!(!errors.contains(name), "the message does not blame {name}: {errors}");
    }
    let mut out = String::new();
    if let Some(mut pipe) = started.0.stdout.take() {
        pipe.read_to_string(&mut out).unwrap();
    }
    assert!(!out.contains("READY"), "a refused engine never serves: {out}");
    errors
}

#[test]
fn without_the_two_folders_a_test_build_does_not_start_and_creates_nothing() {
    let scratch = Scratch::new("none");
    let mut started = engine(&scratch, None, None);
    assert_refused(&mut started, &["DISTILL_DATA_DIR is not set", "DISTILL_CONFIG_DIR is not set"], &[]);
    // Not even the fallback library or its config folder is made: nothing was opened or created.
    assert_eq!(scratch.entries_of("localappdata"), Vec::<String>::new());
}

#[test]
fn one_folder_is_not_enough() {
    let scratch = Scratch::new("one");
    std::fs::create_dir_all(scratch.path("library")).unwrap();
    std::fs::create_dir_all(scratch.path("config")).unwrap();
    let mut only_data = engine(&scratch, Some(&scratch.path("library")), None);
    assert_refused(&mut only_data, &["DISTILL_CONFIG_DIR is not set"], &["DISTILL_DATA_DIR is not"]);
    let mut only_config = engine(&scratch, None, Some(&scratch.path("config")));
    assert_refused(&mut only_config, &["DISTILL_DATA_DIR is not set"], &["DISTILL_CONFIG_DIR is not"]);
    assert_eq!(scratch.entries_of("localappdata"), Vec::<String>::new());
    assert_eq!(scratch.entries_of("library"), Vec::<String>::new(), "the library folder was not touched");
}

#[test]
fn a_folder_that_does_not_exist_is_not_made_for_the_test_build() {
    let scratch = Scratch::new("missing");
    std::fs::create_dir_all(scratch.path("config")).unwrap();
    let missing = scratch.path("library-not-made");
    let mut started = engine(&scratch, Some(&missing), Some(&scratch.path("config")));
    assert_refused(&mut started, &["DISTILL_DATA_DIR is not an existing folder"], &["DISTILL_CONFIG_DIR is not"]);
    assert!(!missing.exists(), "the guard made the folder");
    // A file is not a folder either.
    std::fs::write(scratch.path("a-file"), b"x").unwrap();
    let mut file = engine(&scratch, Some(&scratch.path("a-file")), Some(&scratch.path("config")));
    assert_refused(&mut file, &["DISTILL_DATA_DIR is not an existing folder"], &["DISTILL_CONFIG_DIR is not"]);
    assert_eq!(scratch.entries_of("localappdata"), Vec::<String>::new());
}

#[test]
fn without_the_test_switch_a_test_build_does_not_start_even_with_both_folders() {
    let scratch = Scratch::new("switch");
    std::fs::create_dir_all(scratch.path("library")).unwrap();
    std::fs::create_dir_all(scratch.path("config")).unwrap();
    for switch in [None, Some("0"), Some("")] {
        let mut started = engine_with_switch(&scratch, switch, Some(&scratch.path("library")), Some(&scratch.path("config")));
        assert_refused(&mut started, &["DISTILL_TEST_FIXTURES is not 1"], &["DISTILL_DATA_DIR is not", "DISTILL_CONFIG_DIR is not"]);
    }
    assert_eq!(scratch.entries_of("library"), Vec::<String>::new(), "the library folder was not touched");
    assert_eq!(scratch.entries_of("config"), Vec::<String>::new(), "the config folder was not touched");
    assert_eq!(scratch.entries_of("localappdata"), Vec::<String>::new());
}

#[test]
fn with_the_switch_and_both_folders_the_test_build_starts_on_them() {
    let scratch = Scratch::new("both");
    std::fs::create_dir_all(scratch.path("library")).unwrap();
    std::fs::create_dir_all(scratch.path("config")).unwrap();
    let mut started = engine(&scratch, Some(&scratch.path("library")), Some(&scratch.path("config")));
    // The first line of stdout is `READY <port>`; read it on a thread so that a hang is a failure, not a stall.
    let stdout = started.0.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut first = String::new();
        let _ = BufReader::new(stdout).read_line(&mut first);
        let _ = send.send(first);
    });
    let line = receive.recv_timeout(Duration::from_secs(60)).unwrap_or_default();
    assert!(line.starts_with("READY "), "the engine serves on the two folders: {line:?}");
    assert!(scratch.path("library").join("library.sqlite3").is_file(), "the library is the given folder");
    assert_eq!(scratch.entries_of("localappdata"), Vec::<String>::new(), "nothing was made at the fallback place");
}
