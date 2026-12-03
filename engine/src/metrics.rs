//! Deterministic measures of what a page shows, relative to its complete source.

use serde_json::{json, Map, Value};

use crate::chapters::{note_leaf_limit, py_round_digits};

fn snippets(source: &Value) -> &[Value] {
    source
        .get("snippets")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

pub fn source_positions(source: &Value) -> std::collections::HashMap<String, f64> {
    let total = snippets(source).len().max(1) as f64;
    snippets(source)
        .iter()
        .enumerate()
        .filter_map(|(index, snippet)| {
            snippet
                .get("id")
                .and_then(Value::as_str)
                .map(|id| (id.to_string(), index as f64 / total))
        })
        .collect()
}

pub fn first_cited_position(
    item: &Value,
    positions: &std::collections::HashMap<String, f64>,
) -> Option<f64> {
    let mut cited: Vec<f64> = Vec::new();
    if let Some(evidence) = item.get("evidence").and_then(Value::as_array) {
        for entry in evidence {
            if let Some(ids) = entry.get("snippet_ids").and_then(Value::as_array) {
                for id in ids.iter().filter_map(Value::as_str) {
                    if let Some(position) = positions.get(id) {
                        cited.push(*position);
                    }
                }
            }
        }
    }
    cited.into_iter().reduce(f64::min)
}

pub fn evenly_spaced(items: &[&Value], limit: usize) -> Vec<Value> {
    if limit == 0 {
        return Vec::new();
    }
    if items.len() <= limit {
        return items.iter().map(|item| (*item).clone()).collect();
    }
    if limit == 1 {
        return vec![items[0].clone()];
    }
    (0..limit)
        .map(|index| {
            let position = crate::chapters::py_round(
                index as f64 * (items.len() - 1) as f64 / (limit - 1) as f64,
            ) as usize;
            items[position].clone()
        })
        .collect()
}

pub fn spread_by_source_position(
    items: &[Value],
    positions: &std::collections::HashMap<String, f64>,
    limit: usize,
) -> Vec<Value> {
    let keyed: Vec<(Option<f64>, &Value)> = items
        .iter()
        .map(|item| (first_cited_position(item, positions), item))
        .collect();
    let mut located: Vec<(f64, &Value)> = keyed
        .iter()
        .filter_map(|(position, item)| position.map(|position| (position, *item)))
        .collect();
    located.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(std::cmp::Ordering::Equal));
    let unlocated: Vec<&Value> = keyed
        .iter()
        .filter(|(position, _)| position.is_none())
        .map(|(_, item)| *item)
        .collect();
    let located_items: Vec<&Value> = located.iter().map(|(_, item)| *item).collect();
    let mut chosen = evenly_spaced(&located_items, limit);
    chosen.extend(
        unlocated
            .into_iter()
            .take(limit.saturating_sub(chosen.len()))
            .cloned(),
    );
    chosen
}

pub fn quarter_counts(items: &[Value], positions: &std::collections::HashMap<String, f64>) -> [usize; 4] {
    let mut counts = [0usize; 4];
    for item in items {
        if let Some(position) = first_cited_position(item, positions) {
            let index = ((position * 4.0) as usize).min(3);
            counts[index] += 1;
        }
    }
    counts
}

pub fn dig_deeper_depths(knowledge: &Value) -> std::collections::HashMap<String, usize> {
    let units: std::collections::HashMap<String, &Value> = knowledge
        .get("units")
        .and_then(Value::as_array)
        .map(|units| {
            units
                .iter()
                .filter_map(|unit| {
                    unit.get("id")
                        .and_then(Value::as_str)
                        .map(|id| (id.to_string(), unit))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut depths = std::collections::HashMap::new();
    let mut frontier: Vec<String> = knowledge
        .get("overview_ids")
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let mut depth = 0usize;
    while !frontier.is_empty() {
        let mut following = Vec::new();
        for uid in &frontier {
            if depths.contains_key(uid) {
                continue;
            }
            let Some(unit) = units.get(uid) else {
                continue;
            };
            depths.insert(uid.clone(), depth);
            if let Some(children) = unit.get("child_ids").and_then(Value::as_array) {
                following.extend(children.iter().filter_map(Value::as_str).map(str::to_string));
            }
        }
        frontier = following;
        depth += 1;
    }
    depths
}

pub fn note_leaves(knowledge: &Value, level: Option<&str>) -> Vec<Value> {
    let units: std::collections::HashMap<String, &Value> = knowledge
        .get("units")
        .and_then(Value::as_array)
        .map(|units| {
            units
                .iter()
                .filter_map(|unit| {
                    unit.get("id")
                        .and_then(Value::as_str)
                        .map(|id| (id.to_string(), unit))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut shown = Vec::new();
    let chapters = knowledge
        .get("chapters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for chapter in chapters {
        let detail = level
            .map(str::to_string)
            .or_else(|| chapter.get("detail").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| "standard".into());
        let limit = note_leaf_limit(&detail);
        let unit_ids = chapter
            .get("unit_ids")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for uid in unit_ids.iter().filter_map(Value::as_str) {
            let Some(unit) = units.get(uid) else { continue };
            let children = unit
                .get("child_ids")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let leaves: Vec<Value> = children
                .iter()
                .filter_map(Value::as_str)
                .filter_map(|cid| units.get(cid).copied())
                .filter(|child| {
                    child
                        .get("child_ids")
                        .and_then(Value::as_array)
                        .map(Vec::is_empty)
                        .unwrap_or(true)
                })
                .take(limit)
                .cloned()
                .collect();
            shown.extend(leaves);
        }
    }
    shown
}

pub fn display_metrics(source: &Value, knowledge: &Value, presentation: &Value) -> Value {
    let positions = source_positions(source);
    let units: std::collections::HashMap<String, &Value> = knowledge
        .get("units")
        .and_then(Value::as_array)
        .map(|units| {
            units
                .iter()
                .filter_map(|unit| {
                    unit.get("id")
                        .and_then(Value::as_str)
                        .map(|id| (id.to_string(), unit))
                })
                .collect()
        })
        .unwrap_or_default();
    let unit_list = knowledge
        .get("units")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let leaves: Vec<Value> = unit_list
        .iter()
        .filter(|unit| {
            unit.get("child_ids")
                .and_then(Value::as_array)
                .map(Vec::is_empty)
                .unwrap_or(true)
        })
        .cloned()
        .collect();
    let mut visible_ids: Vec<String> = Vec::new();
    if let Some(visuals) = presentation.get("visuals").and_then(Value::as_array) {
        for visual in visuals {
            if let Some(nodes) = visual.get("node_ids").and_then(Value::as_array) {
                for id in nodes.iter().filter_map(Value::as_str) {
                    if !visible_ids.iter().any(|value| value == id) {
                        visible_ids.push(id.to_string());
                    }
                }
            }
        }
    }
    let visible: Vec<Value> = visible_ids
        .iter()
        .filter_map(|id| units.get(id).map(|unit| (*unit).clone()))
        .collect();
    let depths = dig_deeper_depths(knowledge);
    let mut histogram: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for leaf in &leaves {
        let key = leaf
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| depths.get(id))
            .map(|depth| depth.to_string())
            .unwrap_or_else(|| "unreachable".into());
        *histogram.entry(key).or_insert(0) += 1;
    }
    let mut histogram_ordered: Vec<(String, usize)> = histogram.into_iter().collect();
    histogram_ordered.sort_by_key(|(key, _)| {
        (
            !key.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false),
            key.parse::<i64>().unwrap_or(0),
        )
    });
    let mut times = Vec::new();
    for snippet in snippets(source) {
        for key in ["end", "start"] {
            if let Some(value) = snippet.get(key).and_then(Value::as_f64) {
                times.push(value);
            }
        }
    }
    let minutes = if times.is_empty() {
        None
    } else {
        let maximum = times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Some(py_round_digits(maximum / 60.0, 1))
    };
    let inline = note_leaves(knowledge, None);
    let chapters = knowledge
        .get("chapters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut chapter_detail_levels = Map::new();
    for level in ["brief", "standard", "detailed"] {
        let count = chapters
            .iter()
            .filter(|chapter| chapter.get("detail").and_then(Value::as_str) == Some(level))
            .count();
        chapter_detail_levels.insert(level.to_string(), json!(count));
    }
    let chapter_key_ideas: usize = chapters
        .iter()
        .map(|chapter| {
            chapter
                .get("unit_ids")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0)
        })
        .sum();
    let overview_ideas = knowledge
        .get("overview_ids")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let visible_nodes_per_10 = minutes.map(|minutes| {
        if minutes == 0.0 {
            Value::Null
        } else {
            json!(py_round_digits(visible.len() as f64 / minutes * 10.0, 1))
        }
    });
    let mut result = Map::new();
    result.insert(
        "source_minutes".into(),
        minutes.map_or(Value::Null, |value| json!(value)),
    );
    result.insert("leaf_units".into(), json!(leaves.len()));
    result.insert("overview_ideas".into(), json!(overview_ideas));
    result.insert("visible_nodes".into(), json!(visible.len()));
    result.insert(
        "visible_leaf_units".into(),
        json!(visible
            .iter()
            .filter(|unit| unit
                .get("child_ids")
                .and_then(Value::as_array)
                .map(Vec::is_empty)
                .unwrap_or(true))
            .count()),
    );
    result.insert(
        "visible_nodes_per_10_minutes".into(),
        visible_nodes_per_10.unwrap_or(Value::Null),
    );
    result.insert(
        "leaf_units_by_source_quarter".into(),
        json!(quarter_counts(&leaves, &positions)),
    );
    result.insert(
        "visible_nodes_by_source_quarter".into(),
        json!(quarter_counts(&visible, &positions)),
    );
    let histogram_value: Map<String, Value> = histogram_ordered
        .into_iter()
        .map(|(key, value)| (key, json!(value)))
        .collect();
    result.insert("leaf_dig_deeper_depth".into(), Value::Object(histogram_value));
    result.insert("chapters".into(), json!(chapters.len()));
    result.insert("chapter_detail_levels".into(), Value::Object(chapter_detail_levels));
    result.insert("chapter_key_ideas".into(), json!(chapter_key_ideas));
    result.insert("note_leaf_units".into(), json!(inline.len()));
    result.insert(
        "note_leaf_units_by_source_quarter".into(),
        json!(quarter_counts(&inline, &positions)),
    );
    result.insert(
        "note_leaf_units_if_all_detailed".into(),
        json!(note_leaves(knowledge, Some("detailed")).len()),
    );
    result.insert(
        "scope".into(),
        json!("Visible means placed in a visual; note leaves appear inline in chapter notes at the automatic level. Every unit remains reachable through saved detail and print."),
    );
    Value::Object(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn spaces_evenly_like_python() {
        let items = vec![json!(1), json!(2), json!(3), json!(4), json!(5)];
        let refs: Vec<&Value> = items.iter().collect();
        assert_eq!(evenly_spaced(&refs, 2), vec![json!(1), json!(5)]);
        assert_eq!(evenly_spaced(&refs, 1), vec![json!(1)]);
    }

    #[test]
    fn counts_quarters() {
        let source = json!({"snippets": [
            {"id": "a"}, {"id": "b"}, {"id": "c"}, {"id": "d"}
        ]});
        let positions = source_positions(&source);
        let item = json!({"evidence": [{"snippet_ids": ["c"]}]});
        assert_eq!(quarter_counts(&[item], &positions), [0, 0, 1, 0]);
    }

    #[test]
    fn measures_a_small_bundle() {
        let source = json!({"snippets": [
            {"id": "s1", "text": "A", "start": 0, "end": 60},
            {"id": "s2", "text": "B", "start": 60, "end": 120}
        ]});
        let knowledge = json!({
            "overview_ids": ["u1"],
            "units": [
                {"id": "u1", "child_ids": ["u2"]},
                {"id": "u2", "child_ids": []}
            ],
            "chapters": [{"detail": "standard", "unit_ids": ["u1"]}]
        });
        let presentation = json!({"visuals": [{"node_ids": ["u1"]}]});
        let metrics = display_metrics(&source, &knowledge, &presentation);
        assert_eq!(metrics["source_minutes"], 2.0);
        assert_eq!(metrics["leaf_units"], 1);
        assert_eq!(metrics["note_leaf_units"], 1);
        assert_eq!(metrics["leaf_dig_deeper_depth"]["1"], 1);
    }
}
