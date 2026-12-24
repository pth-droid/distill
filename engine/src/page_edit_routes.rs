//! The routes of the page editor (change `editor-finishing`, M2). The work itself is in `page_edits`.

use std::path::{Path, PathBuf};

use axum::extract::{Path as RoutePath, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::deck_edits::DeckFailure;
use crate::page_edits::{LibraryTitle, Saved};
use crate::{deck_route_error, detail_error, generation_record, invalid_body, invalid_fields, managed_path, missing, page_edits, renderer, saved_page, valid_version, AppState, READER_POLICY};

pub(crate) const UNREADABLE: &str = "The records of this page cannot be read again, so it cannot be edited.";

/// One save or step at a time: the records and the library's row are read and written as one piece of work.
static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A saved interactive page: its file, and the library it stands in.
pub(crate) struct SavedPage {
    pub(crate) pool: SqlitePool,
    id: String,
    pub(crate) file: PathBuf,
}

impl SavedPage {
    /// Does the work on the files, then gives the library the page's title. When the library cannot take it, the files
    /// go back, so both always say the same. The work runs to its end also when the window that asked for it is gone.
    pub(crate) async fn change(self, work: impl FnOnce(&Path) -> Result<Saved, DeckFailure> + Send + 'static) -> Result<usize, DeckFailure> {
        let task = tokio::spawn(async move {
            let _one = GATE.lock().await;
            let saved = work(&self.file)?;
            if self.take(&saved).await.is_err() {
                saved.put_back();
                return Err(page_edits::not_saved());
            }
            Ok(saved.changed)
        });
        task.await.unwrap_or_else(|_| Err(page_edits::not_saved()))
    }

    /// Work on the files that does not touch the title, behind the same gate.
    pub(crate) async fn alone<T>(self, work: impl FnOnce(&Path) -> Result<T, DeckFailure>) -> Result<T, DeckFailure> {
        let _one = GATE.lock().await;
        work(&self.file)
    }

    /// What the library's row takes from a save, as one piece of work: the page's title, and the end of a review when
    /// the content changed.
    async fn take(&self, saved: &Saved) -> Result<(), sqlx::Error> {
        let mut work = self.pool.begin().await?;
        self.name(&saved.title, &mut work).await?;
        if saved.changed > 0 {
            crate::reviewed::clear(&mut *work, &self.id).await?;
        }
        work.commit().await
    }

    /// The title of the generations row is the page's title; the row's metadata keeps the source's own, which comes
    /// back when the page's title is cleared.
    async fn name(&self, title: &LibraryTitle, work: &mut sqlx::SqliteConnection) -> Result<(), sqlx::Error> {
        let query = match title {
            LibraryTitle::Keep => return Ok(()),
            LibraryTitle::Page(title) => sqlx::query("UPDATE generations SET title=? WHERE id=?").bind(title),
            LibraryTitle::Source(own) => sqlx::query("UPDATE generations SET title=COALESCE(json_extract(metadata,'$.title'),?) WHERE id=?").bind(own),
        };
        let done = query.bind(&self.id).execute(work).await?;
        if done.rows_affected() == 1 { Ok(()) } else { Err(sqlx::Error::RowNotFound) }
    }
}

/// The saved interactive page of a request. A lecture deck has its own editor.
pub(crate) async fn saved_file(state: &AppState, id: &str) -> Result<SavedPage, Response> {
    let Some(pool) = state.pool() else {
        return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
    };
    let generation = generation_record(&pool, id).await.map_err(missing)?;
    if generation["metadata"]["output_format"] == "lecture" {
        return Err(detail_error(StatusCode::CONFLICT, "Only an interactive page can be edited here."));
    }
    let file = managed_path(&state.storage(), generation["page_path"].as_str().unwrap_or_default()).map_err(missing)?;
    Ok(SavedPage { pool, id: id.to_string(), file })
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
    let page = match saved_file(&state, &id).await {
        Ok(page) => page,
        Err(response) => return response,
    };
    match page_edits::edit_page(&page.file) {
        Ok(html) => ([(header::CONTENT_SECURITY_POLICY, READER_POLICY)], Html(html)).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}

pub(crate) fn version_of(body: &Value, fields: &mut Vec<String>) -> String {
    match body["version"].as_str().filter(|version| valid_version(version)) {
        Some(version) => version.to_string(),
        None => {
            fields.push("body.version".into());
            String::new()
        }
    }
}

pub(crate) fn unknown_keys(body: &Value, known: &[&str], fields: &mut Vec<String>) {
    fields.extend(body.as_object().into_iter().flatten().filter(|(key, _)| !known.contains(&key.as_str())).map(|(key, _)| format!("body.{key}")));
}

/// `[{"field": ..., "text": ...}]`. The length of each text is checked with its place in `page_edits`.
pub(crate) fn changes_of(value: Option<&Value>, fields: &mut Vec<String>) -> Vec<(String, String)> {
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
    let page = match saved_file(&state, &id).await {
        Ok(page) => page,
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
    let hidden = hidden.cloned();
    match page.change(move |file| page_edits::save(file, &version, &changes, hidden.as_ref())).await {
        Ok(saved) => Json(json!({"saved": saved})).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}

/// `{"version": ..., "step": "undo" | "redo"}`
pub async fn page_step(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let page = match saved_file(&state, &id).await {
        Ok(page) => page,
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
    let back = step == "undo";
    match page.change(move |file| page_edits::step(file, &version, back)).await {
        Ok(_) => Json(json!({"step": step})).into_response(),
        Err(error) => deck_route_error(error, UNREADABLE),
    }
}
