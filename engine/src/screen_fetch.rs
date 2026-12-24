//! Getting the pictures of a video (change `video-analysis`, task F2): the storyboard sheets
//! for the cheap look, and one 1280x720 frame for each chosen moment.
//!
//! Method, as V0a measured it (`docs/changes/video-analysis.md`, "V0a result"):
//! - sheets: `yt-dlp -J` lists them (formats `sb*`); each sheet is one small picture on
//!   `*.ytimg.com`; FFmpeg decodes it to raw YUV on a pipe, `storyboard` computes the rest;
//! - frames: `yt-dlp -f "bv[height<=720][vcodec^=avc1]" --download-sections "*START-END"`
//!   gets a clip of 5 s around the moment, FFmpeg cuts one frame at 1280x720.
//!
//! Safety: every tool gets its arguments as a list (no shell); the video id is checked before
//! it is put in a URL; a sheet is fetched only from `https://*.ytimg.com`; FFmpeg reads local
//! files only. Every file lives in a `ScreenTemp` folder, which deletes itself when it is
//! dropped, also after an error. Nothing here is called by a job yet, and no model is called.

// Nothing is wired into a job yet (task F2). Remove this line when the pipeline calls the module.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::io::AsyncReadExt;

use crate::downloader;
use crate::storyboard::{self, Picture, Tile};

/// The video stream V0a fetched 19 of 19 times: H.264, at most 720 lines.
pub const VIDEO_FORMAT: &str = "bv[height<=720][vcodec^=avc1]";
/// A clip runs from 2 s before the moment to 3 s after it (V0a).
pub const CLIP_BEFORE_SECONDS: f64 = 2.0;
pub const CLIP_AFTER_SECONDS: f64 = 3.0;
/// The frame is 1280x720. A video of another shape is fitted inside it with its own aspect
/// ratio and centred on black, so printed text is never stretched. A 16:9 video fills the frame.
pub const FRAME_FILTER: &str = "scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2";

/// The storyboard interval V0a measured is 10 s (yt-dlp reports 9.84 to 9.96 s). Another
/// interval is not supported: the time of a tile would be unknown.
pub const INTERVAL_SECONDS: std::ops::RangeInclusive<f64> = 9.0..=10.5;
pub const MAX_SHEETS: usize = 500;
/// The most tiles a look keeps: one for each 9 s (the shortest interval read) of 48 hours, the longest video whose
/// moments can be fetched (MAX_SECOND). A look keeps about 3 KB for a tile, so this is about 55 MB at the most.
pub const MAX_TILES: usize = 48 * 3600 / 9;
pub const MAX_SHEET_BYTES: usize = 4 * 1024 * 1024;
/// The decoded form of one sheet (a 960x540 sheet is 0.8 MB).
const MAX_SHEET_PICTURE_BYTES: usize = 16 * 1024 * 1024;
const MAX_LISTING_BYTES: usize = 64 * 1024 * 1024;
const MAX_ERROR_BYTES: usize = 64 * 1024;
/// The longest video a moment can lie in.
const MAX_SECOND: f64 = 48.0 * 3600.0;

const LISTING_TIMEOUT: Duration = Duration::from_secs(90);
const SHEET_TIMEOUT: Duration = Duration::from_secs(60);
const DECODE_TIMEOUT: Duration = Duration::from_secs(30);
const SECTION_TIMEOUT: Duration = Duration::from_secs(180);
const CUT_TIMEOUT: Duration = Duration::from_secs(60);

/// Why pictures could not be fetched. One value for each cause; the caller decides what the
/// reader is told (spec point 11: the speech piece is delivered, with one line that says why).
#[derive(Clone, Debug, PartialEq)]
pub enum FetchError {
    Cancelled,
    /// Not an 11-character YouTube video id.
    InvalidVideo,
    /// Not a second inside a video.
    InvalidMoment,
    YtdlpMissing,
    FfmpegMissing,
    /// A tool ran longer than its limit and was stopped.
    Timeout { tool: &'static str },
    /// A tool wrote more than its limit and was stopped.
    TooMuchOutput { tool: &'static str },
    /// yt-dlp could not describe the video; `code` is the cause `downloader::classify` names.
    Listing { code: String, lines: Vec<String> },
    /// The video has no storyboard.
    StoryboardMissing,
    /// The video has a storyboard this module cannot use; the text says what differs.
    StoryboardUnsupported(&'static str),
    SheetDownload { sheet: usize, status: Option<u16> },
    SheetDecode { sheet: usize, lines: Vec<String> },
    /// The clip of one moment could not be fetched.
    Section { second: f64, code: String, lines: Vec<String> },
    /// FFmpeg could not cut the frame of one moment.
    FrameCut { second: f64, lines: Vec<String> },
    /// The temporary folder could not be written.
    Disk,
}

impl FetchError {
    pub fn code(&self) -> &'static str {
        match self {
            FetchError::Cancelled => "cancelled",
            FetchError::InvalidVideo => "invalid_video",
            FetchError::InvalidMoment => "invalid_moment",
            FetchError::YtdlpMissing => "ytdlp_missing",
            FetchError::FfmpegMissing => "ffmpeg_missing",
            FetchError::Timeout { .. } => "timeout",
            FetchError::TooMuchOutput { .. } => "too_much_output",
            FetchError::Listing { .. } => "listing_failed",
            FetchError::StoryboardMissing => "storyboard_missing",
            FetchError::StoryboardUnsupported(_) => "storyboard_unsupported",
            FetchError::SheetDownload { .. } => "sheet_download_failed",
            FetchError::SheetDecode { .. } => "sheet_decode_failed",
            FetchError::Section { .. } => "section_failed",
            FetchError::FrameCut { .. } => "frame_cut_failed",
            FetchError::Disk => "disk",
        }
    }

    pub fn message(&self) -> String {
        match self {
            FetchError::Cancelled => "The job was cancelled.".into(),
            FetchError::InvalidVideo => "This is not a YouTube video id.".into(),
            FetchError::InvalidMoment => "This is not a moment of the video.".into(),
            FetchError::YtdlpMissing => "yt-dlp is not installed or does not start.".into(),
            FetchError::FfmpegMissing => "FFmpeg is not installed or does not start.".into(),
            FetchError::Timeout { tool } => format!("{tool} took too long and was stopped."),
            FetchError::TooMuchOutput { tool } => format!("{tool} wrote more than expected and was stopped."),
            FetchError::Listing { code, .. } => format!("yt-dlp could not read this video ({code})."),
            FetchError::StoryboardMissing => "This video has no storyboard pictures.".into(),
            FetchError::StoryboardUnsupported(what) => format!("The storyboard of this video cannot be used: {what}."),
            FetchError::SheetDownload { sheet, .. } => format!("Storyboard sheet {sheet} could not be downloaded."),
            FetchError::SheetDecode { sheet, .. } => format!("Storyboard sheet {sheet} could not be read."),
            FetchError::Section { second, code, .. } => format!("The clip at second {second} could not be fetched ({code})."),
            FetchError::FrameCut { second, .. } => format!("The frame at second {second} could not be cut."),
            FetchError::Disk => "The temporary folder could not be written.".into(),
        }
    }
}

/// The two programs this module runs.
#[derive(Clone, Debug)]
pub struct Tools {
    ytdlp: PathBuf,
    ffmpeg: PathBuf,
}

impl Tools {
    /// The programs the engine already uses for captions and audio.
    pub fn find() -> Result<Self, FetchError> {
        Self::of(downloader::executable(), crate::ffmpeg::find("ffmpeg"))
    }

    pub fn of(ytdlp: Option<PathBuf>, ffmpeg: Option<PathBuf>) -> Result<Self, FetchError> {
        Ok(Self { ytdlp: ytdlp.ok_or(FetchError::YtdlpMissing)?, ffmpeg: ffmpeg.ok_or(FetchError::FfmpegMissing)? })
    }
}

/// The temporary folder of one job's screen work. Dropping it deletes the folder and all in it.
#[derive(Debug)]
pub struct ScreenTemp {
    folder: PathBuf,
}

impl ScreenTemp {
    /// A new, empty folder inside `parent` (the job's work folder, or the system's temporary folder).
    pub fn create(parent: &Path) -> Result<Self, FetchError> {
        let folder = parent.join(format!("screen-{}", crate::random_hex(8)));
        std::fs::create_dir_all(parent).map_err(|_| FetchError::Disk)?;
        std::fs::create_dir(&folder).map_err(|_| FetchError::Disk)?;
        Ok(Self { folder })
    }

    pub fn path(&self) -> &Path {
        &self.folder
    }
}

impl Drop for ScreenTemp {
    fn drop(&mut self) {
        // A tool that was just stopped can hold a file for a moment on Windows.
        for attempt in 0..10 {
            match std::fs::remove_dir_all(&self.folder) {
                Ok(()) => return,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) if attempt < 9 => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => {}
            }
        }
    }
}

fn remove_with_prefix(folder: &Path, prefix: &str) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The storyboard of a video: where its sheets are and how to read them.
#[derive(Clone, Debug, PartialEq)]
pub struct Storyboard {
    pub rows: usize,
    pub columns: usize,
    pub tile_count: usize,
    /// Length of the video in seconds.
    pub duration: f64,
    pub sheets: Vec<String>,
}

/// The measured tiles of a video.
#[derive(Clone, Debug)]
pub struct Look {
    pub storyboard: Storyboard,
    pub tiles: Vec<Tile>,
}

/// One fetched frame: a JPEG file of 1280x720 in the temporary folder (the picture reading of `screen_read`
/// sends JPEG only).
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub second: f64,
    pub path: PathBuf,
}

fn checked_video_id(video_id: &str) -> Result<&str, FetchError> {
    if crate::source_card::is_video_id(video_id) {
        Ok(video_id)
    } else {
        Err(FetchError::InvalidVideo)
    }
}

fn watch_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

/// A sheet is fetched only over HTTPS from YouTube's picture hosts.
fn sheet_url_allowed(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.host_str().is_some_and(|host| host.ends_with(".ytimg.com"))
    })
}

/// The 320x180 storyboard in what `yt-dlp -J` printed.
pub fn storyboard_of(info: &Value) -> Result<Storyboard, FetchError> {
    let levels: Vec<&Value> = info
        .get("formats")
        .and_then(Value::as_array)
        .map(|formats| {
            formats
                .iter()
                .filter(|format| format.get("format_note").and_then(Value::as_str) == Some("storyboard"))
                .collect()
        })
        .unwrap_or_default();
    if levels.is_empty() {
        return Err(FetchError::StoryboardMissing);
    }
    let number = |value: &Value, key: &str| value.get(key).and_then(Value::as_f64).filter(|number| number.is_finite());
    let level = levels
        .iter()
        .find(|level| {
            number(level, "width") == Some(storyboard::TILE_WIDTH as f64) && number(level, "height") == Some(storyboard::TILE_HEIGHT as f64)
        })
        .ok_or(FetchError::StoryboardUnsupported("it has no level with tiles of 320x180"))?;
    let grid = |key: &str| number(level, key).filter(|count| (1.0..=20.0).contains(count) && count.fract() == 0.0).map(|count| count as usize);
    let (Some(rows), Some(columns)) = (grid("rows"), grid("columns")) else {
        return Err(FetchError::StoryboardUnsupported("its grid is not given"));
    };
    let duration = number(info, "duration").filter(|duration| *duration > 0.0).ok_or(FetchError::StoryboardUnsupported("the length of the video is not given"))?;
    let rate = number(level, "fps").filter(|rate| *rate > 0.0).ok_or(FetchError::StoryboardUnsupported("its interval is not given"))?;
    if !INTERVAL_SECONDS.contains(&(1.0 / rate)) {
        return Err(FetchError::StoryboardUnsupported("its tiles are not 10 seconds apart"));
    }
    let tile_count = (rate * duration).round() as usize;
    let sheets: Vec<String> = level
        .get("fragments")
        .and_then(Value::as_array)
        .map(|fragments| fragments.iter().filter_map(|fragment| fragment.get("url").and_then(Value::as_str)).map(str::to_string).collect())
        .unwrap_or_default();
    if tile_count > MAX_TILES {
        return Err(FetchError::StoryboardUnsupported("the video is longer than the look reads"));
    }
    if tile_count == 0 || sheets.len() > MAX_SHEETS || sheets.len() * rows * columns < tile_count {
        return Err(FetchError::StoryboardUnsupported("its sheets do not match the length of the video"));
    }
    if !sheets.iter().all(|url| sheet_url_allowed(url)) {
        return Err(FetchError::StoryboardUnsupported("a sheet is not on a YouTube picture host"));
    }
    Ok(Storyboard { rows, columns, tile_count, duration, sheets })
}

struct Ran {
    success: bool,
    stdout: Vec<u8>,
    stderr: String,
}

/// Reads a pipe to its end and keeps at most `limit` bytes. With `stop_at_limit` the reading ends
/// when there is more, and the second value says so.
async fn read_pipe(pipe: Option<impl tokio::io::AsyncRead + Unpin>, limit: usize, stop_at_limit: bool) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let Some(mut pipe) = pipe else {
        return (kept, false);
    };
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        match pipe.read(&mut buffer).await {
            Ok(0) | Err(_) => return (kept, false),
            Ok(count) => {
                let room = limit.saturating_sub(kept.len());
                kept.extend_from_slice(&buffer[..count.min(room)]);
                if count > room && stop_at_limit {
                    return (kept, true);
                }
            }
        }
    }
}

/// Runs one tool to its end. The tool is stopped (killed) when the job is cancelled, when it runs
/// longer than `timeout`, or when it writes more than `output_limit` bytes.
async fn run(
    mut command: tokio::process::Command,
    tool: &'static str,
    missing: FetchError,
    cancel: &AtomicBool,
    timeout: Duration,
    output_limit: usize,
) -> Result<Ran, FetchError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(FetchError::Cancelled);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command.spawn().map_err(|_| missing.clone())?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    // The child lives in this future: leaving the function early drops it, which stops the tool.
    let work = async move {
        // The error output is read beside the output, so that neither pipe can fill and block the tool.
        let errors = tokio::spawn(read_pipe(stderr, MAX_ERROR_BYTES, false));
        let (stdout, too_much) = read_pipe(stdout, output_limit, true).await;
        if too_much {
            return Err(FetchError::TooMuchOutput { tool });
        }
        let (stderr, _) = errors.await.unwrap_or_default();
        let status = child.wait().await.map_err(|_| missing)?;
        Ok(Ran { success: status.success(), stdout, stderr: String::from_utf8_lossy(&stderr).into_owned() })
    };
    tokio::pin!(work);
    let started = Instant::now();
    loop {
        tokio::select! {
            ran = &mut work => return ran,
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                if cancel.load(Ordering::SeqCst) {
                    return Err(FetchError::Cancelled);
                }
                if started.elapsed() > timeout {
                    return Err(FetchError::Timeout { tool });
                }
            }
        }
    }
}

fn ytdlp(tools: &Tools) -> tokio::process::Command {
    tokio::process::Command::from(downloader::command_for(&tools.ytdlp))
}

fn tool_failure(stderr: &str, fallback: &str) -> (String, Vec<String>) {
    let code = downloader::classify(stderr).map(|(code, _)| code).unwrap_or_else(|| fallback.to_string());
    (code, downloader::error_lines(stderr))
}

/// Asks yt-dlp for the storyboard of a video. No media is downloaded.
pub async fn list_storyboard(tools: &Tools, video_id: &str, cancel: &AtomicBool) -> Result<Storyboard, FetchError> {
    let video_id = checked_video_id(video_id)?;
    let mut command = ytdlp(tools);
    command.args(["-J", "--skip-download", "--no-warnings", "--"]).arg(watch_url(video_id));
    let ran = run(command, "yt-dlp", FetchError::YtdlpMissing, cancel, LISTING_TIMEOUT, MAX_LISTING_BYTES).await?;
    if !ran.success {
        let (code, lines) = tool_failure(&ran.stderr, "downloader_failed");
        return Err(FetchError::Listing { code, lines });
    }
    let info: Value = serde_json::from_slice(&ran.stdout)
        .map_err(|_| FetchError::Listing { code: "downloader_failed".into(), lines: Vec::new() })?;
    storyboard_of(&info)
}

fn sheet_path(temp: &ScreenTemp, sheet: usize) -> PathBuf {
    temp.path().join(format!("sheet-{sheet:04}.img"))
}

/// Downloads all the sheets into the temporary folder, in order. After an error no sheet is left. The look does
/// not use this form (it would hold every sheet at once); it takes one sheet at a time, see look_by_sheets.
#[cfg_attr(not(test), allow(dead_code))]
pub async fn download_sheets(storyboard: &Storyboard, temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Vec<PathBuf>, FetchError> {
    if !storyboard.sheets.iter().all(|url| sheet_url_allowed(url)) {
        return Err(FetchError::StoryboardUnsupported("a sheet is not on a YouTube picture host"));
    }
    download_sheet_urls(&storyboard.sheets, temp, cancel).await
}

#[cfg_attr(not(test), allow(dead_code))]
async fn download_sheet_urls(urls: &[String], temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Vec<PathBuf>, FetchError> {
    let result = download_each(urls, temp, cancel).await;
    if result.is_err() {
        remove_with_prefix(temp.path(), "sheet-");
    }
    result
}

/// The client of the sheet downloads: a sheet URL is not followed to another place.
fn sheet_client() -> Result<reqwest::Client, FetchError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| FetchError::SheetDownload { sheet: 0, status: None })
}

/// Downloads sheet number `sheet` into the temporary folder. The caller has checked the host of the URL.
async fn download_one(client: &reqwest::Client, url: &str, sheet: usize, temp: &ScreenTemp, cancel: &AtomicBool) -> Result<PathBuf, FetchError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(FetchError::Cancelled);
    }
    let failed = |status: Option<u16>| FetchError::SheetDownload { sheet, status };
    let mut response = client.get(url).timeout(SHEET_TIMEOUT).send().await.map_err(|_| failed(None))?;
    if !response.status().is_success() {
        return Err(failed(Some(response.status().as_u16())));
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| failed(None))? {
        if data.len() + chunk.len() > MAX_SHEET_BYTES {
            return Err(failed(None));
        }
        data.extend_from_slice(&chunk);
    }
    let path = sheet_path(temp, sheet);
    std::fs::write(&path, data).map_err(|_| FetchError::Disk)?;
    Ok(path)
}

#[cfg_attr(not(test), allow(dead_code))]
async fn download_each(urls: &[String], temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Vec<PathBuf>, FetchError> {
    let client = sheet_client()?;
    let mut paths = Vec::new();
    for (sheet, url) in urls.iter().enumerate() {
        paths.push(download_one(&client, url, sheet, temp, cancel).await?);
    }
    Ok(paths)
}
/// The FFmpeg reader for a sheet, from its first bytes. Only WebP and JPEG are read.
fn sheet_reader(start: &[u8]) -> Option<&'static str> {
    if start.len() >= 12 && &start[..4] == b"RIFF" && &start[8..12] == b"WEBP" {
        Some("webp_pipe")
    } else if start.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpeg_pipe")
    } else {
        None
    }
}

/// Decodes one sheet through FFmpeg (raw 4:2:0 on a pipe) to a picture. No image library is used.
pub async fn decode_sheet(tools: &Tools, path: &Path, sheet: usize, cancel: &AtomicBool) -> Result<Picture, FetchError> {
    let failed = |lines: Vec<String>| FetchError::SheetDecode { sheet, lines };
    let start = {
        let mut start = [0u8; 12];
        let mut file = tokio::fs::File::open(path).await.map_err(|_| FetchError::Disk)?;
        let count = file.read(&mut start).await.map_err(|_| FetchError::Disk)?;
        start[..count].to_vec()
    };
    let reader = sheet_reader(&start).ok_or_else(|| failed(vec!["The sheet is not a WebP or JPEG picture.".into()]))?;
    let mut command = tokio::process::Command::new(&tools.ffmpeg);
    command
        .args(["-nostdin", "-hide_banner", "-v", "error", "-protocol_whitelist", "file", "-f", reader, "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-f", "yuv4mpegpipe", "-pix_fmt", "yuv420p", "pipe:1"]);
    let ran = run(command, "FFmpeg", FetchError::FfmpegMissing, cancel, DECODE_TIMEOUT, MAX_SHEET_PICTURE_BYTES).await?;
    if !ran.success {
        return Err(failed(downloader::error_lines(&ran.stderr)));
    }
    storyboard::decode_y4m(&ran.stdout).map_err(|reason| failed(vec![reason.to_string()]))
}

/// The cheap look at a video: lists the storyboard, then takes its sheets one at a time (download, decode,
/// measure, delete) and keeps only the tiles. Nothing is held for a sheet that is done, so the memory and the
/// folder stay at one sheet however long the video is.
pub async fn storyboard_look(tools: &Tools, video_id: &str, temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Look, FetchError> {
    let storyboard = list_storyboard(tools, video_id, cancel).await?;
    if !storyboard.sheets.iter().all(|url| sheet_url_allowed(url)) {
        return Err(FetchError::StoryboardUnsupported("a sheet is not on a YouTube picture host"));
    }
    look_by_sheets(tools, storyboard, temp, cancel).await
}

/// The look of a storyboard whose sheet URLs were checked: one sheet at a time, no sheet left at the end.
async fn look_by_sheets(tools: &Tools, storyboard: Storyboard, temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Look, FetchError> {
    let tiles = measure_by_sheets(tools, &storyboard, temp, cancel).await;
    remove_with_prefix(temp.path(), "sheet-");
    Ok(Look { tiles: tiles?, storyboard })
}

async fn measure_by_sheets(tools: &Tools, storyboard: &Storyboard, temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Vec<Tile>, FetchError> {
    let client = sheet_client()?;
    let mut scan = storyboard::TileScan::new(storyboard.rows, storyboard.columns, storyboard.tile_count).map_err(FetchError::StoryboardUnsupported)?;
    for (sheet, url) in storyboard.sheets.iter().enumerate() {
        // The listing can name more sheets than the video has tiles for: the rest are not fetched.
        if scan.is_full() {
            break;
        }
        let path = download_one(&client, url, sheet, temp, cancel).await?;
        measure_sheet(tools, &path, sheet, &mut scan, cancel).await?;
    }
    Ok(scan.finish())
}

/// Decodes one sheet and adds its tiles to the scan. The sheet file is deleted, and the decoded picture is
/// dropped, before this returns.
async fn measure_sheet(tools: &Tools, path: &Path, sheet: usize, scan: &mut storyboard::TileScan, cancel: &AtomicBool) -> Result<(), FetchError> {
    let decoded = decode_sheet(tools, path, sheet, cancel).await;
    let _ = std::fs::remove_file(path);
    scan.add_sheet(&decoded?).map_err(FetchError::StoryboardUnsupported)
}

/// The look from sheets that are already in the folder, taken one at a time like `look_by_sheets`.
async fn look_at(tools: &Tools, storyboard: Storyboard, paths: &[PathBuf], temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Look, FetchError> {
    let tiles = measure_paths(tools, &storyboard, paths, cancel).await;
    remove_with_prefix(temp.path(), "sheet-");
    Ok(Look { tiles: tiles?, storyboard })
}

async fn measure_paths(tools: &Tools, storyboard: &Storyboard, paths: &[PathBuf], cancel: &AtomicBool) -> Result<Vec<Tile>, FetchError> {
    let mut scan = storyboard::TileScan::new(storyboard.rows, storyboard.columns, storyboard.tile_count).map_err(FetchError::StoryboardUnsupported)?;
    for (sheet, path) in paths.iter().enumerate() {
        if scan.is_full() {
            break;
        }
        measure_sheet(tools, path, sheet, &mut scan, cancel).await?;
    }
    Ok(scan.finish())
}
fn seconds_text(second: f64) -> String {
    let text = format!("{second:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Fetches the clip around one moment and cuts its frame. `number` names the files, so each
/// moment of a job needs its own. The clip is deleted before this returns; after an error
/// nothing of this moment is left in the folder.
pub async fn fetch_frame(tools: &Tools, video_id: &str, second: f64, number: usize, temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Frame, FetchError> {
    let video_id = checked_video_id(video_id)?;
    if !second.is_finite() || !(0.0..=MAX_SECOND).contains(&second) {
        return Err(FetchError::InvalidMoment);
    }
    let clip_name = format!("clip-{number:04}");
    let frame = temp.path().join(format!("frame-{number:04}.jpg"));
    let result = fetch_and_cut(tools, video_id, second, &clip_name, &frame, temp, cancel).await;
    remove_with_prefix(temp.path(), &clip_name);
    if result.is_err() {
        let _ = std::fs::remove_file(&frame);
    }
    result.map(|()| Frame { second, path: frame })
}

async fn fetch_and_cut(tools: &Tools, video_id: &str, second: f64, clip_name: &str, frame: &Path, temp: &ScreenTemp, cancel: &AtomicBool) -> Result<(), FetchError> {
    let start = (second - CLIP_BEFORE_SECONDS).max(0.0);
    let section = format!("*{}-{}", seconds_text(start), seconds_text(second + CLIP_AFTER_SECONDS));
    let clip = temp.path().join(format!("{clip_name}.mp4"));
    let mut command = ytdlp(tools);
    command.args(["--no-progress", "--no-warnings", "--socket-timeout", "30", "--retries", "2"]);
    // yt-dlp cuts the section with FFmpeg: it gets the one the engine found.
    if let Some(folder) = tools.ffmpeg.parent().filter(|folder| !folder.as_os_str().is_empty()) {
        command.arg("--ffmpeg-location").arg(folder);
    }
    command
        .args(["-f", VIDEO_FORMAT, "--download-sections", &section, "--force-keyframes-at-cuts", "--paths"])
        .arg(temp.path())
        .args(["-o", &format!("{clip_name}.mp4"), "--"])
        .arg(watch_url(video_id));
    let ran = run(command, "yt-dlp", FetchError::YtdlpMissing, cancel, SECTION_TIMEOUT, MAX_ERROR_BYTES).await?;
    if !ran.success {
        let (code, lines) = tool_failure(&ran.stderr, "section_failed");
        return Err(FetchError::Section { second, code, lines });
    }
    if !clip.is_file() {
        return Err(FetchError::Section { second, code: "no_clip".into(), lines: downloader::error_lines(&ran.stderr) });
    }
    // The clip starts at `start`, so the moment is this far into it.
    let mut command = tokio::process::Command::new(&tools.ffmpeg);
    command
        .args(["-nostdin", "-hide_banner", "-v", "error", "-y", "-protocol_whitelist", "file", "-format_whitelist", "mov", "-ss"])
        .arg(seconds_text(second - start))
        .arg("-i")
        .arg(&clip)
        .args(["-frames:v", "1", "-vf", FRAME_FILTER, "-q:v", "2"])
        .arg(frame);
    let ran = run(command, "FFmpeg", FetchError::FfmpegMissing, cancel, CUT_TIMEOUT, MAX_ERROR_BYTES).await?;
    let written = std::fs::metadata(frame).is_ok_and(|file| file.is_file() && file.len() > 0);
    if !ran.success || !written {
        return Err(FetchError::FrameCut { second, lines: downloader::error_lines(&ran.stderr) });
    }
    Ok(())
}

/// Fetches the frames of the chosen moments, one after the other. The result has one entry for
/// each moment, in the given order: the frame, or why this moment failed. A cause that stops
/// every moment (cancelled, a missing tool, an invalid video id) is the error of the whole call.
pub async fn fetch_frames(tools: &Tools, video_id: &str, seconds: &[f64], temp: &ScreenTemp, cancel: &AtomicBool) -> Result<Vec<Result<Frame, FetchError>>, FetchError> {
    checked_video_id(video_id)?;
    let mut frames = Vec::with_capacity(seconds.len());
    for (index, second) in seconds.iter().enumerate() {
        match fetch_frame(tools, video_id, *second, index + 1, temp, cancel).await {
            Err(error @ (FetchError::Cancelled | FetchError::YtdlpMissing | FetchError::FfmpegMissing | FetchError::Disk)) => {
                remove_with_prefix(temp.path(), "frame-");
                return Err(error);
            }
            result => frames.push(result),
        }
    }
    Ok(frames)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_folder(label: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("distill-screen-test-{label}-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Deletes a test folder. A tool that was just stopped (killed with its launcher, while PowerShell may still be
    /// ending) can hold a file of it for a moment on Windows (OS error 32): the delete is tried again for a few
    /// seconds, and a folder that stays is left to the system's temporary folder, not made a failure of the test.
    fn remove_folder(folder: &Path) {
        for attempt in 0..50 {
            match std::fs::remove_dir_all(folder) {
                Ok(()) => return,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) if attempt < 49 => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => {}
            }
        }
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    /// A stand-in for a tool: `<name>.cmd` runs `<name>.ps1` with the same arguments. Each call
    /// adds its full command line to `<name>.calls.txt`.
    fn fake_tool(folder: &Path, name: &str, script: &str) -> PathBuf {
        let log = format!("[IO.File]::AppendAllText(\"$PSScriptRoot\\{name}.calls.txt\", [Environment]::CommandLine + \"`n\")\n");
        std::fs::write(folder.join(format!("{name}.ps1")), format!("{log}{script}")).unwrap();
        let launcher = folder.join(format!("{name}.cmd"));
        std::fs::write(
            &launcher,
            format!("@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0{name}.ps1\" %*\r\nexit /b %ERRORLEVEL%\r\n"),
        )
        .unwrap();
        launcher
    }

    fn calls(folder: &Path, name: &str) -> String {
        std::fs::read_to_string(folder.join(format!("{name}.calls.txt"))).unwrap_or_default()
    }

    /// yt-dlp that writes the clip it was asked for.
    const YTDLP_WRITES_CLIP: &str = r#"
$dir = $null; $name = $null
for ($i = 0; $i -lt $args.Count; $i++) {
  if ($args[$i] -eq '--paths') { $dir = $args[$i + 1] }
  if ($args[$i] -eq '-o') { $name = $args[$i + 1] }
}
[IO.File]::WriteAllBytes((Join-Path $dir $name), [byte[]](1, 2, 3))
exit 0
"#;
    /// yt-dlp that leaves a partial file and fails as YouTube's 403 does.
    const YTDLP_FAILS: &str = r#"
$dir = $null; $name = $null
for ($i = 0; $i -lt $args.Count; $i++) {
  if ($args[$i] -eq '--paths') { $dir = $args[$i + 1] }
  if ($args[$i] -eq '-o') { $name = $args[$i + 1] }
}
[IO.File]::WriteAllBytes((Join-Path $dir ($name + '.part')), [byte[]](1, 2, 3))
[Console]::Error.WriteLine('ERROR: unable to download video data: HTTP Error 403: Forbidden')
exit 1
"#;
    /// yt-dlp that fails for the section that starts at second 198 and works for the others.
    const YTDLP_FAILS_ONE: &str = r#"
$dir = $null; $name = $null; $section = $null
for ($i = 0; $i -lt $args.Count; $i++) {
  if ($args[$i] -eq '--paths') { $dir = $args[$i + 1] }
  if ($args[$i] -eq '-o') { $name = $args[$i + 1] }
  if ($args[$i] -eq '--download-sections') { $section = $args[$i + 1] }
}
if ($section -eq '*198-203') {
  [IO.File]::WriteAllBytes((Join-Path $dir ($name + '.part')), [byte[]](1, 2, 3))
  [Console]::Error.WriteLine('ERROR: [download] Got error: The read operation timed out')
  exit 1
}
[IO.File]::WriteAllBytes((Join-Path $dir $name), [byte[]](1, 2, 3))
exit 0
"#;
    /// FFmpeg that writes `sheet.y4m` (beside it) to the pipe, or a small file as the frame.
    const FFMPEG_WORKS: &str = r#"
$last = $args[$args.Count - 1]
if ($last -eq 'pipe:1') {
  $bytes = [IO.File]::ReadAllBytes("$PSScriptRoot\sheet.y4m")
  $out = [Console]::OpenStandardOutput()
  $out.Write($bytes, 0, $bytes.Length)
  $out.Flush()
} else {
  [IO.File]::WriteAllBytes($last, [byte[]](255, 216, 255, 224))
}
exit 0
"#;
    /// FFmpeg that leaves half a frame and fails.
    const FFMPEG_FAILS: &str = r#"
$last = $args[$args.Count - 1]
if ($last -ne 'pipe:1') { [IO.File]::WriteAllBytes($last, [byte[]](255, 216)) }
[Console]::Error.WriteLine('Error opening input: Invalid data found when processing input')
exit 1
"#;
    const SLEEPS: &str = "Start-Sleep -Seconds 12\nexit 0\n";

    fn fake_tools(folder: &Path, ytdlp: &str, ffmpeg: &str) -> Tools {
        Tools::of(Some(fake_tool(folder, "yt-dlp", ytdlp)), Some(fake_tool(folder, "ffmpeg", ffmpeg))).unwrap()
    }

    fn running() -> AtomicBool {
        AtomicBool::new(false)
    }

    fn info(level: Value, duration: f64) -> Value {
        json!({"id": "TestVideo01", "duration": duration, "formats": [
            {"format_id": "sb1", "format_note": "storyboard", "width": 160, "height": 90, "rows": 5, "columns": 5, "fps": 0.1016,
             "fragments": [{"url": "https://i.ytimg.com/sb/x/storyboard3_L2/M0.jpg?sqp=a"}]},
            level,
            {"format_id": "136", "format_note": "720p", "width": 1280, "height": 720, "fps": 30},
        ]})
    }

    fn level(fragments: usize, host: &str) -> Value {
        let fragments: Vec<Value> = (0..fragments)
            .map(|sheet| json!({"url": format!("https://{host}/sb/TestVideo01/storyboard3_L3/M{sheet}.jpg?sqp=a&sigh=b"), "duration": 88.5}))
            .collect();
        json!({"format_id": "sb0", "format_note": "storyboard", "width": 320, "height": 180, "rows": 3, "columns": 3,
               "fps": 0.10162254483347566, "fragments": fragments})
    }

    async fn serve(sheets: Vec<(u16, Vec<u8>)>) -> String {
        let app = axum::Router::new().route(
            "/sheet/{number}",
            axum::routing::get(move |axum::extract::Path(number): axum::extract::Path<usize>| {
                let sheets = sheets.clone();
                async move {
                    match sheets.get(number) {
                        Some((status, body)) => (axum::http::StatusCode::from_u16(*status).unwrap(), body.clone()),
                        None => (axum::http::StatusCode::NOT_FOUND, Vec::new()),
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{address}/sheet")
    }

    fn webp() -> Vec<u8> {
        // Drawn by `testdata/storyboard/make_synthetic.py`; no picture comes from a video.
        include_bytes!("testdata/storyboard/synthetic_sheet.webp").to_vec()
    }

    #[test]
    fn the_temporary_folder_deletes_itself_with_all_in_it() {
        let parent = test_folder("guard");
        let path = {
            let temp = ScreenTemp::create(&parent).unwrap();
            std::fs::write(temp.path().join("clip-0001.mp4"), b"clip").unwrap();
            std::fs::create_dir(temp.path().join("inner")).unwrap();
            std::fs::write(temp.path().join("inner").join("frame.jpg"), b"frame").unwrap();
            assert_eq!(names(&parent).len(), 1);
            temp.path().to_path_buf()
        };
        assert!(!path.exists());
        assert_eq!(names(&parent), Vec::<String>::new());
        // Two jobs never share a folder.
        let (first, second) = (ScreenTemp::create(&parent).unwrap(), ScreenTemp::create(&parent).unwrap());
        assert_ne!(first.path(), second.path());
        drop((first, second));
        std::fs::remove_dir_all(&parent).unwrap();
    }

    #[test]
    fn a_missing_tool_is_its_own_error() {
        let here = PathBuf::from("tool.exe");
        assert_eq!(Tools::of(None, Some(here.clone())).unwrap_err(), FetchError::YtdlpMissing);
        assert_eq!(Tools::of(Some(here.clone()), None).unwrap_err(), FetchError::FfmpegMissing);
        assert!(Tools::of(Some(here.clone()), Some(here)).is_ok());
        assert_eq!(FetchError::FfmpegMissing.code(), "ffmpeg_missing");
        assert_eq!(FetchError::StoryboardMissing.code(), "storyboard_missing");
        assert!(FetchError::Section { second: 340.0, code: "temporary".into(), lines: Vec::new() }.message().contains("second 340"));
    }

    #[test]
    fn the_storyboard_is_the_320x180_level_of_the_listing() {
        let storyboard = storyboard_of(&info(level(14, "i.ytimg.com"), 1171.0)).unwrap();
        assert_eq!((storyboard.rows, storyboard.columns, storyboard.tile_count), (3, 3, 119)); // V0a: 119 tiles
        assert_eq!(storyboard.duration, 1171.0);
        assert_eq!(storyboard.sheets.len(), 14);
        assert_eq!(storyboard.sheets[13], "https://i.ytimg.com/sb/TestVideo01/storyboard3_L3/M13.jpg?sqp=a&sigh=b");
    }

    #[test]
    fn a_missing_or_unusable_storyboard_is_a_typed_error() {
        let unsupported = |info: &Value| matches!(storyboard_of(info), Err(FetchError::StoryboardUnsupported(_)));
        // No storyboard at all (an imported file, an old video).
        assert_eq!(storyboard_of(&json!({"duration": 100.0, "formats": [{"format_id": "18"}]})), Err(FetchError::StoryboardMissing));
        assert_eq!(storyboard_of(&json!({})), Err(FetchError::StoryboardMissing));
        // Only a smaller level.
        let mut small = info(level(14, "i.ytimg.com"), 1171.0);
        small["formats"].as_array_mut().unwrap().remove(1);
        assert!(unsupported(&small));
        // A tile every 2 s: the time of a tile would be wrong.
        let mut fast = level(14, "i.ytimg.com");
        fast["fps"] = json!(0.5);
        assert!(unsupported(&info(fast, 240.0)));
        // Fewer sheets than the video needs.
        assert!(unsupported(&info(level(13, "i.ytimg.com"), 1171.0)));
        // No length.
        let mut endless = info(level(14, "i.ytimg.com"), 1171.0);
        endless["duration"] = Value::Null;
        assert!(unsupported(&endless));
    }

    #[test]
    fn a_sheet_is_fetched_only_from_a_youtube_picture_host_over_https() {
        assert!(sheet_url_allowed("https://i.ytimg.com/sb/x/M0.jpg?sqp=a"));
        assert!(sheet_url_allowed("https://i9.ytimg.com/sb/x/M0.jpg"));
        for url in [
            "http://i.ytimg.com/sb/x/M0.jpg",
            "https://ytimg.com.example.org/sb/x/M0.jpg",
            "https://example.org/i.ytimg.com/M0.jpg",
            "https://user:pass@i.ytimg.com/M0.jpg",
            "https://i.ytimg.com:8443/M0.jpg",
            "https://127.0.0.1/M0.jpg",
            "file:///C:/Windows/win.ini",
            "not a url",
        ] {
            assert!(!sheet_url_allowed(url), "{url}");
        }
        assert_eq!(
            storyboard_of(&info(level(14, "evil.example.org"), 1171.0)),
            Err(FetchError::StoryboardUnsupported("a sheet is not on a YouTube picture host"))
        );
    }

    #[tokio::test]
    async fn the_listing_comes_from_ytdlp_without_a_download() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("list");
        std::fs::write(folder.join("info.json"), info(level(14, "i.ytimg.com"), 1171.0).to_string()).unwrap();
        let script = "[Console]::Out.Write([IO.File]::ReadAllText(\"$PSScriptRoot\\info.json\"))\nexit 0\n";
        let tools = fake_tools(&folder, script, FFMPEG_WORKS);
        let storyboard = list_storyboard(&tools, "TestVideo01", &running()).await.unwrap();
        assert_eq!(storyboard.tile_count, 119);
        let call = calls(&folder, "yt-dlp");
        assert!(call.contains("--no-playlist"), "{call}");
        assert!(call.contains("-J --skip-download --no-warnings -- "), "{call}");
        assert!(call.trim_end().ends_with("https://www.youtube.com/watch?v=TestVideo01\"") || call.trim_end().ends_with("https://www.youtube.com/watch?v=TestVideo01"), "{call}");
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_listing_that_fails_names_the_cause() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("list-fail");
        let script = "[Console]::Error.WriteLine('ERROR: [youtube] abc: Private video. Sign in if you have access')\nexit 1\n";
        let tools = fake_tools(&folder, script, FFMPEG_WORKS);
        let error = list_storyboard(&tools, "TestVideo01", &running()).await.unwrap_err();
        assert!(matches!(&error, FetchError::Listing { code, lines } if code == "inaccessible" && lines[0].contains("Private video")), "{error:?}");
        // A listing without a storyboard.
        let script = "[Console]::Out.Write('{\"duration\": 60, \"formats\": []}')\nexit 0\n";
        let tools = fake_tools(&folder, script, FFMPEG_WORKS);
        assert_eq!(list_storyboard(&tools, "TestVideo01", &running()).await.unwrap_err(), FetchError::StoryboardMissing);
        // Not JSON.
        let tools = fake_tools(&folder, "[Console]::Out.Write('<html>')\nexit 0\n", FFMPEG_WORKS);
        assert!(matches!(list_storyboard(&tools, "TestVideo01", &running()).await, Err(FetchError::Listing { .. })));
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn an_invalid_video_id_starts_no_tool() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("id");
        let tools = fake_tools(&folder, YTDLP_WRITES_CLIP, FFMPEG_WORKS);
        let temp = ScreenTemp::create(&folder).unwrap();
        for id in ["", "short", "TestVideo01&x=1", "--exec=calc ", "https://www.youtube.com/watch?v=TestVideo01", "TestVideo0\n"] {
            assert_eq!(list_storyboard(&tools, id, &running()).await.unwrap_err(), FetchError::InvalidVideo, "{id}");
            assert_eq!(fetch_frame(&tools, id, 10.0, 1, &temp, &running()).await.unwrap_err(), FetchError::InvalidVideo, "{id}");
            assert_eq!(fetch_frames(&tools, id, &[10.0], &temp, &running()).await.unwrap_err(), FetchError::InvalidVideo, "{id}");
        }
        for second in [-1.0, f64::NAN, f64::INFINITY, 1e9] {
            assert_eq!(fetch_frame(&tools, "TestVideo01", second, 1, &temp, &running()).await.unwrap_err(), FetchError::InvalidMoment);
        }
        assert_eq!(calls(&folder, "yt-dlp"), "");
        assert_eq!(calls(&folder, "ffmpeg"), "");
        drop(temp);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn sheets_are_downloaded_into_the_temporary_folder() {
        let folder = test_folder("sheets");
        let temp = ScreenTemp::create(&folder).unwrap();
        let base = serve(vec![(200, webp()), (200, b"second".to_vec())]).await;
        let urls = vec![format!("{base}/0"), format!("{base}/1")];
        let paths = download_sheet_urls(&urls, &temp, &running()).await.unwrap();
        assert_eq!(names(temp.path()), ["sheet-0000.img", "sheet-0001.img"]);
        assert_eq!(std::fs::read(&paths[0]).unwrap(), webp());
        assert_eq!(std::fs::read(&paths[1]).unwrap(), b"second");
        drop(temp);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_sheet_that_fails_leaves_no_sheet_behind() {
        let folder = test_folder("sheets-fail");
        let temp = ScreenTemp::create(&folder).unwrap();
        let base = serve(vec![(200, webp()), (404, Vec::new()), (200, vec![0u8; MAX_SHEET_BYTES + 1])]).await;
        let error = download_sheet_urls(&[format!("{base}/0"), format!("{base}/1")], &temp, &running()).await.unwrap_err();
        assert_eq!(error, FetchError::SheetDownload { sheet: 1, status: Some(404) });
        assert_eq!(names(temp.path()), Vec::<String>::new());
        // A sheet larger than the limit is not kept.
        let error = download_sheet_urls(&[format!("{base}/2")], &temp, &running()).await.unwrap_err();
        assert_eq!(error, FetchError::SheetDownload { sheet: 0, status: None });
        // Nothing answers.
        let error = download_sheet_urls(&["http://127.0.0.1:9/sheet/0".to_string()], &temp, &running()).await.unwrap_err();
        assert_eq!(error, FetchError::SheetDownload { sheet: 0, status: None });
        // Cancelled before the first sheet.
        let error = download_sheet_urls(&[format!("{base}/0")], &temp, &AtomicBool::new(true)).await.unwrap_err();
        assert_eq!(error, FetchError::Cancelled);
        // The public function refuses a host that is not YouTube's before any request.
        let storyboard = Storyboard { rows: 3, columns: 3, tile_count: 2, duration: 20.0, sheets: vec![format!("{base}/0")] };
        assert!(matches!(download_sheets(&storyboard, &temp, &running()).await, Err(FetchError::StoryboardUnsupported(_))));
        assert_eq!(names(temp.path()), Vec::<String>::new());
        drop(temp);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_sheet_is_decoded_through_ffmpeg_and_measured() {
        let _path = crate::api_tests::env_as_it_is();
        // The fake FFmpeg writes the YUV form of the drawn sheet (9 tiles).
        let folder = test_folder("decode");
        std::fs::write(folder.join("sheet.y4m"), crate::storyboard::tests::sample("sheet.y4m")).unwrap();
        let tools = fake_tools(&folder, YTDLP_WRITES_CLIP, FFMPEG_WORKS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let base = serve(vec![(200, webp())]).await;
        let paths = download_sheet_urls(&[format!("{base}/0")], &temp, &running()).await.unwrap();
        let storyboard = Storyboard { rows: 3, columns: 3, tile_count: 9, duration: 90.0, sheets: Vec::new() };
        let look = look_at(&tools, storyboard, &paths, &temp, &running()).await.unwrap();
        // The same tiles as the pure decoder gives; their values against Pillow are checked there.
        assert_eq!(look.tiles, crate::storyboard::tests::synthetic_tiles());
        let expected = crate::storyboard::tests::synthetic();
        assert_eq!(look.tiles.len(), 9);
        assert_eq!(look.tiles[2].measures.edge, expected["tiles"][2][0].as_f64().unwrap());
        assert_eq!(look.tiles[8].change, expected["tiles"][8][3].as_f64());
        // The sheets are gone when the look is done.
        assert_eq!(names(temp.path()), Vec::<String>::new());
        let call = calls(&folder, "ffmpeg");
        assert!(call.contains("-protocol_whitelist file -f webp_pipe -i "), "{call}");
        assert!(call.trim_end().ends_with("-frames:v 1 -f yuv4mpegpipe -pix_fmt yuv420p pipe:1"), "{call}");
        drop(temp);
        remove_folder(&folder);
    }

    /// FFmpeg that notes how many sheet files are in the folder when it decodes one, then writes `sheet.y4m`.
    const FFMPEG_COUNTS_SHEETS: &str = r#"
$last = $args[$args.Count - 1]
if ($last -eq 'pipe:1') {
  $dir = Split-Path -Parent $args[[array]::IndexOf($args, '-i') + 1]
  $count = @(Get-ChildItem -LiteralPath $dir -Filter 'sheet-*.img').Count
  [IO.File]::AppendAllText("$PSScriptRoot\sheets-present.txt", "$count`n")
  $bytes = [IO.File]::ReadAllBytes("$PSScriptRoot\sheet.y4m")
  $out = [Console]::OpenStandardOutput()
  $out.Write($bytes, 0, $bytes.Length)
  $out.Flush()
}
exit 0
"#;

    /// The sheets present at each decoding, in order.
    fn sheets_present(folder: &Path) -> Vec<usize> {
        std::fs::read_to_string(folder.join("sheets-present.txt")).unwrap_or_default().lines().map(|line| line.trim().parse().unwrap()).collect()
    }

    /// A sheet is deleted as soon as its tiles are measured, and its picture is dropped with it: the look never
    /// holds the sheets of the whole video (a video of 12 hours has 170 of them), and the folder never holds
    /// more than the sheet that is being read.
    #[tokio::test]
    async fn a_sheet_is_deleted_as_soon_as_its_tiles_are_measured() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("sheet-by-sheet");
        std::fs::write(folder.join("sheet.y4m"), crate::storyboard::tests::sample("sheet.y4m")).unwrap();
        let tools = fake_tools(&folder, YTDLP_WRITES_CLIP, FFMPEG_COUNTS_SHEETS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let paths: Vec<PathBuf> = (0..3)
            .map(|sheet| {
                let path = sheet_path(&temp, sheet);
                std::fs::write(&path, webp()).unwrap();
                path
            })
            .collect();
        let storyboard = Storyboard { rows: 3, columns: 3, tile_count: 27, duration: 270.0, sheets: Vec::new() };
        let look = look_at(&tools, storyboard, &paths, &temp, &running()).await.unwrap();
        assert_eq!(look.tiles.len(), 27);
        assert_eq!(sheets_present(&folder), vec![3, 2, 1], "each sheet is gone before the next is decoded");
        assert_eq!(names(temp.path()), Vec::<String>::new());
        drop(temp);
        remove_folder(&folder);
    }
    /// The look takes one sheet at a time through all of its steps: download, decode, measure, delete. The
    /// folder holds one sheet at the most, a video of 12 hours is never held as its 170 sheets, and a sheet that
    /// fails leaves nothing behind.
    #[tokio::test]
    async fn the_look_downloads_decodes_and_deletes_one_sheet_before_the_next() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("look-by-sheets");
        std::fs::write(folder.join("sheet.y4m"), crate::storyboard::tests::sample("sheet.y4m")).unwrap();
        let tools = fake_tools(&folder, YTDLP_WRITES_CLIP, FFMPEG_COUNTS_SHEETS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let base = serve(vec![(200, webp()), (200, webp()), (200, webp()), (404, Vec::new())]).await;
        let urls = |count: usize| (0..count).map(|sheet| format!("{base}/{sheet}")).collect::<Vec<_>>();
        let storyboard = |tile_count: usize, sheets: Vec<String>| Storyboard { rows: 3, columns: 3, tile_count, duration: tile_count as f64 * 10.0, sheets };

        let look = look_by_sheets(&tools, storyboard(27, urls(3)), &temp, &running()).await.unwrap();
        assert_eq!(look.tiles.len(), 27);
        assert_eq!(sheets_present(&folder), vec![1, 1, 1], "only the sheet that is being read is in the folder");
        assert_eq!(names(temp.path()), Vec::<String>::new());

        // Sheets past the last tile of the video are never downloaded or decoded (the listing can name more).
        std::fs::remove_file(folder.join("sheets-present.txt")).unwrap();
        let look = look_by_sheets(&tools, storyboard(9, urls(3)), &temp, &running()).await.unwrap();
        assert_eq!(look.tiles.len(), 9);
        assert_eq!(sheets_present(&folder), vec![1]);

        // A sheet that cannot be had ends the look with that sheet named, and nothing is left.
        let error = look_by_sheets(&tools, storyboard(36, urls(4)), &temp, &running()).await.unwrap_err();
        assert_eq!(error, FetchError::SheetDownload { sheet: 3, status: Some(404) });
        assert_eq!(names(temp.path()), Vec::<String>::new());

        // A cancel is heard between sheets.
        let error = look_by_sheets(&tools, storyboard(27, urls(3)), &temp, &AtomicBool::new(true)).await.unwrap_err();
        assert_eq!(error, FetchError::Cancelled);
        assert_eq!(names(temp.path()), Vec::<String>::new());
        drop(temp);
        remove_folder(&folder);
    }

    /// A listing that names more tiles than the longest video whose moments can be fetched is refused: what the
    /// look keeps is bounded by the length of a video, not by what the listing claims.
    #[test]
    fn a_listing_with_more_tiles_than_a_video_can_have_is_refused() {
        let grid = |fragments: usize, rate: f64| {
            let mut level = level(fragments, "i.ytimg.com");
            level["rows"] = json!(20);
            level["columns"] = json!(20);
            level["fps"] = json!(rate);
            level
        };
        // 48 hours at a tile every 9.1 s: 19,008 tiles, under the most a look keeps.
        let longest = storyboard_of(&info(grid(48, 0.11), 48.0 * 3600.0)).unwrap();
        assert_eq!(longest.tile_count, 19_008);
        assert!(longest.tile_count <= MAX_TILES);
        // A video of 49 hours makes more.
        let refused = storyboard_of(&info(grid(49, 0.11), 49.0 * 3600.0));
        assert_eq!(refused, Err(FetchError::StoryboardUnsupported("the video is longer than the look reads")));
        // The room in the sheets is not what bounds it: 500 sheets of 400 tiles hold 200,000.
        let roomy = storyboard_of(&info(grid(MAX_SHEETS, 0.11), 100.0 * 3600.0));
        assert_eq!(roomy, Err(FetchError::StoryboardUnsupported("the video is longer than the look reads")));
        // A length that no video has.
        assert!(matches!(storyboard_of(&info(grid(MAX_SHEETS, 0.11), 1.0e9)), Err(FetchError::StoryboardUnsupported(_))));
    }
    #[tokio::test]
    async fn a_sheet_that_cannot_be_decoded_is_a_typed_error_and_is_deleted() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("decode-fail");
        let tools = fake_tools(&folder, YTDLP_WRITES_CLIP, FFMPEG_FAILS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let storyboard = Storyboard { rows: 3, columns: 3, tile_count: 2, duration: 20.0, sheets: Vec::new() };
        let sheet = sheet_path(&temp, 0);
        std::fs::write(&sheet, webp()).unwrap();
        let error = look_at(&tools, storyboard.clone(), &[sheet.clone()], &temp, &running()).await.unwrap_err();
        assert!(matches!(&error, FetchError::SheetDecode { sheet: 0, lines } if lines[0].contains("Invalid data")), "{error:?}");
        assert_eq!(names(temp.path()), Vec::<String>::new());
        // A file that is neither WebP nor JPEG never reaches FFmpeg.
        let before = calls(&folder, "ffmpeg");
        std::fs::write(&sheet, b"<html>not a picture</html>").unwrap();
        let error = look_at(&tools, storyboard.clone(), &[sheet.clone()], &temp, &running()).await.unwrap_err();
        assert!(matches!(error, FetchError::SheetDecode { sheet: 0, .. }));
        assert_eq!(calls(&folder, "ffmpeg"), before);
        // FFmpeg answers with something that is not a picture.
        let empty = Tools::of(Some(folder.join("yt-dlp.cmd")), Some(fake_tool(&folder, "ffmpeg2", "exit 0\n"))).unwrap();
        std::fs::write(&sheet, webp()).unwrap();
        let error = look_at(&empty, storyboard, &[sheet], &temp, &running()).await.unwrap_err();
        assert_eq!(error, FetchError::SheetDecode { sheet: 0, lines: vec![crate::storyboard::Y4M_HEADER.to_string()] });
        drop(temp);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_moment_is_fetched_as_a_section_and_cut_to_one_frame() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("frame");
        let tools = fake_tools(&folder, YTDLP_WRITES_CLIP, FFMPEG_WORKS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let frame = fetch_frame(&tools, "TestVideo01", 340.0, 7, &temp, &running()).await.unwrap();
        assert_eq!(frame, Frame { second: 340.0, path: temp.path().join("frame-0007.jpg") });
        // The clip is deleted at once; only the frame stays until the folder goes.
        assert_eq!(names(temp.path()), ["frame-0007.jpg"]);
        // The picture reading sends JPEG only, so the frame the fetch leaves is a JPEG file.
        assert!(std::fs::read(&frame.path).unwrap().starts_with(&[0xFF, 0xD8, 0xFF]));
        let call = calls(&folder, "yt-dlp");
        // The method V0a proved, each value as one argument.
        assert!(call.contains("-f \"bv[height<=720][vcodec^=avc1]\" --download-sections *338-343 --force-keyframes-at-cuts --paths "), "{call}");
        assert!(call.contains("-o clip-0007.mp4 -- "), "{call}");
        assert!(call.contains("--ffmpeg-location "), "{call}");
        assert!(call.contains("https://www.youtube.com/watch?v=TestVideo01"), "{call}");
        let call = calls(&folder, "ffmpeg");
        assert!(call.contains("-protocol_whitelist file -format_whitelist mov -ss 2 -i "), "{call}");
        // The frame keeps the aspect ratio of the video inside 1280x720 (one argument, no shell).
        assert!(
            call.contains("clip-0007.mp4 -frames:v 1 -vf \"scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2\" -q:v 2 "),
            "{call}"
        );
        // A moment in the first 2 s: the clip starts at 0 and the frame is cut at the moment.
        fetch_frame(&tools, "TestVideo01", 1.5, 8, &temp, &running()).await.unwrap();
        assert!(calls(&folder, "yt-dlp").contains("--download-sections *0-4.5 "));
        assert!(calls(&folder, "ffmpeg").contains("-ss 1.5 -i "));
        let path = temp.path().to_path_buf();
        drop(temp);
        assert!(!path.exists());
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_section_that_fails_is_a_typed_error_and_leaves_nothing() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("section-fail");
        let tools = fake_tools(&folder, YTDLP_FAILS, FFMPEG_WORKS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let error = fetch_frame(&tools, "TestVideo01", 340.0, 1, &temp, &running()).await.unwrap_err();
        assert!(
            matches!(&error, FetchError::Section { second, code, lines } if *second == 340.0 && code == "downloader_outdated" && lines[0].contains("403")),
            "{error:?}"
        );
        // The partial clip yt-dlp left is gone, and FFmpeg was not started.
        assert_eq!(names(temp.path()), Vec::<String>::new());
        assert_eq!(calls(&folder, "ffmpeg"), "");
        // yt-dlp says it worked but wrote no clip.
        let silent = Tools::of(Some(fake_tool(&folder, "yt-dlp2", "exit 0\n")), Some(folder.join("ffmpeg.cmd"))).unwrap();
        let error = fetch_frame(&silent, "TestVideo01", 340.0, 1, &temp, &running()).await.unwrap_err();
        assert!(matches!(&error, FetchError::Section { code, .. } if code == "no_clip"), "{error:?}");
        drop(temp);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_frame_that_cannot_be_cut_is_a_typed_error_and_leaves_nothing() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("cut-fail");
        let tools = fake_tools(&folder, YTDLP_WRITES_CLIP, FFMPEG_FAILS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let error = fetch_frame(&tools, "TestVideo01", 340.0, 1, &temp, &running()).await.unwrap_err();
        assert!(matches!(&error, FetchError::FrameCut { second, lines } if *second == 340.0 && lines[0].contains("Invalid data")), "{error:?}");
        // Neither the clip nor the half-written frame stays.
        assert_eq!(names(temp.path()), Vec::<String>::new());
        drop(temp);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_tool_that_does_not_start_is_reported_as_missing() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("missing");
        let temp = ScreenTemp::create(&folder).unwrap();
        let gone = Tools::of(Some(folder.join("no-yt-dlp.exe")), Some(folder.join("no-ffmpeg.exe"))).unwrap();
        assert_eq!(list_storyboard(&gone, "TestVideo01", &running()).await.unwrap_err(), FetchError::YtdlpMissing);
        assert_eq!(fetch_frames(&gone, "TestVideo01", &[10.0, 20.0], &temp, &running()).await.unwrap_err(), FetchError::YtdlpMissing);
        let no_ffmpeg = Tools::of(Some(fake_tool(&folder, "yt-dlp", YTDLP_WRITES_CLIP)), Some(folder.join("no-ffmpeg.exe"))).unwrap();
        assert_eq!(fetch_frames(&no_ffmpeg, "TestVideo01", &[10.0, 20.0], &temp, &running()).await.unwrap_err(), FetchError::FfmpegMissing);
        let sheet = sheet_path(&temp, 0);
        std::fs::write(&sheet, webp()).unwrap();
        assert_eq!(decode_sheet(&no_ffmpeg, &sheet, 0, &running()).await.unwrap_err(), FetchError::FfmpegMissing);
        std::fs::remove_file(&sheet).unwrap();
        assert_eq!(names(temp.path()), Vec::<String>::new());
        drop(temp);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn one_failed_moment_does_not_stop_the_others() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("frames");
        let tools = fake_tools(&folder, YTDLP_FAILS_ONE, FFMPEG_WORKS);
        let temp = ScreenTemp::create(&folder).unwrap();
        let frames = fetch_frames(&tools, "TestVideo01", &[100.0, 200.0, 300.0], &temp, &running()).await.unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0], Ok(Frame { second: 100.0, path: temp.path().join("frame-0001.jpg") }));
        assert!(matches!(&frames[1], Err(FetchError::Section { second, code, .. }) if *second == 200.0 && code == "temporary"), "{:?}", frames[1]);
        assert_eq!(frames[2], Ok(Frame { second: 300.0, path: temp.path().join("frame-0003.jpg") }));
        assert_eq!(names(temp.path()), ["frame-0001.jpg", "frame-0003.jpg"]);
        let path = temp.path().to_path_buf();
        drop(temp);
        assert!(!path.exists());
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_cancelled_job_stops_the_tool_and_leaves_nothing() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("cancel");
        let tools = fake_tools(&folder, SLEEPS, FFMPEG_WORKS);
        let temp = ScreenTemp::create(&folder).unwrap();
        // Cancelled before the start: no tool runs.
        let stopped = AtomicBool::new(true);
        assert_eq!(fetch_frames(&tools, "TestVideo01", &[100.0], &temp, &stopped).await.unwrap_err(), FetchError::Cancelled);
        assert_eq!(calls(&folder, "yt-dlp"), "");
        // Cancelled while yt-dlp runs: the call returns long before the tool would end.
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let error = fetch_frames(&tools, "TestVideo01", &[100.0, 200.0], &temp, &cancel).await.unwrap_err();
        assert_eq!(error, FetchError::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(8), "{:?}", started.elapsed());
        assert_eq!(names(temp.path()), Vec::<String>::new());
        drop(temp);
        remove_folder(&folder);
    }

    /// The fake tools start `powershell` by name, so they need PATH as it is. A test that changes PATH (the
    /// browser search of `slide_export`) holds the environment lock while it does; a test that starts a tool must not
    /// run meanwhile. Here a stand-in for that test keeps PATH empty for a second and the tool starts inside it.
    #[tokio::test]
    async fn a_tool_started_while_another_test_changes_path_still_runs() {
        if !crate::api_tests::alone("screen_fetch::tests::a_tool_started_while_another_test_changes_path_still_runs") {
            return;
        }
        let folder = test_folder("path-race");
        let tool = fake_tool(&folder, "yt-dlp", "exit 0\n");
        let (inside, inside_signal) = std::sync::mpsc::channel();
        let empty = folder.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let changer = std::thread::spawn(move || {
            let _lock = crate::api_tests::env_changes();
            let mut env = crate::api_tests::EnvChange::new();
            env.set("PATH", Some(empty.as_os_str()));
            inside.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(1000));
        });
        inside_signal.recv().unwrap();
        // The same line as every test that starts a tool: it waits until PATH is back.
        let _path = crate::api_tests::env_as_it_is();
        let ran = run(tokio::process::Command::new(&tool), "yt-dlp", FetchError::YtdlpMissing, &running(), Duration::from_secs(30), 1024).await.unwrap();
        changer.join().unwrap();
        assert!(ran.success, "{}", ran.stderr);
        remove_folder(&folder);
    }

    #[tokio::test]
    async fn a_tool_that_runs_too_long_or_writes_too_much_is_stopped() {
        let _path = crate::api_tests::env_as_it_is();
        let folder = test_folder("limits");
        let slow = fake_tool(&folder, "slow", SLEEPS);
        let started = Instant::now();
        let error = run(tokio::process::Command::new(&slow), "yt-dlp", FetchError::YtdlpMissing, &running(), Duration::from_millis(1200), 1024)
            .await
            .err();
        assert_eq!(error, Some(FetchError::Timeout { tool: "yt-dlp" }));
        assert!(started.elapsed() < Duration::from_secs(8));
        let loud = fake_tool(&folder, "loud", "[Console]::Out.Write('x' * 100000)\nStart-Sleep -Seconds 12\nexit 0\n");
        let started = Instant::now();
        let error = run(tokio::process::Command::new(&loud), "FFmpeg", FetchError::FfmpegMissing, &running(), Duration::from_secs(60), 1024)
            .await
            .err();
        assert_eq!(error, Some(FetchError::TooMuchOutput { tool: "FFmpeg" }));
        assert!(started.elapsed() < Duration::from_secs(8));
        // Error output beyond the limit is dropped, and the tool still ends.
        let wordy = fake_tool(&folder, "wordy", "[Console]::Error.Write('e' * 200000)\n[Console]::Out.Write('ok')\nexit 3\n");
        let ran = run(tokio::process::Command::new(&wordy), "FFmpeg", FetchError::FfmpegMissing, &running(), Duration::from_secs(60), 1024)
            .await
            .unwrap();
        assert!(!ran.success);
        assert_eq!(ran.stdout, b"ok");
        assert_eq!(ran.stderr.len(), MAX_ERROR_BYTES);
        remove_folder(&folder);
    }

    /// Manual check with the real FFmpeg: `cargo test real_ffmpeg -- --ignored --nocapture`.
    /// The drawn WebP sheet must decode to the picture Pillow gives for the same file.
    #[tokio::test]
    #[ignore]
    async fn real_ffmpeg_decodes_the_drawn_sheet_to_pillows_picture() {
        let folder = test_folder("real");
        let tools = Tools::of(Some(folder.join("unused.exe")), crate::ffmpeg::find("ffmpeg")).expect("FFmpeg is needed for this check");
        let sheet = folder.join("sheet.img");
        std::fs::write(&sheet, webp()).unwrap();
        let picture = decode_sheet(&tools, &sheet, 0, &running()).await.unwrap();
        let expected = crate::storyboard::tests::synthetic();
        assert_eq!(crate::storyboard::tests::sha256(&picture.rgb), expected["rgb_sha256"].as_str().unwrap());
        // The stored YUV form is what this FFmpeg writes.
        assert_eq!(picture, crate::storyboard::decode_y4m(&crate::storyboard::tests::sample("sheet.y4m")).unwrap());
        remove_folder(&folder);
    }

    /// Manual network check with the real yt-dlp and FFmpeg (no model call): the storyboard look of
    /// one public video and the frames of its three best moments. Set `DISTILL_YTDLP` to yt-dlp.exe
    /// and `DISTILL_SCREEN_SCRATCH` to a work folder, then:
    /// `cargo test live_youtube_look_and_frames -- --ignored --nocapture`.
    /// With `DISTILL_SCREEN_KEEP` set, the frames are copied there before the folder is deleted.
    #[tokio::test]
    #[ignore]
    async fn live_youtube_look_and_frames() {
        let scratch = PathBuf::from(std::env::var("DISTILL_SCREEN_SCRATCH").expect("DISTILL_SCREEN_SCRATCH"));
        let tools = Tools::find().expect("yt-dlp and FFmpeg are needed for this check");
        println!("tools: {tools:?}");
        let temp = ScreenTemp::create(&scratch).unwrap();
        let started = Instant::now();
        let look = storyboard_look(&tools, "TestVideo01", &temp, &running()).await.unwrap();
        println!(
            "look: {:.1} s, {} sheets, {} tiles, video of {} s; left in the folder: {:?}",
            started.elapsed().as_secs_f64(),
            look.storyboard.sheets.len(),
            look.tiles.len(),
            look.storyboard.duration,
            names(temp.path())
        );
        let targeting = crate::storyboard::target(&look.tiles, &json!({}), look.storyboard.duration);
        println!(
            "verdict {:?}, slide-like share {:.3}, {} moments (cap {}): {:?}",
            targeting.verdict,
            targeting.slide_like_share,
            targeting.moments.len(),
            crate::storyboard::moment_cap(look.storyboard.duration),
            targeting.moments.iter().map(|moment| moment.second).collect::<Vec<_>>()
        );
        let seconds: Vec<f64> = targeting.moments.iter().take(3).map(|moment| moment.second).collect();
        let started = Instant::now();
        let frames = fetch_frames(&tools, "TestVideo01", &seconds, &temp, &running()).await.unwrap();
        println!("frames: {:.1} s for {} moments; in the folder: {:?}", started.elapsed().as_secs_f64(), seconds.len(), names(temp.path()));
        for frame in &frames {
            match frame {
                Ok(frame) => {
                    let data = std::fs::read(&frame.path).unwrap();
                    println!("second {}: {} bytes, JPEG {}", frame.second, data.len(), data.starts_with(&[0xFF, 0xD8, 0xFF]));
                    if let Ok(keep) = std::env::var("DISTILL_SCREEN_KEEP") {
                        std::fs::copy(&frame.path, PathBuf::from(keep).join(frame.path.file_name().unwrap())).unwrap();
                    }
                }
                Err(error) => println!("failed: {error:?}"),
            }
        }
        let folder = temp.path().to_path_buf();
        drop(temp);
        println!("after the job: folder exists = {}", folder.exists());
        assert!(!folder.exists());
        assert!(frames.iter().all(Result::is_ok));
    }

    /// Manual check against V0a's own sheets. They are pictures from videos and are not in the
    /// repository. Set `DISTILL_V0A_DATA` to the folder that holds `<video id>\sheet000.jpg ...`
    /// and `<video id>\features.json`, then: `cargo test v0a_full -- --ignored --nocapture`.
    /// Proves on real pictures: every measure of every tile equals V0a's stored value (the colour
    /// conversion, the 80x36 reduction and the change measure included), and for the three videos
    /// of V0a the slide-like count, the candidates and the repeat check equal V0a's results.
    #[tokio::test]
    #[ignore]
    async fn v0a_full_sheets_through_real_ffmpeg() {
        let data = PathBuf::from(std::env::var("DISTILL_V0A_DATA").expect("DISTILL_V0A_DATA"));
        let tools = Tools::of(Some(data.join("unused.exe")), crate::ffmpeg::find("ffmpeg")).expect("FFmpeg is needed for this check");
        println!("video        tiles  edge!=  ncol!=  top3!=  diff!=  rule!=  slide-like  share  stable  after-repeat-check");
        let mut videos: Vec<PathBuf> = std::fs::read_dir(&data).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.join("features.json").is_file()).collect();
        videos.sort();
        for video in videos {
            let expected: Value = serde_json::from_slice(&std::fs::read(video.join("features.json")).unwrap()).unwrap();
            let expected = expected.as_array().unwrap();
            let mut pictures = Vec::new();
            for sheet in 0.. {
                let path = video.join(format!("sheet{sheet:03}.jpg"));
                if !path.is_file() {
                    break;
                }
                pictures.push(decode_sheet(&tools, &path, sheet, &running()).await.unwrap());
            }
            let tiles = crate::storyboard::tiles_of(&pictures, 3, 3, expected.len()).unwrap();
            assert_eq!(tiles.len(), expected.len());
            let mut differ = [0usize; 5];
            for (tile, want) in tiles.iter().zip(expected) {
                let wanted = crate::storyboard::Measures {
                    edge: want["edge"].as_f64().unwrap(),
                    colours: want["ncol"].as_u64().unwrap() as usize,
                    top3: want["top3"].as_f64().unwrap(),
                };
                differ[0] += (tile.measures.edge != wanted.edge) as usize;
                differ[1] += (tile.measures.colours != wanted.colours) as usize;
                differ[2] += (tile.measures.top3 != wanted.top3) as usize;
                differ[3] += (tile.change != want["diff"].as_f64()) as usize;
                differ[4] += (tile.slide_like() != crate::storyboard::slide_like(&wanted)) as usize;
            }
            let stable = crate::storyboard::stable_candidates(&tiles, 1e9);
            let kept = crate::storyboard::without_repeats(stable.clone(), &tiles);
            println!(
                "{:<12} {:<6} {:<7} {:<7} {:<7} {:<7} {:<7} {:<11} {:<6.3} {:<7} {}",
                video.file_name().unwrap().to_string_lossy(),
                tiles.len(),
                differ[0],
                differ[1],
                differ[2],
                differ[3],
                differ[4],
                tiles.iter().filter(|tile| tile.slide_like()).count(),
                crate::storyboard::slide_like_share(&tiles),
                stable.len(),
                kept.len()
            );
            assert_eq!(differ, [0; 5]);
            let results = crate::storyboard::tests::v0a();
            let known = &results["videos"][video.file_name().unwrap().to_string_lossy().as_ref()];
            if known.is_object() {
                assert_eq!(tiles.iter().filter(|tile| tile.slide_like()).count() as u64, known["slide_like_tiles"].as_u64().unwrap());
                let positions: Vec<usize> = stable.iter().map(|candidate| candidate.position).collect();
                assert_eq!(json!(positions), known["candidate_tiles"]);
                if let Some(unique) = known["unique_after_repeat_check"].as_u64() {
                    assert_eq!(kept.len() as u64, unique);
                }
            }
        }
    }
}
