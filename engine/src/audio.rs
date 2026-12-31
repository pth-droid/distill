//! Approved audio: download, voice-activity chunking, and the local speech models.
//!
//! The local engine has no word timestamps, so each 20–40 s speech section
//! becomes one snippet and its boundaries are the snippet timing. Online
//! providers stay the exact-timestamp option.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Map, Value};
use sha2::Digest;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

use crate::downloader;

pub const LOCAL_MODEL: &str = "qwen3-asr-1.7b-q8";
/// The id of the Q4_K_M model that Q8_0 replaced (change qwen-q8-model, D2). Approvals and saved job state that
/// carry it are refused, never reused.
const LEGACY_LOCAL_MODEL: &str = "qwen3-asr-1.7b";
const LEGACY_MODEL_FILE: &str = "Qwen3-ASR-1.7B-Q4_K_M.gguf";
const MODEL_SIZE_TEXT: &str = "2.2 GB";
const MAX_AUDIO_DURATION_SECONDS: f64 = 6.0 * 3600.0;
const MEDIA_INPUT_LIMITS: [&str; 4] = [
    "-protocol_whitelist",
    "file,pipe",
    "-format_whitelist",
    "wav,mp3,mov,ogg,matroska,webm,flac,aac",
];
const AUDIO_EXTENSIONS: [&str; 6] = ["webm", "m4a", "mp3", "ogg", "opus", "wav"];
// Qwen3-ASR-1.7B Q8_0. Size and SHA-256 are the values on the upstream file page (checked 2026-12-13).
pub(crate) const MODEL_FILE: &str = "Qwen3-ASR-1.7B-Q8_0.gguf";
pub(crate) const MODEL_SIZE: u64 = 2_185_030_624;
pub(crate) const MODEL_SHA256: &str = "9a0d81792dfea2d5f278b8a63deb3ea6e02139ce42c2301f32ea19c4f77526b7";
pub(crate) const MODEL_URL: &str =
    "https://huggingface.co/handy-computer/Qwen3-ASR-1.7B-gguf/resolve/main/Qwen3-ASR-1.7B-Q8_0.gguf";

/// A speech model that runs on this computer (change cohere-speech). Each is downloaded only when it is needed, and
/// each can be removed in Settings.
pub struct LocalModel {
    pub id: &'static str,
    /// What the person reads.
    pub name: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub url: &'static str,
    /// Processing seconds for each second of audio, for the time estimate. Measured on a fast processor, rounded up.
    pub time_factor: f64,
    /// "About N minutes for each hour of audio on a fast computer".
    pub minutes_per_hour: u32,
}

impl LocalModel {
    pub fn size_text(&self) -> String {
        format!("{:.1} GB", self.size as f64 / 1e9)
    }
}

// Cohere Transcribe 2.0 Q8_0, Apache-2.0. Size and SHA-256 are the values on the upstream file page and of the
// downloaded file (checked 2026-12-31).
pub(crate) const COHERE: LocalModel = LocalModel {
    id: "cohere-transcribe-2.0-q8",
    name: "Cohere Transcribe 2.0",
    file: "cohere-transcribe-2.0-Q8_0.gguf",
    size: 2_352_361_856,
    sha256: "5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca",
    url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/main/cohere-transcribe-2.0-Q8_0.gguf",
    time_factor: 0.2,
    minutes_per_hour: 10,
};
pub(crate) const QWEN: LocalModel = LocalModel {
    id: LOCAL_MODEL,
    name: "Qwen3-ASR",
    file: MODEL_FILE,
    size: MODEL_SIZE,
    sha256: MODEL_SHA256,
    url: MODEL_URL,
    time_factor: 0.5,
    minutes_per_hour: 25,
};
/// The first is the one a person has who did not choose.
pub(crate) const LOCAL_MODELS: [&LocalModel; 2] = [&COHERE, &QWEN];

pub(crate) fn local_model(id: &str) -> Option<&'static LocalModel> {
    LOCAL_MODELS.into_iter().find(|model| model.id == id)
}

/// The model of the saved preference; anything else means the default.
pub(crate) fn chosen_local_model(preference: Option<&str>) -> &'static LocalModel {
    preference.and_then(local_model).unwrap_or(LOCAL_MODELS[0])
}

const MIN_CHUNK_SECONDS: f64 = 20.0;
const MAX_CHUNK_SECONDS: f64 = 40.0;

const GROQ_MODELS: [&str; 2] = ["whisper-large-v3-turbo", "whisper-large-v3"];
const CLOUD_CHUNK_SECONDS: f64 = 600.0;
const CLOUD_CHUNK_OVERLAP: f64 = 3.0;
const MAX_UPLOAD_BYTES: u64 = 24_000_000;
const SONIOX_API: &str = "https://api.soniox.com/v1";
const SONIOX_MAX_DURATION_SECONDS: f64 = 300.0 * 60.0;
const SONIOX_MAX_UPLOAD_BYTES: u64 = 500_000_000;
const SONIOX_POLL_SECONDS: u64 = 5;
const SONIOX_WAIT_SECONDS: u64 = 3 * 3600;
const GROQ_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";

struct CloudChunk {
    index: usize,
    path: PathBuf,
    offset: f64,
    duration: f64,
    core_start: f64,
    core_end: f64,
}

struct Approved {
    provider: String,
    model: String,
    retain_audio: bool,
}

#[derive(Debug)]
pub struct AudioError {
    pub code: String,
    pub message: String,
    pub retry_after: Option<f64>,
    pub diagnostics: Value,
}

impl AudioError {
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retry_after: None,
            diagnostics: Value::Object(Map::new()),
        }
    }

    pub(crate) fn cancelled() -> Self {
        Self::new("cancelled", "Audio processing was cancelled.")
    }
}

/// Cancellation is a flag because the audio helpers are synchronous inside;
/// progress messages travel to the worker, which owns the job row.
pub struct RunCtx {
    pub cancel: Arc<AtomicBool>,
    pub progress: tokio::sync::mpsc::UnboundedSender<String>,
}

impl RunCtx {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn say(&self, message: impl Into<String>) {
        let _ = self.progress.send(message.into());
    }
}

pub fn engine_path() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("DISTILL_TRANSCRIBE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        for candidate in [
            folder.join("tools").join("transcribe-cli.exe"),
            folder.join("transcribe-cli.exe"),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    crate::locate("transcribe-cli")
}

pub fn model_path(model: &LocalModel) -> PathBuf {
    let folder = std::env::var("DISTILL_MODEL_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| crate::app_config_dir().join("models").join(model.id));
    folder.join(model.file)
}

/// Where an earlier Q4_K_M download would sit, if there is one. The app only reads this path, never changes it.
pub(crate) fn legacy_model_path() -> Option<PathBuf> {
    let path = match std::env::var("DISTILL_MODEL_DIR") {
        Ok(folder) => PathBuf::from(folder).join(LEGACY_MODEL_FILE),
        Err(_) => crate::app_config_dir()
            .join("models")
            .join(LEGACY_LOCAL_MODEL)
            .join(LEGACY_MODEL_FILE),
    };
    path.is_file().then_some(path)
}

/// The progress line for the one-time model download. When an earlier Q4_K_M file is on the disk it is named, so
/// the person knows it is no longer used and can be deleted (the app never deletes it).
pub(crate) fn download_message(model: &LocalModel, legacy: Option<&Path>) -> String {
    let mut message = format!("Downloading the local speech model ({})", model.size_text());
    if let Some(path) = legacy {
        message.push_str(&format!(
            ". The earlier model file {} is no longer used and can be deleted",
            path.display()
        ));
    }
    message
}

/// Cheap presence check for the Settings page; the job verifies the hash.
pub fn model_ready(model: &LocalModel) -> bool {
    std::fs::metadata(model_path(model))
        .map(|meta| meta.len() == model.size)
        .unwrap_or(false)
}

/// FFmpeg is installed on first need, before any audio work starts, so a job
/// never fails late for want of it.
async fn ensure_ffmpeg(ctx: &RunCtx) -> Result<(), AudioError> {
    if crate::ffmpeg::ready() {
        return Ok(());
    }
    crate::ffmpeg::ensure(|message| ctx.say(message), || ctx.cancelled())
        .await
        .map_err(|error| {
            if error.cancelled() {
                AudioError::cancelled()
            } else {
                AudioError::new(error.code, &error.message)
            }
        })
}

fn binary(name: &str) -> Result<PathBuf, AudioError> {
    if name == "ffmpeg" || name == "ffprobe" {
        return crate::ffmpeg::find(name).ok_or_else(|| {
            AudioError::new(
                "missing_dependency",
                "FFmpeg is not installed. Start the job again to install it, or install it from Settings.",
            )
        });
    }
    if let Ok(path) = std::env::var(format!("DISTILL_{}", name.to_uppercase())) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
    }
    if let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        for candidate in [
            folder.join("tools").join(format!("{name}.exe")),
            folder.join(format!("{name}.exe")),
        ] {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    crate::locate(name).ok_or_else(|| {
        AudioError::new(
            "missing_dependency",
            &format!("Install {name} to prepare audio transcription."),
        )
    })
}

/// Tests only: every tool command that `run_tool` starts, as program and arguments, so a test can check which
/// track each conversion reads (AC-L7).
#[cfg(test)]
static COMMANDS: std::sync::Mutex<Vec<Vec<String>>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn record_command(command: &tokio::process::Command) {
    let std = command.as_std();
    let line = std::iter::once(std.get_program())
        .chain(std.get_args())
        .map(|part| part.to_string_lossy().to_string())
        .collect();
    COMMANDS.lock().unwrap().push(line);
}

#[cfg(test)]
pub fn recorded_commands() -> Vec<Vec<String>> {
    COMMANDS.lock().unwrap().clone()
}

fn hide_window(command: &mut tokio::process::Command) {
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
}

async fn run_tool(
    command: &mut tokio::process::Command,
    ctx: &RunCtx,
    timeout: Duration,
) -> Result<std::process::Output, AudioError> {
    if ctx.cancelled() {
        return Err(AudioError::cancelled());
    }
    #[cfg(test)]
    record_command(command);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    hide_window(command);
    let started = Instant::now();
    let future = command.output();
    tokio::pin!(future);
    loop {
        tokio::select! {
            result = &mut future => {
                return result.map_err(|_| AudioError::new(
                    "missing_dependency",
                    "The audio preparation command could not start. Check yt-dlp and FFmpeg installation.",
                ));
            }
            _ = tokio::time::sleep(Duration::from_millis(200)) => {
                if ctx.cancelled() {
                    return Err(AudioError::cancelled());
                }
                if started.elapsed() > timeout {
                    return Err(AudioError::new(
                        "timeout",
                        "Audio preparation took too long. Retry or import a transcript.",
                    ));
                }
            }
        }
    }
}

async fn probe_duration(path: &Path, ctx: &RunCtx) -> Result<f64, AudioError> {
    let ffprobe = binary("ffprobe")?;
    let mut command = tokio::process::Command::new(ffprobe);
    command
        .arg("-v")
        .arg("error")
        .args(MEDIA_INPUT_LIMITS)
        .args(["-show_entries", "format=duration", "-of", "default=noprint_wrappers=1:nokey=1"])
        .arg(path);
    let output = run_tool(&mut command, ctx, Duration::from_secs(30)).await?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        return Err(AudioError {
            code: "audio_failed".into(),
            message: "This file has no readable audio duration.".into(),
            retry_after: None,
            diagnostics: json!({
                "tool": "ffprobe",
                "exit_code": output.status.code(),
                "error_lines": downloader::error_lines(&text),
            }),
        });
    }
    let duration: f64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .map_err(|_| AudioError::new("audio_failed", "This file has no readable audio duration."))?;
    if !duration.is_finite() || duration <= 0.0 {
        return Err(AudioError::new(
            "audio_failed",
            "This file has no valid audio duration.",
        ));
    }
    if duration > MAX_AUDIO_DURATION_SECONDS {
        return Err(AudioError::new(
            "audio_duration_limit",
            "Audio is limited to six hours per source. Import shorter sections or a transcript.",
        ));
    }
    Ok(duration)
}

/// One audio track of a local file, as FFprobe reports it. `index` counts the audio tracks only (FFmpeg's
/// `0:a:<index>`), from 0.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub index: usize,
    pub language: Option<String>,
    pub title: Option<String>,
    pub channels: Option<u64>,
    pub layout: Option<String>,
    pub default: bool,
}

impl AudioTrack {
    pub fn value(&self) -> Value {
        json!({
            "index": self.index,
            "language": self.language,
            "title": self.title,
            "channels": self.channels,
            "layout": self.layout,
            "default": self.default,
        })
    }
}

/// What the check at import learns (change `local-sources`, spec 4 point 7).
#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub duration: f64,
    pub tracks: Vec<AudioTrack>,
}

impl MediaInfo {
    /// The track chosen first: the one the file marks "default", otherwise the first.
    pub fn preferred(&self) -> usize {
        self.tracks.iter().find(|track| track.default).map_or(0, |track| track.index)
    }
}

pub const NO_AUDIO_TRACK: &str = "This file has no audio track. Choose another file or import a transcript.";

fn tag(stream: &Value, name: &str) -> Option<String> {
    stream
        .get("tags")
        .and_then(Value::as_object)
        .and_then(|tags| tags.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)))
        .and_then(|(_, value)| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "und")
        .map(str::to_string)
}

/// Reads FFprobe's JSON answer. Pure, so the rules are tested without a file.
fn media_info_of(text: &str) -> Result<MediaInfo, AudioError> {
    let unreadable = || AudioError::new("audio_failed", "This file has no readable audio duration.");
    let value: Value = serde_json::from_str(text).map_err(|_| unreadable())?;
    let tracks: Vec<AudioTrack> = value
        .get("streams")
        .and_then(Value::as_array)
        .map(|streams| {
            streams
                .iter()
                .filter(|stream| stream.get("codec_type").and_then(Value::as_str).map_or(true, |kind| kind == "audio"))
                .enumerate()
                .map(|(index, stream)| AudioTrack {
                    index,
                    language: tag(stream, "language"),
                    title: tag(stream, "title"),
                    channels: stream.get("channels").and_then(Value::as_u64),
                    layout: stream.get("channel_layout").and_then(Value::as_str).map(str::to_string),
                    default: stream.get("disposition").and_then(|value| value.get("default")).and_then(Value::as_i64) == Some(1),
                })
                .collect()
        })
        .unwrap_or_default();
    if tracks.is_empty() {
        return Err(AudioError::new("no_audio_track", NO_AUDIO_TRACK));
    }
    let duration: f64 = value
        .get("format")
        .and_then(|format| format.get("duration"))
        .and_then(|duration| duration.as_str().and_then(|text| text.trim().parse().ok()).or_else(|| duration.as_f64()))
        .ok_or_else(unreadable)?;
    if !duration.is_finite() || duration <= 0.0 {
        return Err(AudioError::new("audio_failed", "This file has no valid audio duration."));
    }
    if duration > MAX_AUDIO_DURATION_SECONDS {
        return Err(AudioError::new(
            "audio_duration_limit",
            "Audio is limited to six hours per source. Import shorter sections or a transcript.",
        ));
    }
    Ok(MediaInfo { duration, tracks })
}

/// The check at import: FFprobe reads the start of the file for its duration and audio tracks. The file is only
/// read. FFmpeg is installed first when it is missing (the pinned installer of `ffmpeg-autoinstall`).
pub async fn probe_media(path: &Path) -> Result<MediaInfo, AudioError> {
    let (sender, _messages) = tokio::sync::mpsc::unbounded_channel();
    let ctx = RunCtx { cancel: Arc::new(AtomicBool::new(false)), progress: sender };
    ensure_ffmpeg(&ctx).await?;
    let ffprobe = binary("ffprobe")?;
    let mut command = tokio::process::Command::new(ffprobe);
    command
        .args(["-v", "error"])
        .args(MEDIA_INPUT_LIMITS)
        .args([
            "-select_streams",
            "a",
            "-show_entries",
            "format=duration:stream=index,codec_type,channels,channel_layout:stream_tags=language,title:stream_disposition=default",
            "-of",
            "json",
        ])
        .arg(path);
    let output = run_tool(&mut command, &ctx, Duration::from_secs(60)).await?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        return Err(AudioError {
            code: "audio_failed".into(),
            message: "This file has no readable audio duration.".into(),
            retry_after: None,
            diagnostics: json!({
                "tool": "ffprobe",
                "exit_code": output.status.code(),
                "error_lines": downloader::error_lines(&text),
            }),
        });
    }
    media_info_of(&String::from_utf8_lossy(&output.stdout))
}

/// The name of the extracted audio of one track in the job folder.
pub fn extracted_name(track: usize) -> String {
    format!("extracted-a{track}.flac")
}

/// The one full read of a source (change `local-sources`, spec 4a point 4): the chosen audio track is extracted
/// once, as 16 kHz mono FLAC, into the job folder. The source is FFmpeg's input only; the output is written
/// under a temporary name and renamed when complete. A retry finds the finished file and reads nothing again.
pub async fn extract_track(source: &Path, track: usize, work_dir: &Path, ctx: &RunCtx) -> Result<PathBuf, AudioError> {
    let target = work_dir.join(extracted_name(track));
    if target.is_file() {
        return Ok(target);
    }
    ensure_ffmpeg(ctx).await?;
    ctx.say("Reading the chosen audio track");
    let partial = work_dir.join(format!("extracted-a{track}.part.flac"));
    let ffmpeg = binary("ffmpeg")?;
    let mut command = tokio::process::Command::new(ffmpeg);
    command
        .args(["-nostdin", "-v", "error", "-y"])
        .args(MEDIA_INPUT_LIMITS)
        .arg("-i")
        .arg(source)
        .arg("-map")
        .arg(format!("0:a:{track}"))
        .args(["-vn", "-sn", "-dn", "-ac", "1", "-ar", "16000", "-c:a", "flac"])
        .arg(&partial);
    let result = run_tool(&mut command, ctx, Duration::from_secs(6 * 3600)).await;
    let failed = |result: &std::process::Output| {
        let text = String::from_utf8_lossy(&result.stderr);
        let (code, message) = downloader::classify(&text).unwrap_or_else(|| {
            ("audio_failed".to_string(), "Audio could not be prepared. Import a different file or transcript.".to_string())
        });
        AudioError {
            code,
            message,
            retry_after: None,
            diagnostics: json!({
                "tool": "ffmpeg",
                "exit_code": result.status.code(),
                "error_lines": downloader::error_lines(&text),
            }),
        }
    };
    match result {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            let _ = std::fs::remove_file(&partial);
            return Err(failed(&output));
        }
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
    }
    std::fs::rename(&partial, &target).map_err(|_| {
        let _ = std::fs::remove_file(&partial);
        AudioError::new("audio_failed", "The extracted audio could not be saved in the job folder.")
    })?;
    Ok(target)
}

fn silence_spans(stderr: &str, duration: f64) -> Vec<(f64, f64)> {
    let mut spans = Vec::new();
    let mut start: Option<f64> = None;
    for line in stderr.lines() {
        if let Some(index) = line.find("silence_start: ") {
            start = line[index + 15..]
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok());
        } else if let Some(index) = line.find("silence_end: ") {
            let end = line[index + 13..]
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok());
            if let (Some(begin), Some(finish)) = (start.take(), end) {
                let begin = begin.max(0.0);
                let finish = finish.min(duration);
                if finish > begin {
                    spans.push((begin, finish));
                }
            }
        }
    }
    if let Some(begin) = start {
        let begin = begin.max(0.0);
        if duration > begin {
            spans.push((begin, duration));
        }
    }
    spans
}

fn speech_spans(duration: f64, silences: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut spans = Vec::new();
    let mut cursor = 0.0;
    for (start, end) in silences {
        if *start > cursor + 0.05 {
            spans.push((cursor, *start));
        }
        cursor = cursor.max(*end);
    }
    if duration > cursor + 0.05 {
        spans.push((cursor, duration));
    }
    spans
}

/// Cut at detected silence, aiming for 20–40 s. A single long speech span is
/// cut at 40 s because the engine needs bounded input.
pub fn plan_chunks(duration: f64, speech: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut chunks = Vec::new();
    if !(duration > 0.0) {
        return chunks;
    }
    let mut position = speech
        .first()
        .map(|span| span.0)
        .unwrap_or(0.0)
        .clamp(0.0, duration);
    while position < duration - 0.05 {
        let hard_end = (position + MAX_CHUNK_SECONDS).min(duration);
        let soft_min = (position + MIN_CHUNK_SECONDS).min(duration);
        let mut end = hard_end;
        for span in speech {
            if span.1 > position + 0.5 && span.1 >= soft_min && span.1 <= hard_end {
                end = span.1;
            }
        }
        if end <= position + 0.5 {
            end = hard_end;
        }
        chunks.push((position, end));
        position = speech
            .iter()
            .map(|span| span.0)
            .find(|start| *start >= end - 0.01)
            .unwrap_or(end)
            .max(end);
    }
    chunks
}

async fn speech_spans_of(path: &Path, duration: f64, ctx: &RunCtx) -> Vec<(f64, f64)> {
    let Ok(ffmpeg) = binary("ffmpeg") else {
        return Vec::new();
    };
    let mut command = tokio::process::Command::new(ffmpeg);
    command
        .args(["-nostdin", "-hide_banner", "-v", "info"])
        .args(MEDIA_INPUT_LIMITS)
        .arg("-i")
        .arg(path)
        .args(["-af", "silencedetect=noise=-35dB:d=0.4", "-f", "null", "-"]);
    let timeout = Duration::from_secs((duration.max(120.0)) as u64);
    match run_tool(&mut command, ctx, timeout).await {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stderr);
            speech_spans(duration, &silence_spans(&text, duration))
        }
        // Without VAD the engine still gets bounded chunks.
        Err(_) => speech_spans(duration, &[]),
    }
}

async fn extract_chunk(
    input: &Path,
    chunk: (f64, f64),
    output: &Path,
    ctx: &RunCtx,
) -> Result<(), AudioError> {
    let ffmpeg = binary("ffmpeg")?;
    let mut command = tokio::process::Command::new(ffmpeg);
    command
        .args(["-nostdin", "-v", "error", "-y", "-ss"])
        .arg(format!("{:.3}", chunk.0))
        .args(MEDIA_INPUT_LIMITS)
        .arg("-i")
        .arg(input)
        .arg("-t")
        .arg(format!("{:.3}", chunk.1 - chunk.0))
        .args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
        .arg(output);
    let result = run_tool(&mut command, ctx, Duration::from_secs(900)).await?;
    if !result.status.success() {
        let text = String::from_utf8_lossy(&result.stderr);
        let (code, message) = downloader::classify(&text).unwrap_or_else(|| {
            (
                "audio_failed".to_string(),
                "Audio could not be prepared. Import a different file or transcript.".to_string(),
            )
        });
        return Err(AudioError {
            code,
            message,
            retry_after: None,
            diagnostics: json!({
                "tool": "ffmpeg",
                "exit_code": result.status.code(),
                "error_lines": downloader::error_lines(&text),
            }),
        });
    }
    Ok(())
}

async fn audio_hash(path: &Path) -> Result<String, AudioError> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let mut file = std::fs::File::open(&path)?;
        let mut hasher = sha2::Sha256::new();
        let mut buffer = vec![0u8; 1_048_576];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok::<String, std::io::Error>(format!("{:x}", hasher.finalize()))
    })
    .await
    .map_err(|_| AudioError::new("audio_failed", "The audio file could not be read."))?
    .map_err(|_| AudioError::new("audio_failed", "The audio file could not be read."))
}

fn atomic_json(path: &Path, value: &Value) -> std::io::Result<()> {
    let temporary = PathBuf::from(format!("{}.tmp", path.display()));
    let raw = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    std::fs::write(&temporary, raw)?;
    std::fs::rename(&temporary, path)
}

fn cleanup_temporary_audio(work_dir: &Path) {
    let cutoff = SystemTime::now() - Duration::from_secs(86400);
    let Ok(entries) = std::fs::read_dir(work_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let managed = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.starts_with("source-audio."))
            .unwrap_or(false);
        if managed
            && path
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .map(|modified| modified < cutoff)
                .unwrap_or(false)
        {
            let _ = std::fs::remove_file(&path);
        }
    }
}

async fn download_audio(
    video_id: &str,
    work_dir: &Path,
    ctx: &RunCtx,
) -> Result<PathBuf, AudioError> {
    let mut command = downloader::base_command()
        .ok_or_else(|| {
            AudioError::new(
                "missing_dependency",
                "yt-dlp is not installed. Reinstall the app, or update yt-dlp in Settings.",
            )
        })?;
    command
        .args([
            "--no-progress",
            "--no-warnings",
            "--socket-timeout",
            "30",
            "--retries",
            "2",
            "-f",
            "bestaudio",
            "--paths",
        ])
        .arg(work_dir)
        .args(["-o", "source-audio.%(ext)s", "--"])
        .arg(format!("https://www.youtube.com/watch?v={video_id}"));
    let mut command = tokio::process::Command::from(command);
    let output = run_tool(&mut command, ctx, Duration::from_secs(900)).await?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        let (code, message) = downloader::classify(&text).unwrap_or_else(|| {
            (
                "audio_failed".to_string(),
                "Audio could not be downloaded or prepared. Import an audio file or transcript instead."
                    .to_string(),
            )
        });
        return Err(AudioError {
            code,
            message,
            retry_after: None,
            diagnostics: json!({
                "tool": "yt-dlp",
                "exit_code": output.status.code(),
                "error_lines": downloader::error_lines(&text),
            }),
        });
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(work_dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .map(|name| name.starts_with("source-audio."))
                        .unwrap_or(false)
                        && path
                            .extension()
                            .and_then(|value| value.to_str())
                            .map(|value| AUDIO_EXTENSIONS.contains(&value.to_lowercase().as_str()))
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found.into_iter().next().ok_or_else(|| {
        AudioError::new(
            "audio_failed",
            "No usable audio was downloaded. Import an audio file or transcript instead.",
        )
    })
}

fn language_code(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "chinese" => "zh",
        "english" => "en",
        "cantonese" => "yue",
        "arabic" => "ar",
        "german" => "de",
        "french" => "fr",
        "spanish" => "es",
        "portuguese" => "pt",
        "indonesian" => "id",
        "italian" => "it",
        "korean" => "ko",
        "russian" => "ru",
        "thai" => "th",
        "vietnamese" => "vi",
        "japanese" => "ja",
        "turkish" => "tr",
        "hindi" => "hi",
        "malay" => "ms",
        "dutch" => "nl",
        "swedish" => "sv",
        "danish" => "da",
        "finnish" => "fi",
        "polish" => "pl",
        "czech" => "cs",
        "filipino" | "tagalog" => "fil",
        "persian" | "farsi" => "fa",
        "greek" => "el",
        "romanian" => "ro",
        "hungarian" => "hu",
        "macedonian" => "mk",
        _ => return None,
    })
}

fn detected_language(raw: &str) -> Option<String> {
    let rest = raw.strip_prefix("language ")?;
    let (name, _) = rest.split_once("<asr_text>")?;
    language_code(name.trim()).map(str::to_string)
}

/// A model is about 2 GB, so it arrives on first use rather than in the installer. Settings shares the same download
/// (change speech-engine-updates, AC-15).
async fn ensure_model(model: &'static LocalModel, ctx: &RunCtx) -> Result<PathBuf, AudioError> {
    crate::speech::model::Model::of(model)
        .ensure(&|message| ctx.say(message), &|| ctx.cancelled())
        .await
}

/// The engine must be there before the model is downloaded. Gives the model file.
async fn ensure_engine(model: &'static LocalModel, ctx: &RunCtx) -> Result<PathBuf, AudioError> {
    if engine_path().is_none() {
        return Err(AudioError::new(
            "missing_dependency",
            "The local speech engine is not installed. Reinstall the app.",
        ));
    }
    ensure_model(model, ctx).await
}

/// Held while a local job needs the speech engine and model: a change of those files waits until the job is done,
/// and a job that starts during a change waits for it to end (change speech-engine-updates, AC-06, AC-15).
async fn hold_speech_files<'a>(
    speech: &'a crate::speech::Speech,
    provider: &str,
    ctx: &RunCtx,
) -> Result<Option<tokio::sync::RwLockReadGuard<'a, ()>>, AudioError> {
    if provider != "local" {
        return Ok(None);
    }
    speech
        .for_a_job(&|message| ctx.say(message), &|| ctx.cancelled())
        .await
        .map(Some)
        .ok_or_else(AudioError::cancelled)
}

fn requested_language(approval: &Value) -> Option<String> {
    approval
        .get("source_language")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn video_id_of(source: &str) -> Option<String> {
    let valid = source.len() == 11
        && source
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    valid.then(|| source.to_string())
}

fn validate_approval(approval: &Value, source: &str) -> Result<Approved, AudioError> {
    let approved = approval.get("approved").and_then(Value::as_bool) == Some(true);
    let job_id = approval.get("job_id").and_then(Value::as_str).unwrap_or_default();
    let matches = approval.get("source").and_then(Value::as_str) == Some(source);
    let provider = approval.get("provider").and_then(Value::as_str).unwrap_or_default();
    let model = approval
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("whisper-large-v3-turbo");
    if !approved
        || job_id.is_empty()
        || !matches
        || !["soniox", "groq", "local"].contains(&provider)
        || approval.get("model").and_then(Value::as_str) != Some(model)
    {
        return Err(AudioError::new(
            "audio_approval",
            "Approve this source, transcription model, and audio upload before audio processing.",
        ));
    }
    match provider {
        "soniox" => {
            if !soniox_model_ok(model) {
                return Err(AudioError::new(
                    "configuration",
                    "Choose a Soniox async transcription model.",
                ));
            }
            if !paid_approved(approval) {
                return Err(AudioError::new(
                    "paid_approval",
                    "Approve paid Soniox transcription explicitly before processing audio.",
                ));
            }
        }
        "local" => {
            if model == LEGACY_LOCAL_MODEL {
                return Err(AudioError::new(
                    "audio_approval",
                    "This approval was made for the earlier local speech model (Q4_K_M), which is no longer used. Approve the job again to transcribe with the new model (Q8_0).",
                ));
            }
            if local_model(model).is_none() {
                return Err(AudioError::new(
                    "configuration",
                    "Choose a supported local speech model.",
                ));
            }
        }
        _ => {
            if !GROQ_MODELS.contains(&model) {
                return Err(AudioError::new(
                    "configuration",
                    "Choose a supported Groq Whisper transcription model.",
                ));
            }
            let free_only = approval
                .get("free_only")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if free_only
                && approval.get("free_account_confirmed").and_then(Value::as_bool) != Some(true)
            {
                return Err(AudioError::new(
                    "free_tier_unverified",
                    "Confirm in Groq that this API key belongs to a Free account with no paid billing. The app cannot enforce free billing on a paid account.",
                ));
            }
            if !free_only && !paid_approved(approval) {
                return Err(AudioError::new(
                    "paid_approval",
                    "Approve paid Groq usage explicitly before processing audio.",
                ));
            }
        }
    }
    Ok(Approved {
        provider: provider.to_string(),
        model: model.to_string(),
        retain_audio: approval
            .get("retain_audio")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn paid_approved(approval: &Value) -> bool {
    ["paid_approved", "paid_usage_approved"]
        .iter()
        .any(|key| approval.get(*key).and_then(Value::as_bool) == Some(true))
}

fn soniox_model_ok(model: &str) -> bool {
    let Some(rest) = model.strip_prefix("stt-async-") else {
        return false;
    };
    (1..=40).contains(&rest.len())
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-')
}

fn read_json(path: &Path, label: &str) -> Result<Value, AudioError> {
    let text = std::fs::read_to_string(path)
        .map_err(|_| AudioError::new("invalid_output", &format!("Saved {label} is unreadable.")))?;
    serde_json::from_str(&text)
        .map_err(|_| AudioError::new("invalid_output", &format!("Saved {label} is unreadable.")))
}

fn dedupe(items: Vec<String>) -> Vec<String> {
    let mut unique: Vec<String> = Vec::new();
    for item in items {
        if !unique.contains(&item) {
            unique.push(item);
        }
    }
    unique
}

fn most_common(items: &[String]) -> String {
    let mut best = String::new();
    let mut best_count = 0;
    for item in items {
        let count = items.iter().filter(|other| *other == item).count();
        if count > best_count {
            best = item.clone();
            best_count = count;
        }
    }
    best
}

fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<f64> {
    let raw = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?;
    if let Ok(value) = raw.trim().parse::<f64>() {
        return (value.is_finite() && value >= 0.0).then_some(value);
    }
    let at = chrono::DateTime::parse_from_rfc2822(raw).ok()?;
    let seconds = (at.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_seconds() as f64;
    (seconds >= 0.0).then_some(seconds)
}

fn http_error(status: u16, headers: &reqwest::header::HeaderMap, provider: &str) -> AudioError {
    let retry = retry_after(headers);
    let with_retry = |code: &str, message: String, fallback: f64| {
        let mut error = AudioError::new(code, &message);
        error.retry_after = Some(retry.unwrap_or(fallback));
        error
    };
    match status {
        401 | 403 => AudioError::new(
            "authentication",
            &format!("Check your {provider} API key and account access."),
        ),
        402 => AudioError::new(
            "budget",
            &format!("{provider} reports an account balance or billing limit."),
        ),
        429 => with_retry(
            "quota",
            format!("{provider} quota is exhausted. Processing has paused."),
            60.0,
        ),
        500.. => with_retry(
            "temporary",
            format!("{provider} is temporarily unavailable. Retry later."),
            30.0,
        ),
        _ => AudioError::new(
            "provider_failed",
            &format!("{provider} rejected the request. Check the selected model and request limits."),
        ),
    }
}

/// Python cuts cloud uploads at fixed 10-minute sections with 3 s of overlap so
/// text that crosses a boundary is not lost.
fn cloud_chunks(duration: f64) -> Vec<(usize, f64, f64, f64, f64)> {
    let mut chunks = Vec::new();
    if !duration.is_finite()
        || duration <= 0.0
        || CLOUD_CHUNK_SECONDS <= 2.0 * CLOUD_CHUNK_OVERLAP
        || CLOUD_CHUNK_OVERLAP < 0.0
    {
        return chunks;
    }
    let mut start = 0.0;
    while start < duration {
        let end = (start + CLOUD_CHUNK_SECONDS).min(duration);
        let offset = (start - CLOUD_CHUNK_OVERLAP).max(0.0);
        let stop = (end + CLOUD_CHUNK_OVERLAP).min(duration);
        chunks.push((chunks.len(), offset, stop - offset, start, end));
        start = end;
    }
    chunks
}

async fn ffmpeg_or_error(
    command: &mut tokio::process::Command,
    ctx: &RunCtx,
) -> Result<(), AudioError> {
    let output = run_tool(command, ctx, Duration::from_secs(900)).await?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let (code, message) = downloader::classify(&text).unwrap_or_else(|| {
        (
            "audio_failed".to_string(),
            "Audio could not be downloaded or prepared. Import an audio file or transcript instead."
                .to_string(),
        )
    });
    Err(AudioError {
        code,
        message,
        retry_after: None,
        diagnostics: json!({
            "tool": "ffmpeg",
            "exit_code": output.status.code(),
            "error_lines": downloader::error_lines(&text),
        }),
    })
}

async fn prepare_chunks(
    audio_path: &Path,
    work_dir: &Path,
    ctx: &RunCtx,
) -> Result<Vec<CloudChunk>, AudioError> {
    let duration = probe_duration(audio_path, ctx).await?;
    let chunk_dir = work_dir.join("chunks");
    std::fs::create_dir_all(&chunk_dir).map_err(|_| {
        AudioError::new("audio_failed", "The audio section folder could not be created.")
    })?;
    let mut chunks = Vec::new();
    for (index, offset, length, core_start, core_end) in cloud_chunks(duration) {
        let path = chunk_dir.join(format!("chunk-{index:05}.wav"));
        if !path.is_file() {
            let temporary = chunk_dir.join(format!("chunk-{index:05}.partial.wav"));
            let ffmpeg = binary("ffmpeg")?;
            let mut command = tokio::process::Command::new(ffmpeg);
            command
                .args(["-nostdin", "-v", "error", "-y", "-ss"])
                .arg(format!("{offset}"))
                .args(MEDIA_INPUT_LIMITS)
                .arg("-i")
                .arg(audio_path)
                .arg("-t")
                .arg(format!("{length}"))
                .args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
                .arg(&temporary);
            ffmpeg_or_error(&mut command, ctx).await?;
            std::fs::rename(&temporary, &path).map_err(|_| {
                AudioError::new("audio_failed", "The audio section could not be saved.")
            })?;
        }
        let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        if size > MAX_UPLOAD_BYTES {
            return Err(AudioError::new(
                "upload_limit",
                "An audio section exceeds the safe upload limit. Use a smaller imported audio section.",
            ));
        }
        chunks.push(CloudChunk {
            index,
            path,
            offset,
            duration: length,
            core_start,
            core_end,
        });
    }
    Ok(chunks)
}

async fn prepare_upload(
    audio_path: &Path,
    work_dir: &Path,
    ctx: &RunCtx,
) -> Result<(PathBuf, f64), AudioError> {
    let duration = probe_duration(audio_path, ctx).await?;
    if duration > SONIOX_MAX_DURATION_SECONDS {
        return Err(AudioError::new(
            "audio_duration_limit",
            "Soniox accepts up to five hours per file. Import a shorter section, or choose Groq in Settings.",
        ));
    }
    let path = work_dir.join("chunks").join("upload.flac");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| {
            AudioError::new("audio_failed", "The audio upload folder could not be created.")
        })?;
    }
    if !path.is_file() {
        let temporary = work_dir.join("chunks").join("upload.partial.flac");
        let ffmpeg = binary("ffmpeg")?;
        let mut command = tokio::process::Command::new(ffmpeg);
        command
            .args(["-nostdin", "-v", "error", "-y"])
            .args(MEDIA_INPUT_LIMITS)
            .arg("-i")
            .arg(audio_path)
            .args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-c:a", "flac"])
            .arg(&temporary);
        ffmpeg_or_error(&mut command, ctx).await?;
        std::fs::rename(&temporary, &path).map_err(|_| {
            AudioError::new("audio_failed", "The prepared audio could not be saved.")
        })?;
    }
    let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    if size > SONIOX_MAX_UPLOAD_BYTES {
        return Err(AudioError::new(
            "upload_limit",
            "The prepared audio exceeds the safe Soniox upload size. Import a shorter section.",
        ));
    }
    Ok((path, duration))
}

fn validate_response(response: &Value, chunk: &CloudChunk) -> Result<(), AudioError> {
    let invalid = || {
        AudioError::new(
            "invalid_output",
            "Groq returned invalid audio segment text or timing.",
        )
    };
    let object = response.as_object().ok_or_else(|| {
        AudioError::new("invalid_output", "Groq did not return segment timestamps.")
    })?;
    let segments = object
        .get("segments")
        .and_then(Value::as_array)
        .ok_or_else(|| AudioError::new("invalid_output", "Groq did not return segment timestamps."))?;
    if let Some(language) = object.get("language") {
        if !language.is_string() {
            return Err(AudioError::new(
                "invalid_output",
                "Groq returned an invalid source language.",
            ));
        }
    }
    for row in segments {
        let row = row.as_object().ok_or_else(invalid)?;
        let text = row.get("text").and_then(Value::as_str).ok_or_else(invalid)?;
        if text.trim().is_empty() {
            return Err(invalid());
        }
        let start = row.get("start").and_then(Value::as_f64).ok_or_else(invalid)?;
        let end = row.get("end").and_then(Value::as_f64).ok_or_else(invalid)?;
        let scores = ["no_speech_prob", "avg_logprob"]
            .iter()
            .map(|name| row.get(*name).and_then(Value::as_f64).unwrap_or(0.0))
            .collect::<Vec<_>>();
        let finite = [start, end].iter().chain(scores.iter()).all(|value| value.is_finite());
        if !finite || start < 0.0 || end < start || end > chunk.duration + 1.0 {
            return Err(invalid());
        }
    }
    Ok(())
}

fn normalized(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Python compares normalized text with SequenceMatcher. A word-level LCS gives
/// the same answer for the near-identical repeats this duplicate check targets.
/// shortcut: differs from SequenceMatcher on heavily edited repeats; upgrade if
/// duplicates ever survive the 0.88 threshold.
fn similar(left: &str, right: &str) -> bool {
    let left: Vec<&str> = left.split_whitespace().collect();
    let right: Vec<&str> = right.split_whitespace().collect();
    if left.is_empty() || right.is_empty() {
        return false;
    }
    let mut previous = vec![0usize; right.len() + 1];
    let mut current = vec![0usize; right.len() + 1];
    for word in &left {
        for (index, other) in right.iter().enumerate() {
            current[index + 1] = if word == other {
                previous[index] + 1
            } else {
                current[index].max(previous[index + 1])
            };
        }
        std::mem::swap(&mut previous, &mut current);
        current.iter_mut().for_each(|value| *value = 0);
    }
    let matched = previous[right.len()] as f64;
    2.0 * matched / (left.len() + right.len()) as f64 > 0.88
}

fn trim_word(value: &str) -> String {
    value
        .to_lowercase()
        .trim_matches(|character: char| ".,!?:;".contains(character))
        .to_string()
}

fn merge_chunks(
    chunks: &[CloudChunk],
    responses: &[Value],
) -> Result<(Vec<Value>, Vec<String>), AudioError> {
    if chunks.len() != responses.len() {
        return Err(AudioError::new(
            "invalid_output",
            "Each audio chunk needs its own saved response.",
        ));
    }
    let mut snippets: Vec<Value> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for (chunk, response) in chunks.iter().zip(responses) {
        validate_response(response, chunk)?;
        let segments = response
            .get("segments")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if segments.is_empty() {
            warnings.push(format!(
                "No speech segments in audio section {}; inspect the source if speech was expected.",
                chunk.index + 1
            ));
        }
        for row in segments {
            let mut text = row
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            let local_start = row.get("start").and_then(Value::as_f64).unwrap_or(f64::NAN);
            let local_end = row.get("end").and_then(Value::as_f64).unwrap_or(f64::NAN);
            if text.is_empty()
                || !local_start.is_finite()
                || !local_end.is_finite()
                || local_start < 0.0
                || local_end < local_start
                || local_end > chunk.duration + 1.0
            {
                return Err(AudioError::new(
                    "invalid_output",
                    "Groq returned invalid audio segment text or timing.",
                ));
            }
            let start = chunk.offset + local_start;
            let end = chunk.offset + local_end;
            if start >= chunk.core_end + 3.0 {
                continue;
            }
            let mut duplicate = false;
            for previous in snippets.iter().rev().take(8) {
                let previous_start = previous.get("start").and_then(Value::as_f64).unwrap_or(0.0);
                let previous_end = previous.get("end").and_then(Value::as_f64).unwrap_or(0.0);
                let overlap = previous_end.min(end) - previous_start.max(start);
                if previous.get("_chunk").and_then(Value::as_u64) != Some(chunk.index as u64)
                    && overlap > 0.0
                    && similar(
                        &normalized(&text),
                        &normalized(previous.get("text").and_then(Value::as_str).unwrap_or_default()),
                    )
                {
                    duplicate = true;
                    break;
                }
            }
            if duplicate {
                continue;
            }
            if let Some(previous) = snippets.last() {
                let previous_end = previous.get("end").and_then(Value::as_f64).unwrap_or(0.0);
                let previous_chunk = previous.get("_chunk").and_then(Value::as_u64).unwrap_or(0);
                if start < previous_end && previous_chunk != chunk.index as u64 {
                    let left: Vec<&str> = previous
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .split_whitespace()
                        .collect();
                    let right: Vec<&str> = text.split_whitespace().collect();
                    let mut trim = 0;
                    for count in (2..=left.len().min(right.len())).rev() {
                        let tail: Vec<String> =
                            left[left.len() - count..].iter().map(|word| trim_word(word)).collect();
                        let head: Vec<String> =
                            right[..count].iter().map(|word| trim_word(word)).collect();
                        if tail == head {
                            trim = count;
                            break;
                        }
                    }
                    if trim > 0 {
                        text = right[trim..].join(" ");
                        if text.is_empty() {
                            continue;
                        }
                        warnings.push(format!(
                            "Overlap trimmed near {start:.1}s; segment start is approximate."
                        ));
                    }
                }
            }
            let no_speech = row
                .get("no_speech_prob")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let logprob = row
                .get("avg_logprob")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            if no_speech > 0.6 || logprob < -1.0 {
                warnings.push(format!(
                    "Uncertain transcription near {start:.1}s; compare with original audio."
                ));
            }
            snippets.push(json!({
                "id": "",
                "text": text,
                "start": start,
                "end": end,
                "duration": end - start,
                "timing_basis": "speech",
                "_chunk": chunk.index,
            }));
        }
    }
    snippets.sort_by(|left, right| {
        let left_start = left.get("start").and_then(Value::as_f64).unwrap_or(0.0);
        let right_start = right.get("start").and_then(Value::as_f64).unwrap_or(0.0);
        left_start
            .partial_cmp(&right_start)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                let left_end = left.get("end").and_then(Value::as_f64).unwrap_or(0.0);
                let right_end = right.get("end").and_then(Value::as_f64).unwrap_or(0.0);
                left_end
                    .partial_cmp(&right_end)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    for (index, snippet) in snippets.iter_mut().enumerate() {
        if let Some(object) = snippet.as_object_mut() {
            object.insert("id".into(), json!(format!("s{:06}", index + 1)));
            object.remove("_chunk");
        }
    }
    if snippets.is_empty() {
        return Err(AudioError::new(
            "audio_failed",
            "No speech could be transcribed. Import a transcript or try a different source.",
        ));
    }
    Ok((snippets, dedupe(warnings)))
}

async fn soniox_request(
    method: reqwest::Method,
    path: &str,
    key: &str,
    billable: bool,
    body: Option<Value>,
    upload: Option<&Path>,
    timeout: u64,
) -> Result<Value, AudioError> {
    let name = method.clone();
    let mut request = reqwest::Client::new()
        .request(method, format!("{SONIOX_API}{path}"))
        .bearer_auth(key)
        .timeout(Duration::from_secs(timeout));
    if let Some(body) = body {
        request = request.json(&body);
    }
    if let Some(path) = upload {
        let bytes = tokio::fs::read(path).await.map_err(|_| {
            AudioError::new("audio_failed", "The prepared audio could not be read.")
        })?;
        let file_name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("upload.flac")
            .to_string();
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(file_name)
            .mime_str("audio/flac")
            .map_err(|_| AudioError::new("audio_failed", "The prepared audio could not be sent."))?;
        request = request.multipart(reqwest::multipart::Form::new().part("file", part));
    }
    let response = request.send().await.map_err(|error| {
        if error.is_connect() {
            let mut failure = AudioError::new(
                "temporary",
                "Soniox could not establish a connection. Saved progress is kept.",
            );
            failure.retry_after = Some(30.0);
            failure
        } else if billable && error.is_timeout() {
            AudioError::new(
                "uncertain_timeout",
                "Soniox did not confirm the transcription request. It may still be billed. Retry manually.",
            )
        } else if billable {
            AudioError::new(
                "uncertain_request",
                "The Soniox connection was interrupted. A submitted transcription may still be billed. Retry manually.",
            )
        } else {
            let mut failure = AudioError::new(
                "temporary",
                "The Soniox connection was interrupted. Saved progress is kept.",
            );
            failure.retry_after = Some(30.0);
            failure
        }
    })?;
    let status = response.status();
    if status.as_u16() == 404 && name == reqwest::Method::DELETE {
        return Ok(json!({}));
    }
    if status.as_u16() == 404 && name == reqwest::Method::GET {
        return Err(AudioError::new(
            "remote_missing",
            "Soniox no longer has the submitted audio. Retry to upload it again.",
        ));
    }
    if !status.is_success() {
        return Err(http_error(status.as_u16(), response.headers(), "Soniox"));
    }
    if name == reqwest::Method::DELETE {
        return Ok(json!({}));
    }
    let body = response.json::<Value>().await.map_err(|_| {
        AudioError::new("invalid_output", "Soniox did not return a readable response.")
    })?;
    if !body.is_object() {
        return Err(AudioError::new(
            "invalid_output",
            "Soniox did not return a readable response.",
        ));
    }
    Ok(body)
}

async fn soniox_wait(key: &str, transcription_id: &str, ctx: &RunCtx) -> Result<Value, AudioError> {
    let deadline = Instant::now() + Duration::from_secs(SONIOX_WAIT_SECONDS);
    let mut reported = String::new();
    loop {
        if ctx.cancelled() {
            return Err(AudioError::new(
                "cancelled",
                "Audio processing was cancelled. Soniox may still finish and bill the submitted audio.",
            ));
        }
        let status = soniox_request(
            reqwest::Method::GET,
            &format!("/transcriptions/{transcription_id}"),
            key,
            false,
            None,
            None,
            120,
        )
        .await?;
        let state = status
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        match state.as_str() {
            "completed" => {
                return soniox_request(
                    reqwest::Method::GET,
                    &format!("/transcriptions/{transcription_id}/transcript"),
                    key,
                    false,
                    None,
                    None,
                    120,
                )
                .await
            }
            "error" => {
                let detail = status
                    .get("error_message")
                    .or_else(|| status.get("error_type"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let detail = detail.split_whitespace().collect::<Vec<_>>().join(" ");
                let detail: String = detail.chars().take(200).collect();
                let message = if detail.is_empty() {
                    "Soniox could not transcribe this audio.".to_string()
                } else {
                    format!("Soniox could not transcribe this audio: {detail}")
                };
                return Err(AudioError::new("provider_failed", &message));
            }
            "queued" | "processing" => {}
            _ => {
                return Err(AudioError::new(
                    "invalid_output",
                    "Soniox returned an unknown transcription status.",
                ))
            }
        }
        if Instant::now() > deadline {
            let mut failure = AudioError::new(
                "temporary",
                "Soniox is still transcribing. The submitted request resumes on retry.",
            );
            failure.retry_after = Some(120.0);
            return Err(failure);
        }
        if state != reported {
            ctx.say(if state == "processing" {
                "Soniox is transcribing the full recording"
            } else {
                "Waiting in the Soniox queue"
            });
            reported = state;
        }
        let pause = Instant::now() + Duration::from_secs(SONIOX_POLL_SECONDS);
        while Instant::now() < pause {
            if ctx.cancelled() {
                return Err(AudioError::new(
                    "cancelled",
                    "Audio processing was cancelled. Soniox may still finish and bill the submitted audio.",
                ));
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

struct SonioxRow {
    text: String,
    start: f64,
    end: f64,
    speaker: Option<String>,
    confidence: Vec<f64>,
}

fn speaker_name(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Null => None,
        Value::String(text) if text.is_empty() => None,
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        other => Some(other.to_string()),
    }
}

/// Group timed tokens into speaker turns; split long turns at sentence ends or
/// pauses, as Python does.
fn soniox_snippets(tokens: &[Value]) -> Result<(Vec<Value>, Vec<String>, usize), AudioError> {
    let mut rows: Vec<SonioxRow> = Vec::new();
    for token in tokens {
        let token = token.as_object().ok_or_else(|| {
            AudioError::new("invalid_output", "Soniox returned an invalid transcript token.")
        })?;
        let Some(text) = token.get("text").and_then(Value::as_str) else {
            return Err(AudioError::new(
                "invalid_output",
                "Soniox returned an invalid transcript token.",
            ));
        };
        if token.get("translation_status").and_then(Value::as_str) == Some("translation") {
            continue;
        }
        let start = token
            .get("start_ms")
            .and_then(Value::as_f64)
            .ok_or_else(|| {
                AudioError::new(
                    "invalid_output",
                    "Soniox returned a token without valid timestamps.",
                )
            })?
            / 1000.0;
        let end = token
            .get("end_ms")
            .and_then(Value::as_f64)
            .ok_or_else(|| {
                AudioError::new(
                    "invalid_output",
                    "Soniox returned a token without valid timestamps.",
                )
            })?
            / 1000.0;
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end < start {
            return Err(AudioError::new(
                "invalid_output",
                "Soniox returned invalid token timing.",
            ));
        }
        let speaker = speaker_name(token.get("speaker"));
        let new_row = match rows.last() {
            None => true,
            Some(last) => {
                let span = last.end - last.start;
                let ends_sentence = last
                    .text
                    .trim_end()
                    .chars()
                    .last()
                    .map(|character| matches!(character, '.' | '?' | '!' | '…'))
                    .unwrap_or(false);
                speaker != last.speaker
                    || start - last.end > 2.0
                    || span >= 30.0
                    || (span >= 8.0 && ends_sentence)
            }
        };
        if new_row {
            if text.trim().is_empty() {
                continue;
            }
            rows.push(SonioxRow {
                text: text.trim_start().to_string(),
                start,
                end,
                speaker,
                confidence: Vec::new(),
            });
        } else if let Some(last) = rows.last_mut() {
            last.text.push_str(text);
            last.end = last.end.max(end);
        }
        if let Some(score) = token.get("confidence").and_then(Value::as_f64) {
            if score.is_finite() {
                if let Some(last) = rows.last_mut() {
                    last.confidence.push(score);
                }
            }
        }
    }
    let mut speakers: Vec<String> = Vec::new();
    for row in &rows {
        if let Some(speaker) = &row.speaker {
            if !speakers.contains(speaker) {
                speakers.push(speaker.clone());
            }
        }
    }
    let labelled = speakers.len() > 1;
    let mut warnings: Vec<String> = Vec::new();
    let mut snippets: Vec<Value> = Vec::new();
    for row in &rows {
        if !row.confidence.is_empty() {
            let average = row.confidence.iter().sum::<f64>() / row.confidence.len() as f64;
            if average < 0.6 {
                warnings.push(format!(
                    "Uncertain transcription near {:.1}s; compare with original audio.",
                    row.start
                ));
            }
        }
        let speaker = if labelled {
            row.speaker
                .as_ref()
                .and_then(|speaker| speakers.iter().position(|value| value == speaker))
                .map(|index| format!("Speaker {}", index + 1))
        } else {
            None
        };
        snippets.push(json!({
            "id": format!("s{:06}", snippets.len() + 1),
            "text": row.text.split_whitespace().collect::<Vec<_>>().join(" "),
            "start": row.start,
            "end": row.end,
            "duration": row.end - row.start,
            "timing_basis": "speech",
            "speaker": speaker,
        }));
    }
    if snippets.is_empty() {
        return Err(AudioError::new(
            "audio_failed",
            "No speech could be transcribed. Import a transcript or try a different source.",
        ));
    }
    Ok((snippets, dedupe(warnings), speakers.len()))
}

async fn transcribe_soniox(
    audio_path: &Path,
    work_dir: &Path,
    approval: &Value,
    source: &str,
    approved: &Approved,
    ctx: &RunCtx,
) -> Result<Value, AudioError> {
    let model = approved.model.clone();
    let Some(key) = crate::credentials::get("soniox") else {
        return Err(AudioError::new(
            "authentication",
            "Configure a Soniox API key before audio transcription.",
        ));
    };
    let language = requested_language(approval);
    std::fs::create_dir_all(work_dir).map_err(|_| {
        AudioError::new("audio_failed", "The job folder could not be created.")
    })?;
    let audio_hash = audio_hash(audio_path).await?;
    let signature = json!({
        "audio_hash": audio_hash,
        "provider": "soniox",
        "model": model,
        "language": language.clone().unwrap_or_default(),
        "source": source,
    });
    let state_path = work_dir.join("soniox-state.json");
    let completed = work_dir.join("transcript.json");
    let mut state = if state_path.exists() {
        read_json(&state_path, "Soniox progress")?
    } else {
        json!({"signature": signature})
    };
    if state.get("signature") != Some(&signature) {
        return Err(AudioError::new(
            "checkpoint_mismatch",
            "Saved audio belongs to another source or model. Start a new generation to change transcription settings.",
        ));
    }
    if state.get("completed").and_then(Value::as_bool) == Some(true) && completed.exists() {
        return read_json(&completed, "audio transcript");
    }
    let response_path = work_dir.join("responses").join("soniox-transcript.json");
    let body = if response_path.exists() {
        read_json(&response_path, "Soniox transcript")?
    } else {
        if state.get("file_id").and_then(Value::as_str).is_none() {
            ctx.say("Preparing audio for one Soniox upload");
            let (upload, duration) = prepare_upload(audio_path, work_dir, ctx).await?;
            if ctx.cancelled() {
                return Err(AudioError::cancelled());
            }
            ctx.say("Uploading audio to Soniox");
            let uploaded = soniox_request(
                reqwest::Method::POST,
                "/files",
                &key,
                false,
                None,
                Some(&upload),
                600,
            )
            .await?;
            let Some(file_id) = uploaded.get("id").and_then(Value::as_str) else {
                return Err(AudioError::new(
                    "invalid_output",
                    "Soniox did not return an uploaded file ID.",
                ));
            };
            if let Some(object) = state.as_object_mut() {
                object.insert("file_id".into(), json!(file_id));
                object.insert("duration".into(), json!(duration));
            }
            let _ = atomic_json(&state_path, &state);
        }
        if state.get("transcription_id").and_then(Value::as_str).is_none() {
            if ctx.cancelled() {
                return Err(AudioError::cancelled());
            }
            let mut config = Map::new();
            config.insert("model".into(), json!(model));
            config.insert(
                "file_id".into(),
                state.get("file_id").cloned().unwrap_or(Value::Null),
            );
            config.insert("enable_speaker_diarization".into(), json!(true));
            config.insert("enable_language_identification".into(), json!(true));
            config.insert(
                "client_reference_id".into(),
                approval.get("job_id").cloned().unwrap_or(Value::Null),
            );
            let hint = language
                .as_deref()
                .map(|value| value.split('-').next().unwrap_or_default().to_lowercase())
                .filter(|value| {
                    (2..=3).contains(&value.len())
                        && value.bytes().all(|byte| byte.is_ascii_lowercase())
                });
            if let Some(hint) = hint {
                config.insert("language_hints".into(), json!([hint]));
            }
            let created = soniox_request(
                reqwest::Method::POST,
                "/transcriptions",
                &key,
                true,
                Some(Value::Object(config)),
                None,
                120,
            )
            .await?;
            let Some(transcription_id) = created.get("id").and_then(Value::as_str) else {
                return Err(AudioError::new(
                    "invalid_output",
                    "Soniox did not return a transcription ID.",
                ));
            };
            if let Some(object) = state.as_object_mut() {
                object.insert("transcription_id".into(), json!(transcription_id));
            }
            let _ = atomic_json(&state_path, &state);
        }
        let transcription_id = state
            .get("transcription_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let body = match soniox_wait(&key, &transcription_id, ctx).await {
            Ok(body) => body,
            Err(error) => {
                if error.code == "provider_failed" || error.code == "remote_missing" {
                    // A retry submits a new request instead of polling a dead one.
                    if let Some(object) = state.as_object_mut() {
                        object.remove("transcription_id");
                        if error.code == "remote_missing" {
                            object.remove("file_id");
                        }
                    }
                    let _ = atomic_json(&state_path, &state);
                }
                return Err(error);
            }
        };
        let tokens = body.get("tokens").and_then(Value::as_array).ok_or_else(|| {
            AudioError::new("invalid_output", "Soniox did not return transcript tokens.")
        })?;
        soniox_snippets(tokens)?;
        if let Some(parent) = response_path.parent() {
            std::fs::create_dir_all(parent).map_err(|_| {
                AudioError::new("audio_failed", "The response folder could not be created.")
            })?;
        }
        let _ = atomic_json(&response_path, &body);
        body
    };
    let tokens = body
        .get("tokens")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (snippets, mut warnings, speaker_count) = soniox_snippets(&tokens)?;
    let remote: [(&str, Option<String>); 2] = [
        (
            "transcriptions",
            state
                .get("transcription_id")
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
        (
            "files",
            state.get("file_id").and_then(Value::as_str).map(str::to_string),
        ),
    ];
    for (kind, remote_id) in remote {
        let Some(remote_id) = remote_id else {
            continue;
        };
        if soniox_request(
            reqwest::Method::DELETE,
            &format!("/{kind}/{remote_id}"),
            &key,
            false,
            None,
            None,
            120,
        )
        .await
        .is_err()
        {
            warnings.push(
                "Soniox kept a copy of this audio; it deletes stored files automatically after 30 days."
                    .to_string(),
            );
        }
    }
    let languages: Vec<String> = tokens
        .iter()
        .filter_map(|token| {
            token
                .get("language")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect();
    let language = if languages.is_empty() {
        language.unwrap_or_else(|| "unknown".into())
    } else {
        most_common(&languages)
    };
    let video_id = video_id_of(source);
    let url = video_id
        .as_ref()
        .map(|value| format!("https://www.youtube.com/watch?v={value}"));
    let audio_duration = state
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|value| *value > 0.0)
        .or_else(|| snippets.last().and_then(|value| value.get("end")).and_then(Value::as_f64))
        .unwrap_or(0.0);
    let mut metadata = Map::new();
    metadata.insert("provider".into(), json!("soniox"));
    metadata.insert("model".into(), json!(model));
    metadata.insert("audio_hash".into(), json!(audio_hash));
    metadata.insert(
        "requested_source_language".into(),
        json!(requested_language(approval).unwrap_or_default()),
    );
    metadata.insert("warnings".into(), json!(dedupe(warnings)));
    metadata.insert("speaker_count".into(), json!(speaker_count));
    metadata.insert(
        "speaker_labels".into(),
        json!(if speaker_count > 1 { "automatic" } else { "none" }),
    );
    metadata.insert(
        "billing_note".into(),
        json!("Soniox bills transcribed audio by duration; the account balance is not visible to this app."),
    );
    metadata.insert("audio_duration".into(), json!(audio_duration));
    metadata.insert(
        "temporary_audio_retention".into(),
        json!("Successful managed audio is deleted by default, locally and at Soniox; failed audio is eligible for local cleanup after 24 hours on worker activity. User originals are preserved."),
    );
    let transcript = crate::transcript_value(
        source,
        video_id.as_deref(),
        url.as_deref(),
        &format!("Audio transcript · {source}"),
        &language,
        "audio",
        snippets,
        metadata,
        None,
        None,
    )
    .map_err(|_| AudioError::new("invalid_output", "Soniox returned invalid text."))?;
    let _ = atomic_json(&completed, &transcript);
    let mut finished = state.clone();
    if let Some(object) = finished.as_object_mut() {
        object.insert("completed".into(), json!(true));
    }
    let _ = atomic_json(&state_path, &finished);
    if !approved.retain_audio {
        let _ = std::fs::remove_file(work_dir.join("chunks").join("upload.flac"));
        remove_managed_audio(audio_path, work_dir);
    }
    Ok(transcript)
}

fn remove_managed_audio(audio_path: &Path, work_dir: &Path) {
    let managed = audio_path.parent() == Some(work_dir)
        && audio_path
            .file_name()
            .and_then(|value| value.to_str())
            .map(|value| value.starts_with("source-audio."))
            .unwrap_or(false);
    if managed {
        let _ = std::fs::remove_file(audio_path);
    }
}

async fn groq_transcribe(
    chunk: &CloudChunk,
    model: &str,
    language: Option<&str>,
    key: &str,
    ctx: &RunCtx,
) -> Result<Value, AudioError> {
    let bytes = tokio::fs::read(&chunk.path).await.map_err(|_| {
        AudioError::new("audio_failed", "The audio section could not be read.")
    })?;
    let file_name = chunk
        .path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("chunk.wav")
        .to_string();
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(file_name)
        .mime_str("audio/wav")
        .map_err(|_| AudioError::new("audio_failed", "The audio section could not be sent."))?;
    let mut form = reqwest::multipart::Form::new()
        .text("model", model.to_string())
        .text("response_format", "verbose_json")
        .text("timestamp_granularities[]", "segment")
        .text("temperature", "0")
        .part("file", part);
    if let Some(language) = language {
        form = form.text("language", language.to_string());
    }
    let response = reqwest::Client::new()
        .post(GROQ_URL)
        .bearer_auth(key)
        .timeout(Duration::from_secs(180))
        .multipart(form)
        .send()
        .await
        .map_err(|error| {
            if error.is_connect() {
                let mut failure = AudioError::new(
                    "temporary",
                    "Groq could not establish a connection. Finished audio sections are saved.",
                );
                failure.retry_after = Some(30.0);
                failure
            } else if error.is_timeout() {
                AudioError::new(
                    "uncertain_timeout",
                    "Groq did not finish within the request limit. This section may have used quota. Retry manually; completed sections are saved.",
                )
            } else {
                AudioError::new(
                    "uncertain_request",
                    "The Groq connection was interrupted. This section may have used quota. Retry manually; completed sections are saved.",
                )
            }
        })?;
    if ctx.cancelled() {
        return Err(AudioError::new(
            "cancelled",
            "Audio processing was cancelled. An already sent transcription request may still use quota.",
        ));
    }
    if !response.status().is_success() {
        return Err(http_error(response.status().as_u16(), response.headers(), "Groq"));
    }
    response.json::<Value>().await.map_err(|_| {
        AudioError::new("invalid_output", "Groq did not return a readable transcription.")
    })
}

async fn transcribe_groq(
    audio_path: &Path,
    work_dir: &Path,
    approval: &Value,
    source: &str,
    approved: &Approved,
    ctx: &RunCtx,
) -> Result<Value, AudioError> {
    let model = approved.model.clone();
    let Some(key) = crate::credentials::get("groq") else {
        return Err(AudioError::new(
            "authentication",
            "Configure a Groq API key before audio transcription.",
        ));
    };
    let language = requested_language(approval);
    std::fs::create_dir_all(work_dir).map_err(|_| {
        AudioError::new("audio_failed", "The job folder could not be created.")
    })?;
    let audio_hash = audio_hash(audio_path).await?;
    let signature = json!({
        "audio_hash": audio_hash,
        "model": model,
        "language": language.clone().unwrap_or_default(),
        "source": source,
    });
    let manifest_path = work_dir.join("audio-manifest.json");
    if manifest_path.exists() {
        let existing = read_json(&manifest_path, "audio manifest")?;
        if existing.get("signature") != Some(&signature) {
            return Err(AudioError::new(
                "checkpoint_mismatch",
                "Saved audio belongs to another source or model. Start a new generation to change transcription settings.",
            ));
        }
        let completed = work_dir.join("transcript.json");
        if completed.exists() {
            return read_json(&completed, "audio transcript");
        }
    }
    let chunks = prepare_chunks(audio_path, work_dir, ctx).await?;
    let manifest = json!({
        "signature": signature,
        "chunks": chunks.iter().map(|chunk| json!({
            "index": chunk.index,
            "path": chunk.path.to_string_lossy(),
            "offset": chunk.offset,
            "duration": chunk.duration,
            "core_start": chunk.core_start,
            "core_end": chunk.core_end,
        })).collect::<Vec<_>>(),
    });
    let _ = atomic_json(&manifest_path, &manifest);
    let response_dir = work_dir.join("responses");
    std::fs::create_dir_all(&response_dir).map_err(|_| {
        AudioError::new("audio_failed", "The response folder could not be created.")
    })?;
    let mut responses = Vec::new();
    let mut detected_language = language.clone().unwrap_or_else(|| "unknown".into());
    for chunk in &chunks {
        if ctx.cancelled() {
            return Err(AudioError::cancelled());
        }
        let response_path = response_dir.join(format!("chunk-{:05}.json", chunk.index));
        let body = if response_path.exists() {
            read_json(&response_path, "audio response")?
        } else {
            ctx.say(format!(
                "Transcribing audio section {} of {}",
                chunk.index + 1,
                chunks.len()
            ));
            let body = groq_transcribe(chunk, &model, language.as_deref(), &key, ctx).await?;
            validate_response(&body, chunk)?;
            let _ = atomic_json(&response_path, &body);
            body
        };
        validate_response(&body, chunk)?;
        if let Some(value) = body
            .get("language")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            detected_language = value.to_string();
        }
        responses.push(body);
    }
    let (snippets, warnings) = merge_chunks(&chunks, &responses)?;
    let video_id = video_id_of(source);
    let url = video_id
        .as_ref()
        .map(|value| format!("https://www.youtube.com/watch?v={value}"));
    let audio_duration = chunks
        .iter()
        .map(|chunk| chunk.offset + chunk.duration)
        .fold(0.0, f64::max);
    let mut metadata = Map::new();
    metadata.insert("provider".into(), json!("groq"));
    metadata.insert("model".into(), json!(model));
    metadata.insert("audio_hash".into(), json!(audio_hash));
    metadata.insert(
        "requested_source_language".into(),
        json!(requested_language(approval).unwrap_or_default()),
    );
    metadata.insert("warnings".into(), json!(warnings));
    metadata.insert(
        "billing_note".into(),
        json!("Free account status is owner-confirmed; Groq account billing cannot be enforced by this request."),
    );
    metadata.insert("audio_duration".into(), json!(audio_duration));
    metadata.insert(
        "temporary_audio_retention".into(),
        json!("Successful managed audio is deleted by default; failed audio is eligible for local cleanup after 24 hours on worker activity. User originals are preserved."),
    );
    let transcript = crate::transcript_value(
        source,
        video_id.as_deref(),
        url.as_deref(),
        &format!("Audio transcript · {source}"),
        &detected_language,
        "audio",
        snippets,
        metadata,
        None,
        None,
    )
    .map_err(|_| AudioError::new("invalid_output", "Groq returned invalid text."))?;
    let _ = atomic_json(&work_dir.join("transcript.json"), &transcript);
    if !approved.retain_audio {
        for chunk in &chunks {
            let _ = std::fs::remove_file(&chunk.path);
        }
        remove_managed_audio(audio_path, work_dir);
    }
    Ok(transcript)
}

async fn transcribe_audio(
    audio_path: &Path,
    work_dir: &Path,
    approval: &Value,
    source: &str,
    approved: &Approved,
    ctx: &RunCtx,
) -> Result<Value, AudioError> {
    match approved.provider.as_str() {
        "soniox" => transcribe_soniox(audio_path, work_dir, approval, source, approved, ctx).await,
        "local" => transcribe_local(audio_path, work_dir, approval, source, ctx).await,
        _ => transcribe_groq(audio_path, work_dir, approval, source, approved, ctx).await,
    }
}

/// The command line for one batch run of the local engine. There is no language option on purpose (change
/// qwen-q8-model, D3): a forced language made the model write English speech as Vietnamese, while the engine's own
/// detection kept English terms in English and read Vietnamese the same. The caption language in Settings is still
/// recorded in the transcript, but it does not steer the speech model.
fn engine_arguments(model: &Path, list: &Path) -> Vec<std::ffi::OsString> {
    vec![
        "-m".into(),
        model.into(),
        "--batch".into(),
        list.into(),
        "--batch-jsonl".into(),
        "-q".into(),
    ]
}

/// One batch run transcribes every missing section; saved responses let a
/// retry skip the work that already finished.
async fn transcribe_sections(
    engine: &crate::speech::Engine,
    model: &Path,
    chunks: &[(f64, f64)],
    files: &[PathBuf],
    work_dir: &Path,
    ctx: &RunCtx,
) -> Result<Vec<Value>, AudioError> {
    let response_dir = work_dir.join("responses");
    std::fs::create_dir_all(&response_dir).map_err(|_| {
        AudioError::new("audio_failed", "The audio response folder could not be created.")
    })?;
    let mut responses: Vec<Option<Value>> = vec![None; chunks.len()];
    let mut missing = Vec::new();
    for (index, _) in chunks.iter().enumerate() {
        let path = response_dir.join(format!("qwen-chunk-{index:05}.json"));
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                responses[index] = Some(value);
                continue;
            }
        }
        missing.push(index);
    }
    if !missing.is_empty() {
        let batch_dir = std::env::temp_dir().join(format!("distill-asr-{}", crate::random_hex(8)));
        std::fs::create_dir_all(&batch_dir).map_err(|_| {
            AudioError::new("audio_failed", "The audio working folder could not be created.")
        })?;
        let mut list = String::new();
        for index in &missing {
            list.push_str(&files[*index].to_string_lossy());
            list.push('\n');
        }
        let list_path = batch_dir.join("batch.txt");
        std::fs::write(&list_path, list).map_err(|_| {
            AudioError::new("audio_failed", "The audio working folder could not be written.")
        })?;
        let mut command = tokio::process::Command::new(&engine.program);
        command
            .args(engine_arguments(model, &list_path))
            // Never left to the program: it would take weak built-in graphics when it can (AC-11).
            .args(engine.device.args())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        hide_window(&mut command);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&batch_dir);
                return Err(AudioError::new(
                    "missing_dependency",
                    "The local speech engine could not start. Reinstall the app.",
                ));
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stderr_reader = tokio::spawn(async move {
            let mut text = String::new();
            if let Some(mut stream) = stderr {
                let _ = stream.read_to_string(&mut text).await;
            }
            text
        });
        let mut seen = 0usize;
        let mut unsupported_language = false;
        let started = Instant::now();
        let duration = chunks
            .last()
            .map(|chunk| chunk.1)
            .unwrap_or_default()
            .max(60.0);
        let deadline = Duration::from_secs_f64((duration * 4.0).max(1800.0));
        if let Some(stdout) = stdout {
            let mut lines = BufReader::new(stdout).lines();
            loop {
                tokio::select! {
                    line = lines.next_line() => {
                        let Ok(Some(line)) = line else { break };
                        let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
                        let Some(file) = value.get("file").and_then(Value::as_str) else { continue };
                        let Some(index) = missing.iter().copied().find(|index| {
                            files[*index].to_string_lossy().as_ref() == file
                        }) else { continue };
                        unsupported_language |= value.get("error").and_then(Value::as_str)
                            == Some(crate::speech::UNSUPPORTED_LANGUAGE);
                        if value.get("text").and_then(Value::as_str).is_some() {
                            responses[index] = Some(json!({
                                "text": value.get("text").cloned().unwrap_or(Value::Null),
                                "language": value
                                    .get("raw_text")
                                    .and_then(Value::as_str)
                                    .and_then(detected_language),
                            }));
                            seen += 1;
                            ctx.say(format!(
                                "Transcribing audio on this computer: section {seen} of {}",
                                missing.len()
                            ));
                        }
                    }
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {
                        if ctx.cancelled() {
                            let _ = child.kill().await;
                            let _ = stderr_reader.await;
                            let _ = std::fs::remove_dir_all(&batch_dir);
                            return Err(AudioError::cancelled());
                        }
                        if started.elapsed() > deadline {
                            let _ = child.kill().await;
                            let _ = stderr_reader.await;
                            let _ = std::fs::remove_dir_all(&batch_dir);
                            return Err(AudioError::new(
                                "timeout",
                                "Local transcription took too long. Retry, or choose a cloud service in Settings.",
                            ));
                        }
                    }
                }
            }
        }
        let status = child.wait().await;
        let stderr = stderr_reader.await.unwrap_or_default();
        let _ = std::fs::remove_dir_all(&batch_dir);
        let success = status.as_ref().map(|value| value.success()).unwrap_or(false);
        if !success {
            let tail: Vec<String> = stderr
                .lines()
                .rev()
                .take(3)
                .map(str::to_string)
                .collect();
            return Err(AudioError {
                code: "provider_failed".into(),
                message: "Local transcription stopped before finishing".to_string(),
                retry_after: None,
                diagnostics: json!({
                    "tool": "transcribe-cli",
                    "exit_code": status.as_ref().ok().and_then(|value| value.code()),
                    "error_lines": tail,
                    // Another engine version would not know the language either (AC-05).
                    "reason": unsupported_language.then_some(crate::speech::UNSUPPORTED_LANGUAGE),
                }),
            });
        }
        for index in &missing {
            let Some(response) = responses[*index].clone() else {
                return Err(AudioError::new(
                    "invalid_output",
                    "Local transcription did not return text for every audio section.",
                ));
            };
            let path = response_dir.join(format!("qwen-chunk-{index:05}.json"));
            let _ = atomic_json(&path, &response);
        }
    }
    Ok(responses.into_iter().map(|value| value.unwrap_or(Value::Null)).collect())
}

async fn transcribe_local(
    audio_path: &Path,
    work_dir: &Path,
    approval: &Value,
    source: &str,
    ctx: &RunCtx,
) -> Result<Value, AudioError> {
    std::fs::create_dir_all(work_dir).map_err(|_| {
        AudioError::new("audio_failed", "The job folder could not be created.")
    })?;
    let language = requested_language(approval);
    let audio_hash = audio_hash(audio_path).await?;
    // The approval names the model (`validate_approval` let only a known one through).
    let spec = chosen_local_model(approval.get("model").and_then(Value::as_str));
    let signature = json!({
        "audio_hash": audio_hash,
        "provider": "local",
        "model": spec.id,
        "language": language.clone().unwrap_or_default(),
        "source": source,
    });
    let state_path = work_dir.join("local-state.json");
    let completed = work_dir.join("transcript.json");
    if state_path.exists() {
        let matches = std::fs::read_to_string(&state_path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| value.get("signature").cloned())
            .map(|value| value == signature)
            .unwrap_or(false);
        if !matches {
            let saved_model = std::fs::read_to_string(&state_path)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|value| value.pointer("/signature/model").and_then(Value::as_str).map(str::to_string));
            if saved_model.as_deref() == Some(LEGACY_LOCAL_MODEL) {
                return Err(AudioError::new(
                    "checkpoint_mismatch",
                    "Saved audio was transcribed with the earlier local speech model (Q4_K_M), which is no longer used, so it is not reused. Start a new generation to transcribe it with the new model (Q8_0).",
                ));
            }
            return Err(AudioError::new(
                "checkpoint_mismatch",
                "Saved audio belongs to another source or model. Start a new generation to change transcription settings.",
            ));
        }
        if let Ok(text) = std::fs::read_to_string(&completed) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                if value.get("snippets").and_then(Value::as_array).is_some() {
                    return Ok(value);
                }
            }
        }
    }
    let _ = atomic_json(&state_path, &json!({"signature": signature}));

    let duration = probe_duration(audio_path, ctx).await?;
    let speech = speech_spans_of(audio_path, duration, ctx).await;
    if ctx.cancelled() {
        return Err(AudioError::cancelled());
    }
    if speech.is_empty() {
        return Err(AudioError::new(
            "audio_failed",
            "No speech could be transcribed. Import a transcript or try a different source.",
        ));
    }
    let chunks = plan_chunks(duration, &speech);
    if chunks.is_empty() {
        return Err(AudioError::new(
            "audio_failed",
            "No speech could be transcribed. Import a transcript or try a different source.",
        ));
    }
    ctx.say("Preparing audio sections for local transcription");
    let batch_dir = std::env::temp_dir().join(format!("distill-asr-{}", crate::random_hex(8)));
    std::fs::create_dir_all(&batch_dir).map_err(|_| {
        AudioError::new("audio_failed", "The audio working folder could not be created.")
    })?;
    let mut files = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        let path = batch_dir.join(format!("chunk-{index:05}.wav"));
        if let Err(error) = extract_chunk(audio_path, *chunk, &path, ctx).await {
            let _ = std::fs::remove_dir_all(&batch_dir);
            return Err(error);
        }
        files.push(path);
    }
    let result = if fixture_asr() {
        fixture_sections(&files)
    } else {
        let model = ensure_engine(spec, ctx).await?;
        // The engine in use, then the ones before it when it fails (change speech-engine-updates, AC-05).
        let (chunks, files, model) = (&chunks, &files, &model);
        crate::speech::Speech::current()
            .transcribe(&|message| ctx.say(message), |engine| async move {
                transcribe_sections(&engine, model, chunks, files, work_dir, ctx).await
            })
            .await
    };
    let _ = std::fs::remove_dir_all(&batch_dir);
    let responses = result?;

    let mut snippets = Vec::new();
    let mut languages: Vec<String> = Vec::new();
    for (index, response) in responses.iter().enumerate() {
        let Some(text) = response.get("text").and_then(Value::as_str) else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        if let Some(code) = response.get("language").and_then(Value::as_str) {
            languages.push(code.to_string());
        }
        let (start, end) = chunks[index];
        snippets.push(json!({
            "id": format!("s{:06}", snippets.len() + 1),
            "text": text,
            "start": start,
            "end": end,
            "duration": end - start,
            "timing_basis": "speech",
            "speaker": Value::Null,
        }));
    }
    if snippets.is_empty() {
        return Err(AudioError::new(
            "audio_failed",
            "No speech could be transcribed. Import a transcript or try a different source.",
        ));
    }
    let detected = languages
        .iter()
        .max_by_key(|value| languages.iter().filter(|other| *other == *value).count())
        .cloned()
        .or(language)
        .unwrap_or_else(|| "unknown".into());
    let video_id = video_id_of(source);
    let url = video_id
        .as_ref()
        .map(|value| format!("https://www.youtube.com/watch?v={value}"));
    let mut metadata = Map::new();
    metadata.insert("provider".into(), json!("local"));
    metadata.insert("model".into(), json!(spec.id));
    metadata.insert("audio_hash".into(), json!(audio_hash));
    metadata.insert(
        "requested_source_language".into(),
        json!(requested_language(approval).unwrap_or_default()),
    );
    metadata.insert("warnings".into(), json!(Vec::<String>::new()));
    metadata.insert("speaker_labels".into(), json!("none"));
    metadata.insert(
        "billing_note".into(),
        json!("Transcribed on this computer; nothing was uploaded or billed."),
    );
    metadata.insert("audio_duration".into(), json!(duration));
    metadata.insert(
        "temporary_audio_retention".into(),
        json!("Successful managed audio is deleted by default; failed audio is eligible for cleanup after 24 hours on worker activity. User originals are preserved."),
    );
    metadata.insert(
        "timing_note".into(),
        json!("Local speech timing follows voice-activity boundaries and is approximate."),
    );
    let transcript = crate::transcript_value(
        source,
        video_id.as_deref(),
        url.as_deref(),
        &format!("Audio transcript · {source}"),
        &detected,
        "audio",
        snippets,
        metadata,
        None,
        None,
    )
    .map_err(|_| AudioError::new("invalid_output", "Local transcription returned invalid text."))?;
    let _ = atomic_json(&completed, &transcript);
    let _ = atomic_json(
        &state_path,
        &json!({"signature": signature, "completed": true}),
    );
    if approval.get("retain_audio").and_then(Value::as_bool) != Some(true) {
        if let Ok(entries) = std::fs::read_dir(work_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name.starts_with("source-audio."))
                    .unwrap_or(false)
                {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
    Ok(transcript)
}

/// Test builds only (change `local-sources`): local speech recognition is replaced by a reader of tones. Test
/// media are tones made by FFmpeg, not speech, so each prepared section is "heard" as the pitch of its tone. All
/// the real preparation (probe, silence detection, sections cut by FFmpeg from the chosen track) still runs; only
/// the model is replaced. A cargo test turns it on with `use_fixture_asr`; the browser-test engine has it on
/// with its test switch.
#[cfg(test)]
static FIXTURE_ASR: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
pub fn use_fixture_asr() {
    FIXTURE_ASR.store(true, Ordering::SeqCst);
}

fn fixture_asr() -> bool {
    #[cfg(feature = "test-fixtures")]
    if crate::test_hooks::enabled() {
        return true;
    }
    #[cfg(test)]
    if FIXTURE_ASR.load(Ordering::SeqCst) {
        return true;
    }
    false
}

/// The pitch of a 16-bit mono WAV section, from its zero crossings, rounded to 10 Hz.
fn tone_pitch(path: &Path) -> Option<u32> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let (mut at, mut rate, mut data) = (12usize, 0u32, None);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = at + 8;
        if id == b"fmt " && body + 8 <= bytes.len() {
            rate = u32::from_le_bytes(bytes[body + 4..body + 8].try_into().ok()?);
        } else if id == b"data" {
            data = Some(&bytes[body..(body + size).min(bytes.len())]);
            break;
        }
        at = body + size + (size & 1);
    }
    let data = data?;
    let samples: Vec<i16> = data.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
    if rate == 0 || samples.len() < 2 {
        return None;
    }
    let crossings = samples.windows(2).filter(|pair| (pair[0] < 0) != (pair[1] < 0)).count() as f64;
    let seconds = samples.len() as f64 / rate as f64;
    let hertz = crossings / 2.0 / seconds;
    Some(((hertz / 10.0).round() * 10.0) as u32)
}

fn fixture_sections(files: &[PathBuf]) -> Result<Vec<Value>, AudioError> {
    Ok(files
        .iter()
        .map(|file| match tone_pitch(file) {
            Some(hertz) => json!({"text": format!("A steady tone at about {hertz} hertz."), "language": "en"}),
            None => json!({"text": ""}),
        })
        .collect())
}

pub async fn transcribe_file(
    audio_path: &Path,
    work_dir: &Path,
    approval: &Value,
    ctx: &RunCtx,
) -> Result<Value, AudioError> {
    let source = approval.get("source").and_then(Value::as_str).unwrap_or_default();
    if !source.starts_with("import:") || source.len() <= "import:".len() {
        return Err(AudioError::new(
            "audio_approval",
            "Approve the imported audio source before transcription.",
        ));
    }
    let approved = validate_approval(approval, source)?;
    let speech = crate::speech::Speech::current();
    let _speech_files = hold_speech_files(&speech, &approved.provider, ctx).await?;
    ensure_ffmpeg(ctx).await?;
    transcribe_audio(audio_path, work_dir, approval, source, &approved, ctx).await
}

pub async fn transcribe_youtube(
    video_id: &str,
    work_dir: &Path,
    approval: &Value,
    ctx: &RunCtx,
) -> Result<Value, AudioError> {
    let video_id = video_id_of(video_id)
        .ok_or_else(|| AudioError::new("invalid_url", "Enter a valid YouTube video link."))?;
    let approved = validate_approval(approval, &video_id)?;
    let speech = crate::speech::Speech::current();
    let _speech_files = hold_speech_files(&speech, &approved.provider, ctx).await?;
    // Check the key or local engine before any media download.
    if approved.provider == "local" {
        if !fixture_asr() {
            ensure_engine(chosen_local_model(Some(&approved.model)), ctx).await?;
        }
    } else if crate::credentials::get(&approved.provider).is_none() {
        let label = if approved.provider == "soniox" { "Soniox" } else { "Groq" };
        return Err(AudioError::new(
            "authentication",
            &format!("Configure a {label} API key before downloading audio."),
        ));
    }
    ensure_ffmpeg(ctx).await?;
    std::fs::create_dir_all(work_dir).map_err(|_| {
        AudioError::new("audio_failed", "The job folder could not be created.")
    })?;
    cleanup_temporary_audio(work_dir);
    let model = approval.get("model").and_then(Value::as_str).unwrap_or_default();
    let language = requested_language(approval).unwrap_or_default();
    let completed = work_dir.join("transcript.json");
    if let Ok(text) = std::fs::read_to_string(&completed) {
        if let Ok(saved) = serde_json::from_str::<Value>(&text) {
            let same = saved.get("source_id").and_then(Value::as_str) == Some(video_id.as_str())
                && saved
                    .get("metadata")
                    .and_then(|value| value.get("model"))
                    .and_then(Value::as_str)
                    == Some(model)
                && saved
                    .get("metadata")
                    .and_then(|value| value.get("requested_source_language"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    == language;
            if same && saved.get("snippets").and_then(Value::as_array).is_some() {
                return Ok(saved);
            }
        }
    }
    let mut audio: Vec<PathBuf> = std::fs::read_dir(work_dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .map(|name| name.starts_with("source-audio."))
                        .unwrap_or(false)
                        && path
                            .extension()
                            .and_then(|value| value.to_str())
                            .map(|value| AUDIO_EXTENSIONS.contains(&value.to_lowercase().as_str()))
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    audio.sort();
    let path = match audio.into_iter().next() {
        Some(path) => path,
        None => {
            ctx.say("Downloading approved audio");
            download_audio(&video_id, work_dir, ctx).await?
        }
    };
    transcribe_audio(&path, work_dir, approval, &video_id, &approved, ctx).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Change speech-engine-updates (AC-05, AC-11): the real batch run against the stub engine.
    #[tokio::test]
    async fn each_local_run_names_the_processor_and_an_unsupported_language_is_told_apart() {
        let folder = std::env::temp_dir().join(format!("distill-asr-test-{}", crate::random_hex(8)));
        let clip = folder.join("chunk-00000.wav");
        let (progress, _messages) = tokio::sync::mpsc::unbounded_channel();
        let ctx = RunCtx { cancel: Arc::new(AtomicBool::new(false)), progress };
        for mode in ["", "unsupported"] {
            let engine_folder = folder.join(format!("engine-{mode}"));
            std::fs::create_dir_all(&engine_folder).unwrap();
            let program = engine_folder.join("transcribe-cli.exe");
            std::fs::copy(crate::speech::tests::stub_engine(), &program).unwrap();
            std::fs::write(engine_folder.join("transcribe.dll"), mode).unwrap();
            std::fs::write(&clip, b"clip").unwrap();
            let engine = crate::speech::Engine { program, device: crate::speech::Device::Cpu };
            let work = folder.join(format!("work-{mode}"));
            let files = [clip.clone()];
            let result = transcribe_sections(&engine, &clip, &[(0.0, 5.0)], &files, &work, &ctx).await;
            let calls = std::fs::read_to_string(engine_folder.join("calls.log")).unwrap();
            // No language is named to the local engine (change qwen-q8-model, D3).
            assert!(calls.contains("--batch-jsonl -q --backend cpu") && !calls.contains(" -l "), "{calls}");
            if mode.is_empty() {
                assert!(result.unwrap()[0]["text"].as_str().unwrap().contains("fellow Americans"));
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.code, "provider_failed");
                assert_eq!(error.diagnostics["reason"], crate::speech::UNSUPPORTED_LANGUAGE);
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn plans_chunks_at_silence() {
        let speech = [(0.0, 12.0), (12.8, 27.0), (27.4, 45.0), (46.0, 70.0)];
        let chunks = plan_chunks(70.0, &speech);
        assert_eq!(chunks[0], (0.0, 27.0));
        assert_eq!(chunks[1], (27.4, 67.4));
        assert_eq!(chunks[2], (67.4, 70.0));
        assert!(chunks.iter().all(|(start, end)| end > start));
        assert!(chunks.iter().all(|(start, end)| end - start <= MAX_CHUNK_SECONDS + 0.01));
    }

    #[test]
    fn cuts_a_long_speech_span_at_the_limit() {
        let chunks = plan_chunks(100.0, &[(0.0, 100.0)]);
        assert_eq!(chunks[0], (0.0, 40.0));
        assert_eq!(chunks[1], (40.0, 80.0));
        assert_eq!(chunks[2], (80.0, 100.0));
    }

    #[test]
    fn reads_silence_detection_output() {
        let text = "[silencedetect @ 000] silence_start: 23.58\n[silencedetect @ 000] silence_end: 25.6 | silence_duration: 2.02\n[silencedetect @ 000] silence_start: 90.0\n";
        let spans = silence_spans(text, 100.0);
        assert_eq!(spans, vec![(23.58, 25.6), (90.0, 100.0)]);
    }

    #[test]
    fn maps_detected_language_names() {
        assert_eq!(detected_language("language Vietnamese<asr_text>xin chào"), Some("vi".into()));
        assert_eq!(detected_language("language English<asr_text>hello"), Some("en".into()));
        assert_eq!(detected_language("hello"), None);
    }

    #[test]
    fn plans_cloud_chunks_like_python() {
        let chunks = cloud_chunks(1300.0);
        assert_eq!(chunks[0], (0, 0.0, 603.0, 0.0, 600.0));
        assert_eq!(chunks[1], (1, 597.0, 606.0, 600.0, 1200.0));
        assert_eq!(chunks[2], (2, 1197.0, 103.0, 1200.0, 1300.0));
        assert_eq!(cloud_chunks(0.0).len(), 0);
    }

    #[test]
    fn groups_soniox_speaker_turns() {
        let tokens = vec![
            json!({"text": "Hello", "start_ms": 0, "end_ms": 500, "speaker": 1, "confidence": 0.9}),
            json!({"text": " there.", "start_ms": 500, "end_ms": 900, "speaker": 1, "confidence": 0.9}),
            json!({"text": "Hi.", "start_ms": 4000, "end_ms": 4500, "speaker": 2, "confidence": 0.4}),
        ];
        let (snippets, warnings, speakers) = soniox_snippets(&tokens).unwrap();
        assert_eq!(snippets.len(), 2);
        assert_eq!(snippets[0]["text"], "Hello there.");
        assert_eq!(snippets[1]["speaker"], "Speaker 2");
        assert_eq!(speakers, 2);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn validates_soniox_models_and_overlap_repeats() {
        assert!(soniox_model_ok("stt-async-v5"));
        assert!(soniox_model_ok("stt-async-v5.1-beta"));
        assert!(!soniox_model_ok("whisper-large-v3"));
        assert!(similar("hello world this is a test", "hello world this is a test"));
        assert!(!similar("hello world", "completely different words here"));
    }

    // ---- change cohere-speech ----

    /// The values are the ones on the upstream file page (huggingface.co/handy-computer/cohere-transcribe-2.0-gguf,
    /// checked 2026-12-31) and were matched by hashing the downloaded file.
    #[test]
    fn the_cohere_model_is_named_by_its_upstream_file() {
        assert_eq!(COHERE.id, "cohere-transcribe-2.0-q8");
        assert_eq!(COHERE.size, 2_352_361_856);
        assert_eq!(COHERE.sha256, "5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca");
        assert_eq!(
            COHERE.url,
            "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/main/cohere-transcribe-2.0-Q8_0.gguf"
        );
        for model in LOCAL_MODELS {
            assert!(model.url.ends_with(&format!("/{}", model.file)));
            assert_eq!(model.size_text(), format!("{:.1} GB", model.size as f64 / 1e9));
        }
    }

    #[test]
    fn an_approval_may_name_either_local_model() {
        for model in LOCAL_MODELS {
            let approved = validate_approval(&local_approval(model.id), "import:qw1").unwrap();
            assert_eq!(approved.model, model.id);
        }
        assert!(validate_approval(&local_approval("small"), "import:qw1").is_err());
    }

    /// Each model has its own file, and having one does not make the other ready.
    #[test]
    fn each_local_model_is_ready_only_by_its_own_file() {
        let _guard = MODEL_DIR_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let folder = scratch_dir("two");
        std::env::set_var("DISTILL_MODEL_DIR", &folder);
        std::fs::File::create(folder.join(COHERE.file)).unwrap().set_len(COHERE.size).unwrap();
        let ready = (model_ready(&COHERE), model_ready(&QWEN));
        std::env::remove_var("DISTILL_MODEL_DIR");
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(ready, (true, false));
    }

    // ---- change qwen-q8-model (QW1) ----

    /// Serialises the tests that point DISTILL_MODEL_DIR at a folder of their own.
    static MODEL_DIR_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn scratch_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("distill-qw1-{label}-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn local_approval(model: &str) -> Value {
        json!({
            "approved": true,
            "job_id": "job-qw1",
            "source": "import:qw1",
            "provider": "local",
            "model": model,
            "retain_audio": false,
            "source_language": "",
        })
    }

    /// AC-Q1, AC-Q2, AC-Q4. The expected values are the ones on the upstream file page
    /// (huggingface.co/handy-computer/Qwen3-ASR-1.7B-gguf, checked 2026-12-13), not read back from the code.
    #[test]
    fn model_constants_name_the_q8_file_and_agree() {
        assert_eq!(MODEL_FILE, "Qwen3-ASR-1.7B-Q8_0.gguf");
        assert_eq!(MODEL_SIZE, 2_185_030_624);
        assert_eq!(
            MODEL_SHA256,
            "9a0d81792dfea2d5f278b8a63deb3ea6e02139ce42c2301f32ea19c4f77526b7"
        );
        assert_eq!(
            MODEL_URL,
            "https://huggingface.co/handy-computer/Qwen3-ASR-1.7B-gguf/resolve/main/Qwen3-ASR-1.7B-Q8_0.gguf"
        );
        assert!(MODEL_URL.ends_with(&format!("/{MODEL_FILE}")));
        assert_eq!(MODEL_SHA256.len(), 64);
        // The size the person reads is the size the constant describes.
        assert_eq!(MODEL_SIZE_TEXT, format!("{:.1} GB", MODEL_SIZE as f64 / 1e9));
        assert_eq!(MODEL_SIZE_TEXT, "2.2 GB");
        // The 3600 s request limit still fits: 2.2 GB in an hour needs about 0.6 MB per second.
        assert!(MODEL_SIZE / 3600 < 1_000_000);
    }

    /// AC-Q3 (D2): the model has a new id, and the retired id is a different value.
    #[test]
    fn the_q8_model_has_its_own_id() {
        assert_eq!(LOCAL_MODEL, "qwen3-asr-1.7b-q8");
        assert_eq!(LEGACY_LOCAL_MODEL, "qwen3-asr-1.7b");
        assert_ne!(LOCAL_MODEL, LEGACY_LOCAL_MODEL);
    }

    /// AC-Q3: an approval made under the old id is refused with a message that says why; the new id passes.
    #[test]
    fn an_approval_under_the_old_model_id_is_refused() {
        let error = validate_approval(&local_approval(LEGACY_LOCAL_MODEL), "import:qw1")
            .err()
            .expect("the old model id must be refused");
        assert_eq!(error.code, "audio_approval");
        assert!(error.message.contains("Q4_K_M"), "message: {}", error.message);
        assert!(error.message.contains("Q8_0"), "message: {}", error.message);
        assert!(error.message.contains("Approve"), "message: {}", error.message);
        let approved = validate_approval(&local_approval(LOCAL_MODEL), "import:qw1").unwrap();
        assert_eq!(approved.model, LOCAL_MODEL);
    }

    fn write_saved_job(work_dir: &Path, audio: &Path, model: &str) {
        use sha2::Digest;
        let hash = format!("{:x}", sha2::Sha256::digest(std::fs::read(audio).unwrap()));
        let signature = json!({
            "audio_hash": hash,
            "provider": "local",
            "model": model,
            "language": "",
            "source": "import:qw1",
        });
        std::fs::create_dir_all(work_dir.join("responses")).unwrap();
        std::fs::write(
            work_dir.join("local-state.json"),
            json!({"signature": signature}).to_string(),
        )
        .unwrap();
        std::fs::write(
            work_dir.join("responses").join("qwen-chunk-00000.json"),
            json!({"text": "OLD MODEL TEXT"}).to_string(),
        )
        .unwrap();
        std::fs::write(
            work_dir.join("transcript.json"),
            json!({"snippets": [{"id": "s000001", "text": "OLD MODEL TEXT"}]}).to_string(),
        )
        .unwrap();
    }

    fn test_ctx() -> RunCtx {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move { while receiver.recv().await.is_some() {} });
        RunCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: sender,
        }
    }

    /// AC-Q3: a job folder saved under the old model id is not reused, neither its finished transcript nor its
    /// chunk answers. The person is told to start a new generation. The same folder under the new id is reused,
    /// so the refusal comes from the id alone.
    #[tokio::test]
    async fn saved_work_under_the_old_model_id_is_never_reused() {
        let folder = scratch_dir("saved");
        let audio = folder.join("talk.wav");
        std::fs::write(&audio, b"not real audio, only hashed").unwrap();

        let old_job = folder.join("old-job");
        write_saved_job(&old_job, &audio, LEGACY_LOCAL_MODEL);
        let error = transcribe_local(&audio, &old_job, &local_approval(LOCAL_MODEL), "import:qw1", &test_ctx())
            .await
            .err()
            .expect("saved work from the old model must be refused");
        assert_eq!(error.code, "checkpoint_mismatch");
        assert!(error.message.contains("Q4_K_M"), "message: {}", error.message);
        assert!(error.message.contains("new generation"), "message: {}", error.message);
        // Nothing was rewritten to look like the new model's work.
        let state = std::fs::read_to_string(old_job.join("local-state.json")).unwrap();
        assert!(state.contains(LEGACY_LOCAL_MODEL) && !state.contains("-q8"), "state: {state}");

        let new_job = folder.join("new-job");
        write_saved_job(&new_job, &audio, LOCAL_MODEL);
        let reused = transcribe_local(&audio, &new_job, &local_approval(LOCAL_MODEL), "import:qw1", &test_ctx())
            .await
            .expect("saved work under the current id is reused");
        assert_eq!(reused["snippets"][0]["text"], "OLD MODEL TEXT");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// AC-Q4 (D4): `model_ready()` is true only for the Q8_0 file at its exact size. A Q4_K_M file, even one of
    /// its own exact size, is never ready and is left where it is. Sparse files stand in for the real weights.
    #[test]
    fn only_the_q8_file_makes_the_model_ready() {
        let _guard = MODEL_DIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let folder = scratch_dir("ready");
        let previous = std::env::var("DISTILL_MODEL_DIR").ok();
        std::env::set_var("DISTILL_MODEL_DIR", &folder);

        let old_file = folder.join("Qwen3-ASR-1.7B-Q4_K_M.gguf");
        std::fs::File::create(&old_file)
            .unwrap()
            .set_len(1_319_830_496)
            .unwrap();
        let only_old = model_ready(&QWEN);
        let old_still_there = old_file.metadata().map(|meta| meta.len()).ok();

        let q8 = folder.join("Qwen3-ASR-1.7B-Q8_0.gguf");
        std::fs::File::create(&q8).unwrap().set_len(2_185_030_623).unwrap();
        let wrong_size = model_ready(&QWEN);
        std::fs::File::create(&q8).unwrap().set_len(2_185_030_624).unwrap();
        let right_size = model_ready(&QWEN);

        match previous {
            Some(value) => std::env::set_var("DISTILL_MODEL_DIR", value),
            None => std::env::remove_var("DISTILL_MODEL_DIR"),
        }
        let _ = std::fs::remove_dir_all(&folder);
        assert!(!only_old, "a Q4_K_M file alone must not count as ready");
        assert_eq!(old_still_there, Some(1_319_830_496), "the Q4_K_M file must be left untouched");
        assert!(!wrong_size, "a Q8_0 file of the wrong size is not ready");
        assert!(right_size, "the Q8_0 file at its exact size is ready");
    }

    /// AC-Q4 (D4): the download message gives the size and, only when an old Q4_K_M file is on the disk, says
    /// that it is no longer used and can be deleted.
    #[test]
    fn the_download_message_states_the_size_and_the_old_file() {
        let plain = download_message(&QWEN, None);
        assert!(plain.contains("2.2 GB"), "message: {plain}");
        assert!(!plain.contains("delete"), "message: {plain}");
        let old = PathBuf::from("C:\\models\\Qwen3-ASR-1.7B-Q4_K_M.gguf");
        let with_old = download_message(&QWEN, Some(&old));
        assert!(with_old.contains("2.2 GB"), "message: {with_old}");
        assert!(with_old.contains("can be deleted"), "message: {with_old}");
        assert!(with_old.contains("Qwen3-ASR-1.7B-Q4_K_M.gguf"), "message: {with_old}");
    }

    /// AC-Q7 (D3): the local engine is never given a language hint. On the same Q8_0 model a forced `vi` turned
    /// English speech into Vietnamese (evidence: qw1-evidence/q7-english-hint-vi) and changed almost nothing on
    /// Vietnamese speech, so the engine detects the language itself, whatever the Settings caption language says.
    #[test]
    fn the_local_engine_is_never_given_a_language_hint() {
        let model = Path::new("model.gguf");
        let list = Path::new("batch.txt");
        let arguments: Vec<String> = engine_arguments(model, list)
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        assert!(
            !arguments.iter().any(|value| value == "-l" || value == "--language"),
            "arguments: {arguments:?}"
        );
        // The rest of the command line stays as it was.
        assert_eq!(
            arguments,
            ["-m", "model.gguf", "--batch", "batch.txt", "--batch-jsonl", "-q"]
        );
    }

    /// Live check: set DISTILL_AUDIO, DISTILL_AUDIO_WORK, DISTILL_MODEL_DIR and
    /// DISTILL_TRANSCRIBE, then `cargo test local_audio_live -- --ignored --nocapture`.
    /// DISTILL_AUDIO_LANG (for example `vi`) asks for a language hint, as the person's Settings can.
    #[tokio::test]
    #[ignore]
    async fn local_audio_live() {
        let path = PathBuf::from(std::env::var("DISTILL_AUDIO").unwrap());
        let work_dir = PathBuf::from(std::env::var("DISTILL_AUDIO_WORK").unwrap());
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(message) = receiver.recv().await {
                println!("{message}");
            }
        });
        let ctx = RunCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: sender,
        };
        let approval = json!({
            "approved": true,
            "job_id": "test",
            "source": "import:test",
            "provider": "local",
            "model": LOCAL_MODEL,
            "retain_audio": false,
            "source_language": std::env::var("DISTILL_AUDIO_LANG").unwrap_or_default(),
        });
        let started = std::time::Instant::now();
        let result = transcribe_file(&path, &work_dir, &approval, &ctx).await;
        println!("WALL_SECONDS {:.1}", started.elapsed().as_secs_f64());
        println!("{}", serde_json::to_string_pretty(&result.unwrap()).unwrap());
    }

    /// Live check: set DISTILL_AUDIO and DISTILL_AUDIO_WORK, then
    /// `cargo test soniox_live -- --ignored --nocapture`. Uses the saved key
    /// and submits one paid request for the sample.
    #[tokio::test]
    #[ignore]
    async fn soniox_live() {
        let path = PathBuf::from(std::env::var("DISTILL_AUDIO").unwrap());
        let work_dir = PathBuf::from(std::env::var("DISTILL_AUDIO_WORK").unwrap());
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(message) = receiver.recv().await {
                println!("{message}");
            }
        });
        let ctx = RunCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: sender,
        };
        let approval = json!({
            "approved": true,
            "job_id": "test",
            "source": "import:test",
            "provider": "soniox",
            "model": "stt-async-v5",
            "paid_approved": true,
            "retain_audio": false,
            "source_language": "",
        });
        let result = transcribe_file(&path, &work_dir, &approval, &ctx).await;
        println!("{}", serde_json::to_string_pretty(&result.unwrap()).unwrap());
    }

    /// Live check: set DISTILL_VIDEO, DISTILL_AUDIO_WORK, DISTILL_MODEL_DIR,
    /// DISTILL_TRANSCRIBE and DISTILL_YTDLP, then `cargo test local_youtube_live -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn local_youtube_live() {
        let video_id = std::env::var("DISTILL_VIDEO").unwrap();
        let work_dir = PathBuf::from(std::env::var("DISTILL_AUDIO_WORK").unwrap());
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(message) = receiver.recv().await {
                println!("{message}");
            }
        });
        let ctx = RunCtx {
            cancel: Arc::new(AtomicBool::new(false)),
            progress: sender,
        };
        let approval = json!({
            "approved": true,
            "job_id": "test",
            "source": video_id,
            "provider": "local",
            "model": LOCAL_MODEL,
            "retain_audio": false,
            "source_language": "",
        });
        let result = transcribe_youtube(&video_id, &work_dir, &approval, &ctx).await;
        println!("{}", serde_json::to_string_pretty(&result.unwrap()).unwrap());
    }
}
