//! Arranging the blocks inside a slide (change `editor-finishing`, M1): a block takes a new place in its list, and a
//! part of the slide that stands on its own moves off its layout place by an offset. A list with room takes a block more.
//!
//! A block is named as the edit page names it: `parts.P.slides.S` and then `points.N`, `entries.N`, `columns.K`,
//! `columns.K.points.N` or a table's `rows.N`, or `objectives.N` and `takeaways.N`. The order lives in the records,
//! so the arrows and lines of a joined layout are drawn again for it, and every copy of the deck shows it.

use serde_json::{json, Map, Value};

use crate::deck_edits::{self, EditError};
use crate::models;

fn gone() -> EditError {
    EditError::new("This block is no longer in the slides. Reload the editor.", 409)
}

fn number(op: &Value, key: &str) -> Result<usize, EditError> {
    op.get(key).and_then(Value::as_u64).and_then(|number| usize::try_from(number).ok()).ok_or_else(gone)
}

/// The place of the slide a list is on, "P.S"; none for the objectives and the takeaways.
fn slide_of(list: &str) -> Option<String> {
    deck_edits::split_slide(list).map(|((part, slide), _)| format!("{part}.{slide}"))
}

/// The arrays a list is kept in: one, or a table's every column for its rows.
fn arrays<'a>(lecture: &'a mut Value, list: &str) -> Result<Vec<&'a mut Vec<Value>>, EditError> {
    let (container, kind) = list.rsplit_once('.').unwrap_or(("", list));
    let keys: Vec<String> = container.split('.').filter(|key| !key.is_empty()).map(str::to_string).collect();
    let target = deck_edits::value_at(lecture, &keys)?;
    if kind == "rows" {
        let columns = target.get_mut("columns").and_then(Value::as_array_mut).ok_or_else(gone)?;
        return columns.iter_mut().map(|column| column.get_mut("points").and_then(Value::as_array_mut).ok_or_else(gone)).collect();
    }
    Ok(vec![target.get_mut(kind).and_then(Value::as_array_mut).ok_or_else(gone)?])
}

/// Move the block at `from` to `gap`, a place between two blocks as the slide shows them (0 is before the first).
/// Returns the slide's place.
pub fn reorder(lecture: &mut Value, op: &Value) -> Result<Option<String>, EditError> {
    let list = op.get("list").and_then(Value::as_str).unwrap_or_default();
    // The same lists a block can be removed from: the lists the slide's layout shows.
    let count = deck_edits::keeps(lecture).get(list).and_then(|rule| rule["count"].as_u64()).ok_or_else(gone)? as usize;
    let (from, gap) = (number(op, "from")?, number(op, "gap")?);
    if from >= count || gap > count {
        return Err(gone());
    }
    let to = if gap > from { gap - 1 } else { gap };
    if to == from {
        return Err(EditError::new("The block is already there.", 422));
    }
    for items in arrays(lecture, list)? {
        if from >= items.len() || to >= items.len() {
            return Err(gone());
        }
        let block = items.remove(from);
        items.insert(to, block);
    }
    deck_edits::renumber_placeholders(lecture, list, |index| {
        Some(match index {
            _ if index == from => to,
            _ if from < index && index <= to => index - 1,
            _ if to <= index && index < from => index + 1,
            _ => index,
        })
    });
    Ok(slide_of(list))
}

/// The lists that take one more block, under the most their contract allows (`models`), as the edit page shows them. Of a
/// table the rows and the columns, not the cells. A figure on a slide the source stands behind must be one the source
/// states, so a list of figures takes a new one only on a slide the presenter added.
pub fn rooms(lecture: &Value) -> Vec<String> {
    let count = |value: &Value, key: &str| value.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    let mut lists = Vec::new();
    for (key, most) in [("objectives", models::MOST_OBJECTIVES), ("takeaways", models::MOST_TAKEAWAYS)] {
        if count(lecture, key) < most {
            lists.push(key.to_string());
        }
    }
    for (p, part) in lecture.get("parts").and_then(Value::as_array).into_iter().flatten().enumerate() {
        for (s, slide) in part.get("slides").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let at = format!("parts.{p}.slides.{s}");
            let layout = slide.get("layout").and_then(Value::as_str).unwrap_or("points");
            if let Some((_, most)) = models::column_range(layout) {
                let columns = slide.get("columns").and_then(Value::as_array).cloned().unwrap_or_default();
                let held: Vec<usize> = columns.iter().map(|column| count(column, "points")).collect();
                let full = layout == "columns" && held.iter().sum::<usize>() >= models::MOST_COLUMN_SLIDE_POINTS;
                if columns.len() < most && !full {
                    lists.push(format!("{at}.columns"));
                }
                if layout == "table" {
                    if held.first().is_some_and(|rows| *rows < models::MOST_COLUMN_POINTS) {
                        lists.push(format!("{at}.rows"));
                    }
                } else if !full {
                    lists.extend((0..held.len()).filter(|k| held[*k] < models::MOST_COLUMN_POINTS).map(|k| format!("{at}.columns.{k}.points")));
                }
            } else if let Some((_, most)) = models::entry_range(layout) {
                let added = slide.get("added").and_then(Value::as_bool).unwrap_or(false);
                if count(slide, "entries") < most && (layout != "stats" || added) {
                    lists.push(format!("{at}.entries"));
                }
            } else {
                let most = if layout == models::PICTURE_LAYOUT { models::PICTURE_POINTS } else { models::MOST_POINTS };
                if count(slide, "points") < most {
                    lists.push(format!("{at}.points"));
                }
            }
        }
    }
    lists
}

/// Put one more block at the end of a list, its texts placeholders in the deck's language as those of a blank slide.
/// Returns the slide's place and the new block's.
pub fn add_block(lecture: &mut Value, op: &Value, language: &str) -> Result<(Option<String>, String), EditError> {
    let list = op.get("list").and_then(Value::as_str).unwrap_or_default();
    if !rooms(lecture).iter().any(|other| other == list) {
        let known = deck_edits::keeps(lecture).contains_key(list);
        return Err(if known { EditError::new("This list holds as many blocks as it can.", 422) } else { gone() });
    }
    let word = |key: &str, n: usize| deck_edits::template_word(key, language == "vi").replace("{n}", &n.to_string());
    let (container, kind) = list.rsplit_once('.').unwrap_or(("", list));
    let keys: Vec<String> = container.split('.').filter(|key| !key.is_empty()).map(str::to_string).collect();
    let slide = deck_edits::split_slide(list).map(|((part, slide), _)| vec!["parts".into(), part.to_string(), "slides".into(), slide.to_string()]);
    let layout = match &slide {
        Some(keys) => deck_edits::value_at(lecture, keys)?.get("layout").and_then(Value::as_str).unwrap_or("points").to_string(),
        None => String::new(),
    };
    let target = deck_edits::value_at(lecture, &keys)?;
    let held = if kind == "rows" { target["columns"][0]["points"].as_array() } else { target.get(kind).and_then(Value::as_array) };
    let index = held.map(Vec::len).ok_or_else(gone)?;
    let place = format!("{list}.{index}");
    let (block, texts) = match kind {
        "rows" => (json!(word("cell", index + 1)), Vec::new()),
        "columns" => {
            let rows = if layout == "table" { target["columns"][0]["points"].as_array().map_or(1, Vec::len) } else { 1 };
            let cell = if layout == "table" { "cell" } else { "point" };
            let points: Vec<String> = (0..rows).map(|row| word(cell, row + 1)).collect();
            let texts = std::iter::once(format!("{place}.heading")).chain((0..rows).map(|row| format!("{place}.points.{row}"))).collect();
            (json!({"heading": word(if layout == "table" { "heading" } else { "group" }, index + 1), "points": points}), texts)
        }
        "entries" => {
            let (label, text) = deck_edits::entry_words(&layout);
            (json!({"label": word(label, index + 1), "text": word(text, index + 1)}), vec![format!("{place}.label"), format!("{place}.text")])
        }
        "objectives" => (json!(word("objective", index + 1)), vec![place.clone()]),
        "takeaways" => (json!(word("takeaway", index + 1)), vec![place.clone()]),
        _ => (json!(word(if layout == "steps" { "step" } else { "point" }, index + 1)), vec![place.clone()]),
    };
    let mut texts = texts;
    if kind == "rows" {
        let columns = target.get("columns").and_then(Value::as_array).map_or(0, Vec::len);
        texts = (0..columns).map(|column| format!("{container}.columns.{column}.points.{index}")).collect();
    }
    for items in arrays(lecture, list)? {
        items.push(block.clone());
    }
    deck_edits::hold_placeholders(lecture, &texts)?;
    Ok((slide_of(list), place))
}

/// The moved parts of one slide in the records: in the slide itself, or under the name of a slide outside the parts.
fn offsets_of<'a>(lecture: &'a mut Value, frame: &str) -> Result<&'a mut Map<String, Value>, EditError> {
    if let Some((part, slide)) = frame.split_once('.') {
        let keys = ["parts", part, "slides", slide].map(str::to_string);
        return deck_edits::value_at(lecture, &keys)?.as_object_mut().ok_or_else(gone);
    }
    let map = lecture.as_object_mut().ok_or_else(gone)?;
    map.entry("offsets").or_insert_with(|| json!({})).as_object_mut().ok_or_else(gone)
}

/// Keep where a person moved a part of a slide (`offset`), or put one part or every part back (`reset`). The offset is
/// from the part's place in the layout it was drawn in, `on`; offsets made on another layout go.
pub fn offset(lecture: &mut Value, op: &Value) -> Result<Option<String>, EditError> {
    let text = |key: &str| op.get(key).and_then(Value::as_str);
    let frame = text("frame").ok_or_else(gone)?;
    let key = if frame.contains('.') { "offsets" } else { frame };
    let holder = offsets_of(lecture, frame)?;
    let mut moved = holder.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
    if op.get("type").and_then(Value::as_str) == Some("reset") {
        let parts = |moved: &Map<String, Value>| moved.keys().filter(|key| *key != "on").count();
        let before = parts(&moved);
        match text("unit") {
            Some(unit) => drop(moved.shift_remove(unit)),
            None => moved.clear(),
        }
        if parts(&moved) == before {
            return Err(EditError::new("No block of this slide was moved.", 422));
        }
    } else {
        let on = text("on").ok_or_else(gone)?;
        if moved.get("on").and_then(Value::as_str) != Some(on) {
            moved = Map::new();
            moved.insert("on".into(), json!(on));
        }
        let by = op.get("by").cloned().ok_or_else(gone)?;
        if by == json!([0, 0]) {
            moved.shift_remove(text("unit").ok_or_else(gone)?);
        } else {
            moved.insert(text("unit").ok_or_else(gone)?.into(), by);
        }
    }
    if moved.keys().any(|key| key != "on") {
        holder.insert(key.into(), Value::Object(moved));
    } else {
        holder.shift_remove(key);
    }
    if !frame.contains('.') && holder.is_empty() {
        lecture.as_object_mut().ok_or_else(gone)?.shift_remove("offsets");
    }
    Ok(frame.contains('.').then(|| frame.to_string()))
}

/// The block the editor selects again after the edit, by its place in the records as saved.
pub fn selection(op: &Value, lecture: &Value) -> Option<String> {
    let place = |key: &str| op.get(key).and_then(Value::as_u64);
    match op.get("type").and_then(Value::as_str)? {
        "reorder" => {
            let (from, gap) = (place("from")?, place("gap")?);
            Some(format!("{}.{}", op.get("list")?.as_str()?, if gap > from { gap - 1 } else { gap }))
        }
        "add_block" => {
            let list = op.get("list")?.as_str()?;
            let count = deck_edits::keeps(lecture).get(list)?["count"].as_u64()?;
            Some(format!("{list}.{}", count.checked_sub(1)?))
        }
        "offset" | "reset" => Some(format!("unit:{}", op.get("unit")?.as_str()?)),
        _ => None,
    }
}

/// Name every key of a block edit that is not well formed, as the other structure edits are checked in `slide_op`.
/// Whether its places are in the deck is checked when the edit is made.
pub fn check_op(op: &Map<String, Value>, fields: &mut Vec<String>) {
    let kind = op.get("type").and_then(Value::as_str).unwrap_or_default();
    let wants = |key: &str| match key {
        "list" => kind == "reorder" || kind == "add_block",
        "from" | "gap" => kind == "reorder",
        "frame" | "unit" => kind == "offset" || kind == "reset",
        "by" | "on" => kind == "offset",
        _ => false,
    };
    for key in ["list", "from", "gap", "frame", "unit", "by", "on"] {
        let fits = match (key, op.get(key)) {
            ("unit", None) => kind != "offset",
            (_, None) => !wants(key),
            ("frame", Some(Value::String(frame))) => {
                let place = |text: &str| (1..=2).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
                wants(key) && frame.split_once('.').map_or(models::is_frame_name(frame), |(part, slide)| place(part) && place(slide))
            }
            ("unit", Some(Value::String(unit))) => wants(key) && models::MOVED_PARTS.contains(&unit.as_str()),
            ("on", Some(Value::String(on))) => wants(key) && models::is_drawn_name(on),
            ("by", Some(Value::Array(by))) => {
                let inside = |value: &Value, limit: i64| value.as_i64().is_some_and(|number| number.abs() <= limit);
                wants(key) && by.len() == 2 && inside(&by[0], 1280) && inside(&by[1], 720)
            }
            ("list", Some(Value::String(list))) => {
                wants(key) && !list.is_empty() && list.len() <= 80
                    && list.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.')
            }
            ("from" | "gap", Some(value)) => wants(key) && value.as_u64().is_some_and(|number| number <= 99),
            _ => false,
        };
        if !fits {
            fields.push(format!("body.op.{key}"));
        }
    }
}

/// A block edit names places as the page showed them, and the removals that travel with it are applied first, so the
/// places are moved up past what was removed. An edit of a block that was itself removed is refused.
pub fn after_removals(op: &Value, removals: &[String]) -> Result<Value, EditError> {
    let Some(list) = op.get("list").and_then(Value::as_str) else {
        return Ok(op.clone());
    };
    let removed = || EditError::new("This block is being removed. Put it back first.", 422);
    let before = |list: &str, index: usize| {
        let mut gone: Vec<usize> =
            removals.iter().filter_map(|place| place.strip_prefix(&format!("{list}."))?.parse().ok()).collect();
        gone.sort_unstable();
        gone.dedup();
        (gone.contains(&index), gone.iter().filter(|other| **other < index).count())
    };
    let mut op = op.clone();
    if let Some(from) = op.get("from").and_then(Value::as_u64) {
        let (gone, earlier) = before(list, from as usize);
        if gone {
            return Err(removed());
        }
        op["from"] = json!(from as usize - earlier);
    }
    if let Some(gap) = op.get("gap").and_then(Value::as_u64) {
        op["gap"] = json!(gap as usize - before(list, gap as usize).1);
    }
    // A point's column moves up too.
    if let Some((columns, column)) = list.strip_suffix(".points").and_then(|list| list.rsplit_once('.')) {
        if let (true, Ok(index)) = (columns.ends_with(".columns"), column.parse::<usize>()) {
            let (gone, earlier) = before(columns, index);
            if gone {
                return Err(removed());
            }
            op["list"] = json!(format!("{columns}.{}.points", index - earlier));
        }
    }
    Ok(op)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-M7: every list under its most takes a block until it is full, in every template, and the deck stays valid; a
    /// full list, and a list of the source's figures, takes none.
    #[test]
    fn a_list_takes_placeholder_blocks_until_it_is_full() {
        let knowledge = json!({"language": "vi", "chapters": [{"id": "chapter_01", "title": "Phần"}], "units": [{"id": "u"}]});
        for language in ["vi", "en"] {
            for (layout, most) in [("points", 6), ("steps", 6), ("compare", 12), ("columns", 12), ("table", 20), ("timeline", 6), ("pyramid", 5), ("funnel", 5), ("stats", 4)] {
                let mut lecture = json!({"title": "Rang", "objectives": ["a", "b"], "takeaways": ["c", "d"],
                    "parts": [{"chapter_id": "chapter_01", "slides": [deck_edits::blank_slide(layout, language).unwrap()]}]});
                let mut added = 0;
                while let Some(list) = rooms(&lecture).pop() {
                    let before = deck_edits::placeholder_fields(&lecture).len();
                    let (_, place) = add_block(&mut lecture, &json!({"type": "add_block", "list": list}), language).unwrap();
                    assert!(place.starts_with(&list), "{place}");
                    models::normalize_lecture_plan(&mut lecture).unwrap_or_else(|error| panic!("{layout} {list}: {error}"));
                    models::validate_lecture(&knowledge, &lecture).unwrap_or_else(|error| panic!("{layout} {list}: {error}"));
                    let after = deck_edits::placeholder_fields(&lecture);
                    assert!(after.len() > before && after.iter().any(|field| field.starts_with(&place) || list.ends_with(".rows")), "{after:?}");
                    added += 1;
                    assert!(added < 40, "{layout}");
                }
                let slide = &lecture["parts"][0]["slides"][0];
                let points = |value: &Value| value["points"].as_array().map_or(0, Vec::len);
                let held = points(slide) + slide["entries"].as_array().map_or(0, Vec::len) + slide["columns"].as_array().into_iter().flatten().map(points).sum::<usize>();
                assert_eq!(held, if layout == "compare" { 10 } else { most }, "{layout}");
                assert_eq!((lecture["objectives"].as_array().unwrap().len(), lecture["takeaways"].as_array().unwrap().len()), (5, 6));
                let error = add_block(&mut lecture, &json!({"list": "objectives"}), language).unwrap_err();
                assert_eq!((error.status, error.message.as_str()), (422, "This list holds as many blocks as it can."));
            }
        }
        let mut stats = deck_edits::blank_slide("stats", "en").unwrap();
        stats["added"] = json!(false);
        let mut lecture = json!({"objectives": ["a", "b"], "takeaways": ["c", "d"], "parts": [{"slides": [stats]}]});
        assert_eq!(rooms(&lecture), ["objectives", "takeaways"]);
        assert_eq!(add_block(&mut lecture, &json!({"list": "parts.0.slides.9.points"}), "en").unwrap_err().status, 409);
        // Typed over, moved and removed like the placeholders of a blank slide.
        add_block(&mut lecture, &json!({"list": "objectives"}), "vi").unwrap();
        assert_eq!((lecture["objectives"][2].as_str(), lecture["placeholders"].clone()), (Some("Mục tiêu 3"), json!(["objectives.2"])));
        reorder(&mut lecture, &json!({"list": "objectives", "from": 2, "gap": 0})).unwrap();
        assert_eq!(lecture["placeholders"], json!(["objectives.0"]));
        let mut records = json!({"lecture": lecture.clone()});
        deck_edits::remove(&mut records, &["objectives.0".into()]).unwrap();
        assert_eq!(records["lecture"]["placeholders"], json!([]));
        let mut records = json!({"lecture": lecture});
        deck_edits::typed_over(&mut records, &[json!({"field": "objectives.0"})]);
        assert_eq!(records["lecture"]["placeholders"], json!([]));
    }

    #[test]
    fn places_move_up_past_the_blocks_removed_with_the_same_edit() {
        let removals: Vec<String> = ["parts.0.slides.0.points.0", "parts.0.slides.0.points.2", "parts.0.slides.1.columns.0"].map(String::from).to_vec();
        let op = |list: &str, from: usize, gap: usize| json!({"type": "reorder", "list": list, "from": from, "gap": gap});
        assert_eq!(after_removals(&op("parts.0.slides.0.points", 3, 1), &removals).unwrap(), op("parts.0.slides.0.points", 1, 0));
        assert_eq!(after_removals(&op("parts.0.slides.1.columns.2.points", 0, 2), &removals).unwrap(), op("parts.0.slides.1.columns.1.points", 0, 2));
        assert_eq!(after_removals(&op("parts.0.slides.0.points", 2, 0), &removals).unwrap_err().status, 422);
        assert_eq!(after_removals(&op("parts.0.slides.1.columns.0.points", 1, 0), &removals).unwrap_err().status, 422);
        let hide = json!({"type": "hide", "slide": [0, 0]});
        assert_eq!(after_removals(&hide, &removals).unwrap(), hide);
    }
}
