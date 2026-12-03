//! Small helpers: command-line flags, waiting for a condition, the temporary work folder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use crate::Outcome;

/// Parsed `--name value` options and `--switch` flags. Anything else is an error, so a typo is not ignored.
pub struct Flags {
    values: HashMap<String, String>,
    switches: Vec<String>,
}

impl Flags {
    /// `valued` are the options that take a value, `switches` the ones that do not.
    pub fn parse(args: impl Iterator<Item = String>, valued: &[&str], switches: &[&str]) -> Outcome<Flags> {
        let mut flags = Flags { values: HashMap::new(), switches: Vec::new() };
        let mut args = args;
        while let Some(arg) = args.next() {
            let name = arg.strip_prefix("--").unwrap_or("");
            if valued.contains(&name) {
                let value = args.next().ok_or(format!("--{name} needs a value"))?;
                flags.values.insert(name.to_string(), value);
            } else if switches.contains(&name) {
                flags.switches.push(name.to_string());
            } else {
                return Err(format!("unknown argument {arg}"));
            }
        }
        Ok(flags)
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn required_path(&self, name: &str) -> Outcome<PathBuf> {
        self.value(name).map(PathBuf::from).ok_or(format!("--{name} is required"))
    }

    pub fn switch(&self, name: &str) -> bool {
        self.switches.iter().any(|set| set == name)
    }

    /// A whole number option with a default, e.g. `--lease-wait 150`.
    pub fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> Outcome<T> {
        match self.value(name) {
            None => Ok(default),
            Some(text) => text.parse().map_err(|_| format!("--{name} must be a number, not {text}")),
        }
    }
}

/// The repository's `ui/` folder as it was when this program was built. The engine serves the page from it.
pub fn default_ui_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap_or(Path::new(".")).join("ui")
}

/// Calls `check` every quarter second until it gives a value; an error from it ends the wait at once.
pub fn wait_for<T>(what: &str, seconds: u64, mut check: impl FnMut() -> Outcome<Option<T>>) -> Outcome<T> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(value) = check()? {
            return Ok(value);
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out: {what}"));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Waits for a child to exit. Returns false when it was still running after `limit`.
pub fn wait_timeout(child: &mut Child, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A new empty folder under the system temp folder, e.g. `distill-lifecycle-1234-5678`.
pub fn work_folder(prefix: &str) -> Outcome<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or(0);
    let folder = std::env::temp_dir().join(format!("{prefix}{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    Ok(folder)
}

/// Removes a work folder. A tool that was only just stopped can still hold a file for a moment, so it retries.
pub fn remove_folder(folder: &Path) {
    for _ in 0..20 {
        if std::fs::remove_dir_all(folder).is_ok() || !folder.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    eprintln!("note: could not remove {}", folder.display());
}

/// Python's spelling of a three-state result, so the result lines read the same as they always did.
pub fn py_bool(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "True",
        Some(false) => "False",
        None => "None",
    }
}

/// A file built next to the running program (cargo builds every binary of the crate into one folder).
pub fn sibling(name: &str) -> Outcome<PathBuf> {
    let beside = std::env::current_exe().map_err(|error| error.to_string())?.with_file_name(name);
    if beside.is_file() {
        Ok(beside)
    } else {
        Err(format!("{} is missing; build the whole crate or name the file with --stub", beside.display()))
    }
}

/// An absolute version of a path the person typed, so a program started in another folder still finds it.
pub fn absolute(path: &Path) -> Outcome<PathBuf> {
    std::path::absolute(path).map_err(|error| format!("bad path {}: {error}", path.display()))
}

/// Fails early, with the option's name, when a program to test is missing or the ui folder has no page.
pub fn require_files(files: &[(&str, &Path)], ui: &Path) -> Outcome<()> {
    for (option, path) in files {
        if !path.is_file() {
            return Err(format!("{option} {} is not a file", path.display()));
        }
    }
    if !ui.join("index.html").is_file() {
        return Err(format!("{} has no index.html; pass --ui <the repository's ui folder>", ui.display()));
    }
    Ok(())
}
