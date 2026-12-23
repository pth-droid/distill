//! Arranging the blocks inside a slide (change `editor-finishing`, M1): a block takes a new place in its list.
//!
//! A block is named as the edit page names it: `parts.P.slides.S` and then `points.N`, `entries.N`, `columns.K`,
//! `columns.K.points.N` or a table's `rows.N`, or `objectives.N` and `takeaways.N`. The order lives in the records,
//! so the arrows and lines of a joined layout are drawn again for it, and every copy of the deck shows it.

use serde_json::{json, Map, Value};

use crate::deck_edits::{self, EditError};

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

/// The block the editor selects again after the edit, by its place in the records as saved.
pub fn selection(op: &Value) -> Option<String> {
    let place = |key: &str| op.get(key).and_then(Value::as_u64);
    match op.get("type").and_then(Value::as_str)? {
        "reorder" => {
            let (from, gap) = (place("from")?, place("gap")?);
            Some(format!("{}.{}", op.get("list")?.as_str()?, if gap > from { gap - 1 } else { gap }))
        }
        _ => None,
    }
}

/// Name every key of a block edit that is not well formed, as the other structure edits are checked in `slide_op`.
/// Whether its places are in the deck is checked when the edit is made.
pub fn check_op(op: &Map<String, Value>, fields: &mut Vec<String>) {
    let kind = op.get("type").and_then(Value::as_str).unwrap_or_default();
    let wants = |key: &str| match key {
        "list" | "from" | "gap" => kind == "reorder",
        _ => false,
    };
    for key in ["list", "from", "gap"] {
        let fits = match (key, op.get(key)) {
            (_, None) => !wants(key),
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
