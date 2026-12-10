//! Task I1 of change `ai-illustrations`: a deck holds a picture. The pictures here are drawn by code or are the
//! drawings of the probe; no model, no network and no key is used. Each test works on a fresh temporary library.

use super::*;
use crate::pictures::{self, Meta, Style};
use std::time::{Duration, SystemTime};

const COVER: &str = include_str!("../testdata/pictures/forest-cover.svg");
const IDEA: &str = include_str!("../testdata/pictures/forest-idea.svg");
const HOSTILE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><script>window.__pwned=1</script><rect width="9" height="9" fill="red"/></svg>"##;

fn meta() -> Meta {
    Meta { provider: "test".into(), model: "drawn".into(), instruction: "a bean".into(), made_at: "2026-12-10T00:00:00Z".into(), cost: None }
}

fn store(folder: &Path, svg: &str) -> String {
    pictures::store(folder, Style::Illustration, svg.as_bytes(), &meta()).expect("a drawn picture is stored")
}

/// A file that looks `age` old, so the prune of a save may remove it.
fn grow_old(folder: &Path, id: &str) {
    for entry in std::fs::read_dir(folder.join(pictures::DIR)).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&format!("{id}.")) {
            let file = std::fs::OpenOptions::new().write(true).open(entry.path()).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
        }
    }
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder.join(pictures::DIR))
        .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

async fn op(library: &Library, id: &str, folder: &Path, op: Value) -> (StatusCode, Value) {
    let version = deck_edits::records_version(folder).unwrap();
    structure_op(library, id, json!({"version": version, "changes": [], "op": op})).await
}

fn page_of(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("page.html")).unwrap()
}

fn label(folder: &Path) -> &'static str {
    let knowledge: Value = serde_json::from_slice(&std::fs::read(folder.join("knowledge.json")).unwrap()).unwrap();
    crate::picture_slides::label(knowledge["language"] == "vi")
}

/// Point 7 and 3: a picture is set on a slide by an editor operation. The plan keeps the id and nothing else, the
/// deck, the edit page and the phone copy show the picture as an `img` with its label, and Undo and Redo bring back
/// the slide with the right picture.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_is_set_on_a_slide_and_every_drawing_shows_it_with_its_label() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let before = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    assert!(!before.contains("\"picture\"") && !page_of(&folder).contains("picture-slide"));
    let first = store(&folder, COVER);
    let second = store(&folder, IDEA);
    assert_eq!((first.as_str(), second.as_str()), ("pic-1", "pic-2"));

    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": first})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["at"], "0.0");
    let plan = saved_plan(&folder);
    assert_eq!((plan["parts"][0]["slides"][0]["layout"].as_str(), plan["parts"][0]["slides"][0]["picture"].as_str()), (Some("picture"), Some("pic-1")));
    assert_eq!(plan["parts"][0]["slides"][0]["points"], json!(["Một", "Hai", "Ba"]), "the points stay");
    let saved = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    assert!(!saved.contains("data:") && !saved.contains("<svg"), "the plan holds an id and no picture");
    for name in ["source.json", "knowledge.json"] {
        let text = std::fs::read_to_string(folder.join(name)).unwrap();
        assert!(!text.contains(pictures::PICTURES_KEY) && !text.contains("data:image"), "{name}");
    }
    let words = label(&folder);
    let page = page_of(&folder);
    let shown = page.find(r#"data-slide="0.0""#).map(|at| page[at..(at + 1500).min(page.len())].to_string());
    assert!(
        page.contains(r#"<img src="data:image/svg+xml;base64,"#) && page.contains(&format!(r#"<figcaption class="picture-label">{words}</figcaption>"#)),
        "{words}: {shown:?}"
    );
    assert!(!page.contains("beanClip"), "the drawing is not inlined");
    // The edit page shows it too, and a phone copy drawn from the records does.
    let edit = edit_page_of(&library, &id).await;
    assert!(edit.contains(r#"<img src="data:image/svg+xml;base64,"#) && edit.contains(words));
    let pool = library.state.pool().unwrap();
    let generation = generation_record(&pool, &id).await.unwrap();
    share::render_phone(Some(&pool), &library.root, &generation).await.unwrap();
    let phone = std::fs::read_to_string(folder.join(share::PHONE_PAGE)).unwrap();
    assert!(phone.contains(r#"<img src="data:image/svg+xml;base64,"#) && phone.contains(words));
    // A later save re-draws the phone copy with the picture still there.
    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": second})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["picture"], "pic-2");
    assert!(std::fs::read_to_string(folder.join(share::PHONE_PAGE)).unwrap().contains(r#"<img src="data:image/svg+xml;base64,"#));

    // Undo puts the first picture back, then the slide without one; Redo goes forward again.
    let (status, _) = op(&library, &id, &folder, json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["picture"], "pic-1");
    let (status, _) = op(&library, &id, &folder, json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK);
    let plain = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    assert!(!plain.contains("\"picture\""));
    assert!(!page_of(&folder).contains("<img src=\"data:image/svg"));
    for (expected, label) in [("pic-1", "first"), ("pic-2", "second")] {
        let (status, _) = op(&library, &id, &folder, json!({"type": "redo"})).await;
        assert_eq!(status, StatusCode::OK, "{label}");
        assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["picture"], expected, "{label}");
        assert!(page_of(&folder).contains(r#"<img src="data:image/svg+xml;base64,"#), "{label}");
    }
}

/// Point 7: removing a picture puts the slide back to a points slide; Undo brings the picture back.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_is_cleared_and_the_slide_is_a_points_slide_again() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let picture = store(&folder, COVER);
    let (status, _) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": picture})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_clear", "slide": [0, 0]})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let slide = saved_plan(&folder)["parts"][0]["slides"][0].clone();
    assert_eq!((slide["layout"].as_str(), slide.get("picture")), (Some("points"), None));
    assert_eq!(slide["points"], json!(["Một", "Hai", "Ba"]));
    assert!(!page_of(&folder).contains("<img src=\"data:image/svg"));
    // Clearing a slide that holds no picture says so and changes nothing.
    let before = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_clear", "slide": [0, 0]})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("This slide has no picture.")));
    assert_eq!(std::fs::read_to_string(folder.join("lecture.json")).unwrap(), before);
    let (status, _) = op(&library, &id, &folder, json!({"type": "undo"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["picture"], "pic-1");
}

/// Point 7: the id must be one that this piece holds, and an operation that cannot be done changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_that_this_piece_does_not_hold_is_refused() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let other = deck(&library, None, "lecture").await;
    let other_folder = deck_folder(&library, &other);
    store(&other_folder, COVER);
    let foreign = store(&other_folder, IDEA);
    assert_eq!(foreign, "pic-2");
    let own = store(&folder, COVER);
    assert_eq!(own, "pic-1");
    let before = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    // A picture of another piece, one never stored, a record with no file, and a planted file that fails its check.
    std::fs::write(folder.join(pictures::DIR).join("pic-8.json"), r#"{"id":"pic-8","style":"illustration"}"#).unwrap();
    std::fs::write(folder.join(pictures::DIR).join("pic-9.svg"), HOSTILE).unwrap();
    std::fs::write(folder.join(pictures::DIR).join("pic-9.json"), r#"{"id":"pic-9","style":"illustration"}"#).unwrap();
    for missing in [foreign.as_str(), "pic-7", "pic-8", "pic-9"] {
        let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": missing})).await;
        assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("This picture is not in this piece.")), "{missing}");
    }
    // The shape of the operation: the id grammar, the key set for each type, the place.
    for (body, field) in [
        (json!({"type": "picture_set", "slide": [0, 0]}), "body.op.picture"),
        (json!({"type": "picture_set", "slide": [0, 0], "picture": 1}), "body.op.picture"),
        (json!({"type": "picture_set", "slide": [0, 0], "picture": "../pic-1"}), "body.op.picture"),
        (json!({"type": "picture_set", "slide": [0, 0], "picture": "pic-1.svg"}), "body.op.picture"),
        (json!({"type": "picture_set", "slide": [0, 0], "picture": "pic-1234567890"}), "body.op.picture"),
        (json!({"type": "picture_set", "slide": [0, 0], "picture": "PIC-1"}), "body.op.picture"),
        (json!({"type": "picture_set", "slide": [0, 0], "picture": ""}), "body.op.picture"),
        (json!({"type": "hide", "slide": [0, 0], "picture": "pic-1"}), "body.op.picture"),
        (json!({"type": "picture_clear", "slide": [0, 0], "picture": "pic-1"}), "body.op.picture"),
        (json!({"type": "picture_set", "slide": [0, 0], "picture": "pic-1", "bytes": "AAAA"}), "body.op.bytes"),
        (json!({"type": "picture_set", "slide": [0], "picture": "pic-1"}), "body.op.slide"),
    ] {
        let (status, value) = op(&library, &id, &folder, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(value["fields"].as_array().map_or(false, |fields| fields.iter().any(|item| item == field)), "{body}: {value}");
    }
    // A place that no slide of the plan has (a figure, a chart and a screen slide are drawn between the plan's
    // slides, but they are no slide of the plan and have no place), and an old version.
    for place in [json!([0, 2]), json!([0, 9]), json!([3, 0])] {
        let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": place, "picture": own})).await;
        assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("This slide is no longer in the deck. Reload the editor.")), "{place}");
    }
    let (status, _) = structure_op(&library, &id, json!({"version": "0000000000000000", "changes": [], "op": {"type": "picture_set", "slide": [0, 0], "picture": own}})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(std::fs::read_to_string(folder.join("lecture.json")).unwrap(), before, "nothing changed");
    assert!(!page_of(&folder).contains("picture-slide"));
    // The same op with the right version and a picture of this piece goes through.
    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": own})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
}

/// Honesty rule 2: a slide that is not a slide of points never takes a picture, and a slide that holds more points
/// than the picture slide has room for does not either. The message says what to do.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_slide_of_four_points_or_fewer_takes_a_picture() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let own = store(&folder, COVER);
    // The table slide of the fixture: no picture.
    let before = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 1], "picture": own})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("Only a slide of bullet points takes a picture. Change the layout of this slide to bullet points first.")));
    // Too many points.
    let mut plan = saved_plan(&folder);
    plan["parts"][0]["slides"][0]["points"] = json!(["a", "b", "c", "d", "e"]);
    pipeline::write_json(&folder.join("lecture.json"), &plan).unwrap();
    let crowded = std::fs::read_to_string(folder.join("lecture.json")).unwrap();
    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": own})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("A picture slide holds at most 4 points. Remove some points first.")));
    assert_eq!(std::fs::read_to_string(folder.join("lecture.json")).unwrap(), crowded);
    assert_ne!(before, crowded);
    // Four points are right.
    plan["parts"][0]["slides"][0]["points"] = json!(["a", "b", "c", "d"]);
    pipeline::write_json(&folder.join("lecture.json"), &plan).unwrap();
    let (status, value) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": own})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    // No other way makes a picture slide: not a layout change, not a template, not a preview of the layout.
    let (status, value) = op(&library, &id, &folder, json!({"type": "layout", "slide": [0, 1], "layout": "picture"})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("A picture slide needs a picture. Add a picture to this slide first.")));
    let (status, _) = op(&library, &id, &folder, json!({"type": "add", "layout": "picture", "part": 0, "index": 0})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let pool = library.state.pool().unwrap();
    let generation = generation_record(&pool, &id).await.unwrap();
    let options = deck_structure::layout_options(&library.root, &generation, "0.1").unwrap();
    assert_eq!(options.len(), 11);
    assert_eq!(options.last().unwrap()["layout"], "picture");
    assert_eq!(options.last().unwrap()["available"], json!(false));
    assert!(matches!(deck_structure::layout_preview(&library.root, &generation, "0.1", "picture"), Err(_)));
    // A picture slide changed to another layout loses its picture and keeps its points.
    let (status, value) = op(&library, &id, &folder, json!({"type": "layout", "slide": [0, 0], "layout": "steps"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let slide = saved_plan(&folder)["parts"][0]["slides"][0].clone();
    assert_eq!((slide["layout"].as_str(), slide.get("picture")), (Some("steps"), None));
    assert_eq!(slide["points"], json!(["a", "b", "c", "d"]));
}

/// A slide of the plan that names a picture the app cannot use (the file went, was planted, or is hostile) is drawn
/// as a plain slide of points: no error, no picture, nothing of the file in the page.
#[tokio::test(flavor = "multi_thread")]
async fn a_slide_whose_picture_cannot_be_used_is_drawn_as_a_slide_of_points() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let own = store(&folder, COVER);
    let (status, _) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": own})).await;
    assert_eq!(status, StatusCode::OK);
    // The file is replaced by a hostile drawing after it was stored: the check at load drops it.
    std::fs::write(folder.join(pictures::DIR).join("pic-1.svg"), HOSTILE).unwrap();
    let edit = edit_page_of(&library, &id).await;
    assert!(!edit.contains("__pwned") && !edit.contains("picture-slide-frame") && !edit.contains("<img src=\"data:image/svg"));
    let pool = library.state.pool().unwrap();
    let generation = generation_record(&pool, &id).await.unwrap();
    share::render_phone(Some(&pool), &library.root, &generation).await.unwrap();
    let phone = std::fs::read_to_string(folder.join(share::PHONE_PAGE)).unwrap();
    assert!(!phone.contains("__pwned") && !phone.contains("<img src=\"data:image/svg") && !phone.contains("picture-slide-frame"));
    // The saved deck page is only drawn again by the next save (it still shows the picture it was drawn with).
    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "changes": [{"field": "parts.0.slides.0.points.0", "span": "", "text": "Một khác"}]});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let page = page_of(&folder);
    assert!(!page.contains("__pwned") && !page.contains("<img src=\"data:image/svg") && page.contains("Một khác"));
    // The file is gone altogether: the slide still reads, as points. A save of a text change goes through.
    std::fs::remove_dir_all(folder.join(pictures::DIR)).unwrap();
    let edit = edit_page_of(&library, &id).await;
    assert!(edit.contains(r#"data-field="parts.0.slides.0.points.0""#) && !edit.contains("picture-slide"));
    let version = deck_edits::records_version(&folder).unwrap();
    let body = json!({"version": version, "changes": [{"field": "parts.0.slides.0.points.0", "span": "", "text": "Một khác"}]});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["picture"], "pic-1", "the plan keeps its id; the slide is a picture slide again when the file is back");
}

/// Point 6: history keeps ids only, and a picture file goes only when neither the plan nor a step of the history
/// names it (and it is not fresh: a picture just stored may be named by a slide a moment later).
#[tokio::test(flavor = "multi_thread")]
async fn a_picture_file_stays_while_the_plan_or_the_history_names_it() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let first = store(&folder, COVER);
    let second = store(&folder, IDEA);
    let fresh = store(&folder, COVER);
    // Only the first is old: an old picture that no slide names is pruned by the next save, so the second grows old
    // later, after a slide names it.
    grow_old(&folder, &first);
    let all = vec!["pic-1.json", "pic-1.svg", "pic-2.json", "pic-2.svg", "pic-3.json", "pic-3.svg"];
    assert_eq!(files(&folder), all);
    let (status, _) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": first})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": second})).await;
    assert_eq!(status, StatusCode::OK);
    // The plan names pic-2, the history names pic-1, and pic-3 is not named but fresh: all three stay.
    assert_eq!(files(&folder), all);
    let history: Value = serde_json::from_str(&std::fs::read_to_string(folder.join(deck_edits::HISTORY)).unwrap()).unwrap();
    let text = history.to_string();
    assert!(text.contains("pic-1") && !text.contains("data:") && !text.contains("<svg"), "the history keeps ids only");
    // Twenty more steps push the step that names pic-1 out of the history: the file goes, the others stay.
    for step in 0..deck_edits::HISTORY_STEPS {
        let kind = if step % 2 == 0 { "hide" } else { "show" };
        let (status, value) = op(&library, &id, &folder, json!({"type": kind, "slide": [0, 1]})).await;
        assert_eq!(status, StatusCode::OK, "{step}: {value}");
    }
    assert_eq!(files(&folder), vec!["pic-2.json", "pic-2.svg", "pic-3.json", "pic-3.svg"], "pic-1 is named by no step and no plan");
    assert_eq!(saved_plan(&folder)["parts"][0]["slides"][0]["picture"], "pic-2");
    // Undo still works for every step that is kept, and the picture of the plan is still drawn.
    assert!(page_of(&folder).contains(r#"<img src="data:image/svg+xml;base64,"#));
    let _ = fresh;
    // A cleared picture stays while a step can bring it back; an old one that nothing names goes with the next save.
    grow_old(&folder, &second);
    let (status, _) = op(&library, &id, &folder, json!({"type": "picture_clear", "slide": [0, 0]})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(files(&folder).contains(&"pic-2.svg".to_string()));
    for step in 0..deck_edits::HISTORY_STEPS {
        let kind = if step % 2 == 0 { "hide" } else { "show" };
        let (status, _) = op(&library, &id, &folder, json!({"type": kind, "slide": [0, 1]})).await;
        assert_eq!(status, StatusCode::OK);
    }
    assert_eq!(files(&folder), vec!["pic-3.json", "pic-3.svg"], "pic-2 is named by nothing now; pic-3 is still fresh");
}

/// A deck that never held a picture is saved, shared and drawn as before: no `picture` key, no folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_deck_without_pictures_gets_no_picture_key_and_no_folder() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let (status, _) = op(&library, &id, &folder, json!({"type": "duplicate", "slide": [0, 0]})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = op(&library, &id, &folder, json!({"type": "hide", "slide": [0, 0]})).await;
    assert_eq!(status, StatusCode::OK);
    let pool = library.state.pool().unwrap();
    let generation = generation_record(&pool, &id).await.unwrap();
    share::render_phone(Some(&pool), &library.root, &generation).await.unwrap();
    for name in ["lecture.json", "page.html", share::PHONE_PAGE, deck_edits::HISTORY] {
        let text = std::fs::read_to_string(folder.join(name)).unwrap();
        assert!(!text.contains("\"picture\"") && !text.contains("picture-slide") && !text.contains("picture-label"), "{name}");
    }
    assert!(!folder.join(pictures::DIR).exists());
}

/// Point 6: deleting the piece deletes its pictures with it.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_piece_deletes_its_pictures() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    let own = store(&folder, COVER);
    store(&folder, IDEA);
    let (status, _) = op(&library, &id, &folder, json!({"type": "picture_set", "slide": [0, 0], "picture": own})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(files(&folder).len(), 4);
    let response = delete_generation(State(library.state.clone()), RoutePath(id.clone())).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!folder.join(pictures::DIR).exists() && !folder.exists(), "the folder of the piece is gone");
}
