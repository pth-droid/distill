//! Structure edits for lecture decks: hide, show, delete, duplicate, move and
//! add slides, change a slide's layout, undo and redo.
//!
//! Decks are records, not free canvases: a plan is parts, a part holds one to
//! twelve slides (six in the AI's first draft), and a slide is addressed by its part and place, both from 0.
//! A structure edit changes the saved plan and draws the deck again, and the
//! grounding rules still hold. Text changes not saved yet travel with the edit.

use std::path::Path;

use serde_json::{json, Map, Value};
use sqlx::SqlitePool;

use crate::deck_edits::{
    self, load_history, records_version, snapshot, write_deck, DeckFailure,
    EditError, HISTORY_STEPS,
};
use crate::deck_blocks;
use crate::deck_convert;
use crate::share;

/// A saved part holds up to twelve slides once a presenter adds some; the AI's first draft keeps six.
pub const PART_SLIDES: usize = crate::models::PART_CAP;
const OPS: [&str; 15] = [
    "hide", "show", "delete", "duplicate", "move", "add", "layout", "undo", "redo", "picture_set",
    "picture_clear", "reorder", "offset", "reset", "add_block",
];
const LABELS: [(&str, &str); 13] = [
    ("hide", "Hide slide"),
    ("show", "Show slide"),
    ("delete", "Delete slide"),
    ("duplicate", "Duplicate slide"),
    ("move", "Move slide"),
    ("add", "Add slide"),
    ("layout", "Change layout"),
    ("picture_set", "Add picture"),
    ("picture_clear", "Remove picture"),
    ("reorder", "Reorder blocks"),
    ("offset", "Move block"),
    ("reset", "Reset positions"),
    ("add_block", "Add block"),
];

/// Said when a slide gets another layout: the offsets were from places of the old one.
const BACK: &str = "The moved blocks of this slide are back on their layout places.";

fn gone() -> EditError {
    EditError::new(
        "This slide is no longer in the deck. Reload the editor.",
        409,
    )
}

fn index(value: Option<&Value>) -> Option<usize> {
    let value = value?;
    if let Some(number) = value.as_u64() {
        return usize::try_from(number).ok();
    }
    None
}

/// A slide's part and place, checked against the plan.
fn locate(parts: &[Value], at: Option<&Value>) -> Result<(usize, usize), EditError> {
    let Some(at) = at.and_then(Value::as_array) else {
        return Err(gone());
    };
    if at.len() < 2 {
        return Err(gone());
    }
    let part = index(at.first()).ok_or_else(gone)?;
    let place = index(at.get(1)).ok_or_else(gone)?;
    parts
        .get(part)
        .and_then(|part| part.get("slides"))
        .and_then(Value::as_array)
        .and_then(|slides| slides.get(place))
        .ok_or_else(gone)?;
    Ok((part, place))
}

fn slides_of<'a>(parts: &'a [Value], part: usize) -> Result<&'a Vec<Value>, EditError> {
    parts
        .get(part)
        .and_then(|part| part.get("slides"))
        .and_then(Value::as_array)
        .ok_or_else(gone)
}

fn slides_of_mut<'a>(parts: &'a mut [Value], part: usize) -> Result<&'a mut Vec<Value>, EditError> {
    parts
        .get_mut(part)
        .and_then(|part| part.get_mut("slides"))
        .and_then(Value::as_array_mut)
        .ok_or_else(gone)
}

/// A blank points slide that teaches the same ideas as the slide beside it,
/// so it stays tied to the source.
fn new_slide(neighbour: &Value, vi: bool) -> Value {
    json!({
        "layout": "points",
        "title": if vi { "Slide mới" } else { "New slide" },
        "points": [if vi { "Nhập ý của bạn ở đây." } else { "Type your point here." }],
        "columns": [],
        "entries": [],
        "unit_ids": neighbour.get("unit_ids").cloned().unwrap_or_else(|| json!([])),
        "notes": "",
        "hidden": false,
    })
}

fn label(kind: &str) -> &'static str {
    LABELS
        .iter()
        .find(|(name, _)| *name == kind)
        .map(|(_, label)| *label)
        .unwrap_or("Edit slide")
}

/// Put a picture on a slide, or take it off (change `ai-illustrations`, task I1). The slide keeps only the id of
/// the picture. A slide of points (points, steps or quote, or a picture slide that gets another picture) with one
/// to four points takes a picture and becomes a picture slide; taking the picture off makes it a points slide.
/// Figure, chart and screen slides are not slides of the plan, so no place names them and none can get a picture.
/// The caller has checked that the picture is one this piece holds.
fn picture_change(slide: &mut Map<String, Value>, set: Option<&str>) -> Result<(), EditError> {
    let layout = slide.get("layout").and_then(Value::as_str).unwrap_or("points").to_string();
    let Some(picture) = set else {
        if layout != crate::models::PICTURE_LAYOUT {
            return Err(EditError::new("This slide has no picture.", 422));
        }
        slide.shift_remove("picture");
        slide.insert("layout".into(), json!("points"));
        return Ok(());
    };
    picture_fit(slide)?;
    slide.insert("layout".into(), json!(crate::models::PICTURE_LAYOUT));
    slide.shift_remove("picture");
    slide.insert("picture".into(), json!(picture));
    Ok(())
}

/// The layouts of a slide that takes a picture: a slide of points in one of its forms, or a picture slide.
fn takes_picture(layout: &str) -> bool {
    ["points", "steps", "quote", crate::models::PICTURE_LAYOUT].contains(&layout)
}

/// Whether a slide of the plan can take a picture now, and why not when it cannot. The editor asks it before it
/// calls the tool, so that a slide with more points than the picture slide holds is refused whole, with no call:
/// no point is ever cut to make it fit.
pub fn picture_fit(slide: &Map<String, Value>) -> Result<(), EditError> {
    let layout = slide.get("layout").and_then(Value::as_str).unwrap_or("points");
    if !takes_picture(layout) {
        return Err(EditError::new(
            "Only a slide of bullet points takes a picture. Change the layout of this slide to bullet points first.",
            422,
        ));
    }
    let points = slide.get("points").and_then(Value::as_array).map_or(0, Vec::len);
    if points == 0 || points > crate::models::PICTURE_POINTS {
        return Err(EditError::new(
            format!(
                "A picture slide holds at most {} points. Remove some points first.",
                crate::models::PICTURE_POINTS
            ),
            422,
        ));
    }
    Ok(())
}

/// The text of a slide that a picture is drawn for: its title and its points, as lines.
pub fn picture_text(slide: &Map<String, Value>) -> String {
    let title = slide.get("title").and_then(Value::as_str).unwrap_or_default().trim();
    let points = slide.get("points").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let mut lines = vec![title.to_string()];
    lines.extend(points.iter().filter_map(Value::as_str).map(|point| format!("- {}", point.trim())));
    lines.join("\n")
}

/// The slides of the plan where the editor offers a picture command, by place "P.S" (from 0): the slides of a
/// layout that takes a picture, each with whether it holds a picture now. A slide of another layout has no entry,
/// and neither has a figure, chart or screen slide, which is no slide of the plan.
pub fn picture_offers(lecture: &Value) -> Map<String, Value> {
    let mut offers = Map::new();
    let Some(parts) = lecture.get("parts").and_then(Value::as_array) else {
        return offers;
    };
    for (part, entry) in parts.iter().enumerate() {
        let slides = entry.get("slides").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        for (place, slide) in slides.iter().enumerate() {
            let layout = slide.get("layout").and_then(Value::as_str).unwrap_or("points");
            if takes_picture(layout) {
                offers.insert(format!("{part}.{place}"), json!({"has": layout == crate::models::PICTURE_LAYOUT}));
            }
        }
    }
    offers
}

/// Move several slides as one block (RM-D10). The gap is named in the deck as it is before the move,
/// `[part, gap]`: before that part's slide `gap`, or after its last slide when `gap` is its length. A
/// rail shows the deck as it is, so the page can name a gap without working out the deck after the
/// move. The block keeps the deck's order, and the whole move is checked against the deck it makes:
/// either every slide lands or nothing changes. Returns the first moved slide's new place ("P.S").
fn move_block(parts: &mut [Value], op: &Value) -> Result<String, EditError> {
    let nowhere = || EditError::new("That place is not in the deck.", 409);
    let listed = op.get("slides").and_then(Value::as_array).filter(|list| !list.is_empty()).ok_or_else(gone)?;
    let mut moving = Vec::new();
    for at in listed {
        let found = locate(parts, Some(at))?;
        if moving.contains(&found) {
            return Err(EditError::new("A slide is named twice in this move.", 422));
        }
        moving.push(found);
    }
    moving.sort_unstable();
    let target = op.get("to").and_then(Value::as_array).filter(|target| target.len() >= 2).ok_or_else(nowhere)?;
    let to_part = index(target.first()).ok_or_else(nowhere)?;
    let gap = index(target.get(1)).ok_or_else(nowhere)?;
    if to_part >= parts.len() || gap > slides_of(parts, to_part)?.len() {
        return Err(nowhere());
    }
    // The move is worked out on addresses first, so "nothing changes" compares places, not slide contents.
    let before: Vec<Vec<(usize, usize)>> = (0..parts.len())
        .map(|part| slides_of(parts, part).map(|slides| (0..slides.len()).map(|place| (part, place)).collect()))
        .collect::<Result<_, _>>()?;
    let mut after: Vec<Vec<(usize, usize)>> =
        before.iter().map(|slides| slides.iter().copied().filter(|at| !moving.contains(at)).collect()).collect();
    let first = gap - moving.iter().filter(|(part, place)| *part == to_part && *place < gap).count();
    after[to_part].splice(first..first, moving.iter().copied());
    if after == before {
        return Err(EditError::new("The slides are already there.", 422));
    }
    if after.iter().any(Vec::is_empty) {
        return Err(EditError::new(
            "A part keeps at least one slide. Add another first, or hide this one.",
            422,
        ));
    }
    if after.iter().any(|slides| slides.len() > PART_SLIDES) {
        return Err(EditError::new(
            format!("A part holds at most {PART_SLIDES} slides. Delete or move one first."),
            422,
        ));
    }
    let drawn: Vec<Vec<Value>> = after
        .iter()
        .map(|slides| slides.iter().map(|(part, place)| parts[*part]["slides"][*place].clone()).collect())
        .collect();
    for (part, slides) in parts.iter_mut().zip(drawn) {
        part["slides"] = Value::Array(slides);
    }
    Ok(format!("{to_part}.{first}"))
}

/// Apply one structure edit to the plan's records. Returns where the edited
/// slide is now ("P.S"), and warnings.
fn change(
    lecture: &mut Value,
    knowledge: &Value,
    op: &Value,
) -> Result<(Option<String>, Vec<String>), EditError> {
    let kind = op.get("type").and_then(Value::as_str).unwrap_or_default();
    if !OPS.contains(&kind) {
        return Err(EditError::new("This edit is not known.", 422));
    }
    let vi = knowledge.get("language").and_then(Value::as_str) == Some("vi");
    if kind == "reorder" {
        return Ok((deck_blocks::reorder(lecture, op)?, Vec::new()));
    }
    if kind == "add_block" {
        let language = knowledge.get("language").and_then(Value::as_str).unwrap_or_default();
        return Ok((deck_blocks::add_block(lecture, op, language)?.0, Vec::new()));
    }
    if kind == "offset" || kind == "reset" {
        return Ok((deck_blocks::offset(lecture, op)?, Vec::new()));
    }
    if kind == "add" && op.get("layout").is_some() {
        // A blank slide from a template, at the place an insert bar offered (AC-S5). The place is
        // checked against the plan after the pending changes went in; removals never take a whole
        // slide, so the places the page showed are still the plan's.
        let part = index(op.get("part")).ok_or_else(gone)?;
        let at = index(op.get("index")).ok_or_else(gone)?;
        deck_edits::check_point(lecture, part, at)?;
        let language = knowledge.get("language").and_then(Value::as_str).unwrap_or("en");
        let layout = op.get("layout").and_then(Value::as_str).unwrap_or_default();
        let slide = deck_edits::blank_slide(layout, language)?;
        let parts = lecture.get_mut("parts").and_then(Value::as_array_mut).ok_or_else(gone)?;
        slides_of_mut(parts, part)?.insert(at, slide);
        return Ok((Some(format!("{part}.{at}")), Vec::new()));
    }
    let parts = lecture
        .get_mut("parts")
        .and_then(Value::as_array_mut)
        .ok_or_else(gone)?;

    if kind == "add" {
        let part = locate(parts, Some(&json!([op.get("part"), 0])))?;
        let place = {
            let slides = slides_of(parts, part.0)?;
            if slides.len() >= PART_SLIDES {
                return Err(EditError::new(
                    format!("A part holds at most {PART_SLIDES} slides. Delete or move one first."),
                    422,
                ));
            }
            match op.get("index") {
                None | Some(Value::Null) => slides.len(),
                value => index(value).ok_or_else(gone)?,
            }
        };
        let slides = slides_of(parts, part.0)?;
        if place > slides.len() {
            return Err(gone());
        }
        let neighbour = slides.get(place.saturating_sub(1)).cloned().unwrap_or_else(|| json!({}));
        slides_of_mut(parts, part.0)?.insert(place, new_slide(&neighbour, vi));
        return Ok((Some(format!("{}.{}", part.0, place)), Vec::new()));
    }

    if kind == "move" && op.get("slides").is_some() {
        return Ok((Some(move_block(parts, op)?), Vec::new()));
    }
    let (part, place) = locate(parts, op.get("slide"))?;
    if kind == "picture_set" || kind == "picture_clear" {
        let picture = (kind == "picture_set").then(|| op.get("picture").and_then(Value::as_str).unwrap_or_default());
        let slide = slides_of_mut(parts, part)?
            .get_mut(place)
            .and_then(Value::as_object_mut)
            .ok_or_else(gone)?;
        let layout = slide.get("layout").cloned();
        picture_change(slide, picture)?;
        // Another picture in the same layout stands where the first one stood.
        let moved = slide.get("layout") != layout.as_ref() && slide.shift_remove("offsets").is_some();
        return Ok((Some(format!("{part}.{place}")), moved.then(|| BACK.to_string()).into_iter().collect()));
    }
    if kind == "hide" || kind == "show" {
        let slides = slides_of_mut(parts, part)?;
        if let Some(slide) = slides.get_mut(place).and_then(Value::as_object_mut) {
            slide.insert("hidden".into(), json!(kind == "hide"));
        }
        return Ok((Some(format!("{part}.{place}")), Vec::new()));
    }
    if kind == "delete" {
        let slides = slides_of_mut(parts, part)?;
        if slides.len() == 1 {
            return Err(EditError::new(
                "A part keeps at least one slide. Add another first, or hide this one.",
                422,
            ));
        }
        slides.remove(place);
        return Ok((Some(format!("{part}.{}", place.saturating_sub(1))), Vec::new()));
    }
    if kind == "duplicate" {
        let slide = {
            let slides = slides_of(parts, part)?;
            if slides.len() >= PART_SLIDES {
                return Err(EditError::new(
                    format!("A part holds at most {PART_SLIDES} slides. Delete or move one first."),
                    422,
                ));
            }
            slides.get(place).cloned().ok_or_else(gone)?
        };
        slides_of_mut(parts, part)?.insert(place + 1, slide);
        return Ok((Some(format!("{}.{}", part, place + 1)), Vec::new()));
    }
    if kind == "move" {
        let Some(target) = op.get("to").and_then(Value::as_array) else {
            return Err(EditError::new("That place is not in the deck.", 409));
        };
        if target.len() < 2 {
            return Err(EditError::new("That place is not in the deck.", 409));
        }
        let to_part = index(target.first()).ok_or_else(|| EditError::new("That place is not in the deck.", 409))?;
        let to_place = index(target.get(1)).ok_or_else(|| EditError::new("That place is not in the deck.", 409))?;
        if to_part >= parts.len() {
            return Err(EditError::new("That place is not in the deck.", 409));
        }
        if to_part != part && slides_of(parts, part)?.len() == 1 {
            return Err(EditError::new(
                "A part keeps at least one slide. Add another first, or hide this one.",
                422,
            ));
        }
        if to_part != part && slides_of(parts, to_part)?.len() >= PART_SLIDES {
            return Err(EditError::new(
                format!("A part holds at most {PART_SLIDES} slides. Delete or move one first."),
                422,
            ));
        }
        let slide = slides_of_mut(parts, part)?.remove(place);
        if to_place > slides_of(parts, to_part)?.len() {
            return Err(EditError::new("That place is not in the deck.", 409));
        }
        slides_of_mut(parts, to_part)?.insert(to_place, slide);
        return Ok((Some(format!("{to_part}.{to_place}")), Vec::new()));
    }
    if kind == "layout" {
        let slide = slides_of(parts, part)?.get(place).cloned().ok_or_else(gone)?;
        let layout = op.get("layout").and_then(Value::as_str).unwrap_or_default();
        let (changed, mut warnings) = deck_convert::convert(knowledge, &slide, layout)
            .map_err(|error| EditError::new(error.0, 422))?;
        if slide.get("offsets").is_some() {
            warnings.push(BACK.into());
        }
        if let Some(slide) = slides_of_mut(parts, part)?.get_mut(place) {
            let old = std::mem::replace(slide, changed);
            deck_edits::carry_marks(&old, slide);
        }
        return Ok((Some(format!("{part}.{place}")), warnings));
    }
    Err(EditError::new("This edit is not known.", 422))
}

/// The records an edit step saved, with the part titles it saved.
fn restored(
    knowledge: &Value,
    step: &Value,
) -> Result<(Value, Value), EditError> {
    let broken = || EditError::new("This step can no longer be restored.", 409);
    let mut plan = step.get("lecture").cloned().ok_or_else(broken)?;
    deck_edits::normalize_lecture(&mut plan).map_err(|_| broken())?;
    let mut model = knowledge.clone();
    let titles = step.get("chapters").and_then(Value::as_object).ok_or_else(broken)?;
    if let Some(chapters) = model.get_mut("chapters").and_then(Value::as_array_mut) {
        for chapter in chapters {
            let Some(id) = chapter.get("id").and_then(Value::as_str) else {
                continue;
            };
            if let Some(title) = titles.get(id) {
                if let Some(map) = chapter.as_object_mut() {
                    map.insert("title".into(), title.clone());
                }
            }
        }
    }
    deck_edits::normalize_knowledge(&mut model).map_err(|_| broken())?;
    Ok((model, plan))
}

fn chapter_titles(knowledge: &Value) -> Map<String, Value> {
    let mut titles = Map::new();
    if let Some(chapters) = knowledge.get("chapters").and_then(Value::as_array) {
        for chapter in chapters {
            if let (Some(id), Some(title)) = (
                chapter.get("id").and_then(Value::as_str),
                chapter.get("title").and_then(Value::as_str),
            ) {
                titles.insert(id.to_string(), json!(title));
            }
        }
    }
    titles
}

fn list(value: &Value, key: &str) -> Vec<Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Make one structure edit, with the text changes that were not saved yet, and
/// draw the deck again. The saved records change only when the whole step is valid.
pub async fn structure(
    pool: Option<&SqlitePool>,
    root: &Path,
    generation: &Value,
    version: &str,
    changes: &[Value],
    pending: &deck_edits::Pending,
    op: &Value,
) -> Result<Value, DeckFailure> {
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let folder = deck
        .parent()
        .ok_or_else(|| DeckFailure::Read("The saved page folder is missing.".into()))?;
    if version != records_version(folder).map_err(DeckFailure::Read)? {
        return Err(DeckFailure::Edit(EditError::new(
            "These slides changed in another window. Reload the editor.",
            409,
        )));
    }
    let (_, knowledge, lecture, _) = share::deck_records(folder).map_err(DeckFailure::Read)?;
    let history = load_history(folder);
    let mut undo = list(&history, "undo");
    let mut redo = list(&history, "redo");
    let mut where_at = None;
    let mut warnings = Vec::new();
    let mut select = None;
    let kind = op.get("type").and_then(Value::as_str).unwrap_or_default();
    let (model, edited, titles) = if kind == "undo" || kind == "redo" {
        let (stack, other) = if kind == "undo" {
            (&mut undo, &mut redo)
        } else {
            (&mut redo, &mut undo)
        };
        let Some(step) = stack.pop() else {
            return Err(DeckFailure::Edit(EditError::new(
                format!("There is nothing to {kind}."),
                409,
            )));
        };
        let step_label = step
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        other.push(snapshot(&lecture, &knowledge, &step_label));
        let (model, edited) = restored(&knowledge, &step).map_err(DeckFailure::Edit)?;
        let before = chapter_titles(&knowledge);
        let after = chapter_titles(&model);
        (model, edited, before != after)
    } else {
        let mut records = json!({"lecture": lecture.clone(), "knowledge": knowledge.clone()});
        // Removals take blocks out of slides, never whole slides, so the op's places stay true.
        deck_edits::apply_all(&mut records, changes, pending).map_err(DeckFailure::Edit)?;
        // A picture goes on a slide only when this piece holds it and it passes its check again (`pictures::load`).
        if kind == "picture_set" {
            let held = op
                .get("picture")
                .and_then(Value::as_str)
                .is_some_and(|id| crate::pictures::load(folder, id).is_some());
            if !held {
                return Err(DeckFailure::Edit(EditError::new(
                    "This picture is not in this piece.",
                    422,
                )));
            }
        }
        let op = &deck_blocks::after_removals(op, &pending.removals).map_err(DeckFailure::Edit)?;
        let (at, found) = change(&mut records["lecture"], &knowledge, op).map_err(DeckFailure::Edit)?;
        select = deck_blocks::selection(op, &records["lecture"]);
        where_at = at;
        warnings = found;
        let mut edited = records["lecture"].clone();
        let mut model = records["knowledge"].clone();
        deck_edits::normalize_lecture(&mut edited).map_err(DeckFailure::Edit)?;
        deck_edits::normalize_knowledge(&mut model).map_err(DeckFailure::Edit)?;
        if edited.get("title") != lecture.get("title")
            && edited
                .get("layout_seed")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .is_empty()
        {
            edited["layout_seed"] = lecture.get("title").cloned().unwrap_or(Value::String(String::new()));
        }
        let several = op.get("slides").and_then(Value::as_array).map_or(false, |slides| slides.len() > 1);
        undo.push(snapshot(
            &lecture,
            &knowledge,
            if kind == "move" && several { "Move slides" } else { label(kind) },
        ));
        redo = Vec::new();
        let titles = !changes.is_empty()
            && changes.iter().any(|change| {
                change
                    .get("field")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .starts_with("chapters.")
            });
        (model, edited, titles)
    };
    let undo_count = undo.len().min(HISTORY_STEPS);
    let redo_count = redo.len().min(HISTORY_STEPS);
    write_deck(
        pool,
        root,
        generation,
        folder,
        &model,
        &edited,
        undo,
        redo,
        titles,
    )
    .await?;
    Ok(json!({
        "version": records_version(folder).map_err(DeckFailure::Read)?,
        "at": where_at,
        "select": select,
        "warnings": warnings,
        "history": {"undo": undo_count, "redo": redo_count},
    }))
}

/// The deck's records and the slide the editor named, for layout options and previews.
pub struct SlideAt {
    pub source: Value,
    pub knowledge: Value,
    pub lecture: Value,
    pub figures: Option<Value>,
    pub part: usize,
    pub place: usize,
    pub slide: Value,
}

pub fn slide_at(root: &Path, generation: &Value, at: &str) -> Result<SlideAt, DeckFailure> {
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let folder = deck
        .parent()
        .ok_or_else(|| DeckFailure::Read("The saved page folder is missing.".into()))?;
    let (source, knowledge, lecture, figures) =
        share::deck_records(folder).map_err(DeckFailure::Read)?;
    let (part, place) = at
        .split_once('.')
        .and_then(|(part, place)| Some((part.parse::<usize>().ok()?, place.parse::<usize>().ok()?)))
        .ok_or_else(|| DeckFailure::Edit(gone()))?;
    let parts = lecture
        .get("parts")
        .and_then(Value::as_array)
        .ok_or_else(|| DeckFailure::Edit(gone()))?;
    locate(parts, Some(&json!([part, place]))).map_err(DeckFailure::Edit)?;
    let slide = parts[part]["slides"][place].clone();
    Ok(SlideAt {
        source,
        knowledge,
        lecture,
        figures,
        part,
        place,
        slide,
    })
}

pub fn layout_options(
    root: &Path,
    generation: &Value,
    at: &str,
) -> Result<Vec<Value>, DeckFailure> {
    let found = slide_at(root, generation, at)?;
    Ok(deck_convert::options(&found.knowledge, &found.slide))
}

/// The slide as it would look in another layout: the deck's page with only that
/// slide in view, in the deck's look.
pub fn layout_preview(
    root: &Path,
    generation: &Value,
    at: &str,
    layout: &str,
) -> Result<String, DeckFailure> {
    let found = slide_at(root, generation, at)?;
    let (mut slide, _) = deck_convert::convert(&found.knowledge, &found.slide, layout)
        .map_err(|error| DeckFailure::Edit(EditError::new(error.0, 422)))?;
    if let Some(map) = slide.as_object_mut() {
        map.insert("hidden".into(), json!(false));
    }
    let mut plan = found.lecture.clone();
    plan["parts"][found.part]["slides"][found.place] = slide;
    let deck = share::deck_path(root, generation).map_err(DeckFailure::Read)?;
    let page = crate::renderer::lecture_page(
        &found.source,
        &found.knowledge,
        &plan,
        found.figures.as_ref(),
        &share::deck_look(generation, &deck),
        false,
        false,
    )
    .map_err(DeckFailure::Read)?;
    crate::slide_export::only_slide(&page, at)
        .map_err(|error| DeckFailure::Edit(EditError::new(error.message, error.status)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Value {
        json!({
            "title": "Rang",
            "objectives": ["a", "b"],
            "takeaways": ["c", "d"],
            "parts": [
                {"chapter_id": "chapter_01", "slides": [
                    {"layout": "points", "title": "Một", "points": ["A"], "columns": [], "entries": [], "unit_ids": ["u"], "notes": "", "hidden": false},
                    {"layout": "points", "title": "Hai", "points": ["B"], "columns": [], "entries": [], "unit_ids": ["u"], "notes": "", "hidden": false},
                ]},
                {"chapter_id": "chapter_02", "slides": [
                    {"layout": "points", "title": "Ba", "points": ["C"], "columns": [], "entries": [], "unit_ids": ["u"], "notes": "", "hidden": false},
                ]},
            ],
        })
    }

    fn knowledge() -> Value {
        json!({"language": "vi", "chapters": [{"id": "chapter_01", "title": "Phần"}], "units": []})
    }

    #[test]
    fn hiding_showing_duplicating_and_deleting_change_the_plan() {
        let mut lecture = plan();
        let at = change(&mut lecture, &knowledge(), &json!({"type": "hide", "slide": [0, 1]})).unwrap();
        assert_eq!(at.0.as_deref(), Some("0.1"));
        assert_eq!(lecture["parts"][0]["slides"][1]["hidden"], true);
        change(&mut lecture, &knowledge(), &json!({"type": "duplicate", "slide": [0, 0]})).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][1]["title"], "Một");
        let at = change(&mut lecture, &knowledge(), &json!({"type": "delete", "slide": [0, 1]})).unwrap();
        assert_eq!(at.0.as_deref(), Some("0.0"));
    }

    #[test]
    fn a_part_keeps_one_to_twelve_slides() {
        let mut lecture = plan();
        let mut knowledge = knowledge();
        knowledge["language"] = json!("vi");
        change(&mut lecture, &knowledge, &json!({"type": "delete", "slide": [1, 0]})).unwrap_err();
        for _ in 0..10 {
            change(&mut lecture, &knowledge, &json!({"type": "add", "part": 0})).unwrap();
        }
        let error = change(&mut lecture, &knowledge, &json!({"type": "add", "part": 0})).unwrap_err();
        assert!(error.message.contains("at most 12"));
    }

    #[test]
    fn moving_a_slide_across_parts() {
        let mut lecture = plan();
        let at = change(&mut lecture, &knowledge(), &json!({"type": "move", "slide": [0, 0], "to": [1, 0]})).unwrap();
        assert_eq!(at.0.as_deref(), Some("1.0"));
        assert_eq!(lecture["parts"][0]["slides"].as_array().unwrap().len(), 1);
        assert_eq!(lecture["parts"][1]["slides"][0]["title"], "Một");
    }

    fn titles(lecture: &Value) -> Vec<Vec<String>> {
        lecture["parts"].as_array().unwrap().iter().map(|part| {
            part["slides"].as_array().unwrap().iter().map(|slide| slide["title"].as_str().unwrap().to_string()).collect()
        }).collect()
    }

    /// Four slides in part 0 and one in part 1, each titled by its letter.
    fn letters() -> Value {
        let mut lecture = plan();
        let slide = |title: &str| {
            let mut slide = lecture["parts"][0]["slides"][0].clone();
            slide["title"] = json!(title);
            slide
        };
        let first = vec![slide("A"), slide("B"), slide("C"), slide("D")];
        let second = vec![slide("E")];
        lecture["parts"][0]["slides"] = json!(first);
        lecture["parts"][1]["slides"] = json!(second);
        lecture
    }

    /// RM-D10: several slides move as one block, in deck order, to a gap named in the deck as it was
    /// before the move; the answer names the first moved slide's new place.
    #[test]
    fn several_slides_move_as_one_block_to_a_gap() {
        let mut lecture = letters();
        let op = json!({"type": "move", "slides": [[0, 3], [0, 1]], "to": [0, 0]});
        let at = change(&mut lecture, &knowledge(), &op).unwrap();
        assert_eq!(titles(&lecture), vec![vec!["B", "D", "A", "C"], vec!["E"]]);
        assert_eq!(at.0.as_deref(), Some("0.0"));

        // To the end of a part and across parts: the gap after E, then the gap between A and B.
        let mut lecture = letters();
        let at = change(&mut lecture, &knowledge(), &json!({"type": "move", "slides": [[0, 0], [0, 2]], "to": [1, 1]})).unwrap();
        assert_eq!(titles(&lecture), vec![vec!["B", "D"], vec!["E", "A", "C"]]);
        assert_eq!(at.0.as_deref(), Some("1.1"));
        let mut lecture = letters();
        let at = change(&mut lecture, &knowledge(), &json!({"type": "move", "slides": [[0, 2], [0, 3]], "to": [0, 1]})).unwrap();
        assert_eq!(titles(&lecture), vec![vec!["A", "C", "D", "B"], vec!["E"]]);
        assert_eq!(at.0.as_deref(), Some("0.1"));
        // A gap inside or right next to a block that already stands together changes nothing: refused.
        for gap in [1, 2, 3] {
            let mut lecture = letters();
            let error = change(&mut lecture, &knowledge(), &json!({"type": "move", "slides": [[0, 1], [0, 2]], "to": [0, gap]})).unwrap_err();
            assert_eq!((error.status, error.message.as_str()), (422, "The slides are already there."), "gap {gap}");
            assert_eq!(titles(&lecture), titles(&letters()));
        }
        // A gap inside a block with a slide between gathers the block there.
        let mut lecture = letters();
        change(&mut lecture, &knowledge(), &json!({"type": "move", "slides": [[0, 0], [0, 2]], "to": [0, 2]})).unwrap();
        assert_eq!(titles(&lecture), vec![vec!["B", "A", "C", "D"], vec!["E"]]);
    }

    /// RM-D10: the whole move is checked against the deck it makes; a refused move changes nothing.
    #[test]
    fn a_block_move_that_breaks_a_rule_is_refused_whole() {
        let refused = |op: Value| {
            let mut lecture = letters();
            let error = change(&mut lecture, &knowledge(), &op).unwrap_err();
            assert_eq!(titles(&lecture), titles(&letters()), "{op}");
            error
        };
        // The part left empty.
        let error = refused(json!({"type": "move", "slides": [[1, 0]], "to": [0, 0]}));
        assert!(error.message.starts_with("A part keeps at least one slide."), "{}", error.message);
        // A part over twelve slides.
        let mut lecture = letters();
        lecture["parts"][1]["slides"] = json!(vec![lecture["parts"][1]["slides"][0].clone(); 11]);
        let error = change(&mut lecture, &knowledge(), &json!({"type": "move", "slides": [[0, 0], [0, 1]], "to": [1, 0]})).unwrap_err();
        assert!(error.message.contains("at most 12"), "{}", error.message);
        assert_eq!(lecture["parts"][0]["slides"].as_array().unwrap().len(), 4);
        // A slide named twice, a slide not in the deck, a part divider's place (not a content slide), no slides.
        assert_eq!(refused(json!({"type": "move", "slides": [[0, 1], [0, 1]], "to": [1, 0]})).message, "A slide is named twice in this move.");
        assert_eq!(refused(json!({"type": "move", "slides": [[0, 1], [0, 9]], "to": [1, 0]})).status, 409);
        assert_eq!(refused(json!({"type": "move", "slides": [[0], [0, 1]], "to": [1, 0]})).status, 409);
        assert_eq!(refused(json!({"type": "move", "slides": [1, 0], "to": [1, 0]})).status, 409);
        assert_eq!(refused(json!({"type": "move", "slides": [], "to": [1, 0]})).status, 409);
        // A gap that is not in the deck.
        assert_eq!(refused(json!({"type": "move", "slides": [[0, 1]], "to": [1, 2]})).message, "That place is not in the deck.");
        assert_eq!(refused(json!({"type": "move", "slides": [[0, 1]], "to": [2, 0]})).message, "That place is not in the deck.");
    }

    /// The single-slide shape keeps its meaning: `to` is the slide's place after the move.
    #[test]
    fn the_single_slide_move_still_names_the_place_after_the_move() {
        let mut lecture = letters();
        let at = change(&mut lecture, &knowledge(), &json!({"type": "move", "slide": [0, 0], "to": [0, 2]})).unwrap();
        assert_eq!(titles(&lecture), vec![vec!["B", "C", "A", "D"], vec!["E"]]);
        assert_eq!(at.0.as_deref(), Some("0.2"));
    }

    /// AC-S5: the add edit with a template layout puts a blank slide at the named place, marked added
    /// and citing no idea (SE-D13); a place no bar offers, a full part or an unknown layout is refused.
    #[test]
    fn a_template_slide_goes_in_at_the_place_a_bar_offered() {
        let mut lecture = plan();
        let at = change(&mut lecture, &knowledge(), &json!({"type": "add", "layout": "stats", "part": 0, "index": 1})).unwrap();
        assert_eq!(at.0.as_deref(), Some("0.1"));
        let slide = &lecture["parts"][0]["slides"][1];
        assert_eq!((slide["layout"].as_str(), slide["added"].clone(), slide["unit_ids"].clone()), (Some("stats"), json!(true), json!([])));
        assert_eq!(slide["entries"][0]["label"], "0%");
        assert_eq!(lecture["parts"][0]["slides"][2]["title"], "Hai");
        let error = change(&mut lecture, &knowledge(), &json!({"type": "add", "layout": "points", "part": 0, "index": 9})).unwrap_err();
        assert_eq!(error.status, 409);
        let error = change(&mut lecture, &knowledge(), &json!({"type": "add", "layout": "quote", "part": 0, "index": 0})).unwrap_err();
        assert_eq!(error.status, 422);
        lecture["parts"][1]["slides"] = json!(vec![lecture["parts"][1]["slides"][0].clone(); 12]);
        let error = change(&mut lecture, &knowledge(), &json!({"type": "add", "layout": "points", "part": 1, "index": 0})).unwrap_err();
        assert!(error.message.starts_with("This part already holds 12 slides."));
    }

    /// Task I1 of change `ai-illustrations`: a picture is set on a slide of points and cleared again. The slide holds
    /// the id of the picture and nothing else of it, and it stays a slide that a saved plan accepts.
    #[test]
    fn a_picture_is_set_on_a_slide_of_points_and_cleared_again() {
        let mut lecture = plan();
        let set = |lecture: &mut Value, picture: &str| change(lecture, &knowledge(), &json!({"type": "picture_set", "slide": [0, 1], "picture": picture}));
        let (at, warnings) = set(&mut lecture, "pic-3").unwrap();
        assert_eq!((at.as_deref(), warnings.len()), (Some("0.1"), 0));
        let slide = &lecture["parts"][0]["slides"][1];
        assert_eq!((slide["layout"].as_str(), slide["picture"].as_str(), slide["points"].clone()), (Some("picture"), Some("pic-3"), json!(["B"])));
        let mut saved = lecture.clone();
        crate::models::normalize_lecture_plan(&mut saved).expect("a saved plan accepts the picture slide");
        assert_eq!(saved["parts"][0]["slides"][1]["picture"], "pic-3");
        // The other slides did not change.
        assert_eq!(lecture["parts"][0]["slides"][0], plan()["parts"][0]["slides"][0]);
        // Another picture on the same slide replaces the first.
        set(&mut lecture, "pic-4").unwrap();
        assert_eq!(lecture["parts"][0]["slides"][1]["picture"], "pic-4");
        // Steps and quote slides take a picture too: they are slides of points.
        for layout in ["steps", "quote"] {
            let mut lecture = plan();
            lecture["parts"][0]["slides"][1]["layout"] = json!(layout);
            set(&mut lecture, "pic-1").unwrap();
            assert_eq!(lecture["parts"][0]["slides"][1]["layout"], "picture", "{layout}");
        }
        // Clearing makes a slide of points again.
        let (at, _) = change(&mut lecture, &knowledge(), &json!({"type": "picture_clear", "slide": [0, 1]})).unwrap();
        assert_eq!(at.as_deref(), Some("0.1"));
        let slide = &lecture["parts"][0]["slides"][1];
        assert_eq!((slide["layout"].as_str(), slide.get("picture")), (Some("points"), None));
        assert_eq!(*slide, plan()["parts"][0]["slides"][1], "the slide is as it was");
        let mut saved = lecture.clone();
        crate::models::normalize_lecture_plan(&mut saved).unwrap();
    }

    /// Honesty rule 2: only a slide of points takes a picture; a refused edit leaves the plan as it was.
    #[test]
    fn a_picture_is_refused_for_every_slide_that_is_not_a_slide_of_points() {
        let refused = |lecture: &mut Value, op: Value| {
            let before = lecture.clone();
            let error = change(lecture, &knowledge(), &op).unwrap_err();
            assert_eq!(*lecture, before, "{op}");
            error
        };
        for layout in ["compare", "columns", "table", "timeline", "pyramid", "funnel", "stats"] {
            let mut lecture = plan();
            lecture["parts"][0]["slides"][0]["layout"] = json!(layout);
            let error = refused(&mut lecture, json!({"type": "picture_set", "slide": [0, 0], "picture": "pic-1"}));
            assert_eq!(
                (error.status, error.message.as_str()),
                (422, "Only a slide of bullet points takes a picture. Change the layout of this slide to bullet points first."),
                "{layout}"
            );
        }
        // More points than the picture slide has room for.
        let mut lecture = plan();
        lecture["parts"][0]["slides"][0]["points"] = json!(["a", "b", "c", "d", "e"]);
        let error = refused(&mut lecture, json!({"type": "picture_set", "slide": [0, 0], "picture": "pic-1"}));
        assert_eq!((error.status, error.message.as_str()), (422, "A picture slide holds at most 4 points. Remove some points first."));
        lecture["parts"][0]["slides"][0]["points"] = json!(["a", "b", "c", "d"]);
        change(&mut lecture, &knowledge(), &json!({"type": "picture_set", "slide": [0, 0], "picture": "pic-1"})).unwrap();
        // A slide with no points: nothing to put beside the picture.
        let mut lecture = plan();
        lecture["parts"][0]["slides"][0]["points"] = json!([]);
        refused(&mut lecture, json!({"type": "picture_set", "slide": [0, 0], "picture": "pic-1"}));
        // A place that is not a slide of the plan: figure, chart and screen slides are drawn between the slides of
        // the plan, but they are no slide of it, so no operation can name them.
        let mut lecture = plan();
        for place in [json!([0, 2]), json!([0, 99]), json!([2, 0]), json!([0]), json!("0.0"), json!(null)] {
            let error = refused(&mut lecture, json!({"type": "picture_set", "slide": place, "picture": "pic-1"}));
            assert_eq!(error.status, 409, "{place}");
        }
        // Clearing a slide that holds none.
        let error = refused(&mut lecture, json!({"type": "picture_clear", "slide": [0, 0]}));
        assert_eq!((error.status, error.message.as_str()), (422, "This slide has no picture."));
    }

    /// The labels of the two operations are in the history, and the list of operations knows them.
    #[test]
    fn the_picture_operations_are_known_and_named() {
        assert!(OPS.contains(&"picture_set") && OPS.contains(&"picture_clear"));
        assert_eq!((label("picture_set"), label("picture_clear")), ("Add picture", "Remove picture"));
    }

    #[test]
    fn a_new_slide_teaches_the_ideas_of_the_slide_before_it() {
        let mut lecture = plan();
        let at = change(&mut lecture, &knowledge(), &json!({"type": "add", "part": 1, "index": 0})).unwrap();
        assert_eq!(at.0.as_deref(), Some("1.0"));
        let slide = &lecture["parts"][1]["slides"][0];
        assert_eq!(slide["title"], "Slide mới");
        assert_eq!(slide["unit_ids"], json!(["u"]));
    }

    /// AC-M2, AC-M4: a block takes a new place in its list, named by the gap it lands in as the slide shows it. The
    /// records hold the new order, and a blank slide's placeholders follow their texts.
    #[test]
    fn a_block_takes_a_new_place_in_its_list() {
        let mut lecture = plan();
        lecture["objectives"] = json!(["a", "b", "c"]);
        lecture["parts"][0]["slides"][0]["points"] = json!(["A", "B", "C", "D"]);
        lecture["parts"][0]["slides"][0]["placeholders"] = json!(["title", "points.0", "points.3"]);
        let (at, warnings) = change(&mut lecture, &knowledge(), &json!({"type": "reorder", "list": "parts.0.slides.0.points", "from": 0, "gap": 3})).unwrap();
        assert_eq!((at.as_deref(), warnings.len()), (Some("0.0"), 0));
        assert_eq!(lecture["parts"][0]["slides"][0]["points"], json!(["B", "C", "A", "D"]));
        assert_eq!(lecture["parts"][0]["slides"][0]["placeholders"], json!(["title", "points.2", "points.3"]));
        change(&mut lecture, &knowledge(), &json!({"type": "reorder", "list": "parts.0.slides.0.points", "from": 3, "gap": 0})).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][0]["points"], json!(["D", "B", "C", "A"]));
        assert_eq!(lecture["parts"][0]["slides"][0]["placeholders"], json!(["title", "points.3", "points.0"]));
        // A list outside the slides: no slide place.
        let (at, _) = change(&mut lecture, &knowledge(), &json!({"type": "reorder", "list": "objectives", "from": 2, "gap": 0})).unwrap();
        assert_eq!((at, lecture["objectives"].clone()), (None, json!(["c", "a", "b"])));

        // A table row moves in every column; a column moves with its cells; a point moves inside its column.
        let mut lecture = plan();
        let column = |name: &str| json!({"heading": name, "points": [format!("{name}0"), format!("{name}1"), format!("{name}2")]});
        lecture["parts"][0]["slides"][0] = json!({"layout": "table", "title": "T", "points": [], "columns": [column("a"), column("b")], "entries": [],
            "unit_ids": ["u"], "notes": "", "hidden": false, "placeholders": ["columns.0.heading", "columns.1.points.2"]});
        change(&mut lecture, &knowledge(), &json!({"type": "reorder", "list": "parts.0.slides.0.rows", "from": 2, "gap": 0})).unwrap();
        let slide = &lecture["parts"][0]["slides"][0];
        assert_eq!((slide["columns"][0]["points"].clone(), slide["columns"][1]["points"].clone()), (json!(["a2", "a0", "a1"]), json!(["b2", "b0", "b1"])));
        assert_eq!(slide["placeholders"], json!(["columns.0.heading", "columns.1.points.0"]));
        change(&mut lecture, &knowledge(), &json!({"type": "reorder", "list": "parts.0.slides.0.columns", "from": 1, "gap": 0})).unwrap();
        let slide = &lecture["parts"][0]["slides"][0];
        assert_eq!((slide["columns"][0]["heading"].as_str(), slide["columns"][0]["points"][0].as_str()), (Some("b"), Some("b2")));
        assert_eq!(slide["placeholders"], json!(["columns.1.heading", "columns.0.points.0"]));
        lecture["parts"][0]["slides"][0]["layout"] = json!("columns");
        change(&mut lecture, &knowledge(), &json!({"type": "reorder", "list": "parts.0.slides.0.columns.1.points", "from": 0, "gap": 2})).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][0]["columns"][1]["points"], json!(["a0", "a2", "a1"]));
    }

    /// AC-M3, AC-M6: a moved part keeps its offset with the layout it was moved on; a move back to its place, a reset, and
    /// a change of the layout or the picture leave no trace of it.
    #[test]
    fn a_part_moves_by_an_offset_and_goes_back() {
        let mut lecture = plan();
        let mut known = knowledge();
        known["units"] = json!([{"id": "u", "title": "Ý", "summary": "B", "explanation": "B", "evidence": []}]);
        let offset = |frame: &str, unit: &str, by: Value| json!({"type": "offset", "frame": frame, "unit": unit, "by": by, "on": "bullets-2"});
        let (at, _) = change(&mut lecture, &known, &offset("0.1", "title", json!([16, -8]))).unwrap();
        assert_eq!(at.as_deref(), Some("0.1"));
        change(&mut lecture, &known, &offset("0.1", "list", json!([0, 40]))).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][1]["offsets"], json!({"on": "bullets-2", "title": [16, -8], "list": [0, 40]}));
        let (at, _) = change(&mut lecture, &known, &offset("recap", "list", json!([8, 0]))).unwrap();
        assert_eq!((at, lecture["offsets"].clone()), (None, json!({"recap": {"on": "bullets-2", "list": [8, 0]}})));
        // The slide keeps them when it is copied; in another layout they mean nothing.
        change(&mut lecture, &known, &json!({"type": "duplicate", "slide": [0, 1]})).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][2]["offsets"]["title"], json!([16, -8]));
        let (_, warnings) = change(&mut lecture, &known, &json!({"type": "layout", "slide": [0, 2], "layout": "steps"})).unwrap();
        assert!(lecture["parts"][0]["slides"][2].get("offsets").is_none());
        assert!(warnings.iter().any(|warning| warning == "The moved blocks of this slide are back on their layout places."), "{warnings:?}");
        let (_, warnings) = change(&mut lecture, &known, &json!({"type": "layout", "slide": [0, 2], "layout": "points"})).unwrap();
        assert!(!warnings.iter().any(|warning| warning.contains("moved blocks")), "{warnings:?}");
        let mut with_picture = lecture.clone();
        let (_, warnings) = change(&mut with_picture, &known, &json!({"type": "picture_set", "slide": [0, 1], "picture": "pic-1"})).unwrap();
        assert!(with_picture["parts"][0]["slides"][1].get("offsets").is_none() && warnings.len() == 1);
        // Drawn in another layout since: the old offsets are of that layout and go.
        let mut again = lecture.clone();
        let mut op = offset("0.1", "list", json!([8, 8]));
        op["on"] = json!("big-bullets-1");
        change(&mut again, &known, &op).unwrap();
        assert_eq!(again["parts"][0]["slides"][1]["offsets"], json!({"on": "big-bullets-1", "list": [8, 8]}));
        // Back on its place, by a move or by a reset.
        change(&mut lecture, &known, &offset("0.1", "title", json!([0, 0]))).unwrap();
        assert_eq!(lecture["parts"][0]["slides"][1]["offsets"], json!({"on": "bullets-2", "list": [0, 40]}));
        change(&mut lecture, &known, &json!({"type": "reset", "frame": "0.1", "unit": "list"})).unwrap();
        assert!(lecture["parts"][0]["slides"][1].get("offsets").is_none());
        change(&mut lecture, &known, &json!({"type": "reset", "frame": "recap"})).unwrap();
        assert!(lecture.get("offsets").is_none());
        let error = change(&mut lecture, &known, &json!({"type": "reset", "frame": "0.1"})).unwrap_err();
        assert_eq!((error.status, error.message.as_str()), (422, "No block of this slide was moved."));
        assert_eq!(change(&mut lecture, &known, &offset("0.9", "title", json!([8, 8]))).unwrap_err().status, 409);
    }

    /// A reorder that names no list of the slide, no block of it, or the place the block has now changes nothing.
    #[test]
    fn a_reorder_that_changes_nothing_or_names_nothing_is_refused() {
        let mut lecture = plan();
        lecture["parts"][0]["slides"][0]["points"] = json!(["A", "B"]);
        let before = lecture.clone();
        for (list, from, gap, status) in [
            ("parts.0.slides.0.points", 0, 0, 422),
            ("parts.0.slides.0.points", 0, 1, 422),
            ("parts.0.slides.0.points", 2, 0, 409),
            ("parts.0.slides.0.points", 0, 3, 409),
            ("parts.0.slides.0.entries", 0, 1, 409),
            ("parts.0.slides.9.points", 0, 2, 409),
            ("parts.0.slides.0.unit_ids", 0, 1, 409),
            ("title", 0, 1, 409),
        ] {
            let error = change(&mut lecture, &knowledge(), &json!({"type": "reorder", "list": list, "from": from, "gap": gap})).unwrap_err();
            assert_eq!(error.status, status, "{list} {from} {gap}: {}", error.message);
            assert_eq!(lecture, before);
        }
    }
}
