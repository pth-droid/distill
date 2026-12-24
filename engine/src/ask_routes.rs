//! The routes of Ask AI (change `editor-finishing`, M3), for a deck and for a page. The work itself is in `ask_ai`.

use axum::extract::{Path as RoutePath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::ask_ai::{self, Selection};
use crate::deck_edits::{self, DeckFailure, EditError};
use crate::page_edit_routes::{changes_of, saved_file, unknown_keys, version_of};
use crate::{deck_route_error, detail_error, generation_record, invalid_body, invalid_fields, job_row, missing, page_edits, pending_body, piece_preferences, queue_edit_job, share, slide_changes, AppState};

const UNREADABLE: &str = "The saved records cannot be read again, so the AI cannot change this text.";
const BUSY: &str = "The AI is already working on this piece. Wait for it, or stop that job.";

async fn piece(state: &AppState, id: &str) -> Result<(SqlitePool, Value, bool), Response> {
    let Some(pool) = state.pool() else {
        return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
    };
    let generation = generation_record(&pool, id).await.map_err(missing)?;
    let deck = generation["metadata"]["output_format"] == "lecture";
    Ok((pool, generation, deck))
}

fn fields_of(body: &Value, fields: &mut Vec<String>) -> Vec<String> {
    let items = body["fields"].as_array().filter(|items| (1..=ask_ai::MOST_TEXTS).contains(&items.len()));
    let names: Option<Vec<String>> =
        items.and_then(|items| items.iter().map(|item| item.as_str().filter(|name| !name.is_empty() && name.len() <= 160).map(str::to_string)).collect());
    let mut names = names.unwrap_or_else(|| {
        fields.push("body.fields".into());
        Vec::new()
    });
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    names
}

/// `{"version", "fields", "quick" | "request", "changes", "paid_usage_approved"}`. `changes` is the typing that is not
/// saved yet: the AI reads the text as the person sees it, and nothing is saved by an ask.
pub async fn ask(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let (pool, generation, deck) = match piece(&state, &id).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    if !body.is_object() {
        return invalid_body("body");
    }
    let mut wrong = Vec::new();
    unknown_keys(&body, &["version", "fields", "quick", "request", "changes", "paid_usage_approved"], &mut wrong);
    let version = version_of(&body, &mut wrong);
    let fields = fields_of(&body, &mut wrong);
    let quick = body["quick"].as_str();
    let request = match (quick, body["request"].as_str().map(str::trim)) {
        (Some(key), None) => ask_ai::quick_request(key).unwrap_or_default().to_string(),
        (None, Some(request)) if request.chars().count() <= ask_ai::REQUEST_LIMIT => request.to_string(),
        _ => String::new(),
    };
    if request.is_empty() {
        wrong.push(if quick.is_some() { "body.quick" } else { "body.request" }.into());
    }
    let paid = match body.get("paid_usage_approved") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => {
            wrong.push("body.paid_usage_approved".into());
            false
        }
    };
    let slides = if deck { slide_changes(body.get("changes"), "body.changes", false) } else { Ok(Vec::new()) };
    let slides = match slides {
        Ok(changes) => changes,
        Err(response) => return response,
    };
    let texts = if deck { Vec::new() } else { changes_of(body.get("changes"), &mut wrong) };
    if !wrong.is_empty() {
        return invalid_fields(&wrong);
    }
    let running = sqlx::query(
        "SELECT 1 FROM jobs WHERE json_extract(input,'$.kind') IN ('slide_add','text_ask') AND json_extract(input,'$.generation_id')=? AND state NOT IN ('complete','failed','cancelled') LIMIT 1",
    );
    match running.bind(&id).fetch_optional(&pool).await {
        Ok(Some(_)) => return detail_error(StatusCode::CONFLICT, BUSY),
        Ok(None) => {}
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    }
    let selection = (|| -> Result<Selection, DeckFailure> {
        let file = share::deck_path(&state.storage(), &generation).map_err(DeckFailure::Read)?;
        if !deck {
            return page_edits::selection(&file, &version, &texts, &fields);
        }
        let folder = file.parent().ok_or_else(|| DeckFailure::Read("The saved page folder is missing.".into()))?;
        if deck_edits::records_version(folder).map_err(DeckFailure::Read)? != version {
            return Err(EditError::new("These slides changed in another window. Cancel, then edit them again.", 409).into());
        }
        let (_, knowledge, lecture, _) = share::deck_records(folder).map_err(DeckFailure::Read)?;
        Ok(ask_ai::deck_selection(&knowledge, &lecture, &slides, &fields)?)
    })();
    let selection = match selection {
        Ok(selection) => selection,
        Err(error) => return deck_route_error(error, UNREADABLE),
    };
    let preferences = match piece_preferences(&state, &pool, &id, paid).await {
        Ok(preferences) => preferences,
        Err(response) => return response,
    };
    let title = generation["title"].as_str().unwrap_or("this piece");
    queue_edit_job(&pool, &ask_ai::job_input(&id, deck, title, &version, &request, quick, &selection, preferences)).await
}

/// `{"version", "job", "changes", ...}` with the unsaved work of the editor: `removals` and `titles` of a deck, or
/// `hidden` of a page. The texts come from the job, never from the request.
pub async fn apply(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let (pool, generation, deck) = match piece(&state, &id).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let Some(map) = body.as_object() else {
        return invalid_body("body");
    };
    let mut wrong = Vec::new();
    let known: &[&str] = if deck { &["version", "job", "changes", "removals", "titles"] } else { &["version", "job", "changes", "hidden"] };
    unknown_keys(&body, known, &mut wrong);
    let version = version_of(&body, &mut wrong);
    let hidden = body.get("hidden").cloned();
    if hidden.as_ref().is_some_and(|marks| crate::page_hidden::normalize(marks).is_err()) {
        wrong.push("body.hidden".into());
    }
    let pending = pending_body(map, &mut wrong);
    let texts = if deck { Vec::new() } else { changes_of(body.get("changes"), &mut wrong) };
    let slides = if deck { slide_changes(body.get("changes"), "body.changes", false) } else { Ok(Vec::new()) };
    let slides = match slides {
        Ok(changes) => changes,
        Err(response) => return response,
    };
    if !wrong.is_empty() {
        return invalid_fields(&wrong);
    }
    let job = job_row(&pool, body["job"].as_str().unwrap_or_default()).await.ok().flatten().unwrap_or_default();
    let mine = job["input"]["kind"] == ask_ai::KIND && job["input"]["generation_id"] == id.as_str() && job["state"] == "complete";
    let answer = ask_ai::answer_of(&job);
    if !mine || answer.is_empty() {
        return detail_error(StatusCode::CONFLICT, "This answer is no longer there. Ask again.");
    }
    if job["input"]["version"] != version.as_str() {
        return detail_error(StatusCode::CONFLICT, ask_ai::CHANGED);
    }
    let done = if deck {
        ask_ai::apply_deck(Some(&pool), &state.storage(), &generation, &version, &answer, &slides, &pending).await
    } else {
        match saved_file(&state, &id).await {
            Ok(page) => page.change(move |file| page_edits::save_answer(file, &version, &texts, hidden.as_ref(), &answer)).await.map(|_| ()),
            Err(response) => return response,
        }
    };
    match done {
        Ok(()) => Json(json!({"applied": true})).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}

/// `{"version", "fields"}`: the person keeps the AI's words, so their mark goes. Answers with the new version, because
/// the editor stays open with the work that is not saved yet.
pub async fn accept(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let (_, generation, deck) = match piece(&state, &id).await {
        Ok(found) => found,
        Err(response) => return response,
    };
    if !body.is_object() {
        return invalid_body("body");
    }
    let mut wrong = Vec::new();
    unknown_keys(&body, &["version", "fields"], &mut wrong);
    let version = version_of(&body, &mut wrong);
    let fields = fields_of(&body, &mut wrong);
    if !wrong.is_empty() {
        return invalid_fields(&wrong);
    }
    let done = if deck {
        ask_ai::accept_deck(&state.storage(), &generation, &version, &fields)
    } else {
        match saved_file(&state, &id).await {
            Ok(page) => page.alone(move |file| page_edits::accept(file, &version, &fields)).await,
            Err(response) => return response,
        }
    };
    match done {
        Ok(version) => Json(json!({"version": version})).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}