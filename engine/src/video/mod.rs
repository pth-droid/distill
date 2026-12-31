//! The summary video of a finished piece (change summary-video).
//!
//! The way of one video: `script` (AI text, checked), `timing` (scene times), `voice` (clips), `draw` (a headless
//! browser draws and encodes the pictures), `sound` (the sound track), `job` (the steps in the worker) and `routes`
//! (the app's API). `map` is the selection map that all of them read. The contracts between these files are in
//! `docs/changes/summary-video-plan.md`, section 3.

pub mod draw;
pub mod job;
pub mod kit;
pub mod map;
pub mod music;
pub mod routes;
pub mod script;
pub mod sound;
pub mod timing;
pub mod voice;

/// Why a step of the video job ended. `code` is one of the fixed list in the plan, section 3.6; `message` is written
/// by the app for the person and never holds a key, an address or words of an outside service.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoError {
    pub code: &'static str,
    pub message: String,
    /// What a person who helps needs beside the message: names and numbers only, under the same rule as the message.
    pub details: Option<serde_json::Value>,
}

impl VideoError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), details: None }
    }

    pub fn cancelled() -> Self {
        Self::new("cancelled", "The video was cancelled.")
    }
}
