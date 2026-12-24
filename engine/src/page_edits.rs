//! Edit mode for the interactive page (change `editor-finishing`, M2): a person changes the page's texts in place and
//! the page is drawn again from its records.
//!
//! The texts of the ideas, the overview and the limitations are saved in knowledge.json and a view's title in
//! presentation.json, where the page has always read them. What only a person sets, such as a page title that is not
//! the source's own, is saved under one key of presentation.json, `page_edits`: it is written only where a person set
//! something, the AI's presentation contract refuses it, and source.json is never written. Every save names the
//! records it was made from (`records_version`) and keeps what it replaced in edit-history.json, as a deck does.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::ask_ai::{Selection, Text};
use crate::deck_edits::{DeckFailure, EditError, AI_TEXTS, HISTORY, HISTORY_STEPS};
use crate::{digest_page, figures, models, note_labels, page_hidden, pipeline, renderer};

/// The key of a saved presentation that holds what a person set on the page.
pub const EDITS: &str = "page_edits";
/// The longest text of each place. The ideas' limits are those of the schema; the records set none for the others, so
/// they get a limit a page can still show. (Builder decision.)
const TITLE_LIMIT: usize = 250;
const TEXT_LIMIT: usize = 4000;
const IDEA_LIMITS: [(&str, usize); 3] = [("title", 180), ("summary", 900), ("explanation", 4000)];

const UNSAVEABLE: &str = "These changes cannot be saved. Cancel, then edit it again.";

/// What a save or a step did: the files are written, and the library still has to take the title. The caller holds
/// one gate over both, so two saves never mix (`page_edit_routes`).
pub struct Saved {
    /// How many things changed; 0 when nothing was written.
    pub changed: usize,
    pub title: LibraryTitle,
    replaced: Replaced,
}

/// The name of the page in the library after this work.
#[derive(Debug, PartialEq)]
pub enum LibraryTitle {
    /// The page has no title of its own and had none: the library's row is not touched.
    Keep,
    Page(String),
    /// The page's own title was cleared: the library names it by its source again.
    /// Holds the source's title, for a row that does not know it.
    Source(String),
}

/// The files of a page as they were before a write; `None` for one that was not there.
struct Replaced(Vec<(PathBuf, Option<Vec<u8>>)>);

impl Replaced {
    fn put_back(&self) {
        for (file, bytes) in &self.0 {
            let _ = match bytes {
                Some(bytes) => std::fs::write(file, bytes),
                None => std::fs::remove_file(file),
            };
        }
    }
}

impl Saved {
    /// Takes the whole save back, for a library that cannot take the title.
    pub fn put_back(&self) {
        self.replaced.put_back();
    }
}

pub fn not_saved() -> DeckFailure {
    EditError::new("The page could not be saved. Nothing was changed.", 500).into()
}

fn refused(message: &str) -> EditError {
    EditError::new(message, 422)
}

fn changed_elsewhere() -> EditError {
    EditError::new("This page changed in another window. Cancel, then edit it again.", 409)
}

fn not_editable() -> EditError {
    refused("This text cannot be edited.")
}

/// The person's settings on the page, checked. `None` when nothing is set: the key is then not written.
fn normalize_edits(edits: &Value) -> Result<Option<Value>, String> {
    let map = edits.as_object().ok_or("page_edits must be an object")?;
    if let Some(key) = map.keys().find(|key| !["title", "hidden", AI_TEXTS].contains(&key.as_str())) {
        return Err(format!("page_edits has an unknown field {key}"));
    }
    let mut out = Map::new();
    if let Some(title) = map.get("title") {
        let title = title.as_str().map(str::trim).filter(|title| !title.is_empty()).ok_or("the page title must be a text")?;
        out.insert("title".into(), json!(title));
    }
    if let Some(hidden) = map.get("hidden") {
        let hidden = page_hidden::normalize(hidden)?;
        if !hidden.is_empty() {
            out.insert("hidden".into(), json!(hidden));
        }
    }
    // The texts the AI rewrote that no person has typed over or accepted yet (M3). Only the edit page shows them.
    if let Some(written) = map.get(AI_TEXTS) {
        let fields = written.as_array().filter(|fields| fields.iter().all(|field| field.as_str().is_some_and(|field| !field.is_empty() && field.len() <= 160)));
        let fields = fields.ok_or("ai_texts must name texts of the page")?;
        if !fields.is_empty() {
            out.insert(AI_TEXTS.into(), json!(fields));
        }
    }
    Ok((!out.is_empty()).then_some(Value::Object(out)))
}

/// A presentation as it is saved: the AI's contract, and beside it what a person set on the page.
pub fn normalize_saved_presentation(presentation: &mut Value) -> Result<(), String> {
    let edits = presentation.as_object_mut().and_then(|map| map.shift_remove(EDITS));
    models::normalize_presentation(presentation)?;
    if let Some(edits) = edits {
        if let Some(edits) = normalize_edits(&edits)? {
            presentation[EDITS] = edits;
        }
    }
    Ok(())
}

/// The records a page is drawn from when a person set something on it.
pub struct Shown {
    pub source: Value,
    pub knowledge: Value,
    pub presentation: Value,
    pub figures: Option<Value>,
    /// What the page's script must know about the parts that are left out; empty when it need not know anything.
    pub left_out: Value,
}

/// What the page shows of its records, or `None` when nobody set anything on it (it is then drawn as it always was).
/// Hidden parts are left out, except in edit mode, where a person must see them to show them again.
pub fn shown(source: &Value, knowledge: &Value, presentation: &Value, figures: Option<&Value>, editing: bool) -> Option<Shown> {
    let edits = presentation.get(EDITS)?;
    let mut shown =
        Shown { source: source.clone(), knowledge: knowledge.clone(), presentation: presentation.clone(), figures: figures.cloned(), left_out: json!({}) };
    if let Some(map) = shown.presentation.as_object_mut() {
        map.shift_remove(EDITS);
    }
    if let Some(title) = edits.get("title") {
        shown.source["title"] = title.clone();
    }
    let hidden = marks(edits);
    if !editing && !hidden.is_empty() {
        (shown.figures, shown.left_out) =
            page_hidden::leave_out(&mut shown.source, &mut shown.knowledge, &mut shown.presentation, figures, &hidden);
    }
    Some(shown)
}

/// Names the saved records an edit page was drawn from, so a save never lands on a page that changed since.
pub fn records_version(folder: &Path) -> Result<String, String> {
    let mut digest = Sha256::new();
    for name in ["presentation.json", "knowledge.json"] {
        digest.update(std::fs::read(folder.join(name)).map_err(|error| error.to_string())?);
    }
    Ok(digest.finalize().iter().take(8).map(|byte| format!("{byte:02x}")).collect())
}

/// The steps that can be undone and redone. A history that does not end at the page's current records is dropped.
fn load_history(folder: &Path, version: &str) -> Value {
    std::fs::read_to_string(folder.join(HISTORY))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(|saved| saved["head"] == version && saved["undo"].is_array() && saved["redo"].is_array())
        .unwrap_or_else(|| json!({"head": version, "undo": [], "redo": []}))
}

fn steps(history: &Value, way: &str) -> usize {
    history[way].as_array().map_or(0, Vec::len)
}

#[derive(Clone)]
struct Records {
    source: Value,
    knowledge: Value,
    presentation: Value,
    figures: Option<Value>,
}

impl Records {
    fn read(folder: &Path) -> Result<Self, String> {
        let (source, knowledge, presentation, figures) = note_labels::page_records(folder)?;
        Ok(Self { source, knowledge, presentation, figures })
    }

    fn page(&self) -> Result<String, String> {
        renderer::study_page(&self.source, &self.knowledge, &self.presentation, self.figures.as_ref())
    }

    /// The figures the page can draw. A chart is left out of a page when its cited ideas no longer state its values.
    fn drawable(&self) -> Result<usize, String> {
        let plan = figures::figure_plan_for_render(&self.knowledge, &self.source, self.figures.as_ref())?;
        Ok(plan.and_then(|plan| plan["figures"].as_array().map(Vec::len)).unwrap_or(0))
    }

    /// The text a field names. The page title is a setting of the page, not a text of the records.
    fn slot(&mut self, field: &str) -> Option<&mut Value> {
        fn item<'a>(list: &'a mut Value, id: &str) -> Option<&'a mut Value> {
            list.as_array_mut()?.iter_mut().find(|item| item["id"] == id)
        }
        let at = |list: &'_ str| list.parse::<usize>().ok();
        let knowledge = &mut self.knowledge;
        let slot = if field == "main_question" || field == "main_conclusion" {
            knowledge.get_mut(field)
        } else if let Some(index) = field.strip_prefix("limitations.") {
            knowledge.get_mut("limitations")?.get_mut(at(index)?)
        } else if let Some(index) = field.strip_prefix("overview.caveat.") {
            knowledge.get_mut("main_conclusion_caveats")?.get_mut(at(index)?)
        } else if let Some(rest) = field.strip_prefix("idea.") {
            if let Some((id, index)) = rest.rsplit_once(".caveat.") {
                item(knowledge.get_mut("units")?, id)?.get_mut("caveats")?.get_mut(at(index)?)
            } else {
                let (id, key) = rest.rsplit_once('.').filter(|(_, key)| IDEA_LIMITS.iter().any(|(name, _)| name == key))?;
                item(knowledge.get_mut("units")?, id)?.get_mut(key)
            }
        } else if let Some(rest) = field.strip_prefix("connection.") {
            let (id, index) = rest.rsplit_once(".caveat.")?;
            item(knowledge.get_mut("relationships")?, id)?.get_mut("caveats")?.get_mut(at(index)?)
        } else if let Some(rest) = field.strip_prefix("digest.") {
            digest_page::slot(knowledge, rest)
        } else {
            let id = field.strip_prefix("view.")?.strip_suffix(".title")?;
            item(self.presentation.get_mut("visuals")?, id)?.get_mut("title")
        };
        slot.filter(|slot| slot.is_string())
    }

    /// The text a field shows. A review note is read with its internal ids in words, as the page shows it.
    fn text(&self, field: &str) -> Result<String, EditError> {
        if field == "title" {
            let own = self.presentation.get(EDITS).and_then(|edits| edits.get("title"));
            return Ok(own.unwrap_or(&self.source["title"]).as_str().unwrap_or_default().to_string());
        }
        let mut shown = self.clone();
        if let Some(knowledge) = note_labels::labelled_in_place(&self.source, &self.knowledge) {
            shown.knowledge = knowledge;
        }
        let slot = shown.slot(field).ok_or_else(not_editable)?;
        Ok(slot.as_str().unwrap_or_default().to_string())
    }

    /// Puts a text in its place and gives back the one that was there.
    fn put(&mut self, field: &str, text: &str) -> Result<String, EditError> {
        let slot = self.slot(field).ok_or_else(not_editable)?;
        let old = slot.as_str().unwrap_or_default().to_string();
        *slot = json!(text);
        Ok(old)
    }

    fn edits(&self) -> Value {
        self.presentation.get(EDITS).cloned().unwrap_or(Value::Null)
    }

    fn set_edits(&mut self, edits: Value) {
        if let Some(map) = self.presentation.as_object_mut() {
            map.shift_remove(EDITS);
            if let Ok(Some(edits)) = normalize_edits(&edits) {
                map.insert(EDITS.into(), edits);
            }
        }
    }
}

fn marks(edits: &Value) -> Vec<Value> {
    edits["hidden"].as_array().cloned().unwrap_or_default()
}

fn limit(field: &str) -> usize {
    if field == "title" || field.starts_with("view.") {
        return TITLE_LIMIT;
    }
    if field.starts_with("idea.") && !field.contains(".caveat.") {
        if let Some((_, limit)) = IDEA_LIMITS.iter().find(|(name, _)| field.ends_with(&format!(".{name}"))) {
            return *limit;
        }
    }
    if let Some(rest) = field.strip_prefix("digest.") {
        return digest_page::limit(rest);
    }
    TEXT_LIMIT
}

/// An explanation keeps its lines and one empty line between paragraphs; every other text is one line.
pub(crate) fn clean(field: &str, text: &str) -> String {
    let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !(field.starts_with("idea.") && field.ends_with(".explanation")) {
        return one_line(text);
    }
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines().map(one_line) {
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_string()
}

/// The page in edit mode, drawn from its saved records with what the editing script needs to know.
pub fn edit_page(page: &Path) -> Result<String, DeckFailure> {
    let folder = page.parent().ok_or_else(|| DeckFailure::Read("the page has no folder".into()))?;
    let records = Records::read(folder).map_err(DeckFailure::Read)?;
    let version = records_version(folder).map_err(DeckFailure::Read)?;
    let history = load_history(folder, &version);
    let limits: Map<String, Value> = IDEA_LIMITS.iter().map(|(name, limit)| (name.to_string(), json!(limit))).collect();
    let plan = figures::figure_plan_for_render(&records.knowledge, &records.source, records.figures.as_ref()).map_err(DeckFailure::Read)?;
    let figures = plan.as_ref().and_then(|plan| plan["figures"].as_array().cloned()).unwrap_or_default();
    let mut marks = json!({
        "version": version,
        "history": [steps(&history, "undo"), steps(&history, "redo")],
        "hidden": marks(&records.edits()),
        // The ideas each figure needs, in the order the page draws the figures.
        "figures": figures.iter().map(|figure| json!({"id": figure["id"], "needs": page_hidden::figure_needs(figure, &records.knowledge)})).collect::<Vec<_>>(),
        "ai": records.edits()[AI_TEXTS].as_array().cloned().unwrap_or_default(),
        "limits": {"title": TITLE_LIMIT, "text": TEXT_LIMIT, "idea": limits},
    });
    if digest_page::page_data(&records.knowledge).is_some() {
        marks["limits"]["digest"] = digest_page::limits();
    }
    let page = renderer::study_page_for_edit(&records.source, &records.knowledge, &records.presentation, records.figures.as_ref(), &marks)
        .map_err(DeckFailure::Read)?;
    Ok(renderer::with_reading_place(&page))
}

/// Saves the changes of a person: each text in its place, the parts that are hidden from now on (`None` leaves them as
/// they are), and the page drawn again.
pub fn save(page: &Path, version: &str, changes: &[(String, String)], hidden: Option<&Value>) -> Result<Saved, DeckFailure> {
    let (folder, before) = open(page, version)?;
    let (after, step, changed) = edited(&before, changes, hidden)?;
    if changed == 0 {
        return Ok(Saved { changed: 0, title: LibraryTitle::Keep, replaced: Replaced(Vec::new()) });
    }
    let mut history = load_history(&folder, version);
    push(&mut history, "undo", step);
    history["redo"] = json!([]);
    write(page, &folder, &before, after, history, changed)
}

/// The records with the changes in them, the step that takes them back, and how many things changed.
fn edited(before: &Records, changes: &[(String, String)], hidden: Option<&Value>) -> Result<(Records, Value, usize), DeckFailure> {
    let mut after = before.clone();
    let mut texts = Map::new();
    let mut typed: Vec<&str> = Vec::new();
    let mut edits = match before.edits() {
        Value::Null => json!({}),
        edits => edits,
    };
    for (field, text) in changes {
        let text = clean(field, text);
        let limit = limit(field);
        if text.is_empty() {
            return Err(refused("A page text is empty. Type it again, or press Esc in it to put the old text back.").into());
        }
        if text.chars().count() > limit {
            return Err(refused(&format!("A page text is too long: its place holds at most {limit} characters.")).into());
        }
        if field == "title" {
            if before.text(field)? != text {
                typed.push(field);
            }
            // The source keeps its own title; the page's title is a setting of the page.
            if before.source["title"] == json!(text) {
                edits.as_object_mut().map(|map| map.shift_remove("title"));
            } else {
                edits["title"] = json!(text);
            }
            continue;
        }
        let old = after.put(field, &text)?;
        if old != text {
            texts.entry(field.clone()).or_insert(json!(old));
            typed.push(field);
        }
    }
    let was = marks(&edits);
    let now = match hidden {
        Some(hidden) => page_hidden::normalize(hidden).map_err(|_| refused(UNSAVEABLE))?,
        None => was.clone(),
    };
    page_hidden::check(&after.knowledge, &after.presentation, after.figures.as_ref(), &now)?;
    let toggled = was.iter().filter(|mark| !now.contains(mark)).count() + now.iter().filter(|mark| !was.contains(mark)).count();
    edits["hidden"] = json!(now);
    // A text a person types over is no longer the AI's.
    if let Some(written) = edits.get_mut(AI_TEXTS).and_then(Value::as_array_mut) {
        written.retain(|field| !typed.iter().any(|typed| field == typed));
    }
    after.set_edits(edits);
    let changed = texts.len() + toggled + usize::from(after.edits()["title"] != before.edits()["title"]);
    Ok((after, json!({"texts": texts, "edits": before.edits()}), changed))
}

// Ask AI (M3, `ask_ai`).

/// The texts of an ask as the person sees them, with the typing that is not saved yet.
pub fn selection(page: &Path, version: &str, changes: &[(String, String)], fields: &[String]) -> Result<Selection, DeckFailure> {
    let (_, records) = open(page, version)?;
    let mut selection = Selection::default();
    for field in fields {
        let typed = changes.iter().rev().find(|(changed, _)| changed == field).map(|(_, text)| clean(field, text));
        let saved = records.text(field)?;
        let text = typed.unwrap_or(saved);
        if !text.trim().is_empty() {
            selection.texts.push(Text { field: field.clone(), text, limit: limit(field) });
        }
    }
    Ok(selection.checked()?)
}

fn pairs(answer: &[Value]) -> Vec<(String, String)> {
    let text = |item: &Value, key: &str| item[key].as_str().unwrap_or_default().to_string();
    answer.iter().map(|item| (text(item, "field"), text(item, "text"))).collect()
}

/// Whether the page can hold the answer: the contract of the records, and each chart still finds its numbers.
pub fn takes(page: &Path, version: &str, answer: &[Value]) -> Result<(), DeckFailure> {
    let (_, before) = open(page, version)?;
    let (after, _, _) = edited(&before, &pairs(answer), None)?;
    drawn(&before, after).map(|_| ())
}

/// Puts the answer into the page and draws it again. What was not saved yet goes in too, as a step of its own below the
/// AI's, so Undo takes back the AI's texts alone.
pub fn save_answer(page: &Path, version: &str, changes: &[(String, String)], hidden: Option<&Value>, answer: &[Value]) -> Result<Saved, DeckFailure> {
    let changed_since = || DeckFailure::from(EditError::new(crate::ask_ai::CHANGED, 409));
    let (folder, before) = match open(page, version) {
        Err(DeckFailure::Edit(error)) if error.status == 409 => return Err(changed_since()),
        opened => opened?,
    };
    let (own, own_step, own_changes) = edited(&before, changes, hidden)?;
    for item in answer {
        if own.text(item["field"].as_str().unwrap_or_default())? != item["before"].as_str().unwrap_or_default() {
            return Err(changed_since());
        }
    }
    let texts = pairs(answer);
    let (mut after, step, changed) = edited(&own, &texts, None)?;
    if changed == 0 {
        return Err(changed_since());
    }
    let mut edits = match after.edits() {
        Value::Null => json!({}),
        edits => edits,
    };
    let mut written = edits[AI_TEXTS].as_array().cloned().unwrap_or_default();
    written.extend(texts.into_iter().map(|(field, _)| json!(field)));
    edits[AI_TEXTS] = json!(written);
    after.set_edits(edits);
    let mut history = load_history(&folder, version);
    if own_changes > 0 {
        // The person's own work is a state Undo comes back to, so it must be one the page can be drawn from.
        drawn(&before, own)?;
        push(&mut history, "undo", own_step);
    }
    push(&mut history, "undo", step);
    history["redo"] = json!([]);
    write(page, &folder, &before, after, history, own_changes + changed)
}

/// Takes the mark "AI edit" off texts the person read and accepts. No text changes, so it is no step of the history,
/// and the page is not drawn again. Returns the version of the records now.
pub fn accept(page: &Path, version: &str, fields: &[String]) -> Result<String, DeckFailure> {
    let (folder, mut records) = open(page, version)?;
    let mut history = load_history(&folder, version);
    let mut edits = records.edits();
    if let Some(written) = edits.get_mut(AI_TEXTS).and_then(Value::as_array_mut) {
        written.retain(|field| !fields.iter().any(|accepted| field == accepted));
        records.set_edits(edits);
    }
    let failed = |_: String| not_saved();
    let write = |name: &str, value: &Value| pipeline::write_json(&folder.join(name), value).map_err(|error| failed(error.to_string()));
    write("presentation.json", &records.presentation)?;
    let now = records_version(&folder).map_err(failed)?;
    if folder.join(HISTORY).is_file() {
        history["head"] = json!(now);
        write(HISTORY, &history)?;
    }
    Ok(now)
}

/// Goes one saved edit back (`undo`) or forward again (`redo`).
pub fn step(page: &Path, version: &str, back: bool) -> Result<Saved, DeckFailure> {
    let (folder, before) = open(page, version)?;
    let (from, to) = if back { ("undo", "redo") } else { ("redo", "undo") };
    let mut history = load_history(&folder, version);
    let Some(step) = history[from].as_array_mut().and_then(Vec::pop) else {
        return Err(EditError::new(if back { "There is nothing to undo." } else { "There is nothing to redo." }, 409).into());
    };
    let mut after = before.clone();
    let mut texts = Map::new();
    for (field, text) in step["texts"].as_object().into_iter().flatten() {
        let old = after.put(field, text.as_str().unwrap_or_default())?;
        texts.insert(field.clone(), json!(old));
    }
    after.set_edits(step["edits"].clone());
    push(&mut history, to, json!({"texts": texts, "edits": before.edits()}));
    write(page, &folder, &before, after, history, 1)
}

fn open(page: &Path, version: &str) -> Result<(PathBuf, Records), DeckFailure> {
    let folder = page.parent().ok_or_else(|| DeckFailure::Read("the page has no folder".into()))?;
    let records = Records::read(folder).map_err(DeckFailure::Read)?;
    if records_version(folder).map_err(DeckFailure::Read)? != version {
        return Err(changed_elsewhere().into());
    }
    Ok((folder.to_path_buf(), records))
}

fn push(history: &mut Value, way: &str, step: Value) {
    if let Some(list) = history[way].as_array_mut() {
        list.push(step);
        let extra = list.len().saturating_sub(HISTORY_STEPS);
        list.drain(..extra);
    }
}

/// Checks the changed records and draws the page from them. Nothing is written.
fn drawn(before: &Records, mut after: Records) -> Result<(Records, String), DeckFailure> {
    let broken = |_: String| DeckFailure::from(refused(UNSAVEABLE));
    models::normalize_knowledge(&mut after.knowledge).map_err(broken)?;
    normalize_saved_presentation(&mut after.presentation).map_err(broken)?;
    if after.drawable().map_err(broken)? < before.drawable().map_err(broken)? {
        return Err(refused("A chart on this page uses a number from this text. Put the number back.").into());
    }
    let html = after.page().map_err(broken)?;
    Ok((after, html))
}

/// Checks and draws the changed records, and only then writes. A write that fails puts back what was there, so the page
/// on disk and its records always say the same.
fn write(page: &Path, folder: &Path, before: &Records, after: Records, mut history: Value, changed: usize) -> Result<Saved, DeckFailure> {
    let (after, html) = drawn(before, after)?;
    let title = match (before.edits()["title"].is_string(), after.edits()["title"].as_str()) {
        (_, Some(title)) => LibraryTitle::Page(title.to_string()),
        (true, None) => LibraryTitle::Source(after.source["title"].as_str().unwrap_or_default().to_string()),
        (false, None) => LibraryTitle::Keep,
    };
    let files = [folder.join("knowledge.json"), folder.join("presentation.json"), page.to_path_buf(), folder.join(HISTORY)];
    let replaced = Replaced(files.iter().map(|file| (file.clone(), std::fs::read(file).ok())).collect());
    let saved = (|| -> Result<(), String> {
        if after.knowledge != before.knowledge {
            pipeline::write_json(&files[0], &after.knowledge).map_err(|error| error.to_string())?;
        }
        pipeline::write_json(&files[1], &after.presentation).map_err(|error| error.to_string())?;
        renderer::write_page(page, &html)?;
        history["head"] = json!(records_version(folder)?);
        pipeline::write_json(&files[3], &history).map_err(|error| error.to_string())
    })();
    if saved.is_err() {
        replaced.put_back();
        return Err(not_saved());
    }
    Ok(Saved { changed, title, replaced })
}
