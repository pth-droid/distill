//! A saved lecture deck in its folder: where it is, the records it is drawn from and the look it was made in.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{models, renderer};

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// The records a deck is rendered from, saved beside it. The source record also carries, in memory only, the
/// frames of the piece's screen additions (task F5) and the pictures that its slides name (task I1), so every
/// drawing of the piece from its folder (a deck edit, a look change, a release copy) shows them as the first
/// drawing did. No caller saves this source.
pub fn deck_records(folder: &Path) -> Result<(Value, Value, Value, Option<Value>), String> {
    let mut source = read_json(&folder.join("source.json"))?;
    models::normalize_transcript(&mut source)?;
    let mut knowledge = read_json(&folder.join("knowledge.json"))?;
    models::normalize_knowledge(&mut knowledge)?;
    crate::screen_frames::attach(&mut source, folder, &knowledge);
    let mut lecture = read_json(&folder.join("lecture.json"))?;
    if let Some(map) = lecture.as_object_mut() {
        map.shift_remove("questions"); // decks saved while they still ended in a quiz
    }
    models::normalize_lecture_plan(&mut lecture)?;
    // The pictures that slides of the saved deck name, as checked data for an `img` (change `ai-illustrations`).
    // A deck that names none gets nothing, so its drawing is the same as before pictures existed.
    crate::pictures::attach(&mut source, folder, &lecture);
    let figures_path = folder.join("figures.json");
    let figures = if figures_path.is_file() {
        let mut figures = read_json(&figures_path)?;
        models::normalize_figure_plan(&mut figures)?;
        Some(figures)
    } else {
        None
    };
    Ok((source, knowledge, lecture, figures))
}

pub fn deck_path(root: &Path, generation: &Value) -> Result<PathBuf, String> {
    let page_path = generation
        .get("page_path")
        .and_then(Value::as_str)
        .ok_or_else(|| "The saved page path is missing.".to_string())?;
    crate::managed_target(root, page_path).map_err(|status| status.to_string())
}

/// The look the deck was made in. Older decks carry it on their `<html>` tag.
pub fn deck_look(generation: &Value, deck: &Path) -> String {
    let mut look = generation
        .get("metadata")
        .and_then(|metadata| metadata.get("slide_theme"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if !renderer::SLIDE_THEMES.contains(&look.as_str()) && deck.is_file() {
        if let Ok(text) = std::fs::read_to_string(deck) {
            let head: String = text.chars().take(4000).collect();
            if let Some(found) = look_mark(&head) {
                look = found;
            }
        }
    }
    if renderer::SLIDE_THEMES.contains(&look.as_str()) {
        look
    } else {
        "forest".into()
    }
}

fn look_mark(page: &str) -> Option<String> {
    let starts = ["data-look=\"", "data-deck-theme=\""];
    let mut found: Option<(usize, &str)> = None;
    for needle in starts {
        if let Some(index) = page.find(needle) {
            if found.map(|(at, _)| index < at).unwrap_or(true) {
                found = Some((index, needle));
            }
        }
    }
    let (index, needle) = found?;
    let rest = &page[index + needle.len()..];
    let value: String = rest
        .chars()
        .take_while(|character| character.is_alphanumeric() || *character == '_' || *character == '-')
        .collect();
    (!value.is_empty()).then_some(value)
}

fn exts() -> Vec<String> {
    std::env::var("PATHEXT")
        .ok()
        .map(|value| {
            value
                .split(';')
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_else(|| {
            [".COM", ".EXE", ".BAT", ".CMD"]
                .iter()
                .map(|ext| (*ext).to_string())
                .collect()
        })
}

/// `shutil.which`: the current folder, then PATH, trying the PATHEXT suffixes.
pub(crate) fn which(name: &str) -> Option<String> {
    let mut folders = Vec::new();
    if let Ok(current) = std::env::current_dir() {
        folders.push(current);
    }
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    let suffixes = exts();
    for folder in folders {
        let base = folder.join(name);
        if base.is_file() {
            return Some(base.display().to_string());
        }
        for suffix in &suffixes {
            let candidate = folder.join(format!("{name}{suffix}"));
            if candidate.is_file() {
                return Some(candidate.display().to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_deck_look_comes_from_metadata_or_the_html_tag() {
        let deck = std::env::temp_dir().join("distill-look-test.html");
        std::fs::write(&deck, r#"<html data-look="slate">"#).unwrap();
        let metadata = json!({"metadata": {"slide_theme": "navy"}});
        assert_eq!(deck_look(&metadata, &deck), "navy");
        assert_eq!(deck_look(&json!({"metadata": {}}), &deck), "slate");
        std::fs::write(&deck, r#"<html data-deck-theme="maroon">"#).unwrap();
        assert_eq!(deck_look(&json!({"metadata": {"slide_theme": "gone"}}), &deck), "maroon");
        std::fs::remove_file(&deck).ok();
    }
}
