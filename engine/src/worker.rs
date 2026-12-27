//! The durable job worker. It runs inside the engine process and survives a
//! browser close, because the app owns the process lifetime.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

use crate::pipeline::{Pipeline, PipelineFailure, RunResult, StageProgress};
use crate::providers::{Cancelled, ProviderError};
use crate::{AppState, ACTIVE_STATES};

mod ask_step;
mod join_step;
mod pages_step;
pub(crate) mod screen_step;
use screen_step::ScreenSeams;

const LEASE_SECONDS: i64 = 90;

pub fn start(state: AppState) {
    let worker = Worker {
        state,
        owner: format!("{}-{}", std::process::id(), crate::random_hex(5)),
        lease_seconds: LEASE_SECONDS,
        stop: Arc::new(AtomicBool::new(false)),
        screen: ScreenSeams::app(),
    };
    tokio::spawn(async move { worker.run_forever().await });
}

struct Worker {
    state: AppState,
    owner: String,
    lease_seconds: i64,
    stop: Arc<AtomicBool>,
    /// The tools and the picture provider of the screen step (task F4b); the app's own, or fakes in tests.
    screen: ScreenSeams,
}

struct Failure {
    code: String,
    message: Option<String>,
    retry_after: Option<f64>,
    diagnostics: Option<Value>,
    cancelled: bool,
}

impl Failure {
    fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: Some(message.into()),
            retry_after: None,
            diagnostics: None,
            cancelled: false,
        }
    }

    fn cancelled() -> Self {
        Self {
            code: "cancelled".into(),
            message: None,
            retry_after: None,
            diagnostics: None,
            cancelled: true,
        }
    }
}

impl From<ProviderError> for Failure {
    fn from(error: ProviderError) -> Self {
        provider_failure(error)
    }
}

/// None of the codes of a video is one that `handle_error` tries again by itself: a paid call is never repeated.
impl From<crate::video::VideoError> for Failure {
    fn from(error: crate::video::VideoError) -> Self {
        if error.code == "cancelled" {
            return Self::cancelled();
        }
        Self { diagnostics: error.details, ..Self::new(error.code, &error.message) }
    }
}

fn unix_now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}

fn audio_failure(error: crate::audio::AudioError) -> Failure {
    Failure {
        code: error.code,
        message: Some(error.message),
        retry_after: error.retry_after,
        diagnostics: Some(error.diagnostics),
        cancelled: false,
    }
}

pub(crate) fn states_sql() -> String {
    vec!["?"; ACTIVE_STATES.len()].join(",")
}

impl Worker {
    async fn run_forever(&self) {
        let mut next_cleanup = 0.0;
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return;
            }
            let Some(pool) = self.state.pool() else {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            };
            let now = unix_now();
            if now >= next_cleanup {
                cleanup_audio(&pool, &self.state.storage(), 86400.0).await;
                next_cleanup = now + 300.0;
            }
            match self.run_once(&pool).await {
                Ok(true) => {}
                Ok(false) => tokio::time::sleep(Duration::from_secs(1)).await,
                // A large owner-requested backup can hold the writer gate longer
                // than one SQLite wait. Remain available instead of exiting.
                Err(()) => tokio::time::sleep(Duration::from_secs(5)).await,
            }
        }
    }

    async fn run_once(&self, pool: &SqlitePool) -> Result<bool, ()> {
        let Some(job) = claim_job(pool, &self.owner, self.lease_seconds).await else {
            return Ok(false);
        };
        let job_id = job["id"].as_str().unwrap_or_default().to_string();
        let heartbeat = {
            let pool = pool.clone();
            let job_id = job_id.clone();
            let owner = self.owner.clone();
            let stop = self.stop.clone();
            tokio::spawn(async move {
                let interval = Duration::from_secs((LEASE_SECONDS / 3).max(1) as u64);
                loop {
                    tokio::time::sleep(interval).await;
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let _ = heartbeat(&pool, &job_id, &owner, LEASE_SECONDS).await;
                }
            })
        };
        let result = self.process(pool, &job).await;
        heartbeat.abort();
        if let Err(failure) = result {
            self.handle_error(pool, &job_id, crate::is_document_job(&job), failure).await;
        }
        // The person cancelled after the last check of the worker: what it wrote then was refused (`update_job`).
        if self.cancel_is_open(pool, &job_id).await {
            self.handle_error(pool, &job_id, crate::is_document_job(&job), Failure::cancelled()).await;
        }
        release(pool, &job_id, &self.owner).await;
        Ok(true)
    }

    async fn process(&self, pool: &SqlitePool, job: &Value) -> Result<(), Failure> {
        let job_id = job["id"].as_str().unwrap_or_default().to_string();
        let input = job.get("input").cloned().unwrap_or_else(|| json!({}));
        let preferences = input
            .get("preferences")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let work_dir = crate::artifact_dir(&self.state.storage(), &job_id)
            .ok_or_else(|| Failure::new("storage", "The job folder is unavailable."))?;
        std::fs::create_dir_all(&work_dir)
            .map_err(|_| Failure::new("storage", "The job folder could not be created."))?;
        if input.get("kind").and_then(Value::as_str) == Some("slide_add") {
            return self.add_slides(pool, &job_id, &input, &work_dir).await;
        }
        if input.get("kind").and_then(Value::as_str) == Some(crate::video::job::KIND) {
            return self.make_video(pool, &job_id, &input, &work_dir).await;
        }
        if input.get("kind").and_then(Value::as_str) == Some(crate::ask_ai::KIND) {
            return self.ask_text(pool, &job_id, &input, &work_dir).await;
        }
        // Task F3: a job kind that exists only in test builds with the switch on. It stands in for the later
        // screen pass, which will call `screen_read::read_frames_for_job` in the same way.
        #[cfg(feature = "test-fixtures")]
        if crate::test_hooks::enabled() && input.get("kind").and_then(Value::as_str) == Some("screen_read_test") {
            return self.screen_read_test(pool, &job_id, &input, &work_dir).await;
        }
        let source = crate::load_checkpoint_value(pool, &job_id, "source").await;
        // T4: a PDF whose pages mostly have no usable text: the pages are read as pictures after a yes; the source
        // comes from the good pages and those readings. Without a source yet, nothing below can run for this job.
        let source = if source.is_none() && input.get("kind").and_then(Value::as_str) == Some("pdf_pages") {
            match self.pdf_pages_step(pool, &job_id, &input, &work_dir).await? {
                pages_step::PagesStep::Wait | pages_step::PagesStep::Ended => return Ok(()),
                pages_step::PagesStep::Source(source) => Some(source),
            }
        } else {
            source
        };
        if crate::is_document_job(job) {
            crate::originals::restore(&work_dir);
        }
        // The text of a document is saved with its job (change paper-profile): there are no captions to look for.
        if source.is_none() && crate::is_document_job(job) {
            return Err(Failure::new("storage", "The saved text of this document cannot be read. Import the document again."));
        }
        if source.is_none() {
            self.progress(
                pool,
                &job_id,
                "retrieving",
                "Retrieving captions with original timestamps.",
            )
            .await?;
            let approval = job.get("approval").cloned().unwrap_or_else(|| json!({}));
            let audio_source = input
                .get("audio_source")
                .or_else(|| input.get("video_id"))
                .cloned()
                .unwrap_or(Value::Null);
            let approved_audio = approval.get("approved").and_then(Value::as_bool) == Some(true)
                && approval.get("source") == Some(&audio_source);
            if approved_audio {
                self.progress(
                    pool,
                    &job_id,
                    "transcribing",
                    "Transcribing approved audio. Original timing is preserved.",
                )
                .await?;
                let kind = input.get("kind").and_then(Value::as_str).unwrap_or_default();
                let (sender, mut messages) = tokio::sync::mpsc::unbounded_channel();
                let cancel = Arc::new(AtomicBool::new(false));
                let ctx = crate::audio::RunCtx {
                    cancel: cancel.clone(),
                    progress: sender,
                };
                let watcher = {
                    let pool = pool.clone();
                    let job_id = job_id.clone();
                    let owner = self.owner.clone();
                    let stop = self.stop.clone();
                    let cancel = cancel.clone();
                    tokio::spawn(async move {
                        loop {
                            tokio::time::sleep(Duration::from_millis(1000)).await;
                            let cancelled = match owner_state(&pool, &job_id).await {
                                Some((requested, current, _)) => {
                                    requested || current.as_deref() != Some(owner.as_str())
                                }
                                None => true,
                            };
                            if cancelled || stop.load(Ordering::SeqCst) {
                                cancel.store(true, Ordering::SeqCst);
                                return;
                            }
                        }
                    })
                };
                let transcribe = async {
                    if kind == "audio_import" {
                        // Change local-sources: the chosen track is extracted once into the job folder; every
                        // later conversion and every retry reads that file, never the source again.
                        let track = input.get("audio_track").and_then(Value::as_u64).unwrap_or(0) as usize;
                        let done = work_dir.join(crate::audio::extracted_name(track));
                        let path = if done.is_file() {
                            done
                        } else if let Some(record) = crate::local_files::read_record(&work_dir) {
                            // A file read in place: the change check of spec 4a point 5, just before the read.
                            crate::local_files::unchanged(&record).map_err(|message| {
                                crate::audio::AudioError::new("local_file_changed", message)
                            })?
                        } else {
                            let relative = input
                                .get("audio_path")
                                .and_then(Value::as_str)
                                .ok_or_else(|| {
                                    crate::audio::AudioError::new(
                                        "audio_approval",
                                        "The saved audio path is missing.",
                                    )
                                })?;
                            crate::managed_path(&self.state.storage(), relative).map_err(|_| {
                                crate::audio::AudioError::new(
                                    "audio_failed",
                                    "The saved audio file is not available.",
                                )
                            })?
                        };
                        let extracted = crate::audio::extract_track(&path, track, &work_dir, &ctx).await?;
                        crate::audio::transcribe_file(&extracted, &work_dir, &approval, &ctx).await
                    } else {
                        let video_id = input
                            .get("video_id")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        crate::audio::transcribe_youtube(video_id, &work_dir, &approval, &ctx)
                            .await
                    }
                };
                tokio::pin!(transcribe);
                let result = loop {
                    tokio::select! {
                        result = &mut transcribe => break result,
                        Some(message) = messages.recv() => {
                            self.progress(pool, &job_id, "transcribing", &message).await?;
                        }
                    }
                };
                watcher.abort();
                let mut source = result.map_err(audio_failure)?;
                if kind == "audio_import" {
                    if let Some(title) = input.get("title").and_then(Value::as_str) {
                        source["title"] = json!(title);
                    }
                }
                checkpoint(pool, &job_id, &self.owner, "source", &source)
                    .await
                    .map_err(|_| Failure::cancelled())?;
                crate::write_job_json(&self.state.storage(), &job_id, "source.json", &source);
                if kind == "audio_import"
                    && preferences.get("retain_audio").and_then(Value::as_bool) != Some(true)
                {
                    if let Some(relative) = input.get("audio_path").and_then(Value::as_str) {
                        if let Ok(path) = crate::managed_path(&self.state.storage(), relative) {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                    remove_extracted_audio(&work_dir);
                }
            }
            // AC-L14: an approved transcription made the source; the job goes on to the analysis. The step below is
            // for a job that is not approved yet (an audio import waits; a YouTube job tries its captions).
            if !approved_audio {
                if input.get("kind").and_then(Value::as_str) == Some("audio_import") {
                    update_job(
                        pool,
                        &job_id,
                        &self.owner,
                        &[
                            ("state", json!("awaiting_approval")),
                            (
                                "progress",
                                json!({
                                    "stage": "awaiting_approval",
                                    "message": "Approve sending this audio for transcription, or import a transcript.",
                                }),
                            ),
                        ],
                    )
                    .await;
                    return Ok(());
                }
                let video_id = input
                    .get("video_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let language = preferences
                    .get("source_language")
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty());
                // Unit tests never reach the network: the caption step fails at once and is counted (AC-L14).
                #[cfg(test)]
                let fetched = {
                    let _ = language;
                    CAPTION_FETCHES.lock().unwrap().push(job_id.clone());
                    let limited = video_id == RATE_LIMITED_VIDEO;
                    Err(crate::downloader::CaptionError {
                        code: if limited { "rate_limited" } else { "no_captions" }.into(),
                        message: "Unit test: no captions. No network request was made.".into(),
                        languages: Vec::new(),
                        retry_after: limited.then_some(60),
                        diagnostics: Value::Null,
                    })
                };
                #[cfg(all(feature = "test-fixtures", not(test)))]
                let fetched = if crate::test_hooks::enabled() {
                    Err(crate::test_hooks::no_captions())
                } else {
                    crate::downloader::fetch_youtube(&video_id, language).await
                };
                #[cfg(not(any(test, feature = "test-fixtures")))]
                let fetched = crate::downloader::fetch_youtube(&video_id, language).await;
                match fetched {
                    Ok(source) => {
                        self.progress(
                            pool,
                            &job_id,
                            "retrieving",
                            "Captions retrieved. Preparing the source.",
                        )
                        .await?;
                        checkpoint(pool, &job_id, &self.owner, "source", &source)
                            .await
                            .map_err(|_| Failure::cancelled())?;
                        crate::write_job_json(&self.state.storage(), &job_id, "source.json", &source);
                    }
                    Err(error) => {
                        if self.is_cancelled(pool, &job_id).await {
                            return Err(Failure::cancelled());
                        }
                        if error.retry_after.is_some() {
                            return Err(Failure {
                                code: error.code,
                                message: Some(error.message),
                                retry_after: error.retry_after.map(|value| value as f64),
                                diagnostics: Some(error.diagnostics),
                                cancelled: false,
                            });
                        }
                        let mut request = crate::approval_request(
                            &preferences,
                            &job_id,
                            &video_id,
                            &error.message,
                            "video",
                        );
                        if let Some(request) = request.as_object_mut() {
                            request.insert("languages".into(), Value::Array(error.languages));
                            request.insert("caption_error".into(), json!(error.code));
                        }
                        let mut caption_error = json!({
                            "code": request
                                .get("caption_error")
                                .and_then(Value::as_str)
                                .unwrap_or("unavailable"),
                            "message": request
                                .get("reason")
                                .and_then(Value::as_str)
                                .unwrap_or(&error.message),
                        });
                        if !error.diagnostics.is_null() {
                            caption_error["diagnostics"] = error.diagnostics;
                        }
                        update_job(
                            pool,
                            &job_id,
                            &self.owner,
                            &[
                                ("state", json!("awaiting_approval")),
                                ("approval", request),
                                ("error", caption_error),
                                (
                                    "progress",
                                    json!({
                                        "stage": "awaiting_approval",
                                        "message": "Caption retrieval stopped. Choose audio transcription or import a transcript.",
                                    }),
                                ),
                            ],
                        )
                        .await;
                        return Ok(());
                    }
                }
            }
        }
        let source = match source {
            Some(source) => source,
            None => crate::load_checkpoint_value(pool, &job_id, "source")
                .await
                .ok_or_else(|| Failure::new("storage", "The acquired source could not be saved."))?,
        };
        if self.is_cancelled(pool, &job_id).await {
            return Err(Failure::cancelled());
        }
        // Change join-files: a file of a group waits until every file has its text; the last one joins them.
        let source = match crate::join::Membership::of(&input) {
            Some(member) => match self.join_step(pool, &job_id, &member, source).await? {
                join_step::JoinStep::Wait => return Ok(()),
                join_step::JoinStep::Go(source) => source,
            },
            None => source,
        };
        let preferences_value = Value::Object(preferences.clone());
        let cancelled = self.cancel_check(pool, &job_id);
        let (provider, profile) = self.job_provider(&preferences_value, &cancelled)?;
        // Task F4b: the screen step runs after the captions are fixed and before the pipeline starts. With the
        // setting off it does nothing; it never fails the job, and it may make the job wait for the cost card.
        let (source, screen_end, screen_frames) = match self.screen_step(pool, &job_id, &input, source).await? {
            screen_step::ScreenStep::Wait => return Ok(()),
            screen_step::ScreenStep::Go { source, end, frames } => (source, end, frames),
        };
        // From here to the publish, any ending but a finished piece (a failure, a cancel, a panic) deletes the
        // frames the piece saved; the held ones go when `screen_frames` is dropped (task F5).
        let frames_guard = crate::screen_frames::Guard::new(&work_dir);
        let progress = self.stage_progress(pool, &job_id);
        let save_checkpoint: Arc<dyn Fn(&str, &Value) + Send + Sync> = {
            let pool = pool.clone();
            let job_id = job_id.clone();
            let owner = self.owner.clone();
            Arc::new(move |name: &str, value: &Value| {
                let _ = block_on(checkpoint(&pool, &job_id, &owner, name, value));
            })
        };
        let load_checkpoint: Arc<dyn Fn(&str) -> Option<Value> + Send + Sync> = {
            let pool = pool.clone();
            let job_id = job_id.clone();
            Arc::new(move |name: &str| block_on(crate::load_checkpoint_value(&pool, &job_id, name)))
        };
        let pipeline = Pipeline::new(
            provider,
            profile,
            Some(progress),
            Some(cancelled),
            Some(load_checkpoint),
            Some(save_checkpoint),
            &work_dir,
        )
        .with_screen_note(screen_end)
        .with_screen_frames(screen_frames);
        let result = pipeline
            .run(&source, &preferences_value)
            .await
            .map_err(pipeline_failure)?;
        if self.is_cancelled(pool, &job_id).await {
            return Err(Failure::cancelled());
        }
        publish_generation(
            &self.state.storage(),
            pool,
            &job_id,
            &self.owner,
            &result,
            &input,
            &preferences,
        )
        .await
        .map_err(|error| match error {
            PublishError::Cancelled => Failure::cancelled(),
            PublishError::Invalid(message) => Failure::new("processing_failed", &message),
        })?;
        frames_guard.disarm();
        Ok(())
    }

    /// Whether the job should stop: the owner cancelled it, another worker took it, or the app is closing.
    fn cancel_check(&self, pool: &SqlitePool, job_id: &str) -> Cancelled {
        let pool = pool.clone();
        let job_id = job_id.to_string();
        let owner = self.owner.clone();
        let stop = self.stop.clone();
        Arc::new(move || {
            if stop.load(Ordering::SeqCst) {
                return true;
            }
            block_on(owner_state(&pool, &job_id))
                .map(|(cancel_requested, current, _)| {
                    cancel_requested || current.as_deref() != Some(owner.as_str())
                })
                .unwrap_or(true)
        })
    }

    /// The job's AI provider and its model profile. Browser tests answer with the fixture provider.
    fn job_provider(
        &self,
        preferences: &Value,
        cancelled: &Cancelled,
    ) -> Result<(crate::providers::Provider, crate::model_profiles::ModelProfile), Failure> {
        // Unit tests never reach a real model: the authored fixture answers.
        #[cfg(test)]
        let provider = {
            let _ = preferences;
            let ai = self.screen.ai.clone();
            crate::providers::Provider::fixture(move |prompt: &str, schema: &Value| match &ai {
                Some(ai) => ai(prompt, schema),
                None => crate::fixture_provider::semantic_response(prompt, schema).unwrap_or_else(|| json!({})),
            })
            .with_cancelled(Some(cancelled.clone()))
        };
        #[cfg(all(not(test), feature = "test-fixtures"))]
        let provider = if crate::test_hooks::enabled() {
            crate::test_hooks::fixture_provider(Some(cancelled.clone()))
        } else {
            crate::providers::make_provider(preferences, Some(cancelled.clone()))
                .map_err(provider_failure)?
        };
        #[cfg(all(not(test), not(feature = "test-fixtures")))]
        let provider = crate::providers::make_provider(preferences, Some(cancelled.clone()))
            .map_err(provider_failure)?;
        let profile = provider
            .profile(Some(&self.state.storage().join("model-profiles.json")))
            .map_err(|_| {
                Failure::new(
                    "configuration",
                    "Check model-profiles.json in the library folder. Its model settings are invalid.",
                )
            })?;
        Ok((provider, profile))
    }

    fn stage_progress(&self, pool: &SqlitePool, job_id: &str) -> StageProgress {
        let pool = pool.clone();
        let job_id = job_id.to_string();
        let owner = self.owner.clone();
        Arc::new(move |stage: &str, event: Value| {
            let stage = match stage {
                "selecting visuals" | "visuals" => "selecting_visuals",
                "segmentation" | "extracting" | "synthesizing" => "analyzing",
                "grounding" => "validating",
                other => other,
            };
            let stage = if ACTIVE_STATES.contains(&stage) {
                stage
            } else {
                "analyzing"
            };
            let mut payload = serde_json::Map::new();
            payload.insert("stage".into(), json!(stage));
            if let Some(map) = event.as_object() {
                for (key, value) in map {
                    payload.insert(key.clone(), value.clone());
                }
            }
            block_on(update_job(
                &pool,
                &job_id,
                &owner,
                &[("state", json!(stage)), ("progress", Value::Object(payload))],
            ));
        }) as StageProgress
    }

    /// Slides a person asked for in a deck's edit mode (AC-S6): written with the deck's provider
    /// and put into the deck as one edit step. That is the job's whole result, so it finishes
    /// without publishing a library page; the job points at the deck it added to.
    async fn add_slides(&self, pool: &SqlitePool, job_id: &str, input: &Value, work_dir: &Path) -> Result<(), Failure> {
        self.progress(pool, job_id, "analyzing", "Reading the slides").await?;
        let generation_id = input.get("generation_id").and_then(Value::as_str).unwrap_or_default();
        let plain = |error: crate::deck_edits::DeckFailure| match error {
            crate::deck_edits::DeckFailure::Edit(error) => Failure::new("processing_failed", &error.message),
            crate::deck_edits::DeckFailure::Read(_) => {
                Failure::new("processing_failed", "The saved slides cannot be read again, so nothing was added.")
            }
        };
        let deleted = || Failure::new("processing_failed", "These slides were deleted, so nothing was added.");
        let generation = crate::generation_record(pool, generation_id).await.map_err(|_| deleted())?;
        let storage = self.state.storage();
        let deck = crate::share::deck_path(&storage, &generation).map_err(|_| deleted())?;
        let folder = deck.parent().ok_or_else(deleted)?.to_path_buf();
        let version = input.get("version").and_then(Value::as_str).unwrap_or_default();
        if crate::deck_edits::records_version(&folder).ok().as_deref() != Some(version) {
            return Err(Failure::new("processing_failed", crate::deck_edits::CHANGED));
        }
        let (source, knowledge, lecture, _) = crate::share::deck_records(&folder)
            .map_err(|_| plain(crate::deck_edits::DeckFailure::Read(String::new())))?;
        let preferences = input.get("preferences").cloned().unwrap_or_else(|| json!({}));
        let cancelled = self.cancel_check(pool, job_id);
        let (provider, profile) = self.job_provider(&preferences, &cancelled)?;
        let pipeline = Pipeline::new(
            provider,
            profile,
            Some(self.stage_progress(pool, job_id)),
            Some(cancelled),
            None,
            None,
            work_dir,
        );
        let number = |key: &str| input.get(key).and_then(Value::as_u64).unwrap_or(0) as usize;
        let (part, at) = (number("part"), number("at"));
        let content = input.get("content").and_then(Value::as_str).unwrap_or_default();
        let slides = pipeline
            .added_slides(&source, &knowledge, &lecture, &preferences, part, at, content, work_dir)
            .await
            .map_err(pipeline_failure)?;
        if self.is_cancelled(pool, job_id).await {
            return Err(Failure::cancelled());
        }
        self.progress(pool, job_id, "rendering", "Putting the new slides into the deck").await?;
        let place = match crate::deck_edits::insert_slides(Some(pool), &storage, &generation, version, part, at, &slides, content).await {
            Ok(place) => place,
            // The deck was deleted while the AI wrote: its files are gone, and nothing was added.
            Err(_) if crate::generation_record(pool, generation_id).await.is_err() => return Err(deleted()),
            Err(error) => return Err(plain(error)),
        };
        let count = slides.len();
        let progress = json!({
            "stage": "complete",
            "message": format!("{count} {} added to the deck.", if count == 1 { "slide" } else { "slides" }),
            "at": place,
            "count": count,
        });
        update_job(
            pool,
            job_id,
            &self.owner,
            &[
                ("state", json!("complete")),
                ("generation_id", json!(generation_id)),
                ("progress", progress),
                ("error", Value::Null),
            ],
        )
        .await;
        Ok(())
    }

    /// The summary video of a finished piece (change summary-video). `video::job` has the steps; here they get the
    /// worker's provider, its cancel check and its progress. The job points at the piece that the video is of.
    async fn make_video(&self, pool: &SqlitePool, job_id: &str, input: &Value, work_dir: &Path) -> Result<(), Failure> {
        let cancelled = self.cancel_check(pool, job_id);
        let say = |step: &'static str, message: &str, more: Value| {
            let stage = match step {
                "script" => "analyzing",
                "check" => "validating",
                _ => "rendering",
            };
            let mut progress = json!({"stage": stage, "step": step, "message": message});
            if let (Some(progress), Value::Object(more)) = (progress.as_object_mut(), more) {
                progress.extend(more);
            }
            block_on(update_job(pool, job_id, &self.owner, &[("state", json!(stage)), ("progress", progress)]));
        };
        let preferences = input.get("preferences").cloned().unwrap_or_else(|| json!({}));
        let steps = self.state.video.get();
        crate::video::job::run(&crate::video::job::Job {
            pool,
            storage: &self.state.storage(),
            input,
            work: work_dir,
            steps: steps.as_ref(),
            cancelled: &cancelled,
            say: &say,
            provider: &|| self.job_provider(&preferences, &cancelled).map(|(provider, _)| provider),
        })
        .await?;
        update_job(
            pool,
            job_id,
            &self.owner,
            &[
                ("state", json!("complete")),
                ("generation_id", input["generation_id"].clone()),
                ("progress", json!({"stage": "complete", "step": "save", "message": "The summary video is ready."})),
                ("error", Value::Null),
            ],
        )
        .await;
        Ok(())
    }

    /// The test-only job of task F3: writes `frame_count` small JPEG files in the job folder, reads them with
    /// the picture fixture through `read_frames_for_job`, and ends the job. With the question on it stops
    /// with the card and ends after the answer, as the later screen pass will.
    #[cfg(feature = "test-fixtures")]
    async fn screen_read_test(
        &self,
        pool: &SqlitePool,
        job_id: &str,
        input: &Value,
        work_dir: &std::path::Path,
    ) -> Result<(), Failure> {
        let count = input.get("frame_count").and_then(Value::as_u64).unwrap_or(3).min(100) as usize;
        let duration = input.get("duration_seconds").and_then(Value::as_f64);
        let mut frames = Vec::new();
        for index in 0..count {
            let path = work_dir.join(format!("test-frame-{index}.jpg"));
            let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
            bytes.extend_from_slice(b"TEST-FRAME-PIXELS");
            bytes.extend(std::iter::repeat(7u8).take(64 + index));
            std::fs::write(&path, bytes).map_err(|_| Failure::new("storage", "The job folder could not be written."))?;
            frames.push(crate::screen_read::FrameInput {
                id: format!("screen-{:06}", 100 + index),
                second: 30.0 * index as f64,
                path,
            });
        }
        let reading = crate::screen_read::read_frames_for_job(
            pool,
            job_id,
            Some(&self.owner),
            &frames,
            duration,
            &crate::providers::PictureLimits::default(),
            crate::test_hooks::picture_provider,
            &crate::screen_read::stderr_log,
        )
        .await;
        let message = match &reading {
            crate::screen_read::JobReading::WaitingForApproval => return Ok(()),
            crate::screen_read::JobReading::Off => "Picture reading is off.".to_string(),
            crate::screen_read::JobReading::NotUsed { reason, .. } => reason.clone(),
            crate::screen_read::JobReading::Declined { reason } => reason.clone(),
            crate::screen_read::JobReading::Done(done) => {
                // The accounting the job recorded: frames sent, and to which provider and model.
                let record = crate::screen_read::load_outcome(pool, job_id).await;
                format!(
                    "Read {} of {} frames. Sent {} to {} · {}.",
                    done.accounting.frames_accepted,
                    frames.len(),
                    record["frames_sent"],
                    record["provider"].as_str().unwrap_or("?"),
                    record["model"].as_str().unwrap_or("?"),
                )
            }
        };
        update_job(
            pool,
            job_id,
            &self.owner,
            &[
                ("state", json!("complete")),
                ("progress", json!({"stage": "complete", "message": message})),
                ("error", Value::Null),
            ],
        )
        .await;
        Ok(())
    }

    async fn progress(
        &self,
        pool: &SqlitePool,
        job_id: &str,
        stage: &str,
        message: &str,
    ) -> Result<(), Failure> {
        if self.is_cancelled(pool, job_id).await {
            return Err(Failure::cancelled());
        }
        update_job(
            pool,
            job_id,
            &self.owner,
            &[
                ("state", json!(stage)),
                (
                    "progress",
                    json!({"stage": stage, "message": message}),
                ),
            ],
        )
        .await;
        Ok(())
    }

    async fn is_cancelled(&self, pool: &SqlitePool, job_id: &str) -> bool {
        if self.stop.load(Ordering::SeqCst) {
            return true;
        }
        let Some((cancel_requested, owner, _)) = owner_state(pool, job_id).await else {
            return true;
        };
        cancel_requested || owner.as_deref() != Some(self.owner.as_str())
    }

    /// Whether this worker holds a job that was cancelled and has not reached an end yet.
    async fn cancel_is_open(&self, pool: &SqlitePool, job_id: &str) -> bool {
        sqlx::query("SELECT 1 FROM jobs WHERE id=? AND lease_owner=? AND cancel_requested=1 AND state NOT IN ('cancelled','complete')")
            .bind(job_id)
            .bind(&self.owner)
            .fetch_optional(pool)
            .await
            .is_ok_and(|row| row.is_some())
    }

    async fn handle_error(&self, pool: &SqlitePool, job_id: &str, document: bool, failure: Failure) {
        let Some((cancel_requested, owner, current_error)) = owner_state(pool, job_id).await else {
            return;
        };
        if owner.as_deref() != Some(self.owner.as_str()) {
            return;
        }
        if self.stop.load(Ordering::SeqCst) || cancel_requested || failure.cancelled {
            let cancelled = cancel_requested;
            if cancelled {
                if let Some(folder) = crate::artifact_dir(&self.state.storage(), job_id) {
                    crate::pdf_pages::forget_files(&folder);
                    crate::originals::forget(&folder);
                }
            }
            update_job(
                pool,
                job_id,
                &self.owner,
                &[
                    ("state", json!(if cancelled { "cancelled" } else { "queued" })),
                    ("error", Value::Null),
                    ("next_run_at", json!(0)),
                    (
                        "progress",
                        json!({
                            "stage": if cancelled { "cancelled" } else { "queued" },
                            "message": if cancelled {
                                "Processing cancelled."
                            } else {
                                "Paused. Saved work will resume at the next launch."
                            },
                        }),
                    ),
                ],
            )
            .await;
            return;
        }
        let code = failure.code.as_str();
        let quota = matches!(
            code,
            "quota" | "rate_limit" | "quota_exhausted" | "rate_limited"
        );
        let temporary = matches!(code, "temporary" | "timeout");
        let failures = if temporary {
            current_error
                .get("temporary_failures")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                + 1
        } else {
            0
        };
        if quota || (temporary && failures < 3) {
            let mut seconds = failure.retry_after.unwrap_or(60.0).clamp(5.0, 86400.0);
            if temporary {
                seconds = (seconds * 2f64.powi((failures - 1) as i32)).min(300.0);
            }
            let message = failure.message.unwrap_or_else(|| {
                "The provider asked us to wait. Saved work will resume after the wait.".into()
            });
            update_job(
                pool,
                job_id,
                &self.owner,
                &[
                    ("state", json!("waiting_for_quota")),
                    ("next_run_at", json!(unix_now() + seconds)),
                    (
                        "error",
                        json!({
                            "code": code,
                            "message": message,
                            "retry_after": seconds,
                            "temporary_failures": failures,
                        }),
                    ),
                    (
                        "progress",
                        json!({
                            "stage": "waiting_for_quota",
                            "message": if quota {
                                "Waiting for provider quota. Your completed work is saved.".to_string()
                            } else {
                                format!("Connection interrupted. Automatic retry {failures} of 2 is scheduled.")
                            },
                        }),
                    ),
                ],
            )
            .await;
            return;
        }
        if matches!(
            code,
            "approval_required" | "audio_approval_required" | "audio_approval"
        ) {
            update_job(
                pool,
                job_id,
                &self.owner,
                &[
                    ("state", json!("awaiting_approval")),
                    (
                        "error",
                        json!({"code": code, "message": failure.message.unwrap_or_default()}),
                    ),
                ],
            )
            .await;
            return;
        }
        let message = failure.message.unwrap_or_else(|| {
            "Processing could not finish. Your transcript and completed sections are saved. Retry, switch provider, or import a transcript.".into()
        });
        let message = if document { crate::document_words::job_message(&message) } else { message };
        let mut record = json!({
            "code": if code.is_empty() { "processing_failed" } else { code },
            "message": message.chars().take(1000).collect::<String>(),
        });
        if let Some(diagnostics) = failure.diagnostics {
            if !diagnostics.is_null() {
                record["diagnostics"] = diagnostics;
            }
        }
        update_job(
            pool,
            job_id,
            &self.owner,
            &[
                ("state", json!("failed")),
                ("error", record),
                (
                    "progress",
                    json!({
                        "stage": "failed",
                        "message": "Processing stopped. Saved work is ready for retry.",
                    }),
                ),
            ],
        )
        .await;
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    // shortcut: pipeline callbacks are synchronous; the engine main runtime is multi-thread.
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(future))
}

fn provider_failure(error: ProviderError) -> Failure {
    let diagnostics = (!error.diagnostics.is_null()
        && error
            .diagnostics
            .as_object()
            .map(|map| !map.is_empty())
            .unwrap_or(true))
    .then_some(error.diagnostics);
    Failure {
        code: error.code,
        message: Some(error.message),
        retry_after: error.retry_after,
        diagnostics,
        cancelled: false,
    }
}

fn pipeline_failure(error: PipelineFailure) -> Failure {
    match error {
        PipelineFailure::Provider(error) => provider_failure(error),
        PipelineFailure::Pipeline(error) => {
            let diagnostics = (!error.diagnostics.is_null()
                && error
                    .diagnostics
                    .as_object()
                    .map(|map| !map.is_empty())
                    .unwrap_or(true))
            .then_some(error.diagnostics);
            Failure {
                code: "processing_failed".into(),
                message: Some(error.message),
                retry_after: None,
                diagnostics,
                cancelled: false,
            }
        }
        PipelineFailure::Cancelled => Failure::cancelled(),
    }
}

#[derive(Debug)]
enum PublishError {
    Cancelled,
    Invalid(String),
}

#[allow(clippy::too_many_arguments)]
/// What the estimate on the start page needs from a finished run: the provider, the seconds the run took, the length of its
/// source, and whether it ran without reusing any cached stage. `None` when the run record lacks them (an older page).
fn run_summary(generation_path: &std::path::Path, provider: &str) -> Option<Value> {
    let record: Value = serde_json::from_str(&std::fs::read_to_string(generation_path).ok()?).ok()?;
    let seconds = record.get("duration_seconds")?.as_f64()?;
    let source_seconds = record.get("source_seconds")?.as_f64()?;
    let fresh = record.get("cached_stages").and_then(Value::as_array).map_or(true, Vec::is_empty);
    Some(json!({"provider": provider, "seconds": seconds, "source_seconds": source_seconds, "fresh": fresh}))
}

async fn publish_generation(
    storage: &Path,
    pool: &SqlitePool,
    job_id: &str,
    owner: &str,
    result: &RunResult,
    input: &Value,
    preferences: &serde_json::Map<String, Value>,
) -> Result<(), PublishError> {
    let root = storage
        .canonicalize()
        .map_err(|_| PublishError::Invalid("The library folder is unavailable.".into()))?;
    let page = result
        .page_path
        .canonicalize()
        .map_err(|_| PublishError::Invalid("The learning page is missing or empty".into()))?;
    if !page.is_file() || page.metadata().map(|meta| meta.len() == 0).unwrap_or(true) {
        return Err(PublishError::Invalid(
            "The learning page is missing or empty".into(),
        ));
    }
    let page_relative = page
        .strip_prefix(&root)
        .map_err(|_| PublishError::Invalid("The learning page is outside the library.".into()))?
        .to_string_lossy()
        .to_string();
    let mut metadata = serde_json::Map::new();
    metadata.insert("title".into(), json!(result.title));
    metadata.insert("summary".into(), json!(result.summary));
    metadata.insert("source_id".into(), json!(result.source_id));
    metadata.insert(
        "knowledge_path".into(),
        json!(result.knowledge_path.to_string_lossy()),
    );
    metadata.insert(
        "presentation_path".into(),
        json!(result.presentation_path.to_string_lossy()),
    );
    metadata.insert(
        "source_path".into(),
        json!(result.source_path.to_string_lossy()),
    );
    metadata.insert("output_format".into(), json!(result.output_format));
    metadata.insert("slide_theme".into(), json!(result.slide_theme));
    metadata.insert(
        "generation_path".into(),
        json!(result.generation_path.to_string_lossy()),
    );
    metadata.insert("warnings".into(), json!(result.warnings));
    let provider = preferences
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("codex");
    // The time of this run, kept for the estimate on the start page (change estimate).
    if let Some(run) = run_summary(&result.generation_path, provider) {
        metadata.insert("run".into(), run);
    }
    metadata.insert(
        "provider_name".into(),
        json!(crate::provider_config::provider_label(
            &Value::Object(preferences.clone()),
            provider,
        )),
    );
    let generation_id = crate::random_hex(16);
    let language = preferences
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("vi");
    let model = preferences
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("");
    let source_id = if result.source_id.is_empty() {
        input
            .get("video_id")
            .and_then(Value::as_str)
            .unwrap_or(job_id)
    } else {
        result.source_id.as_str()
    };
    let metadata_text = crate::pyjson::dumps_compact(&Value::Object(metadata));
    let progress_text = crate::pyjson::dumps_compact(&json!({
        "stage": "complete",
        "message": if result.output_format == "lecture" {
            "Your lecture slides are ready."
        } else {
            "Your learning page is ready."
        },
    }));
    let mut connection = pool
        .acquire()
        .await
        .map_err(|_| PublishError::Invalid("The library is busy.".into()))?;
    if sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *connection)
        .await
        .is_err()
    {
        return Err(PublishError::Invalid("The library is busy.".into()));
    }
    let outcome = publish_rows(
        &mut connection,
        job_id,
        owner,
        &generation_id,
        source_id,
        result,
        language,
        provider,
        model,
        &page_relative,
        &metadata_text,
        &progress_text,
    )
    .await;
    match outcome {
        Ok(true) => {
            // The video that was chosen with the piece waits from this very step on. If its row is refused, the piece
            // is saved all the same: the video can be asked for from the finished piece.
            let _ = crate::video::routes::queue_with_piece(&mut connection, &generation_id, &result.title, input).await;
            if sqlx::query("COMMIT")
                .execute(&mut *connection)
                .await
                .is_err()
            {
                let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
                return Err(PublishError::Invalid(
                    "The library could not save this generation.".into(),
                ));
            }
            Ok(())
        }
        Ok(false) => {
            let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
            Ok(())
        }
        Err(error) => {
            let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
            Err(error)
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn publish_rows(
    connection: &mut sqlx::SqliteConnection,
    job_id: &str,
    owner: &str,
    generation_id: &str,
    source_id: &str,
    result: &RunResult,
    language: &str,
    provider: &str,
    model: &str,
    page_relative: &str,
    metadata_text: &str,
    progress_text: &str,
) -> Result<bool, PublishError> {
    let row = sqlx::query("SELECT cancel_requested,generation_id,lease_owner FROM jobs WHERE id=?")
        .bind(job_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|_| PublishError::Invalid("The library could not save this generation.".into()))?;
    let Some(row) = row else {
        return Err(PublishError::Cancelled);
    };
    let cancel_requested = row.try_get::<i64, _>("cancel_requested").unwrap_or(0) != 0;
    let existing = row
        .try_get::<Option<String>, _>("generation_id")
        .ok()
        .flatten();
    let lease_owner = row.try_get::<Option<String>, _>("lease_owner").ok().flatten();
    if cancel_requested || lease_owner.as_deref() != Some(owner) {
        return Err(PublishError::Cancelled);
    }
    if existing.is_some() {
        return Ok(false);
    }
    sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(generation_id)
        .bind(job_id)
        .bind(source_id)
        .bind(&result.title)
        .bind(&result.summary)
        .bind(language)
        .bind(provider)
        .bind(model)
        .bind(page_relative)
        .bind(metadata_text)
        .bind(crate::utcnow())
        .execute(&mut *connection)
        .await
        .map_err(|_| PublishError::Invalid("The library could not save this generation.".into()))?;
    sqlx::query(
        "UPDATE jobs SET state='complete',generation_id=?,progress=?,error=NULL,lease_owner=NULL,lease_until=NULL,updated_at=? WHERE id=?",
    )
    .bind(generation_id)
    .bind(progress_text)
    .bind(crate::utcnow())
    .bind(job_id)
    .execute(&mut *connection)
    .await
    .map_err(|_| PublishError::Invalid("The library could not save this generation.".into()))?;
    Ok(true)
}

async fn owner_state(pool: &SqlitePool, job_id: &str) -> Option<(bool, Option<String>, Value)> {
    let row = sqlx::query("SELECT cancel_requested, lease_owner, error FROM jobs WHERE id=?")
        .bind(job_id)
        .fetch_optional(pool)
        .await
        .ok()??;
    let cancel_requested = row.try_get::<i64, _>("cancel_requested").unwrap_or(0) != 0;
    let owner = row.try_get::<Option<String>, _>("lease_owner").ok().flatten();
    let error = row
        .try_get::<Option<String>, _>("error")
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    Some((cancel_requested, owner, error))
}

async fn claim_job(pool: &SqlitePool, owner: &str, lease_seconds: i64) -> Option<Value> {
    let now = unix_now();
    let mut connection = pool.acquire().await.ok()?;
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *connection)
        .await
        .ok()?;
    let result: Result<Option<String>, sqlx::Error> = async {
        // An expired lease means an interrupted worker. Its checkpoints remain available.
        let reset_sql = format!(
            "UPDATE jobs SET state='queued',lease_owner=NULL,lease_until=NULL WHERE state IN ({}) AND (lease_until IS NULL OR lease_until<?)",
            states_sql()
        );
        let mut reset = sqlx::query(&reset_sql);
        for state in ACTIVE_STATES {
            reset = reset.bind(state);
        }
        reset.bind(now).execute(&mut *connection).await?;
        sqlx::query(
            "UPDATE jobs SET state='cancelled',lease_owner=NULL,lease_until=NULL,updated_at=? WHERE cancel_requested=1 AND state IN ('queued','waiting_for_quota')",
        )
        .bind(crate::utcnow())
        .execute(&mut *connection)
        .await?;
        // All worker processes share this gate. V1 has one active job, even
        // when the owner accidentally starts a second worker.
        let active_sql = format!(
            "SELECT 1 FROM jobs WHERE state IN ({}) AND lease_until>=? LIMIT 1",
            states_sql()
        );
        let mut active = sqlx::query(&active_sql);
        for state in ACTIVE_STATES {
            active = active.bind(state);
        }
        if active
            .bind(now)
            .fetch_optional(&mut *connection)
            .await?
            .is_some()
        {
            return Ok(None);
        }
        let id = sqlx::query(
            "SELECT id FROM jobs WHERE state IN ('queued','waiting_for_quota') AND next_run_at<=? AND cancel_requested=0 AND (lease_until IS NULL OR lease_until<?) ORDER BY created_at LIMIT 1",
        )
        .bind(now)
        .bind(now)
        .fetch_optional(&mut *connection)
        .await?
        .and_then(|row| row.try_get::<String, _>("id").ok());
        let Some(id) = id else {
            return Ok(None);
        };
        sqlx::query(
            "UPDATE jobs SET state='retrieving',lease_owner=?,lease_until=?,heartbeat=?,attempts=attempts+1,updated_at=? WHERE id=?",
        )
        .bind(owner)
        .bind(now + lease_seconds as f64)
        .bind(now)
        .bind(crate::utcnow())
        .bind(&id)
        .execute(&mut *connection)
        .await?;
        Ok(Some(id))
    }
    .await;
    match result {
        Ok(Some(id)) => {
            if sqlx::query("COMMIT").execute(&mut *connection).await.is_err() {
                return None;
            }
            drop(connection);
            crate::job_row(pool, &id).await.ok().flatten()
        }
        _ => {
            let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
            None
        }
    }
}

async fn heartbeat(pool: &SqlitePool, job_id: &str, owner: &str, lease_seconds: i64) -> bool {
    let now = unix_now();
    let sql = "UPDATE jobs SET heartbeat=?,lease_until=? WHERE id=? AND lease_owner=? AND state NOT IN ('complete','failed','cancelled','awaiting_approval','waiting_for_quota')";
    let mut query = sqlx::query(sql);
    query = query.bind(now).bind(now + lease_seconds as f64).bind(job_id).bind(owner);
    query
        .execute(pool)
        .await
        .map(|result| result.rows_affected() > 0)
        .unwrap_or(false)
}

async fn release(pool: &SqlitePool, job_id: &str, owner: &str) {
    let _ = sqlx::query("UPDATE jobs SET lease_owner=NULL,lease_until=NULL WHERE id=? AND lease_owner=?")
        .bind(job_id)
        .bind(owner)
        .execute(pool)
        .await;
}

/// Writes the job while this worker holds it. After a cancel only an end is written: `cancelled`, or `complete`,
/// which a step writes when its result is saved already. Any other state would put the cancelled job back to work
/// or ask the person about it; `run_once` ends such a job.
async fn update_job(
    pool: &SqlitePool,
    job_id: &str,
    owner: &str,
    fields: &[(&str, Value)],
) {
    let state = fields.iter().find(|(key, _)| *key == "state").and_then(|(_, value)| value.as_str()).unwrap_or_default();
    #[cfg(test)]
    moment(job_id, &format!("write:{state}")).await;
    let mut keys: Vec<String> = fields.iter().map(|(key, _)| key.to_string()).collect();
    keys.push("updated_at".into());
    let sql = format!(
        "UPDATE jobs SET {} WHERE id=? AND lease_owner=? AND (cancel_requested=0 OR ? IN ('cancelled','complete'))",
        keys.iter()
            .map(|key| format!("{key}=?"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let mut query = sqlx::query(&sql);
    for (key, value) in fields {
        query = match *key {
            "state" | "generation_id" | "lease_owner" => query.bind(value.as_str().map(str::to_string)),
            "next_run_at" | "lease_until" | "heartbeat" => query.bind(value.as_f64().unwrap_or(0.0)),
            _ => query.bind(if value.is_null() {
                None
            } else {
                Some(serde_json::to_string(value).unwrap_or_else(|_| "null".into()))
            }),
        };
    }
    let _ = query
        .bind(crate::utcnow())
        .bind(job_id)
        .bind(owner)
        .bind(state)
        .execute(pool)
        .await;
}

fn safe_name(name: &str) -> bool {
    (1..=180).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

async fn checkpoint(
    pool: &SqlitePool,
    job_id: &str,
    owner: &str,
    name: &str,
    value: &Value,
) -> Result<(), ()> {
    if !safe_name(name) {
        return Err(());
    }
    let mut connection = pool.acquire().await.map_err(|_| ())?;
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *connection)
        .await
        .map_err(|_| ())?;
    let owned = sqlx::query("SELECT 1 FROM jobs WHERE id=? AND lease_owner=? AND cancel_requested=0")
        .bind(job_id)
        .bind(owner)
        .fetch_optional(&mut *connection)
        .await;
    let owned = match owned {
        Ok(row) => row.is_some(),
        Err(_) => false,
    };
    if !owned {
        let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
        return Err(());
    }
    let raw = serde_json::to_string(value).map_err(|_| ())?;
    let inserted = sqlx::query(
        "INSERT INTO checkpoints VALUES(?,?,?,?) ON CONFLICT(job_id,name) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
    )
    .bind(job_id)
    .bind(name)
    .bind(raw)
    .bind(crate::utcnow())
    .execute(&mut *connection)
    .await;
    if inserted.is_err() {
        let _ = sqlx::query("ROLLBACK").execute(&mut *connection).await;
        return Err(());
    }
    sqlx::query("COMMIT")
        .execute(&mut *connection)
        .await
        .map_err(|_| ())?;
    Ok(())
}

fn folder_files(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_file())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) async fn cleanup_audio(pool: &SqlitePool, storage: &Path, older_than_seconds: f64) -> usize {
    let cutoff = unix_now() - older_than_seconds;
    let rows = sqlx::query(
        "SELECT id,input,updated_at FROM jobs WHERE state IN ('failed','cancelled') AND lease_owner IS NULL",
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    let mut removed = 0;
    for row in rows {
        let Ok(raw): Result<String, _> = row.try_get("input") else {
            continue;
        };
        let Ok(input) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let retain_audio = input
            .get("preferences")
            .and_then(|value| value.get("retain_audio"))
            .and_then(Value::as_bool)
            == Some(true);
        let stamp: String = row.try_get("updated_at").unwrap_or_default();
        let updated = chrono::DateTime::parse_from_rfc3339(&stamp)
            .map(|value| value.timestamp() as f64)
            .unwrap_or(0.0);
        if updated > cutoff {
            continue;
        }
        let Some(id) = row.try_get::<String, _>("id").ok() else {
            continue;
        };
        let Some(folder) = crate::artifact_dir(storage, &id) else {
            continue;
        };
        // The copy of a PDF waits for a retry as the audio does (change paper-profile, T5).
        crate::originals::forget(&folder);
        if retain_audio {
            continue;
        }
        let mut candidates: Vec<PathBuf> = folder_files(&folder)
            .into_iter()
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with("imported-audio.") || name.starts_with("source-audio.")
                    })
            })
            .collect();
        candidates.extend(
            folder_files(&folder.join("chunks"))
                .into_iter()
                .filter(|path| {
                    path.extension()
                        .and_then(|value| value.to_str())
                        .is_some_and(|value| value == "wav" || value == "flac")
                }),
        );
        candidates.sort();
        candidates.dedup();
        for path in candidates {
            if path
                .metadata()
                .map(|meta| {
                    meta.modified()
                        .ok()
                        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|time| time.as_secs_f64() < cutoff)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
            {
                if std::fs::remove_file(&path).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

/// Unit tests: the jobs whose captions were asked for, once per attempt.
#[cfg(test)]
static CAPTION_FETCHES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub(crate) fn caption_fetches(job_id: &str) -> usize {
    CAPTION_FETCHES.lock().unwrap().iter().filter(|id| *id == job_id).count()
}

/// Unit tests: the captions of this video are refused with "wait" (a rate limit), not with "no captions".
#[cfg(test)]
pub(crate) const RATE_LIMITED_VIDEO: &str = "ratelimited";

/// Unit tests: what another request does at one exact moment of a job, so that a race is a fixed order and not a
/// matter of time. The moments are `write:<state>` (the worker is about to write this state) and `cancel` (the
/// cancel route is about to write). Each one runs once.
#[cfg(test)]
type Moment = (String, String, std::pin::Pin<Box<dyn Future<Output = ()> + Send>>);

#[cfg(test)]
static MOMENTS: std::sync::Mutex<Vec<Moment>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub(crate) fn at_moment(job_id: &str, name: &str, act: impl Future<Output = ()> + Send + 'static) {
    MOMENTS.lock().unwrap().push((job_id.into(), name.into(), Box::pin(act)));
}

#[cfg(test)]
pub(crate) async fn moment(job_id: &str, name: &str) {
    let act = {
        let mut moments = MOMENTS.lock().unwrap();
        moments.iter().position(|(job, at, _)| job == job_id && at == name).map(|index| moments.remove(index).2)
    };
    if let Some(act) = act {
        act.await;
    }
}

/// The extracted audio of the job (change local-sources), removed after a transcript unless audio is kept.
fn remove_extracted_audio(work_dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(work_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("extracted-a") && name.ends_with(".flac") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Route tests run the next queued job once, as the app's worker would, with the fixture provider.
#[cfg(test)]
pub(crate) async fn run_next_job(state: AppState) -> bool {
    run_next_job_with(state, ScreenSeams::app()).await
}

/// Stops a job as an unexpected fault does, and gives the message that a person then reads.
#[cfg(test)]
pub(crate) async fn failed_for_tests(state: &AppState, pool: &SqlitePool, job_id: &str) -> String {
    let worker = Worker { state: state.clone(), owner: "test-failed".into(), lease_seconds: LEASE_SECONDS, stop: Arc::new(AtomicBool::new(false)), screen: ScreenSeams::app() };
    sqlx::query("UPDATE jobs SET lease_owner='test-failed' WHERE id=?").bind(job_id).execute(pool).await.unwrap();
    let job = crate::job_row(pool, job_id).await.unwrap().unwrap();
    let fault = Failure { code: String::new(), message: None, retry_after: None, diagnostics: None, cancelled: false };
    worker.handle_error(pool, job_id, crate::is_document_job(&job), fault).await;
    release(pool, job_id, "test-failed").await;
    crate::job_row(pool, job_id).await.unwrap().unwrap()["error"]["message"].as_str().unwrap().to_string()
}

/// The same, with the tools and the picture provider of the screen step (and the AI of the pipeline) that the
/// test gives. `run_next_job` gives none: no unit test can reach a real tool, provider or key.
#[cfg(test)]
pub(crate) async fn run_next_job_with(state: AppState, screen: ScreenSeams) -> bool {
    run_next_job_stoppable(state, screen, Arc::new(AtomicBool::new(false))).await
}

/// The same, with the flag that stands for "the app is closing": a test raises it to stop the job in a step.
#[cfg(test)]
pub(crate) async fn run_next_job_stoppable(state: AppState, screen: ScreenSeams, stop: Arc<AtomicBool>) -> bool {
    let Some(pool) = state.pool() else { return false };
    let worker = Worker {
        state,
        owner: format!("test-{}", crate::random_hex(5)),
        lease_seconds: LEASE_SECONDS,
        stop,
        screen,
    };
    worker.run_once(&pool).await.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live check against a copied library: set DISTILL_DATA_DIR, put one job in
    /// the queue, then `cargo test worker_once_live -- --ignored --nocapture`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn worker_once_live() {
        let root = PathBuf::from(std::env::var("DISTILL_DATA_DIR").unwrap());
        let pool = crate::open_pool(&root).await.unwrap();
        let state = AppState {
            library: Arc::new(std::sync::RwLock::new((Some(pool.clone()), root))),
            library_gate: Default::default(),
            token: String::new(),
            ytdlp_updating: Arc::new(AtomicBool::new(false)),
            illustrations: Default::default(),
            local_files: Default::default(),
            video: Default::default(),
        };
        let worker = Worker {
            state,
            owner: format!("test-{}", crate::random_hex(5)),
            lease_seconds: LEASE_SECONDS,
            stop: Arc::new(AtomicBool::new(false)),
            screen: ScreenSeams::app(),
        };
        let processed = worker.run_once(&pool).await.unwrap();
        println!("processed {processed}");
    }

    #[tokio::test]
    async fn publishes_a_generation_and_completes_the_job() {
        let root = std::env::temp_dir().join(format!("distill-publish-{}", crate::random_hex(6)));
        let job_id = "a".repeat(32);
        let folder = root.join("jobs").join(&job_id);
        std::fs::create_dir_all(&folder).unwrap();
        let pool = crate::open_pool(&root).await.unwrap();
        let preferences: serde_json::Map<String, Value> = json!({
            "language": "en",
            "provider": "codex",
            "model": "gpt-5",
        })
        .as_object()
        .cloned()
        .unwrap();
        sqlx::query(
            "INSERT INTO jobs(id,state,input,created_at,updated_at,lease_owner) VALUES(?,?,?,?,?,?)",
        )
        .bind(&job_id)
        .bind("analyzing")
        .bind(
            json!({
                "kind": "youtube",
                "video_id": "L_Guz73e6fw",
                "preferences": Value::Object(preferences.clone()),
            })
            .to_string(),
        )
        .bind(crate::utcnow())
        .bind(crate::utcnow())
        .bind("owner")
        .execute(&pool)
        .await
        .unwrap();
        let page = folder.join("page.html");
        std::fs::write(&page, "<html></html>").unwrap();
        let result = RunResult {
            title: "Fixture".into(),
            summary: "Summary".into(),
            source_id: "fixture".into(),
            knowledge_path: folder.join("knowledge.json"),
            presentation_path: folder.join("presentation.json"),
            source_path: folder.join("source.json"),
            page_path: page,
            output_format: "page".into(),
            slide_theme: None,
            generation_path: folder.join("generation.json"),
            warnings: vec![],
        };
        publish_generation(
            &root,
            &pool,
            &job_id,
            "owner",
            &result,
            &json!({"video_id": "L_Guz73e6fw"}),
            &preferences,
        )
        .await
        .unwrap();
        // A republish while the same worker still holds the lease keeps the first generation.
        sqlx::query("UPDATE jobs SET lease_owner='owner' WHERE id=?")
            .bind(&job_id)
            .execute(&pool)
            .await
            .unwrap();
        publish_generation(
            &root,
            &pool,
            &job_id,
            "owner",
            &result,
            &json!({"video_id": "L_Guz73e6fw"}),
            &preferences,
        )
        .await
        .unwrap();
        let row = sqlx::query("SELECT state,generation_id FROM jobs WHERE id=?")
            .bind(&job_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(row.try_get::<String, _>("state").unwrap(), "complete");
        let generation_id: String = row.try_get("generation_id").unwrap();
        let generation = sqlx::query("SELECT page_path,metadata FROM generations WHERE id=?")
            .bind(&generation_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        let page_path: String = generation.try_get("page_path").unwrap();
        assert!(page_path.ends_with("page.html"));
        let metadata: Value =
            serde_json::from_str(&generation.try_get::<String, _>("metadata").unwrap()).unwrap();
        assert_eq!(metadata["provider_name"], "Codex");
        assert_eq!(metadata["output_format"], "page");
        let count: i64 = sqlx::query("SELECT COUNT(*) AS count FROM generations")
            .fetch_one(&pool)
            .await
            .unwrap()
            .try_get("count")
            .unwrap();
        assert_eq!(count, 1);
        pool.close().await;
        let _ = std::fs::remove_dir_all(&root);
    }
}
