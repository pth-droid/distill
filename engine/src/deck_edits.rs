//! Edit mode for lecture decks: a person changes slide text in place, and the
//! deck is drawn again from its records.
//!
//! The edit page is the deck rendered from its saved records with each text a
//! person may change marked by its place in them. A save puts the changes into
//! lecture.json, part titles into knowledge.json, checks them with the contracts
//! the AI's slides meet, and renders the deck, and its phone copy if shared.
//! Every save keeps the records it replaced in edit-history.json.

use std::path::Path;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::{models, pipeline, renderer, share};

pub const HISTORY: &str = "edit-history.json";
pub const HISTORY_STEPS: usize = 20;

#[derive(Debug, Clone)]
pub struct EditError {
    pub message: String,
    pub status: u16,
}

impl EditError {
    pub fn new(message: impl Into<String>, status: u16) -> Self {
        Self {
            message: message.into(),
            status,
        }
    }
}

impl std::fmt::Display for EditError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

#[derive(Debug)]
pub enum DeckFailure {
    Edit(EditError),
    /// The saved records could not be read or written; routes answer 410.
    Read(String),
}

impl From<EditError> for DeckFailure {
    fn from(error: EditError) -> Self {
        Self::Edit(error)
    }
}

impl DeckFailure {
    pub fn read<T>(result: Result<T, String>) -> Result<T, Self> {
        result.map_err(Self::Read)
    }
}

fn gone() -> EditError {
    EditError::new(
        "This text is no longer in the slides. Cancel, then edit again.",
        409,
    )
}

fn changed_since() -> EditError {
    EditError::new(
        "This text changed since the slides were opened. Cancel, then edit again.",
        409,
    )
}

/// Names the saved text an edit page was drawn from, so a save never lands on text that changed since.
pub fn records_version(folder: &Path) -> Result<String, String> {
    let mut digest = Sha256::new();
    for name in ["lecture.json", "knowledge.json"] {
        let bytes = std::fs::read(folder.join(name)).map_err(|error| error.to_string())?;
        digest.update(bytes);
    }
    let hex: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(hex.chars().take(16).collect())
}

/// The records an edit step can put back: the whole lecture plan and the part titles.
pub fn snapshot(lecture: &Value, knowledge: &Value, label: &str) -> Value {
    let mut chapters = Map::new();
    if let Some(items) = knowledge.get("chapters").and_then(Value::as_array) {
        for chapter in items {
            if let (Some(id), Some(title)) = (
                chapter.get("id").and_then(Value::as_str),
                chapter.get("title").and_then(Value::as_str),
            ) {
                chapters.insert(id.to_string(), json!(title));
            }
        }
    }
    json!({"label": label, "lecture": lecture, "chapters": chapters})
}

/// The steps that can be undone and redone. A history that does not end at the
/// deck's current records is dropped.
pub fn load_history(folder: &Path) -> Value {
    let version = records_version(folder).unwrap_or_default();
    let parsed = std::fs::read_to_string(folder.join(HISTORY))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    if let Some(saved) = parsed {
        let valid = saved.get("head").and_then(Value::as_str) == Some(version.as_str())
            && saved.get("undo").map(Value::is_array).unwrap_or(false)
            && saved.get("redo").map(Value::is_array).unwrap_or(false);
        if valid {
            return saved;
        }
    }
    json!({"head": "", "undo": [], "redo": []})
}

/// The deck in edit mode, in its look with the look's saved changes.
pub async fn edit_page(
    pool: Option<&SqlitePool>,
    root: &Path,
    generation: &Value,
) -> Result<String, DeckFailure> {
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let folder = deck
        .parent()
        .ok_or_else(|| DeckFailure::Read("The saved page folder is missing.".into()))?;
    let (source, knowledge, lecture, figures) =
        share::deck_records(folder).map_err(DeckFailure::Read)?;
    let page = renderer::lecture_page(
        &source,
        &knowledge,
        &lecture,
        figures.as_ref(),
        &share::deck_look(generation, &deck),
        false,
        true,
    )
    .map_err(DeckFailure::Read)?;
    let history = load_history(folder);
    let undo = history
        .get("undo")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let redo = history
        .get("redo")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let marks = format!(
        "<meta name=\"distill-version\" content=\"{}\"><meta name=\"distill-history\" content=\"{undo},{redo}\">",
        records_version(folder).map_err(DeckFailure::Read)?
    );
    let page = page.replacen("</head>", &format!("{marks}</head>"), 1);
    Ok(crate::with_custom_look(pool, page).await)
}

/// Notes keep their paragraphs; every other text is one line.
pub fn clean(text: &str, field: &str) -> String {
    if field.ends_with(".notes") {
        python_lines(text)
            .into_iter()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// Python `str.splitlines` boundaries.
fn python_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        let boundary = matches!(
            character,
            '\n' | '\r' | '\u{0b}' | '\u{0c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}'
                | '\u{2029}'
        );
        if !boundary {
            continue;
        }
        lines.push(&text[start..index]);
        if character == '\r' {
            if let Some((next, '\n')) = chars.peek().copied() {
                chars.next();
                start = next + 1;
                continue;
            }
        }
        start = index + character.len_utf8();
    }
    lines.push(&text[start..]);
    lines
}

fn digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn valid_field(field: &str) -> bool {
    if field == "title" {
        return true;
    }
    if let Some(rest) = field
        .strip_prefix("objectives.")
        .or_else(|| field.strip_prefix("takeaways."))
    {
        return digits(rest);
    }
    if let Some(rest) = field.strip_prefix("chapters.") {
        return rest
            .strip_suffix(".title")
            .map(digits)
            .unwrap_or(false);
    }
    let Some(rest) = field.strip_prefix("parts.") else {
        return false;
    };
    let Some((part, rest)) = rest.split_once('.') else {
        return false;
    };
    if !digits(part) {
        return false;
    }
    let Some(rest) = rest.strip_prefix("slides.") else {
        return false;
    };
    let Some((slide, rest)) = rest.split_once('.') else {
        return false;
    };
    if !digits(slide) {
        return false;
    }
    if rest == "title" || rest == "notes" {
        return true;
    }
    if let Some(rest) = rest.strip_prefix("points.") {
        return digits(rest);
    }
    if let Some(rest) = rest.strip_prefix("columns.") {
        let Some((column, rest)) = rest.split_once('.') else {
            return false;
        };
        if !digits(column) {
            return false;
        }
        if rest == "heading" {
            return true;
        }
        return rest.strip_prefix("points.").map(digits).unwrap_or(false);
    }
    if let Some(rest) = rest.strip_prefix("entries.") {
        let Some((entry, rest)) = rest.split_once('.') else {
            return false;
        };
        if !digits(entry) {
            return false;
        }
        return rest == "label" || rest == "text";
    }
    false
}

fn value_at<'a>(mut node: &'a mut Value, keys: &[String]) -> Result<&'a mut Value, EditError> {
    for key in keys {
        node = match node {
            Value::Object(map) => map.get_mut(key).ok_or_else(gone)?,
            Value::Array(items) => {
                let index: usize = key.parse().map_err(|_| gone())?;
                items.get_mut(index).ok_or_else(gone)?
            }
            _ => return Err(gone()),
        };
    }
    Ok(node)
}

fn span_parts(value: &str) -> Result<(usize, usize), EditError> {
    let (start, end) = value.split_once(':').ok_or_else(changed_since)?;
    let start: usize = start.parse().map_err(|_| changed_since())?;
    let end: usize = end.parse().map_err(|_| changed_since())?;
    Ok((start, end))
}

fn text_at(value: &mut Value) -> Result<&mut String, EditError> {
    match value {
        Value::String(text) => Ok(text),
        _ => Err(EditError::new(
            "These changes cannot be saved. Cancel, then edit again.",
            422,
        )),
    }
}

/// Put each change into the records. A piece of a text replaces its character
/// span; spans go in from the end, so earlier ones keep their place.
pub fn apply(records: &mut Value, changes: &[Value]) -> Result<(), EditError> {
    let mut by_field: Vec<(String, Vec<&Value>)> = Vec::new();
    for change in changes {
        let field = change
            .get("field")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if !valid_field(&field) {
            return Err(EditError::new("This text cannot be edited.", 422));
        }
        match by_field.iter_mut().find(|(name, _)| *name == field) {
            Some((_, edits)) => edits.push(change),
            None => by_field.push((field, vec![change])),
        }
    }
    for (field, edits) in by_field {
        let keys: Vec<String> = field.split('.').map(str::to_string).collect();
        let mut path = Vec::with_capacity(keys.len() + 1);
        path.push(if keys[0] == "chapters" {
            "knowledge".to_string()
        } else {
            "lecture".to_string()
        });
        path.extend(keys.iter().cloned());
        let target = value_at(records, &path)?;
        let mut value = text_at(target)?.clone();
        let whole: Vec<&&Value> = edits
            .iter()
            .filter(|change| {
                change
                    .get("span")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .is_empty()
            })
            .collect();
        if let Some(last) = whole.last() {
            value = last
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
        } else {
            let mut spans = Vec::new();
            for change in &edits {
                let span = change
                    .get("span")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let (start, end) = span_parts(span)?;
                spans.push((start, end, change));
            }
            spans.sort_by(|left, right| right.1.cmp(&left.1));
            let mut end_of_next = value.chars().count();
            for (start, end, change) in spans {
                if start > end || end > end_of_next {
                    return Err(changed_since());
                }
                let start_byte = value
                    .char_indices()
                    .nth(start)
                    .map(|(index, _)| index)
                    .unwrap_or(value.len());
                let end_byte = value
                    .char_indices()
                    .nth(end)
                    .map(|(index, _)| index)
                    .unwrap_or(value.len());
                value.replace_range(
                    start_byte..end_byte,
                    change.get("text").and_then(Value::as_str).unwrap_or_default(),
                );
                end_of_next = start;
            }
        }
        *text_at(target)? = clean(&value, &field);
    }
    Ok(())
}

fn too_long(text: &str, limit: usize) -> bool {
    text.chars().count() > limit
}

/// The first overlong text in Pydantic's field order, with its limit.
fn first_overlong(plan: &Value) -> Option<usize> {
    if let Some(title) = plan.get("title").and_then(Value::as_str) {
        if too_long(title, 160) {
            return Some(160);
        }
    }
    for (key, limit) in [("objectives", 240usize), ("takeaways", 260)] {
        if let Some(items) = plan.get(key).and_then(Value::as_array) {
            for item in items {
                if item.as_str().map(|text| too_long(text, limit)).unwrap_or(false) {
                    return Some(limit);
                }
            }
        }
    }
    if let Some(parts) = plan.get("parts").and_then(Value::as_array) {
        for part in parts {
            if let Some(chapter) = part.get("chapter_id").and_then(Value::as_str) {
                if too_long(chapter, 100) {
                    return Some(100);
                }
            }
            let Some(slides) = part.get("slides").and_then(Value::as_array) else {
                continue;
            };
            for slide in slides {
                for (key, limit) in [
                    ("title", 140usize),
                    ("points", 260),
                    ("unit_ids", 100),
                ] {
                    if let Some(items) = slide.get(key).and_then(Value::as_array) {
                        for item in items {
                            if item.as_str().map(|text| too_long(text, limit)).unwrap_or(false) {
                                return Some(limit);
                            }
                        }
                    } else if let Some(text) = slide.get(key).and_then(Value::as_str) {
                        if too_long(text, limit) {
                            return Some(limit);
                        }
                    } else if key == "title" {
                        if let Some(text) = slide.get(key).and_then(Value::as_str) {
                            if too_long(text, 140) {
                                return Some(140);
                            }
                        }
                    }
                }
                if let Some(columns) = slide.get("columns").and_then(Value::as_array) {
                    for column in columns {
                        if let Some(heading) = column.get("heading").and_then(Value::as_str) {
                            if too_long(heading, 120) {
                                return Some(120);
                            }
                        }
                        if let Some(points) = column.get("points").and_then(Value::as_array) {
                            for point in points {
                                if point
                                    .as_str()
                                    .map(|text| too_long(text, 260))
                                    .unwrap_or(false)
                                {
                                    return Some(260);
                                }
                            }
                        }
                    }
                }
                if let Some(entries) = slide.get("entries").and_then(Value::as_array) {
                    for entry in entries {
                        if let Some(label) = entry.get("label").and_then(Value::as_str) {
                            if too_long(label, 40) {
                                return Some(40);
                            }
                        }
                        if let Some(text) = entry.get("text").and_then(Value::as_str) {
                            if too_long(text, 260) {
                                return Some(260);
                            }
                        }
                    }
                }
                if let Some(notes) = slide.get("notes").and_then(Value::as_str) {
                    if too_long(notes, 1600) {
                        return Some(1600);
                    }
                }
            }
        }
    }
    if let Some(seed) = plan.get("layout_seed").and_then(Value::as_str) {
        if too_long(seed, 160) {
            return Some(160);
        }
    }
    None
}

fn empty() -> String {
    "A slide text is empty. Type it again, or press Esc in it to put the old text back.".into()
}

fn generic() -> String {
    "These changes cannot be saved. Cancel, then edit again.".into()
}

pub(crate) fn problem(plan: &Value, message: &str) -> String {
    if message.contains("too short") {
        empty()
    } else if message.contains("too long") {
        first_overlong(plan)
            .map(|limit| {
                format!("A slide text is too long: its place holds at most {limit} characters.")
            })
            .unwrap_or_else(generic)
    } else {
        generic()
    }
}

pub(crate) fn normalize_lecture(plan: &mut Value) -> Result<(), EditError> {
    let mut checked = plan.clone();
    if let Err(error) = models::normalize_lecture_plan(&mut checked) {
        return Err(EditError::new(problem(plan, &error), 422));
    }
    *plan = checked;
    Ok(())
}

pub(crate) fn normalize_knowledge(knowledge: &mut Value) -> Result<(), EditError> {
    let mut checked = knowledge.clone();
    if let Err(error) = models::normalize_knowledge(&mut checked) {
        let message = if error.contains("too short") {
            empty()
        } else {
            generic()
        };
        return Err(EditError::new(message, 422));
    }
    *knowledge = checked;
    Ok(())
}

/// Check the edited records the way the AI's slides are checked, then draw the
/// deck, and its phone copy if shared, from them.
pub async fn write_deck(
    pool: Option<&SqlitePool>,
    root: &Path,
    generation: &Value,
    folder: &Path,
    knowledge: &Value,
    lecture: &Value,
    undo: Vec<Value>,
    redo: Vec<Value>,
    titles: bool,
) -> Result<(), DeckFailure> {
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let (source, _, _, figures) = share::deck_records(folder).map_err(DeckFailure::Read)?;
    if let Err(error) = models::validate_lecture(knowledge, lecture) {
        return Err(DeckFailure::Edit(EditError::new(
            format!("{error}. Put the figure the source states back."),
            422,
        )));
    }
    let page = renderer::lecture_page(
        &source,
        knowledge,
        lecture,
        figures.as_ref(),
        &share::deck_look(generation, &deck),
        false,
        false,
    )
    .map_err(DeckFailure::Read)?;
    if titles {
        pipeline::write_json(&folder.join("knowledge.json"), knowledge)
            .map_err(|error| DeckFailure::Read(error.to_string()))?;
    }
    pipeline::write_json(&folder.join("lecture.json"), lecture)
        .map_err(|error| DeckFailure::Read(error.to_string()))?;
    renderer::write_page(&deck, &page).map_err(DeckFailure::Read)?;
    let head = records_version(folder).map_err(DeckFailure::Read)?;
    let keep = |items: Vec<Value>| {
        items
            .into_iter()
            .rev()
            .take(HISTORY_STEPS)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
    };
    let history = json!({"head": head, "undo": keep(undo), "redo": keep(redo)});
    pipeline::write_json(&folder.join(HISTORY), &history)
        .map_err(|error| DeckFailure::Read(error.to_string()))?;
    let phone = share::phone_page(root, generation).map_err(DeckFailure::Read)?;
    if phone.is_file() {
        share::render_phone(pool, root, generation)
            .await
            .map_err(DeckFailure::Read)?;
    }
    Ok(())
}

pub async fn save_edits(
    pool: Option<&SqlitePool>,
    root: &Path,
    generation: &Value,
    version: &str,
    changes: &[Value],
) -> Result<(), DeckFailure> {
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let folder = deck
        .parent()
        .ok_or_else(|| DeckFailure::Read("The saved page folder is missing.".into()))?;
    if version != records_version(folder).map_err(DeckFailure::Read)? {
        return Err(DeckFailure::Edit(EditError::new(
            "These slides changed in another window. Cancel, then edit them again.",
            409,
        )));
    }
    let (_, knowledge, lecture, _) = share::deck_records(folder).map_err(DeckFailure::Read)?;
    let mut records = json!({"lecture": lecture.clone(), "knowledge": knowledge.clone()});
    apply(&mut records, changes)?;
    let mut edited = records["lecture"].clone();
    let mut model = records["knowledge"].clone();
    normalize_lecture(&mut edited)?;
    normalize_knowledge(&mut model)?;
    if edited.get("title") != lecture.get("title")
        && edited.get("layout_seed").and_then(Value::as_str).unwrap_or_default().is_empty()
    {
        edited["layout_seed"] = lecture.get("title").cloned().unwrap_or(Value::String(String::new()));
    }
    let history = load_history(folder);
    let mut undo = history
        .get("undo")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    undo.push(snapshot(&lecture, &knowledge, "Edit text"));
    let titles = changes.iter().any(|change| {
        change
            .get("field")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .starts_with("chapters.")
    });
    write_deck(
        pool,
        root,
        generation,
        folder,
        &model,
        &edited,
        undo,
        Vec::new(),
        titles,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_go_back_from_the_end() {
        let mut records = json!({
            "lecture": {"parts": [{"slides": [{"points": ["Charge: hot water"]}]}]},
            "knowledge": {},
        });
        apply(
            &mut records,
            &[
                json!({"field": "parts.0.slides.0.points.0", "span": "0:6", "text": "Heat"}),
                json!({"field": "parts.0.slides.0.points.0", "span": "8:17", "text": "beans"}),
            ],
        )
        .unwrap();
        assert_eq!(
            records["lecture"]["parts"][0]["slides"][0]["points"][0],
            "Heat: beans"
        );
    }

    #[test]
    fn overlapping_pieces_are_refused() {
        let mut records = json!({
            "lecture": {"parts": [{"slides": [{"points": ["Charge: hot water"]}]}]},
            "knowledge": {},
        });
        let error = apply(
            &mut records,
            &[
                json!({"field": "parts.0.slides.0.points.0", "span": "0:5", "text": "a"}),
                json!({"field": "parts.0.slides.0.points.0", "span": "3:8", "text": "b"}),
            ],
        )
        .unwrap_err();
        assert_eq!(error.status, 409);
        assert!(error.message.contains("changed since"));
    }

    #[test]
    fn the_last_whole_text_wins_and_notes_keep_paragraphs() {
        let mut records = json!({
            "lecture": {"parts": [{"slides": [{"title": "old", "notes": "a\n\n b "}]}]},
            "knowledge": {},
        });
        apply(
            &mut records,
            &[
                json!({"field": "parts.0.slides.0.title", "span": "", "text": " first "}),
                json!({"field": "parts.0.slides.0.title", "span": "", "text": " second  "}),
                json!({"field": "parts.0.slides.0.notes", "span": "", "text": " one \n\n two "}),
            ],
        )
        .unwrap();
        assert_eq!(records["lecture"]["parts"][0]["slides"][0]["title"], "second");
        assert_eq!(
            records["lecture"]["parts"][0]["slides"][0]["notes"],
            "one\ntwo"
        );
    }

    #[test]
    fn fields_outside_the_grammar_are_refused() {
        let mut records = json!({"lecture": {}, "knowledge": {}});
        let error = apply(
            &mut records,
            &[json!({"field": "parts.0.slides.0.unit_ids.0", "span": "", "text": "x"})],
        )
        .unwrap_err();
        assert_eq!(error.message, "This text cannot be edited.");
    }

    #[test]
    fn python_line_boundaries_and_piece_spans_count_characters() {
        let mut records = json!({
            "lecture": {"parts": [{"slides": [{"points": ["28 giây"]}]}]},
            "knowledge": {},
        });
        apply(
            &mut records,
            &[json!({"field": "parts.0.slides.0.points.0", "span": "3:7", "text": "s"})],
        )
        .unwrap();
        assert_eq!(records["lecture"]["parts"][0]["slides"][0]["points"][0], "28 s");
        assert_eq!(clean("a\r\n\r\nb\u{2028}c", "parts.0.slides.0.notes"), "a\nb\nc");
        assert_eq!(clean("a\r\n\r\nb\u{2028}c", "notes"), "a b c");
    }
}
