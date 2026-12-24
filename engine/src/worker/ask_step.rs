//! The step of an ask (change `editor-finishing`, M3, `ask_ai`): the AI writes the texts of a selection again, and the
//! answer that passes every check stays in the job's row. Nothing of the piece is written here.

use std::path::Path;
use std::sync::Mutex;

use serde_json::{json, Value};
use sqlx::SqlitePool;

use super::{pipeline_failure, update_job, Failure, Worker};
use crate::ask_ai::{self, Selection};
use crate::deck_edits::{self, DeckFailure};
use crate::pipeline::{Pipeline, PipelineFailure};
use crate::{note_labels, page_edits, share};

type Clean = fn(&str, &str) -> String;
type Takes = Box<dyn Fn(&[Value]) -> Result<(), String> + Send + Sync>;

fn plain(error: DeckFailure) -> String {
    match error {
        DeckFailure::Edit(error) => error.message,
        DeckFailure::Read(_) => "The saved records cannot be read again, so nothing was changed.".into(),
    }
}

impl Worker {
    pub(super) async fn ask_text(&self, pool: &SqlitePool, job_id: &str, input: &Value, work_dir: &Path) -> Result<(), Failure> {
        self.progress(pool, job_id, "analyzing", "Reading the text and its source").await?;
        let fail = |message: String| Failure::new("processing_failed", &message);
        let deleted = || Failure::new("processing_failed", "This piece was deleted, so nothing was changed.");
        let generation_id = input["generation_id"].as_str().unwrap_or_default();
        let generation = crate::generation_record(pool, generation_id).await.map_err(|_| deleted())?;
        let file = share::deck_path(&self.state.storage(), &generation).map_err(|_| deleted())?;
        let folder = file.parent().ok_or_else(deleted)?.to_path_buf();
        let version = input["version"].as_str().unwrap_or_default().to_string();
        let selection = Selection::of_job(input);
        let field = selection.texts.first().map(|text| text.field.clone()).unwrap_or_default();
        let unreadable = |error: String| fail(plain(DeckFailure::Read(error)));

        let deck = generation["metadata"]["output_format"] == "lecture";
        let now = if deck { deck_edits::records_version(&folder) } else { page_edits::records_version(&folder) };
        if now.as_ref().ok() != Some(&version) {
            return Err(fail(ask_ai::CHANGED.into()));
        }
        let (language, evidence, clean, takes): (Value, Vec<String>, Clean, Takes) = if deck {
            let (source, knowledge, lecture, _) = share::deck_records(&folder).map_err(unreadable)?;
            let fields: Vec<&str> = selection.texts.iter().map(|text| text.field.as_str()).collect();
            let evidence = ask_ai::deck_evidence(&source, &knowledge, &lecture, &fields);
            let takes = {
                let knowledge = knowledge.clone();
                move |answer: &[Value]| ask_ai::deck_takes(&knowledge, &lecture, answer).map_err(|error| error.message)
            };
            (knowledge["language"].clone(), evidence, |field, text| deck_edits::clean(text, field), Box::new(takes))
        } else {
            let (source, knowledge, presentation, _) = note_labels::page_records(&folder).map_err(unreadable)?;
            let evidence = ask_ai::page_evidence(&source, &knowledge, &presentation, &field);
            let takes = move |answer: &[Value]| page_edits::takes(&file, &version, answer).map_err(plain);
            (knowledge["language"].clone(), evidence, page_edits::clean, Box::new(takes))
        };

        let preferences = input.get("preferences").cloned().unwrap_or_else(|| json!({}));
        let cancelled = self.cancel_check(pool, job_id);
        let (provider, profile) = self.job_provider(&preferences, &cancelled)?;
        let pipeline = Pipeline::new(provider, profile, Some(self.stage_progress(pool, job_id)), Some(cancelled), None, None, work_dir);
        let body = selection.body(language.as_str().unwrap_or("vi"), input["request"].as_str().unwrap_or_default(), &evidence);
        // Why the last answer was refused, for the person; the model gets the same words when it tries again.
        let refused: Mutex<Option<String>> = Mutex::new(None);
        let accepted: Mutex<Vec<Value>> = Mutex::new(Vec::new());
        let check = |value: &mut Value| -> Result<(), String> {
            let found = selection.answer(value, &evidence, clean).and_then(|answer| takes(&answer).map(|()| answer));
            match found {
                Ok(answer) => {
                    if let Ok(mut slot) = accepted.lock() {
                        *slot = answer;
                    }
                    Ok(())
                }
                Err(message) => {
                    if let Ok(mut slot) = refused.lock() {
                        *slot = Some(message.clone());
                    }
                    Err(message)
                }
            }
        };
        let done = pipeline.text_rewrite(body, work_dir, &check).await;
        let refused = refused.into_inner().unwrap_or_default();
        done.map_err(|error| match (error, refused) {
            (PipelineFailure::Pipeline(mut error), Some(reason)) if error.message == ask_ai::FAILED => {
                error.message = reason;
                pipeline_failure(PipelineFailure::Pipeline(error))
            }
            (error, _) => pipeline_failure(error),
        })?;
        if self.is_cancelled(pool, job_id).await {
            return Err(Failure::cancelled());
        }
        let answer = accepted.into_inner().unwrap_or_default();
        let message = if answer.is_empty() { "The AI kept the text as it is." } else { "The new text is ready to read." };
        let progress = json!({"stage": "complete", "message": message, "answer": answer});
        let fields = [("state", json!("complete")), ("generation_id", json!(generation_id)), ("progress", progress), ("error", Value::Null)];
        update_job(pool, job_id, &self.owner, &fields).await;
        Ok(())
    }
}