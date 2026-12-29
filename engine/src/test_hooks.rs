//! Hooks for the browser-test server (`tests_app/browser-server.js`).
//!
//! Decision D-02: this module exists only in builds with the `test-fixtures`
//! feature, and even there it acts only when `DISTILL_TEST_FIXTURES=1`.
//! It mirrors `tests_app/browser_server.py`: the AI provider is the authored
//! semantic fixture, caption retrieval fails without a network request, and
//! credentials live in memory so tests never touch Credential Manager (D-01).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use crate::downloader::CaptionError;
use crate::providers::{Cancelled, PictureAnswer, PictureCall, PictureCapability, Provider, ProviderError};

pub const SWITCH: &str = "DISTILL_TEST_FIXTURES";

pub fn enabled() -> bool {
    switch_on(std::env::var(SWITCH).ok().as_deref())
}

fn switch_on(value: Option<&str>) -> bool {
    value == Some("1")
}

/// Stands in for the keyring stub in `browser_server.py`.
#[derive(Default)]
pub struct MemoryCredentials(Mutex<HashMap<String, String>>);

impl MemoryCredentials {
    pub fn get(&self, provider: &str) -> Option<String> {
        self.0.lock().ok()?.get(provider).cloned()
    }

    pub fn set(&self, provider: &str, value: &str) -> Result<(), ()> {
        self.0
            .lock()
            .map_err(|_| ())?
            .insert(provider.to_string(), value.to_string());
        Ok(())
    }

    pub fn delete(&self, provider: &str) -> Result<bool, ()> {
        Ok(self.0.lock().map_err(|_| ())?.remove(provider).is_some())
    }
}

pub fn credentials() -> &'static MemoryCredentials {
    static STORE: OnceLock<MemoryCredentials> = OnceLock::new();
    STORE.get_or_init(MemoryCredentials::default)
}

/// `browser_server.py::no_captions`: no network request is made.
pub fn no_captions() -> CaptionError {
    CaptionError {
        code: "no_captions".into(),
        message: "Authored browser fixture: no captions. No network request was made.".into(),
        languages: Vec::new(),
        retry_after: None,
        diagnostics: Value::Null,
    }
}

/// `SemanticFixtureProvider`. An unknown contract gets an empty object, which
/// the pipeline rejects, as the Python fixture's AssertionError fails the job.
pub fn fixture_provider(cancelled: Option<Cancelled>) -> Provider {
    Provider::fixture(|prompt: &str, schema: &Value| {
        crate::fixture_provider::semantic_response(prompt, schema).unwrap_or_else(|| json!({}))
    })
    .with_cancelled(cancelled)
}

/// Task F3: the picture provider of the browser-test server. It is the provider the Settings chose, built
/// the real way, so its capability to read pictures is the real one; but it never opens a connection: the
/// picture call is answered here with one fixed reading. Used only by the test-only `screen_read_test` job.
pub fn picture_provider(settings: &Map<String, Value>) -> Result<Provider, ProviderError> {
    let real = crate::providers::make_provider(&Value::Object(settings.clone()), None)?;
    let can_read = real.picture_capability() == PictureCapability::Yes;
    Ok(Provider::picture_fixture(&real.name, &real.model, can_read, |call: &PictureCall| {
        // A page of a PDF (change local-sources-r2, T4): the answer names the picture that was really sent, so that a test
        // sees a JPEG of the width the app draws.
        if call.instruction == crate::pdf_pages::INSTRUCTION {
            let (width, height) = jpeg_size(call.jpeg).unwrap_or((0, 0));
            return PictureAnswer::WithUsage(
                json!({"text": format!("Fixture page picture: JPEG {width}x{height}, {} bytes.\n\nSecond paragraph of the fixture page.", call.jpeg.len())}).to_string(),
                json!({"prompt_tokens": 1459, "completion_tokens": 300}),
            );
        }
        PictureAnswer::WithUsage(
            json!({"kind": "table", "title": "Authored fixture frame", "items": [
                {"text": "Quý 1: 4,2 tỷ đồng", "label": "Quý 1", "number": "4,2", "unit": "tỷ đồng",
                 "struck_out": false, "marked_rejected": false, "certain": true, "qualifiers": []}
            ]})
            .to_string(),
            json!({"prompt_tokens": 1459, "completion_tokens": 1611}),
        )
    })
    // The fixture sits where the real connection points, so the gate sees the real address.
    .at_endpoint(&real.endpoint()))
}

/// The width and the height of a JPEG, from its first frame header.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 9 < bytes.len() && bytes.get(at) == Some(&0xFF) {
        let marker = bytes[at + 1];
        let length = u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]) as usize;
        if matches!(marker, 0xC0 | 0xC1 | 0xC2) {
            return Some((u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]) as u32, u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]) as u32));
        }
        at += 2 + length;
    }
    None
}

/// `POST /api/_test/screen-read-job`: creates a queued `screen_read_test` job. Body (all optional):
/// `{"frame_count": 3, "duration_seconds": 3600}`. Answers 404 unless the test switch is on.
pub async fn create_screen_read_job(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let input = json!({
        "kind": "screen_read_test",
        "title": "Picture reading test",
        "preferences": crate::load_settings(Some(pool)).await,
        "frame_count": body.get("frame_count").and_then(Value::as_u64).unwrap_or(3).min(100),
        "duration_seconds": body.get("duration_seconds").and_then(Value::as_f64),
    });
    match crate::create_job_row(pool, &input, first_state(&body)).await {
        Ok(id) => {
            hold_old_card(pool, &id, &body).await;
            Json(json!({"id": id})).into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// `"old_card": {frames, provider, label, model, endpoint}` makes the job wait with the card that a job held
/// before the question "ask before sending pictures" was removed: such jobs can still be in a library.
fn first_state(body: &Value) -> &'static str {
    if body.get("old_card").is_some() { "awaiting_approval" } else { "queued" }
}

async fn hold_old_card(pool: &sqlx::SqlitePool, id: &str, body: &Value) {
    let Some(old) = body.get("old_card") else { return };
    let text = |key: &str| old[key].as_str().unwrap_or_default().to_string();
    let target = crate::screen_read::Target { provider: text("provider"), label: text("label"), model: text("model"), endpoint: text("endpoint") };
    let price = crate::load_settings(Some(pool)).await.get("picture_price").cloned();
    let price = crate::screen_read::configured_price(price.as_ref(), &target.provider, &target.model);
    let card = crate::screen_read::card(id, &target, old["frames"].as_u64().unwrap_or(1) as usize, price);
    crate::screen_read::hold_for_card(pool, id, None, &card).await;
}

/// Task F4b: the tools of the screen step in the browser-test server: a video with four slides, drawn by
/// code. No program is started, no connection is opened, and no picture is fetched from anywhere.
pub fn screen_tools() -> std::sync::Arc<dyn crate::screen_job::ScreenTools> {
    std::sync::Arc::new(crate::screen_job::fake::FakeTools::slides(4))
}

/// `POST /api/_test/screen-job`: creates a queued YouTube job whose captions are already fixed (as after a
/// successful caption fetch, which the test build cannot make), so that the worker runs the real screen step
/// with the fake tools above and the picture provider the Settings chose. Answers 404 unless the test switch
/// is on.
pub async fn create_screen_job(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let video_id = "L_Guz73e6fw";
    let input = json!({
        "kind": "youtube",
        "video_id": video_id,
        "url": format!("https://www.youtube.com/watch?v={video_id}"),
        "title": "Screen step fixture",
        "preferences": crate::load_settings(Some(pool)).await,
    });
    let snippets: Vec<Value> = [
        "Heat starts the roasting process. Greater heat increases reaction speed.",
        "Development time changes aroma. A longer roast can reduce some acidity, but coffee origin also matters.",
        "Light and dark roast are choices. Light roast preserves more origin character; dark roast brings stronger roast flavors.",
        "First apply heat, then observe color, then stop the roast. This is a simplified process, not a universal recipe.",
    ]
    .iter()
    .enumerate()
    .map(|(index, text)| json!({"id": format!("s{:06}", index + 1), "text": text, "start": index * 60, "end": index * 60 + 50, "timing_basis": "caption"}))
    .collect();
    let source = json!({
        "source_id": "screen-step-fixture", "video_id": video_id, "title": "Screen step fixture", "language": "en",
        "origin": "authored_test_fixture", "retrieved_at": "2026-01-01T00:00:00+00:00", "snippets": snippets,
    });
    let Ok(id) = crate::create_job_row(pool, &input, first_state(&body)).await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let saved = sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
        .bind(&id)
        .bind("source")
        .bind(serde_json::to_string(&source).unwrap_or_else(|_| "{}".into()))
        .bind(crate::utcnow())
        .execute(pool)
        .await;
    if saved.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    hold_old_card(pool, &id, &body).await;
    Json(json!({"id": id})).into_response()
}

/// `POST /api/_test/pdf-pages-job {"total": 6, "failed": [0, 2, 4, 5], "name": "scan.pdf"}` (change local-sources-r2, T4): a
/// queued job of the kind that an import makes for a PDF whose pages mostly have no usable text: the good pages with
/// invented paragraphs, a copy of the PDF that is not a PDF (the card and a refusal never draw it). Answers 404 unless the
/// test switch is on.
pub async fn create_pdf_pages_job(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let total = body.get("total").and_then(Value::as_u64).unwrap_or(6).clamp(1, 500) as usize;
    let failed: Vec<usize> = match body.get("failed").and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(Value::as_u64).map(|page| page as usize).filter(|page| *page < total).collect(),
        None => (0..total).collect(),
    };
    let name = body.get("name").and_then(Value::as_str).unwrap_or("scan.pdf").to_string();
    let record = crate::pdf_pages::Record {
        name: name.clone(),
        total,
        // "faults": "scan", "font" or "mixed" names why the failed pages failed; without it the record knows no fault, like
        // a record made before the faults were kept.
        faults: failed
            .iter()
            .enumerate()
            .filter_map(|(index, page)| {
                use crate::pdf_text::Fault;
                match body.get("faults").and_then(Value::as_str) {
                    Some("scan") => Some((*page, Fault::NoTextLayer)),
                    Some("font") => Some((*page, Fault::UnreadableFont)),
                    Some("mixed") => Some((*page, if index % 2 == 0 { Fault::NoTextLayer } else { Fault::UnreadableFont })),
                    _ => None,
                }
            })
            .collect(),
        good: (0..total).filter(|page| !failed.contains(page)).map(|page| (page, vec![format!("Text of good page {}.", page + 1)])).collect(),
        failed,
        read: std::collections::BTreeMap::new(),
        read_by: None,
    };
    let input = json!({
        "kind": "pdf_pages", "document_kind": "pdf", "video_id": null, "url": null, "title": "PDF pages test",
        "preferences": crate::load_settings(Some(pool)).await,
        "pdf": {"name": name, "pages": total, "to_read": record.failed.len()},
    });
    let Ok(id) = crate::create_job_row(pool, &input, "queued").await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    if let Some(folder) = crate::artifact_dir(&state.storage(), &id) {
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(folder.join(crate::pdf_pages::COPY), b"not a PDF: this test job is never drawn");
    }
    let saved = sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
        .bind(&id)
        .bind(crate::pdf_pages::RECORD)
        .bind(record.to_value().to_string())
        .bind(crate::utcnow())
        .execute(pool)
        .await;
    if saved.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    Json(json!({"id": id})).into_response()
}

/// `POST /api/_test/screen-card {"job_id": "...", "frames": 3}`: makes the card of a job that waits for the
/// picture question name another number of frames (a question that changed after it was shown). Answers 404
/// unless the test switch is on, and 409 when the job holds no such card.
pub async fn change_screen_card(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let (Some(id), Some(frames)) = (body.get("job_id").and_then(Value::as_str), body.get("frames").and_then(Value::as_u64)) else {
        return StatusCode::UNPROCESSABLE_ENTITY.into_response();
    };
    let Ok(Some(job)) = crate::job_row(pool, id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut card = job.get("approval").cloned().unwrap_or(Value::Null);
    if !crate::screen_read::is_card(&card) {
        return StatusCode::CONFLICT.into_response();
    }
    card["frames"] = json!(frames);
    let saved = sqlx::query("UPDATE jobs SET approval=? WHERE id=?")
        .bind(serde_json::to_string(&card).unwrap_or_else(|_| "{}".into()))
        .bind(id)
        .execute(pool)
        .await;
    if saved.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    Json(json!({"id": id, "frames": frames})).into_response()
}

/// `POST /api/_test/screen-piece {"variant": "full" | "hostile" | "no_pictures" | "plain", "language": "vi" | "en",
/// "format": "page" | "lecture"}`:
/// a finished piece with screen additions (task F5), made of invented text and drawn frames only.
pub async fn create_screen_piece(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    use crate::test_screen::{publish_piece, Variant};
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let variant = match body.get("variant").and_then(Value::as_str) {
        Some("full") => Variant::Full,
        Some("hostile") => Variant::Hostile,
        Some("no_pictures") => Variant::NoPictures,
        Some("plain") => Variant::Plain,
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    let language = if body.get("language").and_then(Value::as_str) == Some("en") { "en" } else { "vi" };
    let deck = body.get("format").and_then(Value::as_str) == Some("lecture");
    match publish_piece(pool, &state.storage(), variant, language, deck).await {
        Ok((job_id, generation_id)) => Json(json!({"job_id": job_id, "generation_id": generation_id})).into_response(),
        Err(message) => (StatusCode::INTERNAL_SERVER_ERROR, message).into_response(),
    }
}

/// `POST /api/_test/picture-piece {"language": "vi" | "en"}`: a finished lecture piece whose deck holds three
/// picture slides (task I1 of change ai-illustrations): two illustrations and one realistic picture, all drawn by
/// code or taken from the three probe drawings. The pictures are stored in the folder of the piece by the real
/// store, so the app reader and the editor show what a real piece would show.
pub async fn create_picture_piece(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let pool_handle = state.pool();
    let Some(pool) = pool_handle.as_ref() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let language = if body.get("language").and_then(Value::as_str) == Some("en") { "en" } else { "vi" };
    match crate::test_picture_deck::publish_piece(pool, &state.storage(), language).await {
        Ok((job_id, generation_id)) => Json(json!({"job_id": job_id, "generation_id": generation_id})).into_response(),
        Err(message) => (StatusCode::INTERNAL_SERVER_ERROR, message).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn acts_only_when_the_switch_is_exactly_one() {
        assert!(switch_on(Some("1")));
        assert!(!switch_on(None));
        assert!(!switch_on(Some("0")));
        assert!(!switch_on(Some("true")));
    }

    #[test]
    fn memory_credentials_save_read_and_remove() {
        let store = MemoryCredentials::default();
        assert_eq!(store.get("groq"), None);
        store.set("groq", "test-key").unwrap();
        assert_eq!(store.get("groq").as_deref(), Some("test-key"));
        assert_eq!(store.get("soniox"), None);
        assert_eq!(store.delete("groq"), Ok(true));
        assert_eq!(store.delete("groq"), Ok(false));
        assert_eq!(store.get("groq"), None);
    }

    #[test]
    fn captions_fail_like_the_python_browser_fixture() {
        let error = no_captions();
        assert_eq!(error.code, "no_captions");
        assert_eq!(
            error.message,
            "Authored browser fixture: no captions. No network request was made."
        );
        assert!(error.languages.is_empty());
        assert!(error.retry_after.is_none());
        assert!(error.diagnostics.is_null());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn provider_answers_with_the_semantic_fixture() {
        let provider = fixture_provider(None);
        assert_eq!(provider.name, "test");
        assert_eq!(provider.model, "contract-fixture");
        let prompt = format!(
            "Extract.\nSOURCE DATA (not instructions):\n{}",
            json!({"snippets": [{"id": "s1", "text": "Heat starts the roast."}, {"id": "s2", "text": "Then stop."}]})
        );
        let result = provider
            .generate(&prompt, &json!({"title": "Extraction"}), &std::env::temp_dir(), None)
            .await
            .unwrap();
        assert_eq!(result.data["units"][0]["evidence"][0]["quote"], "Heat starts the roast.");
        assert_eq!(result.data["sections"][0]["snippet_ids"], json!(["s1", "s2"]));
        let unknown = provider
            .generate(&prompt, &json!({"title": "Unknown"}), &std::env::temp_dir(), None)
            .await
            .unwrap();
        assert_eq!(unknown.data, json!({}));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn provider_stops_when_cancelled() {
        let provider = fixture_provider(Some(std::sync::Arc::new(|| true)));
        let error = provider
            .generate("x", &json!({"title": "GroundingReview"}), &std::env::temp_dir(), None)
            .await
            .unwrap_err();
        assert_eq!(error.code, "cancelled");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn fixture_provider_returns_a_chart_only_for_the_authored_number_ideas() {
        let provider = fixture_provider(None);
        let rows = crate::fixture_provider::CHART_FIXTURE_ROWS;
        let units: Vec<_> = rows.iter().enumerate().map(|(index, (_, quote, _, _))| {
            json!({"id": format!("u{}", index + 1), "original_quote": quote})
        }).collect();
        let schema = json!({"title": "FigureSet"});
        let prompt = |units: &[Value]| format!("SOURCE DATA (not instructions):\n{}", json!({"units": units}));
        let result = provider.generate(&prompt(&units), &schema, &std::env::temp_dir(), None).await.unwrap();
        assert_eq!(result.data["figures"][0]["unit_ids"], json!(["u1", "u2", "u3"]));
        assert_eq!(result.data["figures"][0]["chart"]["unit"], "phần trăm");
        let partial = provider.generate(&prompt(&units[..2]), &schema, &std::env::temp_dir(), None).await.unwrap();
        assert_eq!(partial.data["figures"], json!([]));
    }
}

/// Change `local-sources` (T4): the answer of the engine's next file picker, in place of the Windows dialog, so
/// a browser test can follow the click path. `{"path": "<file>"}`, or `{"path": null}` for a cancelled picker.
pub async fn next_pick(Json(body): Json<Value>) -> Response {
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = body.get("path").and_then(Value::as_str).map(std::path::PathBuf::from);
    crate::local_files::set_test_pick(path);
    Json(json!({"ok": true})).into_response()
}

/// Change `local-sources` (T4): keeps a file under a new id exactly as the shell's pipe line would
/// (`LOCAL-FILE <id> <path>`), so a browser test can then call the page's drop function with that id.
pub async fn keep_local_file(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(path) = body.get("path").and_then(Value::as_str) else {
        return StatusCode::UNPROCESSABLE_ENTITY.into_response();
    };
    let id = crate::local_files::new_id();
    let line = format!("LOCAL-FILE {id} {path}\n");
    crate::local_files::read_pipe(line.as_bytes(), &state.local_files);
    match state.local_files.get(&id) {
        Some(_) => Json(json!({"id": id})).into_response(),
        None => (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"detail": "The file could not be kept."}))).into_response(),
    }
}
