//! The last stop of a document that a person read (change `paper-profile`, T4). The page stands in a sandbox and can keep
//! nothing, and the app has a new address at each start, so the library keeps it with the piece (`metadata.last_stop`).
//!
//! It is a place in the reading, not a change of the piece: the review, the versions, the page file and the order of the
//! library stay as they are. It goes away with the piece.

use axum::extract::{Path as RoutePath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::{generation_record, invalid_body, invalid_fields, missing, page_edit_routes::unknown_keys, AppState};

/// More stops than any document gets. The page itself does not offer a stop that it does not have.
const MOST: u64 = 99;

/// `{"stop": <number> | null}`. The first stop of a document is 0.
pub async fn get(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    match generation_record(&pool, &id).await {
        Ok(piece) => Json(json!({"stop": piece["metadata"]["last_stop"].as_u64().filter(|stop| *stop <= MOST)})).into_response(),
        Err(status) => missing(status),
    }
}

/// `{"stop": <number>}`.
pub async fn set(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    if !body.is_object() {
        return invalid_body("body");
    }
    let mut fields = Vec::new();
    unknown_keys(&body, &["stop"], &mut fields);
    let stop = body["stop"].as_u64().filter(|stop| *stop <= MOST);
    if stop.is_none() {
        fields.push("body.stop".into());
    }
    let Some(stop) = stop.filter(|_| fields.is_empty()) else {
        return invalid_fields(&fields);
    };
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let done = sqlx::query("UPDATE generations SET metadata=json_set(CASE WHEN json_valid(metadata) THEN metadata ELSE '{}' END,'$.last_stop',?) WHERE id=?")
        .bind(stop as i64)
        .bind(&id)
        .execute(&pool)
        .await;
    match done.map(|done| done.rows_affected()) {
        Ok(0) => missing(StatusCode::NOT_FOUND),
        Ok(_) => Json(json!({"stop": stop})).into_response(),
        Err(_) => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}
