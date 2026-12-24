//! The clips of a piece on the disk, and the marks that say what the app knows of a paid call (plan, section 3.5).
//!
//! The files of one clip, all with the same name:
//! - `.wav` the clip, and `.json` its record, which is written first.
//! - `.sent` a request went out, and nothing is known of its end. It is on the disk before the request, and it goes when
//!   the service refused, when the clip is in place, or when `.bad` is.
//! - `.bad` the service answered, and the answer cannot be used.
//!
//! So whatever moment the app ends at, a file is left that says "this may be paid for", and only a clip with none of these
//! files counts as never asked for. A clip file that is damaged, or gone while its record is there, was paid for too.
//!
//! Both marks hold the id of the "Try again" that led to the call, or none. A press opens the marks of the calls before it,
//! and never the mark of its own call.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::Service;

/// What the disk says of a clip that is not there or not good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Past {
    NeverAsked,
    /// A request went out and its end is not known.
    Unknown,
    /// It was paid for, and what is there cannot be used.
    Bad,
}

/// The files of one clip.
pub struct Files {
    folder: PathBuf,
    name: String,
}

impl Files {
    /// The name is the hash of the words, the voice and the language, each with its length before it, so that no two sets
    /// give the same input. The name of a clip of Gemini has no service in it: it is the one from before there was a choice.
    pub fn new(folder: &Path, service: Service, words: &str, voice: &str, language: &str) -> Self {
        let mut hash = Sha256::new();
        for part in [words, voice, language] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
        if service != Service::Gemini {
            hash.update((service.id().len() as u64).to_le_bytes());
            hash.update(service.id().as_bytes());
        }
        let name = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        Self { folder: folder.to_path_buf(), name }
    }

    fn with(&self, end: &str) -> PathBuf {
        self.folder.join(format!("{}.{end}", self.name))
    }

    pub fn wav(&self) -> PathBuf {
        self.with("wav")
    }

    /// What is known of the calls before this one, for a clip that `wav` does not give. `press` is the id of the "Try
    /// again" that asks now: it opens every mark but its own.
    pub fn past(&self, press: Option<&str>) -> Past {
        let closed = |end: &str| {
            let path = self.with(end);
            // A mark that cannot be read is a mark: only a person may pass it.
            present(&path) && press.map_or(true, |press| held_press(&path).as_deref() == Some(press))
        };
        if closed("sent") {
            Past::Unknown
        } else if closed("bad") || (press.is_none() && (present(&self.wav()) || present(&self.with("json")))) {
            Past::Bad
        } else {
            Past::NeverAsked
        }
    }

    /// Puts the mark on the disk, just before the request. An older mark was opened by `past`. The file must be new, so of
    /// two runs at the same moment only one gets it.
    pub fn mark_sent(&self, press: Option<&str>) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        let path = self.with("sent");
        if press.is_some() && present(&path) {
            std::fs::remove_file(&path)?;
        }
        let mut file = std::fs::File::create_new(&path)?;
        file.write_all(mark(press).as_bytes())?;
        file.sync_all()
    }

    /// The service refused, or nothing was sent: the call was not paid for.
    pub fn not_paid(&self) {
        // A mark that stays by mistake only makes the app ask the person.
        let _ = std::fs::remove_file(self.with("sent"));
    }

    /// The answer cannot be used. When this cannot be written, the mark of the request stays and says enough.
    pub fn mark_bad(&self, press: Option<&str>) {
        if self.put("bad", mark(press).as_bytes()).is_ok() {
            self.not_paid();
        }
    }

    /// Saves the record, then the clip, and then takes the marks away. After a failure the mark of the request stays.
    pub fn save(&self, wav: &[u8], record: &str) -> std::io::Result<()> {
        self.put("json", record.as_bytes())?;
        self.put("wav", wav)?;
        self.forget_marks();
        Ok(())
    }

    /// The clip is there and good, so no mark has anything to say.
    pub fn forget_marks(&self) {
        for end in ["bad", "sent"] {
            let _ = std::fs::remove_file(self.with(end));
        }
    }

    /// Writes a file whole or not at all.
    fn put(&self, end: &str, bytes: &[u8]) -> std::io::Result<()> {
        let part = self.with(&format!("{end}.part"));
        let mut file = std::fs::File::create(&part)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&part, self.with(end))
    }
}

/// When the disk does not say, the file counts as there: that way nothing is paid for twice.
fn present(path: &Path) -> bool {
    path.try_exists().unwrap_or(true)
}

fn mark(press: Option<&str>) -> String {
    json!({"press": press, "made_at": crate::utcnow()}).to_string()
}

fn held_press(path: &Path) -> Option<String> {
    serde_json::from_slice::<Value>(&std::fs::read(path).ok()?).ok()?["press"].as_str().map(str::to_string)
}
