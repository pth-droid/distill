//! The digest of a document (change `paper-profile`, M3, T7): the record. Each stop is a question with a short answer, a card
//! says what the document is about, every idea says whose claim it is, and a term has a one-line meaning.
//!
//! The digest is ONE optional field of the knowledge record (`FIELD`). A piece without it keeps its bytes, and only a document
//! with sections ever gets it. What the reader sees is checked by code before it is stored (`numbers`, `absence`, `owner`);
//! this file holds the shape of the record, and the checks that a reload makes again: every quote stands in its passage, and
//! every id is an id of the piece.
//!
//! How to read the record:
//! - `card` is null for the profiles `other` and `none`; the card of a `review` has no line `how`. An entry with the state `not_stated` means "Not stated in the
//!   document"; with `left_out` it means that the document may say it, and that the text about it did not pass the checks.
//!   Only `stated` has a text.
//! - A stop with an empty `answer` has no question either: its text did not pass the checks (or nobody was asked). It shows its
//!   ideas.
//! - `result` is null when the question is no yes-or-no question.
//! - `failed` says why there is no digest at all; the piece is then complete without it.

pub mod absence;
pub mod denial;
pub mod ideas;
pub mod limits;
pub mod numbers;
mod orders;
pub mod owner;
pub mod profile;
pub mod raised;
pub mod terms;
pub mod wording;
pub mod writing;

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use crate::models;

/// The key in the knowledge record.
pub const FIELD: &str = "document_digest";
pub const VERSION: u64 = 1;

pub const PROFILES: [&str; 5] = ["research", "review", "thesis", "other", "none"];
pub const CARD_FIELDS: [&str; 7] = ["study_type", "asked", "studied", "how", "found", "concluded", "limits"];
pub const STATED: &str = "stated";
pub const NOT_STATED: &str = "not_stated";
pub const LEFT_OUT: &str = "left_out";
pub const RESULTS: [&str; 5] = ["yes", "no", "very_little", "partly", "not_stated"];
pub const OWNERS: [&str; 5] = ["this_study", "other_study", "authors_reading", "distill", "unclear"];
pub const FAILURES: [&str; 2] = ["provider", "checks"];

pub const MOST_IDEAS: usize = 3;
pub const MOST_TERMS: usize = 24;
pub const MOST_EVIDENCE: usize = 4;
pub const MOST_CITATIONS: usize = 6;
pub const QUESTION_CHARS: usize = 200;
pub const ANSWER_CHARS: usize = 500;
pub const CARD_CHARS: usize = 400;
pub const TERM_CHARS: usize = 80;
pub const MEANING_CHARS: usize = 240;
const CITATION_CHARS: usize = 80;

/// Only these profiles have a card and claim marks.
pub fn has_card(profile: &str) -> bool {
    matches!(profile, "research" | "review" | "thesis")
}

/// The lines of the card: a review has no line "how", because it has no methods of its own.
pub fn card_fields(profile: &str) -> Vec<&'static str> {
    CARD_FIELDS.into_iter().filter(|field| has_card(profile) && !(profile == "review" && *field == "how")).collect()
}

pub(crate) fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map_or(&[][..], Vec::as_slice)
}

pub(crate) fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The digest of a document that nobody asked a question about, or whose digest step failed.
pub fn empty(profile: &str, stops: Vec<Value>, failed: Option<&str>) -> Value {
    json!({
        "version": VERSION, "profile": profile, "card": null, "stops": stops, "claims": {}, "terms": [],
        "failed": failed.map(|reason| json!({"reason": reason})),
    })
}

/// The knowledge as it is saved: with the digest, when there is one.
pub fn with_digest(knowledge: &Value, digest: Option<&Value>) -> Value {
    let mut saved = knowledge.clone();
    if let (Some(map), Some(digest)) = (saved.as_object_mut(), digest) {
        map.insert(FIELD.into(), digest.clone());
    }
    saved
}

fn fields<'a>(value: &'a Value, names: &[&str]) -> Result<&'a Map<String, Value>, String> {
    let map = value.as_object().ok_or("a part of the digest is no object")?;
    match names.iter().find(|name| !map.contains_key(**name)).map(|name| name.to_string()).or_else(|| map.keys().find(|key| !names.contains(&key.as_str())).cloned()) {
        Some(name) => Err(format!("the digest has a missing or an unknown field: {name}")),
        None => Ok(map),
    }
}

fn written(value: &Value, most: usize) -> Result<&str, String> {
    value.as_str().filter(|text| text.chars().count() <= most).ok_or_else(|| "a text of the digest is no text or too long".to_string())
}

fn one_of(value: &Value, allowed: &[&str]) -> Result<(), String> {
    value.as_str().filter(|value| allowed.contains(value)).map(|_| ()).ok_or_else(|| format!("the digest has the value {value}, not one of {}", allowed.join(", ")))
}

/// The evidence of a text: `needed` says that there must be some, else there must be none.
fn evidence(value: &Value, needed: bool) -> Result<(), String> {
    let entries = value.as_array().filter(|entries| entries.len() <= MOST_EVIDENCE).ok_or("the evidence of the digest is no list or too long")?;
    if entries.is_empty() == needed {
        return Err("a text of the digest needs evidence, and only a text has it".into());
    }
    for entry in entries {
        let entry = fields(entry, &["snippet_ids", "quote"])?;
        let ids = entry["snippet_ids"].as_array().filter(|ids| (1..=12).contains(&ids.len()) && ids.iter().all(Value::is_string));
        if ids.is_none() || written(&entry["quote"], 1800)?.is_empty() {
            return Err("evidence of the digest needs passages and a quote".into());
        }
    }
    Ok(())
}

/// The shape of a stored digest. `false` when there is none (null).
pub fn normalize_stored(value: &Value) -> Result<bool, String> {
    if value.is_null() {
        return Ok(false);
    }
    let digest = fields(value, &["version", "profile", "card", "stops", "claims", "terms", "failed"])?;
    if digest["version"] != json!(VERSION) {
        return Err("the digest has an unknown version".into());
    }
    one_of(&digest["profile"], &PROFILES)?;
    if let Some(card) = digest["card"].as_array().filter(|_| has_card(text(value, "profile"))) {
        if !card.iter().map(|entry| text(entry, "field")).eq(card_fields(text(value, "profile"))) {
            return Err("the card of the digest needs each field once, in order".into());
        }
        for entry in card {
            let entry = fields(entry, &["field", "state", "text", "evidence"])?;
            one_of(&entry["state"], &[STATED, NOT_STATED, LEFT_OUT])?;
            let stated = entry["state"] == STATED;
            if stated && written(&entry["text"], CARD_CHARS)?.is_empty() || !stated && !entry["text"].is_null() {
                return Err("only a stated line of the card has a text".into());
            }
            evidence(&entry["evidence"], stated)?;
        }
    } else if !digest["card"].is_null() {
        return Err("this document has no card".into());
    }
    for stop in digest["stops"].as_array().ok_or("the stops of the digest are no list")? {
        let stop = fields(stop, &["chapter_id", "question", "result", "answer", "evidence", "idea_ids"])?;
        let (question, answer) = (written(&stop["question"], QUESTION_CHARS)?, written(&stop["answer"], ANSWER_CHARS)?);
        if !stop["result"].is_null() {
            one_of(&stop["result"], &RESULTS)?;
        }
        if question.is_empty() != answer.is_empty() || answer.is_empty() && !stop["result"].is_null() {
            return Err("a stop has a question with its answer, or neither".into());
        }
        evidence(&stop["evidence"], !answer.is_empty())?;
        if stop["idea_ids"].as_array().is_none_or(|ids| ids.len() > MOST_IDEAS || !ids.iter().all(Value::is_string)) || !stop["chapter_id"].is_string() {
            return Err("a stop names its chapter and at most three ideas".into());
        }
    }
    for claim in digest["claims"].as_object().ok_or("the claims of the digest are no object")?.values() {
        let claim = fields(claim, &["owner", "citations"])?;
        one_of(&claim["owner"], &OWNERS)?;
        let citations = claim["citations"].as_array().filter(|citations| citations.len() <= MOST_CITATIONS).ok_or("the citations of a claim are no list or too long")?;
        for citation in citations {
            written(citation, CITATION_CHARS)?;
        }
    }
    let terms = digest["terms"].as_array().filter(|terms| terms.len() <= MOST_TERMS).ok_or("the terms of the digest are no list or too long")?;
    for term in terms {
        let term = fields(term, &["term", "meaning", "source", "evidence"])?;
        one_of(&term["source"], &["document", "distill"])?;
        if written(&term["term"], TERM_CHARS)?.is_empty() || written(&term["meaning"], MEANING_CHARS)?.is_empty() {
            return Err("a term has its word and its meaning".into());
        }
        evidence(&term["evidence"], term["source"] == "document")?;
    }
    if !digest["failed"].is_null() {
        one_of(&fields(&digest["failed"], &["reason"])?["reason"], &FAILURES)?;
    }
    Ok(true)
}

/// The digest against its piece: every quote stands in its passages, and it names only chapters and ideas of the piece.
pub fn check_stored(source: &Value, knowledge: &Value) -> Result<(), String> {
    let Some(digest) = knowledge.get(FIELD) else { return Ok(()) };
    let quoted = ["card", "stops", "terms"].into_iter().flat_map(|part| list(digest, part));
    let items: Vec<Value> = quoted.map(|item| json!({"id": "document_digest", "evidence": item["evidence"]})).collect();
    models::validate_grounding(source, &items, &[])?;
    let ids = |key: &str| -> HashSet<&str> { list(knowledge, key).iter().map(|item| text(item, "id")).collect() };
    let (chapters, units) = (ids("chapters"), ids("units"));
    let mut seen = HashSet::new();
    for stop in list(digest, "stops") {
        let chapter = text(stop, "chapter_id");
        if !chapters.contains(chapter) || !seen.insert(chapter) {
            return Err("The digest names an unknown chapter, or one twice".into());
        }
        if list(stop, "idea_ids").iter().any(|id| !units.contains(id.as_str().unwrap_or_default())) {
            return Err("The digest names an unknown idea".into());
        }
    }
    if digest["claims"].as_object().is_some_and(|claims| claims.keys().any(|id| !units.contains(id.as_str()))) {
        return Err("The digest marks an unknown idea".into());
    }
    Ok(())
}

/// Takes out of the digest what belongs to ideas and chapters that are no more in the records (parts that a person hid).
pub fn keep_known(knowledge: &mut Value) {
    if knowledge.get(FIELD).is_none() {
        return;
    }
    let ids = |key: &str| -> HashSet<String> { list(knowledge, key).iter().map(|item| text(item, "id").to_string()).collect() };
    let (chapters, units) = (ids("chapters"), ids("units"));
    let digest = &mut knowledge[FIELD];
    if let Some(claims) = digest["claims"].as_object_mut() {
        claims.retain(|id, _| units.contains(id));
    }
    if let Some(stops) = digest["stops"].as_array_mut() {
        stops.retain(|stop| chapters.contains(text(stop, "chapter_id")));
        for ids in stops.iter_mut().filter_map(|stop| stop["idea_ids"].as_array_mut()) {
            ids.retain(|id| units.contains(id.as_str().unwrap_or_default()));
        }
    }
}

#[cfg(test)]
mod measure;
#[cfg(test)]
#[path = "document_digest/tests.rs"]
pub(crate) mod tests;
