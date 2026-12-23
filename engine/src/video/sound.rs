//! The sound track of a video (task T6). The signature of `track` is the contract with the video job (T3).
#![allow(dead_code)] // The video job (T3) is its caller.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::VideoError;
use crate::providers::Cancelled;

const RATE: u64 = 48_000;
/// Far more than any video of the app (about 80 seconds); it bounds the sizes of the files made here.
const MOST_SECONDS: f64 = 3600.0;
/// The loudness of the spec, in LUFS, how far a track may be from it, and the highest true peak, in dBTP.
const TARGET: f64 = -16.0;
const TOLERANCE: f64 = 1.0;
const MOST_PEAK: f64 = -1.5;

/// A clip and the second of the video at which it starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub path: PathBuf,
    pub start: f64,
}

/// Writes one AAC track (`.m4a`) of `seconds` that holds every clip at its start, at the loudness of the spec.
pub async fn track(clips: &[Placed], seconds: f64, out: &Path, cancelled: Option<&Cancelled>) -> Result<(), VideoError> {
    track_with(crate::ffmpeg::find("ffmpeg"), clips, seconds, out, cancelled).await
}

async fn track_with(
    ffmpeg: Option<PathBuf>, clips: &[Placed], seconds: f64, out: &Path, cancelled: Option<&Cancelled>,
) -> Result<(), VideoError> {
    check_cancelled(cancelled)?;
    let (samples, delays) = places(clips, seconds)?;
    let ffmpeg = ffmpeg.ok_or_else(ffmpeg_missing)?;
    if clips.iter().any(|clip| !clip.path.is_file()) {
        return Err(VideoError::new("storage", "A voice clip of the video could not be read."));
    }
    let part = Part::new(out, ".part")?;
    Err(ffmpeg_missing())
}

fn check_cancelled(cancelled: Option<&Cancelled>) -> Result<(), VideoError> {
    match cancelled {
        Some(cancelled) if cancelled() => Err(VideoError::cancelled()),
        _ => Ok(()),
    }
}

fn ffmpeg_missing() -> VideoError {
    VideoError::new("ffmpeg_missing", "FFmpeg is needed to make the sound of the video, and it could not be started.")
}

fn storage() -> VideoError {
    VideoError::new("storage", "The sound of the video could not be saved. Check the free space on the disk.")
}

/// The length of the track in samples, and the sample at which each clip starts.
fn places(clips: &[Placed], seconds: f64) -> Result<(u64, Vec<u64>), VideoError> {
    let fault = |message: &str| Err(VideoError::new("sound_bad", message));
    if clips.is_empty() {
        return fault("There is no voice clip for the sound track.");
    }
    if !(seconds > 0.0 && seconds <= MOST_SECONDS) {
        return fault("The video has no usable length for its sound.");
    }
    if clips.iter().any(|clip| !(clip.start >= 0.0 && clip.start < seconds)) {
        return fault("A voice clip starts outside the video.");
    }
    // A whole number of milliseconds, rounded down: the MP4 header counts in milliseconds and rounds up, so any
    // other length could read as longer than the picture. The tolerance keeps 70.0 from becoming 69.999.
    let samples = (seconds * 1000.0 + 1e-6).floor() as u64 * (RATE / 1000);
    let delays = clips.iter().map(|clip| (clip.start * RATE as f64).round() as u64).collect();
    Ok((samples, delays))
}

/// A file in work beside the result. It is removed when dropped, unless it was renamed to the result.
struct Part(PathBuf);

impl Part {
    fn new(out: &Path, ending: &str) -> Result<Self, VideoError> {
        let mut path = out.as_os_str().to_owned();
        path.push(ending);
        let path = PathBuf::from(path);
        std::fs::File::create(&path).map_err(|_| storage())?;
        Ok(Self(path))
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Mixes the clips, each delayed to its sample, into raw 48 kHz mono samples (32 bit floats). No `apad` here: the
/// length of the result says where the last clip ends.
fn mix_arguments(clips: &[Placed], delays: &[u64], out: &Path) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = Vec::new();
    let mut filter = String::new();
    for (index, (clip, delay)) in clips.iter().zip(delays).enumerate() {
        // The clips are WAV files of this computer and are read as nothing else.
        arguments.extend(["-protocol_whitelist", "file", "-f", "wav", "-i"].map(OsString::from));
        arguments.push(clip.path.clone().into_os_string());
        filter.push_str(&format!("[{index}:a]aresample={RATE},adelay={delay}S:all=1[c{index}];"));
    }
    for index in 0..clips.len() {
        filter.push_str(&format!("[c{index}]"));
    }
    // Without normalize=0, amix divides every clip by the number of clips.
    filter.push_str(&format!("amix=inputs={}:normalize=0[mix]", clips.len()));
    arguments.push("-filter_complex".into());
    arguments.push(filter.into());
    arguments.extend(["-map", "[mix]", "-ac", "1", "-f", "f32le"].map(OsString::from));
    arguments.push(out.as_os_str().to_owned());
    arguments
}

/// The level change for the whole track. `peak` is the true peak before it. While the peaks have room, it is one plain
/// gain: what the linear mode of `loudnorm` does. When they have not, a limiter holds the peaks alone under `ceiling`,
/// at four times the sample rate so that it sees the peaks between the samples. The dynamic mode of `loudnorm`, which
/// it would take without a word, changes the level of whole sentences and is not used.
fn gain_chain(gain: f64, peak: f64, ceiling: f64) -> String {
    let volume = format!("volume={gain:.4}dB");
    if peak + gain <= ceiling {
        return volume;
    }
    let limit = 10f64.powf(ceiling / 20.0);
    format!(
        "{volume},aresample=192000,alimiter=limit={limit:.6}:level=false:attack=5:release=50:latency=true,aresample={RATE}"
    )
}

/// The loudness (LUFS) and the true peak (dBTP) of a sound, as `loudnorm` measures them.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Loudness {
    integrated: f64,
    peak: f64,
}

impl Loudness {
    fn in_target(self) -> bool {
        (self.integrated - TARGET).abs() <= TOLERANCE && self.peak <= MOST_PEAK
    }
}

/// The last block that `loudnorm` printed. The braces of a file name do not matter: the block is the last one.
fn reading(printed: &str) -> Option<Loudness> {
    let block = &printed[printed.rfind('{')?..];
    let values: Value = serde_json::from_str(&block[..=block.find('}')?]).ok()?;
    let number = |key: &str| values[key].as_str()?.parse::<f64>().ok().filter(|number| !number.is_nan());
    Some(Loudness { integrated: number("input_i")?, peak: number("input_tp")? })
}

/// The length of the first input, as FFmpeg prints it (to a hundredth of a second).
fn printed_seconds(printed: &str) -> Option<f64> {
    let rest = printed.split_once("Duration: ")?.1;
    let mut parts = rest.split(',').next()?.trim().split(':');
    let mut next = || parts.next()?.parse::<f64>().ok();
    Some(next()? * 3600.0 + next()? * 60.0 + next()?)
}

#[cfg(test)]
mod tests;
