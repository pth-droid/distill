//! The digest of a document inside the pipeline (change `paper-profile`, T7). What is asked, what is checked and what is
//! stored is in `crate::document_digest`; this module cleans the notes of the ideas, runs the requests and keeps their answers.
//!
//! It runs after synthesis has fixed the ideas and only for a document with sections. For each group of stops: write, review,
//! and, only when a text has a fault, send the faulty texts back once and review the new ones. A text that fails again is left
//! out. The review reads the ideas, their notes and the limits too: a note or a limit that it speaks against is left out, and an
//! idea that is wrong goes into the same repair. The last review compares the first stop, which tells the abstract, with the
//! others. The step never fails the piece: `document_digest.failed` says why there is no digest, and only a cancelled job stops.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Value};

use super::{Contract, Pipeline, PipelineError, PipelineFailure};
use crate::document_digest::{self as digest, absence::Document, ideas, limits, profile, writing};

/// Changes when the requests or the checks change, so that a saved answer is not used for another question.
const REVISION: u32 = 4;

/// What the step leaves for the rest of the run.
pub(super) struct DigestPass {
    digest: Option<Value>,
    record: Option<Value>,
    /// How many of the last limits are lines of the app.
    own_limits: usize,
}

impl DigestPass {
    /// The knowledge as it is saved. A source that is no document keeps its bytes.
    pub(super) fn saved(&self, knowledge: &Value) -> Value {
        digest::with_digest(knowledge, self.digest.as_ref())
    }

    /// The entry of `generation.json`; `None` for a source that is no document.
    pub(super) fn record(&self) -> Option<&Value> {
        self.record.as_ref()
    }

    /// Adds a line of the app to the limits. True when the list changed.
    pub(super) fn add_limitation(&mut self, knowledge: &mut Value, line: &str) -> bool {
        let Some(items) = knowledge.get_mut("limitations").and_then(Value::as_array_mut) else { return false };
        if items.iter().any(|item| item == line) {
            return false;
        }
        match self.record {
            Some(_) => limits::add_line(items, line, &mut self.own_limits),
            None => items.push(json!(line)),
        }
        true
    }
}

/// What the requests of a digest gave.
#[derive(Default)]
struct Outcome {
    texts: writing::Texts,
    left_out: BTreeSet<String>,
    /// The reasons of every text that was sent back, and of the ones that were left out.
    sent_back: BTreeMap<String, Vec<String>>,
    dropped: BTreeMap<String, Vec<String>>,
    /// The reasons of a later text that failed, where the text of an earlier request stays.
    kept: BTreeMap<String, Vec<String>>,
    /// The lines of the card that a later request replaced, in the order in which they were written.
    replaced: BTreeMap<String, Vec<String>>,
    /// What the review found in the ideas and the limits.
    ideas: ideas::Changes,
}

pub(super) async fn run(
    pipeline: &Pipeline,
    source: &Value,
    knowledge: &mut Value,
    own_limits: &[String],
    wanted: Option<&str>,
    work_dir: &Path,
) -> Result<DigestPass, PipelineFailure> {
    if !crate::sections::is_document(source) {
        return Ok(DigestPass { digest: None, record: None, own_limits: 0 });
    }
    let document = Document::new(source, knowledge);
    let ideas = limits::clean_ideas(&document, knowledge);
    let shown = limits::choose(&document, knowledge, own_limits);
    let kind = profile::of(source, wanted);
    let count = shown["of_the_app"].as_u64().unwrap_or(0) as usize;
    let mut checks = json!({"revision": REVISION, "profile": kind, "ideas": ideas, "limits": shown});
    let done = |digest: Value, checks: Value| Ok(DigestPass { digest: Some(digest), record: Some(checks), own_limits: count });
    if kind == "none" {
        return done(digest::empty(kind, writing::bare_stops(knowledge), None), checks);
    }
    pipeline.notify("analyzing", "Writing the digest of the document", json!({}))?;
    let failed = |knowledge: &Value, reason: &str, detail: &str, mut checks: Value| {
        checks["digest"] = json!({"status": "failed", "reason": reason, "detail": detail});
        done(digest::empty(kind, writing::bare_stops(knowledge), Some(reason)), checks)
    };
    let writer = writing::Writer::new(source, knowledge, kind);
    let Ok(room) = pipeline.budget(&Contract::DigestDraft.schema(), "digest").map(|room| room.saturating_sub(writing::WRITE.len().max(writing::REPAIR.len()))) else {
        return failed(knowledge, "checks", "too_large", checks);
    };
    // The answer to a review has a small schema, so its request has more room for the texts.
    let review_room = pipeline.budget(&Contract::DigestReview.schema(), "digest").map_or(room, |room| room.saturating_sub(writing::REVIEW.len()));
    let outcome = match write(pipeline, &writer, [room, review_room], count, work_dir).await {
        Ok(outcome) => outcome,
        Err(PipelineFailure::Cancelled) => return Err(PipelineFailure::Cancelled),
        // A provider that a person stopped says so with its own error.
        Err(PipelineFailure::Provider(error)) if error.code == "cancelled" => return Err(PipelineFailure::Provider(error)),
        // The text of the error is not kept: it can hold anything that the provider said.
        Err(PipelineFailure::Provider(error)) => return failed(knowledge, "provider", &error.code, checks),
        Err(PipelineFailure::Pipeline(error)) => return failed(knowledge, "checks", if error.message.contains("context") { "too_large" } else { "invalid_answer" }, checks),
    };
    if !outcome.ideas.is_empty() {
        checks["ideas_after_the_review"] = outcome.ideas.apply(knowledge);
        // The new texts and notes keep the rules of all the others.
        let again = limits::clean_ideas(&Document::new(source, knowledge), knowledge);
        checks["ideas_after_the_review"]["checks"] = again;
    }
    let writer = writing::Writer::new(source, knowledge, kind);
    let record = writer.record(&outcome.texts, &outcome.left_out);
    // The checks that every reload makes again.
    let saved = digest::with_digest(knowledge, Some(&record));
    if digest::normalize_stored(&record).and_then(|_| digest::check_stored(source, &saved)).is_err() {
        return failed(knowledge, "checks", "self_check", checks);
    }
    let answered = digest::list(&record, "stops").iter().filter(|stop| !digest::text(stop, "answer").is_empty()).count();
    if answered == 0 && record["card"].as_array().is_none_or(|card| card.iter().all(|line| line["state"] != digest::STATED)) {
        checks["digest_texts"] = json!({"sent_back": outcome.sent_back, "left_out": outcome.dropped});
        return failed(knowledge, "checks", "no_text_passed", checks);
    }
    let unseen = writer.unseen_terms(&outcome.texts, &record);
    checks["digest"] = json!({"status": "written", "stops": digest::list(&record, "stops").len(), "answered": answered, "sent_back": outcome.sent_back, "left_out": outcome.dropped, "earlier_text_kept": outcome.kept, "card_lines_replaced": outcome.replaced, "terms_in_no_text": {"count": unseen.len(), "terms": unseen}});
    done(record, checks)
}

/// `room` is the number of characters that a request has for its data, to write and to review, `own_limits` the number of the last limits that are of the app.
async fn write(pipeline: &Pipeline, writer: &writing::Writer<'_>, [room, review_room]: [usize; 2], own_limits: usize, work_dir: &Path) -> Result<Outcome, PipelineFailure> {
    // The review holds the passages and the texts, the request to write holds the passages and the ideas.
    let groups = writing::groups(writer.source, writer.knowledge, writing::room_of_a_group(room));
    let mut outcome = Outcome::default();
    for (index, group) in groups.iter().enumerate() {
        pipeline.notify("analyzing", format!("Writing the digest, part {} of {}", index + 1, groups.len()), json!({}))?;
        let answer = stage(pipeline, &format!("{index:03}_write"), Contract::DigestDraft, writer.write_body(group, &outcome.texts, room), writing::WRITE, work_dir).await?;
        let mut texts = writer.texts(group, &answer);
        writer.add_forgotten_stops(group, &mut texts);
        // A line of the card that comes back the same has passed already.
        texts.retain(|id, item| !id.starts_with("card:") || outcome.texts.get(id).is_none_or(|earlier| earlier["text"] != item["text"]));
        let mut faults = code_faults(writer, &texts);
        for (id, item) in &texts {
            if let Some(doubt) = writer.doubt(id, item) {
                faults.entry(id.clone()).or_default().push(doubt);
            }
        }
        let mut owners = BTreeMap::new();
        let mut to_read: writing::Texts = texts.iter().filter(|(id, item)| !is_empty(id, item)).map(|(id, item)| (id.clone(), item.clone())).collect();
        to_read.extend(writer.ideas_without_a_claim(group, &texts));
        // The last review has the answers of all stops, so it compares the first one with them, and it reads the limits.
        let mut all = None;
        let mut first_stop = None;
        if index + 1 == groups.len() {
            to_read.extend(writer.limits(own_limits));
            let mut together = outcome.texts.clone();
            together.extend(texts.clone());
            first_stop = writer.first_stop_to_compare(&together);
            if let Some(first) = &first_stop {
                to_read.entry(first.clone()).or_insert_with(|| together[first].clone());
            }
            all = Some(together);
        }
        if !to_read.is_empty() {
            let mut found = review(pipeline, writer, &format!("{index:03}_review"), group, &to_read, all.as_ref(), review_room, work_dir).await?;
            if let Some(first) = first_stop.as_ref().filter(|first| !texts.contains_key(*first)) {
                // Its own review was with its group; only the comparison is new.
                if found.faults.get(first).is_some_and(|reasons| writing::one_sided(reasons)) {
                    texts.insert(first.clone(), to_read[first].clone());
                } else {
                    found.faults.remove(first);
                }
            }
            owners = found.owners;
            outcome.ideas.left_out.extend(found.notes);
            for (id, reasons) in found.faults {
                if let Some(idea) = writer.idea(&id) {
                    texts.insert(id.clone(), idea);
                }
                faults.entry(id).or_default().extend(reasons);
            }
        }
        if !faults.is_empty() {
            outcome.sent_back.extend(faults.clone());
            let mut new = writing::Texts::new();
            for (part, body) in writer.repair_bodies(group, &texts, &outcome.texts, &faults, room).into_iter().enumerate() {
                let answer = stage(pipeline, &format!("{index:03}_repair_{part}"), Contract::DigestDraft, body, writing::REPAIR, work_dir).await?;
                new.extend(writer.repaired_texts(group, &answer));
            }
            // An answer may change only what was sent back.
            new.retain(|id, _| faults.contains_key(id));
            let mut again: BTreeMap<String, Vec<String>> = new.iter().map(|(id, item)| (id.clone(), writer.faults_again(id, item))).filter(|(_, faults)| !faults.is_empty()).collect();
            let one_sided = first_stop.filter(|first| faults.get(first).is_some_and(|reasons| writing::one_sided(reasons)));
            if let Some((first, item)) = one_sided.as_ref().and_then(|first| Some((first, new.get(first)?))) {
                if let Some(fault) = writer.two_sides_fault(&texts[first], item) {
                    again.entry(first.clone()).or_default().push(fault);
                }
            }
            // A second reading of the new texts. The owner of an idea is settled below, by comparing two answers.
            let to_read: writing::Texts = new.iter().filter(|(id, item)| !id.starts_with("claim:") && !again.contains_key(*id) && !is_empty(id, item)).map(|(id, item)| (id.clone(), item.clone())).collect();
            if !to_read.is_empty() {
                again.extend(review(pipeline, writer, &format!("{index:03}_review_again"), group, &to_read, all.as_ref(), review_room, work_dir).await?.faults);
            }
            for (id, first) in &faults {
                let old = texts.remove(id);
                let item = new.remove(id);
                if id.starts_with("claim:") {
                    // Unclear unless the second answer passes the checks and agrees with the review, when there was one.
                    let mut claim = item.or(old).unwrap_or_default();
                    let agreed = owners.get(id).is_none_or(|owner| claim["owner"] == json!(owner));
                    if again.contains_key(id) || !agreed || !claim.is_object() || !writer.faults_again(id, &claim).is_empty() {
                        claim["owner"] = json!("unclear");
                        outcome.dropped.insert(id.clone(), again.remove(id).unwrap_or_else(|| first.clone()));
                    }
                    texts.insert(id.clone(), claim);
                    continue;
                }
                if let Some(idea) = id.strip_prefix("idea:") {
                    match item.filter(|_| !again.contains_key(id)) {
                        Some(item) => drop(outcome.ideas.rewritten.insert(idea.to_string(), item)),
                        None => drop(outcome.ideas.uncertain.insert(idea.to_string(), writing::said_by_the_review(first).unwrap_or_default().to_string())),
                    }
                    continue;
                }
                let failed = again.contains_key(id) || item.as_ref().is_none_or(|item| is_empty(id, item));
                if failed && one_sided.as_ref() == Some(id) && first.iter().all(|reason| writing::one_sided(std::slice::from_ref(reason))) {
                    // The text itself is right, so it stays, but it may not give a flat answer against the results.
                    let mut stop = old.unwrap_or_default();
                    if matches!(digest::text(&stop, "result"), "yes" | "no") {
                        stop["result"] = Value::Null;
                    }
                    texts.insert(id.clone(), stop);
                    outcome.kept.insert(id.clone(), again.remove(id).unwrap_or_else(|| first.clone()));
                    continue;
                }
                match (item, again.remove(id)) {
                    (Some(item), None) if !is_empty(id, &item) => {
                        texts.insert(id.clone(), item);
                    }
                    (_, reasons) => {
                        // The stop keeps its ideas, without a question and an answer.
                        if let Some(mut stop) = old.filter(|_| id.starts_with("stop:")) {
                            (stop["question"], stop["answer"], stop["result"], stop["evidence"]) = (json!(""), json!(""), Value::Null, json!([]));
                            texts.insert(id.clone(), stop);
                        }
                        let reasons = reasons.unwrap_or_else(|| first.clone());
                        // A text of an earlier request has passed the checks, so it stays.
                        if outcome.texts.get(id).is_some_and(|earlier| !is_empty(id, earlier)) {
                            outcome.kept.insert(id.clone(), reasons);
                        } else {
                            outcome.left_out.insert(id.clone());
                            outcome.dropped.insert(id.clone(), reasons);
                        }
                    }
                }
            }
        }
        for (id, earlier) in outcome.texts.iter().filter(|(id, _)| id.starts_with("card:") && texts.contains_key(*id)) {
            outcome.replaced.entry(id.clone()).or_default().push(digest::text(earlier, "text").to_string());
        }
        writing::join(&mut outcome.texts, texts);
    }
    Ok(outcome)
}

/// What the AI finds in texts, from as many requests as the texts need. `all` has the stops with which the first one is compared.
#[allow(clippy::too_many_arguments)]
async fn review(pipeline: &Pipeline, writer: &writing::Writer<'_>, name: &str, group: &writing::Group, texts: &writing::Texts, all: Option<&writing::Texts>, room: usize, work_dir: &Path) -> Result<writing::Found, PipelineFailure> {
    let mut found = writing::Found::default();
    for (part, body) in writer.review_bodies(group, texts, all, room).into_iter().enumerate() {
        let name = if part == 0 { name.to_string() } else { format!("{name}_{part}") };
        let answer = stage(pipeline, &name, Contract::DigestReview, body, writing::REVIEW, work_dir).await?;
        found.add(writer.issues(texts, &answer));
    }
    Ok(found)
}

fn is_empty(id: &str, item: &Value) -> bool {
    match id.split_once(':').map(|(kind, _)| kind) {
        Some("stop") => digest::text(item, "answer").is_empty() || digest::text(item, "question").is_empty(),
        Some("card") => digest::text(item, "text").is_empty(),
        _ => false,
    }
}

fn code_faults(writer: &writing::Writer<'_>, texts: &writing::Texts) -> BTreeMap<String, Vec<String>> {
    texts.iter().map(|(id, item)| (id.clone(), writer.faults(id, item))).filter(|(_, faults)| !faults.is_empty()).collect()
}

/// One request, or its saved answer. The fingerprint of the job covers the document and the model; the key of the stage covers
/// the guidance and the whole request, so a changed document type or a changed skill asks again and leaves the other stages.
async fn stage(pipeline: &Pipeline, name: &str, contract: Contract, body: Value, instruction: &str, work_dir: &Path) -> Result<Value, PipelineFailure> {
    let name = format!("digest_r{REVISION}_{name}");
    let input_hash = crate::hash_text(&format!("{}\n{instruction}\n{}", pipeline.instructions("digest"), crate::pyjson::dumps(&body)));
    let stored = pipeline.load_stage(&name).filter(|stage| stage["input_hash"] == json!(input_hash)).and_then(|stage| {
        let mut answer = stage.get("answer")?.clone();
        contract.normalize(&mut answer).ok()?;
        Some(answer)
    });
    if let Some(answer) = stored {
        return Ok(answer);
    }
    // `load_stage` lists it as cached when the fingerprint matches; it is not used.
    if let Ok(mut stages) = pipeline.cached_stages.lock() {
        stages.remove(&name);
    }
    let answer = pipeline.request("digest", contract, body, instruction, work_dir, None).await?;
    pipeline.save_stage(&name, json!({"input_hash": input_hash, "answer": answer.clone()})).map_err(|_| PipelineFailure::from(PipelineError::new("The digest could not be saved.")))?;
    Ok(answer)
}

#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;
