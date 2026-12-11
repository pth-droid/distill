//! The one list of local file kinds (change `local-sources`, spec 4 point 4).
//!
//! `formats.json` gives, for each extension, its kind (audio, video, transcript), the column of the drop zone
//! that lists it and the route that imports it. The engine checks, the engine's file picker and the page (through
//! `GET /api/formats`) all read this list, so there is no second copy to keep in step.

use std::path::Path;
use std::sync::OnceLock;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    /// With its dot, in lower case: `.mov`.
    pub ext: String,
    pub kind: String,
    pub column: String,
    pub route: String,
}

pub const AUDIO: &str = "audio";
pub const TRANSCRIPT: &str = "transcript";
pub const DOCUMENT: &str = "document";

fn raw() -> &'static str {
    include_str!("formats.json")
}

/// The list as the page reads it.
pub fn document() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(raw()).expect("formats.json is valid JSON"))
}

pub fn all() -> &'static [Format] {
    static LIST: OnceLock<Vec<Format>> = OnceLock::new();
    LIST.get_or_init(|| {
        document()["formats"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| Format {
                        ext: item["ext"].as_str().unwrap_or_default().to_string(),
                        kind: item["kind"].as_str().unwrap_or_default().to_string(),
                        column: item["column"].as_str().unwrap_or_default().to_string(),
                        route: item["route"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The extension of a file name, with its dot and in lower case, or an empty text.
pub fn extension_of(filename: &str) -> String {
    Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{}", value.to_lowercase()))
        .unwrap_or_default()
}

/// The entry of a file name, by its extension (any case).
pub fn of(filename: &str) -> Option<&'static Format> {
    let ext = extension_of(filename);
    all().iter().find(|format| format.ext == ext)
}

/// What a person is told about a kind of file that is not accepted but is known (an old `.doc`), by file name.
pub fn refusal_of(filename: &str) -> Option<&'static str> {
    let ext = extension_of(filename);
    document()["refused"].as_array()?.iter().find(|item| item["ext"].as_str() == Some(ext.as_str()))?["message"].as_str()
}

/// The extensions of one route, in the order of the list.
pub fn extensions(route: &str) -> Vec<&'static str> {
    all().iter().filter(|format| format.route == route).map(|format| format.ext.as_str()).collect()
}

/// The words of a refusal that name the accepted kinds of one route: ".wav, .mp3, ... or .mkv".
pub fn accepted_text(route: &str) -> String {
    let list = extensions(route);
    match list.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => last.to_string(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec 4 point 2: the three columns and their exact kinds.
    #[test]
    fn the_list_holds_exactly_the_kinds_of_the_three_columns() {
        let column = |name: &str| -> Vec<&str> {
            all().iter().filter(|format| format.column == name).map(|format| format.ext.as_str()).collect()
        };
        assert_eq!(column("audio"), [".wav", ".mp3", ".m4a", ".ogg", ".opus", ".flac"]);
        assert_eq!(column("video"), [".mp4", ".webm", ".mov", ".mkv"]);
        assert_eq!(column("document"), [".txt", ".srt", ".vtt", ".json", ".pdf", ".docx", ".html", ".htm", ".md"]);
        assert_eq!(all().len(), 19, "no other kind is listed");
    }

    #[test]
    fn a_name_finds_its_entry_in_any_case_and_an_unknown_kind_finds_none() {
        let mov = of("C:\\Talks\\Lecture.MOV").expect(".mov is listed");
        assert_eq!((mov.kind.as_str(), mov.route.as_str()), ("video", AUDIO));
        let mkv = of("talk.mkv").expect(".mkv is listed");
        assert_eq!((mkv.kind.as_str(), mkv.route.as_str()), ("video", AUDIO));
        assert_eq!(of("notes.srt").map(|format| format.route.as_str()), Some(TRANSCRIPT));
        for refused in ["clip.avi", "clip.wmv", "clip.flv", "clip.ts", "noextension", "archive.mkv.zip", "old.doc", "deck.pptx", "book.epub", "text.odt", "memo.rtf"] {
            assert!(of(refused).is_none(), "{refused}");
        }
        // Written documents (change local-sources-r2): one route, any case; only an old `.doc` has its own words.
        for document in ["a.pdf", "A.DOCX", "page.html", "page.HTM", "notes.md"] {
            assert_eq!(of(document).map(|format| (format.kind.as_str(), format.route.as_str())), Some(("document", DOCUMENT)), "{document}");
        }
        assert_eq!(refusal_of("Old Report.DOC"), Some("Save it as .docx and try again."));
        for other in ["a.docx", "deck.pptx", "notes.md", "doc"] {
            assert_eq!(refusal_of(other), None, "{other}");
        }
    }

    #[test]
    fn the_refusal_names_the_accepted_kinds_of_a_route() {
        assert_eq!(
            accepted_text(AUDIO),
            ".wav, .mp3, .m4a, .ogg, .opus, .flac, .mp4, .webm, .mov or .mkv"
        );
        assert_eq!(accepted_text(TRANSCRIPT), ".txt, .srt, .vtt or .json");
    }
}
