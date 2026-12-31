//! The files of the videos of a piece (plan, section 3.7), and what is left of them after a crash.
//!
//! `<piece folder>\video\` holds only finished things: `script.json`, the clips, one MP4 for each format and `videos.json`,
//! which says what each MP4 is. An MP4 is made in the folder of its job and moves over by rename.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::page_edits;
use crate::video::{draw, map, music, script, sound, VideoError};

/// The unfinished pictures, in the folder of the job.
pub(super) const PICTURES: &str = "pictures.h264";

pub(super) const SOUND: &str = "sound.m4a";
/// Says that the video in the folder of the job is whole, and what goes to `videos.json` about it. It stays there after
/// the save: the row of the job is written later, and a job that ended between the two must not draw again.
const FINISHED: &str = "finished.json";
/// A new script that passed its check and does not yet replace the saved one, and the sign that it did.
const NEW_SCRIPT: &str = "new-script.json";
const REPLACED: &str = "script.done";
const OLD_VOICE: &str = "old-voice";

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

/// The saved source and the saved analysis of a piece, a page or a deck, without the parts that a person hid on the page.
/// They are only read.
pub(crate) fn records(folder: &Path) -> Result<(Value, Value), VideoError> {
    let read = || -> Option<(Value, Value)> {
        let mut source = read_json(&folder.join("source.json"))?;
        crate::models::normalize_transcript(&mut source).ok()?;
        let mut knowledge = read_json(&folder.join("knowledge.json"))?;
        crate::models::normalize_knowledge(&mut knowledge).ok()?;
        visible(folder, source, knowledge)
    };
    read().ok_or_else(|| VideoError::new("storage", "The saved records of this piece cannot be read, so no video can be made from it."))
}

/// The records as the page shows them. A deck and an older piece can have no presentation, and one without `page_edits`
/// hides nothing. One that is there but cannot be read could name hidden parts, so it gives `None`.
fn visible(folder: &Path, source: Value, mut knowledge: Value) -> Option<(Value, Value)> {
    let bytes = match std::fs::read(folder.join("presentation.json")) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some((source, knowledge)),
        read => read.ok()?,
    };
    let mut presentation: Value = serde_json::from_slice(&bytes).ok()?;
    if !presentation.as_object()?.contains_key(page_edits::EDITS) {
        return Some((source, knowledge));
    }
    page_edits::normalize_saved_presentation(&mut presentation).ok()?;
    // The visible details of a hidden idea stay on the page, but no list of the overview leads to them any more. So the
    // overview becomes the whole order in which a video takes the ideas, and the hidden ones then leave it.
    let order: Vec<Value> = script::in_order(&knowledge).iter().map(|unit| unit["id"].clone()).collect();
    knowledge["overview_ids"] = json!(order);
    let Some(mut shown) = page_edits::shown(&source, &knowledge, &presentation, None, false) else {
        return Some((source, knowledge));
    };
    // A title of the page's own is the title of the piece in the library. The source keeps its name here.
    shown.source["title"] = source["title"].clone();
    Some((shown.source, shown.knowledge))
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The saved script of a piece.
pub(crate) enum Saved {
    None,
    Good(Value),
    /// It is damaged, of another version, or no longer fits the saved analysis (slides were added). It is not used, and it
    /// is not replaced before a person asks for a new one.
    Outdated,
}

pub(crate) fn saved_script(folder: &Path, knowledge: &Value) -> Saved {
    let path = folder.join("video").join("script.json");
    if !path.exists() {
        return Saved::None;
    }
    read_json(&path).filter(|script| fits(script, knowledge)).map_or(Saved::Outdated, Saved::Good)
}

/// Whether a script is one that `script::write` could give for this analysis. Its last scene, the source, is the app's own
/// and not a part of what the check judges.
fn fits(script: &Value, knowledge: &Value) -> bool {
    let Some((last, told)) = script["scenes"].as_array().and_then(|scenes| scenes.split_last()) else { return false };
    let named = script["scenes"].as_array().is_some_and(|scenes| scenes.iter().all(|scene| scene["id"].is_string()));
    let answer = told
        .iter()
        .map(|scene| json!({"kind": scene["kind"], "unit_ids": scene["unit_ids"], "texts": scene["texts"], "say": scene["say"]}))
        .collect::<Vec<_>>();
    script["version"] == 1
        && script["language"] == knowledge["language"]
        && named
        && last["kind"] == "source"
        && script::check(map::catalogue(), &json!({ "scenes": answer }), knowledge).is_ok()
}

pub(super) fn save_script(folder: &Path, script: &Value) -> Result<(), VideoError> {
    own_folder(folder).and_then(|own| put(&own.join("script.json"), script)).map_err(|_| storage())
}

/// "Write a new script" of this job took place: from here on the saved script is the new one, also after a restart.
pub(super) fn replaced(work: &Path) -> bool {
    work.join(REPLACED).is_file()
}

/// The new script that this job wrote before it was stopped.
pub(super) fn new_script(work: &Path, knowledge: &Value) -> Option<Value> {
    read_json(&work.join(NEW_SCRIPT)).filter(|script| fits(script, knowledge))
}

pub(super) fn keep_new_script(work: &Path, script: &Value) -> Result<(), VideoError> {
    put(&work.join(NEW_SCRIPT), script).map_err(|_| storage())
}

/// Puts the new script in the place of the old one, whose videos and clips go. Every step can be done again, so a job that
/// stopped in the middle starts here once more. The sign comes last, and before the first clip of the new script.
pub(super) fn replace_script(folder: &Path, work: &Path, script: &Value) -> Result<(), VideoError> {
    let replace = || -> std::io::Result<()> {
        let own = own_folder(folder)?;
        for name in ["videos.json".to_string()].into_iter().chain(super::FORMATS.map(name)) {
            gone(std::fs::remove_file(own.join(name)))?;
        }
        gone(std::fs::remove_dir_all(work.join(OLD_VOICE)))?;
        gone(move_over(&own.join("voice"), &work.join(OLD_VOICE)))?;
        put(&own.join("script.json"), script)?;
        std::fs::write(work.join(REPLACED), b"")?;
        let _ = std::fs::remove_dir_all(work.join(OLD_VOICE));
        let _ = std::fs::remove_file(work.join(NEW_SCRIPT));
        Ok(())
    };
    replace().map_err(|_| storage())
}

fn gone(done: std::io::Result<()>) -> std::io::Result<()> {
    match done {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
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
            Err(error) if tries < 10 && error.kind() != std::io::ErrorKind::NotFound => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

/// Puts the finished video in its place, over an older one of the same format, and writes down what it is. A crash in
/// here is put right by `end_save` at the next run.
pub(super) fn save(folder: &Path, work: &Path, format: &str, entry: &Value) -> Result<(), VideoError> {
    let ready = || -> std::io::Result<()> {
        std::fs::OpenOptions::new().write(true).open(work.join(name(format)))?.sync_all()?;
        put(&work.join(FINISHED), &json!({"format": format, "entry": entry}))
    };
    ready().and_then(|()| place(folder, work, format, entry)).map_err(|_| storage())
}

fn place(folder: &Path, work: &Path, format: &str, entry: &Value) -> std::io::Result<()> {
    let own = own_folder(folder)?;
    gone(move_over(&work.join(name(format)), &own.join(name(format))))?;
    let mut videos = list(folder);
    if videos.get(format) != Some(entry) {
        videos.insert(format.to_string(), entry.clone());
        put(&own.join("videos.json"), &Value::Object(videos))?;
    }
    Ok(())
}

/// Ends the save of a job that stopped in it. False: there was none, and the video has to be made.
pub(super) fn end_save(folder: &Path, work: &Path) -> bool {
    let Some(finished) = read_json(&work.join(FINISHED)) else { return false };
    let (entry, format) = (&finished["entry"], finished["format"].as_str().unwrap_or_default());
    let whole = |folder: &Path| size(&folder.join(name(format))).is_some_and(|size| entry["bytes"] == json!(size));
    super::FORMATS.contains(&format) && (whole(work) || whole(&folder.join("video"))) && place(folder, work, format, entry).is_ok()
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

/// Takes the unfinished files out of the folder of a job. A new script stays: it was asked for once and is used when the
/// job goes on.
pub(crate) fn clear(work: &Path) {
    for ending in [""].into_iter().chain(sound::UNFINISHED) {
        let _ = std::fs::remove_file(work.join(format!("{SOUND}{ending}")));
    }
    let _ = std::fs::remove_file(work.join(music::WRITTEN));
    for drawn in [PICTURES.to_string()].into_iter().chain(super::FORMATS.map(name)) {
        let drawn = work.join(drawn);
        let _ = std::fs::remove_file(draw::part_of(&drawn));
        let _ = std::fs::remove_file(drawn);
    }
}

/// The same after a job that failed or was cancelled: its video will not be saved any more.
pub(crate) fn forget(work: &Path) {
    let _ = std::fs::remove_file(work.join(FINISHED));
    clear(work);
}

/// The piece was deleted while its video was made. What the job still wrote goes too.
pub(super) fn forget_piece(folder: &Path) {
    remove_folder(&folder.join("video"));
    let _ = std::fs::remove_dir(folder);
}

/// Removes a folder with all in it. When a piece is deleted while its video is made, the delete and the job that stops
/// clean up at the same moment, and a removal ends halfway when a file is gone or held; so it is tried again.
pub(crate) fn remove_folder(folder: &Path) {
    for _ in 0..20 {
        if !folder.exists() || std::fs::remove_dir_all(folder).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An engine that is killed cannot remove what it was writing: the drawing (T2) writes beside its results. The next run
    /// of the job takes all of that out, and nothing else.
    #[test]
    fn a_killed_engine_leaves_no_unfinished_file_behind() {
        let work = std::env::temp_dir().join(format!("distill clear 'Tiếng Việt' 100% {}", crate::random_hex(6)));
        std::fs::create_dir_all(&work).unwrap();
        let unfinished = [
            "pictures.h264", "pictures.h264.part", "sound.m4a", "sound.m4a.part", "sound.m4a.mix.part", "sound.m4a.bed.part", "music.part", "upright.mp4",
            "upright.mp4.part", "wide.mp4", "wide.mp4.part",
        ];
        let stay = ["another.part", "finished.json", "new-script.json"];
        for name in unfinished.iter().chain(&stay) {
            std::fs::write(work.join(name), b"x").unwrap();
        }
        clear(&work);
        let mut left: Vec<String> = std::fs::read_dir(&work).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        std::fs::remove_dir_all(&work).unwrap();
        assert_eq!(left, stay);
    }
}
