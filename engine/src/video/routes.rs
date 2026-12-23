//! The API of the summary video (task T3; plan, section 3.7).

use axum::extract::{Path as RoutePath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use sqlx::SqlitePool;

use super::job::{self, Saved, FORMATS, KIND};
use super::VideoError;
use crate::AppState;

/// The answer to a request that cannot be done now: the words, and a fixed code (plan, section 3.6).
fn refused(error: VideoError) -> Response {
    (StatusCode::CONFLICT, Json(json!({"detail": error.message, "code": error.code}))).into_response()
}

/// Whether this computer can make a video, and what the voice service is.
fn possible(state: &AppState, settings: &Map<String, Value>) -> Map<String, Value> {
    let steps = state.video.get();
    let browser = steps.browser();
    let voice = steps.voice_info(settings);
    let answer = json!({
        "available": browser.is_ok(),
        "reason": browser.as_ref().err().map(|error| error.code),
        "browser": browser.as_ref().ok().map(|browser| &browser.version),
        "voice": {"ready": voice.as_ref().is_some_and(|voice| voice.ready), "service": voice.map(|voice| voice.name)},
    });
    answer.as_object().cloned().unwrap_or_default()
}

/// `GET /api/video`.
pub(crate) async fn available(State(state): State<AppState>) -> Response {
    let settings = crate::load_settings(state.pool().as_ref()).await;
    Json(possible(&state, &settings)).into_response()
}

/// Refuses a video that cannot be made: no browser for it, or a voice without a key or without a yes to its cost. That the
/// text AI is a subscription tool is not a yes.
async fn check(state: &AppState, voice: bool, yes: bool) -> Result<(), VideoError> {
    let steps = state.video.get();
    steps.browser()?;
    if !voice {
        return Ok(());
    }
    let settings = crate::load_settings(state.pool().as_ref()).await;
    job::voice_ready(steps.as_ref(), &settings)?;
    job::voice_allowed(steps.as_ref(), &settings, yes)
}

/// `GET /api/generations/{id}/video`: what the piece has and what its newest video job does.
pub(crate) async fn status(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let Some(pool) = state.pool() else { return crate::missing(StatusCode::SERVICE_UNAVAILABLE) };
    let generation = match crate::generation_record(&pool, &id).await {
        Ok(generation) => generation,
        Err(status) => return crate::missing(status),
    };
    let folder = job::piece_folder(&state.storage(), &generation);
    let mut videos = folder.as_deref().map(job::videos).unwrap_or_default();
    for (format, video) in &mut videos {
        // The address changes with the video, so that a player loads the new one.
        let version: String = video["made_at"].as_str().unwrap_or_default().chars().filter(char::is_ascii_digit).collect();
        video["url"] = json!(format!("/api/generations/{id}/video/{format}?v={version}"));
    }
    let script = folder.as_deref().map_or(Saved::None, |folder| match job::records(folder) {
        Ok((_, knowledge)) => job::saved_script(folder, &knowledge),
        Err(_) => Saved::None,
    });
    let mut answer = possible(&state, &crate::load_settings(Some(&pool)).await);
    answer.insert("script".into(), json!(matches!(script, Saved::Good(_))));
    answer.insert("script_outdated".into(), json!(matches!(script, Saved::Outdated)));
    answer.insert("videos".into(), json!(videos));
    answer.insert("job".into(), newest_job(&pool, &id).await);
    Json(answer).into_response()
}

async fn newest_job(pool: &SqlitePool, id: &str) -> Value {
    let row = sqlx::query("SELECT id FROM jobs WHERE json_extract(input,'$.kind')=? AND json_extract(input,'$.generation_id')=? ORDER BY created_at DESC LIMIT 1")
        .bind(KIND)
        .bind(id)
        .fetch_optional(pool)
        .await;
    let Ok(Some(row)) = row else { return Value::Null };
    let job = crate::job_row(pool, sqlx::Row::get::<&str, _>(&row, "id")).await.ok().flatten();
    job.map_or(Value::Null, |job| {
        json!({
            "id": job["id"], "state": job["state"], "progress": job["progress"], "error": job["error"],
            "format": job["input"]["format"], "voice": job["input"]["voice"],
        })
    })
}

/// `POST /api/generations/{id}/video {"format", "voice", "paid_usage_approved", "rewrite", "again"}`. `again` says that a
/// person pressed "Try again": only then may a clip be asked for that was or may have been paid for.
pub(crate) async fn make(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let Some(pool) = state.pool() else { return crate::missing(StatusCode::SERVICE_UNAVAILABLE) };
    let generation = match crate::generation_record(&pool, &id).await {
        Ok(generation) => generation,
        Err(status) => return crate::missing(status),
    };
    let Some(body) = body.as_object() else { return crate::invalid_body("body") };
    let known = ["format", "voice", "paid_usage_approved", "rewrite", "again"];
    let mut fields: Vec<String> = body.keys().filter(|key| !known.contains(&key.as_str())).map(|key| format!("body.{key}")).collect();
    let (format, voice) = format_and_voice(body, "body", &mut fields);
    let mut flag = |key: &str| match body.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => {
            fields.push(format!("body.{key}"));
            false
        }
    };
    let (yes, rewrite, again) = (flag("paid_usage_approved"), flag("rewrite"), flag("again"));
    if !fields.is_empty() {
        return crate::invalid_fields(&fields);
    }
    if let Err(error) = check(&state, voice, yes).await {
        return refused(error);
    }
    let folder = job::piece_folder(&state.storage(), &generation);
    let usable = match folder.as_deref().map(|folder| (folder, job::records(folder))) {
        Some((folder, Ok((_, knowledge)))) => match job::saved_script(folder, &knowledge) {
            Saved::Outdated if !rewrite => Err(job::script_outdated()),
            _ => Ok(()),
        },
        Some((_, Err(error))) => Err(error),
        None => return crate::missing(StatusCode::NOT_FOUND),
    };
    if let Err(error) = usable {
        return refused(error);
    }
    let made_with = match crate::made_with(&pool, &id).await {
        Ok(preferences) => preferences,
        Err(status) => return crate::missing(status),
    };
    let preferences = match crate::resolve_preferences(&state, made_with, yes).await {
        Ok(preferences) => preferences,
        Err(response) => return response,
    };
    let mut input = input(&id, generation["title"].as_str().unwrap_or_default(), &format, voice, rewrite, voice && yes, preferences);
    if again {
        press(&mut input);
    }
    let job_id = match queue(&pool, &input).await {
        Ok(Some(job_id)) => job_id,
        Ok(None) => return running(),
        Err(_) => return crate::missing(StatusCode::SERVICE_UNAVAILABLE),
    };
    match crate::job_row(&pool, &job_id).await {
        Ok(Some(job)) => (StatusCode::CREATED, Json(json!({ "job": job }))).into_response(),
        _ => crate::missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// A video job of the same piece that waits or works. A job whose row has ended counts while its worker still holds it, so
/// two jobs never work in one folder. `mine` is the job that is not counted.
const OTHER_JOB: &str = "SELECT 1 FROM jobs other WHERE json_extract(other.input,'$.kind')='video' AND json_extract(other.input,'$.generation_id')=piece.id AND other.id<>mine.id AND (other.state NOT IN ('complete','failed','cancelled') OR other.lease_until>=unixepoch())";

/// Queues a video job. One statement looks for another job and adds this one, so of two requests at the same moment one
/// wins. `None`: there is one, or the piece is gone.
async fn queue(pool: &SqlitePool, input: &Value) -> Result<Option<String>, sqlx::Error> {
    let (id, stamp) = (crate::random_hex(16), crate::utcnow());
    let sql = format!(
        "INSERT INTO jobs(id,state,input,created_at,updated_at) SELECT mine.id,'queued',?,?,? FROM (SELECT ? AS id) mine, generations piece WHERE piece.id=? AND NOT EXISTS({OTHER_JOB})"
    );
    let added = sqlx::query(&sql)
        .bind(input.to_string())
        .bind(&stamp)
        .bind(&stamp)
        .bind(&id)
        .bind(input["generation_id"].as_str())
        .execute(pool)
        .await?;
    Ok((added.rows_affected() == 1).then_some(id))
}

/// What the database step of "retry" also asks for when the job makes a video.
pub(crate) fn may_queue_again() -> String {
    format!(
        " AND jobs.id IN (SELECT mine.id FROM jobs mine, generations piece WHERE piece.id=json_extract(mine.input,'$.generation_id') AND mine.state IN ('failed','cancelled','waiting_for_quota','awaiting_approval') AND (mine.lease_until IS NULL OR mine.lease_until<unixepoch()) AND NOT EXISTS({OTHER_JOB}))"
    )
}

pub(crate) fn running() -> Response {
    refused(VideoError::new("running", "A video of this piece is already being made. Wait for it, or cancel it first."))
}

/// The input of a video job (plan, section 3.7).
fn input(id: &str, title: &str, format: &str, voice: bool, rewrite: bool, voice_approved: bool, preferences: Map<String, Value>) -> Value {
    json!({
        "kind": KIND, "generation_id": id, "title": title, "format": format, "voice": voice, "rewrite": rewrite,
        "voice_approved": voice_approved, "preferences": preferences,
    })
}

/// The format and the voice of a request; what is wrong goes to `fields`, under the name of `parent`.
fn format_and_voice(body: &Map<String, Value>, parent: &str, fields: &mut Vec<String>) -> (String, bool) {
    let format = body.get("format").and_then(Value::as_str).filter(|format| FORMATS.contains(format));
    let voice = body.get("voice").and_then(Value::as_bool);
    if format.is_none() {
        fields.push(format!("{parent}.format"));
    }
    if voice.is_none() {
        fields.push(format!("{parent}.voice"));
    }
    (format.unwrap_or_default().to_string(), voice.unwrap_or(false))
}

/// A person pressed "Try again". The id is new for each press and is saved with the job before the job can run, so a job
/// that goes on after a restart holds the same one, and nothing is paid for twice (plan, section 3.5).
fn press(input: &mut Value) {
    input["press"] = json!(crate::random_hex(16));
}

/// "Retry" of a video job: a press, with the yes to the voice when it needs one and has none.
pub(crate) fn retried(state: &AppState, settings: &Map<String, Value>, input: &mut Value, yes: bool) -> Result<(), Response> {
    if input["voice"] == true {
        let yes = yes || input["voice_approved"] == true;
        job::voice_allowed(state.video.get().as_ref(), settings, yes).map_err(refused)?;
        input["voice_approved"] = json!(yes);
    }
    press(input);
    Ok(())
}

pub(crate) async fn file(State(_state): State<AppState>, RoutePath((_id, _format)): RoutePath<(String, String)>) -> Response {
    StatusCode::NOT_IMPLEMENTED.into_response()
}
