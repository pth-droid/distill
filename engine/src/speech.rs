//! The local speech engine: which copy of `transcribe-cli` runs, and the downloads that replace it
//! (change speech-engine-updates).
//!
//! The engine that ships with Distill is never changed. A newer one from the author is kept in
//! `<config>\tools\speech\<version>\cpu` (with the graphics card module in `...\gpu`), each a complete folder: a
//! copy of Distill's program and the libraries (D1). `state.json` there says which one is in use (D2).
//!
//! `install` changes those folders, `job` runs a transcription with them, `device` talks to the program, and
//! `routes` is what Settings asks.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

mod archive;
mod device;
mod install;
mod job;
pub mod model;
mod release;
pub mod routes;
#[cfg(test)]
pub(crate) mod tests;

pub use device::Device;
pub use job::{Engine, UNSUPPORTED_LANGUAGE};

/// The version of the speech engine that ships with this Distill (`tools/transcribe/build.ps1` builds it).
/// `package.ps1` refuses to package another version.
pub const BUILT_IN_VERSION: &str = "0.6.0";

/// What a complete folder holds, with the size of each file: written last, checked before each use.
const MANIFEST: &str = "installed.json";

/// A release of the speech engine, such as 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// Three numbers, with an optional leading `v` as in the author's tags.
    pub fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.strip_prefix('v').unwrap_or(text).split('.').map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| part.parse::<u32>().ok()).flatten()
        });
        let version = Self(numbers.next()??, numbers.next()??, numbers.next()??);
        numbers.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// One engine that a person can use: the one that came with Distill, or a downloaded one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    BuiltIn,
    Downloaded(Version),
}

impl Slot {
    fn read(value: &Value) -> Option<Self> {
        match value.as_str()? {
            "built-in" => Some(Self::BuiltIn),
            text => Version::parse(text).map(Self::Downloaded),
        }
    }

    fn write(self) -> Value {
        match self {
            Self::BuiltIn => json!("built-in"),
            Self::Downloaded(version) => json!(version.to_string()),
        }
    }
}

/// Which of the two folders of a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cpu,
    Gpu,
}

impl Kind {
    fn folder(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
        }
    }
}

/// `state.json`: the choice of the person and what last went wrong.
#[derive(Debug, Clone, PartialEq)]
struct State {
    active: Slot,
    previous: Option<Slot>,
    graphics_card: bool,
    problem: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self { active: Slot::BuiltIn, previous: None, graphics_card: false, problem: None }
    }
}

/// Where releases are asked for and downloaded from.
#[derive(Debug, Clone)]
struct Source {
    api: String,
    downloads: String,
}

impl Source {
    /// The author's releases on GitHub.
    fn author() -> Self {
        Self {
            api: "https://api.github.com/repos/handy-computer/transcribe.cpp/releases".into(),
            downloads: "https://github.com/handy-computer/transcribe.cpp/releases/download/".into(),
        }
    }
}

/// Keeps changes of the speech engine files and local transcriptions apart (AC-06).
#[derive(Default)]
struct Locks {
    /// A transcription reads; a change writes.
    files: tokio::sync::RwLock<()>,
    /// A change holds the files now: a refusal says so.
    changing: AtomicBool,
    /// Jobs that run at once may both write `state.json`.
    state: std::sync::Mutex<()>,
}

/// The speech engine on this computer.
pub struct Speech {
    /// `<config>\tools\speech`
    root: PathBuf,
    /// The program that came with Distill, or the one `DISTILL_TRANSCRIBE` names.
    built_in: Option<PathBuf>,
    built_in_version: Version,
    /// `DISTILL_TRANSCRIBE` is set: that program alone is used (D5).
    fixed: bool,
    /// The speech model, when it is on this computer: a new engine is then checked with it too.
    model: Option<PathBuf>,
    /// None: this build never uses the network (D6).
    source: Option<Source>,
    locks: Arc<Locks>,
}

/// The state as it works now.
struct Effective {
    state: State,
    /// Why a chosen download is not used.
    note: Option<String>,
}

impl Speech {
    /// The speech engine of this computer.
    pub fn current() -> Self {
        static LOCKS: std::sync::OnceLock<Arc<Locks>> = std::sync::OnceLock::new();
        Self {
            root: crate::app_config_dir().join("tools").join("speech"),
            built_in: crate::audio::engine_path(),
            built_in_version: Version::parse(BUILT_IN_VERSION).expect("three numbers"),
            fixed: std::env::var_os("DISTILL_TRANSCRIBE").is_some_and(|path| Path::new(&path).is_file()),
            model: crate::audio::LOCAL_MODELS
                .into_iter()
                .find(|model| crate::audio::model_ready(model))
                .map(crate::audio::model_path),
            // Test builds never use the network (D6).
            source: (!cfg!(any(test, feature = "test-fixtures"))).then(Source::author),
            locks: LOCKS.get_or_init(Default::default).clone(),
        }
    }

    fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }

    /// The saved state. A missing or damaged file is the start state: the engine that came with Distill (AC-07).
    fn load(&self) -> State {
        let value: Value = std::fs::read_to_string(self.state_file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        State {
            active: Slot::read(&value["active"]).unwrap_or(Slot::BuiltIn),
            previous: Slot::read(&value["previous"]),
            graphics_card: value["graphics_card"].as_bool().unwrap_or(false),
            problem: value["problem"].as_str().map(str::to_string),
        }
    }

    /// Written beside the old file and renamed over it, so a stop half way leaves one whole state (D2).
    fn save(&self, state: &State) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let value = json!({
            "active": state.active.write(),
            "previous": state.previous.map(Slot::write),
            "graphics_card": state.graphics_card,
            "problem": state.problem,
        });
        let temporary = self.root.join("state.json.tmp");
        std::fs::write(&temporary, value.to_string())?;
        std::fs::rename(&temporary, self.state_file())
    }

    /// Held around a read and write of `state.json`.
    fn lock_state(&self) -> std::sync::MutexGuard<'_, ()> {
        self.locks.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Saves whether the graphics card is used and, when it was turned off for a reason, the reason.
    fn save_card(&self, on: bool, reason: Option<&str>) -> std::io::Result<()> {
        let _state = self.lock_state();
        let mut state = self.load();
        state.graphics_card = on;
        if on || reason.is_some() {
            state.problem = reason.map(str::to_string);
        }
        self.save(&state)
    }

    fn folder(&self, version: Version, kind: Kind) -> PathBuf {
        self.root.join(version.to_string()).join(kind.folder())
    }

    /// The name of the program in every engine folder.
    fn program(&self) -> OsString {
        self.built_in
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_os_string())
            .unwrap_or_else(|| "transcribe-cli.exe".into())
    }

    /// The version that a slot stands for.
    fn version_of(&self, slot: Slot) -> Version {
        match slot {
            Slot::BuiltIn => self.built_in_version,
            Slot::Downloaded(version) => version,
        }
    }

    /// The folder holds every file it was installed with, each with its size.
    fn complete(&self, folder: &Path) -> bool {
        let manifest: Value = std::fs::read_to_string(folder.join(MANIFEST))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        let Some(files) = manifest["files"].as_object() else {
            return false;
        };
        files.contains_key(&self.program().to_string_lossy().to_string())
            && files.contains_key("transcribe.dll")
            && files.iter().all(|(name, size)| {
                std::fs::metadata(folder.join(name)).is_ok_and(|file| file.is_file() && Some(file.len()) == size.as_u64())
            })
    }

    /// A download counts when it is newer than Distill's own engine (AC-07) and whole.
    fn usable(&self, slot: Slot) -> bool {
        match slot {
            Slot::BuiltIn => true,
            Slot::Downloaded(version) => version > self.built_in_version && self.complete(&self.folder(version, Kind::Cpu)),
        }
    }

    /// The state as it works now: a download that does not count is left out.
    fn effective(&self) -> Effective {
        if self.fixed {
            return Effective { state: State::default(), note: None };
        }
        let saved = self.load();
        let active = if self.usable(saved.active) { saved.active } else { Slot::BuiltIn };
        let previous = saved.previous.filter(|slot| *slot != active && self.usable(*slot));
        let note = match saved.active {
            Slot::Downloaded(version) if version > self.built_in_version && active == Slot::BuiltIn => Some(format!(
                "The downloaded speech engine {version} is missing or damaged, so Distill uses version {}.",
                self.built_in_version
            )),
            _ => None,
        };
        Effective { state: State { active, previous, ..saved }, note }
    }

    /// What Settings shows (AC-01). Nothing here asks the network.
    pub fn status(&self) -> Value {
        let Effective { state, note } = self.effective();
        json!({
            "installed": self.built_in.is_some(),
            "version": self.version_of(state.active).to_string(),
            "source": if state.active == Slot::BuiltIn { "built-in" } else { "downloaded" },
            "previous": state.previous.map(|slot| self.version_of(slot).to_string()),
            "graphics_card": state.graphics_card,
            "problem": note.or(state.problem),
            "fixed": self.fixed,
            "changing": self.locks.changing.load(Ordering::SeqCst),
        })
    }
}

/// The answer to `distill-engine --speech-version`, which `package.ps1` asks for.
fn version_answer(mut args: impl Iterator<Item = String>) -> Option<&'static str> {
    args.any(|arg| arg == "--speech-version").then_some(BUILT_IN_VERSION)
}

/// A one-shot: prints the version and ends, before a folder or a database is touched.
pub fn print_version_if_requested() {
    if let Some(version) = version_answer(std::env::args().skip(1)) {
        println!("{version}");
        std::process::exit(0);
    }
}
