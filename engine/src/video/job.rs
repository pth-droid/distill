//! The video job in the worker (task T3): what a video is made of, step by step, and what is saved of it.
//!
//! The order is the order of cost. What can fail without cost comes first (the piece, the browser, FFmpeg, the key and the
//! yes for the voice), then the script, which is an AI request, then the clips, which are paid for one by one, and then the
//! sound, the drawing and the file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use sqlx::SqlitePool;

use super::script::ScriptError;
use super::music::{self, Chosen};
use super::sound::{Music, Placed};
use super::voice::{self, Ask, Clip, Reading, Service};
use super::{map, script, timing, VideoError};
use crate::providers::{Cancelled, Provider, ProviderError};

mod files;
mod steps;

pub(crate) use files::{forget, piece_folder, records, remove_folder, saved_script, videos, Saved};
#[cfg(any(test, feature = "test-fixtures"))]
pub(crate) use steps::Step;
pub(crate) use steps::{StepSet, Steps};

/// The `kind` in the input of a video job.
pub(crate) const KIND: &str = "video";
pub(crate) const FORMATS: [&str; 2] = ["upright", "wide"];

/// How often the number of drawn frames is written down.
const PROGRESS_PAUSE: Duration = Duration::from_millis(700);

/// What a step says while it works: its name (`progress.step`), the words, and more fields of the progress.
pub(crate) type Say<'a> = &'a (dyn Fn(&'static str, &str, Value) + Send + Sync);

/// What the worker gives the job. `E` is the worker's own failure.
pub(crate) struct Job<'a, E> {
    pub pool: &'a SqlitePool,
    pub storage: &'a Path,
    pub input: &'a Value,
    /// The folder of this job. Everything unfinished stays in it.
    pub work: &'a Path,
    pub steps: &'a dyn Steps,
    pub cancelled: &'a Cancelled,
    pub say: Say<'a>,
    /// The text AI of the job. It is asked for only when a script has to be written.
    pub provider: &'a (dyn Fn() -> Result<Provider, E> + Send + Sync),
}

/// Makes the video of a finished piece and saves it with the piece.
pub(crate) async fn run<E: From<VideoError> + From<ProviderError>>(job: &Job<'_, E>) -> Result<(), E> {
    let id = job.input["generation_id"].as_str().unwrap_or_default();
    let generation = crate::generation_record(job.pool, id).await.map_err(|_| deleted())?;
    let folder = piece_folder(job.storage, &generation).ok_or_else(deleted)?;
    if files::end_save(&folder, job.work) {
        return Ok(());
    }
    files::clear(job.work);
    let made = job.make(&generation, &folder).await;
    if made.is_err() {
        files::forget(job.work);
    } else {
        files::clear(job.work);
    }
    if job.piece_is_gone(id).await {
        files::forget_piece(&folder);
    }
    made
}

impl<E: From<VideoError> + From<ProviderError>> Job<'_, E> {
    fn check_cancelled(&self) -> Result<(), VideoError> {
        if (self.cancelled)() { Err(VideoError::cancelled()) } else { Ok(()) }
    }

    async fn piece_is_gone(&self, id: &str) -> bool {
        matches!(crate::generation_record(self.pool, id).await, Err(axum::http::StatusCode::NOT_FOUND))
    }

    async fn make(&self, generation: &Value, folder: &Path) -> Result<(), E> {
        let format = self.input["format"].as_str().filter(|format| FORMATS.contains(format)).ok_or_else(|| lost("This video job cannot be read."))?;
        (self.say)("script", "Getting ready", Value::Null);
        let (source, knowledge) = records(folder)?;
        // The music first: a file that is gone is found before anything costs. What `auto` means is known only when
        // there is a script.
        let asked = self.input["music"].as_str();
        let named = asked.filter(|id| *id != music::AUTO).map(music::chosen).transpose()?;
        let settings = crate::load_settings(Some(self.pool)).await;
        let browser = self.steps.browser()?;
        self.steps.ffmpeg(&|words| (self.say)("script", &words, Value::Null), self.cancelled).await?;

        let mut script = self.script(folder, generation, &source, &knowledge, &settings).await?;
        script::name_piece(map::catalogue(), &mut script, &source, generation["title"].as_str().unwrap_or_default());
        let music = if asked == Some(music::AUTO) {
            let mood = script["mood"].as_str().unwrap_or_default();
            Some(music::auto(mood, generation["id"].as_str().unwrap_or_default())?)
        } else {
            named
        };
        if let Some(credit) = music.as_ref().and_then(|music| music.credit) {
            script::credit_music(&mut script, credit.short);
        }
        self.check_cancelled()?;

        let clips = if self.voice() { self.clips(folder, &script, &settings).await? } else { BTreeMap::new() };
        let seconds = clips.iter().map(|(scene, clip)| (scene.clone(), clip.seconds)).collect();
        let timeline = timing::timeline(map::catalogue(), &script, &seconds);
        let fps = timeline["fps"].as_f64().unwrap_or(30.0);
        let (look, colours) = look(self.pool, self.storage, generation, &settings).await;
        let show = self.steps.show(&script, &timeline, format, &look, &colours);
        let frames = timeline["frames"].as_u64().unwrap_or(0);
        let sound = if clips.is_empty() && music.is_none() {
            None
        } else {
            Some(self.sound(&clips, music.as_ref(), &timeline, frames as f64 / fps).await?)
        };
        self.check_cancelled()?;
        let said = Mutex::new(None::<Instant>);
        let drawn = |done: u64| {
            let mut said = said.lock().unwrap();
            if said.is_none_or(|at| at.elapsed() >= PROGRESS_PAUSE) {
                *said = Some(Instant::now());
                (self.say)("draw", "Drawing", json!({"frames": done, "of": frames}));
            }
        };
        (self.say)("draw", "Drawing", json!({"frames": 0, "of": frames}));
        let pictures = self.work.join(files::PICTURES);
        let report = self.steps.draw(&show, &browser, &pictures, self.cancelled, &drawn).await?;
        if report.frames != frames {
            Err(VideoError::new("drawing_wrong_length", "The drawing has the wrong number of pictures, so no video was saved. Try again."))?;
        }
        (self.say)("save", "Saving", Value::Null);
        let video = self.work.join(files::name(format));
        self.steps.mux(&pictures, sound.as_deref(), frames, &video, self.cancelled).await?;
        let mut entry = json!({
            "voice": !clips.is_empty(), "seconds": frames as f64 / fps,
            "bytes": files::size(&video).ok_or_else(files::storage)?, "made_at": crate::utcnow(), "look": look,
        });
        if let Some(music) = &music {
            entry["music"] = music.saved();
        }
        self.check_cancelled()?;
        if self.piece_is_gone(generation["id"].as_str().unwrap_or_default()).await {
            Err(deleted())?;
        }
        files::save(folder, self.work, format, &entry)?;
        Ok(())
    }

    fn voice(&self) -> bool {
        self.input["voice"] == true
    }

    /// The voice service that the yes named. It comes from the job and never from the settings, which can have changed.
    fn service(&self) -> Result<Service, VideoError> {
        Service::of_job(self.input).ok_or_else(|| lost("This video job cannot be read."))
    }

    /// The clips of the script. They are saved with the piece at once, because they are paid for.
    async fn clips(&self, folder: &Path, script: &Value, settings: &Map<String, Value>) -> Result<BTreeMap<String, Clip>, VideoError> {
        let service = self.service()?;
        (self.say)("voice", "Reading aloud", Value::Null);
        let reading = Reading {
            piece: folder,
            script,
            paid_use: voice::paid_use(service, self.input["voice_approved"] == true, standing_yes(settings)),
            ask: self.input["press"].as_str().map_or(Ask::ByTheApp, |press| Ask::TryAgain { press }),
            cancelled: Some(self.cancelled.clone()),
        };
        voice::clips(&self.steps.voice(service), &reading).await
    }

    /// The sound track: each clip at the start of its scene, and the music behind them.
    async fn sound(
        &self, clips: &BTreeMap<String, Clip>, music: Option<&Chosen>, timeline: &Value, seconds: f64,
    ) -> Result<PathBuf, VideoError> {
        let fps = timeline["fps"].as_f64().unwrap_or(30.0);
        let (placed, speech): (Vec<Placed>, Vec<(f64, f64)>) = timeline["scenes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|scene| {
                let clip = clips.get(scene["id"].as_str()?)?;
                let start = scene["start"].as_f64()? / fps;
                Some((Placed { path: clip.path.clone(), start }, (start, start + clip.seconds)))
            })
            .unzip();
        let music = match music {
            Some(music) => {
                let (path, reader) = music.file(self.work)?;
                Some(Music { path, reader, speech })
            }
            None => None,
        };
        let track = self.work.join(files::SOUND);
        self.steps.sound(&placed, music.as_ref(), seconds, &track, self.cancelled).await?;
        Ok(track)
    }

    /// The script of the piece: the saved one, or a new one when there is none or when a person asked for a new one.
    async fn script(&self, folder: &Path, generation: &Value, source: &Value, knowledge: &Value, settings: &Map<String, Value>) -> Result<Value, E> {
        let rewrite = self.input["rewrite"] == true && !files::replaced(self.work);
        match saved_script(folder, knowledge) {
            Saved::Good(script) if !rewrite => return Ok(script),
            Saved::Outdated if !rewrite => return Err(script_outdated().into()),
            _ => {}
        }
        // A new script has no clips yet, so the voice must be able to follow. With a saved script the clips say what is
        // missing, before they ask for any (`voice::clips`).
        if self.voice() {
            let service = self.service()?;
            voice_ready(self.steps, service)?;
            voice_allowed(service, settings, self.input["voice_approved"] == true)?;
        }
        if let Some(script) = files::new_script(self.work, knowledge).filter(|_| rewrite) {
            files::replace_script(folder, self.work, &script)?;
            return Ok(script);
        }
        (self.say)("script", "Writing the script", Value::Null);
        let provider = (self.provider)()?;
        let title = generation["title"].as_str().unwrap_or_default();
        let script = script::write(&provider, map::catalogue(), knowledge, source, title, Some(self.cancelled), self.work)
            .await
            .map_err(|error| match error {
                ScriptError::Provider(error) => E::from(error),
                ScriptError::Video(error) => E::from(error),
            })?;
        if rewrite {
            files::keep_new_script(self.work, &script)?;
            self.check_cancelled()?;
            files::replace_script(folder, self.work, &script)?;
        } else {
            files::save_script(folder, &script)?;
        }
        Ok(script)
    }
}

/// The standing setting for paid AI. It is read when the request comes and again when the job runs.
fn standing_yes(settings: &Map<String, Value>) -> bool {
    settings.get("allow_paid_llm").and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn voice_ready(steps: &dyn Steps, service: Service) -> Result<(), VideoError> {
    if steps.voice_ready(service) {
        return Ok(());
    }
    Err(VideoError::new("voice_not_set_up", format!("No key for the voice service is saved. Set it up in {}, or turn the voice off.", service.key_place())))
}

/// `yes` is the yes that a person gave for this video and this service.
pub(crate) fn voice_allowed(service: Service, settings: &Map<String, Value>, yes: bool) -> Result<(), VideoError> {
    if yes || standing_yes(settings) {
        return Ok(());
    }
    let service = service.name();
    Err(VideoError::new("paid_approval", format!("{service} reads the words aloud and can charge for it. Approve this use, or turn the voice off.")))
}

/// The words and the code for a saved script that is not used (`Saved::Outdated`).
pub(crate) fn script_outdated() -> VideoError {
    VideoError::new("script_refused", "The saved script no longer fits this piece. Choose \"Write a new script\" to go on.")
}

fn lost(message: &str) -> VideoError {
    VideoError::new("storage", message)
}

fn deleted() -> VideoError {
    lost("This piece was deleted, so no video was made.")
}

/// The look of the video and the colours that the person changed in it: a deck's own look, or for a page the look of the
/// settings (spec section 5 point 12).
async fn look(pool: &SqlitePool, storage: &Path, generation: &Value, settings: &Map<String, Value>) -> (String, Value) {
    let deck = generation["metadata"]["output_format"] == "lecture";
    let chosen = settings.get("slide_theme").and_then(Value::as_str).unwrap_or_default().to_string();
    let look = match crate::share::deck_path(storage, generation) {
        Ok(page) if deck => crate::share::deck_look(generation, &page),
        _ => chosen,
    };
    let look = if crate::renderer::SLIDE_THEMES.contains(&look.as_str()) { look } else { "forest".to_string() };
    let changes = crate::look_rows(Some(pool)).await;
    let colours = changes.get(&look).and_then(|changes| changes.get("light")).filter(|light| light.is_object());
    let colours = colours.cloned().unwrap_or_else(|| json!({}));
    (look, colours)
}
