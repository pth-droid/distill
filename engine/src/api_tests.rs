//! Route behaviour found different from the Python app by `tests_app/api_parity.py` (T3, AC-04).
//! Each test calls a handler on a fresh temporary library, as the Python tests call the routes.

use super::*;

struct Library {
    state: AppState,
    root: PathBuf,
}

impl Drop for Library {
    fn drop(&mut self) {
        // The SQLite files stay open until the pool is closed; every Library test runs on a multi-thread runtime.
        if let Some(pool) = self.state.pool() {
            tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(pool.close()));
        }
        self.state.set_library(None, self.root.clone());
        // Windows can hold a closed SQLite file for a moment.
        for _ in 0..40 {
            if std::fs::remove_dir_all(&self.root).is_ok() || !self.root.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

async fn library() -> Library {
    let root = std::env::temp_dir().join(format!("distill-api-test-{}", random_hex(8)));
    let pool = create_library(&root).await.expect("library");
    let state = AppState {
        library: std::sync::Arc::new(std::sync::RwLock::new((Some(pool), root.clone()))),
        token: "test-token".into(),
        ytdlp_updating: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        library_gate: Default::default(),
    };
    Library { state, root }
}

async fn body_of(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes).to_string())))
}

async fn put_settings(library: &Library, body: Value) -> (StatusCode, Value) {
    body_of(settings_put(State(library.state.clone()), Json(body)).await.into_response()).await
}

async fn saved_settings(library: &Library) -> Map<String, Value> {
    load_settings(library.state.pool().as_ref()).await
}

/// Python: `update_settings(value: Preferences)` validates every field (422 with the field names, nothing saved)
/// and refuses a default provider that is not a built-in one or a saved connection (409).
#[tokio::test(flavor = "multi_thread")]
async fn settings_are_validated_like_the_python_preferences_model() {
    let library = library().await;
    let before = saved_settings(&library).await;
    for (body, field) in [
        (json!({"knowledge_level": "expert"}), "body.knowledge_level"),
        (json!({"bogus": 1}), "body.bogus"),
        (json!({"api_connections": {"groq": {"name": "x"}}}), "body.api_connections"),
        (json!({"soniox_model": "whisper"}), "body.soniox_model"),
        (json!({"language": "fr"}), "body.language"),
        (json!(["language"]), "body"),
    ] {
        let (status, value) = put_settings(&library, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(value["detail"], "Check the form values and try again.", "{body}");
        assert!(value["fields"].as_array().unwrap().iter().any(|item| item == field), "{body}: {value}");
    }
    let (status, value) = put_settings(&library, json!({"provider": "nope"})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["detail"], "This connection is unavailable. Add it in Provider access or select another connection.");
    assert_eq!(saved_settings(&library).await, before, "a refused change saved something");

    let (status, value) = put_settings(&library, json!({"language": "en", "knowledge_level": "advanced", "transcription_providers": {"meeting": "local"}})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["preferences"]["output_language"], "en");
    assert_eq!(value["preferences"]["knowledge_level"], "advanced");
    assert_eq!(value["preferences"]["transcription_providers"], json!({"meeting": "local"}));
}

fn python_stamp(value: &str) -> bool {
    // datetime.now(timezone.utc).isoformat(): microseconds and the +00:00 offset.
    let bytes = value.as_bytes();
    value.len() == 32
        && value.ends_with("+00:00")
        && bytes[10] == b'T'
        && bytes[19] == b'.'
        && value[20..26].chars().all(|c| c.is_ascii_digit())
}

/// Python writes every `updated_at` with `utcnow()`; the Rust routes wrote SQLite's millisecond
/// `strftime('%f')` (and `datetime('now')` for looks), so the same column held two formats.
#[tokio::test(flavor = "multi_thread")]
async fn job_and_look_times_are_written_like_python() {
    let library = library().await;
    let pool = library.state.pool().unwrap();
    let preferences = Value::Object(default_settings());
    let id = create_job_row(&pool, &json!({"kind": "import", "preferences": preferences}), "queued").await.unwrap();
    let updated = |pool: SqlitePool, id: String| async move {
        sqlx::query("SELECT updated_at FROM jobs WHERE id=?").bind(id).fetch_one(&pool).await.unwrap().get::<String, _>(0)
    };
    let response = cancel_job(State(library.state.clone()), RoutePath(id.clone())).await;
    assert_eq!(response.status(), StatusCode::OK);
    let stamp = updated(pool.clone(), id.clone()).await;
    assert!(python_stamp(&stamp), "cancel wrote {stamp}");
    let response = retry_job(State(library.state.clone()), RoutePath(id.clone()), Json(json!({}))).await;
    assert_eq!(response.status(), StatusCode::OK);
    let stamp = updated(pool.clone(), id.clone()).await;
    assert!(python_stamp(&stamp), "retry wrote {stamp}");

    let response = save_look(State(library.state.clone()), RoutePath("navy".into()), Json(json!({"light": {"accent": "#123456"}}))).await.into_response();
    assert_eq!(response.status(), StatusCode::OK);
    let stamp: String = sqlx::query("SELECT updated_at FROM looks WHERE id='navy'").fetch_one(&pool).await.unwrap().get(0);
    assert!(python_stamp(&stamp), "save look wrote {stamp}");
}

/// Python `deck_edits.problem`: an objective or takeaway that is too long or empty gets the same
/// message as any other slide text (found by api_parity: "objective too long").
#[test]
fn objectives_and_takeaways_name_their_limit_or_say_they_are_empty() {
    let plan = |objectives: Value, takeaways: Value| json!({"title": "T", "objectives": objectives, "takeaways": takeaways, "parts": []});
    let too_long = "A slide text is too long: its place holds at most";
    for (mut lecture, expected) in [
        (plan(json!(["y".repeat(241), "ok"]), json!(["a", "b"])), format!("{too_long} 240 characters.")),
        (plan(json!(["a", "b"]), json!(["ok", "z".repeat(261)])), format!("{too_long} 260 characters.")),
        (plan(json!(["", "b"]), json!(["a", "b"])), "A slide text is empty. Type it again, or press Esc in it to put the old text back.".to_string()),
        (plan(json!(["a", "b"]), json!(["a", ""])), "A slide text is empty. Type it again, or press Esc in it to put the old text back.".to_string()),
    ] {
        let error = deck_edits::normalize_lecture(&mut lecture).unwrap_err();
        assert_eq!(error.status, 422);
        assert_eq!(error.message, expected);
    }
}

/// Python `save_look(look, value: LookChange)`: a refused look change is FastAPI's 422 with the
/// fields that failed, as for every other form, and nothing is saved.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_look_change_names_its_fields() {
    let library = library().await;
    for (body, field) in [
        (json!({"light": {"accent": "blue"}}), "body.light.accent"),
        (json!({"light": {"glow": "#123456"}}), "body.light.glow.[key]"),
        (json!({"dark": "#123456"}), "body.dark"),
        (json!({"display": "comic"}), "body.display"),
        (json!({"sans": ""}), "body.sans"),
        (json!({"shadow": true}), "body.shadow"),
        (json!("navy"), "body"),
    ] {
        let response = save_look(State(library.state.clone()), RoutePath("navy".into()), Json(body.clone())).await.into_response();
        let (status, value) = body_of(response).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(value["detail"], "Check the form values and try again.", "{body}");
        assert!(value["fields"].as_array().map_or(false, |fields| fields.iter().any(|item| item == field)), "{body}: {value}");
    }
    let saved: i64 = sqlx::query("SELECT count(*) FROM looks").fetch_one(&library.state.pool().unwrap()).await.unwrap().get(0);
    assert_eq!(saved, 0);
    let response = save_look(State(library.state.clone()), RoutePath("navy".into()), Json(json!({"light": {"accent": "#ABCDEF"}, "display": null}))).await.into_response();
    assert_eq!(response.status(), StatusCode::OK);
}

/// test_deck_structure.py::test_the_schema_the_ai_is_sent_does_not_mention_hiding (characterization, T3):
/// hiding is the reader's choice, so the slide contract sent to the AI has no `hidden` field.
#[test]
fn the_schema_the_ai_is_sent_does_not_mention_hiding() {
    for schema in [schemas::lecture_parts(), schemas::lecture_frame()] {
        assert!(!schema.to_string().contains("hidden"));
    }
}

/// Tests that change process-wide environment variables hold this lock, so no other such test runs meanwhile.
pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sets environment variables for one test and puts the old values back when dropped.
pub(crate) struct EnvChange(Vec<(String, Option<std::ffi::OsString>)>);

impl EnvChange {
    pub(crate) fn new() -> Self {
        EnvChange(Vec::new())
    }

    pub(crate) fn set(&mut self, name: &str, value: Option<&std::ffi::OsStr>) {
        if !self.0.iter().any(|(saved, _)| saved == name) {
            self.0.push((name.to_string(), std::env::var_os(name)));
        }
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
}

impl Drop for EnvChange {
    fn drop(&mut self) {
        for (name, value) in self.0.drain(..).rev() {
            match value {
                Some(value) => std::env::set_var(&name, value),
                None => std::env::remove_var(&name),
            }
        }
    }
}

/// test_share.py::test_tailscale_link_finds_the_serve_path_that_reaches_this_port, last case
/// (characterization, T3): with no tailscale command on PATH or in Program Files, sharing still answers,
/// with the command that would serve this app. The api_parity harness cannot hide the installed
/// Tailscale from a child process, because Windows sets ProgramFiles again for each new process.
#[tokio::test(flavor = "multi_thread")]
async fn without_tailscale_the_share_offers_the_serve_command() {
    let _lock = ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let empty = std::env::temp_dir().join(format!("distill-no-tailscale-{}", random_hex(6)));
    std::fs::create_dir_all(&empty).unwrap();
    let mut env = EnvChange::new();
    env.set("PATH", Some(empty.as_os_str()));
    env.set("ProgramFiles", Some(empty.as_os_str()));
    let link = share::tailscale_link(8767).await;
    drop(env);
    let _ = std::fs::remove_dir_all(&empty);
    assert_eq!(link, json!({"installed": false, "connected": false, "url": null,
                            "command": "tailscale serve --bg --set-path /distill/share http://127.0.0.1:8767/share"}));
}

/// AC-G2: the connection route and saved settings accept the native Gemini format (Rust only, delta G-P1);
/// an unknown format is still refused.
#[test]
fn connections_accept_the_gemini_format() {
    let gemini = json!({"name": "Google Gemini", "endpoint": "https://generativelanguage.googleapis.com/v1beta",
                        "model": "gemini-2.5-flash", "protocol": "gemini", "api_key": "test-key"});
    assert_eq!(connection_body(&gemini).ok().map(|body| body.protocol), Some("gemini".to_string()));
    let bogus = json!({"name": "x", "endpoint": "https://x.example/v1", "model": "m", "protocol": "bogus"});
    assert!(connection_body(&bogus).is_err());
    let saved = json!({"name": "Google Gemini", "endpoint": "https://generativelanguage.googleapis.com/v1beta",
                       "model": "gemini-2.5-flash", "protocol": "gemini"});
    assert_eq!(api_connection_value(&saved, "body.api_connections.api_gemini").unwrap()["protocol"], "gemini");
    assert!(api_connection_value(&json!({"protocol": "bogus"}), "body.api_connections.api_x").is_err());
}
