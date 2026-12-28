//! Route behaviour found different from the Python app by `tests_app/api_parity.py` (T3, AC-04).
//! Each test calls a handler on a fresh temporary library, as the Python tests call the routes.

use super::*;

#[path = "ask_ai_tests.rs"]
mod ask_ai_tests;
#[path = "last_stop_tests.rs"]
mod last_stop_tests;
#[path = "page_edit_tests.rs"]
mod page_edit_tests;
#[path = "release_copy_tests.rs"]
mod release_copy_tests;

struct Library {
    state: AppState,
    root: PathBuf,
}

impl Drop for Library {
    fn drop(&mut self) {
        // The SQLite files stay open until the pool is closed. A Library test runs on a multi-thread runtime, which
        // closes the pool here; a test on a current-thread runtime (the tests of the tool, whose stand-in is placed
        // for one thread) closes it itself, with `close`, before the end.
        if let Some(pool) = self.state.pool() {
            let multi = tokio::runtime::Handle::try_current().is_ok_and(|handle| handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread);
            if multi {
                tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(pool.close()));
            }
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

impl Library {
    /// Closes the database. A test on a current-thread runtime calls it before it ends.
    async fn close(&self) {
        if let Some(pool) = self.state.pool() {
            pool.close().await;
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
        illustrations: Default::default(),
        local_files: Default::default(),
        video: Default::default(),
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

/// Change summary-video, AC-V36: which key of the Gemini voice is used, with what is there of the three.
#[test]
fn the_gemini_voice_takes_its_own_variable_then_the_saved_key_then_the_general_one() {
    let used = |own: &str, saved: &str, general: &str| {
        let variable = |name: &str| match name {
            "GEMINI_VOICE_API_KEY" => Some(own.to_string()),
            "GEMINI_API_KEY" => Some(general.to_string()),
            other => panic!("{other} was read"),
        };
        gemini_voice_key(variable, || Some(saved.to_string()))
    };
    let key = |value: &str, from| Some((value.to_string(), from));
    assert_eq!(used(" own ", "saved", "general"), key("own", Some("GEMINI_VOICE_API_KEY")));
    assert_eq!(used(" ", "saved", "general"), key("saved", None));
    assert_eq!(used("", " ", " general\n"), key("general", Some("GEMINI_API_KEY")));
    assert_eq!(used("", "", "\t "), None);
    assert_eq!(gemini_voice_key(|_| None, || None), None);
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

/// Task I2: the two illustration settings are checked like the picture settings. The shape is checked first (422,
/// nothing saved); then a choice that cannot work is refused (409): the style "realistic" while no picture service
/// is chosen, and a provider that is no picture service (here DeepSeek and a legacy name with no saved connection).
/// The choice "illustration" and "claude_code" or "off" is saved, and a save that does not name them leaves them
/// alone. Part B of local-sources-r2 (Codex, Gemini and OpenAI-compatible connections) is in the next test.
#[tokio::test(flavor = "multi_thread")]
async fn the_illustration_settings_are_validated_and_only_a_usable_choice_is_saved() {
    let library = library().await;
    let before = saved_settings(&library).await;
    for (body, field) in [
        (json!({"illustration_style": "photo"}), "body.illustration_style"),
        (json!({"illustration_style": 3}), "body.illustration_style"),
        (json!({"illustration_style": ["illustration"]}), "body.illustration_style"),
        (json!({"illustration_provider": 3}), "body.illustration_provider"),
        (json!({"illustration_provider": "Not An Id"}), "body.illustration_provider"),
        (json!({"illustration_provider": ""}), "body.illustration_provider"),
    ] {
        let (status, value) = put_settings(&library, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(value["fields"].as_array().unwrap().iter().any(|item| item == field), "{body}: {value}");
    }
    for (body, why) in [
        (json!({"illustration_style": "realistic"}), "no image service"),
        (json!({"illustration_provider": "deepseek"}), "only Claude Code makes illustrations"),
        (json!({"illustration_provider": "openai_compatible"}), "only Claude Code makes illustrations"),
    ] {
        let (status, value) = put_settings(&library, body.clone()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body} ({why})");
        assert!(value["detail"].as_str().unwrap().contains("illustration"), "{value}");
    }
    assert_eq!(saved_settings(&library).await, before, "a refused change saved something");

    let (status, value) = put_settings(&library, json!({"illustration_style": "illustration", "illustration_provider": "claude_code"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["preferences"]["illustration_style"], "illustration");
    assert_eq!(value["preferences"]["illustration_provider"], "claude_code");
    // A save of something else keeps them, and a saved choice that is not changed is not checked again.
    let (status, value) = put_settings(&library, json!({"language": "en"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["preferences"]["illustration_provider"], "claude_code");
    let (status, value) = put_settings(&library, json!({"illustration_provider": "off"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["preferences"]["illustration_provider"], "off");
    // `null` is accepted for a listed key and drops it, like every other optional setting.
    let (status, _) = put_settings(&library, json!({"illustration_style": null})).await;
    assert_eq!(status, StatusCode::OK);
}

/// Part B of local-sources-r2: Codex and a saved Gemini or OpenAI-compatible connection can be chosen to make pictures,
/// and a style is checked against the service it is chosen with: Claude makes the drawing only. A connection of
/// another protocol, a name that is not saved and DeepSeek cannot be chosen. A choice that is not changed is not checked
/// again, and a service can always be turned off.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_service_and_the_style_it_can_make_are_checked_when_they_are_chosen() {
    let library = library().await;
    let connection = |protocol: &str, extra: Value| {
        let mut value = json!({"name": "Service", "endpoint": "https://images.example.com/v1", "model": "image-model", "protocol": protocol});
        value.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap());
        value
    };
    let (status, value) = put_settings(
        &library,
        json!({"api_connections": {
            "api_gem": connection("gemini", json!({"name": "My Gemini", "price_per_picture": 0.04})),
            "api_oai": connection("openai", json!({"name": "My Images"})),
            "api_ant": connection("anthropic", json!({"name": "My Claude"})),
        }}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["preferences"]["api_connections"]["api_gem"]["price_per_picture"], 0.04);
    assert!(value["preferences"]["api_connections"]["api_oai"].get("price_per_picture").is_none(), "no price, no field");
    // Not services: another protocol, a name that is not saved, DeepSeek.
    for id in ["api_ant", "api_gone", "deepseek"] {
        let (status, value) = put_settings(&library, json!({"illustration_provider": id})).await;
        assert_eq!(status, StatusCode::CONFLICT, "{id}: {value}");
        assert!(value["detail"].as_str().unwrap().contains("cannot make illustration pictures"), "{value}");
    }
    // Services: Codex, and each connection, with the style that they make (both).
    for (provider, style) in [("codex", "realistic"), ("api_gem", "realistic"), ("api_oai", "illustration"), ("api_oai", "realistic"), ("codex", "illustration")] {
        let (status, value) = put_settings(&library, json!({"illustration_provider": provider, "illustration_style": style})).await;
        assert_eq!(status, StatusCode::OK, "{provider} {style}: {value}");
        assert_eq!((value["preferences"]["illustration_provider"].clone(), value["preferences"]["illustration_style"].clone()), (json!(provider), json!(style)));
    }
    // Claude makes the drawing only: the realistic style is refused with it, whichever of the two changes.
    let (status, value) = put_settings(&library, json!({"illustration_provider": "api_gem", "illustration_style": "realistic"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let before = saved_settings(&library).await;
    let (status, value) = put_settings(&library, json!({"illustration_provider": "claude_code"})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    assert!(value["detail"].as_str().unwrap().contains("Claude makes drawings (SVG) only"), "{value}");
    assert_eq!(saved_settings(&library).await, before, "a refused change saved something");
    let (status, value) = put_settings(&library, json!({"illustration_provider": "claude_code", "illustration_style": "realistic"})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    let (status, value) = put_settings(&library, json!({"illustration_provider": "claude_code", "illustration_style": "illustration"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let (status, value) = put_settings(&library, json!({"illustration_style": "realistic"})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    assert!(value["detail"].as_str().unwrap().contains("Claude makes drawings (SVG) only"), "{value}");
    // A service can always be turned off, whatever style is saved; with none chosen the picture style is refused.
    let (status, _) = put_settings(&library, json!({"illustration_provider": "codex", "illustration_style": "realistic"})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, value) = put_settings(&library, json!({"illustration_provider": "off"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["preferences"]["illustration_style"], "realistic", "the style is kept");
    let (status, value) = put_settings(&library, json!({"illustration_style": "illustration"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let (status, value) = put_settings(&library, json!({"illustration_style": "realistic"})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    assert!(value["detail"].as_str().unwrap().contains("needs a picture service"), "{value}");
}

/// The price per picture of a connection is a number of US dollars, from 0 to 1000, or no price at all. Anything else
/// is refused (422) and nothing is saved; `null` means no price.
#[tokio::test(flavor = "multi_thread")]
async fn the_price_per_picture_of_a_connection_is_a_number_or_nothing() {
    let library = library().await;
    let body = |price: Value| json!({"api_connections": {"api_gem": {"name": "G", "endpoint": "https://g.example.com/v1beta", "model": "m", "protocol": "gemini", "price_per_picture": price}}});
    let before = saved_settings(&library).await;
    for bad in [json!(-0.01), json!("0.04"), json!(1000.5), json!(true), json!([0.04]), json!({"usd": 1})] {
        let (status, value) = put_settings(&library, body(bad.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        assert!(value["fields"].as_array().unwrap().iter().any(|item| item == "body.api_connections.api_gem.price_per_picture"), "{bad}: {value}");
    }
    assert_eq!(saved_settings(&library).await, before, "a refused price saved something");
    for (price, kept) in [(json!(0), json!(0.0)), (json!(0.04), json!(0.04)), (json!(1000), json!(1000.0))] {
        let (status, value) = put_settings(&library, body(price.clone())).await;
        assert_eq!(status, StatusCode::OK, "{price}: {value}");
        assert_eq!(value["preferences"]["api_connections"]["api_gem"]["price_per_picture"].as_f64(), kept.as_f64(), "{price}");
    }
    let (status, value) = put_settings(&library, body(json!(null))).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(value["preferences"]["api_connections"]["api_gem"].get("price_per_picture").is_none(), "{value}");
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
    let page = renderer::lecture_page(source, knowledge, &lecture, None, look.unwrap_or("forest"), false).unwrap();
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

/// Change `small-fixes`, item A: a deck saved with internal ids in its review notes is viewed (on screen and as the
/// exported file) with the notes in words, drawn from its records; the saved file is not rewritten by a view. A deck
/// whose notes hold no id is served as it was saved.
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_deck_is_viewed_with_its_review_notes_in_words_and_not_rewritten() {
    let library = library().await;
    let pool = library.state.pool().unwrap();
    let id = deck(&library, Some("forest"), "lecture").await;
    let folder = deck_folder(&library, &id);
    let saved = std::fs::read_to_string(folder.join("page.html")).unwrap();
    let view = |export: bool| {
        let state = library.state.clone();
        let id = id.clone();
        async move {
            let response = if export {
                generation_export(State(state), RoutePath(id)).await.into_response()
            } else {
                generation_page(State(state), RoutePath(id)).await.into_response()
            };
            let (status, body) = body_of(response).await;
            assert_eq!(status, StatusCode::OK);
            body.as_str().expect("a page").to_string()
        }
    };

    // No id in any note: the page is the saved one.
    let as_saved = with_custom_look(Some(&pool), saved.clone()).await;
    assert_eq!(view(false).await, as_saved);
    // The export adds what a file read on its own needs (change export-html-fixes), and nothing else.
    assert_eq!(view(true).await, crate::renderer::for_export(&as_saved));

    // Notes as the reviewing model and the app wrote them: ids of the piece's ideas, a passage and a missing idea.
    let mut knowledge: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("knowledge.json")).unwrap()).unwrap();
    knowledge["limitations"] = json!(["u1: nguồn chỉ nêu một ví dụ (s000099).", "Còn một giới hạn thường."]);
    knowledge["main_conclusion_caveats"] = json!(["Kết luận chưa kiểm chứng (extraction_0000_u9)."]);
    knowledge["units"][0]["caveats"] = json!(["Source review: không có số liệu ở extraction_0000_u9."]);
    pipeline::write_json(&folder.join("knowledge.json"), &knowledge).unwrap();
    let title = knowledge["units"][0]["title"].as_str().unwrap().to_string();
    for export in [false, true] {
        let page = view(export).await;
        let text = crate::test_notes::visible_text(&page);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text.contains(&format!("“{title}”: nguồn chỉ nêu một ví dụ.")), "export {export}");
        assert!(text.contains("Kết luận chưa kiểm chứng."), "export {export}");
        assert!(text.contains("Kiểm tra nguồn: không có số liệu ở."), "export {export}");
        assert!(text.contains("Còn một giới hạn thường."), "export {export}");
        assert!(!page.contains("extraction_0000_u9") && !page.contains("s000099") && !page.contains("Source review"), "export {export}");
        let unchanged = if export { crate::renderer::for_export(&as_saved) } else { as_saved.clone() };
        assert!(page.contains(r#"data-look="forest""#) && page != unchanged, "export {export}");
    }
    assert_eq!(std::fs::read_to_string(folder.join("page.html")).unwrap(), saved, "a view writes nothing");
    assert!(std::fs::read_to_string(folder.join("knowledge.json")).unwrap().contains("extraction_0000_u9"), "the record keeps what was saved");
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

/// AC-S3: a deck takes another look: its metadata names it, the deck is drawn
/// in it, and a deck whose metadata names no look reads as the look the engine already falls back to.
#[tokio::test(flavor = "multi_thread")]
async fn a_deck_takes_another_look() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let (status, value) = body_of(deck_look_get(State(library.state.clone()), RoutePath(id.clone())).await).await;
    assert_eq!((status, value), (StatusCode::OK, json!({"look": "forest"})));
    let pool = library.state.pool().unwrap();
    let (status, value) = body_of(deck_look_put(State(library.state.clone()), RoutePath(id.clone()), Json(json!({"look": "navy"}))).await).await;
    assert_eq!((status, value), (StatusCode::OK, json!({"look": "navy"})));
    let generation = generation_record(&pool, &id).await.unwrap();
    assert_eq!(generation["metadata"]["slide_theme"], "navy");
    assert_eq!(generation["metadata"]["title"], "Rang cà phê", "other metadata stays");
    assert!(std::fs::read_to_string(folder.join("page.html")).unwrap().contains(r#"data-look="navy""#));
    let (_, value) = body_of(deck_look_get(State(library.state.clone()), RoutePath(id.clone())).await).await;
    assert_eq!(value, json!({"look": "navy"}));
}

/// `editor-finishing` M4-S, AC-S3 and AC-S5: a text edit, a structure edit, an undo and a look change draw the deck alone.
/// A phone copy that an earlier version left keeps its bytes, and a folder without one gets none.
#[tokio::test(flavor = "multi_thread")]
async fn no_write_of_a_deck_makes_or_changes_a_phone_copy() {
    let library = library().await;
    for old in [Some("<!doctype html><p>Old phone copy</p>"), None] {
        let id = deck(&library, None, "lecture").await;
        let folder = deck_folder(&library, &id);
        let file = folder.join("lecture-phone.html");
        if let Some(old) = old {
            std::fs::write(&file, old).unwrap();
        }
        let untouched = |after: &str| assert!(std::fs::read_to_string(&file).ok().as_deref() == old, "the phone copy after {after}");
        let version = || deck_edits::records_version(&folder).unwrap();
        let body = json!({"version": version(), "changes": [{"field": "parts.0.slides.0.points.0", "span": "", "text": "Một khác"}]});
        let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        untouched("a text edit");
        for op in [json!({"type": "add", "layout": "points", "part": 0, "index": 1}), json!({"type": "undo"})] {
            let (status, value) = structure_op(&library, &id, json!({"version": version(), "op": op})).await;
            assert_eq!(status, StatusCode::OK, "{value}");
            untouched(&op.to_string());
        }
        let (status, value) = body_of(deck_look_put(State(library.state.clone()), RoutePath(id.clone()), Json(json!({"look": "navy"}))).await).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        untouched("a look change");
        let page = std::fs::read_to_string(folder.join("page.html")).unwrap();
        assert!(page.contains("Một khác") && page.contains(r#"data-look="navy""#), "the deck itself is drawn again");
    }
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

/// Tests that change process-wide environment variables (ProgramFiles, the browser folders) hold this lock
/// for writing (`env_changes`), and so run alone. Tests that start a program by name need PATH as it is (a fake
/// tool of `screen_fetch` starts `powershell`, the launch test starts `cmd`): they hold it for reading
/// (`env_as_it_is`), so they still run beside each other, and never while a test changes PATH.
///
/// PATH itself is changed only in a process of its own (`alone`). Every test that uses FFmpeg finds it by PATH, and
/// a child process gets the PATH of the moment; a lock helps only the tests that remember to take it.
pub(crate) static ENV_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

pub(crate) fn env_changes() -> std::sync::RwLockWriteGuard<'static, ()> {
    ENV_LOCK.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn env_as_it_is() -> std::sync::RwLockReadGuard<'static, ()> {
    ENV_LOCK.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

const ALONE: &str = "DISTILL_TEST_ALONE";

/// For a test that changes what the whole process uses. In the shared process it runs the named test (the caller)
/// again in a process of its own, fails when that fails, and says `false`: the caller has nothing more to do. In
/// that other process it says `true`.
pub(crate) fn alone(test: &str) -> bool {
    if std::env::var(ALONE).is_ok_and(|name| name == test) {
        return true;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env(ALONE, test)
        .output()
        .unwrap();
    let said = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success() && said.contains("1 passed"), "{test} in a process of its own:\n{said}");
    false
}

/// Sets environment variables for one test and puts the old values back when dropped.
pub(crate) struct EnvChange(Vec<(String, Option<std::ffi::OsString>)>);

impl EnvChange {
    pub(crate) fn new() -> Self {
        EnvChange(Vec::new())
    }

    pub(crate) fn set(&mut self, name: &str, value: Option<&std::ffi::OsStr>) {
        assert!(!name.eq_ignore_ascii_case("PATH") || std::env::var_os(ALONE).is_some(), "a test that changes PATH runs alone (see `alone`)");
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

/// A JSON block the edit page carries, by its id.
fn page_json(page: &str, id: &str) -> Value {
    let marker = format!(r#"<script type="application/json" id="{id}">"#);
    let start = page.find(&marker).unwrap_or_else(|| panic!("{id} is on the page")) + marker.len();
    let end = start + page[start..].find("</script>").unwrap();
    serde_json::from_str(&page[start..end]).unwrap()
}

async fn edit_page_of(library: &Library, id: &str) -> String {
    let (status, page) = body_of(slides_edit(State(library.state.clone()), RoutePath(id.to_string())).await).await;
    assert_eq!(status, StatusCode::OK);
    page.as_str().unwrap().to_string()
}

async fn structure_op(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(edit_structure(State(library.state.clone()), RoutePath(id.to_string()), Json(body)).await).await
}

/// AC-S4, AC-S5: the edit page says where each slide's bars put a slide; a template goes in there at
/// once with the pending work, as an edit step, its texts listed as placeholders until typed over.
#[tokio::test(flavor = "multi_thread")]
async fn a_blank_slide_goes_in_at_a_bar_and_its_placeholders_go_as_they_are_typed_over() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let page = edit_page_of(&library, &id).await;
    let points = page_json(&page, "distill-insert");
    let offered: Vec<&Value> = points.as_object().unwrap().values().collect();
    assert!(offered.contains(&&json!({"before": [0, 0], "after": [0, 1]})), "{points}");
    assert!(offered.contains(&&json!({"before": [0, 1], "after": [0, 2]})), "{points}");
    assert_eq!(page_json(&page, "distill-placeholders"), json!([]));

    let version = deck_edits::records_version(&folder).unwrap();
    let refused = json!({"version": version, "op": {"type": "add", "layout": "points", "part": 0, "index": 3}});
    let (status, value) = structure_op(&library, &id, refused).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("A slide cannot go there. Cancel, then edit again.")));
    // Text changes, then removals, then the new slide: the places the page showed stay true.
    let body = json!({"version": version, "changes": [{"field": "parts.0.slides.1.title", "span": "", "text": "Bảng mới"}],
                      "removals": ["parts.0.slides.0.points.0"], "op": {"type": "add", "layout": "compare", "part": 0, "index": 1}});
    let (status, value) = structure_op(&library, &id, body).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["at"], "0.1");
    let plan = saved_plan(&folder);
    let slides = plan["parts"][0]["slides"].as_array().unwrap();
    assert_eq!(slides.len(), 3);
    assert_eq!(slides[0]["points"], json!(["Hai", "Ba"]));
    assert_eq!((slides[1]["layout"].as_str(), slides[1]["title"].as_str()), (Some("compare"), Some("Tiêu đề slide")));
    assert_eq!(slides[2]["title"], "Bảng mới");
    let page = edit_page_of(&library, &id).await;
    let placeholders = page_json(&page, "distill-placeholders");
    assert!(placeholders.as_array().unwrap().contains(&json!("parts.0.slides.1.columns.1.points.2")), "{placeholders}");

    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "changes": [{"field": "parts.0.slides.1.title", "span": "", "text": "Hai cách rang"}],
                      "removals": ["parts.0.slides.1.columns.0.points.0"]});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let added = &saved_plan(&folder)["parts"][0]["slides"][1];
    let left = added["placeholders"].as_array().unwrap();
    assert!(!left.contains(&json!("title")) && left.contains(&json!("columns.0.points.1")) && !left.contains(&json!("columns.0.points.2")), "{left:?}");

    for _ in 0..2 {
        let version = deck_edits::records_version(&folder).unwrap();
        let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "undo"}})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
    }
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"].as_array().unwrap().len(), 2);
}

/// AC-M2, AC-M4: a block takes a new place with the unsaved work, as one edit step. The answer names the block's new
/// place, so the editor selects it again; Undo gives back the saved bytes, and a request that is not well formed is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_block_moves_in_its_list_with_the_unsaved_work_and_undo_puts_it_back() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    // Saved once by the app, so the bytes are the app's own form.
    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "show", "slide": [0, 0]}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let start = std::fs::read(folder.join("lecture.json")).unwrap();
    let version = deck_edits::records_version(&folder).unwrap();
    let list = "parts.0.slides.0.points";
    for op in [
        json!({"type": "reorder", "list": "a list!", "from": 0, "gap": 2}),
        json!({"type": "reorder", "list": list, "from": -1, "gap": 2}),
        json!({"type": "reorder", "list": list, "from": 0, "gap": 100}),
        json!({"type": "reorder", "from": 0, "gap": 2}),
        json!({"type": "hide", "slide": [0, 0], "list": list}),
    ] {
        let (status, value) = structure_op(&library, &id, json!({"version": version, "op": op})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{op} {value}");
    }
    // The page showed Một, Hai, Ba: the first is removed, the third is typed over and moves to the top.
    let body = json!({"version": version, "changes": [{"field": format!("{list}.2"), "span": "", "text": "Ba mới"}],
                      "removals": [format!("{list}.0")], "op": {"type": "reorder", "list": list, "from": 2, "gap": 0}});
    let (status, value) = structure_op(&library, &id, body).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!((value["at"].as_str(), value["select"].as_str()), (Some("0.0"), Some("parts.0.slides.0.points.0")));
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["points"], json!(["Ba mới", "Hai"]));
    assert_eq!(deck_edits::load_history(&folder)["undo"].as_array().unwrap().last().unwrap()["label"], "Reorder blocks");
    let page = std::fs::read_to_string(folder.join("page.html")).unwrap();
    assert!(page.find("Ba mới").unwrap() < page.find("Hai</").unwrap(), "the saved deck shows the new order");
    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "undo"}})).await;
    assert_eq!((status, value["select"].clone()), (StatusCode::OK, Value::Null), "{value}");
    assert_eq!(std::fs::read(folder.join("lecture.json")).unwrap(), start);
}

/// AC-M3, AC-M6, AC-M8 (`editor-finishing`): a moved title is saved as an offset, the deck page shows it there,
/// and a reset leaves the records as they were, byte for byte.
#[tokio::test(flavor = "multi_thread")]
async fn a_moved_title_is_an_offset_that_a_reset_takes_away_without_a_trace() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let send = |op: Value| {
        let version = deck_edits::records_version(&folder).unwrap();
        structure_op(&library, &id, json!({"version": version, "op": op}))
    };
    let (status, value) = send(json!({"type": "show", "slide": [0, 0]})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let records = std::fs::read(folder.join("lecture.json")).unwrap();
    let page = std::fs::read_to_string(folder.join("page.html")).unwrap();
    assert!(!page.contains("moved-") && !String::from_utf8_lossy(&records).contains("offsets"));
    let start = page.find(r#"data-slide="0.0""#).unwrap();
    let class = page[start..].split(r#"<section class="slide "#).nth(1).unwrap().split('"').next().unwrap();
    let word = |name: &str| class.split(' ').find_map(|word| word.strip_prefix(name)).unwrap().to_string();
    let on = format!("{}-{}", word("layout-"), word("variant-"));
    let offset = |by: Value| json!({"type": "offset", "frame": "0.0", "unit": "title", "by": by, "on": on});
    for op in [
        offset(json!([1281, 0])), offset(json!([1.5, 0])), offset(json!([1])),
        json!({"type": "offset", "frame": "0.0", "unit": "point", "by": [8, 8], "on": on}),
        json!({"type": "offset", "frame": "somewhere", "unit": "title", "by": [8, 8], "on": on}),
        json!({"type": "offset", "frame": "0.0", "unit": "title", "by": [8, 8], "on": "\"><script>"}),
        json!({"type": "reset", "frame": "0.0", "by": [8, 8]}),
        json!({"type": "hide", "slide": [0, 0], "unit": "title"}),
    ] {
        let (status, value) = send(op.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{op} {value}");
    }
    let (status, value) = send(offset(json!([24, -8]))).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!((value["at"].as_str(), value["select"].as_str()), (Some("0.0"), Some("unit:title")));
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["offsets"], json!({"on": on, "title": [24, -8]}));
    let moved = std::fs::read_to_string(folder.join("page.html")).unwrap();
    assert!(moved.contains(&format!(r#"{class} moved-title" style="--title-x:24px;--title-y:-8px">"#)));
    let (status, value) = send(json!({"type": "reset", "frame": "0.0"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(std::fs::read(folder.join("lecture.json")).unwrap(), records);
    assert_eq!(std::fs::read_to_string(folder.join("page.html")).unwrap(), page);
}

/// RM-D10, AC-R9: several slides move in one request as one edit step, with the unsaved text; one Undo
/// puts them all back and Redo moves them again; a stale version or a refused move changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn several_slides_move_in_one_step_and_one_undo_puts_them_back() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let titles = |folder: &Path| -> Vec<String> {
        saved_plan(folder)["parts"][0]["slides"].as_array().unwrap().iter().map(|slide| slide["title"].as_str().unwrap().to_string()).collect()
    };
    // Two more slides, so the part holds four: Nhiệt đi trước, Bảng, then two blank points slides.
    for index in [2, 3] {
        let version = deck_edits::records_version(&folder).unwrap();
        let body = json!({"version": version, "op": {"type": "add", "layout": "points", "part": 0, "index": index}});
        let (status, value) = structure_op(&library, &id, body).await;
        assert_eq!(status, StatusCode::OK, "{value}");
    }
    let version = deck_edits::records_version(&folder).unwrap();
    let rename = |slide: usize, text: &str| json!({"field": format!("parts.0.slides.{slide}.title"), "span": "", "text": text});
    let stale = version.clone();
    let body = json!({"version": version, "changes": [rename(2, "Ba"), rename(3, "Bốn")]});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let start = titles(&folder);
    assert_eq!(start, vec!["Nhiệt đi trước", "Bảng", "Ba", "Bốn"]);
    let steps = |folder: &Path| deck_edits::load_history(folder)["undo"].as_array().map_or(0, Vec::len);
    let before = steps(&folder);

    // A stale version (from before the save) is refused and changes nothing.
    let op = json!({"type": "move", "slides": [[0, 3], [0, 1]], "to": [0, 0]});
    let (status, value) = structure_op(&library, &id, json!({"version": stale, "op": op})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    // A list that is not slides is refused before anything is read.
    let version = deck_edits::records_version(&folder).unwrap();
    for slides in [json!([]), json!([[0, 1], "0.2"]), json!([0, 1])] {
        let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "move", "slides": slides, "to": [0, 0]}})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
    }
    assert_eq!(titles(&folder), start);
    // A move that changes nothing is refused with a plain message.
    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "move", "slides": [[0, 1], [0, 2]], "to": [0, 2]}})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("The slides are already there.")));
    assert_eq!(steps(&folder), before);

    // The block moves with a text change not saved yet, in one step.
    let body = json!({"version": version, "changes": [rename(0, "Nhiệt trước")], "op": op});
    let (status, value) = structure_op(&library, &id, body).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["at"], "0.0");
    assert_eq!(titles(&folder), vec!["Bảng", "Bốn", "Nhiệt trước", "Ba"]);
    assert_eq!(steps(&folder), before + 1);
    assert_eq!(value["history"]["undo"], json!(before + 1));

    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "undo"}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(titles(&folder), start);
    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "redo"}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(titles(&folder), vec!["Bảng", "Bốn", "Nhiệt trước", "Ba"]);
}

async fn ask_for_slides(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(add_slides(State(library.state.clone()), RoutePath(id.to_string()), Json(body)).await).await
}

/// AC-S6: asking for slides queues a slide_add job; the worker writes them with the fixture provider
/// and puts them in as one edit step, without a new library page, and Undo takes them out.
#[tokio::test(flavor = "multi_thread")]
async fn ai_slides_are_queued_written_and_put_in_as_one_undoable_step() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let pool = library.state.pool().unwrap();
    let version = deck_edits::records_version(&folder).unwrap();
    let content = "Rang nhẹ\nGiữ hương gốc\nVị chua sáng\n\nRang đậm\nVị đắng rõ";
    for (body, field) in [
        (json!({"version": version, "part": 0, "at": 1, "content": "  "}), "body.content"),
        (json!({"version": version, "part": 0, "at": 1, "content": "x".repeat(4001)}), "body.content"),
        (json!({"version": version, "part": -1, "at": 1, "content": "x"}), "body.part"),
        (json!({"version": version, "part": 0, "at": 1, "content": "x", "extra": 1}), "body.extra"),
    ] {
        let (status, value) = ask_for_slides(&library, &id, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
        assert!(value["fields"].as_array().unwrap().contains(&json!(field)), "{value}");
    }
    let (status, value) = ask_for_slides(&library, &id, json!({"version": version, "part": 0, "at": 5, "content": content})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("A slide cannot go there. Cancel, then edit again.")));

    // Work not saved yet is saved with the request, so the job starts from the deck as the page showed it.
    let unsaved = json!([{"field": "parts.0.slides.0.title", "span": "", "text": "Nhiệt trước"}]);
    let (status, value) = ask_for_slides(&library, &id, json!({"version": version, "part": 0, "at": 1, "content": content, "changes": unsaved})).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["title"], "Nhiệt trước");
    assert_eq!(value["job"]["input"]["version"].as_str(), deck_edits::records_version(&folder).ok().as_deref());
    let version = deck_edits::records_version(&folder).unwrap();
    let job = &value["job"];
    assert_eq!((job["state"].as_str(), job["input"]["kind"].as_str()), (Some("queued"), Some("slide_add")));
    assert_eq!(job["input"]["title"], "Adding slides to Rang cà phê");
    let (status, _) = ask_for_slides(&library, &id, json!({"version": version, "part": 0, "at": 1, "content": content})).await;
    assert_eq!(status, StatusCode::CONFLICT, "one request at a time per deck");

    assert!(worker::run_next_job(library.state.clone()).await);
    let job = job_row(&pool, job["id"].as_str().unwrap()).await.unwrap().unwrap();
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!((job["generation_id"].as_str(), job["progress"]["at"].as_str(), job["progress"]["count"].as_u64()), (Some(id.as_str()), Some("0.1"), Some(2)));
    let generations: i64 = sqlx::query("SELECT count(*) FROM generations").fetch_one(&pool).await.unwrap().get(0);
    assert_eq!(generations, 1, "adding slides publishes no library page");
    let plan = saved_plan(&folder);
    let slides = plan["parts"][0]["slides"].as_array().unwrap();
    assert_eq!(slides.len(), 4);
    assert_eq!((slides[1]["title"].as_str(), slides[1]["added"].as_bool(), slides[1]["unit_ids"].clone()), (Some("Rang nhẹ"), Some(true), json!([])));
    assert_eq!(slides[2]["points"], json!(["Vị đắng rõ"]));
    let page = std::fs::read_to_string(folder.join("page.html")).unwrap();
    assert!(page.contains(r#"<span class="added-mark">Người trình bày bổ sung</span>"#));

    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = structure_op(&library, &id, json!({"version": version, "op": {"type": "undo"}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let plan = saved_plan(&folder);
    assert_eq!((plan["parts"][0]["slides"].as_array().unwrap().len(), plan["parts"][0]["slides"][0]["title"].as_str()), (2, Some("Nhiệt trước")));
}

/// AC-S6: the job runs later, so a deck that changed meanwhile gets nothing and a plain message; a
/// deck deleted meanwhile takes its waiting job with it; a provider that may charge needs approval.
#[tokio::test(flavor = "multi_thread")]
async fn ai_slides_add_nothing_to_a_changed_deck_and_go_with_a_deleted_one() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let pool = library.state.pool().unwrap();
    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "part": 0, "at": 0, "content": "Một ý mới"});
    let (status, value) = ask_for_slides(&library, &id, body.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    let job_id = value["job"]["id"].as_str().unwrap().to_string();
    let edit = json!({"version": version, "changes": [{"field": "parts.0.slides.0.title", "span": "", "text": "Đổi tên"}]});
    let (status, _) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(edit)).await).await;
    assert_eq!(status, StatusCode::OK);
    let before = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    assert!(worker::run_next_job(library.state.clone()).await);
    let job = job_row(&pool, &job_id).await.unwrap().unwrap();
    assert_eq!(job["state"], "failed");
    assert_eq!(job["error"]["message"], deck_edits::CHANGED);
    assert_eq!(std::fs::read_to_string(folder.join("lecture.json")).unwrap(), before);

    // The deck was made with a provider that may charge: asking again needs the same approval.
    let original: String = sqlx::query("SELECT job_id FROM generations WHERE id=?").bind(&id).fetch_one(&pool).await.unwrap().get(0);
    let mut preferences = Value::Object(default_settings());
    preferences["provider"] = json!("deepseek");
    sqlx::query("UPDATE jobs SET input=? WHERE id=?")
        .bind(json!({"kind": "import", "preferences": preferences}).to_string()).bind(&original).execute(&pool).await.unwrap();
    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "part": 0, "at": 0, "content": "Một ý mới"});
    let (status, value) = ask_for_slides(&library, &id, body.clone()).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("Approve API use for this page before continuing. Hosted providers may charge.")));
    let mut approved = body.clone();
    approved["paid_usage_approved"] = json!(true);
    let (status, value) = ask_for_slides(&library, &id, approved).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    assert_eq!(value["job"]["input"]["preferences"]["provider"], "deepseek");
    let waiting = value["job"]["id"].as_str().unwrap().to_string();

    let response = delete_generation(State(library.state.clone()), RoutePath(id.clone())).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(job_row(&pool, &waiting).await.unwrap().is_none(), "the waiting job went with its deck");
    assert!(!worker::run_next_job(library.state.clone()).await, "nothing is left in the queue");
}

mod picture_card;

mod video_job;

mod video_draw;

mod picture_deck;

mod picture_make;

mod screen_wiring;

mod local_sources;

mod documents;

mod originals;

mod job_cancel;
mod join_files;

mod pdf_pages;

mod speech_settings;

mod app_version;
