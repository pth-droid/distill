use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::extract::{Multipart, Path as RoutePath, Query, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde_json::{json, Map, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Column, Row, SqlitePool};
use tower_http::services::ServeDir;

mod join;
mod audio;
mod apparatus;
mod ask_ai;
mod ask_grounding;
mod ask_routes;
mod chapters;
mod chart_map;
mod credentials;
mod deck;
mod deck_blocks;
mod deck_convert;
mod deck_edits;
mod deck_structure;
mod docx_text;
mod digest_page;
mod document_digest;
mod document_words;
mod documents;
mod downloader;
mod estimate;
mod ffmpeg;
mod formats;
mod local_files;
#[cfg(any(test, feature = "test-fixtures"))]
mod fixture_provider;
mod html_text;
mod figures;
mod illustration;
mod last_stop;
mod metrics;
mod model_catalog;
mod model_profiles;
mod models;
mod most_replayed;
mod note_labels;
mod picture_check;
mod picture_slides;
mod pdf_layout;
mod pdf_pages;
mod pdf_text;
#[cfg(test)]
#[path = "../tests/support/docx_maker.rs"]
mod docx_maker;
mod originals;
mod page_edit_routes;
mod page_edits;
mod page_hidden;
mod pictures;
mod pipeline;
mod process_guard;
mod provider_config;
mod providers;
mod pyjson;
mod release_copy;
mod reviewed;
mod renderer;
mod schemas;
mod screen;
mod screen_additions;
mod screen_fetch;
mod screen_frames;
mod screen_slides;
mod screen_job;
mod screen_read;
mod sections;
mod share;
mod skills;
mod slide_export;
mod slide_picture;
mod source_card;
mod speech;
mod storyboard;
// A build with the test-fixtures feature refuses to start without two isolated folders (small-fixes, item D).
#[cfg(any(test, feature = "test-fixtures"))]
mod test_guard;
#[cfg(feature = "test-fixtures")]
mod test_hooks;
#[cfg(any(test, feature = "test-fixtures"))]
mod test_notes;
#[cfg(test)]
mod test_image_service;
#[cfg(feature = "test-fixtures")]
mod test_digest_piece;
#[cfg(feature = "test-fixtures")]
mod test_page_piece;
#[cfg(feature = "test-fixtures")]
mod test_pages;
#[cfg(any(test, feature = "test-fixtures"))]
mod test_picture_deck;
#[cfg(any(test, feature = "test-fixtures"))]
mod test_pictures;
#[cfg(any(test, feature = "test-fixtures"))]
mod test_screen;
#[cfg(feature = "test-fixtures")]
mod test_seed;
#[cfg(any(test, feature = "test-fixtures"))]
mod test_video;
#[cfg(any(test, feature = "test-fixtures"))]
mod test_voice_service;
mod version;
mod video;
mod worker;
#[cfg(test)]
mod api_tests;
#[cfg(test)]
mod renderer_golden;
#[cfg(test)]
mod security_tests;

#[derive(Clone)]
struct AppState {
    library: std::sync::Arc<std::sync::RwLock<(Option<SqlitePool>, PathBuf)>>,
    /// Python's library gate: a library move or backup runs alone; other API
    /// requests share it, so none writes to a library while it is copied away.
    library_gate: std::sync::Arc<tokio::sync::RwLock<()>>,
    token: String,
    ytdlp_updating: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The picture that the editor has made for each deck, running or last ended (change `ai-illustrations`, I3).
    illustrations: slide_picture::Runs,
    /// Local files chosen in the Distill window, kept by handle (change `local-sources`).
    local_files: local_files::Store,
    /// What a summary video is made with: the browser, FFmpeg and the voice service (change `summary-video`).
    video: video::job::StepSet,
}

impl AppState {
    fn pool(&self) -> Option<SqlitePool> {
        self.library.read().unwrap().0.clone()
    }

    fn storage(&self) -> PathBuf {
        self.library.read().unwrap().1.clone()
    }

    fn set_library(&self, pool: Option<SqlitePool>, storage: PathBuf) {
        *self.library.write().unwrap() = (pool, storage);
    }
}

fn default_settings() -> Map<String, Value> {
    let value = json!({
        "provider": "codex",
        "language": "vi",
        "output_language": "vi",
        "source_language": "",
        "knowledge_level": "balanced",
        "learning_goal": "",
        "codex_model": "",
        "claude_code_model": "",
        "deepseek_model": "deepseek-flash",
        "api_connections": {},
        "output_format": "page",
        "slide_theme": "forest",
        "transcription_providers": {"video": "soniox", "meeting": "soniox", "lecture": "soniox"},
        "soniox_model": "stt-async-v5",
        "groq_model": "whisper-large-v3-turbo",
        "groq_free_only": true,
        "local_whisper_model": "large-v3-turbo",
        "local_speech_model": audio::LOCAL_MODELS[0].id,
        "allow_paid_llm": false,
        "retain_audio": false
    });
    value.as_object().cloned().unwrap_or_default()
}

fn app_config_dir() -> PathBuf {
    if let Ok(configured) = std::env::var("DISTILL_CONFIG_DIR") {
        return PathBuf::from(configured);
    }
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
    PathBuf::from(base).join("VisualLearningConfig")
}

fn data_dir() -> PathBuf {
    if let Ok(configured) = std::env::var("DISTILL_DATA_DIR") {
        return PathBuf::from(configured);
    }
    let selection = app_config_dir().join("library-location.json");
    if let Ok(text) = std::fs::read_to_string(selection) {
        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            if let Some(folder) = value.get("library_folder").and_then(Value::as_str) {
                let path = PathBuf::from(folder);
                if path.join("library.sqlite3").is_file() {
                    return path;
                }
            }
        }
    }
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
    PathBuf::from(base).join("VisualLearning")
}

/// Python's Store creates a fresh library on first run; a packaged app has no
/// library folder until this runs.
async fn create_library(root: &Path) -> Option<SqlitePool> {
    std::fs::create_dir_all(root.join("jobs")).ok()?;
    let options = SqliteConnectOptions::new()
        .filename(root.join("library.sqlite3"))
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(15));
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .ok()?;
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS migrations(version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS library_location(destination TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS jobs(
             id TEXT PRIMARY KEY, state TEXT NOT NULL, input TEXT NOT NULL,
             progress TEXT NOT NULL DEFAULT '{}', error TEXT, approval TEXT,
             created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
             lease_owner TEXT, lease_until REAL, heartbeat REAL,
             cancel_requested INTEGER NOT NULL DEFAULT 0,
             attempts INTEGER NOT NULL DEFAULT 0, next_run_at REAL NOT NULL DEFAULT 0,
             generation_id TEXT);
         CREATE INDEX IF NOT EXISTS jobs_queue ON jobs(state,next_run_at,created_at);
         CREATE TABLE IF NOT EXISTS checkpoints(
             job_id TEXT NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
             name TEXT NOT NULL, value TEXT NOT NULL, updated_at TEXT NOT NULL,
             PRIMARY KEY(job_id,name));
         CREATE TABLE IF NOT EXISTS generations(
             id TEXT PRIMARY KEY, job_id TEXT NOT NULL UNIQUE REFERENCES jobs(id),
             source_id TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL,
             language TEXT NOT NULL, provider TEXT NOT NULL, model TEXT NOT NULL,
             page_path TEXT NOT NULL, metadata TEXT NOT NULL, created_at TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS generations_source ON generations(source_id,created_at);
         CREATE TABLE IF NOT EXISTS looks(id TEXT PRIMARY KEY, changes TEXT NOT NULL, updated_at TEXT NOT NULL);",
    )
    .execute(&pool)
    .await
    .ok()?;
    let _ = sqlx::query("INSERT OR IGNORE INTO migrations VALUES(1,?)")
        .bind(utcnow())
        .execute(&pool)
        .await;
    for (key, value) in default_settings() {
        let _ = sqlx::query("INSERT OR IGNORE INTO settings VALUES(?,?)")
            .bind(&key)
            .bind(serde_json::to_string(&value).unwrap_or_default())
            .execute(&pool)
            .await;
    }
    Some(pool)
}

async fn open_pool(root: &Path) -> Option<SqlitePool> {
    let mut path = root.join("library.sqlite3");
    if !path.is_file() {
        return create_library(root).await;
    }
    // Follow a moved library once; the old folder keeps a pointer row.
    if let Some(pool) = try_connect(&path).await {
        let moved = sqlx::query("SELECT destination FROM library_location LIMIT 1")
            .fetch_optional(&pool)
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get::<String, _>("destination").ok());
        if let Some(destination) = moved {
            let next = PathBuf::from(destination).join("library.sqlite3");
            if next.is_file() {
                path = next;
            }
        }
        pool.close().await;
    }
    try_connect(&path).await
}

async fn try_connect(path: &Path) -> Option<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .foreign_keys(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(15));
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .ok()
}

async fn load_settings(pool: Option<&SqlitePool>) -> Map<String, Value> {
    let mut settings = default_settings();
    let Some(pool) = pool else {
        return settings;
    };
    let rows = match sqlx::query("SELECT key, value FROM settings").fetch_all(pool).await {
        Ok(rows) => rows,
        Err(_) => return settings,
    };
    for row in rows {
        let key: String = row.try_get("key").unwrap_or_default();
        let raw: String = row.try_get("value").unwrap_or_default();
        if let Ok(value) = serde_json::from_str::<Value>(&raw) {
            settings.insert(key, value);
        }
    }
    if let Some(connections) = settings.get_mut("api_connections").and_then(Value::as_object_mut) {
        for (name, connection) in connections.iter_mut() {
            if let Some(connection) = connection.as_object_mut() {
                connection
                    .entry("requires_key")
                    .or_insert(Value::Bool(name != "selfhost"));
            }
        }
    }
    // Not one of `default_settings`: those are written to a new library, and its rows stay what they were.
    settings.entry("voice_service").or_insert_with(|| json!(video::voice::Service::Gemini.id()));
    settings
}

pub(crate) fn on_path(name: &str) -> bool {
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    for folder in std::env::split_paths(&paths) {
        let direct = folder.join(name);
        if direct.is_file() {
            return true;
        }
        for extension in extensions.split(';') {
            if folder.join(format!("{name}{extension}")).is_file() {
                return true;
            }
        }
    }
    false
}

pub(crate) fn locate(name: &str) -> Option<PathBuf> {
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let mut folders: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            folders.push(parent.to_path_buf());
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&paths));
    }
    for folder in folders {
        for extension in extensions.split(';') {
            let candidate = folder.join(format!("{name}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let direct = folder.join(name);
        if direct.is_file() {
            return Some(direct);
        }
    }
    None
}

/// Like Python's package check, Settings only asks whether yt-dlp is present.
/// Running `yt-dlp --version` here made every Settings load wait for a process.
fn ytdlp_installed() -> bool {
    downloader::executable().is_some()
}

fn directory_size(root: &Path) -> u64 {
    let mut total = 0;
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += directory_size(&path);
        } else if let Ok(metadata) = entry.metadata() {
            total += metadata.len();
        }
    }
    total
}

fn host_name(host: &str) -> String {
    let host = host.trim();
    if host.starts_with('[') {
        if let Some(end) = host.find(']') {
            return host[1..end].to_ascii_lowercase();
        }
    }
    if host.matches(':').count() == 1 {
        if let Some((name, _)) = host.rsplit_once(':') {
            return name.to_ascii_lowercase();
        }
    }
    host.to_ascii_lowercase()
}

/// Compares the page token without stopping at the first different byte, as
/// Python's `secrets.compare_digest` does.
fn token_matches(supplied: &str, expected: &str) -> bool {
    let (supplied, expected) = (supplied.as_bytes(), expected.as_bytes());
    let mut difference = (supplied.len() != expected.len()) as u8;
    for (index, byte) in expected.iter().enumerate() {
        difference |= byte ^ supplied.get(index).copied().unwrap_or(!byte);
    }
    difference == 0
}

/// Python's `local_boundary` checks, in its order. A refusal is the response to send.
fn local_check(state: &AppState, request: &Request) -> Result<(), Response> {
    let path = request.uri().path();
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let hostname = host_name(host);
    if !matches!(hostname.as_str(), "127.0.0.1" | "localhost" | "::1") {
        return Err(detail_error(StatusCode::FORBIDDEN, "This app accepts local requests only."));
    }
    if let Some(origin) = request.headers().get(header::ORIGIN) {
        if origin.to_str().ok() != Some(format!("http://{host}").as_str()) {
            return Err(detail_error(StatusCode::FORBIDDEN, "This request came from a different site."));
        }
    }
    // The drawing browser never gets the app secret: its route takes a result only with the key of a live drawing.
    let drawn = request.method() == Method::POST && video::draw::route::takes_results(path);
    if !drawn && request.method() != Method::GET && request.method() != Method::HEAD && request.method() != Method::OPTIONS {
        let supplied = request.headers().get("x-distill").and_then(|value| value.to_str().ok()).unwrap_or_default();
        if !token_matches(supplied, &state.token) {
            return Err(detail_error(StatusCode::FORBIDDEN, "Refresh the app and try again."));
        }
    }
    if let Some(length) = request.headers().get(header::CONTENT_LENGTH).and_then(|value| value.to_str().ok()) {
        let limit: u64 = if path.starts_with("/api/audio-import") {
            AUDIO_LIMIT + IMPORT_LIMIT as u64
        } else {
            IMPORT_LIMIT as u64 + 1024 * 1024
        };
        match length.parse::<i64>() {
            Ok(value) if value >= 0 && (value as u64) <= limit => {}
            Ok(_) => return Err(detail_error(StatusCode::PAYLOAD_TOO_LARGE, "This file is too large.")),
            Err(_) => return Err(detail_error(StatusCode::BAD_REQUEST, "Invalid request length.")),
        }
    }
    Ok(())
}

async fn local_guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let mut response = match local_check(&state, &request) {
        Err(refusal) => refusal,
        Ok(()) => {
            let path = request.uri().path();
            let exclusive = (request.method() == Method::PUT && path == "/api/library/location")
                || (request.method() == Method::POST && path == "/api/backup");
            // Drawing slides for export, or a page of an original, takes seconds and changes nothing, so it does not wait.
            if exclusive {
                // A page that is reloaded or closed drops its request, and the server then drops this future at its
                // next wait. A move or a backup cut there left its transaction open on the only connection of the
                // library: the queue stopped, and what was saved afterwards was lost at the next start. So the
                // work runs in a task of its own, which holds the gate and ends whether or not anyone still waits.
                let gate = state.library_gate.clone();
                let work = tokio::spawn(async move {
                    let _alone = gate.write_owned().await;
                    next.run(request).await
                });
                work.await.unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
            } else if path.starts_with("/api/") && !path.ends_with("/slides/export") && !path.ends_with("/original") {
                let _shared = state.library_gate.read().await;
                next.run(request).await
            } else {
                next.run(request).await
            }
        }
    };
    // Python sets these after the route; a refusal gets them as well here.
    let headers = response.headers_mut();
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; frame-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
            ),
        );
    }
    response
}

static WORKER_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        // Same words as Python: "external" when this process runs no worker.
        "worker": if WORKER_ON.load(std::sync::atomic::Ordering::Relaxed) { "running" } else { "external" },
        "storage": state.storage().display().to_string(),
        // Which copy this is (change app-version); Settings shows it.
        "app": version::info(version::shell().as_deref()),
    }))
}

const SWATCH_TOKENS: [&str; 14] = [
    "surface", "ink", "muted", "line", "accent", "tint", "feature", "on-feature", "data-1", "data-2", "data-3",
    "data-4", "data-5", "display",
];

fn look_assets() -> &'static Value {
    static ASSETS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    ASSETS.get_or_init(|| serde_json::from_str(include_str!("look_details.json")).unwrap_or(Value::Null))
}

async fn look_rows(pool: Option<&SqlitePool>) -> Map<String, Value> {
    let mut custom = Map::new();
    let Some(pool) = pool else {
        return custom;
    };
    let Ok(rows) = sqlx::query("SELECT id, changes FROM looks").fetch_all(pool).await else {
        return custom;
    };
    for row in rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let raw: String = row.try_get("changes").unwrap_or_default();
        if let Ok(changes) = serde_json::from_str::<Value>(&raw) {
            if changes.as_object().map_or(false, |object| !object.is_empty()) {
                custom.insert(id, changes);
            }
        }
    }
    custom
}

fn font_stack<'a>(details: &'a Value, kind: &str, font: &str) -> Option<&'a str> {
    let fonts = details.get("fonts")?.get(kind)?;
    if let Some(list) = fonts.as_array() {
        return list
            .iter()
            .find(|entry| entry.get("id").and_then(Value::as_str) == Some(font))?
            .get("stack")?
            .as_str();
    }
    fonts.get(font)?.as_str()
}

async fn looks_value(pool: Option<&SqlitePool>) -> Value {
    let custom = look_rows(pool).await;
    let details = look_assets();
    let Some(looks) = details.get("looks").and_then(Value::as_array) else {
        return json!([]);
    };
    let mut swatches = Vec::new();
    for look in looks {
        let Some(id) = look.get("id").and_then(Value::as_str) else {
            continue;
        };
        let designed = look.get("designed").cloned().unwrap_or(Value::Null);
        let changes = custom.get(id).cloned().unwrap_or_else(|| json!({}));
        let mut light = designed.get("light").and_then(Value::as_object).cloned().unwrap_or_default();
        if let Some(overrides) = changes.get("light").and_then(Value::as_object) {
            for (key, value) in overrides {
                if light.contains_key(key) {
                    light.insert(key.clone(), value.clone());
                }
            }
        }
        let display = changes
            .get("display")
            .and_then(Value::as_str)
            .and_then(|font| font_stack(details, "display", font))
            .or_else(|| designed.get("display").and_then(Value::as_str))
            .unwrap_or_default();
        let mut tokens = Map::new();
        for key in SWATCH_TOKENS {
            if key == "display" {
                tokens.insert(key.to_string(), json!(display));
            } else if let Some(value) = light.get(key) {
                tokens.insert(key.to_string(), value.clone());
            }
        }
        swatches.push(json!({
            "id": id,
            "name": look.get("name").cloned().unwrap_or(Value::Null),
            "hint": look.get("hint").cloned().unwrap_or(Value::Null),
            "custom": changes.as_object().map_or(false, |object| !object.is_empty()),
            "tokens": tokens,
        }));
    }
    json!(swatches)
}

async fn look_details_value(pool: Option<&SqlitePool>) -> Value {
    let custom = look_rows(pool).await;
    let mut details = look_assets().clone();
    if let Some(looks) = details.get_mut("looks").and_then(Value::as_array_mut) {
        for look in looks {
            let id = look.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
            look["changes"] = custom.get(&id).cloned().unwrap_or_else(|| json!({}));
        }
    }
    details
}

fn row_value(
    row: &sqlx::sqlite::SqliteRow,
    json_fields: &[&str],
    bool_fields: &[&str],
    skip: &[&str],
) -> Value {
    let mut item = Map::new();
    for (index, column) in row.columns().iter().enumerate() {
        let name = column.name();
        if skip.contains(&name) {
            continue;
        }
        let is_null = row
            .try_get_raw(index)
            .map(|value| sqlx::ValueRef::is_null(&value))
            .unwrap_or(true);
        let value: Value = if is_null {
            Value::Null
        } else {
            match row.try_get::<String, _>(index) {
            Ok(text) => {
                if json_fields.contains(&name) {
                    if text.is_empty() {
                        Value::Null
                    } else {
                        serde_json::from_str(&text).unwrap_or(Value::Null)
                    }
                } else {
                    Value::String(text)
                }
            }
            Err(_) => match row.try_get::<i64, _>(index) {
                Ok(number) => {
                    if bool_fields.contains(&name) {
                        Value::Bool(number != 0)
                    } else {
                        json!(number)
                    }
                }
                Err(_) => match row.try_get::<f64, _>(index) {
                    Ok(number) => json!(number),
                    Err(_) => Value::Null,
                },
            },
            }
        };
        item.insert(name.to_string(), value);
    }
    Value::Object(item)
}

async fn jobs(State(state): State<AppState>) -> impl IntoResponse {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return Json(json!({"jobs": []}));
    };
    // The answer of an ask is read in the editor: a finished or stopped one is no news here (`ask_ai`).
    let rows = sqlx::query("SELECT * FROM jobs WHERE NOT (coalesce(json_extract(input,'$.kind'),'')='text_ask' AND state IN ('complete','cancelled')) ORDER BY created_at DESC LIMIT 100")
        .fetch_all(pool)
        .await
        .unwrap_or_default();
    let jobs: Vec<Value> = rows
        .iter()
        .map(|row| {
            row_value(
                row,
                &["input", "progress", "error", "approval"],
                &["cancel_requested"],
                &["lease_owner", "lease_until", "heartbeat"],
            )
        })
        .collect();
    Json(json!({"jobs": jobs}))
}

pub(crate) const ACTIVE_STATES: [&str; 6] = ["retrieving", "transcribing", "analyzing", "selecting_visuals", "validating", "rendering"];
const API_PROVIDERS: [&str; 6] = ["openai_compatible", "claude", "grok", "muse", "glm", "selfhost"];
const SUBSCRIPTION_PROVIDERS: [&str; 2] = ["codex", "claude_code"];
const BUILT_IN_PROVIDERS: [&str; 3] = ["codex", "claude_code", "deepseek"];

fn is_api_provider(settings: &Map<String, Value>, provider: &str) -> bool {
    settings
        .get("api_connections")
        .and_then(Value::as_object)
        .map_or(false, |connections| connections.contains_key(provider))
        || API_PROVIDERS.contains(&provider)
}

fn selected_model(settings: &Map<String, Value>, provider: &str) -> String {
    if is_api_provider(settings, provider) {
        settings
            .get("api_connections")
            .and_then(|connections| connections.get(provider))
            .and_then(|connection| connection.get("model"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    } else {
        settings
            .get(&format!("{provider}_model"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }
}

async fn job_row(pool: &SqlitePool, id: &str) -> Result<Option<Value>, sqlx::Error> {
    let row = sqlx::query("SELECT * FROM jobs WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(|row| {
        row_value(
            row,
            &["input", "progress", "error", "approval"],
            &["cancel_requested"],
            &["lease_owner", "lease_until", "heartbeat"],
        )
    }))
}

fn job_not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({"detail": "This job was not found."})),
    )
        .into_response()
}

async fn read_job(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    match job_row(pool, &id).await {
        Ok(Some(job)) => Json(job).into_response(),
        Ok(None) => job_not_found(),
        Err(_) => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn cancel_job(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    #[cfg(test)]
    worker::moment(&id, "cancel").await;
    // One statement looks at the state and writes, so the worker cannot write a state in between. A job at work is
    // only asked to stop, and its worker ends it; a job at rest is cancelled here; a finished one is not touched.
    let sql = format!(
        "UPDATE jobs SET cancel_requested=1, state=CASE WHEN state IN ({}) THEN state ELSE 'cancelled' END, updated_at=? WHERE id=? AND state<>'complete'",
        worker::states_sql()
    );
    let mut query = sqlx::query(&sql);
    for active in ACTIVE_STATES {
        query = query.bind(active);
    }
    let Ok(written) = query.bind(utcnow()).bind(&id).execute(pool).await else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let job = match job_row(pool, &id).await {
        Ok(Some(job)) => job,
        Ok(None) => return job_not_found(),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    if written.rows_affected() == 0 {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "A saved page cannot be cancelled. Delete it from the library instead."})),
        )
            .into_response();
    }
    let immediate = job["state"] == "cancelled";
    if immediate && is_document_job(&job) {
        // A cancelled job keeps no copy of the PDF, and no picture.
        if let Some(folder) = artifact_dir(&state.storage(), &id) {
            pdf_pages::forget_files(&folder);
            originals::forget(&folder);
        }
    }
    if immediate && job.pointer("/input/kind").and_then(Value::as_str) == Some(video::job::KIND) {
        if let Some(folder) = artifact_dir(&state.storage(), &id) {
            video::job::forget(&folder);
        }
    }
    Json(job).into_response()
}

async fn clear_checkpoints(pool: &SqlitePool, id: &str, preserve: &[&str]) {
    let result = if preserve.is_empty() {
        sqlx::query("DELETE FROM checkpoints WHERE job_id=?").bind(id).execute(pool).await
    } else {
        let marks = preserve.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!("DELETE FROM checkpoints WHERE job_id=? AND name NOT IN ({marks})");
        let mut query = sqlx::query(&sql).bind(id);
        for name in preserve {
            query = query.bind(*name);
        }
        query.execute(pool).await
    };
    let _ = result;
}

fn invalid_body(field: &str) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({"detail": "Check the form values and try again.", "fields": [field]})),
    )
        .into_response()
}

async fn retry_job(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let job = match job_row(pool, &id).await {
        Ok(Some(job)) => job,
        Ok(None) => return job_not_found(),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let state_name = job.get("state").and_then(Value::as_str).unwrap_or_default();
    if ACTIVE_STATES.contains(&state_name) || state_name == "queued" || state_name == "complete" {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "This job is already running or complete."})),
        )
            .into_response();
    }
    if job.pointer("/input/kind").and_then(Value::as_str) == Some(ask_ai::KIND) {
        return detail_error(StatusCode::CONFLICT, "Ask again in the editor: the answer is read there.");
    }
    let object = match body.as_object() {
        Some(object) => object,
        None => return invalid_body("body"),
    };
    let provider = match object.get("provider") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => {
            let valid = value.len() <= 64
                && value.starts_with(|c: char| c.is_ascii_lowercase())
                && value.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
            if !valid {
                return invalid_body("body.provider");
            }
            Some(value.clone())
        }
        Some(_) => {
            return invalid_body("body.provider");
        }
    };
    let paid_usage_approved = object.get("paid_usage_approved").and_then(Value::as_bool).unwrap_or(false);
    let source_language = match object.get("source_language") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) if value.chars().count() <= 40 => Some(value.clone()),
        Some(_) => {
            return invalid_body("body.source_language");
        }
    };
    let voice_service = match video::routes::service_of_retry(object) {
        Ok(service) => service,
        Err(response) => return response,
    };
    let settings = load_settings(Some(pool)).await;
    let mut job_input = job.get("input").cloned().unwrap_or_else(|| json!({}));
    let Some(input) = job_input.as_object_mut() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let mut selected = input
        .get("preferences")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut changed = match provider.as_deref() {
        Some(provider) => selected.get("provider").and_then(Value::as_str) != Some(provider),
        None => false,
    };
    if changed {
        let provider = provider.clone().unwrap_or_default();
        selected.insert("provider".into(), json!(provider));
        selected.insert(
            "api_connections".into(),
            settings.get("api_connections").cloned().unwrap_or_else(|| json!({})),
        );
        selected.insert("model".into(), json!(selected_model(&settings, &provider)));
    }
    let selected_provider = selected.get("provider").and_then(Value::as_str).unwrap_or_default().to_string();
    if !BUILT_IN_PROVIDERS.contains(&selected_provider.as_str())
        && !settings
            .get("api_connections")
            .and_then(Value::as_object)
            .map_or(false, |connections| connections.contains_key(&selected_provider))
    {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "This connection is unavailable. Add it in Provider access or select another connection."})),
        )
            .into_response();
    }
    if is_api_provider(&settings, &selected_provider) {
        let current = settings.get("api_connections").cloned().unwrap_or_else(|| json!({}));
        let before = selected.get("api_connections").and_then(|connections| connections.get(&selected_provider));
        let after = current.get(&selected_provider);
        changed = changed || before != after;
        selected.insert("api_connections".into(), current);
        selected.insert("model".into(), json!(selected_model(&settings, &selected_provider)));
    }
    let language_changed = source_language.is_some()
        && source_language.as_deref() != selected.get("source_language").and_then(Value::as_str);
    let mut approval = job.get("approval").cloned().unwrap_or(Value::Null);
    // T4: the old no of a PDF whose pages were to be read as pictures, and the old card that said to choose a provider,
    // are not used again: the job asks its question again.
    if input.get("kind").and_then(Value::as_str) == Some("pdf_pages")
        && (approval.get("declined").and_then(Value::as_bool) == Some(true) || approval.get("kind").and_then(Value::as_str) == Some(pdf_pages::SETUP_KIND))
    {
        approval = Value::Null;
    }
    if language_changed {
        if input.get("kind").and_then(Value::as_str) != Some("youtube") {
            return (
                StatusCode::CONFLICT,
                Json(json!({"detail": "Import a new source to change its transcription language. Saved imported text stays attached to its original source."})),
            )
                .into_response();
        }
        selected.insert("source_language".into(), json!(source_language.clone().unwrap_or_default()));
        approval = Value::Null;
    }
    let allow_paid = settings.get("allow_paid_llm").and_then(Value::as_bool).unwrap_or(false);
    let already_approved = !changed && selected.get("paid_usage_approved").and_then(Value::as_bool).unwrap_or(false);
    if !SUBSCRIPTION_PROVIDERS.contains(&selected_provider.as_str()) && !(paid_usage_approved || already_approved || allow_paid) {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Approve API use before retrying with this provider."})),
        )
            .into_response();
    }
    selected.insert("paid_usage_approved".into(), json!(paid_usage_approved || already_approved || allow_paid));
    if language_changed {
        clear_checkpoints(pool, &id, &[]).await;
    } else if changed {
        // The record of the screen step and the picture accounting stay: the readings were paid for and do not
        // depend on the text provider, so a retry must not send the same frames again.
        clear_checkpoints(pool, &id, &["source", "screen_step", "screen_reading", pdf_pages::RECORD]).await;
    }
    input.insert("preferences".into(), Value::Object(selected));
    if job_input["kind"] == video::job::KIND {
        if let Err(response) = video::routes::retried(&settings, &mut job_input, voice_service, paid_usage_approved) {
            return response;
        }
    }
    let only_one = if job_input["kind"] == video::job::KIND { video::routes::may_queue_again() } else { String::new() };
    let progress = json!({"stage": "queued", "message": "Queued. Completed work will be reused where compatible."});
    let result = sqlx::query(&format!(
        "UPDATE jobs SET input=?, state='queued', approval=?, cancel_requested=0, error=NULL, lease_owner=NULL, lease_until=NULL, next_run_at=0, progress=?, updated_at=? WHERE id=?{only_one}",
    ))
    .bind(serde_json::to_string(&job_input).unwrap_or_else(|_| "{}".into()))
    .bind(if approval.is_null() { None } else { Some(serde_json::to_string(&approval).unwrap_or_else(|_| "{}".into())) })
    .bind(serde_json::to_string(&progress).unwrap_or_else(|_| "{}".into()))
    .bind(utcnow())
    .bind(&id)
    .execute(pool)
    .await;
    match result {
        Ok(done) if done.rows_affected() == 0 && !only_one.is_empty() => return video::routes::running(),
        Ok(_) => {}
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    }
    match job_row(pool, &id).await {
        Ok(Some(job)) => Json(job).into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn approve_job(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    if body.get("approved") != Some(&Value::Bool(true)) {
        // Task F3: the card for pictures can also be answered with a no. Any other job still needs a yes.
        if body.get("approved") == Some(&Value::Bool(false)) {
            if let Ok(Some(job)) = job_row(pool, &id).await {
                if waits_on_picture_card(&job) {
                    return answer_picture_card(pool, &id, &job, false, &body).await;
                }
            }
        }
        return invalid_body("body.approved");
    }
    let job = match job_row(pool, &id).await {
        Ok(Some(job)) => job,
        Ok(None) => return job_not_found(),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    if waits_on_picture_card(&job) {
        return answer_picture_card(pool, &id, &job, true, &body).await;
    }
    let state_name = job.get("state").and_then(Value::as_str).unwrap_or_default();
    let approval = job.get("approval").cloned().unwrap_or(Value::Null);
    if state_name != "awaiting_approval" || approval.as_object().map_or(true, |object| object.is_empty()) {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "This job is not waiting for audio approval."})),
        )
            .into_response();
    }
    let mut job_input = job.get("input").cloned().unwrap_or_else(|| json!({}));
    let track = match chosen_track(&job_input, &body) {
        Ok(track) => track,
        Err(response) => return response,
    };
    // Change local-sources, spec 4a point 5: a file read in place must be as it was chosen. If it changed or
    // moved, the job stops here with the message and nothing runs on it.
    if let Some(record) = artifact_dir(&state.storage(), &id).and_then(|folder| local_files::read_record(&folder)) {
        if local_files::unchanged(&record).is_err() {
            let error = json!({"code": "local_file_changed", "message": local_files::CHANGED});
            let progress = json!({"stage": "failed", "message": local_files::CHANGED});
            let _ = sqlx::query("UPDATE jobs SET state='failed', error=?, progress=?, updated_at=? WHERE id=?")
                .bind(error.to_string())
                .bind(progress.to_string())
                .bind(utcnow())
                .bind(&id)
                .execute(pool)
                .await;
            return detail_error(StatusCode::CONFLICT, local_files::CHANGED);
        }
    }
    if let (Some(track), Some(object)) = (track, job_input.as_object_mut()) {
        object.insert("audio_track".into(), json!(track));
    }
    let mut approval = approval;
    let provider = approval.get("provider").and_then(Value::as_str).unwrap_or_default().to_string();
    let free_account_confirmed = body.get("free_account_confirmed").and_then(Value::as_bool).unwrap_or(false);
    let paid_usage_approved = body.get("paid_usage_approved").and_then(Value::as_bool).unwrap_or(false);
    if provider != "local" {
        let free_only = approval.get("free_only").and_then(Value::as_bool).unwrap_or(true);
        if free_only && !free_account_confirmed {
            return (
                StatusCode::CONFLICT,
                Json(json!({"detail": "Confirm that this Groq account has no paid billing before using the free-only route."})),
            )
                .into_response();
        }
        if !free_only && !paid_usage_approved {
            return (
                StatusCode::CONFLICT,
                Json(json!({"detail": "Approve paid transcription before continuing."})),
            )
                .into_response();
        }
    }
    if let Some(object) = approval.as_object_mut() {
        object.insert("approved".into(), json!(true));
        if provider != "local" {
            object.insert("free_account_confirmed".into(), json!(free_account_confirmed));
            object.insert("paid_usage_approved".into(), json!(paid_usage_approved));
        }
    }
    let progress = json!({"stage": "queued", "message": "Audio approved. Waiting for the worker."});
    let result = sqlx::query(
        "UPDATE jobs SET input=?, approval=?, state='queued', error=NULL, next_run_at=0, progress=?, updated_at=? WHERE id=?",
    )
    .bind(serde_json::to_string(&job_input).unwrap_or_else(|_| "{}".into()))
    .bind(serde_json::to_string(&approval).unwrap_or_else(|_| "{}".into()))
    .bind(serde_json::to_string(&progress).unwrap_or_else(|_| "{}".into()))
    .bind(utcnow())
    .bind(&id)
    .execute(pool)
    .await;
    if result.is_err() {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    match job_row(pool, &id).await {
        Ok(Some(job)) => Json(job).into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// Whether the job waits on the card that asks before pictures of the video are sent (task F3).
fn waits_on_picture_card(job: &Value) -> bool {
    job.get("state").and_then(Value::as_str) == Some("awaiting_approval")
        && job.get("approval").map_or(false, screen_read::is_card)
}

/// The answer on the picture card: `{"approved": true|false, "provider", "model", "frames"}` (a
/// `dont_ask_again` that an older page still sends is ignored), where the last three are the card as the person saw it. The yes and the no travel through the
/// same route as the audio approval. Nothing else can be sent with it, so this route cannot be used to
/// confirm audio, a free account or a price. An answer that does not name the card, or names another card
/// than the one the job holds now (the question changed after it was shown), is refused with 409 and the
/// current card; the job keeps waiting and nothing is stored.
async fn answer_picture_card(pool: &SqlitePool, id: &str, job: &Value, yes: bool, body: &Value) -> Response {
    if let Some(object) = body.as_object() {
        if let Some(key) = object
            .keys()
            .find(|key| !["approved", "dont_ask_again", "provider", "model", "frames", "confirm_many"].contains(&key.as_str()))
        {
            return invalid_body(&format!("body.{key}"));
        }
    }
    let text = |key: &str| body.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    let (Some(seen_provider), Some(seen_model)) = (text("provider"), text("model")) else {
        return invalid_fields(&["provider", "model"].iter().filter(|key| text(key).is_none()).map(|key| format!("body.{key}")).collect::<Vec<_>>());
    };
    let Some(seen_frames) = body.get("frames").and_then(Value::as_u64) else {
        return invalid_body("body.frames");
    };
    let approval = job.get("approval").cloned().unwrap_or(Value::Null);
    if !screen_read::is_the_card_seen(&approval, seen_provider, seen_model, seen_frames) {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "detail": "The question changed since you saw it. Check the new one and answer it again.",
                "approval": approval,
            })),
        )
            .into_response();
    }
    // T4: more than 100 pages of a PDF need a second tick, which this route checks itself: the page cannot skip it.
    if yes && approval.get("needs_second_tick").and_then(Value::as_bool) == Some(true) && body.get("confirm_many").and_then(Value::as_bool) != Some(true) {
        return detail_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("This PDF has more than {} pages. Tick the second box to confirm that you want to send them.", pdf_pages::MANY_PAGES),
        );
    }
    match screen_read::answer_card(pool, id, &approval, yes).await {
        Ok(true) => match job_row(pool, id).await {
            Ok(Some(job)) => Json(job).into_response(),
            _ => missing(StatusCode::SERVICE_UNAVAILABLE),
        },
        Ok(false) => (
            StatusCode::CONFLICT,
            Json(json!({"detail": "This job is not waiting for picture approval."})),
        )
            .into_response(),
        Err(_) => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

fn artifact_dir(storage: &Path, job_id: &str) -> Option<PathBuf> {
    let valid = job_id.len() == 32 && job_id.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    valid.then(|| storage.join("jobs").join(job_id))
}

async fn delete_job_audio(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let job = match job_row(pool, &id).await {
        Ok(Some(job)) => job,
        Ok(None) => return job_not_found(),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let state_name = job.get("state").and_then(Value::as_str).unwrap_or_default();
    if ACTIVE_STATES.contains(&state_name) || state_name == "queued" {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Cancel processing and wait for it to stop before deleting temporary audio."})),
        )
            .into_response();
    }
    let Some(folder) = artifact_dir(&state.storage(), &id) else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let remove = |path: &Path| {
        let _ = std::fs::remove_file(path);
    };
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            // extracted-a<n>.flac: the audio of the chosen track (change local-sources); an original read in place
            // is never in the job folder, so it is never removed here.
            let extracted = name.starts_with("extracted-a") && name.ends_with(".flac");
            if name.starts_with("imported-audio.") || name.starts_with("source-audio.") || extracted {
                remove(&entry.path());
            }
        }
    }
    let chunks = folder.join("chunks");
    if let Ok(entries) = std::fs::read_dir(&chunks) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".wav") || name.ends_with(".flac") {
                remove(&entry.path());
            }
        }
    }
    Json(json!({"deleted": true})).into_response()
}

async fn delete_generation(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let row = match sqlx::query("SELECT job_id FROM generations WHERE id = ?").bind(&id).fetch_optional(pool).await {
        Ok(Some(row)) => row,
        Ok(None) => return missing(StatusCode::NOT_FOUND),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let job_id: String = row.try_get("job_id").unwrap_or_default();
    let result = async {
        let mut transaction = pool.begin().await?;
        // Jobs that added slides to this deck or made its videos go with it; a running one finds the
        // deck gone and stops with a plain message, so none is left waiting on a deck that is not there.
        // A video can take minutes, so a running one is told to stop.
        sqlx::query("UPDATE jobs SET cancel_requested=1 WHERE json_extract(input,'$.kind')='video' AND json_extract(input,'$.generation_id')=? AND lease_owner IS NOT NULL")
            .bind(&id)
            .execute(&mut *transaction)
            .await?;
        let edits: Vec<String> = sqlx::query(
            "SELECT id FROM jobs WHERE json_extract(input,'$.kind') IN ('slide_add','text_ask','video') AND json_extract(input,'$.generation_id')=? AND lease_owner IS NULL",
        )
        .bind(&id)
        .fetch_all(&mut *transaction)
        .await?
        .iter()
        .filter_map(|row| row.try_get::<String, _>("id").ok())
        .collect();
        sqlx::query("DELETE FROM generations WHERE id = ?").bind(&id).execute(&mut *transaction).await?;
        for job in std::iter::once(&job_id).chain(edits.iter()) {
            sqlx::query("DELETE FROM jobs WHERE id = ?").bind(job).execute(&mut *transaction).await?;
        }
        transaction.commit().await.map(|()| edits)
    }
    .await;
    let Ok(edits) = result else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    for job in std::iter::once(&job_id).chain(edits.iter()) {
        if let Some(folder) = artifact_dir(&state.storage(), job) {
            video::job::remove_folder(&folder);
        }
    }
    Json(json!({"deleted": true})).into_response()
}

fn add_backup_folder(
    writer: &mut zip::ZipWriter<std::fs::File>,
    folder: &Path,
    root: &Path,
    options: zip::write::SimpleFileOptions,
) -> std::io::Result<()> {
    use std::io::Write as _;
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            add_backup_folder(writer, &path, root, options)?;
        } else if path.is_file()
            && !path
                .file_name()
                .and_then(|name| name.to_str())
                .map_or(false, |name| name.starts_with(".writing-"))
        {
            let name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            writer
                .start_file(name, options)
                .map_err(std::io::Error::other)?;
            writer.write_all(&std::fs::read(&path)?)?;
        }
    }
    Ok(())
}

async fn backup_library(State(state): State<AppState>) -> Response {
    use std::io::Write as _;
    use sqlx::ConnectOptions as _;

    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let root = state.storage();
    let backups = root.join("backups");
    if std::fs::create_dir_all(&backups).is_err() {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    let stamp = sqlx::query("SELECT strftime('%Y%m%d-%H%M%S','now') AS stamp")
        .fetch_one(pool)
        .await
        .ok()
        .and_then(|row| row.try_get::<String, _>("stamp").ok())
        .unwrap_or_else(|| "00000000-000000".into());
    let name = format!("distill-{stamp}-{}.zip", random_hex(3));
    let target = backups.join(&name);
    let snapshot = std::env::temp_dir().join(format!("vl-backup-{}.sqlite3", random_hex(8)));
    let mut gate = match pool.acquire().await {
        Ok(gate) => gate,
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    if sqlx::query("BEGIN IMMEDIATE").execute(&mut *gate).await.is_err() {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    let rows = match sqlx::query("SELECT state, approval FROM jobs").fetch_all(&mut *gate).await {
        Ok(rows) => rows,
        Err(_) => {
            let _ = sqlx::query("ROLLBACK").execute(&mut *gate).await;
            return missing(StatusCode::SERVICE_UNAVAILABLE);
        }
    };
    let blocked = rows.iter().any(|row| {
        let state: String = row.try_get("state").unwrap_or_default();
        let approval: Option<String> = row.try_get("approval").ok().flatten();
        ACTIVE_STATES.contains(&state.as_str())
            || state == "queued"
            || (state == "awaiting_approval" && approval.map_or(true, |value| value.is_empty()))
    });
    if blocked {
        let _ = sqlx::query("ROLLBACK").execute(&mut *gate).await;
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Wait for processing to finish or cancel it before making a library backup."})),
        )
            .into_response();
    }
    let job_ids: Vec<String> = sqlx::query("SELECT id FROM jobs")
        .fetch_all(&mut *gate)
        .await
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.try_get::<String, _>("id").ok())
                .collect()
        })
        .unwrap_or_default();
    let options = SqliteConnectOptions::new()
        .filename(root.join("library.sqlite3"))
        .create_if_missing(false)
        .busy_timeout(std::time::Duration::from_secs(15));
    let snapshot_path = snapshot.to_string_lossy().to_string();
    let copied = match options.connect().await {
        Ok(mut source) => sqlx::query("VACUUM INTO ?")
            .bind(&snapshot_path)
            .execute(&mut source)
            .await
            .is_ok(),
        Err(_) => false,
    };
    let _ = sqlx::query("COMMIT").execute(&mut *gate).await;
    drop(gate);
    if !copied {
        let _ = std::fs::remove_file(&snapshot);
        return missing(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let zip_root = root.clone();
    let zip_target = target.clone();
    let zip_snapshot = snapshot.clone();
    let zipped = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let file = std::fs::File::create(&zip_target)?;
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer
            .start_file("library.sqlite3", options)
            .map_err(std::io::Error::other)?;
        writer.write_all(&std::fs::read(&zip_snapshot)?)?;
        writer
            .start_file("BACKUP_README.txt", options)
            .map_err(std::io::Error::other)?;
        writer.write_all(
            b"Distill backup. Stop the app and worker before restoring library.sqlite3 and jobs/ into an empty data folder. API keys are not included.\n",
        )?;
        for job_id in job_ids {
            let folder = zip_root.join("jobs").join(&job_id);
            let _ = std::fs::create_dir_all(&folder);
            add_backup_folder(&mut writer, &folder, &zip_root, options)?;
        }
        writer.finish().map_err(std::io::Error::other)?;
        Ok(())
    })
    .await;
    let _ = std::fs::remove_file(&snapshot);
    if !matches!(zipped, Ok(Ok(()))) {
        return missing(StatusCode::INTERNAL_SERVER_ERROR);
    }
    match tokio::fs::read(&target).await {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/zip")
            .header(
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            )
            .body(axum::body::Body::from(bytes))
            .unwrap_or_else(|_| missing(StatusCode::INTERNAL_SERVER_ERROR)),
        Err(_) => missing(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

fn credential_env(provider: &str) -> Option<&'static str> {
    Some(match provider {
        "deepseek" => "DEEPSEEK_API_KEY",
        "groq" => "GROQ_API_KEY",
        "soniox" => "SONIOX_API_KEY",
        "openai_compatible" => "OPENAI_API_KEY",
        "claude" => "ANTHROPIC_API_KEY",
        "grok" => "XAI_API_KEY",
        "muse" => "MUSE_API_KEY",
        "glm" => "GLM_API_KEY",
        "selfhost" => "DISTILL_SELFHOST_API_KEY",
        video::voice::KEY_ID => "GEMINI_VOICE_API_KEY",
        _ => return None,
    })
}

/// The key of the Gemini voice and the variable that it comes from, or no variable when it is the saved one (AC-V36). The
/// variable of the voice alone comes first, then the saved key, then the general key of the computer. Only spaces: no value.
fn gemini_voice_key(variable: impl Fn(&str) -> Option<String>, saved: impl Fn() -> Option<String>) -> Option<(String, Option<&'static str>)> {
    let filled = |value: Option<String>| value.map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
    let from = |name: &'static str| filled(variable(name)).map(|value| (value, Some(name)));
    from("GEMINI_VOICE_API_KEY").or_else(|| filled(saved()).map(|value| (value, None))).or_else(|| from("GEMINI_API_KEY"))
}

fn gemini_voice_key_in_use() -> Option<(String, Option<&'static str>)> {
    gemini_voice_key(|name| std::env::var(name).ok(), || credentials::get(video::voice::KEY_ID))
}

fn credential_value(provider: &str) -> Option<String> {
    if provider == video::voice::KEY_ID {
        return gemini_voice_key_in_use().map(|(key, _)| key);
    }
    if let Some(name) = credential_env(provider) {
        if let Ok(value) = std::env::var(name) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    credentials::get(provider)
}

fn credential_status(provider: &str) -> Value {
    if provider == video::voice::KEY_ID {
        return match gemini_voice_key_in_use() {
            Some((_, Some(variable))) => json!({"configured": true, "source": "environment", "variable": variable}),
            key => json!({"configured": key.is_some(), "source": "credential_store"}),
        };
    }
    let environment = credential_env(provider)
        .and_then(|name| std::env::var(name).ok())
        .map(|value| !value.is_empty())
        .unwrap_or(false);
    let configured = credential_value(provider).is_some();
    json!({
        "configured": configured,
        "source": if environment { "environment" } else { "credential_store" },
    })
}

fn provider_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_' || *byte == b'-')
}

fn random_hex(bytes: usize) -> String {
    let mut random = vec![0u8; bytes];
    getrandom::getrandom(&mut random).expect("random");
    random.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn as_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(value) => Some(*value),
        Value::Number(number) => match number.as_f64() {
            Some(number) if number == 0.0 => Some(false),
            Some(number) if number == 1.0 => Some(true),
            _ => None,
        },
        Value::String(text) => match text.to_ascii_lowercase().as_str() {
            "0" | "false" | "no" | "off" => Some(false),
            "1" | "true" | "yes" | "on" => Some(true),
            _ => None,
        },
        _ => None,
    }
}

fn made_as(values: &Value) -> (String, String) {
    if values.get("output_format").and_then(Value::as_str).unwrap_or("page") != "lecture" {
        return ("page".into(), String::new());
    }
    let theme = values
        .get("slide_theme")
        .and_then(Value::as_str)
        .filter(|theme| !theme.is_empty())
        .unwrap_or("forest");
    ("lecture".into(), theme.to_string())
}

/// The price per picture of a connection (part B of local-sources-r2), in US dollars: a number from 0 to 1000. `None`
/// when the field is absent or `null` (no price); `Err` when it is anything else.
fn price_per_picture_field(value: Option<&Value>) -> Result<Option<f64>, ()> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number.as_f64().filter(|price| price.is_finite() && (0.0..=1000.0).contains(price)).map(Some).ok_or(()),
        Some(_) => Err(()),
    }
}

fn api_connection_value(value: &Value, parent: &str) -> Result<Map<String, Value>, Vec<String>> {
    let Some(object) = value.as_object() else {
        return Err(vec![parent.to_string()]);
    };
    let allowed = [
        "name",
        "endpoint",
        "model",
        "protocol",
        "json_mode",
        "token_parameter",
        "requires_key",
        "price_per_picture",
    ];
    let mut errors = Vec::new();
    let mut connection = Map::new();
    let name = match object.get("name") {
        None => "",
        Some(Value::String(text)) if text.chars().count() <= 120 => text.as_str(),
        _ => {
            errors.push(format!("{parent}.name"));
            ""
        }
    };
    connection.insert("name".into(), json!(name));
    let endpoint = match object.get("endpoint") {
        None => Some(String::new()),
        Some(Value::String(text)) if text.chars().count() <= 2000 => validate_endpoint(text),
        _ => None,
    };
    match endpoint {
        Some(endpoint) => {
            connection.insert("endpoint".into(), json!(endpoint));
        }
        None => {
            errors.push(format!("{parent}.endpoint"));
            connection.insert("endpoint".into(), json!(""));
        }
    }
    let model = match object.get("model") {
        None => "",
        Some(Value::String(text)) if text.chars().count() <= 100 => text.as_str(),
        _ => {
            errors.push(format!("{parent}.model"));
            ""
        }
    };
    connection.insert("model".into(), json!(model));
    let protocol = match object.get("protocol") {
        None => "openai",
        Some(Value::String(text)) if matches!(text.as_str(), "openai" | "anthropic" | "gemini") => text.as_str(),
        _ => {
            errors.push(format!("{parent}.protocol"));
            "openai"
        }
    };
    connection.insert("protocol".into(), json!(protocol));
    let json_mode = match object.get("json_mode") {
        None => true,
        Some(value) => match as_bool(value) {
            Some(value) => value,
            None => {
                errors.push(format!("{parent}.json_mode"));
                true
            }
        },
    };
    connection.insert("json_mode".into(), json!(json_mode));
    let token_parameter = match object.get("token_parameter") {
        None => "max_tokens",
        Some(Value::String(text))
            if text == "max_tokens" || text == "max_completion_tokens" =>
        {
            text.as_str()
        }
        _ => {
            errors.push(format!("{parent}.token_parameter"));
            "max_tokens"
        }
    };
    connection.insert("token_parameter".into(), json!(token_parameter));
    let requires_key = match object.get("requires_key") {
        None => true,
        Some(value) => match as_bool(value) {
            Some(value) => value,
            None => {
                errors.push(format!("{parent}.requires_key"));
                true
            }
        },
    };
    connection.insert("requires_key".into(), json!(requires_key));
    match price_per_picture_field(object.get("price_per_picture")) {
        Ok(Some(price)) => {
            connection.insert("price_per_picture".into(), json!(price));
        }
        Ok(None) => {}
        Err(()) => errors.push(format!("{parent}.price_per_picture")),
    }
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            errors.push(format!("{parent}.{key}"));
        }
    }
    if errors.is_empty() {
        Ok(connection)
    } else {
        Err(errors)
    }
}

/// The price of one million tokens that the owner configured for the picture model: for one provider and
/// one model, both numbers given. `{}` clears it. Anything else is refused.
fn picture_price_value(item: &Value) -> Option<Value> {
    let object = item.as_object()?;
    if object.is_empty() {
        return Some(json!({}));
    }
    if object.keys().any(|key| !["provider", "model", "input_per_million", "output_per_million"].contains(&key.as_str())) {
        return None;
    }
    let provider = object.get("provider").and_then(Value::as_str).filter(|text| provider_id(text))?;
    let model = object.get("model").and_then(Value::as_str).filter(|text| !text.is_empty() && text.chars().count() <= 100)?;
    let number = |key: &str| object.get(key).and_then(Value::as_f64).filter(|value| value.is_finite() && (0.0..=1_000_000.0).contains(value));
    Some(json!({
        "provider": provider, "model": model,
        "input_per_million": number("input_per_million")?, "output_per_million": number("output_per_million")?,
    }))
}

fn preferences_value(value: &Value) -> Result<Map<String, Value>, Response> {
    preference_fields(value, "body.preferences")
}

/// Pydantic's `Preferences` model: each field checked, unknown fields refused. `prefix` names the
/// place of the preferences in the request, as FastAPI reports it in `fields`.
fn preference_fields(value: &Value, prefix: &str) -> Result<Map<String, Value>, Response> {
    let Some(object) = value.as_object() else {
        return Err(invalid_body(prefix));
    };
    let themes: Vec<String> = look_assets()
        .get("looks")
        .and_then(Value::as_array)
        .map(|looks| {
            looks
                .iter()
                .filter_map(|look| look.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut fields: Vec<String> = Vec::new();
    let mut preferences = Map::new();
    let mut reserved = false;
    const PREF_KEYS: [&str; 32] = [
        "provider", "language", "output_language", "source_language", "knowledge_level",
        "learning_goal", "codex_model", "claude_code_model", "codex_reasoning", "claude_code_reasoning", "deepseek_model", "api_connections",
        "output_format", "slide_theme", "transcription_providers", "soniox_model", "groq_model",
        "local_whisper_model", "local_speech_model", "groq_free_only", "allow_paid_llm", "retain_audio",
        "picture_provider", "picture_price",
        "illustration_style", "illustration_provider", "voice_service", "document_type",
        "picture_model", "picture_effort", "illustration_model", "illustration_effort",
    ];
    for (key, item) in object {
        // The removed option "ask before sending pictures" and its record: an older library still returns them
        // and an older page may still post them, so they are accepted and ignored.
        if key == "picture_ask_before_send" || key == "picture_ask_given_for" {
            continue;
        }
        // Pydantic accepts null for every optional field; exclude_none then drops it.
        if item.is_null() && PREF_KEYS.contains(&key.as_str()) {
            continue;
        }
        let field = format!("{prefix}.{key}");
        match key.as_str() {
            "provider" => match item {
                Value::String(text) if provider_id(text) => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "language" | "output_language" => match item {
                Value::String(text) if text == "vi" || text == "en" => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "source_language" => match item {
                Value::String(text) if text.chars().count() <= 40 => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "knowledge_level" => match item {
                Value::String(text)
                    if ["beginner", "balanced", "advanced"].contains(&text.as_str()) =>
                {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "learning_goal" => match item {
                Value::String(text) if text.chars().count() <= 2000 => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "codex_model" | "claude_code_model" | "deepseek_model" | "picture_model" | "illustration_model" => match item {
                Value::String(text) if text.chars().count() <= 100 => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "codex_reasoning" | "claude_code_reasoning" | "picture_effort" | "illustration_effort" => match item {
                Value::String(text) if text.is_empty() || providers::REASONING_LEVELS.contains(&text.as_str()) => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "api_connections" => match item.as_object() {
                Some(connections) => {
                    let mut kept = Map::new();
                    for (name, connection) in connections {
                        if !provider_id(name) {
                            fields.push(format!("{field}.{name}"));
                            continue;
                        }
                        // A connection with the name of the voice key would send that key to its own address.
                        if ["codex", "claude_code", "deepseek", "groq", "soniox", video::voice::KEY_ID]
                            .contains(&name.as_str())
                        {
                            reserved = true;
                            continue;
                        }
                        match api_connection_value(connection, &format!("{field}.{name}")) {
                            Ok(connection) => {
                                kept.insert(name.clone(), Value::Object(connection));
                            }
                            Err(errors) => fields.extend(errors),
                        }
                    }
                    preferences.insert(key.clone(), Value::Object(kept));
                }
                None => fields.push(field),
            },
            "output_format" => match item {
                Value::String(text) if text == "page" || text == "lecture" => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "slide_theme" => match item {
                Value::String(text) if themes.contains(text) => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "transcription_providers" => match item.as_object() {
                Some(providers) => {
                    let mut kept = Map::new();
                    for (kind, provider) in providers {
                        let valid_kind = ["video", "meeting", "lecture"].contains(&kind.as_str());
                        let valid_provider = matches!(
                            provider.as_str(),
                            Some("soniox") | Some("groq") | Some("local")
                        );
                        if valid_kind && valid_provider {
                            kept.insert(kind.clone(), provider.clone());
                        } else {
                            fields.push(format!("{field}.{kind}"));
                        }
                    }
                    preferences.insert(key.clone(), Value::Object(kept));
                }
                None => fields.push(field),
            },
            "soniox_model" => match item {
                Value::String(text)
                    if text
                        .strip_prefix("stt-async-")
                        .map_or(false, |rest| {
                            (1..=40).contains(&rest.chars().count())
                                && rest.chars().all(|c| {
                                    c.is_ascii_lowercase()
                                        || c.is_ascii_digit()
                                        || c == '.'
                                        || c == '-'
                                })
                        }) =>
                {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "groq_model" => match item {
                Value::String(text)
                    if text == "whisper-large-v3" || text == "whisper-large-v3-turbo" =>
                {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "local_whisper_model" => match item {
                Value::String(text) if text == "large-v3-turbo" || text == "small" => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "local_speech_model" => match item {
                Value::String(text) if audio::local_model(text).is_some() => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            // Task F3: the picture model provider ("off" or an id), the question before the first paid
            // picture call, and the price the owner configured for it.
            "picture_provider" => match item {
                Value::String(text) if text == "off" || provider_id(text) => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "picture_price" => match picture_price_value(item) {
                Some(price) => {
                    preferences.insert(key.clone(), price);
                }
                None => fields.push(field),
            },
            // Task I2: the style of the pictures that the illustration tool makes ("illustration" or
            // "realistic"; the second is refused later while no image service exists) and the provider that
            // makes them ("off" or an id).
            "illustration_style" => match item {
                Value::String(text) if pictures::Style::parse(text).is_some() => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            "illustration_provider" => match item {
                Value::String(text) if text == "off" || provider_id(text) => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            // The kind of a document (change paper-profile, 4e); "auto" lets the app find it.
            "document_type" => match item.as_str() {
                Some(kind) if kind == "auto" || kind != "none" && document_digest::PROFILES.contains(&kind) => {
                    preferences.insert(key.clone(), item.clone());
                }
                _ => fields.push(field),
            },
            // The voice service of the summary videos (change summary-video, AC-V35).
            "voice_service" => match item.as_str().and_then(video::voice::Service::from_id) {
                Some(_) => {
                    preferences.insert(key.clone(), item.clone());
                }
                None => fields.push(field),
            },
            "groq_free_only" | "allow_paid_llm" | "retain_audio" => match as_bool(item) {
                Some(value) => {
                    preferences.insert(key.clone(), Value::Bool(value));
                }
                None => fields.push(field),
            },
            _ => fields.push(field),
        }
    }
    if reserved {
        fields.push(format!("{prefix}.api_connections"));
    }
    if !fields.is_empty() {
        return Err(invalid_fields(&fields));
    }
    Ok(preferences)
}

async fn resolve_preferences(
    state: &AppState,
    values: Map<String, Value>,
    paid_usage_approved: bool,
) -> Result<Map<String, Value>, Response> {
    let defaults = load_settings(state.pool().as_ref()).await;
    let allow_paid = defaults
        .get("allow_paid_llm")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let has_language = values.contains_key("language");
    let output_language = values.get("output_language").cloned();
    let mut merged = defaults;
    for (key, value) in values {
        merged.insert(key, value);
    }
    // The voice service of a video stands beside the preferences of a job (`video::routes::choose`), never in them.
    merged.remove("voice_service");
    if !has_language {
        if let Some(language) = output_language {
            merged.insert("language".into(), language);
        }
    }
    let language = merged.get("language").cloned().unwrap_or(json!("vi"));
    merged.insert("output_language".into(), language);
    let provider = merged
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("codex")
        .to_string();
    let known = BUILT_IN_PROVIDERS.contains(&provider.as_str())
        || merged
            .get("api_connections")
            .and_then(Value::as_object)
            .map_or(false, |connections| connections.contains_key(&provider));
    if !known {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({"detail": "This connection is unavailable. Add it in Provider access or select another connection."})),
        )
            .into_response());
    }
    let model = selected_model(&merged, &provider);
    merged.insert("model".into(), json!(model));
    if !SUBSCRIPTION_PROVIDERS.contains(&provider.as_str()) && !(paid_usage_approved || allow_paid) {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({"detail": "Approve API use for this page before continuing. Hosted providers may charge."})),
        )
            .into_response());
    }
    merged.insert(
        "paid_usage_approved".into(),
        json!(paid_usage_approved || allow_paid),
    );
    Ok(merged)
}

pub(crate) fn parse_youtube_id(value: &str) -> Result<String, &'static str> {
    const INVALID: &str = "Enter a valid YouTube video link.";
    const INVALID_PATH: &str = "Enter a YouTube watch, short, or shared video link.";
    let value = value.trim();
    if value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Ok(value.to_string());
    }
    let text = if value.contains("://") {
        value.to_string()
    } else {
        format!("https://{value}")
    };
    let Some((scheme, rest)) = text.split_once("://") else {
        return Err(INVALID);
    };
    if scheme != "http" && scheme != "https" {
        return Err(INVALID);
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(INVALID);
    }
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some(end) = rest.find(']') else {
            return Err(INVALID);
        };
        let after = &rest[end + 1..];
        let port = match after.strip_prefix(':') {
            Some(port) => Some(port),
            None if after.is_empty() => None,
            None => return Err(INVALID),
        };
        (rest[..end].to_string(), port)
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host.to_string(), Some(port)),
            None => (authority.to_string(), None),
        }
    };
    if let Some(port) = port {
        if !port.is_empty() && port != "80" && port != "443" {
            return Err(INVALID);
        }
    }
    let host = host.to_ascii_lowercase();
    let after_authority = rest[authority.len()..].to_string();
    let path = after_authority
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    let query = after_authority
        .split_once('?')
        .map(|(_, query)| query.split('#').next().unwrap_or_default())
        .unwrap_or_default();
    let candidate = if host == "youtu.be" {
        path.trim_matches('/').to_string()
    } else if [
        "youtube.com",
        "www.youtube.com",
        "m.youtube.com",
        "music.youtube.com",
    ]
    .contains(&host.as_str())
    {
        if path == "/watch" {
            query
                .split('&')
                .find_map(|pair| {
                    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                    (key == "v").then(|| percent_decode(value))
                })
                .unwrap_or_default()
        } else {
            let trimmed = path.strip_prefix('/').unwrap_or(path);
            let parts: Vec<&str> = trimmed.split('/').collect();
            match parts.as_slice() {
                [kind, id] if ["shorts", "embed", "live"].contains(kind) => id.to_string(),
                [kind, id, ""] if ["shorts", "embed", "live"].contains(kind) => id.to_string(),
                _ => String::new(),
            }
        }
    } else {
        String::new()
    };
    if candidate.len() == 11
        && candidate
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        Ok(candidate)
    } else {
        Err(INVALID_PATH)
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
                match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        index += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

async fn find_existing(pool: &SqlitePool, video_id: &str) -> Result<Vec<Value>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT g.* FROM generations g JOIN jobs j ON j.id=g.job_id WHERE json_extract(j.input,'$.video_id')=? ORDER BY g.created_at DESC",
    )
    .bind(video_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| row_value(row, &["metadata"], &[], &[]))
        .collect())
}

/// Change join-files: the header `x-distill-join` of an import request names the group of files for one page. The job made
/// while the request is served (in `create_job_row`) carries it.
async fn join_header(request: Request, next: Next) -> Response {
    let member = request.headers().get("x-distill-join").and_then(|value| value.to_str().ok()).and_then(join::Membership::from_header);
    join::REQUEST.scope(std::cell::RefCell::new(member), next.run(request)).await
}

async fn create_job_row(pool: &SqlitePool, input: &Value, state: &str) -> Result<String, sqlx::Error> {
    let id = random_hex(16);
    // Change join-files: a file that belongs to a group of files for one page says so in its job.
    let mut joined;
    let input = match join::current() {
        Some(member) if input.is_object() => {
            joined = input.clone();
            joined["join"] = member.value();
            &joined
        }
        _ => input,
    };
    let raw = serde_json::to_string(input).unwrap_or_else(|_| "{}".into());
    let stamp = utcnow();
    sqlx::query("INSERT INTO jobs(id,state,input,created_at,updated_at) VALUES(?,?,?,?,?)")
        .bind(&id)
        .bind(state)
        .bind(raw)
        .bind(&stamp)
        .bind(&stamp)
        .execute(pool)
        .await?;
    Ok(id)
}

async fn load_checkpoint_value(pool: &SqlitePool, job_id: &str, name: &str) -> Option<Value> {
    let row = sqlx::query("SELECT value FROM checkpoints WHERE job_id=? AND name=?")
        .bind(job_id)
        .bind(name)
        .fetch_optional(pool)
        .await
        .ok()??;
    let raw: String = row.try_get("value").unwrap_or_default();
    serde_json::from_str(&raw).ok()
}

async fn copy_named_checkpoint(pool: &SqlitePool, from_job: &str, to_job: &str, name: &str) {
    let _ = sqlx::query(
        "INSERT INTO checkpoints SELECT ?,name,value,updated_at FROM checkpoints WHERE job_id=? AND name=? ON CONFLICT(job_id,name) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
    )
    .bind(to_job)
    .bind(from_job)
    .bind(name)
    .execute(pool)
    .await;
}

async fn copy_checkpoint_rows(pool: &SqlitePool, from_job: &str, to_job: &str) {
    let _ = sqlx::query(
        "INSERT INTO checkpoints SELECT ?,name,value,updated_at FROM checkpoints WHERE job_id=? ON CONFLICT(job_id,name) DO NOTHING",
    )
    .bind(to_job)
    .bind(from_job)
    .execute(pool)
    .await;
}

fn write_job_json(storage: &Path, job_id: &str, name: &str, value: &Value) {
    if let Some(folder) = artifact_dir(storage, job_id) {
        if std::fs::create_dir_all(&folder).is_ok() {
            let raw = serde_json::to_string(value).unwrap_or_else(|_| "{}".into());
            let _ = std::fs::write(folder.join(name), raw);
        }
    }
}

/// The job among the earlier jobs for this video whose finished `screen_step` record holds readings of these
/// captions. A refusal or a failure is never handed on: only a record with readings is.
async fn screen_readings_donor(pool: &SqlitePool, existing: &[Value], video_id: &str, source: &Value) -> Option<String> {
    let hash = screen_job::caption_hash(source);
    for generation in existing {
        let Some(job) = generation.get("job_id").and_then(Value::as_str) else { continue };
        let record = load_checkpoint_value(pool, job, screen_job::CHECKPOINT).await.as_ref().and_then(screen_job::Record::from_value);
        if record.is_some_and(|record| record.done && !record.snippets.is_empty() && record.is_for(video_id, &hash)) {
            return Some(job.to_string());
        }
    }
    None
}

async fn new_job(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let Some(object) = body.as_object() else {
        return invalid_body("body");
    };
    let allowed = ["url", "preferences", "paid_usage_approved", "regenerate", "video"];
    let mut fields: Vec<String> = Vec::new();
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            fields.push(format!("body.{key}"));
        }
    }
    let url = match object.get("url") {
        Some(Value::String(value)) if !value.is_empty() && value.chars().count() <= 2000 => {
            value.clone()
        }
        _ => {
            fields.push("body.url".into());
            String::new()
        }
    };
    let preferences = match object.get("preferences") {
        None => Map::new(),
        Some(value) => match preferences_value(value) {
            Ok(preferences) => preferences,
            Err(response) => return response,
        },
    };
    let paid_usage_approved = match object.get("paid_usage_approved") {
        None => false,
        Some(value) => match as_bool(value) {
            Some(value) => value,
            None => {
                fields.push("body.paid_usage_approved".into());
                false
            }
        },
    };
    let regenerate = match object.get("regenerate") {
        None => false,
        Some(value) => match as_bool(value) {
            Some(value) => value,
            None => {
                fields.push("body.regenerate".into());
                false
            }
        },
    };
    if !fields.is_empty() {
        return invalid_fields(&fields);
    }
    let summary_video = match video::routes::read_choice(object.get("video"), "body.video") {
        Ok(choice) => choice,
        Err(response) => return response,
    };
    let video_id = match parse_youtube_id(&url) {
        Ok(video_id) => video_id,
        Err(message) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({"detail": message})),
            )
                .into_response()
        }
    };
    let existing = match find_existing(pool, &video_id).await {
        Ok(existing) => existing,
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    if !existing.is_empty() && !regenerate {
        return (
            StatusCode::CREATED,
            Json(json!({"existing": existing, "job": null})),
        )
            .into_response();
    }
    let selected = match resolve_preferences(&state, preferences, paid_usage_approved).await {
        Ok(selected) => selected,
        Err(response) => return response,
    };
    let mut input = Map::new();
    input.insert("kind".into(), json!("youtube"));
    input.insert("video_id".into(), json!(video_id));
    input.insert("url".into(), json!(format!("https://www.youtube.com/watch?v={video_id}")));
    input.insert("preferences".into(), Value::Object(selected.clone()));
    if let Err(response) = video::routes::choose(&state, &mut input, summary_video, paid_usage_approved).await {
        return response;
    }
    let job_id = match create_job_row(pool, &Value::Object(input), "awaiting_approval").await {
        Ok(job_id) => job_id,
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    if let Some(first) = existing.first() {
        let donor_job = first
            .get("job_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if let Some(source) = load_checkpoint_value(pool, &donor_job, "source").await {
            let source_language = selected
                .get("source_language")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let language = source
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if source_language.is_empty() || language.to_lowercase() == source_language.to_lowercase()
            {
                copy_named_checkpoint(pool, &donor_job, &job_id, "source").await;
                write_job_json(&state.storage(), &job_id, "source.json", &source);
                // Readings of the screen that an earlier job of this library already paid for belong to the
                // video: the new job uses them too (same video, same captions), whatever else it copies.
                if let Some(earlier) = screen_readings_donor(pool, &existing, &video_id, &source).await {
                    copy_named_checkpoint(pool, &earlier, &job_id, screen_job::CHECKPOINT).await;
                }
                let wanted = made_as(&Value::Object(selected.clone()));
                let present = existing.iter().any(|generation| {
                    made_as(generation.get("metadata").unwrap_or(&Value::Null)) == wanted
                });
                if !present {
                    let format = selected
                        .get("output_format")
                        .and_then(Value::as_str)
                        .unwrap_or("page");
                    let donor = existing
                        .iter()
                        .find(|generation| {
                            generation
                                .get("metadata")
                                .and_then(|metadata| metadata.get("output_format"))
                                .and_then(Value::as_str)
                                .unwrap_or("page")
                                == format
                        })
                        .unwrap_or(first);
                    if let Some(donor) = donor.get("job_id").and_then(Value::as_str) {
                        copy_checkpoint_rows(pool, donor, &job_id).await;
                    }
                }
            }
        }
    }
    let _ = sqlx::query(
        "UPDATE jobs SET state='queued', updated_at=? WHERE id=?",
    )
    .bind(utcnow())
    .bind(&job_id)
    .execute(pool)
    .await;
    match job_row(pool, &job_id).await {
        Ok(Some(job)) => (
            StatusCode::CREATED,
            Json(json!({"job": job, "existing": []})),
        )
            .into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

const IMPORT_LIMIT: usize = 20 * 1024 * 1024;
const AUDIO_LIMIT: u64 = 1024 * 1024 * 1024;

/// The refusal of a file that is not audio or video, naming the accepted kinds from the format list.
fn unsupported_audio_message() -> String {
    format!("Choose an audio or video file: {}.", formats::accepted_text(formats::AUDIO))
}

/// What the check at import learned goes with the job: the audio tracks, the track chosen first (the file's
/// default, otherwise the first) and, on the approval card, the duration.
fn add_media_facts(input: &mut Map<String, Value>, approval: &mut Value, media: &audio::MediaInfo) {
    input.insert("audio_tracks".into(), Value::Array(media.tracks.iter().map(audio::AudioTrack::value).collect()));
    input.insert("audio_track".into(), json!(media.preferred()));
    if let Some(object) = approval.as_object_mut() {
        object.insert("duration".into(), json!(media.duration));
    }
}

/// The track chosen on the approval card: absent keeps the saved choice; otherwise one of the file's tracks.
fn chosen_track(input: &Value, body: &Value) -> Result<Option<u64>, Response> {
    match body.get("audio_track") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let count = input.get("audio_tracks").and_then(Value::as_array).map_or(0, Vec::len) as u64;
            match value.as_u64() {
                Some(track) if track < count => Ok(Some(track)),
                _ => Err(invalid_body("body.audio_track")),
            }
        }
    }
}

/// The answer to a file that the check at import refuses: the file's fault is 422, a missing tool 503.
fn probe_refusal(error: &audio::AudioError) -> Response {
    let status = match error.code.as_str() {
        "no_audio_track" | "audio_duration_limit" | "audio_failed" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    };
    detail_error(status, &error.message)
}

/// The picker and the handle routes answer in the Distill window only (the engine runs under the desktop shell),
/// or in a test build with its switch on. An ordinary browser keeps the upload of today.
fn local_routes_open(state: &AppState) -> bool {
    #[cfg(feature = "test-fixtures")]
    if test_hooks::enabled() {
        return true;
    }
    state.local_files.desktop()
}

fn desktop_only() -> Response {
    detail_error(StatusCode::CONFLICT, local_files::DESKTOP_ONLY)
}

fn ended_handle() -> Response {
    detail_error(StatusCode::NOT_FOUND, local_files::ENDED)
}

/// `POST /api/local-files/{id}`: the name, size and kind of a chosen file (never its path). After a drop the
/// page asks with the id that the shell gave it; the page may ask before the engine has read the pipe line, so
/// it retries a 404 for a short time.
async fn local_file_info(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    if !local_routes_open(&state) {
        return desktop_only();
    }
    match state.local_files.get(&id) {
        Some(chosen) => Json(chosen.value(&id)).into_response(),
        None => ended_handle(),
    }
}

/// `POST /api/local-files/pick`: the engine opens the Windows file picker itself, with the filter of the format
/// list, one picker at a time. The page gets a handle, or `{"cancelled": true}`.
async fn pick_local_file(State(state): State<AppState>) -> Response {
    if !local_routes_open(&state) {
        return desktop_only();
    }
    if !state.local_files.start_picking() {
        return detail_error(StatusCode::CONFLICT, "A file picker is already open.");
    }
    let picked = match local_files::take_test_pick() {
        Some(answer) => Ok(answer.map(|path| vec![path])),
        None => {
            let extensions: Vec<String> = formats::all().iter().map(|format| format.ext.trim_start_matches('.').to_string()).collect();
            tokio::task::spawn_blocking(move || {
                rfd::FileDialog::new()
                    .set_title("Choose an audio, video, transcript or document file")
                    .add_filter("Audio, video, transcripts and documents", &extensions)
                    .pick_files()
            })
            .await
        }
    };
    state.local_files.end_picking();
    match picked {
        Ok(Some(paths)) => {
            // One file keeps the old answer; several answer `{"files": [...]}`, each with its own handle.
            let mut values = Vec::new();
            let mut first_error = None;
            for path in paths {
                match local_files::Chosen::of(path) {
                    Ok(chosen) => {
                        let id = local_files::new_id();
                        let value = chosen.value(&id);
                        state.local_files.keep(&id, chosen);
                        values.push(value);
                    }
                    Err(message) => {
                        first_error.get_or_insert(message);
                    }
                }
            }
            if values.is_empty() {
                match first_error {
                    Some(message) => detail_error(StatusCode::UNPROCESSABLE_ENTITY, message),
                    None => Json(json!({"cancelled": true})).into_response(),
                }
            } else if values.len() == 1 {
                Json(values.remove(0)).into_response()
            } else {
                Json(json!({"files": values})).into_response()
            }
        }
        Ok(None) => Json(json!({"cancelled": true})).into_response(),
        Err(_) => detail_error(StatusCode::CONFLICT, "The file picker did not finish. Try again."),
    }
}

const LOCAL_IMPORT_FIELDS: [&str; 8] = ["handle", "title", "recording_type", "preferences", "paid_usage_approved", "url", "language", "video"];

/// `POST /api/local-import`: makes the job of a chosen file, by its handle. The body names no path: a field that
/// is not one of `LOCAL_IMPORT_FIELDS` is refused, and `handle` is only looked up among the kept handles.
async fn local_import(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if !local_routes_open(&state) {
        return desktop_only();
    }
    let Some(object) = body.as_object() else {
        return invalid_body("body");
    };
    let unknown: Vec<String> = object.keys().filter(|key| !LOCAL_IMPORT_FIELDS.contains(&key.as_str())).map(|key| format!("body.{key}")).collect();
    if !unknown.is_empty() {
        return invalid_fields(&unknown);
    }
    let Some(id) = object.get("handle").and_then(Value::as_str) else {
        return invalid_body("body.handle");
    };
    let summary_video = match video::routes::read_choice(object.get("video"), "body.video") {
        Ok(choice) => choice,
        Err(response) => return response,
    };
    // The form of an import takes the choice as text; it is what was read above.
    let video_json = summary_video.as_ref().map(|_| object["video"].to_string()).unwrap_or_default();
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let Some(chosen) = state.local_files.take(id) else {
        return ended_handle();
    };
    let text = |key: &str| object.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let paid_usage_approved = match object.get("paid_usage_approved") {
        None | Some(Value::Null) => false,
        Some(value) => match as_bool(value) {
            Some(value) => value,
            None => {
                state.local_files.put_back(id, chosen);
                return invalid_body("body.paid_usage_approved");
            }
        },
    };
    let preference_json = object.get("preferences").cloned().unwrap_or_else(|| json!({})).to_string();
    let route = chosen.format.map(|format| format.route.as_str());
    let answer = match route {
        Some(formats::AUDIO) => local_audio_job(&state, pool, &chosen, &text("title"), &text("recording_type"), &preference_json, paid_usage_approved, summary_video).await,
        Some(formats::TRANSCRIPT) => {
            if chosen.size > IMPORT_LIMIT as u64 {
                return detail_error(StatusCode::PAYLOAD_TOO_LARGE, "This transcript is too large. The limit is 20 MB.");
            }
            match std::fs::read(&chosen.path) {
                Ok(data) if data.is_empty() => Err(detail_error(StatusCode::UNPROCESSABLE_ENTITY, "This file is empty.")),
                Ok(data) if data.len() > IMPORT_LIMIT => {
                    Err(detail_error(StatusCode::PAYLOAD_TOO_LARGE, "This transcript is too large. The limit is 20 MB."))
                }
                Ok(data) => {
                    let mut fields = Map::new();
                    for key in ["title", "url", "language"] {
                        if object.contains_key(key) {
                            fields.insert(key.into(), json!(text(key)));
                        }
                    }
                    fields.insert("preference_json".into(), json!(preference_json));
                    fields.insert("paid_usage_approved".into(), json!(paid_usage_approved.to_string()));
                    fields.insert("video_json".into(), json!(video_json));
                    Ok(transcript_job(&state, pool, &fields, &chosen.name, &data).await)
                }
                Err(_) => Err(detail_error(StatusCode::CONFLICT, local_files::CHANGED)),
            }
        }
        Some(formats::DOCUMENT) => {
            // The same check as before the one full read of a video: the file is as it was when it was chosen.
            if local_files::unchanged(&local_files::record(&chosen)).is_err() {
                Err(detail_error(StatusCode::CONFLICT, local_files::CHANGED))
            } else {
                let mut fields = Map::new();
                for key in ["title", "language"] {
                    if object.contains_key(key) {
                        fields.insert(key.into(), json!(text(key)));
                    }
                }
                fields.insert("preference_json".into(), json!(preference_json));
                fields.insert("paid_usage_approved".into(), json!(paid_usage_approved.to_string()));
                fields.insert("video_json".into(), json!(video_json));
                document_job(&state, pool, &fields, &chosen.name, DocumentInput::Path(chosen.clone())).await
            }
        }
        _ if formats::refusal_of(&chosen.name).is_some() => {
            Err(detail_error(StatusCode::UNPROCESSABLE_ENTITY, formats::refusal_of(&chosen.name).unwrap_or_default()))
        }
        _ => Err(detail_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!(
                "This kind of file is not supported. Choose one of these: {}, {}, {}.",
                formats::accepted_text(formats::AUDIO).replace(" or ", ", "),
                formats::accepted_text(formats::TRANSCRIPT).replace(" or ", ", "),
                formats::accepted_text(formats::DOCUMENT)
            ),
        )),
    };
    match answer {
        // A job was made: the handle is used. A refusal of the form (not of the file) keeps the handle, so the
        // person can fix the form and send again.
        Ok(response) => {
            if response.status() != StatusCode::CREATED {
                state.local_files.put_back(id, chosen);
            }
            response
        }
        // A refusal of the file itself: the handle ends; the person chooses again.
        Err(response) => response,
    }
}

/// An audio or video file read in place: checked by FFprobe where it is, identified by its fingerprint, and
/// recorded in the job folder (`local-source.json`) for the change check and the one full read. Nothing of the
/// file is copied. `Err` is a refusal of the file.
#[allow(clippy::too_many_arguments)]
async fn local_audio_job(
    state: &AppState,
    pool: &SqlitePool,
    chosen: &local_files::Chosen,
    title: &str,
    recording_type: &str,
    preference_json: &str,
    paid_usage_approved: bool,
    summary_video: Option<video::routes::Choice>,
) -> Result<Response, Response> {
    let recording_type = if recording_type.is_empty() { "meeting" } else { recording_type };
    if recording_type != "meeting" && recording_type != "lecture" {
        return Ok(detail_error(StatusCode::UNPROCESSABLE_ENTITY, "Choose whether this recording is a meeting or a lecture."));
    }
    let values = match import_preferences(preference_json) {
        Ok(values) => values,
        Err(response) => return Ok(response),
    };
    let selected = match resolve_preferences(state, values, paid_usage_approved).await {
        Ok(selected) => selected,
        Err(response) => return Ok(response),
    };
    if local_files::unchanged(&local_files::record(chosen)).is_err() {
        return Err(detail_error(StatusCode::CONFLICT, local_files::CHANGED));
    }
    let media = audio::probe_media(&chosen.path).await.map_err(|error| probe_refusal(&error))?;
    let path = chosen.path.clone();
    let size = chosen.size;
    let fingerprint = tokio::task::spawn_blocking(move || local_files::fingerprint(&path, size))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| detail_error(StatusCode::CONFLICT, local_files::CHANGED))?;
    let source_id = format!("import:{fingerprint}");
    let mut input = Map::new();
    input.insert("kind".into(), json!("audio_import"));
    input.insert("title".into(), json!(import_title(title, &chosen.name)));
    input.insert("recording_type".into(), json!(recording_type));
    input.insert("preferences".into(), Value::Object(selected.clone()));
    if let Err(response) = video::routes::choose(state, &mut input, summary_video, paid_usage_approved).await {
        return Ok(response);
    }
    input.insert("audio_source".into(), json!(source_id));
    input.insert(
        "local_source".into(),
        json!({"name": chosen.name, "size": chosen.size, "kind": chosen.format.map(|format| format.kind.as_str())}),
    );
    let job_id = create_job_row(pool, &Value::Object(input.clone()), "awaiting_approval")
        .await
        .map_err(|_| missing(StatusCode::SERVICE_UNAVAILABLE))?;
    let folder = artifact_dir(&state.storage(), &job_id).ok_or_else(|| missing(StatusCode::SERVICE_UNAVAILABLE))?;
    let saved = std::fs::create_dir_all(&folder).is_ok()
        && std::fs::write(folder.join(local_files::RECORD_FILE), local_files::record(chosen).to_string()).is_ok();
    if !saved {
        let _ = sqlx::query("UPDATE jobs SET state='cancelled', cancel_requested=1, updated_at=? WHERE id=?")
            .bind(utcnow())
            .bind(&job_id)
            .execute(pool)
            .await;
        return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
    }
    Ok(finish_audio_job(
        pool,
        &job_id,
        input,
        &selected,
        &source_id,
        recording_type,
        Some(&media),
        "The file stays where it is on this computer; it is read once, after you approve.",
    )
    .await)
}

/// `GET /api/formats`: the one list of local file kinds, for the drop zone and the page's file field.
async fn read_formats() -> Response {
    Json(formats::document().clone()).into_response()
}

fn utcnow() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, false)
}

fn hash_text(text: &str) -> String {
    use sha2::Digest as _;

    let mut hasher = sha2::Sha256::new();
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn server_error() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "Internal Server Error",
    )
        .into_response()
}

fn detail_error(status: StatusCode, detail: &str) -> Response {
    (status, Json(json!({"detail": detail}))).into_response()
}

fn parse_body_error() -> Response {
    detail_error(StatusCode::BAD_REQUEST, "There was an error parsing the body")
}

pub(crate) fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("http client")
}

struct UploadForm(Multipart);

impl axum::extract::FromRequest<AppState> for UploadForm {
    type Rejection = Response;

    async fn from_request(request: Request, state: &AppState) -> Result<Self, Self::Rejection> {
        let multipart = request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map_or(false, |value| {
                value.to_ascii_lowercase().starts_with("multipart/form-data")
            });
        match Multipart::from_request(request, state).await {
            Ok(value) => Ok(UploadForm(value)),
            // FastAPI reports a non-multipart form as a missing file field.
            Err(_) if !multipart => Err(invalid_body("body.file")),
            Err(_) => Err(parse_body_error()),
        }
    }
}

fn form_text(fields: &Map<String, Value>, key: &str, default: &str) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_string()
}

fn form_bool(fields: &Map<String, Value>, key: &str) -> Result<bool, Response> {
    match fields.get(key) {
        None => Ok(false),
        Some(value) => as_bool(value).ok_or_else(|| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({"detail": "Check the form values and try again.", "fields": [format!("body.{key}")]})),
            )
                .into_response()
        }),
    }
}

async fn read_transcript_form(mut multipart: Multipart) -> Result<(Map<String, Value>, String, Vec<u8>), Response> {
    let mut fields = Map::new();
    let mut filename = None;
    let mut data = None;
    loop {
        let next = multipart.next_field().await;
        let field = match next {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(_) => return Err(parse_body_error()),
        };
        let name = field.name().unwrap_or_default().to_string();
        if name == "file" {
            let file_name = field.file_name().unwrap_or("transcript.txt").to_string();
            let mut field = field;
            let mut bytes = Vec::new();
            loop {
                match field.chunk().await {
                    Ok(Some(chunk)) => {
                        bytes.extend_from_slice(&chunk);
                        if bytes.len() > IMPORT_LIMIT {
                            return Err(detail_error(
                                StatusCode::PAYLOAD_TOO_LARGE,
                                "This transcript is too large. The limit is 20 MB.",
                            ));
                        }
                    }
                    Ok(None) => break,
                    Err(_) => return Err(parse_body_error()),
                }
            }
            filename = Some(file_name);
            data = Some(bytes);
        } else {
            match field.text().await {
                Ok(text) => {
                    fields.insert(name, Value::String(text));
                }
                Err(_) => return Err(parse_body_error()),
            }
        }
    }
    let Some(data) = data else {
        return Err(invalid_body("body.file"));
    };
    if data.is_empty() {
        return Err(detail_error(StatusCode::UNPROCESSABLE_ENTITY, "This file is empty."));
    }
    Ok((fields, filename.unwrap_or_else(|| "transcript.txt".into()), data))
}

struct AudioUpload {
    fields: Map<String, Value>,
    filename: String,
    temporary: PathBuf,
    size: u64,
    digest: String,
    oversize: bool,
}

async fn read_audio_form(mut multipart: Multipart) -> Result<AudioUpload, Response> {
    use sha2::Digest as _;
    use std::io::Write as _;

    let mut fields = Map::new();
    let mut filename = None;
    let mut temporary = None;
    let mut size = 0u64;
    let mut digest = String::new();
    let mut oversize = false;
    loop {
        let next = multipart.next_field().await;
        let field = match next {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(_) => return Err(parse_body_error()),
        };
        let name = field.name().unwrap_or_default().to_string();
        if name == "file" {
            let file_name = field.file_name().unwrap_or("").to_string();
            let path = std::env::temp_dir().join(format!("distill-upload-{}", random_hex(8)));
            let mut file = match std::fs::File::create(&path) {
                Ok(file) => file,
                Err(_) => return Err(missing(StatusCode::SERVICE_UNAVAILABLE)),
            };
            let mut hasher = sha2::Sha256::new();
            let mut field = field;
            loop {
                match field.chunk().await {
                    Ok(Some(chunk)) => {
                        size += chunk.len() as u64;
                        hasher.update(&chunk);
                        if size > AUDIO_LIMIT {
                            oversize = true;
                        } else if file.write_all(&chunk).is_err() {
                            let _ = std::fs::remove_file(&path);
                            return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
                        }
                    }
                    Ok(None) => break,
                    Err(_) => {
                        let _ = std::fs::remove_file(&path);
                        return Err(parse_body_error());
                    }
                }
            }
            if let Err(error) = file.flush() {
                let _ = std::fs::remove_file(&path);
                let _ = error;
                return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
            }
            digest = hasher
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            filename = Some(file_name);
            temporary = Some(path);
        } else {
            match field.text().await {
                Ok(text) => {
                    fields.insert(name, Value::String(text));
                }
                Err(_) => return Err(parse_body_error()),
            }
        }
    }
    let Some(temporary) = temporary else {
        return Err(invalid_body("body.file"));
    };
    Ok(AudioUpload {
        fields,
        filename: filename.unwrap_or_default(),
        temporary,
        size,
        digest,
        oversize,
    })
}

fn file_stem(filename: &str) -> String {
    Path::new(filename)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_string()
}

fn import_title(title: &str, filename: &str) -> String {
    let trimmed: String = title.trim().chars().take(500).collect();
    if trimmed.is_empty() {
        file_stem(filename)
    } else {
        trimmed
    }
}

/// The title of a piece made from a document (change `paper-profile`, R3): the one that the person typed, else the title of
/// the document itself, else the name of the file.
fn document_title(fields: &Map<String, Value>, named: Option<&str>, paragraphs: &[sections::Paragraph], filename: &str) -> String {
    let typed = form_text(fields, "title", "");
    let own = if typed.trim().is_empty() { sections::title_of_document(named, paragraphs, filename) } else { None };
    import_title(own.as_deref().unwrap_or(&typed), filename)
}

fn import_preferences(text: &str) -> Result<Map<String, Value>, Response> {
    let value: Value = serde_json::from_str(text).map_err(|_| {
        detail_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Check the import preferences.",
        )
    })?;
    preferences_value(&value).map_err(|_| {
        detail_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Check the import preferences.",
        )
    })
}

fn as_float(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        Value::String(text) => text.trim().parse::<f64>().ok().filter(|value| value.is_finite()),
        _ => None,
    }
}

fn snippet_float(row: &Map<String, Value>, key: &str) -> Result<Option<f64>, ()> {
    match row.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match as_float(value) {
            Some(number) if number >= 0.0 => Ok(Some(number)),
            _ => Err(()),
        },
    }
}

fn import_snippet(
    id: &str,
    text: &str,
    start: Option<f64>,
    end: Option<f64>,
    duration: Option<f64>,
    timing_basis: &str,
    speaker: Option<&str>,
) -> Result<Value, ()> {
    let id = id.trim();
    let text = text.trim();
    if id.is_empty() || text.is_empty() || !["caption", "speech", "unknown"].contains(&timing_basis) {
        return Err(());
    }
    if start.is_none() && (end.is_some() || duration.is_some()) {
        return Err(());
    }
    let mut end = end;
    if start.is_some() && end.is_none() {
        if let Some(duration) = duration {
            end = Some(start.unwrap_or_default() + duration);
        }
    }
    if let (Some(start), Some(end)) = (start, end) {
        if end < start {
            return Err(());
        }
    }
    for number in [start, end, duration].into_iter().flatten() {
        if !number.is_finite() || number < 0.0 {
            return Err(());
        }
    }
    let mut snippet = Map::new();
    snippet.insert("id".into(), json!(id));
    snippet.insert("text".into(), json!(text));
    snippet.insert("start".into(), start.map_or(Value::Null, Value::from));
    snippet.insert("end".into(), end.map_or(Value::Null, Value::from));
    snippet.insert("duration".into(), duration.map_or(Value::Null, Value::from));
    snippet.insert("timing_basis".into(), json!(timing_basis));
    snippet.insert(
        "speaker".into(),
        speaker.map_or(Value::Null, |value| json!(value.trim())),
    );
    Ok(Value::Object(snippet))
}

fn python_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

fn content_hash(snippets: &[Value]) -> String {
    use sha2::Digest as _;

    let mut payload = String::from("[");
    for (index, snippet) in snippets.iter().enumerate() {
        if index > 0 {
            payload.push_str(", ");
        }
        payload.push_str("{\"end\": ");
        payload.push_str(&python_json(snippet.get("end").unwrap_or(&Value::Null)));
        payload.push_str(", \"id\": ");
        payload.push_str(&python_json(snippet.get("id").unwrap_or(&Value::Null)));
        payload.push_str(", \"start\": ");
        payload.push_str(&python_json(snippet.get("start").unwrap_or(&Value::Null)));
        payload.push_str(", \"text\": ");
        payload.push_str(&python_json(snippet.get("text").unwrap_or(&Value::Null)));
        payload.push('}');
    }
    payload.push(']');
    let mut hasher = sha2::Sha256::new();
    hasher.update(payload.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn valid_import_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !["http", "https"].contains(&scheme.to_ascii_lowercase().as_str()) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    let host = authority
        .rsplit_once(':')
        .map(|(host, port)| {
            if port.chars().all(|character| character.is_ascii_digit()) {
                host
            } else {
                authority
            }
        })
        .unwrap_or(authority);
    !host.is_empty()
}

pub(crate) fn transcript_value(
    source_id: &str,
    video_id: Option<&str>,
    url: Option<&str>,
    title: &str,
    language: &str,
    origin: &str,
    snippets: Vec<Value>,
    metadata: Map<String, Value>,
    retrieved_at: Option<&str>,
    declared_hash: Option<&str>,
) -> Result<Value, ()> {
    if snippets.is_empty() {
        return Err(());
    }
    let mut seen = std::collections::HashSet::new();
    for snippet in &snippets {
        let id = snippet.get("id").and_then(Value::as_str).unwrap_or_default();
        if !seen.insert(id.to_string()) {
            return Err(());
        }
    }
    if let Some(video_id) = video_id {
        if video_id.chars().count() != 11
            || !video_id
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '-')
        {
            return Err(());
        }
    } else if let Some(url) = url {
        if !valid_import_url(url) {
            return Err(());
        }
    }
    let actual = content_hash(&snippets);
    if let Some(declared) = declared_hash {
        if !declared.is_empty() && declared != actual {
            return Err(());
        }
    }
    let mut transcript = Map::new();
    transcript.insert("schema_version".into(), json!("1.1"));
    transcript.insert("source_id".into(), json!(source_id.trim()));
    transcript.insert(
        "video_id".into(),
        video_id.map_or(Value::Null, |value| json!(value)),
    );
    transcript.insert("url".into(), url.map_or(Value::Null, |value| json!(value)));
    transcript.insert("title".into(), json!(title.trim()));
    transcript.insert("language".into(), json!(language.trim()));
    transcript.insert("origin".into(), json!(origin));
    transcript.insert("snippets".into(), Value::Array(snippets));
    transcript.insert("metadata".into(), Value::Object(metadata));
    transcript.insert(
        "retrieved_at".into(),
        json!(retrieved_at.map(str::to_string).unwrap_or_else(utcnow)),
    );
    transcript.insert("content_hash".into(), json!(actual));
    Ok(Value::Object(transcript))
}

fn timestamp_value(text: &str) -> Result<f64, ()> {
    let normalized = text.replace(',', ".");
    let parts: Vec<&str> = normalized.split(':').collect();
    if parts.len() != 2 && parts.len() != 3 {
        return Err(());
    }
    let seconds: f64 = parts[parts.len() - 1].trim().parse().map_err(|_| ())?;
    let minutes: i64 = parts[parts.len() - 2].trim().parse().map_err(|_| ())?;
    let hours: i64 = if parts.len() == 3 {
        parts[0].trim().parse().map_err(|_| ())?
    } else {
        0
    };
    if !(0.0..60.0).contains(&seconds) || !(0..60).contains(&minutes) || hours < 0 {
        return Err(());
    }
    Ok(hours as f64 * 3600.0 + minutes as f64 * 60.0 + seconds)
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        match rest[start..].find('>') {
            Some(end) => rest = &rest[start + end + 1..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn subtitle_speaker(text: &str) -> Option<String> {
    let start = text.find("<v")?;
    let after = &text[start + 2..];
    if !after.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = after.trim_start();
    let end = rest.find('>')?;
    Some(rest[..end].to_string())
}

fn subtitle_snippets(text: &str) -> Result<Vec<Value>, ()> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut snippets = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index].trim();
        let skip_block = line == "STYLE"
            || line == "REGION"
            || line == "NOTE"
            || line.starts_with("NOTE ")
            || line.starts_with("NOTE\t");
        if skip_block {
            while index < lines.len() && !lines[index].trim().is_empty() {
                index += 1;
            }
            continue;
        }
        if !line.contains("-->") {
            index += 1;
            continue;
        }
        let (left, right) = line.split_once("-->").ok_or(())?;
        let start = timestamp_value(left.trim())?;
        let first = right.trim().split_whitespace().next().ok_or(())?;
        let end = timestamp_value(first)?;
        index += 1;
        let mut contents = Vec::new();
        while index < lines.len() && !lines[index].trim().is_empty() {
            contents.push(lines[index].trim());
            index += 1;
        }
        let content = contents.join(" ");
        let speaker = subtitle_speaker(&content);
        let cleaned = html_escape::decode_html_entities(&strip_tags(&content))
            .trim()
            .to_string();
        if !cleaned.is_empty() {
            let id = format!("s{:06}", snippets.len() + 1);
            snippets.push(import_snippet(
                &id,
                &cleaned,
                Some(start),
                Some(end),
                Some(end - start),
                "caption",
                speaker.as_deref(),
            )?);
        }
    }
    Ok(snippets)
}

fn transcript_from_body(body: &Map<String, Value>, now: &str) -> Result<Value, ()> {
    let allowed = [
        "schema_version",
        "source_id",
        "video_id",
        "url",
        "title",
        "language",
        "origin",
        "snippets",
        "metadata",
        "retrieved_at",
        "content_hash",
    ];
    if body.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(());
    }
    let source_id = body.get("source_id").and_then(Value::as_str).ok_or(())?;
    let rows = body.get("snippets").and_then(Value::as_array).ok_or(())?;
    let mut snippets = Vec::new();
    for row in rows {
        let row = row.as_object().ok_or(())?;
        let allowed = ["id", "text", "start", "end", "duration", "timing_basis", "speaker"];
        if row.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(());
        }
        let id = row.get("id").and_then(Value::as_str).ok_or(())?;
        let text = row.get("text").and_then(Value::as_str).ok_or(())?;
        let start = snippet_float(row, "start")?;
        let end = snippet_float(row, "end")?;
        let duration = snippet_float(row, "duration")?;
        let timing = match row.get("timing_basis") {
            None => "unknown",
            Some(Value::String(value)) => value.as_str(),
            _ => return Err(()),
        };
        let speaker = match row.get("speaker") {
            None | Some(Value::Null) => None,
            Some(Value::String(value)) => Some(value.as_str()),
            _ => return Err(()),
        };
        snippets.push(import_snippet(id, text, start, end, duration, timing, speaker)?);
    }
    let video_id = match body.get("video_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.as_str()),
        _ => return Err(()),
    };
    let url = match body.get("url") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.as_str()),
        _ => return Err(()),
    };
    let string_field = |key: &str, default: &str| -> Result<String, ()> {
        match body.get(key) {
            None => Ok(default.to_string()),
            Some(Value::String(value)) => Ok(value.clone()),
            _ => Err(()),
        }
    };
    let title = string_field("title", "Imported transcript")?;
    let language = string_field("language", "unknown")?;
    // The file may name an origin (it must be text), but an imported file is always an import:
    // a caption origin from the file would give it a source card and replay labels (Y6, L2).
    string_field("origin", "import")?;
    let _schema = string_field("schema_version", "1.1")?;
    let metadata = match body.get("metadata") {
        None => Map::new(),
        // Only the reader of a document makes the list of its sections; a file cannot bring one.
        Some(Value::Object(value)) => value.iter().filter(|(key, _)| key.as_str() != sections::FIELD).map(|(key, value)| (key.clone(), value.clone())).collect(),
        _ => return Err(()),
    };
    let retrieved = match body.get("retrieved_at") {
        None => now.to_string(),
        Some(Value::String(value)) => value.clone(),
        _ => return Err(()),
    };
    let declared = match body.get("content_hash") {
        None => None,
        Some(Value::String(value)) => Some(value.as_str()),
        _ => return Err(()),
    };
    transcript_value(
        source_id,
        video_id,
        url,
        &title,
        &language,
        "import",
        snippets,
        metadata,
        Some(&retrieved),
        declared,
    )
    .map(|mut transcript| {
        // Pydantic keeps the supplied schema version on a direct transcript. The origin stays
        // "import" (Y6); the Python app kept the supplied origin.
        transcript["schema_version"] = json!(_schema);
        transcript
    })
}

fn parse_import(data: &[u8], filename: &str, mut meta: Map<String, Value>) -> Result<Value, ()> {
    let bytes = data.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(data);
    let text = std::str::from_utf8(bytes).map_err(|_| ())?.to_string();
    if text.trim().is_empty() {
        return Err(());
    }
    // A written document (change local-sources-r2) arrives as the text that its reader took out of it, with the key
    // `document_kind` set by the engine (a file cannot set it): it follows the path of plain text.
    let extension = if meta.contains_key("document_kind") {
        ".txt".to_string()
    } else {
        Path::new(filename)
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| format!(".{}", value.to_lowercase()))
            .unwrap_or_default()
    };
    let mut video_id = match meta.get("video_id").and_then(Value::as_str) {
        Some(value) => Some(parse_youtube_id(value).map_err(|_| ())?),
        None => match meta.get("url").and_then(Value::as_str) {
            Some(value) => Some(parse_youtube_id(value).map_err(|_| ())?),
            None => None,
        },
    };
    let mut source_id = video_id
        .clone()
        .unwrap_or_else(|| format!("import-{}", random_hex(16)));
    let now = utcnow();
    let (snippets, direct) = if extension == ".json" {
        let body: Value = serde_json::from_str(&text).map_err(|_| ())?;
        if let Some(object) = body.as_object() {
            if let Some(declared) = object.get("video_id").and_then(Value::as_str) {
                if let Some(video_id) = video_id.as_deref() {
                    if parse_youtube_id(declared).map_err(|_| ())? != video_id {
                        return Err(());
                    }
                }
            }
            if object.contains_key("source_id") && object.contains_key("snippets") {
                let mut transcript = transcript_from_body(object, &now)?;
                if let Some(video_id) = video_id.as_deref() {
                    transcript["video_id"] = json!(video_id);
                    transcript["source_id"] = json!(video_id);
                    transcript["url"] = json!(format!("https://www.youtube.com/watch?v={video_id}"));
                }
                return Ok(transcript);
            }
        }
        let rows_value = if let Some(object) = body.as_object() {
            for key in ["title", "language", "video_id"] {
                if let Some(value) = object.get(key) {
                    if !meta.contains_key(key) {
                        meta.insert(key.to_string(), value.clone());
                    }
                }
            }
            if video_id.is_none() {
                if let Some(value) = object.get("video_id").filter(|value| is_truthy(value)) {
                    let text = match value {
                        Value::String(value) => value.clone(),
                        other => other.to_string(),
                    };
                    let parsed = parse_youtube_id(&text).map_err(|_| ())?;
                    source_id = parsed.clone();
                    meta.insert("video_id".into(), json!(parsed.clone()));
                    video_id = Some(parsed);
                }
            }
            object
                .get("snippets")
                .or_else(|| object.get("segments"))
                .or_else(|| object.get("transcript"))
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new()))
        } else {
            body
        };
        let rows = rows_value.as_array().ok_or(())?;
        let mut snippets = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let row = row.as_object().ok_or(())?;
            let text = row.get("text").and_then(Value::as_str).ok_or(())?;
            if text.trim().is_empty() {
                continue;
            }
            let id = match row.get("id") {
                None => format!("s{:06}", index + 1),
                Some(Value::String(value)) => value.clone(),
                _ => return Err(()),
            };
            let start = snippet_float(row, "start")?;
            let duration = snippet_float(row, "duration")?;
            let mut end = snippet_float(row, "end")?;
            if end.is_none() {
                if let (Some(start), Some(duration)) = (start, duration) {
                    end = Some(start + duration);
                }
            }
            let timing = match row.get("timing_basis") {
                None => {
                    if start.is_some() {
                        "caption"
                    } else {
                        "unknown"
                    }
                }
                Some(Value::String(value)) => value.as_str(),
                _ => return Err(()),
            };
            let speaker = match row.get("speaker") {
                None | Some(Value::Null) => None,
                Some(Value::String(value)) => Some(value.as_str()),
                _ => return Err(()),
            };
            snippets.push(import_snippet(
                &id, text, start, end, duration, timing, speaker,
            )?);
        }
        (snippets, false)
    } else if extension == ".srt" || extension == ".vtt" {
        (subtitle_snippets(&text)?, false)
    } else if extension == ".txt" {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut paragraphs: Vec<String> = Vec::new();
        let mut current: Vec<&str> = Vec::new();
        for line in normalized.split('\n') {
            if line.trim().is_empty() {
                if !current.is_empty() {
                    paragraphs.push(current.join("\n").trim().to_string());
                    current.clear();
                }
            } else {
                current.push(line);
            }
        }
        if !current.is_empty() {
            paragraphs.push(current.join("\n").trim().to_string());
        }
        let snippets = paragraphs
            .into_iter()
            .enumerate()
            .map(|(index, paragraph)| {
                import_snippet(
                    &format!("s{:06}", index + 1),
                    &paragraph,
                    None,
                    None,
                    None,
                    "unknown",
                    None,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        meta.insert(
            "timing_note".into(),
            json!("Plain text has no verified timestamps."),
        );
        (snippets, false)
    } else {
        return Err(());
    };
    if direct {
        return Err(());
    }
    let file_name = Path::new(filename)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(filename)
        .to_string();
    meta.insert("filename".into(), json!(file_name));
    let title = meta
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Imported transcript")
        .to_string();
    let language = meta
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let url = video_id
        .as_ref()
        .map(|video_id| format!("https://www.youtube.com/watch?v={video_id}"));
    transcript_value(
        &source_id,
        video_id.as_deref(),
        url.as_deref(),
        &title,
        &language,
        "import",
        snippets,
        meta,
        None,
        None,
    )
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().map_or(true, |value| value != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}

async fn import_transcript(State(state): State<AppState>, UploadForm(multipart): UploadForm) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let (fields, filename, data) = match read_transcript_form(multipart).await {
        Ok(form) => form,
        Err(response) => return response,
    };
    if let Some(message) = formats::refusal_of(&filename) {
        return detail_error(StatusCode::UNPROCESSABLE_ENTITY, message);
    }
    if formats::of(&filename).is_some_and(|format| format.route == formats::DOCUMENT) {
        return match document_job(&state, pool, &fields, &filename, DocumentInput::Bytes(std::sync::Arc::new(data))).await {
            Ok(response) | Err(response) => response,
        };
    }
    transcript_job(&state, pool, &fields, &filename, &data).await
}

/// A transcript import, from the upload of the page or from a file chosen in the Distill window: the fields of
/// the form (`title`, `language`, `url`, `preference_json`, `paid_usage_approved`) and the file's bytes.
async fn transcript_job(state: &AppState, pool: &SqlitePool, fields: &Map<String, Value>, filename: &str, data: &[u8]) -> Response {
    let fields = fields.clone();
    let paid_usage_approved = match form_bool(&fields, "paid_usage_approved") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut metadata = Map::new();
    metadata.insert(
        "title".into(),
        json!(import_title(&form_text(&fields, "title", ""), &filename)),
    );
    metadata.insert("language".into(), json!(form_text(&fields, "language", "unknown")));
    let url = form_text(&fields, "url", "");
    if !url.trim().is_empty() {
        match parse_youtube_id(&url) {
            Ok(video_id) => {
                metadata.insert("video_id".into(), json!(video_id));
                metadata.insert(
                    "url".into(),
                    json!(format!("https://www.youtube.com/watch?v={video_id}")),
                );
            }
            Err(message) => {
                return detail_error(StatusCode::UNPROCESSABLE_ENTITY, message);
            }
        }
    }
    let source = match parse_import(&data, &filename, metadata) {
        Ok(source) => source,
        Err(_) => return server_error(),
    };
    import_job(state, pool, &fields, paid_usage_approved, source, None, None).await
}

/// The refusal of a document as an answer: its status and its words.
fn refusal_response(refusal: &documents::Refusal) -> Response {
    detail_error(StatusCode::from_u16(refusal.status()).unwrap_or(StatusCode::UNPROCESSABLE_ENTITY), &refusal.message())
}

/// Where a document is read from: the bytes of an upload, or the original file in place.
#[derive(Clone)]
enum DocumentInput {
    Bytes(std::sync::Arc<Vec<u8>>),
    Path(local_files::Chosen),
}

/// A written document (PDF, ...) as a source (change local-sources-r2). The document is read (a PDF by the child
/// process), its text goes through the path of a `.txt` file, and the job is made as for a transcript. `Err` is a
/// refusal of the file itself (the handle of a chosen file ends); `Ok` holds the job or a refusal of the form.
async fn document_job(
    state: &AppState,
    pool: &SqlitePool,
    fields: &Map<String, Value>,
    filename: &str,
    input: DocumentInput,
) -> Result<Response, Response> {
    let paid_usage_approved = match form_bool(fields, "paid_usage_approved") {
        Ok(value) => value,
        Err(response) => return Ok(response),
    };
    let name = filename.to_string();
    let reading = input.clone();
    let read = tokio::task::spawn_blocking(move || match reading {
        DocumentInput::Bytes(bytes) => documents::read_upload(&bytes, &name),
        DocumentInput::Path(chosen) => documents::read_file(&chosen.path, &name),
    })
    .await;
    let extracted = match read {
        Ok(Ok(extracted)) => extracted,
        // T4: a PDF whose pages mostly fail is not refused. A job keeps the good pages and asks to read the others as
        // pictures; nothing is drawn or sent before the person says yes.
        Ok(Err(documents::Refusal::NoReadableText(unreadable))) if !unreadable.detection.failed.is_empty() => {
            return Ok(pdf_pages_job(state, pool, fields, paid_usage_approved, filename, &input, &unreadable).await);
        }
        Ok(Err(documents::Refusal::NoReadableText(_))) => return Err(refusal_response(&documents::Refusal::Unreadable)),
        // A missing reader is not the file's fault: the choice stays.
        Ok(Err(refusal)) if refusal == documents::Refusal::ReaderMissing => return Ok(refusal_response(&refusal)),
        Ok(Err(refusal)) => return Err(refusal_response(&refusal)),
        Err(_) => return Ok(server_error()),
    };
    let mut metadata = Map::new();
    metadata.insert("title".into(), json!(document_title(fields, extracted.title.as_deref(), &extracted.paragraphs, filename)));
    metadata.insert("language".into(), json!(form_text(fields, "language", "unknown")));
    metadata.insert("document_kind".into(), json!(extracted.kind));
    if let Some(note) = &extracted.note {
        metadata.insert("document_note".into(), json!(note));
    }
    let source = match parse_import(extracted.text.as_bytes(), filename, metadata) {
        Ok(source) => source,
        Err(_) => return Err(refusal_response(&documents::Refusal::Unreadable)),
    };
    // The sections, the places and what the AI does not read stand beside the passages (change `paper-profile`).
    let kind = extracted.kind;
    let attached = tokio::task::spawn_blocking(move || {
        let mut source = source;
        sections::attach(&mut source, &extracted.paragraphs, &extracted.outline);
        source
    })
    .await;
    let Ok(source) = attached else { return Ok(server_error()) };
    let original = (kind == "pdf").then_some((filename, &input));
    Ok(import_job(state, pool, fields, paid_usage_approved, source, Some(kind), original).await)
}

/// The job of a PDF whose pages mostly have no usable text (T4): the good pages and the failed pages are kept in its
/// checkpoint, the file is kept for the drawing (a copy of an upload, or the record of the original read in place),
/// and the job is queued; the worker asks the question. Nothing is sent and nothing is drawn here.
async fn pdf_pages_job(
    state: &AppState,
    pool: &SqlitePool,
    fields: &Map<String, Value>,
    paid_usage_approved: bool,
    filename: &str,
    origin: &DocumentInput,
    unreadable: &pdf_text::Unreadable,
) -> Response {
    let values = match import_preferences(&form_text(fields, "preference_json", "{}")) {
        Ok(values) => values,
        Err(response) => return response,
    };
    let selected = match resolve_preferences(state, values, paid_usage_approved).await {
        Ok(selected) => selected,
        Err(response) => return response,
    };
    let record = pdf_pages::Record::new(filename, unreadable);
    let mut input = Map::new();
    input.insert("kind".into(), json!("pdf_pages"));
    input.insert("document_kind".into(), json!("pdf"));
    input.insert("video_id".into(), Value::Null);
    input.insert("url".into(), Value::Null);
    input.insert("preferences".into(), Value::Object(selected));
    let good: Vec<sections::Paragraph> =
        unreadable.good.iter().flat_map(|(page, texts)| texts.iter().map(|text| sections::Paragraph { text: text.clone(), pages: vec![*page], ..Default::default() })).collect();
    input.insert("title".into(), json!(document_title(fields, unreadable.title.as_deref(), &good, filename)));
    input.insert("pdf".into(), json!({"name": filename, "pages": record.total, "to_read": record.failed.len()}));
    if let DocumentInput::Path(chosen) = origin {
        input.insert("local_source".into(), json!({"name": chosen.name, "size": chosen.size, "kind": "document"}));
    }
    if let Err(response) = video::routes::choose_in_form(state, &mut input, fields, paid_usage_approved).await {
        return response;
    }
    let job_id = match create_job_row(pool, &Value::Object(input), "queued").await {
        Ok(job_id) => job_id,
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let stored = (|| -> std::io::Result<()> {
        let folder = artifact_dir(&state.storage(), &job_id).ok_or_else(|| std::io::Error::other("no job folder"))?;
        std::fs::create_dir_all(&folder)?;
        match origin {
            DocumentInput::Bytes(bytes) => std::fs::write(folder.join(pdf_pages::COPY), bytes.as_slice()),
            // Read in place: the job keeps the record of the original (path, size, time of last change) as an audio
            // file does; the file is checked against it before every drawing.
            DocumentInput::Path(chosen) => std::fs::write(folder.join(local_files::RECORD_FILE), local_files::record(chosen).to_string()),
        }
    })();
    let raw = serde_json::to_string(&record.to_value()).unwrap_or_else(|_| "{}".into());
    let saved = stored.is_ok()
        && sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
            .bind(&job_id)
            .bind(pdf_pages::RECORD)
            .bind(&raw)
            .bind(utcnow())
            .execute(pool)
            .await
            .is_ok();
    if !saved {
        let _ = sqlx::query("UPDATE jobs SET state='cancelled', cancel_requested=1, updated_at=? WHERE id=?").bind(utcnow()).bind(&job_id).execute(pool).await;
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    match job_row(pool, &job_id).await {
        Ok(Some(job)) => (StatusCode::CREATED, Json(json!({"job": job}))).into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// The job of an imported source: its preferences, the job row, the source checkpoint and the saved copy.
/// `document_kind` is set for a written document (`pdf`, `docx`, `html`, `md`): the job says so, and the job view names
/// its first stop "Document". `original` is the PDF that the source was read from: the job keeps it (change
/// `paper-profile`, T5).
#[allow(clippy::too_many_arguments)]
async fn import_job(
    state: &AppState,
    pool: &SqlitePool,
    fields: &Map<String, Value>,
    paid_usage_approved: bool,
    source: Value,
    document_kind: Option<&str>,
    original: Option<(&str, &DocumentInput)>,
) -> Response {
    let values = match import_preferences(&form_text(fields, "preference_json", "{}")) {
        Ok(values) => values,
        Err(response) => return response,
    };
    let selected = match resolve_preferences(&state, values, paid_usage_approved).await {
        Ok(selected) => selected,
        Err(response) => return response,
    };
    let mut input = Map::new();
    input.insert("kind".into(), json!("import"));
    if let Some(kind) = document_kind {
        input.insert("document_kind".into(), json!(kind));
    }
    input.insert(
        "video_id".into(),
        source.get("video_id").cloned().unwrap_or(Value::Null),
    );
    input.insert(
        "url".into(),
        source.get("url").cloned().unwrap_or(Value::Null),
    );
    input.insert("preferences".into(), Value::Object(selected));
    input.insert(
        "title".into(),
        source.get("title").cloned().unwrap_or(Value::Null),
    );
    if let Err(response) = video::routes::choose_in_form(state, &mut input, fields, paid_usage_approved).await {
        return response;
    }
    let job_id = match create_job_row(pool, &Value::Object(input), "awaiting_approval").await {
        Ok(job_id) => job_id,
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let raw = serde_json::to_string(&source).unwrap_or_else(|_| "{}".into());
    if sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
        .bind(&job_id)
        .bind("source")
        .bind(&raw)
        .bind(utcnow())
        .execute(pool)
        .await
        .is_err()
    {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    write_job_json(&state.storage(), &job_id, "source.json", &source);
    let folder = artifact_dir(&state.storage(), &job_id);
    if let (Some((name, input)), Some(folder)) = (original, folder.clone()) {
        let (name, input) = (name.to_string(), input.clone());
        let _ = tokio::task::spawn_blocking(move || match &input {
            DocumentInput::Bytes(bytes) => originals::keep(&folder, &name, originals::Origin::Upload(bytes)),
            DocumentInput::Path(chosen) => originals::keep(&folder, &name, originals::Origin::Place(local_files::record(chosen))),
        })
        .await;
    }
    // A job that was cancelled while its file was copied stays cancelled.
    let _ = sqlx::query("UPDATE jobs SET state='queued', updated_at=? WHERE id=? AND cancel_requested=0")
        .bind(utcnow())
        .bind(&job_id)
        .execute(pool)
        .await;
    let job = job_row(pool, &job_id).await;
    if let (Ok(Some(job)), Some(folder)) = (&job, &folder) {
        if original.is_some() && job["state"] == "cancelled" {
            originals::forget(folder);
        }
    }
    match job {
        Ok(Some(job)) => (StatusCode::CREATED, Json(json!({"job": job}))).into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// Is this the job of a document? Its input names the kind of document; the job of a transcript or a recording has none.
fn is_document_job(job: &Value) -> bool {
    job.pointer("/input/document_kind").is_some_and(Value::is_string)
}

async fn recover_import(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    UploadForm(multipart): UploadForm,
) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let job = match job_row(pool, &id).await {
        Ok(Some(job)) => job,
        Ok(None) => return job_not_found(),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let job_state = job.get("state").and_then(Value::as_str).unwrap_or_default();
    if job.pointer("/input/kind").and_then(Value::as_str) == Some("slide_add") {
        return detail_error(
            StatusCode::CONFLICT,
            "Adding slides uses no transcript. Retry it, or ask for the slides again.",
        );
    }
    if job.pointer("/input/kind").and_then(Value::as_str) == Some(video::job::KIND) {
        return detail_error(StatusCode::CONFLICT, "A video uses no transcript. Try the video again.");
    }
    if job.pointer("/input/kind").and_then(Value::as_str) == Some(ask_ai::KIND) {
        return detail_error(StatusCode::CONFLICT, "Ask AI uses no transcript. Ask again in the editor.");
    }
    let document = is_document_job(&job);
    if ACTIVE_STATES.contains(&job_state) || job_state == "queued" || job_state == "complete" {
        return detail_error(
            StatusCode::CONFLICT,
            if document {
                "Wait for processing to stop before importing the document as text."
            } else {
                "Wait for processing to stop before importing a replacement transcript."
            },
        );
    }
    let (_, filename, data) = match read_transcript_form(multipart).await {
        Ok(form) => form,
        Err(response) => return response,
    };
    let input = job.get("input").cloned().unwrap_or_else(|| json!({}));
    let title = input
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Imported transcript");
    let url = input.get("url").and_then(Value::as_str).unwrap_or("");
    let language = input
        .get("preferences")
        .and_then(|value| value.get("source_language"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("unknown");
    let mut metadata = Map::new();
    metadata.insert("title".into(), json!(import_title(title, &filename)));
    metadata.insert("language".into(), json!(language));
    if !url.trim().is_empty() {
        match parse_youtube_id(url) {
            Ok(video_id) => {
                metadata.insert("video_id".into(), json!(video_id));
                metadata.insert(
                    "url".into(),
                    json!(format!("https://www.youtube.com/watch?v={video_id}")),
                );
            }
            Err(message) => return detail_error(StatusCode::UNPROCESSABLE_ENTITY, message),
        }
    }
    let source = match parse_import(&data, &filename, metadata) {
        Ok(source) => source,
        Err(_) => return server_error(),
    };
    if sqlx::query("DELETE FROM checkpoints WHERE job_id=?")
        .bind(&id)
        .execute(pool)
        .await
        .is_err()
    {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    let raw = serde_json::to_string(&source).unwrap_or_else(|_| "{}".into());
    if sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
        .bind(&id)
        .bind("source")
        .bind(&raw)
        .bind(utcnow())
        .execute(pool)
        .await
        .is_err()
    {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    write_job_json(&state.storage(), &id, "source.json", &source);
    if let Some(folder) = artifact_dir(&state.storage(), &id) {
        // The new text does not come from the PDF of before.
        originals::forget_all(&folder);
    }
    let progress = serde_json::to_string(&json!({
        "stage": "queued",
        "message": if document { "Document imported as text. Waiting for analysis." } else { "Transcript imported. Waiting for analysis." },
    }))
    .unwrap_or_else(|_| "{}".into());
    let _ = sqlx::query(
        "UPDATE jobs SET state='queued', error=NULL, cancel_requested=0, next_run_at=0, approval=NULL, progress=?, updated_at=? WHERE id=?",
    )
    .bind(progress)
    .bind(utcnow())
    .bind(&id)
    .execute(pool)
    .await;
    match job_row(pool, &id).await {
        Ok(Some(job)) => Json(job).into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

fn approval_request(
    preferences: &Map<String, Value>,
    job_id: &str,
    source: &str,
    reason: &str,
    workflow: &str,
) -> Value {
    let provider = preferences
        .get("transcription_providers")
        .and_then(|value| value.get(workflow))
        .and_then(Value::as_str)
        .filter(|value| ["soniox", "groq", "local"].contains(value))
        .unwrap_or("soniox");
    let mut request = Map::new();
    request.insert("approved".into(), json!(false));
    request.insert("job_id".into(), json!(job_id));
    request.insert("source".into(), json!(source));
    request.insert("provider".into(), json!(provider));
    request.insert("workflow".into(), json!(workflow));
    request.insert("free_account_confirmed".into(), json!(false));
    request.insert(
        "retain_audio".into(),
        json!(preferences
            .get("retain_audio")
            .and_then(Value::as_bool)
            .unwrap_or(false)),
    );
    request.insert(
        "source_language".into(),
        preferences
            .get("source_language")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map_or(Value::Null, |value| json!(value)),
    );
    request.insert("reason".into(), json!(reason));
    request.insert("duration".into(), Value::Null);
    match provider {
        "soniox" => {
            request.insert(
                "model".into(),
                preferences
                    .get("soniox_model")
                    .cloned()
                    .unwrap_or_else(|| json!("stt-async-v5")),
            );
            request.insert("free_only".into(), json!(false));
            request.insert("speaker_labels".into(), json!(true));
            request.insert(
                "quota".into(),
                json!("Soniox bills transcribed audio by duration. The account balance is unknown."),
            );
        }
        "local" => {
            let model = audio::chosen_local_model(preferences.get("local_speech_model").and_then(Value::as_str));
            request.insert("model".into(), json!(model.id));
            request.insert("free_only".into(), json!(false));
            request.insert("local".into(), json!(true));
            request.insert(
                "quota".into(),
                json!(format!(
                    "Free. Runs on this computer's processor with {}; the audio is not uploaded. Takes about {} minutes for each hour of audio on a fast computer, and longer on a slower one.{}",
                    model.name,
                    model.minutes_per_hour,
                    if audio::model_ready(model) { String::new() } else { format!(" The first use downloads the model ({}).", model.size_text()) }
                )),
            );
        }
        _ => {
            request.insert(
                "model".into(),
                preferences
                    .get("groq_model")
                    .cloned()
                    .unwrap_or_else(|| json!("whisper-large-v3-turbo")),
            );
            request.insert(
                "free_only".into(),
                json!(preferences
                    .get("groq_free_only")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)),
            );
            request.insert(
                "quota".into(),
                json!("Remaining Groq account quota is unknown."),
            );
        }
    }
    Value::Object(request)
}

async fn audio_import(State(state): State<AppState>, UploadForm(multipart): UploadForm) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let upload = match read_audio_form(multipart).await {
        Ok(upload) => upload,
        Err(response) => return response,
    };
    let cleanup = |upload: &AudioUpload| {
        let _ = std::fs::remove_file(&upload.temporary);
    };
    let suffix = formats::extension_of(&upload.filename);
    if formats::of(&upload.filename).map(|format| format.route.as_str()) != Some(formats::AUDIO) {
        cleanup(&upload);
        return detail_error(StatusCode::UNPROCESSABLE_ENTITY, &unsupported_audio_message());
    }
    let recording_type = form_text(&upload.fields, "recording_type", "meeting");
    if recording_type != "meeting" && recording_type != "lecture" {
        cleanup(&upload);
        return detail_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose whether this recording is a meeting or a lecture.",
        );
    }
    let paid_usage_approved = match form_bool(&upload.fields, "paid_usage_approved") {
        Ok(value) => value,
        Err(response) => {
            cleanup(&upload);
            return response;
        }
    };
    let values = match import_preferences(&form_text(&upload.fields, "preference_json", "{}")) {
        Ok(values) => values,
        Err(response) => {
            cleanup(&upload);
            return response;
        }
    };
    let selected = match resolve_preferences(&state, values, paid_usage_approved).await {
        Ok(selected) => selected,
        Err(response) => {
            cleanup(&upload);
            return response;
        }
    };
    // The check at import (change local-sources): before any job exists, FFprobe reads the duration and the
    // audio tracks. A refused file leaves no job and no temporary copy.
    let media = if upload.oversize || upload.size == 0 {
        None
    } else {
        match audio::probe_media(&upload.temporary).await {
            Ok(media) => Some(media),
            Err(error) => {
                cleanup(&upload);
                return probe_refusal(&error);
            }
        }
    };
    let mut input = Map::new();
    input.insert("kind".into(), json!("audio_import"));
    input.insert(
        "title".into(),
        json!(import_title(&form_text(&upload.fields, "title", ""), &upload.filename)),
    );
    input.insert("recording_type".into(), json!(recording_type));
    input.insert("preferences".into(), Value::Object(selected.clone()));
    if let Err(response) = video::routes::choose_in_form(&state, &mut input, &upload.fields, paid_usage_approved).await {
        cleanup(&upload);
        return response;
    }
    let mut updated_input = input.clone();
    let job_id = match create_job_row(pool, &Value::Object(input), "awaiting_approval").await {
        Ok(job_id) => job_id,
        Err(_) => {
            cleanup(&upload);
            return missing(StatusCode::SERVICE_UNAVAILABLE);
        }
    };
    let cancel_job = |job_id: String| async move {
        let _ = sqlx::query("UPDATE jobs SET state='cancelled', cancel_requested=1, updated_at=? WHERE id=?")
            .bind(utcnow())
            .bind(&job_id)
            .execute(pool)
            .await;
    };
    if upload.oversize {
        cleanup(&upload);
        cancel_job(job_id.clone()).await;
        return detail_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "This audio file is too large. The limit is 1 GB.",
        );
    }
    if upload.size == 0 {
        cleanup(&upload);
        cancel_job(job_id.clone()).await;
        return detail_error(StatusCode::UNPROCESSABLE_ENTITY, "This audio file is empty.");
    }
    let Some(folder) = artifact_dir(&state.storage(), &job_id) else {
        cleanup(&upload);
        cancel_job(job_id.clone()).await;
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    if std::fs::create_dir_all(&folder).is_err() {
        cleanup(&upload);
        cancel_job(job_id.clone()).await;
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    let audio_path = folder.join(format!("imported-audio{suffix}"));
    if std::fs::rename(&upload.temporary, &audio_path).is_err() {
        if std::fs::copy(&upload.temporary, &audio_path).is_err() {
            cleanup(&upload);
            cancel_job(job_id.clone()).await;
            return missing(StatusCode::SERVICE_UNAVAILABLE);
        }
        let _ = std::fs::remove_file(&upload.temporary);
    }
    let source_id = format!("import:{}", upload.digest);
    let relative = audio_path
        .strip_prefix(state.storage())
        .unwrap_or(&audio_path)
        .to_string_lossy()
        .to_string();
    updated_input.insert("audio_source".into(), json!(source_id));
    updated_input.insert("audio_path".into(), json!(relative));
    finish_audio_job(pool, &job_id, updated_input, &selected, &source_id, &recording_type, media.as_ref(), "Audio is saved locally.").await
}

/// The last step of an audio import, by upload or in place: the approval card (with what the check at import
/// learned) and the job waiting for approval. `first_words` says where the audio is.
#[allow(clippy::too_many_arguments)]
async fn finish_audio_job(
    pool: &SqlitePool,
    job_id: &str,
    mut updated_input: Map<String, Value>,
    selected: &Map<String, Value>,
    source_id: &str,
    recording_type: &str,
    media: Option<&audio::MediaInfo>,
    first_words: &str,
) -> Response {
    let mut approval = approval_request(
        selected,
        job_id,
        source_id,
        "Audio import needs cloud speech transcription.",
        recording_type,
    );
    if let Some(media) = media {
        add_media_facts(&mut updated_input, &mut approval, media);
    }
    // Change join-files: this input replaces the one `create_job_row` wrote, so the group of the file is written again.
    if let Some(member) = join::current() {
        updated_input.insert("join".into(), member.value());
    }
    let provider = approval
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("soniox");
    let message = if provider == "local" {
        let model = audio::chosen_local_model(approval.get("model").and_then(Value::as_str));
        format!("{first_words} Approve transcribing it on this computer with {}.", model.name)
    } else {
        let label = match provider {
            "soniox" => "Soniox",
            "groq" => "Groq",
            _ => "a transcription service",
        };
        format!("{first_words} Approve sending it to {label} before processing.")
    };
    let input_text = serde_json::to_string(&Value::Object(updated_input)).unwrap_or_else(|_| "{}".into());
    let approval_text = serde_json::to_string(&approval).unwrap_or_else(|_| "{}".into());
    let progress = serde_json::to_string(&json!({
        "stage": "awaiting_approval",
        "message": message,
    }))
    .unwrap_or_else(|_| "{}".into());
    let _ = sqlx::query(
        "UPDATE jobs SET input=?, approval=?, state='awaiting_approval', progress=?, updated_at=? WHERE id=?",
    )
    .bind(input_text)
    .bind(approval_text)
    .bind(progress)
    .bind(utcnow())
    .bind(job_id)
    .execute(pool)
    .await;
    match job_row(pool, job_id).await {
        Ok(Some(job)) => (StatusCode::CREATED, Json(json!({"job": job}))).into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// The models each subscription tool offers, for the badges of Settings > AI providers: the newest model of each class.
/// Codex is asked (`codex debug models`, a second or less); a tool that cannot answer gives an empty list, and the badge
/// then only shows the model in use.
async fn models_get() -> Response {
    let codex = tokio::task::spawn_blocking(|| {
        providers::codex_model_catalog().map(|text| model_catalog::codex_options(&text)).unwrap_or_default()
    })
    .await
    .unwrap_or_default();
    Json(json!({
        "codex": {"default": providers::CODEX_DEFAULT_MODEL, "options": codex},
        "claude_code": {"default": providers::CLAUDE_DEFAULT_MODEL, "options": model_catalog::claude_options()},
    }))
    .into_response()
}

/// The length of a YouTube video in seconds, from yt-dlp (`video_info`, the same call a job makes). The answer is kept for the
/// run of the engine, so a change of provider or output on the start page asks YouTube only once. A build with the test
/// fixtures answers without the network.
async fn youtube_seconds(video_id: &str) -> Option<f64> {
    static KNOWN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, f64>>> = std::sync::OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(seconds) = known.lock().ok().and_then(|map| map.get(video_id).copied()) {
        return Some(seconds);
    }
    #[cfg(feature = "test-fixtures")]
    if test_hooks::enabled() {
        return Some(1800.0);
    }
    let info = tokio::time::timeout(std::time::Duration::from_secs(25), downloader::video_info(video_id)).await.ok()?.ok()?;
    let seconds = info.get("duration").and_then(Value::as_f64).filter(|value| *value > 0.0)?;
    if let Ok(mut map) = known.lock() {
        map.insert(video_id.to_string(), seconds);
    }
    Some(seconds)
}

/// `POST /api/estimate`: how long a page will take, roughly, for a link (`{"url"}`) or a chosen file (`{"file": {kind,
/// extension, size, seconds?, recording_type?}}`), with the options of the page (`preferences`: provider, output_format).
/// The answer is `{"seconds", "source_seconds", "basis"}`; `seconds` is null when the length of a link cannot be read.
async fn estimate_post(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let saved = load_settings(state.pool().as_ref()).await;
    let chosen = body.get("preferences").and_then(Value::as_object);
    let text = |key: &str| -> String {
        chosen
            .and_then(|map| map.get(key))
            .and_then(Value::as_str)
            .or_else(|| saved.get(key).and_then(Value::as_str))
            .unwrap_or_default()
            .to_string()
    };
    let provider = if text("provider").is_empty() { "codex".to_string() } else { text("provider") };
    let lecture = text("output_format") == "lecture";
    let (source_seconds, extra_seconds) = if let Some(url) = body.get("url").and_then(Value::as_str) {
        let Ok(video_id) = parse_youtube_id(url) else {
            return invalid_body("url");
        };
        match youtube_seconds(&video_id).await {
            Some(seconds) => (seconds, 0.0),
            None => return Json(json!({"seconds": null, "source_seconds": null, "basis": null})).into_response(),
        }
    } else if let Some(file) = body.get("file").and_then(Value::as_object) {
        let kind = file.get("kind").and_then(Value::as_str).unwrap_or_default();
        let extension = file.get("extension").and_then(Value::as_str).unwrap_or_default().to_lowercase();
        let size = file.get("size").and_then(Value::as_u64).unwrap_or(0);
        let seconds = file.get("seconds").and_then(Value::as_f64);
        let source_seconds = estimate::file_source_seconds(kind, &extension, size, seconds);
        let extra = if kind == "audio" || kind == "video" {
            let recording = file.get("recording_type").and_then(Value::as_str).unwrap_or("meeting");
            let service = saved
                .get("transcription_providers")
                .and_then(|map| map.get(recording))
                .and_then(Value::as_str)
                .unwrap_or("local");
            let model = audio::chosen_local_model(saved.get("local_speech_model").and_then(Value::as_str));
            estimate::transcription_seconds(service, model.time_factor, source_seconds)
        } else {
            0.0
        };
        (source_seconds, extra)
    } else {
        return invalid_body("body");
    };
    let metadata_texts: Vec<String> = match state.pool() {
        Some(pool) => sqlx::query_scalar::<_, String>("SELECT metadata FROM generations WHERE provider = ? ORDER BY created_at DESC LIMIT 60")
            .bind(&provider)
            .fetch_all(&pool)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let samples = estimate::samples_of(&metadata_texts, &provider, lecture);
    let (analysis, basis) = estimate::analysis_seconds(source_seconds, &provider, lecture, &samples);
    Json(json!({"seconds": (analysis + extra_seconds).round(), "source_seconds": source_seconds.round(), "basis": basis})).into_response()
}

fn tool_status() -> Value {
    json!({
        "codex": on_path("codex"),
        "claude": on_path("claude"),
        "ffmpeg": ffmpeg::ready(),
        "deno": on_path("deno"),
        "yt-dlp": ytdlp_installed(),
        "local-whisper": audio::LOCAL_MODELS.into_iter().any(audio::model_ready),
    })
}

async fn settings_get(State(state): State<AppState>) -> impl IntoResponse {
    let preferences = load_settings(state.pool().as_ref()).await;
    let mut credentials = Map::new();
    for name in [
        "deepseek",
        "groq",
        "soniox",
        "openai_compatible",
        "claude",
        "grok",
        "muse",
        "glm",
        "selfhost",
        video::voice::KEY_ID,
    ] {
        credentials.insert(name.to_string(), credential_status(name));
    }
    if let Some(connections) = preferences.get("api_connections").and_then(Value::as_object) {
        for name in connections.keys() {
            credentials
                .entry(name.clone())
                .or_insert_with(|| credential_status(name));
        }
    }
    let tools = tool_status();
    let storage = state.storage().clone();
    let info = tokio::task::spawn_blocking(move || {
        json!({
            "path": storage.display().to_string(),
            "size_bytes": directory_size(&storage),
            "database": "SQLite (no separate server)",
        })
    })
    .await
    .unwrap_or_else(|_| json!({"path": state.storage().display().to_string(), "size_bytes": 0, "database": "SQLite (no separate server)"}));

    // Task F3: the providers the Settings choice of "picture model provider" lists, each with whether it can
    // read pictures. The Settings tab offers only those that can.
    let deepseek_set_up = credentials
        .get("deepseek")
        .and_then(|status| status.get("configured"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let picture_providers = screen_read::picture_options(&preferences, deepseek_set_up);
    let illustration_providers = illustration::provider_options(&preferences, &|id| {
        credentials.get(id).and_then(|status| status.get("configured")).and_then(Value::as_bool).unwrap_or(false)
    });
    Json(json!({
        "preferences": preferences,
        "credentials": credentials,
        "tools": tools,
        "storage": info,
        "looks": looks_value(state.pool().as_ref()).await,
        "picture_providers": picture_providers,
        // Task A of local-sources-r2: the model that each subscription tool runs when its model field is empty. The model
        // fields of Settings show these names as their placeholders.
        "default_models": {"codex": providers::CODEX_DEFAULT_MODEL, "claude_code": providers::CLAUDE_DEFAULT_MODEL},
        // Task I2, and part B of local-sources-r2: what Settings offers for the illustration tool: the styles with their
        // availability for the service chosen now, and the services (Claude Code, Codex, each saved Gemini and
        // OpenAI-compatible connection), each with what is missing.
        "illustration_styles": illustration::style_options(
            illustration::settings(&preferences).provider.as_deref().and_then(|id| illustration::service_kind(&preferences, id)),
        ),
        "illustration_providers": illustration_providers,
    }))
}

async fn settings_put(State(state): State<AppState>, Json(body): Json<Value>) -> impl IntoResponse {
    // Python: `update_settings(value: Preferences)`, then `check_provider` on the settings as they would be.
    //
    let mut values = match preference_fields(&body, "body") {
        Ok(values) => values,
        Err(response) => return response,
    };
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "The library database is unavailable.").into_response();
    };
    let mut merged = load_settings(Some(pool)).await;
    let previous = merged.clone();
    let previous_picture = merged
        .get("picture_provider")
        .and_then(Value::as_str)
        .unwrap_or("off")
        .to_string();
    merged.extend(values.clone());
    let provider = merged.get("provider").and_then(Value::as_str).unwrap_or_default();
    let available = BUILT_IN_PROVIDERS.contains(&provider)
        || merged
            .get("api_connections")
            .and_then(Value::as_object)
            .map_or(false, |connections| connections.contains_key(provider));
    if !available {
        return detail_error(
            StatusCode::CONFLICT,
            "This connection is unavailable. Add it in Provider access or select another connection.",
        );
    }
    // Task F3: a provider that cannot read pictures cannot be chosen as the picture model provider. The
    // check runs when the choice changes, so a saved choice that later becomes unusable never blocks an
    // unrelated save (the call-time check still stops any picture from being sent to it).
    let chosen_picture = merged
        .get("picture_provider")
        .and_then(Value::as_str)
        .unwrap_or("off")
        .to_string();
    if chosen_picture != previous_picture {
        if chosen_picture != "off" && !screen_read::can_be_chosen(&merged, &chosen_picture) {
            return detail_error(
                StatusCode::CONFLICT,
                "This provider or model cannot read pictures. Choose another provider or turn picture reading off.",
            );
        }
    }
    // Task I2, and part B of local-sources-r2: the same rule for the illustration tool. A provider that is no picture
    // service (Claude Code, Codex, a saved Gemini or OpenAI-compatible connection) cannot be chosen, and a style
    // that the service cannot make cannot be chosen with it (Claude makes drawings only; with no service the picture
    // style has none to make it). The check runs when the choice changes, so a saved choice that later becomes
    // unusable never blocks an unrelated save (the tool checks again at call time).
    let (before, after) = (illustration::settings(&previous), illustration::settings(&merged));
    if after.provider != before.provider && after.provider.as_deref().is_some_and(|id| !illustration::can_be_chosen(&merged, id)) {
        return detail_error(
            StatusCode::CONFLICT,
            "This provider cannot make illustration pictures. Choose Claude Code, Codex, a Gemini or OpenAI-compatible connection, or turn illustration pictures off.",
        );
    }
    let service = after.provider.as_deref().and_then(|id| illustration::service_kind(&merged, id));
    let combination_changed = after.style != before.style || (after.provider != before.provider && after.provider.is_some());
    if combination_changed {
        if let Err(reason) = illustration::style_available(after.style, service) {
            let detail = match reason {
                illustration::SVG_ONLY => "Claude makes drawings (SVG) only, so this illustration style cannot be made with it. Choose the style Illustration, or another service.",
                _ => "This illustration style needs a picture service. Choose a service first, or choose the style Illustration.",
            };
            return detail_error(StatusCode::CONFLICT, detail);
        }
    }
    if let Some(language) = values.get("language").cloned() {
        values.insert("output_language".into(), language);
    } else if let Some(language) = values.get("output_language").cloned() {
        values.insert("language".into(), language);
    }
    for (key, value) in values {
        let raw = value.to_string();
        if let Err(error) = sqlx::query(
            "INSERT INTO settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        )
        .bind(&key)
        .bind(&raw)
        .execute(pool)
        .await
        {
            return (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response();
        }
    }
    Json(json!({"preferences": load_settings(Some(pool)).await})).into_response()
}

fn credential_body(body: &Value) -> Result<String, Response> {
    let Some(object) = body.as_object() else {
        return Err(invalid_body("body"));
    };
    for key in object.keys() {
        if key != "key" {
            return Err(invalid_body(&format!("body.{key}")));
        }
    }
    match object.get("key") {
        Some(Value::String(value)) if !value.is_empty() && value.chars().count() <= 4096 => {
            Ok(value.clone())
        }
        _ => Err(invalid_body("body.key")),
    }
}

async fn key_provider_known(state: &AppState, provider: &str) -> bool {
    credential_env(provider).is_some()
        || load_settings(state.pool().as_ref())
            .await
            .get("api_connections")
            .and_then(Value::as_object)
            .map_or(false, |connections| connections.contains_key(provider))
}

fn connection_not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({"detail": "This connection was not found."})),
    )
        .into_response()
}

fn credential_store_error(message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"detail": message})),
    )
        .into_response()
}

async fn save_credential(
    State(state): State<AppState>,
    RoutePath(provider): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    if !provider_id(&provider) {
        return invalid_body("path.provider");
    }
    let key = match credential_body(&body) {
        Ok(key) => key,
        Err(response) => return response,
    };
    if !key_provider_known(&state, &provider).await {
        return connection_not_found();
    }
    let value = key.trim().to_string();
    if value.is_empty() || value.chars().count() > 4096 || value.contains('\n') {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"detail": "Enter a valid API key."})),
        )
            .into_response();
    }
    let saved = tokio::task::spawn_blocking({
        let provider = provider.clone();
        move || credentials::set(&provider, &value)
    })
    .await
    .unwrap_or(Err(()));
    if saved.is_err() {
        return credential_store_error(
            "The operating-system credential store is unavailable. Use a protected service environment variable.",
        );
    }
    Json(credential_status(&provider)).into_response()
}

async fn remove_credential(
    State(state): State<AppState>,
    RoutePath(provider): RoutePath<String>,
) -> Response {
    if !provider_id(&provider) {
        return invalid_body("path.provider");
    }
    if !key_provider_known(&state, &provider).await {
        return connection_not_found();
    }
    let removed = tokio::task::spawn_blocking({
        let provider = provider.clone();
        move || credentials::delete(&provider)
    })
    .await
    .unwrap_or(Err(()));
    if removed.is_err() {
        return credential_store_error(
            "The operating-system credential store could not remove this key.",
        );
    }
    Json(credential_status(&provider)).into_response()
}

struct ConnectionBody {
    name: String,
    endpoint: String,
    model: String,
    protocol: String,
    json_mode: bool,
    token_parameter: String,
    requires_key: bool,
    price_per_picture: Option<f64>,
    api_key: String,
}

fn endpoint_host(endpoint: &str) -> Option<String> {
    let (scheme, rest) = endpoint.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    if rest.contains('?') || rest.contains('#') {
        return None;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let after = &rest[end + 1..];
        if let Some(port) = after.strip_prefix(':') {
            if !port.is_empty() && port.parse::<u16>().is_err() {
                return None;
            }
        } else if !after.is_empty() {
            return None;
        }
        Some(rest[..end].to_string())
    } else {
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        if let Some(port) = port {
            if !port.is_empty() && port.parse::<u16>().is_err() {
                return None;
            }
        }
        Some(host.to_string())
    }
}

fn validate_endpoint(value: &str) -> Option<String> {
    let value = value.trim().trim_end_matches('/').to_string();
    if value.is_empty() {
        return Some(value);
    }
    let host = endpoint_host(&value)?;
    if value.starts_with("http://")
        && !["localhost", "127.0.0.1", "::1"].contains(&host.to_ascii_lowercase().as_str())
    {
        return None;
    }
    Some(value)
}

fn invalid_fields(fields: &[String]) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({"detail": "Check the form values and try again.", "fields": fields})),
    )
        .into_response()
}

fn connection_body(body: &Value) -> Result<ConnectionBody, Response> {
    let Some(object) = body.as_object() else {
        return Err(invalid_body("body"));
    };
    let allowed = [
        "name",
        "endpoint",
        "model",
        "protocol",
        "json_mode",
        "token_parameter",
        "requires_key",
        "price_per_picture",
        "api_key",
    ];
    let mut fields: Vec<String> = Vec::new();
    let name = match object.get("name") {
        Some(Value::String(value)) if value.chars().count() <= 120 && !value.trim().is_empty() => {
            value.trim().to_string()
        }
        _ => {
            fields.push("body.name".into());
            String::new()
        }
    };
    let endpoint = match object.get("endpoint") {
        Some(Value::String(value)) if !value.is_empty() && value.chars().count() <= 2000 => {
            match validate_endpoint(value) {
                Some(endpoint) if !endpoint.is_empty() => endpoint,
                _ => {
                    fields.push("body.endpoint".into());
                    String::new()
                }
            }
        }
        _ => {
            fields.push("body.endpoint".into());
            String::new()
        }
    };
    let model = match object.get("model") {
        Some(Value::String(value)) if value.chars().count() <= 100 && !value.trim().is_empty() => {
            value.trim().to_string()
        }
        _ => {
            fields.push("body.model".into());
            String::new()
        }
    };
    let protocol = match object.get("protocol") {
        None => "openai".to_string(),
        Some(Value::String(value)) if matches!(value.as_str(), "openai" | "anthropic" | "gemini") => value.clone(),
        _ => {
            fields.push("body.protocol".into());
            String::new()
        }
    };
    let json_mode = match object.get("json_mode") {
        None => true,
        Some(value) => match as_bool(value) {
            Some(value) => value,
            None => {
                fields.push("body.json_mode".into());
                true
            }
        },
    };
    let token_parameter = match object.get("token_parameter") {
        None => "max_tokens".to_string(),
        Some(Value::String(value))
            if value == "max_tokens" || value == "max_completion_tokens" =>
        {
            value.clone()
        }
        _ => {
            fields.push("body.token_parameter".into());
            String::new()
        }
    };
    let requires_key = match object.get("requires_key") {
        None => true,
        Some(value) => match as_bool(value) {
            Some(value) => value,
            None => {
                fields.push("body.requires_key".into());
                true
            }
        },
    };
    let price_per_picture = match price_per_picture_field(object.get("price_per_picture")) {
        Ok(price) => price,
        Err(()) => {
            fields.push("body.price_per_picture".into());
            None
        }
    };
    let api_key = match object.get("api_key") {
        None => String::new(),
        Some(Value::String(value)) if value.chars().count() <= 4096 => value.clone(),
        _ => {
            fields.push("body.api_key".into());
            String::new()
        }
    };
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            fields.push(format!("body.{key}"));
        }
    }
    if !fields.is_empty() {
        return Err(invalid_fields(&fields));
    }
    Ok(ConnectionBody {
        name,
        endpoint,
        model,
        protocol,
        json_mode,
        token_parameter,
        requires_key,
        price_per_picture,
        api_key,
    })
}

async fn connection_in_use(pool: &SqlitePool, connection_id: &str) -> bool {
    let rows = match sqlx::query("SELECT state, input FROM jobs ORDER BY created_at DESC LIMIT 100")
        .fetch_all(pool)
        .await
    {
        Ok(rows) => rows,
        Err(_) => return false,
    };
    for row in rows {
        let state: String = row.try_get("state").unwrap_or_default();
        if ["complete", "failed", "cancelled"].contains(&state.as_str()) {
            continue;
        }
        let raw: String = row.try_get("input").unwrap_or_default();
        let input: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
        if input
            .get("preferences")
            .and_then(|preferences| preferences.get("provider"))
            .and_then(Value::as_str)
            == Some(connection_id)
        {
            return true;
        }
    }
    false
}

async fn save_connection(
    pool: &SqlitePool,
    connection_id: &str,
    body: ConnectionBody,
    status: StatusCode,
) -> Response {
    if !body.api_key.is_empty() {
        let value = body.api_key.trim().to_string();
        if value.is_empty() || value.contains('\n') {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"detail": "Enter a valid API key."})),
            )
                .into_response();
        }
        let connection = connection_id.to_string();
        let saved = tokio::task::spawn_blocking(move || credentials::set(&connection, &value))
            .await
            .unwrap_or(Err(()));
        if saved.is_err() {
            return credential_store_error(
                "The operating-system credential store is unavailable. Use a protected service environment variable.",
            );
        }
    }
    let mut connection = json!({
        "name": body.name,
        "endpoint": body.endpoint,
        "model": body.model,
        "protocol": body.protocol,
        "json_mode": body.json_mode,
        "token_parameter": body.token_parameter,
        "requires_key": body.requires_key,
    });
    if let Some(price) = body.price_per_picture {
        connection["price_per_picture"] = json!(price);
    }
    let previous = load_settings(Some(pool)).await;
    let mut connections = previous
        .get("api_connections")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    connections.insert(connection_id.to_string(), connection.clone());
    let mut values = Map::new();
    values.insert("api_connections".into(), Value::Object(connections));
    for (key, value) in values {
        let result = sqlx::query(
            "INSERT INTO settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        )
        .bind(key)
        .bind(serde_json::to_string(&value).unwrap_or_else(|_| "{}".into()))
        .execute(pool)
        .await;
        if result.is_err() {
            return missing(StatusCode::SERVICE_UNAVAILABLE);
        }
    }
    (
        status,
        Json(json!({"id": connection_id, "connection": connection})),
    )
        .into_response()
}

async fn add_connection(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let connection = match connection_body(&body) {
        Ok(connection) => connection,
        Err(response) => return response,
    };
    let connection_id = format!("api_{}", random_hex(16));
    save_connection(pool, &connection_id, connection, StatusCode::CREATED).await
}

async fn edit_connection(
    State(state): State<AppState>,
    RoutePath(connection_id): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    if !provider_id(&connection_id) {
        return invalid_body("path.connection_id");
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let settings = load_settings(Some(pool)).await;
    if !settings
        .get("api_connections")
        .and_then(Value::as_object)
        .map_or(false, |connections| connections.contains_key(&connection_id))
    {
        return connection_not_found();
    }
    if connection_in_use(pool, &connection_id).await {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Finish or cancel jobs using this connection before changing or removing it."})),
        )
            .into_response();
    }
    let connection = match connection_body(&body) {
        Ok(connection) => connection,
        Err(response) => return response,
    };
    save_connection(pool, &connection_id, connection, StatusCode::OK).await
}

async fn delete_connection(
    State(state): State<AppState>,
    RoutePath(connection_id): RoutePath<String>,
) -> Response {
    if !provider_id(&connection_id) {
        return invalid_body("path.connection_id");
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let settings = load_settings(Some(pool)).await;
    let Some(mut connections) = settings.get("api_connections").and_then(Value::as_object).cloned() else {
        return connection_not_found();
    };
    if !connections.contains_key(&connection_id) {
        return connection_not_found();
    }
    if connection_in_use(pool, &connection_id).await {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Finish or cancel jobs using this connection before changing or removing it."})),
        )
            .into_response();
    }
    let removed = tokio::task::spawn_blocking({
        let connection_id = connection_id.clone();
        move || credentials::delete(&connection_id)
    })
    .await
    .unwrap_or(Err(()));
    if removed.is_err() {
        return credential_store_error(
            "The operating-system credential store could not remove this key.",
        );
    }
    connections.remove(&connection_id);
    let default_provider = if settings.get("provider").and_then(Value::as_str) == Some(connection_id.as_str()) {
        "codex".to_string()
    } else {
        settings
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("codex")
            .to_string()
    };
    let mut values = Map::new();
    values.insert("api_connections".into(), Value::Object(connections));
    if default_provider != settings.get("provider").and_then(Value::as_str).unwrap_or_default() {
        values.insert("provider".into(), json!(default_provider));
    }
    // Task F3: a removed connection is no longer the picture model provider; pictures go nowhere until the
    // owner chooses again.
    if settings.get("picture_provider").and_then(Value::as_str) == Some(connection_id.as_str()) {
        values.insert("picture_provider".into(), json!("off"));
    }
    for (key, value) in values {
        let raw = value.to_string();
        if let Err(error) = sqlx::query(
            "INSERT INTO settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        )
        .bind(&key)
        .bind(&raw)
        .execute(pool)
        .await
        {
            return (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response();
        }
    }
    Json(json!({"deleted": true, "default_provider": default_provider})).into_response()
}

fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

fn path_within(child: &Path, parent: &Path) -> bool {
    let child = path_key(child);
    let parent = path_key(parent);
    if child == parent {
        return true;
    }
    let prefix = if parent.ends_with('\\') || parent.ends_with('/') {
        parent
    } else {
        format!("{parent}{}", std::path::MAIN_SEPARATOR)
    };
    child.starts_with(&prefix)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn expand_user(raw: &str) -> PathBuf {
    if raw == "~" {
        if let Some(home) = home_dir() {
            return home;
        }
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(raw)
}

fn resolve_path(raw: &str) -> Option<PathBuf> {
    let expanded = expand_user(raw);
    let full = if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir().ok()?.join(expanded)
    };
    let mut out = PathBuf::new();
    for component in full.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

fn windows_path_ok(raw: &str) -> bool {
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return false;
    }
    if raw
        .chars()
        .skip(2)
        .any(|character| matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    for part in Path::new(raw).components().skip(1) {
        let text = part.as_os_str().to_string_lossy();
        if text.ends_with('.') || text.ends_with(' ') {
            return false;
        }
        let stem = text.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit()
                && stem.as_bytes()[3] != b'0');
        if reserved {
            return false;
        }
    }
    true
}

fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn copy_library_folder(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    let entries = std::fs::read_dir(source).map_err(|error| error.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if ["library.sqlite3", "library.sqlite3-wal", "library.sqlite3-shm"]
            .contains(&name.as_str())
            || name.starts_with(".writing-")
        {
            continue;
        }
        let path = entry.path();
        let metadata = std::fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
        if is_link(&metadata) {
            return Err(
                "The library contains a linked folder or file. Remove the link before changing folders."
                    .into(),
            );
        }
        let target = destination.join(&name);
        if metadata.is_dir() {
            copy_library_folder(&path, &target)?;
        } else if metadata.is_file() {
            std::fs::copy(&path, &target).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn rewrite_paths(value: &Value, old: &str, new: &str) -> Value {
    match value {
        Value::String(text) => {
            let prefix = format!("{old}\\");
            if text == old {
                Value::String(new.to_string())
            } else if let Some(rest) = text.strip_prefix(&prefix) {
                Value::String(format!("{new}\\{rest}"))
            } else {
                value.clone()
            }
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| rewrite_paths(item, old, new)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), rewrite_paths(item, old, new)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn rewrite_json_folder(folder: &Path, old: &str, new: &str) -> Result<(), String> {
    if !folder.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(folder).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            rewrite_json_folder(&path, old, new)?;
        } else if path.extension().and_then(|value| value.to_str()) == Some("json") {
            let text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
            let value: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
            let rewritten = rewrite_paths(&value, old, new);
            std::fs::write(
                &path,
                serde_json::to_string(&rewritten).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

async fn rewrite_database(path: &Path, old: &str, new: &str) -> Result<(), String> {
    use sqlx::ConnectOptions as _;

    let mut connection = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Delete)
        .busy_timeout(std::time::Duration::from_secs(15))
        .connect()
        .await
        .map_err(|error| error.to_string())?;
    let updated = async {
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut connection)
            .await
            .map_err(|error| error.to_string())?;
        for (table, columns, key) in [
            ("jobs", ["input", "approval"].as_slice(), "id"),
            ("checkpoints", ["value"].as_slice(), "rowid"),
            ("generations", ["metadata"].as_slice(), "id"),
        ] {
            let select = format!("SELECT {key} AS key_value,{} FROM {table}", columns.join(","));
            let rows = sqlx::query(&select)
                .fetch_all(&mut connection)
                .await
                .map_err(|error| error.to_string())?;
            for row in rows {
                for column in columns {
                    let raw: Option<String> = row
                        .try_get::<Option<String>, _>(*column)
                        .ok()
                        .flatten();
                    let Some(raw) = raw else {
                        continue;
                    };
                    let value: Value =
                        serde_json::from_str(&raw).map_err(|error| error.to_string())?;
                    let rewritten = rewrite_paths(&value, old, new);
                    let text =
                        serde_json::to_string(&rewritten).map_err(|error| error.to_string())?;
                    let sql = format!("UPDATE {table} SET {column}=? WHERE {key}=?");
                    let query = sqlx::query(&sql).bind(text);
                    let query = if key == "rowid" {
                        query.bind(row.try_get::<i64, _>("key_value").unwrap_or_default())
                    } else {
                        query.bind(row.try_get::<String, _>("key_value").unwrap_or_default())
                    };
                    query
                        .execute(&mut connection)
                        .await
                        .map_err(|error| error.to_string())?;
                }
            }
        }
        sqlx::query("COMMIT")
            .execute(&mut connection)
            .await
            .map_err(|error| error.to_string())?;
        Ok::<(), String>(())
    }
    .await;
    if updated.is_err() {
        let _ = sqlx::query("ROLLBACK").execute(&mut connection).await;
    }
    updated
}

fn remember_data_dir(folder: &Path) -> std::io::Result<()> {
    let directory = app_config_dir();
    std::fs::create_dir_all(&directory)?;
    let temporary = directory.join(format!(".library-{}", random_hex(8)));
    let text = serde_json::to_string(&json!({"library_folder": folder.display().to_string()}))
        .unwrap_or_else(|_| "{}".into());
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, directory.join("library-location.json"))
}

async fn relocate_locked(
    gate: &mut sqlx::SqliteConnection,
    old_root: &Path,
    target: &Path,
    temporary: &Path,
) -> Result<(), String> {
    use sqlx::ConnectOptions as _;

    let rows = sqlx::query("SELECT state, lease_owner FROM jobs")
        .fetch_all(&mut *gate)
        .await
        .map_err(|error| error.to_string())?;
    for row in rows {
        let state: String = row.try_get("state").unwrap_or_default();
        let lease: Option<String> = row.try_get("lease_owner").ok().flatten();
        if ACTIVE_STATES.contains(&state.as_str())
            || state == "queued"
            || state == "waiting_for_quota"
            || lease.is_some()
        {
            return Err(
                "Wait for processing to finish, or cancel running and queued jobs before changing the library folder."
                    .into(),
            );
        }
    }
    copy_library_folder(old_root, temporary)?;
    let snapshot = temporary.join("library.sqlite3");
    let mut source = SqliteConnectOptions::new()
        .filename(old_root.join("library.sqlite3"))
        .create_if_missing(false)
        .busy_timeout(std::time::Duration::from_secs(15))
        .connect()
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("VACUUM INTO ?")
        .bind(snapshot.to_string_lossy().to_string())
        .execute(&mut source)
        .await
        .map_err(|error| error.to_string())?;
    drop(source);
    let original_snapshot =
        old_root.join(format!("library-before-move-{}.sqlite3", random_hex(4)));
    std::fs::copy(&snapshot, &original_snapshot).map_err(|error| error.to_string())?;
    std::fs::write(
        old_root.join("LIBRARY_MOVED.txt"),
        format!(
            "Original library backup. To restore this copy, stop the app and worker, copy {} plus jobs/ into a new empty folder, rename the copied database library.sqlite3, then start with --data-dir pointing to that folder. The active library is now {}. API keys are stored separately.\n",
            original_snapshot
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
            target.display()
        ),
    )
    .map_err(|error| error.to_string())?;
    let old = old_root.to_string_lossy().to_string();
    let new = target.to_string_lossy().to_string();
    rewrite_database(&snapshot, &old, &new).await?;
    rewrite_json_folder(&temporary.join("jobs"), &old, &new)?;
    let mut check = SqliteConnectOptions::new()
        .filename(&snapshot)
        .create_if_missing(false)
        .connect()
        .await
        .map_err(|error| error.to_string())?;
    let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut check)
        .await
        .map_err(|error| error.to_string())?;
    drop(check);
    if integrity != "ok" {
        return Err("The copied library did not pass its integrity check.".into());
    }
    if target.exists() {
        std::fs::remove_dir(target).map_err(|_| {
            "Choose a new or empty folder. Existing files will not be replaced.".to_string()
        })?;
    }
    std::fs::rename(temporary, target).map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO library_location VALUES(?)")
        .bind(&new)
        .execute(&mut *gate)
        .await
        .map_err(|error| error.to_string())?;
    remember_data_dir(target).map_err(|error| error.to_string())?;
    Ok(())
}

/// The folder a library move copies into, next to the folder it will become: this prefix and random bytes as
/// lower-case hex digits (two digits each).
const COPY_PREFIX: &str = ".distill-copy-";
const COPY_ID_BYTES: usize = 8;

/// Removes the copy folders that an app left in `parent` when it was closed in the middle of a library move. Only a
/// real folder (not a file, not a link) of the exact name a move makes is removed.
fn remove_left_copies(parent: &Path) {
    let Ok(entries) = std::fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let ours = name
            .strip_prefix(COPY_PREFIX)
            .is_some_and(|rest| rest.len() == COPY_ID_BYTES * 2 && rest.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')));
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

async fn change_library_location(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let Some(object) = body.as_object() else {
        return invalid_body("body");
    };
    let mut fields: Vec<String> = Vec::new();
    for key in object.keys() {
        if key != "path" {
            fields.push(format!("body.{key}"));
        }
    }
    let path = match object.get("path") {
        Some(Value::String(value)) if !value.is_empty() && value.chars().count() <= 4096 => {
            value.clone()
        }
        _ => {
            fields.push("body.path".into());
            String::new()
        }
    };
    if !fields.is_empty() {
        return invalid_fields(&fields);
    }
    let old_root = state.storage();
    let raw = path.trim();
    let conflict = |message: String| {
        (
            StatusCode::CONFLICT,
            Json(json!({"detail": message.chars().take(500).collect::<String>()})),
        )
            .into_response()
    };
    if raw.is_empty() || !expand_user(raw).is_absolute() {
        return conflict("Enter a full folder path, such as D:\\MyLearningLibrary.".into());
    }
    if cfg!(windows) && !windows_path_ok(raw) {
        return conflict("Choose a valid local Windows folder path.".into());
    }
    let Some(target) = resolve_path(raw) else {
        return conflict("Choose a valid local Windows folder path.".into());
    };
    if path_key(&target) == path_key(&old_root) {
        let _ = remember_data_dir(&target);
        let storage = storage_info_value(&target);
        return Json(json!({
            "storage": storage,
            "previous_path": old_root.display().to_string(),
            "message": "Library folder saved. The original folder is kept as a backup. New pages use the selected folder.",
        }))
        .into_response();
    }
    if path_within(&target, &old_root) || path_within(&old_root, &target) {
        return conflict("Choose a separate folder outside the current library.".into());
    }
    let mut protected: Vec<PathBuf> = vec![
        app_config_dir(),
        home_dir().unwrap_or_default().join(".codex"),
        home_dir().unwrap_or_default().join(".ssh"),
    ];
    if let Ok(codex_home) = std::env::var("CODEX_HOME") {
        protected.push(PathBuf::from(codex_home));
    }
    if cfg!(windows) {
        for name in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
            if let Ok(value) = std::env::var(name) {
                protected.push(PathBuf::from(value));
            }
        }
        protected.push(
            std::env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join("Microsoft")
                .join("Credentials"),
        );
        protected.push(
            home_dir()
                .unwrap_or_default()
                .join("AppData")
                .join("Roaming")
                .join("Microsoft")
                .join("Credentials"),
        );
    }
    let anchor = target.parent().is_none();
    let blocked = anchor
        || home_dir().map_or(false, |home| path_key(&home) == path_key(&target))
        || protected.iter().any(|folder| {
            path_within(&target, folder) || path_within(folder, &target)
        });
    if blocked {
        return conflict(
            "Choose a dedicated library folder outside system, app configuration, and credential folders."
                .into(),
        );
    }
    if target.exists() {
        let empty = target
            .is_dir()
            && std::fs::read_dir(&target)
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(false);
        if !empty {
            return conflict(
                "Choose a new or empty folder. Existing files will not be replaced.".into(),
            );
        }
    }
    let Some(parent) = target.parent() else {
        return conflict("Choose a valid local Windows folder path.".into());
    };
    if std::fs::create_dir_all(parent).is_err() {
        return conflict("Choose a valid local Windows folder path.".into());
    }
    // A move runs alone, so a copy folder found here belongs to no running move.
    remove_left_copies(parent);
    let temporary = parent.join(format!("{COPY_PREFIX}{}", random_hex(COPY_ID_BYTES)));
    if std::fs::create_dir(&temporary).is_err() {
        return conflict("Choose a new or empty folder. Existing files will not be replaced.".into());
    }
    let mut gate = match pool.acquire().await {
        Ok(gate) => gate,
        Err(_) => {
            let _ = std::fs::remove_dir_all(&temporary);
            return missing(StatusCode::SERVICE_UNAVAILABLE);
        }
    };
    if sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *gate)
        .await
        .is_err()
    {
        let _ = std::fs::remove_dir_all(&temporary);
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    let outcome = relocate_locked(&mut gate, &old_root, &target, &temporary).await;
    if let Err(message) = outcome {
        let _ = sqlx::query("ROLLBACK").execute(&mut *gate).await;
        let _ = std::fs::remove_dir_all(&temporary);
        drop(gate);
        return conflict(message);
    }
    if sqlx::query("COMMIT").execute(&mut *gate).await.is_err() {
        drop(gate);
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    drop(gate);
    let Some(new_pool) = try_connect(&target.join("library.sqlite3")).await else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    state.set_library(Some(new_pool), target.clone());
    Json(json!({
        "storage": storage_info_value(&target),
        "previous_path": old_root.display().to_string(),
        "message": "Library folder saved. The original folder is kept as a backup. New pages use the selected folder.",
    }))
    .into_response()
}

async fn browse_library(State(state): State<AppState>) -> Response {
    static PICKER: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
    if !cfg!(windows) {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Folder browsing is available in the Windows local app. Enter a path here."})),
        )
            .into_response();
    }
    {
        let mut open = PICKER.lock().unwrap();
        if *open {
            return (
                StatusCode::CONFLICT,
                Json(json!({"detail": "A folder picker is already open."})),
            )
                .into_response();
        }
        *open = true;
    }
    let root = state.storage();
    let picked = tokio::task::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title("Choose your Distill library folder")
            .set_directory(&root)
            .pick_folder()
    })
    .await;
    *PICKER.lock().unwrap() = false;
    match picked {
        Ok(Some(path)) => Json(json!({"path": path.display().to_string()})).into_response(),
        Ok(None) => Json(json!({"path": null})).into_response(),
        Err(_) => (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Folder browsing did not finish. Enter the folder path instead."})),
        )
            .into_response(),
    }
}

fn storage_info_value(root: &Path) -> Value {
    json!({
        "path": root.display().to_string(),
        "size_bytes": directory_size(root),
        "database": "SQLite (no separate server)",
    })
}

async fn library(State(state): State<AppState>, Query(params): Query<BTreeMap<String, String>>) -> impl IntoResponse {
    let query = params.get("q").cloned().unwrap_or_default();
    let language = params.get("language").cloned().unwrap_or_default();
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return Json(json!({"generations": []}));
    };
    let rows = sqlx::query(
        "SELECT * FROM generations WHERE (?1='' OR language=?1) AND (?2='' OR title LIKE ?3 OR summary LIKE ?3) ORDER BY created_at DESC",
    )
    .bind(&language)
    .bind(&query)
    .bind(format!("%{query}%"))
    .fetch_all(pool)
    .await;
    let Ok(rows) = rows else {
        return Json(json!({"generations": []}));
    };
    let mut generations = Vec::new();
    for row in rows {
        generations.push(row_value(&row, &["metadata"], &[], &[]));
    }
    Json(json!({"generations": generations}))
}

const PREVIEW_SCRIPT: &str = "<script>addEventListener('message',event=>{const data=event.data;if(event.source!==parent||data?.type!=='distill-look')return;for(const[key,value]of Object.entries(data.colours||{}))if(/^[a-z0-9-]{1,20}$/.test(key)&&/^#[0-9a-f]{6}$/i.test(value))document.documentElement.style.setProperty('--'+key,value);});</script>";

const READER_POLICY: &str = "sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox; default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; font-src data:; object-src 'none'; base-uri 'none'";

fn page_look(page: &str) -> Option<&str> {
    let start = page.find("<html")?;
    let end = page[start..].find('>')? + start;
    let tag = &page[start..end];
    let mark = tag.find("data-look=\"")? + "data-look=\"".len();
    let rest = &tag[mark..];
    Some(&rest[..rest.find('"')?])
}

fn managed_path(root: &Path, relative: &str) -> Result<PathBuf, StatusCode> {
    let root = root.canonicalize().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let candidate = PathBuf::from(relative);
    let candidate = if candidate.is_absolute() { candidate } else { root.join(candidate) };
    let candidate = candidate.canonicalize().map_err(|_| StatusCode::GONE)?;
    if !candidate.starts_with(&root) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(candidate)
}

fn normalized_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Python `Path.resolve()` accepts a missing file, so canonicalize the nearest
/// existing ancestor and append the rest.
pub(crate) fn managed_target(root: &Path, relative: &str) -> Result<PathBuf, StatusCode> {
    let root = root.canonicalize().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let candidate = PathBuf::from(relative);
    let candidate = if candidate.is_absolute() { candidate } else { root.join(candidate) };
    let mut existing = candidate;
    let mut rest = Vec::new();
    while !existing.exists() {
        let Some(parent) = existing.parent().map(Path::to_path_buf) else {
            break;
        };
        if let Some(name) = existing.file_name() {
            rest.push(name.to_os_string());
        }
        existing = parent;
    }
    let mut resolved = existing.canonicalize().unwrap_or(existing);
    for name in rest.into_iter().rev() {
        resolved.push(name);
    }
    let resolved = normalized_path(&resolved);
    if !resolved.starts_with(&root) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(resolved)
}

async fn saved_page(pool: &SqlitePool, storage: &Path, id: &str) -> Result<(String, Value), StatusCode> {
    let row = sqlx::query("SELECT page_path, metadata FROM generations WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let relative: String = row.try_get("page_path").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let metadata: String = row.try_get("metadata").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let path = managed_path(storage, &relative)?;
    let bytes = std::fs::read(&path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => StatusCode::GONE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })?;
    let page = String::from_utf8(bytes).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let metadata: Value = serde_json::from_str(&metadata).unwrap_or(Value::Null);
    // A piece saved with internal ids in its review notes is drawn again from its records, so it reads in words
    // without a new model run; every other page is served as it was saved.
    let page = note_labels::redrawn(&path, &metadata, page);
    Ok((page, metadata))
}

fn replace_page_look(page: &str, name: &str) -> String {
    let Some(start) = page.find("<html") else {
        return page.to_string();
    };
    let Some(end) = page[start..].find('>') else {
        return page.to_string();
    };
    let end = start + end;
    let Some(mark) = page[start..end].find("data-look=\"") else {
        return page.to_string();
    };
    let value_start = start + mark + "data-look=\"".len();
    let Some(close) = page[value_start..end].find('"') else {
        return page.to_string();
    };
    let mut out = String::with_capacity(page.len());
    out.push_str(&page[..value_start]);
    out.push_str(name);
    out.push_str(&page[value_start + close..]);
    out
}

pub(crate) async fn with_custom_look(pool: Option<&SqlitePool>, page: String) -> String {
    render_look(pool, page, None, None).await
}

async fn render_look(
    pool: Option<&SqlitePool>,
    mut page: String,
    forced: Option<&str>,
    fonts: Option<&BTreeMap<String, String>>,
) -> String {
    let Some(deck_look) = page_look(&page).map(str::to_string) else {
        return page;
    };
    let name = forced.unwrap_or(&deck_look).to_string();
    if name != deck_look {
        page = replace_page_look(&page, &name);
    }
    let assets: Value = serde_json::from_str(include_str!("look-assets.json")).unwrap_or(Value::Null);
    let Some(block) = assets.get("blocks").and_then(|blocks| blocks.get(&name)).and_then(Value::as_str) else {
        return page;
    };
    let mut changes = match pool {
        Some(pool) => sqlx::query("SELECT changes FROM looks WHERE id = ?")
            .bind(&name)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get::<String, _>("changes").ok())
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .unwrap_or(Value::Null),
        None => Value::Null,
    };
    if let Some(fonts) = fonts {
        if !changes.is_object() {
            changes = json!({});
        }
        if let Some(object) = changes.as_object_mut() {
            for kind in fonts.keys() {
                object.shift_remove(kind);
            }
            for (kind, font) in fonts {
                if !font.is_empty() {
                    object.insert(kind.clone(), json!(font));
                }
            }
        }
    }
    let mut light = changes.get("light").and_then(Value::as_object).cloned().unwrap_or_default();
    let dark = changes.get("dark").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut selected = Vec::new();
    for kind in ["display", "sans"] {
        let designed = assets
            .get("designed")
            .and_then(|looks| looks.get(&name))
            .and_then(|look| look.get(kind))
            .and_then(Value::as_str);
        let stack = match changes.get(kind).and_then(Value::as_str) {
            Some(font) => {
                let Some(stack) = font_stack(&assets, kind, font) else {
                    return page;
                };
                light.insert(kind.to_string(), Value::String(stack.to_string()));
                stack
            }
            None => match designed {
                Some(stack) => stack,
                None => return page,
            },
        };
        selected.push(stack.to_string());
    }
    let declarations = |tokens: &Map<String, Value>| -> Option<String> {
        let mut parts = Vec::new();
        for (key, value) in tokens {
            let value = value.as_str()?;
            if key != "display" && key != "sans" {
                let valid_key = assets
                    .get("designed")
                    .and_then(|looks| looks.get(&name))
                    .and_then(|look| look.get("light"))
                    .and_then(|light| light.get(key))
                    .is_some();
                let valid_color =
                    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit());
                if !valid_key || !valid_color {
                    return None;
                }
            }
            parts.push(format!("--{key}:{value}"));
        }
        Some(parts.join(";"))
    };
    let mut css = String::new();
    let family = "Bricolage Grotesque";
    if selected.iter().any(|stack| stack.contains(&format!("\"{family}\"")))
        && !page.contains(&format!("font-family:\"{family}\";src:"))
    {
        if let Some(face) = assets.get("embedded").and_then(|fonts| fonts.get(family)).and_then(Value::as_str) {
            css.push_str(face);
        }
    }
    css.push_str(block);
    if !light.is_empty() {
        let Some(body) = declarations(&light) else {
            return page;
        };
        css.push_str(&format!(":root[data-look={name}]{{{body}}}"));
    }
    if !dark.is_empty() {
        let Some(body) = declarations(&dark) else {
            return page;
        };
        css.push_str(&format!("@media screen{{:root[data-look={name}][data-theme=dark]{{{body}}}}}"));
    }
    css.push_str("@media print{:root[data-look]{--paper:var(--surface)}}");
    page.replacen("</head>", &format!("<style id=\"look\">{css}</style></head>"), 1)
}

fn missing(status: StatusCode) -> axum::response::Response {
    let message = match status {
        StatusCode::NOT_FOUND => "This saved page was not found.",
        StatusCode::GONE => "The saved page file is missing. Restore a backup or generate a new page.",
        StatusCode::FORBIDDEN => "Artifact path is outside managed storage",
        _ => "The library database is unavailable.",
    };
    (status, Json(json!({"detail": message}))).into_response()
}

/// Python's `LookChange` model, then `look_changes`: only what differs from the look as designed is
/// kept. A refused change lists every failing field, as FastAPI does.
fn look_change_value(look: &str, body: &Value) -> Result<Value, Vec<String>> {
    let details = look_assets();
    let designed = details
        .get("looks")
        .and_then(Value::as_array)
        .and_then(|looks| looks.iter().find(|entry| entry.get("id").and_then(Value::as_str) == Some(look)))
        .and_then(|entry| entry.get("designed"))
        .ok_or_else(|| vec!["path.look".to_string()])?;
    let object = body.as_object().ok_or_else(|| vec!["body".to_string()])?;
    let mut fields = Vec::new();
    for key in object.keys() {
        if !["light", "dark", "display", "sans"].contains(&key.as_str()) {
            fields.push(format!("body.{key}"));
        }
    }
    let mut changes = Map::new();
    for mode in ["light", "dark"] {
        let Some(values) = object.get(mode) else {
            continue;
        };
        let Some(values) = values.as_object() else {
            fields.push(format!("body.{mode}"));
            continue;
        };
        let designed_mode = designed.get(mode).and_then(Value::as_object).cloned().unwrap_or_default();
        let mut kept = Map::new();
        for (key, value) in values {
            if !designed_mode.contains_key(key) {
                fields.push(format!("body.{mode}.{key}.[key]"));
            }
            let text = value.as_str().unwrap_or_default();
            let valid = text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|byte| byte.is_ascii_hexdigit());
            if !valid {
                fields.push(format!("body.{mode}.{key}"));
                continue;
            }
            let designed_value = designed_mode.get(key).and_then(Value::as_str).unwrap_or_default();
            if !text.eq_ignore_ascii_case(designed_value) {
                kept.insert(key.clone(), json!(text.to_lowercase()));
            }
        }
        if !kept.is_empty() {
            changes.insert(mode.into(), Value::Object(kept));
        }
    }
    for kind in ["display", "sans"] {
        let Some(value) = object.get(kind) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let Some(stack) = value.as_str().and_then(|font| font_stack(details, kind, font)) else {
            fields.push(format!("body.{kind}"));
            continue;
        };
        if Some(stack) != designed.get(kind).and_then(Value::as_str) {
            changes.insert(kind.into(), value.clone());
        }
    }
    if !fields.is_empty() {
        return Err(fields);
    }
    Ok(Value::Object(changes))
}

async fn read_looks(State(state): State<AppState>) -> impl IntoResponse {
    Json(look_details_value(state.pool().as_ref()).await)
}

async fn save_look(State(state): State<AppState>, RoutePath(look): RoutePath<String>, Json(body): Json<Value>) -> impl IntoResponse {
    let known = look_assets()
        .get("looks")
        .and_then(Value::as_array)
        .map_or(false, |looks| looks.iter().any(|entry| entry.get("id").and_then(Value::as_str) == Some(look.as_str())));
    if !known {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "This slide look was not found."}))).into_response();
    }
    let changes = match look_change_value(&look, &body) {
        Ok(value) => value,
        Err(fields) => return invalid_fields(&fields),
    };
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let result = if changes.as_object().map_or(true, |object| object.is_empty()) {
        sqlx::query("DELETE FROM looks WHERE id = ?").bind(&look).execute(pool).await
    } else {
        let raw = serde_json::to_string(&changes).unwrap_or_else(|_| "{}".into());
        sqlx::query(
            "INSERT INTO looks(id, changes, updated_at) VALUES(?, ?, ?) ON CONFLICT(id) DO UPDATE SET changes=excluded.changes, updated_at=excluded.updated_at",
        )
        .bind(&look)
        .bind(raw)
        .bind(utcnow())
        .execute(pool)
        .await
    };
    if result.is_err() {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    let mut response = look_details_value(Some(pool)).await;
    response["swatches"] = looks_value(Some(pool)).await;
    Json(response).into_response()
}

async fn reset_look(State(state): State<AppState>, RoutePath(look): RoutePath<String>) -> impl IntoResponse {
    let known = look_assets()
        .get("looks")
        .and_then(Value::as_array)
        .map_or(false, |looks| looks.iter().any(|entry| entry.get("id").and_then(Value::as_str) == Some(look.as_str())));
    if !known {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "This slide look was not found."}))).into_response();
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    if sqlx::query("DELETE FROM looks WHERE id = ?").bind(&look).execute(pool).await.is_err() {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    }
    let mut response = look_details_value(Some(pool)).await;
    response["swatches"] = looks_value(Some(pool)).await;
    Json(response).into_response()
}

async fn generation_metadata(pool: &SqlitePool, id: &str) -> Result<Value, StatusCode> {
    let row = sqlx::query("SELECT metadata FROM generations WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let metadata: String = row.try_get("metadata").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(serde_json::from_str(&metadata).unwrap_or(Value::Null))
}

async fn preview_look(
    State(state): State<AppState>,
    RoutePath((look, id)): RoutePath<(String, String)>,
    Query(params): Query<BTreeMap<String, String>>,
) -> impl IntoResponse {
    let known = look_assets()
        .get("looks")
        .and_then(Value::as_array)
        .map_or(false, |looks| looks.iter().any(|entry| entry.get("id").and_then(Value::as_str) == Some(look.as_str())));
    if !known {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "This slide look was not found."}))).into_response();
    }
    let mut fonts = BTreeMap::new();
    for kind in ["display", "sans"] {
        if let Some(value) = params.get(kind) {
            if !value.is_empty() && font_stack(look_assets(), kind, value).is_none() {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({"detail": "Check the form values and try again.", "fields": [format!("query.{kind}")]})),
                )
                    .into_response();
            }
            fonts.insert(kind.to_string(), value.clone());
        }
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let metadata = match generation_metadata(pool, &id).await {
        Ok(value) => value,
        Err(status) => return missing(status),
    };
    if metadata.get("output_format").and_then(Value::as_str) != Some("lecture") {
        return (
            StatusCode::CONFLICT,
            Json(json!({"detail": "Only lecture slides can preview a look."})),
        )
            .into_response();
    }
    let page = match saved_page(pool, &state.storage(), &id).await {
        Ok((page, _)) => page,
        Err(status) => return missing(status),
    };
    let page = render_look(Some(pool), page, Some(&look), Some(&fonts)).await;
    let page = page.replacen("</body>", &format!("{PREVIEW_SCRIPT}</body>"), 1);
    ([(header::CONTENT_SECURITY_POLICY, READER_POLICY)], Html(page)).into_response()
}

async fn generation_page(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> impl IntoResponse {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    match saved_page(pool, &state.storage(), &id).await {
        Ok((page, _)) => {
            let page = with_custom_look(Some(pool), page).await;
            ([(header::CONTENT_SECURITY_POLICY, READER_POLICY)], Html(page)).into_response()
        }
        Err(status) => missing(status),
    }
}

async fn generation_export(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> impl IntoResponse {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    match saved_page(pool, &state.storage(), &id).await {
        Ok((page, metadata)) => {
            let page = renderer::for_export(&with_custom_look(Some(pool), page).await);
            let lecture = metadata.get("output_format").and_then(Value::as_str) == Some("lecture");
            let prefix = if lecture { "lecture-slides-" } else { "learning-page-" };
            let safe: String = id.chars().take(8).collect();
            let name = format!("attachment; filename=\"{prefix}{safe}.html\"");
            ([(header::CONTENT_DISPOSITION, name)], Html(page)).into_response()
        }
        Err(status) => missing(status),
    }
}

async fn generation_record(pool: &SqlitePool, id: &str) -> Result<Value, StatusCode> {
    let row = sqlx::query("SELECT title, page_path, metadata FROM generations WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let title: String = row.try_get("title").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let page_path: String = row.try_get("page_path").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let metadata: String = row.try_get("metadata").map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(json!({
        "id": id,
        "title": title,
        "page_path": page_path,
        "metadata": serde_json::from_str(&metadata).unwrap_or(Value::Null),
    }))
}

async fn lecture_generation(
    state: &AppState,
    id: &str,
    message: &str,
) -> Result<(SqlitePool, Value), Response> {
    let Some(pool) = state.pool() else {
        return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
    };
    let generation = generation_record(&pool, id).await.map_err(missing)?;
    if generation
        .get("metadata")
        .and_then(|metadata| metadata.get("output_format"))
        .and_then(Value::as_str)
        != Some("lecture")
    {
        return Err(detail_error(StatusCode::CONFLICT, message));
    }
    Ok((pool, generation))
}

fn deck_route_error(error: deck_edits::DeckFailure, read: &str) -> Response {
    match error {
        deck_edits::DeckFailure::Edit(error) => detail_error(
            StatusCode::from_u16(error.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            &error.message,
        ),
        deck_edits::DeckFailure::Read(_) => detail_error(StatusCode::GONE, read),
    }
}

fn valid_version(value: &str) -> bool {
    value.len() == 16
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_span(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    let Some((start, end)) = value.split_once(':') else {
        return false;
    };
    (1..=5).contains(&start.chars().count())
        && start.bytes().all(|byte| byte.is_ascii_digit())
        && (1..=5).contains(&end.chars().count())
        && end.bytes().all(|byte| byte.is_ascii_digit())
}

fn slide_changes(
    value: Option<&Value>,
    path: &str,
    required: bool,
) -> Result<Vec<Value>, Response> {
    let Some(value) = value else {
        if required {
            return Err(invalid_fields(&[path.to_string()]));
        }
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err(invalid_fields(&[path.to_string()]));
    };
    if (required && items.is_empty()) || items.len() > 600 {
        return Err(invalid_fields(&[path.to_string()]));
    }
    for (index, item) in items.iter().enumerate() {
        let item_path = format!("{path}.{index}");
        let Some(map) = item.as_object() else {
            return Err(invalid_fields(&[item_path]));
        };
        for key in map.keys() {
            if !["field", "span", "text"].contains(&key.as_str()) {
                return Err(invalid_fields(&[format!("{item_path}.{key}")]));
            }
        }
        match map.get("field").and_then(Value::as_str) {
            Some(field) if !field.is_empty() && field.chars().count() <= 80 => {}
            _ => return Err(invalid_fields(&[format!("{item_path}.field")])),
        }
        if let Some(span) = map.get("span") {
            match span.as_str() {
                Some(span) if valid_span(span) => {}
                _ => return Err(invalid_fields(&[format!("{item_path}.span")])),
            }
        }
        match map.get("text").and_then(Value::as_str) {
            Some(text) if text.chars().count() <= 4000 => {}
            _ => return Err(invalid_fields(&[format!("{item_path}.text")])),
        }
    }
    Ok(items.clone())
}

fn number_in(value: &Value, low: i64, high: i64) -> bool {
    value
        .as_i64()
        .map(|number| number >= low && number <= high)
        .unwrap_or(false)
}

fn pair_of_numbers(value: &Value) -> bool {
    value
        .as_array()
        .map(|items| {
            items.len() == 2
                && items
                    .iter()
                    .all(|item| item.as_i64().is_some() || item.as_u64().is_some())
        })
        .unwrap_or(false)
}

fn slide_op(value: &Value) -> Result<Value, Response> {
    let Some(map) = value.as_object() else {
        return Err(invalid_fields(&["body.op".into()]));
    };
    let mut fields = Vec::new();
    for key in map.keys() {
        if !["type", "slide", "slides", "to", "part", "index", "layout", "picture", "list", "from", "gap", "frame", "unit", "by", "on"].contains(&key.as_str()) {
            fields.push(format!("body.op.{key}"));
        }
    }
    if map.get("type").and_then(Value::as_str).map_or(true, |kind| {
        !["hide", "show", "delete", "duplicate", "move", "add", "layout", "undo", "redo", "picture_set", "picture_clear", "reorder", "offset", "reset", "add_block"]
            .contains(&kind)
    }) {
        fields.push("body.op.type".into());
    }
    // A picture is named by its id, and only to put it on a slide (change `ai-illustrations`, task I1).
    let sets_picture = map.get("type").and_then(Value::as_str) == Some("picture_set");
    match map.get("picture") {
        Some(Value::String(id)) if sets_picture && models::is_picture_id(id) => {}
        None if !sets_picture => {}
        _ => fields.push("body.op.picture".into()),
    }
    deck_blocks::check_op(map, &mut fields);
    for key in ["slide", "to"] {
        if let Some(value) = map.get(key) {
            if !value.is_null() && !pair_of_numbers(value) {
                fields.push(format!("body.op.{key}"));
            }
        }
    }
    // A block move names its slides as a list of [part, place] pairs (RM-D10); a deck holds far fewer than 200.
    if let Some(value) = map.get("slides") {
        if !value.as_array().map_or(false, |slides| !slides.is_empty() && slides.len() <= 200 && slides.iter().all(pair_of_numbers)) {
            fields.push("body.op.slides".into());
        }
    }
    for key in ["part", "index"] {
        if let Some(value) = map.get(key) {
            if !value.is_null() && !number_in(value, 0, 99) {
                fields.push(format!("body.op.{key}"));
            }
        }
    }
    if let Some(value) = map.get("layout") {
        if !value.is_null()
            && !value.as_str().map_or(false, |layout| {
                ["points", "steps", "compare", "columns", "table", "timeline", "pyramid", "funnel", "stats", "quote", "picture"]
                    .contains(&layout)
            })
        {
            fields.push("body.op.layout".into());
        }
    }
    if !fields.is_empty() {
        return Err(invalid_fields(&fields));
    }
    Ok(Value::Object(map.clone()))
}

/// The removals and title changes not saved yet, which travel with a save or a structure edit as
/// text changes do. Their places are checked against the deck when they are applied.
fn pending_body(map: &Map<String, Value>, fields: &mut Vec<String>) -> deck_edits::Pending {
    let mut pending = deck_edits::Pending::default();
    match map.get("removals") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items))
            if items.len() <= 600
                && items.iter().all(|item| item.as_str().is_some_and(|place| !place.is_empty() && place.len() <= 80)) =>
        {
            pending.removals = items.iter().filter_map(Value::as_str).map(str::to_string).collect();
        }
        Some(_) => fields.push("body.removals".into()),
    }
    match map.get("titles") {
        None | Some(Value::Null) => {}
        Some(Value::Object(titles))
            if titles.len() <= 600 && titles.iter().all(|(place, hidden)| place.len() <= 80 && hidden.is_boolean()) =>
        {
            pending.titles = titles.clone();
        }
        Some(_) => fields.push("body.titles".into()),
    }
    pending
}

fn edits_body(body: &Value) -> Result<(String, Vec<Value>, deck_edits::Pending), Response> {
    let Some(map) = body.as_object() else {
        return Err(invalid_body("body"));
    };
    let mut fields = Vec::new();
    for key in map.keys() {
        if !["version", "changes", "removals", "titles"].contains(&key.as_str()) {
            fields.push(format!("body.{key}"));
        }
    }
    let version = match map.get("version").and_then(Value::as_str) {
        Some(value) if valid_version(value) => value.to_string(),
        _ => {
            fields.push("body.version".into());
            String::new()
        }
    };
    let pending = pending_body(map, &mut fields);
    // A save needs something to save: a text change, a removal or a title change.
    let changes = match slide_changes(map.get("changes"), "body.changes", pending.is_empty()) {
        Ok(changes) => changes,
        Err(response) => return Err(response),
    };
    if !fields.is_empty() {
        return Err(invalid_fields(&fields));
    }
    Ok((version, changes, pending))
}

fn structure_body(body: &Value) -> Result<(String, Vec<Value>, deck_edits::Pending, Value), Response> {
    let Some(map) = body.as_object() else {
        return Err(invalid_body("body"));
    };
    let mut fields = Vec::new();
    for key in map.keys() {
        if !["version", "changes", "removals", "titles", "op"].contains(&key.as_str()) {
            fields.push(format!("body.{key}"));
        }
    }
    let pending = pending_body(map, &mut fields);
    let version = match map.get("version").and_then(Value::as_str) {
        Some(value) if valid_version(value) => value.to_string(),
        _ => {
            fields.push("body.version".into());
            String::new()
        }
    };
    let changes = match slide_changes(map.get("changes"), "body.changes", false) {
        Ok(changes) => changes,
        Err(response) => return Err(response),
    };
    let op = match map.get("op") {
        Some(value) => match slide_op(value) {
            Ok(op) => op,
            Err(response) => return Err(response),
        },
        None => {
            fields.push("body.op".into());
            Value::Null
        }
    };
    if !fields.is_empty() {
        return Err(invalid_fields(&fields));
    }
    Ok((version, changes, pending, op))
}

fn slide_query(value: &str) -> bool {
    let Some((part, place)) = value.split_once('.') else {
        return false;
    };
    (1..=2).contains(&part.chars().count())
        && part.bytes().all(|byte| byte.is_ascii_digit())
        && (1..=2).contains(&place.chars().count())
        && place.bytes().all(|byte| byte.is_ascii_digit())
}

async fn slides_edit(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let (pool, generation) = match lecture_generation(
        &state,
        &id,
        "Only lecture slides can be edited.",
    )
    .await
    {
        Ok(found) => found,
        Err(response) => return response,
    };
    match deck_edits::edit_page(Some(&pool), &state.storage(), &generation).await {
        Ok(page) => (
            [(header::CONTENT_SECURITY_POLICY, READER_POLICY)],
            Html(page),
        )
            .into_response(),
        Err(error) => deck_route_error(
            error,
            "The saved slides cannot be read again, so they cannot be edited.",
        ),
    }
}

async fn save_slides(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    let (pool, generation) = match lecture_generation(
        &state,
        &id,
        "Only lecture slides can be edited.",
    )
    .await
    {
        Ok(found) => found,
        Err(response) => return response,
    };
    let (version, changes, pending) = match edits_body(&body) {
        Ok(values) => values,
        Err(response) => return response,
    };
    match deck_edits::save_edits(
        Some(&pool),
        &state.storage(),
        &generation,
        &version,
        &changes,
        &pending,
    )
    .await
    {
        Ok(()) => Json(json!({"saved": changes.len() + pending.removals.len() + pending.titles.len()})).into_response(),
        Err(error) => deck_route_error(
            error,
            "The saved slides cannot be read again, so they cannot be edited.",
        ),
    }
}

async fn edit_structure(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    let (pool, generation) = match lecture_generation(
        &state,
        &id,
        "Only lecture slides can be edited.",
    )
    .await
    {
        Ok(found) => found,
        Err(response) => return response,
    };
    let (version, changes, pending, op) = match structure_body(&body) {
        Ok(values) => values,
        Err(response) => return response,
    };
    match deck_structure::structure(
        Some(&pool),
        &state.storage(),
        &generation,
        &version,
        &changes,
        &pending,
        &op,
    )
    .await
    {
        Ok(result) => Json(result).into_response(),
        Err(error) => deck_route_error(
            error,
            "The saved slides cannot be read again, so they cannot be edited.",
        ),
    }
}

/// Ask the AI for slides at an insert bar's place (AC-S6): a worker job in the queue like any AI
/// work, with the provider that wrote the deck and the same paid-use approval. The job puts the
/// slides in itself, as an edit step Undo takes out; it runs later, so it checks the records
/// version again and adds nothing if the deck changed. The edit page saves its unsaved work
/// before it asks, so the version it sends is the deck as the person sees it.
async fn add_slides(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    let (pool, generation) = match lecture_generation(&state, &id, "Only lecture slides can have slides added.").await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let Some(map) = body.as_object() else {
        return invalid_body("body");
    };
    let mut fields: Vec<String> = map
        .keys()
        .filter(|key| {
            !["version", "part", "at", "content", "paid_usage_approved", "changes", "removals", "titles"].contains(&key.as_str())
        })
        .map(|key| format!("body.{key}"))
        .collect();
    let pending = pending_body(map, &mut fields);
    let changes = match slide_changes(map.get("changes"), "body.changes", false) {
        Ok(changes) => changes,
        Err(response) => return response,
    };
    let version = map.get("version").and_then(Value::as_str).filter(|value| valid_version(value));
    if version.is_none() {
        fields.push("body.version".into());
    }
    for key in ["part", "at"] {
        if !map.get(key).is_some_and(|value| number_in(value, 0, 99)) {
            fields.push(format!("body.{key}"));
        }
    }
    let content = map.get("content").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    if content.is_empty() || content.chars().count() > 4000 {
        fields.push("body.content".into());
    }
    let paid = match map.get("paid_usage_approved") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => {
            fields.push("body.paid_usage_approved".into());
            false
        }
    };
    if !fields.is_empty() {
        return invalid_fields(&fields);
    }
    let (mut version, part, at) = (
        version.unwrap_or_default().to_string(),
        map["part"].as_u64().unwrap_or(0) as usize,
        map["at"].as_u64().unwrap_or(0) as usize,
    );
    let running = sqlx::query(
        "SELECT 1 FROM jobs WHERE json_extract(input,'$.kind')='slide_add' AND json_extract(input,'$.generation_id')=? AND state NOT IN ('complete','failed','cancelled') LIMIT 1",
    )
    .bind(&id)
    .fetch_optional(&pool)
    .await;
    match running {
        Ok(Some(_)) => {
            return detail_error(StatusCode::CONFLICT, "Slides are already being added to this deck. Wait for them, or cancel that job.")
        }
        Ok(None) => {}
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    }
    let unreadable = "The saved slides cannot be read again, so slides cannot be added.";
    let Ok(deck) = share::deck_path(&state.storage(), &generation) else {
        return detail_error(StatusCode::GONE, unreadable);
    };
    let folder = deck.parent().map(Path::to_path_buf).unwrap_or_default();
    match deck_edits::records_version(&folder) {
        Ok(current) if current == version => {}
        Ok(_) => return detail_error(StatusCode::CONFLICT, "These slides changed in another window. Cancel, then edit them again."),
        Err(_) => return detail_error(StatusCode::GONE, unreadable),
    }
    let Ok((_, _, lecture, _)) = share::deck_records(&folder) else {
        return detail_error(StatusCode::GONE, unreadable);
    };
    if let Err(error) = deck_edits::check_point(&lecture, part, at) {
        return deck_route_error(deck_edits::DeckFailure::Edit(error), unreadable);
    }
    // The provider that wrote the deck writes its new slides, with the same paid-use gate.
    let preferences = match piece_preferences(&state, &pool, &id, paid).await {
        Ok(preferences) => preferences,
        Err(response) => return response,
    };
    // The job runs later and the edit page then opens again, so work not saved yet is saved now, after every check,
    // as one edit step, with the same checks as Save. Its removals never take a whole slide, so
    // the place the page showed is still the plan's.
    if !changes.is_empty() || !pending.is_empty() {
        if let Err(error) = deck_edits::save_edits(Some(&pool), &state.storage(), &generation, &version, &changes, &pending).await {
            return deck_route_error(error, unreadable);
        }
        version = deck_edits::records_version(&folder).unwrap_or_default();
    }
    let title = generation.get("title").and_then(Value::as_str).unwrap_or("these slides");
    let input = json!({
        "kind": "slide_add", "generation_id": id, "title": format!("Adding slides to {title}"), "deck_title": title,
        "version": version, "part": part, "at": at, "content": content, "preferences": preferences,
    });
    queue_edit_job(&pool, &input).await
}

/// Work for a saved piece uses the provider that made the piece, with the same paid-use approval.
pub(crate) async fn piece_preferences(state: &AppState, pool: &SqlitePool, id: &str, paid: bool) -> Result<Map<String, Value>, Response> {
    let Ok(Some(row)) = sqlx::query("SELECT job_id, provider FROM generations WHERE id=?").bind(id).fetch_optional(pool).await else {
        return Err(missing(StatusCode::SERVICE_UNAVAILABLE));
    };
    let job_id: String = row.try_get("job_id").unwrap_or_default();
    let provider: String = row.try_get("provider").unwrap_or_else(|_| "codex".into());
    let original = job_row(pool, &job_id).await.ok().flatten();
    let made_with = original
        .as_ref()
        .and_then(|job| job.pointer("/input/preferences"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(|| {
            let mut values = Map::new();
            values.insert("provider".into(), json!(provider));
            values
        });
    resolve_preferences(state, made_with, paid).await
}

/// Puts the AI work of an editor in the queue and answers with its job.
async fn queue_edit_job(pool: &SqlitePool, input: &Value) -> Response {
    let Ok(new_id) = create_job_row(pool, input, "queued").await else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let _ = sqlx::query("UPDATE jobs SET progress=? WHERE id=?")
        .bind(json!({"stage": "queued", "message": "Waiting for the worker. Other AI work runs first."}).to_string())
        .bind(&new_id)
        .execute(pool)
        .await;
    match job_row(pool, &new_id).await {
        Ok(Some(job)) => (StatusCode::CREATED, Json(json!({"job": job}))).into_response(),
        _ => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// The look a deck shows in: its metadata's, or the fallback the engine draws it in when that names none.
async fn deck_look_get(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let (_, generation) = match lecture_generation(&state, &id, "Only lecture slides have a look.").await {
        Ok(found) => found,
        Err(response) => return response,
    };
    match share::deck_path(&state.storage(), &generation) {
        Ok(deck) => Json(json!({"look": share::deck_look(&generation, &deck)})).into_response(),
        Err(_) => detail_error(StatusCode::GONE, "The saved slides cannot be read again."),
    }
}

/// Draw one deck again in another look (AC-S3).
async fn deck_look_put(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Json(body): Json<Value>,
) -> Response {
    let (pool, generation) = match lecture_generation(&state, &id, "Only lecture slides have a look.").await {
        Ok(found) => found,
        Err(response) => return response,
    };
    let look = match body.as_object() {
        Some(map) if map.keys().all(|key| key == "look") => map.get("look").and_then(Value::as_str),
        _ => None,
    };
    let Some(look) = look else {
        return invalid_fields(&["body.look".into()]);
    };
    if !renderer::SLIDE_THEMES.contains(&look) {
        return detail_error(StatusCode::UNPROCESSABLE_ENTITY, "This slide look is not known.");
    }
    match deck_edits::change_look(&pool, &state.storage(), &generation, look).await {
        Ok(()) => Json(json!({"look": look})).into_response(),
        Err(error) => deck_route_error(error, "The saved slides cannot be read again, so their look cannot change."),
    }
}

async fn slide_layout_options(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Query(params): Query<BTreeMap<String, String>>,
) -> Response {
    let (_, generation) = match lecture_generation(
        &state,
        &id,
        "Only lecture slides can be edited.",
    )
    .await
    {
        Ok(found) => found,
        Err(response) => return response,
    };
    let Some(slide) = params.get("slide") else {
        return invalid_fields(&["query.slide".into()]);
    };
    if !slide_query(slide) {
        return invalid_fields(&["query.slide".into()]);
    }
    match deck_structure::layout_options(&state.storage(), &generation, slide) {
        Ok(options) => Json(json!({"slide": slide, "options": options})).into_response(),
        Err(error) => deck_route_error(
            error,
            "The saved slides cannot be read again, so they cannot be edited.",
        ),
    }
}

async fn slide_layout_preview(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Query(params): Query<BTreeMap<String, String>>,
) -> Response {
    let (pool, generation) = match lecture_generation(
        &state,
        &id,
        "Only lecture slides can be edited.",
    )
    .await
    {
        Ok(found) => found,
        Err(response) => return response,
    };
    let Some(slide) = params.get("slide") else {
        return invalid_fields(&["query.slide".into()]);
    };
    if !slide_query(slide) {
        return invalid_fields(&["query.slide".into()]);
    }
    let Some(layout) = params.get("layout") else {
        return invalid_fields(&["query.layout".into()]);
    };
    if ![
        "points", "steps", "compare", "columns", "table", "timeline", "pyramid", "funnel",
        "stats", "quote", "picture",
    ]
    .contains(&layout.as_str())
    {
        return invalid_fields(&["query.layout".into()]);
    }
    match deck_structure::layout_preview(&state.storage(), &generation, slide, layout) {
        Ok(page) => {
            let page = with_custom_look(Some(&pool), page).await;
            (
                [(header::CONTENT_SECURITY_POLICY, READER_POLICY)],
                Html(page),
            )
                .into_response()
        }
        Err(error) => deck_route_error(
            error,
            "The saved slides cannot be read again, so they cannot be previewed.",
        ),
    }
}

async fn export_slides(
    State(state): State<AppState>,
    RoutePath(id): RoutePath<String>,
    Query(params): Query<BTreeMap<String, String>>,
) -> Response {
    let (pool, generation) = match lecture_generation(
        &state,
        &id,
        "Only lecture slides can be exported as PDF or pictures.",
    )
    .await
    {
        Ok(found) => found,
        Err(response) => return response,
    };
    let Some(format) = params.get("format") else {
        return invalid_fields(&["query.format".into()]);
    };
    if format != "pdf" && format != "png" {
        return invalid_fields(&["query.format".into()]);
    }
    let slide = params.get("slide").map(String::as_str).unwrap_or("all");
    if slide != "all"
        && slide != "summary"
        && !((1..=3).contains(&slide.chars().count())
            && slide.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return invalid_fields(&["query.slide".into()]);
    }
    let scale = match params.get("scale") {
        None => 1,
        Some(value) => match value.parse::<u32>() {
            Ok(number) if (1..=3).contains(&number) => number,
            _ => return invalid_fields(&["query.scale".into()]),
        },
    };
    let theme = params.get("theme").map(String::as_str).unwrap_or("light");
    if theme != "light" && theme != "dark" {
        return invalid_fields(&["query.theme".into()]);
    }
    let release = match release_copy::wanted(&params) {
        Ok(release) => release,
        Err(response) => return response,
    };
    let relative = generation
        .get("page_path")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let path = match managed_target(&state.storage(), relative) {
        Ok(path) => path,
        Err(status) => return missing(status),
    };
    if !path.is_file() {
        return detail_error(
            StatusCode::GONE,
            "The saved slides are missing. Make them again to export them.",
        );
    }
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            return detail_error(
                StatusCode::GONE,
                "The saved slides are missing. Make them again to export them.",
            )
        }
    };
    let page = match String::from_utf8(bytes) {
        Ok(page) => page,
        Err(_) => return missing(StatusCode::INTERNAL_SERVER_ERROR),
    };
    // The same words as the page on screen (see `saved_page`).
    let metadata = generation.get("metadata").cloned().unwrap_or(Value::Null);
    let page = if release {
        match release_copy::of_piece(&state.storage(), &generation) {
            Ok(page) => page,
            Err(_) => return detail_error(StatusCode::GONE, release_copy::UNREADABLE),
        }
    } else {
        note_labels::redrawn(&path, &metadata, page)
    };
    let page = with_custom_look(Some(&pool), page).await;
    let count = slide_export::slide_count(&page);
    let wanted: Vec<usize> = if slide == "all" {
        (1..=count).collect()
    } else if slide == "summary" {
        match slide_export::summary_end(&page) {
            Some(end) => (1..=end.min(count)).chain((end < count).then_some(count)).collect(),
            None => {
                return detail_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "This deck does not open with a short version. Export all of its slides, or one of them.",
                )
            }
        }
    } else {
        vec![slide.parse::<usize>().unwrap_or(0)]
    };
    if wanted.iter().any(|number| *number < 1 || *number > count) {
        return detail_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("This deck has {count} slides shown; slide {slide} is not one of them."),
        );
    }
    let mut name = slide_export::file_name(
        generation
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    if release {
        name.push_str("-release");
    }
    let rendered = if format == "pdf" {
        let pages = match slide {
            "all" => slide_export::Pages::All,
            "summary" => slide_export::Pages::Short(slide_export::summary_end(&page).unwrap_or(count)),
            _ => slide_export::Pages::One(wanted[0]),
        };
        match slide_export::render_pdf(&page, pages, theme, None).await {
            Ok(data) => {
                let filename = match pages {
                    slide_export::Pages::One(number) => format!("{name}-slide-{number:02}.pdf"),
                    slide_export::Pages::Short(_) => format!("{name}-summary.pdf"),
                    slide_export::Pages::All => format!("{name}.pdf"),
                };
                Ok(("application/pdf", filename, data))
            }
            Err(error) => Err(error),
        }
    } else {
        match slide_export::render_png(&page, &wanted, scale, theme, None).await {
            Ok(pictures) if pictures.len() == 1 => {
                let number = wanted[0];
                Ok((
                    "image/png",
                    format!("{name}-slide-{number:02}.png"),
                    pictures[0].1.clone(),
                ))
            }
            Ok(pictures) => match slide_export::pictures_zip(&pictures, &name) {
                Ok(data) => Ok(("application/zip", format!("{name}-{}.zip", if slide == "summary" { "summary" } else { "slides" }), data)),
                Err(error) => Err(error),
            },
            Err(error) => Err(error),
        }
    };
    match rendered {
        Ok((kind, filename, data)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, kind.to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{filename}\""),
                ),
            ],
            data,
        )
            .into_response(),
        Err(error) => detail_error(
            StatusCode::from_u16(error.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            &error.message,
        ),
    }
}

fn sum_tokens(entries: &[Value], primary: &str, fallback: &str) -> Option<Value> {
    let mut total = 0f64;
    let mut found = false;
    for entry in entries {
        let Some(value) = entry.get(primary).or_else(|| entry.get(fallback)) else {
            continue;
        };
        let Some(number) = value.as_f64() else {
            continue;
        };
        if number >= 0.0 {
            total += number;
            found = true;
        }
    }
    found.then(|| {
        if total.fract() == 0.0 {
            json!(total as i64)
        } else {
            json!(total)
        }
    })
}

async fn generation_details(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> impl IntoResponse {
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let row = match sqlx::query("SELECT provider, model, metadata FROM generations WHERE id = ?")
        .bind(&id)
        .fetch_optional(pool)
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return missing(StatusCode::NOT_FOUND),
        Err(_) => return missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    let provider: String = row.try_get("provider").unwrap_or_default();
    let model: String = row.try_get("model").unwrap_or_default();
    let metadata: String = row.try_get("metadata").unwrap_or_default();
    let metadata: Value = serde_json::from_str(&metadata).unwrap_or(Value::Null);
    let record = metadata
        .get("generation_path")
        .and_then(Value::as_str)
        .and_then(|path| managed_path(&state.storage(), path).ok())
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or(Value::Null);
    let entries: Vec<Value> = record
        .get("usage")
        .and_then(Value::as_array)
        .map(|usage| usage.iter().filter(|entry| entry.is_object()).cloned().collect())
        .unwrap_or_default();
    let record_model = record.get("model").and_then(Value::as_str).filter(|value| !value.is_empty());
    let selected_model = record_model
        .map(str::to_string)
        .or_else(|| (!model.is_empty()).then(|| model.clone()))
        .unwrap_or_else(|| "Provider default".into());
    let cached: Vec<String> = record
        .get("cached_stages")
        .and_then(Value::as_array)
        .map(|stages| stages.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let mut order: Vec<String> = Vec::new();
    for entry in &entries {
        let name = entry.get("stage").and_then(Value::as_str).unwrap_or("unknown").to_string();
        if !order.contains(&name) {
            order.push(name);
        }
    }
    let stages: Vec<Value> = order
        .iter()
        .map(|name| {
            let group: Vec<Value> = entries
                .iter()
                .filter(|entry| entry.get("stage").and_then(Value::as_str).unwrap_or("unknown") == name)
                .cloned()
                .collect();
            let input = sum_tokens(&group, "input_tokens", "prompt_tokens");
            let output = sum_tokens(&group, "output_tokens", "completion_tokens");
            let total = match (input.as_ref().and_then(Value::as_f64), output.as_ref().and_then(Value::as_f64)) {
                (None, None) => None,
                (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
            };
            json!({
                "stage": name, "calls": group.len(), "input_tokens": input, "output_tokens": output,
                "total_tokens": total.map(|value| json!(value as i64)),
                "reused": cached.iter().any(|saved| saved == name),
            })
        })
        .collect();
    Json(json!({
        "stages": stages,
        "reused_stages": cached,
        "provider": provider,
        "provider_name": metadata.get("provider_name").cloned().unwrap_or(Value::Null),
        "model": selected_model,
        "duration_seconds": record.get("duration_seconds").cloned().unwrap_or(Value::Null),
        "usage_records": entries.len(),
        "input_tokens": sum_tokens(&entries, "input_tokens", "prompt_tokens"),
        "output_tokens": sum_tokens(&entries, "output_tokens", "completion_tokens"),
        "usage_scope": "Available usage records from the latest processing run. Earlier checkpoint work may not be included.",
        "subscription_allowance": "Unknown",
        "billed_cost": "Unavailable",
    }))
    .into_response()
}

async fn ytdlp_status(
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let check = query
        .get("check")
        .map(|value| matches!(value.to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on"))
        .unwrap_or(false);
    Json(downloader::status(check).await)
}

async fn ffmpeg_status() -> impl IntoResponse {
    Json(ffmpeg::status())
}

/// The same install a job starts by itself when FFmpeg is missing, started by hand from Settings.
async fn ffmpeg_install() -> Response {
    if ffmpeg::installing() {
        return detail_error(StatusCode::CONFLICT, "FFmpeg is already being installed.");
    }
    match ffmpeg::ensure(|_| {}, || false).await {
        Ok(()) => Json(ffmpeg::status()).into_response(),
        Err(error) => detail_error(StatusCode::BAD_GATEWAY, &error.message),
    }
}

async fn ytdlp_update(State(state): State<AppState>) -> Response {
    if let Some(pool) = state.pool() {
        let rows = sqlx::query("SELECT state FROM jobs")
            .fetch_all(&pool)
            .await
            .unwrap_or_default();
        let busy = rows.iter().any(|row| {
            matches!(
                row.try_get::<String, _>("state").as_deref(),
                Ok("retrieving") | Ok("transcribing")
            )
        });
        if busy {
            return detail_error(
                StatusCode::CONFLICT,
                "Wait for the current caption or audio download to finish, then update yt-dlp.",
            );
        }
    }
    if state
        .ytdlp_updating
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return detail_error(StatusCode::CONFLICT, "An update of yt-dlp is already running.");
    }
    let result = downloader::update().await;
    state
        .ytdlp_updating
        .store(false, std::sync::atomic::Ordering::SeqCst);
    match result {
        Ok(extra) => {
            let mut status = downloader::status(false).await;
            if let (Some(status), Some(extra)) = (status.as_object_mut(), extra.as_object()) {
                for (key, value) in extra {
                    status.insert(key.clone(), value.clone());
                }
            }
            Json(status).into_response()
        }
        Err(error) => {
            let suffix = error
                .diagnostics
                .get("error_lines")
                .and_then(Value::as_array)
                .and_then(|lines| lines.last())
                .and_then(Value::as_str)
                .map(|line| format!(" {line}"))
                .unwrap_or_default();
            detail_error(
                StatusCode::BAD_GATEWAY,
                &format!("{}{}", error.message, suffix),
            )
        }
    }
}

/// Listens on the wanted port of this computer, or on any free one when another program holds it (or Windows keeps
/// it back), so that the app always starts.
async fn listen(wanted: u16) -> std::io::Result<tokio::net::TcpListener> {
    match tokio::net::TcpListener::bind(("127.0.0.1", wanted)).await {
        Err(error) if wanted != 0 => {
            eprintln!("port {wanted} is not free ({error}); settings kept in the window do not show this time");
            tokio::net::TcpListener::bind(("127.0.0.1", 0)).await
        }
        bound => bound,
    }
}

struct Options {
    ui_dir: PathBuf,
    exit_on_stdin_close: bool,
    /// 0 lets the system choose; the desktop shell reads it from `READY <port>`.
    port: u16,
}

fn parse_options(mut args: impl Iterator<Item = String>) -> Options {
    let mut options = Options {
        ui_dir: PathBuf::from("ui"),
        exit_on_stdin_close: false,
        port: 0,
    };
    while let Some(arg) = args.next() {
        if arg == "--ui" {
            if let Some(value) = args.next() {
                options.ui_dir = PathBuf::from(value);
            }
        } else if arg == "--exit-on-stdin-close" {
            options.exit_on_stdin_close = true;
        } else if arg == "--port" {
            options.port = args.next().and_then(|value| value.parse().ok()).unwrap_or(0);
        }
    }
    options
}

/// Closing the last connection folds the write-ahead log into library.sqlite3,
/// as Python leaves it (brief risk 20.5). The shell waits 3 s, so this is bounded.
/// A running job keeps its lease and is claimed again when the lease ends.
async fn close_library(state: &AppState) {
    if let Some(pool) = state.pool() {
        let _ = tokio::time::timeout(std::time::Duration::from_millis(1500), pool.close()).await;
    }
}

/// Every route behind the local guard. Tests drive this same router.
fn build_router(state: AppState, ui_dir: &Path) -> Router {
    let index = ui_dir.join("index.html");
    let index_token = state.token.clone();
    let router = Router::new()
        .route("/api/health", get(health))
        .route("/api/formats", get(read_formats))
        .route("/api/local-files/pick", post(pick_local_file))
        .route("/api/local-files/{id}", post(local_file_info))
        .route("/api/local-import", post(local_import).layer(middleware::from_fn(join_header)))
        .route("/api/settings", get(settings_get).put(settings_put))
        .route("/api/models", get(models_get))
        .route("/api/estimate", post(estimate_post))
        .route("/api/looks", get(read_looks))
        .route("/api/looks/{look}", put(save_look).delete(reset_look))
        .route("/api/looks/{look}/preview/{id}", get(preview_look))
        .route("/api/library", get(library))
        .route("/api/library/browse", post(browse_library))
        .route("/api/library/location", put(change_library_location))
        .route("/api/credentials/{provider}", put(save_credential).delete(remove_credential))
        .route("/api/connections", post(add_connection))
        .route("/api/connections/{connection_id}", put(edit_connection).delete(delete_connection))
        .route("/api/jobs", get(jobs).post(new_job))
        .route("/api/import", post(import_transcript).layer(axum::extract::DefaultBodyLimit::disable()).layer(middleware::from_fn(join_header)))
        .route("/api/jobs/{id}/import", post(recover_import).layer(axum::extract::DefaultBodyLimit::disable()))
        .route("/api/audio-import", post(audio_import).layer(axum::extract::DefaultBodyLimit::disable()).layer(middleware::from_fn(join_header)))
        .route("/api/jobs/{id}", get(read_job))
        .route("/api/jobs/{id}/cancel", post(cancel_job))
        .route("/api/jobs/{id}/retry", post(retry_job))
        .route("/api/jobs/{id}/approve", post(approve_job))
        .route("/api/jobs/{id}/audio", axum::routing::delete(delete_job_audio))
        .route("/api/generations/{id}", axum::routing::delete(delete_generation))
        .route("/api/backup", post(backup_library))
        .route("/api/generations/{id}/page", get(generation_page))
        .route("/api/generations/{id}/page/reading", get(page_edit_routes::page_reading))
        .route("/api/generations/{id}/page/edit", get(page_edit_routes::page_edit))
        .route("/api/generations/{id}/page/edits", put(page_edit_routes::page_save))
        .route("/api/generations/{id}/page/step", post(page_edit_routes::page_step))
        .route("/api/generations/{id}/ask", post(ask_routes::ask))
        .route("/api/generations/{id}/ask/apply", post(ask_routes::apply))
        .route("/api/generations/{id}/ask/accept", post(ask_routes::accept))
        .route("/api/generations/{id}/original", get(originals::show))
        .route("/api/generations/{id}/export", get(release_copy::export))
        .route("/api/generations/{id}/release", get(release_copy::state_get).put(release_copy::state_put))
        .route("/api/generations/{id}/reviewed", put(reviewed::set))
        .route("/api/generations/{id}/last-stop", get(last_stop::get).put(last_stop::set))
        .route("/api/generations/{id}/details", get(generation_details))
        .route("/api/generations/{id}/slides/edit", get(slides_edit))
        .route("/api/generations/{id}/slides", put(save_slides))
        .route("/api/generations/{id}/slides/structure", post(edit_structure))
        .route("/api/generations/{id}/slides/add", post(add_slides))
        .route("/api/generations/{id}/slides/picture", get(slide_picture::picture_status).post(slide_picture::picture_make))
        .route("/api/video", get(video::routes::available))
        .route(
            "/api/video/music",
            get(video::routes::tracks).post(video::routes::keep_own).layer(axum::extract::DefaultBodyLimit::disable()),
        )
        .route("/api/generations/{id}/video", get(video::routes::status).post(video::routes::make))
        .route("/api/generations/{id}/video/{format}", get(video::routes::file))
        .route("/api/generations/{id}/slides/picture/cancel", post(slide_picture::picture_cancel))
        .route("/api/generations/{id}/look", get(deck_look_get).put(deck_look_put))
        .route("/api/generations/{id}/slides/layout-options", get(slide_layout_options))
        .route("/api/generations/{id}/slides/layout-preview", get(slide_layout_preview))
        .route("/api/generations/{id}/slides/export", get(export_slides))
        .route("/api/tools/yt-dlp", get(ytdlp_status))
        .route("/api/tools/yt-dlp/update", post(ytdlp_update))
        .route("/api/tools/ffmpeg", get(ffmpeg_status))
        .route("/api/tools/ffmpeg/install", post(ffmpeg_install))
        .route("/api/tools/speech-engine", get(speech::routes::status))
        .route("/api/tools/speech-engine/update", post(speech::routes::update))
        .route("/api/tools/speech-engine/previous", post(speech::routes::previous))
        .route("/api/tools/speech-engine/gpu", post(speech::routes::graphics_card))
        .route("/api/tools/speech-models", get(speech::routes::model_list))
        .route("/api/tools/speech-models/{id}", axum::routing::delete(speech::routes::model_remove))
        .route("/api/tools/speech-models/{id}/download", post(speech::routes::model_download));
    // Task F3: the route that starts the test-only picture job exists only in test-fixtures builds.
    #[cfg(feature = "test-fixtures")]
    let router = router
        .route("/api/_test/screen-read-job", post(test_hooks::create_screen_read_job))
        // Task F4b: a YouTube job with its captions fixed, run through the real screen step with fake tools.
        .route("/api/_test/screen-job", post(test_hooks::create_screen_job))
        .route("/api/_test/screen-card", post(test_hooks::change_screen_card))
        // Change local-sources-r2, T4: a queued job for the pages of a PDF that are to be read as pictures.
        .route("/api/_test/pdf-pages-job", post(test_hooks::create_pdf_pages_job))
        .route("/api/_test/screen-piece", post(test_hooks::create_screen_piece))
        .route("/api/_test/page-piece", post(test_page_piece::create))
        .route("/api/_test/digest-piece", post(test_digest_piece::create))
        // Task I1 of change ai-illustrations: a lecture deck that holds picture slides, drawn by code.
        .route("/api/_test/picture-piece", post(test_hooks::create_picture_piece))
        // Change local-sources: the picker's next answer, and a file kept as the shell's pipe keeps a dropped one.
        .route("/api/_test/next-pick", post(test_hooks::next_pick))
        // Change summary-video, T5: what the stand-in for the voice service answers next, and what it received.
        .route("/api/_test/voice", get(test_voice_service::received).post(test_voice_service::steer))
        // The same change, T3: videos that are made with no browser and no FFmpeg.
        .route("/api/_test/video", get(test_video::report).post(test_video::steer))
        .route("/api/_test/local-file", post(test_hooks::keep_local_file));
    router
        // The headless browser that draws a summary video. Its key stands in the address (`video::draw::route`).
        .merge(video::draw::route::router())
        .route(
            "/",
            get(move || {
                let index = index.clone();
                let token = index_token.clone();
                async move {
                    match std::fs::read_to_string(&index) {
                        Ok(html) => Html(html.replace("__CSRF_TOKEN__", &token)).into_response(),
                        Err(error) => (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response(),
                    }
                }
            }),
        )
        .nest_service("/static", ServeDir::new(&ui_dir))
        .layer(middleware::from_fn_with_state(state.clone(), local_guard))
        .with_state(state)
}

/// Takes the engine's stdin for the stop watcher and gives the process NUL as stdin.
/// A tool started later inherits NUL: on Windows a child that shares a pipe on which
/// this process keeps a blocking read can itself block at start-up until that read
/// ends, which made every yt-dlp call time out in the desktop app (T5).
#[cfg(windows)]
fn take_stdin() -> Box<dyn std::io::Read + Send> {
    use std::os::windows::io::{FromRawHandle, IntoRawHandle};
    use windows_sys::Win32::System::Console::{GetStdHandle, SetStdHandle, STD_INPUT_HANDLE};
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE};
    let Ok(null) = std::fs::File::open("NUL") else {
        eprintln!("tools share the engine's stdin: NUL could not be opened");
        return Box::new(std::io::stdin());
    };
    unsafe {
        let original = GetStdHandle(STD_INPUT_HANDLE);
        if original.is_null() || original == INVALID_HANDLE_VALUE {
            return Box::new(std::io::stdin());
        }
        let null = null.into_raw_handle();
        if SetStdHandle(STD_INPUT_HANDLE, null as _) == 0 {
            eprintln!("tools share the engine's stdin: {}", std::io::Error::last_os_error());
            drop(std::fs::File::from_raw_handle(null));
            return Box::new(std::io::stdin());
        }
        // Tools must not even hold a copy of the watched pipe in their handle table.
        SetHandleInformation(original, HANDLE_FLAG_INHERIT, 0);
        Box::new(std::fs::File::from_raw_handle(original as _))
    }
}

#[cfg(not(windows))]
fn take_stdin() -> Box<dyn std::io::Read + Send> {
    Box::new(std::io::stdin())
}

#[tokio::main]
async fn main() {
    // The PDF reader child process (change local-sources-r2): it opens no library, so it runs before everything else.
    pdf_text::run_worker_if_requested();
    speech::print_version_if_requested();
    version::print_if_requested();
    // First of all, before any folder or database is opened or created: a test build never runs on a real library.
    #[cfg(feature = "test-fixtures")]
    test_guard::enforce();
    let Options {
        ui_dir,
        exit_on_stdin_close,
        port,
    } = parse_options(std::env::args().skip(1));
    // Test builds only: a one-shot that writes the spec pages and ends, before anything else starts.
    #[cfg(feature = "test-fixtures")]
    test_pages::run_if_requested();
    // Before any tool starts: tools end with the engine, shell or no shell.
    if let Err(error) = process_guard::contain_children() {
        eprintln!("tools may outlive the engine: {error}");
    }    // A picture call that was cut short by a killed engine leaves its folder, with a frame in it, in the temporary
    // folder: remove such folders now (only those of the exact name of a call, and older than any live call).
    providers::sweep_left_over_calls();
    video::draw::sweep_left_over_profiles();
    // Before any tool starts: tools must not share the stdin we watch (T5).
    let stop_signal = exit_on_stdin_close.then(take_stdin);

    let mut storage = data_dir();
    let pool = open_pool(&storage).await;
    if let Some(active) = pool.as_ref() {
        let moved = sqlx::query("SELECT destination FROM library_location LIMIT 1")
            .fetch_optional(active)
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get::<String, _>("destination").ok());
        if let Some(destination) = moved {
            if Path::new(&destination).join("library.sqlite3").is_file() {
                storage = PathBuf::from(destination);
            }
        }
    }
    if pool.is_none() {
        eprintln!("library database unavailable at {}", storage.display());
    }
    // Test builds only: fills an empty library before the worker or the server can use it.
    #[cfg(feature = "test-fixtures")]
    test_seed::run_if_requested(pool.as_ref(), &storage).await;
    let mut random = [0u8; 32];
    getrandom::getrandom(&mut random).expect("random token");
    let token: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let state = AppState {
        library: std::sync::Arc::new(std::sync::RwLock::new((pool, storage))),
        library_gate: Default::default(),
        token,
        ytdlp_updating: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        illustrations: Default::default(),
        local_files: Default::default(),
        video: Default::default(),
    };
    // The worker stays off until the analysis pipeline is ported; the desktop
    // shell turns it on when that ships.
    let worker_enabled = std::env::var("DISTILL_WORKER")
        .map(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false);
    if worker_enabled {
        WORKER_ON.store(true, std::sync::atomic::Ordering::Relaxed);
        worker::start(state.clone());
    }

    // Under the desktop shell, the engine's picker and the handle routes answer (change local-sources).
    state.local_files.set_desktop(exit_on_stdin_close);
    let app = build_router(state.clone(), &ui_dir);

    let listener = listen(port).await.expect("bind");
    let port = listener.local_addr().unwrap().port();
    video::draw::served_at(port);
    println!("READY {port}");
    use std::io::Write;
    std::io::stdout().flush().ok();

    if let Some(stop_signal) = stop_signal {
        // The desktop shell holds our stdin open and drops it to ask for a clean stop. While it is open, the shell
        // writes one `LOCAL-FILE <id> <path>` line for each file dropped on the window (change local-sources).
        let (closed, stdin_closed) = tokio::sync::oneshot::channel::<()>();
        let handles = state.local_files.clone();
        std::thread::spawn(move || {
            local_files::read_pipe(stop_signal, &handles);
            let _ = closed.send(());
        });
        let state = state.clone();
        tokio::spawn(async move {
            let _ = stdin_closed.await;
            close_library(&state).await;
            std::process::exit(0);
        });
    }

    axum::serve(listener, app).await.expect("serve");
}


#[cfg(test)]
mod startup_tests {
    use super::*;

    fn options(args: &[&str]) -> Options {
        parse_options(args.iter().map(|arg| arg.to_string()))
    }

    /// Y1: only a YouTube fetch stores the video's metadata; an imported file has none of it.
    #[test]
    fn an_imported_file_has_no_video_metadata() {
        let srt = "1\n00:00:01,000 --> 00:00:03,000\nHello there\n";
        for (data, name) in [(srt, "talk.srt"), ("Plain text talk.", "talk.txt")] {
            let source = parse_import(data.as_bytes(), name, Map::new()).unwrap();
            let metadata = source["metadata"].as_object().unwrap();
            for key in ["duration", "upload_date", "description", "description_note", "chapters", "author_chapters", "heatmap"] {
                assert!(!metadata.contains_key(key), "{name}: {key}");
            }
        }
    }

    #[test]
    fn defaults_to_any_free_port() {
        let parsed = options(&[]);
        assert_eq!(parsed.port, 0);
        assert_eq!(parsed.ui_dir, PathBuf::from("ui"));
        assert!(!parsed.exit_on_stdin_close);
    }

    #[test]
    fn reads_the_port_ui_and_stdin_switches() {
        let parsed = options(&["--ui", "web", "--port", "18791", "--exit-on-stdin-close"]);
        assert_eq!(parsed.port, 18791);
        assert_eq!(parsed.ui_dir, PathBuf::from("web"));
        assert!(parsed.exit_on_stdin_close);
    }

    /// Settings must not start yt-dlp: a load would wait for the process (T1).
    #[test]
    fn settings_find_ytdlp_without_running_it() {
        let folder = std::env::temp_dir().join(format!("distill-ytdlp-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        let marker = folder.join("ran.txt");
        let launcher = folder.join("yt-dlp.cmd");
        std::fs::write(&launcher, format!("@echo ran> \"{}\"
@exit /b 1
", marker.display())).unwrap();
        std::env::set_var("DISTILL_YTDLP", &launcher);
        let tools = tool_status();
        std::env::remove_var("DISTILL_YTDLP");
        let ran = marker.exists();
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(tools["yt-dlp"], true);
        assert!(!ran, "Settings started yt-dlp");
    }

    #[tokio::test]
    async fn keeps_the_wanted_port_and_takes_another_when_it_is_held() {
        let held = listen(0).await.unwrap();
        let wanted = held.local_addr().unwrap().port();
        let other = listen(wanted).await.unwrap();
        assert_ne!(other.local_addr().unwrap().port(), wanted);
        drop((held, other));
        assert_eq!(listen(wanted).await.unwrap().local_addr().unwrap().port(), wanted);
    }

    #[test]
    fn ignores_an_invalid_port() {
        assert_eq!(options(&["--port", "x"]).port, 0);
        assert_eq!(options(&["--port"]).port, 0);
    }
}
