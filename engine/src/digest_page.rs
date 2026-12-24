//! The digest of a document on its page and in its editor (change `paper-profile`, M3, T8). The record and its checks are in
//! `document_digest`; here is what the page gets of it, what a person may change or hide in it, and the names of its parts.
//!
//! A part has a name: `stop.<chapter id>`, `card.<line>` or `term.<word>`. A text of it is a field of the editor:
//! `digest.stop.<chapter id>.question` or `.answer`, `digest.card.<line>`, and `digest.term.<index>` for a meaning.

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::document_digest::{list, text, ANSWER_CHARS, CARD_CHARS, FIELD, MEANING_CHARS, QUESTION_CHARS, STATED};
use crate::renderer::escape;

/// The parts that a person can hide, beside those of every page (`page_hidden`). Each names its chapter, its line of the card
/// or its word.
pub const PARTS: [&str; 4] = ["question", "answer", "card", "meaning"];
/// A hidden quote of fewer words is taken out of the digest only where it is the whole quote.
const PHRASE_WORDS: usize = 4;

const NOT_STATED: [&str; 2] = ["Not stated in the document", "Bài không nêu"];
const NOT_WRITTEN: [&str; 2] = ["Distill could not write this line reliably", "Distill chưa viết được dòng này đúng với bài"];

/// The digest in the data of the page: only what the page shows. `None` keeps the page as it is without a digest; a digest that
/// failed gives its reason alone.
pub fn page_data(knowledge: &Value) -> Option<Value> {
    let digest = knowledge.get(FIELD).filter(|digest| digest.is_object())?;
    if digest["failed"].is_object() {
        return Some(json!({"failed": digest["failed"]}));
    }
    let written = list(digest, "stops").iter().any(|stop| !text(stop, "question").is_empty() || !text(stop, "answer").is_empty());
    let marked = digest["claims"].as_object().is_some_and(|claims| !claims.is_empty());
    if !written && !marked && list(digest, "card").is_empty() {
        return None;
    }
    let mut data = json!({"failed": null});
    for part in ["card", "stops", "claims", "terms"] {
        data[part] = digest[part].clone();
    }
    Some(data)
}

/// The digest as plain text, for a reader without scripts.
pub fn fallback(data: &Value, vi: bool) -> String {
    let mut out = String::new();
    for stop in list(data, "stops") {
        out.push_str(&match (text(stop, "question"), text(stop, "answer")) {
            ("", "") => String::new(),
            (question, answer) => format!("<h3>{}</h3><p>{}</p>", escape(question), escape(answer)),
        });
    }
    for line in list(data, "card") {
        let words = match text(line, "state") {
            STATED => text(line, "text"),
            crate::document_digest::NOT_STATED => NOT_STATED[usize::from(vi)],
            _ => NOT_WRITTEN[usize::from(vi)],
        };
        out.push_str(&format!("<p><b>{}</b>: {}</p>", card_name(text(line, "field"), vi), escape(words)));
    }
    out
}

/// The names of the lines of the card, as reader-digest.js has them.
fn card_name(field: &str, vi: bool) -> &'static str {
    let names = match field {
        "study_type" => ["Kind of study", "Loại nghiên cứu"],
        "asked" => ["What was asked", "Hỏi điều gì"],
        "studied" => ["What was studied", "Nghiên cứu trên gì"],
        "how" => ["How", "Làm thế nào"],
        "found" => ["What was found", "Thấy điều gì"],
        "concluded" => ["What the authors conclude", "Tác giả kết luận"],
        _ => ["Limits", "Giới hạn"],
    };
    names[usize::from(vi)]
}

/// A part of the digest by its name.
pub fn part<'a>(knowledge: &'a Value, name: &str) -> Option<&'a Value> {
    let digest = knowledge.get(FIELD)?;
    let (kind, id) = name.split_once('.')?;
    let (group, key) = match kind {
        "stop" => ("stops", "chapter_id"),
        "card" => ("card", "field"),
        "term" => ("terms", "term"),
        _ => return None,
    };
    list(digest, group).iter().find(|item| text(item, key) == id)
}

/// Whether the page has the part that a hidden mark names.
pub fn has(knowledge: &Value, kind: &str, id: &str) -> bool {
    match kind {
        "question" | "answer" => part(knowledge, &format!("stop.{id}")).is_some_and(|stop| !text(stop, kind).is_empty()),
        "card" => part(knowledge, &format!("card.{id}")).is_some(),
        _ => part(knowledge, &format!("term.{id}")).is_some(),
    }
}

/// The text that a field of the editor names, without its first word `digest.`. A place without a text cannot be changed.
pub fn slot<'a>(knowledge: &'a mut Value, field: &str) -> Option<&'a mut Value> {
    let digest = knowledge.get_mut(FIELD)?;
    let (kind, rest) = field.split_once('.')?;
    let slot = match kind {
        "stop" => {
            let (id, key) = rest.rsplit_once('.').filter(|(_, key)| ["question", "answer"].contains(key))?;
            digest["stops"].as_array_mut()?.iter_mut().find(|stop| stop["chapter_id"] == id)?.get_mut(key)
        }
        "card" => digest["card"].as_array_mut()?.iter_mut().find(|line| line["field"] == rest)?.get_mut("text"),
        "term" => digest["terms"].as_array_mut()?.get_mut(rest.parse::<usize>().ok()?)?.get_mut("meaning"),
        _ => None,
    };
    slot.filter(|slot| slot.as_str().is_some_and(|text| !text.is_empty()))
}

/// The longest text of a field, without its first word `digest.`.
pub fn limit(field: &str) -> usize {
    match field.split_once('.') {
        Some(("stop", rest)) if rest.ends_with(".question") => QUESTION_CHARS,
        Some(("stop", _)) => ANSWER_CHARS,
        Some(("card", _)) => CARD_CHARS,
        _ => MEANING_CHARS,
    }
}

/// The same limits for the script of the editor.
pub fn limits() -> Value {
    json!({"question": QUESTION_CHARS, "answer": ANSWER_CHARS, "card": CARD_CHARS, "meaning": MEANING_CHARS})
}

/// What a text of the digest rests on, for Ask AI: the part itself, and for a stop its main ideas. Empty for a meaning that
/// Distill gave.
pub fn cited<'a>(knowledge: &'a Value, field: &str) -> Vec<&'a Value> {
    let Some(digest) = knowledge.get(FIELD) else { return Vec::new() };
    let (kind, rest) = field.split_once('.').unwrap_or_default();
    let item = match kind {
        "stop" => rest.rsplit_once('.').and_then(|(id, _)| part(knowledge, &format!("stop.{id}"))),
        "term" => rest.parse::<usize>().ok().and_then(|index| list(digest, "terms").get(index)),
        _ => part(knowledge, field),
    };
    let Some(item) = item else { return Vec::new() };
    let ideas = list(item, "idea_ids").iter().filter_map(|id| list(knowledge, "units").iter().find(|unit| unit["id"] == *id));
    [item].into_iter().chain(ideas).filter(|item| !list(item, "evidence").is_empty()).collect()
}

/// Every piece of evidence of the digest.
pub fn evidence(knowledge: &Value) -> impl Iterator<Item = &Value> {
    let parts = knowledge.get(FIELD).into_iter().flat_map(|digest| ["stops", "card", "terms"].into_iter().flat_map(|group| list(digest, group)));
    parts.flat_map(|part| list(part, "evidence"))
}

/// A quote of the digest that holds a hidden one, or stands in it, would show its words: both are quotes as they are compared.
pub fn shows_hidden(quote: &str, hidden: &HashSet<String>) -> bool {
    let phrase = |text: &str| text.split(' ').count() >= PHRASE_WORDS;
    hidden.iter().any(|gone| gone == quote || phrase(gone) && quote.contains(gone.as_str()) || phrase(quote) && gone.contains(quote))
}

/// Leaves the parts that a person hid out of the digest, and all evidence that `gone` names. The result and the evidence of a
/// stop belong to its answer.
pub fn leave_out(knowledge: &mut Value, hidden: impl Fn(&str) -> HashSet<String>, gone: impl Fn(&Value) -> bool) {
    let Some(digest) = knowledge.get_mut(FIELD).filter(|digest| digest.is_object()) else { return };
    let (questions, answers, lines, words) = (hidden("question"), hidden("answer"), hidden("card"), hidden("meaning"));
    for stop in digest["stops"].as_array_mut().into_iter().flatten() {
        if questions.contains(text(stop, "chapter_id")) {
            stop["question"] = json!("");
        }
        if answers.contains(text(stop, "chapter_id")) {
            (stop["answer"], stop["result"], stop["evidence"]) = (json!(""), Value::Null, json!([]));
        }
    }
    for (group, key, hidden) in [("card", "field", &lines), ("terms", "term", &words)] {
        if let Some(items) = digest[group].as_array_mut() {
            items.retain(|item| !hidden.contains(text(item, key)));
        }
    }
    for group in ["stops", "card", "terms"] {
        for entries in digest[group].as_array_mut().into_iter().flatten().filter_map(|item| item["evidence"].as_array_mut()) {
            entries.retain(|entry| !gone(entry));
        }
    }
}

/// What the script of the editor says about the owner of a quote, each with the same for a page with a digest.
const EDIT_SCRIPT: [(&str, &str); 2] = [
    ("m.of==='connection'?relations.get(m.id):null;", "m.of==='connection'?relations.get(m.id):m.of==='digest'?digestParts.get(m.id):null;"),
    ("relations.get(item.id)===item?'connection':'overview';", "relations.get(item.id)===item?'connection':digestParts.get(item.id)===item?'digest':'overview';"),
];

/// The script of the editor for a page with a digest: a quote of the digest has its own eye.
pub fn edit_script(script: &str) -> String {
    EDIT_SCRIPT.iter().fold(script.to_string(), |script, (usual, digest)| script.replace(usual, digest))
}

#[cfg(test)]
#[path = "digest_page_tests.rs"]
mod tests;
