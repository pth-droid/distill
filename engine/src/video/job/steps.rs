//! What the video job takes from the outside: the browser, FFmpeg, the voice, the drawing and the sound. The app has one
//! set (`AppSteps`). Tests, and the browser-test server when a test asks for it, put a stand-in in its place
//! (`test_video`).

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::Value;

use crate::providers::Cancelled;
use crate::video::draw::{self, Browser, DrawReport};
use crate::video::sound::{self, Music, Placed};
use crate::video::voice::{Service, VoiceService};
use crate::video::{map, VideoError};

pub(crate) type Step<'a, T> = Pin<Box<dyn Future<Output = Result<T, VideoError>> + Send + 'a>>;

pub(crate) trait Steps: Send + Sync {
    /// The browser that can draw, as far as its version says. The routes ask it too.
    fn browser(&self) -> Result<Browser, VideoError>;
    /// FFmpeg is there, or is installed now. `say` gets the words about the download.
    fn ffmpeg<'a>(&'a self, say: &'a (dyn Fn(String) + Send + Sync), cancelled: &'a Cancelled) -> Step<'a, ()>;
    /// A key for this voice service is saved.
    fn voice_ready(&self, service: Service) -> bool;
    fn voice(&self, service: Service) -> VoiceService;
    fn show(&self, script: &Value, timeline: &Value, format: &str, look: &str, colours: &Value) -> Value;
    fn sound<'a>(
        &'a self, clips: &'a [Placed], music: Option<&'a Music>, seconds: f64, out: &'a Path, cancelled: &'a Cancelled,
    ) -> Step<'a, ()>;
    fn draw<'a>(
        &'a self, show: &'a Value, browser: &'a Browser, out: &'a Path, cancelled: &'a Cancelled, progress: &'a (dyn Fn(u64) + Send + Sync),
    ) -> Step<'a, DrawReport>;
    fn mux<'a>(&'a self, h264: &'a Path, sound: Option<&'a Path>, frames: u64, out: &'a Path, cancelled: &'a Cancelled) -> Step<'a, ()>;
}

/// The set that the app works with, a part of its state.
#[derive(Clone)]
pub(crate) struct StepSet(Arc<dyn Steps>);

impl Default for StepSet {
    fn default() -> Self {
        Self(Arc::new(AppSteps))
    }
}

impl StepSet {
    #[cfg(test)]
    pub(crate) fn of(steps: Arc<dyn Steps>) -> Self {
        Self(steps)
    }

    pub(crate) fn get(&self) -> Arc<dyn Steps> {
        #[cfg(feature = "test-fixtures")]
        if let Some(stand_in) = crate::test_video::of_the_app() {
            return stand_in;
        }
        self.0.clone()
    }
}

struct AppSteps;

impl Steps for AppSteps {
    fn browser(&self) -> Result<Browser, VideoError> {
        draw::browser()
    }

    fn ffmpeg<'a>(&'a self, say: &'a (dyn Fn(String) + Send + Sync), cancelled: &'a Cancelled) -> Step<'a, ()> {
        Box::pin(async move {
            crate::ffmpeg::ensure(say, || cancelled()).await.map_err(|error| {
                // Its codes are not handed on: the worker would try `temporary` again by itself.
                if error.cancelled() { VideoError::cancelled() } else { VideoError::new("ffmpeg_missing", error.message) }
            })
        })
    }

    fn voice_ready(&self, service: Service) -> bool {
        service.ready()
    }

    fn voice(&self, service: Service) -> VoiceService {
        VoiceService::for_app(service)
    }

    fn show(&self, script: &Value, timeline: &Value, format: &str, look: &str, colours: &Value) -> Value {
        draw::show(map::catalogue(), script, timeline, format, look, colours)
    }

    fn sound<'a>(
        &'a self, clips: &'a [Placed], music: Option<&'a Music>, seconds: f64, out: &'a Path, cancelled: &'a Cancelled,
    ) -> Step<'a, ()> {
        Box::pin(sound::track(clips, music, seconds, out, Some(cancelled)))
    }

    fn draw<'a>(
        &'a self, show: &'a Value, browser: &'a Browser, out: &'a Path, cancelled: &'a Cancelled, progress: &'a (dyn Fn(u64) + Send + Sync),
    ) -> Step<'a, DrawReport> {
        Box::pin(draw::draw(show, browser, out, Some(cancelled), progress))
    }

    fn mux<'a>(&'a self, h264: &'a Path, sound: Option<&'a Path>, frames: u64, out: &'a Path, cancelled: &'a Cancelled) -> Step<'a, ()> {
        Box::pin(draw::mux(h264, sound, frames, out, Some(cancelled)))
    }
}
