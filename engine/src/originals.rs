//! The original of a piece made from a PDF, and "Open the original" (change `paper-profile`, T5; spec 4b.8, decision D1 = A).
//!
//! What is kept: a copy of the PDF in the folder of the job (`original.pdf`), so it goes away with the piece. A file over
//! 50 MB is not copied: of a file chosen in the app window its location is kept, of an upload nothing. The file of the
//! owner is only read. A copy is written beside its name and renamed at the end; a cancelled job keeps no copy, and a job
//! that failed keeps it for a retry until the cleaning of old jobs takes it.
//!
//! What is shown: one page as a picture, drawn by the reader process (`page`), and the boxes of the wanted passages, which
//! come from the record beside the passages (`sections`). The route takes the id of a piece, ids of passages and a page
//! number; no path is ever made from them. The picture goes to the app window only.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use axum::extract::{Path as RoutePath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use sqlx::Row;

use crate::{artifact_dir, desktop_only, invalid_fields, local_files, local_routes_open, missing, sections, AppState};

pub mod page;

/// The copy of the PDF in the folder of the job.
pub const COPY: &str = "original.pdf";
/// What the app knows of the original: its name and size, and the location of a file chosen in the app window.
const RECORD: &str = "original.json";
/// The copy while it is written. A backup and a move of the library leave out what begins so.
const WRITING: &str = ".writing-original.pdf";
/// A larger PDF is not copied.
pub const LIMIT: u64 = 50 * 1024 * 1024;
/// One request names at most this many passages.
const MAX_IDS: usize = 400;

/// Where the original of a new piece comes from.
pub enum Origin<'a> {
    Upload(&'a [u8]),
    /// The record of a file chosen in the app window (`local_files::record`).
    Place(Value),
}

/// Keeps the original of a job. A copy that cannot be made never stops the job: the page then says that it was not kept.
pub fn keep(folder: &Path, name: &str, origin: Origin) {
    forget_all(folder);
    let mut record = json!({"version": 1, "name": name, "copied": false});
    let copied = match &origin {
        Origin::Upload(bytes) if bytes.len() as u64 > LIMIT => {
            record["too_large"] = json!(true);
            false
        }
        Origin::Upload(bytes) => write_copy(folder, |to| to.write_all(bytes)).is_ok(),
        Origin::Place(place) => {
            record["place"] = place.clone();
            copy_from(folder, place)
        }
    };
    record["copied"] = json!(copied);
    let _ = fs::create_dir_all(folder).and_then(|()| fs::write(folder.join(RECORD), record.to_string()));
}

/// Makes the copy again when a cancelled or an old failed job is tried again and the chosen file is still as it was.
pub fn restore(folder: &Path) {
    let Some(mut record) = read_record(folder) else { return };
    if folder.join(COPY).is_file() || !copy_from(folder, &record["place"]) {
        return;
    }
    record["copied"] = json!(true);
    let _ = fs::write(folder.join(RECORD), record.to_string());
}

/// Copies a chosen file of at most `LIMIT` that is as it was when it was chosen, before and after the reading.
fn copy_from(folder: &Path, place: &Value) -> bool {
    if place["size"].as_u64().is_none_or(|size| size > LIMIT) {
        return false;
    }
    write_copy(folder, |to| {
        let changed = |_| io::Error::other("the file was changed");
        let path = local_files::unchanged(place).map_err(changed)?;
        io::copy(&mut fs::File::open(path)?.take(LIMIT + 1), to)?;
        local_files::unchanged(place).map(|_| ()).map_err(changed)
    })
    .is_ok()
}

/// The copy appears under its name only when it is whole.
fn write_copy(folder: &Path, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let unfinished = folder.join(WRITING);
    let written = fs::File::create(&unfinished).and_then(|mut file| write(&mut file).and_then(|()| file.flush())).and_then(|()| fs::rename(&unfinished, folder.join(COPY)));
    if written.is_err() {
        remove(&unfinished);
    }
    written
}

/// Takes the copy away: the job was cancelled, or failed long ago. The location of a chosen file stays for a retry.
pub fn forget(folder: &Path) {
    remove(&folder.join(COPY));
    remove(&folder.join(WRITING));
    match read_record(folder) {
        Some(mut record) if record["place"].is_object() => {
            record["copied"] = json!(false);
            let _ = fs::write(folder.join(RECORD), record.to_string());
        }
        _ => remove(&folder.join(RECORD)),
    }
}

/// Takes the copy and the record away: the text of the job is another one now.
pub fn forget_all(folder: &Path) {
    for name in [COPY, WRITING, RECORD] {
        remove(&folder.join(name));
    }
}

/// Windows can hold a file for a moment (a virus check, a page that is drawn).
fn remove(path: &Path) {
    for _ in 0..20 {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => return,
        }
    }
}

fn read_record(folder: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(folder.join(RECORD)).ok()?).ok()
}

/// What there is of the original.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    File(PathBuf),
    /// Never kept: a piece made before, a document that is no PDF, or a copy that could not be made.
    NotKept,
    TooLarge,
    Gone,
    Changed,
}

fn find(folder: &Path) -> Found {
    let copy = folder.join(COPY);
    let Some(record) = read_record(folder) else { return Found::NotKept };
    if copy.is_file() {
        return Found::File(copy);
    }
    if let Some(path) = record["place"]["path"].as_str() {
        return match local_files::unchanged(&record["place"]) {
            Ok(path) => Found::File(path),
            Err(_) if Path::new(path).is_file() => Found::Changed,
            Err(_) => Found::Gone,
        };
    }
    match (record["too_large"] == true, record["copied"] == true) {
        (true, _) => Found::TooLarge,
        (_, true) => Found::Gone,
        _ => Found::NotKept,
    }
}

/// The ids of a request: `s000120`, or a part of a passage, `s000120.p002`. `None` when anything else is among them.
fn wanted_ids(list: &str) -> Option<Vec<String>> {
    let digits = |text: &str, least: usize| text.len() >= least && text.len() <= 9 && text.bytes().all(|byte| byte.is_ascii_digit());
    let valid = |id: &str| id.strip_prefix('s').is_some_and(|rest| match rest.split_once(".p") {
        Some((whole, part)) => digits(whole, 1) && digits(part, 3),
        None => digits(rest, 1),
    });
    let ids: Vec<String> = list.split(',').map(str::to_string).collect();
    (ids.len() <= MAX_IDS && ids.iter().all(|id| valid(id))).then_some(ids)
}

/// Two pages at a time are drawn; more requests wait.
static DRAWING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// `GET /api/generations/{id}/original?ids=s000120,s000121&page=8&language=vi`: the page (without `page`, the first one
/// with a wanted passage) as a picture, the boxes of the passages on it, and the passages. Without the original the answer
/// says why in `state` and still has the passages.
pub async fn show(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Query(query): Query<std::collections::HashMap<String, String>>) -> Response {
    if !local_routes_open(&state) {
        return desktop_only();
    }
    let Some(ids) = wanted_ids(query.get("ids").map_or("", String::as_str)) else {
        return invalid_fields(&["query.ids".into()]);
    };
    let wrong_page = || invalid_fields(&["query.page".into()]);
    let page = match query.get("page").map(|page| page.parse::<u16>()) {
        None => None,
        Some(Ok(page)) if page > 0 => Some(page as usize),
        Some(_) => return wrong_page(),
    };
    let vi = query.get("language").is_some_and(|language| language == "vi");
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let job = match sqlx::query("SELECT job_id FROM generations WHERE id = ?").bind(&id).fetch_optional(&pool).await {
        Ok(Some(row)) => row.try_get::<String, _>("job_id").unwrap_or_default(),
        Ok(None) => return missing(StatusCode::NOT_FOUND),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let Some(folder) = artifact_dir(&state.storage(), &job) else {
        return missing(StatusCode::NOT_FOUND);
    };
    let Ok(turn) = DRAWING.acquire().await else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    // The drawing goes on when the window that asked is gone, so it holds its turn itself.
    let work = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        answer(&folder, &ids, page, vi)
    });
    match work.await {
        Ok(Answer::Shown(value)) => Json(value).into_response(),
        Ok(Answer::NoPassage) => missing(StatusCode::NOT_FOUND),
        Ok(Answer::NoPage) => wrong_page(),
        Err(_) => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

enum Answer {
    Shown(Value),
    NoPassage,
    NoPage,
}

fn answer(folder: &Path, ids: &[String], page: Option<usize>, vi: bool) -> Answer {
    let source: Value = fs::read_to_string(folder.join("source.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
    let passages = sections::shown_passages(&source, ids, vi);
    if passages.is_empty() {
        return Answer::NoPassage;
    }
    let marked: std::collections::BTreeSet<usize> = passages.iter().flat_map(|passage| &passage.boxes).map(|(page, _)| *page).collect();
    let mut value = json!({
        "state": "ready",
        "name": read_record(folder).map_or(Value::Null, |record| record["name"].clone()),
        "marked": marked,
        "passages": passages.iter().map(|passage| json!({"id": passage.id, "text": passage.text, "place": passage.place})).collect::<Vec<_>>(),
    });
    let without = |state: &str, mut value: Value| {
        value["state"] = json!(state);
        Answer::Shown(value)
    };
    let file = match find(folder) {
        Found::File(file) => file,
        Found::NotKept => return without("not_kept", value),
        Found::TooLarge => return without("too_large", value),
        Found::Gone => return without("gone", value),
        Found::Changed => return without("changed", value),
    };
    let page = page.or(marked.first().copied()).unwrap_or(1);
    let drawn = match page::draw(&file, page, folder) {
        Ok(Some(drawn)) => drawn,
        Ok(None) => return Answer::NoPage,
        Err(crate::pdf_text::PdfError::ReaderMissing) => return without("reader_missing", value),
        Err(_) => return without("unreadable", value),
    };
    let marks: Vec<Value> = passages.iter().flat_map(|passage| &passage.boxes).filter(|(at, _)| *at == page).filter_map(|(_, bounds)| drawn.mark((*bounds)?)).collect();
    for (key, item) in [("page", json!(page)), ("pages", json!(drawn.pages)), ("width", json!(drawn.width)), ("height", json!(drawn.height)), ("marks", json!(marks))] {
        value[key] = item;
    }
    value["picture"] = json!(format!("data:image/jpeg;base64,{}", drawn.jpeg));
    Answer::Shown(value)
}

#[cfg(test)]
#[path = "originals/tests.rs"]
mod tests;
