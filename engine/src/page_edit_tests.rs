//! The page editor (change `editor-finishing`, M2) through its routes, on a fresh temporary library.

use super::*;
use crate::page_edits;

const SPEC: &str = include_str!("../../tests_app/fixtures/spec-pages.json");

/// The coffee piece of the browser specs with its figures, a second view, nested ideas and review notes.
struct Piece {
    source: Value,
    knowledge: Value,
    presentation: Value,
    figures: Value,
}

fn piece() -> Piece {
    let spec: Value = serde_json::from_str(SPEC).unwrap();
    let figures = &spec["figures"];
    let mut knowledge = figures["knowledge"].clone();
    unit(&mut knowledge, "heat")["child_ids"] = json!(["charge", "drying"]);
    unit(&mut knowledge, "charge")["caveats"] = json!(["Một ghi chú thường.", "Source review: chỉ có một ví dụ."]);
    knowledge["limitations"] = json!(["charge: chỉ có một ví dụ.", "Một giới hạn thường."]);
    let mut presentation = figures["presentation"].clone();
    presentation["visuals"].as_array_mut().unwrap().push(json!({"id": "steps", "type": "process", "title": "Các bước rang",
        "reader_question": "Rang theo thứ tự nào?", "rationale": "Steps", "node_ids": ["charge", "drying"], "relationship_ids": [], "section_ids": []}));
    Piece { source: figures["source"].clone(), knowledge, presentation, figures: figures["plans"]["roast"].clone() }
}

fn unit<'a>(knowledge: &'a mut Value, id: &str) -> &'a mut Value {
    knowledge["units"].as_array_mut().unwrap().iter_mut().find(|unit| unit["id"] == id).unwrap()
}

/// The piece in the library, with its records and its page as the pipeline leaves them.
async fn saved(library: &Library, piece: &Piece) -> (String, PathBuf) {
    let pool = library.state.pool().unwrap();
    let job = create_job_row(&pool, &json!({"kind": "import", "preferences": Value::Object(default_settings())}), "complete").await.unwrap();
    let folder = library.root.join("jobs").join(&job);
    std::fs::create_dir_all(&folder).unwrap();
    for (name, value) in [("source.json", &piece.source), ("knowledge.json", &piece.knowledge), ("presentation.json", &piece.presentation), ("figures.json", &piece.figures)] {
        pipeline::write_json(&folder.join(name), value).unwrap();
    }
    renderer::render_page(&piece.source, &piece.knowledge, &piece.presentation, &folder.join("page.html"), Some(&piece.figures)).unwrap();
    let id = random_hex(16);
    sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&id).bind(&job).bind("fixture").bind("Rang cà phê").bind("Tóm tắt").bind("vi").bind("codex").bind("")
        .bind(format!("jobs/{job}/page.html")).bind(json!({"output_format": "page"}).to_string()).bind(utcnow())
        .execute(&pool).await.unwrap();
    (id, folder)
}

fn read(folder: &Path, name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join(name)).unwrap()).unwrap()
}

async fn page(library: &Library, id: &str) -> String {
    let (status, body) = body_of(generation_page(State(library.state.clone()), RoutePath(id.into())).await.into_response()).await;
    assert_eq!(status, StatusCode::OK);
    body.as_str().unwrap().to_string()
}

async fn export(library: &Library, id: &str) -> String {
    let (status, body) = body_of(generation_export(State(library.state.clone()), RoutePath(id.into())).await.into_response()).await;
    assert_eq!(status, StatusCode::OK);
    body.as_str().unwrap().to_string()
}

async fn put_edits(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(page_edit_routes::page_save(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

async fn take_step(library: &Library, id: &str, folder: &Path, step: &str) -> (StatusCode, Value) {
    let body = json!({"version": page_edits::records_version(folder).unwrap(), "step": step});
    body_of(page_edit_routes::page_step(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

/// Saves on the records as they are now.
async fn edit(library: &Library, id: &str, folder: &Path, body: Value) -> (StatusCode, Value) {
    let mut body = body;
    body["version"] = json!(page_edits::records_version(folder).unwrap());
    put_edits(library, id, body).await
}

fn text(field: &str, text: &str) -> Value {
    json!({"field": field, "text": text})
}

fn assert_valid(folder: &Path) {
    let (source, knowledge, presentation, _) = note_labels::page_records(folder).unwrap();
    models::validate_bundle(&source, &knowledge, &presentation).unwrap();
}

/// AC-P2, AC-P5: each kind of text goes to its place, the page and the export show it, the source record keeps its own
/// title, and undo and redo give back the exact bytes.
#[tokio::test(flavor = "multi_thread")]
async fn every_kind_of_text_is_saved_shown_undone_and_redone() {
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    let files = ["source.json", "knowledge.json", "presentation.json", "page.html"];
    let bytes = |folder: &Path| files.map(|name| std::fs::read(folder.join(name)).unwrap());
    let before = bytes(&folder);
    let changes = [
        ("title", "Tên trang mới"), ("main_question", "Câu hỏi mới?"), ("main_conclusion", "Kết luận mới."),
        ("limitations.1", "Giới hạn mới."), ("idea.heat.title", "Ý mới"), ("idea.heat.summary", "Tóm tắt mới."),
        ("idea.heat.explanation", "Đoạn một.\n\nĐoạn   hai."), ("idea.charge.caveat.0", "Ghi chú mới."), ("view.steps.title", "Góc nhìn mới"),
    ];
    let body = json!({"changes": changes.iter().map(|(field, value)| text(field, value)).collect::<Vec<_>>()});
    let (status, value) = edit(&library, &id, &folder, body).await;
    assert_eq!((status, value), (StatusCode::OK, json!({"saved": 9})));
    let after = bytes(&folder);
    assert_eq!(before[0], after[0], "the source record is not written");
    assert_eq!(read(&folder, "presentation.json")["page_edits"], json!({"title": "Tên trang mới"}));
    assert_eq!(unit(&mut read(&folder, "knowledge.json"), "heat")["explanation"], "Đoạn một.\n\nĐoạn hai.");
    assert_valid(&folder);
    for html in [page(&library, &id).await, export(&library, &id).await] {
        for new in ["<h1>Tên trang mới</h1>", "<title>Tên trang mới · Distill</title>", "Câu hỏi mới?", "Kết luận mới.", "Giới hạn mới.", "Ý mới", "Tóm tắt mới.", "Đoạn hai.", "Ghi chú mới.", "Góc nhìn mới"] {
            assert!(html.contains(new), "{new}");
        }
        for old in ["Ba đường truyền nhiệt", "Một ghi chú thường.", "Một giới hạn thường.", "Các bước rang", "page_edits"] {
            assert!(!html.contains(old), "{old}");
        }
    }

    assert_eq!(take_step(&library, &id, &folder, "undo").await.0, StatusCode::OK);
    assert_eq!(bytes(&folder), before, "undo gives back the page as it was, byte for byte");
    assert_eq!(take_step(&library, &id, &folder, "redo").await.0, StatusCode::OK);
    assert_eq!(bytes(&folder), after);
    let (status, value) = take_step(&library, &id, &folder, "redo").await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("There is nothing to redo.")));
}

/// AC-P2: empty and over-long texts, and places that hold the source's own words, are refused and change nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_that_cannot_be_saved_changes_nothing() {
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    let before = page_edits::records_version(&folder).unwrap();
    let long = "x".repeat(181);
    for (field, value, message) in [
        ("idea.heat.title", " \n ", "A page text is empty. Type it again, or press Esc in it to put the old text back."),
        ("title", "", "A page text is empty. Type it again, or press Esc in it to put the old text back."),
        ("idea.heat.title", long.as_str(), "A page text is too long: its place holds at most 180 characters."),
        ("idea.heat.evidence.0.quote", "x", "This text cannot be edited."),
        ("idea.heat.id", "x", "This text cannot be edited."),
        ("idea.nobody.title", "x", "This text cannot be edited."),
        ("limitations.9", "x", "This text cannot be edited."),
        ("source.snippets.0.text", "x", "This text cannot be edited."),
    ] {
        let (status, body) = edit(&library, &id, &folder, json!({"changes": [text("main_question", "Đổi"), text(field, value)]})).await;
        assert_eq!((status, body["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(message)), "{field}");
    }
    assert_eq!(page_edits::records_version(&folder).unwrap(), before);
    assert!(!folder.join("edit-history.json").exists());
}

/// AC-P5: a page that changed elsewhere saves nothing and says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_save_on_an_older_page_changes_nothing() {
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    let old = page_edits::records_version(&folder).unwrap();
    assert_eq!(edit(&library, &id, &folder, json!({"changes": [text("title", "Cửa sổ kia")]})).await.0, StatusCode::OK);
    let saved = page(&library, &id).await;
    let (status, value) = put_edits(&library, &id, json!({"version": old, "changes": [text("title", "Cửa sổ này")]})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("This page changed in another window. Cancel, then edit it again.")));
    assert_eq!(page(&library, &id).await, saved);
}

/// AC-P5: twenty saved edits can be undone, and an edit made after that drops the steps ahead.
#[tokio::test(flavor = "multi_thread")]
async fn the_history_holds_twenty_edits() {
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    for number in 1..=22 {
        assert_eq!(edit(&library, &id, &folder, json!({"changes": [text("title", &format!("Tên {number}"))]})).await.0, StatusCode::OK);
    }
    for _ in 0..20 {
        assert_eq!(take_step(&library, &id, &folder, "undo").await.0, StatusCode::OK);
    }
    assert_eq!(read(&folder, "presentation.json")["page_edits"]["title"], "Tên 2");
    assert_eq!(take_step(&library, &id, &folder, "undo").await.1["detail"], "There is nothing to undo.");
    assert_eq!(edit(&library, &id, &folder, json!({"changes": [text("title", "Tên khác")]})).await.0, StatusCode::OK);
    assert_eq!(take_step(&library, &id, &folder, "redo").await.1["detail"], "There is nothing to redo.");
}

/// AC-P5: nobody's edit leaves a mark. The source's own title typed back takes the override out, a save that changes
/// nothing writes nothing, and a page nobody edited is served as it was saved.
#[tokio::test(flavor = "multi_thread")]
async fn an_unedited_page_keeps_its_bytes_and_its_records_hold_no_mark() {
    let library = library().await;
    let mut plain = piece();
    plain.knowledge["limitations"] = json!(["Một giới hạn thường."]);
    unit(&mut plain.knowledge, "charge")["caveats"] = json!([]);
    let (id, folder) = saved(&library, &plain).await;
    let on_disk = std::fs::read_to_string(folder.join("page.html")).unwrap();
    assert_eq!(page(&library, &id).await, on_disk);
    assert_eq!(export(&library, &id).await, on_disk);
    assert!(!on_disk.contains("startEditing") && !on_disk.contains("distill-page"));
    let title = plain.source["title"].as_str().unwrap();
    let (status, value) = edit(&library, &id, &folder, json!({"changes": [text("title", title), text("idea.heat.title", "Ba đường  truyền nhiệt")]})).await;
    assert_eq!((status, value), (StatusCode::OK, json!({"saved": 0})));
    assert!(!folder.join("edit-history.json").exists());
    edit(&library, &id, &folder, json!({"changes": [text("title", "Khác")]})).await;
    edit(&library, &id, &folder, json!({"changes": [text("title", title)]})).await;
    assert_eq!(read(&folder, "presentation.json"), plain.presentation);
    assert_eq!(page(&library, &id).await, on_disk);
}

/// A chart draws numbers its ideas state, and the page leaves out a chart whose ideas no longer state them. An edit
/// that would make a chart disappear is refused instead.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_that_would_drop_a_chart_is_refused() {
    let library = library().await;
    let mut piece = piece();
    unit(&mut piece.knowledge, "heat")["summary"] = json!("Bắc đạt 24 kg, Nam 16,5 kg, Đông 8 kg.");
    piece.figures["figures"] = json!([chart_of("heat")]);
    let (id, folder) = saved(&library, &piece).await;
    let chart = r#"data-figure-type="chart""#;
    assert!(page(&library, &id).await.contains(chart));
    let (status, value) = edit(&library, &id, &folder, json!({"changes": [text("idea.heat.summary", "Bắc dẫn đầu.")]})).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("A chart on this page uses a number from this text. Put the number back.")));
    assert_eq!(read(&folder, "knowledge.json"), piece.knowledge);
    let (status, _) = edit(&library, &id, &folder, json!({"changes": [text("idea.heat.summary", "Bắc dẫn đầu với 24 kg, Nam 16,5 kg, Đông 8 kg.")]})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page(&library, &id).await.contains(chart));
}

/// The first chart of the browser specs, with its values stated by one idea.
fn chart_of(idea: &str) -> Value {
    let spec: Value = serde_json::from_str(SPEC).unwrap();
    serde_json::from_str(&spec["data_charts"]["plans"]["ranked_bar"].to_string().replace("chart-measures", idea)).unwrap()
}

/// The edit page carries the version, every note in its place and the editing script; a deck and a page without its
/// records are refused with words.
#[tokio::test(flavor = "multi_thread")]
async fn the_edit_page_is_drawn_from_the_records_and_refused_without_them() {
    let library = library().await;
    let mut noted = piece();
    noted.knowledge["limitations"] = json!(["s000999", "Một giới hạn thường."]);
    let (id, folder) = saved(&library, &noted).await;
    let open = |id: String| {
        let state = library.state.clone();
        async move { body_of(page_edit_routes::page_edit(State(state), RoutePath(id)).await).await }
    };
    let (status, body) = open(id.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let html = body.as_str().unwrap();
    assert!(html.contains("startEditing();") && html.contains(&page_edits::records_version(&folder).unwrap()));
    // The note that is only an id shows nothing, and the note after it keeps its number.
    assert!(html.contains(r#""limitations": ["", "Một giới hạn thường."]"#));
    std::fs::remove_file(folder.join("presentation.json")).unwrap();
    let (status, body) = open(id).await;
    assert_eq!((status, body["detail"].as_str()), (StatusCode::GONE, Some("The records of this page cannot be read again, so it cannot be edited.")));
    let slides = deck(&library, None, "lecture").await;
    let (status, body) = open(slides).await;
    assert_eq!((status, body["detail"].as_str()), (StatusCode::CONFLICT, Some("Only an interactive page can be edited here.")));
}

/// The reader's own copy differs from the saved page only by the script that keeps the reading place.
#[tokio::test(flavor = "multi_thread")]
async fn the_reader_gets_the_saved_page_with_the_reading_place() {
    let library = library().await;
    let (id, _) = saved(&library, &piece()).await;
    let (status, body) = body_of(page_edit_routes::page_reading(State(library.state.clone()), RoutePath(id.clone())).await).await;
    assert_eq!(status, StatusCode::OK);
    let reading = body.as_str().unwrap();
    let start = reading.rfind("<script>").unwrap();
    let end = start + reading[start..].find("</script>").unwrap() + "</script>".len();
    assert!(reading[start..end].contains("distill-page-place"));
    assert_eq!(format!("{}{}", &reading[..start], &reading[end..]), page(&library, &id).await);
}
