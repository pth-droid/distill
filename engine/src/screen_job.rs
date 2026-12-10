//! The screen step of a YouTube job (change `video-analysis`, task F4b): what the worker keeps about it and
//! what it tells the reader. The worker (`worker/screen.rs`) runs the step; this module holds the parts that
//! need no database and no tool:
//!
//! - the record the step keeps in the job's checkpoint `screen_step`: the moments it chose (so that the
//!   storyboard is looked at once per job), one line for each frame (so that a frame is sent to a provider at
//!   most once per job, also across a wait, a stop or a restart), the accepted readings (text only), and the
//!   reason when the step ended without screen content;
//! - the reason codes and the one limitation line a reason gives the piece;
//! - the two seams to the outside world: the tools layer (storyboard look and frame fetch) and, in the
//!   worker, the picture provider. The app uses yt-dlp and FFmpeg; tests and the browser-test server use fakes.
//!
//! Nothing here keeps a picture, a path of a picture, a key or any text that a tool, a provider or a picture
//! produced, except the readings that `screen::accept_reading` accepted.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use crate::screen_fetch::{FetchError, Frame, Look, ScreenTemp, Tools};
use crate::screen_read::Reading;
use crate::storyboard::{Targeting, Verdict};

/// The checkpoint of the step. It holds the plan, the frame ledger, the accepted readings and the reason.
pub const CHECKPOINT: &str = "screen_step";
const VERSION: u64 = 1;

/// Reason codes of the step itself. A reason that comes from the fetch is `FetchError::code()`; one that comes
/// from the picture reading is the status of `read_frames_for_job` (`unavailable`, `cannot_read`, `over_cap`).
pub const NOT_SLIDE_LIKE: &str = "not_slide_like";
pub const NO_MOMENTS: &str = "no_moments";
pub const ALL_FRAMES_FAILED: &str = "all_frames_failed";
pub const NO_READABLE_FRAME: &str = "no_readable_frame";
pub const DECLINED: &str = "declined";
pub const INTERRUPTED: &str = "interrupted";
pub const INTERNAL: &str = "internal";
/// The reading was cut short by the subscription tool chosen for pictures: its usage limit was reached
/// (`screen_read::SUBSCRIPTION_LIMIT`), or it showed a tool, a command or a file read that it was told not to have.
pub(crate) use crate::screen_read::SUBSCRIPTION_LIMIT;
pub const LOCKDOWN_FAILED: &str = "lockdown_failed";
/// The third frame in a row on which the subscription tool failed (a time limit, a failed call, an unreadable answer).
pub(crate) use crate::screen_read::SUBSCRIPTION_UNRELIABLE;

/// The one line a reason adds to the limitations of the piece. App-written, English (like the lines of the
/// screen pass); it says what was not done and why, and nothing that a tool, a provider or a picture said.
pub fn limitation_line(code: &str) -> String {
    // A reading that was cut short by the subscription tool keeps what was read: the screen content is incomplete,
    // or missing when nothing was read before the stop.
    let cut_short = match code {
        SUBSCRIPTION_LIMIT => Some("the usage limit of the subscription chosen for pictures was reached, so the reading stopped there."),
        LOCKDOWN_FAILED => Some("the subscription tool chosen for pictures did something it was told not to do, so the reading was stopped."),
        SUBSCRIPTION_UNRELIABLE => Some("the subscription tool chosen for pictures failed on three pictures in a row, so the reading stopped there."),
        _ => None,
    };
    if let Some(why) = cut_short {
        return format!("Screen content is missing or incomplete: {why}");
    }
    let why = match code {
        "ytdlp_missing" | "ffmpeg_missing" => "a tool that gets the video's pictures is not installed.",
        NOT_SLIDE_LIKE => "the video's screen does not show slides, tables or charts.",
        NO_MOMENTS => "no moment of the video's screen was chosen to be read.",
        "listing_failed" | "storyboard_missing" | "storyboard_unsupported" | "sheet_download_failed" | "sheet_decode_failed" => {
            "the video's preview pictures could not be used."
        }
        "section_failed" | "frame_cut_failed" | "timeout" | "too_much_output" | "disk" | "invalid_video" | "invalid_moment" | ALL_FRAMES_FAILED => {
            "the video's pictures could not be fetched."
        }
        DECLINED => "sending the video's pictures was declined.",
        "unavailable" | "cannot_read" => "the picture model chosen in Settings cannot be used.",
        "over_cap" => "the limit of pictures for this video was reached.",
        NO_READABLE_FRAME => "none of the video's pictures could be read.",
        INTERRUPTED => "reading the pictures was interrupted before it finished.",
        _ => "the step could not finish.",
    };
    format!("Screen content was not used: {why}")
}

/// What became of one planned frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameState {
    /// Chosen, and not yet handed to a provider (it may not be fetched yet).
    Pending,
    /// The frame could not be fetched; it is not tried again.
    FetchFailed,
    /// Handed to the picture reading; the answer is not recorded yet. A frame found in this state after a
    /// restart may have been sent, so it is never sent again.
    Sending,
    Accepted,
    /// Read or tried, and gave no reading; it is not sent again.
    Rejected,
    /// Found `Sending` when the step started again.
    Lost,
}

impl FrameState {
    fn word(self) -> &'static str {
        match self {
            FrameState::Pending => "pending",
            FrameState::FetchFailed => "fetch_failed",
            FrameState::Sending => "sending",
            FrameState::Accepted => "accepted",
            FrameState::Rejected => "rejected",
            FrameState::Lost => "lost",
        }
    }

    fn of(word: &str) -> Option<Self> {
        Some(match word {
            "pending" => FrameState::Pending,
            "fetch_failed" => FrameState::FetchFailed,
            "sending" => FrameState::Sending,
            "accepted" => FrameState::Accepted,
            "rejected" => FrameState::Rejected,
            "lost" => FrameState::Lost,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlannedFrame {
    /// `screen-NNNNNN`, numbered in time order.
    pub id: String,
    pub second: f64,
    pub state: FrameState,
    /// A stable code for a frame that failed (never text from a tool or a provider).
    pub code: Option<String>,
}

/// The record of the step in the job's checkpoint.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The job that made the record. A record that came with a copy of another job's checkpoints is kept only
    /// when it holds readings: a refusal or a failure of another job does not stand for this one.
    pub job_id: String,
    pub video_id: String,
    /// The content hash of the captions the moments were ranked against.
    pub source_hash: String,
    pub duration: f64,
    pub slide_like_share: f64,
    pub frames: Vec<PlannedFrame>,
    /// The accepted readings, as screen snippets. Text only.
    pub snippets: Vec<Value>,
    pub done: bool,
    pub reason: Option<String>,
}

impl Record {
    /// A plan: one pending frame for each chosen second, ids in time order. The seconds come from
    /// `storyboard::target` (best first); the ids follow the video, not the ranking.
    pub fn plan(video_id: &str, source_hash: &str, duration: f64, slide_like_share: f64, seconds: &[f64]) -> Self {
        let mut ordered: Vec<f64> = seconds.to_vec();
        ordered.sort_by(|left, right| left.total_cmp(right));
        ordered.dedup();
        let frames = ordered
            .into_iter()
            .enumerate()
            .map(|(index, second)| PlannedFrame { id: format!("screen-{:06}", index + 1), second, state: FrameState::Pending, code: None })
            .collect();
        Self { job_id: String::new(), video_id: video_id.into(), source_hash: source_hash.into(), duration, slide_like_share, frames, snippets: Vec::new(), done: false, reason: None }
    }

    /// A step that ended before it chose any moment.
    pub fn ended(video_id: &str, source_hash: &str, reason: &str) -> Self {
        Self {
            job_id: String::new(),
            video_id: video_id.into(),
            source_hash: source_hash.into(),
            duration: 0.0,
            slide_like_share: 0.0,
            frames: Vec::new(),
            snippets: Vec::new(),
            done: true,
            reason: Some(reason.into()),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "version": VERSION,
            "job_id": self.job_id,
            "video_id": self.video_id,
            "source_hash": self.source_hash,
            "duration": self.duration,
            "slide_like_share": self.slide_like_share,
            "state": if self.done { "done" } else { "planned" },
            "reason": self.reason,
            "frames": self.frames.iter().map(|frame| json!({
                "id": frame.id, "second": frame.second, "state": frame.state.word(), "code": frame.code,
            })).collect::<Vec<_>>(),
            "snippets": self.snippets,
        })
    }

    /// The record as it was stored; `None` for anything that is not a record of this version.
    pub fn from_value(value: &Value) -> Option<Self> {
        let map = value.as_object()?;
        if map.get("version")?.as_u64()? != VERSION {
            return None;
        }
        let text = |key: &str| map.get(key).and_then(Value::as_str).map(str::to_string);
        let done = match map.get("state")?.as_str()? {
            "done" => true,
            "planned" => false,
            _ => return None,
        };
        let mut frames = Vec::new();
        for frame in map.get("frames")?.as_array()? {
            let id = frame.get("id")?.as_str().filter(|id| crate::screen::is_screen_id(id))?;
            let second = frame.get("second")?.as_f64().filter(|second| second.is_finite() && *second >= 0.0)?;
            frames.push(PlannedFrame {
                id: id.to_string(),
                second,
                state: FrameState::of(frame.get("state")?.as_str()?)?,
                code: frame.get("code").and_then(Value::as_str).map(str::to_string),
            });
        }
        let snippets = map.get("snippets")?.as_array()?.clone();
        Some(Self {
            job_id: text("job_id").unwrap_or_default(),
            video_id: text("video_id")?,
            source_hash: text("source_hash")?,
            duration: map.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
            slide_like_share: map.get("slide_like_share").and_then(Value::as_f64).unwrap_or(0.0),
            frames,
            snippets,
            done,
            reason: text("reason"),
        })
    }

    /// Whether this job may use the record: its own, or one that holds readings (those were paid for and are
    /// about the video, not about the job).
    pub fn usable_by(&self, job_id: &str) -> bool {
        self.job_id == job_id || (self.done && !self.snippets.is_empty())
    }

    /// Whether this record belongs to this video and these captions. The moments were ranked against the
    /// captions; a record made for other captions is not used.
    pub fn is_for(&self, video_id: &str, source_hash: &str) -> bool {
        self.video_id == video_id && self.source_hash == source_hash
    }

    /// The frames that may still be fetched and sent.
    pub fn pending(&self) -> Vec<&PlannedFrame> {
        self.frames.iter().filter(|frame| frame.state == FrameState::Pending).collect()
    }

    /// A frame that was `Sending` when the step started again may or may not have reached the provider: it is
    /// not sent a second time. Returns how many frames this made lost.
    pub fn close_interrupted(&mut self) -> usize {
        let mut lost = 0;
        for frame in self.frames.iter_mut().filter(|frame| frame.state == FrameState::Sending) {
            frame.state = FrameState::Lost;
            frame.code = Some(INTERRUPTED.into());
            lost += 1;
        }
        lost
    }

    fn frame_mut(&mut self, id: &str) -> Option<&mut PlannedFrame> {
        self.frames.iter_mut().find(|frame| frame.id == id)
    }

    /// Frames that could not be fetched, by id and code. They are not tried again.
    pub fn fetch_failed(&mut self, id: &str, code: &str) {
        if let Some(frame) = self.frame_mut(id) {
            frame.state = FrameState::FetchFailed;
            frame.code = Some(code.into());
        }
    }

    /// The frames now go to the picture reading. Saved BEFORE the call, so that a stop or a crash in the call
    /// cannot lead to a second send.
    pub fn sending(&mut self, ids: &[String]) {
        for id in ids {
            if let Some(frame) = self.frame_mut(id) {
                frame.state = FrameState::Sending;
            }
        }
    }

    /// The call sent nothing (the job waits for the card, or the setting went off): back to `Pending`.
    pub fn nothing_sent(&mut self, ids: &[String]) {
        for id in ids {
            if let Some(frame) = self.frame_mut(id).filter(|frame| frame.state == FrameState::Sending) {
                frame.state = FrameState::Pending;
            }
        }
    }

    /// Takes the result of a reading of the frames `ids`. An accepted reading is stored (after the strict
    /// check that a reload of the source makes); a frame that was not sent at all stays pending, except one
    /// whose file was unusable; every other failure is final for the frame.
    pub fn apply_reading(&mut self, ids: &[String], reading: &Reading) {
        for id in ids {
            let accepted = reading.snippets.iter().find(|snippet| snippet.get("id").and_then(Value::as_str) == Some(id));
            let rejection = reading.rejections.iter().find(|item| &item.frame_id == id);
            let (state, code) = match (accepted, rejection) {
                (Some(snippet), _) => {
                    let mut snippet = snippet.clone();
                    match crate::screen::normalize_screen_snippet(&mut snippet) {
                        Ok(()) => {
                            self.snippets.retain(|stored| stored.get("id") != snippet.get("id"));
                            self.snippets.push(snippet);
                            (FrameState::Accepted, None)
                        }
                        Err(_) => (FrameState::Rejected, Some("invalid_reading".to_string())),
                    }
                }
                (None, Some(item)) if matches!(item.code.as_str(), "not_sent" | "over_cap") => (FrameState::Pending, None),
                (None, Some(item)) => (FrameState::Rejected, Some(item.code.clone())),
                (None, None) => (FrameState::Lost, Some(INTERRUPTED.to_string())),
            };
            if let Some(frame) = self.frame_mut(id) {
                frame.state = state;
                frame.code = code;
            }
        }
    }

    /// The frame ends the reading: the third in a row on which the subscription tool failed. Its code says so.
    pub fn mark_unreliable(&mut self, id: &str) {
        if let Some(frame) = self.frame_mut(id) {
            frame.code = Some(SUBSCRIPTION_UNRELIABLE.to_string());
        }
    }

    /// The code of the stop that cut the reading short: a frame that the subscription tool chosen for pictures
    /// ended with its usage limit, or with a tool it was told not to have, or on which it failed for the third
    /// time in a row. The reading ends at that frame, and
    /// what was read before it is kept. `None` when no frame ended so.
    pub fn cut_short(&self) -> Option<&'static str> {
        self.frames.iter().find_map(|frame| match frame.code.as_deref() {
            Some(SUBSCRIPTION_LIMIT) => Some(SUBSCRIPTION_LIMIT),
            Some(LOCKDOWN_FAILED) => Some(LOCKDOWN_FAILED),
            Some(SUBSCRIPTION_UNRELIABLE) => Some(SUBSCRIPTION_UNRELIABLE),
            _ => None,
        })
    }

    /// The step is over. Without a reading the reason says why; the stable code is the first that fits. A
    /// reading that the subscription tool cut short gives its own reason, which says so.
    pub fn finish(&mut self) {
        self.done = true;
        if !self.snippets.is_empty() {
            self.reason = None;
            return;
        }
        if let Some(code) = self.cut_short() {
            self.reason = Some(code.to_string());
            return;
        }
        let any = |state: FrameState| self.frames.iter().any(|frame| frame.state == state);
        self.reason = Some(
            if any(FrameState::Lost) {
                INTERRUPTED
            } else if any(FrameState::Accepted) || any(FrameState::Rejected) || any(FrameState::Pending) || any(FrameState::Sending) {
                NO_READABLE_FRAME
            } else {
                ALL_FRAMES_FAILED
            }
            .to_string(),
        );
    }

    /// The step is over with this reason (a failure that is not about one frame).
    pub fn end(&mut self, reason: &str) {
        self.done = true;
        self.reason = if self.snippets.is_empty() { Some(reason.to_string()) } else { None };
    }

    /// The screen track: the accepted readings in time order. Only a snippet that passes the strict check of
    /// the source is kept, so a stored track never fails a reload.
    pub fn track(&self) -> Vec<Value> {
        let mut track: Vec<Value> = Vec::new();
        for snippet in &self.snippets {
            let mut checked = snippet.clone();
            if crate::screen::normalize_screen_snippet(&mut checked).is_ok()
                && !track.iter().any(|other| other.get("id") == checked.get("id"))
            {
                track.push(checked);
            }
        }
        track.sort_by(|left, right| {
            let second = |snippet: &Value| snippet.get("second").and_then(Value::as_f64).unwrap_or(0.0);
            second(left).total_cmp(&second(right))
        });
        track
    }
}

/// The content hash of the captions of a source: what the moments of a record were ranked against.
pub fn caption_hash(source: &Value) -> String {
    let snippets: Vec<Value> = source.get("snippets").and_then(Value::as_array).cloned().unwrap_or_default();
    crate::models::content_hash(&snippets)
}

/// The seconds to fetch, or why there is nothing to fetch: the verdict of the storyboard look and the moments
/// that `storyboard::target` chose under its caps.
pub fn moments_of(targeting: &Targeting) -> Result<Vec<f64>, &'static str> {
    if targeting.verdict == Verdict::NoSlideLikeScreen {
        return Err(NOT_SLIDE_LIKE);
    }
    if targeting.moments.is_empty() {
        return Err(NO_MOMENTS);
    }
    Ok(targeting.moments.iter().map(|moment| moment.second).collect())
}

/// The source with its screen track. A source of today has none, and a track that is empty is not written.
pub fn with_track(source: &Value, track: Vec<Value>) -> Value {
    let mut merged = source.clone();
    if let Some(map) = merged.as_object_mut() {
        map.remove(crate::screen::SCREEN_TRACK);
        if !track.is_empty() {
            map.insert(crate::screen::SCREEN_TRACK.into(), Value::Array(track));
        }
    }
    merged
}

// ---- The tools layer ----

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the step needs from the outside world: the cheap storyboard look, and the frames of the chosen
/// moments. The app's version runs yt-dlp and FFmpeg (`screen_fetch`); a test gives drawn tiles and files.
pub trait ScreenTools: Send + Sync {
    fn look<'a>(&'a self, video_id: &'a str, temp: &'a ScreenTemp, cancel: &'a AtomicBool) -> BoxFuture<'a, Result<Look, FetchError>>;

    fn frames<'a>(
        &'a self,
        video_id: &'a str,
        seconds: &'a [f64],
        temp: &'a ScreenTemp,
        cancel: &'a AtomicBool,
    ) -> BoxFuture<'a, Result<Vec<Result<Frame, FetchError>>, FetchError>>;
}

/// The tools of the app: yt-dlp and FFmpeg as the engine already finds them for captions and audio.
#[cfg_attr(test, allow(dead_code))] // a unit test never reaches the real tools
pub struct RealTools(Tools);

#[cfg_attr(test, allow(dead_code))]
impl RealTools {
    pub fn find() -> Result<Self, FetchError> {
        Tools::find().map(Self)
    }
}

impl ScreenTools for RealTools {
    fn look<'a>(&'a self, video_id: &'a str, temp: &'a ScreenTemp, cancel: &'a AtomicBool) -> BoxFuture<'a, Result<Look, FetchError>> {
        Box::pin(crate::screen_fetch::storyboard_look(&self.0, video_id, temp, cancel))
    }

    fn frames<'a>(
        &'a self,
        video_id: &'a str,
        seconds: &'a [f64],
        temp: &'a ScreenTemp,
        cancel: &'a AtomicBool,
    ) -> BoxFuture<'a, Result<Vec<Result<Frame, FetchError>>, FetchError>> {
        Box::pin(crate::screen_fetch::fetch_frames(&self.0, video_id, seconds, temp, cancel))
    }
}

// ---- Temporary pictures ----

/// Where the pictures of a job's screen step live: a folder of the system's temporary folder, never the
/// library. Every `ScreenTemp` folder inside it deletes itself; this is the place to look for leftovers.
pub fn temp_parent() -> PathBuf {
    std::env::temp_dir().join("distill-screen")
}

/// Removes folders that a step left behind when the engine was killed (a `ScreenTemp` deletes itself on every
/// other ending). Only folders that this module names (`screen-` and 16 hex digits) and that nobody touched
/// for `older_than` are removed; one job runs at a time, so a young folder may belong to the running step.
pub fn sweep_stale(parent: &Path, older_than: Duration) -> usize {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let ours = name.strip_prefix("screen-").is_some_and(|rest| rest.len() == 16 && rest.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| SystemTime::now().duration_since(time).ok())
            .is_some_and(|age| age >= older_than);
        if ours && old && entry.path().is_dir() && std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

// ---- Fakes for tests and the browser-test server ----

/// Tools that draw instead of fetching. Nothing here starts a program or opens a connection. The "pictures"
/// are small files with a JPEG signature and `MARKER` inside, so a test can tell whether one reached a
/// provider, a log or the library.
#[cfg(any(test, feature = "test-fixtures"))]
#[allow(dead_code)] // the browser-test build uses a few of the knobs; unit tests use all
pub mod fake {
    use super::*;
    use crate::storyboard::{Measures, Tile, SMALL_HEIGHT, SMALL_WIDTH};
    use crate::screen_fetch::Storyboard;
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Arc, Mutex};

    /// Inside every drawn frame file and sheet file.
    pub const MARKER: &[u8] = b"PIXELS-MARKER-7f3a9c";

    /// A hook that runs inside a tool call (to raise a cancel, to panic, to wait for the cancel flag).
    pub type Hook = Arc<dyn Fn(&AtomicBool) + Send + Sync>;

    /// What the tools were asked, counted.
    #[derive(Default)]
    pub struct Calls {
        pub looks: AtomicUsize,
        pub fetches: AtomicUsize,
        /// Seconds asked in each `frames` call.
        pub fetched_seconds: Mutex<Vec<Vec<f64>>>,
        /// Every folder the tools wrote into, kept to prove it is gone.
        pub folders: Mutex<Vec<PathBuf>>,
    }

    impl Calls {
        pub fn total(&self) -> usize {
            self.looks.load(std::sync::atomic::Ordering::SeqCst) + self.fetches.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    #[derive(Clone)]
    pub struct FakeTools {
        pub calls: Arc<Calls>,
        pub look: Arc<dyn Fn() -> Result<Look, FetchError> + Send + Sync>,
        /// For a second: the frame is drawn, or this error.
        pub frame: Arc<dyn Fn(f64) -> Result<(), FetchError> + Send + Sync>,
        /// Runs inside `look` after the sheet was written, and inside `frames` after the frames were written.
        pub in_look: Option<Hook>,
        pub in_frames: Option<Hook>,
    }

    /// Tiles of a video that shows `stretches` slides, each `length` tiles long, with a different grey for
    /// each (so none is taken for a slide that came back), and `gap` tiles of faces between them.
    pub fn slide_tiles(stretches: usize, length: usize, gap: usize) -> Vec<Tile> {
        let mut tiles = Vec::new();
        for stretch in 0..stretches {
            for position in 0..length {
                let index = tiles.len();
                tiles.push(Tile {
                    index,
                    measures: Measures { edge: 0.12, colours: 20, top3: 0.5 },
                    change: if position == 0 { Some(60.0) } else { Some(0.0) },
                    small: noise(stretch),
                });
            }
            for _ in 0..gap {
                let index = tiles.len();
                tiles.push(Tile { index, measures: Measures { edge: 0.01, colours: 200, top3: 0.1 }, change: Some(60.0), small: vec![200; SMALL_WIDTH * SMALL_HEIGHT] });
            }
        }
        tiles
    }

    /// The small grey picture of the slide with this number: pseudo-random bytes from a seed of its own, so
    /// that no two slides are taken for one that came back.
    fn noise(seed: usize) -> Vec<u8> {
        let mut state = (seed as u32).wrapping_mul(2_654_435_761).wrapping_add(1);
        (0..SMALL_WIDTH * SMALL_HEIGHT)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect()
    }

    /// Tiles of a talking head: nothing slide-like.
    pub fn face_tiles(count: usize) -> Vec<Tile> {
        (0..count)
            .map(|index| Tile { index, measures: Measures { edge: 0.01, colours: 200, top3: 0.1 }, change: (index > 0).then_some(60.0), small: vec![100; SMALL_WIDTH * SMALL_HEIGHT] })
            .collect()
    }

    pub fn look_of(tiles: Vec<Tile>) -> Look {
        let duration = tiles.len() as f64 * 10.0 + 5.0;
        Look { storyboard: Storyboard { rows: 5, columns: 5, tile_count: tiles.len(), duration, sheets: vec!["https://i.ytimg.com/sb/fixture/storyboard3_L2/M0.jpg".into()] }, tiles }
    }

    impl FakeTools {
        /// A video with `stretches` slides: the storyboard look finds them, every frame can be drawn.
        pub fn slides(stretches: usize) -> Self {
            // 9 tiles (90 s) for each slide: the cap of 40 moments an hour lets one moment through for each.
            let look = look_of(slide_tiles(stretches, 8, 1));
            Self {
                calls: Arc::new(Calls::default()),
                look: Arc::new(move || Ok(look.clone())),
                frame: Arc::new(|_| Ok(())),
                in_look: None,
                in_frames: None,
            }
        }

        pub fn looking(mut self, look: impl Fn() -> Result<Look, FetchError> + Send + Sync + 'static) -> Self {
            self.look = Arc::new(look);
            self
        }

        pub fn framing(mut self, frame: impl Fn(f64) -> Result<(), FetchError> + Send + Sync + 'static) -> Self {
            self.frame = Arc::new(frame);
            self
        }

        pub fn in_look(mut self, hook: impl Fn(&AtomicBool) + Send + Sync + 'static) -> Self {
            self.in_look = Some(Arc::new(hook));
            self
        }

        pub fn in_frames(mut self, hook: impl Fn(&AtomicBool) + Send + Sync + 'static) -> Self {
            self.in_frames = Some(Arc::new(hook));
            self
        }

        fn note(&self, temp: &ScreenTemp) {
            let mut folders = self.calls.folders.lock().unwrap();
            if !folders.iter().any(|folder| folder == temp.path()) {
                folders.push(temp.path().to_path_buf());
            }
        }
    }

    /// A small real JPEG (the test encoder draws it, no third-party picture): a slide whose digits are the
    /// second, so no two seconds give the same bytes, with `MARKER` in its comment.
    pub fn drawn_bytes(second: f64) -> Vec<u8> {
        let figure = format!("{}", second as u64);
        let rows = [crate::test_pictures::Row { figure: &figure, struck_out: false }];
        crate::test_pictures::slide_jpeg(320, 184, second as u64, &rows, MARKER)
    }

    impl ScreenTools for FakeTools {
        fn look<'a>(&'a self, _video_id: &'a str, temp: &'a ScreenTemp, cancel: &'a AtomicBool) -> BoxFuture<'a, Result<Look, FetchError>> {
            Box::pin(async move {
                self.calls.looks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.note(temp);
                std::fs::write(temp.path().join("sheet-0.jpg"), drawn_bytes(0.0)).map_err(|_| FetchError::Disk)?;
                if let Some(hook) = &self.in_look {
                    let (hook, flag) = (hook.clone(), cancel);
                    tokio::task::block_in_place(|| hook(flag));
                }
                if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(FetchError::Cancelled);
                }
                (self.look)()
            })
        }

        fn frames<'a>(
            &'a self,
            _video_id: &'a str,
            seconds: &'a [f64],
            temp: &'a ScreenTemp,
            cancel: &'a AtomicBool,
        ) -> BoxFuture<'a, Result<Vec<Result<Frame, FetchError>>, FetchError>> {
            Box::pin(async move {
                self.calls.fetches.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.calls.fetched_seconds.lock().unwrap().push(seconds.to_vec());
                self.note(temp);
                let mut frames = Vec::new();
                for (index, second) in seconds.iter().enumerate() {
                    frames.push(match (self.frame)(*second) {
                        Ok(()) => {
                            let path = temp.path().join(format!("frame-{:04}.jpg", index + 1));
                            std::fs::write(&path, drawn_bytes(*second)).map_err(|_| FetchError::Disk)?;
                            Ok(Frame { second: *second, path })
                        }
                        Err(error @ (FetchError::Cancelled | FetchError::YtdlpMissing | FetchError::FfmpegMissing | FetchError::Disk)) => return Err(error),
                        Err(error) => Err(error),
                    });
                }
                if let Some(hook) = &self.in_frames {
                    let (hook, flag) = (hook.clone(), cancel);
                    tokio::task::block_in_place(|| hook(flag));
                }
                if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(FetchError::Cancelled);
                }
                Ok(frames)
            })
        }
    }
}

#[cfg(test)]
mod tests;
