//! Provider-independent source, knowledge, and presentation contracts.
//!
//! The Python app uses Pydantic. The Rust engine keeps validated JSON values so
//! the pipeline can pass them to providers and checkpoints unchanged. Validation
//! mirrors Pydantic's defaults, constraints and owned validator messages.

use serde_json::{json, Map, Value};

pub const SCHEMA_VERSION: &str = "1.1";
pub const SKILL_VERSION: &str = "1.1.0";

pub fn strip(value: &mut Value) {
    match value {
        Value::String(text) => *text = text.trim().to_string(),
        Value::Array(items) => items.iter_mut().for_each(strip),
        Value::Object(map) => map.values_mut().for_each(strip),
        _ => {}
    }
}

fn object(value: &Value) -> Result<&Map<String, Value>, String> {
    value.as_object().ok_or_else(|| "Expected an object".to_string())
}

fn object_mut(value: &mut Value) -> Result<&mut Map<String, Value>, String> {
    value.as_object_mut().ok_or_else(|| "Expected an object".to_string())
}

fn check_keys(map: &Map<String, Value>, allowed: &[&str]) -> Result<(), String> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("Extra inputs are not permitted: {key}"));
        }
    }
    Ok(())
}

fn text(map: &Map<String, Value>, key: &str, min: usize, max: usize) -> Result<String, String> {
    let value = map
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{key} must be a string"))?;
    if value.chars().count() < min {
        return Err(format!("{key} is too short"));
    }
    if value.chars().count() > max {
        return Err(format!("{key} is too long"));
    }
    Ok(value.to_string())
}

fn optional_text(map: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(format!("{key} must be a string")),
    }
}

fn default_text(map: &mut Map<String, Value>, key: &str, value: &str) {
    if map.get(key).map_or(true, Value::is_null) {
        map.insert(key.to_string(), json!(value));
    }
}

fn default_array(map: &mut Map<String, Value>, key: &str) {
    if map.get(key).map_or(true, Value::is_null) {
        map.insert(key.to_string(), json!([]));
    }
}

fn default_bool(map: &mut Map<String, Value>, key: &str, value: bool) {
    if map.get(key).map_or(true, Value::is_null) {
        map.insert(key.to_string(), json!(value));
    }
}

/// Pydantic model_dump emits every field in declaration order. Prompts, checkpoints
/// and exported artifacts compare against that order, so rebuild each record.
fn canonical(map: &Map<String, Value>, fields: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    for field in fields {
        out.insert(
            (*field).to_string(),
            map.get(*field).cloned().unwrap_or(Value::Null),
        );
    }
    out
}

fn array<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a Vec<Value>, String> {
    map.get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} must be a list"))
}

fn optional_array<'a>(
    map: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a Vec<Value>>, String> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => Ok(Some(items)),
        Some(_) => Err(format!("{key} must be a list")),
    }
}

fn string_list(map: &Map<String, Value>, key: &str, max: Option<usize>) -> Result<Vec<String>, String> {
    let items = array(map, key)?;
    if let Some(max) = max {
        if items.len() > max {
            return Err(format!("{key} has too many items"));
        }
    }
    let mut values = Vec::new();
    for item in items {
        let text = item
            .as_str()
            .ok_or_else(|| format!("{key} must contain strings"))?;
        values.push(text.to_string());
    }
    Ok(values)
}

fn optional_string_list(
    map: &Map<String, Value>,
    key: &str,
    max: Option<usize>,
) -> Result<Vec<String>, String> {
    if map.get(key).is_none() || map.get(key) == Some(&Value::Null) {
        return Ok(Vec::new());
    }
    string_list(map, key, max)
}

fn number(map: &Map<String, Value>, key: &str) -> Result<f64, String> {
    map.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("{key} must be a number"))
}

fn optional_number(map: &Map<String, Value>, key: &str) -> Result<Option<f64>, String> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_f64()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a number")),
    }
}

fn boolean(map: &Map<String, Value>, key: &str) -> Result<bool, String> {
    map.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{key} must be true or false"))
}

fn enum_field(map: &Map<String, Value>, key: &str, allowed: &[&str], fallback: &str) -> Result<String, String> {
    let value = map.get(key).and_then(Value::as_str).unwrap_or(fallback);
    if !allowed.contains(&value) {
        return Err(format!("{key} must be one of {}", allowed.join(", ")));
    }
    Ok(value.to_string())
}

fn is_number_text(value: &str) -> bool {
    value.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.' || byte == b':' || byte == b'-'
    })
}

pub fn content_hash(snippets: &[Value]) -> String {
    let mut payload = Vec::new();
    for snippet in snippets {
        let mut record = Map::new();
        record.insert("end".into(), snippet.get("end").cloned().unwrap_or(Value::Null));
        record.insert("id".into(), snippet.get("id").cloned().unwrap_or(Value::Null));
        record.insert("start".into(), snippet.get("start").cloned().unwrap_or(Value::Null));
        record.insert("text".into(), snippet.get("text").cloned().unwrap_or(Value::Null));
        payload.push(Value::Object(record));
    }
    crate::hash_text(&crate::pyjson::dumps_sorted(&Value::Array(payload)))
}

fn normalize_snippet(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &["id", "text", "start", "end", "duration", "timing_basis", "speaker"],
    )?;
    let _ = text(map, "id", 1, usize::MAX)?;
    let _ = text(map, "text", 1, usize::MAX)?;
    for key in ["start", "end", "duration"] {
        if let Some(value) = optional_number(map, key)? {
            if value < 0.0 {
                return Err(format!("{key} must be at least 0"));
            }
            map.insert(key.to_string(), json!(value));
        }
    }
    default_text(map, "timing_basis", "unknown");
    let _ = enum_field(
        map,
        "timing_basis",
        &["caption", "speech", "unknown"],
        "unknown",
    )?;
    if let Some(speaker) = optional_text(map, "speaker")? {
        map.insert("speaker".into(), json!(speaker));
    } else {
        map.insert("speaker".into(), Value::Null);
    }
    let start = map.get("start").and_then(Value::as_f64);
    let mut end = map.get("end").and_then(Value::as_f64);
    let duration = map.get("duration").and_then(Value::as_f64);
    if start.is_none() && (end.is_some() || duration.is_some()) {
        return Err("A timed snippet needs a start time".into());
    }
    if let Some(start) = start {
        if end.is_none() {
            if let Some(duration) = duration {
                end = Some(start + duration);
                map.insert("end".into(), json!(end));
            }
        }
        if let Some(end) = end {
            if end < start {
                return Err("Snippet end precedes start".into());
            }
        }
    }
    let rebuilt = canonical(
        map,
        &["id", "text", "start", "end", "duration", "timing_basis", "speaker"],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_transcript(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "schema_version",
            "source_id",
            "video_id",
            "url",
            "title",
            "language",
            "origin",
            "snippets",
            "metadata",
            "retrieved_at",
            "content_hash",
        ],
    )?;
    default_text(map, "schema_version", SCHEMA_VERSION);
    let _ = text(map, "source_id", 0, usize::MAX)?;
    default_text(map, "title", "Imported transcript");
    default_text(map, "language", "unknown");
    default_text(map, "origin", "import");
    default_text(map, "content_hash", "");
    if map.get("metadata").map_or(true, Value::is_null) {
        map.insert("metadata".into(), json!({}));
    }
    if !map.get("metadata").map_or(false, Value::is_object) {
        return Err("metadata must be an object".into());
    }
    if map.get("retrieved_at").map_or(true, Value::is_null) {
        map.insert("retrieved_at".into(), json!(crate::utcnow()));
    }
    if !map.get("retrieved_at").map_or(false, Value::is_string) {
        return Err("retrieved_at must be a string".into());
    }
    if let Some(video_id) = map.get("video_id") {
        if !video_id.is_null() {
            let valid = video_id
                .as_str()
                .map(|value| {
                    value.len() == 11
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
                })
                .unwrap_or(false);
            if !valid {
                return Err("Invalid YouTube video ID".into());
            }
        }
    }
    let snippets = map
        .get_mut("snippets")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "snippets must be a list".to_string())?;
    if snippets.is_empty() {
        return Err("snippets must not be empty".into());
    }
    for snippet in snippets.iter_mut() {
        normalize_snippet(snippet)?;
    }
    let mut ids = Vec::new();
    for snippet in snippets.iter() {
        let id = snippet
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if ids.contains(&id) {
            return Err("Duplicate source snippet IDs".into());
        }
        ids.push(id);
    }
    let actual = content_hash(snippets);
    let declared = map
        .get("content_hash")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if !declared.is_empty() && declared != actual {
        return Err("Transcript content hash does not match its snippets".into());
    }
    map.insert("content_hash".into(), json!(actual));
    if !map.contains_key("video_id") {
        map.insert("video_id".into(), Value::Null);
    }
    if !map.contains_key("url") {
        map.insert("url".into(), Value::Null);
    }
    let rebuilt = canonical(
        map,
        &[
            "schema_version",
            "source_id",
            "video_id",
            "url",
            "title",
            "language",
            "origin",
            "snippets",
            "metadata",
            "retrieved_at",
            "content_hash",
        ],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_evidence(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["snippet_ids", "quote"])?;
    let ids = string_list(map, "snippet_ids", Some(12))?;
    if ids.is_empty() {
        return Err("evidence needs at least one snippet ID".into());
    }
    let _ = text(map, "quote", 1, 1800)?;
    let rebuilt = canonical(map, &["snippet_ids", "quote"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_unit(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "id",
            "title",
            "summary",
            "explanation",
            "kind",
            "status",
            "evidence",
            "caveats",
            "technical_terms",
            "child_ids",
            "needs_visual",
        ],
    )?;
    let _ = text(map, "id", 1, 100)?;
    let _ = text(map, "title", 1, 180)?;
    let _ = text(map, "summary", 1, 900)?;
    default_text(map, "explanation", "");
    let _ = text(map, "explanation", 0, 4000)?;
    default_text(map, "kind", "concept");
    let _ = enum_field(
        map,
        "kind",
        &[
            "concept",
            "claim",
            "mechanism",
            "example",
            "evidence",
            "objection",
            "choice",
            "prerequisite",
            "step",
        ],
        "concept",
    )?;
    default_text(map, "status", "source");
    let _ = enum_field(
        map,
        "status",
        &["source", "inference", "background", "uncertain"],
        "source",
    )?;
    default_array(map, "evidence");
    default_array(map, "caveats");
    default_array(map, "technical_terms");
    default_array(map, "child_ids");
    default_bool(map, "needs_visual", false);
    let evidence = map
        .get_mut("evidence")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "evidence must be a list".to_string())?;
    if evidence.len() > 6 {
        return Err("evidence has too many items".into());
    }
    for item in evidence.iter_mut() {
        normalize_evidence(item)?;
    }
    let _ = optional_string_list(map, "caveats", None)?;
    let _ = optional_string_list(map, "technical_terms", Some(15))?;
    let _ = optional_string_list(map, "child_ids", None)?;
    let _ = boolean(map, "needs_visual")?;
    let status = map.get("status").and_then(Value::as_str).unwrap_or("source");
    let has_evidence = map
        .get("evidence")
        .and_then(Value::as_array)
        .map_or(false, |items| !items.is_empty());
    if matches!(status, "source" | "inference") && !has_evidence {
        return Err("Source claims and inferences require original evidence".into());
    }
    if status == "background" && has_evidence {
        return Err("Background must not inherit transcript evidence".into());
    }
    let rebuilt = canonical(
        map,
        &[
            "id",
            "title",
            "summary",
            "explanation",
            "kind",
            "status",
            "evidence",
            "caveats",
            "technical_terms",
            "child_ids",
            "needs_visual",
        ],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_relationship(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "id",
            "source",
            "target",
            "label",
            "kind",
            "explanation",
            "status",
            "evidence",
            "caveats",
        ],
    )?;
    let _ = text(map, "id", 1, 100)?;
    let _ = text(map, "source", 1, 100)?;
    let _ = text(map, "target", 1, 100)?;
    let _ = text(map, "label", 1, 180)?;
    default_text(map, "kind", "relates_to");
    let _ = enum_field(
        map,
        "kind",
        &[
            "causes",
            "depends_on",
            "supports",
            "opposes",
            "precedes",
            "part_of",
            "relates_to",
            "compares",
        ],
        "relates_to",
    )?;
    default_text(map, "explanation", "");
    let _ = text(map, "explanation", 0, 1500)?;
    default_text(map, "status", "source");
    let _ = enum_field(
        map,
        "status",
        &["source", "inference", "background", "uncertain"],
        "source",
    )?;
    default_array(map, "evidence");
    default_array(map, "caveats");
    let evidence = map
        .get_mut("evidence")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "evidence must be a list".to_string())?;
    if evidence.len() > 6 {
        return Err("evidence has too many items".into());
    }
    for item in evidence.iter_mut() {
        normalize_evidence(item)?;
    }
    let _ = optional_string_list(map, "caveats", None)?;
    if map.get("source").and_then(Value::as_str) == map.get("target").and_then(Value::as_str) {
        return Err("A relationship must connect different units".into());
    }
    let status = map.get("status").and_then(Value::as_str).unwrap_or("source");
    let has_evidence = map
        .get("evidence")
        .and_then(Value::as_array)
        .map_or(false, |items| !items.is_empty());
    if matches!(status, "source" | "inference") && !has_evidence {
        return Err("A source relationship or inference needs evidence".into());
    }
    if status == "background" && has_evidence {
        return Err("Background relationships cannot cite transcript as evidence".into());
    }
    let rebuilt = canonical(
        map,
        &[
            "id",
            "source",
            "target",
            "label",
            "kind",
            "explanation",
            "status",
            "evidence",
            "caveats",
        ],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_section(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &["id", "title", "snippet_ids", "unit_ids", "role", "depth"],
    )?;
    let _ = text(map, "id", 1, 100)?;
    let _ = text(map, "title", 1, 250)?;
    let ids = string_list(map, "snippet_ids", None)?;
    if ids.is_empty() {
        return Err("snippet_ids must not be empty".into());
    }
    default_array(map, "unit_ids");
    let _ = optional_string_list(map, "unit_ids", None)?;
    default_text(map, "role", "substantive");
    let _ = enum_field(
        map,
        "role",
        &["substantive", "anecdote", "banter", "sponsor", "recap"],
        "substantive",
    )?;
    default_text(map, "depth", "intermediate");
    let _ = enum_field(
        map,
        "depth",
        &["basic", "intermediate", "expert"],
        "intermediate",
    )?;
    let rebuilt = canonical(
        map,
        &["id", "title", "snippet_ids", "unit_ids", "role", "depth"],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_extracted_section(value: &mut Value) -> Result<(), String> {
    // ExtractedSection extends SourceSection with range_end, so validate the base
    // fields first and then append the extra field in Python's declaration order.
    let range_end = object_mut(value)?
        .shift_remove("range_end")
        .unwrap_or_else(|| json!(""));
    normalize_section(value)?;
    let range_end = if range_end.is_null() { json!("") } else { range_end };
    if !range_end.is_string() {
        return Err("range_end must be a string".into());
    }
    let map = object_mut(value)?;
    map.insert("range_end".into(), range_end);
    let _ = text(map, "range_end", 0, usize::MAX)?;
    let rebuilt = canonical(
        map,
        &[
            "id",
            "title",
            "snippet_ids",
            "unit_ids",
            "role",
            "depth",
            "range_end",
        ],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_extraction(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["units", "relationships", "sections", "limitations"])?;
    default_array(map, "units");
    default_array(map, "relationships");
    default_array(map, "limitations");
    let units = map
        .get_mut("units")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "units must be a list".to_string())?;
    if units.len() > 80 {
        return Err("units has too many items".into());
    }
    for unit in units.iter_mut() {
        normalize_unit(unit)?;
    }
    let relationships = map
        .get_mut("relationships")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "relationships must be a list".to_string())?;
    if relationships.len() > 120 {
        return Err("relationships has too many items".into());
    }
    for relationship in relationships.iter_mut() {
        normalize_relationship(relationship)?;
    }
    let sections = map
        .get_mut("sections")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "sections must be a list".to_string())?;
    if sections.is_empty() || sections.len() > 48 {
        return Err("sections must contain between 1 and 48 items".into());
    }
    for section in sections.iter_mut() {
        normalize_extracted_section(section)?;
    }
    let _ = optional_string_list(map, "limitations", None)?;
    let rebuilt = canonical(
        map,
        &["units", "relationships", "sections", "limitations"],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_synthesis(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "group_title",
            "main_question",
            "main_conclusion",
            "main_conclusion_evidence",
            "units",
            "relationships",
            "limitations",
        ],
    )?;
    default_text(map, "group_title", "");
    let _ = text(map, "group_title", 0, 180)?;
    let _ = text(map, "main_question", 1, 700)?;
    let _ = text(map, "main_conclusion", 1, 1400)?;
    default_array(map, "main_conclusion_evidence");
    default_array(map, "limitations");
    let evidence = map
        .get_mut("main_conclusion_evidence")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "main_conclusion_evidence must be a list".to_string())?;
    if evidence.len() > 12 {
        return Err("main_conclusion_evidence has too many items".into());
    }
    for item in evidence.iter_mut() {
        normalize_evidence(item)?;
    }
    let units = map
        .get_mut("units")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "units must be a list".to_string())?;
    if units.is_empty() || units.len() > 8 {
        return Err("units must contain between 1 and 8 items".into());
    }
    for unit in units.iter_mut() {
        normalize_unit(unit)?;
    }
    let relationships = map
        .get_mut("relationships")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "relationships must be a list".to_string())?;
    if relationships.len() > 20 {
        return Err("relationships has too many items".into());
    }
    for relationship in relationships.iter_mut() {
        normalize_relationship(relationship)?;
    }
    let _ = optional_string_list(map, "limitations", None)?;
    let rebuilt = canonical(
        map,
        &[
            "group_title",
            "main_question",
            "main_conclusion",
            "main_conclusion_evidence",
            "units",
            "relationships",
            "limitations",
        ],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_review(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["issues", "limitations"])?;
    default_array(map, "issues");
    default_array(map, "limitations");
    let issues = map
        .get_mut("issues")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "issues must be a list".to_string())?;
    for issue_value in issues.iter_mut() {
        let issue = object_mut(issue_value)?;
        check_keys(issue, &["item_id", "verdict", "reason"])?;
        let _ = text(issue, "item_id", 0, usize::MAX)?;
        let _ = enum_field(
            issue,
            "verdict",
            &["unsupported", "overstated", "contradicted", "missing_caveat"],
            "unsupported",
        )?;
        let _ = text(issue, "reason", 0, usize::MAX)?;
        let rebuilt = canonical(issue, &["item_id", "verdict", "reason"]);
        *object_mut(issue_value)? = rebuilt;
    }
    let _ = optional_string_list(map, "limitations", None)?;
    let rebuilt = canonical(map, &["issues", "limitations"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_corrections(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["units", "relationships"])?;
    default_array(map, "units");
    default_array(map, "relationships");
    let units = map
        .get_mut("units")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "units must be a list".to_string())?;
    if units.len() > 20 {
        return Err("units has too many items".into());
    }
    for unit in units.iter_mut() {
        normalize_unit(unit)?;
    }
    let relationships = map
        .get_mut("relationships")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "relationships must be a list".to_string())?;
    if relationships.len() > 30 {
        return Err("relationships has too many items".into());
    }
    for relationship in relationships.iter_mut() {
        normalize_relationship(relationship)?;
    }
    let rebuilt = canonical(map, &["units", "relationships"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_chapter(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "id",
            "title",
            "section_ids",
            "unit_ids",
            "depth",
            "substantive_share",
            "detail",
        ],
    )?;
    let _ = text(map, "id", 1, 100)?;
    let _ = text(map, "title", 1, 250)?;
    let ids = string_list(map, "section_ids", None)?;
    if ids.is_empty() {
        return Err("section_ids must not be empty".into());
    }
    default_array(map, "unit_ids");
    let _ = optional_string_list(map, "unit_ids", None)?;
    default_text(map, "depth", "intermediate");
    let _ = enum_field(
        map,
        "depth",
        &["basic", "intermediate", "expert"],
        "intermediate",
    )?;
    if map.get("substantive_share").map_or(true, Value::is_null) {
        map.insert("substantive_share".into(), json!(1.0));
    }
    let share = number(map, "substantive_share")?;
    if !(0.0..=1.0).contains(&share) {
        return Err("substantive_share must be between 0 and 1".into());
    }
    default_text(map, "detail", "standard");
    let _ = enum_field(map, "detail", &["brief", "standard", "detailed"], "standard")?;
    let rebuilt = canonical(
        map,
        &[
            "id",
            "title",
            "section_ids",
            "unit_ids",
            "depth",
            "substantive_share",
            "detail",
        ],
    );
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_knowledge(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "schema_version",
            "source_id",
            "language",
            "main_question",
            "main_conclusion",
            "main_conclusion_status",
            "main_conclusion_caveats",
            "main_conclusion_evidence",
            "overview_ids",
            "units",
            "relationships",
            "sections",
            "chapters",
            "source_coverage",
            "limitations",
            "learning_goal",
            "knowledge_level",
        ],
    )?;
    default_text(map, "schema_version", SCHEMA_VERSION);
    let _ = text(map, "source_id", 0, usize::MAX)?;
    let _ = enum_field(map, "language", &["vi", "en"], "vi")?;
    let _ = text(map, "main_question", 0, usize::MAX)?;
    let _ = text(map, "main_conclusion", 0, usize::MAX)?;
    default_text(map, "main_conclusion_status", "source");
    let _ = enum_field(
        map,
        "main_conclusion_status",
        &["source", "inference", "background", "uncertain"],
        "source",
    )?;
    default_array(map, "main_conclusion_caveats");
    default_array(map, "main_conclusion_evidence");
    default_array(map, "relationships");
    default_array(map, "sections");
    default_array(map, "chapters");
    default_array(map, "source_coverage");
    default_array(map, "limitations");
    default_text(map, "learning_goal", "");
    default_text(map, "knowledge_level", "balanced");
    let _ = optional_string_list(map, "main_conclusion_caveats", None)?;
    let evidence = map
        .get_mut("main_conclusion_evidence")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "main_conclusion_evidence must be a list".to_string())?;
    for item in evidence.iter_mut() {
        normalize_evidence(item)?;
    }
    let overview = string_list(map, "overview_ids", Some(8))?;
    if overview.is_empty() {
        return Err("overview_ids must not be empty".into());
    }
    let units = map
        .get_mut("units")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "units must be a list".to_string())?;
    if units.is_empty() {
        return Err("units must not be empty".into());
    }
    for unit in units.iter_mut() {
        normalize_unit(unit)?;
    }
    let relationships = map
        .get_mut("relationships")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "relationships must be a list".to_string())?;
    for relationship in relationships.iter_mut() {
        normalize_relationship(relationship)?;
    }
    let sections = map
        .get_mut("sections")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "sections must be a list".to_string())?;
    for section in sections.iter_mut() {
        normalize_section(section)?;
    }
    let chapters = map
        .get_mut("chapters")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "chapters must be a list".to_string())?;
    for chapter in chapters.iter_mut() {
        normalize_chapter(chapter)?;
    }
    let _ = optional_string_list(map, "source_coverage", None)?;
    let _ = optional_string_list(map, "limitations", None)?;
    let rebuilt = canonical(
        map,
        &[
            "schema_version",
            "source_id",
            "language",
            "main_question",
            "main_conclusion",
            "main_conclusion_status",
            "main_conclusion_caveats",
            "main_conclusion_evidence",
            "overview_ids",
            "units",
            "relationships",
            "sections",
            "chapters",
            "source_coverage",
            "limitations",
            "learning_goal",
            "knowledge_level",
        ],
    );
    *object_mut(value)? = rebuilt;
    validate_knowledge_references(value)
}

pub fn validate_knowledge_references(value: &Value) -> Result<(), String> {
    let map = object(value)?;
    let units = array(map, "units")?;
    let mut ids: Vec<&str> = Vec::new();
    for unit in units {
        ids.push(
            unit.get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "unit id must be a string".to_string())?,
        );
    }
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    if unique.len() != ids.len() {
        return Err("Duplicate knowledge unit IDs".into());
    }
    let valid: std::collections::HashSet<&str> = ids.iter().copied().collect();
    let overview = string_list(map, "overview_ids", None)?;
    let mut unique_overview = overview.clone();
    unique_overview.sort();
    unique_overview.dedup();
    if unique_overview.len() != overview.len() {
        return Err("Duplicate overview units".into());
    }
    if !overview.iter().all(|id| valid.contains(id.as_str())) {
        return Err("Unknown overview unit".into());
    }
    let sections = array(map, "sections")?;
    let mut section_ids: Vec<&str> = Vec::new();
    for section in sections {
        section_ids.push(
            section
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "section id must be a string".to_string())?,
        );
    }
    let mut unique_sections = section_ids.clone();
    unique_sections.sort();
    unique_sections.dedup();
    if unique_sections.len() != section_ids.len() {
        return Err("Duplicate source section IDs".into());
    }
    let relationships = array(map, "relationships")?;
    let mut rel_ids: Vec<&str> = Vec::new();
    for relationship in relationships {
        rel_ids.push(
            relationship
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "relationship id must be a string".to_string())?,
        );
    }
    let mut unique_rels = rel_ids.clone();
    unique_rels.sort();
    unique_rels.dedup();
    if unique_rels.len() != rel_ids.len() {
        return Err("Duplicate relationship IDs".into());
    }
    for unit in units {
        let id = unit.get("id").and_then(Value::as_str).unwrap_or_default();
        for child in optional_string_list(unit.as_object().unwrap(), "child_ids", None)? {
            if !valid.contains(child.as_str()) || child == id {
                return Err(format!("Unknown or self-referencing children for {id}"));
            }
        }
    }
    for relationship in relationships {
        let source = relationship.get("source").and_then(Value::as_str).unwrap_or_default();
        let target = relationship.get("target").and_then(Value::as_str).unwrap_or_default();
        if !valid.contains(source) || !valid.contains(target) {
            let id = relationship.get("id").and_then(Value::as_str).unwrap_or_default();
            return Err(format!("Unknown relationship endpoint for {id}"));
        }
    }
    for section in sections {
        for unit_id in optional_string_list(section.as_object().unwrap(), "unit_ids", None)? {
            if !valid.contains(unit_id.as_str()) {
                return Err("Unknown section units".into());
            }
        }
    }
    let section_set: std::collections::HashSet<&str> = section_ids.iter().copied().collect();
    let chapters = array(map, "chapters")?;
    let mut chapter_ids: Vec<&str> = Vec::new();
    for chapter in chapters {
        let id = chapter.get("id").and_then(Value::as_str).unwrap_or_default();
        if chapter_ids.contains(&id) {
            return Err("Duplicate chapter IDs".into());
        }
        chapter_ids.push(id);
        for section_id in string_list(chapter.as_object().unwrap(), "section_ids", None)? {
            if !section_set.contains(section_id.as_str()) {
                return Err(format!("Unknown sections or units in chapter {id}"));
            }
        }
        for unit_id in optional_string_list(chapter.as_object().unwrap(), "unit_ids", None)? {
            if !valid.contains(unit_id.as_str()) {
                return Err(format!("Unknown sections or units in chapter {id}"));
            }
        }
    }
    // Disclosure must terminate even if a provider accidentally creates a cycle.
    let mut graph: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    for unit in units {
        let id = unit.get("id").and_then(Value::as_str).unwrap_or_default();
        let children = optional_string_list(unit.as_object().unwrap(), "child_ids", None)?;
        graph.insert(id.to_string(), children);
    }
    fn visit(
        node: &str,
        graph: &std::collections::HashMap<String, Vec<String>>,
        visited: &mut std::collections::HashSet<String>,
        active: &mut std::collections::HashSet<String>,
    ) -> Result<(), String> {
        if active.contains(node) {
            return Err("Cycle in knowledge disclosure hierarchy".into());
        }
        if visited.contains(node) {
            return Ok(());
        }
        active.insert(node.to_string());
        for child in graph.get(node).cloned().unwrap_or_default() {
            visit(&child, graph, visited, active)?;
        }
        active.remove(node);
        visited.insert(node.to_string());
        Ok(())
    }
    let mut visited = std::collections::HashSet::new();
    let mut active = std::collections::HashSet::new();
    for node in graph.keys() {
        visit(node, &graph, &mut visited, &mut active)?;
    }
    Ok(())
}

pub fn normalize_presentation(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["schema_version", "visuals", "reading_order"])?;
    default_text(map, "schema_version", SCHEMA_VERSION);
    default_array(map, "reading_order");
    let visuals = map
        .get_mut("visuals")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "visuals must be a list".to_string())?;
    if visuals.is_empty() || visuals.len() > 3 {
        return Err("visuals must contain between 1 and 3 items".into());
    }
    for visual_value in visuals.iter_mut() {
        let visual = object_mut(visual_value)?;
        check_keys(
            visual,
            &[
                "id",
                "type",
                "title",
                "reader_question",
                "rationale",
                "node_ids",
                "relationship_ids",
                "section_ids",
            ],
        )?;
        let _ = text(visual, "id", 0, usize::MAX)?;
        let _ = enum_field(
            visual,
            "type",
            &[
                "concept_map",
                "causal_graph",
                "process",
                "argument_map",
                "timeline",
                "hierarchy",
                "comparison",
            ],
            "concept_map",
        )?;
        let _ = text(visual, "title", 0, usize::MAX)?;
        let _ = text(visual, "reader_question", 0, usize::MAX)?;
        let _ = text(visual, "rationale", 0, usize::MAX)?;
        default_array(visual, "node_ids");
        default_array(visual, "relationship_ids");
        default_array(visual, "section_ids");
        let _ = optional_string_list(visual, "node_ids", Some(12))?;
        let _ = optional_string_list(visual, "relationship_ids", Some(24))?;
        let _ = optional_string_list(visual, "section_ids", None)?;
        let rebuilt = canonical(
            visual,
            &[
                "id",
                "type",
                "title",
                "reader_question",
                "rationale",
                "node_ids",
                "relationship_ids",
                "section_ids",
            ],
        );
        *object_mut(visual_value)? = rebuilt;
    }
    let _ = optional_string_list(map, "reading_order", None)?;
    let rebuilt = canonical(map, &["schema_version", "visuals", "reading_order"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_quote(text: &str) -> String {
    // Python uses casefold; Vietnamese and English fold the same way as
    // to_lowercase for the characters this app sees.
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

const LECTURE_LAYOUTS: [&str; 10] = [
    "points",
    "steps",
    "compare",
    "columns",
    "table",
    "timeline",
    "pyramid",
    "funnel",
    "stats",
    "quote",
];

fn slide_texts(items: &[Value], key: &str, max_items: Option<usize>) -> Result<(), String> {
    if let Some(max) = max_items {
        if items.len() > max {
            return Err(format!("{key} has too many items"));
        }
    }
    for item in items {
        let value = item
            .as_str()
            .ok_or_else(|| format!("{key} must contain strings"))?;
        if value.is_empty() {
            return Err(format!("{key} items are too short"));
        }
        if value.chars().count() > 260 {
            return Err(format!("{key} items are too long"));
        }
    }
    Ok(())
}

fn normalize_lecture_column(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["heading", "points"])?;
    let _ = text(map, "heading", 1, 120)?;
    let points = map
        .get("points")
        .and_then(Value::as_array)
        .ok_or_else(|| "points must be a list".to_string())?;
    if points.is_empty() || points.len() > 5 {
        return Err("points must contain between 1 and 5 items".into());
    }
    slide_texts(points, "points", Some(5))?;
    let rebuilt = canonical(map, &["heading", "points"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_lecture_entry(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["label", "text"])?;
    let _ = text(map, "label", 1, 40)?;
    let _ = text(map, "text", 1, 260)?;
    let rebuilt = canonical(map, &["label", "text"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

/// How many columns a compare, columns or table slide holds. Edit mode's removals keep to the same
/// numbers (deck_edits::keeps).
pub fn column_range(layout: &str) -> Option<(usize, usize)> {
    match layout {
        "compare" => Some((2, 2)),
        "columns" | "table" => Some((2, 4)),
        _ => None,
    }
}

/// How many entries a timeline, pyramid, funnel or stats slide holds.
pub fn entry_range(layout: &str) -> Option<(usize, usize)> {
    match layout {
        "timeline" => Some((2, 6)),
        "pyramid" | "funnel" => Some((3, 5)),
        "stats" => Some((2, 4)),
        _ => None,
    }
}

/// The slides a part may hold in a saved deck, after a presenter added some (SE-D5). The AI's
/// first draft of a part keeps `DRAFT_PART_SLIDES`.
pub const PART_CAP: usize = 12;
pub const DRAFT_PART_SLIDES: usize = 6;

/// Who wrote a slide record, which decides the fields it may carry.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlideFrom {
    /// The AI's first draft of a deck: it cites at least one idea and cannot claim to be added.
    Draft,
    /// A saved deck, with the presenter's edit-only marks.
    Saved,
    /// Slides the AI writes from a presenter's content in edit mode: always marked added.
    Added,
}

/// Slides the AI wrote from a presenter's content (AC-S6): the same slide contract, except that a
/// slide may cite no idea, and every slide is marked added.
pub fn normalize_added_slides(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["slides"])?;
    let slides = map
        .get_mut("slides")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "slides must be a list".to_string())?;
    if slides.is_empty() || slides.len() > DRAFT_PART_SLIDES {
        return Err(format!("slides must contain between 1 and {DRAFT_PART_SLIDES} items"));
    }
    for slide in slides.iter_mut() {
        normalize_lecture_slide(slide, SlideFrom::Added)?;
    }
    Ok(())
}

/// Every figure on an added stats slide must be a number the presenter's content or its cited
/// ideas state. The deck does not keep the content, so this runs when the slides go in.
pub fn check_added_stats(
    slide: &Value,
    units: &std::collections::HashMap<String, Value>,
    content: &str,
) -> Result<(), String> {
    stats_against(slide, units, stated_numbers(content))
}

fn normalize_lecture_slide(value: &mut Value, from: SlideFrom) -> Result<(), String> {
    let map = object_mut(value)?;
    let mut keys = vec![
        "layout",
        "title",
        "points",
        "columns",
        "entries",
        "unit_ids",
        "notes",
        "hidden",
        "title_hidden",
    ];
    if from != SlideFrom::Draft {
        keys.extend(["added", "placeholders"]);
    }
    check_keys(map, &keys)?;
    let layout = enum_field(map, "layout", &LECTURE_LAYOUTS, "points")?;
    let _ = text(map, "title", 1, 140)?;
    default_array(map, "points");
    default_array(map, "columns");
    default_array(map, "entries");
    default_text(map, "notes", "");
    default_bool(map, "hidden", false);
    // Like `hidden`, set in edit mode only and left out of the schema the AI writes to: the slide
    // shows without its heading, and the title still names it in the outline and to screen readers.
    default_bool(map, "title_hidden", false);
    // Edit-only too: a slide the presenter added (from a blank template or their own content), and
    // the texts of a blank slide still holding their template placeholder (title, points.0, ...).
    if from == SlideFrom::Added {
        map.insert("added".into(), json!(true));
        map.insert("placeholders".into(), json!([]));
    }
    default_bool(map, "added", false);
    default_array(map, "placeholders");
    let added = boolean(map, "added")?;
    for place in array(map, "placeholders")? {
        match place.as_str() {
            Some(text) if !text.is_empty() && text.len() <= 80 => {}
            _ => return Err("placeholders must contain slide places".into()),
        }
    }
    let points = array(map, "points")?;
    slide_texts(points, "points", Some(6))?;
    let columns = map
        .get_mut("columns")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "columns must be a list".to_string())?;
    if columns.len() > 4 {
        return Err("columns has too many items".into());
    }
    for column in columns.iter_mut() {
        normalize_lecture_column(column)?;
    }
    let entries = map
        .get_mut("entries")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "entries must be a list".to_string())?;
    if entries.len() > 6 {
        return Err("entries has too many items".into());
    }
    for entry in entries.iter_mut() {
        normalize_lecture_entry(entry)?;
    }
    let unit_ids = map
        .get("unit_ids")
        .and_then(Value::as_array)
        .ok_or_else(|| "unit_ids must be a list".to_string())?;
    // An added slide may teach only the presenter's content, so it may cite no idea; the schema the
    // AI's first draft is held to keeps its minimum of one.
    if (unit_ids.is_empty() && !added) || unit_ids.len() > 6 {
        return Err("unit_ids must contain between 1 and 6 items".into());
    }
    for id in unit_ids {
        if !id.is_string() {
            return Err("unit_ids must contain strings".into());
        }
    }
    let _ = text(map, "notes", 0, 1600)?;
    let _ = boolean(map, "hidden")?;
    let _ = boolean(map, "title_hidden")?;

    let columns_len = array(map, "columns")?.len();
    let entries_len = array(map, "entries")?.len();
    let points_len = array(map, "points")?.len();
    match layout.as_str() {
        "compare" | "columns" | "table" => {
            let (low, high) = column_range(&layout).unwrap_or((2, 4));
            if columns_len < low
                || columns_len > high
                || points_len > 0
                || entries_len > 0
            {
                return Err(format!(
                    "A {layout} slide needs {} columns and no points or entries",
                    if low == high { "exactly two" } else { "two to four" }
                ));
            }
            if layout == "table" {
                let lengths: std::collections::HashSet<usize> = array(map, "columns")?
                    .iter()
                    .map(|column| {
                        column
                            .get("points")
                            .and_then(Value::as_array)
                            .map(Vec::len)
                            .unwrap_or(0)
                    })
                    .collect();
                if lengths.len() != 1 {
                    return Err("A table slide needs the same number of rows in every column".into());
                }
            }
            if layout == "columns" {
                let total: usize = array(map, "columns")?
                    .iter()
                    .map(|column| {
                        column
                            .get("points")
                            .and_then(Value::as_array)
                            .map(Vec::len)
                            .unwrap_or(0)
                    })
                    .sum();
                if total > 12 {
                    return Err(
                        "A columns slide holds at most twelve points in all; split it over two slides"
                            .into(),
                    );
                }
            }
        }
        "timeline" | "pyramid" | "funnel" | "stats" => {
            let (low, high) = entry_range(&layout).unwrap_or((2, 4));
            if entries_len < low || entries_len > high || points_len > 0 || columns_len > 0 {
                return Err(format!(
                    "A {layout} slide needs {low} to {high} entries and no points or columns"
                ));
            }
        }
        _ => {
            if columns_len > 0 || entries_len > 0 || points_len == 0 {
                return Err(
                    "points, steps and quote slides need points and no columns or entries".into(),
                );
            }
        }
    }
    let placeholders = !array(map, "placeholders")?.is_empty();
    let mut rebuilt = canonical(
        map,
        &[
            "layout",
            "title",
            "points",
            "columns",
            "entries",
            "unit_ids",
            "notes",
            "hidden",
            "title_hidden",
        ],
    );
    // Written only on slides that carry them, so a deck nobody added to saves byte for byte as before.
    if added {
        rebuilt.insert("added".into(), json!(true));
    }
    if placeholders {
        rebuilt.insert("placeholders".into(), map["placeholders"].clone());
    }
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn normalize_lecture_part(value: &mut Value, from: SlideFrom, cap: usize) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["chapter_id", "slides"])?;
    let _ = text(map, "chapter_id", 1, 100)?;
    let slides = map
        .get_mut("slides")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "slides must be a list".to_string())?;
    if slides.is_empty() || slides.len() > cap {
        return Err(format!("slides must contain between 1 and {cap} items"));
    }
    for slide in slides.iter_mut() {
        normalize_lecture_slide(slide, from)?;
    }
    let rebuilt = canonical(map, &["chapter_id", "slides"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

pub fn normalize_lecture_parts(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["parts"])?;
    let parts = map
        .get_mut("parts")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "parts must be a list".to_string())?;
    if parts.is_empty() || parts.len() > 12 {
        return Err("parts must contain between 1 and 12 items".into());
    }
    for part in parts.iter_mut() {
        normalize_lecture_part(part, SlideFrom::Draft, DRAFT_PART_SLIDES)?;
    }
    let rebuilt = canonical(map, &["parts"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

/// A saved lecture plan: the contract of the AI's slides plus the deck's own fields.
pub fn normalize_lecture_plan(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "title",
            "objectives",
            "takeaways",
            "schema_version",
            "parts",
            "layout_seed",
        ],
    )?;
    let _ = text(map, "title", 1, 160)?;
    let objectives = array(map, "objectives")?;
    if objectives.len() < 2 || objectives.len() > 5 {
        return Err("objectives must contain between 2 and 5 items".into());
    }
    for objective in objectives {
        let value = objective
            .as_str()
            .ok_or_else(|| "objectives must contain strings".to_string())?;
        // Pydantic's string_too_short / string_too_long, which deck_edits::problem tells apart.
        if value.is_empty() {
            return Err("objectives items are too short".into());
        }
        if value.chars().count() > 240 {
            return Err("objectives items are too long".into());
        }
    }
    let takeaways = array(map, "takeaways")?;
    if takeaways.len() < 2 || takeaways.len() > 6 {
        return Err("takeaways must contain between 2 and 6 items".into());
    }
    for takeaway in takeaways {
        let value = takeaway
            .as_str()
            .ok_or_else(|| "takeaways must contain strings".to_string())?;
        // Pydantic's string_too_short / string_too_long, which deck_edits::problem tells apart.
        if value.is_empty() {
            return Err("takeaways items are too short".into());
        }
        if value.chars().count() > 260 {
            return Err("takeaways items are too long".into());
        }
    }
    default_text(map, "schema_version", SCHEMA_VERSION);
    let parts = map
        .get_mut("parts")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "parts must be a list".to_string())?;
    if parts.is_empty() {
        return Err("parts must contain between 1 and 12 items".into());
    }
    for part in parts.iter_mut() {
        normalize_lecture_part(part, SlideFrom::Saved, PART_CAP)?;
    }
    default_text(map, "layout_seed", "");
    let _ = text(map, "layout_seed", 0, 160)?;
    let rebuilt = canonical(
        map,
        &[
            "title",
            "objectives",
            "takeaways",
            "schema_version",
            "parts",
            "layout_seed",
        ],
    );
    *map = rebuilt;
    Ok(())
}

pub fn normalize_lecture_frame(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["title", "objectives", "takeaways"])?;
    let _ = text(map, "title", 1, 160)?;
    let objectives = array(map, "objectives")?;
    if objectives.len() < 2 || objectives.len() > 5 {
        return Err("objectives must contain between 2 and 5 items".into());
    }
    for objective in objectives {
        let value = objective
            .as_str()
            .ok_or_else(|| "objectives must contain strings".to_string())?;
        if value.is_empty() || value.chars().count() > 240 {
            return Err("objectives has an invalid item".into());
        }
    }
    let takeaways = array(map, "takeaways")?;
    if takeaways.len() < 2 || takeaways.len() > 6 {
        return Err("takeaways must contain between 2 and 6 items".into());
    }
    for takeaway in takeaways {
        let value = takeaway
            .as_str()
            .ok_or_else(|| "takeaways must contain strings".to_string())?;
        if value.is_empty() || value.chars().count() > 260 {
            return Err("takeaways has an invalid item".into());
        }
    }
    let rebuilt = canonical(map, &["title", "objectives", "takeaways"]);
    *object_mut(value)? = rebuilt;
    Ok(())
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub fn units_by_id(knowledge: &Value) -> std::collections::HashMap<String, Value> {
    list(knowledge, "units")
        .iter()
        .filter_map(|unit| {
            unit.get("id")
                .and_then(Value::as_str)
                .map(|id| (id.to_string(), unit.clone()))
        })
        .collect()
}

pub(crate) fn strings(value: &Value, key: &str) -> Vec<String> {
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

/// Numbers as written, with a decimal comma read as a point, so 1,15 and 1.15 match.
pub fn stated_numbers(text: &str) -> std::collections::HashSet<String> {
    let mut numbers = std::collections::HashSet::new();
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if !chars[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        while index < chars.len() && chars[index].is_ascii_digit() {
            index += 1;
        }
        if index + 1 < chars.len()
            && (chars[index] == '.' || chars[index] == ',')
            && chars[index + 1].is_ascii_digit()
        {
            index += 1;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
        }
        numbers.insert(chars[start..index].iter().collect::<String>().replace(',', "."));
    }
    numbers
}

fn check_stats(slide: &Value, units: &std::collections::HashMap<String, Value>) -> Result<(), String> {
    stats_against(slide, units, std::collections::HashSet::new())
}

/// A stats figure must be a number stated by the slide's cited ideas or by `stated`, the numbers
/// of text the presenter supplied.
fn stats_against(
    slide: &Value,
    units: &std::collections::HashMap<String, Value>,
    mut stated: std::collections::HashSet<String>,
) -> Result<(), String> {
    if slide.get("layout").and_then(Value::as_str) != Some("stats") {
        return Ok(());
    }
    for id in strings(slide, "unit_ids") {
        let Some(unit) = units.get(&id) else { continue };
        let mut text = format!(
            "{} {} {}",
            unit.get("title").and_then(Value::as_str).unwrap_or_default(),
            unit.get("summary").and_then(Value::as_str).unwrap_or_default(),
            unit.get("explanation").and_then(Value::as_str).unwrap_or_default(),
        );
        for evidence in list(unit, "evidence") {
            if let Some(quote) = evidence.get("quote").and_then(Value::as_str) {
                text.push(' ');
                text.push_str(quote);
            }
        }
        stated.extend(stated_numbers(&text));
    }
    for entry in list(slide, "entries") {
        let label = entry.get("label").and_then(Value::as_str).unwrap_or_default();
        let found = stated_numbers(label);
        if found.is_empty() || !found.is_subset(&stated) {
            return Err(format!(
                "A stats figure must be a number its cited ideas state: {label}"
            ));
        }
    }
    Ok(())
}

pub fn check_lecture_slide(
    slide: &Value,
    allowed: Option<&std::collections::HashSet<String>>,
    units: &std::collections::HashMap<String, Value>,
) -> Result<(), String> {
    let ids = strings(slide, "unit_ids");
    if let Some(allowed) = allowed {
        if !ids.iter().all(|id| allowed.contains(id)) {
            return Err("A slide cites ideas that were not supplied for its chapter".into());
        }
    } else if !ids.iter().all(|id| units.contains_key(id)) {
        return Err("A lecture slide references unknown ideas".into());
    }
    if slide.get("layout").and_then(Value::as_str) == Some("quote")
        && !ids.iter().any(|id| {
            units
                .get(id)
                .map(|unit| !list(unit, "evidence").is_empty())
                .unwrap_or(false)
        })
    {
        return Err("A quote slide needs an idea with original evidence".into());
    }
    check_stats(slide, units)
}

/// The provider's batch must return one part per supplied chapter, in order.
pub fn check_lecture_parts(
    value: &Value,
    batch: &[Value],
    units: &std::collections::HashMap<String, Value>,
) -> Result<(), String> {
    let ids: Vec<String> = value
        .get("parts")
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .map(|part| part.get("chapter_id").and_then(Value::as_str).unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    let expected: Vec<String> = batch
        .iter()
        .map(|body| body.get("id").and_then(Value::as_str).unwrap_or_default().to_string())
        .collect();
    if ids != expected {
        return Err("Return one part for each supplied chapter, in the supplied order".into());
    }
    let mut allowed = std::collections::HashMap::new();
    for body in batch {
        let id = body.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        let unit_ids: std::collections::HashSet<String> = body
            .get("units")
            .and_then(Value::as_array)
            .map(|units| {
                units
                    .iter()
                    .filter_map(|unit| unit.get("id").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        allowed.insert(id, unit_ids);
    }
    for part in list(value, "parts") {
        let chapter = part.get("chapter_id").and_then(Value::as_str).unwrap_or_default();
        let allowed = allowed.get(chapter);
        for slide in list(part, "slides") {
            check_lecture_slide(slide, allowed, units)?;
        }
    }
    Ok(())
}

pub fn validate_lecture(knowledge: &Value, lecture: &Value) -> Result<(), String> {
    let units = units_by_id(knowledge);
    let mut chapters: std::collections::HashSet<String> = list(knowledge, "chapters")
        .iter()
        .filter_map(|chapter| chapter.get("id").and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    chapters.insert("overview".into());
    for part in list(lecture, "parts") {
        if !chapters.contains(part.get("chapter_id").and_then(Value::as_str).unwrap_or_default()) {
            return Err(format!(
                "Lecture part references unknown chapter {}",
                part.get("chapter_id").and_then(Value::as_str).unwrap_or_default()
            ));
        }
        for slide in list(part, "slides") {
            // An added slide's figures come from the presenter's content, which the deck does not
            // keep: they were checked when the slides went in (check_added_stats), and a presenter
            // may type figures on an added stats slide later (AC-S5).
            if slide.get("added").and_then(Value::as_bool) == Some(true) {
                check_lecture_slide(&without_stats(slide), None, &units)?;
            } else {
                check_lecture_slide(slide, None, &units)?;
            }
        }
    }
    Ok(())
}

/// The slide as check_lecture_slide sees it when its figures need no check.
pub fn without_stats(slide: &Value) -> Value {
    let mut copy = slide.clone();
    if copy.get("layout").and_then(Value::as_str) == Some("stats") {
        copy["layout"] = json!("points");
    }
    copy
}

const FIGURE_TYPES: [&str; 5] = ["process", "apparatus", "region_map", "what_if", "scale_ladder"];
const FIGURE_SPECS: [&str; 5] = ["process", "apparatus", "region_map", "what_if", "scale_ladder"];
const PROVENANCES: [&str; 3] = ["source", "background", "illustrative"];
const FLOW_KINDS: [&str; 8] = [
    "conduction",
    "convection",
    "radiation",
    "air",
    "water",
    "gas",
    "pressure",
    "material",
];
const PROPERTY_KEYS: [&str; 10] = [
    "moisture",
    "volume",
    "color",
    "pressure",
    "cracks",
    "oil",
    "porosity",
    "dissolved",
    "temperature",
    "other",
];

fn label(map: &Map<String, Value>, key: &str) -> Result<String, String> {
    text(map, key, 1, 80)
}

fn unit_refs(map: &Map<String, Value>, key: &str, min: usize, max: usize) -> Result<(), String> {
    let items = map
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} must be a list"))?;
    if items.len() < min || items.len() > max {
        return Err(format!("{key} must contain between {min} and {max} items"));
    }
    for item in items {
        if !item.is_string() {
            return Err(format!("{key} must contain strings"));
        }
    }
    Ok(())
}

fn normalized_number(map: &mut Map<String, Value>, key: &str) -> Result<f64, String> {
    let value = number(map, key)?;
    map.insert(key.to_string(), json!(value));
    Ok(value)
}

fn level(map: &Map<String, Value>, key: &str, low: i64, high: i64) -> Result<i64, String> {
    let value = map
        .get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("{key} must be a number"))?;
    if value.fract() != 0.0 {
        return Err(format!("{key} must be a whole number"));
    }
    let value = value as i64;
    if value < low || value > high {
        return Err(format!("{key} must be between {low} and {high}"));
    }
    Ok(value)
}

fn normalize_figure_point(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["x", "y"])?;
    normalized_number(map, "x")?;
    normalized_number(map, "y")?;
    *object_mut(value)? = canonical(map, &["x", "y"]);
    Ok(())
}

fn normalize_figure_series(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &["id", "label", "unit", "provenance", "points", "unit_ids"],
    )?;
    let _ = text(map, "id", 1, 40)?;
    let _ = label(map, "label")?;
    default_text(map, "unit", "");
    let _ = text(map, "unit", 0, 16)?;
    let _ = enum_field(map, "provenance", &PROVENANCES, "source")?;
    let points = map
        .get_mut("points")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "points must be a list".to_string())?;
    if points.len() < 2 || points.len() > 60 {
        return Err("points must contain between 2 and 60 items".into());
    }
    for point in points.iter_mut() {
        normalize_figure_point(point)?;
    }
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(
        map,
        &["id", "label", "unit", "provenance", "points", "unit_ids"],
    );
    Ok(())
}

fn normalize_figure_phase(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["id", "label", "start", "end", "note", "unit_ids"])?;
    let _ = text(map, "id", 1, 40)?;
    let _ = label(map, "label")?;
    normalized_number(map, "start")?;
    normalized_number(map, "end")?;
    default_text(map, "note", "");
    let _ = text(map, "note", 0, 280)?;
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(
        map,
        &["id", "label", "start", "end", "note", "unit_ids"],
    );
    Ok(())
}

fn normalize_figure_event(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["at", "label", "unit_ids"])?;
    normalized_number(map, "at")?;
    let _ = label(map, "label")?;
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(map, &["at", "label", "unit_ids"]);
    Ok(())
}

fn normalize_state_property(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["key", "label", "level", "text"])?;
    let _ = enum_field(map, "key", &PROPERTY_KEYS, "other")?;
    let _ = label(map, "label")?;
    let level_value = level(map, "level", 0, 4)?;
    map.insert("level".into(), json!(level_value));
    default_text(map, "text", "");
    let _ = text(map, "text", 0, 80)?;
    *object_mut(value)? = canonical(map, &["key", "label", "level", "text"]);
    Ok(())
}

fn normalize_figure_state(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["phase_id", "caption", "properties", "unit_ids"])?;
    let _ = text(map, "phase_id", 1, 40)?;
    let _ = text(map, "caption", 1, 280)?;
    let properties = map
        .get_mut("properties")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "properties must be a list".to_string())?;
    if properties.is_empty() || properties.len() > 5 {
        return Err("properties must contain between 1 and 5 items".into());
    }
    for property in properties.iter_mut() {
        normalize_state_property(property)?;
    }
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(map, &["phase_id", "caption", "properties", "unit_ids"]);
    Ok(())
}

fn normalize_compound_lane(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["name", "levels", "note", "unit_ids"])?;
    let _ = label(map, "name")?;
    let levels = map
        .get_mut("levels")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "levels must be a list".to_string())?;
    if levels.is_empty() || levels.len() > 8 {
        return Err("levels must contain between 1 and 8 items".into());
    }
    for item in levels.iter_mut() {
        let Some(value) = item.as_f64() else {
            return Err("levels must contain numbers".into());
        };
        if value.fract() != 0.0 || !(0.0..=4.0).contains(&value) {
            return Err("Compound levels run from 0 to 4".into());
        }
        *item = json!(value as i64);
    }
    default_text(map, "note", "");
    let _ = text(map, "note", 0, 200)?;
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(map, &["name", "levels", "note", "unit_ids"]);
    Ok(())
}

fn ints(value: &Value, key: &str) -> Vec<i64> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn floats(value: &Value, key: &str) -> Vec<f64> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

fn normalize_process_spec(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "axis",
            "axis_label",
            "axis_unit",
            "subject",
            "subject_label",
            "phases",
            "events",
            "series",
            "states",
            "compounds",
        ],
    )?;
    let _ = enum_field(map, "axis", &["time", "position", "other"], "time")?;
    let _ = label(map, "axis_label")?;
    default_text(map, "axis_unit", "");
    let _ = text(map, "axis_unit", 0, 16)?;
    let _ = enum_field(map, "subject", &["bean", "particle", "generic"], "bean")?;
    let _ = label(map, "subject_label")?;
    default_array(map, "events");
    default_array(map, "series");
    default_array(map, "states");
    default_array(map, "compounds");
    let phases = map
        .get_mut("phases")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "phases must be a list".to_string())?;
    if phases.len() < 2 || phases.len() > 8 {
        return Err("phases must contain between 2 and 8 items".into());
    }
    for phase in phases.iter_mut() {
        normalize_figure_phase(phase)?;
    }
    let events = map
        .get_mut("events")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "events must be a list".to_string())?;
    if events.len() > 8 {
        return Err("events has too many items".into());
    }
    for event in events.iter_mut() {
        normalize_figure_event(event)?;
    }
    let series = map
        .get_mut("series")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "series must be a list".to_string())?;
    if series.len() > 6 {
        return Err("series has too many items".into());
    }
    for item in series.iter_mut() {
        normalize_figure_series(item)?;
    }
    let states = map
        .get_mut("states")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "states must be a list".to_string())?;
    if states.len() > 8 {
        return Err("states has too many items".into());
    }
    for state in states.iter_mut() {
        normalize_figure_state(state)?;
    }
    let compounds = map
        .get_mut("compounds")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "compounds must be a list".to_string())?;
    if compounds.len() > 8 {
        return Err("compounds has too many items".into());
    }
    for lane in compounds.iter_mut() {
        normalize_compound_lane(lane)?;
    }

    // consistent_axis
    let series_values = array(map, "series")?.clone();
    let states_values = array(map, "states")?.clone();
    let compounds_values = array(map, "compounds")?.clone();
    if series_values.is_empty() && states_values.is_empty() && compounds_values.is_empty() {
        return Err(
            "A process figure needs quantity series, subject states or compound lanes; phases alone belong in the text"
                .into(),
        );
    }
    let phases_values = array(map, "phases")?.clone();
    for pair in phases_values.windows(2) {
        let before_end = pair[0].get("end").and_then(Value::as_f64).unwrap_or(0.0);
        let after_start = pair[1].get("start").and_then(Value::as_f64).unwrap_or(0.0);
        if after_start < before_end - 1e-6 {
            return Err("Phases must follow each other in order without overlapping".into());
        }
    }
    for phase in &phases_values {
        let start = phase.get("start").and_then(Value::as_f64).unwrap_or(0.0);
        let end = phase.get("end").and_then(Value::as_f64).unwrap_or(0.0);
        if end <= start {
            return Err("Each phase must end after it starts".into());
        }
    }
    let low = phases_values
        .first()
        .and_then(|phase| phase.get("start"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let high = phases_values
        .last()
        .and_then(|phase| phase.get("end"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let span = high - low;
    for event in array(map, "events")? {
        let at = event.get("at").and_then(Value::as_f64).unwrap_or(0.0);
        if at < low - span * 0.02 || at > high + span * 0.02 {
            return Err("Events must fall inside the phase range".into());
        }
    }
    let phase_ids: Vec<&str> = phases_values
        .iter()
        .filter_map(|phase| phase.get("id").and_then(Value::as_str))
        .collect();
    let unique: std::collections::HashSet<&str> = phase_ids.iter().copied().collect();
    if unique.len() != phase_ids.len() {
        return Err("Phase IDs must be unique".into());
    }
    let state_ids: Vec<&str> = states_values
        .iter()
        .filter_map(|state| state.get("phase_id").and_then(Value::as_str))
        .collect();
    let state_unique: std::collections::HashSet<&str> = state_ids.iter().copied().collect();
    if state_unique.len() != state_ids.len()
        || !state_unique.iter().all(|id| unique.contains(id))
    {
        return Err("Each state describes one supplied phase, at most once".into());
    }
    for lane in &compounds_values {
        if ints(lane, "levels").len() != phases_values.len() {
            return Err("Each compound lane needs one level per phase".into());
        }
    }
    let series_ids: Vec<&str> = series_values
        .iter()
        .filter_map(|series| series.get("id").and_then(Value::as_str))
        .collect();
    let series_unique: std::collections::HashSet<&str> = series_ids.iter().copied().collect();
    if series_unique.len() != series_ids.len() {
        return Err("Series IDs must be unique".into());
    }
    let mut panels: std::collections::HashMap<(String, bool), Vec<String>> =
        std::collections::HashMap::new();
    for series in &series_values {
        let xs: Vec<f64> = series
            .get("points")
            .and_then(Value::as_array)
            .map(|points| {
                points
                    .iter()
                    .filter_map(|point| point.get("x").and_then(Value::as_f64))
                    .collect()
            })
            .unwrap_or_default();
        let sorted = xs.windows(2).all(|pair| pair[0] < pair[1]);
        if !sorted {
            return Err("Series points must be in increasing x order".into());
        }
        if xs.iter().any(|x| *x < low - span * 0.05 || *x > high + span * 0.05) {
            return Err("Series points must fall inside the phase range".into());
        }
        let key = (
            series
                .get("unit")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            series.get("provenance").and_then(Value::as_str) == Some("illustrative"),
        );
        panels.entry(key).or_default().push(
            series
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        );
    }
    if panels.values().any(|ids| ids.len() > 3) || panels.len() > 3 {
        return Err("Use at most three panels with at most three series each".into());
    }

    *object_mut(value)? = canonical(
        map,
        &[
            "axis",
            "axis_label",
            "axis_unit",
            "subject",
            "subject_label",
            "phases",
            "events",
            "series",
            "states",
            "compounds",
        ],
    );
    Ok(())
}

fn normalize_apparatus_part(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["slot", "label", "note", "unit_ids"])?;
    let _ = text(map, "slot", 1, 40)?;
    let _ = label(map, "label")?;
    default_text(map, "note", "");
    let _ = text(map, "note", 0, 280)?;
    default_array(map, "unit_ids");
    unit_refs(map, "unit_ids", 0, 6)?;
    *object_mut(value)? = canonical(map, &["slot", "label", "note", "unit_ids"]);
    Ok(())
}

fn normalize_apparatus_flow(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["path", "kind", "label", "unit_ids"])?;
    let _ = text(map, "path", 1, 40)?;
    let _ = enum_field(map, "kind", &FLOW_KINDS, "air")?;
    let _ = label(map, "label")?;
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(map, &["path", "kind", "label", "unit_ids"]);
    Ok(())
}

fn normalize_apparatus_spec(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["template", "parts", "flows"])?;
    let _ = enum_field(
        map,
        "template",
        &["drum_roaster", "espresso", "pour_over"],
        "drum_roaster",
    )?;
    let parts = map
        .get_mut("parts")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "parts must be a list".to_string())?;
    if parts.is_empty() || parts.len() > 12 {
        return Err("parts must contain between 1 and 12 items".into());
    }
    for part in parts.iter_mut() {
        normalize_apparatus_part(part)?;
    }
    default_array(map, "flows");
    let flows = map
        .get_mut("flows")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "flows must be a list".to_string())?;
    if flows.len() > 10 {
        return Err("flows has too many items".into());
    }
    for flow in flows.iter_mut() {
        normalize_apparatus_flow(flow)?;
    }
    *object_mut(value)? = canonical(map, &["template", "parts", "flows"]);
    Ok(())
}

fn normalize_map_region(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &["label", "x_min", "x_max", "y_min", "y_max", "note", "emphasis", "unit_ids"],
    )?;
    let _ = label(map, "label")?;
    normalized_number(map, "x_min")?;
    normalized_number(map, "x_max")?;
    normalized_number(map, "y_min")?;
    normalized_number(map, "y_max")?;
    default_text(map, "note", "");
    let _ = text(map, "note", 0, 280)?;
    let emphasis = map
        .get("emphasis")
        .and_then(crate::as_bool)
        .unwrap_or(false);
    map.insert("emphasis".into(), json!(emphasis));
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(
        map,
        &["label", "x_min", "x_max", "y_min", "y_max", "note", "emphasis", "unit_ids"],
    );
    Ok(())
}

fn normalize_map_point(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["label", "x", "y", "unit_ids"])?;
    let _ = label(map, "label")?;
    normalized_number(map, "x")?;
    normalized_number(map, "y")?;
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(map, &["label", "x", "y", "unit_ids"]);
    Ok(())
}

fn normalize_region_map_spec(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "x_label",
            "x_unit",
            "y_label",
            "y_unit",
            "x_min",
            "x_max",
            "y_min",
            "y_max",
            "provenance",
            "regions",
            "points",
        ],
    )?;
    let _ = label(map, "x_label")?;
    default_text(map, "x_unit", "");
    let _ = text(map, "x_unit", 0, 16)?;
    let _ = label(map, "y_label")?;
    default_text(map, "y_unit", "");
    let _ = text(map, "y_unit", 0, 16)?;
    normalized_number(map, "x_min")?;
    normalized_number(map, "x_max")?;
    normalized_number(map, "y_min")?;
    normalized_number(map, "y_max")?;
    let _ = enum_field(map, "provenance", &PROVENANCES, "source")?;
    let regions = map
        .get_mut("regions")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "regions must be a list".to_string())?;
    if regions.is_empty() || regions.len() > 9 {
        return Err("regions must contain between 1 and 9 items".into());
    }
    for region in regions.iter_mut() {
        normalize_map_region(region)?;
    }
    default_array(map, "points");
    let points = map
        .get_mut("points")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "points must be a list".to_string())?;
    if points.len() > 8 {
        return Err("points has too many items".into());
    }
    for point in points.iter_mut() {
        normalize_map_point(point)?;
    }

    // inside_axes
    let x_min = number(map, "x_min")?;
    let x_max = number(map, "x_max")?;
    let y_min = number(map, "y_min")?;
    let y_max = number(map, "y_max")?;
    if x_max <= x_min || y_max <= y_min {
        return Err("Each map axis must increase".into());
    }
    let mut emphasised = 0;
    for region in array(map, "regions")? {
        let x0 = region.get("x_min").and_then(Value::as_f64).unwrap_or(0.0);
        let x1 = region.get("x_max").and_then(Value::as_f64).unwrap_or(0.0);
        let y0 = region.get("y_min").and_then(Value::as_f64).unwrap_or(0.0);
        let y1 = region.get("y_max").and_then(Value::as_f64).unwrap_or(0.0);
        if x1 < x0 || y1 < y0 {
            return Err("A region's minimum must not exceed its maximum".into());
        }
        if x0 < x_min || x1 > x_max || y0 < y_min || y1 > y_max {
            return Err("Regions and points must lie inside the map axes".into());
        }
        if region.get("emphasis").and_then(Value::as_bool) == Some(true) {
            emphasised += 1;
        }
    }
    for point in array(map, "points")? {
        let x = point.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        let y = point.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        if x < x_min || x > x_max || y < y_min || y > y_max {
            return Err("Regions and points must lie inside the map axes".into());
        }
    }
    if emphasised > 1 {
        return Err("Emphasize at most one region".into());
    }

    *object_mut(value)? = canonical(
        map,
        &[
            "x_label",
            "x_unit",
            "y_label",
            "y_unit",
            "x_min",
            "x_max",
            "y_min",
            "y_max",
            "provenance",
            "regions",
            "points",
        ],
    );
    Ok(())
}

fn normalize_lever(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["unit_id", "label"])?;
    let _ = text(map, "unit_id", 1, 100)?;
    let _ = text(map, "label", 1, 60)?;
    *object_mut(value)? = canonical(map, &["unit_id", "label"]);
    Ok(())
}

fn normalize_signed_effect(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["relationship_id", "direction"])?;
    let _ = text(map, "relationship_id", 1, 100)?;
    let _ = enum_field(map, "direction", &["increases", "decreases"], "increases")?;
    *object_mut(value)? = canonical(map, &["relationship_id", "direction"]);
    Ok(())
}

fn normalize_what_if_spec(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["levers", "effects"])?;
    let levers = map
        .get_mut("levers")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "levers must be a list".to_string())?;
    if levers.is_empty() || levers.len() > 4 {
        return Err("levers must contain between 1 and 4 items".into());
    }
    for lever in levers.iter_mut() {
        normalize_lever(lever)?;
    }
    let effects = map
        .get_mut("effects")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "effects must be a list".to_string())?;
    if effects.is_empty() || effects.len() > 12 {
        return Err("effects must contain between 1 and 12 items".into());
    }
    for effect in effects.iter_mut() {
        normalize_signed_effect(effect)?;
    }
    *object_mut(value)? = canonical(map, &["levers", "effects"]);
    Ok(())
}

fn normalize_scale_level(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["scale", "title", "summary", "unit_ids"])?;
    let _ = text(map, "scale", 1, 40)?;
    let _ = label(map, "title")?;
    let _ = text(map, "summary", 1, 280)?;
    unit_refs(map, "unit_ids", 1, 6)?;
    *object_mut(value)? = canonical(map, &["scale", "title", "summary", "unit_ids"]);
    Ok(())
}

fn normalize_scale_ladder_spec(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(map, &["levels"])?;
    let levels = map
        .get_mut("levels")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "levels must be a list".to_string())?;
    if levels.len() < 2 || levels.len() > 5 {
        return Err("levels must contain between 2 and 5 items".into());
    }
    for level in levels.iter_mut() {
        normalize_scale_level(level)?;
    }
    *object_mut(value)? = canonical(map, &["levels"]);
    Ok(())
}

fn normalize_figure(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    check_keys(
        map,
        &[
            "id",
            "type",
            "title",
            "reader_question",
            "caption",
            "unit_ids",
            "process",
            "apparatus",
            "region_map",
            "what_if",
            "scale_ladder",
        ],
    )?;
    let _ = text(map, "id", 1, 40)?;
    let figure_type = enum_field(map, "type", &FIGURE_TYPES, "process")?;
    let _ = text(map, "title", 1, 120)?;
    let _ = text(map, "reader_question", 1, 200)?;
    default_text(map, "caption", "");
    let _ = text(map, "caption", 0, 400)?;
    unit_refs(map, "unit_ids", 1, 12)?;
    for spec in FIGURE_SPECS {
        if map.get(spec).map_or(true, Value::is_null) {
            map.insert(spec.to_string(), Value::Null);
        }
    }
    let present: Vec<&str> = FIGURE_SPECS
        .iter()
        .copied()
        .filter(|spec| map.get(*spec).map_or(false, |value| !value.is_null()))
        .collect();
    if present != [figure_type.as_str()] {
        return Err(
            "Fill exactly the specification that matches the figure type; the others are null".into(),
        );
    }
    let key = figure_type.as_str();
    let spec = map
        .get_mut(key)
        .ok_or_else(|| "Fill exactly the specification that matches the figure type".to_string())?;
    match key {
        "process" => normalize_process_spec(spec)?,
        "apparatus" => normalize_apparatus_spec(spec)?,
        "region_map" => normalize_region_map_spec(spec)?,
        "what_if" => normalize_what_if_spec(spec)?,
        _ => normalize_scale_ladder_spec(spec)?,
    }
    *object_mut(value)? = canonical(
        map,
        &[
            "id",
            "type",
            "title",
            "reader_question",
            "caption",
            "unit_ids",
            "process",
            "apparatus",
            "region_map",
            "what_if",
            "scale_ladder",
        ],
    );
    Ok(())
}

fn normalize_figures_inner(value: &mut Value) -> Result<(), String> {
    let map = object_mut(value)?;
    let figures = map
        .get_mut("figures")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "figures must be a list".to_string())?;
    if figures.len() > 4 {
        return Err("figures has too many items".into());
    }
    for figure in figures.iter_mut() {
        normalize_figure(figure)?;
    }
    Ok(())
}

/// Provider output for the figure stage: only the `figures` list.
pub fn normalize_figure_set(value: &mut Value) -> Result<(), String> {
    strip(value);
    {
        let map = object_mut(value)?;
        check_keys(map, &["figures"])?;
    }
    normalize_figures_inner(value)?;
    let map = object_mut(value)?;
    *object_mut(value)? = canonical(map, &["figures"]);
    Ok(())
}

/// The saved plan adds the schema version after the figures list.
pub fn normalize_figure_plan(value: &mut Value) -> Result<(), String> {
    strip(value);
    {
        let map = object_mut(value)?;
        check_keys(map, &["figures", "schema_version"])?;
        default_text(map, "schema_version", SCHEMA_VERSION);
    }
    normalize_figures_inner(value)?;
    let map = object_mut(value)?;
    *object_mut(value)? = canonical(map, &["figures", "schema_version"]);
    Ok(())
}

/// Every idea a figure cites, at any depth.
pub fn figure_unit_ids(figure: &Value) -> std::collections::HashSet<String> {
    fn visit(value: &Value, found: &mut std::collections::HashSet<String>) {
        match value {
            Value::Object(map) => {
                for (key, item) in map {
                    if key == "unit_ids" {
                        if let Some(items) = item.as_array() {
                            found.extend(
                                items.iter().filter_map(Value::as_str).map(str::to_string),
                            );
                        }
                    } else if key == "unit_id" {
                        if let Some(id) = item.as_str() {
                            found.insert(id.to_string());
                        }
                    } else {
                        visit(item, found);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|item| visit(item, found)),
            _ => {}
        }
    }
    let mut found = std::collections::HashSet::new();
    visit(figure, &mut found);
    found
}

pub fn validate_figures(
    knowledge: &Value,
    plan: &Value,
    allowed_units: Option<&std::collections::HashSet<String>>,
    allowed_relationships: Option<&std::collections::HashSet<String>>,
) -> Result<(), String> {
    use crate::apparatus;
    let units = units_by_id(knowledge);
    let relationships: std::collections::HashMap<String, Value> = list(knowledge, "relationships")
        .iter()
        .filter_map(|relationship| {
            let id = relationship.get("id").and_then(Value::as_str)?.to_string();
            Some((id, relationship.clone()))
        })
        .collect();
    let allowed_units: std::collections::HashSet<String> = match allowed_units {
        Some(allowed) => {
            let known: std::collections::HashSet<String> = units.keys().cloned().collect();
            allowed.intersection(&known).cloned().collect()
        }
        None => units.keys().cloned().collect(),
    };
    let allowed_relationships: std::collections::HashSet<String> = match allowed_relationships {
        Some(allowed) => {
            let known: std::collections::HashSet<String> =
                relationships.keys().cloned().collect();
            allowed.intersection(&known).cloned().collect()
        }
        None => relationships.keys().cloned().collect(),
    };
    let figures = list(plan, "figures");
    let ids: Vec<&str> = figures
        .iter()
        .filter_map(|figure| figure.get("id").and_then(Value::as_str))
        .collect();
    let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
    if unique.len() != ids.len() {
        return Err("Figure IDs must be unique".into());
    }
    for figure in figures {
        let id = figure.get("id").and_then(Value::as_str).unwrap_or_default();
        if !figure_unit_ids(figure).is_subset(&allowed_units) {
            return Err(format!("Figure {id} cites ideas that were not supplied"));
        }
        if let Some(process) = figure.get("process").filter(|value| !value.is_null()) {
            for series in list(process, "series") {
                if series.get("provenance").and_then(Value::as_str) != Some("source") {
                    continue;
                }
                let has_evidence = list(series, "unit_ids").iter().any(|unit_id| {
                    unit_id
                        .as_str()
                        .and_then(|unit_id| units.get(unit_id))
                        .map(|unit| !list(unit, "evidence").is_empty())
                        .unwrap_or(false)
                });
                if !has_evidence {
                    return Err(
                        "A series of source values needs an idea with original evidence".into(),
                    );
                }
            }
        }
        if let Some(apparatus_spec) = figure.get("apparatus").filter(|value| !value.is_null()) {
            let template_id = apparatus_spec
                .get("template")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let Some(template) = apparatus::template(template_id) else {
                return Err(format!("Unknown apparatus template {template_id}"));
            };
            let slots: Vec<&str> = list(apparatus_spec, "parts")
                .iter()
                .filter_map(|part| part.get("slot").and_then(Value::as_str))
                .collect();
            let unique: std::collections::HashSet<&str> = slots.iter().copied().collect();
            if unique.len() != slots.len()
                || !slots.iter().all(|slot| template.slot(slot).is_some())
            {
                return Err(format!(
                    "Apparatus parts must use distinct slots of the {template_id} template"
                ));
            }
            for flow in list(apparatus_spec, "flows") {
                let path_id = flow.get("path").and_then(Value::as_str).unwrap_or_default();
                let kind = flow.get("kind").and_then(Value::as_str).unwrap_or_default();
                let Some(path) = template.path(path_id) else {
                    return Err(format!(
                        "Flow {path_id} must be a {template_id} path drawn with one of its allowed kinds"
                    ));
                };
                if !path.kinds.contains(&kind) {
                    return Err(format!(
                        "Flow {path_id} must be a {template_id} path drawn with one of its allowed kinds"
                    ));
                }
            }
            let paths: Vec<&str> = list(apparatus_spec, "flows")
                .iter()
                .filter_map(|flow| flow.get("path").and_then(Value::as_str))
                .collect();
            let unique: std::collections::HashSet<&str> = paths.iter().copied().collect();
            if unique.len() != paths.len() {
                return Err("Each apparatus path carries one flow".into());
            }
        }
        if let Some(what_if) = figure.get("what_if").filter(|value| !value.is_null()) {
            let mut sources = std::collections::HashSet::new();
            for effect in list(what_if, "effects") {
                let relationship_id = effect
                    .get("relationship_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let relationship = relationships.get(relationship_id);
                let Some(relationship) = relationship else {
                    return Err("What-if effects must use supplied 'causes' relationships".into());
                };
                if !allowed_relationships.contains(relationship_id)
                    || relationship.get("kind").and_then(Value::as_str) != Some("causes")
                {
                    return Err("What-if effects must use supplied 'causes' relationships".into());
                }
                let source = relationship
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let target = relationship
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !allowed_units.contains(source) || !allowed_units.contains(target) {
                    return Err("What-if effects must connect supplied ideas".into());
                }
                sources.insert(source.to_string());
            }
            let effect_ids: Vec<&str> = list(what_if, "effects")
                .iter()
                .filter_map(|effect| effect.get("relationship_id").and_then(Value::as_str))
                .collect();
            let unique: std::collections::HashSet<&str> = effect_ids.iter().copied().collect();
            if unique.len() != effect_ids.len() {
                return Err("Each relationship appears once in a what-if figure".into());
            }
            let levers: std::collections::HashSet<&str> = list(what_if, "levers")
                .iter()
                .filter_map(|lever| lever.get("unit_id").and_then(Value::as_str))
                .collect();
            let source_refs: std::collections::HashSet<&str> =
                sources.iter().map(String::as_str).collect();
            if !levers.is_subset(&source_refs) {
                return Err("Each lever must be the cause of at least one supplied effect".into());
            }
        }
    }
    Ok(())
}

fn grounding_items<'a>(units: &'a [Value], relationships: &'a [Value]) -> Vec<&'a Value> {
    units.iter().chain(relationships.iter()).collect()
}

pub fn validate_grounding(
    source: &Value,
    units: &[Value],
    relationships: &[Value],
) -> Result<(), String> {
    let snippets = array(object(source)?, "snippets")?;
    let mut positions = std::collections::HashMap::new();
    let mut texts = std::collections::HashMap::new();
    for (index, snippet) in snippets.iter().enumerate() {
        let id = snippet.get("id").and_then(Value::as_str).unwrap_or_default();
        positions.insert(id.to_string(), index);
        texts.insert(
            id.to_string(),
            snippet.get("text").and_then(Value::as_str).unwrap_or_default().to_string(),
        );
    }
    for item in grounding_items(units, relationships) {
        let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
        let evidence = item
            .get("evidence")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for entry in evidence {
            let ids = entry
                .get("snippet_ids")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut indices = Vec::new();
            let mut originals = Vec::new();
            for sid in &ids {
                let sid = sid.as_str().unwrap_or_default();
                let Some(position) = positions.get(sid) else {
                    return Err(format!("{id} references missing source snippets"));
                };
                indices.push(*position);
                originals.push(texts.get(sid).cloned().unwrap_or_default());
            }
            if indices.is_empty() {
                return Err(format!("{id} references missing source snippets"));
            }
            for pair in indices.windows(2) {
                if pair[1] != pair[0] + 1 {
                    return Err(format!(
                        "{id} evidence must cite a contiguous source span in original order"
                    ));
                }
            }
            let quote = entry.get("quote").and_then(Value::as_str).unwrap_or_default();
            let original = originals.join(" ");
            if !normalize_quote(&original).contains(&normalize_quote(quote)) {
                return Err(format!("{id} quote is not present in its original source span"));
            }
        }
    }
    Ok(())
}

pub fn validate_bundle(source: &Value, knowledge: &Value, presentation: &Value) -> Result<(), String> {
    let source_id = source.get("source_id").and_then(Value::as_str).unwrap_or_default();
    let knowledge_id = knowledge
        .get("source_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if source_id != knowledge_id {
        return Err("Knowledge belongs to a different source".into());
    }
    let snippets = array(object(source)?, "snippets")?;
    let valid_snippets: std::collections::HashSet<&str> = snippets
        .iter()
        .filter_map(|snippet| snippet.get("id").and_then(Value::as_str))
        .collect();
    let coverage = string_list(object(knowledge)?, "source_coverage", None)?;
    let coverage_set: std::collections::HashSet<&str> = coverage.iter().map(String::as_str).collect();
    if coverage_set != valid_snippets {
        return Err("Knowledge source coverage is incomplete".into());
    }
    let units = array(object(knowledge)?, "units")?;
    let relationships = array(object(knowledge)?, "relationships")?;
    validate_grounding(source, units, relationships)?;
    let conclusion_evidence = knowledge
        .get("main_conclusion_evidence")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let conclusion = json!({"id": "main_conclusion", "evidence": conclusion_evidence});
    validate_grounding(source, &[conclusion], &[])?;
    let unit_ids: std::collections::HashSet<&str> = units
        .iter()
        .filter_map(|unit| unit.get("id").and_then(Value::as_str))
        .collect();
    let rel_ids: std::collections::HashSet<&str> = relationships
        .iter()
        .filter_map(|relationship| relationship.get("id").and_then(Value::as_str))
        .collect();
    let sections = array(object(knowledge)?, "sections")?;
    let section_ids: std::collections::HashSet<&str> = sections
        .iter()
        .filter_map(|section| section.get("id").and_then(Value::as_str))
        .collect();
    let mut covered = std::collections::HashSet::new();
    for section in sections {
        for sid in optional_string_list(section.as_object().unwrap(), "snippet_ids", None)? {
            if !valid_snippets.contains(sid.as_str()) {
                return Err("Section references unknown snippets".into());
            }
            covered.insert(sid);
        }
    }
    if !sections.is_empty() && covered != valid_snippets.iter().map(|id| id.to_string()).collect() {
        return Err("Source sections do not cover the complete transcript".into());
    }
    let visuals = array(object(presentation)?, "visuals")?;
    for visual in visuals {
        let nodes = optional_string_list(visual.as_object().unwrap(), "node_ids", None)?;
        let rels = optional_string_list(visual.as_object().unwrap(), "relationship_ids", None)?;
        let visual_sections = optional_string_list(visual.as_object().unwrap(), "section_ids", None)?;
        if !nodes.iter().all(|id| unit_ids.contains(id.as_str()))
            || !rels.iter().all(|id| rel_ids.contains(id.as_str()))
            || !visual_sections.iter().all(|id| section_ids.contains(id.as_str()))
        {
            return Err("Presentation references unknown knowledge".into());
        }
        let mut unique_nodes = nodes.clone();
        unique_nodes.sort();
        unique_nodes.dedup();
        let mut unique_rels = rels.clone();
        unique_rels.sort();
        unique_rels.dedup();
        if unique_nodes.len() != nodes.len() || unique_rels.len() != rels.len() {
            return Err("Visual references must be unique".into());
        }
        let visual_type = visual.get("type").and_then(Value::as_str).unwrap_or_default();
        if visual_type == "timeline" {
            if visual_sections.is_empty() && sections.is_empty() {
                return Err("Timeline needs source sections".into());
            }
        } else if nodes.is_empty() {
            return Err("A knowledge visual needs at least one node".into());
        }
        let node_set: std::collections::HashSet<&str> = nodes.iter().map(String::as_str).collect();
        for relationship in relationships {
            let id = relationship.get("id").and_then(Value::as_str).unwrap_or_default();
            if rels.iter().any(|value| value == id) {
                let source = relationship.get("source").and_then(Value::as_str).unwrap_or_default();
                let target = relationship.get("target").and_then(Value::as_str).unwrap_or_default();
                if !node_set.contains(source) || !node_set.contains(target) {
                    return Err("Visual relationship endpoints must be displayed in that visual".into());
                }
            }
        }
        if visual_type == "causal_graph" {
            let selected: Vec<&Value> = relationships
                .iter()
                .filter(|relationship| {
                    relationship
                        .get("id")
                        .and_then(Value::as_str)
                        .map(|id| rels.iter().any(|value| value == id))
                        .unwrap_or(false)
                })
                .collect();
            if selected.is_empty()
                || selected.iter().any(|relationship| {
                    relationship.get("kind").and_then(Value::as_str) != Some("causes")
                        || !matches!(
                            relationship.get("status").and_then(Value::as_str),
                            Some("source") | Some("inference")
                        )
                })
            {
                return Err("Causal graph requires explicitly grounded or labelled inferred causes".into());
            }
        }
    }
    let mut ids: Vec<&str> = Vec::new();
    for visual in visuals {
        ids.push(visual.get("id").and_then(Value::as_str).unwrap_or_default());
    }
    let mut unique_ids = ids.clone();
    unique_ids.sort();
    unique_ids.dedup();
    if unique_ids.len() != ids.len() {
        return Err("Duplicate visual IDs".into());
    }
    let order = string_list(object(presentation)?, "reading_order", None)?;
    if !order.is_empty() {
        let order_set: std::collections::HashSet<&str> = order.iter().map(String::as_str).collect();
        if order.len() != ids.len() || order_set != ids.iter().copied().collect() {
            return Err("Reading order must contain each visual exactly once".into());
        }
    }
    Ok(())
}

pub fn semantic_snippet(snippet: &Value) -> Value {
    let mut record = Map::new();
    record.insert("id".into(), snippet.get("id").cloned().unwrap_or(Value::Null));
    record.insert("text".into(), snippet.get("text").cloned().unwrap_or(Value::Null));
    if let Some(speaker) = snippet.get("speaker").and_then(Value::as_str) {
        if !speaker.is_empty() {
            record.insert("speaker".into(), json!(speaker));
        }
    }
    Value::Object(record)
}

fn source_ids(body: &Value) -> std::collections::HashSet<String> {
    let mut ids = std::collections::HashSet::new();
    let passages = body
        .get("snippets")
        .or_else(|| body.get("original_passages"))
        .and_then(Value::as_array);
    if let Some(passages) = passages {
        for passage in passages {
            if let Some(id) = passage.get("id").and_then(Value::as_str) {
                ids.insert(id.to_string());
            }
        }
    }
    ids
}

pub fn constrain_source_ids(schema: &mut Value, body: &Value) -> std::collections::HashSet<String> {
    let ids = source_ids(body);
    if ids.is_empty() || !ids.iter().all(|id| is_number_text(id)) {
        return ids;
    }
    let family = |id: &String| {
        let bytes = id.as_bytes();
        let base = bytes.len() == 7
            && bytes[0] == b's'
            && bytes[1..].iter().all(u8::is_ascii_digit);
        let paged = bytes.len() == 12
            && base_prefix(bytes)
            && bytes[7] == b'.'
            && bytes[8] == b'p'
            && bytes[9..].iter().all(u8::is_ascii_digit);
        base || paged
    };
    let pattern = if ids.iter().all(family) {
        r"s[0-9]{6}(?:\.p[0-9]{3})?"
    } else {
        r"[A-Za-z0-9_.:-]+"
    };
    let defs = schema.get_mut("$defs").and_then(Value::as_object_mut);
    if let Some(defs) = defs {
        for name in ["Evidence", "SourceSection"] {
            if let Some(properties) = defs
                .get_mut(name)
                .and_then(|value| value.get_mut("properties"))
                .and_then(Value::as_object_mut)
            {
                if let Some(items) = properties
                    .get_mut("snippet_ids")
                    .and_then(|value| value.get_mut("items"))
                    .and_then(Value::as_object_mut)
                {
                    items.insert("pattern".into(), json!(format!("^{pattern}$")));
                }
                if let Some(range) = properties.get_mut("range_end").and_then(Value::as_object_mut) {
                    range.insert("pattern".into(), json!(format!("^(?:{pattern})?$")));
                }
            }
        }
    }
    ids
}

fn base_prefix(bytes: &[u8]) -> bool {
    bytes.len() >= 7
        && bytes[0] == b's'
        && bytes[1..7].iter().all(u8::is_ascii_digit)
}

pub fn invalid_source_ids(data: &Value, known: &std::collections::HashSet<String>) -> Vec<String> {
    fn visit(value: &Value, known: &std::collections::HashSet<String>, errors: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::Array(ids)) = map.get("snippet_ids") {
                    for id in ids {
                        if let Some(id) = id.as_str() {
                            if !known.contains(id) && !errors.iter().any(|value| value == id) {
                                errors.push(id.to_string());
                            }
                        }
                    }
                }
                for child in map.values() {
                    visit(child, known, errors);
                }
            }
            Value::Array(items) => {
                for child in items {
                    visit(child, known, errors);
                }
            }
            _ => {}
        }
    }
    let mut errors = Vec::new();
    if !known.is_empty() {
        visit(data, known, &mut errors);
    }
    errors.truncate(6);
    errors
}

pub fn quote_mismatch_feedback(result: &Value, body: &Value) -> Vec<Value> {
    let passages = body
        .get("snippets")
        .or_else(|| body.get("original_passages"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut originals = std::collections::HashMap::new();
    for passage in passages {
        if let (Some(id), Some(text)) = (
            passage.get("id").and_then(Value::as_str),
            passage.get("text").and_then(Value::as_str),
        ) {
            originals.insert(id.to_string(), text.to_string());
        }
    }
    let mut problems = Vec::new();
    let units = result.get("units").and_then(Value::as_array).cloned().unwrap_or_default();
    let relationships = result
        .get("relationships")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for item in units.iter().chain(relationships.iter()) {
        let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
        let evidence = item.get("evidence").and_then(Value::as_array).cloned().unwrap_or_default();
        for entry in evidence {
            let ids: Vec<String> = entry
                .get("snippet_ids")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if !ids.iter().all(|sid| originals.contains_key(sid)) {
                continue;
            }
            let original = ids
                .iter()
                .map(|sid| originals.get(sid).cloned().unwrap_or_default())
                .collect::<Vec<_>>()
                .join(" ");
            let quote = entry.get("quote").and_then(Value::as_str).unwrap_or_default();
            if !normalize_quote(&original).contains(&normalize_quote(quote)) {
                let short_quote: String = quote.chars().take(400).collect();
                let short_original: String = original.chars().take(2500).collect();
                problems.push(json!({
                    "item_id": id,
                    "source_ids": ids,
                    "rejected_quote": short_quote,
                    "exact_source_words": short_original,
                }));
            }
            if problems.len() == 3 {
                return problems;
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn transcript() -> Value {
        json!({
            "source_id": "test",
            "title": "Test",
            "language": "en",
            "snippets": [
                {"id": "s000001", "text": "The bean loses moisture.", "start": 0, "end": 2.0},
                {"id": "s000002", "text": "Cracks appear at 196 C.", "start": 2.0, "end": 4.0}
            ]
        })
    }

    #[test]
    fn fills_transcript_defaults_and_hash() {
        let mut value = transcript();
        normalize_transcript(&mut value).unwrap();
        assert_eq!(value["snippets"][0]["timing_basis"], "unknown");
        assert_eq!(value["snippets"][0]["start"], 0.0);
        assert_eq!(value["content_hash"].as_str().unwrap().len(), 64);
        let mut again = value.clone();
        normalize_transcript(&mut again).unwrap();
        assert_eq!(value["content_hash"], again["content_hash"]);
    }

    /// A saved source read back from disk keeps its hash (T5: real captions carry
    /// times such as 11.440000000000001 that must survive a JSON round trip).
    #[test]
    fn a_saved_transcript_keeps_its_hash_when_read_back() {
        let mut value = transcript();
        value["snippets"][0]["start"] = json!(11.440000000000001_f64);
        value["snippets"][0]["end"] = json!(20.759999999999998_f64);
        normalize_transcript(&mut value).unwrap();
        let mut read_back: Value = serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
        assert_eq!(read_back["snippets"][0]["start"], value["snippets"][0]["start"]);
        normalize_transcript(&mut read_back).unwrap();
        assert_eq!(read_back["content_hash"], value["content_hash"]);
    }

    #[test]
    fn rejects_uncontiguous_evidence() {
        let mut source = transcript();
        normalize_transcript(&mut source).unwrap();
        let unit = json!({
            "id": "u1",
            "title": "Moisture",
            "summary": "Beans dry.",
            "evidence": [{"snippet_ids": ["s000001", "s000002"], "quote": "The bean loses moisture. Cracks appear at 196 C."}]
        });
        validate_grounding(&source, &[unit.clone()], &[]).unwrap();
        let broken = json!({
            "id": "u2",
            "title": "Moisture",
            "summary": "Beans dry.",
            "evidence": [{"snippet_ids": ["s000001", "s000001"], "quote": "The bean loses moisture."}]
        });
        assert!(validate_grounding(&source, &[broken], &[]).is_err());
    }

    #[test]
    fn rejects_ungrounded_source_claims() {
        let mut unit = json!({"id": "u1", "title": "T", "summary": "S"});
        assert!(normalize_unit(&mut unit).is_err());
    }

    #[test]
    fn checks_presentation_references() {
        let mut source = transcript();
        normalize_transcript(&mut source).unwrap();
        let mut knowledge = json!({
            "source_id": "test",
            "language": "en",
            "main_question": "Q?",
            "main_conclusion": "A.",
            "overview_ids": ["u1"],
            "units": [{
                "id": "u1",
                "title": "Moisture",
                "summary": "Beans dry.",
                "evidence": [{"snippet_ids": ["s000001"], "quote": "The bean loses moisture."}]
            }],
            "source_coverage": ["s000001", "s000002"]
        });
        normalize_knowledge(&mut knowledge).unwrap();
        let mut presentation = json!({
            "visuals": [{"id": "v1", "type": "concept_map", "title": "Map", "reader_question": "Q?", "rationale": "R", "node_ids": ["u1"]}]
        });
        normalize_presentation(&mut presentation).unwrap();
        validate_bundle(&source, &knowledge, &presentation).unwrap();
    }

    #[test]
    fn keeps_extracted_section_ranges() {
        let mut extraction = json!({
            "units": [],
            "relationships": [],
            "sections": [{
                "id": "sec1", "title": "T", "snippet_ids": ["s000001"],
                "range_end": "s000002", "unit_ids": [],
                "role": "substantive", "depth": "basic"
            }],
            "limitations": [],
        });
        normalize_extraction(&mut extraction).unwrap();
        let section = extraction["sections"][0].as_object().unwrap();
        assert_eq!(section["range_end"], "s000002");
        assert_eq!(section.keys().last().unwrap(), "range_end");
    }

    fn points_slide(title: &str, unit_ids: Value) -> Value {
        json!({"layout": "points", "title": title, "points": ["A"], "unit_ids": unit_ids})
    }

    fn saved_plan(slides: Vec<Value>) -> Value {
        json!({"title": "T", "objectives": ["a", "b"], "takeaways": ["c", "d"],
               "parts": [{"chapter_id": "overview", "slides": slides}]})
    }

    /// AC-S6, SE-D5: a saved part holds up to twelve slides after editing; the AI's first draft
    /// still holds six.
    #[test]
    fn a_saved_part_holds_twelve_slides_and_a_draft_part_six() {
        let slides = |count: usize| (0..count).map(|n| points_slide(&format!("S{n}"), json!(["u"]))).collect::<Vec<_>>();
        normalize_lecture_plan(&mut saved_plan(slides(12))).unwrap();
        assert!(normalize_lecture_plan(&mut saved_plan(slides(13))).is_err());
        let mut draft = json!({"parts": [{"chapter_id": "c", "slides": slides(7)}]});
        assert!(normalize_lecture_parts(&mut draft).is_err());
        let mut draft = json!({"parts": [{"chapter_id": "c", "slides": slides(6)}]});
        normalize_lecture_parts(&mut draft).unwrap();
    }

    /// AC-S5, AC-S6: a slide the presenter added may cite no idea and keeps its edit-only marks;
    /// any other slide still cites one, and the AI's first draft cannot claim to be added.
    #[test]
    fn only_an_added_slide_may_cite_no_idea() {
        let mut added = points_slide("Mine", json!([]));
        added["added"] = json!(true);
        added["placeholders"] = json!(["title"]);
        let mut plan = saved_plan(vec![added.clone()]);
        normalize_lecture_plan(&mut plan).unwrap();
        let slide = &plan["parts"][0]["slides"][0];
        assert_eq!((slide["added"].as_bool(), slide["placeholders"].clone()), (Some(true), json!(["title"])));
        assert!(normalize_lecture_plan(&mut saved_plan(vec![points_slide("Plain", json!([]))])).is_err());
        let mut draft = json!({"parts": [{"chapter_id": "c", "slides": [added]}]});
        assert!(normalize_lecture_parts(&mut draft).is_err(), "the first draft cannot mark a slide added");
        let mut slides = json!({"slides": [points_slide("From content", json!([]))]});
        normalize_added_slides(&mut slides).unwrap();
        assert_eq!(slides["slides"][0]["added"], true);
    }

    /// AC-S6: figures on an added stats slide come from the presenter's content or its cited ideas.
    #[test]
    fn an_added_stats_figure_comes_from_the_content_or_the_cited_ideas() {
        let units = std::collections::HashMap::from([("u".to_string(), json!({"id": "u", "title": "Yield", "summary": "18% loss", "explanation": "", "evidence": []}))]);
        let slide = json!({"layout": "stats", "unit_ids": ["u"], "entries": [{"label": "18%", "text": "loss"}, {"label": "9 bar", "text": "pressure"}]});
        assert!(check_added_stats(&slide, &units, "Brew at 9 bar.").is_ok());
        assert!(check_added_stats(&slide, &units, "No figures here.").is_err());
    }
}
