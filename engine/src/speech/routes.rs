//! What Settings asks about the speech engine and the speech model.

use std::collections::HashMap;
use std::future::Future;

use axum::extract::{Path as UrlPath, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use super::install::SpeechError;
use super::model::Model;
use super::Speech;
use crate::audio::{local_model, LocalModel, LOCAL_MODELS};

/// `GET /api/tools/speech-engine`. With `check=true`, after a click, GitHub is asked for the newest version.
pub async fn status(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    let speech = Speech::current();
    let check = query.get("check").is_some_and(|value| value == "true");
    Json(if check { speech.checked_status().await } else { speech.status() })
}

/// Runs a change to its end even when the page that asked for it is closed or reloaded.
async fn change<Run>(run: impl FnOnce(Speech) -> Run) -> Response
where
    Run: Future<Output = Result<Value, SpeechError>> + Send + 'static,
{
    match tokio::spawn(run(Speech::current())).await {
        Ok(Ok(status)) => Json(status).into_response(),
        Ok(Err(error)) => refusal(error),
        Err(_) => crate::detail_error(StatusCode::INTERNAL_SERVER_ERROR, "The change of the speech engine stopped unexpectedly."),
    }
}

/// `POST /api/tools/speech-engine/update`
pub async fn update() -> Response {
    change(|speech| async move { speech.update(&|_| {}).await }).await
}

/// `POST /api/tools/speech-engine/previous`
pub async fn previous() -> Response {
    change(|speech| async move { speech.use_previous(&|_| {}).await }).await
}

/// `POST /api/tools/speech-engine/gpu` with `{"on": true}` or `{"on": false}`: "Use the graphics card".
pub async fn graphics_card(Json(body): Json<Value>) -> Response {
    let fields = body.as_object().filter(|fields| fields.len() == 1);
    let Some(on) = fields.and_then(|fields| fields.get("on")).and_then(Value::as_bool) else {
        return crate::detail_error(StatusCode::UNPROCESSABLE_ENTITY, "Say whether the graphics card is used.");
    };
    change(move |speech| async move { speech.set_graphics_card(on, &|_| {}).await }).await
}

fn refusal(error: SpeechError) -> Response {
    let code = if error.refused { StatusCode::CONFLICT } else { StatusCode::BAD_GATEWAY };
    crate::detail_error(code, &error.message)
}

/// `GET /api/tools/speech-models`: every model that can run on this computer, and what is here of it.
pub async fn model_list() -> Json<Value> {
    let models: Vec<Value> = LOCAL_MODELS.into_iter().map(|spec| described(spec, &Model::of(spec))).collect();
    Json(json!({"models": models}))
}

fn described(spec: &LocalModel, model: &Model) -> Value {
    let mut status = model.status();
    status["id"] = json!(spec.id);
    status["name"] = json!(spec.name);
    status
}

fn unknown_model() -> Response {
    crate::detail_error(StatusCode::NOT_FOUND, "There is no speech model with this name.")
}

/// `POST /api/tools/speech-models/{id}/download`: starts the download and returns; Settings then reads the progress.
pub async fn model_download(UrlPath(id): UrlPath<String>) -> Response {
    let Some(spec) = local_model(&id) else {
        return unknown_model();
    };
    let model = Model::of(spec);
    match model.clone().start_download() {
        Ok(()) => Json(described(spec, &model)).into_response(),
        Err(error) => refusal(error),
    }
}

/// `DELETE /api/tools/speech-models/{id}`, after the person confirmed it.
pub async fn model_remove(UrlPath(id): UrlPath<String>) -> Response {
    let Some(spec) = local_model(&id) else {
        return unknown_model();
    };
    let model = Model::of(spec);
    match model.remove(&Speech::current()) {
        Ok(_) => Json(described(spec, &model)).into_response(),
        Err(error) => refusal(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_refusal_is_a_conflict_and_a_failure_is_a_gateway_error() {
        for (refused, code) in [(true, StatusCode::CONFLICT), (false, StatusCode::BAD_GATEWAY)] {
            let response = change(|_| async move { Err(SpeechError { refused, message: "Why.".into() }) }).await;
            assert_eq!(response.status(), code);
        }
    }
}
