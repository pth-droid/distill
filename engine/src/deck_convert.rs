//! Change one slide's layout without asking the AI again.
//!
//! The slide is read as blocks, each a heading and its points, then written in
//! the shape of the new layout. Counts the new layout cannot hold are cut or
//! merged, and each cut is a warning. The result passes the same contracts the
//! AI's slides meet, so an unsupported layout is unavailable with the reason.

use serde_json::{json, Map, Value};

use crate::{deck, models};

const LAYOUTS: [(&str, &str, &str); 10] = [
    ("points", "Bullet points", "Key ideas as short rows."),
    ("steps", "Steps", "An ordered procedure."),
    ("compare", "Compare two", "Two options side by side."),
    (
        "columns",
        "Columns",
        "Two to four parallel groups, each with a heading.",
    ),
    ("table", "Table", "Groups read across, row by row."),
    ("timeline", "Timeline", "Ordered moments with a label each."),
    (
        "pyramid",
        "Pyramid",
        "Three to five levels, narrow top to broad base.",
    ),
    ("funnel", "Funnel", "Three to five stages that narrow."),
    (
        "stats",
        "Key figures",
        "Figures the source states, each with what it means.",
    ),
    (
        "quote",
        "Quote",
        "The source's own words, with your points beneath.",
    ),
];

const TEXT: usize = 260;
const LABEL: usize = 40;
const HEADING: usize = 120;
const PER_COLUMN: usize = 5;
const POINTS: usize = 6;

/// The slide cannot take this layout; the message says why.
#[derive(Debug, Clone)]
pub struct Unavailable(pub String);

impl std::fmt::Display for Unavailable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Unavailable {}

fn family(layout: &str) -> Option<&'static str> {
    match layout {
        "points" | "steps" | "quote" => Some("points"),
        "compare" | "columns" | "table" => Some("columns"),
        "timeline" | "pyramid" | "funnel" | "stats" => Some("entries"),
        _ => None,
    }
}

fn entry_limits(layout: &str) -> Option<(usize, usize)> {
    match layout {
        "timeline" => Some((2, 6)),
        "pyramid" | "funnel" => Some((3, 5)),
        "stats" => Some((2, 4)),
        _ => None,
    }
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

type Block = (Option<String>, Vec<String>);

fn blocks_of(slide: &Value) -> Result<Vec<Block>, Unavailable> {
    let layout = slide.get("layout").and_then(Value::as_str).unwrap_or_default();
    match family(layout) {
        Some("points") => Ok(strings(slide, "points")
            .into_iter()
            .map(|point| (None, vec![point]))
            .collect()),
        Some("entries") => Ok(slide
            .get("entries")
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| {
                        (
                            Some(
                                entry
                                    .get("label")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                            ),
                            vec![
                                entry
                                    .get("text")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                            ],
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()),
        Some("columns") => Ok(slide
            .get("columns")
            .and_then(Value::as_array)
            .map(|columns| {
                columns
                    .iter()
                    .map(|column| {
                        (
                            Some(
                                column
                                    .get("heading")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                            ),
                            strings(column, "points"),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()),
        _ => Err(Unavailable("This layout does not exist.".into())),
    }
}

fn shorten(text: &str, limit: usize, warnings: &mut Vec<String>, what: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= limit {
        return text;
    }
    warnings.push(format!("{what} was shortened to {limit} characters."));
    let cut: String = text.chars().take(limit.saturating_sub(1)).collect();
    let piece = match cut.rfind(' ') {
        Some(index) => &cut[..index],
        None => cut.as_str(),
    };
    format!(
        "{}.",
        piece.trim_end_matches(|character| character == ',' || character == ';' || character == ':')
    )
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

fn labelled_text(text: &str, limit: usize) -> Option<(String, String)> {
    let value = deck::Text::plain(text);
    deck::labelled(&value, limit as f64).map(|(head, body)| (head.value, body.value))
}

fn as_points(blocks: &[Block], warnings: &mut Vec<String>) -> Vec<String> {
    let mut points = Vec::new();
    for (head, body) in blocks {
        let text = match head {
            Some(head) => format!("{head}: {}", body.join("; ")),
            None => body.join(" "),
        };
        points.push(shorten(&text, TEXT, warnings, "A point"));
    }
    if points.len() > POINTS {
        warnings.push(format!(
            "{} left out: a slide holds {POINTS}.",
            plural(points.len() - POINTS, "point")
        ));
    }
    points.truncate(POINTS);
    points
}

fn as_entries(
    blocks: &[Block],
    low: usize,
    high: usize,
    layout: &str,
    warnings: &mut Vec<String>,
) -> Result<Vec<Value>, Unavailable> {
    let mut entries = Vec::new();
    let mut numbered = false;
    for (index, (head, body)) in blocks.iter().enumerate() {
        let mut text = body.join(" ");
        let mut head = head.clone();
        if head.is_none() {
            if let Some((label, rest)) = labelled_text(&text, LABEL) {
                head = Some(label);
                text = rest;
            }
        }
        let head = match head {
            Some(head) => head,
            None => {
                numbered = true;
                (index + 1).to_string()
            }
        };
        entries.push(json!({
            "label": shorten(&head, LABEL, warnings, "A label"),
            "text": shorten(&text, TEXT, warnings, "A text"),
        }));
    }
    if entries.len() < low {
        return Err(Unavailable(format!(
            "A {layout} slide needs at least {low} items; this slide has {}.",
            entries.len()
        )));
    }
    if entries.len() > high {
        warnings.push(format!(
            "{} left out: a {layout} slide holds {high}.",
            plural(entries.len() - high, "item")
        ));
    }
    if numbered {
        warnings.push("Some labels are numbers, because those points have no 'Label: text' form. Edit them after applying.".into());
    }
    entries.truncate(high);
    Ok(entries)
}

fn as_columns(
    blocks: &[Block],
    layout: &str,
    warnings: &mut Vec<String>,
    vi: bool,
) -> Result<Vec<Value>, Unavailable> {
    let (low, high) = if layout == "compare" { (2, 2) } else { (2, 4) };
    if blocks.len() < low {
        return Err(Unavailable(format!(
            "A {layout} slide needs at least two groups; this slide has {}.",
            blocks.len()
        )));
    }
    let mut columns: Vec<Map<String, Value>> = Vec::new();
    let mut placeholder = false;
    for (index, (head, body)) in blocks.iter().enumerate() {
        let mut head = head.clone();
        let mut body = body.clone();
        if head.is_none() {
            if let Some(first) = body.first() {
                if let Some((label, rest)) = labelled_text(first, HEADING) {
                    head = Some(label);
                    body = vec![rest];
                }
            }
        }
        let head = match head {
            Some(head) => head,
            None => {
                placeholder = true;
                if vi {
                    format!("Ý {}", index + 1)
                } else {
                    format!("Point {}", index + 1)
                }
            }
        };
        let mut column = Map::new();
        column.insert("heading".into(), json!(head));
        column.insert("points".into(), json!(body));
        columns.push(column);
    }
    if columns.len() > high {
        let merged = columns.split_off(high - 1);
        let heading = merged[0]
            .get("heading")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        warnings.push(format!(
            "{} merged into the last column, {}: a {layout} slide holds {high}.",
            plural(merged.len(), "group"),
            py_repr(&heading)
        ));
        let mut points = Vec::new();
        for column in &merged {
            points.extend(
                column
                    .get("points")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            );
        }
        let mut last = Map::new();
        last.insert("heading".into(), json!(heading));
        last.insert("points".into(), Value::Array(points));
        columns.push(last);
    }
    for column in &mut columns {
        let heading = column
            .get("heading")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut points = column
            .get("points")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if points.len() > PER_COLUMN {
            warnings.push(format!(
                "{} left out of {}: a column holds {PER_COLUMN}.",
                plural(points.len() - PER_COLUMN, "point"),
                py_repr(&heading)
            ));
            points.truncate(PER_COLUMN);
        }
        let points: Vec<Value> = points
            .iter()
            .map(|point| {
                json!(shorten(
                    point.as_str().unwrap_or_default(),
                    TEXT,
                    warnings,
                    "A point"
                ))
            })
            .collect();
        column.insert(
            "heading".into(),
            json!(shorten(&heading, HEADING, warnings, "A heading")),
        );
        column.insert("points".into(), Value::Array(points));
    }
    if placeholder {
        warnings.push("Some headings are placeholders, because those points have no 'Label: text' form. Edit them after applying.".into());
    }
    if layout == "table" {
        let rows = columns
            .iter()
            .map(|column| {
                column
                    .get("points")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    .unwrap_or(0)
            })
            .min()
            .unwrap_or(0);
        let uneven = columns.iter().any(|column| {
            column
                .get("points")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0)
                != rows
        });
        if uneven {
            warnings.push(format!(
                "Every column was cut to {}, the fewest any column has: a table reads across.",
                plural(rows, "row")
            ));
            for column in &mut columns {
                if let Some(points) = column.get_mut("points").and_then(Value::as_array_mut) {
                    points.truncate(rows);
                }
            }
        }
    } else if layout == "columns"
        && columns
            .iter()
            .map(|column| {
                column
                    .get("points")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    .unwrap_or(0)
            })
            .sum::<usize>()
            > 12
    {
        return Err(Unavailable(
            "A columns slide holds at most twelve points in all.".into(),
        ));
    }
    Ok(columns.into_iter().map(Value::Object).collect())
}

/// Python `repr` for the headings named in warnings.
fn py_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(quote);
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn candidate(slide: &Value, layout: &str, vi: bool) -> Result<(Value, Vec<String>), Unavailable> {
    if family(layout).is_none() {
        return Err(Unavailable("This layout does not exist.".into()));
    }
    let mut warnings = Vec::new();
    let blocks = blocks_of(slide)?;
    let mut changed = slide.as_object().cloned().unwrap_or_default();
    changed.insert("layout".into(), json!(layout));
    changed.insert("points".into(), json!([]));
    changed.insert("columns".into(), json!([]));
    changed.insert("entries".into(), json!([]));
    match family(layout) {
        Some("points") => {
            let points = as_points(&blocks, &mut warnings);
            if points.is_empty() {
                return Err(Unavailable("This slide has no text to carry over.".into()));
            }
            changed.insert("points".into(), json!(points));
        }
        Some("entries") => {
            let (low, high) = entry_limits(layout).unwrap_or((0, 0));
            changed.insert(
                "entries".into(),
                json!(as_entries(&blocks, low, high, layout, &mut warnings)?),
            );
        }
        _ => {
            changed.insert(
                "columns".into(),
                json!(as_columns(&blocks, layout, &mut warnings, vi)?),
            );
        }
    }
    Ok((Value::Object(changed), warnings))
}

pub fn problem(message: &str) -> String {
    if message.starts_with("A stats figure") {
        return "A stats slide shows only figures the source states, and these labels are not."
            .into();
    }
    if message.starts_with("A quote slide") {
        return "A quote slide needs an idea with the source's original words; this slide's ideas have none."
            .into();
    }
    message.to_string()
}

/// The checked slide in another layout, and its warnings.
pub fn convert(
    knowledge: &Value,
    slide: &Value,
    layout: &str,
) -> Result<(Value, Vec<String>), Unavailable> {
    if slide.get("layout").and_then(Value::as_str) == Some(layout) {
        return Err(Unavailable("The slide already has this layout.".into()));
    }
    let vi = knowledge.get("language").and_then(Value::as_str) == Some("vi");
    let (changed, warnings) = candidate(slide, layout, vi)?;
    let mut plan = json!({
        "title": "x",
        "objectives": ["x", "x"],
        "takeaways": ["x", "x"],
        "parts": [{"chapter_id": "overview", "slides": [changed]}],
    });
    if let Err(error) = models::normalize_lecture_plan(&mut plan) {
        return Err(Unavailable(problem(&error)));
    }
    if let Err(error) = models::validate_lecture(knowledge, &plan) {
        return Err(Unavailable(problem(&error)));
    }
    let checked = plan["parts"][0]["slides"][0].clone();
    Ok((checked, warnings))
}

/// Every layout, with whether this slide can take it, why not, and what taking it would cut.
pub fn options(knowledge: &Value, slide: &Value) -> Vec<Value> {
    let mut found = Vec::new();
    for (layout, name, hint) in LAYOUTS {
        let current = slide.get("layout").and_then(Value::as_str) == Some(layout);
        let mut entry = json!({
            "layout": layout,
            "name": name,
            "hint": hint,
            "current": current,
            "available": false,
            "reason": "",
            "warnings": [],
        });
        if !current {
            match convert(knowledge, slide, layout) {
                Ok((_, warnings)) => {
                    entry["available"] = json!(true);
                    entry["warnings"] = json!(warnings);
                }
                Err(error) => entry["reason"] = json!(error.0),
            }
        }
        found.push(entry);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slide(layout: &str, points: &[&str], entries: &[(&str, &str)]) -> Value {
        json!({
            "layout": layout,
            "title": "T",
            "points": points,
            "columns": [],
            "entries": entries
                .iter()
                .map(|(label, text)| json!({"label": label, "text": text}))
                .collect::<Vec<_>>(),
            "unit_ids": ["u"],
            "notes": "",
            "hidden": false,
        })
    }

    fn knowledge() -> Value {
        json!({
            "language": "en",
            "units": [{
                "id": "u", "title": "T", "summary": "S", "explanation": "E",
                "evidence": [{"quote": "q"}]
            }]
        })
    }

    #[test]
    fn points_become_a_compare_slide_only_with_two_labels() {
        let source = slide("points", &["Charge: hot water", "Brew: pour"], &[]);
        let (changed, warnings) = convert(&knowledge(), &source, "compare").unwrap();
        assert_eq!(changed["columns"][0]["heading"], "Charge");
        assert_eq!(changed["columns"][1]["points"][0], "pour");
        assert!(warnings.is_empty());

        let bare = slide("points", &["one", "two"], &[]);
        let (changed, warnings) = convert(&knowledge(), &bare, "compare").unwrap();
        assert_eq!(changed["columns"][0]["heading"], "Point 1");
        assert_eq!(changed["columns"][1]["points"][0], "two");
        assert!(warnings.iter().any(|w| w.contains("placeholders")));
    }

    #[test]
    fn too_few_items_is_unavailable_with_the_reason() {
        let source = slide("points", &["one", "two"], &[]);
        let error = convert(&knowledge(), &source, "pyramid").unwrap_err();
        assert_eq!(
            error.0,
            "A pyramid slide needs at least 3 items; this slide has 2."
        );
    }

    #[test]
    fn shortening_adds_a_period_and_warns() {
        let mut warnings = Vec::new();
        let text = "a".repeat(300);
        let short = shorten(&text, 260, &mut warnings, "A point");
        assert_eq!(short.chars().count(), 260);
        assert!(short.ends_with('.'));
        assert_eq!(warnings, vec!["A point was shortened to 260 characters."]);
    }

    #[test]
    fn the_same_layout_is_refused() {
        let source = slide("points", &["one"], &[]);
        let error = convert(&knowledge(), &source, "points").unwrap_err();
        assert_eq!(error.0, "The slide already has this layout.");
    }
}
