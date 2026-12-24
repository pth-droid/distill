//! The step of a `pdf_pages` job (change `local-sources-r2`, task T4): the pages of a PDF whose text could not be
//! used are read as pictures, and the text that comes back becomes the source.
//!
//! What it does, in this order, and what it never does:
//! 1. It takes the missing pages from the record that the import kept (`pdf_pages::Record`): the failed pages that no
//!    picture has been read for. A retry therefore reads only the pages that are still missing.
//! 2. The gate: no picture provider that can read pictures is chosen: the job waits with a card that says to choose
//!    one. Otherwise `screen_read::decide` (the gate of the frames of a video: the card, the yes, the owner's tick)
//!    decides; more than 100 pages always need the card and its second tick. Until a yes, nothing is drawn and no
//!    provider is built with the paid approval.
//! 3. After a yes, the failed pages are drawn a few at a time by the child process (`pdf_text::draw_pages`), each
//!    picture is sent alone, its file is removed at once, and each answer is saved in the record before the next
//!    page is asked. The original is read only, and checked against the record of the choice before every drawing.
//! 4. The first provider error stops the reading with the provider's message; what was read is kept.
//! 5. The text of the good pages and the text read from the pictures are put in page order, and go through the path
//!    of a `.txt` file (`parse_import`): paragraphs, no time, source data.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use sqlx::SqlitePool;

use super::{checkpoint, update_job, Failure, Worker};
use crate::pdf_pages::{self, Record};
use crate::pdf_text;
use crate::providers::{PictureCapability, Provider, ProviderError};
use crate::screen_read::{self, Decision, Target};

/// What the worker does next.
pub(super) enum PagesStep {
    /// The job waits for the person: a card was set.
    Wait,
    /// The job ended here (the person said no).
    Ended,
    /// The source is made; the analysis goes on.
    Source(Value),
}

enum Gate {
    Send { provider: Box<Provider>, label: String },
    Wait,
    Declined,
}

const UNREADABLE: &str = "This file could not be read.";

/// A folder that is removed when it goes out of scope (the pictures of pages never outlive their step).
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn failure(code: &str, message: &str) -> Failure {
    Failure::new(code, message)
}

/// A refusal of the provider as a failure: its own words, so that the person sees what the provider said.
fn provider_stop(provider: &Provider, error: &ProviderError) -> Failure {
    if error.code == "cancelled" {
        return Failure::cancelled();
    }
    let message = if error.code == "quota" && provider.is_subscription() { "The usage limit of the subscription was reached.".to_string() } else { error.message.clone() };
    Failure { code: "picture_reading".into(), message: Some(message), retry_after: None, diagnostics: Some(json!({"provider_code": error.code})), cancelled: false }
}

impl Worker {
    pub(super) async fn pdf_pages_step(&self, pool: &SqlitePool, job_id: &str, input: &Value, work_dir: &Path) -> Result<PagesStep, Failure> {
        let mut record = match crate::load_checkpoint_value(pool, job_id, pdf_pages::RECORD).await.as_ref().and_then(Record::from_value) {
            Some(record) => record,
            None => return Err(failure("storage", "The saved pages of this PDF are missing.")),
        };
        let missing = record.missing();
        if !missing.is_empty() && !pdf_pages::has_original(work_dir) {
            return Err(failure("storage", "The PDF of this job is not available. Import it again."));
        }
        if !missing.is_empty() {
            let (provider, label) = match self.pages_gate(pool, job_id, &record, missing.len()).await {
                Gate::Send { provider, label } => (provider, label),
                Gate::Wait => return Ok(PagesStep::Wait),
                Gate::Declined => {
                    update_job(
                        pool,
                        job_id,
                        &self.owner,
                        &[
                            ("state", json!("cancelled")),
                            ("error", Value::Null),
                            ("progress", json!({"stage": "cancelled", "message": "You chose not to send the page pictures. Nothing was sent."})),
                        ],
                    )
                    .await;
                    let _ = std::fs::remove_file(work_dir.join(pdf_pages::COPY));
                    return Ok(PagesStep::Ended);
                }
            };
            self.read_pages(pool, job_id, work_dir, &mut record, &missing, &provider, &label).await?;
        }
        self.pages_source(pool, job_id, input, work_dir, &record).await.map(PagesStep::Source)
    }

    /// The gate (see the module): `Send` with a provider built with the paid approval only after a yes.
    async fn pages_gate(&self, pool: &SqlitePool, job_id: &str, record: &Record, pages: usize) -> Gate {
        let settings = crate::load_settings(Some(pool)).await;
        let picture = screen_read::picture_settings(&settings);
        let cancelled = self.cancel_check(pool, job_id);
        let setup = || async {
            let card = pdf_pages::setup_card(job_id, pages, record.total, &record.name, record.headline());
            screen_read::hold_for_card(pool, job_id, Some(&self.owner), &card).await;
            Gate::Wait
        };
        let Some(provider_id) = picture.provider.clone() else {
            return setup().await;
        };
        let provider = match (self.screen.provider_for)(&screen_read::provider_settings(&settings, &provider_id, false), &cancelled) {
            Ok(provider) => provider,
            Err(_) => return setup().await,
        };
        if matches!(provider.picture_capability(), PictureCapability::No(_)) {
            return setup().await;
        }
        let label = crate::provider_config::provider_label(&Value::Object(settings.clone()), &provider_id);
        let target = Target::of(&provider_id, &label, &provider);
        let price = screen_read::configured_price(picture.price.as_ref(), &provider_id, &target.model);
        let approval = screen_read::job_approval(pool, job_id).await;
        // More than 100 pages are always asked about, whatever the owner's tick says for fewer.
        let ask = pages > pdf_pages::MANY_PAGES || picture.must_ask_for(&target);
        match screen_read::decide(ask, &approval, job_id, &target, pages, price) {
            Decision::Ask(_) => {
                let card = pdf_pages::card(job_id, &target, pages, record.total, &record.name, record.headline(), price);
                screen_read::hold_for_card(pool, job_id, Some(&self.owner), &card).await;
                Gate::Wait
            }
            Decision::Declined(_) => Gate::Declined,
            Decision::Send { .. } => match (self.screen.provider_for)(&screen_read::provider_settings(&settings, &provider_id, true), &cancelled) {
                Ok(provider) => Gate::Send { provider: Box::new(provider), label },
                Err(_) => setup().await,
            },
        }
    }

    /// The original: the copy that an upload left in the job folder, or the file read in place, which must be as it
    /// was chosen.
    fn pages_original(&self, work_dir: &Path) -> Result<PathBuf, Failure> {
        let copy = work_dir.join(pdf_pages::COPY);
        if copy.is_file() {
            return Ok(copy);
        }
        match crate::local_files::read_record(work_dir) {
            Some(record) => crate::local_files::unchanged(&record).map_err(|message| failure("local_file_changed", message)),
            None => Err(failure("storage", "The PDF of this job is not available.")),
        }
    }

    /// Draws the missing pages a few at a time and has each one read, saving the record after every page.
    #[allow(clippy::too_many_arguments)]
    async fn read_pages(&self, pool: &SqlitePool, job_id: &str, work_dir: &Path, record: &mut Record, missing: &[usize], provider: &Provider, label: &str) -> Result<(), Failure> {
        let folder = Folder(work_dir.join("pages"));
        let _ = std::fs::remove_dir_all(&folder.0);
        std::fs::create_dir_all(&folder.0).map_err(|_| failure("storage", "The job folder could not be written."))?;
        let schema = pdf_pages::schema();
        let limits = self.screen.limits.clone();
        let mut done = 0usize;
        for chunk in missing.chunks(pdf_pages::CHUNK) {
            if self.is_cancelled(pool, job_id).await {
                return Err(Failure::cancelled());
            }
            let original = self.pages_original(work_dir)?;
            let (target, wanted) = (folder.0.clone(), chunk.to_vec());
            let drawing = tokio::task::spawn_blocking(move || pdf_text::draw_pages(&original, &target, &wanted))
                .await
                .map_err(|_| failure("processing_failed", UNREADABLE))?
                .map_err(|error| failure("unreadable", &crate::documents::Refusal::from(error).message()))?;
            if !drawing.missing.is_empty() {
                return Err(failure("unreadable", UNREADABLE));
            }
            for drawn in drawing.drawn {
                self.progress(pool, job_id, "retrieving", &format!("Reading page {} of {} as a picture.", done + 1, missing.len())).await?;
                let picture = pdf_pages::read_picture(&drawn.path);
                let _ = std::fs::remove_file(&drawn.path);
                let jpeg = picture.map_err(|message| failure("unreadable", message))?;
                let reply = provider.read_picture(pdf_pages::INSTRUCTION, &schema, &jpeg, &limits).await;
                let result = reply.result.map_err(|error| provider_stop(provider, &error))?;
                let Some(text) = result.data.get("text").and_then(Value::as_str) else {
                    return Err(failure("picture_reading", "The picture provider did not answer with the text of the page."));
                };
                record.read.insert(drawn.page, pdf_pages::paragraphs_of(text));
                record.read_by = Some(label.to_string());
                checkpoint(pool, job_id, &self.owner, pdf_pages::RECORD, &record.to_value()).await.map_err(|_| Failure::cancelled())?;
                done += 1;
            }
        }
        Ok(())
    }

    /// The source from the good pages and the pages read from pictures, in page order, through the path of a `.txt`.
    async fn pages_source(&self, pool: &SqlitePool, job_id: &str, input: &Value, work_dir: &Path, record: &Record) -> Result<Value, Failure> {
        if record.pages_with_text() == 0 {
            // No picture gave any text: the readings are dropped, so that a retry (with another provider) asks again.
            let mut cleared = record.clone();
            cleared.read.clear();
            let _ = checkpoint(pool, job_id, &self.owner, pdf_pages::RECORD, &cleared.to_value()).await;
            return Err(failure("unreadable", UNREADABLE));
        }
        // The pictures give the text of a page and no style: its sections come from its words, its figures or even parts.
        let paragraphs: Vec<crate::sections::Paragraph> =
            record.placed_paragraphs().into_iter().map(|(page, text)| crate::sections::Paragraph { text, pages: vec![page], ..Default::default() }).collect();
        let text = paragraphs.iter().map(|paragraph| paragraph.text.as_str()).collect::<Vec<_>>().join("\n\n");
        let by = record.read_by.clone().unwrap_or_default();
        let note = format!("{} read from pictures by {by}; the text may have reading mistakes", pdf_pages::pages_word(record.pages_with_text()));
        let mut meta = Map::new();
        meta.insert("title".into(), json!(input.get("title").and_then(Value::as_str).unwrap_or("Imported document")));
        meta.insert("language".into(), json!("unknown"));
        meta.insert("document_kind".into(), json!("pdf"));
        meta.insert("document_note".into(), json!(note));
        let mut source = crate::parse_import(text.as_bytes(), &record.name, meta).map_err(|_| failure("unreadable", UNREADABLE))?;
        crate::sections::attach(&mut source, &paragraphs, &[]);
        checkpoint(pool, job_id, &self.owner, "source", &source).await.map_err(|_| Failure::cancelled())?;
        crate::write_job_json(&self.state.storage(), job_id, "source.json", &source);
        // The source is saved: the copy for the drawing goes, and the piece keeps its original (change paper-profile, T5).
        let copy = work_dir.join(pdf_pages::COPY);
        match crate::local_files::read_record(work_dir) {
            Some(place) => crate::originals::keep(work_dir, &record.name, crate::originals::Origin::Place(place)),
            None => {
                if let Ok(bytes) = std::fs::read(&copy) {
                    crate::originals::keep(work_dir, &record.name, crate::originals::Origin::Upload(&bytes));
                }
            }
        }
        let _ = std::fs::remove_file(copy);
        Ok(source)
    }
}
