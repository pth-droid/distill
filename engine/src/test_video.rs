//! A stand-in for the drawing of a summary video (change summary-video, task T3): a browser, FFmpeg, the drawing and the
//! sound that start no program and write small files. It notes each step, and fails or waits when a test asks for it. It
//! exists only in test builds.
//!
//! A cargo test gives its own to the app's state (`StepSet::of`). The browser tests turn on the one of the app with
//! `POST /api/_test/video` (`steer`); until then the app draws for real.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

use crate::providers::Cancelled;
use crate::video::draw::{Browser, DrawReport};
use crate::video::job::{Step, Steps};
use crate::video::sound::{Music, Placed};
use crate::video::voice::{Service, VoiceService};
use crate::video::VideoError;

/// What a step does.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Act {
    #[default]
    Work,
    Fail(&'static str),
    /// The drawing gives one picture too few, and says so in its count.
    #[cfg(test)]
    Short,
    /// Goes on when the test changes it, and ends when the job is cancelled.
    Wait,
}

#[derive(Default)]
struct State {
    browser: Act,
    ffmpeg: Act,
    sound: Act,
    draw: Act,
    mux: Act,
    /// The bytes of the "video". Without them, a line of text that names the format.
    file: Option<Vec<u8>>,
    seen: Vec<String>,
    shows: Vec<Value>,
}

#[derive(Default)]
pub struct VideoStandIn {
    state: Mutex<State>,
    /// A cargo test: the address of its own voice stand-in, the key, and the service that has it (none: both).
    #[cfg(test)]
    voice: Option<(String, Option<String>, Option<Service>)>,
}

#[cfg_attr(not(test), allow(dead_code))]
impl VideoStandIn {
    #[cfg(test)]
    pub fn new(voice: &str, key: Option<&str>) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self { state: Mutex::default(), voice: Some((voice.into(), key.map(str::to_string), None)) })
    }

    /// Only this service has a key.
    #[cfg(test)]
    pub fn with_key_of(service: &str, voice: &str, key: &str) -> std::sync::Arc<Self> {
        let service = Service::from_id(service).expect("a voice service");
        std::sync::Arc::new(Self { state: Mutex::default(), voice: Some((voice.into(), Some(key.into()), Some(service))) })
    }

    /// Says what a step does from now on: `browser`, `ffmpeg`, `sound`, `draw` or `mux`.
    pub fn set(&self, step: &str, act: Act) {
        let mut state = self.state.lock().unwrap();
        match step {
            "browser" => state.browser = act,
            "ffmpeg" => state.ffmpeg = act,
            "sound" => state.sound = act,
            "draw" => state.draw = act,
            "mux" => state.mux = act,
            other => panic!("no step {other}"),
        }
    }

    pub fn set_file(&self, bytes: Option<Vec<u8>>) {
        self.state.lock().unwrap().file = bytes;
    }

    /// The steps that ran, in their order.
    pub fn seen(&self) -> Vec<String> {
        self.state.lock().unwrap().seen.clone()
    }

    /// What the stage got to draw.
    pub fn shows(&self) -> Vec<Value> {
        self.state.lock().unwrap().shows.clone()
    }

    fn act(&self, step: &str) -> Act {
        let state = self.state.lock().unwrap();
        match step {
            "browser" => &state.browser,
            "ffmpeg" => &state.ffmpeg,
            "sound" => &state.sound,
            "draw" => &state.draw,
            _ => &state.mux,
        }
        .clone()
    }

    fn note(&self, what: String) {
        self.state.lock().unwrap().seen.push(what);
    }

    async fn run(&self, step: &str, cancelled: &Cancelled) -> Result<(), VideoError> {
        self.note(step.to_string());
        loop {
            if cancelled() {
                return Err(VideoError::cancelled());
            }
            match self.act(step) {
                Act::Work => return Ok(()),
                #[cfg(test)]
                Act::Short => return Ok(()),
                Act::Fail(code) => return Err(failure(code)),
                Act::Wait => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        }
    }
}

fn failure(code: &'static str) -> VideoError {
    VideoError::new(code, format!("Stand-in failure: {code}."))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), VideoError> {
    std::fs::write(path, bytes).map_err(|_| failure("storage"))
}

impl Steps for VideoStandIn {
    fn browser(&self) -> Result<Browser, VideoError> {
        match self.act("browser") {
            Act::Fail(code) => Err(failure(code)),
            _ => Ok(Browser { path: PathBuf::from("stand-in-browser"), version: "159.0.0.0".into() }),
        }
    }

    fn ffmpeg<'a>(&'a self, say: &'a (dyn Fn(String) + Send + Sync), cancelled: &'a Cancelled) -> Step<'a, ()> {
        Box::pin(async move {
            say("FFmpeg is ready".into());
            self.run("ffmpeg", cancelled).await
        })
    }

    fn voice_ready(&self, service: Service) -> bool {
        #[cfg(test)]
        if let Some((_, key, only)) = &self.voice {
            return key.is_some() && only.is_none_or(|only| only == service);
        }
        service.ready()
    }

    fn voice(&self, service: Service) -> VoiceService {
        #[cfg(test)]
        if let Some((address, key, only)) = &self.voice {
            return VoiceService::at(service, address, key.as_deref().filter(|_| only.is_none_or(|only| only == service)));
        }
        VoiceService::for_app(service)
    }

    fn show(&self, script: &Value, timeline: &Value, format: &str, look: &str, colours: &Value) -> Value {
        let show = json!({"format": format, "look": look, "colours": colours, "frames": timeline["frames"], "scenes": script["scenes"], "timeline": timeline});
        self.state.lock().unwrap().shows.push(show.clone());
        show
    }

    fn sound<'a>(
        &'a self, clips: &'a [Placed], music: Option<&'a Music>, seconds: f64, out: &'a Path, cancelled: &'a Cancelled,
    ) -> Step<'a, ()> {
        Box::pin(async move {
            self.run("sound", cancelled).await?;
            let with = if music.is_some() { " and music" } else { "" };
            self.note(format!("sound of {} clips{with}, {seconds:.3} s", clips.len()));
            write(out, b"sound")
        })
    }

    fn draw<'a>(
        &'a self, show: &'a Value, _browser: &'a Browser, out: &'a Path, cancelled: &'a Cancelled, progress: &'a (dyn Fn(u64) + Send + Sync),
    ) -> Step<'a, DrawReport> {
        Box::pin(async move {
            // A part of the pictures is there from the start, so that a test sees what becomes of it.
            write(out, b"part")?;
            progress(1);
            self.run("draw", cancelled).await?;
            let frames = show["frames"].as_u64().unwrap_or(0);
            #[cfg(test)]
            let frames = if self.act("draw") == Act::Short { frames - 1 } else { frames };
            progress(frames);
            write(out, show["format"].as_str().unwrap_or_default().as_bytes())?;
            Ok(DrawReport { frames, seconds: 0.1 })
        })
    }

    fn mux<'a>(&'a self, h264: &'a Path, sound: Option<&'a Path>, frames: u64, out: &'a Path, cancelled: &'a Cancelled) -> Step<'a, ()> {
        Box::pin(async move {
            write(out, b"part")?;
            self.run("mux", cancelled).await?;
            let format = std::fs::read_to_string(h264).map_err(|_| failure("storage"))?;
            let file = self.state.lock().unwrap().file.clone();
            let voice = if sound.is_some_and(Path::is_file) { "voice" } else { "silent" };
            write(out, &file.unwrap_or_else(|| format!("stand-in video {format} {voice} {frames} frames").into_bytes()))
        })
    }
}

#[cfg(feature = "test-fixtures")]
pub use of_the_browser_tests::{of_the_app, report, steer};

#[cfg(feature = "test-fixtures")]
mod of_the_browser_tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};

    use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};

    use super::*;

    static ON: AtomicBool = AtomicBool::new(false);

    /// The codes that a step can fail with (plan, section 3.6).
    const CODES: [&str; 10] = [
        "browser_missing", "browser_old", "browser_lacks_feature", "text_does_not_fit", "drawing_stopped", "drawing_still",
        "drawing_wrong_length", "too_large", "ffmpeg_missing", "sound_bad",
    ];

    fn one() -> &'static Arc<VideoStandIn> {
        static ONE: OnceLock<Arc<VideoStandIn>> = OnceLock::new();
        ONE.get_or_init(Arc::default)
    }

    /// The stand-in, when the test switch is on and a test asked for it.
    pub fn of_the_app() -> Option<Arc<dyn Steps>> {
        (crate::test_hooks::enabled() && ON.load(Ordering::SeqCst)).then(|| one().clone() as Arc<dyn Steps>)
    }

    fn act(value: &Value) -> Option<Act> {
        match value.as_str()? {
            "ok" => Some(Act::Work),
            "wait" => Some(Act::Wait),
            code => CODES.iter().find(|known| **known == code).map(|code| Act::Fail(code)),
        }
    }

    /// `POST /api/_test/video {"on": true, "browser": "ok", "draw": "wait", "file": "<path of an MP4>"}`: turns the stand-in
    /// on or off and says what its steps do from now on. A step (`browser`, `ffmpeg`, `sound`, `draw`, `mux`) is `ok`, `wait`
    /// or the code that it fails with; a step that is not named stays as it is. `file` is what every video holds (`null`: a
    /// line of text).
    pub async fn steer(Json(body): Json<Value>) -> Response {
        if !crate::test_hooks::enabled() {
            return StatusCode::NOT_FOUND.into_response();
        }
        let Some(body) = body.as_object() else { return StatusCode::UNPROCESSABLE_ENTITY.into_response() };
        for (key, value) in body {
            let known = match key.as_str() {
                "on" => value.as_bool().map(|on| ON.store(on, Ordering::SeqCst)).is_some(),
                "file" if value.is_null() => {
                    one().set_file(None);
                    true
                }
                "file" => value.as_str().and_then(|path| std::fs::read(path).ok()).map(|bytes| one().set_file(Some(bytes))).is_some(),
                "browser" | "ffmpeg" | "sound" | "draw" | "mux" => act(value).map(|act| one().set(key, act)).is_some(),
                _ => false,
            };
            if !known {
                return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"detail": key}))).into_response();
            }
        }
        Json(json!({"on": ON.load(Ordering::SeqCst)})).into_response()
    }

    /// `GET /api/_test/video`: `{"on", "steps": [...], "shows": [...]}`, the steps that ran and what they had to draw.
    pub async fn report() -> Response {
        if !crate::test_hooks::enabled() {
            return StatusCode::NOT_FOUND.into_response();
        }
        Json(json!({"on": ON.load(Ordering::SeqCst), "steps": one().seen(), "shows": one().shows()})).into_response()
    }
}
