//! The drawing: a headless browser draws the show and encodes it, and FFmpeg puts it into an MP4 (task T2). The
//! signatures of the public functions are the contract with the video job (T3).
//!
//! The way of a drawing: `route` opens it under a key of its own, `browser` starts the headless browser at its page (`page`,
//! `assets/video/draw.js`), the page sends the H.264 stream back in parts, and `watch` waits for the end. `mp4` then puts the
//! stream and the sound into the file.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{kit, VideoError};
use crate::providers::Cancelled;

mod browser;
mod mp4;
pub(crate) mod page;
pub(crate) mod route;
mod show;

use browser::Running;
use page::Kit;
use route::{Opened, Opening};

pub use mp4::mux;
pub use show::show;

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

fn stopped() -> VideoError {
    VideoError::new("drawing_stopped", "The drawing stopped before the video was complete. Try again.")
}

/// The same with what is known about the stop, for the technical details of the job. `signs` says how often the page
/// had shown that it goes on: with none, the browser never got to draw.
fn stopped_at(reason: &str, signs: u64, pictures: u64) -> VideoError {
    VideoError { details: Some(json!({"reason": reason, "signs": signs, "pictures": pictures})), ..stopped() }
}

/// A browser that could not start, or ended before its page said anything. Nothing is drawn yet, so it costs only a
/// moment to start it once more.
fn never_began(error: &VideoError) -> bool {
    error.details.as_ref().is_some_and(|details| {
        details["signs"] == 0 && (details["reason"] == "browser_ended" || details["reason"] == "browser_start")
    })
}

const PAUSE_BEFORE_A_NEW_START: Duration = Duration::from_secs(1);

fn wrong_length() -> VideoError {
    VideoError::new("drawing_wrong_length", "The drawing has the wrong number of pictures, so no video was saved. Try again.")
}

fn storage() -> VideoError {
    VideoError::new("storage", "The video could not be saved. Check the free space on the disk.")
}

/// Technical details go to standard error, as for the reading of pictures: codes and numbers, no path and no text.
fn log(line: &str) {
    eprintln!("video-draw: {line}");
}

/// The first browser that is new enough; otherwise `browser_missing` or `browser_old`. It starts none.
pub fn browser() -> Result<Browser, VideoError> {
    browser::find()
}

/// Draws the show into a raw H.264 file. `progress` gets the number of frames that are done.
pub async fn draw(
    show: &Value, browser: &Browser, out: &Path, cancelled: Option<&Cancelled>, progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<DrawReport, VideoError> {
    let setup = Setup { port: port_of_the_app().await?, kit: kit_of_the_app(), temp: std::env::temp_dir(), limits: Limits::default() };
    draw_with(&setup, show, browser, out, cancelled, progress).await
}

/// The scenes of the app: the templates and the stage that are compiled in.
fn kit_of_the_app() -> Kit {
    Kit { templates: kit::templates().to_vec(), files: kit::files().to_vec() }
}

static PORT: AtomicU16 = AtomicU16::new(0);

/// The app serves its routes at this port of 127.0.0.1 from now on.
pub(crate) fn served_at(port: u16) {
    PORT.store(port, Ordering::SeqCst);
}

/// Removes the browser profiles that a killed engine left in the temporary folder. Called when the engine starts and
/// before each drawing.
pub(crate) fn sweep_left_over_profiles() {
    browser::sweep(&std::env::temp_dir());
}

/// The worker starts a moment before the server, so a job that goes on after a restart can be here first.
async fn port_of_the_app() -> Result<u16, VideoError> {
    for _ in 0..200 {
        match PORT.load(Ordering::SeqCst) {
            0 => tokio::time::sleep(Duration::from_millis(50)).await,
            port => return Ok(port),
        }
    }
    Err(stopped())
}

/// What a drawing works with. The app has one set; a test brings its own.
struct Setup {
    port: u16,
    kit: Kit,
    /// Where the profile of the browser stands while it runs.
    temp: PathBuf,
    limits: Limits,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Until the first sign of the page: the browser starts, and the page loads its fonts and fits its texts.
    pub start: Duration,
    /// Between two signs after that (spec, section 5 point 15).
    pub quiet: Duration,
    /// The largest finished file.
    pub bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { start: Duration::from_secs(120), quiet: Duration::from_secs(30), bytes: MOST_BYTES }
    }
}

/// A finished video is at most this large (AC-V06), and the encoder aims lower, because it can miss its target.
const MOST_BYTES: u64 = 40_000_000;
const AIM_BYTES: f64 = 36_000_000.0;
const MOST_BITRATE: f64 = 6_000_000.0;
const LEAST_BITRATE: f64 = 400_000.0;
/// Room for the sound track (128 kbit/s, measured with task T6) and for the tables of the MP4.
const SOUND_BYTES_PER_SECOND: f64 = 20_000.0;

fn bitrate(seconds: f64) -> f64 {
    ((AIM_BYTES / seconds - SOUND_BYTES_PER_SECOND) * 8.0).clamp(LEAST_BITRATE, MOST_BITRATE).floor()
}

async fn draw_with(
    setup: &Setup, show: &Value, browser: &Browser, out: &Path, cancelled: Option<&Cancelled>, progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<DrawReport, VideoError> {
    check_cancelled(cancelled)?;
    let started = Instant::now();
    let seconds = show["frames"].as_f64().unwrap_or(0.0) / show["fps"].as_f64().unwrap_or(30.0);
    if !(seconds > 0.0) {
        return Err(wrong_length());
    }
    let part = Part::new(out)?;
    let first = bitrate(seconds);
    let mut drawn = draw_once(setup, show, browser, &part.0, first, seconds, cancelled, progress).await;
    if drawn.as_ref().is_err_and(never_began) {
        log("the browser gave no sign before it was gone; one more start");
        tokio::time::sleep(PAUSE_BEFORE_A_NEW_START).await;
        check_cancelled(cancelled)?;
        drawn = draw_once(setup, show, browser, &part.0, first, seconds, cancelled, progress).await;
        if let Err(error) = &mut drawn {
            if let Some(details) = &mut error.details {
                details["starts"] = json!(2);
            }
        }
    }
    if drawn.as_ref().is_err_and(|error| error.code == "too_large") {
        // The encoder went far over its target. The person can do nothing about that, so it gets one more try.
        log("the stream is over the limit; one more try at half the bit rate");
        drawn = draw_once(setup, show, browser, &part.0, first / 2.0, seconds, cancelled, progress).await;
    }
    let frames = drawn?;
    check_cancelled(cancelled)?;
    std::fs::rename(&part.0, out).map_err(|_| storage())?;
    let report = DrawReport { frames, seconds: started.elapsed().as_secs_f64() };
    log(&format!("{frames} pictures in {:.1} s, {} bytes", report.seconds, out.metadata().map_or(0, |file| file.len())));
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
async fn draw_once(
    setup: &Setup, show: &Value, browser: &Browser, file: &Path, bitrate: f64, seconds: f64, cancelled: Option<&Cancelled>,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<u64, VideoError> {
    let room = (seconds * SOUND_BYTES_PER_SECOND) as u64;
    let opening = Opening {
        kit: setup.kit.clone(), show, order: json!({"bitrate": bitrate}), file, most_bytes: setup.limits.bytes.saturating_sub(room),
    };
    let opened = Opened::new(opening).map_err(|_| storage())?;
    let address = format!("http://127.0.0.1:{}{}", setup.port, opened.path());
    let (program, temp) = (browser.path.clone(), setup.temp.clone());
    let (width, height) = (show["width"].as_u64().unwrap_or(0), show["height"].as_u64().unwrap_or(0));
    log(&format!("start, browser {}", browser.version));
    let running = tokio::task::spawn_blocking(move || {
        browser::sweep(&temp);
        Running::start(&program, |profile| browser::arguments(profile, &address, width, height), &temp)
    });
    let mut running = match running.await {
        Ok(Ok(running)) => running,
        failed => {
            // The number that Windows gives says why; its words can hold a path, so they are left out.
            let system_code = failed.ok().and_then(Result::err).and_then(|error| error.raw_os_error());
            log(&format!("the browser could not be started, system code {system_code:?}"));
            opened.close().await;
            return Err(VideoError {
                message: "The browser for the drawing could not be started. Try again.".into(),
                details: Some(json!({"reason": "browser_start", "signs": 0, "system_code": system_code, "browser": browser.version})),
                ..stopped()
            });
        }
    };
    let mut ended = watch(&opened, setup.limits, cancelled, progress, || running.has_ended()).await;
    if let Some(details) = ended.as_mut().err().and_then(|error| error.details.as_mut()) {
        details["browser"] = json!(browser.version);
        if details["reason"] == "browser_ended" {
            details["exit_code"] = json!(running.exit_code());
            log(&format!("exit code of the browser {}", details["exit_code"]));
        }
    }
    // The browser goes first: a part that it still sends breaks off, and the file can be closed.
    let _ = tokio::task::spawn_blocking(move || drop(running)).await;
    opened.close().await;
    ended
}

/// Waits for the end of a drawing. `gone` says whether the browser has ended by itself.
pub(crate) async fn watch(
    opened: &Opened, limits: Limits, cancelled: Option<&Cancelled>, progress: &(dyn Fn(u64) + Send + Sync), mut gone: impl FnMut() -> bool,
) -> Result<u64, VideoError> {
    let (mut signs, mut frames, mut quiet, mut last) = (0, 0, Duration::ZERO, Instant::now());
    loop {
        check_cancelled(cancelled)?;
        let was_gone = gone();
        let seen = opened.seen();
        if seen.frames > frames {
            frames = seen.frames;
            progress(frames);
        }
        if let Some(end) = seen.end {
            return end.map(|()| seen.frames);
        }
        // Long steps of this loop do not count whole: a computer that slept, or this engine under load, is no page that hangs.
        quiet += last.elapsed().min(Duration::from_secs(1));
        last = Instant::now();
        if seen.signs > signs {
            (signs, quiet) = (seen.signs, Duration::ZERO);
        }
        if quiet > if signs == 0 { limits.start } else { limits.quiet } {
            log(&format!("no sign of the page for {} s after {frames} pictures", quiet.as_secs()));
            return Err(stopped_at("no_sign", signs, frames));
        }
        if was_gone {
            log(&format!("the browser ended by itself after {frames} pictures"));
            return Err(stopped_at("browser_ended", signs, frames));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn check_cancelled(cancelled: Option<&Cancelled>) -> Result<(), VideoError> {
    match cancelled {
        Some(cancelled) if cancelled() => Err(VideoError::cancelled()),
        _ => Ok(()),
    }
}

/// The file in work of a result. The job removes what a killed engine left of it (`job::files::clear`).
pub(crate) fn part_of(out: &Path) -> PathBuf {
    let mut path = out.as_os_str().to_owned();
    path.push(".part");
    path.into()
}

/// A file in work beside the result. It is removed when dropped, unless it was renamed to the result.
struct Part(PathBuf);

impl Part {
    fn new(out: &Path) -> Result<Self, VideoError> {
        let path = part_of(out);
        std::fs::File::create(&path).map_err(|_| storage())?;
        Ok(Self(path))
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod live;

#[cfg(test)]
mod tests {
    use super::*;

    // A browser that is gone before it says anything is started once more, and the job keeps why it stopped. The
    // program here is no browser: it ends at once on Windows and cannot be held in a job elsewhere.
    #[tokio::test]
    async fn a_browser_that_never_begins_is_started_twice_and_says_why() {
        let program = if cfg!(windows) {
            PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe")
        } else {
            PathBuf::from("/bin/true")
        };
        let folder = std::env::temp_dir().join(format!("distill begin {}", crate::random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        let setup = Setup { port: 9, kit: kit_of_the_app(), temp: folder.clone(), limits: Limits::default() };
        let browser = Browser { path: program, version: "159.0.0.0".into() };
        let show = json!({"frames": 30, "fps": 30, "width": 1080, "height": 1920, "scenes": []});
        let error = draw_with(&setup, &show, &browser, &folder.join("pictures.h264"), None, &|_| {}).await.unwrap_err();
        assert_eq!(error.code, "drawing_stopped");
        let details = error.details.unwrap();
        assert_eq!((&details["signs"], &details["starts"], &details["browser"]), (&json!(0), &json!(2), &json!("159.0.0.0")), "{details}");
        assert!(details["reason"] == "browser_ended" || details["reason"] == "browser_start", "{details}");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "a file or a profile stayed");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    // The page of the app has one template for each kind of the map, and the page can get every file that it names. The font
    // is named by `stage.css`, which stands in the same folder.
    #[test]
    fn the_app_draws_with_the_accepted_scenes() {
        let kit = kit_of_the_app();
        let page = kit.page("/video-draw/ab", &json!({}), &json!({}));
        for kind in crate::video::map::kinds(crate::video::map::catalogue()).keys() {
            assert_eq!(page.matches(&format!("<template data-kind=\"{kind}\">")).count(), 1, "{kind}");
        }
        let named: Vec<&str> = page.split("/video-draw/ab/kit/").skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
        assert_eq!(named, ["looks.css", "stage.css", "stage.js", "draw.js"]);
        for name in named.into_iter().chain(["bricolage-grotesque.woff2"]) {
            assert!(!kit.file(name).unwrap_or_else(|| panic!("{name} is not there")).bytes.is_empty());
        }
    }

    // AC-V06, AC-V11: the limits of the app, and a target that leaves room for the sound.
    #[test]
    fn the_target_of_the_encoder_keeps_the_video_under_the_limit() {
        let limits = Limits::default();
        assert_eq!((limits.quiet, limits.bytes), (Duration::from_secs(30), 40_000_000));
        assert!(limits.start > limits.quiet, "the first start of a browser takes longer");
        assert_eq!(bitrate(10.0), 6_000_000.0);
        for seconds in [30.0, 47.0, 90.0, 180.0] {
            let bytes = (bitrate(seconds) / 8.0 + SOUND_BYTES_PER_SECOND) * seconds;
            assert!(bytes <= AIM_BYTES && bitrate(seconds) >= LEAST_BITRATE, "{seconds}: {bytes}");
        }
    }
}
