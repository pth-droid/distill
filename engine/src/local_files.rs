//! Local files read in place (change `local-sources`, spec 4a, decision L2 = B).
//!
//! A path may come from two places only, and the page can fake neither:
//! - the engine's own file picker (`POST /api/local-files/pick`), opened by the engine itself;
//! - a file dropped on the Distill window: the desktop shell gets its path from Windows and writes one line to
//!   the engine's private standard input, `LOCAL-FILE <id> <path>` (the page cannot reach that pipe).
//!
//! The engine keeps the path and gives the page only a handle: a random id, the file name, the size and the kind.
//! The page never sends a path; no route reads one from the page. A handle ends when its job is made, or after
//! one hour. The store is in memory: an engine restart forgets every handle.

use std::collections::HashMap;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};

use crate::formats::{self, Format};

/// A handle lives one hour (spec 4a point 1).
pub const LIFETIME: Duration = Duration::from_secs(3600);
/// The longest line accepted from the pipe; a longer one is dropped whole (Windows paths are far shorter).
const LONGEST_LINE: usize = 32 * 1024;
const PREFIX: &str = "LOCAL-FILE ";

pub const ENDED: &str = "This file choice has ended. Choose the file again.";
pub const CHANGED: &str = "The file was changed or moved. Choose it again.";
pub const DESKTOP_ONLY: &str = "Choosing a file this way works in the Distill window only.";

/// What the engine knows of a chosen file. `size` and `modified` are read when the file is chosen; the approval
/// step compares them again (spec 4a point 5).
#[derive(Debug, Clone)]
pub struct Chosen {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub format: Option<&'static Format>,
    made: Instant,
}

impl Chosen {
    /// Reads the size and the time of last change of a regular file. Only metadata is read here.
    pub fn of(path: PathBuf) -> Result<Self, &'static str> {
        let meta = std::fs::metadata(&path).map_err(|_| CHANGED)?;
        if !meta.is_file() {
            return Err(CHANGED);
        }
        let name = path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        let format = formats::of(&name);
        Ok(Self { size: meta.len(), modified: meta.modified().ok(), name, format, path, made: Instant::now() })
    }

    /// What the page may see: never the path.
    pub fn value(&self, id: &str) -> Value {
        json!({
            "id": id,
            "name": self.name,
            "size": self.size,
            "kind": self.format.map(|format| format.kind.as_str()),
            "route": self.format.map(|format| format.route.as_str()),
        })
    }
}

/// The record of the original that a job keeps in its folder (`local-source.json`), never in the job input
/// that the page reads.
pub fn record(chosen: &Chosen) -> Value {
    json!({
        "path": chosen.path.to_string_lossy(),
        "size": chosen.size,
        "modified_ns": chosen.modified.and_then(nanos),
    })
}

fn nanos(time: SystemTime) -> Option<u64> {
    time.duration_since(SystemTime::UNIX_EPOCH).ok().map(|value| value.as_nanos() as u64)
}

/// The change check before the one full read: the file is still there with the same size and time of last
/// change. Returns its path when unchanged.
pub fn unchanged(record: &Value) -> Result<PathBuf, &'static str> {
    let path = record.get("path").and_then(Value::as_str).map(PathBuf::from).ok_or(CHANGED)?;
    let meta = std::fs::metadata(&path).map_err(|_| CHANGED)?;
    let same_size = record.get("size").and_then(Value::as_u64) == Some(meta.len());
    let same_time = record.get("modified_ns").and_then(Value::as_u64) == meta.modified().ok().and_then(nanos);
    if meta.is_file() && same_size && same_time {
        Ok(path)
    } else {
        Err(CHANGED)
    }
}

pub const RECORD_FILE: &str = "local-source.json";

pub fn read_record(job_folder: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(job_folder.join(RECORD_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

#[derive(Default)]
struct Inner {
    chosen: HashMap<String, Chosen>,
    desktop: bool,
    picking: bool,
}

/// The handles of one engine.
#[derive(Clone, Default)]
pub struct Store(Arc<Mutex<Inner>>);

impl Store {
    /// The engine runs under the desktop shell (`--exit-on-stdin-close`): the picker and the handle routes work.
    pub fn set_desktop(&self, on: bool) {
        self.0.lock().unwrap().desktop = on;
    }

    pub fn desktop(&self) -> bool {
        self.0.lock().unwrap().desktop
    }

    /// Keeps a chosen file under the given id. An id already in use is not replaced.
    pub fn keep(&self, id: &str, chosen: Chosen) -> bool {
        let mut inner = self.0.lock().unwrap();
        inner.chosen.retain(|_, item| item.made.elapsed() < LIFETIME);
        if inner.chosen.contains_key(id) {
            return false;
        }
        inner.chosen.insert(id.to_string(), chosen);
        true
    }

    /// A copy of a live handle; an unknown or old one is `None` (an old one is removed).
    pub fn get(&self, id: &str) -> Option<Chosen> {
        let mut inner = self.0.lock().unwrap();
        inner.chosen.retain(|_, item| item.made.elapsed() < LIFETIME);
        inner.chosen.get(id).cloned()
    }

    /// Takes a live handle out: its job is being made. `put_back` returns it when the import is refused for a
    /// reason that is not the file.
    pub fn take(&self, id: &str) -> Option<Chosen> {
        let mut inner = self.0.lock().unwrap();
        inner.chosen.retain(|_, item| item.made.elapsed() < LIFETIME);
        inner.chosen.remove(id)
    }

    pub fn put_back(&self, id: &str, chosen: Chosen) {
        self.0.lock().unwrap().chosen.insert(id.to_string(), chosen);
    }

    /// Only one picker at a time. `false` when one is open.
    pub fn start_picking(&self) -> bool {
        let mut inner = self.0.lock().unwrap();
        if inner.picking {
            return false;
        }
        inner.picking = true;
        true
    }

    pub fn end_picking(&self) {
        self.0.lock().unwrap().picking = false;
    }

    /// Tests only: makes a handle older.
    #[cfg(test)]
    pub fn age(&self, id: &str, by: Duration) {
        if let Some(item) = self.0.lock().unwrap().chosen.get_mut(id) {
            item.made = Instant::now().checked_sub(by).unwrap_or(item.made);
        }
    }
}

/// Test builds only: the answer the next picker gives instead of opening a Windows dialog (`Some(None)` is
/// "cancelled"). Set by a cargo test, or by the browser-test route `POST /api/_test/next-pick`, which exists only
/// in a build with the `test-fixtures` feature and its switch on.
#[cfg(any(test, feature = "test-fixtures"))]
static TEST_PICK: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);

#[cfg(any(test, feature = "test-fixtures"))]
pub fn set_test_pick(answer: Option<PathBuf>) {
    *TEST_PICK.lock().unwrap() = Some(answer);
}

pub fn take_test_pick() -> Option<Option<PathBuf>> {
    #[cfg(any(test, feature = "test-fixtures"))]
    {
        #[cfg(feature = "test-fixtures")]
        if !cfg!(test) && !crate::test_hooks::enabled() {
            return None;
        }
        return TEST_PICK.lock().unwrap().take();
    }
    #[allow(unreachable_code)]
    None
}

/// A random 128-bit id, as 32 lower-case hex digits.
pub fn new_id() -> String {
    crate::random_hex(16)
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// One line of the pipe: `LOCAL-FILE <id> <path>`. Anything else is `None` (ignored and logged, never acted on).
pub fn parse_line(line: &str) -> Option<(String, PathBuf)> {
    let rest = line.trim_end_matches(['\r', '\n']).strip_prefix(PREFIX)?;
    let (id, path) = rest.split_once(' ')?;
    if !valid_id(id) || path.trim().is_empty() || path.contains('\0') {
        return None;
    }
    let path = PathBuf::from(path);
    path.is_absolute().then(|| (id.to_string(), path))
}

/// Reads the pipe until it ends. Each valid line keeps a handle; any other line is logged and ignored. Returns
/// when the input ends or fails, which asks the engine to stop (as before this change).
pub fn read_pipe(input: impl Read, store: &Store) {
    let mut reader = std::io::BufReader::new(input);
    let mut line = Vec::new();
    loop {
        line.clear();
        // Bounded read of one line: a line longer than the limit is skipped to its end.
        let mut too_long = false;
        loop {
            let buffer = match reader.fill_buf() {
                Ok(buffer) => buffer,
                Err(_) => return,
            };
            if buffer.is_empty() {
                return;
            }
            let (part, done) = match buffer.iter().position(|byte| *byte == b'\n') {
                Some(at) => (&buffer[..=at], true),
                None => (buffer, false),
            };
            let used = part.len();
            if !too_long {
                line.extend_from_slice(part);
                if line.len() > LONGEST_LINE {
                    too_long = true;
                    line.clear();
                }
            }
            reader.consume(used);
            if done {
                break;
            }
        }
        if too_long {
            eprintln!("local file pipe: a line longer than {LONGEST_LINE} bytes was ignored");
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        match parse_line(&text) {
            Some((id, path)) => match Chosen::of(path) {
                Ok(chosen) => {
                    if !store.keep(&id, chosen) {
                        eprintln!("local file pipe: an id already in use was ignored");
                    }
                }
                Err(_) => eprintln!("local file pipe: a dropped file could not be read and was ignored"),
            },
            None => {
                if !text.trim().is_empty() {
                    eprintln!("local file pipe: a line that is not LOCAL-FILE <id> <path> was ignored");
                }
            }
        }
    }
}

/// Size plus the SHA-256 of the first and the last 16 MB: the identity of a file read in place, for "already
/// in your library" (spec 4a point 6). Reads at most 32 MB, whatever the size of the file.
pub fn fingerprint(path: &Path, size: u64) -> std::io::Result<String> {
    use sha2::Digest as _;
    use std::io::{Seek, SeekFrom};
    const PART: u64 = 16 * 1024 * 1024;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    hasher.update(size.to_le_bytes());
    let mut take = |file: &mut std::fs::File, length: u64| -> std::io::Result<()> {
        let mut left = length;
        let mut buffer = vec![0u8; 1 << 20];
        while left > 0 {
            let want = left.min(buffer.len() as u64) as usize;
            let read = file.read(&mut buffer[..want])?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            left -= read as u64;
        }
        Ok(())
    };
    take(&mut file, PART.min(size))?;
    if size > PART {
        let tail = PART.min(size - PART);
        file.seek(SeekFrom::Start(size - tail))?;
        take(&mut file, tail)?;
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_file(name: &str, bytes: &[u8]) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("distill-local-files-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn a_pipe_line_names_an_id_and_an_absolute_path_and_nothing_else_is_taken() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            parse_line(&format!("LOCAL-FILE {id} C:\\Videos\\My talk.mkv\r\n")),
            Some((id.to_string(), PathBuf::from("C:\\Videos\\My talk.mkv")))
        );
        for line in [
            format!("LOCAL-FILE {id} relative\\talk.mkv"),
            format!("LOCAL-FILE {id} "),
            format!("LOCAL-FILE {} C:\\a.mkv", &id[..31]),
            format!("LOCAL-FILE {} C:\\a.mkv", id.to_uppercase()),
            format!("local-file {id} C:\\a.mkv"),
            format!("DELETE {id} C:\\a.mkv"),
            String::from("garbage"),
            String::new(),
        ] {
            assert_eq!(parse_line(&line), None, "{line}");
        }
    }

    #[test]
    fn the_pipe_keeps_valid_lines_ignores_the_rest_and_ends_with_its_input() {
        let file = scratch_file("talk.mkv", b"0123456789");
        let good = "0123456789abcdef0123456789abcdef";
        let other = "fedcba9876543210fedcba9876543210";
        let long = format!("LOCAL-FILE {other} C:\\{}\n", "x".repeat(LONGEST_LINE));
        let text = format!("hello\n{long}LOCAL-FILE {good} {}\nLOCAL-FILE {other} C:\\missing\\file.mkv\n", file.display());
        let store = Store::default();
        read_pipe(text.as_bytes(), &store);
        let chosen = store.get(good).expect("the valid line keeps a handle");
        assert_eq!((chosen.name.as_str(), chosen.size, chosen.format.map(|format| format.kind.as_str())), ("talk.mkv", 10, Some("video")));
        assert!(store.get(other).is_none(), "a long line and a missing file keep nothing");
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn a_handle_ends_after_one_hour_and_when_it_is_taken() {
        let file = scratch_file("a.wav", b"abc");
        let store = Store::default();
        let id = new_id();
        assert!(store.keep(&id, Chosen::of(file.clone()).unwrap()));
        store.age(&id, LIFETIME - Duration::from_secs(5));
        assert!(store.get(&id).is_some(), "59 minutes 55 seconds: still live");
        store.age(&id, LIFETIME + Duration::from_secs(1));
        assert!(store.get(&id).is_none(), "older than one hour: ended");
        let id = new_id();
        store.keep(&id, Chosen::of(file.clone()).unwrap());
        assert!(store.take(&id).is_some());
        assert!(store.take(&id).is_none(), "a used handle is gone");
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn the_change_check_sees_a_new_size_a_new_time_and_a_moved_file() {
        let file = scratch_file("a.wav", b"abcdef");
        let chosen = Chosen::of(file.clone()).unwrap();
        let saved = record(&chosen);
        assert_eq!(unchanged(&saved).unwrap(), file);
        std::fs::write(&file, b"abcdefg").unwrap();
        assert_eq!(unchanged(&saved), Err(CHANGED), "size changed");
        let same_size = record(&Chosen::of(file.clone()).unwrap());
        std::thread::sleep(Duration::from_millis(30));
        std::fs::write(&file, b"ABCDEFG").unwrap();
        let touched = std::fs::File::options().write(true).open(&file).unwrap();
        touched.set_modified(SystemTime::now() + Duration::from_secs(60)).unwrap();
        drop(touched);
        assert_eq!(unchanged(&same_size), Err(CHANGED), "same size, new time of last change");
        let moved = file.with_file_name("b.wav");
        std::fs::rename(&file, &moved).unwrap();
        assert_eq!(unchanged(&record(&Chosen::of(moved.clone()).unwrap())).unwrap(), moved);
        assert_eq!(unchanged(&same_size), Err(CHANGED), "moved away");
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn the_fingerprint_is_the_size_and_the_first_and_last_16_mb() {
        let mb = 1024 * 1024;
        let mut bytes = vec![7u8; 40 * mb];
        let path = scratch_file("big.bin", &bytes);
        let first = fingerprint(&path, bytes.len() as u64).unwrap();
        bytes[20 * mb] = 8; // in the middle: not read
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(fingerprint(&path, bytes.len() as u64).unwrap(), first, "the middle is not part of the identity");
        bytes[39 * mb] = 9; // in the last 16 MB
        std::fs::write(&path, &bytes).unwrap();
        assert_ne!(fingerprint(&path, bytes.len() as u64).unwrap(), first);
        let small = scratch_file("small.bin", b"abc");
        assert_ne!(fingerprint(&small, 3).unwrap(), fingerprint(&path, bytes.len() as u64).unwrap());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        let _ = std::fs::remove_dir_all(small.parent().unwrap());
    }
}
