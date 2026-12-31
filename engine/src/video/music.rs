//! The background music of a video: the tracks that come with the app, and the one file that a person chose.
//! The sources and licences of the tracks are in `engine/assets/music/README.md`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::VideoError;

/// The id that asks the app to pick the track by the mood of the script.
pub(crate) const AUTO: &str = "auto";
/// The moods that the writer of a script can name, and the tracks of each. What each mood is for stands in the
/// summary-video skill. The first one is taken when a script names no mood, so it is the calm one.
pub(crate) const MOODS: [(&str, &[&str]); 5] = [
    ("serious", &["easy-lemon"]),
    ("explain", &["wallpaper", "local-forecast"]),
    ("curious", &["sneaky-snitch"]),
    ("upbeat", &["carefree"]),
    ("funny", &["monkeys-spinning-monkeys", "fluffing-a-duck"]),
];
/// The id of the file that the person chose.
pub(crate) const OWN: &str = "own";
/// The largest file of a person. The guard of the engine takes no larger request (`local_check`).
pub(crate) const MOST_BYTES: usize = 20 * 1024 * 1024;

/// What a track with a licence that asks for its author says: `short` on the end card of the video, `full` in the
/// description where the video is posted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Credit {
    pub short: &'static str,
    pub full: &'static str,
}

struct Track {
    id: &'static str,
    name: &'static str,
    bytes: &'static [u8],
    credit: Option<Credit>,
}

/// A track of Kevin MacLeod (CC BY 4.0), with the credit in the words that his site asks for.
macro_rules! track {
    ($id:literal, $name:literal) => {
        Track {
            id: $id,
            name: $name,
            bytes: include_bytes!(concat!("../../assets/music/", $id, ".mp3")),
            credit: Some(Credit {
                short: "Kevin MacLeod (CC BY 4.0)",
                full: concat!(
                    "\"", $name, "\" Kevin MacLeod (incompetech.com)\n",
                    "Licensed under Creative Commons: By Attribution 4.0 License\n",
                    "http://creativecommons.org/licenses/by/4.0/"
                ),
            }),
        }
    };
}

/// The first one is the choice that the screen starts with.
const TRACKS: &[Track] = &[
    track!("carefree", "Carefree"),
    track!("local-forecast", "Local Forecast"),
    track!("wallpaper", "Wallpaper"),
    track!("sneaky-snitch", "Sneaky Snitch"),
    track!("monkeys-spinning-monkeys", "Monkeys Spinning Monkeys"),
    track!("fluffing-a-duck", "Fluffing a Duck"),
    track!("easy-lemon", "Easy Lemon"),
];

/// The kinds of file that a person can choose: the ending of the stored file and the reader of FFmpeg for it.
const KINDS: [(&str, &str); 5] = [("mp3", "mp3"), ("m4a", "mov"), ("wav", "wav"), ("ogg", "ogg"), ("flac", "flac")];

/// The music of one video.
pub(crate) struct Chosen {
    pub id: &'static str,
    pub name: String,
    pub credit: Option<Credit>,
    /// The app picked it, by the mood of the script.
    auto: bool,
    source: Source,
}

enum Source {
    Track(&'static [u8]),
    File(PathBuf, &'static str),
}

impl Chosen {
    /// The file to read and the reader for it. A track of the app is written to `work` first.
    pub(crate) fn file(&self, work: &Path) -> Result<(PathBuf, &'static str), VideoError> {
        match &self.source {
            Source::Track(bytes) => {
                let path = work.join(WRITTEN);
                std::fs::write(&path, bytes).map_err(|_| storage())?;
                Ok((path, "mp3"))
            }
            Source::File(path, reader) => Ok((path.clone(), reader)),
        }
    }

    /// What is saved of the music with the video.
    pub(crate) fn saved(&self) -> Value {
        let mut saved = json!({"id": self.id, "name": self.name, "credit": self.credit.map(|credit| credit.full)});
        if self.auto {
            saved["auto"] = json!(true);
        }
        saved
    }
}

/// The name of a track of the app where a job writes it. The job removes it (`job::files::clear`).
pub(crate) const WRITTEN: &str = "music.part";

/// The track that fits a video of this mood; an unknown or missing mood gets the calm one. The tracks of one mood take
/// turns by piece, so another video of the same piece keeps its track.
pub(crate) fn auto(mood: &str, piece: &str) -> Result<Chosen, VideoError> {
    let tracks = MOODS.iter().find(|(name, _)| *name == mood).unwrap_or(&MOODS[0]).1;
    let turn = piece.bytes().fold(0usize, |sum, byte| sum + byte as usize);
    let mut chosen = chosen(tracks[turn % tracks.len()])?;
    chosen.auto = true;
    Ok(chosen)
}

/// The music with this id. `music_missing`: there is none, for example the person's file is gone.
pub(crate) fn chosen(id: &str) -> Result<Chosen, VideoError> {
    chosen_in(&folder(), id)
}

fn chosen_in(folder: &Path, id: &str) -> Result<Chosen, VideoError> {
    let missing = || VideoError::new("music_missing", "The chosen music is not there any more. Choose the music again.");
    if id == OWN {
        let (name, path, reader) = own_in(folder).ok_or_else(missing)?;
        return Ok(Chosen { id: OWN, name, credit: None, auto: false, source: Source::File(path, reader) });
    }
    let track = TRACKS.iter().find(|track| track.id == id).ok_or_else(missing)?;
    Ok(Chosen { id: track.id, name: track.name.to_string(), credit: track.credit, auto: false, source: Source::Track(track.bytes) })
}

/// Whether a request can name this id.
pub(crate) fn known(id: &str) -> bool {
    id == AUTO || id == OWN || TRACKS.iter().any(|track| track.id == id)
}

/// The tracks and the person's file, for the screen.
pub(crate) fn list() -> Value {
    list_in(&folder())
}

fn list_in(folder: &Path) -> Value {
    let tracks: Vec<Value> = TRACKS
        .iter()
        .map(|track| json!({"id": track.id, "name": track.name, "credit": track.credit.map(|credit| credit.full)}))
        .collect();
    json!({"tracks": tracks, "own": own_in(folder).map(|(name, ..)| json!({"name": name}))})
}

/// Keeps the file of a person in place of the one before. `name` is the name that the file had.
pub(crate) fn keep(name: &str, bytes: &[u8]) -> Result<Value, VideoError> {
    keep_in(&folder(), name, bytes)?;
    Ok(list())
}

fn keep_in(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), VideoError> {
    let ending = ending(bytes).ok_or_else(|| VideoError::new("music_bad", "Choose an MP3, M4A, WAV, OGG or FLAC file."))?;
    std::fs::create_dir_all(folder).map_err(|_| storage())?;
    let new = folder.join("own.new");
    std::fs::write(&new, bytes).map_err(|_| storage())?;
    for (old, _) in KINDS {
        let _ = std::fs::remove_file(folder.join(format!("own.{old}")));
    }
    std::fs::rename(&new, folder.join(format!("own.{ending}"))).map_err(|_| storage())?;
    // Only the name of the file, not a folder of the computer that it came from.
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control()).take(120).collect();
    std::fs::write(folder.join("own.json"), json!({"name": name, "file": format!("own.{ending}")}).to_string()).map_err(|_| storage())
}

/// The name, path and reader of the person's file.
fn own_in(folder: &Path) -> Option<(String, PathBuf, &'static str)> {
    let record: Value = serde_json::from_slice(&std::fs::read(folder.join("own.json")).ok()?).ok()?;
    let file = record["file"].as_str()?;
    let (ending, reader) = *KINDS.iter().find(|(ending, _)| file == format!("own.{ending}"))?;
    let path = folder.join(format!("own.{ending}"));
    path.is_file().then(|| (record["name"].as_str().unwrap_or(file).to_string(), path, reader))
}

/// The kind of an audio file, by its first bytes: the name of a file does not say what is in it.
fn ending(bytes: &[u8]) -> Option<&'static str> {
    let at = |start: usize, sign: &[u8]| bytes.get(start..start + sign.len()) == Some(sign);
    if at(0, b"RIFF") && at(8, b"WAVE") {
        Some("wav")
    } else if at(0, b"OggS") {
        Some("ogg")
    } else if at(0, b"fLaC") {
        Some("flac")
    } else if at(4, b"ftyp") {
        Some("m4a")
    // An ID3 tag, or the first frame of an MPEG audio layer (the two bits of the layer are not 00, which is AAC).
    } else if at(0, b"ID3") || matches!(bytes, [0xFF, second, ..] if second & 0xE0 == 0xE0 && second & 0x06 != 0) {
        Some("mp3")
    } else {
        None
    }
}

/// Beside the other things of the app that are not part of a library: a move of the library leaves them where they are.
fn folder() -> PathBuf {
    // The tests of the engine never write beside the owner's app.
    #[cfg(test)]
    return std::env::temp_dir().join(format!("distill-test-music-{}", std::process::id()));
    #[cfg(not(test))]
    crate::app_config_dir().join("music")
}

fn storage() -> VideoError {
    VideoError::new("storage", "The music could not be saved. Check the free space on the disk.")
}

#[cfg(test)]
mod tests;
