//! The frames that prove a screen addition (change `video-analysis`, task F5).
//!
//! A picture reader repeats errors: it can lose a tone mark or read a digit wrongly, and the reader cannot
//! tell. So a piece keeps, beside each screen addition, the whole frame that the printed text was read from.
//! The owner sees the printed words next to the slide they came from and can see for himself.
//!
//! The life of a frame, from the cut to the delete:
//! 1. the screen step cuts it into a job-private temporary folder and has it read (`worker::screen_step`);
//! 2. a frame with an accepted reading stays there, held (`HeldFrames`), while the pipeline runs; every other file
//!    of that folder is deleted at once (the storyboard sheet, a frame that was not read as text);
//! 3. the pipeline builds the additions, and `keep` copies the frame of each KEPT addition into the piece
//!    (`jobs/<job>/screen/<screen id>.jpg`); every other held frame is deleted when `keep` ends;
//! 4. when no frame is held (a retry, or a new job that reuses paid readings), `keep` cuts only the seconds of
//!    the kept additions again. A cut is not a send: no picture goes to a provider again;
//! 5. deleting the piece deletes its folder and so its frames; any ending of the job other than a finished
//!    piece (failure, cancel, panic) deletes them too (`Guard`).
//!
//! Safety. A file name comes from the app's own screen id (`screen-123456`), never from a reading. A frame
//! is a JPEG of at most `MAX_WIDTH` x `MAX_HEIGHT` pixels and `MAX_KEPT_FRAME_BYTES` bytes, checked when it is
//! kept and again when it is loaded. The engine has no image library and takes none, so a frame is kept as it
//! was cut (FFmpeg cuts it at 1280x720); one that is over the limits is not kept, and its addition is shown
//! with a plain note that the original frame is not kept. A frame goes into the page of the piece as a `data:`
//! picture: the reader's policy allows no other picture source, and it makes the page one file that export and
//! the phone copy carry as it is. Nothing of a frame goes anywhere else.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::providers::Cancelled;
use crate::screen_fetch::{FetchError, ScreenTemp};
use crate::worker::screen_step::ToolsFactory;

/// The folder of the frames inside the piece.
pub const DIR: &str = "screen";
/// The key under which a record of the source carries its frames while a page is drawn. It is only ever in
/// memory: no record is saved with it, and the renderer takes it out of the data of the page.
pub const FRAMES_KEY: &str = "screen_frames";
/// The most bytes of one kept frame. A 1280x720 slide cut at FFmpeg's quality 2 is 60 to 300 KB.
pub const MAX_KEPT_FRAME_BYTES: usize = 512 * 1024;
/// The most pixels of a kept frame, as the cut makes them.
pub const MAX_WIDTH: u32 = 1280;
pub const MAX_HEIGHT: u32 = 720;
/// The most frames one piece keeps (the plan of the step has at most 40 moments an hour).
pub const MAX_KEPT_FRAMES: usize = 60;

/// Why a frame is not kept. The text of an error never says more than this code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Name,
    TooBig,
    NotJpeg,
    TooLarge,
    Disk,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Name => "name",
            Refusal::TooBig => "too_big",
            Refusal::NotJpeg => "not_jpeg",
            Refusal::TooLarge => "too_large",
            Refusal::Disk => "disk",
        }
    }
}

/// The size of a JPEG, read from its markers: the file starts with SOI, ends with EOI, and a frame header
/// (baseline, extended or progressive) comes before the scan. The check does not decode a picture.
pub fn jpeg_size(bytes: &[u8]) -> Result<(u32, u32), Refusal> {
    if bytes.len() > MAX_KEPT_FRAME_BYTES {
        return Err(Refusal::TooBig);
    }
    if bytes.len() < 4 || bytes[..2] != [0xFF, 0xD8] || bytes[bytes.len() - 2..] != [0xFF, 0xD9] {
        return Err(Refusal::NotJpeg);
    }
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            return Err(Refusal::NotJpeg);
        }
        let marker = bytes[at + 1];
        match marker {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD7 => at += 2,
            0xD8 | 0xD9 | 0xDA => return Err(Refusal::NotJpeg),
            _ => {
                let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
                if length < 2 || at + 2 + length > bytes.len() {
                    return Err(Refusal::NotJpeg);
                }
                if matches!(marker, 0xC0..=0xC2) {
                    if length < 8 || bytes[at + 4] != 8 {
                        return Err(Refusal::NotJpeg);
                    }
                    let height = u32::from(u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]));
                    let width = u32::from(u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]));
                    return if width == 0 || height == 0 || width > MAX_WIDTH || height > MAX_HEIGHT {
                        Err(Refusal::TooLarge)
                    } else {
                        Ok((width, height))
                    };
                }
                at += 2 + length;
            }
        }
    }
    Err(Refusal::NotJpeg)
}

/// The file of a frame inside a piece. The name is the app's screen id; anything else has no file.
pub fn frame_path(folder: &Path, screen_id: &str) -> Option<PathBuf> {
    crate::screen::is_screen_id(screen_id).then(|| folder.join(DIR).join(format!("{screen_id}.jpg")))
}

/// At most `MAX_KEPT_FRAME_BYTES` + 1 bytes of a file, so that a huge file is never read whole.
fn read_capped(path: &Path) -> Result<Vec<u8>, Refusal> {
    let file = std::fs::File::open(path).map_err(|_| Refusal::Disk)?;
    let mut bytes = Vec::new();
    file.take(MAX_KEPT_FRAME_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|_| Refusal::Disk)?;
    Ok(bytes)
}

/// Saves the bytes of a frame into the piece, after the checks.
pub fn keep_bytes(folder: &Path, screen_id: &str, bytes: &[u8]) -> Result<(), Refusal> {
    let path = frame_path(folder, screen_id).ok_or(Refusal::Name)?;
    jpeg_size(bytes)?;
    let dir = path.parent().ok_or(Refusal::Disk)?;
    std::fs::create_dir_all(dir).map_err(|_| Refusal::Disk)?;
    let part = path.with_extension("part");
    std::fs::write(&part, bytes).map_err(|_| Refusal::Disk)?;
    std::fs::rename(&part, &path).map_err(|_| {
        let _ = std::fs::remove_file(&part);
        Refusal::Disk
    })
}

/// Saves the file of a frame (a cut of the step, or a cut again) into the piece.
pub fn keep_file(folder: &Path, screen_id: &str, from: &Path) -> Result<(), Refusal> {
    frame_path(folder, screen_id).ok_or(Refusal::Name)?;
    keep_bytes(folder, screen_id, &read_capped(from)?)
}

/// The frame as the page carries it, or `None` when the piece has no usable frame of that id.
fn data_uri(folder: &Path, screen_id: &str) -> Option<String> {
    let bytes = read_capped(&frame_path(folder, screen_id)?).ok()?;
    jpeg_size(&bytes).ok()?;
    Some(format!("data:image/jpeg;base64,{}", crate::renderer::base64(&bytes)))
}

/// The screen ids of the additions of a knowledge record, each once, in the order of the additions.
pub fn cited(knowledge: &Value) -> Vec<String> {
    let mut seen = BTreeSet::new();
    knowledge
        .get("screen_additions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|addition| addition.get("screen_id").and_then(Value::as_str))
        .filter(|id| seen.insert(id.to_string()))
        .map(str::to_string)
        .collect()
}

/// The usable frames of a piece for these screen ids, as `data:` pictures.
pub fn load(folder: &Path, ids: &[String]) -> BTreeMap<String, String> {
    ids.iter().filter_map(|id| Some((id.clone(), data_uri(folder, id)?))).collect()
}

/// Puts the frames of the additions of `knowledge` on the source record, for the renderer. Nothing is put
/// there for a piece without additions, so such a piece is drawn exactly as before. Call it on a record that
/// is about to be drawn and never on one that is about to be saved.
pub fn attach(source: &mut Value, folder: &Path, knowledge: &Value) {
    let frames = load(folder, &cited(knowledge));
    if frames.is_empty() {
        return;
    }
    if let Some(map) = source.as_object_mut() {
        map.insert(FRAMES_KEY.into(), json!(frames));
    }
}

/// Deletes every frame of a piece.
pub fn remove_all(folder: &Path) {
    let _ = std::fs::remove_dir_all(folder.join(DIR));
}

/// Deletes the frames of the piece that are not in `keep`, and the folder when nothing is left.
fn prune(folder: &Path, keep: &BTreeSet<String>) {
    let dir = folder.join(DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let wanted = name.strip_suffix(".jpg").map_or(false, |id| keep.contains(id));
        if !wanted {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    if keep.is_empty() {
        let _ = std::fs::remove_dir(&dir);
    }
}

/// Deletes the frames of a piece when it is dropped, unless it was disarmed: the worker holds one from the
/// pipeline's start to the publish, so that a failure, a cancel or a panic leaves no frame behind.
pub struct Guard {
    folder: PathBuf,
    armed: bool,
}

impl Guard {
    pub fn new(folder: &Path) -> Self {
        Self { folder: folder.to_path_buf(), armed: true }
    }

    pub fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.armed {
            remove_all(&self.folder);
        }
    }
}

/// The frames that the step held: a temporary folder (deleted when this is dropped) and the file of each frame
/// whose reading was accepted. Every other file of the folder is deleted when it is made.
pub struct HeldFrames {
    /// Held only so that dropping it deletes the folder.
    #[allow(dead_code)]
    temp: ScreenTemp,
    paths: BTreeMap<String, PathBuf>,
}

impl HeldFrames {
    pub fn new(temp: ScreenTemp, paths: BTreeMap<String, PathBuf>) -> Self {
        let wanted: BTreeSet<&PathBuf> = paths.values().collect();
        if let Ok(entries) = std::fs::read_dir(temp.path()) {
            for entry in entries.flatten() {
                if !wanted.contains(&entry.path()) {
                    let _ = if entry.path().is_dir() { std::fs::remove_dir_all(entry.path()) } else { std::fs::remove_file(entry.path()) };
                }
            }
        }
        Self { temp, paths }
    }

    /// The temporary folder (a test looks whether it is gone).
    #[cfg(test)]
    pub fn folder(&self) -> &Path {
        self.temp.path()
    }
}

/// How to cut a frame again: the tools of the app, the video, and where a temporary folder goes.
#[derive(Clone)]
pub struct Fetch {
    pub tools: ToolsFactory,
    pub video_id: String,
    pub temp_parent: PathBuf,
}

/// What the screen step hands to the pipeline.
#[derive(Default)]
pub struct Frames {
    pub held: Option<HeldFrames>,
    pub fetch: Option<Fetch>,
}

/// What `keep` did, for the log and the tests.
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
    /// Frames now in the piece (kept before, or copied from the held ones, or cut again).
    pub saved: BTreeSet<String>,
    /// Cited frames that could not be kept: their additions are shown without a picture.
    pub without_picture: BTreeSet<String>,
    /// Seconds cut again because no frame was held for them.
    pub cut_again: Vec<f64>,
}

/// Saves the frame of every kept addition into the piece and deletes every other frame (the held ones, and
/// any earlier file of the piece that no addition cites). The additions are the stored ones.
pub async fn keep(frames: Frames, folder: &Path, additions: &[Value], cancelled: Option<&Cancelled>) -> Kept {
    let mut wanted: Vec<(String, f64)> = Vec::new();
    for addition in additions {
        let Some(id) = addition.get("screen_id").and_then(Value::as_str) else { continue };
        let second = addition.get("second").and_then(Value::as_f64).unwrap_or(0.0);
        if !wanted.iter().any(|(known, _)| known == id) && wanted.len() < MAX_KEPT_FRAMES {
            wanted.push((id.to_string(), second));
        }
    }
    let Frames { held, fetch } = frames;
    let mut kept = Kept::default();
    let mut missing: Vec<(String, f64)> = Vec::new();
    for (id, second) in &wanted {
        // A frame already in the piece (the same job ran its pipeline before) stays, if it is still good.
        if data_uri(folder, id).is_some() {
            kept.saved.insert(id.clone());
            continue;
        }
        let from = held.as_ref().and_then(|held| held.paths.get(id));
        match from.map(|path| keep_file(folder, id, path)) {
            Some(Ok(())) => {
                kept.saved.insert(id.clone());
            }
            Some(Err(refusal)) => {
                eprintln!("screen-frames: frame {id} is not kept: {}", refusal.code());
                kept.without_picture.insert(id.clone());
            }
            None => missing.push((id.clone(), *second)),
        }
    }
    // Every picture that no addition cites is deleted now, before anything is cut again.
    drop(held);
    if !missing.is_empty() {
        match fetch {
            Some(fetch) => cut_again(&fetch, folder, &missing, &mut kept, cancelled).await,
            None => kept.without_picture.extend(missing.into_iter().map(|(id, _)| id)),
        }
    }
    prune(folder, &kept.saved);
    kept
}

/// How often a cut that is running looks whether the job was cancelled (or the app is closing).
const CANCEL_POLL: Duration = Duration::from_millis(250);

/// Raises `flag` when the job is cancelled; stops looking when it is dropped.
struct CancelWatch(tokio::task::JoinHandle<()>);

impl Drop for CancelWatch {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn watch(cancelled: Cancelled, flag: Arc<AtomicBool>) -> CancelWatch {
    CancelWatch(tokio::spawn(async move {
        loop {
            tokio::time::sleep(CANCEL_POLL).await;
            if cancelled() {
                flag.store(true, Ordering::SeqCst);
                return;
            }
        }
    }))
}

/// Cuts only the seconds of the frames that are missing (a cut, not a send), and keeps what comes out. The
/// cut stops when the job is cancelled: the tool is told so, and nothing is kept.
async fn cut_again(fetch: &Fetch, folder: &Path, missing: &[(String, f64)], kept: &mut Kept, cancelled: Option<&Cancelled>) {
    let none = |kept: &mut Kept| kept.without_picture.extend(missing.iter().map(|(id, _)| id.clone()));
    if cancelled.is_some_and(|cancelled| cancelled()) {
        return none(kept);
    }
    let Ok(tools) = (fetch.tools)() else { return none(kept) };
    let Ok(temp) = ScreenTemp::create(&fetch.temp_parent) else { return none(kept) };
    let seconds: Vec<f64> = missing.iter().map(|(_, second)| *second).collect();
    let cancel = Arc::new(AtomicBool::new(false));
    let _watch = cancelled.map(|cancelled| watch(cancelled.clone(), cancel.clone()));
    let cut: Result<Vec<_>, FetchError> = tools.frames(&fetch.video_id, &seconds, &temp, &cancel).await;
    let Ok(cut) = cut else { return none(kept) };
    kept.cut_again = seconds;
    for (index, (id, _)) in missing.iter().enumerate() {
        match cut.get(index) {
            Some(Ok(frame)) => match keep_file(folder, id, &frame.path) {
                Ok(()) => {
                    kept.saved.insert(id.clone());
                }
                Err(refusal) => {
                    eprintln!("screen-frames: frame {id} is not kept: {}", refusal.code());
                    kept.without_picture.insert(id.clone());
                }
            },
            _ => {
                kept.without_picture.insert(id.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests;
