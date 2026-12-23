//! The drawing: a headless browser draws the show and encodes it, and FFmpeg puts it into an MP4 (task T2). The
//! signatures are the contract with the video job (T3); the bodies are not built yet.
#![allow(dead_code, unused_variables)]

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::VideoError;
use crate::providers::Cancelled;

/// A browser of this computer that can draw a video, as far as its version says.
#[derive(Debug, Clone, PartialEq)]
pub struct Browser {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DrawReport {
    pub frames: u64,
    pub seconds: f64,
}

fn not_built() -> VideoError {
    VideoError::new("drawing_stopped", "The drawing is not built yet.")
}

/// The first browser that is new enough; otherwise `browser_missing` or `browser_old`.
pub fn browser() -> Result<Browser, VideoError> {
    Err(not_built())
}

/// What the stage draws (plan, section 3.4). `colours` are the colours of the piece's own look, or an empty object.
pub fn show(map: &Value, script: &Value, timeline: &Value, format: &str, look: &str, colours: &Value) -> Value {
    Value::Null
}

/// Draws the show into a raw H.264 file. `progress` gets the number of frames that are done.
pub async fn draw(
    show: &Value, browser: &Browser, out: &Path, cancelled: Option<&Cancelled>, progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<DrawReport, VideoError> {
    Err(not_built())
}

/// Puts the pictures and the sound track, if any, into an MP4, and checks its frames, length and size.
pub async fn mux(h264: &Path, sound: Option<&Path>, frames: u64, out: &Path, cancelled: Option<&Cancelled>) -> Result<(), VideoError> {
    Err(not_built())
}