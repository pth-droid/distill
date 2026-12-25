//! The digest as the AI writes it (change `paper-profile`, T7): what a request holds, what an answer may look like, the
//! checks of each text, and the record that is made from the texts that pass. No request is made here (`pipeline::digest_pass`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::{json, Map, Value};

use super::absence::Document;
use super::owner;
use super::*;

/// The texts of an idea in the schema of the pipeline (`models::validate_unit`).
const TITLE_CHARS_OF_AN_IDEA: usize = 180;
const SUMMARY_CHARS: usize = 900;
const EXPLANATION_CHARS: usize = 4_000;

/// The most ideas in one request: each needs its owner in the answer.
const MOST_IDEAS_IN_A_GROUP: usize = 45;

pub const WRITE: &str = "Write the digest of the supplied stops, as the guidance says: one entry in stops for each supplied stop, one entry in claims for each supplied idea (an empty list when claims_wanted is false), the terms of these stops (an empty list when terms_wanted is false), and one entry in card for each field in card_fields (an empty list when there is none). Read every passage first. A stop with \"part\" is one part of a long section: answer for the whole section so far; earlier holds what was written for the parts before, and its evidence may be used again. card_so_far holds the lines of the card that rest on the parts of the document before these stops. For each of these fields, answer for the whole document so far: keep what is still a main point, add what these passages add, and cite the passages of both; give the line unchanged when these passages add no main point. Write all texts in the output language named in language. A field of the card that these passages do not support has text null. Return only the JSON object.";
pub const REPAIR: &str = "Some texts of a digest were sent back. For each entry in sent_back, write the text again so that no reason stands any more, with the same id, in the same list of the answer (stops, card, terms or claims). Copy numbers, signs and units from the passages and cite the passage that has them. When the passages do not support a right text, leave question and answer empty, or give null as the text of a card field (the line named earlier, which was right, then stays), or leave the term out, or give the owner unclear. An entry with the id idea:… is an idea: give it in ideas with its idea_id, title, summary and explanation, change what the reasons name in each of the three, and leave the rest as it is. When the reason is one_sided, the text tells the abstract and later_stops tell something else: say both sides in the one or two sentences of answer (\"Theo phần tóm tắt …; phần kết quả cho thấy …\", in the output language), cite a passage for each side, and give no yes and no \"no\" as result. Return only the entries that were sent back; every other list is empty. Write in the output language named in language.";
pub const REVIEW: &str = "Review the supplied texts of a digest against the original passages, as the part Review of the guidance says. Read the title, the summary and each note of an idea too, and each limit. Report only a fault that you can name, by item_id. Return an empty list when every text is right.";

pub fn draft_schema() -> Value {
    let evidence = crate::schemas::extraction()["$defs"]["Evidence"].clone();
    let texts = |most: usize| json!({"type": "string", "maxLength": most});
    let citing = |most: usize| json!({"type": "array", "items": {"$ref": "#/$defs/Evidence"}, "maxItems": most});
    let object = |title: &str, properties: Value| {
        let required: Vec<String> = properties.as_object().into_iter().flat_map(|map| map.keys().cloned()).collect();
        json!({"title": title, "type": "object", "additionalProperties": false, "properties": properties, "required": required})
    };
    json!({
        "$defs": {
            "Evidence": evidence,
            "DigestStop": object("DigestStop", json!({
                "stop_id": texts(100), "question": texts(QUESTION_CHARS), "answer": texts(ANSWER_CHARS),
                "result": {"anyOf": [{"type": "string", "enum": RESULTS}, {"type": "null"}]},
                "evidence": citing(MOST_EVIDENCE), "idea_ids": {"type": "array", "items": {"type": "string"}, "maxItems": MOST_IDEAS},
            })),
            "DigestClaim": object("DigestClaim", json!({
                "idea_id": texts(100), "owner": {"type": "string", "enum": OWNERS}, "citations": {"type": "array", "items": {"type": "string"}, "maxItems": MOST_CITATIONS},
            })),
            "DigestIdea": object("DigestIdea", json!({"idea_id": texts(100), "title": texts(TITLE_CHARS_OF_AN_IDEA), "summary": texts(SUMMARY_CHARS), "explanation": texts(EXPLANATION_CHARS)})),
            "DigestTerm": object("DigestTerm", json!({
                "term": texts(TERM_CHARS), "meaning": texts(MEANING_CHARS), "source": {"type": "string", "enum": ["document", "distill"]}, "evidence": citing(MOST_EVIDENCE),
            })),
            "DigestCardLine": object("DigestCardLine", json!({
                "field": {"type": "string", "enum": CARD_FIELDS}, "text": {"anyOf": [texts(CARD_CHARS), {"type": "null"}]}, "evidence": citing(MOST_EVIDENCE),
            })),
        },
        "title": "DigestDraft", "type": "object", "additionalProperties": false,
        "properties": {
            "stops": {"type": "array", "items": {"$ref": "#/$defs/DigestStop"}, "maxItems": 40},
            "claims": {"type": "array", "items": {"$ref": "#/$defs/DigestClaim"}, "maxItems": 200},
            "terms": {"type": "array", "items": {"$ref": "#/$defs/DigestTerm"}, "maxItems": 40},
            "card": {"type": "array", "items": {"$ref": "#/$defs/DigestCardLine"}, "maxItems": CARD_FIELDS.len()},
            "ideas": {"type": "array", "items": {"$ref": "#/$defs/DigestIdea"}, "maxItems": 40},
        },
        "required": ["stops", "claims", "terms", "card", "ideas"],
    })
}

pub fn review_schema() -> Value {
    json!({
        "$defs": {"DigestIssue": {
            "title": "DigestIssue", "type": "object", "additionalProperties": false,
            "properties": {
                "item_id": {"type": "string", "maxLength": 200},
                "verdict": {"type": "string", "enum": ["unsupported", "wrong_number", "wrong_owner", "overstated", "denies", "contradicts", "no_use", "one_sided"]},
                "reason": {"type": "string", "maxLength": 600},
                "owner": {"anyOf": [{"type": "string", "enum": OWNERS}, {"type": "null"}]},
            },
            "required": ["item_id", "verdict", "reason", "owner"],
        }},
        "title": "DigestReview", "type": "object", "additionalProperties": false,
        "properties": {"issues": {"type": "array", "items": {"$ref": "#/$defs/DigestIssue"}, "maxItems": 200}},
        "required": ["issues"],
    })
}

/// The envelope of an answer: lists of objects under the known names. A text that is wrong in itself is sent back alone, so
/// it does not refuse the whole answer.
pub fn normalize_draft(value: &mut Value) -> Result<(), String> {
    envelope(value, &["stops", "claims", "terms", "card", "ideas"])
}

pub fn normalize_review(value: &mut Value) -> Result<(), String> {
    envelope(value, &["issues"])
}

fn envelope(value: &mut Value, names: &[&str]) -> Result<(), String> {
    models::strip(value);
    let map = value.as_object_mut().ok_or("Expected an object")?;
    if let Some(key) = map.keys().find(|key| !names.contains(&key.as_str())) {
        return Err(format!("Extra inputs are not permitted: {key}"));
    }
    for name in names {
        let list = map.entry(name.to_string()).or_insert_with(|| json!([]));
        if list.is_null() {
            *list = json!([]);
        }
        if !list.as_array().is_some_and(|items| items.iter().all(Value::is_object)) {
            return Err(format!("{name} must be a list of objects"));
        }
    }
    Ok(())
}

/// One stop of the document with what the AI reads for it, or one part of a stop that is too long for a request.
#[derive(Debug, Clone)]
pub struct Part {
    pub chapter: String,
    title: String,
    /// (this part, all parts); None for a whole stop.
    of: Option<(usize, usize)>,
    passages: Vec<Value>,
    ideas: Vec<Value>,
}

/// The lines of the card, the ones that a reader needs most first.
const CARD_BY_WEIGHT: [&str; 7] = ["found", "concluded", "asked", "how", "studied", "limits", "study_type"];

/// The stops that go into one request.
pub type Group = Vec<Part>;

fn size(value: &Value) -> usize {
    crate::pyjson::dumps(value).chars().count() + 2
}

/// The ideas of each chapter: those of its sections and the ones they are joined in, each idea in its first chapter.
pub fn ideas_by_chapter(knowledge: &Value) -> Vec<(String, Vec<Value>)> {
    let units: HashMap<&str, &Value> = list(knowledge, "units").iter().map(|unit| (text(unit, "id"), unit)).collect();
    let sections: HashMap<&str, &Value> = list(knowledge, "sections").iter().map(|section| (text(section, "id"), section)).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut chapters: Vec<(String, Vec<Value>)> = Vec::new();
    let mut passages: Vec<HashSet<String>> = Vec::new();
    for chapter in list(knowledge, "chapters") {
        let own: Vec<&Value> = list(chapter, "section_ids").iter().filter_map(|id| sections.get(id.as_str()?).copied()).collect();
        let mut ids: Vec<String> = list(chapter, "unit_ids").iter().filter_map(Value::as_str).map(str::to_string).collect();
        ids.extend(own.iter().flat_map(|section| list(section, "unit_ids")).filter_map(Value::as_str).map(str::to_string));
        let mut at = 0;
        let mut ideas = Vec::new();
        while at < ids.len() {
            let id = ids[at].clone();
            at += 1;
            if let Some(unit) = units.get(id.as_str()).filter(|_| seen.insert(id.clone())) {
                ids.extend(list(unit, "child_ids").iter().filter_map(Value::as_str).map(str::to_string));
                ideas.push((*unit).clone());
            }
        }
        chapters.push((text(chapter, "id").to_string(), ideas));
        passages.push(own.iter().flat_map(|section| list(section, "snippet_ids")).filter_map(Value::as_str).map(str::to_string).collect());
    }
    // An idea that no chapter names belongs where its first quote stands.
    for unit in list(knowledge, "units").iter().filter(|unit| !seen.contains(text(unit, "id"))) {
        let first = unit.pointer("/evidence/0/snippet_ids/0").and_then(Value::as_str).unwrap_or_default();
        let at = passages.iter().position(|ids| ids.contains(first)).unwrap_or(0);
        if let Some((_, ideas)) = chapters.get_mut(at) {
            ideas.push(unit.clone());
        }
    }
    chapters
}

fn idea_for_the_ai(unit: &Value) -> Value {
    json!({"id": unit["id"], "title": unit["title"], "summary": unit["summary"], "status": unit["status"],
        "passages": list(unit, "evidence").iter().flat_map(|entry| list(entry, "snippet_ids")).cloned().collect::<Vec<_>>()})
}

/// The part of a request that passages and ideas may fill: the review holds the texts beside them.
pub fn room_of_a_group(room: usize) -> usize {
    room * 64 / 100
}

/// The stops of a document in groups that fit into a request. `room` counts the characters for passages and ideas. Every
/// passage that the AI reads of a stop is in one of its parts, whole.
pub fn groups(source: &Value, knowledge: &Value, room: usize) -> Vec<Group> {
    let read = crate::sections::read_by_ai(source);
    let sections: HashMap<&str, &Value> = list(knowledge, "sections").iter().map(|section| (text(section, "id"), section)).collect();
    let titles: HashMap<&str, &Value> = list(knowledge, "chapters").iter().map(|chapter| (text(chapter, "id"), chapter)).collect();
    let mut groups: Vec<Group> = Vec::new();
    let (mut filled, mut ideas_in_group) = (0, 0);
    for (chapter, ideas) in ideas_by_chapter(knowledge) {
        let record = titles[chapter.as_str()];
        let own: HashSet<&str> = list(record, "section_ids").iter().filter_map(|id| sections.get(id.as_str()?)).flat_map(|section| list(section, "snippet_ids")).filter_map(Value::as_str).collect();
        let passages: Vec<Value> = read.iter().filter(|snippet| own.contains(text(snippet, "id"))).map(models::semantic_snippet).collect();
        let ideas: Vec<Value> = ideas.iter().map(idea_for_the_ai).collect();
        let parts = parts_of(passages, ideas, room);
        let count = parts.len();
        for (number, (passages, ideas)) in parts.into_iter().enumerate() {
            let part = Part { chapter: chapter.clone(), title: text(record, "title").to_string(), of: (count > 1).then_some((number + 1, count)), passages, ideas };
            let needed: usize = part.passages.iter().chain(&part.ideas).map(size).sum();
            // Two parts of one stop never share a request: the second one builds on the first.
            let own_group = number > 0;
            match groups.last_mut().filter(|_| !own_group && filled + needed <= room && ideas_in_group + part.ideas.len() <= MOST_IDEAS_IN_A_GROUP) {
                Some(group) => {
                    filled += needed;
                    ideas_in_group += part.ideas.len();
                    group.push(part);
                }
                None => {
                    (filled, ideas_in_group) = (needed, part.ideas.len());
                    groups.push(vec![part]);
                }
            }
        }
    }
    groups
}

fn parts_of(passages: Vec<Value>, ideas: Vec<Value>, room: usize) -> Vec<(Vec<Value>, Vec<Value>)> {
    let all: usize = passages.iter().chain(&ideas).map(size).sum();
    if all <= room && ideas.len() <= MOST_IDEAS_IN_A_GROUP {
        return vec![(passages, ideas)];
    }
    // The ideas go with the passages that they cite; the passages keep at least half of the room.
    let mut parts: Vec<(Vec<Value>, Vec<Value>)> = Vec::new();
    let mut left = ideas;
    let (mut current, mut filled) = (Vec::new(), 0);
    let mut close = |current: &mut Vec<Value>, last: bool| {
        let here: HashSet<&str> = current.iter().map(|passage| text(passage, "id")).collect();
        let (mut own, mut rest, mut used) = (Vec::new(), Vec::new(), 0);
        for idea in left.drain(..) {
            let fits = used + size(&idea) <= room / 2 && own.len() < MOST_IDEAS_IN_A_GROUP;
            if fits && (last || list(&idea, "passages").iter().any(|id| here.contains(id.as_str().unwrap_or_default()))) {
                used += size(&idea);
                own.push(idea);
            } else {
                rest.push(idea);
            }
        }
        left = rest;
        parts.push((std::mem::take(current), own));
    };
    for passage in passages {
        if filled + size(&passage) > room / 2 && !current.is_empty() {
            close(&mut current, false);
            filled = 0;
        }
        filled += size(&passage);
        current.push(passage);
    }
    close(&mut current, true);
    parts
}

/// A text of the digest while it is written: `stop:chapter_01`, `card:found`, `term:tg`, `claim:u1`.
pub type Texts = BTreeMap<String, Value>;

/// What the requests of a document share.
pub struct Writer<'a> {
    pub source: &'a Value,
    pub knowledge: &'a Value,
    pub document: Document,
    pub profile: &'static str,
    units: HashMap<String, Value>,
    chapters: Vec<(String, Vec<Value>)>,
    /// The document cites with raised numbers.
    raised: bool,
    finder: ideas::Finder,
}

/// What a review finds.
#[derive(Default)]
pub struct Found {
    /// The reasons against a text, by its name. A fault of an idea is under `idea:<id>`.
    pub faults: BTreeMap<String, Vec<String>>,
    /// The reviewer's owner of a claim.
    pub owners: BTreeMap<String, String>,
    /// The reasons against notes and limits.
    pub notes: ideas::LeftOut,
}

impl Found {
    pub fn add(&mut self, other: Found) {
        for (all, new) in [(&mut self.faults, other.faults), (&mut self.notes, other.notes)] {
            for (id, reasons) in new {
                all.entry(id).or_default().extend(reasons);
            }
        }
        self.owners.extend(other.owners);
    }
}

/// The start of a reason that a review gave.
const A_REVIEW_SAYS: &str = "a review says ";

/// The words of a review without its verdict: what the passage says.
pub fn said_by_the_review(reasons: &[String]) -> Option<&str> {
    reasons.iter().find_map(|reason| Some(reason.strip_prefix(A_REVIEW_SAYS)?.split_once(": ")?.1.trim())).filter(|said| !said.is_empty())
}

impl<'a> Writer<'a> {
    pub fn new(source: &'a Value, knowledge: &'a Value, profile: &'static str) -> Self {
        Self {
            source, knowledge, profile,
            document: Document::new(source, knowledge),
            units: list(knowledge, "units").iter().map(|unit| (text(unit, "id").to_string(), unit.clone())).collect(),
            chapters: ideas_by_chapter(knowledge),
            finder: ideas::Finder::new(source, knowledge),
            raised: raised::style(crate::sections::read_by_ai(source).iter().map(|snippet| text(snippet, "text"))),
        }
    }

    fn language(&self) -> &str {
        text(self.knowledge, "language")
    }

    #[cfg(test)]
    pub fn raised(&self) -> bool {
        self.raised
    }

    fn body(&self) -> Map<String, Value> {
        let mut body = Map::new();
        body.insert("language".into(), json!(self.language()));
        body.insert("title".into(), self.source["title"].clone());
        body.insert("profile".into(), json!(self.profile));
        body
    }

    /// The request for the texts of a group. `written` holds the texts of the groups before: their lines of the card go along,
    /// so that a line can rest on the whole document. A line that does not fit into `room` is not asked for again.
    pub fn write_body(&self, group: &[Part], written: &Texts, room: usize) -> Value {
        let stops: Vec<Value> = group.iter().map(|part| {
            let mut stop = json!({"stop_id": part.chapter, "title": part.title, "passages": part.passages.iter().map(|passage| passage["id"].clone()).collect::<Vec<_>>(),
                "ideas": part.ideas});
            if let Some((number, count)) = part.of {
                stop["part"] = json!(format!("{number} of {count}"));
                if let Some(earlier) = written.get(&format!("stop:{}", part.chapter)) {
                    stop["earlier"] = earlier.clone();
                }
            }
            stop
        }).collect();
        let marks = has_card(self.profile);
        let mut body = self.body();
        body.insert("card_fields".into(), json!(card_fields(self.profile)));
        body.insert("claims_wanted".into(), json!(marks));
        body.insert("terms_wanted".into(), json!(marks));
        body.insert("known_terms".into(), json!(written.iter().filter(|(id, _)| id.starts_with("term:")).map(|(_, term)| term["term"].clone()).collect::<Vec<_>>()));
        body.insert("stops".into(), json!(stops));
        let evidence = stops_evidence(&stops);
        body.insert("original_passages".into(), json!(self.passages(group, evidence.clone())));
        let earlier: Vec<&Value> = CARD_BY_WEIGHT.iter().filter_map(|field| written.get(&format!("card:{field}"))).collect();
        if marks && !earlier.is_empty() {
            let (mut sent, mut evidence, mut fields): (Vec<&Value>, _, Vec<&str>) = (Vec::new(), evidence, card_fields(self.profile));
            for line in earlier {
                let mut more = evidence.clone();
                more.extend(stops_evidence(std::slice::from_ref(line)));
                let mut fuller = body.clone();
                fuller.insert("card_so_far".into(), json!(sent.iter().copied().chain([line]).collect::<Vec<_>>()));
                fuller.insert("original_passages".into(), json!(self.passages(group, more.clone())));
                if size(&Value::Object(fuller.clone())) <= room {
                    sent.push(line);
                    (body, evidence) = (fuller, more);
                } else {
                    fields.retain(|field| *field != text(line, "field"));
                }
            }
            body.insert("card_fields".into(), json!(fields));
        }
        Value::Object(body)
    }

    fn passages(&self, group: &[Part], more: BTreeSet<String>) -> Vec<Value> {
        let mut ids: HashSet<String> = group.iter().flat_map(|part| part.passages.iter()).map(|passage| text(passage, "id").to_string()).collect();
        ids.extend(more);
        crate::sections::read_by_ai(self.source).iter().filter(|snippet| ids.contains(text(snippet, "id"))).map(models::semantic_snippet).collect()
    }

    /// The texts of an answer under their names. What the request did not ask for is left out.
    pub fn texts(&self, group: &[Part], answer: &Value) -> Texts {
        self.texts_of(group.iter().map(|part| part.chapter.as_str()).collect(), group, answer)
    }

    fn texts_of(&self, stops: HashSet<&str>, group: &[Part], answer: &Value) -> Texts {
        let mut texts = Texts::new();
        for stop in list(answer, "stops").iter().filter(|stop| stops.contains(text(stop, "stop_id"))) {
            let mut stop = stop.clone();
            stop["evidence"] = tidy_evidence(&stop["evidence"]);
            self.tidy(&mut stop, &["question", "answer"]);
            texts.entry(format!("stop:{}", text(&stop, "stop_id"))).or_insert(stop);
        }
        if !has_card(self.profile) {
            return texts;
        }
        let ideas: HashSet<&str> = group.iter().flat_map(|part| part.ideas.iter()).map(|idea| text(idea, "id")).collect();
        for claim in list(answer, "claims").iter().filter(|claim| ideas.contains(text(claim, "idea_id"))) {
            texts.entry(format!("claim:{}", text(claim, "idea_id"))).or_insert_with(|| claim.clone());
        }
        for term in list(answer, "terms").iter().filter(|term| !text(term, "term").is_empty()) {
            let mut term = term.clone();
            term["evidence"] = if term["source"] == "document" { tidy_evidence(&term["evidence"]) } else { json!([]) };
            self.tidy(&mut term, &["meaning"]);
            texts.entry(format!("term:{}", text(&term, "term").to_lowercase())).or_insert(term);
        }
        let fields = card_fields(self.profile);
        for line in list(answer, "card").iter().filter(|line| fields.contains(&text(line, "field")) && !text(line, "text").is_empty()) {
            let mut line = line.clone();
            line["evidence"] = tidy_evidence(&line["evidence"]);
            self.tidy(&mut line, &["text"]);
            texts.entry(format!("card:{}", text(&line, "field"))).or_insert(line);
        }
        texts
    }

    /// The first stop, when it tells the abstract and other stops tell the rest of the document (F28).
    fn first_stop(&self) -> Option<String> {
        let kind = self.source.pointer("/metadata/document_sections/stops/0/kind").and_then(Value::as_str);
        (kind == Some("overview") && self.chapters.len() > 1).then(|| format!("stop:{}", self.chapters[0].0))
    }

    /// The name of the first stop among the texts, when `texts` has an answer of it and of another stop.
    pub fn first_stop_to_compare(&self, texts: &Texts) -> Option<String> {
        let first = self.first_stop().filter(|first| texts.get(first).is_some_and(|stop| !text(stop, "answer").is_empty()))?;
        (!self.later_stops(texts, false).is_empty()).then_some(first)
    }

    /// The other stops with an answer, for the comparison with the first one.
    fn later_stops(&self, texts: &Texts, with_evidence: bool) -> Vec<Value> {
        let first = self.first_stop();
        texts.iter().filter(|(id, stop)| id.starts_with("stop:") && Some(*id) != first.as_ref() && !text(stop, "answer").is_empty()).map(|(_, stop)| {
            let mut entry = json!({"stop_id": stop["stop_id"], "question": stop["question"], "result": stop["result"], "answer": stop["answer"]});
            if with_evidence {
                entry["evidence"] = stop["evidence"].clone();
            }
            entry
        }).collect()
    }

    /// Why a second text of the first stop does not say both sides.
    pub fn two_sides_fault(&self, old: &Value, new: &Value) -> Option<String> {
        if matches!(text(new, "result"), "yes" | "no") {
            return Some("its result is still a flat yes or no".into());
        }
        let cited = stops_evidence(std::slice::from_ref(old));
        stops_evidence(std::slice::from_ref(new)).is_subset(&cited).then(|| "it cites no passage of the other side".into())
    }

    /// The texts of an answer to a repair: also of the first stop, which an earlier group can have, and of ideas.
    pub fn repaired_texts(&self, group: &[Part], answer: &Value) -> Texts {
        let mut texts = self.texts_of(group.iter().map(|part| part.chapter.as_str()).chain(self.chapters.first().map(|(chapter, _)| chapter.as_str())).collect(), group, answer);
        for idea in list(answer, "ideas") {
            let Some(unit) = self.units.get(text(idea, "idea_id")) else { continue };
            texts.insert(format!("idea:{}", text(unit, "id")), json!({"idea_id": unit["id"], "title": self.tidy_idea(unit, text(idea, "title")), "summary": self.tidy_idea(unit, text(idea, "summary")), "explanation": self.tidy_idea(unit, text(idea, "explanation"))}));
        }
        texts
    }

    /// A text of an idea with the numbers as its passages print them and the words of the output language.
    fn tidy_idea(&self, unit: &Value, written: &str) -> String {
        wording::own_words(&wording::tidy(written.trim(), &self.document.cited_text(unit), self.language()), self.language())
    }

    /// The texts of an idea as they are now, for a repair.
    pub fn idea(&self, id: &str) -> Option<Value> {
        let unit = self.units.get(id.strip_prefix("idea:")?)?;
        Some(json!({"idea_id": unit["id"], "title": unit["title"], "summary": unit["summary"], "explanation": text(unit, "explanation")}))
    }

    /// What is new and wrong in the second text of an idea. A number that the first text had already is not its fault.
    fn idea_faults(&self, item: &Value) -> Vec<String> {
        let Some(unit) = self.units.get(text(item, "idea_id")) else { return vec!["the idea is unknown".into()] };
        let passages = self.document.cited_text(unit);
        let cited = self.document.passages(&passages);
        let mut faults = Vec::new();
        for (field, most) in [("title", TITLE_CHARS_OF_AN_IDEA), ("summary", SUMMARY_CHARS), ("explanation", EXPLANATION_CHARS)] {
            let (old, new) = (text(unit, field), text(item, field));
            if new.is_empty() != old.is_empty() || new.chars().count() > most {
                faults.push(format!("{field} is empty or longer than {most} characters"));
            }
            let reasons = |written: &str| -> Vec<String> {
                let numbers = cited.alarms(written, self.language()).iter().map(|alarm| alarm.reason()).collect::<Vec<_>>();
                numbers.into_iter().chain(self.document.refused(written, &passages).map(|refusal| refusal.reason())).chain(wording::other_language(written, self.language()).map(|reason| reason.to_string())).collect()
            };
            let before = reasons(old);
            faults.extend(reasons(new).into_iter().filter(|reason| !before.contains(reason)));
        }
        if ["title", "summary", "explanation"].iter().all(|field| self.tidy_idea(unit, text(unit, field)) == text(item, field)) {
            faults.push("the text did not change".into());
        }
        faults
    }

    /// The ideas of a group with notes and without a claim to review, as entries that hold only their names.
    pub fn ideas_without_a_claim(&self, group: &[Part], texts: &Texts) -> Texts {
        let ids = group.iter().flat_map(|part| &part.ideas).map(|idea| text(idea, "id"));
        ids.filter(|id| !texts.contains_key(&format!("claim:{id}")) && self.units.get(*id).is_some_and(|unit| !ideas::notes(unit).is_empty())).map(|id| (format!("idea:{id}"), json!({"idea_id": id}))).collect()
    }

    /// The limits that the AI wrote, for the review. The last `own` lines are of the app.
    pub fn limits(&self, own: usize) -> Texts {
        let lines = list(self.knowledge, "limitations");
        lines[..lines.len().saturating_sub(own)].iter().enumerate().map(|(number, line)| (format!("limit:{number}"), json!({"limit": line}))).collect()
    }

    /// The numbers of a text get the form that its passages print, before anything is checked.
    fn tidy(&self, item: &mut Value, fields: &[&str]) {
        let cited = self.document.cited_text(item);
        for field in fields {
            if let Some(written) = item[*field].as_str() {
                item[*field] = json!(wording::tidy(written, &cited, self.language()));
            }
        }
    }

    /// The stops that an answer forgot, as empty texts, so that they are asked for once more.
    pub fn add_forgotten_stops(&self, group: &[Part], texts: &mut Texts) {
        for part in group {
            texts.entry(format!("stop:{}", part.chapter)).or_insert_with(|| json!({"stop_id": part.chapter, "question": "", "answer": "", "result": null, "evidence": [], "idea_ids": []}));
        }
    }

    /// Every reason why a text may not be shown.
    pub fn faults(&self, id: &str, item: &Value) -> Vec<String> {
        match id.split_once(':').map(|(kind, _)| kind) {
            Some("claim") => return self.claim_faults(item).into_iter().collect(),
            Some("idea") => return self.idea_faults(item),
            Some("stop") if text(item, "answer").is_empty() => return Vec::new(),
            _ => {}
        }
        let (texts, most): (&[&str], &[usize]) = match id.split_once(':').map(|(kind, _)| kind) {
            Some("stop") => (&["question", "answer"], &[QUESTION_CHARS, ANSWER_CHARS]),
            Some("term") => (&["term", "meaning"], &[TERM_CHARS, MEANING_CHARS]),
            _ => (&["text"], &[CARD_CHARS]),
        };
        let mut faults = Vec::new();
        for (name, most) in texts.iter().zip(most) {
            let length = text(item, name).chars().count();
            if length == 0 || length > *most {
                faults.push(format!("{name} is empty or longer than {most} characters"));
            }
        }
        let added = item["source"] == "distill";
        if added {
            // Nothing proves a number of a meaning that is not from the document.
            if text(item, "meaning").chars().any(|character| character.is_ascii_digit()) {
                faults.push("a meaning that is not from the document may have no number".into());
            }
        } else if let Err(fault) = self.evidence_fault(item) {
            faults.push(fault);
            return faults;
        }
        let passages = self.document.cited_text(item);
        let cited = self.document.passages(&passages);
        for name in texts.iter().filter(|name| **name != "term") {
            let written = text(item, name);
            if !added {
                faults.extend(cited.alarms(written, self.language()).iter().map(|alarm| alarm.reason()));
            }
            faults.extend(self.document.refused(written, &passages).map(|refusal| refusal.reason()));
            faults.extend(wording::other_language(written, self.language()));
        }
        if id.starts_with("stop:") {
            faults.extend(result_fault(item));
        }
        if !added {
            faults.extend(self.owner_fault(id, item, |sentence| sentence.reported));
        }
        faults
    }

    /// A reason to look at a text again that does not refuse it: its sentence names another work, and only a reader can say
    /// whether the value is of that work. The second text stands when the review has nothing against it.
    pub fn doubt(&self, id: &str, item: &Value) -> Option<String> {
        if id.starts_with("stop:") && (text(item, "answer").is_empty() || text(item, "question").is_empty()) {
            return Some("this stop has no question with an answer yet; write them from its passages".into());
        }
        if id.starts_with("claim:") || item["source"] == "distill" || self.owner_fault(id, item, |sentence| sentence.reported).is_some() {
            return None;
        }
        self.owner_fault(id, item, |sentence| sentence.of_others).map(|_| {
            let sentences = self.sentences(item);
            let quoted = owner::only_of_others(&sentences);
            let marks = marks_of(sentences.iter().filter(|sentence| sentence.of_others && (sentence.quoted || !quoted)));
            format!("a cited sentence names another work ({}). If the text tells what that work says, say so in the text. If it tells what this study did or found, write the same text again", marks.join(", "))
        }).or_else(|| wording::unclear([text(item, "answer"), text(item, "text")].concat().as_str()).map(str::to_string))
    }

    fn evidence_fault(&self, item: &Value) -> Result<(), String> {
        if list(item, "evidence").is_empty() {
            return Err("it cites no passage".into());
        }
        let known: HashSet<String> = self.document.ids().map(str::to_string).collect();
        if list(item, "evidence").iter().flat_map(|entry| list(entry, "snippet_ids")).any(|id| !known.contains(id.as_str().unwrap_or_default())) {
            return Err("it cites a passage that does not exist".into());
        }
        let quoted = json!({"id": "text", "evidence": item["evidence"]});
        models::validate_grounding(self.source, &[quoted], &[]).map_err(|_| "a quote is not in its passages word for word, or its passages do not stand one after another".into())
    }

    /// The sentences of the passages that an item cites, for each quote: whose they are, and which ones are quoted.
    fn sentences(&self, item: &Value) -> Vec<owner::Sentence> {
        list(item, "evidence").iter().flat_map(|entry| owner::sentences_of(&self.document.cited_text(&json!({"evidence": [entry]})), text(entry, "quote"), self.raised)).collect()
    }

    /// The numbers of a text that stand only in sentences about other works, and the marks of these works.
    fn numbers_of_others(&self, written: &str, sentences: &[owner::Sentence], others: fn(&owner::Sentence) -> bool) -> Option<(String, Vec<String>)> {
        if !sentences.iter().any(others) {
            return None;
        }
        let own: Vec<&str> = sentences.iter().filter(|sentence| !others(sentence)).map(|sentence| sentence.text.as_str()).collect();
        let own = self.document.passages(&own.join("\n")).alarms(written, self.language());
        let everywhere = self.document.passages(&sentences.iter().map(|sentence| sentence.text.as_str()).collect::<Vec<_>>().join("\n")).alarms(written, self.language());
        let number = own.into_iter().find(|alarm| !everywhere.contains(alarm))?;
        Some((number.printed, marks_of(sentences.iter().filter(|sentence| others(sentence)))))
    }

    /// A value of a cited work may be told, and the text must say whose it is. It is never what this study found or did.
    fn owner_fault(&self, id: &str, item: &Value, others: fn(&owner::Sentence) -> bool) -> Option<String> {
        if id.starts_with("term:") {
            return None;
        }
        let sentences = self.sentences(item);
        let written = [text(item, "question"), text(item, "answer"), text(item, "text")].join(" ");
        let about = if owner::only(&sentences, others) {
            format!("the cited sentence is about another work ({})", marks_of(sentences.iter().filter(|sentence| sentence.quoted)).join(", "))
        } else {
            let (number, marks) = self.numbers_of_others(&written, &sentences, others)?;
            format!("the number {number} is of another work ({})", marks.join(", "))
        };
        match id {
            "card:studied" | "card:how" | "card:found" | "card:concluded" | "card:limits" => Some(format!("{about}, not of this study")),
            _ if owner::says_so(text(item, "answer")) || owner::says_so(text(item, "text")) => None,
            _ => Some(format!("{about}; say so in the text")),
        }
    }

    /// The faults of a second text. An idea with a number in a sentence that cites a work is of this study when the AI says so
    /// twice and the sentence tells what was done or shown here (F35).
    pub fn faults_again(&self, id: &str, item: &Value) -> Vec<String> {
        let faults = self.faults(id, item);
        let done_here = || {
            let unit = self.units.get(text(item, "idea_id"))?;
            let sentences = self.sentences(unit);
            let mut others = sentences.iter().filter(|sentence| sentence.of_others && sentence.quoted).peekable();
            Some(others.peek().is_some() && others.all(owner::is_done_here))
        };
        if id.starts_with("claim:") && item["owner"] == "this_study" && !faults.is_empty() && done_here() == Some(true) { Vec::new() } else { faults }
    }

    fn claim_faults(&self, claim: &Value) -> Option<String> {
        let unit = self.units.get(text(claim, "idea_id"))?;
        let sentences = self.sentences(unit);
        let quoted = || sentences.iter().filter(|sentence| sentence.quoted);
        let marks = marks_of(quoted());
        match text(claim, "owner") {
            "this_study" if owner::only_of_others(&sentences) => Some(format!("every sentence that this idea cites names another work ({}); is it a result of this study?", marks.join(", "))),
            "this_study" if !owner::says_so(text(unit, "summary")) => self.numbers_of_others(text(unit, "summary"), &sentences, |sentence| sentence.of_others).map(|(number, marks)| format!("the number {number} of this idea is of another work ({}); is it a result of this study?", marks.join(", "))),
            "other_study" if marks.is_empty() && !quoted().any(|sentence| sentence.of_others) => Some("no sentence that this idea cites names another work".into()),
            "distill" if !sentences.is_empty() => Some("this idea cites the document, so it is not added by the app".into()),
            owner if !OWNERS.contains(&owner) => Some("the owner is unknown".into()),
            _ => None,
        }
    }

    /// The requests that send texts back, with every reason. Each one has all the passages of the group and as many texts as
    /// fit into `room`. A line of the card has the line of the requests before beside it.
    pub fn repair_bodies(&self, group: &[Part], texts: &Texts, written: &Texts, reasons: &BTreeMap<String, Vec<String>>, room: usize) -> Vec<Value> {
        let sent_back: Vec<Value> = reasons.iter().filter_map(|(id, reasons)| {
            let mut entry = json!({"id": id, "text": texts.get(id)?, "reasons": reasons});
            if let Some(unit) = id.strip_prefix("claim:").and_then(|id| self.units.get(id)) {
                entry["idea"] = idea_for_the_ai(unit);
            }
            if let Some(unit) = id.strip_prefix("idea:").and_then(|id| self.units.get(id)) {
                entry["evidence"] = unit["evidence"].clone();
            }
            if let Some(line) = written.get(id).filter(|_| id.starts_with("card:")) {
                entry["earlier"] = json!({"text": line["text"], "evidence": line["evidence"]});
            }
            Some(entry)
        }).collect();
        let mut body = self.body();
        body.insert("sent_back".into(), json!([]));
        let mut cited = stops_evidence(&texts.values().cloned().collect::<Vec<_>>());
        cited.extend(stops_evidence(&sent_back));
        if self.first_stop().is_some_and(|first| reasons.get(&first).is_some_and(|reasons| one_sided(reasons))) {
            let mut all = written.clone();
            all.extend(texts.clone());
            let later = self.later_stops(&all, true);
            cited.extend(stops_evidence(&later));
            body.insert("later_stops".into(), json!(later));
        }
        body.insert("original_passages".into(), json!(self.passages(group, cited)));
        let body = Value::Object(body);
        let empty = size(&body);
        let mut filled = empty;
        let mut bodies: Vec<Value> = Vec::new();
        for entry in sent_back {
            let needed = size(&entry);
            if bodies.is_empty() || filled + needed > room {
                bodies.push(body.clone());
                filled = empty;
            }
            filled += needed;
            if let Some(entries) = bodies.last_mut().and_then(|body| body["sent_back"].as_array_mut()) {
                entries.push(entry);
            }
        }
        bodies
    }

    /// The requests that review texts. Texts that do not fit into one are divided. `written` has the texts of all stops when the
    /// first stop is to be compared with them.
    pub fn review_bodies(&self, group: &[Part], texts: &Texts, written: Option<&Texts>, room: usize) -> Vec<Value> {
        let body = self.review_body(group, texts, written);
        if size(&body) <= room || texts.len() < 2 {
            return vec![body];
        }
        // The ideas with notes need only their own passages, so they go first into a request of their own.
        let (mut first, mut second): (Texts, Texts) = texts.clone().into_iter().partition(|(id, item)| !self.has_notes(id, item));
        if first.is_empty() || second.is_empty() {
            first = texts.clone();
            second = first.split_off(&texts.keys().nth(texts.len() / 2).cloned().unwrap_or_default());
        }
        [first, second].iter().flat_map(|half| self.review_bodies(group, half, written, room)).collect()
    }

    /// An entry of a review that brings the notes of an idea: the first look at its texts.
    fn has_notes(&self, id: &str, item: &Value) -> bool {
        (id.starts_with("claim:") || id.starts_with("idea:")) && item.get("summary").is_none() && self.units.get(text(item, "idea_id")).is_some_and(|unit| !ideas::notes(unit).is_empty())
    }

    fn review_body(&self, group: &[Part], texts: &Texts, written: Option<&Texts>) -> Value {
        let mut found = BTreeSet::new();
        let group = if texts.iter().all(|(id, item)| self.has_notes(id, item)) { &[] } else { group };
        let items: Vec<Value> = texts.iter().map(|(id, item)| {
            let mut entry = json!({"item_id": id});
            for (key, value) in item.as_object().into_iter().flatten().filter(|(key, value)| !matches!(key.as_str(), "stop_id" | "idea_id" | "idea_ids" | "field" | "evidence") && !value.is_null()) {
                entry[key] = value.clone();
            }
            if let Some(line) = item["limit"].as_str() {
                entry["cited"] = json!(self.finder.passages(line, &ideas::quotes_near(line, list(self.knowledge, "units"))));
                found.extend(list(&entry, "cited").iter().filter_map(Value::as_str).map(str::to_string));
                return entry;
            }
            let cited = if let Some(unit) = self.units.get(text(item, "idea_id")) {
                if item.get("title").is_none() {
                    entry["title"] = unit["title"].clone();
                }
                // The second text of an idea stands in the item itself; its notes were read with the first one.
                if item.get("summary").is_none() {
                    entry["summary"] = unit["summary"].clone();
                    let notes: Vec<Value> = ideas::notes(unit).into_iter().map(|(id, note)| {
                        let mut entry = json!({"item_id": id, "text": note});
                        let passages = self.finder.passages(note, &ideas::quotes(unit));
                        if !passages.is_empty() {
                            entry["cited"] = json!(passages);
                            found.extend(passages);
                        }
                        entry
                    }).collect();
                    if !notes.is_empty() {
                        entry["notes"] = json!(notes);
                        // Without the passages of the group, the idea brings its own.
                        if group.is_empty() {
                            found.extend(stops_evidence(std::slice::from_ref(unit)));
                        }
                    }
                } else {
                    found.extend(stops_evidence(std::slice::from_ref(unit)));
                }
                unit
            } else {
                found.extend(stops_evidence(std::slice::from_ref(item)));
                item
            };
            entry["cited"] = json!(stops_evidence(std::slice::from_ref(cited)));
            entry
        }).collect();
        let mut body = self.body();
        body.insert("items".into(), json!(items));
        if let Some(written) = written.filter(|_| self.first_stop().is_some_and(|first| texts.contains_key(&first))) {
            body.insert("later_stops".into(), json!(self.later_stops(written, false)));
        }
        body.insert("original_passages".into(), json!(self.passages(group, found)));
        Value::Object(body)
    }

    /// The faults that a review names, by text, with the reviewer's owner of a claim, and the notes and limits it speaks against.
    pub fn issues(&self, texts: &Texts, answer: &Value) -> Found {
        let mut found = Found::default();
        for issue in list(answer, "issues") {
            let (id, verdict, owner) = (text(issue, "item_id"), text(issue, "verdict"), text(issue, "owner"));
            let reason = format!("{A_REVIEW_SAYS}{verdict}: {}", text(issue, "reason"));
            if id.starts_with("note:") || id.starts_with("limit:") {
                // The reviewer has some passages of the document, so a warning that they do not prove stays.
                if !matches!(verdict, "unsupported" | "overstated") && self.was_sent(id, texts) {
                    found.notes.entry(id.to_string()).or_default().push(reason);
                }
                continue;
            }
            let Some(item) = texts.get(id) else { continue };
            let Some(idea) = id.strip_prefix("claim:").or(id.strip_prefix("idea:")) else {
                found.faults.entry(id.to_string()).or_default().push(reason);
                continue;
            };
            if id.starts_with("claim:") && OWNERS.contains(&owner) && item["owner"] != owner {
                found.faults.entry(id.to_string()).or_default().push(format!("{A_REVIEW_SAYS}{owner}: {}", text(issue, "reason")));
                found.owners.insert(id.to_string(), owner.to_string());
            }
            if verdict != "wrong_owner" {
                found.faults.entry(format!("idea:{idea}")).or_default().push(reason);
            }
        }
        found
    }

    /// The note or the limit was in the request with these texts.
    fn was_sent(&self, id: &str, texts: &Texts) -> bool {
        if id.starts_with("limit:") {
            return texts.contains_key(id);
        }
        texts.values().filter_map(|item| self.units.get(text(item, "idea_id"))).any(|unit| ideas::notes(unit).iter().any(|(note, _)| note == id))
    }

    /// The digest from the texts that passed. `left_out` names the lines of the card whose text did not pass.
    pub fn record(&self, texts: &Texts, left_out: &BTreeSet<String>) -> Value {
        let marks = has_card(self.profile);
        let stops: Vec<Value> = self.chapters.iter().map(|(chapter, ideas)| {
            let written = texts.get(&format!("stop:{chapter}")).cloned().unwrap_or(Value::Null);
            let answered = !text(&written, "answer").is_empty() && !text(&written, "question").is_empty();
            let own: HashSet<&str> = ideas.iter().map(|idea| text(idea, "id")).collect();
            let mut chosen: Vec<&str> = Vec::new();
            for id in list(&written, "idea_ids").iter().filter_map(Value::as_str).filter(|id| own.contains(id)) {
                if !chosen.contains(&id) {
                    chosen.push(id);
                }
            }
            if chosen.is_empty() {
                chosen = main_ideas(self.knowledge, chapter, ideas);
            }
            chosen.truncate(MOST_IDEAS);
            json!({
                "chapter_id": chapter,
                "question": if answered { text(&written, "question") } else { "" },
                "result": if answered && RESULTS.contains(&text(&written, "result")) { written["result"].clone() } else { Value::Null },
                "answer": if answered { text(&written, "answer") } else { "" },
                "evidence": if answered { written["evidence"].clone() } else { json!([]) },
                "idea_ids": chosen,
            })
        }).collect();
        let card = marks.then(|| card_fields(self.profile).into_iter().map(|field| {
            let id = format!("card:{field}");
            match texts.get(&id) {
                Some(line) => json!({"field": field, "state": STATED, "text": line["text"], "evidence": line["evidence"]}),
                None => json!({"field": field, "state": if left_out.contains(&id) { LEFT_OUT } else { NOT_STATED }, "text": null, "evidence": []}),
            }
        }).collect::<Vec<_>>());
        let mut claims = Map::new();
        for unit in list(self.knowledge, "units").iter().filter(|_| marks) {
            claims.insert(text(unit, "id").into(), self.claim(unit, texts));
        }
        // A term that no text has gets no button on the page, so nobody could read its meaning.
        let shown = self.shown_texts(&json!(stops), &json!(card));
        let mut terms: Vec<Value> = texts.iter().filter(|(id, term)| marks && id.starts_with("term:") && terms::stands_in(text(term, "term"), &shown)).map(|(_, term)| json!({"term": term["term"], "meaning": term["meaning"], "source": term["source"], "evidence": term["evidence"]})).collect();
        // A meaning of the document comes first when there are too many.
        terms.sort_by_key(|term| term["source"] != "document");
        terms.truncate(MOST_TERMS);
        json!({"version": VERSION, "profile": self.profile, "card": card, "stops": stops, "claims": claims, "terms": terms, "failed": null})
    }

    /// The terms that stand in no text of the piece.
    pub fn unseen_terms(&self, texts: &Texts, record: &Value) -> Vec<String> {
        let shown = self.shown_texts(&record["stops"], &record["card"]);
        texts.iter().filter(|(id, _)| id.starts_with("term:")).map(|(_, term)| text(term, "term").to_string()).filter(|term| !terms::stands_in(term, &shown)).collect()
    }

    /// The texts in which the page looks for a term. It shows an idea that a stop names, and each one that a chapter leads to,
    /// from idea to idea.
    fn shown_texts(&self, stops: &Value, card: &Value) -> Vec<String> {
        let digest = [(stops, "question"), (stops, "answer"), (card, "text")].into_iter().flat_map(|(part, field)| part.as_array().into_iter().flatten().map(move |item| text(item, field)));
        let of = |item: &Value, field: &str| list(item, field).iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
        let mut seen: HashSet<String> = HashSet::new();
        let mut next: Vec<String> = list(self.knowledge, "chapters").iter().flat_map(|chapter| of(chapter, "unit_ids")).collect();
        while let Some(id) = next.pop() {
            if let Some(unit) = self.units.get(&id).filter(|_| seen.insert(id.clone())) {
                next.extend(of(unit, "child_ids"));
            }
        }
        seen.extend(stops.as_array().into_iter().flatten().flat_map(|stop| of(stop, "idea_ids")));
        let ideas = seen.iter().filter_map(|id| self.units.get(id)).flat_map(|unit| [text(unit, "summary"), text(unit, "explanation")].into_iter().chain(list(unit, "caveats").iter().filter_map(Value::as_str)));
        digest.chain(ideas).map(str::to_string).collect()
    }

    fn claim(&self, unit: &Value, texts: &Texts) -> Value {
        if list(unit, "evidence").is_empty() {
            return json!({"owner": "distill", "citations": []});
        }
        let written = texts.get(&format!("claim:{}", text(unit, "id"))).cloned().unwrap_or(Value::Null);
        let owner = Some(text(&written, "owner")).filter(|owner| OWNERS.contains(owner)).unwrap_or("unclear");
        // The marks are read from the document: every one of the quoted sentences, and the ones that the AI names when they stand
        // in the same passages, because a sentence can speak of the work that an earlier one names (F33).
        let sentences = self.sentences(unit);
        let named: Vec<String> = list(&written, "citations").iter().filter_map(Value::as_str).flat_map(|mark| owner::named_marks(mark, self.raised)).collect();
        let stand = marks_of(sentences.iter().filter(|sentence| sentence.quoted));
        let mut marks: Vec<String> = marks_of(sentences.iter()).into_iter().filter(|mark| owner == "other_study" && (stand.contains(mark) || named.contains(mark))).collect();
        // When there are too many, the ones that the AI names stay, in the order of the document.
        let mut room = MOST_CITATIONS.saturating_sub(marks.iter().filter(|mark| named.contains(mark)).count());
        marks.retain(|mark| {
            let fits = named.contains(mark) || room > 0;
            room = if named.contains(mark) { room } else { room.saturating_sub(1) };
            fits
        });
        marks.truncate(MOST_CITATIONS);
        json!({"owner": owner, "citations": marks})
    }
}

fn marks_of<'s>(sentences: impl Iterator<Item = &'s owner::Sentence>) -> Vec<String> {
    let mut marks: Vec<String> = Vec::new();
    for mark in sentences.flat_map(|sentence| &sentence.marks) {
        if !marks.contains(mark) {
            marks.push(mark.clone());
        }
    }
    marks
}

/// The ideas of a chapter that stand for it when nobody chose: the ones that the chapter names, checked ones first.
fn main_ideas<'v>(knowledge: &'v Value, chapter: &str, ideas: &'v [Value]) -> Vec<&'v str> {
    let named: Vec<&str> = list(knowledge, "chapters").iter().find(|item| text(item, "id") == chapter).map(|item| list(item, "unit_ids").iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let mut chosen: Vec<&Value> = ideas.iter().filter(|idea| named.contains(&text(idea, "id"))).collect();
    if chosen.is_empty() {
        chosen = ideas.iter().collect();
    }
    chosen.sort_by_key(|idea| idea["status"] != "source");
    chosen.into_iter().map(|idea| text(idea, "id")).collect()
}

/// The stops of a piece without a digest: their ideas, and no text.
pub fn bare_stops(knowledge: &Value) -> Vec<Value> {
    ideas_by_chapter(knowledge).iter().map(|(chapter, ideas)| {
        let ideas: Vec<&str> = main_ideas(knowledge, chapter, ideas).into_iter().take(MOST_IDEAS).collect();
        json!({"chapter_id": chapter, "question": "", "result": null, "answer": "", "evidence": [], "idea_ids": ideas})
    }).collect()
}

/// Adds the texts of a group. A later line of the card was written with the earlier one beside it, and the next part of a stop
/// with the answer for the parts before: both speak for all of the document so far, so the later text stands.
pub fn join(texts: &mut Texts, new: Texts) {
    for (id, item) in new {
        let later = id.starts_with("card:") || id.starts_with("stop:") && !text(&item, "answer").is_empty();
        if later || !texts.contains_key(&id) {
            texts.insert(id, item);
        }
    }
}

fn result_fault(stop: &Value) -> Option<String> {
    let result = stop["result"].as_str()?;
    let first = text(stop, "answer").to_lowercase().split(|character: char| !character.is_alphabetic()).next().unwrap_or_default().to_string();
    let says = |words: &[&str]| words.contains(&first.as_str());
    let against = match result {
        "yes" => says(&["không", "no", "not"]),
        "no" => says(&["có", "yes"]),
        "very_little" | "partly" | "not_stated" => false,
        _ => return Some("result has an unknown value".into()),
    };
    against.then(|| format!("result says {result} and the answer says the opposite"))
}

/// A review said that a text tells only the side of the abstract.
pub fn one_sided(reasons: &[String]) -> bool {
    reasons.iter().any(|reason| reason.starts_with(&format!("{A_REVIEW_SAYS}one_sided")))
}

fn stops_evidence(items: &[Value]) -> BTreeSet<String> {
    let of = |item: &Value| list(item, "evidence").iter().flat_map(|entry| list(entry, "snippet_ids")).filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
    items.iter().flat_map(|item| of(item).into_iter().chain(item.get("earlier").map(of).unwrap_or_default())).collect()
}

/// Evidence in the shape of the record: only its two fields, and no empty entry.
fn tidy_evidence(evidence: &Value) -> Value {
    let entries = evidence.as_array().into_iter().flatten().filter(|entry| entry["snippet_ids"].as_array().is_some_and(|ids| !ids.is_empty()) && !text(entry, "quote").is_empty());
    Value::Array(entries.take(MOST_EVIDENCE).map(|entry| json!({"snippet_ids": entry["snippet_ids"], "quote": entry["quote"]})).collect())
}

#[cfg(test)]
#[path = "writing_tests.rs"]
pub(crate) mod tests;
