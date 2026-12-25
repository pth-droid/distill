//! Hidden parts of the interactive page (change `editor-finishing`, M2, decision D3): a part a person hid is not in the
//! page, the exported file or a copy of it at all.
//!
//! The marks stand in the saved presentation (`page_edits.hidden`) and the records keep every part, so Show brings it
//! back. The page is drawn from copies of the records that hold only what is shown (`leave_out`): the page data, the
//! no-script text, the figures and the screen additions are all written from those copies, so none of them can hold a
//! hidden part. What a hidden part brings with it goes too:
//!  - an idea: its connections, its node in every view, the screen additions under it, the figures that cite it, and
//!    the review notes about it. Its visible details move up to the idea or chapter it stood in;
//!  - a view or a chapter with no idea left;
//!  - a quote or a caveat: every copy with the same words, because one passage often supports several ideas and a
//!    review note is saved on the idea and in the limitations;
//!  - the words of a quote that no visible part shows any more: they are replaced by `[…]` in the transcript;
//!  - the transcript: every passage that no visible quote cites. Chapters and time lines keep their times;
//!  - on the page of a document with a digest: a question, an answer with its result, a line of the card, a meaning
//!    (`digest_page`).

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use crate::deck_edits::EditError;
use crate::digest_page;
use crate::models::{figure_unit_ids, normalize_quote};

const PARTS: [&str; 7 + digest_page::PARTS.len()] = {
    let [question, answer, card, meaning] = digest_page::PARTS;
    ["idea", "view", "figure", "quote", "caveat", "screen", "transcript", question, answer, card, meaning]
};
const OWNERS: [&str; 4] = ["idea", "connection", "overview", "digest"];
/// A quote of fewer words is looked for only in the passages it cites, not in the whole transcript.
const PHRASE_WORDS: usize = 4;
const LEFT_OUT: &str = "[…]";

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn ids(value: &Value, key: &str) -> Vec<String> {
    list(value, key).iter().filter_map(Value::as_str).map(str::to_string).collect()
}

/// The marks, checked for their form, each once and always in the same order.
pub fn normalize(marks: &Value) -> Result<Vec<Value>, String> {
    let marks = marks.as_array().ok_or("hidden must be a list")?;
    let mut found: Vec<((usize, usize, String, u64), Value)> = Vec::new();
    for mark in marks {
        let map = mark.as_object().ok_or("a hidden part must be an object")?;
        let part = PARTS.iter().position(|part| *part == text(mark, "part")).ok_or("a hidden part has an unknown kind")?;
        let owned = matches!(PARTS[part], "quote" | "caveat");
        let owner = if owned { OWNERS.iter().position(|owner| *owner == text(mark, "of")).ok_or("a hidden part has an unknown place")? } else { 0 };
        let named = PARTS[part] != "transcript" && !(owned && OWNERS[owner] == "overview");
        let mut out = Map::new();
        out.insert("part".into(), json!(PARTS[part]));
        if owned {
            out.insert("of".into(), json!(OWNERS[owner]));
        }
        let id = text(mark, "id").to_string();
        if named {
            if id.is_empty() {
                return Err("a hidden part must name its id".into());
            }
            out.insert("id".into(), json!(id));
        }
        let mut at = 0;
        if owned {
            at = mark.get("at").and_then(Value::as_u64).ok_or("a hidden part must name its place")?;
            out.insert("at".into(), json!(at));
        }
        if map.len() != out.len() {
            return Err("a hidden part has an unknown field".into());
        }
        found.push(((part, owner, id, at), Value::Object(out)));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.0 == b.0);
    Ok(found.into_iter().map(|(_, mark)| mark).collect())
}

/// The idea, the connection or the overview that a quote or a caveat belongs to, as its list of quotes or caveats.
fn owned<'a>(knowledge: &'a Value, mark: &Value) -> &'a [Value] {
    let quote = text(mark, "part") == "quote";
    let key = if quote { "evidence" } else { "caveats" };
    let field = match text(mark, "of") {
        "idea" => "units",
        "connection" => "relationships",
        "digest" => return digest_page::part(knowledge, text(mark, "id")).filter(|_| quote).map(|part| list(part, "evidence")).unwrap_or_default(),
        _ => return list(knowledge, if quote { "main_conclusion_evidence" } else { "main_conclusion_caveats" }),
    };
    list(knowledge, field).iter().find(|item| item["id"] == mark["id"]).map(|item| list(item, key)).unwrap_or_default()
}

fn owned_item<'a>(knowledge: &'a Value, mark: &Value) -> Option<&'a Value> {
    owned(knowledge, mark).get(mark["at"].as_u64()? as usize)
}

/// A review note without what the app put in front of it: `Source review: ` on an idea, `<id>: ` (or, once a person
/// has edited it, the title in quotation marks) in the limitations. The same reason is saved in both places.
fn bare_note(note: &str, known: &HashSet<String>) -> String {
    let mut note = note.trim();
    for prefix in ["Source review: ", "Kiểm tra nguồn: "] {
        note = note.strip_prefix(prefix).unwrap_or(note);
    }
    if let Some((opening, rest)) = note.split_once(": ") {
        if known.contains(opening) || (opening.starts_with('“') && opening.ends_with('”')) {
            note = rest;
        }
    }
    normalize_quote(note)
}

/// The ideas a figure cannot be drawn without: those it cites, and both ends of each connection it draws.
pub fn figure_needs(figure: &Value, knowledge: &Value) -> Vec<String> {
    fn connections(value: &Value, found: &mut HashSet<String>) {
        match value {
            Value::Object(map) => map.iter().for_each(|(key, item)| match item.as_str() {
                Some(id) if key == "relationship_id" => {
                    found.insert(id.to_string());
                }
                _ => connections(item, found),
            }),
            Value::Array(items) => items.iter().for_each(|item| connections(item, found)),
            _ => {}
        }
    }
    let mut needs = figure_unit_ids(figure);
    let mut drawn = HashSet::new();
    connections(figure, &mut drawn);
    for relationship in list(knowledge, "relationships").iter().filter(|relationship| drawn.contains(text(relationship, "id"))) {
        needs.insert(text(relationship, "source").to_string());
        needs.insert(text(relationship, "target").to_string());
    }
    let mut needs: Vec<String> = needs.into_iter().collect();
    needs.sort();
    needs
}

fn marked(marks: &[Value], part: &str) -> HashSet<String> {
    marks.iter().filter(|mark| text(mark, "part") == part).map(|mark| text(mark, "id").to_string()).collect()
}

/// A person may hide these parts: each is on the page, and at least one idea and one view stay.
pub fn check(knowledge: &Value, presentation: &Value, figures: Option<&Value>, marks: &[Value]) -> Result<(), EditError> {
    let has = |items: &[Value], key: &str, id: &str| items.iter().any(|item| text(item, key) == id);
    for mark in marks {
        let id = text(mark, "id");
        let on_page = match text(mark, "part") {
            "idea" => has(list(knowledge, "units"), "id", id),
            "view" => has(list(presentation, "visuals"), "id", id),
            "figure" => figures.is_some_and(|plan| has(list(plan, "figures"), "id", id)),
            "screen" => has(list(knowledge, crate::screen_additions::ADDITIONS_FIELD), "unit_id", id),
            "quote" | "caveat" => owned_item(knowledge, mark).is_some(),
            part if digest_page::PARTS.contains(&part) => digest_page::has(knowledge, part, id),
            _ => true,
        };
        if !on_page {
            return Err(EditError::new("A part you hid is no longer on the page. Cancel, then edit it again.", 409));
        }
    }
    let (mut knowledge, mut presentation) = (knowledge.clone(), presentation.clone());
    leave_out_ideas(&mut knowledge, &mut presentation, &marked(marks, "idea"));
    if list(&knowledge, "units").is_empty() {
        return Err(EditError::new("A page needs at least one visible idea. Show another idea first.", 422));
    }
    leave_out_views(&mut presentation, &marked(marks, "view"));
    if list(&presentation, "visuals").is_empty() {
        return Err(EditError::new("A page needs at least one visible view. Show another view or idea first.", 422));
    }
    Ok(())
}

fn keep(value: &mut Value, key: &str, wanted: impl Fn(&Value) -> bool) {
    if let Some(items) = value.get_mut(key).and_then(Value::as_array_mut) {
        items.retain(|item| wanted(item));
    }
}

fn each(value: &mut Value, key: &str, mut change: impl FnMut(&mut Value)) {
    if let Some(items) = value.get_mut(key).and_then(Value::as_array_mut) {
        items.iter_mut().for_each(|item| change(item));
    }
}

/// Takes the hidden ideas out of everything that names them. A section, a chapter or a view that held only hidden ideas
/// goes with them.
fn leave_out_ideas(knowledge: &mut Value, presentation: &mut Value, hidden: &HashSet<String>) {
    if hidden.is_empty() {
        return;
    }
    let children: HashMap<String, Vec<String>> = list(knowledge, "units").iter().map(|unit| (text(unit, "id").to_string(), ids(unit, "child_ids"))).collect();
    // The ideas in a list, where a hidden idea gives its place to its visible details.
    fn raise(id: &str, hidden: &HashSet<String>, children: &HashMap<String, Vec<String>>, seen: &mut HashSet<String>, out: &mut Vec<String>) {
        if !seen.insert(id.to_string()) {
            return;
        }
        if !hidden.contains(id) {
            out.push(id.to_string());
            return;
        }
        for child in children.get(id).into_iter().flatten() {
            raise(child, hidden, children, seen, out);
        }
    }
    let raised = |list: Vec<String>| {
        let (mut seen, mut out) = (HashSet::new(), Vec::new());
        list.iter().for_each(|id| raise(id, hidden, &children, &mut seen, &mut out));
        out
    };
    let shown = |id: &Value| id.as_str().is_some_and(|id| !hidden.contains(id));
    keep(knowledge, "units", |unit| shown(&unit["id"]));
    each(knowledge, "units", |unit| {
        let own = text(unit, "id").to_string();
        let kept: Vec<String> = raised(ids(unit, "child_ids")).into_iter().filter(|id| *id != own).collect();
        unit["child_ids"] = json!(kept);
    });
    keep(knowledge, "relationships", |relationship| shown(&relationship["source"]) && shown(&relationship["target"]));
    keep(knowledge, "overview_ids", shown);
    let mut emptied = HashSet::new();
    each(knowledge, "sections", |section| {
        let had = !list(section, "unit_ids").is_empty();
        keep(section, "unit_ids", shown);
        if had && list(section, "unit_ids").is_empty() {
            emptied.insert(text(section, "id").to_string());
        }
    });
    if let Some(chapters) = knowledge.get_mut("chapters").and_then(Value::as_array_mut) {
        chapters.retain_mut(|chapter| {
            let before = ids(chapter, "unit_ids");
            let after = raised(before.clone());
            let empty = !before.is_empty() && after.is_empty();
            chapter["unit_ids"] = json!(after);
            !empty
        });
    }
    keep(knowledge, "sections", |section| !emptied.contains(text(section, "id")));
    let connections: HashSet<String> = list(knowledge, "relationships").iter().map(|item| text(item, "id").to_string()).collect();
    if let Some(visuals) = presentation.get_mut("visuals").and_then(Value::as_array_mut) {
        visuals.retain_mut(|visual| {
            let named = !list(visual, "section_ids").is_empty();
            keep(visual, "node_ids", shown);
            keep(visual, "relationship_ids", |id| id.as_str().is_some_and(|id| connections.contains(id)));
            keep(visual, "section_ids", |id| id.as_str().is_some_and(|id| !emptied.contains(id)));
            if visual["type"] == "timeline" {
                // A time line that names no section shows them all.
                return if named { !list(visual, "section_ids").is_empty() } else { !list(knowledge, "sections").is_empty() };
            }
            !list(visual, "node_ids").is_empty()
        });
    }
}

fn leave_out_views(presentation: &mut Value, hidden: &HashSet<String>) {
    keep(presentation, "visuals", |visual| !hidden.contains(text(visual, "id")));
    let left: HashSet<String> = list(presentation, "visuals").iter().map(|visual| text(visual, "id").to_string()).collect();
    keep(presentation, "reading_order", |id| id.as_str().is_some_and(|id| left.contains(id)));
}

/// Every quote of the piece with the passages it cites.
fn quotes(knowledge: &Value) -> Vec<(String, Vec<String>)> {
    as_compared(quotes_beside_digest(knowledge).chain(digest_page::evidence(knowledge)))
}

fn as_compared<'a>(entries: impl Iterator<Item = &'a Value>) -> Vec<(String, Vec<String>)> {
    entries.map(|entry| (normalize_quote(text(entry, "quote")), ids(entry, "snippet_ids"))).collect()
}

fn quotes_beside_digest(knowledge: &Value) -> impl Iterator<Item = &Value> {
    let owners = list(knowledge, "units").iter().chain(list(knowledge, "relationships")).flat_map(|item| list(item, "evidence"));
    owners.chain(list(knowledge, "main_conclusion_evidence"))
}

/// Every note of a list of ideas or connections, without its prefix.
fn notes<'a>(items: impl Iterator<Item = &'a Value>, known: &HashSet<String>) -> HashSet<String> {
    items.flat_map(|item| list(item, "caveats")).filter_map(Value::as_str).map(|note| bare_note(note, known)).collect()
}

/// Leaves the marked parts out of the records a page is drawn from, with everything that belongs only to them. Returns
/// the figures that are left and what the page's script must know: that there is no transcript, and which ideas and
/// connections had quotes that are all hidden.
pub fn leave_out(source: &mut Value, knowledge: &mut Value, presentation: &mut Value, figures: Option<&Value>, marks: &[Value]) -> (Option<Value>, Value) {
    let hidden_ideas = marked(marks, "idea");
    let figures = figures.map(|plan| {
        let mut plan = plan.clone();
        let hidden = marked(marks, "figure");
        keep(&mut plan, "figures", |figure| {
            !hidden.contains(text(figure, "id")) && figure_needs(figure, knowledge).iter().all(|id| !hidden_ideas.contains(id))
        });
        plan
    });

    // The words of the hidden quotes and caveats, from the records as they are saved.
    let known: HashSet<String> = list(knowledge, "units").iter().chain(list(knowledge, "relationships")).map(|item| text(item, "id").to_string()).collect();
    let words = |part: &'static str| marks.iter().filter(move |mark| text(mark, "part") == part).filter_map(|mark| owned_item(knowledge, mark));
    let hidden_quotes: HashSet<String> = words("quote").map(|entry| normalize_quote(text(entry, "quote"))).collect();
    let hidden_notes: HashSet<String> = words("caveat").filter_map(Value::as_str).map(|note| bare_note(note, &known)).collect();
    // A longer quote of the digest around a hidden one goes, but the rest of its words stays in the transcript.
    let mut all_quotes = as_compared(digest_page::evidence(knowledge));
    all_quotes.retain(|(quote, _)| hidden_quotes.contains(quote) || !digest_page::shows_hidden(quote, &hidden_quotes));
    all_quotes.extend(as_compared(quotes_beside_digest(knowledge)));

    // The notes about a hidden idea or connection: those that open with its id or name its title.
    let is_gone = |item: &Value| ["id", "source", "target"].iter().any(|key| hidden_ideas.contains(text(item, key)));
    let gone: Vec<&Value> = list(knowledge, "units").iter().chain(list(knowledge, "relationships")).filter(|item| is_gone(item)).collect();
    let gone_ids: Vec<String> = gone.iter().map(|item| format!("{}: ", text(item, "id"))).collect();
    let gone_titles: Vec<String> = gone.iter().map(|item| text(item, "title")).filter(|title| !title.is_empty()).map(|title| format!("“{title}”")).collect();
    let mut gone_notes = notes(gone.iter().copied(), &known);
    let left = notes(list(knowledge, "units").iter().chain(list(knowledge, "relationships")).filter(|item| !is_gone(item)), &known);
    gone_notes.retain(|note| !left.contains(note));

    leave_out_ideas(knowledge, presentation, &hidden_ideas);
    leave_out_views(presentation, &marked(marks, "view"));

    let shown_quote = |entry: &Value| !hidden_quotes.contains(&normalize_quote(text(entry, "quote")));
    let shown_note = |note: &Value| {
        let raw = note.as_str().unwrap_or_default();
        !hidden_notes.contains(&bare_note(raw, &known)) && !gone_titles.iter().any(|title| raw.contains(title))
    };
    let mut without_quotes = Vec::new();
    for field in ["units", "relationships"] {
        each(knowledge, field, |item| {
            let had = !list(item, "evidence").is_empty();
            keep(item, "evidence", shown_quote);
            if had && list(item, "evidence").is_empty() {
                without_quotes.push(text(item, "id").to_string());
            }
            keep(item, "caveats", shown_note);
        });
    }
    keep(knowledge, "main_conclusion_evidence", shown_quote);
    for field in ["main_conclusion_caveats", "limitations"] {
        keep(knowledge, field, |note| {
            let raw = note.as_str().unwrap_or_default();
            shown_note(note) && !gone_ids.iter().any(|id| raw.starts_with(id)) && !gone_notes.contains(&bare_note(raw, &known))
        });
    }

    crate::document_digest::keep_known(knowledge);
    digest_page::leave_out(knowledge, |part| marked(marks, part), |entry| digest_page::shows_hidden(&normalize_quote(text(entry, "quote")), &hidden_quotes));

    // The screen additions of a hidden idea, those a person hid, and the frames only they used.
    let hidden_screens = marked(marks, "screen");
    let field = crate::screen_additions::ADDITIONS_FIELD;
    keep(knowledge, field, |addition| {
        let unit = text(addition, "unit_id");
        !hidden_ideas.contains(unit) && !hidden_screens.contains(unit)
    });
    let frames: HashSet<String> = list(knowledge, field).iter().map(|addition| text(addition, "screen_id").to_string()).collect();
    if let Some(map) = source.get_mut(crate::screen_frames::FRAMES_KEY).and_then(Value::as_object_mut) {
        map.retain(|id, _| frames.contains(id));
    }

    let still = quotes(knowledge);
    let unseen: Vec<&(String, Vec<String>)> = all_quotes.iter().filter(|(quote, _)| !still.iter().any(|(shown, _)| shown.contains(quote.as_str()))).collect();
    without_words(source, &unseen);

    let mut left_out = Map::new();
    if marks.iter().any(|mark| text(mark, "part") == "transcript") {
        without_transcript(source, knowledge, &still);
        left_out.insert("transcript".into(), json!(true));
    }
    // The hash names the whole transcript, words that are left out included.
    if source.get("content_hash").is_some() {
        source["content_hash"] = json!(crate::models::content_hash(list(source, "snippets")));
    }
    if !without_quotes.is_empty() {
        left_out.insert("without_quotes".into(), json!(without_quotes));
    }
    (figures, Value::Object(left_out))
}

/// Replaces the words of the quotes nobody sees any more by `[…]` in the transcript.
fn without_words(source: &mut Value, unseen: &[&(String, Vec<String>)]) {
    if unseen.is_empty() {
        return;
    }
    let snippets = list(source, "snippets");
    // Every word of the transcript: the passage it stands in, and the word as quotes are compared.
    let words: Vec<(usize, String)> = snippets
        .iter()
        .enumerate()
        .flat_map(|(index, snippet)| text(snippet, "text").split_whitespace().map(move |word| (index, word.to_lowercase())))
        .collect();
    let mut gone: HashSet<usize> = HashSet::new();
    for (quote, cited) in unseen {
        let cited: HashSet<usize> = snippets.iter().enumerate().filter(|(_, snippet)| cited.iter().any(|id| snippet["id"] == json!(id))).map(|(index, _)| index).collect();
        let everywhere = quote.split(' ').count() >= PHRASE_WORDS;
        let (mut joined, mut starts) = (String::new(), Vec::new());
        for (number, (passage, word)) in words.iter().enumerate() {
            if everywhere || cited.contains(passage) {
                if !joined.is_empty() {
                    joined.push(' ');
                }
                starts.push((joined.len(), number));
                joined.push_str(word);
            }
        }
        let mut from = 0;
        while let Some(found) = joined[from..].find(quote.as_str()).filter(|_| !quote.is_empty()) {
            let (start, end) = (from + found, from + found + quote.len());
            let first = starts.partition_point(|(at, _)| *at <= start).saturating_sub(1);
            gone.extend(starts[first..].iter().take_while(|(at, _)| *at < end).map(|(_, number)| *number));
            from = end;
        }
    }
    let mut number = 0;
    each(source, "snippets", |snippet| {
        let old = text(snippet, "text").to_string();
        let (mut out, mut changed): (Vec<&str>, bool) = (Vec::new(), false);
        for word in old.split_whitespace() {
            if gone.contains(&number) {
                changed = true;
                if out.last() != Some(&LEFT_OUT) {
                    out.push(LEFT_OUT);
                }
            } else {
                out.push(word);
            }
            number += 1;
        }
        if changed {
            snippet["text"] = json!(out.join(" "));
        }
    });
}

/// Keeps only the passages a visible quote cites. The first and the last timed passage of each section, and the last of
/// the source, stay as times without words: the chapters, the time lines and the length of the source are drawn from
/// them.
fn without_transcript(source: &mut Value, knowledge: &mut Value, still: &[(String, Vec<String>)]) {
    let cited: HashSet<String> = still.iter().flat_map(|(_, ids)| ids.iter().cloned()).collect();
    let timed: HashSet<String> =
        list(source, "snippets").iter().filter(|snippet| snippet["start"].is_number()).map(|snippet| text(snippet, "id").to_string()).collect();
    let mut stays = cited.clone();
    for section in list(knowledge, "sections") {
        let own: Vec<String> = ids(section, "snippet_ids").into_iter().filter(|id| timed.contains(id)).collect();
        stays.extend(own.first().cloned());
        stays.extend(own.last().cloned());
    }
    stays.extend(list(source, "snippets").iter().rev().find(|snippet| timed.contains(text(snippet, "id"))).map(|snippet| text(snippet, "id").to_string()));
    keep(source, "snippets", |snippet| stays.contains(text(snippet, "id")));
    each(source, "snippets", |snippet| {
        if !cited.contains(text(snippet, "id")) {
            snippet["text"] = json!("");
            if snippet.get("speaker").is_some() {
                snippet["speaker"] = Value::Null;
            }
        }
    });
    each(knowledge, "sections", |section| keep(section, "snippet_ids", |id| id.as_str().is_some_and(|id| stays.contains(id))));
    keep(knowledge, "source_coverage", |id| id.as_str().is_some_and(|id| stays.contains(id)));
}
