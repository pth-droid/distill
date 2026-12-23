//! The files of the videos of a piece (plan, section 3.7), and what is left of them after a crash.
//!
//! `<piece folder>\video\` holds only finished things: `script.json`, the clips, one MP4 for each format and `videos.json`,
//! which says what each MP4 is. An MP4 is made in the folder of its job and moves over by rename.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::video::{map, script, VideoError};

/// The unfinished pictures, in the folder of the job.
pub(super) const PICTURES: &str = "pictures.h264";

pub(super) const SOUND: &str = "sound.m4a";

pub(super) fn name(format: &str) -> String {
    format!("{format}.mp4")
}

pub(super) fn storage() -> VideoError {
    VideoError::new("storage", "The video could not be saved in the folder of this piece. Check the free space on the disk.")
}

pub(super) fn size(path: &Path) -> Option<u64> {
    path.metadata().ok().filter(|file| file.is_file() && file.len() > 0).map(|file| file.len())
}

/// The folder of a piece, when it is there.
pub(crate) fn piece_folder(storage: &Path, generation: &Value) -> Option<PathBuf> {
    let page = crate::share::deck_path(storage, generation).ok()?;
    page.parent().filter(|folder| folder.is_dir()).map(Path::to_path_buf)
}

/// The saved source and the saved analysis of a piece, a page or a deck. They are only read.
pub(crate) fn records(folder: &Path) -> Result<(Value, Value), VideoError> {
    let read = || -> Option<(Value, Value)> {
        let mut source = read_json(&folder.join("source.json"))?;
        crate::models::normalize_transcript(&mut source).ok()?;
        let mut knowledge = read_json(&folder.join("knowledge.json"))?;
        crate::models::normalize_knowledge(&mut knowledge).ok()?;
        Some((source, knowledge))
    };
    read().ok_or_else(|| VideoError::new("storage", "The saved records of this piece cannot be read, so no video can be made from it."))
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The saved script of a piece.
pub(crate) enum Saved {
    None,
    Good(Value),
}

pub(crate) fn saved_script(folder: &Path, _knowledge: &Value) -> Saved {
    read_json(&folder.join("video").join("script.json")).map_or(Saved::None, Saved::Good)
}

pub(super) fn save_script(folder: &Path, script: &Value) -> Result<(), VideoError> {
    own_folder(folder).and_then(|own| put(&own.join("script.json"), script)).map_err(|_| storage())
}

/// `<piece folder>\video`. The folder of the piece itself is never made: it is gone when the piece was deleted.
fn own_folder(folder: &Path) -> std::io::Result<PathBuf> {
    let own = folder.join("video");
    if !own.is_dir() {
        std::fs::create_dir(&own)?;
    }
    Ok(own)
}

/// Writes a file whole or not at all. A backup leaves out names that start so.
fn put(path: &Path, value: &Value) -> std::io::Result<()> {
    let part = path.with_file_name(format!(".writing-{}", path.file_name().unwrap_or_default().to_string_lossy()));
    let mut file = std::fs::File::create(&part)?;
    file.write_all(value.to_string().as_bytes())?;
    file.sync_all()?;
    drop(file);
    move_over(&part, path)
}

/// A rename that replaces the target. A virus scanner can hold a new file for a moment.
fn move_over(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(_) if tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

/// Puts the finished video in its place, over an older one of the same format, and writes down what it is.
pub(super) fn commit(folder: &Path, work: &Path, format: &str, entry: &Value) -> Result<(), VideoError> {
    let save = || -> std::io::Result<()> {
        let own = own_folder(folder)?;
        let made = work.join(name(format));
        std::fs::OpenOptions::new().write(true).open(&made)?.sync_all()?;
        move_over(&made, &own.join(name(format)))?;
        let mut videos = list(folder);
        videos.insert(format.to_string(), entry.clone());
        put(&own.join("videos.json"), &Value::Object(videos))
    };
    save().map_err(|_| storage())
}

fn list(folder: &Path) -> Map<String, Value> {
    match read_json(&folder.join("video").join("videos.json")) {
        Some(Value::Object(videos)) => videos,
        _ => Map::new(),
    }
}

/// The videos of a piece: each format whose file is there and is the one that `videos.json` describes.
pub(crate) fn videos(folder: &Path) -> Map<String, Value> {
    let there = |format: &str, entry: &Value| size(&folder.join("video").join(name(format))).is_some_and(|size| entry["bytes"] == json!(size));
    list(folder).into_iter().filter(|(format, entry)| super::FORMATS.contains(&format.as_str()) && there(format, entry)).collect()
}

/// Takes the unfinished files out of the folder of a job.
pub(crate) fn clear(work: &Path) {
    for file in [PICTURES.to_string(), SOUND.to_string()].into_iter().chain(super::FORMATS.map(name)) {
        let _ = std::fs::remove_file(work.join(file));
    }
}
