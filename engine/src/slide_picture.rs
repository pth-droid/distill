//! The editor's routes for a picture on a slide (change `ai-illustrations`, task I3).
//!
//! A person asks for an illustration for one slide of a saved deck. The route checks the deck (its version, the slide,
//! its points), asks the gate of `illustration` (`prepare`), and only when the gate says send does it start the make
//! on a task of its own. The page polls the status of that task, and can stop it. A finished make puts the new picture
//! on the slide with the editor's own operation `picture_set`, so it is one step that Undo takes back. "Remove the
//! picture" is the same operation `picture_clear` on the structure route; it needs no route here.
//!
//! The state of a make is kept in memory, one entry for each deck: it holds no text of the deck and nothing of the
//! tool's answer, only the state, the code of a failure and the id of the picture. A make that is lost with the
//! engine leaves at most a stored picture that no slide names, which the next save of the deck removes.
//!
//! The "do not ask again in this editing session" tick is kept by the page, never by the engine: it is sent with each
//! request, and the gate accepts it only for the same deck, provider, model and address, and only below the cap.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::{Path as RoutePath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::illustration::{self, Context, Outcome, Prepared, Purpose, Request};
use crate::providers::Cancelled;
use crate::{deck_edits, deck_structure, share, AppState};

/// The states of a make that is not over.
const ACTIVE: [&str; 2] = ["starting", "running"];

/// One make of a deck, as the page sees it.
struct Run {
    id: String,
    slide: [usize; 2],
    state: &'static str,
    cancel: Arc<AtomicBool>,
    picture: Option<String>,
    made: Option<usize>,
    error: Option<Value>,
}

impl Run {
    fn view(&self) -> Value {
        json!({
            "id": self.id,
            "slide": self.slide,
            "state": self.state,
            "picture": self.picture,
            "made": self.made,
            "error": self.error,
        })
    }

    fn active(&self) -> bool {
        ACTIVE.contains(&self.state)
    }
}

/// The makes of the library's decks, by deck id: the one that is running, or the last one that ended.
#[derive(Clone, Default)]
pub struct Runs(Arc<Mutex<HashMap<String, Run>>>);

impl Runs {
    fn table(&self) -> std::sync::MutexGuard<'_, HashMap<String, Run>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Takes the deck for one make. Only one make runs for a deck at a time: while one is not over, nothing else
    /// can be reserved.
    fn reserve(&self, deck: &str, slide: [usize; 2]) -> Result<Guard, ()> {
        let mut table = self.table();
        if table.get(deck).is_some_and(Run::active) {
            return Err(());
        }
        let run = Run {
            id: crate::random_hex(8),
            slide,
            state: "starting",
            cancel: Arc::new(AtomicBool::new(false)),
            picture: None,
            made: None,
            error: None,
        };
        let mut guard = Guard {
            runs: self.clone(),
            deck: deck.to_string(),
            id: run.id.clone(),
            cancel: run.cancel.clone(),
            earlier: None,
            started: false,
            finished: false,
        };
        // The make that ended before stays what the page sees until this one has really started.
        guard.earlier = table.insert(deck.to_string(), run);
        Ok(guard)
    }

    /// The make of a deck, as the page sees it; `Null` when the deck has had none.
    pub fn view(&self, deck: &str) -> Value {
        self.table().get(deck).map_or(Value::Null, Run::view)
    }

    /// Tells the make of a deck to stop. `None` when none is running.
    fn stop(&self, deck: &str) -> Option<Value> {
        let table = self.table();
        let run = table.get(deck).filter(|run| run.active())?;
        run.cancel.store(true, Ordering::SeqCst);
        Some(run.view())
    }

    fn change(&self, deck: &str, id: &str, apply: impl FnOnce(&mut Run)) {
        if let Some(run) = self.table().get_mut(deck).filter(|run| run.id == id) {
            apply(run);
        }
    }
}

/// What the route holds for one make. Dropped before the make started, it removes the reservation, so that a request
/// that is refused or fails leaves nothing behind. Dropped after it started and before it finished (a task that was
/// lost), it ends the make as failed, so that the deck is never locked for good.
struct Guard {
    runs: Runs,
    deck: String,
    id: String,
    cancel: Arc<AtomicBool>,
    /// The make that ended before this one was reserved: it comes back if this one never starts.
    earlier: Option<Run>,
    started: bool,
    finished: bool,
}

impl Guard {
    /// The stop check that the make gives to the tool.
    fn cancelled(&self) -> Cancelled {
        let flag = self.cancel.clone();
        Arc::new(move || flag.load(Ordering::SeqCst))
    }

    fn start(&mut self) {
        self.started = true;
        self.runs.change(&self.deck, &self.id, |run| run.state = "running");
    }

    fn finish(&mut self, result: Result<(String, usize), Value>) {
        self.finished = true;
        self.runs.change(&self.deck, &self.id, |run| match result {
            Ok((picture, made)) => {
                run.state = "done";
                run.picture = Some(picture);
                run.made = Some(made);
            }
            Err(error) => {
                run.state = if error["code"] == "cancelled" { "cancelled" } else { "failed" };
                run.error = Some(error);
            }
        });
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        if self.started {
            self.finish(Err(failure("provider_failed", "The picture could not be made.")));
        } else {
            let mut table = self.runs.table();
            if table.get(&self.deck).is_some_and(|run| run.id == self.id) {
                table.remove(&self.deck);
                if let Some(earlier) = self.earlier.take() {
                    table.insert(self.deck.clone(), earlier);
                }
            }
        }
    }
}

fn failure(code: &str, message: &str) -> Value {
    json!({"code": code, "message": message})
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({"detail": message, "code": code}))).into_response()
}

/// A failure of the gate or of the request: nothing was made and no call was started.
fn refusal(failure: &illustration::Failure) -> Response {
    let status = match failure.code.as_str() {
        "no_text" | "no_colours" | "bad_colour" | "instruction_too_long" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::CONFLICT,
    };
    refuse(status, &failure.code, &failure.message)
}

/// What a request to make a picture says.
struct Asked {
    version: String,
    slide: [usize; 2],
    wish: Option<String>,
    answer: Option<Value>,
    tick: Option<Value>,
    changes: Vec<Value>,
    pending: deck_edits::Pending,
}

fn asked(body: &Value) -> Result<Asked, Response> {
    let Some(map) = body.as_object() else {
        return Err(crate::invalid_body("body"));
    };
    let mut fields: Vec<String> = map
        .keys()
        .filter(|key| !["version", "slide", "wish", "answer", "session_tick", "changes", "removals", "titles"].contains(&key.as_str()))
        .map(|key| format!("body.{key}"))
        .collect();
    let pending = crate::pending_body(map, &mut fields);
    let changes = crate::slide_changes(map.get("changes"), "body.changes", false)?;
    let version = match map.get("version").and_then(Value::as_str) {
        Some(value) if crate::valid_version(value) => value.to_string(),
        _ => {
            fields.push("body.version".into());
            String::new()
        }
    };
    let slide = match map.get("slide").and_then(Value::as_array).map(Vec::as_slice) {
        Some([part, place]) if crate::number_in(part, 0, 99) && crate::number_in(place, 0, 99) => {
            [part.as_u64().unwrap_or(0) as usize, place.as_u64().unwrap_or(0) as usize]
        }
        _ => {
            fields.push("body.slide".into());
            [0, 0]
        }
    };
    let wish = match map.get("wish") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if text.trim().chars().count() <= illustration::MAX_INSTRUCTION_CHARS => {
            Some(text.trim().to_string()).filter(|text| !text.is_empty())
        }
        Some(_) => {
            fields.push("body.wish".into());
            None
        }
    };
    let mut object_of = |key: &str| match map.get(key) {
        None | Some(Value::Null) => None,
        Some(value) if value.is_object() => Some(value.clone()),
        Some(_) => {
            fields.push(format!("body.{key}"));
            None
        }
    };
    let (answer, tick) = (object_of("answer"), object_of("session_tick"));
    if !fields.is_empty() {
        return Err(crate::invalid_fields(&fields));
    }
    Ok(Asked { version, slide, wish, answer, tick, changes, pending })
}

/// `GET /api/generations/{id}/slides/picture`: the make of this deck that is running or the last one that ended,
/// how many pictures the deck has had made, the cap, and whether illustrations are turned on in Settings.
pub async fn picture_status(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let (pool, generation) = match crate::lecture_generation(&state, &id, "Only lecture slides can have pictures.").await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let Some(folder) = deck_folder(&state, &generation) else {
        return crate::detail_error(StatusCode::GONE, "The saved slides cannot be read again.");
    };
    let settings = crate::load_settings(Some(&pool)).await;
    Json(json!({
        "run": state.illustrations.view(&id),
        "made": illustration::made_count(&folder),
        "cap": illustration::MAX_PER_PIECE,
        "enabled": illustration::settings(&settings).provider.is_some(),
    }))
    .into_response()
}

/// `POST /api/generations/{id}/slides/picture/cancel`: stops the make of this deck. The tool is stopped and its
/// folder removed before the make ends; the page sees the state `cancelled` when it polls.
pub async fn picture_cancel(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    if let Err(response) = crate::lecture_generation(&state, &id, "Only lecture slides can have pictures.").await {
        return response;
    }
    match state.illustrations.stop(&id) {
        Some(run) => Json(json!({"run": run})).into_response(),
        None => refuse(StatusCode::CONFLICT, "nothing_running", "No picture is being made for these slides."),
    }
}

fn deck_folder(state: &AppState, generation: &Value) -> Option<std::path::PathBuf> {
    let deck = share::deck_path(&state.storage(), generation).ok()?;
    deck.parent().map(Path::to_path_buf)
}

/// `POST /api/generations/{id}/slides/picture`: asks for the picture of one slide.
///
/// The body names the version of the deck the page shows, the slide `[part, place]`, an optional wish, and, when the
/// page answers a card, the card with `approved` or `declined`, or the session tick. Unsaved text changes may come
/// with it, as with every structure edit; they are saved only when the gate lets the call through.
/// - 200 `{"status": "ask", "card": ...}`: the page must show the card. No call was made.
/// - 200 `{"status": "declined"}`: the person said no.
/// - 202 `{"status": "running", "run": ...}`: the make runs; the page polls the status.
/// - 409: the version is old, another make is running, the answer is for a card that is not the one now (the body then
///   holds the card that is), or the settings do not allow a picture. 422: the slide cannot take a picture.
pub async fn picture_make(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let (pool, generation) = match crate::lecture_generation(&state, &id, "Only lecture slides can have pictures.").await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let asked = match asked(&body) {
        Ok(asked) => asked,
        Err(response) => return response,
    };
    let Ok(mut guard) = state.illustrations.reserve(&id, asked.slide) else {
        return refuse(StatusCode::CONFLICT, "busy", "A picture is already being made for these slides. Wait for it, or stop it.");
    };
    let unreadable = "The saved slides cannot be read again, so no picture can be made.";
    let Ok(deck) = share::deck_path(&state.storage(), &generation) else {
        return crate::detail_error(StatusCode::GONE, unreadable);
    };
    let Some(folder) = deck.parent().map(Path::to_path_buf) else {
        return crate::detail_error(StatusCode::GONE, unreadable);
    };
    match deck_edits::records_version(&folder) {
        Ok(current) if current == asked.version => {}
        Ok(_) => return refuse(StatusCode::CONFLICT, "stale", "These slides changed in another window. Reload the editor."),
        Err(_) => return crate::detail_error(StatusCode::GONE, unreadable),
    }
    let Ok((_, knowledge, lecture, _)) = share::deck_records(&folder) else {
        return crate::detail_error(StatusCode::GONE, unreadable);
    };
    // The text of the slide is the text as the page shows it: the unsaved changes are put in a copy first.
    let mut records = json!({"lecture": lecture, "knowledge": knowledge});
    if let Err(error) = deck_edits::apply_all(&mut records, &asked.changes, &asked.pending) {
        return crate::deck_route_error(deck_edits::DeckFailure::Edit(error), unreadable);
    }
    let [part, place] = asked.slide;
    let Some(slide) = records["lecture"]["parts"][part]["slides"][place].as_object() else {
        return refuse(StatusCode::CONFLICT, "gone", "This slide is no longer in the deck. Reload the editor.");
    };
    // A slide with more points than the picture slide holds is refused before any call; no point is cut.
    if let Err(error) = deck_structure::picture_fit(slide) {
        return refuse(StatusCode::UNPROCESSABLE_ENTITY, "does_not_fit", &error.message);
    }
    let text = deck_structure::picture_text(slide);
    let settings = crate::load_settings(Some(&pool)).await;
    let look = share::deck_look(&generation, &deck);
    let colours = illustration::colours_of_look(Some(&pool), &look).await.unwrap_or_default();
    let request = Request { purpose: Purpose::Slide, text, colours, instruction: asked.wish.clone() };
    let approval = asked.answer.clone().unwrap_or(Value::Null);
    let context = Context {
        piece_dir: &folder,
        piece_id: &id,
        settings: &settings,
        approval: &approval,
        session_tick: asked.tick.as_ref(),
        cancelled: Some(guard.cancelled()),
    };
    let ready = match illustration::prepare(&context, &request) {
        Prepared::Ask(card) if asked.answer.is_some() => {
            // The answer is for a card that is not the one now (a picture was made since, or the provider or
            // the model changed). It counts for nothing; the page shows the new card.
            let detail = "The question changed since you saw it. Check the new one and answer it again.";
            return (StatusCode::CONFLICT, Json(json!({"detail": detail, "code": "card_changed", "card": card}))).into_response();
        }
        Prepared::Ask(card) => return Json(json!({"status": "ask", "card": card})).into_response(),
        Prepared::Declined => return Json(json!({"status": "declined"})).into_response(),
        Prepared::Refused(failure) => return refusal(&failure),
        Prepared::Go(ready) => ready,
    };
    // The gate said send: the work not saved yet is saved now, after every check, as one edit step.
    let mut version = asked.version.clone();
    if !asked.changes.is_empty() || !asked.pending.is_empty() {
        let saved = deck_edits::save_edits(Some(&pool), &state.storage(), &generation, &version, &asked.changes, &asked.pending).await;
        if let Err(error) = saved {
            return crate::deck_route_error(error, unreadable);
        }
        version = deck_edits::records_version(&folder).unwrap_or_default();
    }
    guard.start();
    let run = state.illustrations.view(&id);
    tokio::spawn(make(state, pool, generation, ready, guard, version, asked.slide));
    (StatusCode::ACCEPTED, Json(json!({"status": "running", "run": run}))).into_response()
}

/// The long part: the call, then the picture on the slide. The slide is changed only by the editor's own operation
/// and only when the deck is still at the version that the make started from; a make that finds the deck changed
/// ends as failed and leaves the deck as it is.
async fn make(
    state: AppState,
    pool: sqlx::SqlitePool,
    generation: Value,
    ready: illustration::Ready,
    mut guard: Guard,
    version: String,
    slide: [usize; 2],
) {
    let provider = ready.provider_id().to_string();
    let result = match ready.run().await {
        Outcome::Made(made) => {
            let op = json!({"type": "picture_set", "slide": slide, "picture": made.id});
            let put = deck_structure::structure(Some(&pool), &state.storage(), &generation, &version, &[], &deck_edits::Pending::default(), &op).await;
            match put {
                Ok(_) => Ok((made.id, made.made)),
                Err(deck_edits::DeckFailure::Edit(error)) if error.status == 409 => Err(failure(
                    "deck_changed",
                    "The slides changed while the picture was being made, so it was not put on the slide. Make it again.",
                )),
                Err(deck_edits::DeckFailure::Edit(error)) => Err(failure("not_attached", &error.message)),
                Err(deck_edits::DeckFailure::Read(_)) => Err(failure("not_attached", "The saved slides cannot be read again.")),
            }
        }
        Outcome::Failed(error) => {
            let mut value = failure(&error.code, &error.message);
            value["tries"] = json!(error.tries);
            value["fault"] = json!(error.fault);
            // Which service failed: the page shows the message of a service that is not Claude Code as it is, because
            // its own sentences for the codes are about Claude Code.
            value["provider"] = json!(provider);
            Err(value)
        }
        Outcome::Ask(_) | Outcome::Declined => Err(failure("provider_failed", "The picture could not be made.")),
    };
    guard.finish(result);
}
