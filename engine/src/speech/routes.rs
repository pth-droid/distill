//! What Settings asks about the speech engine.

use std::collections::HashMap;
use std::future::Future;

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;

use super::install::SpeechError;
use super::Speech;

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
        Ok(Err(error)) => {
            let code = if error.refused { StatusCode::CONFLICT } else { StatusCode::BAD_GATEWAY };
            crate::detail_error(code, &error.message)
        }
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
