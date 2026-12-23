//! A finished interactive page for the browser specs of the page editor (change `editor-finishing`, M2).
//!
//! The screen piece of `test_screen` (records, frames, page and generation, all invented) with what the editor needs
//! beside it: figures, a second view, nested ideas, review notes and a limitation.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::test_screen::{publish_piece, Variant};

/// `POST /api/_test/page-piece {"language": "vi" | "en"}`
pub async fn create(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !crate::test_hooks::enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(pool) = state.pool() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let language = if body["language"] == "en" { "en" } else { "vi" };
    let made = match publish_piece(&pool, &state.storage(), Variant::Full, language, false).await {
        Ok((job, id)) => match crate::artifact_dir(&state.storage(), &job).ok_or("no folder".to_string()).and_then(|folder| complete(&folder)) {
            Ok(()) => Ok(id),
            Err(message) => Err(message),
        },
        Err(message) => Err(message),
    };
    match made {
        Ok(id) => Json(json!({"generation_id": id})).into_response(),
        Err(message) => (StatusCode::INTERNAL_SERVER_ERROR, message).into_response(),
    }
}

fn complete(folder: &std::path::Path) -> Result<(), String> {
    let spec: Value = serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).map_err(|error| error.to_string())?;
    let read = |name: &str| -> Result<Value, String> {
        serde_json::from_str(&std::fs::read_to_string(folder.join(name)).map_err(|error| error.to_string())?).map_err(|error| error.to_string())
    };
    let (mut knowledge, mut presentation) = (read("knowledge.json")?, read("presentation.json")?);
    for unit in knowledge["units"].as_array_mut().into_iter().flatten() {
        if unit["id"] == "heat" {
            unit["child_ids"] = json!(["charge", "drying"]);
            unit["caveats"] = json!(["Only one roaster was measured.", "Lamp roasters are rare."]);
        }
        // The saved explanation repeats the quote; here the quote stands only in the evidence and the transcript.
        if unit["id"] == "shot" {
            unit["explanation"] = json!("");
        }
    }
    knowledge["limitations"] = json!(["heat: Only one roaster was measured.", "The talk covers one roast."]);
    if let Some(views) = presentation["visuals"].as_array_mut() {
        views.push(json!({"id": "steps", "type": "process", "title": "Roast steps", "reader_question": "In which order?", "rationale": "Steps",
            "node_ids": ["charge", "heat", "drying"], "relationship_ids": [], "section_ids": []}));
    }
    for (name, value) in [("knowledge.json", &knowledge), ("presentation.json", &presentation), ("figures.json", &spec["figures"]["plans"]["roast"])] {
        crate::pipeline::write_json(&folder.join(name), value).map_err(|error| error.to_string())?;
    }
    let (source, knowledge, presentation, figures) = crate::note_labels::page_records(folder)?;
    crate::renderer::render_page(&source, &knowledge, &presentation, &folder.join("page.html"), figures.as_ref()).map(|_| ())
}
