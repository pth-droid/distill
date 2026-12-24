//! "Open the original" (change `paper-profile`, T5) through the whole path: a PDF made at test time, the real engine with
//! its worker on and the fixture provider (no network, no real model), the real PDFium that draws the page in the child
//! process, and the route that gives the picture and the boxes of the passages.

#[path = "support/engine_process.rs"]
mod engine_process;
#[path = "support/pdf_maker.rs"]
mod pdf_maker;
#[path = "support/pdfium_for_tests.rs"]
mod pdfium_for_tests;

use engine_process::{Engine, Scratch};
use pdf_maker::{styled, PageSpec, Styled};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const BODY: &str = "Times-Roman";

fn lines(x: f32, top: f32, text: &[&str]) -> Vec<Styled> {
    text.iter().enumerate().map(|(index, line)| styled(x, top - 12.5 * index as f32, 10.0, BODY, line)).collect()
}

fn paragraph(x: f32, top: f32, word: &str) -> Vec<Styled> {
    let first = format!("The {word} sample was dried for two days in a dark room and then");
    lines(x, top, &[&first, "it was put into a closed glass vessel with a small amount of salt", "at the bottom, so that the water in the air stayed the same during", "the whole test."])
}

/// Three pages: two paragraphs, a paragraph that goes on over the page break, and a paragraph in two columns.
fn paper() -> Vec<u8> {
    let mut first = paragraph(60.0, 760.0, "amber");
    first.extend(paragraph(60.0, 500.0, "brown"));
    first.extend(lines(60.0, 100.0, &["The green sample was dried for two days in a dark room and then", "it was put into a closed glass vessel with a small amount of salt", "at the bottom, so that the water in the air stayed the same dur-"]));
    let mut second = lines(60.0, 760.0, &["ing the whole test."]);
    second.extend(paragraph(60.0, 600.0, "white"));
    let mut third = lines(50.0, 740.0, &["Coffee is one of the most popular drinks in", "the world, and it is also one of the goods", "that are traded most. The roasting of the", "beans changes how they look and how they", "taste, and it takes out the water that the"]);
    third.extend(lines(320.0, 740.0, &["fresh beans still hold. The heat also breaks", "down large molecules into smaller ones and", "makes new ones."]));
    pdf_maker::pdf(&[PageSpec::styled(first), PageSpec::styled(second), PageSpec::styled(third)])
}

async fn ends(engine: &Engine, id: &str) -> Value {
    let limit = Instant::now() + Duration::from_secs(90);
    loop {
        let (status, job) = engine.get(&format!("/api/jobs/{id}")).await;
        assert_eq!(status, 200, "{job}");
        if ["complete", "failed", "cancelled"].contains(&job["state"].as_str().unwrap_or_default()) {
            return job;
        }
        assert!(Instant::now() < limit, "the job did not end: {job}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The piece made from an upload, or from a file chosen in the app window: its id, and the folder of its job.
async fn piece(engine: &Engine, answer: (u16, Value)) -> (String, PathBuf, Value) {
    assert_eq!(answer.0, 201, "{}", answer.1);
    let id = answer.1["job"]["id"].as_str().unwrap().to_string();
    let done = ends(engine, &id).await;
    assert_eq!(done["state"], "complete", "{done}");
    (done["generation_id"].as_str().unwrap().to_string(), engine.library.join("jobs").join(&id), engine.source_of(&answer.1))
}

async fn chosen(engine: &mut Engine, path: &Path) -> (u16, Value) {
    let handle = format!("{:032x}", path.to_string_lossy().len() + 7);
    engine.drop_file(&handle, path);
    assert_eq!(engine.handle(&handle).await.0, 200);
    engine.post_json("/api/local-import", json!({"handle": handle})).await
}

fn id_of(source: &Value, words: &str) -> String {
    let found = source["snippets"].as_array().unwrap().iter().find(|snippet| snippet["text"].as_str().unwrap().contains(words));
    found.unwrap_or_else(|| panic!("no passage with {words:?}: {source}"))["id"].as_str().unwrap().to_string()
}

/// An answer without its picture, for the words of a failed test.
fn told(answer: &Value) -> Value {
    let mut answer = answer.clone();
    if let Some(object) = answer.as_object_mut() {
        object.remove("picture");
    }
    answer
}

/// A mark in points of an A4 page from its top left: left, top, right, bottom.
fn in_points(mark: &Value) -> [f64; 4] {
    let of = |key: &str| mark[key].as_f64().unwrap_or_else(|| panic!("{key} in {mark}"));
    let (left, top) = (of("left") * 595.0, of("top") * 842.0);
    [left, top, left + of("width") * 595.0, top + of("height") * 842.0]
}

fn near(found: [f64; 4], wanted: [f64; 4]) {
    assert!(found.iter().zip(wanted).all(|(found, wanted)| (found - wanted).abs() < 6.0), "{found:?} is not near {wanted:?}");
}

/// AC-P11: the page and the boxes of a passage in the middle of a page, over a page break and in two columns; the pages
/// before and after; the file that was uploaded is kept as it was.
#[tokio::test]
async fn the_original_shows_the_page_and_the_boxes_of_a_passage() {
    let scratch = Scratch::new("original");
    let engine = Engine::start_with(&scratch, false, Some(&pdfium_for_tests::dll()), true).await;
    let (id, folder, source) = piece(&engine, engine.upload("báo cáo.pdf", paper(), &[]).await).await;
    assert_eq!(std::fs::read(folder.join("original.pdf")).unwrap(), paper(), "the copy is the file");

    let open = |words: &str, page: &str| {
        let path = format!("/api/generations/{id}/original?ids={}{page}", id_of(&source, words));
        let engine = &engine;
        async move {
            let (status, answer) = engine.get(&path).await;
            assert_eq!((status, answer["state"].as_str()), (200, Some("ready")), "{}", told(&answer));
            answer
        }
    };
    let middle = open("The brown sample", "").await;
    assert_eq!((&middle["page"], &middle["pages"], &middle["marked"], &middle["name"]), (&json!(1), &json!(3), &json!([1]), &json!("báo cáo.pdf")));
    assert!(middle["picture"].as_str().unwrap().starts_with("data:image/jpeg;base64,/9j/"), "a JPEG picture");
    assert_eq!(middle["width"].as_f64(), Some(1240.0));
    let marks = middle["marks"].as_array().unwrap();
    assert_eq!(marks.len(), 1, "{marks:?}");
    let [left, top, right, bottom] = in_points(&marks[0]);
    assert!((left - 60.0).abs() < 6.0 && (top - 334.0).abs() < 6.0 && right > 280.0 && right < 400.0 && (bottom - 382.0).abs() < 6.0, "{marks:?}");
    assert!(middle["passages"][0]["text"].as_str().unwrap().starts_with("The brown sample"));

    let across = open("The green sample", "").await;
    assert_eq!((&across["page"], &across["marked"]), (&json!(1), &json!([1, 2])));
    assert!(in_points(&across["marks"][0])[1] > 730.0, "at the foot of the page: {}", across["marks"]);
    let next = open("The green sample", "&page=2").await;
    assert_eq!((&next["page"], next["marks"].as_array().unwrap().len()), (&json!(2), 1));
    let [left, top, right, bottom] = in_points(&next["marks"][0]);
    assert!(right < 160.0, "one short line");
    near([left, top, 0.0, bottom], [60.0, 74.0, 0.0, 85.0]);
    let beyond = open("The green sample", "&page=3").await;
    assert_eq!((&beyond["page"], &beyond["marks"]), (&json!(3), &json!([])), "a page without the passage has no mark");

    let columns = open("Coffee is one", "").await;
    let marks: Vec<[f64; 4]> = columns["marks"].as_array().unwrap().iter().map(in_points).collect();
    assert_eq!((columns["page"].as_u64(), marks.len()), (Some(3), 2), "{marks:?}");
    assert!(marks[0][2] < 310.0 && marks[1][0] > 310.0, "one box for each column: {marks:?}");
}

/// A page that the file shows turned, and one that shows a part of its sheet only: the mark is on the words all the same.
#[tokio::test]
async fn the_mark_is_on_the_words_of_a_turned_and_of_a_cut_page() {
    let scratch = Scratch::new("turned");
    let engine = Engine::start_with(&scratch, false, Some(&pdfium_for_tests::dll()), true).await;
    let up: Vec<Styled> = paragraph(0.0, 0.0, "amber").into_iter().map(|line| Styled { up: true, x: 200.0 - line.y, y: 100.0, ..line }).collect();
    let both: Vec<Styled> = paragraph(0.0, 0.0, "coral").into_iter().map(|line| Styled { up: true, x: 450.0 - line.y, y: 320.0, ..line }).collect();
    let mut doc = pdf_maker::document(&[PageSpec::styled(up), PageSpec::styled(paragraph(110.0, 500.0, "brown")), PageSpec::styled(both), PageSpec::styled(paragraph(230.0, 780.0, "dusty"))]);
    pdf_maker::show_as(&mut doc, 0, [0, 0, 595, 842], 90);
    pdf_maker::show_as(&mut doc, 1, [100, 200, 500, 800], 0);
    pdf_maker::show_as(&mut doc, 2, [150, 300, 560, 800], 90);
    pdf_maker::show_as(&mut doc, 3, [220, 400, 595, 842], 0);
    let (id, _, source) = piece(&engine, engine.upload("turned.pdf", pdf_maker::bytes_of(doc), &[]).await).await;
    let mark = |words: &str| {
        let path = format!("/api/generations/{id}/original?ids={}", id_of(&source, words));
        let engine = &engine;
        async move {
            let (_, answer) = engine.get(&path).await;
            assert_eq!((answer["state"].as_str(), answer["marks"].as_array().map(Vec::len)), (Some("ready"), Some(1)), "{}", told(&answer));
            let of = |key: &str| answer["marks"][0][key].as_f64().unwrap();
            (of("left"), of("top"), answer["width"].as_f64().unwrap() / answer["height"].as_f64().unwrap())
        }
    };
    // Turned: the sheet is 842 wide and 595 high; the first line starts 100 from the left and 200 from the top.
    let (left, top, shape) = mark("The amber sample").await;
    assert!((shape - 842.0 / 595.0).abs() < 0.01, "{shape}");
    assert!((left - 100.0 / 842.0).abs() < 0.01 && (top - 192.0 / 595.0).abs() < 0.02, "{left} {top}");
    // Cut: what is seen starts at 100 from the left and at 800 from the foot, and is 400 wide and 600 high.
    let (left, top, shape) = mark("The brown sample").await;
    assert!((shape - 400.0 / 600.0).abs() < 0.01, "{shape}");
    assert!((left - 8.0 / 400.0).abs() < 0.02 && (top - 292.0 / 600.0).abs() < 0.02, "{left} {top}");
    // Cut and turned: 500 wide and 410 high; the first line starts 20 from the left and 300 from the top, less its height.
    let (left, top, shape) = mark("The coral sample").await;
    assert!((shape - 500.0 / 410.0).abs() < 0.01, "{shape}");
    assert!((left - 18.0 / 500.0).abs() < 0.01 && (top - 290.5 / 410.0).abs() < 0.01, "{left} {top}");
    // Cut from the left and the foot, with text past the width of what is shown.
    let (left, top, _) = mark("The dusty sample").await;
    assert!((left - 8.0 / 375.0).abs() < 0.01 && (top - 52.5 / 442.0).abs() < 0.01, "{left} {top}");
}

/// Private file: nothing that comes from outside names a file, and what is not of this piece gives nothing.
#[tokio::test]
async fn nothing_from_outside_reaches_another_file() {
    let scratch = Scratch::new("outside");
    let engine = Engine::start_with(&scratch, false, Some(&pdfium_for_tests::dll()), true).await;
    let (id, folder, source) = piece(&engine, engine.upload("paper.pdf", paper(), &[]).await).await;
    let passage = id_of(&source, "The brown sample");
    let job = folder.file_name().unwrap().to_str().unwrap().to_string();
    for other in ["..", "%2e%2e", "..%2f..%2fjobs", "0".repeat(32).as_str(), &job, "C:%5Cfile"] {
        let (status, answer) = engine.get(&format!("/api/generations/{other}/original?ids={passage}")).await;
        assert!(status == 404 && answer.get("picture").is_none(), "{other}: {status} {}", told(&answer));
    }
    let many = vec!["s000001"; 401].join(",");
    for ids in ["", "..", "../source.json", "s1;x", "S000001", "%00", many.as_str()] {
        let (status, answer) = engine.get(&format!("/api/generations/{id}/original?ids={ids}")).await;
        assert_eq!(status, 422, "{ids}: {}", told(&answer));
    }
    assert_eq!(engine.get(&format!("/api/generations/{id}/original")).await.0, 422);
    assert_eq!(engine.get(&format!("/api/generations/{id}/original?ids=s999999")).await.0, 404, "a passage of another piece");
    for page in ["0", "4", "-1", "1.5", "99999999999999999999", "..", "", "65537"] {
        let (status, answer) = engine.get(&format!("/api/generations/{id}/original?ids={passage}&page={page}")).await;
        assert!(status == 422 && answer.get("picture").is_none(), "{page}: {status} {}", told(&answer));
    }
    let client = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{}/api/generations/{id}/original?ids={passage}", engine.port);
    let status = |header: &'static str, value: &'static str| {
        let request = client.get(&url).header(header, value);
        async move { request.send().await.unwrap().status().as_u16() }
    };
    assert_eq!(status("host", "distill.example").await, 403);
    assert_eq!(status("origin", "https://distill.example").await, 403);
    assert!(!std::fs::read_dir(&folder).unwrap().flatten().any(|entry| entry.file_name().to_string_lossy().contains("writing")), "no picture is left");
}

/// AC-P12, and the copy goes with the piece: a file chosen in the app window is only read; when the copy and the file are
/// gone the answer says so and still has the passage; a deleted piece leaves nothing.
#[tokio::test]
async fn a_piece_without_its_original_still_has_its_passage_and_a_deleted_one_leaves_no_copy() {
    let scratch = Scratch::new("gone");
    let mut engine = Engine::start_with(&scratch, true, Some(&pdfium_for_tests::dll()), true).await;
    let file = scratch.file("paper.pdf", &paper());
    let before = std::fs::metadata(&file).unwrap().modified().unwrap();
    let answer = chosen(&mut engine, &file).await;
    let (id, folder, source) = piece(&engine, answer).await;
    let path = format!("/api/generations/{id}/original?ids={}", id_of(&source, "The brown sample"));
    assert_eq!(engine.get(&path).await.1["state"], "ready");
    assert_eq!(std::fs::read(&file).unwrap(), paper(), "the file of the owner is as it was");
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), before);

    // The copy does not need the file; without the copy the file itself is shown while it is as it was.
    std::fs::rename(&file, scratch.path("files").join("moved.pdf")).unwrap();
    assert_eq!(engine.get(&path).await.1["state"], "ready");
    std::fs::remove_file(folder.join("original.pdf")).unwrap();
    let (status, answer) = engine.get(&path).await;
    assert_eq!((status, answer["state"].as_str(), answer.get("picture").is_none()), (200, Some("gone"), true), "{}", told(&answer));
    assert!(answer["passages"][0]["text"].as_str().unwrap().starts_with("The brown sample"));
    assert_eq!(answer["passages"][0]["place"], "page 1");
    assert!(!answer.to_string().contains("files"), "the place of the file is not told: {answer}");
    std::fs::write(&file, b"%PDF-1.5 another file").unwrap();
    assert_eq!(engine.get(&path).await.1["state"], "changed");
    std::fs::remove_file(folder.join("original.json")).unwrap();
    assert_eq!(engine.get(&path).await.1["state"], "not_kept", "a piece made before");

    let url = format!("http://127.0.0.1:{}/api/generations/", engine.port);
    let (second, folder, _) = piece(&engine, engine.upload("again.pdf", paper(), &[]).await).await;
    assert!(folder.join("original.pdf").is_file());
    // The copy moves with the library.
    let library = scratch.path("moved library");
    let (status, answer) = engine.put_json("/api/library/location", json!({"path": library})).await;
    assert_eq!(status, 200, "{answer}");
    let folder = library.join("jobs").join(folder.file_name().unwrap());
    assert_eq!(std::fs::read(folder.join("original.pdf")).unwrap(), paper());
    let deleted = reqwest::Client::new().delete(format!("{url}{second}")).header("x-distill", &engine.token).send().await.unwrap();
    assert_eq!(deleted.status().as_u16(), 200);
    assert!(!folder.exists(), "the folder of the piece is gone with the copy");
}

/// A stopped job leaves no copy; the other kinds of document keep nothing.
#[tokio::test]
async fn a_cancelled_job_leaves_no_copy_and_other_documents_keep_nothing() {
    let scratch = Scratch::new("stopped");
    let engine = Engine::start(&scratch, false, Some(&pdfium_for_tests::dll())).await;
    let (status, answer) = engine.upload("paper.pdf", paper(), &[]).await;
    assert_eq!(status, 201, "{answer}");
    let id = answer["job"]["id"].as_str().unwrap();
    let folder = engine.library.join("jobs").join(id);
    assert!(folder.join("original.pdf").is_file());
    assert_eq!(engine.post_json(&format!("/api/jobs/{id}/cancel"), json!({})).await.0, 200);
    assert!(!folder.join("original.pdf").exists() && !folder.join("original.json").exists(), "no copy is left");
    let (status, answer) = engine.upload("notes.md", b"# One\n\nWords.\n\n# Two\n\nMore words.\n".to_vec(), &[]).await;
    assert_eq!(status, 201, "{answer}");
    let folder = engine.library.join("jobs").join(answer["job"]["id"].as_str().unwrap());
    assert!(folder.join("source.json").is_file() && !folder.join("original.pdf").exists() && !folder.join("original.json").exists());
}

/// Not a check of its own: for a real paper, what the panel gets for five passages (`DISTILL_TEST_PAPER` is the file,
/// `DISTILL_TEST_OUT` a folder outside the repository), so that a person can look at the marks. The paper is only read.
#[tokio::test]
#[ignore = "needs a real paper"]
async fn five_passages_of_a_real_paper_are_drawn() {
    let (paper, out) = (PathBuf::from(std::env::var("DISTILL_TEST_PAPER").unwrap()), PathBuf::from(std::env::var("DISTILL_TEST_OUT").unwrap()));
    std::fs::create_dir_all(&out).unwrap();
    let scratch = Scratch::new("real");
    let engine = Engine::start_with(&scratch, true, Some(&pdfium_for_tests::dll()), true).await;
    let (id, _, source) = piece(&engine, engine.upload("paper.pdf", std::fs::read(&paper).unwrap(), &[]).await).await;
    let record = &source["metadata"]["document_sections"];
    let places = record["places"].as_object().unwrap();
    println!("passages {}, places {} bytes, whole record {} bytes, source {} bytes", places.len(), record["places"].to_string().len(), record.to_string().len(), source.to_string().len());
    let pages = |place: &Value| place.as_array().unwrap().iter().map(|entry| entry[0].as_u64().unwrap()).collect::<Vec<_>>();
    let long = |id: &str| source["snippets"].as_array().unwrap().iter().any(|item| item["id"] == id && item["text"].as_str().unwrap().len() > 300);
    let find = |from: usize, wanted: &dyn Fn(&str, &Value) -> bool| places.iter().skip(places.len() * from / 100).find(|(id, place)| wanted(id, place)).map(|(id, _)| id.clone());
    let one = |id: &str, place: &Value| long(id) && place.as_array().unwrap().len() == 1;
    let over_a_break = |_: &str, place: &Value| pages(place).windows(2).any(|two| two[0] != two[1]);
    let in_two_columns = |_: &str, place: &Value| pages(place).windows(2).any(|two| two[0] == two[1]);
    let chosen: Vec<String> = [find(20, &one), find(10, &over_a_break), find(15, &in_two_columns), find(45, &one), find(65, &one), find(30, &one), find(75, &one)].into_iter().flatten().take(5).collect();
    for (index, passage) in chosen.iter().enumerate() {
        for page in pages(&places[passage]).into_iter().collect::<std::collections::BTreeSet<_>>() {
            let (status, answer) = engine.get(&format!("/api/generations/{id}/original?ids={passage}&page={page}")).await;
            assert_eq!((status, answer["state"].as_str()), (200, Some("ready")));
            std::fs::write(out.join(format!("{}-{passage}-page-{page}.json", index + 1)), answer.to_string()).unwrap();
        }
    }
}

/// AC-P12: what leaves the library has the place as text, and neither the script of the button nor the file.
#[tokio::test]
async fn an_exported_page_has_no_button_and_no_file() {
    let scratch = Scratch::new("export");
    let engine = Engine::start_with(&scratch, false, Some(&pdfium_for_tests::dll()), true).await;
    let (id, folder, _) = piece(&engine, engine.upload("paper.pdf", paper(), &[]).await).await;
    let page = |path: &str| {
        let path = format!("/api/generations/{id}/{path}");
        let engine = &engine;
        async move { engine.get(&path).await.1.as_str().unwrap().to_string() }
    };
    let reading = page("page/reading").await;
    assert!(reading.contains("distill-original"), "the app's reader has the script");
    for path in ["page", "export"] {
        let text = page(path).await;
        assert!(text.contains("page 1") || text.contains("trang 1") || text.contains("\"places\""), "{path}: the places are there");
        assert!(!text.contains("distill-original") && !text.contains("original.pdf") && !text.contains("JVBERi0"), "{path}");
    }
    assert!(!std::fs::read_to_string(folder.join("source.json")).unwrap().contains("original.pdf"));
}
