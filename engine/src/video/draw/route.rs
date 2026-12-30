//! The route of a drawing (plan, section 3.8): what the headless browser gets, and what the engine takes from it.
//!
//! Each drawing has a key of its own. The key is in the address, belongs to one drawing and ends with it. With it the
//! page is given once, the files of the kit while the drawing lives, and the parts of the video are taken in their order.
//! What comes in is data: bytes for one file, numbers, and codes of a fixed list.

use std::collections::{BTreeMap, HashMap};
use std::future::poll_fn;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

use axum::body::{Body, HttpBody};
use axum::extract::{Path as RoutePath, Query};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

use super::page::Kit;
use crate::video::VideoError;

/// One part of the video. The page sends at most a quarter of it at a time.
pub(crate) const MOST_IN_A_PART: u64 = 4 * 1024 * 1024;
const MOST_IN_A_FAULT: usize = 2048;
const PLACE: &str = "/video-draw/";
/// The drawing page loads its script, style and font from the app, sends to it, and has nothing else.
pub(crate) const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

type Drawings = Mutex<HashMap<String, Arc<Live>>>;

fn drawings() -> &'static Drawings {
    static LIVE: OnceLock<Drawings> = OnceLock::new();
    LIVE.get_or_init(Mutex::default)
}

/// A drawing that takes data now.
struct Live {
    key: String,
    page: Mutex<Option<String>>,
    kit: Kit,
    frames: u64,
    scenes: u64,
    most_bytes: u64,
    /// Held while a part is written, so that two parts never mix.
    sink: tokio::sync::Mutex<Sink>,
    seen: Mutex<Seen>,
    closed: watch::Sender<bool>,
}

struct Sink {
    file: Option<tokio::fs::File>,
    parts: u64,
    bytes: u64,
    pictures: Pictures,
}

/// What the engine saw of a drawing.
#[derive(Clone, Debug, Default)]
pub(crate) struct Seen {
    /// How often the page showed that it goes on.
    pub signs: u64,
    /// The pictures in the parts that were taken.
    pub frames: u64,
    alive: u64,
    pub end: Option<Result<(), VideoError>>,
}

/// What a drawing is opened with.
pub(crate) struct Opening<'a> {
    pub kit: Kit,
    pub show: &'a Value,
    pub order: Value,
    pub file: &'a Path,
    pub most_bytes: u64,
}

/// A drawing whose key is good. Dropping it ends the key.
pub(crate) struct Opened(Arc<Live>);

impl Opened {
    pub(crate) fn new(opening: Opening) -> std::io::Result<Self> {
        let key = crate::random_hex(16);
        let page = opening.kit.page(&format!("{PLACE}{key}"), opening.show, &opening.order);
        let file = std::fs::File::create(opening.file)?;
        let live = Arc::new(Live {
            key: key.clone(),
            page: Mutex::new(Some(page)),
            kit: opening.kit,
            frames: opening.show["frames"].as_u64().unwrap_or(0),
            scenes: opening.show["scenes"].as_array().map_or(0, |scenes| scenes.len() as u64),
            most_bytes: opening.most_bytes,
            sink: tokio::sync::Mutex::new(Sink { file: Some(file.into()), parts: 0, bytes: 0, pictures: Pictures::default() }),
            seen: Mutex::default(),
            closed: watch::Sender::new(false),
        });
        drawings().lock().unwrap().insert(key, live.clone());
        Ok(Self(live))
    }

    /// The path of the page.
    pub(crate) fn path(&self) -> String {
        format!("{PLACE}{}", self.0.key)
    }

    pub(crate) fn seen(&self) -> Seen {
        self.0.seen.lock().unwrap().clone()
    }

    /// Ends the key and closes the file, also when a part is on its way.
    pub(crate) async fn close(self) {
        self.0.shut();
        self.0.sink.lock().await.file = None;
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.0.shut();
    }
}

impl Live {
    /// From here on the key is refused everywhere.
    fn shut(&self) {
        drawings().lock().unwrap().remove(&self.key);
        self.closed.send_replace(true);
    }

    /// The drawing is over, well or not. The first word counts.
    fn end(&self, how: Result<(), VideoError>) {
        self.shut();
        self.seen.lock().unwrap().end.get_or_insert(how);
    }

    fn is_closed(&self) -> bool {
        *self.closed.borrow()
    }
}

/// Whether this is the address of a result of a drawing. Such a request brings the key of its drawing in place of the
/// app secret (`local_check`); the route refuses it when that key is not good.
pub(crate) fn takes_results(path: &str) -> bool {
    let Some((key, name)) = path.strip_prefix(PLACE).and_then(|rest| rest.split_once('/')) else { return false };
    key.len() == 32
        && key.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        && matches!(name, "part" | "alive" | "done" | "failed")
}

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/video-draw/{key}", get(page))
        .route("/video-draw/{key}/kit/{name}", get(kit_file))
        .route("/video-draw/{key}/part", post(part))
        .route("/video-draw/{key}/alive", post(alive))
        .route("/video-draw/{key}/done", post(done))
        .route("/video-draw/{key}/failed", post(failed))
}

fn drawing(key: &str) -> Result<Arc<Live>, Response> {
    drawings().lock().unwrap().get(key).cloned().ok_or_else(refused)
}

fn answer(status: StatusCode, detail: &str) -> Response {
    crate::detail_error(status, detail)
}

fn refused() -> Response {
    answer(StatusCode::FORBIDDEN, "This drawing is not open.")
}

async fn page(RoutePath(key): RoutePath<String>) -> Result<Response, Response> {
    let page = drawing(&key)?.page.lock().unwrap().take().ok_or_else(refused)?;
    Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CONTENT_SECURITY_POLICY, POLICY)], page).into_response())
}

async fn kit_file(RoutePath((key, name)): RoutePath<(String, String)>) -> Result<Response, Response> {
    let live = drawing(&key)?;
    let file = live.kit.file(&name).ok_or_else(|| answer(StatusCode::NOT_FOUND, "There is no such file."))?;
    Ok(([(header::CONTENT_TYPE, file.media_type)], file.bytes).into_response())
}

/// `POST part?n=`: the next piece of the H.264 stream. It goes to the file as it comes in.
async fn part(
    RoutePath(key): RoutePath<String>, Query(query): Query<BTreeMap<String, String>>, headers: HeaderMap, body: Body,
) -> Result<StatusCode, Response> {
    let live = drawing(&key)?;
    let number: u64 = number(&query, "n").ok_or_else(|| answer(StatusCode::BAD_REQUEST, "This part has no number."))?;
    let length = headers.get(header::CONTENT_LENGTH).and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
    let length = length.ok_or_else(|| answer(StatusCode::LENGTH_REQUIRED, "This part does not say how long it is."))?;
    if length == 0 {
        return Err(answer(StatusCode::BAD_REQUEST, "This part is empty."));
    }
    if length > MOST_IN_A_PART {
        return Err(answer(StatusCode::PAYLOAD_TOO_LARGE, "This part is too large."));
    }
    let mut sink = live.sink.try_lock().map_err(|_| answer(StatusCode::CONFLICT, "Another part is on its way."))?;
    if live.is_closed() {
        return Err(refused());
    }
    if number != sink.parts {
        return Err(answer(StatusCode::CONFLICT, "This is not the next part."));
    }
    if sink.bytes + length > live.most_bytes {
        live.end(Err(VideoError::new("too_large", "The video became larger than the limit of 40 MB, so it was not saved.")));
        return Err(answer(StatusCode::PAYLOAD_TOO_LARGE, "The video is too large."));
    }
    let mut closed = live.closed.subscribe();
    let taken = tokio::select! {
        taken = sink.take(body, length) => taken,
        _ = closed.wait_for(|closed| *closed) => return Err(refused()),
    };
    if let Err(error) = taken {
        // A piece of the part may be in the file, so nothing can follow it.
        live.end(Err(error));
        return Err(answer(StatusCode::BAD_REQUEST, "This part did not arrive whole."));
    }
    let mut seen = live.seen.lock().unwrap();
    seen.signs += 1;
    seen.frames = sink.pictures.count;
    Ok(StatusCode::NO_CONTENT)
}

impl Sink {
    async fn take(&mut self, mut body: Body, length: u64) -> Result<(), VideoError> {
        let file = self.file.as_mut().ok_or_else(super::stopped)?;
        let mut left = length;
        while let Some(piece) = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
            let Ok(piece) = piece.map_err(|_| super::stopped())?.into_data() else { continue };
            left = left.checked_sub(piece.len() as u64).ok_or_else(super::stopped)?;
            self.pictures.read(&piece);
            file.write_all(&piece).await.map_err(|_| super::storage())?;
        }
        if left > 0 {
            return Err(super::stopped());
        }
        file.flush().await.map_err(|_| super::storage())?;
        self.parts += 1;
        self.bytes += length;
        Ok(())
    }
}

fn number(query: &BTreeMap<String, String>, name: &str) -> Option<u64> {
    query.get(name)?.parse().ok()
}

/// `POST alive?frame=`: this many pictures are drawn. A computer that needs long for a part shows so that it goes on. The
/// same number again is no sign: a page that hangs can still have a clock that runs.
async fn alive(RoutePath(key): RoutePath<String>, Query(query): Query<BTreeMap<String, String>>) -> Result<StatusCode, Response> {
    let live = drawing(&key)?;
    let frame = number(&query, "frame").filter(|frame| *frame <= live.frames);
    let frame = frame.ok_or_else(|| answer(StatusCode::BAD_REQUEST, "There is no such picture."))?;
    let mut seen = live.seen.lock().unwrap();
    if frame > seen.alive {
        seen.alive = frame;
        seen.signs += 1;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST done`: every part is sent. The engine counted the pictures itself.
async fn done(RoutePath(key): RoutePath<String>) -> Result<StatusCode, Response> {
    let live = drawing(&key)?;
    let sink = live.sink.try_lock().map_err(|_| answer(StatusCode::CONFLICT, "Another part is on its way."))?;
    live.end(if sink.pictures.count == live.frames { Ok(()) } else { Err(super::wrong_length()) });
    Ok(StatusCode::NO_CONTENT)
}

/// `POST failed`: `{"code", "scene", "step"}`. Only a known code and a number of a scene go on to the person; the step is
/// for the log.
async fn failed(RoutePath(key): RoutePath<String>, body: Body) -> Result<StatusCode, Response> {
    let live = drawing(&key)?;
    let body = axum::body::to_bytes(body, MOST_IN_A_FAULT).await.unwrap_or_default();
    let fault: Value = serde_json::from_slice(&body).unwrap_or_default();
    let step: String = fault["step"].as_str().unwrap_or_default().chars().filter(char::is_ascii_alphanumeric).take(60).collect();
    let scene = fault["scene"].as_u64().filter(|scene| (1..=live.scenes).contains(scene));
    let error = match fault["code"].as_str() {
        Some("text_does_not_fit") => VideoError::new("text_does_not_fit", match scene {
            Some(scene) => format!("A text of scene {scene} does not fit in its place, so no video was made. Write a new script to go on."),
            None => "A text does not fit in its place, so no video was made. Write a new script to go on.".into(),
        }),
        Some("drawing_still") => VideoError::new("drawing_still", match scene {
            Some(scene) => format!("The picture of scene {scene} never changes, so no video was saved. Try again."),
            None => "The picture of a scene never changes, so no video was saved. Try again.".into(),
        }),
        Some("browser_lacks_feature") => VideoError::new(
            "browser_lacks_feature",
            "This browser cannot draw a video. Update Microsoft Edge or Google Chrome, then try again.",
        ),
        // A page that gave up has begun: it is not started again.
        _ => super::stopped_at("page", 1, live.seen.lock().unwrap().frames),
    };
    let error = match error.details {
        Some(mut details) => {
            details["step"] = step.as_str().into();
            VideoError { details: Some(details), ..error }
        }
        None => error,
    };
    super::log(&format!("the page gave up: {}, scene {}, {step}", error.code, scene.unwrap_or(0)));
    live.end(Err(error));
    Ok(StatusCode::NO_CONTENT)
}

/// Counts the pictures of an H.264 stream (Annex B) that comes in pieces: the slices (NAL types 1 and 5) that start at
/// the first block. The count does not depend on what the page says.
#[derive(Default)]
struct Pictures {
    count: u64,
    zeros: u32,
    at: At,
}

/// What the next byte is.
#[derive(Default)]
enum At {
    #[default]
    Inside,
    Head,
    Slice,
}

impl Pictures {
    fn read(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            match self.at {
                At::Head => self.at = if matches!(byte & 0x1f, 1 | 5) { At::Slice } else { At::Inside },
                At::Slice => {
                    // The number of the first block is 0 when the first bit is 1 (Exp-Golomb).
                    self.count += u64::from(byte >> 7);
                    self.at = At::Inside;
                }
                At::Inside if byte == 1 && self.zeros >= 2 => self.at = At::Head,
                At::Inside => {}
            }
            self.zeros = if byte == 0 { self.zeros + 1 } else { 0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A picture is a slice (NAL type 1 or 5) that starts at the first block; a second slice of it, the parameter sets
    // (7, 8) and notes (6) are none. The pieces can cut a start code anywhere.
    #[test]
    fn the_pictures_are_counted_in_any_cut_of_the_stream() {
        let stream: Vec<u8> = [
            &[0, 0, 0, 1, 0x67, 0x64, 0, 40][..], &[0, 0, 0, 1, 0x68, 0xee], &[0, 0, 1, 0x06, 0x80], &[0, 0, 0, 1, 0x65, 0x88, 0, 0, 3, 1, 0x65, 0x88],
            &[0, 0, 1, 0x65, 0x40, 7], &[0, 0, 0, 1, 0x41, 0x9a, 0], &[0, 0, 1, 0x01, 0x9a],
        ].concat();
        for size in 1..=stream.len() {
            let mut pictures = Pictures::default();
            stream.chunks(size).for_each(|piece| pictures.read(piece));
            assert_eq!(pictures.count, 3, "in pieces of {size}");
        }
    }

    #[test]
    fn only_the_exact_address_of_a_result_goes_without_the_secret() {
        let key = "0123456789abcdef0123456789abcdef";
        for name in ["part", "alive", "done", "failed"] {
            assert!(takes_results(&format!("/video-draw/{key}/{name}")), "{name}");
        }
        for path in [
            format!("/video-draw/{key}"), format!("/video-draw/{key}/"), format!("/video-draw/{key}/kit/stage.js"), format!("/video-draw/{key}/part/"),
            format!("/video-draw/{key}/part/x"), format!("/video-draw/{key}x/part"), format!("/video-draw/{}/part", &key[1..]),
            format!("/video-draw/{}/part", key.to_uppercase()), "/video-draw//part".into(), "/video-draw/part".into(), format!("/api/video-draw/{key}/part"),
            format!("/video-draw/{key}/../../api/jobs"), format!("/video-draw/{key}/%70art"), "/api/jobs".into(), "/".into(),
        ] {
            assert!(!takes_results(&path), "{path}");
        }
    }
}
