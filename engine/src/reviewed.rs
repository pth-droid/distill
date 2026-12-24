//! The state "Reviewed" of a piece (change `editor-finishing`, M4): a person says that they checked it.
//!
//! It is a date in the metadata of the piece in the library (`metadata.reviewed.at`), so a piece that was never marked
//! has nothing. Every write of new content takes it away: the deck's through `deck_edits::write_deck`, the page's through
//! `page_edit_routes`. A look is not content (H4), and neither are the marks of the editor (`placeholders`, `ai_texts`).

use axum::extract::{Path as RoutePath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::{deck_edits, invalid_body, invalid_fields, missing, models, utcnow, AppState};

/// `{"reviewed": true | false}`. The date is the engine's own; marking again gives the new date.
pub async fn set(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let on = match switch(&body, "reviewed") {
        Ok(on) => on,
        Err(response) => return response,
    };
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let at = utcnow();
    let done = if on {
        sqlx::query("UPDATE generations SET metadata=json_set(CASE WHEN json_valid(metadata) THEN metadata ELSE '{}' END,'$.reviewed',json_object('at',?)) WHERE id=?")
            .bind(&at)
            .bind(&id)
            .execute(&pool)
            .await
            .map(|done| done.rows_affected())
    } else {
        clear(&pool, &id).await
    };
    match done {
        Ok(0) => missing(StatusCode::NOT_FOUND),
        Ok(_) => Json(json!({"reviewed": if on { json!({"at": at}) } else { Value::Null }})).into_response(),
        Err(_) => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// The one yes or no of a request body `{"<name>": true | false}`.
pub fn switch(body: &Value, name: &str) -> Result<bool, Response> {
    let Some(map) = body.as_object() else {
        return Err(invalid_body("body"));
    };
    let mut fields: Vec<String> = map.keys().filter(|key| *key != name).map(|key| format!("body.{key}")).collect();
    let on = map.get(name).and_then(Value::as_bool);
    if on.is_none() {
        fields.push(format!("body.{name}"));
    }
    match on {
        Some(on) if fields.is_empty() => Ok(on),
        _ => Err(invalid_fields(&fields)),
    }
}

/// Takes the state away. Returns how many pieces have this id.
pub async fn clear<'a>(library: impl sqlx::SqliteExecutor<'a>, id: &str) -> Result<u64, sqlx::Error> {
    sqlx::query("UPDATE generations SET metadata=CASE WHEN json_valid(metadata) THEN json_remove(metadata,'$.reviewed') ELSE metadata END WHERE id=?")
        .bind(id)
        .execute(library)
        .await
        .map(|done| done.rows_affected())
}

/// Is the content of a deck another than before? `titles` says that the knowledge model is written too.
pub fn deck_changed(before: (Value, Value), after: (Value, Value), titles: bool) -> bool {
    let plan = |mut lecture: Value| {
        // Both sides in the full form, so a key that an older record leaves out is no change.
        let _ = models::normalize_lecture_plan(&mut lecture);
        let slides = lecture.get_mut("parts").and_then(Value::as_array_mut).into_iter().flatten()
            .flat_map(|part| part.get_mut("slides").and_then(Value::as_array_mut).into_iter().flatten());
        for slide in slides {
            forget_marks(slide);
        }
        forget_marks(&mut lecture);
        lecture
    };
    let model = |mut knowledge: Value| {
        let _ = models::normalize_knowledge(&mut knowledge);
        knowledge
    };
    plan(before.1) != plan(after.1) || (titles && model(before.0) != model(after.0))
}

fn forget_marks(holder: &mut Value) {
    if let Some(map) = holder.as_object_mut() {
        for mark in [deck_edits::PLACEHOLDERS, deck_edits::AI_TEXTS] {
            map.shift_remove(mark);
        }
    }
}
