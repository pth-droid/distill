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

use crate::{models, pictures, pipeline, renderer, share};

pub const HISTORY: &str = "edit-history.json";
pub const HISTORY_STEPS: usize = 20;
/// The texts that still hold a blank block's placeholder, and the texts the AI wrote that no person has typed over or
/// accepted yet (M3). Both are edit-only lists of places, kept on the slide, or on the deck for its own texts.
pub const PLACEHOLDERS: &str = "placeholders";
pub const AI_TEXTS: &str = "ai_texts";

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
    // The removal rules go with the page, so it says at once when a removal would break a slide.
    let rules = Value::Object(keeps(&lecture)).to_string().replace('<', "\\u003c");
    // Where each slide's insert bars put a new slide, and the texts still holding a blank slide's
    // placeholder: the server decides both, and checks them again when a slide is added or saved.
    let points = Value::Object(insert_points(&page, &lecture)).to_string();
    let placeholders = json!(placeholder_fields(&lecture)).to_string().replace('<', "\\u003c");
    let written = json!(marked_fields(&lecture, AI_TEXTS)).to_string().replace('<', "\\u003c");
    // The lists that take one more block (change `editor-finishing`, M1).
    let addable = json!(crate::deck_blocks::rooms(&lecture)).to_string();
    // The slides that offer a picture command, with whether each holds a picture (change `ai-illustrations`, I3).
    let pictures = Value::Object(crate::deck_structure::picture_offers(&lecture)).to_string();
    let marks = format!(
        "<meta name=\"distill-version\" content=\"{}\"><meta name=\"distill-history\" content=\"{undo},{redo}\"><script type=\"application/json\" id=\"distill-removable\">{rules}</script><script type=\"application/json\" id=\"distill-insert\">{points}</script><script type=\"application/json\" id=\"distill-placeholders\">{placeholders}</script><script type=\"application/json\" id=\"distill-ai-texts\">{written}</script><script type=\"application/json\" id=\"distill-picture\">{pictures}</script><script type=\"application/json\" id=\"distill-addable\">{addable}</script>",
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

pub(crate) fn value_at<'a>(mut node: &'a mut Value, keys: &[String]) -> Result<&'a mut Value, EditError> {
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

/// The text a place names, in records of the form `apply` takes.
pub(crate) fn text_of(records: &Value, field: &str) -> Result<String, EditError> {
    if !valid_field(field) {
        return Err(EditError::new("This text cannot be edited.", 422));
    }
    let holder = if field.starts_with("chapters.") { "knowledge" } else { "lecture" };
    let text = records.pointer(&format!("/{holder}/{}", field.replace('.', "/"))).and_then(Value::as_str);
    text.map(str::to_string).ok_or_else(gone)
}

/// The most characters a place holds (`first_overlong`, and a part title that the page can still show).
pub(crate) fn limit(field: &str) -> usize {
    let last = field.rsplit('.').find(|key| !digits(key)).unwrap_or_default();
    match (split_slide(field).is_some(), last) {
        (true, "title") => 140,
        (true, "heading") => 120,
        (true, "label") => 40,
        (true, "notes") => 1600,
        (true, _) | (false, "takeaways") => 260,
        (false, "objectives") => 240,
        (false, _) if field == "title" => 160,
        (false, _) => 250,
    }
}

/// Layouts are picked by the deck's title, so a deck that gets another title keeps the layouts of the old one.
pub(crate) fn keep_layouts(edited: &mut Value, lecture: &Value) {
    if edited.get("title") != lecture.get("title") && edited.get("layout_seed").and_then(Value::as_str).unwrap_or_default().is_empty() {
        edited["layout_seed"] = lecture.get("title").cloned().unwrap_or(Value::String(String::new()));
    }
}

/// `parts.P.slides.S`, the place of a content slide.
fn slide_place(place: &str) -> Option<(usize, usize)> {
    let rest = place.strip_prefix("parts.")?;
    let (part, rest) = rest.split_once('.')?;
    let slide = rest.strip_prefix("slides.")?;
    if !digits(part) || !digits(slide) {
        return None;
    }
    Some((part.parse().ok()?, slide.parse().ok()?))
}

/// Hide or bring back slide titles, by each slide's place as the page showed it. The title text
/// stays in the records, where it still names the slide in the outline and to screen readers.
pub fn show_titles(records: &mut Value, titles: &Map<String, Value>) -> Result<(), EditError> {
    for (place, hidden) in titles {
        let (Some((part, slide)), Some(hidden)) = (slide_place(place), hidden.as_bool()) else {
            return Err(EditError::new("This title cannot be removed.", 422));
        };
        let found = records
            .get_mut("lecture")
            .and_then(|lecture| lecture.get_mut("parts"))
            .and_then(|parts| parts.get_mut(part))
            .and_then(|part| part.get_mut("slides"))
            .and_then(|slides| slides.get_mut(slide))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| {
                EditError::new("This slide is no longer in the deck. Cancel, then edit again.", 409)
            })?;
        found.insert("title_hidden".into(), json!(hidden));
    }
    Ok(())
}

fn rule(count: usize, keep: usize, message: impl Into<String>) -> Value {
    json!({"count": count, "keep": keep, "message": message.into()})
}

fn length(value: &Value, key: &str) -> usize {
    value.get(key).and_then(Value::as_array).map(Vec::len).unwrap_or(0)
}

/// Each list a block can be removed from, by its place: how many it holds, how few the slide
/// contracts allow (models::normalize_lecture_plan), and what to say when a removal goes below
/// that. A removal never changes a slide's kind (SE-D9): a compare slide with one column compares
/// nothing, so the person deletes the whole slide instead. The edit page gets these rules as data
/// and checks them while a person works; `remove` checks them again.
pub fn keeps(lecture: &Value) -> Map<String, Value> {
    let instead = " Delete the whole slide instead.";
    let mut rules = Map::new();
    rules.insert(
        "objectives".into(),
        rule(length(lecture, "objectives"), 2, "The deck needs at least two objectives."),
    );
    rules.insert(
        "takeaways".into(),
        rule(length(lecture, "takeaways"), 2, "The summary needs at least two takeaways."),
    );
    let parts = lecture.get("parts").and_then(Value::as_array).cloned().unwrap_or_default();
    for (p, part) in parts.iter().enumerate() {
        let slides = part.get("slides").and_then(Value::as_array).cloned().unwrap_or_default();
        for (s, slide) in slides.iter().enumerate() {
            let at = format!("parts.{p}.slides.{s}");
            let layout = slide.get("layout").and_then(Value::as_str).unwrap_or("points");
            let columns = slide.get("columns").and_then(Value::as_array).cloned().unwrap_or_default();
            if let Some((low, _)) = models::column_range(layout) {
                let least = match layout {
                    "compare" => "A compare slide needs both of its columns.".to_string(),
                    "table" => format!("A table needs at least {} columns.", number(low)),
                    _ => format!("A columns slide needs at least {} columns.", number(low)),
                };
                rules.insert(format!("{at}.columns"), rule(columns.len(), low, least + instead));
                if layout == "table" {
                    // Every column holds one cell of each row, so a table loses whole rows.
                    let rows = columns.first().map(|column| length(column, "points")).unwrap_or(0);
                    rules.insert(
                        format!("{at}.rows"),
                        rule(rows, 1, format!("A table needs at least one row.{instead}")),
                    );
                } else {
                    let then = if layout == "compare" {
                        instead
                    } else {
                        " Remove the column instead."
                    };
                    for (k, column) in columns.iter().enumerate() {
                        rules.insert(
                            format!("{at}.columns.{k}.points"),
                            rule(
                                length(column, "points"),
                                1,
                                format!("A column needs at least one point.{then}"),
                            ),
                        );
                    }
                }
            } else if let Some((low, _)) = models::entry_range(layout) {
                let word = match layout {
                    "timeline" => "moments",
                    "pyramid" => "levels",
                    "funnel" => "stages",
                    _ => "figures",
                };
                rules.insert(
                    format!("{at}.entries"),
                    rule(
                        length(slide, "entries"),
                        low,
                        format!("A {layout} slide needs at least {} {word}.{instead}", number(low)),
                    ),
                );
            } else {
                rules.insert(
                    format!("{at}.points"),
                    rule(length(slide, "points"), 1, format!("A slide needs at least one point.{instead}")),
                );
            }
        }
    }
    rules
}

fn number(value: usize) -> String {
    match value {
        1 => "one".into(),
        2 => "two".into(),
        3 => "three".into(),
        other => other.to_string(),
    }
}

/// A removable block's place: an objective or takeaway, or a point, column, entry or table row of a
/// slide, or a point inside a column. Returns the list it leaves and its index there.
fn block(place: &str) -> Option<(String, usize)> {
    let (list, index) = place.rsplit_once('.')?;
    if !digits(index) {
        return None;
    }
    let index = index.parse().ok()?;
    if list == "objectives" || list == "takeaways" {
        return Some((list.to_string(), index));
    }
    let (slide, kind) = list.rsplit_once('.')?;
    let fits = match kind {
        "points" | "columns" | "entries" | "rows" => slide_place(slide).is_some(),
        _ => false,
    };
    let in_column = kind == "points"
        && slide
            .rsplit_once('.')
            .and_then(|(rest, column)| {
                let at = rest.strip_suffix(".columns")?;
                (digits(column) && slide_place(at).is_some()).then_some(())
            })
            .is_some();
    (fits || in_column).then(|| (list.to_string(), index))
}

/// Sorts places as their numbers say, so `points.10` comes after `points.9`.
fn order(place: &str) -> Vec<(u8, usize, String)> {
    place
        .split('.')
        .map(|key| match key.parse::<usize>() {
            Ok(number) => (1, number, String::new()),
            Err(_) => (0, 0, key.to_string()),
        })
        .collect()
}

/// Take the removed blocks out of the plan. It runs after the text changes and titles, which name
/// places as the page showed them, and goes from the last place to the first, so a removal never
/// moves a block still to be removed. Nothing changes unless every removal keeps its slide whole.
pub fn remove(records: &mut Value, removals: &[String]) -> Result<(), EditError> {
    let refused = || EditError::new("This cannot be removed.", 422);
    let mut places: Vec<(String, String, usize)> = Vec::new();
    for place in removals {
        let (list, index) = block(place).ok_or_else(refused)?;
        if !places.iter().any(|(other, _, _)| other == place) {
            places.push((place.clone(), list, index));
        }
    }
    // A point inside a removed column goes with its column.
    let all: Vec<String> = places.iter().map(|(place, _, _)| place.clone()).collect();
    places.retain(|(place, _, _)| !all.iter().any(|other| place.starts_with(&format!("{other}."))));
    let lecture = records.get_mut("lecture").ok_or_else(refused)?;
    let rules = keeps(lecture);
    let mut taken: Vec<(String, usize)> = Vec::new();
    for (_, list, _) in &places {
        match taken.iter_mut().find(|(name, _)| name == list) {
            Some((_, count)) => *count += 1,
            None => taken.push((list.clone(), 1)),
        }
    }
    for (list, count) in &taken {
        // Such as one cell of a table, or a list the slide's layout does not have.
        let rule = rules.get(list).ok_or_else(refused)?;
        let held = rule["count"].as_u64().unwrap_or(0) as usize;
        let keep = rule["keep"].as_u64().unwrap_or(0) as usize;
        if held < keep + count {
            return Err(EditError::new(rule["message"].as_str().unwrap_or_default(), 422));
        }
    }
    for (_, list, index) in &places {
        if *index >= rules[list]["count"].as_u64().unwrap_or(0) as usize {
            return Err(EditError::new(
                "This block is no longer in the slides. Cancel, then edit again.",
                409,
            ));
        }
    }
    places.sort_by(|left, right| order(&right.0).cmp(&order(&left.0)));
    for (_, list, index) in places {
        let (container, kind) = list.rsplit_once('.').unwrap_or(("", list.as_str()));
        let keys: Vec<String> = container
            .split('.')
            .filter(|key| !key.is_empty())
            .map(str::to_string)
            .collect();
        shift_placeholders(lecture, &list, index);
        let target = value_at(lecture, &keys)?;
        if kind == "rows" {
            for column in target
                .get_mut("columns")
                .and_then(Value::as_array_mut)
                .ok_or_else(refused)?
            {
                if let Some(points) = column.get_mut("points").and_then(Value::as_array_mut) {
                    if index < points.len() {
                        points.remove(index);
                    }
                }
            }
        } else {
            target
                .get_mut(kind)
                .and_then(Value::as_array_mut)
                .ok_or_else(refused)?
                .remove(index);
        }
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
    let (mut source, old_knowledge, old_lecture, figures) = share::deck_records(folder).map_err(DeckFailure::Read)?;
    // The records read from the folder carry the pictures of the plan saved so far; this drawing is of the edited
    // plan, whose slides may name other pictures.
    if let Some(map) = source.as_object_mut() {
        map.shift_remove(pictures::PICTURES_KEY);
    }
    pictures::attach(&mut source, folder, lecture);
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
    // A person reviewed the words that stood here. The state goes first, so a write that fails half way never leaves
    // new content under an old review.
    let content = (knowledge.clone(), lecture.clone());
    if let Some(pool) = pool.filter(|_| crate::reviewed::deck_changed((old_knowledge, old_lecture), content, titles)) {
        let id = generation.get("id").and_then(Value::as_str).unwrap_or_default();
        crate::reviewed::clear(pool, id).await.map_err(|error| DeckFailure::Read(error.to_string()))?;
    }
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
    let (undo, redo) = (keep(undo), keep(redo));
    let history = json!({"head": head, "undo": undo, "redo": redo});
    pipeline::write_json(&folder.join(HISTORY), &history)
        .map_err(|error| DeckFailure::Read(error.to_string()))?;
    // A picture file stays while the plan or a step of the history names it (change `ai-illustrations`, I1): the
    // history keeps ids only, so Undo finds the picture. A deck that never held a picture has no folder to prune.
    pictures::prune(folder, &pictures::named_ids(lecture, &undo, &redo), pictures::FRESH);
    let phone = share::phone_page(root, generation).map_err(DeckFailure::Read)?;
    if phone.is_file() {
        share::render_phone(pool, root, generation)
            .await
            .map_err(DeckFailure::Read)?;
    }
    Ok(())
}

/// Show one deck, and its phone copy if it was shared, in another look. The look is saved in the
/// generation's metadata, so the edit page and later drawings keep it; other decks keep theirs.
/// The page is drawn before anything is saved, so records that cannot be read change nothing.
pub async fn change_look(
    pool: &SqlitePool,
    root: &Path,
    generation: &Value,
    look: &str,
) -> Result<(), DeckFailure> {
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let folder = deck
        .parent()
        .ok_or_else(|| DeckFailure::Read("The saved page folder is missing.".into()))?;
    let (source, knowledge, lecture, figures) =
        share::deck_records(folder).map_err(DeckFailure::Read)?;
    let page = renderer::lecture_page(&source, &knowledge, &lecture, figures.as_ref(), look, false, false)
        .map_err(DeckFailure::Read)?;
    let mut changed = generation.clone();
    if !changed["metadata"].is_object() {
        changed["metadata"] = json!({});
    }
    changed["metadata"]["slide_theme"] = json!(look);
    // Only the look is written: the row can have changed since `generation` was read (the Reviewed state).
    sqlx::query("UPDATE generations SET metadata=json_set(CASE WHEN json_valid(metadata) THEN metadata ELSE '{}' END,'$.slide_theme',?) WHERE id=?")
        .bind(look)
        .bind(generation.get("id").and_then(Value::as_str).unwrap_or_default())
        .execute(pool)
        .await
        .map_err(|error| DeckFailure::Read(error.to_string()))?;
    renderer::write_page(&deck, &page).map_err(DeckFailure::Read)?;
    if share::phone_page(root, &changed).map_err(DeckFailure::Read)?.is_file() {
        share::render_phone(Some(pool), root, &changed)
            .await
            .map_err(DeckFailure::Read)?;
    }
    Ok(())
}

/// Removals and title changes not saved yet. They name places as the page showed them, and travel
/// with a save or a structure edit as text changes do.
#[derive(Debug, Default, Clone)]
pub struct Pending {
    pub removals: Vec<String>,
    pub titles: Map<String, Value>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.removals.is_empty() && self.titles.is_empty()
    }
}

/// Put the unsaved work into the records in the one order that keeps every place true: text
/// changes and titles name places as the page showed them, so they go in before any removal.
pub fn apply_all(records: &mut Value, changes: &[Value], pending: &Pending) -> Result<(), EditError> {
    if !changes.is_empty() {
        apply(records, changes)?;
        typed_over(records, changes);
    }
    show_titles(records, &pending.titles)?;
    remove(records, &pending.removals)
}

/// A text the person changed no longer holds its blank slide's placeholder, nor the AI's words. Places are as the page
/// showed them, so this runs before any removal.
pub fn typed_over(records: &mut Value, changes: &[Value]) {
    let fields: Vec<String> = changes.iter().filter_map(|change| change.get("field")?.as_str()).map(str::to_string).collect();
    if let Some(lecture) = records.get_mut("lecture") {
        release(lecture, PLACEHOLDERS, &fields);
        release(lecture, AI_TEXTS, &fields);
    }
}

/// Take texts, by their full places, off one of the edit-only lists.
pub(crate) fn release(lecture: &mut Value, mark: &str, fields: &[String]) {
    for field in fields {
        let (holder, rest) = match split_slide(field) {
            Some((slide, rest)) => (slide_mut(lecture, slide), rest),
            None => (Some(&mut *lecture), field.as_str()),
        };
        if let Some(places) = holder.and_then(|holder| holder.get_mut(mark)).and_then(Value::as_array_mut) {
            places.retain(|place| place.as_str() != Some(rest));
        }
    }
}

/// `parts.P.slides.S.rest` as ((P, S), rest).
pub(crate) fn split_slide(field: &str) -> Option<((usize, usize), &str)> {
    let rest = field.strip_prefix("parts.")?;
    let (part, rest) = rest.split_once('.')?;
    let rest = rest.strip_prefix("slides.")?;
    let (slide, rest) = rest.split_once('.')?;
    if !digits(part) || !digits(slide) {
        return None;
    }
    Some(((part.parse().ok()?, slide.parse().ok()?), rest))
}

fn slide_mut(lecture: &mut Value, (part, slide): (usize, usize)) -> Option<&mut Value> {
    lecture.get_mut("parts")?.get_mut(part)?.get_mut("slides")?.get_mut(slide)
}

/// Keep a slide's placeholder places true as a block leaves one of its lists: the block's own go
/// with it, and the ones after it move up one. A table row leaves every column.
fn shift_placeholders(lecture: &mut Value, within: &str, index: usize) {
    renumber_placeholders(lecture, within, |number| match number {
        _ if number == index => None,
        _ if number > index => Some(number - 1),
        _ => Some(number),
    });
}

/// Give a slide's placeholders and AI marks the places their blocks have now: `to` names the new index of each block of the list
/// `within`, or none for a block that left. A table row is in every column.
pub(crate) fn renumber_placeholders(lecture: &mut Value, within: &str, to: impl Fn(usize) -> Option<usize>) {
    // The objectives and the takeaways are the deck's own lists: their placeholders are kept beside them.
    let (holder, list) = match split_slide(within) {
        Some((at, list)) => (slide_mut(lecture, at), list),
        None => (Some(lecture), within),
    };
    let Some(slide) = holder else { return };
    let lists: Vec<String> = if list == "rows" {
        (0..length(slide, "columns")).map(|k| format!("columns.{k}.points")).collect()
    } else {
        vec![list.to_string()]
    };
    for mark in [PLACEHOLDERS, AI_TEXTS] {
        if let Some(places) = slide.get_mut(mark).and_then(Value::as_array_mut) {
            renumber(places, &lists, &to);
        }
    }
}

fn renumber(places: &mut Vec<Value>, lists: &[String], to: &impl Fn(usize) -> Option<usize>) {
    let mut kept = Vec::new();
    for place in places.iter() {
        let Some(mut field) = place.as_str().map(str::to_string) else { continue };
        let mut gone = false;
        for key in lists {
            let Some(tail) = field.strip_prefix(&format!("{key}.")) else { continue };
            let (number, after) = tail.split_once('.').map_or((tail, ""), |(n, a)| (n, a));
            let Ok(number) = number.parse::<usize>() else { break };
            match to(number) {
                None => gone = true,
                Some(number) => field = format!("{key}.{number}{}", if after.is_empty() { String::new() } else { format!(".{after}") }),
            }
            break;
        }
        if !gone {
            kept.push(json!(field));
        }
    }
    *places = kept;
}

// Adding slides (AC-S4..S6). Edit mode puts an insert bar on the top and bottom edge of each slide
// where a slide can go; a bar adds a blank slide from a template at once, or asks the AI for slides,
// which a worker job writes and puts in. Both are edit steps, so Undo takes them out again.

pub const CHANGED: &str = "The slides changed after you asked for new ones, so nothing was added. Ask again on the slides as they are now.";

fn full() -> EditError {
    EditError::new(
        format!("This part already holds {} slides. Remove a slide from it, or add slides to another part.", models::PART_CAP),
        409,
    )
}

/// Where each slide's insert bars put a new slide, by slide number: "before" for the bar on its top
/// edge and "after" for the bar on its bottom edge, each as [part, index in the part's slides].
///
/// A content slide has both. A part's opening slide has only the bottom bar, which starts its part
/// (index 0). The title, objectives, question, agenda, figure, summary and limits slides belong to
/// no part, so they have none: the slides beside them already offer the same places. A part that
/// holds PART_CAP slides offers none. Read from the edit page as drawn, so the bars sit on the
/// frames the person sees.
pub fn insert_points(page: &str, lecture: &Value) -> Map<String, Value> {
    let room = |part: usize| {
        lecture
            .get("parts")
            .and_then(|parts| parts.get(part))
            .map(|part| length(part, "slides") < models::PART_CAP)
            .unwrap_or(false)
    };
    let mut points = Map::new();
    let marker = r#"<article class="slide-frame" id="slide-"#;
    for (start, _) in page.match_indices(marker) {
        let rest = &page[start + marker.len()..];
        let Some((number, rest)) = rest.split_once('"') else { continue };
        if !digits(number) {
            continue;
        }
        let attribute = |name: &str| {
            rest.strip_prefix(&format!(r#" data-{name}=""#))
                .and_then(|value| value.split_once('"'))
                .map(|(value, _)| value.to_string())
        };
        if let Some(place) = attribute("slide") {
            let Some((part, slide)) = place
                .split_once('.')
                .and_then(|(p, s)| Some((p.parse::<usize>().ok()?, s.parse::<usize>().ok()?)))
            else {
                continue;
            };
            if room(part) {
                points.insert(number.into(), json!({"before": [part, slide], "after": [part, slide + 1]}));
            }
        } else if let Some(part) = attribute("divider").and_then(|part| part.parse::<usize>().ok()) {
            if room(part) {
                points.insert(number.into(), json!({"after": [part, 0]}));
            }
        }
    }
    points
}

/// Check a place a person asked to add slides at against the plan as it is. Every part keeps at
/// least one content slide, and each content slide offers the places before and after it, so the
/// bars offer exactly the places 0..=len of a part with room; this is the same set insert_points
/// draws, without drawing the page.
pub fn check_point(lecture: &Value, part: usize, at: usize) -> Result<(), EditError> {
    let count = lecture
        .get("parts")
        .and_then(|parts| parts.get(part))
        .map(|part| length(part, "slides"));
    match count {
        Some(count) if count >= models::PART_CAP => Err(full()),
        Some(count) if at <= count => Ok(()),
        _ => Err(EditError::new("A slide cannot go there. Cancel, then edit again.", 409)),
    }
}

/// The layouts a person can fill by hand. A quote needs an original passage from a cited idea, so
/// it is written by the AI or not at all.
pub const TEMPLATES: [&str; 9] = [
    "points", "steps", "compare", "columns", "table", "timeline", "pyramid", "funnel", "stats",
];

pub(crate) fn template_word(key: &str, vi: bool) -> &'static str {
    let words: [(&str, &str, &str); 16] = [
        ("title", "Slide title", "Tiêu đề slide"),
        ("point", "Point {n}", "Ý {n}"),
        ("step", "Step {n}", "Bước {n}"),
        ("option", "Option {n}", "Lựa chọn {n}"),
        ("group", "Group {n}", "Nhóm {n}"),
        ("heading", "Column {n}", "Cột {n}"),
        ("cell", "Row {n}", "Hàng {n}"),
        ("moment", "Moment {n}", "Mốc {n}"),
        ("when", "When {n}", "Lúc {n}"),
        ("level", "Level {n}", "Tầng {n}"),
        ("stage", "Stage {n}", "Giai đoạn {n}"),
        ("figure", "0%", "0%"),
        ("means", "What this figure measures", "Con số này đo gì"),
        ("text", "What happens here", "Điều xảy ra ở đây"),
        ("objective", "Objective {n}", "Mục tiêu {n}"),
        ("takeaway", "Takeaway {n}", "Điều cần nhớ {n}"),
    ];
    words
        .iter()
        .find(|(name, _, _)| *name == key)
        .map(|(_, en, vi_word)| if vi { *vi_word } else { *en })
        .unwrap_or("")
}

/// A slide in a template's layout, every text a placeholder in the deck's language that still meets
/// the slide contracts. It is marked added and cites no idea (SE-D13): its texts are the person's to
/// write, so it shows no source times, and its placeholder figures are not the source's.
pub fn blank_slide(layout: &str, language: &str) -> Result<Value, EditError> {
    if !TEMPLATES.contains(&layout) {
        return Err(EditError::new("There is no blank slide in this layout.", 422));
    }
    let vi = language == "vi";
    let word = |key: &str, n: usize| template_word(key, vi).replace("{n}", &n.to_string());
    let mut places = vec!["title".to_string()];
    let (mut points, mut columns, mut entries) = (Vec::new(), Vec::new(), Vec::new());
    match layout {
        "points" | "steps" => {
            let key = if layout == "points" { "point" } else { "step" };
            for k in 0..3 {
                points.push(json!(word(key, k + 1)));
                places.push(format!("points.{k}"));
            }
        }
        "compare" | "columns" | "table" => {
            let (count, rows, heading) = match layout {
                "compare" => (2, 3, "option"),
                "columns" => (3, 2, "group"),
                _ => (3, 2, "heading"),
            };
            for k in 0..count {
                let cell = if layout == "table" { "cell" } else { "point" };
                let cells: Vec<Value> = (0..rows).map(|r| json!(word(cell, r + 1))).collect();
                columns.push(json!({"heading": word(heading, k + 1), "points": cells}));
                places.push(format!("columns.{k}.heading"));
                places.extend((0..rows).map(|r| format!("columns.{k}.points.{r}")));
            }
        }
        _ => {
            let (label, text) = entry_words(layout);
            for k in 0..3 {
                entries.push(json!({"label": word(label, k + 1), "text": word(text, k + 1)}));
                places.push(format!("entries.{k}.label"));
                places.push(format!("entries.{k}.text"));
            }
        }
    }
    Ok(json!({
        "layout": layout, "title": word("title", 1), "points": points, "columns": columns, "entries": entries,
        "unit_ids": [], "notes": "", "hidden": false, "title_hidden": false, "added": true, "placeholders": places,
    }))
}

/// The words of a blank entry's label and text, by its slide's layout.
pub(crate) fn entry_words(layout: &str) -> (&'static str, &'static str) {
    match layout {
        "timeline" => ("when", "text"),
        "pyramid" => ("level", "text"),
        "funnel" => ("stage", "text"),
        _ => ("figure", "means"),
    }
}

/// Mark texts, by their full places, as holding a placeholder: with their slide, or with the deck for its own lists.
pub(crate) fn hold_placeholders(lecture: &mut Value, fields: &[String]) -> Result<(), EditError> {
    hold(lecture, PLACEHOLDERS, fields)
}

/// Put texts, by their full places, on one of the edit-only lists.
pub(crate) fn hold(lecture: &mut Value, mark: &str, fields: &[String]) -> Result<(), EditError> {
    for field in fields {
        let (holder, place) = match split_slide(field) {
            Some((at, place)) => (slide_mut(lecture, at), place),
            None => (Some(&mut *lecture), field.as_str()),
        };
        let holder = holder.and_then(Value::as_object_mut).ok_or_else(|| EditError::new("This block is no longer in the slides. Reload the editor.", 409))?;
        let places = holder.entry(mark).or_insert_with(|| json!([]));
        if let Some(places) = places.as_array_mut().filter(|places| !places.contains(&json!(place))) {
            places.push(json!(place));
        }
    }
    Ok(())
}

/// The texts of a slide with their places in it.
fn slide_texts(slide: &Value) -> Vec<(String, String)> {
    fn collect(value: &Value, at: String, found: &mut Vec<(String, String)>) {
        match value {
            Value::String(text) => found.push((at, text.clone())),
            Value::Array(items) => items.iter().enumerate().for_each(|(index, item)| collect(item, format!("{at}.{index}"), found)),
            Value::Object(map) => map.iter().for_each(|(key, item)| collect(item, format!("{at}.{key}"), found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for key in ["title", "points", "columns", "entries"] {
        collect(&slide[key], key.to_string(), &mut found);
    }
    found
}

/// A slide in another layout has its texts in other places, whole, split or joined. The mark of the AI's words goes to
/// each text that holds them or is a piece of them.
pub(crate) fn carry_marks(old: &Value, new: &mut Value) {
    let marked: Vec<String> = slide_texts(old).into_iter().filter(|(at, _)| old[AI_TEXTS].as_array().is_some_and(|marks| marks.contains(&json!(at)))).map(|(_, text)| text).collect();
    let places: Vec<Value> = slide_texts(new)
        .into_iter()
        .filter(|(_, text)| marked.iter().any(|words| text.contains(words.as_str()) || (text.chars().count() > 2 && words.contains(text.as_str()))))
        .map(|(at, _)| json!(at))
        .collect();
    if !places.is_empty() {
        new[AI_TEXTS] = Value::Array(places);
    }
}

/// Every text still holding its blank slide's placeholder, by its full place, for the edit page.
pub fn placeholder_fields(lecture: &Value) -> Vec<String> {
    marked_fields(lecture, PLACEHOLDERS)
}

/// Every text of one of the edit-only lists, by its full place.
pub fn marked_fields(lecture: &Value, mark: &str) -> Vec<String> {
    let own = lecture.get(mark).and_then(Value::as_array).into_iter().flatten();
    let mut fields: Vec<String> = own.filter_map(Value::as_str).map(str::to_string).collect();
    for (p, part) in lecture.get("parts").and_then(Value::as_array).into_iter().flatten().enumerate() {
        for (s, slide) in part.get("slides").and_then(Value::as_array).into_iter().flatten().enumerate() {
            for place in slide.get(mark).and_then(Value::as_array).into_iter().flatten() {
                if let Some(place) = place.as_str() {
                    fields.push(format!("parts.{p}.slides.{s}.{place}"));
                }
            }
        }
    }
    fields
}

/// Put slides the AI wrote from a person's content into the deck, marked added, and draw it again,
/// as one edit step. Nothing goes in if the deck changed since the request (the job runs later), or
/// if the part would hold more than PART_CAP slides. Figures are checked against the person's
/// content now, since the deck does not keep it. Returns the first new slide's place ("P.S").
pub async fn insert_slides(
    pool: Option<&SqlitePool>,
    root: &Path,
    generation: &Value,
    version: &str,
    part: usize,
    at: usize,
    slides: &[Value],
    content: &str,
) -> Result<String, DeckFailure> {
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let folder = deck
        .parent()
        .ok_or_else(|| DeckFailure::Read("The saved page folder is missing.".into()))?;
    if version != records_version(folder).map_err(DeckFailure::Read)? {
        return Err(EditError::new(CHANGED, 409).into());
    }
    let (_, knowledge, lecture, _) = share::deck_records(folder).map_err(DeckFailure::Read)?;
    let held = lecture
        .get("parts")
        .and_then(|parts| parts.get(part))
        .map(|part| length(part, "slides"))
        .filter(|held| at <= *held)
        .ok_or_else(|| EditError::new(CHANGED, 409))?;
    if held + slides.len() > models::PART_CAP {
        return Err(EditError::new(
            format!(
                "A part holds at most {} slides, so these {} slides do not fit. Remove a slide from it first.",
                models::PART_CAP,
                slides.len()
            ),
            422,
        )
        .into());
    }
    let units = models::units_by_id(&knowledge);
    let mut added = Vec::new();
    for slide in slides {
        let mut slide = slide.clone();
        slide["added"] = json!(true);
        slide["title_hidden"] = json!(false);
        let cites_known = models::strings(&slide, "unit_ids").iter().all(|id| units.contains_key(id));
        if !cites_known {
            return Err(EditError::new(
                "A new slide cites ideas that are not in this deck, so nothing was added.",
                422,
            )
            .into());
        }
        models::check_added_stats(&slide, &units, content).map_err(|error| EditError::new(error, 422))?;
        added.push(slide);
    }
    let mut edited = lecture.clone();
    if let Some(list) = edited["parts"][part]["slides"].as_array_mut() {
        for (offset, slide) in added.into_iter().enumerate() {
            list.insert(at + offset, slide);
        }
    }
    let refused = || {
        EditError::new(
            "The new slides do not fit this deck, so nothing was added. Try again with different content.",
            422,
        )
    };
    models::normalize_lecture_plan(&mut edited).map_err(|_| refused())?;
    models::validate_lecture(&knowledge, &edited).map_err(|_| refused())?;
    let history = load_history(folder);
    let mut undo = history.get("undo").and_then(Value::as_array).cloned().unwrap_or_default();
    undo.push(snapshot(&lecture, &knowledge, "Add slides"));
    write_deck(pool, root, generation, folder, &knowledge, &edited, undo, Vec::new(), false).await?;
    Ok(format!("{part}.{at}"))
}

pub async fn save_edits(
    pool: Option<&SqlitePool>,
    root: &Path,
    generation: &Value,
    version: &str,
    changes: &[Value],
    pending: &Pending,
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
    apply_all(&mut records, changes, pending)?;
    let mut edited = records["lecture"].clone();
    let mut model = records["knowledge"].clone();
    normalize_lecture(&mut edited)?;
    normalize_knowledge(&mut model)?;
    keep_layouts(&mut edited, &lecture);
    let history = load_history(folder);
    let mut undo = history
        .get("undo")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    undo.push(snapshot(
        &lecture,
        &knowledge,
        if pending.is_empty() { "Edit text" } else { "Edit slides" },
    ));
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

    fn plan() -> Value {
        let slide = |layout: &str, title: &str, points: Value, columns: Value, entries: Value| {
            json!({"layout": layout, "title": title, "points": points, "columns": columns, "entries": entries,
                   "unit_ids": ["u"], "notes": "", "hidden": false})
        };
        let column = |heading: &str, points: Value| json!({"heading": heading, "points": points});
        let entry = |label: &str| json!({"label": label, "text": "t"});
        json!({
            "title": "Rang", "objectives": ["a", "b", "c"], "takeaways": ["d", "e"],
            "parts": [{"chapter_id": "chapter_01", "slides": [
                slide("points", "Points", json!(["p0", "p1", "p2"]), json!([]), json!([])),
                slide("compare", "Compare", json!([]), json!([column("A", json!(["a0", "a1"])), column("B", json!(["b0"]))]), json!([])),
                slide("table", "Table", json!([]), json!([column("H0", json!(["r0", "r1"])), column("H1", json!(["s0", "s1"])), column("H2", json!(["t0", "t1"]))]), json!([])),
                slide("timeline", "Timeline", json!([]), json!([]), json!([entry("1"), entry("2"), entry("3")])),
                slide("pyramid", "Pyramid", json!([]), json!([]), json!([entry("1"), entry("2"), entry("3")])),
            ]}],
        })
    }

    /// AC-S1: a title is hidden or shown by its slide's place; the title text stays, and the saved
    /// plan keeps the flag through the contract check.
    #[test]
    fn a_title_is_hidden_by_its_slide_place_and_the_contract_keeps_it() {
        let mut records = json!({"lecture": plan(), "knowledge": {}});
        let titles = json!({"parts.0.slides.1": true});
        show_titles(&mut records, titles.as_object().unwrap()).unwrap();
        let mut lecture = records["lecture"].clone();
        normalize_lecture(&mut lecture).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][1]["title_hidden"], true);
        assert_eq!(lecture["parts"][0]["slides"][1]["title"], "Compare");
        assert_eq!(lecture["parts"][0]["slides"][0]["title_hidden"], false);

        let error = show_titles(&mut records, json!({"parts.0.slides.9": true}).as_object().unwrap()).unwrap_err();
        assert_eq!(error.status, 409);
        let error = show_titles(&mut records, json!({"parts.0.slides.0.points.0": true}).as_object().unwrap()).unwrap_err();
        assert_eq!((error.status, error.message.as_str()), (422, "This title cannot be removed."));
    }

    fn removed(removals: &[&str]) -> Result<Value, EditError> {
        let mut records = json!({"lecture": plan(), "knowledge": {}});
        let removals: Vec<String> = removals.iter().map(|place| place.to_string()).collect();
        remove(&mut records, &removals)?;
        let mut lecture = records["lecture"].clone();
        normalize_lecture(&mut lecture).expect("what is left meets the contracts");
        Ok(lecture)
    }

    /// AC-S2: blocks leave from the last place to the first, so one removal never moves another;
    /// a table loses whole rows, and what is left still meets the slide contracts.
    #[test]
    fn blocks_leave_from_the_last_place_and_the_rest_keeps_its_order() {
        let lecture = removed(&["parts.0.slides.0.points.0", "parts.0.slides.0.points.2", "objectives.0"]).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][0]["points"], json!(["p1"]));
        assert_eq!(lecture["objectives"], json!(["b", "c"]));
        let lecture = removed(&["parts.0.slides.2.rows.0", "parts.0.slides.2.columns.1"]).unwrap();
        let table = &lecture["parts"][0]["slides"][2]["columns"];
        assert_eq!(table, &json!([{"heading": "H0", "points": ["r1"]}, {"heading": "H2", "points": ["t1"]}]));
        let lecture = removed(&["parts.0.slides.3.entries.1", "parts.0.slides.1.columns.0.points.1"]).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][3]["entries"].as_array().unwrap().len(), 2);
        assert_eq!(lecture["parts"][0]["slides"][1]["columns"][0]["points"], json!(["a0"]));
    }

    /// AC-S2, SE-D9: a removal that would break a slide's contract is refused with a short message,
    /// and never changes the slide's kind.
    #[test]
    fn a_removal_that_breaks_a_contract_is_refused() {
        let refused = |removals: &[&str]| removed(removals).unwrap_err();
        let instead = " Delete the whole slide instead.";
        for (removals, message) in [
            (vec!["parts.0.slides.1.columns.0"], format!("A compare slide needs both of its columns.{instead}")),
            (vec!["parts.0.slides.1.columns.1.points.0"], format!("A column needs at least one point.{instead}")),
            (vec!["parts.0.slides.4.entries.0"], format!("A pyramid slide needs at least three levels.{instead}")),
            (vec!["parts.0.slides.3.entries.0", "parts.0.slides.3.entries.1"], format!("A timeline slide needs at least two moments.{instead}")),
            (vec!["parts.0.slides.0.points.0", "parts.0.slides.0.points.1", "parts.0.slides.0.points.2"], format!("A slide needs at least one point.{instead}")),
            (vec!["parts.0.slides.2.rows.0", "parts.0.slides.2.rows.1"], format!("A table needs at least one row.{instead}")),
            (vec!["takeaways.1"], "The summary needs at least two takeaways.".to_string()),
        ] {
            let error = refused(&removals);
            assert_eq!((error.status, error.message.as_str()), (422, message.as_str()), "{removals:?}");
        }
        // One cell of a table, a title or a text inside an entry is not a block.
        for place in ["parts.0.slides.2.columns.0.points.0", "parts.0.slides.0.title", "parts.0.slides.3.entries.0.label"] {
            assert_eq!(refused(&[place]).message, "This cannot be removed.", "{place}");
        }
        let error = refused(&["parts.0.slides.0.points.7"]);
        assert_eq!(error.status, 409);
    }

    /// AC-S2: the edit page gets the same rules, so it can say at once when a removal would break a slide.
    #[test]
    fn the_rules_name_each_list_with_its_count_and_minimum() {
        let rules = keeps(&plan());
        assert_eq!(rules["parts.0.slides.1.columns"], json!({"count": 2, "keep": 2, "message": "A compare slide needs both of its columns. Delete the whole slide instead."}));
        assert_eq!(rules["parts.0.slides.2.rows"]["count"], 2);
        assert_eq!(rules["parts.0.slides.4.entries"]["keep"], 3);
        assert_eq!(rules["objectives"]["count"], 3);
        assert!(rules.get("parts.0.slides.2.columns.0.points").is_none());
    }

    /// AC-S5: every template gives a slide in the deck's language that meets the slide contracts,
    /// marked added, citing no idea, with every text listed as a placeholder.
    #[test]
    fn every_blank_slide_meets_the_contracts_with_its_texts_as_placeholders() {
        let knowledge = json!({"units": [], "chapters": [{"id": "chapter_01"}]});
        for language in ["en", "vi"] {
            for layout in TEMPLATES {
                let slide = blank_slide(layout, language).unwrap();
                let mut lecture = plan();
                lecture["parts"][0]["slides"] = json!([slide]);
                normalize_lecture(&mut lecture).unwrap_or_else(|error| panic!("{layout}: {}", error.message));
                models::validate_lecture(&knowledge, &lecture).unwrap();
                let saved = &lecture["parts"][0]["slides"][0];
                assert_eq!((saved["added"].clone(), saved["unit_ids"].clone()), (json!(true), json!([])));
                let fields = placeholder_fields(&lecture);
                assert!(fields.contains(&"parts.0.slides.0.title".to_string()), "{layout}");
                for field in &fields {
                    assert!(valid_field(field), "{field}");
                }
            }
        }
        assert_eq!(blank_slide("points", "vi").unwrap()["points"][1], "Ý 2");
        assert_eq!(blank_slide("table", "en").unwrap()["columns"][2]["points"][1], "Row 2");
        assert_eq!(blank_slide("quote", "en").unwrap_err().status, 422);
    }

    /// AC-S5: a typed-over text leaves the placeholder list, and a removed block takes its own
    /// placeholders and moves the later ones up.
    #[test]
    fn placeholders_follow_typing_and_removals() {
        let mut lecture = plan();
        lecture["parts"][0]["slides"][0] = blank_slide("points", "en").unwrap();
        lecture["parts"][0]["slides"][2] = blank_slide("table", "en").unwrap();
        let mut records = json!({"lecture": lecture, "knowledge": {}});
        let changes = [json!({"field": "parts.0.slides.0.points.0", "span": "", "text": "Mine"})];
        let pending = Pending {
            removals: vec!["parts.0.slides.0.points.1".into(), "parts.0.slides.2.rows.0".into()],
            titles: Map::new(),
        };
        apply_all(&mut records, &changes, &pending).unwrap();
        let slides = &records["lecture"]["parts"][0]["slides"];
        assert_eq!(slides[0]["points"], json!(["Mine", "Point 3"]));
        assert_eq!(slides[0]["placeholders"], json!(["title", "points.1"]));
        assert_eq!(
            slides[2]["placeholders"],
            json!(["title", "columns.0.heading", "columns.0.points.0", "columns.1.heading", "columns.1.points.0", "columns.2.heading", "columns.2.points.0"])
        );
    }

    /// AC-S4: content slides offer the places before and after them, a part's opening slide only the
    /// start of its part, other slides none, and a full part none.
    #[test]
    fn insert_bars_offer_the_places_a_slide_can_go() {
        let page = [
            r#"<article class="slide-frame" id="slide-1" role="group">"#,
            r#"<article class="slide-frame" id="slide-2" data-divider="0" role="group">"#,
            r#"<article class="slide-frame" id="slide-3" data-slide="0.0" role="group">"#,
            r#"<article class="slide-frame" id="slide-4" data-slide="0.1" data-hidden="true" role="group">"#,
            r#"<article class="slide-frame" id="slide-5" data-divider="1" role="group">"#,
            r#"<article class="slide-frame" id="slide-6" data-slide="1.0" role="group">"#,
        ]
        .concat();
        let mut lecture = json!({"parts": [{"slides": [{}, {}]}, {"slides": [{}]}]});
        let points = insert_points(&page, &lecture);
        assert_eq!(points.get("1"), None);
        assert_eq!(points["2"], json!({"after": [0, 0]}));
        assert_eq!(points["4"], json!({"before": [0, 1], "after": [0, 2]}));
        assert_eq!(points["6"], json!({"before": [1, 0], "after": [1, 1]}));
        check_point(&lecture, 0, 2).unwrap();
        assert_eq!(check_point(&lecture, 0, 3).unwrap_err().message, "A slide cannot go there. Cancel, then edit again.");
        assert_eq!(check_point(&lecture, 2, 0).unwrap_err().status, 409);
        lecture["parts"][1]["slides"] = json!(vec![json!({}); 12]);
        assert!(!insert_points(&page, &lecture).contains_key("6"));
        assert!(check_point(&lecture, 1, 0).unwrap_err().message.starts_with("This part already holds 12 slides."));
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
