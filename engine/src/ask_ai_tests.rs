//! Ask AI on the selection (change `editor-finishing`, M3) through its routes and the worker, on a temporary library
//! with the fixture provider.

use std::sync::{Arc, Mutex};

use super::page_edit_tests as pages;
use super::*;
use crate::page_edits;
use crate::worker::screen_step::ScreenSeams;

const FILES: [&str; 6] = ["lecture.json", "source.json", "knowledge.json", "presentation.json", "page.html", "edit-history.json"];

/// Every file of a piece that a person can see or that an edit writes, byte for byte.
fn bytes(folder: &Path) -> Vec<Option<Vec<u8>>> {
    FILES.iter().map(|name| std::fs::read(folder.join(name)).ok()).collect()
}

fn drawn(folder: &Path) -> Vec<Option<Vec<u8>>> {
    bytes(folder).into_iter().take(5).collect()
}

fn read(folder: &Path, name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join(name)).unwrap()).unwrap()
}

pub(super) fn version(folder: &Path) -> String {
    if folder.join("lecture.json").is_file() { deck_edits::records_version(folder).unwrap() } else { page_edits::records_version(folder).unwrap() }
}

async fn ask(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(ask_routes::ask(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

pub(super) async fn apply(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(ask_routes::apply(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

pub(super) async fn accept(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(ask_routes::accept(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

/// Asks, runs the job and gives it back as it ended.
pub(super) async fn answered(library: &Library, id: &str, folder: &Path, body: Value) -> Value {
    let mut body = body;
    body["version"] = json!(version(folder));
    let (status, value) = ask(library, id, body).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    assert!(worker::run_next_job(library.state.clone()).await);
    job_row(&library.state.pool().unwrap(), value["job"]["id"].as_str().unwrap()).await.unwrap().unwrap()
}

async fn undo(library: &Library, id: &str, folder: &Path) {
    let (status, value) = structure_op(library, id, json!({"version": version(folder), "op": {"type": "undo"}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
}

const SLIDE: &str = "parts.0.slides.0";

fn at(rest: &str) -> String {
    format!("{SLIDE}.{rest}")
}

/// AC-A1 to AC-A5, AC-A7 on a deck: an ask writes nothing, its answer waits in the job, Apply is one undo step with a
/// mark that no output shows.
#[tokio::test(flavor = "multi_thread")]
async fn a_block_of_a_deck_is_rewritten_only_when_the_answer_is_applied() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let before = bytes(&folder);
    let job = answered(&library, &id, &folder, json!({"fields": [at("points.1")], "request": "Nói rõ hơn"})).await;
    assert_eq!((job["state"].as_str(), job["generation_id"].as_str()), (Some("complete"), Some(id.as_str())), "{job}");
    assert_eq!(job["progress"]["answer"], json!([{"field": at("points.1"), "before": "Hai", "text": "Hai rõ hơn"}]));
    assert_eq!((job["input"]["kind"].as_str(), job["input"]["preferences"]["provider"].as_str()), (Some("text_ask"), Some("codex")));
    assert_eq!(bytes(&folder), before, "an answer that waits has changed no file");
    let generations: i64 = sqlx::query("SELECT count(*) FROM generations").fetch_one(&library.state.pool().unwrap()).await.unwrap().get(0);
    assert_eq!(generations, 1);

    let (status, value) = apply(&library, &id, json!({"version": version(&folder), "job": job["id"]})).await;
    assert_eq!((status, value), (StatusCode::OK, json!({"applied": true})));
    let plan = saved_plan(&folder);
    let slide = &plan["parts"][0]["slides"][0];
    assert_eq!((slide["points"].clone(), slide["ai_texts"].clone()), (json!(["Một", "Hai rõ hơn", "Ba"]), json!(["points.1"])));
    assert_eq!(page_json(&edit_page_of(&library, &id).await, "distill-ai-texts"), json!([at("points.1")]));

    // AC-A7: the presented deck, the export and the phone copy are those of the same deck without the mark.
    let (source, knowledge, lecture, _) = share::deck_records(&folder).unwrap();
    let mut unmarked = lecture.clone();
    unmarked["parts"][0]["slides"][0].as_object_mut().unwrap().shift_remove("ai_texts");
    for phone in [false, true] {
        let draw = |plan: &Value| renderer::lecture_page(&source, &knowledge, plan, None, "forest", phone, false).unwrap();
        assert_eq!(draw(&lecture), draw(&unmarked));
    }
    let (_, exported) = body_of(generation_export(State(library.state.clone()), RoutePath(id.clone())).await.into_response()).await;
    let exported = exported.as_str().unwrap();
    assert!(exported.contains("Hai rõ hơn") && !exported.contains("ai_texts") && !exported.contains("ai-texts") && !exported.contains("AI edit"));

    let history = read(&folder, "edit-history.json");
    assert_eq!((history["undo"].as_array().unwrap().len(), history["undo"][0]["label"].as_str()), (1, Some("Ask AI")));
    undo(&library, &id, &folder).await;
    let mut whole: Value = serde_json::from_slice(before[0].as_ref().unwrap()).unwrap();
    models::normalize_lecture_plan(&mut whole).unwrap();
    assert_eq!(saved_plan(&folder), whole, "one Undo gives back the deck");
}

/// AC-A3, AC-A5, AC-A6: an answer with a new number, a new name, an empty, overlong or missing text ends the job with
/// one plain sentence. The files stay as they were and there is nothing to apply.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_answer_changes_nothing() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let (page, page_folder) = pages::saved(&library, &pages::piece()).await;
    for (id, folder, fields) in [(&id, &folder, json!([at("title"), at("points.0")])), (&page, &page_folder, json!(["idea.heat.summary"]))] {
        let before = bytes(folder);
        for (request, message) in [
            ("NUMBER", "\u{201c}987\u{201d}, which is in neither the text nor its source"),
            ("NAME", "\u{201c}Zorblatt Quill\u{201d}, which is in neither"),
            ("EMPTY", "The AI gave back an empty text."),
            ("LONG", "its place holds at most"),
            ("DROP", "The AI did not give back the same texts."),
        ] {
            let job = answered(&library, id, folder, json!({"fields": fields, "request": request})).await;
            assert_eq!(job["state"], "failed", "{request}: {job}");
            let said = job["error"]["message"].as_str().unwrap_or_default();
            assert!(said.contains(message) && said.contains("Nothing was changed."), "{request}: {said}");
            assert_eq!(bytes(folder), before, "{request}");
            let (status, _) = apply(&library, id, json!({"version": version(folder), "job": job["id"]})).await;
            assert_eq!(status, StatusCode::CONFLICT, "{request}");
            assert_eq!(bytes(folder), before, "{request}");
        }
    }
}

/// AC-A2, AC-A3: the AI gets the texts of the selection and the passages its slide cites, and nothing else of the piece.
#[tokio::test(flavor = "multi_thread")]
async fn the_request_carries_the_texts_and_the_cited_passages() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let heard: Arc<Mutex<Vec<(Value, String)>>> = Arc::default();
    let seams = {
        let heard = heard.clone();
        let mut seams = ScreenSeams::app();
        seams.ai = Some(Arc::new(move |prompt: &str, schema: &Value| {
            heard.lock().unwrap().push((fixture_provider::fixture_body(prompt), prompt.to_string()));
            fixture_provider::semantic_response(prompt, schema).unwrap()
        }));
        seams
    };
    let body = json!({"version": version(&folder), "fields": [at("title"), at("points.0")], "quick": "shorter",
        "changes": [{"field": at("title"), "span": "", "text": "Nhiệt đi trước hết cả"}]});
    assert_eq!(ask(&library, &id, body).await.0, StatusCode::CREATED);
    assert!(worker::run_next_job_with(library.state.clone(), seams).await);
    let heard = heard.lock().unwrap();
    let (body, prompt) = &heard[0];
    assert_eq!(heard.len(), 1);
    assert_eq!(body["texts"], json!([{"id": "t1", "text": "Nhiệt đi trước hết cả", "most_characters": 140}, {"id": "t2", "text": "Một", "most_characters": 260}]));
    let knowledge = read(&folder, "knowledge.json");
    let quote = knowledge["units"][0]["evidence"][0]["quote"].as_str().unwrap();
    let evidence = body["evidence"].as_array().unwrap();
    assert!(!evidence.is_empty() && evidence.iter().any(|text| models::normalize_quote(text.as_str().unwrap()).contains(&models::normalize_quote(quote))), "{body}");
    for other in ["Hai", "a0", "Hiểu nhiệt"] {
        assert!(!prompt.contains(&format!("\"{other}\"")), "{other} is not in the selection");
    }
    let summary = knowledge["units"][0]["summary"].as_str().unwrap();
    assert!(evidence.iter().all(|text| text != summary), "the AI's own summary is no evidence");
}

/// AC-A5: a job that is stopped while it waits or while the AI writes gives no answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_ask_changes_nothing() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let pool = library.state.pool().unwrap();
    let before = bytes(&folder);
    let body = json!({"version": version(&folder), "fields": [at("title")], "request": "Khác đi"});

    let (_, value) = ask(&library, &id, body.clone()).await;
    let waiting = value["job"]["id"].as_str().unwrap().to_string();
    let (status, value) = ask(&library, &id, body.clone()).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("The AI is already working on this piece. Wait for it, or stop that job.")));
    assert_eq!(cancel_job(State(library.state.clone()), RoutePath(waiting.clone())).await.into_response().status(), StatusCode::OK);
    assert!(!worker::run_next_job(library.state.clone()).await, "nothing is left to run");
    assert_eq!(job_row(&pool, &waiting).await.unwrap().unwrap()["state"], "cancelled");

    let (_, value) = ask(&library, &id, body).await;
    let running = value["job"]["id"].as_str().unwrap().to_string();
    let mut seams = ScreenSeams::app();
    seams.ai = Some({
        let (pool, job) = (pool.clone(), running.clone());
        Arc::new(move |prompt: &str, schema: &Value| {
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(sqlx::query("UPDATE jobs SET cancel_requested=1 WHERE id=?").bind(&job).execute(&pool))
            })
            .unwrap();
            fixture_provider::semantic_response(prompt, schema).unwrap()
        })
    });
    assert!(worker::run_next_job_with(library.state.clone(), seams).await);
    let job = job_row(&pool, &running).await.unwrap().unwrap();
    assert_eq!((job["state"].as_str(), job["progress"].get("answer")), (Some("cancelled"), None), "{job}");
    assert_eq!(apply(&library, &id, json!({"version": version(&folder), "job": running})).await.0, StatusCode::CONFLICT);
    assert_eq!(bytes(&folder), before);
}

/// Apply on records that changed since the ask saves nothing, and so does a job that finds other records.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_for_older_records_is_not_applied() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let (page, page_folder) = pages::saved(&library, &pages::piece()).await;
    for (id, folder, field) in [(&id, &folder, at("title")), (&page, &page_folder, "idea.heat.title".to_string())] {
        let job = answered(&library, id, folder, json!({"fields": [field], "request": "Khác đi"})).await;
        let old = version(folder);
        let typed = json!({"version": old, "changes": [{"field": field, "text": "Chữ người gõ"}]});
        let saved = if folder.join("lecture.json").is_file() {
            save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(typed)).await
        } else {
            page_edit_routes::page_save(State(library.state.clone()), RoutePath(id.clone()), Json(typed)).await
        };
        assert_eq!(saved.status(), StatusCode::OK);
        let before = bytes(folder);
        for version in [old.clone(), version(folder)] {
            let (status, value) = apply(&library, id, json!({"version": version, "job": job["id"]})).await;
            assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some(ask_ai::CHANGED)));
        }
        assert_eq!(bytes(folder), before);
        assert_eq!(ask(&library, id, json!({"version": old, "fields": [field], "request": "x"})).await.0, StatusCode::CONFLICT);

        // The records change while the job waits.
        let (_, value) = ask(&library, id, json!({"version": version(folder), "fields": [field], "request": "x"})).await;
        let name = if folder.join("lecture.json").is_file() { "lecture.json" } else { "presentation.json" };
        let mut file = std::fs::read_to_string(folder.join(name)).unwrap();
        file.push('\n');
        std::fs::write(folder.join(name), file).unwrap();
        assert!(worker::run_next_job(library.state.clone()).await);
        let job = job_row(&library.state.pool().unwrap(), value["job"]["id"].as_str().unwrap()).await.unwrap().unwrap();
        assert_eq!((job["state"].as_str(), job["error"]["message"].as_str()), (Some("failed"), Some(ask_ai::CHANGED)));
    }
}

/// AC-A4: typing and removals that were not saved yet go in with Apply, as a step of their own below the AI's.
#[tokio::test(flavor = "multi_thread")]
async fn unsaved_work_is_its_own_step_below_the_answer() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let changes = json!([{"field": at("points.2"), "span": "", "text": "Ba của tôi"}, {"field": at("title"), "span": "", "text": "Tên của tôi"}]);
    let job = answered(&library, &id, &folder, json!({"fields": [at("points.2")], "request": "Khác đi", "changes": changes})).await;
    assert_eq!(job["progress"]["answer"][0], json!({"field": at("points.2"), "before": "Ba của tôi", "text": "Ba của tôi rõ hơn"}));
    let before = bytes(&folder);
    // The person's typing is no longer what the AI read.
    let other = json!([{"field": at("points.2"), "span": "", "text": "Khác"}]);
    assert_eq!(apply(&library, &id, json!({"version": version(&folder), "job": job["id"], "changes": other})).await.0, StatusCode::CONFLICT);
    assert_eq!(bytes(&folder), before);

    let body = json!({"version": version(&folder), "job": job["id"], "changes": changes, "removals": [at("points.0")], "titles": {SLIDE: true}});
    let (status, value) = apply(&library, &id, body).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let slide = |folder: &Path| saved_plan(folder)["parts"][0]["slides"][0].clone();
    let now = slide(&folder);
    assert_eq!((now["points"].clone(), now["ai_texts"].clone(), now["title"].as_str(), now["title_hidden"].as_bool()),
        (json!(["Hai", "Ba của tôi rõ hơn"]), json!(["points.1"]), Some("Tên của tôi"), Some(true)));
    undo(&library, &id, &folder).await;
    let own = slide(&folder);
    assert_eq!((own["points"].clone(), own.get("ai_texts"), own["title"].as_str()), (json!(["Hai", "Ba của tôi"]), None, Some("Tên của tôi")));
    undo(&library, &id, &folder).await;
    assert_eq!(slide(&folder)["points"], json!(["Một", "Hai", "Ba"]));
}

/// AC-A7: the mark stays with its text when the text moves, and goes when a person types in it or accepts it.
#[tokio::test(flavor = "multi_thread")]
async fn the_mark_follows_its_text_until_a_person_takes_it_over() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let marks = |folder: &Path| deck_edits::marked_fields(&saved_plan(folder), deck_edits::AI_TEXTS);
    let fields = [at("title"), at("points.0"), at("points.1"), at("points.2")];
    let job = answered(&library, &id, &folder, json!({"fields": fields, "request": "Khác đi"})).await;
    assert_eq!(apply(&library, &id, json!({"version": version(&folder), "job": job["id"]})).await.0, StatusCode::OK);
    assert_eq!(marks(&folder), fields);

    // Typing takes one off, a removal takes one with its block, and the others keep their texts.
    let body = json!({"version": version(&folder), "changes": [{"field": at("title"), "span": "", "text": "Của tôi"}], "removals": [at("points.0")]});
    assert_eq!(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await.status(), StatusCode::OK);
    assert_eq!(marks(&folder), [at("points.0"), at("points.1")]);
    // Another layout has them in other places.
    let (status, value) = structure_op(&library, &id, json!({"version": version(&folder), "op": {"type": "layout", "slide": [0, 0], "layout": "compare"}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(marks(&folder), [at("columns.0.points.0"), at("columns.1.points.0")]);

    let history = read(&folder, "edit-history.json");
    let page = std::fs::read(folder.join("page.html")).unwrap();
    let old = version(&folder);
    let (status, value) = accept(&library, &id, json!({"version": old, "fields": [at("columns.0.points.0")]})).await;
    assert_eq!((status, value["version"].as_str()), (StatusCode::OK, Some(version(&folder).as_str())));
    assert_eq!(marks(&folder), [at("columns.1.points.0")]);
    assert_eq!(read(&folder, "edit-history.json")["undo"], history["undo"], "to accept is no edit, and the history goes on");
    assert_eq!(deck_edits::load_history(&folder)["undo"], history["undo"]);
    assert_eq!(std::fs::read(folder.join("page.html")).unwrap(), page);
    assert_eq!(accept(&library, &id, json!({"version": old, "fields": [at("title")]})).await.0, StatusCode::CONFLICT);

    // The deck's own texts and a part title take the mark too.
    let job = answered(&library, &id, &folder, json!({"fields": ["objectives.1"], "request": "Khác đi"})).await;
    assert_eq!(apply(&library, &id, json!({"version": version(&folder), "job": job["id"]})).await.0, StatusCode::OK);
    assert_eq!(marks(&folder), ["objectives.1".to_string(), at("columns.1.points.0")]);
}

/// AC-A5: the provider that made the piece does the work, behind the gate of Add slides.
#[tokio::test(flavor = "multi_thread")]
async fn a_provider_that_may_charge_needs_a_yes() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let pool = library.state.pool().unwrap();
    sqlx::query("UPDATE jobs SET input=json_set(input,'$.preferences.provider','deepseek')").execute(&pool).await.unwrap();
    let body = json!({"version": version(&folder), "fields": [at("title")], "quick": "simpler"});
    let (status, value) = ask(&library, &id, body.clone()).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("Approve API use for this page before continuing. Hosted providers may charge.")));
    let jobs = |pool: SqlitePool| async move { sqlx::query("SELECT count(*) FROM jobs").fetch_one(&pool).await.unwrap().get::<i64, _>(0) };
    assert_eq!(jobs(pool.clone()).await, 1, "a refused ask leaves no job");
    let mut approved = body;
    approved["paid_usage_approved"] = json!(true);
    let (status, value) = ask(&library, &id, approved).await;
    assert_eq!((status, value["job"]["input"]["preferences"]["provider"].as_str()), (StatusCode::CREATED, Some("deepseek")));
    // The waiting job goes with its deck.
    assert_eq!(delete_generation(State(library.state.clone()), RoutePath(id)).await.status(), StatusCode::OK);
    assert_eq!(jobs(pool).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_ask_is_refused_with_the_name_of_the_field() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let version = version(&deck_folder(&library, &id));
    for (body, field) in [
        (json!({"version": "x", "fields": ["title"], "quick": "shorter"}), "body.version"),
        (json!({"version": version, "fields": [], "quick": "shorter"}), "body.fields"),
        (json!({"version": version, "fields": ["title"], "quick": "longer"}), "body.quick"),
        (json!({"version": version, "fields": ["title"], "request": "  "}), "body.request"),
        (json!({"version": version, "fields": ["title"], "request": "x".repeat(601)}), "body.request"),
        (json!({"version": version, "fields": ["title"], "quick": "shorter", "paid_usage_approved": "yes"}), "body.paid_usage_approved"),
        (json!({"version": version, "fields": ["title"], "quick": "shorter", "more": 1}), "body.more"),
    ] {
        let (status, value) = ask(&library, &id, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
        assert!(value["fields"].as_array().unwrap().contains(&json!(field)), "{field}: {value}");
    }
    assert_eq!(ask(&library, "nope", json!({})).await.0, StatusCode::NOT_FOUND);
}

/// AC-A2 to AC-A7 on a page: a title, an idea and a review note, Apply as one step, the mark in the edit page only.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_of_a_page_is_rewritten_only_when_the_answer_is_applied() {
    let library = library().await;
    let (id, folder) = pages::saved(&library, &pages::piece()).await;
    for field in ["title", "idea.heat.explanation", "idea.charge.caveat.1", "limitations.0", "view.steps.title", "main_conclusion"] {
        let before = drawn(&folder);
        let shown = pages::page(&library, &id).await;
        let job = answered(&library, &id, &folder, json!({"fields": [field], "request": "Khác đi"})).await;
        assert_eq!(job["state"], "complete", "{field}: {job}");
        let answer = &job["progress"]["answer"][0];
        assert!(answer["text"].as_str().unwrap().ends_with("rõ hơn"), "{answer}");
        assert!(!answer["before"].as_str().unwrap().contains("Source review"), "a note is read as the page shows it: {answer}");
        assert_eq!(drawn(&folder), before, "{field}");

        let (status, value) = apply(&library, &id, json!({"version": version(&folder), "job": job["id"]})).await;
        assert_eq!((status, value), (StatusCode::OK, json!({"applied": true})), "{field}");
        assert_eq!(read(&folder, "presentation.json")["page_edits"]["ai_texts"], json!([field]));
        for html in [pages::page(&library, &id).await, pages::export(&library, &id).await] {
            assert!(html.contains("rõ hơn") && !html.contains("ai_texts") && !html.contains("AI edit"), "{field}");
        }
        assert!(!std::fs::read_to_string(folder.join("page.html")).unwrap().contains("ai_texts"));
        assert_eq!(pages::take_step(&library, &id, &folder, "undo").await.0, StatusCode::OK);
        assert_eq!(drawn(&folder), before, "{field}: one Undo gives back every byte");
        assert_eq!(pages::page(&library, &id).await, shown);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn unsaved_page_work_and_the_mark_of_a_page() {
    let library = library().await;
    let (id, folder) = pages::saved(&library, &pages::piece()).await;
    let before = drawn(&folder);
    let changes = json!([{"field": "idea.heat.title", "text": "Tên của tôi"}, {"field": "main_question", "text": "Câu hỏi của tôi?"}]);
    let job = answered(&library, &id, &folder, json!({"fields": ["idea.heat.title"], "request": "Khác đi", "changes": changes})).await;
    let hidden = json!([{"part": "view", "id": "steps"}]);
    let (status, value) = apply(&library, &id, json!({"version": version(&folder), "job": job["id"], "changes": changes, "hidden": hidden})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let edits = |folder: &Path| read(folder, "presentation.json")["page_edits"].clone();
    assert_eq!(edits(&folder), json!({"hidden": hidden, "ai_texts": ["idea.heat.title"]}));

    let undone = read(&folder, "edit-history.json");
    let (status, value) = accept(&library, &id, json!({"version": version(&folder), "fields": ["idea.heat.title"]})).await;
    assert_eq!((status, value["version"].as_str()), (StatusCode::OK, Some(version(&folder).as_str())));
    assert_eq!(edits(&folder), json!({"hidden": hidden}));
    assert_eq!(read(&folder, "edit-history.json")["undo"], undone["undo"]);

    assert_eq!(pages::take_step(&library, &id, &folder, "undo").await.0, StatusCode::OK);
    let knowledge = read(&folder, "knowledge.json").to_string();
    assert!(knowledge.contains("\"Tên của tôi\"") && knowledge.contains("Câu hỏi của tôi?"), "the person's own work stays");
    assert_eq!(pages::take_step(&library, &id, &folder, "undo").await.0, StatusCode::OK);
    assert_eq!(drawn(&folder), before);

    // Typing in the text takes the mark off; typing in another text leaves it.
    let job = answered(&library, &id, &folder, json!({"fields": ["idea.heat.title"], "quick": "formal"})).await;
    assert_eq!(apply(&library, &id, json!({"version": version(&folder), "job": job["id"]})).await.0, StatusCode::OK);
    assert_eq!(pages::edit(&library, &id, &folder, json!({"changes": [{"field": "title", "text": "Khác"}]})).await.0, StatusCode::OK);
    assert_eq!(edits(&folder)["ai_texts"], json!(["idea.heat.title"]));
    assert_eq!(pages::edit(&library, &id, &folder, json!({"changes": [{"field": "idea.heat.title", "text": "Của tôi"}]})).await.0, StatusCode::OK);
    assert_eq!(edits(&folder), json!({"title": "Khác"}));
}

/// AC-A6: a rewrite that would take a number from a chart is refused like typed text.
#[tokio::test(flavor = "multi_thread")]
async fn a_rewrite_that_would_drop_a_chart_is_refused() {
    let library = library().await;
    let mut piece = pages::piece();
    let units = piece.knowledge["units"].as_array_mut().unwrap();
    units.iter_mut().find(|unit| unit["id"] == "heat").unwrap()["summary"] = json!("Đông 8 kg, Nam 16,5 kg, Bắc đạt tới 24 kg");
    piece.figures["figures"] = json!([pages::chart_of("heat")]);
    let (id, folder) = pages::saved(&library, &piece).await;
    let before = bytes(&folder);
    let mut seams = ScreenSeams::app();
    seams.ai = Some(Arc::new(|_: &str, _: &Value| json!({"texts": [{"id": "t1", "text": "Bắc dẫn đầu"}]})));
    let (status, value) = ask(&library, &id, json!({"version": version(&folder), "fields": ["idea.heat.summary"], "quick": "shorter"})).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    assert!(worker::run_next_job_with(library.state.clone(), seams).await);
    let job = job_row(&library.state.pool().unwrap(), value["job"]["id"].as_str().unwrap()).await.unwrap().unwrap();
    assert_eq!((job["state"].as_str(), job["error"]["message"].as_str()), (Some("failed"), Some("A chart on this page uses a number from this text. Put the number back.")));
    assert_eq!(bytes(&folder), before);
}

/// An answer that is the same as the text is no failure and gives nothing to apply.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_the_ai_keeps_gives_nothing_to_apply() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let job = answered(&library, &id, &folder, json!({"fields": [at("title")], "request": "SAME"})).await;
    assert_eq!((job["state"].as_str(), job["progress"]["answer"].clone()), (Some("complete"), json!([])));
    assert_eq!(apply(&library, &id, json!({"version": version(&folder), "job": job["id"]})).await.0, StatusCode::CONFLICT);
}

/// An ask that failed or was stopped is asked again in the editor, where its answer can be read: a retry from the Jobs
/// view would spend a request on an answer that nobody sees.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_ask_is_not_run_again_from_the_jobs_view() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let job = answered(&library, &id, &folder, json!({"fields": [at("title")], "request": "EMPTY"})).await;
    let retry = retry_job(State(library.state.clone()), RoutePath(job["id"].as_str().unwrap().into()), Json(json!({}))).await;
    assert_eq!(retry.status(), StatusCode::CONFLICT);
    assert!(!worker::run_next_job(library.state.clone()).await);
}
/// The Jobs view lists an ask while it waits or runs and when it failed. The finished and the stopped ones would push the
/// person's pieces out of the hundred jobs it shows.
#[tokio::test(flavor = "multi_thread")]
async fn a_finished_ask_is_not_listed_with_the_jobs() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let listed = || async {
        let (_, value) = body_of(jobs(State(library.state.clone())).await.into_response()).await;
        value["jobs"].as_array().unwrap().iter().filter(|job| job["input"]["kind"] == "text_ask").map(|job| job["state"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    answered(&library, &id, &folder, json!({"fields": [at("title")], "request": "Khác đi"})).await;
    assert!(listed().await.is_empty());
    answered(&library, &id, &folder, json!({"fields": [at("title")], "request": "EMPTY"})).await;
    assert_eq!(listed().await, ["failed"]);
    let (_, value) = ask(&library, &id, json!({"version": version(&folder), "fields": [at("title")], "request": "x"})).await;
    assert_eq!(listed().await, ["queued", "failed"]);
    cancel_job(State(library.state.clone()), RoutePath(value["job"]["id"].as_str().unwrap().into())).await.into_response();
    assert_eq!(listed().await, ["failed"]);
}