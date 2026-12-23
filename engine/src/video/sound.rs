//! The sound track of a video (task T6). The signature is the contract with the video job (T3); the body is not built
//! yet.
#![allow(dead_code, unused_variables)]

use std::path::{Path, PathBuf};

use super::VideoError;
use crate::providers::Cancelled;

/// A clip and the second of the video at which it starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub path: PathBuf,
    pub start: f64,
}

/// Writes one AAC track (`.m4a`) of `seconds` that holds every clip at its start, at the loudness of the spec.
pub async fn track(clips: &[Placed], seconds: f64, out: &Path, cancelled: Option<&Cancelled>) -> Result<(), VideoError> {
    Err(VideoError::new("sound_bad", "The sound track is not built yet."))
}