//! Plain words for the internal ids inside review notes (change `small-fixes`, item A).
//!
//! The source review is a model. Its reasons often name the ideas and passages it was given by their internal ids
//! (`extraction_0000_u1`, `s000304`), and the app stored each reason as written, with its own prefix
//! ("Source review: ..." on an idea, "<id>: ..." in the limitations). A learner cannot use an id.
//!
//! This module changes what is SHOWN, never what is stored. `labelled` takes the saved knowledge model and gives
//! back a copy whose review notes read in words: an idea id becomes the idea's title in quotation marks, a
//! relationship id becomes the relationship as the page names it ("from → label → to"), and a passage id becomes its
//! time mark. An id that names nothing the piece holds is removed with the punctuation it would leave hanging; no
//! label is ever invented. `Source review:` follows the language of the piece. The renderer calls it once, so the
//! page data (read by `reader.js`), the no-script text, the speaker notes, the summary slide and the limits slide
//! all get the same clean text, and a piece saved before this change shows it without any model run.
//!
//! Only the app's own id shapes are read, each anchored on both sides, so an ordinary word or number is never
//! touched: `extraction_NNNN_<local>`, `sLLgGGGG_<local>` (a synthesised idea), `sNNNNNN` and `sNNNNNN.pNNN` (a
//! passage), `screen-NNNNNN` (a frame read from the screen). The one other place an id is read is the start of a
//! note, `<id>: `, which the app wrote itself: there an id that is exactly the id of an idea or relationship of the
//! piece counts, whatever its shape.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{json, Value};

#[path = "note_labels/document.rs"]
mod document;

/// The app's own prefix of an idea's note, written in English whatever the language of the piece.
const REVIEW_PREFIX: &str = "Source review: ";
const REVIEW_PREFIX_VI: &str = "Kiểm tra nguồn: ";
/// Is this caveat a note of the source review? The review writes its prefix in English into every piece and makes the
/// item uncertain (`pipeline`). The Vietnamese prefix is what a page shows; it is stored only when a person saved a shown
/// note again, so it counts only on an item the review made uncertain.
pub fn is_review_note(note: &str, status: Option<&str>) -> bool {
    note.starts_with(REVIEW_PREFIX.trim_end()) || (note.starts_with(REVIEW_PREFIX_VI.trim_end()) && status == Some("uncertain"))
}

/// The lists of notes that stand directly in the knowledge model; the ideas and relationships have a `caveats` list.
const NOTE_LISTS: [&str; 2] = ["main_conclusion_caveats", "limitations"];
/// The words that may lead an id: `Trong s00g0000_p1, nhận định này...`. When the id names nothing and goes, the
/// word that opened the note or the clause goes with the id and its comma, or the sentence would say something else
/// (`Trong nhận định này...`). Only these words, by the language of the piece, and only in that place.
const LEADING_WORDS_VI: [&str; 5] = ["Trong", "Ở", "Tại", "Theo", "Với"];
const LEADING_WORDS_EN: [&str; 5] = ["In", "At", "Per", "According to", "For"];

/// What an id can be turned into.
#[derive(Default)]
struct Names {
    /// Idea id -> its title, cleaned.
    titles: HashMap<String, String>,
    /// Relationship id -> "from → label → to", cleaned.
    relations: HashMap<String, String>,
    /// Passage id (caption or screen) -> second.
    seconds: HashMap<String, f64>,
    /// The places of the passages, for a piece made from a document; and the words with `_` that the document itself holds.
    places: Option<(crate::sections::Places, HashSet<String>)>,
}

enum Piece {
    Text(String),
    Label(String),
    Gone,
}

impl Names {
    fn new(source: &Value, knowledge: &Value) -> Names {
        let mut names = Names::default();
        let vi = text_of(knowledge, "language") == Some("vi");
        names.places = crate::sections::Places::new(source, vi).map(|places| {
            let texts = list(source, "snippets").filter_map(|snippet| text_of(snippet, "text"));
            let words = texts.flat_map(|text| text.split(|ch: char| !ch.is_alphanumeric() && ch != '_')).filter(|word| word.contains('_')).map(str::to_string).collect();
            (places, words)
        });
        for unit in list(knowledge, "units") {
            if let (Some(id), Some(title)) = (text_of(unit, "id"), text_of(unit, "title")) {
                if let Some(title) = clean_label(title) {
                    names.titles.insert(id.to_string(), title);
                }
            }
        }
        for relationship in list(knowledge, "relationships") {
            let Some(id) = text_of(relationship, "id") else { continue };
            let title = |key: &str| text_of(relationship, key).and_then(|unit| names.titles.get(unit)).cloned();
            let label = text_of(relationship, "label").and_then(clean_label);
            let wording = match (title("source"), label, title("target")) {
                (Some(from), Some(label), Some(to)) => Some(format!("{from} → {label} → {to}")),
                (Some(from), None, Some(to)) => Some(format!("{from} → {to}")),
                (_, Some(label), _) => Some(label),
                _ => None,
            };
            if let Some(wording) = wording {
                names.relations.insert(id.to_string(), wording);
            }
        }
        for (field, key) in [("snippets", "start"), (crate::screen::SCREEN_TRACK, "second")] {
            for snippet in list(source, field) {
                if let (Some(id), Some(second)) = (text_of(snippet, "id"), snippet.get(key).and_then(Value::as_f64)) {
                    if second.is_finite() && second >= 0.0 {
                        names.seconds.insert(id.to_string(), second);
                    }
                }
            }
        }
        names
    }

    /// Ideas and relationships of the piece: the ids that may open a note as `<id>: `.
    fn knows_idea(&self, id: &str) -> bool {
        self.titles.contains_key(id) || self.relations.contains_key(id)
    }

    fn label(&self, id: &str) -> Option<String> {
        if let Some(text) = self.titles.get(id).or_else(|| self.relations.get(id)) {
            return Some(format!("“{text}”"));
        }
        // A long caption is split in parts (`s000001.p001`) while the saved source keeps the whole caption.
        let second = self.seconds.get(id).or_else(|| self.seconds.get(id.split_once(".p")?.0))?;
        Some(crate::renderer::clock(*second))
    }
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn text_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// A title or label as it goes inside a note: one line, with no id of its own, or nothing.
fn clean_label(text: &str) -> Option<String> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // A title is not a sentence: no leading word is taken out of it.
    let clean = assemble(pieces(&flat, None), &[]);
    let clean = clean.trim();
    (!clean.is_empty() && clean.chars().any(char::is_alphanumeric)).then(|| clean.to_string())
}

/// Can an id start here: the character before is not part of a longer word.
fn opens_a_word(text: &str, at: usize) -> bool {
    !text[..at].chars().next_back().is_some_and(|before| before.is_alphanumeric() || before == '_')
}

/// Where the local part of an idea id ends: letters, digits and `_`, and a `-` between them.
fn local_end(bytes: &[u8], from: usize) -> Option<usize> {
    if !bytes.get(from)?.is_ascii_alphanumeric() {
        return None;
    }
    let mut end = from;
    while let Some(byte) = bytes.get(end) {
        let inside = byte.is_ascii_alphanumeric() || *byte == b'_' || (*byte == b'-' && bytes.get(end + 1).is_some_and(u8::is_ascii_alphanumeric));
        if !inside {
            break;
        }
        end += 1;
    }
    Some(end)
}

/// The end of the app's own id that starts at `start`, if one does.
fn id_end(text: &str, start: usize) -> Option<usize> {
    let rest = &text.as_bytes()[start..];
    let digits = |from: usize| rest.get(from..).unwrap_or_default().iter().take_while(|byte| byte.is_ascii_digit()).count();
    let end = if rest.starts_with(b"extraction_") {
        let run = digits(11);
        if run < 4 || rest.get(11 + run) != Some(&b'_') {
            return None;
        }
        local_end(rest, 12 + run)?
    } else if rest.starts_with(b"screen-") {
        let run = digits(7);
        if run < 6 {
            return None;
        }
        7 + run
    } else if rest.first() == Some(&b's') {
        let run = digits(1);
        if run >= 2 && rest.get(1 + run) == Some(&b'g') {
            // sLLgGGGG_<local>: an idea made by the synthesis.
            let group = digits(2 + run);
            if group < 4 || rest.get(2 + run + group) != Some(&b'_') {
                return None;
            }
            local_end(rest, 3 + run + group)?
        } else if run >= 6 {
            // sNNNNNN, or sNNNNNN.pNNN for one part of a long caption.
            let end = 1 + run;
            if rest.get(end) == Some(&b'.') && rest.get(end + 1) == Some(&b'p') && digits(end + 2) >= 3 {
                end + 2 + digits(end + 2)
            } else {
                end
            }
        } else {
            return None;
        }
    } else {
        return None;
    };
    let after = text[start + end..].chars().next();
    if after.is_some_and(|next| next.is_alphanumeric() || next == '_') {
        return None;
    }
    Some(start + end)
}

/// A note cut into its words and its ids. With `names`, an id becomes a label or goes; without, it goes.
fn pieces(text: &str, names: Option<&Names>) -> Vec<Piece> {
    let name = |id: &str| names.and_then(|names| names.label(id)).map_or(Piece::Gone, Piece::Label);
    let mut found = Vec::new();
    let (mut plain_from, mut at) = (0, 0);
    // The app opened some notes with `<id>: `; there the id of an idea or relationship of the piece counts, in any shape.
    if let (Some(names), Some(colon)) = (names, text.find(": ")) {
        if colon > 0 && names.knows_idea(&text[..colon]) {
            found.push(name(&text[..colon]));
            plain_from = colon;
            at = colon;
        }
    }
    while at < text.len() {
        let Some(character) = text[at..].chars().next() else { break };
        if (character == 's' || character == 'e') && opens_a_word(text, at) {
            if let Some(end) = id_end(text, at) {
                if plain_from < at {
                    found.push(Piece::Text(text[plain_from..at].to_string()));
                }
                found.push(name(&text[at..end]));
                plain_from = end;
                at = end;
                continue;
            }
        }
        at += character.len_utf8();
    }
    if plain_from < text.len() {
        found.push(Piece::Text(text[plain_from..].to_string()));
    }
    found
}

fn opens_a_group(out: &str) -> bool {
    out.chars().next_back().map_or(true, |last| last.is_whitespace() || "([{“\"'".contains(last))
}

/// The words and labels joined, where an id that goes takes with it the punctuation that would hang:
/// `(id)`, a list `(id, id)`, `Trong id, nhận` (the comma that set the id off, and the word that led it when it is one
/// of `leading`), `ở id.` (the space before the stop).
fn assemble(mut parts: Vec<Piece>, leading: &[&str]) -> String {
    let mut out = String::new();
    for index in 0..parts.len() {
        match std::mem::replace(&mut parts[index], Piece::Text(String::new())) {
            Piece::Text(text) => out.push_str(&text),
            Piece::Label(label) => out.push_str(&label),
            Piece::Gone => match parts.get_mut(index + 1) {
                Some(Piece::Text(next)) => tidy(&mut out, next, leading),
                Some(_) => {}
                // The note ends here: only the space before the id can hang.
                None => out.truncate(out.trim_end().len()),
            },
        }
    }
    out
}

/// Where the last word of `out` starts, when it is one of `leading` standing at the start of a note or of a clause
/// (nothing before it, or a space after a `.`, `!`, `?`, `…`, `;`, `:` or `,`), whole (a space before it), with a space
/// between it and the end of `out` where the id stood. Letters are compared without regard to case.
fn leading_word_start(out: &str, leading: &[&str]) -> Option<usize> {
    let before_id = out.trim_end();
    if before_id.len() == out.len() {
        return None;
    }
    for word in leading {
        let Some((start, _)) = before_id.char_indices().rev().nth(word.chars().count().saturating_sub(1)) else { continue };
        let same = before_id[start..].chars().flat_map(char::to_lowercase).eq(word.chars().flat_map(char::to_lowercase));
        let head = &before_id[..start];
        let head_text = head.trim_end();
        let whole = head.is_empty() || head.ends_with(char::is_whitespace);
        let clause_start = head_text.is_empty() || head_text.ends_with(['.', '!', '?', '…', ';', ':', ',']);
        if same && whole && clause_start {
            return Some(start);
        }
    }
    None
}

/// An id has gone between `out` (what is written so far) and `next` (the words after it): fix what it leaves.
fn tidy(out: &mut String, next: &mut String, leading: &[&str]) {
    let lead = next.trim_start();
    // `Trong id, nhận định...`: the word that led the id and the comma that set it off go with it, and the word after
    // them opens the sentence if the word that went opened one.
    let mut capital = false;
    if lead.starts_with(',') {
        if let Some(start) = leading_word_start(out, leading) {
            capital = out[start..].chars().next().is_some_and(char::is_uppercase);
            out.truncate(start);
        }
    }
    let rest = if out.ends_with('(') && lead.starts_with(')') {
        // `(id)`: the whole bracket goes, and the space before it.
        out.pop();
        out.truncate(out.trim_end().len());
        lead[1..].to_string()
    } else if lead.starts_with([')', ']']) {
        // The last of a list, `(a, id)`, or an id after a word, `(xem id)`.
        out.truncate(out.trim_end_matches([' ', ',', ';']).len());
        lead.to_string()
    } else if lead.starts_with([',', ';', ':']) && opens_a_group(out) {
        // The comma that set the id off: `Trong id, nhận định`, `id: reason`, the first of `(id, id2)`.
        lead[1..].trim_start().to_string()
    } else if lead.starts_with(['.', '!', '?', '…', ',', ';', ':']) {
        out.truncate(out.trim_end().len());
        lead.to_string()
    } else if next.starts_with(char::is_whitespace) && opens_a_group(out) {
        lead.to_string()
    } else {
        next.clone()
    };
    *next = if out.is_empty() { rest.trim_start().to_string() } else { rest };
    if capital {
        if let Some(first) = next.chars().next().filter(|first| first.is_lowercase()) {
            *next = format!("{}{}", first.to_uppercase(), &next[first.len_utf8()..]);
        }
    }
}

/// The text with a capital at its start.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// One note as it is shown, or `None` when nothing readable is left of it.
fn relabel(note: &str, names: &Names, vi: bool) -> Option<String> {
    let (prefix, body) = match note.strip_prefix(REVIEW_PREFIX) {
        Some(rest) => (if vi { REVIEW_PREFIX_VI } else { REVIEW_PREFIX }, rest),
        None => ("", note),
    };
    let leading: &[&str] = if vi { &LEADING_WORDS_VI } else { &LEADING_WORDS_EN };
    let in_places = names.places.as_ref().map(|(places, words)| document::in_places(body, places, vi, &|word| words.contains(word)));
    let body = in_places.as_deref().unwrap_or(body);
    let body = assemble(pieces(body, Some(names)), leading);
    let body = body.trim();
    if body.is_empty() || !body.chars().any(char::is_alphanumeric) {
        return None;
    }
    // A note that opened with an id that went now opens with the next word, which followed a colon or a comma:
    // it starts the sentence now.
    let opens_anew = prefix.is_empty() && note.chars().next() != body.chars().next();
    match body.chars().next() {
        Some(first) if opens_anew && first.is_lowercase() => {
            Some(format!("{}{}", first.to_uppercase(), &body[first.len_utf8()..]))
        }
        _ => Some(format!("{prefix}{body}")),
    }
}

/// A list of notes as it is shown: `Some` only when something in it changes.
/// With `in_place`, a note with nothing readable left stays in the list as an empty text, so no other note moves.
fn relabel_list(notes: Option<&Value>, names: &Names, vi: bool, in_place: bool) -> Option<Vec<Value>> {
    let notes = notes?.as_array()?;
    let mut changed = false;
    let mut shown = Vec::with_capacity(notes.len());
    for note in notes {
        let Some(text) = note.as_str() else {
            shown.push(note.clone());
            continue;
        };
        match relabel(text, names, vi) {
            Some(label) if label == text => shown.push(note.clone()),
            Some(label) => {
                changed = true;
                shown.push(json!(label));
            }
            None => {
                changed = true;
                if in_place {
                    shown.push(json!(""));
                }
            }
        }
    }
    changed.then_some(shown)
}

enum Place {
    Top(&'static str),
    Item(&'static str, usize),
}

/// The knowledge model with its review notes in words, or `None` when no note changes (so nothing is copied and a
/// piece without such notes is drawn exactly as before).
pub fn labelled(source: &Value, knowledge: &Value) -> Option<Value> {
    labelled_notes(source, knowledge, false)
}

/// The same for the edit page: every note keeps its place in its list.
pub fn labelled_in_place(source: &Value, knowledge: &Value) -> Option<Value> {
    labelled_notes(source, knowledge, true)
}

fn labelled_notes(source: &Value, knowledge: &Value, in_place: bool) -> Option<Value> {
    let vi = text_of(knowledge, "language") == Some("vi");
    let names = Names::new(source, knowledge);
    let mut changes: Vec<(Place, Vec<Value>)> = Vec::new();
    for key in NOTE_LISTS {
        if let Some(shown) = relabel_list(knowledge.get(key), &names, vi, in_place) {
            changes.push((Place::Top(key), shown));
        }
    }
    for field in ["units", "relationships"] {
        for (index, item) in list(knowledge, field).enumerate() {
            if let Some(shown) = relabel_list(item.get("caveats"), &names, vi, in_place) {
                changes.push((Place::Item(field, index), shown));
            }
        }
    }
    if changes.is_empty() {
        return None;
    }
    let mut out = knowledge.clone();
    for (place, shown) in changes {
        let slot = match place {
            Place::Top(key) => out.get_mut(key),
            Place::Item(field, index) => out.get_mut(field).and_then(|items| items.get_mut(index)).and_then(|item| item.get_mut("caveats")),
        };
        if let Some(slot) = slot {
            *slot = Value::Array(shown);
        }
    }
    Some(out)
}

/// Does a note of this knowledge model still need words in place of an id or of the English prefix?
pub fn needs_labels(knowledge: &Value) -> bool {
    labelled(&Value::Null, knowledge).is_some()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// The records a study page is drawn from, saved beside it (the same way `share::deck_records` reads a deck's).
pub(crate) fn page_records(folder: &Path) -> Result<(Value, Value, Value, Option<Value>), String> {
    let mut source = read_json(&folder.join("source.json"))?;
    crate::models::normalize_transcript(&mut source)?;
    let mut knowledge = read_json(&folder.join("knowledge.json"))?;
    crate::models::normalize_knowledge(&mut knowledge)?;
    crate::screen_frames::attach(&mut source, folder, &knowledge);
    let mut presentation = read_json(&folder.join("presentation.json"))?;
    crate::page_edits::normalize_saved_presentation(&mut presentation)?;
    let figures_path = folder.join("figures.json");
    let figures = if figures_path.is_file() {
        let mut figures = read_json(&figures_path)?;
        crate::models::normalize_figure_plan(&mut figures)?;
        Some(figures)
    } else {
        None
    };
    Ok((source, knowledge, presentation, figures))
}

/// A saved page, drawn again from the records beside it when a review note of the piece still shows an internal id
/// (or the English prefix in a Vietnamese piece). Every other page is returned as it was saved, byte for byte, and
/// so is a page whose records cannot be read: viewing never fails because of this. Nothing is written.
pub fn redrawn(page_file: &Path, metadata: &Value, saved: String) -> String {
    redraw(page_file, metadata).ok().flatten().unwrap_or(saved)
}

/// `Ok(None)`: the saved page stands. `Err`: the records could not be read or drawn.
fn redraw(page_file: &Path, metadata: &Value) -> Result<Option<String>, String> {
    let folder = page_file.parent().ok_or("the page has no folder")?;
    if !needs_labels(&read_json(&folder.join("knowledge.json"))?) {
        return Ok(None);
    }
    if text_of(metadata, "output_format") == Some("lecture") {
        let (source, knowledge, lecture, figures) = crate::share::deck_records(folder)?;
        let look = crate::share::deck_look(&json!({"metadata": metadata}), page_file);
        crate::renderer::lecture_page(&source, &knowledge, &lecture, figures.as_ref(), &look, false).map(Some)
    } else {
        let (source, knowledge, presentation, figures) = page_records(folder)?;
        crate::renderer::study_page(&source, &knowledge, &presentation, figures.as_ref()).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R2 and AC-P22: on the page of a document a passage is named by its place. No note has a gap where an id was, and none has
    /// a word of the program's own language. The first line is the note of the baseline run that read "(-124)".
    #[test]
    fn a_note_of_a_document_names_places_and_has_no_gap() {
        let passages: Vec<Value> = (1..=130).map(|at| json!({"id": format!("s{at:06}"), "text": if at == 5 { "The file raw_data holds it." } else { "Text." }})).collect();
        let mut places = serde_json::Map::new();
        for at in 1..=130 {
            places.insert(format!("s{at:06}"), json!([[at / 20 + 1]]));
        }
        let source = json!({"snippets": passages, "metadata": {crate::sections::FIELD: {"version": 1, "step": "outline", "aside": {}, "stops": [], "places": places,
            "sections": [{"title": "3.4. Fatty acids", "level": 2, "page": 6, "from": "s000100"}, {"title": "Conclusions", "level": 1, "page": 7, "from": "s000126"}]}}});
        let shown = |note: &str, language: &str| {
            let knowledge = json!({"language": language, "units": [{"id": "extraction_0000_u1", "title": "Roasting", "caveats": []}], "relationships": [], "limitations": [note]});
            labelled(&source, &knowledge).map_or(note.to_string(), |knowledge| knowledge["limitations"][0].as_str().unwrap_or("(nothing)").to_string())
        };
        for (note, expected) in [
            ("The table (s000120-124) has no unit.", "The table (section 3.4, page 7) has no unit."),
            ("The table (s000118–s000121) has no unit.", "The table (section 3.4, pages 6–7) has no unit."),
            ("In passage s000121, the authors only claim this.", "In section 3.4, page 7, the authors only claim this."),
            ("s000121 says otherwise.", "Section 3.4, page 7 says otherwise."),
            ("Source review: s000121 says otherwise.", "Source review: Section 3.4, page 7 says otherwise."),
            ("See s000121, s000122 and s000127.", "See section 3.4, page 7; section “Conclusions”, page 7."),
            ("See `s000121`, `s000122`.", "See section 3.4, page 7."),
            ("See s000121.p002 for it.", "See section 3.4, page 7 for it."),
            ("Unknown (s000900-904) here.", "Unknown here."),
            ("In s000900, the authors guess.", "The authors guess."),
            ("Set needs_visual to true.", "Set the original figure is needed to true."),
            ("The `snippet_ids` miss it.", "The cited passages miss it."),
            ("Its evidence_kind is weak, as raw_data shows.", "Its evidence kind is weak, as raw_data shows."),
            ("extraction_0000_u1: s000121 is weak.", "“Roasting”: section 3.4, page 7 is weak."),
            ("Between 120-124 °C it holds.", "Between 120-124 °C it holds."),
        ] {
            assert_eq!(shown(note, "en"), expected, "{note}");
        }
        for (note, expected) in [
            ("Bảng (s000120-124) không có đơn vị.", "Bảng (mục 3.4, trang 7) không có đơn vị."),
            ("Theo đoạn s000121, tác giả chỉ suy đoán.", "Theo mục 3.4, trang 7, tác giả chỉ suy đoán."),
            ("Source review: các đoạn s000121 đến s000127 nêu khác.", "Kiểm tra nguồn: Mục 3.4, trang 7; mục “Conclusions”, trang 7 nêu khác."),
            ("Đoạn s000121 đánh dấu needs_visual.", "Mục 3.4, trang 7 đánh dấu cần xem hình gốc."),
        ] {
            assert_eq!(shown(note, "vi"), expected, "{note}");
        }
    }

    /// A small piece: two ideas, one relationship, three passages (one without a time) and a frame read from the screen.
    fn piece() -> (Value, Value) {
        let source = json!({
            "snippets": [
                {"id": "s000003", "text": "a", "start": 63.0},
                {"id": "s000008", "text": "b", "start": 301.5},
                {"id": "s000009", "text": "c", "start": null},
                {"id": "s000100", "text": "d", "start": 3725.0},
            ],
            "screen_snippets": [{"id": "screen-000002", "second": 125.0}],
        });
        let knowledge = json!({
            "language": "vi",
            "units": [
                {"id": "extraction_0000_u1", "title": "Lưu lượng gió"},
                {"id": "extraction_0000_u2", "title": "Truyền nhiệt  đối lưu"},
                {"id": "s00g0000_p1", "title": "Phần tổng hợp"},
                {"id": "u1", "title": "Ý cũ"},
            ],
            "relationships": [
                {"id": "extraction_0000_r1", "source": "extraction_0000_u1", "target": "extraction_0000_u2", "label": "tăng"},
            ],
        });
        (source, knowledge)
    }

    fn shown(note: &str, language: &str) -> Option<String> {
        let (source, knowledge) = piece();
        let mut knowledge = knowledge;
        knowledge["language"] = json!(language);
        relabel(note, &Names::new(&source, &knowledge), language == "vi")
    }

    fn vi(note: &str) -> String {
        shown(note, "vi").expect("something is left of the note")
    }

    #[test]
    fn an_idea_id_becomes_its_title_in_quotation_marks() {
        assert_eq!(vi("Trong extraction_0000_u1, nhận định này chưa có số liệu."), "Trong “Lưu lượng gió”, nhận định này chưa có số liệu.");
        assert_eq!(vi("Ý s00g0000_p1 chỉ là suy luận."), "Ý “Phần tổng hợp” chỉ là suy luận.");
        // The title is one line, however it was saved.
        assert_eq!(vi("Xem extraction_0000_u2."), "Xem “Truyền nhiệt đối lưu”.");
    }

    #[test]
    fn a_relationship_id_becomes_the_relationship_as_the_page_names_it() {
        assert_eq!(
            vi("Mối quan hệ extraction_0000_r1 chỉ là suy luận."),
            "Mối quan hệ “Lưu lượng gió → tăng → Truyền nhiệt đối lưu” chỉ là suy luận."
        );
    }

    #[test]
    fn a_passage_id_becomes_its_time_mark() {
        assert_eq!(vi("nguồn (s000003) chỉ nêu một con số"), "nguồn (1:03) chỉ nêu một con số");
        assert_eq!(vi("s000008 nêu một ý, s000100 nêu ý khác"), "5:01 nêu một ý, 1:02:05 nêu ý khác");
        assert_eq!(vi("(s000003, s000008)"), "(1:03, 5:01)");
        assert_eq!(vi("khung hình screen-000002 ghi 4,2"), "khung hình 2:05 ghi 4,2");
        // A part of a long caption takes the time of the caption.
        assert_eq!(vi("đoạn s000003.p002 nói"), "đoạn 1:03 nói");
    }

    #[test]
    fn an_id_that_names_nothing_goes_with_its_punctuation_and_nothing_is_invented() {
        for (note, clean) in [
            ("nguồn (s000999) chỉ so sánh", "nguồn chỉ so sánh"),
            ("Trong extraction_0000_u9, nhận định này chỉ là suy luận", "Nhận định này chỉ là suy luận"),
            ("caveat này mới chỉ được ghi ở extraction_0000_u9.", "caveat này mới chỉ được ghi ở."),
            ("(s000999, s000003)", "(1:03)"),
            ("(s000003, s000999)", "(1:03)"),
            // A note that opened with an id that went opens with the next word, as a sentence.
            ("(s000998, s000999) rồi", "Rồi"),
            ("extraction_0000_u9: nguồn không nói rõ", "Nguồn không nói rõ"),
            ("s000009 nêu một ý", "Nêu một ý"),
            ("x (xem s000009 )", "x (xem)"),
            ("hai ý: extraction_0000_u9 và extraction_0000_u8", "hai ý: và"),
        ] {
            assert_eq!(vi(note), clean, "{note}");
        }
        // A passage that has no time names nothing either.
        assert_eq!(vi("ở s000009."), "ở.");
        // A note that was only an id is not shown.
        assert_eq!(shown("extraction_0000_u9", "vi"), None);
        assert_eq!(shown("(s000999).", "vi"), None);
    }

    /// `Trong s00g0000_p1, nhận định này...` with an id that names nothing must not read `Trong nhận định này...`,
    /// which says something else. The listed preposition that opened the note or the clause goes with the id and
    /// the comma; the word after them opens the sentence. Nothing else goes and no word is added.
    #[test]
    fn a_listed_preposition_that_led_a_removed_id_and_its_comma_goes_with_them() {
        // Vietnamese: every listed word, as a capital and as a small letter, with an id of each shape that names nothing.
        for (note, clean) in [
            ("Trong s01g0000_p9, nhận định này chỉ là lời người nói.", "Nhận định này chỉ là lời người nói."),
            ("Trong extraction_0000_u9, nhận định này chỉ là lời người nói.", "Nhận định này chỉ là lời người nói."),
            ("Ở s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("Tại s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("Theo s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("Với s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("trong s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("ở s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("tại s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("theo s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            ("với s000099, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            // A passage that has no time names nothing either.
            ("Theo s000009, người nói chỉ suy đoán.", "Người nói chỉ suy đoán."),
            // A clause inside a note: after a stop, a semicolon or a comma.
            ("Số liệu chưa rõ. Theo s000099, người nói chỉ suy đoán.", "Số liệu chưa rõ. Người nói chỉ suy đoán."),
            ("Số liệu chưa rõ; trong s000099, người nói chỉ suy đoán.", "Số liệu chưa rõ; người nói chỉ suy đoán."),
            ("Số liệu chưa rõ, theo s000099, người nói chỉ suy đoán.", "Số liệu chưa rõ, người nói chỉ suy đoán."),
            // Two ids that name nothing, set off by commas.
            ("Trong s000099, s000098, nhận định này chỉ là lời người nói.", "Nhận định này chỉ là lời người nói."),
            // After the app's own prefix.
            ("Source review: Theo s000099, người nói chỉ suy đoán.", "Kiểm tra nguồn: Người nói chỉ suy đoán."),
        ] {
            assert_eq!(vi(note), clean, "{note}");
        }
        // English: every listed word, and the two-word one.
        for (note, clean) in [
            ("In s000099, the speaker only claims this.", "The speaker only claims this."),
            ("At s000099, the speaker only claims this.", "The speaker only claims this."),
            ("Per s000099, the speaker only claims this.", "The speaker only claims this."),
            ("According to s000099, the speaker only claims this.", "The speaker only claims this."),
            ("For s000099, the speaker only claims this.", "The speaker only claims this."),
            ("in extraction_0000_u9, the speaker only claims this.", "The speaker only claims this."),
            ("according to s000099, the speaker only claims this.", "The speaker only claims this."),
            ("The figure is unclear. According to s000099, the speaker guessed.", "The figure is unclear. The speaker guessed."),
            ("The figure is unclear, according to s000099, the speaker guessed.", "The figure is unclear, the speaker guessed."),
            ("Source review: In s000099, the speaker guessed.", "Source review: The speaker guessed."),
        ] {
            assert_eq!(shown(note, "en").unwrap(), clean, "{note}");
        }
    }

    /// The rule is narrow: the words are the listed ones of the language of the piece, a whole word that opens a note
    /// or a clause, with the removed id and a comma straight after it. Nothing else changes.
    #[test]
    fn a_preposition_that_is_part_of_a_real_phrase_or_not_followed_by_a_removed_id_and_a_comma_stays() {
        for (note, clean) in [
            // No id at all: a real phrase that opens with a listed word stays whole.
            ("Theo dõi quý bốn, người nói chỉ suy đoán.", "Theo dõi quý bốn, người nói chỉ suy đoán."),
            ("Trong khi đó, người nói chỉ suy đoán.", "Trong khi đó, người nói chỉ suy đoán."),
            ("Với số liệu này, người nói chỉ suy đoán.", "Với số liệu này, người nói chỉ suy đoán."),
            // An id that names something: the preposition stays and the id becomes its words.
            ("Trong extraction_0000_u1, nhận định này chưa có số liệu.", "Trong “Lưu lượng gió”, nhận định này chưa có số liệu."),
            ("Theo s000003, người nói chỉ suy đoán.", "Theo 1:03, người nói chỉ suy đoán."),
            // A real phrase right before the removed id: the word before the id is not a listed one.
            ("Theo dõi s000099, người nói chỉ suy đoán.", "Theo dõi người nói chỉ suy đoán."),
            ("Trong khi s000099, người nói chỉ suy đoán.", "Trong khi người nói chỉ suy đoán."),
            // No comma after the removed id: the rule does not apply.
            ("Trong s000099 nhận định này chỉ là lời người nói.", "Trong nhận định này chỉ là lời người nói."),
            ("Theo s000099.", "Theo."),
            // Not a word of its own, or not at the start of a note or a clause.
            ("04Trong s000099, nhận định này chỉ là lời người nói.", "04Trong nhận định này chỉ là lời người nói."),
            ("Số liệu nằm trong s000099, theo người nói.", "Số liệu nằm trong theo người nói."),
            // The words of the other language are not read.
            ("In s000099, nhận định này chỉ là lời người nói.", "In nhận định này chỉ là lời người nói."),
        ] {
            assert_eq!(vi(note), clean, "{note}");
        }
        for (note, clean) in [
            ("In addition, the speaker only claims this.", "In addition, the speaker only claims this."),
            ("According to the speaker, the figure is a guess.", "According to the speaker, the figure is a guess."),
            ("For example, the figure is a guess.", "For example, the figure is a guess."),
            ("In extraction_0000_u1, the claim has no figure.", "In “Lưu lượng gió”, the claim has no figure."),
            ("Within s000099, the speaker only claims this.", "Within the speaker only claims this."),
            ("The note is not according to s000099, the speaker said.", "The note is not according to the speaker said."),
            ("In s000099 the speaker only claims this.", "In the speaker only claims this."),
            ("Trong s000099, the speaker only claims this.", "Trong the speaker only claims this."),
        ] {
            assert_eq!(shown(note, "en").unwrap(), clean, "{note}");
        }
        // A note is shown once: what was shown goes through again as it is.
        for note in ["Trong s000099, nhận định này chỉ là lời người nói.", "Theo s000099, người nói chỉ suy đoán."] {
            let first = vi(note);
            assert_eq!(vi(&first), first, "{note}");
        }
    }

    #[test]
    fn the_app_made_prefixes_are_replaced_in_the_same_way() {
        // `<id>: ` in front of a limitation: the label, or nothing.
        assert_eq!(vi("extraction_0000_u1: nguồn không có số liệu"), "“Lưu lượng gió”: nguồn không có số liệu");
        assert_eq!(vi("extraction_0000_r1: chỉ là suy luận"), "“Lưu lượng gió → tăng → Truyền nhiệt đối lưu”: chỉ là suy luận");
        assert_eq!(vi("extraction_0000_u9: chỉ là suy luận"), "Chỉ là suy luận");
        // An id of an older shape counts at the start of a note when it is exactly an idea of the piece.
        assert_eq!(vi("u1: chỉ là suy luận"), "“Ý cũ”: chỉ là suy luận");
        assert_eq!(vi("u7: chỉ là suy luận"), "u7: chỉ là suy luận");
        assert_eq!(vi("Xem u1 trong bài"), "Xem u1 trong bài", "an old shape is not read inside a sentence");
        // `Source review:` follows the language of the piece.
        assert_eq!(vi("Source review: s000003 nêu khác"), "Kiểm tra nguồn: 1:03 nêu khác");
        assert_eq!(vi("Source review: không có số liệu"), "Kiểm tra nguồn: không có số liệu");
        assert_eq!(shown("Source review: s000003 says otherwise", "en").unwrap(), "Source review: 1:03 says otherwise");
        assert_eq!(shown("Source review: no figures", "en").unwrap(), "Source review: no figures");
        // Only the exact prefix at the start.
        assert_eq!(vi("Ghi chú: Source review: không có"), "Ghi chú: Source review: không có");
        assert_eq!(vi("source review: không có"), "source review: không có");
    }

    #[test]
    fn ordinary_words_and_numbers_are_never_touched() {
        for note in [
            "Số liệu minh họa: 4,2 tỷ đồng, s1 và s12345 không phải mã",
            "The extraction step ran 0000 times; extraction_0000 is not an idea",
            "screen-1 and screen-12345 are words, not frames",
            "as000001 and s000001x and _s000001 are parts of longer words",
            "s00g000_p1 has too few digits; s0g0000_p1 too; extraction_000_u1 too",
            "Dùng s hoặc e hoặc extraction hoặc screen riêng lẻ",
            "Nhóm 12:30, mốc 5:01 và 1:02:05 giữ nguyên.",
        ] {
            assert_eq!(vi(note), note);
            assert_eq!(shown(note, "en").unwrap(), note);
        }
    }

    #[test]
    fn a_hostile_title_is_only_text_and_carries_no_id_into_the_note() {
        let (source, mut knowledge) = piece();
        knowledge["units"][0]["title"] = json!("<img src=x onerror=alert(1)> & \"x\" s000003 extraction_0000_u2");
        let names = Names::new(&source, &knowledge);
        let note = relabel("Xem extraction_0000_u1 nhé", &names, true).unwrap();
        // Escaping is the job of the page and the deck (they escape every note as text); here nothing is read as markup
        // or as an id, and the label is never read again.
        assert_eq!(note, "Xem “<img src=x onerror=alert(1)> & \"x\"” nhé");
        assert!(relabel(&note, &names, true).is_some_and(|again| again == note), "relabelling is idempotent");
    }

    #[test]
    fn labelling_copies_nothing_when_no_note_changes_and_changes_only_the_notes() {
        let (source, mut knowledge) = piece();
        knowledge["main_conclusion_caveats"] = json!(["Không có mã nào ở đây."]);
        knowledge["limitations"] = json!(["Một giới hạn thường."]);
        knowledge["units"][0]["caveats"] = json!(["Cũng không có."]);
        assert!(labelled(&source, &knowledge).is_none());
        assert!(!needs_labels(&knowledge));

        knowledge["main_conclusion_caveats"] = json!(["Kết luận bỏ phạm vi (s000003).", "s000999"]);
        knowledge["limitations"] = json!(["extraction_0000_u2: thiếu số liệu", "Một giới hạn thường."]);
        knowledge["units"][0]["caveats"] = json!(["Source review: xem s000008", "Cũng không có."]);
        knowledge["relationships"][0]["caveats"] = json!(["Source review: extraction_0000_r1 là suy luận"]);
        let after = labelled(&source, &knowledge).expect("notes changed");
        assert!(needs_labels(&knowledge));
        assert_eq!(after["main_conclusion_caveats"], json!(["Kết luận bỏ phạm vi (1:03)."]));
        assert_eq!(after["limitations"], json!(["“Truyền nhiệt đối lưu”: thiếu số liệu", "Một giới hạn thường."]));
        assert_eq!(after["units"][0]["caveats"], json!(["Kiểm tra nguồn: xem 5:01", "Cũng không có."]));
        assert_eq!(after["relationships"][0]["caveats"], json!(["Kiểm tra nguồn: “Lưu lượng gió → tăng → Truyền nhiệt đối lưu” là suy luận"]));
        // Nothing else moved.
        let mut restored = after.clone();
        for (key, value) in [("main_conclusion_caveats", &knowledge["main_conclusion_caveats"]), ("limitations", &knowledge["limitations"])] {
            restored[key] = value.clone();
        }
        restored["units"][0]["caveats"] = knowledge["units"][0]["caveats"].clone();
        restored["relationships"][0]["caveats"] = knowledge["relationships"][0]["caveats"].clone();
        assert_eq!(restored, knowledge);
        // The stored record is untouched, and a shown note needs no further change.
        assert!(knowledge["limitations"][0].as_str().unwrap().starts_with("extraction_0000_u2"));
        assert!(labelled(&source, &after).is_none());
    }

    #[test]
    fn the_english_prefix_alone_changes_a_vietnamese_piece_and_not_an_english_one() {
        let (source, mut knowledge) = piece();
        knowledge["units"][0]["caveats"] = json!(["Source review: không có số liệu"]);
        assert_eq!(labelled(&source, &knowledge).unwrap()["units"][0]["caveats"], json!(["Kiểm tra nguồn: không có số liệu"]));
        knowledge["language"] = json!("en");
        assert!(labelled(&source, &knowledge).is_none());
    }

    // The page, the deck and the view-time redraw, on the piece of `test_notes` (the coffee piece of the browser specs
    // with the app's own ids in its review notes).

    use crate::test_notes::{self, leftover_ids, visible_text, Bundle};

    fn spec() -> Value {
        serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).unwrap()
    }

    fn noted() -> Bundle {
        test_notes::piece(&spec()).unwrap()
    }

    /// The `learning-data` the reader script is given, as the page carries it.
    fn data_of(page: &str) -> Value {
        let open = r#"<script type="application/json" id="learning-data">"#;
        let start = page.find(open).expect("the page carries its data") + open.len();
        serde_json::from_str(&page[start..start + page[start..].find("</script>").unwrap()]).unwrap()
    }

    fn flat(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn by_id<'a>(knowledge: &'a Value, list: &str, id: &str) -> &'a Value {
        knowledge[list].as_array().unwrap().iter().find(|item| item["id"] == id).unwrap_or_else(|| panic!("{id} is missing"))
    }

    fn all_notes(knowledge: &Value) -> Vec<String> {
        let mut notes: Vec<String> = Vec::new();
        let mut take = |list: &Value| notes.extend(list.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string));
        take(&knowledge["main_conclusion_caveats"]);
        take(&knowledge["limitations"]);
        for field in ["units", "relationships"] {
            for item in knowledge[field].as_array().into_iter().flatten() {
                take(&item["caveats"]);
            }
        }
        notes
    }

    /// The saved piece does name ids (so the test is not empty), the study page data carries every note in words and
    /// says in each what it said before, and no id of the app's shapes is left in a note or in the page text.
    #[test]
    fn a_study_page_shows_no_internal_id_in_a_note_and_each_note_says_the_same_in_words() {
        let piece = noted();
        assert!(all_notes(&piece.knowledge).iter().any(|note| !leftover_ids(note).is_empty()));
        let page = crate::renderer::study_page(&piece.source, &piece.knowledge, &piece.presentation, None).unwrap();
        let data = data_of(&page);
        let knowledge = &data["knowledge"];
        assert_eq!(by_id(knowledge, "units", "extraction_0000_u1")["caveats"], json!([test_notes::UNIT_NOTE_SHOWN]));
        assert_eq!(by_id(knowledge, "relationships", "extraction_0000_r1")["caveats"], json!([test_notes::RELATIONSHIP_NOTE_SHOWN]));
        assert_eq!(knowledge["main_conclusion_caveats"], json!(test_notes::CONCLUSION_NOTES_SHOWN));
        let limitations = knowledge["limitations"].as_array().unwrap();
        assert_eq!(&limitations[..5], &test_notes::LIMITATIONS_SHOWN.map(|note| json!(note))[..]);
        assert_eq!(limitations[5], piece.knowledge["limitations"][5], "a note without an id is as it was");
        for note in all_notes(knowledge) {
            assert!(leftover_ids(&note).is_empty(), "{note}");
        }
        // What a reader sees without scripts: the notes under each idea, and the source with time marks in front.
        let text = visible_text(&page);
        assert!(leftover_ids(&text).is_empty(), "{:?}", leftover_ids(&text));
        assert!(flat(&text).contains(test_notes::UNIT_NOTE_SHOWN));
        assert!(page.contains(&format!(r#"<p class="caveat">{}</p>"#, test_notes::UNIT_NOTE_SHOWN)));
        assert!(page.contains("<p><b>3:30</b> ") && page.contains("<p><b>0:00</b> "), "a passage has its time mark in front");
        assert!(!page.contains("<b>s0"), "no passage id is printed in bold");
        // The saved records are as they were.
        assert!(piece.knowledge["limitations"][0].as_str().unwrap().starts_with("extraction_0000_u1:"));
        assert!(by_id(&piece.knowledge, "units", "extraction_0000_u1")["caveats"][0].as_str().unwrap().starts_with("Source review:"));
    }

    /// The deck, in its three drawings: the speaker notes (caveats of the ideas a slide cites), the summary slide
    /// (caveats of the main conclusion) and the limits slide.
    #[test]
    fn a_deck_shows_no_internal_id_in_its_notes_summary_and_limits() {
        let piece = noted();
        for editable in [false, true] {
            let page = crate::renderer::lecture_page(&piece.source, &piece.knowledge, &piece.lecture, None, "forest", editable).unwrap();
            let text = visible_text(&page);
            assert!(leftover_ids(&text).is_empty(), "edit {editable}: {:?}", leftover_ids(&text));
            let text = flat(&text);
            let wanted = [test_notes::UNIT_NOTE_SHOWN, test_notes::CONCLUSION_NOTES_SHOWN[0], test_notes::CONCLUSION_NOTES_SHOWN[1]];
            for note in wanted.iter().chain(test_notes::LIMITATIONS_SHOWN.iter()) {
                assert!(text.contains(note), "edit {editable}: {note}");
            }
        }
        // A deck drawn from the other id shape of the synthesis, and a note that is only an id, loses nothing readable.
        let mut other = noted();
        other.knowledge["limitations"] = json!(["s000099", "(s000098)", "Còn lại một giới hạn."]);
        let page = crate::renderer::lecture_page(&other.source, &other.knowledge, &other.lecture, None, "forest", false).unwrap();
        assert!(flat(&visible_text(&page)).contains("Còn lại một giới hạn."));
        assert!(leftover_ids(&visible_text(&page)).is_empty());
    }

    /// A piece whose notes hold no id (and no English prefix in a Vietnamese piece) is drawn as it was: nothing is
    /// copied or changed, so the page data holds the notes exactly as saved.
    #[test]
    fn a_piece_without_such_notes_is_drawn_with_its_notes_as_saved() {
        let figures = &spec()["figures"];
        let (source, knowledge, presentation, lecture) =
            (figures["source"].clone(), figures["knowledge"].clone(), figures["presentation"].clone(), figures["lecture"].clone());
        assert!(labelled(&source, &knowledge).is_none());
        let page = crate::renderer::study_page(&source, &knowledge, &presentation, None).unwrap();
        let shown = &data_of(&page)["knowledge"];
        for key in ["main_conclusion_caveats", "limitations", "units", "relationships"] {
            assert_eq!(shown[key], knowledge[key], "{key}");
        }
        let deck = crate::renderer::lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        assert!(flat(&visible_text(&deck)).contains(knowledge["limitations"][0].as_str().unwrap()));
    }

    /// The notes of the fixture deck `recap-run3` (text a live run wrote, naming ids of its own piece): when the
    /// ideas and passages they name are in the piece, each note is the same sentence with the id replaced by its
    /// label and nothing else changed.
    #[test]
    fn the_notes_of_a_real_run_say_the_same_with_their_labels_in_place() {
        let spec = spec();
        let run = spec["overflow"]["decks"].as_array().unwrap().iter().find(|deck| deck["name"] == "recap-run3").unwrap();
        let mut piece = noted();
        for key in ["main_conclusion_caveats", "limitations"] {
            piece.knowledge[key] = run["knowledge"][key].clone();
        }
        let shown = labelled(&piece.source, &piece.knowledge).expect("the run names ids");
        let relationship = "“Truyền nhiệt đối lưu → làm RoR tăng → Tốc độ tăng nhiệt (RoR)”";
        let words = |note: &Value| -> String {
            note.as_str()
                .unwrap()
                .replace("extraction_0000_r2", relationship)
                .replace("extraction_0000_u4", "“Tốc độ tăng nhiệt (RoR)”")
                .replace("extraction_0000_u1", "“Ba đường truyền nhiệt”")
                .replace("s000001", "0:00")
                .replace("s000006", "2:30")
                .replace("s000008", "3:30")
        };
        for key in ["main_conclusion_caveats", "limitations"] {
            let (raw, now) = (piece.knowledge[key].as_array().unwrap(), shown[key].as_array().unwrap());
            assert_eq!(raw.len(), now.len(), "{key}: no note is lost");
            for (before, after) in raw.iter().zip(now) {
                assert_eq!(&words(before), after.as_str().unwrap(), "{key}");
            }
        }
        assert!(shown["limitations"][0].as_str().unwrap().contains(relationship));
        // The words are the piece's own: the page and the deck of the whole piece show none of the ids.
        let page = crate::renderer::study_page(&piece.source, &piece.knowledge, &piece.presentation, None).unwrap();
        let deck = crate::renderer::lecture_page(&piece.source, &piece.knowledge, &piece.lecture, None, "forest", false).unwrap();
        for html in [page, deck] {
            assert!(leftover_ids(&visible_text(&html)).is_empty());
        }
    }

    /// A title with markup, used as a label, stays text: the page and the deck escape it, and it carries no id.
    #[test]
    fn a_hostile_title_used_as_a_label_stays_inert_in_the_page_and_the_deck() {
        let mut piece = noted();
        let hostile = "<img src=x onerror=alert(1)> \"q\" & s000003";
        let unit = piece.knowledge["units"].as_array_mut().unwrap().iter_mut().find(|unit| unit["id"] == "extraction_0000_u3").unwrap();
        unit["title"] = json!(hostile);
        let page = crate::renderer::study_page(&piece.source, &piece.knowledge, &piece.presentation, None).unwrap();
        let deck = crate::renderer::lecture_page(&piece.source, &piece.knowledge, &piece.lecture, None, "forest", false).unwrap();
        for html in [&page, &deck] {
            assert!(!html.contains("<img src=x onerror"), "markup came through");
        }
        let note = by_id(&data_of(&page)["knowledge"], "units", "extraction_0000_u1")["caveats"][0].as_str().unwrap().to_string();
        assert!(note.contains("“<img src=x onerror=alert(1)> \"q\" &”"), "{note}");
        assert!(page.contains("&lt;img src=x onerror=alert(1)&gt; &quot;q&quot; &amp;”"), "the no-script text escapes it");
        assert!(deck.contains("&lt;img src=x onerror=alert(1)&gt; &quot;q&quot; &amp;”"), "the speaker notes escape it");
    }

    /// A folder like the app's own for one piece: the records beside the page.
    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(piece: &Bundle, deck: bool) -> Folder {
            let folder = std::env::temp_dir().join(format!("distill-notes-test-{}", crate::random_hex(8)));
            std::fs::create_dir_all(&folder).unwrap();
            let mut records = vec![("source.json", &piece.source), ("knowledge.json", &piece.knowledge)];
            records.push(if deck { ("lecture.json", &piece.lecture) } else { ("presentation.json", &piece.presentation) });
            for (name, value) in records {
                crate::pipeline::write_json(&folder.join(name), value).unwrap();
            }
            Folder(folder)
        }

        fn page(&self) -> std::path::PathBuf {
            self.0.join("page.html")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// An old page (drawn before this change) shows the notes in words when it is viewed, drawn from its records;
    /// a page with no id in its notes, and a page whose records cannot be read, are returned as saved.
    #[test]
    fn a_saved_page_is_drawn_again_from_its_records_only_when_a_note_needs_words() {
        let stale = "<!doctype html><title>saved long ago</title>".to_string();
        let study = Folder::new(&noted(), false);
        redraw(&study.page(), &json!({"output_format": "study"})).unwrap();
        let page = redrawn(&study.page(), &json!({"output_format": "study"}), stale.clone());
        assert!(page.starts_with("<!doctype html>") && page != stale);
        assert!(leftover_ids(&visible_text(&page)).is_empty());
        assert_eq!(data_of(&page)["knowledge"]["main_conclusion_caveats"], json!(test_notes::CONCLUSION_NOTES_SHOWN));

        let deck = Folder::new(&noted(), true);
        let metadata = json!({"output_format": "lecture", "slide_theme": "maroon"});
        let page = redrawn(&deck.page(), &metadata, stale.clone());
        assert!(page.contains(r#"data-look="maroon""#), "the deck keeps its look");
        assert!(flat(&visible_text(&page)).contains(test_notes::UNIT_NOTE_SHOWN));
        assert!(leftover_ids(&visible_text(&page)).is_empty());

        // The records are not touched by a view, and no file is written.
        assert!(!study.page().exists() && !deck.page().exists());
        let saved = std::fs::read_to_string(deck.0.join("knowledge.json")).unwrap();
        assert!(saved.contains("extraction_0000_u1: nguồn không nêu số liệu đo (s000008)."));

        // No id in a note: the saved page is returned as it is, whatever the records hold.
        let figures = &spec()["figures"];
        let plain = Bundle {
            source: figures["source"].clone(),
            knowledge: figures["knowledge"].clone(),
            presentation: figures["presentation"].clone(),
            lecture: figures["lecture"].clone(),
        };
        let folder = Folder::new(&plain, true);
        assert_eq!(redrawn(&folder.page(), &metadata, stale.clone()), stale);

        // Records that cannot be read: the saved page is returned.
        std::fs::remove_file(study.0.join("presentation.json")).unwrap();
        assert_eq!(redrawn(&study.page(), &json!({"output_format": "study"}), stale.clone()), stale);
        std::fs::remove_file(deck.0.join("lecture.json")).unwrap();
        assert_eq!(redrawn(&deck.page(), &metadata, stale.clone()), stale);
        assert_eq!(redrawn(&std::env::temp_dir().join("distill-notes-test-missing").join("page.html"), &metadata, stale.clone()), stale);
    }
}
