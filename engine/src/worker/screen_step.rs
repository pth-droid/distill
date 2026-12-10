//! The screen step of a YouTube job (change `video-analysis`, task F4b): what the worker does between "the
//! captions are fixed" and "the pipeline starts".
//!
//! With the setting "picture provider" on, for a YouTube job whose source is the captions of that video:
//! 1. look at the storyboard and choose the moments (`screen_fetch::storyboard_look`, `storyboard::target`)
//!    and keep the plan (the moments) in the job's record;
//! 2. ask: run the gate of `screen_read` for the number of frames of the plan, with no frame file
//!    (`screen_read::clear_to_send`): setting off, provider gone or unable, a refusal, or the cost card;
//! 3. only after a yes (or the remembered tick) fetch the frames of the plan (`screen_fetch::fetch_frames`);
//! 4. have them read (`screen_read::read_frames_for_job`, whose own gate is the last guard before a send);
//! 5. keep the accepted readings as the screen track of the source, which the pipeline's screen pass uses.
//!
//! The step never fails the job. Every failure ends the step only: the job goes on without screen content and
//! one reason code is kept (`screen_job::Record`), which gives the piece at most one limitation line. The step
//! may make the job wait for the cost card (in point 2, before anything is fetched); then the job is released
//! as the audio card does, and the step starts again from its record after the owner's answer: the storyboard
//! is not looked at again, the frames are fetched once (after the yes), and a frame is never sent twice. On a
//! refusal, an unusable provider or a setting that went off, no frame is fetched at all.
//!
//! Pictures are temporary: they live in a `ScreenTemp` folder of the system's temporary folder, which deletes
//! itself on every ending of the step (success, failure, wait, cancel, panic). Nothing of a picture is written
//! to the library by the step; the accepted readings are text. The frames of accepted readings are the one
//! exception to "deleted at the end of the step": they are handed on, held in that folder, to the pipeline,
//! which saves the frame of each KEPT screen addition into the piece and deletes the rest
//! (`screen_frames`, task F5). Every other ending still deletes every frame.
//!
//! With the setting off, or for a job that is not a YouTube job, the step does nothing at all: no tool, no
//! provider, no network, no write.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Map, Value};
use sqlx::SqlitePool;

use super::{checkpoint, owner_state, update_job, Failure, Worker};
use crate::providers::{Cancelled, PictureLimits, Provider, ProviderError};
use crate::screen_fetch::{FetchError, ScreenTemp};
use crate::screen_frames::{Fetch, Frames, HeldFrames};
use crate::screen_job::{self as record_of, FrameState, Record, ScreenTools};
use crate::screen_read::{self, Clearance, FrameInput, JobReading};

pub(crate) type ToolsFactory = Arc<dyn Fn() -> Result<Arc<dyn ScreenTools>, FetchError> + Send + Sync>;
pub(crate) type ProviderFor = Arc<dyn Fn(&Map<String, Value>, &Cancelled) -> Result<Provider, ProviderError> + Send + Sync>;

/// What the step takes from the outside: the tools, the picture provider, and where pictures live. The app has
/// one set (`app`); tests and the browser-test server put fakes in the same places.
#[derive(Clone)]
pub(crate) struct ScreenSeams {
    pub tools: ToolsFactory,
    pub provider_for: ProviderFor,
    pub limits: PictureLimits,
    pub temp_parent: std::path::PathBuf,
    /// How often the step looks whether the job was cancelled.
    pub cancel_poll: Duration,
    /// Tests: the answers of the pipeline's AI (the screen pass's included), instead of the plain fixture.
    #[cfg(test)]
    pub ai: Option<Arc<dyn Fn(&str, &Value) -> Value + Send + Sync>>,
}

/// A frame folder older than this, left by an engine that was killed, is removed when a step starts.
const STALE_AFTER: Duration = Duration::from_secs(3 * 3600);

#[cfg(test)]
fn app_tools() -> Result<Arc<dyn ScreenTools>, FetchError> {
    // A unit test never reaches a real tool: it gives its own.
    Err(FetchError::YtdlpMissing)
}

#[cfg(not(test))]
fn app_tools() -> Result<Arc<dyn ScreenTools>, FetchError> {
    #[cfg(feature = "test-fixtures")]
    if crate::test_hooks::enabled() {
        return Ok(crate::test_hooks::screen_tools());
    }
    record_of::RealTools::find().map(|tools| Arc::new(tools) as Arc<dyn ScreenTools>)
}

#[cfg(test)]
fn app_provider(_: &Map<String, Value>, _: &Cancelled) -> Result<Provider, ProviderError> {
    // A unit test never reaches a real provider or a real key: it gives its own.
    Err(ProviderError::new("unavailable", "No picture provider in a unit test."))
}

#[cfg(not(test))]
fn app_provider(settings: &Map<String, Value>, cancelled: &Cancelled) -> Result<Provider, ProviderError> {
    #[cfg(feature = "test-fixtures")]
    if crate::test_hooks::enabled() {
        return crate::test_hooks::picture_provider(settings).map(|provider| provider.with_cancelled(Some(cancelled.clone())));
    }
    // The provider the Settings chose, built as every other provider is, with the job's stop check.
    crate::providers::make_provider(&Value::Object(settings.clone()), Some(cancelled.clone()))
}

impl ScreenSeams {
    pub(crate) fn app() -> Self {
        Self {
            tools: Arc::new(app_tools),
            provider_for: Arc::new(app_provider),
            limits: PictureLimits::default(),
            temp_parent: record_of::temp_parent(),
            cancel_poll: Duration::from_millis(1000),
            #[cfg(test)]
            ai: None,
        }
    }
}

/// What the worker does next.
pub(super) enum ScreenStep {
    /// The job waits for the owner's answer on the cost card; the worker releases it.
    Wait,
    /// The pipeline runs with this source (the captions, and the screen track when the step made one). `end`
    /// is the reason code when the step ended without screen content. `frames` are the frames of accepted
    /// readings (held), and the way to cut them again when none is held.
    Go { source: Value, end: Option<String>, frames: Frames },
}

/// The video of a job that the step applies to: a YouTube job whose source is the captions of its own video.
/// Anything else (an import, an audio import, a source without a video id) never starts the step.
fn applies_to(input: &Value, source: &Value) -> Option<String> {
    if input.get("kind").and_then(Value::as_str) != Some("youtube") {
        return None;
    }
    let video_id = input.get("video_id").and_then(Value::as_str).filter(|id| crate::source_card::is_video_id(id))?;
    (source.get("video_id").and_then(Value::as_str) == Some(video_id)).then(|| video_id.to_string())
}

fn go(source: Value, record: &Record, frames: Frames) -> ScreenStep {
    // `end` is the reason the step gave, or, for a reading that the subscription tool cut short after it had read
    // something, the code of that stop: the piece then says that its screen content is incomplete.
    let end = record.reason.clone().or_else(|| record.cut_short().map(str::to_string));
    ScreenStep::Go { source: record_of::with_track(&source, record.track()), end, frames }
}

/// The step ended on request: the owner cancelled the job, the app is closing, or another worker took it.
struct Stopped;

enum Outcome {
    Wait,
    /// The setting went off while the step ran: nothing is used and nothing is said.
    Off,
    Done(Record),
}

/// Looks every second whether the job was cancelled, and raises the flag the tools and the provider watch.
struct Watcher(tokio::task::JoinHandle<()>);

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn watch(pool: SqlitePool, job_id: String, owner: String, stop: Arc<AtomicBool>, cancel: Arc<AtomicBool>, poll: Duration) -> Watcher {
    Watcher(tokio::spawn(async move {
        loop {
            tokio::time::sleep(poll).await;
            let cancelled = match owner_state(&pool, &job_id).await {
                Some((requested, current, _)) => requested || current.as_deref() != Some(owner.as_str()),
                None => true,
            };
            if cancelled || stop.load(Ordering::SeqCst) {
                cancel.store(true, Ordering::SeqCst);
                return;
            }
        }
    }))
}

/// "1 picture", "12 pictures".
fn pictures(count: usize) -> String {
    format!("{count} {}", if count == 1 { "picture" } else { "pictures" })
}

#[derive(Default)]
struct Held {
    tools: Option<Arc<dyn ScreenTools>>,
    temp: Option<ScreenTemp>,
}

/// One run of the step. It owns what it uses, so that it can run in a task of its own: a panic in a tool or a
/// provider ends the step (and deletes the pictures as the stack unwinds), and not the worker.
struct Run {
    pool: SqlitePool,
    job_id: String,
    owner: String,
    video_id: String,
    source: Value,
    source_hash: String,
    record: Option<Record>,
    cancel: Arc<AtomicBool>,
    seams: ScreenSeams,
    /// Where the step puts the frames of accepted readings when it ends with a reading (see `hold`).
    held: Arc<std::sync::Mutex<Option<HeldFrames>>>,
}

impl Run {
    async fn save(&self, record: &Record) -> Result<(), Stopped> {
        let mut stamped = record.clone();
        stamped.job_id = self.job_id.clone();
        checkpoint(&self.pool, &self.job_id, &self.owner, record_of::CHECKPOINT, &stamped.to_value())
            .await
            .map_err(|_| Stopped)
    }

    async fn progress(&self, stage: &str, message: &str) {
        update_job(
            &self.pool,
            &self.job_id,
            &self.owner,
            &[("state", json!(stage)), ("progress", json!({"stage": stage, "message": message}))],
        )
        .await;
    }

    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn tools(&self, held: &mut Held) -> Result<Arc<dyn ScreenTools>, FetchError> {
        if held.tools.is_none() {
            held.tools = Some((self.seams.tools)()?);
        }
        Ok(held.tools.clone().expect("tools were just set"))
    }

    fn temp<'a>(&self, held: &'a mut Held) -> Result<&'a ScreenTemp, FetchError> {
        if held.temp.is_none() {
            record_of::sweep_stale(&self.seams.temp_parent, STALE_AFTER);
            held.temp = Some(ScreenTemp::create(&self.seams.temp_parent)?);
        }
        Ok(held.temp.as_ref().expect("the folder was just made"))
    }

    /// The step ended for this reason before it chose a frame.
    async fn ended(&self, reason: &str, duration: f64, share: f64) -> Result<Outcome, Stopped> {
        let mut record = Record::ended(&self.video_id, &self.source_hash, reason);
        (record.duration, record.slide_like_share) = (duration, share);
        self.save(&record).await?;
        Ok(Outcome::Done(record))
    }

    /// The storyboard look and the choice of moments. After it the plan is saved, so that the storyboard is
    /// looked at once for the job.
    async fn plan(&self, held: &mut Held) -> Result<Result<Record, Outcome>, Stopped> {
        self.progress("selecting_visuals", "Looking at the video's pictures.").await;
        let tools = match self.tools(held) {
            Ok(tools) => tools,
            Err(error) => return Ok(Err(self.ended(error.code(), 0.0, 0.0).await?)),
        };
        let temp = match self.temp(held) {
            Ok(temp) => temp,
            Err(error) => return Ok(Err(self.ended(error.code(), 0.0, 0.0).await?)),
        };
        let look = match tools.look(&self.video_id, temp, &self.cancel).await {
            Ok(look) => look,
            Err(FetchError::Cancelled) => return Err(Stopped),
            Err(error) => return Ok(Err(self.ended(error.code(), 0.0, 0.0).await?)),
        };
        let duration = look.storyboard.duration;
        let targeting = crate::storyboard::target(&look.tiles, &self.source, duration);
        match record_of::moments_of(&targeting) {
            Err(reason) => Ok(Err(self.ended(reason, duration, targeting.slide_like_share).await?)),
            Ok(seconds) => {
                let record = Record::plan(&self.video_id, &self.source_hash, duration, targeting.slide_like_share, &seconds);
                self.save(&record).await?;
                Ok(Ok(record))
            }
        }
    }

    async fn execute(self) -> Result<Outcome, Stopped> {
        let mut held = Held::default();
        let mut record = match self.record.clone() {
            Some(mut record) => {
                // A frame found "sending" belongs to a step that was cut short: it may have been sent.
                if record.close_interrupted() > 0 {
                    self.save(&record).await?;
                }
                record
            }
            None => match self.plan(&mut held).await? {
                Ok(record) => record,
                Err(outcome) => return Ok(outcome),
            },
        };

        let mut wanted: Vec<(String, f64)> = record.pending().iter().map(|frame| (frame.id.clone(), frame.second)).collect();
        if wanted.is_empty() {
            record.finish();
            self.save(&record).await?;
            return Ok(Outcome::Done(record));
        }
        if self.stopped() {
            return Err(Stopped);
        }

        // Ask BEFORE any frame is fetched. The gate of `read_frames_for_job` runs here for the number of
        // frames of the plan, without a frame file: with a card the job waits now (nothing was fetched, and
        // the card names the number that will be sent); a refusal, a provider that is gone or cannot read
        // pictures, or a setting that went off end the step with nothing fetched. `read_frames_for_job` runs
        // the same gate again below, as the last guard before a send.
        let cancelled: Cancelled = {
            let flag = self.cancel.clone();
            Arc::new(move || flag.load(Ordering::SeqCst))
        };
        let provider_for = {
            let make = self.seams.provider_for.clone();
            move |settings: &Map<String, Value>| make(settings, &cancelled)
        };
        let cleared = screen_read::clear_to_send(
            &self.pool,
            &self.job_id,
            Some(&self.owner),
            wanted.len(),
            Some(record.duration),
            provider_for.clone(),
            &screen_read::stderr_log,
        )
        .await;
        match cleared {
            Clearance::Send { frames } => wanted.truncate(frames),
            Clearance::Stop(JobReading::WaitingForApproval) => return Ok(Outcome::Wait),
            Clearance::Stop(JobReading::Off) => return Ok(Outcome::Off),
            Clearance::Stop(JobReading::NotUsed { status, .. }) => {
                record.end(&status);
                self.save(&record).await?;
                return Ok(Outcome::Done(record));
            }
            Clearance::Stop(JobReading::Declined { .. }) => {
                record.end(record_of::DECLINED);
                self.save(&record).await?;
                return Ok(Outcome::Done(record));
            }
            Clearance::Stop(JobReading::Done(_)) => {
                record.finish();
                self.save(&record).await?;
                return Ok(Outcome::Done(record));
            }
        }
        if self.stopped() {
            return Err(Stopped);
        }

        // Fetch the frames that are still to be read: once, after the yes (or at once with the remembered tick).
        self.progress("selecting_visuals", &format!("Getting {} of the video.", pictures(wanted.len()))).await;
        let tools = match self.tools(&mut held) {
            Ok(tools) => tools,
            Err(error) => {
                record.end(error.code());
                self.save(&record).await?;
                return Ok(Outcome::Done(record));
            }
        };
        let temp = match self.temp(&mut held) {
            Ok(temp) => temp,
            Err(error) => {
                record.end(error.code());
                self.save(&record).await?;
                return Ok(Outcome::Done(record));
            }
        };
        let seconds: Vec<f64> = wanted.iter().map(|(_, second)| *second).collect();
        let fetched = match tools.frames(&self.video_id, &seconds, temp, &self.cancel).await {
            Ok(fetched) => fetched,
            Err(FetchError::Cancelled) => return Err(Stopped),
            Err(error) => {
                record.end(error.code());
                self.save(&record).await?;
                return Ok(Outcome::Done(record));
            }
        };
        let mut frames: Vec<FrameInput> = Vec::new();
        for (index, (id, second)) in wanted.iter().enumerate() {
            match fetched.get(index) {
                Some(Ok(frame)) => frames.push(FrameInput { id: id.clone(), second: *second, path: frame.path.clone() }),
                Some(Err(error)) => record.fetch_failed(id, error.code()),
                None => record.fetch_failed(id, "missing"),
            }
        }
        if frames.is_empty() {
            record.finish();
            self.save(&record).await?;
            return Ok(Outcome::Done(record));
        }
        if self.stopped() {
            self.save(&record).await?;
            return Err(Stopped);
        }

        // The frames go to the reading one at a time, so that a hard stop loses at most the frame that is on its
        // way. For each frame: the ledger says "sending" BEFORE the call (if the call is cut short the frame is
        // never sent again), the gate runs again as the last guard before the send (`read_frames_for_job`), and
        // the answer is saved as soon as it arrives. Frames not yet sent stay pending, so after a stop they are
        // fetched and sent once; frames with an answer keep it.
        self.progress("selecting_visuals", &format!("Reading the text on {}.", pictures(frames.len()))).await;
        // The frames go one at a time, so the count of failures in a row of a subscription tool is kept here, across
        // the calls (`screen_read::Reliability`).
        let subscription = screen_read::subscription_chosen(&crate::load_settings(Some(&self.pool)).await);
        let mut reliability = screen_read::Reliability::default();
        for (index, frame) in frames.iter().enumerate() {
            if self.stopped() {
                self.save(&record).await?;
                return Err(Stopped);
            }
            let ids = vec![frame.id.clone()];
            record.sending(&ids);
            self.save(&record).await?;
            let reading = screen_read::read_frames_of_a_run(
                &self.pool,
                &self.job_id,
                Some(&self.owner),
                std::slice::from_ref(frame),
                frames.len() - index,
                Some(record.duration),
                &self.seams.limits,
                provider_for.clone(),
                &screen_read::stderr_log,
            )
            .await;
            match reading {
                JobReading::WaitingForApproval => {
                    record.nothing_sent(&ids);
                    self.save(&record).await?;
                    return Ok(Outcome::Wait);
                }
                JobReading::Off => {
                    record.nothing_sent(&ids);
                    self.save(&record).await?;
                    return Ok(Outcome::Off);
                }
                JobReading::NotUsed { status, .. } => {
                    record.nothing_sent(&ids);
                    record.end(&status);
                    self.save(&record).await?;
                    return Ok(Outcome::Done(record));
                }
                JobReading::Declined { .. } => {
                    record.nothing_sent(&ids);
                    record.end(record_of::DECLINED);
                    self.save(&record).await?;
                    return Ok(Outcome::Done(record));
                }
                JobReading::Done(reading) => {
                    let reached_the_provider = reading.accounting.frames_sent > 0;
                    let cancelled = reading.rejections.iter().any(|item| item.code == "cancelled");
                    if cancelled && !reached_the_provider {
                        // The stop came before the frame was handed to the network: it is still to be sent.
                        record.nothing_sent(&ids);
                    } else {
                        record.apply_reading(&ids, &reading);
                    }
                    // The third failure of the tool in a row ends the reading at this frame, which says so.
                    let failure = reading.rejections.first().map(|item| item.code.as_str());
                    let unreliable = reached_the_provider && reliability.ends_the_reading(subscription, failure);
                    if unreliable {
                        record.mark_unreliable(&frame.id);
                    }
                    self.save(&record).await?;
                    if unreliable {
                        break;
                    }
                    // A provider error that would fail every frame (a bad key, a spent quota) ends the reading.
                    if reading.rejections.iter().any(|item| screen_read::stops_the_batch(&item.code)) {
                        break;
                    }
                }
            }
        }
        // The folder of the frames goes on only with a reading that ends well; every other path drops it.
        let temp = held.temp.take();
        if self.stopped() {
            // What was read is kept and what was not sent stays to be sent; the job stops.
            self.save(&record).await?;
            return Err(Stopped);
        }
        record.finish();
        self.save(&record).await?;
        self.hold(temp, &record, &frames);
        Ok(Outcome::Done(record))
    }

    /// Keeps the frames of the accepted readings for the pipeline, and deletes every other file of the folder
    /// at once (the storyboard sheet, and the frames that gave no reading).
    fn hold(&self, temp: Option<ScreenTemp>, record: &Record, frames: &[FrameInput]) {
        let Some(temp) = temp else { return };
        let accepted: std::collections::BTreeMap<String, std::path::PathBuf> = frames
            .iter()
            .filter(|frame| record.frames.iter().any(|planned| planned.id == frame.id && planned.state == FrameState::Accepted))
            .map(|frame| (frame.id.clone(), frame.path.clone()))
            .collect();
        let held = HeldFrames::new(temp, accepted);
        if let Ok(mut slot) = self.held.lock() {
            *slot = Some(held);
        }
    }
}

impl Worker {
    /// The screen step. See the module's text. `source` is the captions of the job; the returned source holds
    /// the screen track too when the step made one.
    pub(super) async fn screen_step(&self, pool: &SqlitePool, job_id: &str, input: &Value, source: Value) -> Result<ScreenStep, Failure> {
        let Some(video_id) = applies_to(input, &source) else {
            return Ok(ScreenStep::Go { source, end: None, frames: Frames::default() });
        };
        let settings = crate::load_settings(Some(pool)).await;
        if screen_read::picture_settings(&settings).provider.is_none() {
            return Ok(ScreenStep::Go { source, end: None, frames: Frames::default() });
        }
        // How to cut a frame again, for a job that holds none: a retry, or a new job that reuses paid readings.
        let fetch = Fetch { tools: self.screen.tools.clone(), video_id: video_id.clone(), temp_parent: self.screen.temp_parent.clone() };
        let source_hash = record_of::caption_hash(&source);
        let record = crate::load_checkpoint_value(pool, job_id, record_of::CHECKPOINT)
            .await
            .as_ref()
            .and_then(Record::from_value)
            .filter(|record| record.is_for(&video_id, &source_hash) && record.usable_by(job_id));
        // The step is over for this job (it made a track, or it ended with a reason): the same again.
        if let Some(record) = record.as_ref().filter(|record| record.done) {
            return Ok(go(source, record, Frames { held: None, fetch: Some(fetch) }));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let held: Arc<std::sync::Mutex<Option<HeldFrames>>> = Arc::default();
        let watcher = watch(pool.clone(), job_id.to_string(), self.owner.clone(), self.stop.clone(), cancel.clone(), self.screen.cancel_poll);
        let run = Run {
            pool: pool.clone(),
            job_id: job_id.to_string(),
            owner: self.owner.clone(),
            video_id: video_id.clone(),
            source: source.clone(),
            source_hash: source_hash.clone(),
            record,
            cancel,
            seams: self.screen.clone(),
            held: held.clone(),
        };
        let joined = tokio::spawn(run.execute()).await;
        drop(watcher);
        // Only a step that ended with a reading hands its frames on; every other path drops them here.
        let held = held.lock().ok().and_then(|mut slot| slot.take());
        match joined {
            Ok(Ok(Outcome::Done(record))) => Ok(go(source, &record, Frames { held, fetch: Some(fetch) })),
            Ok(Ok(Outcome::Off)) => Ok(ScreenStep::Go { source, end: None, frames: Frames::default() }),
            Ok(Ok(Outcome::Wait)) => {
                if self.is_cancelled(pool, job_id).await {
                    Err(Failure::cancelled())
                } else {
                    Ok(ScreenStep::Wait)
                }
            }
            Ok(Err(Stopped)) => Err(Failure::cancelled()),
            // A panic in a tool or a provider: the step ends, its pictures went with the stack, the job goes on.
            Err(_) => {
                let mut record = crate::load_checkpoint_value(pool, job_id, record_of::CHECKPOINT)
                    .await
                    .as_ref()
                    .and_then(Record::from_value)
                    .filter(|record| record.is_for(&video_id, &source_hash) && record.usable_by(job_id))
                    .unwrap_or_else(|| Record::ended(&video_id, &source_hash, record_of::INTERNAL));
                record.close_interrupted();
                record.end(record_of::INTERNAL);
                record.job_id = job_id.to_string();
                let _ = checkpoint(pool, job_id, &self.owner, record_of::CHECKPOINT, &record.to_value()).await;
                if self.is_cancelled(pool, job_id).await {
                    return Err(Failure::cancelled());
                }
                Ok(go(source, &record, Frames { held: None, fetch: Some(fetch) }))
            }
        }
    }
}
