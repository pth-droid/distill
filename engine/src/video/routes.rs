//! The API of the summary video (task T3; plan, section 3.7).

use axum::extract::{Multipart, Path as RoutePath, RawQuery, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use sqlx::SqlitePool;
use tower_http::services::ServeFile;

use super::job::{self, Saved, FORMATS, KIND};
use super::music;
use super::voice::Service;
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
    let service = Service::of_settings(settings);
    let answer = json!({
        "available": browser.is_ok(),
        "reason": browser.as_ref().err().map(|error| error.code),
        "browser": browser.as_ref().ok().map(|browser| &browser.version),
        "voice": {"ready": steps.voice_ready(service), "service": service.name(), "id": service.id()},
    });
    answer.as_object().cloned().unwrap_or_default()
}

/// `GET /api/video`.
pub(crate) async fn available(State(state): State<AppState>) -> Response {
    let settings = crate::load_settings(state.pool().as_ref()).await;
    Json(possible(&state, &settings)).into_response()
}

/// `GET /api/video/music`: the tracks of the app and the person's own file.
pub(crate) async fn tracks() -> Response {
    Json(music::list()).into_response()
}

/// `POST /api/video/music`, a form with the field `file`: keeps a person's own file in place of the one before, and answers
/// as `GET`.
pub(crate) async fn keep_own(mut form: Multipart) -> Response {
    loop {
        let mut field = match form.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => return crate::invalid_body("body.file"),
            Err(_) => return crate::parse_body_error(),
        };
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or_default().to_string();
        let mut bytes = Vec::new();
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) if bytes.len() + chunk.len() <= music::MOST_BYTES => bytes.extend_from_slice(&chunk),
                Ok(Some(_)) => {
                    let detail = "This music file is too large. The limit is 20 MB.";
                    return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({"detail": detail, "code": "music_too_large"}))).into_response();
                }
                Ok(None) => break,
                Err(_) => return crate::parse_body_error(),
            }
        }
        return match music::keep(&name, &bytes) {
            Ok(list) => Json(list).into_response(),
            Err(error) => refused(error),
        };
    }
}

/// Refuses a video that cannot be made: no browser for it, or a voice without a key or without a yes to its cost. That the
/// text AI is a subscription tool is not a yes. Gives the voice service of the video: the one that the request names, or
/// else the one of the settings now.
async fn check(state: &AppState, choice: &Choice, yes: bool) -> Result<Service, VideoError> {
    let steps = state.video.get();
    steps.browser()?;
    if let Some(id) = choice.music.as_deref().filter(|id| *id != music::AUTO) {
        music::chosen(id)?;
    }
    let settings = crate::load_settings(state.pool().as_ref()).await;
    let service = choice.service.unwrap_or_else(|| Service::of_settings(&settings));
    if choice.voice {
        job::voice_ready(steps.as_ref(), service)?;
        job::voice_allowed(service, &settings, yes)?;
    }
    Ok(service)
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
            "voice_service": Service::of_job(&job["input"]).map(Service::id), "music": job["input"]["music"],
        })
    })
}

/// `POST /api/generations/{id}/video {"format", "voice", "voice_service", "music", "paid_usage_approved", "rewrite", "again"}`. The yes
/// is for the voice service of this request. `again` says that a person pressed "Try again": only then may a clip be asked
/// for that was or may have been paid for.
pub(crate) async fn make(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let Some(pool) = state.pool() else { return crate::missing(StatusCode::SERVICE_UNAVAILABLE) };
    let generation = match crate::generation_record(&pool, &id).await {
        Ok(generation) => generation,
        Err(status) => return crate::missing(status),
    };
    let Some(body) = body.as_object() else { return crate::invalid_body("body") };
    let known = ["format", "voice", "voice_service", "music", "paid_usage_approved", "rewrite", "again"];
    let mut fields: Vec<String> = body.keys().filter(|key| !known.contains(&key.as_str())).map(|key| format!("body.{key}")).collect();
    let choice = choice(body, "body", &mut fields);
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
    let service = match check(&state, &choice, yes).await {
        Ok(service) => service,
        Err(error) => return refused(error),
    };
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
    let preferences = match crate::piece_preferences(&state, &pool, &id, yes).await {
        Ok(preferences) => preferences,
        Err(response) => return response,
    };
    let mut input = input(&id, generation["title"].as_str().unwrap_or_default(), &choice.format, choice.voice, service.id(), rewrite, choice.voice && yes, preferences);
    add_music(&mut input, choice.music.as_deref());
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
#[allow(clippy::too_many_arguments)]
fn input(
    id: &str, title: &str, format: &str, voice: bool, voice_service: &str, rewrite: bool, voice_approved: bool, preferences: Map<String, Value>,
) -> Value {
    json!({
        "kind": KIND, "generation_id": id, "title": title, "format": format, "voice": voice, "voice_service": voice_service,
        "rewrite": rewrite, "voice_approved": voice_approved, "preferences": preferences,
    })
}

/// The music of a job or of a choice. Without music there is no `music`, as before there was any.
fn add_music(object: &mut Value, music: Option<&str>) {
    if let Some(music) = music {
        object["music"] = json!(music);
    }
}

/// What a person chose for a video.
pub(crate) struct Choice {
    format: String,
    voice: bool,
    /// A track of the app or the person's file (`music`). None: no music.
    music: Option<String>,
    /// The voice service that the yes on the screen named.
    service: Option<Service>,
}

/// The voice service that a request names; nothing or `null`: none. `Err`: an id that is not known.
fn named_service(body: &Map<String, Value>) -> Result<Option<Service>, ()> {
    match body.get("voice_service") {
        None | Some(Value::Null) => Ok(None),
        Some(id) => id.as_str().and_then(Service::from_id).map(Some).ok_or(()),
    }
}

/// The same for "retry", with the answer to a wrong id.
pub(crate) fn service_of_retry(body: &Map<String, Value>) -> Result<Option<Service>, Response> {
    named_service(body).map_err(|()| crate::invalid_body("body.voice_service"))
}

/// The choice in a request; what is wrong goes to `fields`, under the name of `parent`.
fn choice(body: &Map<String, Value>, parent: &str, fields: &mut Vec<String>) -> Choice {
    let format = body.get("format").and_then(Value::as_str).filter(|format| FORMATS.contains(format));
    let voice = body.get("voice").and_then(Value::as_bool);
    if format.is_none() {
        fields.push(format!("{parent}.format"));
    }
    if voice.is_none() {
        fields.push(format!("{parent}.voice"));
    }
    let service = named_service(body).unwrap_or_else(|()| {
        fields.push(format!("{parent}.voice_service"));
        None
    });
    let music = match body.get("music") {
        None | Some(Value::Null) => None,
        Some(id) => {
            let id = id.as_str().filter(|id| music::known(id));
            if id.is_none() {
                fields.push(format!("{parent}.music"));
            }
            id.map(str::to_string)
        }
    };
    Choice { format: format.unwrap_or_default().to_string(), voice: voice.unwrap_or(false), music, service }
}

/// A person pressed "Try again". The id is new for each press and is saved with the job before the job can run, so a job
/// that goes on after a restart holds the same one, and nothing is paid for twice (plan, section 3.5).
fn press(input: &mut Value) {
    input["press"] = json!(crate::random_hex(16));
}

/// "Retry" of a video job: a press, with the yes to the voice when it needs one and has none. Without a name the service
/// stays the one of the job. The yes that the job has is for that service only.
pub(crate) fn retried(settings: &Map<String, Value>, input: &mut Value, named: Option<Service>, yes: bool) -> Result<(), Response> {
    let of_the_job = Service::of_job(input);
    if let Some(service) = named.or(of_the_job) {
        if input["voice"] == true {
            let yes = yes || (of_the_job == Some(service) && input["voice_approved"] == true);
            job::voice_allowed(service, settings, yes).map_err(refused)?;
            input["voice_approved"] = json!(yes);
        }
        input["voice_service"] = json!(service.id());
    }
    press(input);
    Ok(())
}

/// The choice of the start row: `{"format", "voice", "voice_service", "music"}`. `name` is the field it came in. None: Off.
pub(crate) fn read_choice(value: Option<&Value>, name: &str) -> Result<Option<Choice>, Response> {
    let body = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(value) => value.as_object().ok_or_else(|| crate::invalid_body(name))?,
    };
    let mut fields: Vec<String> = body.keys().filter(|key| !["format", "voice", "voice_service", "music"].contains(&key.as_str())).map(|key| format!("{name}.{key}")).collect();
    let choice = choice(body, name, &mut fields);
    if fields.is_empty() { Ok(Some(choice)) } else { Err(crate::invalid_fields(&fields)) }
}

/// Puts the choice in the input of a new job, as `video`, when the video can be made and its voice may be used. With Off
/// the input stays as it is. The choice never goes to the preferences: the fingerprint of the analysis covers those.
pub(crate) async fn choose(state: &AppState, input: &mut Map<String, Value>, choice: Option<Choice>, yes: bool) -> Result<(), Response> {
    if let Some(choice) = choice {
        let service = check(state, &choice, yes).await.map_err(refused)?;
        let mut video = json!({"format": choice.format, "voice": choice.voice, "voice_service": service.id(), "voice_approved": choice.voice && yes});
        add_music(&mut video, choice.music.as_deref());
        input.insert("video".into(), video);
    }
    Ok(())
}

/// The same for the form of an import, where the choice is the text field `video_json` (empty: Off).
pub(crate) async fn choose_in_form(state: &AppState, input: &mut Map<String, Value>, fields: &Map<String, Value>, yes: bool) -> Result<(), Response> {
    let text = fields.get("video_json").and_then(Value::as_str).unwrap_or_default();
    if text.trim().is_empty() {
        return Ok(());
    }
    let value: Value = serde_json::from_str(text).map_err(|_| crate::invalid_body("body.video_json"))?;
    choose(state, input, read_choice(Some(&value), "body.video_json")?, yes).await
}

/// Queues the video that was chosen with a piece, in the database step that publishes the piece (AC-V01). The step gives
/// the piece its row first; nothing of the video can hold the piece back.
pub(crate) async fn queue_with_piece(connection: &mut sqlx::SqliteConnection, id: &str, title: &str, made_by: &Value) -> Result<(), sqlx::Error> {
    let video = &made_by["video"];
    let Some(format) = video["format"].as_str() else { return Ok(()) };
    let preferences = made_by["preferences"].as_object().cloned().unwrap_or_default();
    let (voice, yes) = (video["voice"] == true, video["voice_approved"] == true);
    // A choice from before there was a second service has no name in it (`Service::of_job`).
    let service = video["voice_service"].as_str().unwrap_or(Service::Gemini.id());
    let stamp = crate::utcnow();
    let mut input = input(id, title, format, voice, service, false, voice && yes, preferences);
    add_music(&mut input, video["music"].as_str());
    sqlx::query("INSERT INTO jobs(id,state,input,progress,created_at,updated_at) VALUES(?,'queued',?,?,?,?)")
        .bind(crate::random_hex(16))
        .bind(input.to_string())
        .bind(json!({"stage": "queued", "message": "Waiting for the work before it."}).to_string())
        .bind(&stamp)
        .bind(&stamp)
        .execute(connection)
        .await
        .map(|_| ())
}

/// `GET /api/generations/{id}/video/{format}`: the MP4, whole or in parts, for the player; with `?download=1` as a file
/// with the title as its name. The path is made here from the piece and one of two names.
pub(crate) async fn file(
    State(state): State<AppState>, RoutePath((id, format)): RoutePath<(String, String)>, RawQuery(query): RawQuery, headers: HeaderMap,
) -> Response {
    let Some(pool) = state.pool() else { return crate::missing(StatusCode::SERVICE_UNAVAILABLE) };
    let generation = match crate::generation_record(&pool, &id).await {
        Ok(generation) => generation,
        Err(status) => return crate::missing(status),
    };
    let made = job::piece_folder(&state.storage(), &generation).filter(|folder| job::videos(folder).contains_key(&format));
    let Some(folder) = made else { return crate::missing(StatusCode::NOT_FOUND) };
    let mut request = axum::http::Request::new(axum::body::Body::empty());
    *request.headers_mut() = headers;
    let Ok(answer) = ServeFile::new(folder.join("video").join(format!("{format}.mp4"))).try_call(request).await else {
        return crate::missing(StatusCode::NOT_FOUND);
    };
    let mut answer = answer.map(axum::body::Body::new).into_response();
    if query.is_some_and(|query| query.split('&').any(|part| part == "download=1")) {
        let name = file_name(generation["title"].as_str().unwrap_or_default(), &format);
        if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"video-{format}.mp4\"; filename*=UTF-8''{}", encoded(&name))) {
            answer.headers_mut().insert(header::CONTENT_DISPOSITION, value);
        }
    }
    answer
}

/// The title as the name of a file, without what Windows does not take and without signs that hide the end of a name.
fn file_name(title: &str, format: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let clean: String = title.chars().map(|c| if c.is_control() || hidden(c) || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let words = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = words.trim_matches(['.', ' ']).chars().take(80).collect();
    let name = short.trim_end_matches(['.', ' ']);
    format!("{}-{format}.mp4", if name.is_empty() { "video" } else { name })
}

/// A value of `filename*` (RFC 5987).
fn encoded(name: &str) -> String {
    name.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}
