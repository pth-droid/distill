//! The last stop of a document that a person read (change `paper-profile`, T4). The page stands in a sandbox and can keep
//! nothing, and the app has a new address at each start, so the library keeps it with the piece (`metadata.last_stop`).
//!
//! It is a place in the reading, not a change of the piece: the review, the versions, the page file and the order of the
//! library stay as they are. It goes away with the piece. The reading level of a paper with a digest (T8: essence, main points or
//! detail) is kept beside it in the same way (`metadata.reading_level`).

use axum::extract::{Path as RoutePath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::{generation_record, invalid_body, invalid_fields, missing, page_edit_routes::unknown_keys, AppState};

/// More stops than any document gets. The page itself does not offer a stop that it does not have.
const MOST: u64 = 99;
/// The levels of the switch in reader-digest.js.
const LEVELS: [&str; 3] = ["essence", "main", "detail"];

fn level_of(value: &Value) -> Option<&str> {
    value.as_str().filter(|level| LEVELS.contains(level))
}

/// `{"stop": <number> | null}`, and `"level"` when the person chose one. The first stop of a document is 0.
pub async fn get(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    match generation_record(&pool, &id).await {
        Ok(piece) => {
            let mut kept = json!({"stop": piece["metadata"]["last_stop"].as_u64().filter(|stop| *stop <= MOST)});
            if let Some(level) = level_of(&piece["metadata"]["reading_level"]) {
                kept["level"] = json!(level);
            }
            Json(kept).into_response()
        }
        Err(status) => missing(status),
    }
}

/// `{"stop": <number>}`, `{"level": <level>}` or both: what is not named stays as it is.
pub async fn set(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    if !body.is_object() {
        return invalid_body("body");
    }
    let mut fields = Vec::new();
    unknown_keys(&body, &["stop", "level"], &mut fields);
    let (stop, level) = (body["stop"].as_u64().filter(|stop| *stop <= MOST), level_of(&body["level"]));
    if stop.is_none() && (body.get("stop").is_some() || body.get("level").is_none()) {
        fields.push("body.stop".into());
    }
    if level.is_none() && body.get("level").is_some() {
        fields.push("body.level".into());
    }
    if !fields.is_empty() {
        return invalid_fields(&fields);
    }
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    // Only what is named is written.
    let mut places = Vec::new();
    if stop.is_some() {
        places.push("'$.last_stop',?");
    }
    if level.is_some() {
        places.push("'$.reading_level',?");
    }
    let query = format!("UPDATE generations SET metadata=json_set(CASE WHEN json_valid(metadata) THEN metadata ELSE '{{}}' END,{}) WHERE id=?", places.join(","));
    let mut query = sqlx::query(&query);
    if let Some(stop) = stop {
        query = query.bind(stop as i64);
    }
    if let Some(level) = level {
        query = query.bind(level);
    }
    let done = query.bind(&id).execute(&pool).await;
    match done.map(|done| done.rows_affected()) {
        Ok(0) => missing(StatusCode::NOT_FOUND),
        Ok(_) => Json(body).into_response(),
        Err(_) => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}
