//! Deterministic chapters: duration sets how many there are, content sets how much each shows.

use serde_json::Value;

// Leaf ideas shown inline under each chapter key idea, per detail level. The renderer
// embeds this table in the page, so the reader and the Python metrics agree.
pub const LEVELS: [&str; 3] = ["brief", "standard", "detailed"];
pub const TECHNICAL_KINDS: [&str; 4] = ["mechanism", "evidence", "step", "prerequisite"];
pub const MINUTES_PER_CHAPTER: f64 = 8.0;
pub const CHARACTERS_PER_CHAPTER: f64 = 7500.0;
pub const MAXIMUM_CHAPTERS: usize = 12;
// Below this share of substantive passages a chapter is mostly talk, sponsor reads or recap.
pub const MINIMUM_SUBSTANCE: f64 = 0.35;

pub fn note_leaf_limit(level: &str) -> usize {
    match level {
        "brief" => 0,
        "detailed" => 12,
        _ => 3,
    }
}

pub fn note_leaf_limits_value() -> Value {
    serde_json::json!({"brief": 0, "standard": 3, "detailed": 12})
}

/// Python's round(): ties to even, unlike Rust's round().
pub fn py_round(value: f64) -> i64 {
    let floor = value.floor();
    let diff = value - floor;
    if diff < 0.5 {
        floor as i64
    } else if diff > 0.5 {
        (floor + 1.0) as i64
    } else if (floor as i64) % 2 == 0 {
        floor as i64
    } else {
        (floor + 1.0) as i64
    }
}

pub fn py_round_digits(value: f64, digits: u32) -> f64 {
    let factor = 10f64.powi(digits as i32);
    py_round(value * factor) as f64 / factor
}

fn snippets(source: &Value) -> &[Value] {
    source
        .get("snippets")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn text_len(value: &Value) -> usize {
    value
        .get("text")
        .and_then(Value::as_str)
        .map(|text| text.chars().count())
        .unwrap_or(0)
}

pub fn chapter_count(source: &Value) -> usize {
    let mut times = Vec::new();
    for snippet in snippets(source) {
        for key in ["end", "start"] {
            if let Some(value) = snippet.get(key).and_then(Value::as_f64) {
                times.push(value);
            }
        }
    }
    let estimate = if !times.is_empty() {
        let maximum = times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        maximum / 60.0 / MINUTES_PER_CHAPTER
    } else {
        let characters: usize = snippets(source).iter().map(text_len).sum();
        characters as f64 / CHARACTERS_PER_CHAPTER
    };
    (py_round(estimate) as i64).clamp(1, MAXIMUM_CHAPTERS as i64) as usize
}

pub fn split_sections(source: &Value, sections: &[Value]) -> Vec<Vec<Value>> {
    if sections.is_empty() {
        return Vec::new();
    }
    let positions = positions(source);
    let start = |section: &Value| -> usize {
        section
            .get("snippet_ids")
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| id.as_str())
                    .filter_map(|id| positions.get(id).copied())
                    .min()
                    .unwrap_or(0)
            })
            .unwrap_or(0)
    };
    let count = chapter_count(source);
    let mut buckets: Vec<Vec<Value>> = vec![Vec::new(); count];
    let mut ordered: Vec<(usize, &Value)> = sections.iter().map(|section| (start(section), section)).collect();
    ordered.sort_by_key(|(position, _)| *position);
    let total = snippets(source).len().max(1);
    for (position, section) in ordered {
        let index = (position * count / total).min(count - 1);
        buckets[index].push(section.clone());
    }
    buckets.retain(|bucket| !bucket.is_empty());
    buckets
}

fn positions(source: &Value) -> std::collections::HashMap<String, usize> {
    snippets(source)
        .iter()
        .enumerate()
        .filter_map(|(index, snippet)| {
            snippet
                .get("id")
                .and_then(Value::as_str)
                .map(|id| (id.to_string(), index))
        })
        .collect()
}

pub fn assign_units(source: &Value, chapter_sections: &[Vec<Value>], units: &[Value]) -> Vec<Vec<Value>> {
    if chapter_sections.is_empty() {
        return Vec::new();
    }
    let positions = positions(source);
    let starts: Vec<usize> = chapter_sections
        .iter()
        .map(|group| {
            group
                .iter()
                .flat_map(|section| {
                    section
                        .get("snippet_ids")
                        .and_then(Value::as_array)
                        .map(|ids| ids.iter().filter_map(|id| id.as_str()).collect::<Vec<_>>())
                        .unwrap_or_default()
                })
                .filter_map(|id| positions.get(id).copied())
                .min()
                .unwrap_or(0)
        })
        .collect();
    let mut listed = std::collections::HashMap::new();
    for (index, group) in chapter_sections.iter().enumerate() {
        for section in group {
            for unit_id in string_array(section.get("unit_ids")) {
                listed.insert(unit_id, index);
            }
        }
    }
    let mut result: Vec<Vec<Value>> = vec![Vec::new(); chapter_sections.len()];
    let mut current = 0usize;
    for unit in units {
        let mut cited: Vec<usize> = Vec::new();
        if let Some(evidence) = unit.get("evidence").and_then(Value::as_array) {
            for entry in evidence {
                for sid in string_array(entry.get("snippet_ids")) {
                    if let Some(position) = positions.get(&sid) {
                        cited.push(*position);
                    }
                }
            }
        }
        if let Some(minimum) = cited.iter().copied().min() {
            current = starts.partition_point(|start| *start <= minimum).saturating_sub(1);
        } else if let Some(unit_id) = unit.get("id").and_then(Value::as_str) {
            if let Some(index) = listed.get(unit_id) {
                current = *index;
            }
        }
        if let Some(bucket) = result.get_mut(current) {
            bucket.push(unit.clone());
        }
    }
    result
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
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

pub fn chapter_profile(sections: &[Value]) -> (String, f64) {
    let sizes: std::collections::HashMap<String, usize> = sections
        .iter()
        .filter_map(|section| {
            let id = section.get("id").and_then(Value::as_str)?;
            let size = section
                .get("snippet_ids")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            Some((id.to_string(), size))
        })
        .collect();
    let total: usize = sizes.values().sum();
    let total = if total == 0 { 1 } else { total };
    let substantive: Vec<&Value> = sections
        .iter()
        .filter(|section| section.get("role").and_then(Value::as_str) == Some("substantive"))
        .collect();
    let size_of = |section: &Value| -> usize {
        section
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| sizes.get(id))
            .copied()
            .unwrap_or(0)
    };
    let weight: usize = substantive.iter().map(|section| size_of(section)).sum();
    let share = weight as f64 / total as f64;
    if weight == 0 {
        return ("basic".into(), share);
    }
    let expert: usize = substantive
        .iter()
        .filter(|section| section.get("depth").and_then(Value::as_str) == Some("expert"))
        .map(|section| size_of(section))
        .sum();
    let intermediate: usize = substantive
        .iter()
        .filter(|section| section.get("depth").and_then(Value::as_str) == Some("intermediate"))
        .map(|section| size_of(section))
        .sum();
    let expert_share = expert as f64 / weight as f64;
    let intermediate_share = intermediate as f64 / weight as f64;
    if expert_share >= 1.0 / 3.0 {
        return ("expert".into(), share);
    }
    if expert_share + intermediate_share >= 1.0 / 2.0 {
        return ("intermediate".into(), share);
    }
    ("basic".into(), share)
}

pub fn detail_level(
    depth: &str,
    substantive_share: f64,
    leaves: &[Value],
    knowledge_level: &str,
) -> String {
    if substantive_share < MINIMUM_SUBSTANCE {
        return "brief".into();
    }
    let mut level = match depth {
        "basic" => 0,
        "intermediate" => 1,
        "expert" => 2,
        _ => 1,
    };
    if level == 1 && !leaves.is_empty() {
        let technical = leaves
            .iter()
            .filter(|unit| {
                TECHNICAL_KINDS.contains(&unit.get("kind").and_then(Value::as_str).unwrap_or_default())
            })
            .count();
        if technical as f64 / leaves.len() as f64 >= 0.5 {
            level = 2;
        }
    }
    if knowledge_level == "advanced" {
        level = (level + 1).min(2);
    }
    LEVELS[level].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source() -> Value {
        let mut snippets = Vec::new();
        for index in 0..80 {
            snippets.push(json!({
                "id": format!("s{index:06}"),
                "text": "A sentence about coffee.",
                "start": index * 60,
                "end": index * 60 + 60
            }));
        }
        json!({"snippets": snippets})
    }

    #[test]
    fn rounds_like_python() {
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(3.5), 4);
        assert_eq!(py_round(2.6), 3);
        assert_eq!(py_round(-2.5), -2);
    }

    #[test]
    fn counts_chapters_from_duration() {
        assert_eq!(chapter_count(&source()), 10);
        assert_eq!(chapter_count(&json!({"snippets": []})), 1);
    }

    #[test]
    fn profiles_substantive_depth() {
        let sections = vec![
            json!({"id": "a", "snippet_ids": ["s1", "s2"], "role": "substantive", "depth": "expert"}),
            json!({"id": "b", "snippet_ids": ["s3"], "role": "banter", "depth": "basic"}),
        ];
        let (depth, share) = chapter_profile(&sections);
        assert_eq!(depth, "expert");
        assert!((share - 2.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn makes_notes_brief_for_thin_chapters() {
        assert_eq!(detail_level("expert", 0.2, &[], "balanced"), "brief");
        assert_eq!(detail_level("intermediate", 0.9, &[], "advanced"), "detailed");
    }
}
