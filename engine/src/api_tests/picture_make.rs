//! Task I3 of change `ai-illustrations`: the editor's routes for a picture on a slide, through the real handlers on a
//! fresh temporary library. The tool is a stand-in (`tests_app/fixtures/fake-claude.js`, a small Node script that
//! draws by code) placed for the thread of the test (`tool_seam`), so no real tool, model or network is used. A test
//! here runs on a current-thread runtime, so that the make, which runs on a task of its own, meets the same stand-in.

use super::*;
use crate::providers::tool_seam;
use std::time::{Duration, Instant};

const FAKE: &str = include_str!("../../../tests_app/fixtures/fake-claude.js");

struct Case {
    library: Library,
    id: String,
    folder: PathBuf,
    /// The folder of the stand-in: it holds the script and the record of every call.
    tool: PathBuf,
    _seam: tool_seam::Guard,
}

impl Drop for Case {
    fn drop(&mut self) {
        for _ in 0..40 {
            if std::fs::remove_dir_all(&self.tool).is_ok() || !self.tool.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

async fn case_with(provider: bool) -> Case {
    let library = library().await;
    let tool = std::env::temp_dir().join(format!("distill-make-test-{}", random_hex(6)));
    std::fs::create_dir_all(&tool).unwrap();
    std::fs::write(tool.join("fake-claude.js"), FAKE).unwrap();
    std::fs::write(tool.join("record"), "").unwrap();
    let seam = tool_seam::place("claude", PathBuf::from("node"), vec![tool.join("fake-claude.js").display().to_string()]);
    let id = deck(&library, None, "lecture").await;
    let pool = library.state.pool().unwrap();
    let page: String = sqlx::query("SELECT page_path FROM generations WHERE id=?").bind(&id).fetch_one(&pool).await.unwrap().get(0);
    let folder = library.root.join(page).parent().unwrap().to_path_buf();
    if provider {
        let (status, value) = put_settings(&library, json!({"illustration_provider": "claude_code"})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
    }
    Case { library, id, folder, tool, _seam: seam }
}

async fn case() -> Case {
    case_with(true).await
}

impl Case {
    async fn make(&self, body: Value) -> (StatusCode, Value) {
        body_of(slide_picture::picture_make(State(self.library.state.clone()), RoutePath(self.id.clone()), Json(body)).await).await
    }

    async fn status(&self) -> Value {
        let (status, value) = body_of(slide_picture::picture_status(State(self.library.state.clone()), RoutePath(self.id.clone())).await).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        value
    }

    async fn cancel(&self) -> (StatusCode, Value) {
        body_of(slide_picture::picture_cancel(State(self.library.state.clone()), RoutePath(self.id.clone())).await).await
    }

    fn version(&self) -> String {
        deck_edits::records_version(&self.folder).unwrap()
    }

    /// The request of the first slide, as the page sends it when it asks.
    fn body(&self, wish: &str) -> Value {
        json!({"version": self.version(), "slide": [0, 0], "wish": wish})
    }

    /// Asks, and returns the card of the gate. No call is made.
    async fn card(&self, wish: &str) -> Value {
        let (status, value) = self.make(self.body(wish)).await;
        assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("ask")), "{value}");
        value["card"].clone()
    }

    /// Asks, answers the card with a yes, and returns the answer of the route to the yes.
    async fn yes(&self, wish: &str) -> (StatusCode, Value) {
        let mut answer = self.card(wish).await;
        answer["approved"] = json!(true);
        let mut body = self.body(wish);
        body["answer"] = answer;
        self.make(body).await
    }

    /// Waits until the make of the deck is over, and returns it.
    async fn wait(&self) -> Value {
        let started = Instant::now();
        loop {
            let run = self.status().await["run"].clone();
            if !run.is_null() && !["starting", "running"].contains(&run["state"].as_str().unwrap_or_default()) {
                return run;
            }
            assert!(started.elapsed() < Duration::from_secs(40), "the make did not end: {run}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// A make with a yes, to its end.
    async fn made(&self, wish: &str) -> Value {
        let (status, value) = self.yes(wish).await;
        assert_eq!((status, value["status"].as_str()), (StatusCode::ACCEPTED, Some("running")), "{value}");
        self.wait().await
    }

    /// Every call that the stand-in saw: its arguments and the text it was given.
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.tool.join("calls.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Waits until the stand-in has been started `count` times (it records a call when it has read its input).
    async fn wait_for_calls(&self, count: usize) {
        let started = Instant::now();
        while self.calls().len() < count {
            assert!(started.elapsed() < Duration::from_secs(20), "the tool was not started");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn op(&self, op: Value) -> (StatusCode, Value) {
        structure_op(&self.library, &self.id, json!({"version": self.version(), "changes": [], "op": op})).await
    }

    fn slide(&self) -> Value {
        saved_plan(&self.folder)["parts"][0]["slides"][0].clone()
    }

    fn lecture_text(&self) -> String {
        std::fs::read_to_string(self.folder.join("lecture.json")).unwrap()
    }

    async fn finish(self) {
        self.library.close().await;
    }
}

/// The record of a tick, as the page builds it from the card that it showed.
fn tick_of(card: &Value) -> Value {
    json!({"piece": card["piece"], "provider": card["provider"], "model": card["model"], "endpoint": card["endpoint"]})
}

/// Points 2 and 3: the first request only asks; the card names the provider and the model, says that the calls count
/// against the usage limits of the subscription and shows no money figure; a call is made only after a yes, and the
/// picture then goes on the slide, which keeps its title and points.
#[tokio::test]
async fn the_gate_asks_first_and_a_yes_makes_one_picture_that_goes_on_the_slide() {
    let case = case().await;
    let before = case.lecture_text();
    let card = case.card("a small bean").await;
    assert_eq!(card["kind"], "illustrations");
    assert_eq!((card["provider"].as_str(), card["subscription"].as_bool(), card["made"].as_u64(), card["cap"].as_u64()), (Some("claude_code"), Some(true), Some(0), Some(20)));
    assert_eq!(card["piece"], case.id.as_str());
    assert!(card["model"].as_str().is_some_and(|model| !model.is_empty()));
    assert!(card["reason"].as_str().unwrap().contains("usage limits"), "{card}");
    assert_eq!(card["estimate"], json!({"known": false}));
    let shown = card.to_string();
    assert!(!shown.contains("USD") && !shown.contains('$') && !shown.contains("price"), "{shown}");
    assert!(case.calls().is_empty(), "the gate asked, so no call was made");
    assert_eq!(case.lecture_text(), before);
    assert!(!case.folder.join("pictures").exists());
    assert_eq!(case.status().await["run"], Value::Null);

    let (status, value) = case.yes("a small bean").await;
    assert_eq!((status, value["status"].as_str(), value["run"]["slide"].clone()), (StatusCode::ACCEPTED, Some("running"), json!([0, 0])), "{value}");
    let run = case.wait().await;
    assert_eq!((run["state"].as_str(), run["picture"].as_str(), run["made"].as_u64()), (Some("done"), Some("pic-1"), Some(1)), "{run}");
    assert_eq!(run["error"], Value::Null);
    let slide = case.slide();
    assert_eq!((slide["layout"].as_str(), slide["picture"].as_str()), (Some("picture"), Some("pic-1")));
    assert_eq!((slide["title"].as_str(), slide["points"].clone()), (Some("Nhiệt đi trước"), json!(["Một", "Hai", "Ba"])));
    // One call: the text of the slide, the wish and the colours of the look went to the tool, and nothing else of the deck.
    let calls = case.calls();
    assert_eq!(calls.len(), 1);
    let text = calls[0]["text"].as_str().unwrap();
    assert!(text.contains("Nhiệt đi trước") && text.contains("- Một") && text.contains("- Ba"), "{text}");
    assert!(text.contains("a small bean") && text.contains("surface #"), "{text}");
    assert!(!text.contains("Rang cà phê") && !text.contains("Bảng"), "only the slide goes: {text}");
    // The picture is stored in the piece, the deck draws it, and the count and the status say so.
    assert!(pictures::load(&case.folder, "pic-1").is_some());
    assert!(page_of_deck(&case.folder).contains(r#"<img src="data:image/svg+xml;base64,"#));
    let status = case.status().await;
    assert_eq!((status["made"].as_u64(), status["cap"].as_u64(), status["enabled"].as_bool()), (Some(1), Some(20), Some(true)));
    case.finish().await;
}

fn page_of_deck(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("page.html")).unwrap()
}

/// Point 2: "make again" is the same request on a slide that has a picture, with a card of its own; "go back to the
/// picture before" is the editor's Undo, which brings back the earlier picture, then the slide with no picture; and
/// clearing a picture is the editor's own operation, which Undo takes back.
#[tokio::test]
async fn make_again_replaces_the_picture_and_undo_brings_back_the_picture_before_or_none() {
    let case = case().await;
    assert_eq!(case.made("").await["picture"], "pic-1");
    assert_eq!(case.made("a different one").await["picture"], "pic-2");
    assert_eq!(case.slide()["picture"], "pic-2");
    assert_eq!(case.calls().len(), 2);

    let (status, value) = case.op(json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!((case.slide()["layout"].as_str(), case.slide()["picture"].as_str()), (Some("picture"), Some("pic-1")), "the picture before");
    assert!(page_of_deck(&case.folder).contains(r#"<img src="data:image/svg+xml;base64,"#));
    let (status, _) = case.op(json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK);
    let slide = case.slide();
    assert_eq!((slide["layout"].as_str(), slide.get("picture")), (Some("points"), None), "no picture at all");
    assert_eq!(slide["points"], json!(["Một", "Hai", "Ba"]));
    assert!(!page_of_deck(&case.folder).contains("<img src=\"data:image/svg"));
    for expected in ["pic-1", "pic-2"] {
        let (status, _) = case.op(json!({"type": "redo"})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(case.slide()["picture"], expected);
    }
    // Clear, and Undo of the clear.
    let (status, value) = case.op(json!({"type": "picture_clear", "slide": [0, 0]})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(case.slide()["layout"], "points");
    let (status, _) = case.op(json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(case.slide()["picture"], "pic-2");
    // The slide that holds a picture is the slide whose command says "again".
    let page = edit_page_of(&case.library, &case.id).await;
    assert_eq!(page_json(&page, "distill-picture"), json!({"0.0": {"has": true}}));
    case.finish().await;
}

/// Point 2: a request with an old version is refused (409) and nothing is called; the same for a deck that changed
/// while the tool worked, which keeps its slide as it is and says so.
#[tokio::test]
async fn a_stale_version_is_refused_and_a_deck_that_changed_during_the_make_is_left_as_it_is() {
    let case = case().await;
    let mut old = case.body("");
    old["version"] = json!("0000000000000000");
    let (status, value) = case.make(old).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("stale")), "{value}");
    assert!(value["detail"].as_str().unwrap().contains("changed in another window"));
    // A version that was true and then went old by an edit of another window.
    let body = case.body("");
    let (status, _) = case.op(json!({"type": "hide", "slide": [0, 1]})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, value) = case.make(body).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("stale")), "{value}");
    assert!(case.calls().is_empty());

    // A deck that changes while the tool works: the picture is not put on the slide.
    let (status, value) = case.yes("FIXTURE:wait").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{value}");
    let (status, _) = case.op(json!({"type": "show", "slide": [0, 1]})).await;
    assert_eq!(status, StatusCode::OK);
    let run = case.wait().await;
    assert_eq!((run["state"].as_str(), run["error"]["code"].as_str()), (Some("failed"), Some("deck_changed")), "{run}");
    let slide = case.slide();
    assert_eq!((slide["layout"].as_str(), slide.get("picture")), (Some("points"), None));
    // The deck is not locked: the next make works.
    assert_eq!(case.made("").await["state"], "done");
    case.finish().await;
}

/// Point 2: one make at a time for a deck (409 for anything else, even the question), a make is stopped by Cancel with
/// the tool stopped and nothing changed or counted, and a make of another deck is not touched by it.
#[tokio::test]
async fn one_make_at_a_time_and_cancel_stops_the_tool_and_changes_nothing() {
    let case = case().await;
    let other = deck(&case.library, None, "lecture").await;
    let before = case.lecture_text();
    let (status, value) = case.yes("FIXTURE:slow").await;
    assert_eq!((status, value["run"]["state"].as_str()), (StatusCode::ACCEPTED, Some("running")), "{value}");
    assert_eq!(case.status().await["run"]["state"], "running");
    // A second make, and even a question, are refused while one runs.
    for body in [case.body("again"), json!({"version": case.version(), "slide": [0, 0], "answer": {"approved": true}})] {
        let (status, value) = case.make(body).await;
        assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("busy")), "{value}");
    }
    // Another deck is its own piece: it has no make to stop, and the first one runs on.
    let (status, value) = body_of(slide_picture::picture_cancel(State(case.library.state.clone()), RoutePath(other.clone())).await).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("nothing_running")), "{value}");
    assert_eq!(case.status().await["run"]["state"], "running");

    case.wait_for_calls(1).await;
    let (status, value) = case.cancel().await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let stopped = Instant::now();
    let run = case.wait().await;
    assert!(stopped.elapsed() < Duration::from_secs(15), "the tool slept for a minute, and the stop did not wait for it");
    assert_eq!((run["state"].as_str(), run["error"]["code"].as_str()), (Some("cancelled"), Some("cancelled")), "{run}");
    assert_eq!(case.calls().len(), 1);
    assert_eq!(case.lecture_text(), before, "the slide is as it was");
    assert!(!case.folder.join("pictures").exists(), "nothing was stored");
    assert_eq!(illustration::made_count(&case.folder), 0, "a stopped make is not counted");
    // Nothing is running now: Cancel says so, and a new make can be asked for.
    let (status, value) = case.cancel().await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("nothing_running")), "{value}");
    assert_eq!(case.card("").await["made"], 0);
    case.finish().await;
}

/// Point 3: a yes counts for the card that was shown. An answer for a card that is not the one now (a picture was made
/// since, or the provider, the model or the piece differs) is refused (409) with the card that is, and no call is made;
/// a no stops the question.
#[tokio::test]
async fn an_answer_for_a_card_that_changed_is_refused_with_the_new_card() {
    let case = case().await;
    let old = case.card("").await;
    assert_eq!(case.made("").await["state"], "done");
    assert_eq!(case.calls().len(), 1);
    let mut answer = old.clone();
    answer["approved"] = json!(true);
    let mut body = case.body("");
    body["answer"] = answer;
    let (status, value) = case.make(body).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("card_changed")), "{value}");
    assert_eq!(value["card"]["made"], 1, "the card that is now");
    assert!(value["detail"].as_str().unwrap().contains("changed since you saw it"));
    let current = value["card"].clone();
    for (field, other) in [("model", json!("another-model")), ("provider", json!("codex")), ("piece", json!("another-deck")), ("endpoint", json!("elsewhere")), ("made", json!(0))] {
        let mut answer = current.clone();
        answer["approved"] = json!(true);
        answer[field] = other;
        let mut body = case.body("");
        body["answer"] = answer;
        let (status, value) = case.make(body).await;
        assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("card_changed")), "{field}: {value}");
    }
    assert_eq!(case.calls().len(), 1, "no call was made for a card that changed");
    // A no on the card that is now: nothing is made.
    let mut no = current.clone();
    no["declined"] = json!(true);
    let mut body = case.body("");
    body["answer"] = no;
    let (status, value) = case.make(body).await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("declined")), "{value}");
    assert_eq!(case.calls().len(), 1);
    assert_eq!(case.status().await["run"]["state"], "done", "the earlier make is what the status shows");
    case.finish().await;
}

/// Points 3: the tick of the editing session, which the page sends, lets a make through without a card below the cap, only
/// for the same piece and target; at the cap the gate asks again, tick or not, and a yes above the cap counts for that
/// make only.
#[tokio::test]
async fn the_session_tick_works_below_the_cap_and_the_cap_asks_again() {
    let case = case().await;
    let card = case.card("").await;
    let tick = tick_of(&card);
    // A tick of another piece or target turns nothing off.
    for (field, other) in [("piece", json!("another-deck")), ("model", json!("another-model")), ("endpoint", json!("elsewhere"))] {
        let mut wrong = tick.clone();
        wrong[field] = other;
        let mut body = case.body("");
        body["session_tick"] = wrong;
        let (status, value) = case.make(body).await;
        assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("ask")), "{field}: {value}");
    }
    assert!(case.calls().is_empty());
    // The right tick starts the make with no card, again and again.
    for expected in ["pic-1", "pic-2"] {
        let mut body = case.body("");
        body["session_tick"] = tick.clone();
        let (status, value) = case.make(body).await;
        assert_eq!((status, value["status"].as_str()), (StatusCode::ACCEPTED, Some("running")), "{value}");
        assert_eq!(case.wait().await["picture"], expected);
    }
    // The cap: 19 made and the tick still holds; 20 made and the gate asks, with a card that says why.
    std::fs::write(case.folder.join("illustrations-made.json"), r#"{"made":19}"#).unwrap();
    let mut body = case.body("");
    body["session_tick"] = tick.clone();
    let (status, _) = case.make(body).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(case.wait().await["made"], 20);
    let mut body = case.body("");
    body["session_tick"] = tick.clone();
    let (status, value) = case.make(body).await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("ask")), "{value}");
    let over = value["card"].clone();
    assert_eq!((over["over_cap"].as_bool(), over["made"].as_u64(), over["cap"].as_u64()), (Some(true), Some(20), Some(20)));
    assert!(over["reason"].as_str().unwrap().contains("cap is 20"), "{over}");
    assert_eq!(case.calls().len(), 3);
    // A yes above the cap makes that picture; the next one asks again.
    let mut answer = over;
    answer["approved"] = json!(true);
    let mut body = case.body("");
    body["answer"] = answer;
    body["session_tick"] = tick.clone();
    let (status, _) = case.make(body).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(case.wait().await["made"], 21);
    let mut body = case.body("");
    body["session_tick"] = tick;
    let (status, value) = case.make(body).await;
    assert_eq!((status, value["status"].as_str(), value["card"]["made"].as_u64()), (StatusCode::OK, Some("ask"), Some(21)), "{value}");
    case.finish().await;
}

/// Point 5: a drawing that the check refuses twice leaves the slide, the history and the folder as they were; the other
/// ways a make can end (a spent usage limit, no sign-in) end it with their own code, after one call, and change nothing.
#[tokio::test]
async fn a_make_that_fails_leaves_the_slide_the_history_and_the_folder_unchanged() {
    let case = case().await;
    let before = case.lecture_text();
    let history = std::fs::read_to_string(case.folder.join("edit-history.json")).ok();
    let run = case.made("FIXTURE:refuse").await;
    assert_eq!((run["state"].as_str(), run["error"]["code"].as_str(), run["error"]["tries"].as_u64()), (Some("failed"), Some("drawing_refused"), Some(2)), "{run}");
    assert!(run["error"]["fault"].is_string(), "{run}");
    assert!(run["error"]["message"].as_str().unwrap().contains("tried twice"), "{run}");
    assert!(!run["error"].to_string().contains("window.fixture"), "nothing of the refused drawing is shown: {run}");
    assert_eq!(case.calls().len(), 2, "one automatic second try");
    assert_eq!(case.lecture_text(), before);
    assert_eq!(std::fs::read_to_string(case.folder.join("edit-history.json")).ok(), history);
    assert!(!case.folder.join("pictures").exists());
    for (wish, code) in [("FIXTURE:limit", "subscription_limit"), ("FIXTURE:login", "authentication")] {
        let calls = case.calls().len();
        let run = case.made(wish).await;
        assert_eq!((run["state"].as_str(), run["error"]["code"].as_str()), (Some("failed"), Some(code)), "{run}");
        assert_eq!(case.calls().len(), calls + 1, "{wish}: no second try");
        assert_eq!(case.lecture_text(), before);
    }
    // The deck is free again after a failure, and a good make then works.
    assert_eq!(case.made("").await["state"], "done");
    case.finish().await;
}

/// Point 2: a slide that holds more points than a picture slide is refused before any call, with a plain message, and no
/// point is cut; a slide that is not a slide of points is refused too; a slide that is not there is a conflict. Removals
/// the page has not saved yet count: with one point removed the slide fits.
#[tokio::test]
async fn a_slide_with_too_many_points_is_refused_before_the_call_and_never_cut() {
    let case = case().await;
    let mut plan = saved_plan(&case.folder);
    plan["parts"][0]["slides"][0]["points"] = json!(["Một", "Hai", "Ba", "Bốn", "Năm"]);
    pipeline::write_json(&case.folder.join("lecture.json"), &plan).unwrap();
    let before = case.lecture_text();
    let (status, value) = case.make(case.body("")).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("does_not_fit")), "{value}");
    assert!(value["detail"].as_str().unwrap().contains("at most 4 points"), "{value}");
    let mut table = case.body("");
    table["slide"] = json!([0, 1]);
    let (status, value) = case.make(table).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("does_not_fit")), "{value}");
    assert!(value["detail"].as_str().unwrap().contains("bullet points"), "{value}");
    let mut nowhere = case.body("");
    nowhere["slide"] = json!([4, 4]);
    let (status, value) = case.make(nowhere).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("gone")), "{value}");
    assert!(case.calls().is_empty());
    assert_eq!(case.lecture_text(), before, "nothing was cut or saved");
    // The page removed one point and has not saved: the question comes, and the yes saves the removal and makes it.
    let mut body = case.body("");
    body["removals"] = json!(["parts.0.slides.0.points.4"]);
    let (status, value) = case.make(body.clone()).await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("ask")), "{value}");
    assert_eq!(case.lecture_text(), before, "the question saves nothing");
    let mut answer = value["card"].clone();
    answer["approved"] = json!(true);
    body["answer"] = answer;
    let (status, value) = case.make(body).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{value}");
    assert_eq!(case.wait().await["state"], "done");
    assert_eq!(case.slide()["points"], json!(["Một", "Hai", "Ba", "Bốn"]));
    assert!(case.calls()[0]["text"].as_str().unwrap().contains("- Bốn") && !case.calls()[0]["text"].as_str().unwrap().contains("Năm"));
    case.finish().await;
}

/// Point 2: text that the page has not saved goes with the request, is saved when the call is let through (one step
/// before the picture's step), and is the text that the tool is given.
#[tokio::test]
async fn unsaved_text_is_saved_with_the_make_and_is_what_the_tool_is_given() {
    let case = case().await;
    let before = case.lecture_text();
    let mut body = case.body("");
    body["changes"] = json!([{"field": "parts.0.slides.0.title", "text": "Tiêu đề mới"}]);
    let (status, value) = case.make(body.clone()).await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("ask")), "{value}");
    assert_eq!(case.lecture_text(), before);
    let mut answer = value["card"].clone();
    answer["approved"] = json!(true);
    body["answer"] = answer;
    let (status, value) = case.make(body).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{value}");
    assert_eq!(case.wait().await["state"], "done");
    assert_eq!(case.slide()["title"], "Tiêu đề mới");
    assert!(case.calls()[0]["text"].as_str().unwrap().contains("Tiêu đề mới"));
    // Undo takes the picture back first, then the text.
    let (status, _) = case.op(json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((case.slide()["layout"].as_str(), case.slide()["title"].as_str()), (Some("points"), Some("Tiêu đề mới")));
    let (status, _) = case.op(json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(case.slide()["title"], "Nhiệt đi trước");
    case.finish().await;
}

/// The settings: with no provider chosen (the default) a request is refused (409) and no call is made; the status says
/// that pictures are off. A deck that is not a lecture, and a deck that is not there, are refused like every slide route.
#[tokio::test]
async fn with_pictures_off_or_for_a_deck_that_is_not_a_lecture_nothing_is_made() {
    let case = case_with(false).await;
    let (status, value) = case.make(case.body("")).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("provider_off")), "{value}");
    assert!(value["detail"].as_str().unwrap().contains("turned off in Settings"), "{value}");
    assert_eq!(case.status().await["enabled"], false);
    assert!(case.calls().is_empty());
    let page = deck(&case.library, None, "page").await;
    let (status, value) = body_of(slide_picture::picture_make(State(case.library.state.clone()), RoutePath(page), Json(case.body(""))).await).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    let (status, _) = body_of(slide_picture::picture_make(State(case.library.state.clone()), RoutePath("nothing".into()), Json(case.body(""))).await).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    case.finish().await;
}

/// The body is checked like every slide route's: unknown keys, a version that is not one, a place that is not two
/// numbers, a wish above 300 characters and an answer that is not an object are refused (422) with the field names.
#[tokio::test]
async fn a_body_that_is_not_the_shape_is_refused_with_the_field_names() {
    let case = case().await;
    let good = case.body("");
    for (key, value, field) in [
        ("extra", json!(1), "body.extra"),
        ("version", json!("short"), "body.version"),
        ("slide", json!([0]), "body.slide"),
        ("slide", json!(["a", 0]), "body.slide"),
        ("slide", json!([100, 0]), "body.slide"),
        ("wish", json!("x".repeat(301)), "body.wish"),
        ("wish", json!(5), "body.wish"),
        ("answer", json!("yes"), "body.answer"),
        ("session_tick", json!(true), "body.session_tick"),
    ] {
        let mut body = good.clone();
        body[key] = value;
        let (status, answer) = case.make(body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{key}: {answer}");
        assert!(answer["fields"].as_array().unwrap().iter().any(|item| item == field), "{key}: {answer}");
    }
    // A wish of 300 characters is the longest that goes.
    let (status, value) = case.make(case.body(&"x".repeat(300))).await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("ask")), "{value}");
    assert!(case.calls().is_empty());
    case.finish().await;
}

/// The edit page says which slides offer the command and whether each holds a picture: the slides of points and no
/// other, so that the page can show no command on a table or a figure.
#[tokio::test]
async fn the_edit_page_names_the_slides_that_offer_a_picture_command() {
    let case = case().await;
    let page = edit_page_of(&case.library, &case.id).await;
    assert_eq!(page_json(&page, "distill-picture"), json!({"0.0": {"has": false}}), "the table slide has none");
    case.finish().await;
}

// ---- Part B of change `local-sources-r2`: a saved connection that makes pictures through its API ----

/// A saved Gemini connection, chosen as the service: the card says that each picture is billed and shows the price, the
/// first request only asks (the service sees nothing), a yes makes the picture, the slide shows it as a PNG, and the
/// service saw one request that holds the text of this slide only. A second make that the service refuses keeps nothing,
/// leaves the deck as it is, says which service failed, and is not repeated.
#[tokio::test]
async fn a_saved_gemini_connection_makes_a_picture_for_the_slide_after_a_yes_and_a_service_error_keeps_nothing() {
    use crate::test_image_service::{gemini_picture, Reply, Service};
    let picture = crate::test_pictures::png(320, 256, 3);
    let reply = gemini_picture(&picture, "image/png");
    let service = Service::start(move |_, number| if number == 1 { Reply::json(reply.clone()) } else { Reply::status(500) }).await;
    let _key = tool_seam::place_key("api_img", "test-key-gem");
    let case = case_with(false).await;
    let connection = json!({"name": "Test Gemini", "endpoint": format!("{}/v1beta", service.endpoint), "model": "gemini-img", "protocol": "gemini", "price_per_picture": 0.04});
    let (status, value) = put_settings(&case.library, json!({"api_connections": {"api_img": connection}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let (status, value) = put_settings(&case.library, json!({"illustration_provider": "api_img", "illustration_style": "realistic"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(case.status().await["enabled"], true);

    // The first request only asks: the card of a paid service, with the price, and nothing reached the service.
    let card = case.card("a small bean").await;
    assert_eq!((card["provider"].as_str(), card["billed"].as_bool(), card["subscription"].as_bool()), (Some("api_img"), Some(true), Some(false)));
    assert_eq!(card["estimate"], json!({"known": true, "amount": 0.04, "currency": "USD"}));
    let reason = card["reason"].as_str().unwrap();
    assert!(reason.contains("Each picture is billed to your Test Gemini account.") && reason.contains("Price per picture: USD 0.04."), "{reason}");
    assert!(service.seen().is_empty(), "nothing is sent before the card is answered");
    assert!(!case.folder.join("pictures").exists());

    // A no sends nothing either.
    let mut no = card.clone();
    no["declined"] = json!(true);
    let mut body = case.body("a small bean");
    body["answer"] = no;
    let (status, value) = case.make(body).await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::OK, Some("declined")), "{value}");
    assert!(service.seen().is_empty());

    // A yes makes the picture, and the slide shows it.
    let (status, value) = case.yes("a small bean").await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::ACCEPTED, Some("running")), "{value}");
    let run = case.wait().await;
    assert_eq!((run["state"].as_str(), run["picture"].as_str(), run["made"].as_u64()), (Some("done"), Some("pic-1"), Some(1)), "{run}");
    let slide = case.slide();
    assert_eq!((slide["layout"].as_str(), slide["picture"].as_str(), slide["title"].as_str()), (Some("picture"), Some("pic-1"), Some("Nhiệt đi trước")));
    let loaded = pictures::load(&case.folder, "pic-1").unwrap();
    assert_eq!((loaded.style, loaded.format), (pictures::Style::Realistic, "png"));
    assert!(page_of_deck(&case.folder).contains(r#"<img src="data:image/png;base64,"#));
    let seen = service.seen();
    assert_eq!(seen.len(), 1);
    let prompt = seen[0].json()["contents"][0]["parts"][0]["text"].as_str().unwrap().to_string();
    assert!(prompt.contains("Nhiệt đi trước") && prompt.contains("a small bean") && prompt.contains("surface #"), "{prompt}");
    assert!(!prompt.contains("Rang cà phê") && !prompt.contains("Bảng"), "only the slide goes: {prompt}");
    assert_eq!(pictures::record(&case.folder, "pic-1").unwrap()["cost"], 0.04);

    // The second make is refused by the service: nothing is kept, the slide is as it was, the failure names the service,
    // and the app did not ask again.
    let before = case.lecture_text();
    let (status, value) = case.yes("again").await;
    assert_eq!((status, value["status"].as_str()), (StatusCode::ACCEPTED, Some("running")), "{value}");
    let run = case.wait().await;
    assert_eq!(run["state"], "failed", "{run}");
    assert_eq!((run["error"]["code"].as_str(), run["error"]["provider"].as_str()), (Some("temporary"), Some("api_img")), "{run}");
    assert!(run["error"]["message"].as_str().unwrap().starts_with("Test Gemini: "), "{run}");
    assert_eq!(service.seen().len(), 2, "one request for the second make, and no repeat");
    assert_eq!(case.lecture_text(), before);
    assert!(pictures::load(&case.folder, "pic-2").is_none());
    assert_eq!(case.status().await["made"], 1);
    case.finish().await;
}
