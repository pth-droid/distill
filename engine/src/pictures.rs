//! The pictures of a deck (change `ai-illustrations`, task I1): where they are kept, how they are checked,
//! and how they reach a page.
//!
//! A slide of a saved deck names a picture by its id only (`models::is_picture_id`, `pic-` and digits). The
//! picture is two files in the piece, beside the deck:
//!
//! ```text
//! jobs/<job>/pictures/pic-3.svg   an illustration (a drawing)      or   pic-3.jpg   a realistic picture
//! jobs/<job>/pictures/pic-3.json  its record: style, provider, model, instruction, time, cost
//! ```
//!
//! Safety. No file name comes from a model: the app picks the id. A picture is checked before it is stored
//! (`picture_check`) and again every time it is loaded, so a file put there by hand, or changed after it was
//! stored, is dropped and the slide is drawn without it. A picture goes into a page as a `data:` URI, only as
//! the source of an `img`: the reader's policy allows no other picture source, and an image loaded through
//! `img` runs no script and loads nothing else. A picture is never put into a page as markup. The record
//! holds no picture bytes and no key.
//!
//! Life. The editor's history keeps ids only (it holds whole copies of the plan, and an id is small). A
//! picture file stays while the current plan or any step of the history names it (`prune`, called when a deck
//! is saved); deleting the piece deletes the folder and with it every picture. A picture that nothing names,
//! such as one made for a slide that was then not changed, goes at the next save.
//!
//! Like the frames of a screen addition, the loaded pictures travel to the renderer on the source record under
//! `PICTURES_KEY`. The key is only ever in memory: nothing saves a record with it, and the renderer takes it
//! out of the data of the page.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::models::{is_picture_id, lecture_picture_ids};
use crate::picture_check::{check_jpeg, check_service_picture, check_svg, Fault, PictureFormat, MAX_SERVICE_PICTURE_BYTES, MAX_SVG_BYTES};
use crate::screen_frames::MAX_KEPT_FRAME_BYTES;

/// The folder of the pictures inside the piece.
pub const DIR: &str = "pictures";
/// The key under which the source record carries the loaded pictures while a page is drawn.
pub const PICTURES_KEY: &str = "slide_pictures";
/// Limits of the text of a record, which comes from the app, not from the picture.
const MAX_RECORD_BYTES: u64 = 16 * 1024;

/// The two styles. The names are the words of the saved record; the user sees "Ảnh minh họa" and
/// "Ảnh tả thực" ("Illustration" and "Realistic picture").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// A drawing, kept as checked SVG.
    Illustration,
    /// A picture like a photograph or a painting, kept as JPEG.
    Realistic,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Illustration => "illustration",
            Style::Realistic => "realistic",
        }
    }

    pub fn parse(name: &str) -> Option<Style> {
        match name {
            "illustration" => Some(Style::Illustration),
            "realistic" => Some(Style::Realistic),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Style::Illustration => "svg",
            Style::Realistic => "jpg",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Style::Illustration => "image/svg+xml",
            Style::Realistic => "image/jpeg",
        }
    }

    fn limit(self) -> usize {
        match self {
            Style::Illustration => MAX_SVG_BYTES,
            Style::Realistic => MAX_KEPT_FRAME_BYTES,
        }
    }
}

/// What the app knows about how a picture was made. Nothing of it comes from the picture.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    pub provider: String,
    pub model: String,
    /// The instruction the user gave, or the text the picture was made from.
    pub instruction: String,
    /// The time, ISO 8601.
    pub made_at: String,
    /// The price paid, in the owner's unit, or `None` when the picture cost no money or no price is known.
    pub cost: Option<f64>,
}

/// Why a picture is not stored. The text of an error never says more than this code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    /// The check refused the picture.
    Refused(Fault),
    /// The piece's folder could not be written.
    Disk,
}

impl StoreError {
    pub fn code(self) -> &'static str {
        match self {
            StoreError::Refused(fault) => fault.code(),
            StoreError::Disk => "disk",
        }
    }
}

/// A picture as a page carries it. `format` is the file format: `svg`, `png` or `jpg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub style: Style,
    pub format: &'static str,
    pub uri: String,
}

impl PictureFormat {
    /// The word of the saved record, and the extension of the file.
    fn extension(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Jpeg => "jpg",
        }
    }

    fn mime(self) -> &'static str {
        match self {
            PictureFormat::Png => "image/png",
            PictureFormat::Jpeg => "image/jpeg",
        }
    }

    fn parse(name: &str) -> Option<PictureFormat> {
        [PictureFormat::Png, PictureFormat::Jpeg].into_iter().find(|format| format.extension() == name)
    }
}

/// The check of a picture of one style.
pub fn check(style: Style, bytes: &[u8]) -> Result<(), Fault> {
    match style {
        Style::Illustration => check_svg(bytes).map(|_| ()),
        Style::Realistic => check_jpeg(bytes).map(|_| ()),
    }
}

fn folder(piece: &Path) -> PathBuf {
    piece.join(DIR)
}

fn file_path(piece: &Path, id: &str, extension: &str) -> Option<PathBuf> {
    is_picture_id(id).then(|| folder(piece).join(format!("{id}.{extension}")))
}

/// At most `limit` + 1 bytes of a file, so that a huge file is never read whole.
fn read_capped(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Writes a file whole or not at all: to a `.part` file first, then a rename.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let part = path.with_extension("part");
    std::fs::write(&part, bytes).map_err(|_| StoreError::Disk)?;
    std::fs::rename(&part, path).map_err(|_| {
        let _ = std::fs::remove_file(&part);
        StoreError::Disk
    })
}

fn clipped(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// The ids of the pictures in a piece's folder, whatever file of them is there.
fn stored_ids(piece: &Path) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for entry in std::fs::read_dir(folder(piece)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some((stem, _)) = name.split_once('.') {
            if is_picture_id(stem) {
                ids.insert(stem.to_string());
            }
        }
    }
    ids
}

/// Checks a picture and keeps it in the piece, with its record. Gives the id of the picture. Nothing is
/// stored for a picture that is refused. Two calls at the same time get two ids: the record file is the claim.
pub fn store(piece: &Path, style: Style, bytes: &[u8], meta: &Meta) -> Result<String, StoreError> {
    check(style, bytes).map_err(StoreError::Refused)?;
    store_checked(piece, style, style.extension(), None, bytes, meta)
}

/// Checks a picture that a service made (part B of change `local-sources-r2`: Codex, Gemini, an OpenAI-compatible
/// service) and keeps it in the piece, with its record. It is a PNG or a JPEG, in either style: the style is what was
/// asked for and the format is what came back, and the record holds both. The limits are those of
/// `picture_check::check_service_picture` (at most 10 MB, at least 256 pixels on each side). Nothing is stored for a
/// picture that is refused.
pub fn store_service_picture(piece: &Path, style: Style, bytes: &[u8], meta: &Meta) -> Result<String, StoreError> {
    let picture = check_service_picture(bytes).map_err(StoreError::Refused)?;
    store_checked(piece, style, picture.format.extension(), Some(picture.format), bytes, meta)
}

/// The store of a picture that passed its check. `format` is recorded only for a picture of a service: a record
/// without it is a picture of the first kind, whose file format follows from its style.
fn store_checked(piece: &Path, style: Style, extension: &str, format: Option<PictureFormat>, bytes: &[u8], meta: &Meta) -> Result<String, StoreError> {
    let dir = folder(piece);
    std::fs::create_dir_all(&dir).map_err(|_| StoreError::Disk)?;
    let mut number = stored_ids(piece)
        .iter()
        .filter_map(|id| id.strip_prefix("pic-")?.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let (id, record_path) = loop {
        let id = format!("pic-{number}");
        if !is_picture_id(&id) {
            return Err(StoreError::Disk);
        }
        let path = dir.join(format!("{id}.json"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => break (id, path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(_) => return Err(StoreError::Disk),
        }
    };
    let file = dir.join(format!("{id}.{extension}"));
    let mut record = json!({
        "id": id,
        "style": style.name(),
        "provider": clipped(&meta.provider, 80),
        "model": clipped(&meta.model, 120),
        "instruction": clipped(&meta.instruction, 2000),
        "made_at": clipped(&meta.made_at, 40),
        "cost": meta.cost.filter(|cost| cost.is_finite() && *cost >= 0.0),
    });
    if let Some(format) = format {
        record["format"] = json!(format.extension());
    }
    let written = write_whole(&file, bytes)
        .and_then(|_| write_whole(&record_path, record.to_string().as_bytes()));
    if let Err(error) = written {
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&record_path);
        return Err(error);
    }
    Ok(id)
}

/// The record of a picture, when it is there and says what the app writes: this id and a known style.
pub fn record(piece: &Path, id: &str) -> Option<Value> {
    let path = file_path(piece, id, "json")?;
    let bytes = read_capped(&path, MAX_RECORD_BYTES as usize)?;
    if bytes.len() as u64 > MAX_RECORD_BYTES {
        return None;
    }
    let record: Value = serde_json::from_slice(&bytes).ok()?;
    let own = record.get("id").and_then(Value::as_str) == Some(id);
    let style = record.get("style").and_then(Value::as_str).and_then(Style::parse);
    (own && style.is_some()).then_some(record)
}

/// The picture as a page carries it, or `None` when the piece has no usable picture of that id: no record, no
/// file, a file of the wrong kind or one that fails the check now.
pub fn load(piece: &Path, id: &str) -> Option<Loaded> {
    let record = record(piece, id)?;
    let style = Style::parse(record.get("style")?.as_str()?)?;
    if let Some(name) = record.get("format") {
        // A picture of a service: the file is the format that the record names, and it passes the check of a service
        // picture again, as the same format.
        let format = PictureFormat::parse(name.as_str()?)?;
        let bytes = read_capped(&file_path(piece, id, format.extension())?, MAX_SERVICE_PICTURE_BYTES)?;
        (check_service_picture(&bytes).ok()?.format == format).then_some(())?;
        return Some(Loaded { style, format: format.extension(), uri: format!("data:{};base64,{}", format.mime(), crate::renderer::base64(&bytes)) });
    }
    let bytes = read_capped(&file_path(piece, id, style.extension())?, style.limit())?;
    check(style, &bytes).ok()?;
    Some(Loaded { style, format: style.extension(), uri: format!("data:{};base64,{}", style.mime(), crate::renderer::base64(&bytes)) })
}

/// Puts the pictures that the slides of `lecture` name on the source record, for the renderer. Nothing is put
/// there when no slide names a usable picture, so a deck without pictures is drawn exactly as before. Call it
/// on a record that is about to be drawn and never on one that is about to be saved.
pub fn attach(source: &mut Value, piece: &Path, lecture: &Value) {
    let mut found = serde_json::Map::new();
    for id in lecture_picture_ids(lecture) {
        if let Some(loaded) = load(piece, &id) {
            found.insert(id, json!({"style": loaded.style.name(), "format": loaded.format, "uri": loaded.uri}));
        }
    }
    if found.is_empty() {
        return;
    }
    if let Some(map) = source.as_object_mut() {
        map.insert(PICTURES_KEY.into(), Value::Object(found));
    }
}

/// Every id that the plan, or a step of the history, names. The history is the saved `edit-history.json`
/// (`undo` and `redo`, each step holding a whole `lecture`).
pub fn named_ids(lecture: &Value, undo: &[Value], redo: &[Value]) -> BTreeSet<String> {
    let mut ids: BTreeSet<String> = lecture_picture_ids(lecture).into_iter().collect();
    for step in undo.iter().chain(redo) {
        if let Some(plan) = step.get("lecture") {
            ids.extend(lecture_picture_ids(plan));
        }
    }
    ids
}

/// How long a picture that no slide names yet is safe from `prune`. A picture is stored first and named by a
/// slide a moment later (the editor sets it as a step); a save of another edit in between must not delete it.
pub const FRESH: std::time::Duration = std::time::Duration::from_secs(600);

/// Deletes every file of the piece's pictures whose id is not in `keep` (a record, a picture, a partial file),
/// except a file written less than `fresh` ago, and the folder when nothing is left.
pub fn prune(piece: &Path, keep: &BTreeSet<String>, fresh: std::time::Duration) {
    let dir = folder(piece);
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let wanted = name.split_once('.').map_or(false, |(stem, _)| keep.contains(stem));
        // A file with no readable time, or one dated in the future, counts as new.
        let recent = !fresh.is_zero()
            && entry
                .metadata()
                .and_then(|data| data.modified())
                .map_or(true, |time| now.duration_since(time).map_or(true, |age| age < fresh));
        if !wanted && !recent {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let _ = std::fs::remove_dir(&dir);
}

/// Deletes every picture of a piece.
pub fn remove_all(piece: &Path) {
    let _ = std::fs::remove_dir_all(folder(piece));
}

#[cfg(test)]
mod tests;
