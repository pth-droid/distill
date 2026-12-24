//! AC-V37: what a person hid or renamed on a page, and the summary video that is made afterwards. The parts are hidden
//! through the real route of the page editor.

use super::super::page_edit_tests::edit;
use super::*;

/// The studio, with its piece as an interactive page that can be edited.
async fn studio() -> Studio {
    let studio = Studio::new().await;
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(BROWSER_LIBRARY).unwrap()).unwrap();
    pipeline::write_json(&studio.folder.join("presentation.json"), &fixture["pages"][0]["presentation"]).unwrap();
    std::fs::remove_file(studio.folder.join("lecture.json")).unwrap();
    studio
}

async fn change(studio: &Studio, body: Value) {
    let (status, value) = edit(&studio.library, &studio.id, &studio.folder, body).await;
    assert_eq!(status, StatusCode::OK, "{value}");
}

async fn hide(studio: &Studio, marks: Value) {
    change(studio, json!({ "hidden": marks })).await;
}

fn idea(id: &str) -> Value {
    json!({"part": "idea", "id": id})
}

/// Whether the status has a usable script, and whether it has one that is out of date.
async fn script_state(studio: &Studio) -> (bool, bool) {
    let status = studio.status().await;
    (status["script"].as_bool().unwrap(), status["script_outdated"].as_bool().unwrap())
}

const GOOD: (bool, bool) = (true, false);
const OUTDATED: (bool, bool) = (false, true);

fn last_prompt(studio: &Studio) -> String {
    studio.prompts.lock().unwrap().last().unwrap().clone()
}

/// The ideas that the saved script uses.
fn used(studio: &Studio) -> Vec<String> {
    let script: Value = serde_json::from_str(&studio.text("script.json")).unwrap();
    script["scenes"].as_array().unwrap().iter().flat_map(|scene| scene["unit_ids"].as_array().unwrap()).map(|id| id.as_str().unwrap().to_string()).collect()
}

/// The words on the last scene of the newest drawing.
fn end_card(studio: &Studio) -> Value {
    studio.steps.shows().last().unwrap()["scenes"].as_array().unwrap().last().unwrap()["texts"].clone()
}

/// A hidden idea is not in the request for a script; its detail, which the page still shows, is.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_idea_is_not_in_the_request_for_a_script() {
    let studio = studio().await;
    hide(&studio, json!([idea("u2")])).await;
    let job = studio.made(silent("upright")).await;
    assert_eq!(job["state"], "complete", "{job}");
    let prompt = last_prompt(&studio);
    for hidden in ["\"u2\"", "Thời gian phát triển", "development time"] {
        assert!(!prompt.contains(hidden), "the request holds {hidden}");
    }
    assert_eq!(used(&studio), ["u1", "u3", "u4", "example"]);
    assert!(!studio.steps.shows()[0].to_string().contains("Thời gian phát triển"), "the hidden idea is on the picture");
}

/// Hidden quotes, notes and transcript passages are in neither the request nor the records that a video starts from.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_quote_note_and_transcript_are_not_in_the_records_of_a_video() {
    let studio = studio().await;
    let words = "Heat starts the roasting process";
    hide(&studio, json!([{"part": "quote", "of": "idea", "id": "u1", "at": 0}, {"part": "quote", "of": "connection", "id": "r1", "at": 0},
        {"part": "caveat", "of": "idea", "id": "u2", "at": 0}, {"part": "transcript"}])).await;
    let job = studio.made(silent("upright")).await;
    assert_eq!(job["state"], "complete", "{job}");
    let (source, mut knowledge) = video::job::records(&studio.folder).unwrap();
    // The fixture explains the first idea with the same words. The page shows them there, and no request holds them.
    knowledge["units"][0]["explanation"] = json!("");
    for (place, text) in [("request", last_prompt(&studio)), ("source", source.to_string()), ("analysis", knowledge.to_string()), ("script", studio.text("script.json"))] {
        assert!(!text.contains(words), "the hidden quote is in the {place}");
        assert!(!text.contains("Coffee origin also matters."), "the hidden note is in the {place}");
    }
}

/// A saved script that uses an idea or a quote that was hidden later is out of date, as after added slides. The finished
/// video stays until a new one is made. Show makes the script usable again; one that uses no hidden part always was.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_with_a_part_that_was_hidden_later_is_out_of_date() {
    let studio = studio().await;
    assert_eq!(studio.made(silent("upright")).await["state"], "complete");
    assert!(studio.text("script.json").contains("Heat starts the roasting process"), "the script quotes the first idea");
    let (script, video) = (studio.text("script.json"), studio.text("upright.mp4"));

    for mark in [json!({"part": "quote", "of": "idea", "id": "u1", "at": 0}), idea("u3")] {
        hide(&studio, json!([mark])).await;
        assert_eq!(script_state(&studio).await, OUTDATED, "{mark}");
        let (status, value) = studio.post(silent("wide")).await;
        assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("script_refused")), "{value}");
        assert_eq!((studio.text("script.json"), studio.text("upright.mp4")), (script.clone(), video.clone()));
        assert_eq!(studio.status().await["videos"]["upright"]["voice"], false, "the finished video can still be watched");
        hide(&studio, json!([])).await;
        assert_eq!(script_state(&studio).await, GOOD, "Show brings the script back: {mark}");
    }

    hide(&studio, json!([idea("u3")])).await;
    let job = studio.made(json!({"format": "wide", "voice": false, "rewrite": true})).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!(used(&studio), ["u1", "u2", "u4", "example"]);
    assert_eq!(script_state(&studio).await, GOOD);

    // The new script uses nothing of what is hidden now: the view, and the note of an idea.
    hide(&studio, json!([idea("u3"), {"part": "view", "id": "timeline"}, {"part": "caveat", "of": "idea", "id": "u2", "at": 0}])).await;
    assert_eq!(script_state(&studio).await, GOOD);
    assert_eq!(studio.made(silent("upright")).await["state"], "complete");
    assert_eq!(studio.asked().len(), 2, "a script that uses no hidden part is used again");
}

/// Hiding an idea does not put the script out of date that uses only its detail.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_with_the_detail_of_a_hidden_idea_stays_good() {
    let studio = studio().await;
    hide(&studio, json!([idea("u2")])).await;
    assert_eq!(studio.made(silent("upright")).await["state"], "complete");
    hide(&studio, json!([])).await;
    assert_eq!(script_state(&studio).await, GOOD);
    hide(&studio, json!([idea("u2")])).await;
    assert_eq!(script_state(&studio).await, GOOD);
}

/// The title that a person gave the page names the job and the last scene, also with a script that was saved before. The
/// last scene still names the source by the source's own title. Changed words of an idea are what a new script starts from.
#[tokio::test(flavor = "multi_thread")]
async fn a_video_takes_the_changed_title_of_the_page() {
    let studio = studio().await;
    assert_eq!(studio.made(silent("upright")).await["state"], "complete");
    let before = end_card(&studio);
    assert_eq!(before["title"], "Rang cà phê");
    assert!(before["source"].as_str().unwrap().starts_with("Reader interaction"), "{before}");

    change(&studio, json!({"changes": [{"field": "title", "text": "Tên trang mới"}, {"field": "idea.u1.title", "text": "Lửa đi trước"}]})).await;
    let after = json!({"title": "Tên trang mới", "source": before["source"]});
    let job = studio.made(silent("wide")).await;
    assert_eq!((job["state"].as_str(), job["input"]["title"].as_str()), (Some("complete"), Some("Tên trang mới")), "{job}");
    assert_eq!((studio.asked().len(), end_card(&studio)), (1, after.clone()), "the saved script is used, with the new title");

    let job = studio.made(json!({"format": "wide", "voice": false, "rewrite": true})).await;
    assert_eq!((job["state"].as_str(), end_card(&studio)), (Some("complete"), after), "{job}");
    assert!(last_prompt(&studio).contains("Lửa đi trước"));
}

/// A page on which nobody set anything, a deck and a piece without a presentation start from their saved records as they are.
#[tokio::test(flavor = "multi_thread")]
async fn a_piece_nobody_edited_starts_from_its_saved_records() {
    let page = studio().await;
    let of = |studio: &Studio| video::job::records(&studio.folder).unwrap();
    let untouched = of(&page);
    // An older presentation that this version would not take, but that holds nothing a person set.
    std::fs::write(page.folder.join("presentation.json"), r#"{"schema_version":"0.1"}"#).unwrap();
    assert_eq!(of(&page), untouched);
    std::fs::remove_file(page.folder.join("presentation.json")).unwrap();
    assert_eq!(of(&page), untouched);
    let deck = Studio::with("lecture", Some("forest")).await;
    assert_eq!(of(&deck), untouched);
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(page.folder.join("knowledge.json")).unwrap()).unwrap();
    assert_eq!(untouched.1["overview_ids"], saved["overview_ids"]);
}

/// A presentation that is there but cannot be read could hold marks of hidden parts, so no video is made from the piece.
#[tokio::test(flavor = "multi_thread")]
async fn a_presentation_that_cannot_be_read_makes_no_video() {
    let studio = studio().await;
    assert_eq!(studio.made(silent("upright")).await["state"], "complete");
    let file = studio.folder.join("presentation.json");
    let good = std::fs::read_to_string(&file).unwrap();
    let mut unknown: Value = serde_json::from_str(&good).unwrap();
    unknown["page_edits"] = json!({"hidden": [{"part": "something new", "id": "u1"}]});
    for bad in [good[..good.len() / 2].to_string(), String::new(), "[]".into(), unknown.to_string()] {
        std::fs::write(&file, &bad).unwrap();
        let (status, value) = studio.post(silent("upright")).await;
        assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("storage")), "{bad}: {value}");
        assert_eq!(script_state(&studio).await, (false, false), "{bad}");
    }
    // A job that waited while the file broke reads it too.
    std::fs::write(&file, &good).unwrap();
    let id = studio.queue(silent("wide")).await;
    std::fs::write(&file, &good[..good.len() / 2]).unwrap();
    assert!(studio.run().await);
    let job = studio.job(&id).await;
    assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some("storage")), "{job}");
    assert_eq!(studio.asked().len(), 1);
    assert_eq!(studio.status().await["videos"]["upright"]["voice"], false, "the finished video can still be watched");
}

/// A page with every idea hidden (the editor refuses that, a file can say it) gives a plain refusal and asks no AI.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_with_every_idea_hidden_is_refused_in_plain_words() {
    let studio = studio().await;
    let file = studio.folder.join("presentation.json");
    let mut presentation: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let marks = ["u1", "u2", "u3", "u4", "example"].map(idea);
    presentation["page_edits"] = json!({ "hidden": marks });
    pipeline::write_json(&file, &presentation).unwrap();
    let job = studio.made(silent("upright")).await;
    assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some("too_few_ideas")), "{job}");
    assert!(studio.asked().is_empty());
}
