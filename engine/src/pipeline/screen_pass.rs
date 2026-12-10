//! The screen pass inside the pipeline (video-analysis F4). The rules and the checks are in
//! `crate::screen_additions`; this module only runs the requests, keeps the stored answers, and
//! hands the result to `Pipeline::run`.
//!
//! The pass runs after synthesis has fixed the knowledge and before presentation, and only for a
//! source that has screen snippets. Its additions are kept apart from the knowledge: every later
//! stage gets the knowledge of the speech exactly as it was, so no screen text reaches a later
//! prompt, and the saved piece is the knowledge plus one field.

use std::path::Path;

use serde_json::{json, Value};

use super::{Contract, Pipeline, PipelineError, PipelineFailure};
use crate::screen_additions as additions;

/// What the pass leaves for the rest of the run.
pub(super) struct ScreenPass {
    additions: Vec<Value>,
    record: Option<Value>,
}

impl ScreenPass {
    fn absent() -> Self {
        Self { additions: Vec::new(), record: None }
    }

    /// The stored additions (empty when there is none).
    pub(super) fn additions(&self) -> &[Value] {
        &self.additions
    }

    /// The entry of `generation.json`; `None` when the source has no screen track.
    pub(super) fn record(&self) -> Option<&Value> {
        self.record.as_ref()
    }

    /// The knowledge as it is saved: the knowledge of the speech, plus the additions field only when
    /// there is an addition. The comparison of G2 runs on every save.
    pub(super) fn saved(&self, knowledge: &Value) -> Result<Value, PipelineFailure> {
        let saved = additions::with_additions(knowledge, &self.additions).map_err(PipelineError::new)?;
        additions::speech_unchanged(knowledge, &saved).map_err(PipelineError::new)?;
        Ok(saved)
    }
}

fn record(status: &str, offer: &additions::Offer, cached: usize, counts: Option<&additions::Counts>, reason: Option<&str>) -> Value {
    let mut record = json!({
        "revision": additions::PASS_REVISION,
        "status": status,
        "sections": offer.sections,
        "snippets": offer.snippets,
        "sections_too_large": offer.sections_too_large,
        "requests": offer.bodies.len(),
        "cached_requests": cached,
        "counts": counts.map_or(Value::Null, additions::Counts::to_value),
    });
    if let Some(reason) = reason {
        record["reason"] = json!(reason);
    }
    record
}

/// The pass could not finish: the piece is delivered as it is, with one limitation line that says
/// screen content was not used and why. App-written limitation lines are English.
fn failed(knowledge: &mut Value, offer: &additions::Offer, cached: usize, reason: &str) -> ScreenPass {
    let why = match reason {
        "invalid_answer" => "the AI's answers for it did not follow the rules after three tries.",
        "provider_error" => "the AI service returned an error.",
        "request_too_large" => "a request was too large for the selected model.",
        "context_too_small" => "the selected model's context is too small for it.",
        "self_check" => "its own checks of the result failed.",
        _ => "the pass could not finish.",
    };
    add_limitation(knowledge, format!("Screen content was not used: {why}"));
    ScreenPass { additions: Vec::new(), record: Some(record("failed", offer, cached, None, Some(reason))) }
}

/// The screen step of the job (before the pipeline) ended without a track: the pass has nothing to run, the
/// piece is the piece of the speech, and one app-written limitation line says why. `reason` is a code.
fn not_run(knowledge: &mut Value, reason: &str) -> ScreenPass {
    add_limitation(knowledge, crate::screen_job::limitation_line(reason));
    ScreenPass {
        additions: Vec::new(),
        record: Some(json!({"revision": additions::PASS_REVISION, "status": "not_run", "reason": reason})),
    }
}

/// The limitation line of a pass that finished but left out the sections that were too large to send.
/// The count of those sections is in the record (`sections_too_large`).
const SECTIONS_TOO_LARGE_LINE: &str = "Some screen content was not used: one or more sections were too large to send.";

/// Adds one limitation line to the knowledge, once.
fn add_limitation(knowledge: &mut Value, line: String) {
    let line = json!(line);
    if let Some(items) = knowledge.get_mut("limitations").and_then(Value::as_array_mut) {
        if !items.contains(&line) {
            items.push(line);
        }
    }
}

/// The reason code of a request that failed. The text of the error is not used: it can hold
/// anything that the model or the provider said.
fn reason_of(failure: &PipelineFailure) -> &'static str {
    match failure {
        PipelineFailure::Provider(_) => "provider_error",
        PipelineFailure::Pipeline(error) if error.message.starts_with("The model returned invalid") => "invalid_answer",
        PipelineFailure::Pipeline(error) if error.message.contains("exceeds the provider context") => "request_too_large",
        _ => "other",
    }
}

pub(super) async fn run(
    pipeline: &Pipeline,
    source: &Value,
    knowledge: &mut Value,
    work_dir: &Path,
) -> Result<ScreenPass, PipelineFailure> {
    let has_track = source
        .get(crate::screen::SCREEN_TRACK)
        .and_then(Value::as_array)
        .map_or(false, |track| !track.is_empty());
    if !has_track {
        // The job's screen step ended without screen content: one limitation line says why.
        return Ok(match pipeline.screen_note.as_deref() {
            Some(reason) => not_run(knowledge, reason),
            None => ScreenPass::absent(),
        });
    }
    // A reading that was cut short after it had read something (the subscription chosen for pictures reached its
    // usage limit): the piece is made with what there is, and one line says that the screen content is incomplete.
    if let Some(reason) = pipeline.screen_note.as_deref() {
        add_limitation(knowledge, crate::screen_job::limitation_line(reason));
    }
    pipeline.notify("analyzing", "Reading the text on the screen against the ideas", json!({}))?;
    let schema = Contract::ScreenAdditions.schema();
    let budget = match pipeline.budget(&schema, "screen") {
        Ok(budget) => budget.saturating_sub(additions::INSTRUCTION.chars().count()),
        Err(_) => return Ok(failed(knowledge, &additions::Offer::default(), 0, "context_too_small")),
    };
    let offer = additions::request_bodies(source, knowledge, budget);
    let mut answers: Vec<Value> = Vec::new();
    let mut cached = 0;
    for (index, body) in offer.bodies.iter().enumerate() {
        let name = format!("screen_r{}_{index:03}", additions::PASS_REVISION);
        // The stored stage is keyed by the job fingerprint, and that fingerprint does not cover the
        // screen track. The stage has its own key: the instruction and the whole request body.
        let input_hash = crate::hash_text(&format!("{}\n{}", additions::INSTRUCTION, crate::pyjson::dumps(body)));
        let stored = pipeline
            .load_stage(&name)
            .filter(|stage| stage["input_hash"] == json!(input_hash))
            .and_then(|stage| {
                let mut answer = stage.get("answer")?.clone();
                additions::normalize_answer(&mut answer).ok()?;
                Some(answer)
            });
        match stored {
            Some(answer) => {
                cached += 1;
                answers.push(answer);
                continue;
            }
            // `load_stage` listed it as cached when the job fingerprint matched; it is not used.
            None => {
                if let Ok(mut stages) = pipeline.cached_stages.lock() {
                    stages.remove(&name);
                }
            }
        }
        let answer = match pipeline
            .request("screen", Contract::ScreenAdditions, body.clone(), additions::INSTRUCTION, work_dir, None)
            .await
        {
            Ok(answer) => answer,
            Err(PipelineFailure::Cancelled) => return Err(PipelineFailure::Cancelled),
            Err(failure) => return Ok(failed(knowledge, &offer, cached, reason_of(&failure))),
        };
        pipeline.save_stage(&name, json!({"input_hash": input_hash, "answer": answer.clone()}))?;
        answers.push(answer);
    }
    let outcome = additions::build(source, knowledge, &answers);
    // The additive check of G2, and the checks that a reload of the saved piece will make.
    let checked = additions::with_additions(knowledge, &outcome.additions).and_then(|saved| {
        additions::speech_unchanged(knowledge, &saved)?;
        let mut stored = Value::Array(outcome.additions.clone());
        additions::normalize_stored(&mut stored)?;
        additions::check_stored(source, &saved)
    });
    if checked.is_err() {
        return Ok(failed(knowledge, &offer, cached, "self_check"));
    }
    if offer.sections_too_large > 0 {
        add_limitation(knowledge, SECTIONS_TOO_LARGE_LINE.to_string());
    }
    let status = if offer.bodies.is_empty() { "nothing_to_add" } else { "used" };
    Ok(ScreenPass {
        record: Some(record(status, &offer, cached, Some(&outcome.counts), None)),
        additions: outcome.additions,
    })
}
