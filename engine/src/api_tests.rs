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

/// AC-S1: removing a title is the presenter's choice in edit mode, so the slide contract sent to the
/// AI has no `title_hidden` field, while a saved plan keeps it.
#[test]
fn the_schema_the_ai_is_sent_does_not_mention_removed_titles() {
    for schema in [schemas::lecture_parts(), schemas::lecture_frame()] {
        assert!(!schema.to_string().contains("title_hidden"));
    }
}

const BROWSER_LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests_app/fixtures/browser-library.json");

/// A saved lecture deck in the library: the browser fixture's source and ideas, a plan with a points
/// slide and a table, and the generation row. `look` is the deck's look in its metadata, if any.
async fn deck(library: &Library, look: Option<&str>, format: &str) -> String {
    let pool = library.state.pool().unwrap();
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(BROWSER_LIBRARY).unwrap()).unwrap();
    let (source, knowledge) = (&fixture["pages"][0]["source"], &fixture["pages"][0]["knowledge"]);
    let slide = |layout: &str, title: &str, points: Value, columns: Value| {
        json!({"layout": layout, "title": title, "points": points, "columns": columns, "entries": [],
               "unit_ids": ["u1"], "notes": "", "hidden": false})
    };
    let lecture = json!({"title": "Rang cà phê", "objectives": ["Hiểu nhiệt", "Đọc bằng chứng"], "takeaways": ["Nhiệt", "Thời gian"],
        "parts": [{"chapter_id": "overview", "slides": [
            slide("points", "Nhiệt đi trước", json!(["Một", "Hai", "Ba"]), json!([])),
            slide("table", "Bảng", json!([]), json!([{"heading": "A", "points": ["a0", "a1"]}, {"heading": "B", "points": ["b0", "b1"]}])),
        ]}]});
    let job = create_job_row(&pool, &json!({"kind": "import", "preferences": Value::Object(default_settings())}), "complete").await.unwrap();
    let folder = library.root.join("jobs").join(&job);
    std::fs::create_dir_all(&folder).unwrap();
    for (name, value) in [("source.json", source), ("knowledge.json", knowledge), ("lecture.json", &lecture)] {
        pipeline::write_json(&folder.join(name), value).unwrap();
    }
    let page = renderer::lecture_page(source, knowledge, &lecture, None, look.unwrap_or("forest"), false, false).unwrap();
    renderer::write_page(&folder.join("page.html"), &page).unwrap();
    let mut metadata = json!({"output_format": format, "title": "Rang cà phê"});
    if let Some(look) = look {
        metadata["slide_theme"] = json!(look);
    }
    let id = random_hex(16);
    sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&id).bind(&job).bind("fixture").bind("Rang cà phê").bind("Tóm tắt").bind("vi").bind("codex").bind("")
        .bind(format!("jobs/{job}/page.html")).bind(metadata.to_string()).bind(utcnow())
        .execute(&pool).await.unwrap();
    id
}

fn deck_folder(library: &Library, id: &str) -> PathBuf {
    let pool = library.state.pool().unwrap();
    let path: String = tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(
            sqlx::query("SELECT page_path FROM generations WHERE id=?").bind(id).fetch_one(&pool),
        )
    })
    .unwrap()
    .get(0);
    library.root.join(path).parent().unwrap().to_path_buf()
}

fn saved_plan(folder: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join("lecture.json")).unwrap()).unwrap()
}

/// AC-S1, AC-S2: one save carries text changes, a removed title and removed blocks; the deck is
/// drawn again without them, the title still names its slide, and Undo puts everything back.
#[tokio::test(flavor = "multi_thread")]
async fn a_save_removes_a_title_and_blocks_and_undo_puts_them_back() {
    let library = library().await;
    let id = deck(&library, Some("forest"), "lecture").await;
    let folder = deck_folder(&library, &id);
    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "changes": [{"field": "parts.0.slides.0.points.2", "span": "", "text": "Ba đã sửa"}],
                      "removals": ["parts.0.slides.0.points.0", "parts.0.slides.1.rows.1"], "titles": {"parts.0.slides.0": true}});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let plan = saved_plan(&folder);
    let first = &plan["parts"][0]["slides"][0];
    // The text change named its place as the page showed it, before the removal moved it up.
    assert_eq!(first["points"], json!(["Hai", "Ba đã sửa"]));
    assert_eq!((first["title"].as_str(), first["title_hidden"].as_bool()), (Some("Nhiệt đi trước"), Some(true)));
    assert_eq!(plan["parts"][0]["slides"][1]["columns"], json!([{"heading": "A", "points": ["a0"]}, {"heading": "B", "points": ["b0"]}]));
    let page = std::fs::read_to_string(folder.join("page.html")).unwrap();
    let start = page.find("data-slide=\"0.0\"").unwrap();
    let frame = &page[start..start + page[start..].find("</article>").unwrap()];
    assert!(frame.contains(": Nhiệt đi trước\"") && frame.contains(" untitled\"") && !frame.contains("<h2"), "{frame}");

    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "changes": [], "op": {"type": "undo"}});
    let (status, value) = body_of(edit_structure(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let plan = saved_plan(&folder);
    assert_eq!(plan["parts"][0]["slides"][0]["points"], json!(["Một", "Hai", "Ba"]));
    assert_eq!(plan["parts"][0]["slides"][0]["title_hidden"], false);
    assert_eq!(plan["parts"][0]["slides"][1]["columns"][0]["points"], json!(["a0", "a1"]));
}

/// AC-S2: a removal that would break a slide is refused with its message and changes nothing; a
/// save with an old version changes nothing either (version-guarded).
#[tokio::test(flavor = "multi_thread")]
async fn a_save_that_breaks_a_slide_or_comes_late_changes_nothing() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let before = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "changes": [], "removals": ["parts.0.slides.1.rows.0", "parts.0.slides.1.rows.1"]});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("A table needs at least one row. Delete the whole slide instead.")));
    let body = json!({"version": "0000000000000000", "changes": [], "titles": {"parts.0.slides.0": true}});
    let (status, _) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body = json!({"version": version, "changes": [], "removals": ["parts.0.slides.0.notes"]});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
    let body = json!({"version": version, "changes": []});
    let (status, _) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(std::fs::read_to_string(folder.join("lecture.json")).unwrap(), before);
}

/// AC-S1, AC-S2: a structure edit carries the removals and title changes not saved yet, as it
/// carries text changes; the edit page carries the removal rules as data.
#[tokio::test(flavor = "multi_thread")]
async fn a_structure_edit_carries_unsaved_removals_and_the_page_carries_the_rules() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let response = slides_edit(State(library.state.clone()), RoutePath(id.clone())).await;
    let (status, page) = body_of(response).await;
    assert_eq!(status, StatusCode::OK);
    let page = page.as_str().unwrap().to_string();
    let start = page.find(r#"<script type="application/json" id="distill-removable">"#).expect("the rules are on the page");
    let end = start + page[start..].find("</script>").unwrap();
    let rules: Value = serde_json::from_str(&page[start..end].split_once('>').unwrap().1).unwrap();
    assert_eq!(rules["parts.0.slides.0.points"]["count"], 3);
    assert_eq!(rules["parts.0.slides.1.rows"]["keep"], 1);

    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "changes": [], "removals": ["parts.0.slides.0.points.1"], "titles": {"parts.0.slides.1": true},
                      "op": {"type": "duplicate", "slide": [0, 1]}});
    let (status, value) = body_of(edit_structure(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let plan = saved_plan(&folder);
    assert_eq!(plan["parts"][0]["slides"][0]["points"], json!(["Một", "Ba"]));
    assert_eq!(plan["parts"][0]["slides"][2]["title_hidden"], true);
}

/// AC-S3: a deck takes another look: its metadata names it, the deck and its phone copy are drawn
/// in it, and a deck whose metadata names no look reads as the look the engine already falls back to.
#[tokio::test(flavor = "multi_thread")]
async fn a_deck_takes_another_look_with_its_phone_copy() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let (status, value) = body_of(deck_look_get(State(library.state.clone()), RoutePath(id.clone())).await).await;
    assert_eq!((status, value), (StatusCode::OK, json!({"look": "forest"})));
    let pool = library.state.pool().unwrap();
    let generation = generation_record(&pool, &id).await.unwrap();
    share::render_phone(Some(&pool), &library.root, &generation).await.unwrap();

    let (status, value) = body_of(deck_look_put(State(library.state.clone()), RoutePath(id.clone()), Json(json!({"look": "navy"}))).await).await;
    assert_eq!((status, value), (StatusCode::OK, json!({"look": "navy"})));
    let generation = generation_record(&pool, &id).await.unwrap();
    assert_eq!(generation["metadata"]["slide_theme"], "navy");
    assert_eq!(generation["metadata"]["title"], "Rang cà phê", "other metadata stays");
    for name in ["page.html", share::PHONE_PAGE] {
        assert!(std::fs::read_to_string(folder.join(name)).unwrap().contains(r#"data-look="navy""#), "{name}");
    }
    let (_, value) = body_of(deck_look_get(State(library.state.clone()), RoutePath(id.clone())).await).await;
    assert_eq!(value, json!({"look": "navy"}));
}

/// AC-S3: an unknown look, a page that is not a deck and records that cannot be read give plain errors.
#[tokio::test(flavor = "multi_thread")]
async fn a_look_change_that_cannot_happen_says_why() {
    let library = library().await;
    let id = deck(&library, Some("forest"), "lecture").await;
    let put = |id: String, body: Value| deck_look_put(State(library.state.clone()), RoutePath(id), Json(body));
    let (status, value) = body_of(put(id.clone(), json!({"look": "rainbow"})).await).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("This slide look is not known.")));
    let (status, _) = body_of(put(id.clone(), json!({"look": "navy", "extra": 1})).await).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let page = deck(&library, None, "page").await;
    let (status, value) = body_of(put(page, json!({"look": "navy"})).await).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("Only lecture slides have a look.")));
    std::fs::remove_file(deck_folder(&library, &id).join("lecture.json")).unwrap();
    let (status, value) = body_of(put(id.clone(), json!({"look": "navy"})).await).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::GONE, Some("The saved slides cannot be read again, so their look cannot change.")));
    let pool = library.state.pool().unwrap();
    assert_eq!(generation_record(&pool, &id).await.unwrap()["metadata"]["slide_theme"], "forest", "nothing was saved");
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
