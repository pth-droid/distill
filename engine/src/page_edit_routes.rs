//! The routes of the page editor (change `editor-finishing`, M2). The work itself is in `page_edits`.

use std::path::PathBuf;

use axum::extract::{Path as RoutePath, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::{deck_route_error, detail_error, generation_record, invalid_body, invalid_fields, managed_path, missing, page_edits, renderer, saved_page, valid_version, AppState, READER_POLICY};

const UNREADABLE: &str = "The records of this page cannot be read again, so it cannot be edited.";

/// The saved page file of an interactive page. A lecture deck has its own editor.
async fn page_file(state: &AppState, id: &str) -> Result<PathBuf, Response> {
    let Some(pool) = state.pool() else {
        return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
    };
    let generation = generation_record(&pool, id).await.map_err(missing)?;
    if generation["metadata"]["output_format"] == "lecture" {
        return Err(detail_error(StatusCode::CONFLICT, "Only an interactive page can be edited here."));
    }
    managed_path(&state.storage(), generation["page_path"].as_str().unwrap_or_default()).map_err(missing)
}

/// The page as the app's reader shows it: the saved page with the script that keeps the reading place.
pub async fn page_reading(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    match saved_page(&pool, &state.storage(), &id).await {
        Ok((page, _)) => ([(header::CONTENT_SECURITY_POLICY, READER_POLICY)], Html(renderer::with_reading_place(&page))).into_response(),
        Err(status) => missing(status),
    }
}

pub async fn page_edit(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let file = match page_file(&state, &id).await {
        Ok(file) => file,
        Err(response) => return response,
    };
    match page_edits::edit_page(&file) {
        Ok(page) => ([(header::CONTENT_SECURITY_POLICY, READER_POLICY)], Html(page)).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}

fn version_of(body: &Value, fields: &mut Vec<String>) -> String {
    match body["version"].as_str().filter(|version| valid_version(version)) {
        Some(version) => version.to_string(),
        None => {
            fields.push("body.version".into());
            String::new()
        }
    }
}

fn unknown_keys(body: &Value, known: &[&str], fields: &mut Vec<String>) {
    fields.extend(body.as_object().into_iter().flatten().filter(|(key, _)| !known.contains(&key.as_str())).map(|(key, _)| format!("body.{key}")));
}

/// `[{"field": ..., "text": ...}]`. The length of each text is checked with its place in `page_edits`.
fn changes_of(value: Option<&Value>, fields: &mut Vec<String>) -> Vec<(String, String)> {
    let Some(value) = value else { return Vec::new() };
    let Some(items) = value.as_array().filter(|items| items.len() <= 600) else {
        fields.push("body.changes".into());
        return Vec::new();
    };
    let mut changes = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let known = item.as_object().is_some_and(|map| map.keys().all(|key| key == "field" || key == "text"));
        match (item["field"].as_str(), item["text"].as_str()) {
            (Some(field), Some(text)) if known && field.len() <= 160 && text.len() <= 40_000 => changes.push((field.to_string(), text.to_string())),
            _ => fields.push(format!("body.changes.{index}")),
        }
    }
    changes
}

pub async fn page_save(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let file = match page_file(&state, &id).await {
        Ok(file) => file,
        Err(response) => return response,
    };
    if !body.is_object() {
        return invalid_body("body");
    }
    let mut fields = Vec::new();
    unknown_keys(&body, &["version", "changes", "hidden"], &mut fields);
    let version = version_of(&body, &mut fields);
    let changes = changes_of(body.get("changes"), &mut fields);
    // The parts that are hidden after this save, all of them; without the key they stay as they are.
    let hidden = body.get("hidden");
    if hidden.is_some_and(|marks| crate::page_hidden::normalize(marks).is_err()) {
        fields.push("body.hidden".into());
    }
    if fields.is_empty() && changes.is_empty() && hidden.is_none() {
        fields.push("body.changes".into());
    }
    if !fields.is_empty() {
        return invalid_fields(&fields);
    }
    match page_edits::save(&file, &version, &changes, hidden) {
        Ok(saved) => Json(json!({"saved": saved})).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}

/// `{"version": ..., "step": "undo" | "redo"}`
pub async fn page_step(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let file = match page_file(&state, &id).await {
        Ok(file) => file,
        Err(response) => return response,
    };
    if !body.is_object() {
        return invalid_body("body");
    }
    let mut fields = Vec::new();
    unknown_keys(&body, &["version", "step"], &mut fields);
    let version = version_of(&body, &mut fields);
    let step = body["step"].as_str().unwrap_or_default();
    if step != "undo" && step != "redo" {
        fields.push("body.step".into());
    }
    if !fields.is_empty() {
        return invalid_fields(&fields);
    }
    match page_edits::step(&file, &version, step == "undo") {
        Ok(()) => Json(json!({"step": step})).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}
