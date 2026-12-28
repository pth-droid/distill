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
            crate::screen::SCREEN_TRACK,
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
    // The screen track (video-analysis F1) is a field of its own. It is not in
    // the caption sequence and not in the content hash, and a source without
    // screen snippets is written without the field, as before.
    let screen = match map.remove(crate::screen::SCREEN_TRACK) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(track)) => track,
        Some(_) => return Err("screen_snippets must be a list".into()),
    };
    let mut screen_track: Vec<Value> = Vec::new();
    for mut snippet in screen {
        crate::screen::normalize_screen_snippet(&mut snippet)?;
        let id = snippet.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        if ids.contains(&id) {
            return Err("A screen snippet ID is also a caption snippet ID".into());
        }
        if screen_track.iter().any(|other| other.get("id").and_then(Value::as_str) == Some(id.as_str())) {
            return Err("Duplicate screen snippet IDs".into());
        }
        screen_track.push(snippet);
    }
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
    if !screen_track.is_empty() {
        object_mut(value)?.insert(crate::screen::SCREEN_TRACK.into(), Value::Array(screen_track));
    }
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
            crate::screen_additions::ADDITIONS_FIELD,
            crate::document_digest::FIELD,
        ],
    )?;
    // The screen pass (video-analysis F4) may add one field at the end. It exists only when it holds
    // additions, so a piece without any has the bytes it always had.
    let mut screen_additions = map.shift_remove(crate::screen_additions::ADDITIONS_FIELD);
    if let Some(additions) = screen_additions.as_mut() {
        if !crate::screen_additions::normalize_stored(additions)? {
            screen_additions = None;
        }
    }
    // The digest of a document (paper-profile T7) is such a field too.
    let mut digest = map.shift_remove(crate::document_digest::FIELD);
    if let Some(stored) = digest.as_ref() {
        if !crate::document_digest::normalize_stored(stored)? {
            digest = None;
        }
    }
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
    if let Some(additions) = screen_additions {
        object_mut(value)?.insert(crate::screen_additions::ADDITIONS_FIELD.into(), additions);
    }
    if let Some(digest) = digest {
        object_mut(value)?.insert(crate::document_digest::FIELD.into(), digest);
    }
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

/// The layouts of a saved slide. The last one, `picture` (a picture beside the points, change
/// `ai-illustrations`), is never written by a model: only the ten before it are offered in a schema or a
/// prompt, and only a saved slide may name it (`layouts_for`).
const LECTURE_LAYOUTS: [&str; 11] = [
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
    PICTURE_LAYOUT,
];

/// The name of the layout that shows a picture beside the points of a slide.
pub const PICTURE_LAYOUT: &str = "picture";
/// The most points a picture slide holds: the picture takes half of the slide.
pub const PICTURE_POINTS: usize = 4;

/// The grammar of the id of a picture of a deck: `pic-` and one to nine digits. The id is the only thing a
/// slide keeps of a picture, and it is also the stem of the file names, so nothing else may pass.
pub fn is_picture_id(id: &str) -> bool {
    match id.strip_prefix("pic-") {
        Some(digits) => (1..=9).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit()),
        None => false,
    }
}

/// The ids of the pictures a lecture plan names, each once, in deck order. A key that is not a well
/// formed id names no file and is left out.
pub fn lecture_picture_ids(lecture: &Value) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut ids = Vec::new();
    for part in lecture.get("parts").and_then(Value::as_array).into_iter().flatten() {
        for slide in part.get("slides").and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = slide.get("picture").and_then(Value::as_str) {
                if is_picture_id(id) && seen.insert(id.to_string()) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids
}

/// The layouts a slide may have, by who wrote it: a model's first draft and the slides it writes in edit
/// mode have the first ten, a saved slide has all.
fn layouts_for(from: SlideFrom) -> &'static [&'static str] {
    if from == SlideFrom::Saved {
        &LECTURE_LAYOUTS
    } else {
        &LECTURE_LAYOUTS[..LECTURE_LAYOUTS.len() - 1]
    }
}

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
    if points.is_empty() || points.len() > MOST_COLUMN_POINTS {
        return Err("points must contain between 1 and 5 items".into());
    }
    slide_texts(points, "points", Some(MOST_COLUMN_POINTS))?;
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

/// The most blocks a list of a deck holds.
pub const MOST_OBJECTIVES: usize = 5;
pub const MOST_TAKEAWAYS: usize = 6;
pub const MOST_POINTS: usize = 6;
pub const MOST_COLUMN_POINTS: usize = 5;
pub const MOST_COLUMN_SLIDE_POINTS: usize = 12;

/// The parts of a slide a person may move off its layout place in edit mode (change `editor-finishing`, M1). The blocks a
/// layout joins by arrows, lines or a shared shape are in one of them, so they move together.
pub const MOVED_PARTS: [&str; 8] = ["title", "list", "lead", "meta", "parts", "quote", "picture", "figure"];

/// The name of a drawn layout and variant, such as `bullets-2`; empty for a figure, which has none.
pub fn is_drawn_name(name: &str) -> bool {
    name.len() <= 40 && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// The offsets of a slide's moved parts, in pixels of the 1280x720 canvas, in their saved form: the layout they were
/// moved on, then each moved part. None when no part is off its place.
fn moved_parts(value: Option<&Value>) -> Result<Option<Value>, String> {
    let map = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Object(map)) => map,
        Some(_) => return Err("offsets must name the moved parts of a slide".into()),
    };
    if map.keys().any(|key| key != "on" && !MOVED_PARTS.contains(&key.as_str())) {
        return Err("offsets names a part that no slide has".into());
    }
    let mut moved = Map::new();
    for part in MOVED_PARTS {
        let Some(by) = map.get(part) else { continue };
        let by: Vec<i64> = by.as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        if by.len() != 2 || map[part].as_array().map(Vec::len) != Some(2) || by[0].abs() > 1280 || by[1].abs() > 720 {
            return Err("an offset must be two whole numbers inside the slide".into());
        }
        if by != [0, 0] {
            moved.insert(part.into(), json!(by));
        }
    }
    if moved.is_empty() {
        return Ok(None);
    }
    let on = map.get("on").and_then(Value::as_str).filter(|on| is_drawn_name(on));
    let mut saved = Map::new();
    saved.insert("on".into(), json!(on.ok_or("offsets must name the layout they were made on")?));
    saved.extend(moved);
    Ok(Some(Value::Object(saved)))
}

/// A slide of the deck that is not in the plan's parts, such as the summary or a figure.
pub fn is_frame_name(name: &str) -> bool {
    let (kind, number) = name.split_once('-').map_or((name, None), |(kind, number)| (kind, Some(number)));
    let counted = number.is_none_or(|number| (1..=2).contains(&number.len()) && number.bytes().all(|byte| byte.is_ascii_digit()));
    counted && match kind {
        "part" => number.is_some(),
        "title" | "objectives" | "question" | "agenda" | "figure" | "recap" | "limits" => true,
        _ => false,
    }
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
    // The picture of a slide is a saved key: the app puts it there, a model never writes it.
    if from == SlideFrom::Saved {
        keys.extend(["picture", "offsets", "ai_texts"]);
    }
    check_keys(map, &keys)?;
    let offsets = moved_parts(map.get("offsets"))?;
    let layout = enum_field(map, "layout", layouts_for(from), "points")?;
    let picture = match map.get("picture") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) if is_picture_id(id) => Some(id.clone()),
        Some(_) => return Err("picture must be the id of a picture".into()),
    };
    if (layout == PICTURE_LAYOUT) != picture.is_some() {
        return Err("A picture slide holds a picture, and no other slide does".into());
    }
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
    // And the texts the AI rewrote that no person has typed over or accepted yet (change `editor-finishing`, M3).
    let written = map.get("ai_texts").and_then(Value::as_array).cloned().unwrap_or_default();
    if !written.iter().all(|place| place.as_str().is_some_and(|place| !place.is_empty() && place.len() <= 80)) {
        return Err("ai_texts must contain slide places".into());
    }
    let points = array(map, "points")?;
    slide_texts(points, "points", Some(MOST_POINTS))?;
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
                if total > MOST_COLUMN_SLIDE_POINTS {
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
        PICTURE_LAYOUT => {
            if columns_len > 0 || entries_len > 0 || points_len == 0 || points_len > PICTURE_POINTS {
                return Err(format!(
                    "A picture slide needs one to {PICTURE_POINTS} points and no columns or entries"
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
    // Last, and only on a slide that has a picture, so every other slide saves as it always did.
    if let Some(id) = picture {
        rebuilt.insert("picture".into(), json!(id));
    }
    if let Some(offsets) = offsets {
        rebuilt.insert("offsets".into(), offsets);
    }
    if !written.is_empty() {
        rebuilt.insert("ai_texts".into(), Value::Array(written));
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
            "placeholders",
            "offsets",
            "ai_texts",
        ],
    )?;
    // The objectives and takeaways that still hold a placeholder. Edit-only, as a slide's own placeholders.
    let mut held = Vec::new();
    for place in map.get("placeholders").and_then(Value::as_array).into_iter().flatten() {
        match place.as_str().and_then(|place| place.split_once('.')) {
            Some(("objectives" | "takeaways", index)) if index.len() == 1 && index.bytes().all(|byte| byte.is_ascii_digit()) => held.push(place.clone()),
            _ => return Err("placeholders must contain objectives and takeaways".into()),
        }
    }
    // The deck's own texts and part titles that the AI rewrote and no person has typed over or accepted. Edit-only too.
    let written = map.get("ai_texts").and_then(Value::as_array).cloned().unwrap_or_default();
    let own = |place: &str| place == "title" || ["objectives.", "takeaways.", "chapters."].iter().any(|list| place.starts_with(list));
    if !written.iter().all(|place| place.as_str().is_some_and(|place| place.len() <= 80 && own(place))) {
        return Err("ai_texts must contain places of the deck".into());
    }
    // The moved parts of the slides that are not in the parts, by the slide's name. Edit-only, as a slide's own offsets.
    let mut frames = Map::new();
    for (name, offsets) in map.get("offsets").and_then(Value::as_object).into_iter().flatten() {
        if !is_frame_name(name) {
            return Err("offsets names a slide that no deck has".into());
        }
        if let Some(offsets) = moved_parts(Some(offsets))? {
            frames.insert(name.clone(), offsets);
        }
    }
    let _ = text(map, "title", 1, 160)?;
    let objectives = array(map, "objectives")?;
    if objectives.len() < 2 || objectives.len() > MOST_OBJECTIVES {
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
    if takeaways.len() < 2 || takeaways.len() > MOST_TAKEAWAYS {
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
    let mut rebuilt = canonical(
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
    if !held.is_empty() {
        rebuilt.insert("placeholders".into(), Value::Array(held));
    }
    if !frames.is_empty() {
        rebuilt.insert("offsets".into(), Value::Object(frames));
    }
    if !written.is_empty() {
        rebuilt.insert("ai_texts".into(), Value::Array(written));
    }
    *map = rebuilt;
    Ok(())
}

pub fn normalize_lecture_frame(value: &mut Value) -> Result<(), String> {
    strip(value);
    let map = object_mut(value)?;
    check_keys(map, &["title", "objectives", "takeaways"])?;
    let _ = text(map, "title", 1, 160)?;
    let objectives = array(map, "objectives")?;
    if objectives.len() < 2 || objectives.len() > MOST_OBJECTIVES {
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
    if takeaways.len() < 2 || takeaways.len() > MOST_TAKEAWAYS {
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

/// Digit runs with an optional decimal point or comma. Offsets keep the
/// surrounding text available when a chart must also check sign and unit.
fn number_spans(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bytes = text.as_bytes();
    let mut end = 0;
    std::iter::from_fn(move || {
        let start = end + bytes[end..].iter().position(u8::is_ascii_digit)?;
        end = start + 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if end + 1 < bytes.len()
            && matches!(bytes[end], b'.' | b',')
            && bytes[end + 1].is_ascii_digit()
        {
            end += 2;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
        }
        Some((start, end))
    })
}

/// Numbers as written, with a decimal comma read as a point, so 1,15 and 1.15 match.
pub fn stated_numbers(text: &str) -> std::collections::HashSet<String> {
    number_spans(text)
        .map(|(start, end)| text[start..end].replace(',', "."))
        .collect()
}

fn idea_number_texts(unit: &Value) -> impl Iterator<Item = &str> {
    unit["title"].as_str().into_iter().chain(idea_number_details(unit))
}

fn idea_number_details(unit: &Value) -> impl Iterator<Item = &str> {
    ["summary", "explanation"]
        .into_iter()
        .filter_map(|key| unit.get(key).and_then(Value::as_str))
        .chain(list(unit, "evidence").iter().filter_map(|item| item["quote"].as_str()))
}

/// Screen figure candidates. The chart validator still checks the exact value
/// and its unit against the cited idea before a chart can be stored.
pub fn idea_states_number(unit: &Value) -> bool {
    if idea_number_details(unit).any(|text| !stated_numbers(text).is_empty()) {
        return true;
    }
    let mut title = unit["title"].as_str().unwrap_or_default().trim();
    if let Some((0, end)) = number_spans(title).next() {
        if let Some(rest) = title[end..].strip_prefix(['.', ')', ':']).filter(|rest| {
            rest.starts_with(char::is_whitespace)
        }) {
            title = rest.trim_start();
        }
    }
    let years = ["FY ", "Year ", "Năm "].into_iter()
        .find_map(|prefix| title.strip_prefix(prefix)).unwrap_or(title);
    let year_heading = years.split([' ', '/', '-', '–', '—'])
        .filter(|token| !token.is_empty())
        .all(|token| token.len() == 4 && token.parse::<u16>().is_ok_and(|year| (1900..=2099).contains(&year)));
    !year_heading && !stated_numbers(title).is_empty()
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
    stated.extend(
        strings(slide, "unit_ids")
            .iter()
            .filter_map(|id| units.get(id))
            .flat_map(idea_number_texts)
            .flat_map(stated_numbers),
    );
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

/// The part that opens a deck with its short version: the answer, then the key ideas with their evidence. It holds
/// slides as every part does, so they are edited, moved and asked about the same way, but it belongs to no chapter.
/// Only the first part of a deck can be one. A deck made before this part existed has none.
pub const SUMMARY_PART: &str = "summary";

pub fn has_summary(lecture: &Value) -> bool {
    list(lecture, "parts")
        .first()
        .is_some_and(|part| part.get("chapter_id").and_then(Value::as_str) == Some(SUMMARY_PART))
}

pub fn validate_lecture(knowledge: &Value, lecture: &Value) -> Result<(), String> {
    let units = units_by_id(knowledge);
    let mut chapters: std::collections::HashSet<String> = list(knowledge, "chapters")
        .iter()
        .filter_map(|chapter| chapter.get("id").and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    chapters.insert("overview".into());
    let summary = has_summary(lecture);
    for (index, part) in list(lecture, "parts").iter().enumerate() {
        if !(summary && index == 0) && !chapters.contains(part.get("chapter_id").and_then(Value::as_str).unwrap_or_default()) {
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

const FIGURE_TYPES: [&str; 6] = ["process", "apparatus", "region_map", "what_if", "scale_ladder", "chart"];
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

fn chart_value_text(text: &str) -> Option<f64> {
    text.replace(',', ".").replace('−', "-").parse().ok()
}

/// A chart value's display text, without its unit, means the value (C5f).
/// A text that is one number (with an optional sign) is read like the ideas'
/// numbers, by the piece's style (D9); any other text keeps the plain
/// reading used before, so a text accepted before stays accepted under
/// `NumberStyle::Either`.
fn chart_value_text_matches(display: &str, unit: &str, value: f64, style: NumberStyle) -> bool {
    let text = text_without_unit(display, unit);
    let digits = text.strip_prefix(['-', '−', '+']).unwrap_or(text);
    let mut spans = chart_number_spans(digits);
    match (spans.next(), spans.next()) {
        (Some((0, end)), None) if end == digits.len() => chart_number_values(text, style).contains(&value),
        _ => chart_value_text(text) == Some(value),
    }
}

fn text_without_unit<'a>(text: &'a str, unit: &str) -> &'a str {
    text.strip_suffix(unit).or_else(|| text.strip_prefix(unit)).unwrap_or(text).trim()
}

/// A shape error of a chart figure with the stable code of the rule that
/// fired (C5e). The message is today's error text; the rule is one of
/// `CHART_DROP_RULES` and never holds source or model text.
struct ShapeError {
    rule: &'static str,
    message: String,
}

/// Name the rule at the call site of a generic check.
fn rule(rule: &'static str) -> impl FnOnce(String) -> ShapeError {
    move |message| ShapeError { rule, message }
}

fn shape(rule: &'static str, message: &str) -> ShapeError {
    ShapeError { rule, message: message.to_string() }
}

fn normalize_chart_spec(value: &mut Value) -> Result<(), ShapeError> {
    let map = object(value).map_err(rule("chart_keys"))?;
    check_keys(map, &["form", "axis", "finding", "unit", "categories", "series", "highlight", "note", "first_form", "form_reason"])
        .map_err(rule("chart_keys"))?;
    let form = text(map, "form", 1, 32).map_err(rule("unknown_form"))?;
    if !crate::chart_map::forms().contains_key(&form) {
        return Err(shape("unknown_form", "Unknown chart form"));
    }
    let first_form = optional_text(map, "first_form").map_err(rule("supplied_app_field"))?;
    // The form selection reads a stored first form; check it here so that
    // selection can only fail because no form fits.
    if first_form.as_ref().is_some_and(|first| !crate::chart_map::forms().contains_key(first)) {
        return Err(shape("unknown_form", "Unknown chart form"));
    }
    let scatter_input = first_form.as_deref().unwrap_or(&form) == "scatter";
    let axis = optional_text(map, "axis").map_err(rule("unknown_axis"))?.unwrap_or_else(|| "names".into());
    if !matches!(axis.as_str(), "names" | "time" | "steps") {
        return Err(shape("unknown_axis", "Unknown chart axis"));
    }
    text(map, "finding", 1, 120).map_err(rule("finding_length"))?;
    let unit = text(map, "unit", 0, 16).map_err(rule("unit_length"))?;
    for (key, max, code) in [("highlight", 80, "highlight_length"), ("note", 280, "note_length")] {
        if let Some(value) = optional_text(map, key).map_err(rule(code))? {
            if value.chars().count() > max {
                return Err(ShapeError { rule: code, message: format!("{key} is too long") });
            }
        }
    }
    let categories = string_list(map, "categories", Some(12)).map_err(rule("categories"))?;
    let distinct: std::collections::HashSet<_> = categories.iter().collect();
    if categories.is_empty() || distinct.len() != categories.len()
        || categories.iter().any(|category| category.is_empty() || category.chars().count() > 80)
    {
        return Err(shape("categories", "A chart needs distinct, named categories within its form's limits"));
    }
    let series = array(map, "series").map_err(rule("series_count"))?;
    if !(1..=4).contains(&series.len()) {
        return Err(shape("series_count", "A chart needs one to four series"));
    }
    if categories.len() * series.len() < 3 && form != "before_and_after" {
        return Err(shape("too_few_values", "A chart needs three values, or two for before and after"));
    }
    let mut names = std::collections::HashSet::new();
    for item in series {
        let item = object(item).map_err(rule("series_keys"))?;
        check_keys(item, &["label", "values", "unit"]).map_err(rule("series_keys"))?;
        let own_unit = optional_text(item, "unit").map_err(rule("series_unit_length"))?;
        // A series unit is for scatter. On any other form an empty unit or
        // the chart's own unit says nothing new; it is removed below.
        if !scatter_input && own_unit.as_deref().is_some_and(|own| !own.trim().is_empty() && own.trim() != unit) {
            return Err(shape("series_unit_differs", "A series unit other than the chart unit is for scatter only"));
        }
        let series_unit = if scatter_input { own_unit.unwrap_or_else(|| unit.clone()) } else { unit.clone() };
        if series_unit.chars().count() > 16 {
            return Err(shape("series_unit_length", "Series unit is too long"));
        }
        if !names.insert(label(item, "label").map_err(rule("series_labels"))?) {
            return Err(shape("series_labels", "Chart series labels must be distinct"));
        }
        let values = array(item, "values").map_err(rule("values_per_category"))?;
        if values.len() != categories.len() {
            return Err(shape("values_per_category", "A chart needs one value per category in each series"));
        }
        for mark in values {
            let mark = object(mark).map_err(rule("value_keys"))?;
            check_keys(mark, &["value", "text", "origin", "unit_ids"]).map_err(rule("value_keys"))?;
            let value = number(mark, "value").map_err(rule("value_number"))?;
            match mark.get("origin").and_then(Value::as_str) {
                Some("source" | "illustrative") => {}
                _ => return Err(shape("value_origin", "A chart value must be source or illustrative")),
            }
            unit_refs(mark, "unit_ids", 1, 6).map_err(rule("value_unit_ids"))?;
            if let Some(display) = optional_text(mark, "text").map_err(rule("value_text"))?.filter(|display| !display.is_empty()) {
                // The language is not known here: either reading of "41.200"
                // passes, and `check_chart` reads it by the piece's language.
                if display.chars().count() > 40
                    || !chart_value_text_matches(&display, &series_unit, value, NumberStyle::Either)
                {
                    return Err(shape("value_text", CHART_VALUE_TEXT_RULE));
                }
            }
        }
    }
    if let Some(highlight) = optional_text(map, "highlight").map_err(rule("highlight_length"))?.filter(|value| !value.is_empty()) {
        if !distinct.contains(&highlight) && !names.contains(&highlight) {
            return Err(shape("highlight_unknown", "A chart highlight must name a category or series"));
        }
    }
    value["axis"] = json!(axis);
    if !scatter_input {
        for item in value["series"].as_array_mut().into_iter().flatten() {
            if let Some(item) = item.as_object_mut() {
                item.shift_remove("unit");
            }
        }
    }
    // The form and any first form are known forms here, so the selection
    // fails only when no form fits.
    crate::chart_map::select(value).map_err(rule("no_form_fits"))
}

#[path = "models/chart_lists.rs"]
mod chart_lists;

/// How an idea writes a lone separator before three digits, as in "41.200".
#[derive(Clone, Copy, Debug, PartialEq)]
enum NumberStyle {
    /// "." groups thousands and "," marks decimals.
    Vietnamese,
    /// "," groups thousands and "." marks decimals.
    English,
    /// The language is not known, so either reading is accepted.
    Either,
}

fn number_style(knowledge: &Value) -> NumberStyle {
    match knowledge.get("language").and_then(Value::as_str) {
        Some("vi") => NumberStyle::Vietnamese,
        Some("en") => NumberStyle::English,
        _ => NumberStyle::Either,
    }
}

/// Closed list of unit spellings that mean exactly the same unit. A spelling
/// with a scale word (nghìn, triệu, tỷ, thousand, million, k, M) is never
/// listed: it changes the value. The model cannot add to this list.
const CHART_UNIT_SPELLINGS: &[&[&str]] = &[
    &["%", "phần trăm", "percent", "per cent"],
    &["kg", "kilogram", "kilograms", "ki-lô-gam"],
];

/// Scale words that turn "12" into a different value, so a bare or currency
/// value never matches a number followed by one of them.
const CHART_NUMBER_MULTIPLIERS: &[&str] = &[
    "nghìn", "ngàn", "triệu", "tỷ", "tỉ", "thousand", "million", "billion", "trillion", "bn", "k", "K", "M",
];

fn chart_word_ends(rest: &str) -> bool {
    !rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '/' | '_' | '%'))
}

fn chart_multiplier_follows(after: &str) -> bool {
    let rest = after.trim_start();
    CHART_NUMBER_MULTIPLIERS.iter().any(|word| rest.strip_prefix(word).is_some_and(chart_word_ends))
}

/// The unit, or a listed equal spelling of it, stands right after the number.
fn chart_unit_follows(after: &str, unit: &str) -> bool {
    if unit.is_empty() {
        return chart_word_ends(after) && !chart_multiplier_follows(after);
    }
    let group = CHART_UNIT_SPELLINGS.iter().find(|group| group.contains(&unit));
    let rest = after.trim_start();
    group.into_iter().flat_map(|group| group.iter().copied())
        .chain(group.is_none().then_some(unit))
        .any(|spelling| rest.strip_prefix(spelling).is_some_and(chart_word_ends))
}

/// Closed list of range connectors. A word stands between single spaces; a
/// dash may have one space on each side.
const CHART_RANGE_WORDS: &[&str] = &["lên", "xuống", "đến", "tới", "còn", "to", "and", "và"];
const CHART_RANGE_DASHES: &[&str] = &["-", "–"];

fn chart_trailing_digits(after: &str) -> bool {
    after.starts_with(['.', ',']) && after.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
}

/// In "từ 12 lên 18%" the first number takes the unit of the second, but only
/// when a listed connector alone stands between them and the second number
/// itself carries the unit.
fn chart_range_unit_follows(after: &str, unit: &str) -> bool {
    if unit.is_empty() {
        return false;
    }
    let word = CHART_RANGE_WORDS.iter().find_map(|word| {
        after.strip_prefix(' ')?.strip_prefix(word)?.strip_prefix(' ')
    });
    let dash = || CHART_RANGE_DASHES.iter().find_map(|dash| {
        let rest = after.strip_prefix(' ').unwrap_or(after).strip_prefix(dash)?;
        Some(rest.strip_prefix(' ').unwrap_or(rest))
    });
    let Some(second) = word.or_else(dash) else { return false };
    match chart_number_spans(second).next() {
        Some((0, end)) => !chart_trailing_digits(&second[end..]) && chart_unit_follows(&second[end..], unit),
        _ => false,
    }
}

/// Like `number_spans`, but a first group of one to three digits (not
/// starting with 0) may be followed by groups of exactly three digits, as in
/// "1.250.000" or "1,250,000", and then by a decimal part with the other mark.
fn chart_number_spans(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bytes = text.as_bytes();
    let mut end = 0;
    std::iter::from_fn(move || {
        let digit = |index: usize| bytes.get(index).is_some_and(u8::is_ascii_digit);
        let start = end + bytes[end..].iter().position(u8::is_ascii_digit)?;
        end = start + 1;
        while digit(end) {
            end += 1;
        }
        let mut group = None;
        if end - start <= 3 && bytes[start] != b'0' {
            for mark in [b'.', b','] {
                let mut next = end;
                while bytes.get(next) == Some(&mark) && (1..=3).all(|k| digit(next + k)) && !digit(next + 4) {
                    next += 4;
                }
                if next > end {
                    end = next;
                    group = Some(mark);
                    break;
                }
            }
        }
        if bytes.get(end).is_some_and(|mark| matches!(mark, b'.' | b',') && Some(*mark) != group) && digit(end + 1) {
            end += 2;
            while digit(end) {
                end += 1;
            }
        }
        Some((start, end))
    })
}

/// The values a number text can mean. Two or more marks of one kind always
/// group thousands. One mark before exactly three digits ("41.200") is read
/// by the language: Vietnamese groups with "." and English with ","; with no
/// known language both readings are kept. Any other single mark is a decimal.
fn chart_number_values(number: &str, style: NumberStyle) -> Vec<f64> {
    let (sign, digits) = match number.chars().next() {
        Some(mark @ ('-' | '−' | '+')) => (if mark == '+' { 1.0 } else { -1.0 }, &number[mark.len_utf8()..]),
        _ => (1.0, number),
    };
    let read = |group: Option<char>| -> Option<f64> {
        let plain: String = digits.chars()
            .filter(|c| Some(*c) != group)
            .map(|c| if matches!(c, '.' | ',') { '.' } else { c })
            .collect();
        plain.parse::<f64>().ok().map(|value| sign * value)
    };
    let marks: Vec<char> = digits.chars().filter(|c| matches!(c, '.' | ',')).collect();
    let readings = match marks.as_slice() {
        [] => vec![read(None)],
        [first, rest @ ..] if rest.iter().any(|mark| mark != first) => vec![read(Some(*first))],
        [first, _, ..] => vec![read(Some(*first))],
        [mark] => {
            let (head, tail) = digits.split_once(*mark).unwrap_or((digits, ""));
            let ambiguous = head.len() <= 3 && !head.starts_with('0') && tail.len() == 3;
            match (ambiguous, style, mark) {
                (false, ..) => vec![read(None)],
                (true, NumberStyle::Either, _) => vec![read(None), read(Some(*mark))],
                (true, NumberStyle::Vietnamese, '.') | (true, NumberStyle::English, ',') => vec![read(Some(*mark))],
                (true, ..) => vec![read(None)],
            }
        }
    };
    readings.into_iter().flatten().collect()
}

#[cfg(test)]
fn idea_states_chart_value(text: &str, value: f64, unit: &str, style: NumberStyle) -> bool {
    text_states_chart_value(text, value, unit, style, false)
}

/// `lists`: a number also takes the unit at the end of its list, or behind its own "± x".
fn text_states_chart_value(text: &str, value: f64, unit: &str, style: NumberStyle, lists: bool) -> bool {
    chart_number_spans(text).any(|(start, end)| {
        let mut before = &text[..start];
        let after = &text[end..];
        let mut number = &text[start..end];
        if let Some(sign) = before.chars().next_back().filter(|c| matches!(c, '-' | '−' | '+')) {
            let prefix = &before[..before.len() - sign.len_utf8()];
            if prefix.chars().next_back().is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{')) {
                before = prefix;
                number = &text[before.len()..end];
            }
        }
        let before_is_word = before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let grouped = chart_trailing_digits(after);
        let suffix = chart_unit_follows(after, unit) || chart_range_unit_follows(after, unit)
            || lists && chart_lists::unit_follows(text, start, end, unit);
        let prefix = matches!(unit, "$" | "€" | "£" | "₫") && before.ends_with(unit)
            && chart_word_ends(after) && !chart_multiplier_follows(after);
        !before_is_word && !grouped && (suffix || prefix)
            && chart_number_values(number, style).contains(&value)
    })
}

/// The idea's own fields are written in the output language. Evidence quotes
/// keep the source's spelling, whose language the validator cannot see.
fn chart_number_texts(unit: &Value, style: NumberStyle) -> impl Iterator<Item = (&str, NumberStyle)> {
    ["title", "summary", "explanation"]
        .into_iter()
        .filter_map(|key| unit.get(key).and_then(Value::as_str))
        .map(move |text| (text, style))
        .chain(list(unit, "evidence").iter()
            .filter_map(|item| item["quote"].as_str())
            .map(|text| (text, NumberStyle::Either)))
}

/// What may prove a chart value: the cited ideas, and (D11) the source
/// passages those ideas cite as evidence. Without a source only the ideas
/// count, as before.
struct ChartProof<'a> {
    units: std::collections::HashMap<String, Value>,
    style: NumberStyle,
    snippets: std::collections::HashMap<&'a str, &'a str>,
    source_style: NumberStyle,
    /// Only a document gives the unit once for a list of numbers (F30).
    lists: bool,
}

impl<'a> ChartProof<'a> {
    fn new(knowledge: &Value, source: Option<&'a Value>) -> Self {
        let snippets = source
            .map(|source| {
                list(source, "snippets").iter()
                    .filter_map(|snippet| Some((snippet.get("id")?.as_str()?, snippet.get("text")?.as_str()?)))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            units: units_by_id(knowledge),
            style: number_style(knowledge),
            snippets,
            source_style: source.map_or(NumberStyle::Either, number_style),
            lists: source.is_some_and(crate::sections::is_document),
        }
    }

    /// The idea states the value in the unit, or a source passage it cites
    /// does. A snippet id that is not in the source proves nothing.
    fn states(&self, unit: &Value, value: f64, declared: &str) -> bool {
        chart_number_texts(unit, self.style)
            .any(|(text, style)| text_states_chart_value(text, value, declared, style, self.lists))
            || list(unit, "evidence").iter()
                .flat_map(|item| list(item, "snippet_ids"))
                .filter_map(Value::as_str)
                .filter_map(|id| self.snippets.get(id))
                .any(|text| text_states_chart_value(text, value, declared, self.source_style, self.lists))
    }
}

const CHART_VALUE_RULE: &str = "A chart value must be a number its cited ideas state in its unit: ";
const CHART_VALUE_TEXT_RULE: &str = "Chart value text must match the number and chart unit";
const CHART_SUPPLIED_REASON: &str = "A chart must not supply first_form or form_reason";
const FIGURE_IDS_UNIQUE: &str = "Figure IDs must be unique";
const FIGURE_UNKNOWN_IDEAS: &str = "cites ideas that were not supplied";

fn check_chart(figure: &Value, chart: &Value, proof: &ChartProof) -> Result<(), String> {
    let ids = strings(figure, "unit_ids");
    for series in list(chart, "series") {
        let declared = crate::chart_map::series_unit(chart, series);
        for mark in list(series, "values") {
            let cited = strings(mark, "unit_ids");
            if !cited.iter().all(|id| ids.contains(id)) {
                return Err("Each chart value must cite an idea from its figure".into());
            }
            // The shape check accepted either reading of the text; here the
            // piece's language decides (C5f).
            if let (Some(display), Some(value)) = (mark["text"].as_str().filter(|text| !text.is_empty()), mark["value"].as_f64()) {
                if !chart_value_text_matches(display, declared, value, proof.style) {
                    return Err(CHART_VALUE_TEXT_RULE.into());
                }
            }
            if mark["origin"] == "illustrative" {
                continue;
            }
            let value = mark["value"].as_f64().ok_or("Chart value must be numeric")?;
            if !cited.iter().filter_map(|id| proof.units.get(id)).any(|unit| proof.states(unit, value, declared)) {
                return Err(format!("{CHART_VALUE_RULE}{value} {declared}"));
            }
        }
    }
    Ok(())
}

/// The closed set of reasons stored for a chart the app left out (D12).
pub const CHART_DROP_REASONS: [&str; 6] =
    ["form", "unit_ids", "value_not_in_source", "value_text", "duplicate_id", "other"];

/// The closed set of shape rules stored as `rule` with a `form` or `other`
/// drop (C5e): one code per rule that can fire while a chart figure is read
/// or checked. `unspecified` is only for an error that no code names yet.
pub const CHART_DROP_RULES: [&str; 32] = [
    // The figure around the chart.
    "figure_keys", "figure_id", "figure_type", "figure_title", "figure_question", "figure_caption",
    "figure_unit_ids", "other_spec",
    // The chart.
    "chart_keys", "supplied_app_field", "unknown_form", "unknown_axis", "finding_length", "unit_length",
    "highlight_length", "note_length", "categories", "series_count", "too_few_values",
    // Each series and value.
    "series_keys", "series_unit_length", "series_unit_differs", "series_labels", "values_per_category",
    "value_keys", "value_number", "value_origin", "value_unit_ids", "value_text",
    // The chart as a whole.
    "highlight_unknown", "no_form_fits",
    "unspecified",
];

/// The rule of an error found after the chart was read (the check of its
/// numbers, ideas and id). Most of those errors have their own reason; this
/// names the ones whose reason is `form` or `other`.
fn checked_chart_rule(message: &str) -> &'static str {
    match message {
        "Chart value must be numeric" => "value_number",
        CHART_SUPPLIED_REASON => "supplied_app_field",
        _ => "unspecified",
    }
}

/// The one place where today's error texts become a stored reason code.
/// `normalising` is true when the error came from reading the chart's form.
fn chart_drop_reason(message: &str, normalising: bool) -> &'static str {
    if message.starts_with(CHART_VALUE_RULE) {
        "value_not_in_source"
    } else if message == CHART_VALUE_TEXT_RULE {
        "value_text"
    } else if message == FIGURE_IDS_UNIQUE {
        "duplicate_id"
    } else if message == "Each chart value must cite an idea from its figure"
        || message.ends_with(FIGURE_UNKNOWN_IDEAS)
        || message.starts_with("unit_ids ")
    {
        "unit_ids"
    } else if normalising || message == "Chart value must be numeric" || message == CHART_SUPPLIED_REASON {
        "form"
    } else {
        "other"
    }
}

/// One stored record for a dropped chart. It holds only the model's own chart
/// content (id, form, number, unit), never source text.
fn chart_drop_record(figure_id: &str, form: Option<&str>, message: &str, normalising: bool, rule: &'static str) -> Value {
    let reason = chart_drop_reason(message, normalising);
    debug_assert!(CHART_DROP_REASONS.contains(&reason));
    debug_assert!(CHART_DROP_RULES.contains(&rule));
    let mut record = Map::new();
    record.insert("figure_id".into(), json!(figure_id.chars().take(80).collect::<String>()));
    if let Some(form) = form.filter(|form| !form.is_empty()) {
        record.insert("form".into(), json!(form.chars().take(32).collect::<String>()));
    }
    record.insert("reason".into(), json!(reason));
    if matches!(reason, "form" | "other") {
        record.insert("rule".into(), json!(rule));
    }
    if let Some((value, unit)) = message.strip_prefix(CHART_VALUE_RULE).and_then(|rest| rest.split_once(' ')) {
        if let Ok(value) = value.parse::<f64>() {
            record.insert("value".into(), json!(value));
            record.insert("unit".into(), json!(unit));
        }
    }
    Value::Object(record)
}

/// The id and form of a chart as the model wrote them, read before normalising.
fn chart_identity(figure: &Value) -> (String, Option<String>) {
    let id = figure.get("id").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let chart = figure.get("chart").unwrap_or(&Value::Null);
    let form = chart.get("first_form").and_then(Value::as_str)
        .or_else(|| chart.get("form").and_then(Value::as_str))
        .map(|form| form.trim().to_string());
    (id, form)
}

/// Add drop records to a figure answer under `dropped`; nothing is added
/// when the list is empty.
pub fn record_dropped_charts(plan: &mut Value, dropped: Vec<Value>) {
    if dropped.is_empty() {
        return;
    }
    if let Some(map) = plan.as_object_mut() {
        let entry = map.entry("dropped").or_insert_with(|| json!([]));
        if let Some(items) = entry.as_array_mut() {
            items.extend(dropped);
        }
    }
}

fn normalize_figure(value: &mut Value) -> Result<(), String> {
    normalize_figure_shape(value).map_err(|error| error.message)
}

/// `normalize_figure` with the shape rule that fired. The rules name chart
/// figures; the app never drops the other figure forms, so their spec
/// errors are `unspecified`.
fn normalize_figure_shape(value: &mut Value) -> Result<(), ShapeError> {
    let map = object_mut(value).map_err(rule("figure_keys"))?;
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
            "chart",
        ],
    )
    .map_err(rule("figure_keys"))?;
    let _ = text(map, "id", 1, 40).map_err(rule("figure_id"))?;
    let figure_type = enum_field(map, "type", &FIGURE_TYPES, "process").map_err(rule("figure_type"))?;
    let _ = text(map, "title", 1, 120).map_err(rule("figure_title"))?;
    let _ = text(map, "reader_question", 1, 200).map_err(rule("figure_question"))?;
    default_text(map, "caption", "");
    let _ = text(map, "caption", 0, 400).map_err(rule("figure_caption"))?;
    unit_refs(map, "unit_ids", 1, 12).map_err(rule("figure_unit_ids"))?;
    for spec in FIGURE_TYPES {
        if map.get(spec).map_or(true, Value::is_null) {
            map.insert(spec.to_string(), Value::Null);
        }
    }
    let present: Vec<&str> = FIGURE_TYPES
        .iter()
        .copied()
        .filter(|spec| map.get(*spec).map_or(false, |value| !value.is_null()))
        .collect();
    if present != [figure_type.as_str()] {
        return Err(shape(
            "other_spec",
            "Fill exactly the specification that matches the figure type; the others are null",
        ));
    }
    let key = figure_type.as_str();
    let spec = map
        .get_mut(key)
        .ok_or_else(|| shape("other_spec", "Fill exactly the specification that matches the figure type"))?;
    let unspecified = rule("unspecified");
    match key {
        "process" => normalize_process_spec(spec).map_err(unspecified)?,
        "apparatus" => normalize_apparatus_spec(spec).map_err(unspecified)?,
        "region_map" => normalize_region_map_spec(spec).map_err(unspecified)?,
        "what_if" => normalize_what_if_spec(spec).map_err(unspecified)?,
        "chart" => normalize_chart_spec(spec)?,
        _ => normalize_scale_ladder_spec(spec).map_err(unspecified)?,
    }
    let mut rebuilt = canonical(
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
            "chart",
        ],
    );
    if key != "chart" {
        rebuilt.remove("chart");
    }
    *object_mut(value).map_err(rule("figure_keys"))? = rebuilt;
    Ok(())
}

/// Returns the records of the charts it left out (only when dropping).
fn normalize_figures_inner(value: &mut Value, drop_invalid_charts: bool) -> Result<Vec<Value>, String> {
    let map = object_mut(value)?;
    let figures = map
        .get_mut("figures")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "figures must be a list".to_string())?;
    if figures.len() > 4 {
        return Err("figures has too many items".into());
    }
    let mut dropped = Vec::new();
    if drop_invalid_charts {
        figures.retain_mut(|figure| {
            if figure["type"] != "chart" {
                return true;
            }
            let (id, form) = chart_identity(figure);
            let chart = &figure["chart"];
            let checked = if chart.get("first_form").is_some() || chart.get("form_reason").is_some() {
                Err(shape("supplied_app_field", CHART_SUPPLIED_REASON))
            } else {
                normalize_figure_shape(figure)
            };
            match checked {
                Ok(()) => true,
                Err(ShapeError { rule, message }) => {
                    dropped.push(chart_drop_record(&id, form.as_deref(), &message, true, rule));
                    false
                }
            }
        });
    }
    for figure in figures.iter_mut() {
        if !drop_invalid_charts || figure["type"] != "chart" {
            normalize_figure(figure)?;
        }
    }
    Ok(dropped)
}

/// Provider output for the figure stage: only the `figures` list. The app
/// adds `dropped` when it left a chart out.
pub fn normalize_figure_set(value: &mut Value) -> Result<(), String> {
    strip(value);
    {
        let map = object_mut(value)?;
        check_keys(map, &["figures"])?;
    }
    let dropped = normalize_figures_inner(value, true)?;
    let map = object_mut(value)?;
    *object_mut(value)? = canonical(map, &["figures"]);
    record_dropped_charts(value, dropped);
    Ok(())
}

/// The saved plan adds the schema version after the figures list, and keeps
/// the app's record of dropped charts when there is one. Readers ignore it.
pub fn normalize_figure_plan(value: &mut Value) -> Result<(), String> {
    strip(value);
    let dropped = {
        let map = object_mut(value)?;
        check_keys(map, &["figures", "schema_version", "dropped"])?;
        default_text(map, "schema_version", SCHEMA_VERSION);
        match map.get("dropped") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items.clone(),
            Some(_) => return Err("dropped must be a list".into()),
        }
    };
    normalize_figures_inner(value, false)?;
    let map = object_mut(value)?;
    *object_mut(value)? = canonical(map, &["figures", "schema_version"]);
    record_dropped_charts(value, dropped);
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

/// Reject only the bad chart. Other figure forms keep their existing validation path.
/// `source`, when given, lets a chart value be proved by the passages its
/// cited ideas cite (D11). Returns one record per chart left out (D12).
pub fn discard_invalid_charts(
    knowledge: &Value,
    plan: &mut Value,
    allowed: Option<&std::collections::HashSet<String>>,
    source: Option<&Value>,
) -> Vec<Value> {
    let mut dropped = Vec::new();
    let Some(figures) = plan.get_mut("figures").and_then(Value::as_array_mut) else {
        return dropped;
    };
    if !figures.iter().any(|figure| figure["type"] == "chart") {
        return dropped;
    }
    let proof = ChartProof::new(knowledge, source);
    let mut used_ids: std::collections::HashSet<String> = figures.iter()
        .filter(|figure| figure["type"] != "chart")
        .filter_map(|figure| figure["id"].as_str().map(str::to_string))
        .collect();
    figures.retain_mut(|figure| {
        if figure["type"] != "chart" {
            return true;
        }
        strip(figure);
        let (id, form) = chart_identity(figure);
        // A shape error carries its rule; a later check error is named by its message.
        let checked = normalize_figure_shape(figure).map_err(|error| (error.message, Some(error.rule))).and_then(|()| {
            let known = figure_unit_ids(figure).iter().all(|id| {
                proof.units.contains_key(id) && allowed.is_none_or(|ids| ids.contains(id))
            });
            if !known {
                return Err((format!("Figure {id} {FIGURE_UNKNOWN_IDEAS}"), None));
            }
            check_chart(figure, &figure["chart"], &proof).map_err(|message| (message, None))?;
            if !used_ids.insert(figure["id"].as_str().unwrap_or_default().to_string()) {
                return Err((FIGURE_IDS_UNIQUE.to_string(), None));
            }
            Ok(())
        });
        match checked {
            Ok(()) => true,
            Err((message, shape_rule)) => {
                let rule = shape_rule.unwrap_or_else(|| checked_chart_rule(&message));
                dropped.push(chart_drop_record(&id, form.as_deref(), &message, shape_rule.is_some(), rule));
                false
            }
        }
    });
    dropped
}

pub fn validate_figures(
    knowledge: &Value,
    plan: &Value,
    allowed_units: Option<&std::collections::HashSet<String>>,
    allowed_relationships: Option<&std::collections::HashSet<String>>,
    source: Option<&Value>,
) -> Result<(), String> {
    use crate::apparatus;
    let proof = ChartProof::new(knowledge, source);
    let units = &proof.units;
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
        return Err(FIGURE_IDS_UNIQUE.into());
    }
    for figure in figures {
        let id = figure.get("id").and_then(Value::as_str).unwrap_or_default();
        if !figure_unit_ids(figure).is_subset(&allowed_units) {
            return Err(format!("Figure {id} {FIGURE_UNKNOWN_IDEAS}"));
        }
        if figure["type"] == "chart" {
            let mut chart = figure.get("chart").ok_or("A chart needs a description")?.clone();
            normalize_chart_spec(&mut chart).map_err(|error| error.message)?;
            check_chart(figure, &chart, &proof)?;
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
    // What a document sets aside is not there for the AI: it cannot be cited, and it does not part its neighbours.
    array(object(source)?, "snippets")?;
    let snippets = crate::sections::read_by_ai(source);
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
    // The screen track (video-analysis F1): an entry cites either a contiguous
    // caption span, as before, or exactly one screen snippet.
    let screen: std::collections::HashMap<&str, &Value> = source
        .get(crate::screen::SCREEN_TRACK)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|snippet| Some((snippet.get("id")?.as_str()?, snippet)))
        .filter(|(sid, _)| !positions.contains_key(*sid))
        .collect();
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
            let cited: Vec<&str> = ids.iter().map(|sid| sid.as_str().unwrap_or_default()).collect();
            if cited.iter().any(|sid| screen.contains_key(sid)) {
                if cited.iter().any(|sid| positions.contains_key(*sid)) {
                    return Err(format!("{id} evidence must not mix caption and screen snippets"));
                }
                if cited.iter().any(|sid| !screen.contains_key(sid)) {
                    return Err(format!("{id} references missing source snippets"));
                }
                if cited.len() != 1 {
                    return Err(format!("{id} evidence must cite exactly one screen snippet"));
                }
                let quote = entry.get("quote").and_then(Value::as_str).unwrap_or_default();
                crate::screen::check_screen_quote(screen[cited[0]], quote)
                    .map_err(|rule| format!("{id} {rule}"))?;
                continue;
            }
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
    array(object(source)?, "snippets")?;
    let snippets = crate::sections::read_by_ai(source);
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
    crate::screen_additions::check_stored(source, knowledge)?;
    crate::document_digest::check_stored(source, knowledge)?;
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

    fn ranked_chart_fixture() -> (Value, Value) {
        let knowledge = json!({"units": [
            {"id": "a", "summary": "The north stand sold 24 kg."},
            {"id": "b", "evidence": [{"quote": "The south stand sold 16,50 kg."}]},
            {"id": "c", "explanation": "The east stand sold 8 kg."}
        ]});
        let plan = json!({"figures": [{
            "id": "sales", "type": "chart", "title": "Stand sales",
            "reader_question": "Which stand sold the most?", "unit_ids": ["a", "b", "c"],
            "chart": {"form": "ranked_bar", "finding": "North leads with 24 kg.",
                "unit": "kg", "categories": ["North", "South", "East"],
                "series": [{"label": "Sales", "values": [
                    {"value": 24, "origin": "source", "unit_ids": ["a"]},
                    {"value": 16.5, "text": "16,50 kg", "origin": "source", "unit_ids": ["b"]},
                    {"value": 8, "origin": "source", "unit_ids": ["c"]}
                ]}], "highlight": "North"}
        }]});
        (knowledge, plan)
    }

    #[test]
    fn ranked_chart_accepts_stated_numbers_from_its_ideas() {
        let (knowledge, mut plan) = ranked_chart_fixture();
        normalize_figure_plan(&mut plan).unwrap();
        validate_figures(&knowledge, &plan, None, None, None).unwrap();
        assert_eq!(plan["figures"][0]["chart"]["series"][0]["values"][1]["text"], "16,50 kg");
    }

    #[test]
    fn chart_ranges_use_positive_endpoints_and_keep_real_signs() {
        assert!(idea_states_chart_value("The load is 10-20 kg.", 20.0, "kg", NumberStyle::Either));
        assert!(!idea_states_chart_value("The load is 10-20 kg.", -20.0, "kg", NumberStyle::Either));
        assert!(idea_states_chart_value("Losses (-20 kg) were reported.", -20.0, "kg", NumberStyle::Either));
        assert!(idea_states_chart_value("Losses −20 kg were reported.", -20.0, "kg", NumberStyle::Either));
        assert!(idea_states_chart_value("+20 kg is the stated change.", 20.0, "kg", NumberStyle::Either));
    }

    #[test]
    fn vietnamese_chart_spellings_follow_the_unit_rule() {
        for (written, value, unit, accepted) in [
            ("24 phần trăm", 24.0, "phần trăm", true),
            ("24 phần trăm", 24.0, "%", true),
            ("16,5 tỷ đồng", 16.5, "tỷ đồng", true),
            ("16,5 tỷ đồng", 16.5, "đồng", false),
            ("tăng từ 12% lên 18%", 12.0, "%", true),
            ("tăng từ 12% lên 18%", 18.0, "%", true),
            ("tăng từ 12 lên 18%", 12.0, "%", true),
            ("tăng từ 12 lên 18%", 18.0, "%", true),
            ("1.250.000 đồng", 1250000.0, "đồng", true),
            ("41.200 lượt khách", 41200.0, "lượt khách", true),
        ] {
            assert_eq!(idea_states_chart_value(written, value, unit, NumberStyle::Either), accepted, "{written} / {value} {unit}");
            println!("{written} / {value} {unit}: {}", if accepted {"accepted"} else {"dropped"});
        }
    }

    #[test]
    fn chart_units_match_their_closed_list_of_equal_spellings() {
        for (written, value, unit, accepted) in [
            ("24 phần trăm", 24.0, "%", true),
            ("24 percent of buyers", 24.0, "%", true),
            ("24 per cent of buyers", 24.0, "%", true),
            ("24%", 24.0, "phần trăm", true),
            ("24 percentage points", 24.0, "%", false),
            ("3 kilogram", 3.0, "kg", true),
            ("3 ki-lô-gam", 3.0, "kg", true),
            ("16,5 tỷ đồng", 16.5, "đồng", false),
            ("12 triệu", 12.0, "", false),
            ("12 nghìn phần trăm", 12.0, "%", false),
            ("mã A24 phần trăm", 24.0, "%", false),
            ("12 người", 12.0, "", true),
            ("$12 million", 12.0, "$", false),
            ("$12 each", 12.0, "$", true),
        ] {
            assert_eq!(idea_states_chart_value(written, value, unit, NumberStyle::Either), accepted, "{written} / {value} {unit}");
        }
    }

    #[test]
    fn a_range_gives_its_first_number_the_unit_of_the_second() {
        for (written, value, unit, accepted) in [
            ("tăng từ 12 lên 18%", 12.0, "%", true),
            ("giảm từ 18 xuống 12 phần trăm", 18.0, "%", true),
            ("from 12 to 18 %", 12.0, "%", true),
            ("between 12 and 18 kg", 12.0, "kg", true),
            ("12 và 18 kg", 12.0, "kg", true),
            ("12-18%", 12.0, "%", true),
            ("12 – 18%", 12.0, "%", true),
            ("từ 12 kg lên 18%", 12.0, "%", false),
            ("12 người, lên 18%", 12.0, "%", false),
            ("từ 12 lên 18 người", 12.0, "%", false),
            ("từ 12 lên 18 triệu đồng", 12.0, "đồng", false),
            ("từ 12  lên 18%", 12.0, "%", false),
            ("từ 12 lên khoảng 18%", 12.0, "%", false),
            ("từ 12 lên18%", 12.0, "%", false),
        ] {
            assert_eq!(idea_states_chart_value(written, value, unit, NumberStyle::Either), accepted, "{written} / {value} {unit}");
        }
    }

    #[test]
    fn a_number_of_a_list_in_a_document_takes_the_unit_at_its_end() {
        for (written, value, unit, accepted) in [
            ("loads of 41, 27, and 16 kg, respectively", 41.0, "kg", true),
            ("loads of 41, 27, and 16 kg, respectively", 27.0, "kg", true),
            ("41, 27 và 16 kg", 41.0, "kg", true),
            ("41, 27 hoặc 16 kg", 27.0, "kg", true),
            ("41, 27 or 16 kg", 41.0, "kg", true),
            ("4, 9, 14%", 4.0, "%", true),
            ("4, 9, 14%", 9.0, "%", true),
            ("4, 9, 14 phần trăm", 9.0, "%", true),
            ("6.4 ± 0.2 mg", 6.4, "mg", true),
            ("6.4±0.2 mg", 6.4, "mg", true),
            ("6.4 ± 0.2, 7.1 ± 0.3 and 8.5 ± 0.1 mg", 6.4, "mg", true),
            ("(−14.31, −14.22, −14.07 °C)", -14.31, "°C", true),
            ("(−14.31, −14.22, −14.07 °C)", -14.22, "°C", true),
            ("3.5, 4.2 kg", 3.5, "kg", true),
            // The spread is not a value.
            ("6.4 ± 0.2, 7.1 ± 0.3 and 8.5 ± 0.1 mg", 0.2, "mg", false),
            // One number with a decimal comma, with and without a space.
            ("41,27 kg", 41.0, "kg", false),
            ("41, 27 kg", 41.0, "kg", false),
            ("In 2021, 41 kg were sold", 2021.0, "kg", false),
            ("In 2020 and 2021, 41 kg were sold", 2020.0, "kg", false),
            ("4,9,14%", 4.0, "%", false),
            // Any other word, mark or unit ends the list.
            ("41, about 27, and 16 kg", 41.0, "kg", false),
            ("41, 27 cm, and 16 kg", 41.0, "kg", false),
            ("41%, 27 and 16 kg", 41.0, "kg", false),
            ("41, 27 and 16% or 9 kg", 27.0, "kg", false),
            ("41; 27; 16 kg", 41.0, "kg", false),
            ("41, 27 and A16 kg", 41.0, "kg", false),
            ("41, 27-16 kg", 41.0, "kg", false),
            ("41, 27 và 16 triệu đồng", 41.0, "đồng", false),
            ("41, 27 and 16 kg/m", 41.0, "kg", false),
            ("6.4 ± 0.2 × 10³ mg", 6.4, "mg", false),
        ] {
            assert_eq!(text_states_chart_value(written, value, unit, NumberStyle::Either, true), accepted, "{written} / {value} {unit}");
        }
    }

    /// The rule is for a document: another source keeps its answer (AC-P8).
    #[test]
    fn only_a_document_reads_the_unit_of_a_list() {
        let quote = "The loads were 41, 27, and 16 kg, respectively.";
        let (mut knowledge, mut plan) = ranked_chart_fixture();
        for (unit, summary) in knowledge["units"].as_array_mut().unwrap().iter_mut().zip([41, 27, 16]) {
            unit["title"] = json!("A load");
            unit["summary"] = json!("One of the loads.");
            unit["explanation"] = json!("");
            unit["evidence"] = json!([{"snippet_ids": ["s1"], "quote": quote}]);
            let index = [41, 27, 16].iter().position(|value| *value == summary).unwrap();
            let mark = &mut plan["figures"][0]["chart"]["series"][0]["values"][index];
            mark["value"] = json!(summary);
            mark.as_object_mut().unwrap().remove("text");
        }
        normalize_figure_plan(&mut plan).unwrap();
        let talk = json!({"language": "en", "metadata": {}, "snippets": [{"id": "s1", "text": quote}]});
        let mut document = talk.clone();
        document["metadata"][crate::sections::FIELD] = json!({"version": 1, "stops": [], "aside": {}});
        assert!(crate::sections::is_document(&document));
        assert!(validate_figures(&knowledge, &plan, None, None, Some(&talk)).is_err());
        validate_figures(&knowledge, &plan, None, None, Some(&document)).unwrap();
    }

    /// The charts that the app left out of saved pieces: which ideas prove the refused value now. A file `chart.json` beside a
    /// piece holds a figure to check whole.
    #[test]
    #[ignore = "needs saved pieces on this machine"]
    fn measure_the_dropped_charts() {
        for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
            let read = |name: &str| std::fs::read_to_string(std::path::Path::new(folder).join(name)).ok().map(|text| serde_json::from_str::<Value>(&text).unwrap());
            let (source, knowledge) = (read("source.json").unwrap(), read("knowledge.json").unwrap());
            let proof = ChartProof::new(&knowledge, Some(&source));
            for dropped in read("figures.json").iter().flat_map(|figures| list(figures, "dropped")) {
                let Some(value) = dropped["value"].as_f64() else { continue };
                let unit = dropped["unit"].as_str().unwrap_or_default();
                let proved: Vec<&str> = list(&knowledge, "units").iter().filter(|idea| proof.states(idea, value, unit)).filter_map(|idea| idea["id"].as_str()).collect();
                println!("DROPPED {folder} {dropped}: proved now by {proved:?}");
            }
            if let Some(figure) = read("chart.json") {
                let mut plan = json!({"schema_version": "1.0", "figures": [figure]});
                normalize_figure_plan(&mut plan).unwrap();
                let mut as_before = plan.clone();
                let mut talk = source.clone();
                talk["metadata"].as_object_mut().unwrap().remove(crate::sections::FIELD);
                println!("CHART {folder}: left out before {:?}, now {:?}, figures shown {}", discard_invalid_charts(&knowledge, &mut as_before, None, Some(&talk)), discard_invalid_charts(&knowledge, &mut plan, None, Some(&source)), list(&plan, "figures").len());
            }
        }
    }

    #[test]
    fn grouped_thousands_read_by_the_idea_language() {
        use NumberStyle::{English, Either, Vietnamese};
        for (written, value, unit, style, accepted) in [
            ("1.250.000 đồng", 1250000.0, "đồng", Vietnamese, true),
            ("1,250,000 dollars", 1250000.0, "dollars", English, true),
            ("1,250,000 đồng", 1250000.0, "đồng", Vietnamese, true),
            ("1.250.000,5 đồng", 1250000.5, "đồng", Vietnamese, true),
            ("1,250,000.5 dollars", 1250000.5, "dollars", English, true),
            ("41.200 lượt khách", 41200.0, "lượt khách", Vietnamese, true),
            ("41.200 lượt khách", 41.2, "lượt khách", Vietnamese, false),
            ("41,200 visitors", 41200.0, "visitors", English, true),
            ("41,200 visitors", 41.2, "visitors", English, false),
            ("41.200 visitors", 41.2, "visitors", English, true),
            ("41.200 visitors", 41200.0, "visitors", English, false),
            ("41,200 khách", 41.2, "khách", Vietnamese, true),
            ("41.200 lượt", 41200.0, "lượt", Either, true),
            ("41.200 lượt", 41.2, "lượt", Either, true),
            ("16,5 tỷ đồng", 16.5, "tỷ đồng", Vietnamese, true),
            ("1.15 kg", 1.15, "kg", English, true),
            ("1.25 kg", 125.0, "kg", Either, false),
            ("1.25 kg", 1.25, "kg", Vietnamese, true),
            ("1.2500 kg", 12500.0, "kg", Either, false),
            ("1.2500 kg", 1.25, "kg", Either, true),
            ("1.250.00 kg", 125000.0, "kg", Either, false),
            ("1.250,000 kg", 1250000.0, "kg", Either, false),
            ("1234.567 kg", 1234567.0, "kg", Vietnamese, false),
            ("−1.250.000 đồng", -1250000.0, "đồng", Vietnamese, true),
            ("tăng từ 1.200 lên 1.800 lượt", 1200.0, "lượt", Vietnamese, true),
            ("mã A1.250.000 đồng", 1250000.0, "đồng", Vietnamese, false),
        ] {
            assert_eq!(idea_states_chart_value(written, value, unit, style), accepted, "{written} / {value} {unit} / {style:?}");
        }
    }

    #[test]
    fn a_value_text_is_read_by_the_piece_language() {
        use NumberStyle::{English, Either, Vietnamese};
        for (display, unit, value, style, accepted) in [
            ("41.200 lượt khách", "lượt khách", 41200.0, Vietnamese, true),
            ("41.200", "lượt khách", 41200.0, Vietnamese, true),
            ("1.250.000 đồng", "đồng", 1250000.0, Vietnamese, true),
            ("4,2 tỷ đồng", "tỷ đồng", 4.2, Vietnamese, true),
            ("6,5", "phút", 6.5, Vietnamese, true),
            ("−3,5", "", -3.5, Vietnamese, true),
            ("16,50 kg", "kg", 16.5, Vietnamese, true),
            ("41.200", "lượt khách", 41.2, Vietnamese, false),
            ("41,200", "lượt khách", 41200.0, Vietnamese, false),
            ("41.200 lượt khách", "lượt khách", 33500.0, Vietnamese, false),
            ("41.200 và 33.500", "lượt khách", 41200.0, Vietnamese, false),
            ("4,2 tỷ", "tỷ đồng", 4200000000.0, Vietnamese, false),
            ("4,2 tỷ", "tỷ đồng", 4.2, Vietnamese, false),
            ("41,200 visitors", "visitors", 41200.0, English, true),
            ("41.200 visitors", "visitors", 41.2, English, true),
            ("41.200 visitors", "visitors", 41200.0, English, false),
            ("41,200", "", 41.2, English, false),
            ("41.200", "", 41200.0, Either, true),
            ("41.200", "", 41.2, Either, true),
            ("41,200", "", 41200.0, Either, true),
            ("41,200", "", 41.2, Either, true),
            // Texts that were accepted before C5f stay accepted.
            ("4.2", "", 4.2, Vietnamese, true),
            ("+3", "", 3.0, Vietnamese, true),
            ("1e3", "", 1000.0, Either, true),
        ] {
            assert_eq!(chart_value_text_matches(display, unit, value, style), accepted,
                "{display} / {value} {unit} / {style:?}");
        }
    }

    #[test]
    fn a_grouped_value_text_is_kept_in_a_vietnamese_piece_and_dropped_in_the_wrong_style() {
        let (source, knowledge) = live_run_fixture();
        let texts = ["41.200 lượt khách", "33.500 lượt khách", "18.900 lượt khách"];
        let with_texts = |texts: [&str; 3]| {
            let mut figure = live_chart("branch-visits", "ranked_bar", "names", "lượt khách", &BRANCHES, "s00g0000_p4");
            for (index, text) in texts.iter().enumerate() {
                figure["chart"]["series"][0]["values"][index]["text"] = json!(text);
            }
            figure
        };
        // The shape check does not know the language, so it keeps the text.
        let mut answer = json!({"figures": [with_texts(texts)]});
        normalize_figure_set(&mut answer).unwrap();
        assert!(answer.get("dropped").is_none(), "{answer}");
        let mut plan = answer.clone();
        assert_eq!(discard_invalid_charts(&knowledge, &mut plan, None, Some(&source)), Vec::<Value>::new());
        assert_eq!(kept_ids(&plan), ["branch-visits"]);
        assert_eq!(plan["figures"][0]["chart"]["series"][0]["values"][0]["text"], "41.200 lượt khách");
        validate_figures(&knowledge, &plan, None, None, Some(&source)).unwrap();

        // In an English piece "41.200" is 41.2, so the text does not match 41200.
        let mut english = knowledge.clone();
        english["language"] = json!("en");
        let mut plan = answer.clone();
        let dropped = discard_invalid_charts(&english, &mut plan, None, Some(&source));
        assert_eq!(dropped, [json!({"figure_id": "branch-visits", "form": "ranked_bar", "reason": "value_text"})]);
        assert!(validate_figures(&english, &answer, None, None, Some(&source)).is_err());

        // "41,200" is 41.2 in a Vietnamese piece.
        let mut plan = json!({"figures": [with_texts(["41,200 lượt khách", texts[1], texts[2]])]});
        normalize_figure_set(&mut plan).unwrap();
        let dropped = discard_invalid_charts(&knowledge, &mut plan, None, Some(&source));
        assert_eq!(reasons(&dropped), ["value_text"]);
    }

    fn vietnamese_chart(language: &str, unit: &str, ideas: &[&str], values: &[f64]) -> (Value, Value) {
        let units: Vec<Value> = ideas.iter().enumerate()
            .map(|(index, summary)| json!({"id": format!("u{index}"), "summary": summary}))
            .collect();
        let knowledge = json!({"language": language, "units": units});
        let (_, mut plan) = ranked_chart_fixture();
        let figure = &mut plan["figures"][0];
        figure["unit_ids"] = json!((0..ideas.len()).map(|index| format!("u{index}")).collect::<Vec<_>>());
        figure["chart"]["unit"] = json!(unit);
        figure["chart"]["series"][0]["values"] = json!(values.iter().enumerate().map(|(index, value)| json!({
            "value": value, "origin": "source", "unit_ids": [format!("u{}", index.min(ideas.len() - 1))]
        })).collect::<Vec<_>>());
        normalize_figure_plan(&mut plan).unwrap();
        (knowledge, plan)
    }

    #[test]
    fn vietnamese_ideas_reach_the_chart_check_with_their_language() {
        let (knowledge, plan) = vietnamese_chart("vi", "%",
            &["Tỷ lệ tăng từ 12 lên 18%.", "Tỷ lệ tăng từ 12 lên 18%.", "Quầy B đạt 24 phần trăm."], &[12., 18., 24.]);
        validate_figures(&knowledge, &plan, None, None, None).unwrap();

        let ideas = ["Quầy A có 41.200 lượt khách.", "Cả năm có 1.250.000 lượt khách.", "Quầy C có 3.000 lượt khách."];
        let (knowledge, plan) = vietnamese_chart("vi", "lượt khách", &ideas, &[41200., 1250000., 3000.]);
        validate_figures(&knowledge, &plan, None, None, None).unwrap();
        let mut kept = plan.clone();
        discard_invalid_charts(&knowledge, &mut kept, None, None);
        assert_eq!(kept["figures"].as_array().unwrap().len(), 1);

        let (english, plan) = vietnamese_chart("en", "lượt khách", &ideas, &[41200., 1250000., 3000.]);
        assert!(validate_figures(&english, &plan, None, None, None).is_err());
        let mut quoted = english.clone();
        for unit in quoted["units"].as_array_mut().unwrap() {
            let summary = unit.as_object_mut().unwrap().remove("summary").unwrap();
            unit["evidence"] = json!([{"quote": summary}]);
        }
        validate_figures(&quoted, &plan, None, None, None).unwrap();

        let (knowledge, mut plan) = vietnamese_chart("vi", "đồng",
            &["Quầy A thu 16,5 tỷ đồng.", "Quầy B thu 12 đồng.", "Quầy C thu 8 đồng."], &[16.5, 12., 8.]);
        assert!(validate_figures(&knowledge, &plan, None, None, None).is_err());
        discard_invalid_charts(&knowledge, &mut plan, None, None);
        assert_eq!(plan["figures"], json!([]));
    }

    /// Trimmed from the live run of 2026-12-09 (lead-written test text,
    /// Claude Code provider): the source passages and the ideas that cite them.
    /// Extraction ideas quote each number with its unit; synthesised ideas
    /// write a list with the unit once.
    fn live_run_fixture() -> (Value, Value) {
        let source = json!({"language": "vi", "snippets": [
            {"id": "s000001", "text": "Báo cáo năm của chuỗi quán cà phê Sông Hàn (số liệu minh họa để kiểm thử)"},
            {"id": "s000003", "text": "Phần một là doanh thu theo quý. Quý một, doanh thu đạt 4,2 tỷ đồng. Quý hai, doanh thu đạt 4,8 tỷ đồng. Quý ba, doanh thu đạt 5,9 tỷ đồng. Quý bốn, doanh thu đạt 7,1 tỷ đồng. Như vậy doanh thu tăng liên tục qua bốn quý, và quý bốn là quý cao nhất. Lý do chính là mùa du lịch cuối năm và việc mở thêm khung giờ buổi tối từ tháng chín."},
            {"id": "s000004", "text": "Phần hai là cơ cấu doanh thu cả năm theo nhóm sản phẩm. Cà phê pha máy chiếm 46% doanh thu. Trà và nước trái cây chiếm 27% doanh thu. Bánh ngọt chiếm 18% doanh thu. Hạt cà phê đóng gói chiếm 9% doanh thu. Cà phê pha máy vẫn là nguồn thu lớn nhất, gần bằng một nửa tổng doanh thu."},
            {"id": "s000006", "text": "Phần bốn là so sánh ba chi nhánh trong quý bốn. Chi nhánh Bạch Đằng phục vụ 41.200 lượt khách. Chi nhánh Nguyễn Văn Linh phục vụ 33.500 lượt khách. Chi nhánh Sơn Trà phục vụ 18.900 lượt khách. Bạch Đằng dẫn đầu vì nằm trên tuyến đi bộ ven sông. Sơn Trà thấp nhất vì mới mở từ tháng mười và chưa có chỗ đỗ xe."},
            {"id": "s000009", "text": "Cả năm, quầy A thu 16,5 tỷ đồng, quầy B thu 12 tỷ đồng và quầy C thu 8 tỷ đồng."}
        ]});
        let knowledge = json!({"language": "vi", "units": [
            {"id": "extraction_0000_u1", "title": "Doanh thu tăng liên tục qua bốn quý",
             "summary": "Doanh thu tăng từ 4,2 tỷ (Q1) lên 4,8; 5,9 và 7,1 tỷ đồng (Q4).",
             "evidence": [{"snippet_ids": ["s000003"], "quote": "Quý một, doanh thu đạt 4,2 tỷ đồng. Quý hai, doanh thu đạt 4,8 tỷ đồng. Quý ba, doanh thu đạt 5,9 tỷ đồng. Quý bốn, doanh thu đạt 7,1 tỷ đồng."}]},
            {"id": "s00g0000_p1", "title": "Doanh thu tăng qua bốn quý và nguyên nhân được nêu",
             "summary": "Doanh thu theo quý là 4,2; 4,8; 5,9 và 7,1 tỷ đồng, cao nhất ở quý bốn.",
             "explanation": "Doanh thu tăng đều qua cả bốn quý.",
             "evidence": [
                {"snippet_ids": ["s000003"], "quote": "Như vậy doanh thu tăng liên tục qua bốn quý, và quý bốn là quý cao nhất."},
                {"snippet_ids": ["s000001"], "quote": "Báo cáo năm của chuỗi quán cà phê Sông Hàn (số liệu minh họa để kiểm thử)"}]},
            {"id": "s00g0000_p2", "title": "Cơ cấu doanh thu theo nhóm sản phẩm",
             "summary": "Cà phê pha máy chiếm 46%, trà và nước trái cây 27%, bánh ngọt 18%, hạt cà phê đóng gói 9%.",
             "evidence": [{"snippet_ids": ["s000004"], "quote": "Cà phê pha máy vẫn là nguồn thu lớn nhất, gần bằng một nửa tổng doanh thu."}]},
            {"id": "s00g0000_p4", "title": "So sánh lượt khách ba chi nhánh trong quý bốn",
             "summary": "Bạch Đằng có 41.200 lượt khách, Nguyễn Văn Linh 33.500 và Sơn Trà 18.900.",
             "explanation": "Bạch Đằng dẫn đầu vì nằm trên tuyến đi bộ ven sông.",
             "evidence": [{"snippet_ids": ["s000006"], "quote": "Bạch Đằng dẫn đầu vì nằm trên tuyến đi bộ ven sông. Sơn Trà thấp nhất vì mới mở từ tháng mười và chưa có chỗ đỗ xe."}]},
            {"id": "counters", "title": "Doanh thu ba quầy", "summary": "Quầy A, B và C thu 16,5; 12 và 8 tỷ.",
             "evidence": [{"snippet_ids": ["s000009"], "quote": "Cả năm, quầy A thu 16,5 tỷ đồng"}]},
            {"id": "lost_passage", "title": "Lượt khách", "summary": "Bạch Đằng 41.200, Nguyễn Văn Linh 33.500 và Sơn Trà 18.900.",
             "evidence": [{"snippet_ids": ["s000099"], "quote": "Chi nhánh"}]},
            {"id": "no_passage", "title": "Lượt khách", "summary": "Bạch Đằng 41.200, Nguyễn Văn Linh 33.500 và Sơn Trà 18.900.",
             "evidence": []}
        ]});
        (source, knowledge)
    }

    fn live_chart(id: &str, form: &str, axis: &str, unit: &str, rows: &[(&str, f64)], cited: &str) -> Value {
        json!({
            "id": id, "type": "chart", "title": "Số liệu", "reader_question": "Số nào lớn nhất?",
            "unit_ids": [cited],
            "chart": {"form": form, "axis": axis, "finding": "Số đầu tiên khác các số còn lại.", "unit": unit,
                "categories": rows.iter().map(|(name, _)| name).collect::<Vec<_>>(),
                "series": [{"label": "Giá trị", "values": rows.iter().map(|(_, value)| json!({
                    "value": value, "origin": "source", "unit_ids": [cited]
                })).collect::<Vec<_>>()}]}
        })
    }

    const QUARTERS: [(&str, f64); 4] = [("Quý 1", 4.2), ("Quý 2", 4.8), ("Quý 3", 5.9), ("Quý 4", 7.1)];
    const BRANCHES: [(&str, f64); 3] = [("Bạch Đằng", 41200.0), ("Nguyễn Văn Linh", 33500.0), ("Sơn Trà", 18900.0)];

    fn kept_ids(plan: &Value) -> Vec<&str> {
        list(plan, "figures").iter().filter_map(|figure| figure["id"].as_str()).collect()
    }

    #[test]
    fn list_style_ideas_are_proved_by_the_passages_they_cite() {
        let (source, knowledge) = live_run_fixture();
        let plan = json!({"figures": [
            live_chart("quarterly-revenue", "line", "time", "tỷ đồng", &QUARTERS, "s00g0000_p1"),
            live_chart("branch-visits", "ranked_bar", "names", "lượt khách", &BRANCHES, "s00g0000_p4"),
        ]});
        let mut ideas_only = plan.clone();
        discard_invalid_charts(&knowledge, &mut ideas_only, None, None);
        assert_eq!(kept_ids(&ideas_only), Vec::<&str>::new(), "today's rule alone drops both");
        let mut with_source = plan.clone();
        let dropped = discard_invalid_charts(&knowledge, &mut with_source, None, Some(&source));
        assert_eq!(dropped, Vec::<Value>::new());
        assert_eq!(kept_ids(&with_source), ["quarterly-revenue", "branch-visits"]);
        validate_figures(&knowledge, &with_source, None, None, Some(&source)).unwrap();
        assert!(validate_figures(&knowledge, &with_source, None, None, None).is_err());
    }

    #[test]
    fn source_passages_prove_only_what_a_cited_idea_cites() {
        let (source, knowledge) = live_run_fixture();
        let mut wrong = QUARTERS;
        wrong[1].1 = 4.9;
        let counters = [("Quầy A", 16.5), ("Quầy B", 12.0), ("Quầy C", 8.0)];
        let cases = [
            // a value stated nowhere in the cited idea or its passages
            (live_chart("nowhere", "line", "time", "tỷ đồng", &wrong, "s00g0000_p1"), 4.9, "tỷ đồng"),
            // the numbers stand in a passage that the cited idea does not cite
            (live_chart("not-cited", "ranked_bar", "names", "lượt khách", &BRANCHES, "s00g0000_p1"), 41200.0, "lượt khách"),
            // "16,5 tỷ đồng" is not 16.5 "đồng"
            (live_chart("scale-word", "ranked_bar", "names", "đồng", &counters, "counters"), 16.5, "đồng"),
            // the cited snippet id is not in the source
            (live_chart("lost-passage", "ranked_bar", "names", "lượt khách", &BRANCHES, "lost_passage"), 41200.0, "lượt khách"),
            // the idea cites no passage at all
            (live_chart("no-passage", "ranked_bar", "names", "lượt khách", &BRANCHES, "no_passage"), 41200.0, "lượt khách"),
        ];
        for (chart, value, unit) in cases {
            let id = chart["id"].as_str().unwrap().to_string();
            let mut plan = json!({"figures": [chart]});
            let dropped = discard_invalid_charts(&knowledge, &mut plan, None, Some(&source));
            assert_eq!(kept_ids(&plan), Vec::<&str>::new(), "{id}");
            assert_eq!(dropped.len(), 1, "{id}");
            assert_eq!(dropped[0]["reason"], "value_not_in_source", "{id}");
            assert_eq!(dropped[0]["value"], json!(value), "{id}");
            assert_eq!(dropped[0]["unit"], unit, "{id}");
        }
        // The same counts kept through the passage the idea does cite.
        let mut plan = json!({"figures": [live_chart("cited", "ranked_bar", "names", "lượt khách", &BRANCHES, "s00g0000_p4")]});
        let mut moved = knowledge.clone();
        moved["units"][5]["evidence"][0]["snippet_ids"] = json!(["s000006"]);
        let mut lost = plan.clone();
        lost["figures"][0] = live_chart("lost-passage", "ranked_bar", "names", "lượt khách", &BRANCHES, "lost_passage");
        assert!(discard_invalid_charts(&moved, &mut lost, None, Some(&source)).is_empty());
        assert!(discard_invalid_charts(&knowledge, &mut plan, None, Some(&source)).is_empty());
    }

    fn reasons(dropped: &[Value]) -> Vec<&str> {
        dropped.iter().map(|record| record["reason"].as_str().unwrap()).collect()
    }

    #[test]
    fn each_dropped_chart_is_recorded_with_a_closed_reason() {
        let (source, knowledge) = live_run_fixture();
        let good = live_chart("quarterly-revenue", "line", "time", "tỷ đồng", &QUARTERS, "s00g0000_p1");
        let mut form = good.clone();
        form["id"] = json!("x".repeat(100));
        form["chart"]["form"] = json!("unknown-form");
        let mut unknown_idea = good.clone();
        unknown_idea["id"] = json!("unknown-idea");
        unknown_idea["unit_ids"] = json!(["s00g0000_p1", "invented"]);
        let mut outside_figure = good.clone();
        outside_figure["id"] = json!("outside-figure");
        outside_figure["chart"]["series"][0]["values"][0]["unit_ids"] = json!(["s00g0000_p2"]);
        let mut value = good.clone();
        value["id"] = json!("value");
        value["chart"]["series"][0]["values"][2]["value"] = json!(5.8);
        let mut value_text = good.clone();
        value_text["id"] = json!("value-text");
        value_text["chart"]["series"][0]["values"][0]["text"] = json!("4,3 tỷ đồng");
        let mut plan = json!({"figures": [form, unknown_idea, outside_figure, value]});
        let dropped = discard_invalid_charts(&knowledge, &mut plan, None, Some(&source));
        assert_eq!(reasons(&dropped), ["form", "unit_ids", "unit_ids", "value_not_in_source"]);
        assert_eq!(dropped[0]["figure_id"].as_str().unwrap().chars().count(), 80);
        assert_eq!(dropped[0]["form"], "unknown-form");
        assert_eq!(dropped[3], json!({"figure_id": "value", "form": "line", "reason": "value_not_in_source",
            "value": 5.8, "unit": "tỷ đồng"}));
        assert!(dropped[..3].iter().all(|record| record.get("value").is_none() && record.get("unit").is_none()));

        let mut plan = json!({"figures": [value_text, good.clone(), good.clone()]});
        let dropped = discard_invalid_charts(&knowledge, &mut plan, None, Some(&source));
        assert_eq!(reasons(&dropped), ["value_text", "duplicate_id"]);
        assert_eq!(kept_ids(&plan), ["quarterly-revenue"]);

        // A supplied idea list narrower than the knowledge is also unit_ids.
        let allowed: std::collections::HashSet<String> = ["s00g0000_p4".to_string()].into();
        let mut plan = json!({"figures": [good.clone()]});
        let dropped = discard_invalid_charts(&knowledge, &mut plan, Some(&allowed), Some(&source));
        assert_eq!(reasons(&dropped), ["unit_ids"]);

        // The provider path records the charts that its normalising drops.
        let mut supplied = good.clone();
        supplied["chart"]["form_reason"] = json!("supplied by the model");
        let mut answer = json!({"figures": [supplied]});
        normalize_figure_set(&mut answer).unwrap();
        assert_eq!(answer["figures"], json!([]));
        assert_eq!(answer["dropped"], json!([{"figure_id": "quarterly-revenue", "form": "line", "reason": "form",
            "rule": "supplied_app_field"}]));
        let mut clean = json!({"figures": [good]});
        normalize_figure_set(&mut clean).unwrap();
        assert!(clean.get("dropped").is_none());

        assert_eq!(chart_drop_reason("A new rule nobody mapped", false), "other");
        assert_eq!(chart_drop_reason("A new rule nobody mapped", true), "form");
        assert!(CHART_DROP_REASONS.contains(&chart_drop_reason("A new rule nobody mapped", false)));
    }

    /// The provider path for one figure: the drop record, or None when kept.
    fn shape_drop(figure: Value) -> Option<Value> {
        let mut answer = json!({"figures": [figure]});
        normalize_figure_set(&mut answer).unwrap();
        answer.get("dropped").map(|dropped| dropped[0].clone())
    }

    #[test]
    fn a_shape_drop_names_the_rule_that_fired() {
        let good = live_chart("quarterly-revenue", "line", "time", "tỷ đồng", &QUARTERS, "s00g0000_p1");
        let with = |edit: &dyn Fn(&mut Value)| {
            let mut figure = good.clone();
            edit(&mut figure);
            figure
        };
        let long = |count: usize| json!("x".repeat(count));
        let cases: Vec<(&str, Value)> = vec![
            ("figure_keys", with(&|f| f["colour"] = json!("red"))),
            ("figure_id", with(&|f| f["id"] = long(41))),
            ("figure_title", with(&|f| f["title"] = json!(""))),
            ("figure_question", with(&|f| f["reader_question"] = long(201))),
            ("figure_caption", with(&|f| f["caption"] = long(401))),
            ("other_spec", with(&|f| f["process"] = json!({}))),
            ("chart_keys", with(&|f| f["chart"]["legend"] = json!(true))),
            ("supplied_app_field", with(&|f| f["chart"]["form_reason"] = json!("model text"))),
            ("unknown_form", with(&|f| f["chart"]["form"] = json!("radar"))),
            ("unknown_axis", with(&|f| f["chart"]["axis"] = json!(""))),
            ("finding_length", with(&|f| f["chart"]["finding"] = long(121))),
            ("unit_length", with(&|f| f["chart"]["unit"] = long(17))),
            ("highlight_length", with(&|f| f["chart"]["highlight"] = long(81))),
            ("note_length", with(&|f| f["chart"]["note"] = long(281))),
            ("categories", with(&|f| f["chart"]["categories"][1] = json!("Quý 1"))),
            ("series_count", with(&|f| f["chart"]["series"] = json!([]))),
            ("too_few_values", with(&|f| {
                f["chart"]["categories"] = json!(["Quý 1"]);
                f["chart"]["series"][0]["values"].as_array_mut().unwrap().truncate(1);
            })),
            ("series_keys", with(&|f| f["chart"]["series"][0]["colour"] = json!("red"))),
            ("series_unit_length", with(&|f| f["chart"]["series"][0]["unit"] = json!(5))),
            ("series_unit_differs", with(&|f| f["chart"]["series"][0]["unit"] = json!("đồng"))),
            ("series_labels", with(&|f| {
                let series = f["chart"]["series"][0].clone();
                f["chart"]["series"] = json!([series.clone(), series]);
            })),
            ("values_per_category", with(&|f| {
                f["chart"]["series"][0]["values"].as_array_mut().unwrap().pop();
            })),
            ("value_keys", with(&|f| f["chart"]["series"][0]["values"][0]["note"] = json!("x"))),
            ("value_number", with(&|f| f["chart"]["series"][0]["values"][0]["value"] = json!("4,2"))),
            ("value_origin", with(&|f| f["chart"]["series"][0]["values"][0]["origin"] = json!("background"))),
            ("value_text", with(&|f| f["chart"]["series"][0]["values"][0]["text"] = json!(4.2))),
            ("highlight_unknown", with(&|f| f["chart"]["highlight"] = json!("Quý 9"))),
        ];
        let mut no_fit = chart_case("scatter", "names", &[&[1., 2., 3.], &[2., 4., 6.]])["figures"][0].clone();
        no_fit["chart"]["series"][1]["unit"] = json!("seconds");
        let mut seen = std::collections::HashSet::new();
        for (rule, figure) in cases.into_iter().chain([("no_form_fits", no_fit)]) {
            let record = shape_drop(figure).unwrap_or_else(|| panic!("{rule}: kept"));
            assert_eq!(record["reason"], "form", "{rule}: {record}");
            assert_eq!(record["rule"], rule, "{record}");
            assert!(CHART_DROP_RULES.contains(&rule));
            seen.insert(rule);
        }
        assert_eq!(seen.len(), 28);
        assert!(shape_drop(good).is_none());
    }

    #[test]
    fn only_shape_drops_carry_a_rule_and_unmapped_errors_are_unspecified() {
        let (source, knowledge) = live_run_fixture();
        let good = live_chart("quarterly-revenue", "line", "time", "tỷ đồng", &QUARTERS, "s00g0000_p1");
        let mut value = good.clone();
        value["id"] = json!("value");
        value["chart"]["series"][0]["values"][2]["value"] = json!(5.8);
        let mut cites = good.clone();
        cites["id"] = json!("cites");
        cites["unit_ids"] = json!(["invented"]);
        let mut shape = good.clone();
        shape["id"] = json!("shape");
        shape["chart"]["axis"] = json!("");
        let mut plan = json!({"figures": [value, cites, shape]});
        let dropped = discard_invalid_charts(&knowledge, &mut plan, None, Some(&source));
        assert_eq!(reasons(&dropped), ["value_not_in_source", "unit_ids", "form"]);
        assert!(dropped[0].get("rule").is_none() && dropped[1].get("rule").is_none());
        assert_eq!(dropped[2]["rule"], "unknown_axis");
        // The check path after normalising: the closed mapping, with
        // `unspecified` only for a message nobody mapped.
        assert_eq!(checked_chart_rule("Chart value must be numeric"), "value_number");
        assert_eq!(checked_chart_rule("A new rule nobody mapped"), "unspecified");
        let other = chart_drop_record("x", None, "A new rule nobody mapped", false, "unspecified");
        assert_eq!(other, json!({"figure_id": "x", "reason": "other", "rule": "unspecified"}));
        // A stored record written before C5e has no rule and stays valid.
        let old = json!({"figure_id": "revenue_q", "form": "line", "reason": "form"});
        let mut saved = json!({"figures": [], "schema_version": SCHEMA_VERSION, "dropped": [old.clone()]});
        normalize_figure_plan(&mut saved).unwrap();
        assert_eq!(saved["dropped"], json!([old]));
    }

    #[test]
    fn a_harmless_series_unit_is_removed_and_a_different_one_drops_the_chart() {
        let good = live_chart("quarterly-revenue", "line", "time", "tỷ đồng", &QUARTERS, "s00g0000_p1");
        let mut expected = json!({"figures": [good.clone()]});
        normalize_figure_set(&mut expected).unwrap();
        for unit in ["", "tỷ đồng", "  tỷ đồng "] {
            let mut figure = good.clone();
            figure["chart"]["series"][0]["unit"] = json!(unit);
            let mut answer = json!({"figures": [figure]});
            normalize_figure_set(&mut answer).unwrap();
            assert_eq!(answer, expected, "{unit:?}");
            assert_eq!(serde_json::to_string(&answer).unwrap(), serde_json::to_string(&expected).unwrap());
            normalize_figure_plan(&mut answer).unwrap();
            assert!(answer["figures"][0]["chart"]["series"][0].get("unit").is_none());
        }
        let mut differs = good.clone();
        differs["chart"]["series"][0]["unit"] = json!("đồng");
        let record = shape_drop(differs).unwrap();
        assert_eq!(record, json!({"figure_id": "quarterly-revenue", "form": "line", "reason": "form",
            "rule": "series_unit_differs"}));
        // Scatter keeps its own series units, unchanged.
        let mut scatter = chart_case("scatter", "names", &[&[1., 2., 3., 4., 5., 6.], &[2., 4., 6., 8., 10., 12.]]);
        scatter["figures"][0]["chart"]["series"][1]["unit"] = json!("seconds");
        scatter["figures"][0]["chart"]["series"][0]["unit"] = json!("");
        normalize_figure_set(&mut scatter).unwrap();
        assert_eq!(scatter["figures"][0]["chart"]["form"], "scatter");
        assert_eq!(scatter["figures"][0]["chart"]["series"][0]["unit"], "");
        assert_eq!(scatter["figures"][0]["chart"]["series"][1]["unit"], "seconds");
    }

    #[test]
    fn a_saved_plan_keeps_its_dropped_record_and_readers_ignore_it() {
        let (source, knowledge) = live_run_fixture();
        let good = live_chart("quarterly-revenue", "line", "time", "tỷ đồng", &QUARTERS, "s00g0000_p1");
        let record = json!({"figure_id": "branch-visits", "form": "ranked_bar", "reason": "value_not_in_source",
            "value": 33500.0, "unit": "lượt khách"});
        let mut plan = json!({"figures": [good.clone()], "schema_version": SCHEMA_VERSION, "dropped": [record.clone()]});
        normalize_figure_plan(&mut plan).unwrap();
        assert_eq!(plan["dropped"], json!([record]));
        validate_figures(&knowledge, &plan, None, None, Some(&source)).unwrap();
        let mut without = json!({"figures": [good], "dropped": []});
        normalize_figure_plan(&mut without).unwrap();
        assert_eq!(without, json!({"figures": [without["figures"][0].clone()], "schema_version": SCHEMA_VERSION}));
        let mut bad = json!({"figures": [], "dropped": "text"});
        assert!(normalize_figure_plan(&mut bad).is_err());
    }

    fn chart_case(form: &str, axis: &str, series: &[&[f64]]) -> Value {
        let (_, mut plan) = ranked_chart_fixture();
        let chart = &mut plan["figures"][0]["chart"];
        chart["form"] = json!(form);
        chart["axis"] = json!(axis);
        chart["categories"] = json!((1..=series[0].len()).map(|i| format!("Category {i}")).collect::<Vec<_>>());
        chart["series"] = json!(series.iter().enumerate().map(|(index, values)| json!({
            "label": format!("Measure {}", index + 1),
            "values": values.iter().map(|value| json!({"value": value, "origin": "illustrative", "unit_ids": ["a"]})).collect::<Vec<_>>()
        })).collect::<Vec<_>>());
        chart.as_object_mut().unwrap().remove("highlight");
        plan
    }

    #[test]
    fn chart_selection_records_a_pie_switch_without_changing_the_data() {
        let mut plan = chart_case("pie", "names", &[&[40., 20., 15., 9., 6., 4., 3., 2., 1.]]);
        let original = plan["figures"][0]["chart"].clone();
        normalize_figure_set(&mut plan).unwrap();
        assert_eq!(plan["figures"][0]["chart"]["form"], "ranked_bar");
        assert_eq!(plan["figures"][0]["chart"]["first_form"], "pie");
        assert_eq!(plan["figures"][0]["chart"]["form_reason"], "pie -> ranked bar: 9 parts, more than 5");
        assert_eq!(plan["figures"][0]["chart"]["categories"], original["categories"]);
        assert_eq!(plan["figures"][0]["chart"]["series"], original["series"]);
        normalize_figure_plan(&mut plan).unwrap();
        assert_eq!(plan["figures"][0]["chart"]["first_form"], "pie");
    }

    macro_rules! chart_switch {
        ($name:ident, $first:literal, $axis:literal, $unit:literal, $series:expr, $final:literal, $reason:literal) => {
            #[test]
            fn $name() {
                let mut plan = chart_case($first, $axis, $series);
                plan["figures"][0]["chart"]["unit"] = json!($unit);
                let original = plan["figures"][0]["chart"].clone();
                normalize_figure_plan(&mut plan).unwrap();
                let chart = &plan["figures"][0]["chart"];
                assert_eq!(chart["first_form"], $first);
                assert_eq!(chart["form"], $final);
                assert!(chart["form_reason"].as_str().unwrap().ends_with($reason), "{chart}");
                assert_eq!(chart["categories"], original["categories"]);
                assert_eq!(chart["series"], original["series"]);
            }
        };
    }

    chart_switch!(chart_ranked_time_series, "ranked_bar", "time", "kg", &[&[1., 2., 3., 4.]], "line", "ordered in time");
    chart_switch!(chart_short_ranked_time_series, "ranked_bar", "time", "kg", &[&[1., 2., 3.]], "grouped_column", "ordered in time");
    chart_switch!(chart_short_line, "line", "time", "kg", &[&[1., 2., 3.]], "grouped_column", "fewer than 4");
    chart_switch!(chart_unordered_line, "line", "names", "kg", &[&[1., 2., 3., 4.]], "grouped_column", "axis must describe time");
    chart_switch!(chart_multi_series_area, "area", "time", "kg", &[&[1., 2., 3., 4.], &[2., 4., 6., 8.]], "line", "more than 1");
    chart_switch!(chart_many_moments, "before_and_after", "time", "kg", &[&[1., 2., 3., 4.], &[2., 4., 6., 8.], &[3., 6., 9., 12.]], "line", "more than 2");
    chart_switch!(chart_unbalanced_waterfall, "waterfall", "steps", "kg", &[&[8., -1., 5.]], "ranked_bar", "do not add to the result");
    chart_switch!(chart_negative_pie, "pie", "names", "kg", &[&[10., 6., -2.]], "ranked_bar", "negative number");
    chart_switch!(chart_bad_percent_pie, "pie", "names", "%", &[&[58., 22., 12.]], "ranked_bar", "differs from 100");
    chart_switch!(chart_tied_pie, "pie", "names", "%", &[&[41., 40., 19.]], "ranked_bar", "too close in share");
    chart_switch!(chart_tied_donut, "donut", "names", "%", &[&[41., 40., 19.]], "share_bar", "too close in share");
    chart_switch!(chart_crowded_donut, "donut", "names", "kg", &[&[41., 32., 15., 9., 8., 3., 1.]], "ranked_bar", "more than 5");
    chart_switch!(chart_crowded_share_bar, "share_bar", "names", "kg", &[&[41., 32., 15., 9., 8., 3., 1.]], "ranked_bar", "more than 6");
    chart_switch!(chart_small_scatter, "scatter", "names", "kg", &[&[1., 2., 3.], &[2., 4., 6.]], "grouped_column", "fewer than 6");
    chart_switch!(chart_negative_stack, "stacked_column", "names", "kg", &[&[1., 2., 3.], &[2., -4., 6.]], "grouped_column", "negative number");

    #[test]
    fn chart_with_no_compatible_form_is_discarded() {
        let mut plan = chart_case("scatter", "names", &[&[1., 2., 3.], &[2., 4., 6.]]);
        plan["figures"][0]["chart"]["series"][1]["unit"] = json!("seconds");
        normalize_figure_set(&mut plan).unwrap();
        assert_eq!(plan["figures"], json!([]));
    }

    #[test]
    fn provider_cannot_supply_the_stored_chart_reason() {
        let (_, mut plan) = ranked_chart_fixture();
        plan["figures"][0]["chart"]["form_reason"] = json!("supplied by the model");
        normalize_figure_set(&mut plan).unwrap();
        assert_eq!(plan["figures"], json!([]));
    }

    #[test]
    fn scatter_checks_the_source_units_separately() {
        let (mut knowledge, _) = ranked_chart_fixture();
        knowledge["units"][0]["summary"] = json!("We measured 24 kg and waited 5 seconds.");
        let mut plan = chart_case("scatter", "names", &[&[24.; 6], &[5.; 6]]);
        let chart = &mut plan["figures"][0]["chart"];
        chart["series"][1]["unit"] = json!("seconds");
        for item in chart["series"].as_array_mut().unwrap() {
            item["values"][0]["origin"] = json!("source");
        }
        normalize_figure_plan(&mut plan).unwrap();
        validate_figures(&knowledge, &plan, None, None, None).unwrap();
        plan["figures"][0]["chart"]["series"][1]["unit"] = json!("litres");
        assert!(validate_figures(&knowledge, &plan, None, None, None).is_err());
    }

    #[test]
    fn two_values_are_allowed_only_for_before_and_after() {
        let (knowledge, _) = ranked_chart_fixture();
        let mut plan = chart_case("ranked_bar", "names", &[&[16.5], &[24.]]);
        assert!(normalize_figure_plan(&mut plan).is_err());
        plan["figures"][0]["chart"]["form"] = json!("before_and_after");
        normalize_figure_plan(&mut plan).unwrap();
        validate_figures(&knowledge, &plan, None, None, None).unwrap();
    }

    #[test]
    fn figure_output_discards_bad_chart_shape_without_losing_other_figures() {
        let (_, mut plan) = ranked_chart_fixture();
        let good = plan["figures"][0].clone();
        let mut bad = good.clone();
        bad["id"] = json!("bad");
        bad["chart"]["form"] = json!("unknown-form");
        plan["figures"] = json!([bad, good]);
        normalize_figure_set(&mut plan).unwrap();
        assert_eq!(plan["figures"].as_array().unwrap().len(), 1);
        assert_eq!(plan["figures"][0]["id"], "sales");
    }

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

    // --- ai-illustrations I1: the `picture` key and the picture layout of a saved slide ---

    fn picture_slide(title: &str, id: &str) -> Value {
        json!({"layout": "picture", "title": title, "points": ["A", "B"], "unit_ids": ["u"], "picture": id})
    }

    /// AC-I9: a slide without the key keeps the saved form it always had, byte for byte.
    #[test]
    fn a_slide_without_a_picture_saves_the_same_bytes_as_before() {
        let mut plain = saved_plan(vec![points_slide("T", json!(["u"]))]);
        normalize_lecture_plan(&mut plain).unwrap();
        assert_eq!(
            plain["parts"][0]["slides"][0].to_string(),
            r#"{"layout":"points","title":"T","points":["A"],"columns":[],"entries":[],"unit_ids":["u"],"notes":"","hidden":false,"title_hidden":false}"#
        );
        let mut added = points_slide("Mine", json!([]));
        added["added"] = json!(true);
        added["placeholders"] = json!(["title"]);
        let mut plan = saved_plan(vec![added]);
        normalize_lecture_plan(&mut plan).unwrap();
        assert_eq!(
            plan["parts"][0]["slides"][0].to_string(),
            r#"{"layout":"points","title":"Mine","points":["A"],"columns":[],"entries":[],"unit_ids":[],"notes":"","hidden":false,"title_hidden":false,"added":true,"placeholders":["title"]}"#
        );
        // A null is no picture.
        let mut with_null = points_slide("T", json!(["u"]));
        with_null["picture"] = Value::Null;
        let mut plan = saved_plan(vec![with_null]);
        normalize_lecture_plan(&mut plan).unwrap();
        assert!(plan["parts"][0]["slides"][0].get("picture").is_none());
    }

    /// AC-M3, AC-M8: a moved part of a slide is kept as an offset from its layout place, with the layout it was moved
    /// on. Only a slide that carries one writes it, last, and a plan that nobody rearranged keeps its bytes.
    #[test]
    fn a_saved_slide_keeps_the_offsets_of_its_moved_parts_and_a_draft_has_none() {
        let mut moved = points_slide("T", json!(["u"]));
        moved["offsets"] = json!({"title": [16, -8], "list": [0, 0], "on": "bullets-2"});
        let mut plan = saved_plan(vec![moved, points_slide("U", json!(["u"]))]);
        plan["offsets"] = json!({"recap": {"on": "bullets-3", "title": [0, 24]}, "part-1": {"on": "section-2"}});
        normalize_lecture_plan(&mut plan).unwrap();
        let slides = plan["parts"][0]["slides"].clone();
        assert_eq!(slides[0]["offsets"].to_string(), r#"{"on":"bullets-2","title":[16,-8]}"#);
        assert_eq!(slides[0].as_object().unwrap().keys().last().unwrap(), "offsets");
        assert!(slides[1].get("offsets").is_none());
        assert_eq!(plan["offsets"].to_string(), r#"{"recap":{"on":"bullets-3","title":[0,24]}}"#);
        assert_eq!(plan.as_object().unwrap().keys().last().unwrap(), "offsets");
        let saved = plan.clone();
        normalize_lecture_plan(&mut plan).unwrap();
        assert_eq!(plan, saved);
        // An empty map is no map, on a slide and on the deck.
        let mut plan = saved_plan(vec![points_slide("T", json!(["u"]))]);
        let mut same = plan.clone();
        plan["offsets"] = json!({});
        plan["parts"][0]["slides"][0]["offsets"] = json!({"on": "bullets-2"});
        normalize_lecture_plan(&mut plan).unwrap();
        normalize_lecture_plan(&mut same).unwrap();
        assert_eq!(plan.to_string(), same.to_string());
        for bad in [json!([1, 2]), json!({"on": "bullets-2", "point": [1, 2]}), json!({"on": "bullets-2", "title": [1]}), json!({"title": [8, 8]}),
                    json!({"on": "a\"b", "title": [8, 8]}), json!({"on": "bullets-2", "title": [1281, 0]}), json!({"on": "bullets-2", "title": [1.5, 0]})] {
            let mut slide = points_slide("T", json!(["u"]));
            slide["offsets"] = bad.clone();
            assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err(), "{bad}");
        }
        let mut plan = saved_plan(vec![points_slide("T", json!(["u"]))]);
        plan["offsets"] = json!({"a frame": {"on": "bullets-3", "title": [0, 24]}});
        assert!(normalize_lecture_plan(&mut plan).is_err());
        assert!(["title", "recap-2", "figure-3", "part-0"].into_iter().all(is_frame_name));
        assert!(!["part", "screen", "recap-", "recap-123", "recap-x", "0.1", ""].into_iter().any(is_frame_name));
        // The AI's own slides cannot carry one.
        let mut draft = points_slide("T", json!(["u"]));
        draft["offsets"] = json!({"on": "bullets-2", "title": [16, -8]});
        assert!(normalize_lecture_parts(&mut json!({"parts": [{"chapter_id": "overview", "slides": [draft.clone()]}]})).is_err());
        assert!(normalize_added_slides(&mut json!({"slides": [draft]})).is_err());
    }

    #[test]
    fn a_saved_slide_may_hold_the_id_of_a_picture_and_keeps_it_last() {
        let mut plan = saved_plan(vec![picture_slide("Look", "pic-12")]);
        normalize_lecture_plan(&mut plan).unwrap();
        let slide = &plan["parts"][0]["slides"][0];
        assert_eq!(slide["layout"], "picture");
        assert_eq!(slide["picture"], "pic-12");
        assert_eq!(slide.as_object().unwrap().keys().last().unwrap(), "picture");
        assert_eq!(
            slide.to_string(),
            r#"{"layout":"picture","title":"Look","points":["A","B"],"columns":[],"entries":[],"unit_ids":["u"],"notes":"","hidden":false,"title_hidden":false,"picture":"pic-12"}"#
        );
        // Reading what was saved gives the same record.
        let saved = plan.clone();
        normalize_lecture_plan(&mut plan).unwrap();
        assert_eq!(plan, saved);
        // An added slide, a hidden one and one without a title keep the key too.
        let mut added = picture_slide("Look", "pic-1");
        added["added"] = json!(true);
        added["hidden"] = json!(true);
        added["placeholders"] = json!(["title"]);
        let mut plan = saved_plan(vec![added]);
        normalize_lecture_plan(&mut plan).unwrap();
        assert_eq!(plan["parts"][0]["slides"][0]["picture"], "pic-1");
    }

    #[test]
    fn the_id_of_a_picture_follows_one_strict_grammar() {
        assert!(is_picture_id("pic-1") && is_picture_id("pic-000123") && is_picture_id("pic-123456789"));
        for bad in [
            "", "pic-", "pic", "pic-x", "pic-1x", "PIC-1", "Pic-1", "pic_1", "pic1", "pic--1", "pic-1.svg", "pic-1.jpg",
            "../pic-1", "pic-1/../x", "pic-1/", "/pic-1", "pic-1\\x", "C:pic-1", " pic-1", "pic-1 ", "pic-1\n", "pic-1\0",
            "pic-\u{ff11}", "pic-\u{0661}", "pic-1234567890", "pic-+1", "pic--", "screen-000001", "u", "pic-1;rm", "pic-1\u{200b}",
        ] {
            assert!(!is_picture_id(bad), "{bad:?} is not an id");
            // Reading a saved plan trims every text first, as it always did; what is left must be an id.
            let mut plan = saved_plan(vec![picture_slide("Look", bad)]);
            assert_eq!(normalize_lecture_plan(&mut plan).is_err(), !is_picture_id(bad.trim()), "{bad:?} in a saved slide");
        }
        for not_text in [json!(1), json!(true), json!(["pic-1"]), json!({"id": "pic-1"})] {
            let mut slide = picture_slide("Look", "pic-1");
            slide["picture"] = not_text.clone();
            assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err(), "{not_text} is not an id");
        }
    }

    #[test]
    fn the_picture_layout_and_the_picture_key_go_together() {
        // The key needs the layout, and the layout needs the key.
        let mut slide = points_slide("T", json!(["u"]));
        slide["picture"] = json!("pic-1");
        assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err(), "a points slide holds no picture");
        let mut slide = picture_slide("T", "pic-1");
        slide.as_object_mut().unwrap().remove("picture");
        assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err(), "a picture slide holds a picture");
        // Points: one to four, and nothing else.
        for count in [1usize, 2, 3, 4] {
            let mut slide = picture_slide("T", "pic-1");
            slide["points"] = json!((0..count).map(|n| format!("P{n}")).collect::<Vec<_>>());
            normalize_lecture_plan(&mut saved_plan(vec![slide])).unwrap();
        }
        for count in [0usize, 5, 6] {
            let mut slide = picture_slide("T", "pic-1");
            slide["points"] = json!((0..count).map(|n| format!("P{n}")).collect::<Vec<_>>());
            assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err(), "{count} points");
        }
        let mut slide = picture_slide("T", "pic-1");
        slide["columns"] = json!([{"heading": "H", "points": ["a"]}, {"heading": "I", "points": ["b"]}]);
        assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err());
        let mut slide = picture_slide("T", "pic-1");
        slide["entries"] = json!([{"label": "1", "text": "one"}, {"label": "2", "text": "two"}]);
        assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err());
        // Every other layout still refuses the key.
        for layout in ["steps", "quote", "compare", "timeline", "stats"] {
            let mut slide = points_slide("T", json!(["u"]));
            slide["layout"] = json!(layout);
            slide["picture"] = json!("pic-1");
            assert!(normalize_lecture_plan(&mut saved_plan(vec![slide])).is_err(), "{layout}");
        }
    }

    /// The model never sees the picture key or the picture layout, and cannot write either (AC-I7 for the format).
    #[test]
    fn a_model_answer_cannot_set_a_picture_or_the_picture_layout() {
        let with_key = {
            let mut slide = points_slide("T", json!(["u"]));
            slide["picture"] = json!("pic-1");
            slide
        };
        let layout_only = {
            let mut slide = picture_slide("T", "pic-1");
            slide.as_object_mut().unwrap().remove("picture");
            slide
        };
        for slide in [with_key.clone(), picture_slide("T", "pic-1"), layout_only.clone()] {
            let mut draft = json!({"parts": [{"chapter_id": "c", "slides": [slide.clone()]}]});
            assert!(normalize_lecture_parts(&mut draft).is_err(), "the first draft: {slide}");
            let mut added = json!({"slides": [slide.clone()]});
            assert!(normalize_added_slides(&mut added).is_err(), "added slides: {slide}");
        }
        // The layout is refused as a choice, and the refusal does not offer it.
        let mut draft = json!({"parts": [{"chapter_id": "c", "slides": [layout_only]}]});
        let message = normalize_lecture_parts(&mut draft).unwrap_err();
        assert!(message.contains("layout must be one of") && !message.contains("picture"), "{message}");
        // A slide that is saved may hold both, as above.
        normalize_lecture_plan(&mut saved_plan(vec![picture_slide("T", "pic-1")])).unwrap();
        // What a model reads: the schemas and the skill text name no picture.
        for schema in [crate::schemas::lecture_parts(), crate::schemas::added_slides(), crate::schemas::lecture_frame()] {
            assert!(!schema.to_string().to_lowercase().contains("picture"));
        }
        assert!(!include_str!("../../skills/lecture-slides/SKILL.md").to_lowercase().contains("picture"));
    }

    /// AC-I10: a saved plan can name pictures; the ids it names are the ones the files must keep.
    #[test]
    fn the_pictures_a_plan_names_are_listed_in_deck_order() {
        let plan = saved_plan(vec![
            picture_slide("A", "pic-3"),
            points_slide("B", json!(["u"])),
            picture_slide("C", "pic-1"),
            picture_slide("D", "pic-3"),
        ]);
        assert_eq!(lecture_picture_ids(&plan), vec!["pic-3", "pic-1"]);
        assert!(lecture_picture_ids(&saved_plan(vec![points_slide("B", json!(["u"]))])).is_empty());
        assert!(lecture_picture_ids(&json!({})).is_empty());
        assert!(lecture_picture_ids(&Value::Null).is_empty());
        // A key that is not a well formed id is not listed: it names no file.
        let mut odd = picture_slide("E", "pic-1");
        odd["picture"] = json!("../x");
        assert!(lecture_picture_ids(&saved_plan(vec![odd])).is_empty());
    }

    /// AC-S6: figures on an added stats slide come from the presenter's content or its cited ideas.
    #[test]
    fn an_added_stats_figure_comes_from_the_content_or_the_cited_ideas() {
        let units = std::collections::HashMap::from([("u".to_string(), json!({"id": "u", "title": "Yield", "summary": "18% loss", "explanation": "", "evidence": []}))]);
        let slide = json!({"layout": "stats", "unit_ids": ["u"], "entries": [{"label": "18%", "text": "loss"}, {"label": "9 bar", "text": "pressure"}]});
        assert!(check_added_stats(&slide, &units, "Brew at 9 bar.").is_ok());
        assert!(check_added_stats(&slide, &units, "No figures here.").is_err());
    }

    // --- video-analysis F1: the screen track and the extended evidence rule ---

    fn screen_snippet(id: &str, second: f64) -> Value {
        let reading = json!({"kind": "table", "title": "Doanh thu", "items": [
            {"text": "Quý 1: 4,2 tỷ đồng", "number": "4,2", "unit": "tỷ đồng",
             "struck_out": false, "marked_rejected": false, "certain": true},
            {"text": "Bù lỗ cho nhà máy", "struck_out": true, "marked_rejected": false, "certain": true},
            {"text": "Phương án B", "struck_out": false, "marked_rejected": true, "certain": true}
        ]});
        crate::screen::accept_reading(&reading, id, second).unwrap()
    }

    fn pinned_transcript() -> Value {
        let mut value = transcript();
        value["retrieved_at"] = json!("2026-12-10T00:00:00+00:00");
        value
    }

    fn with_screen_track() -> Value {
        let mut source = pinned_transcript();
        source["screen_snippets"] = json!([screen_snippet("screen-000001", 1.0), screen_snippet("screen-000003", 3.0)]);
        normalize_transcript(&mut source).unwrap();
        source
    }

    fn grounded(evidence: Value) -> Value {
        json!({"id": "u1", "title": "T", "summary": "S", "evidence": evidence})
    }

    /// Scope point 4: a source without a screen track serialises and hashes as it did before
    /// this task. The two literals were produced by the code before the change.
    #[test]
    fn a_source_without_a_screen_track_keeps_its_bytes_and_hash() {
        let mut source = pinned_transcript();
        normalize_transcript(&mut source).unwrap();
        assert_eq!(source["content_hash"], "a158f6c3371ce80bc456efcecde92a1e8ef6c885b9e620ca2c6d286aab395448");
        assert_eq!(
            serde_json::to_string(&source).unwrap(),
            r#"{"schema_version":"1.1","source_id":"test","video_id":null,"url":null,"title":"Test","language":"en","origin":"import","snippets":[{"id":"s000001","text":"The bean loses moisture.","start":0.0,"end":2.0,"duration":null,"timing_basis":"unknown","speaker":null},{"id":"s000002","text":"Cracks appear at 196 C.","start":2.0,"end":4.0,"duration":null,"timing_basis":"unknown","speaker":null}],"metadata":{},"retrieved_at":"2026-12-10T00:00:00+00:00","content_hash":"a158f6c3371ce80bc456efcecde92a1e8ef6c885b9e620ca2c6d286aab395448"}"#
        );
        // No track, a null track and an empty track are the same source.
        for empty in [Value::Null, json!([])] {
            let mut other = pinned_transcript();
            other["screen_snippets"] = empty;
            normalize_transcript(&mut other).unwrap();
            assert_eq!(serde_json::to_string(&other).unwrap(), serde_json::to_string(&source).unwrap());
        }
    }

    /// The screen track is a field of its own: the caption snippets, their order and the hash
    /// do not move when it is present, and it survives a read back from disk.
    #[test]
    fn a_screen_track_leaves_the_captions_and_the_hash_untouched() {
        let mut plain = pinned_transcript();
        normalize_transcript(&mut plain).unwrap();
        let source = with_screen_track();
        assert_eq!(source["snippets"], plain["snippets"]);
        assert_eq!(source["content_hash"], plain["content_hash"]);
        assert_eq!(source.as_object().unwrap().keys().last().unwrap(), "screen_snippets");
        let mut without = source.clone();
        without.as_object_mut().unwrap().remove("screen_snippets");
        assert_eq!(serde_json::to_string(&without).unwrap(), serde_json::to_string(&plain).unwrap());
        assert_eq!(source["screen_snippets"][1]["id"], "screen-000003");
        assert_eq!(source["screen_snippets"][1]["timing_basis"], "screen");
        let mut read_back: Value = serde_json::from_str(&serde_json::to_string(&source).unwrap()).unwrap();
        normalize_transcript(&mut read_back).unwrap();
        assert_eq!(serde_json::to_string(&read_back).unwrap(), serde_json::to_string(&source).unwrap());
    }

    #[test]
    fn a_screen_track_is_checked_when_the_source_is_normalised() {
        let rejected = |track: Value, caption_id: &str| {
            let mut source = pinned_transcript();
            source["snippets"][0]["id"] = json!(caption_id);
            source["screen_snippets"] = track;
            normalize_transcript(&mut source).unwrap_err()
        };
        // A caption snippet and a screen snippet cannot share an id.
        assert_eq!(
            rejected(json!([screen_snippet("screen-000001", 1.0)]), "screen-000001"),
            "A screen snippet ID is also a caption snippet ID"
        );
        assert_eq!(
            rejected(json!([screen_snippet("screen-000001", 1.0), screen_snippet("screen-000001", 2.0)]), "s000001"),
            "Duplicate screen snippet IDs"
        );
        assert_eq!(rejected(json!("text"), "s000001"), "screen_snippets must be a list");
        let mut caption_like = screen_snippet("screen-000001", 1.0);
        caption_like["id"] = json!("s000009");
        assert_eq!(rejected(json!([caption_like]), "s000001"), "A screen snippet needs a screen snippet id");
        // A caption snippet still cannot claim the screen timing basis.
        let mut source = pinned_transcript();
        source["snippets"][0]["timing_basis"] = json!("screen");
        assert!(normalize_transcript(&mut source).is_err());
    }

    /// Characterisation: the caption evidence rule gives the same answers and the same
    /// messages as before, with and without a screen track in the source.
    #[test]
    fn caption_evidence_is_judged_as_before_with_and_without_a_screen_track() {
        let mut plain = pinned_transcript();
        normalize_transcript(&mut plain).unwrap();
        for source in [plain, with_screen_track()] {
            let check = |ids: Value, quote: &str| {
                validate_grounding(&source, &[grounded(json!([{"snippet_ids": ids, "quote": quote}]))], &[])
            };
            assert_eq!(check(json!(["s000001"]), "the bean  LOSES moisture."), Ok(()));
            assert_eq!(check(json!(["s000001", "s000002"]), "loses moisture. Cracks appear"), Ok(()));
            assert_eq!(check(json!(["s000001"]), ""), Ok(()));
            assert_eq!(check(json!(["s000009"]), "x").unwrap_err(), "u1 references missing source snippets");
            assert_eq!(check(json!([]), "x").unwrap_err(), "u1 references missing source snippets");
            for ids in [json!(["s000002", "s000001"]), json!(["s000001", "s000001"])] {
                assert_eq!(
                    check(ids, "The bean loses moisture.").unwrap_err(),
                    "u1 evidence must cite a contiguous source span in original order"
                );
            }
            assert_eq!(
                check(json!(["s000001"]), "Cracks appear").unwrap_err(),
                "u1 quote is not present in its original source span"
            );
            assert_eq!(validate_grounding(&source, &[grounded(json!([]))], &[]), Ok(()));
        }
    }

    /// AC-F3: an evidence entry cites a contiguous caption span or exactly one screen snippet.
    #[test]
    fn a_screen_evidence_entry_cites_exactly_one_screen_snippet() {
        let source = with_screen_track();
        let check = |ids: Value, quote: &str| {
            validate_grounding(&source, &[grounded(json!([{"snippet_ids": ids, "quote": quote}]))], &[])
        };
        assert_eq!(check(json!(["screen-000001"]), "Quý 1: 4,2 tỷ đồng"), Ok(()));
        assert_eq!(check(json!(["screen-000003"]), "4,2 TỶ  đồng"), Ok(()));
        // An idea may hold a caption entry and a screen entry side by side.
        let both = grounded(json!([
            {"snippet_ids": ["s000001", "s000002"], "quote": "The bean loses moisture."},
            {"snippet_ids": ["screen-000001"], "quote": "4,2 tỷ đồng"}
        ]));
        assert_eq!(validate_grounding(&source, &[both.clone()], &[both]), Ok(()));
        for mixed in [json!(["s000001", "screen-000001"]), json!(["screen-000001", "s000002"]),
            json!(["s000001", "screen-000001", "s000002"])] {
            assert_eq!(
                check(mixed, "The bean loses moisture.").unwrap_err(),
                "u1 evidence must not mix caption and screen snippets"
            );
        }
        for two in [json!(["screen-000001", "screen-000003"]), json!(["screen-000001", "screen-000001"])] {
            assert_eq!(
                check(two, "4,2 tỷ đồng").unwrap_err(),
                "u1 evidence must cite exactly one screen snippet"
            );
        }
        assert_eq!(
            check(json!(["screen-000002"]), "4,2 tỷ đồng").unwrap_err(),
            "u1 references missing source snippets"
        );
        assert_eq!(
            check(json!(["screen-000001", "screen-000002"]), "4,2 tỷ đồng").unwrap_err(),
            "u1 references missing source snippets"
        );
    }

    /// The quote of a screen entry: verbatim inside one item that may be cited, and not empty.
    #[test]
    fn a_screen_quote_must_be_verbatim_in_one_citable_item() {
        let source = with_screen_track();
        let check = |quote: &str| {
            validate_grounding(&source, &[grounded(json!([{"snippet_ids": ["screen-000001"], "quote": quote}]))], &[])
                .unwrap_err()
        };
        let not_printed = "u1 screen quote is not printed verbatim in one item of its screen snippet";
        let flagged = "u1 screen quote comes from a struck-out, rejected or uncertain screen item";
        assert_eq!(check("Quý 1: 4,3 tỷ đồng"), not_printed);
        assert_eq!(check("tỷ đồng Bù lỗ"), not_printed);
        assert_eq!(check("The bean loses moisture."), not_printed);
        assert_eq!(check("Doanh thu"), not_printed);
        assert_eq!(check("Bù lỗ cho nhà máy"), flagged);
        assert_eq!(check("Phương án B"), flagged);
        assert_eq!(check(""), "u1 screen quote is empty");
        assert_eq!(check("  "), "u1 screen quote is empty");
        // An item that a stored source marks uncertain is not citable either.
        let mut uncertain = source.clone();
        uncertain["screen_snippets"][0]["items"][0]["certain"] = json!(false);
        let unit = grounded(json!([{"snippet_ids": ["screen-000001"], "quote": "4,2 tỷ đồng"}]));
        assert_eq!(validate_grounding(&uncertain, &[unit], &[]).unwrap_err(), flagged);
    }

    /// Screen snippets are outside the caption sequence: coverage and sections count the
    /// captions only, exactly as without the track.
    #[test]
    fn a_bundle_counts_only_captions_for_coverage_and_sections() {
        let source = with_screen_track();
        let knowledge = |coverage: Value, section_ids: Value| {
            let mut knowledge = json!({
                "source_id": "test", "language": "en", "main_question": "Q?", "main_conclusion": "A.",
                "overview_ids": ["u1"],
                "units": [{"id": "u1", "title": "Moisture", "summary": "Beans dry.", "evidence": [
                    {"snippet_ids": ["s000001"], "quote": "The bean loses moisture."},
                    {"snippet_ids": ["screen-000001"], "quote": "4,2 tỷ đồng"}
                ]}],
                "sections": [{"id": "sec1", "title": "T", "snippet_ids": section_ids, "unit_ids": ["u1"],
                    "role": "substantive", "depth": "basic"}],
                "source_coverage": coverage
            });
            normalize_knowledge(&mut knowledge).unwrap();
            knowledge
        };
        let mut presentation = json!({
            "visuals": [{"id": "v1", "type": "concept_map", "title": "Map", "reader_question": "Q?", "rationale": "R", "node_ids": ["u1"]}]
        });
        normalize_presentation(&mut presentation).unwrap();
        let captions = json!(["s000001", "s000002"]);
        validate_bundle(&source, &knowledge(captions.clone(), captions.clone()), &presentation).unwrap();
        assert_eq!(
            validate_bundle(&source, &knowledge(json!(["s000001", "s000002", "screen-000001"]), captions.clone()), &presentation).unwrap_err(),
            "Knowledge source coverage is incomplete"
        );
        assert_eq!(
            validate_bundle(&source, &knowledge(captions, json!(["s000001", "s000002", "screen-000001"])), &presentation).unwrap_err(),
            "Section references unknown snippets"
        );
    }

    // --- video-analysis F4: the additions field of the screen pass ---

    /// A source with a screen track, a normalised knowledge, and the additions that the screen pass
    /// keeps for it (one detail on idea u1).
    fn knowledge_and_additions() -> (Value, Value, Vec<Value>) {
        let source = with_screen_track();
        let mut knowledge = json!({
            "source_id": "test", "language": "vi", "main_question": "Q?", "main_conclusion": "A.",
            "overview_ids": ["u1"],
            "units": [{"id": "u1", "title": "Doanh thu", "summary": "Doanh thu quý 1 đạt mức cao.", "evidence": [
                {"snippet_ids": ["s000001"], "quote": "The bean loses moisture."}
            ]}],
            "sections": [{"id": "sec1", "title": "T", "snippet_ids": ["s000001", "s000002"], "unit_ids": ["u1"],
                "role": "substantive", "depth": "basic"}],
            "source_coverage": ["s000001", "s000002"]
        });
        normalize_knowledge(&mut knowledge).unwrap();
        let answer = json!({"additions": [{"kind": "detail", "idea_id": "u1", "screen_id": "screen-000001", "item_indexes": [0]}]});
        let outcome = crate::screen_additions::build(&source, &knowledge, &[answer]);
        assert_eq!(outcome.additions.len(), 1, "{:?}", outcome.counts);
        assert_eq!(outcome.additions[0]["kind"], "detail");
        (source, knowledge, outcome.additions)
    }

    /// A piece without additions, or whose pass kept nothing, has the bytes it always had: the
    /// field is not written as null or as an empty list.
    #[test]
    fn a_knowledge_without_additions_normalises_to_the_same_bytes_as_before() {
        let (_, knowledge, _) = knowledge_and_additions();
        let plain = serde_json::to_string(&knowledge).unwrap();
        assert!(!plain.contains("screen_additions"));
        for empty in [Value::Null, json!([])] {
            let mut other = knowledge.clone();
            other["screen_additions"] = empty;
            normalize_knowledge(&mut other).unwrap();
            assert_eq!(serde_json::to_string(&other).unwrap(), plain);
        }
    }

    #[test]
    fn the_additions_field_stays_last_and_unchanged_when_a_piece_is_normalised() {
        let (_, knowledge, additions) = knowledge_and_additions();
        let mut stored = crate::screen_additions::with_additions(&knowledge, &additions).unwrap();
        let before = serde_json::to_string(&stored).unwrap();
        assert_eq!(stored.as_object().unwrap().keys().last().unwrap(), "screen_additions");
        normalize_knowledge(&mut stored).unwrap();
        assert_eq!(serde_json::to_string(&stored).unwrap(), before);
        let mut read_back: Value = serde_json::from_str(&before).unwrap();
        normalize_knowledge(&mut read_back).unwrap();
        assert_eq!(serde_json::to_string(&read_back).unwrap(), before);
        // Without the field, the same bytes as the piece before the pass.
        let mut without = stored.clone();
        without.as_object_mut().unwrap().shift_remove("screen_additions");
        assert_eq!(serde_json::to_string(&without).unwrap(), serde_json::to_string(&knowledge).unwrap());
    }

    #[test]
    fn a_knowledge_with_a_malformed_additions_field_is_refused() {
        let (_, knowledge, additions) = knowledge_and_additions();
        for change in [
            |value: &mut Value| value["screen_additions"][0]["status"] = json!("source"),
            |value: &mut Value| value["screen_additions"][0]["kind"] = json!("delete"),
            |value: &mut Value| value["screen_additions"] = json!({}),
            |value: &mut Value| value["screen_additions"][0]["evidence"] = json!([]),
            // The old shape: a text that the model wrote is not a field of a stored addition.
            |value: &mut Value| value["screen_additions"][0]["text"] = json!("Bảng ghi quý 1."),
            |value: &mut Value| value["screen_additions"][0]["items"][0]["text"] = json!("Khác"),
        ] {
            let mut stored = crate::screen_additions::with_additions(&knowledge, &additions).unwrap();
            change(&mut stored);
            assert!(normalize_knowledge(&mut stored).is_err());
        }
        let mut extra = knowledge.clone();
        extra["screen_notes"] = json!([]);
        assert_eq!(normalize_knowledge(&mut extra).unwrap_err(), "Extra inputs are not permitted: screen_notes");
    }

    /// A bundle holds the additions to the source: a quote that is not a whole printed item, or an
    /// idea that is not in the knowledge, fails the bundle (and so a page render).
    #[test]
    fn a_bundle_checks_its_additions_against_the_screen_track() {
        let (source, knowledge, additions) = knowledge_and_additions();
        let mut presentation = json!({
            "visuals": [{"id": "v1", "type": "concept_map", "title": "Map", "reader_question": "Q?", "rationale": "R", "node_ids": ["u1"]}]
        });
        normalize_presentation(&mut presentation).unwrap();
        let stored = crate::screen_additions::with_additions(&knowledge, &additions).unwrap();
        validate_bundle(&source, &stored, &presentation).unwrap();
        validate_bundle(&source, &knowledge, &presentation).unwrap();
        let mut part = stored.clone();
        part["screen_additions"][0]["evidence"][0]["quote"] = json!("4,2 tỷ đồng");
        assert!(validate_bundle(&source, &part, &presentation).is_err());
        let mut unknown = stored.clone();
        unknown["screen_additions"][0]["unit_id"] = json!("u9");
        assert!(validate_bundle(&source, &unknown, &presentation).is_err());
    }
}
