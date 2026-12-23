//! The page editor (change `editor-finishing`, M2) through its routes, on a fresh temporary library.

use super::*;
use crate::page_edits;

const SPEC: &str = include_str!("../../tests_app/fixtures/spec-pages.json");

/// The coffee piece of the browser specs with its figures, a second view, nested ideas and review notes.
pub(super) struct Piece {
    source: Value,
    pub(super) knowledge: Value,
    presentation: Value,
    pub(super) figures: Value,
}

pub(super) fn piece() -> Piece {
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
pub(super) async fn saved(library: &Library, piece: &Piece) -> (String, PathBuf) {
    let pool = library.state.pool().unwrap();
    let job = create_job_row(&pool, &json!({"kind": "import", "preferences": Value::Object(default_settings())}), "complete").await.unwrap();
    let folder = library.root.join("jobs").join(&job);
    std::fs::create_dir_all(&folder).unwrap();
    let mut source = piece.source.clone();
    source["content_hash"] = json!(models::content_hash(source["snippets"].as_array().unwrap()));
    for (name, value) in [("source.json", &source), ("knowledge.json", &piece.knowledge), ("presentation.json", &piece.presentation), ("figures.json", &piece.figures)] {
        pipeline::write_json(&folder.join(name), value).unwrap();
    }
    renderer::render_page(&source, &piece.knowledge, &piece.presentation, &folder.join("page.html"), Some(&piece.figures)).unwrap();
    let id = random_hex(16);
    sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&id).bind(&job).bind("fixture").bind("Rang cà phê").bind("Tóm tắt").bind("vi").bind("codex").bind("")
        .bind(format!("jobs/{job}/page.html")).bind(json!({"output_format": "page", "title": "Rang cà phê"}).to_string()).bind(utcnow())
        .execute(&pool).await.unwrap();
    (id, folder)
}

fn read(folder: &Path, name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join(name)).unwrap()).unwrap()
}

pub(super) async fn page(library: &Library, id: &str) -> String {
    let (status, body) = body_of(generation_page(State(library.state.clone()), RoutePath(id.into())).await.into_response()).await;
    assert_eq!(status, StatusCode::OK);
    body.as_str().unwrap().to_string()
}

pub(super) async fn export(library: &Library, id: &str) -> String {
    let (status, body) = body_of(generation_export(State(library.state.clone()), RoutePath(id.into())).await.into_response()).await;
    assert_eq!(status, StatusCode::OK);
    body.as_str().unwrap().to_string()
}

async fn put_edits(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(page_edit_routes::page_save(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

pub(super) async fn take_step(library: &Library, id: &str, folder: &Path, step: &str) -> (StatusCode, Value) {
    let body = json!({"version": page_edits::records_version(folder).unwrap(), "step": step});
    body_of(page_edit_routes::page_step(State(library.state.clone()), RoutePath(id.into()), Json(body)).await).await
}

/// Saves on the records as they are now.
pub(super) async fn edit(library: &Library, id: &str, folder: &Path, body: Value) -> (StatusCode, Value) {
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

/// The page's row in the library, whole.
async fn library_row(library: &Library, id: &str) -> Value {
    let (_, body) = body_of(crate::library(State(library.state.clone()), Query(BTreeMap::new())).await.into_response()).await;
    body["generations"].as_array().unwrap().iter().find(|row| row["id"] == id).unwrap().clone()
}

/// How many pages a search in the library finds.
async fn found(library: &Library, words: &str) -> usize {
    let query = Query(BTreeMap::from([("q".to_string(), words.to_string())]));
    let (_, body) = body_of(crate::library(State(library.state.clone()), query).await.into_response()).await;
    body["generations"].as_array().unwrap().len()
}

/// F-M2-2: the library names a page by its own title after a save, undo and redo, and by the source's title again once
/// the page's title is cleared. Nothing else in the row changes, and an edit of another text leaves it alone.
#[tokio::test(flavor = "multi_thread")]
async fn the_library_follows_the_title_of_the_page() {
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    let before = library_row(&library, &id).await;
    let named = |title: &str| {
        let mut row = before.clone();
        row["title"] = json!(title);
        row
    };
    assert_eq!(edit(&library, &id, &folder, json!({"changes": [text("main_question", "Câu hỏi mới?")]})).await.0, StatusCode::OK);
    assert_eq!(library_row(&library, &id).await, before);

    assert_eq!(edit(&library, &id, &folder, json!({"changes": [text("title", "Tên trang mới")]})).await.0, StatusCode::OK);
    assert_eq!(library_row(&library, &id).await, named("Tên trang mới"));
    assert_eq!((found(&library, "Tên trang").await, found(&library, "Rang cà").await), (1, 0));
    assert_eq!(take_step(&library, &id, &folder, "undo").await.0, StatusCode::OK);
    assert_eq!(library_row(&library, &id).await, before);
    assert_eq!(take_step(&library, &id, &folder, "redo").await.0, StatusCode::OK);
    assert_eq!(library_row(&library, &id).await, named("Tên trang mới"));

    let own = read(&folder, "source.json")["title"].as_str().unwrap().to_string();
    assert_eq!(edit(&library, &id, &folder, json!({"changes": [text("title", &own)]})).await.0, StatusCode::OK);
    assert!(read(&folder, "presentation.json").get("page_edits").is_none());
    assert_eq!(library_row(&library, &id).await, before);

    // A row whose metadata holds no title gets the one of the source record.
    sqlx::query("UPDATE generations SET metadata='{}' WHERE id=?").bind(&id).execute(&library.state.pool().unwrap()).await.unwrap();
    for title in ["Tên trang mới", &own] {
        assert_eq!(edit(&library, &id, &folder, json!({"changes": [text("title", title)]})).await.0, StatusCode::OK);
        assert_eq!(library_row(&library, &id).await["title"], title);
    }
}

/// F-M2-2: when the library cannot take the title, the files go back to what they were, the history included.
#[tokio::test(flavor = "multi_thread")]
async fn a_title_the_library_cannot_take_changes_nothing() {
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    let files = ["knowledge.json", "presentation.json", "page.html", "edit-history.json"];
    let state = |folder: &Path| files.map(|name| std::fs::read(folder.join(name)).ok());
    let change = json!({"changes": [text("title", "Tên trang mới"), text("main_question", "Câu hỏi mới?")]});
    let pool = library.state.pool().unwrap();
    let block = "CREATE TRIGGER refuse BEFORE UPDATE ON generations BEGIN SELECT RAISE(ABORT, 'refused'); END";
    let refusal = Some("The page could not be saved. Nothing was changed.");

    let (row, before) = (library_row(&library, &id).await, state(&folder));
    sqlx::query(block).execute(&pool).await.unwrap();
    let (status, value) = edit(&library, &id, &folder, change.clone()).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::INTERNAL_SERVER_ERROR, refusal));
    assert_eq!((library_row(&library, &id).await, state(&folder)), (row, before));

    sqlx::query("DROP TRIGGER refuse").execute(&pool).await.unwrap();
    assert_eq!(edit(&library, &id, &folder, change).await.0, StatusCode::OK);
    let (row, before) = (library_row(&library, &id).await, state(&folder));
    sqlx::query(block).execute(&pool).await.unwrap();
    let (status, value) = take_step(&library, &id, &folder, "undo").await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::INTERNAL_SERVER_ERROR, refusal));
    assert_eq!((library_row(&library, &id).await, state(&folder)), (row, before));
    sqlx::query("DROP TRIGGER refuse").execute(&pool).await.unwrap();
    assert_eq!(take_step(&library, &id, &folder, "undo").await.0, StatusCode::OK, "the step is still there");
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
pub(super) fn chart_of(idea: &str) -> Value {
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

// ---------- Hidden parts (AC-P3, AC-P4) ----------

/// The piece with a unique word in every part a person can hide, two pages of screen additions, and frames.
fn marked_piece() -> Piece {
    let mut piece = piece();
    let snippets = piece.source["snippets"].as_array_mut().unwrap();
    // One passage holds a quote of its own; another holds the transcript's own word, and nothing cites it.
    snippets[0]["text"] = json!("Green coffee goes in. ZQUOTE is said here once. Then it falls.");
    snippets[14]["text"] = json!("A shot of about 36 grams usually runs in about 28 seconds.");
    snippets[13]["text"] = json!("ZTRANSCRIPT is said here, and no idea cites it.");
    let charge = unit(&mut piece.knowledge, "charge");
    charge["title"] = json!("ZIDEA nạp hạt");
    charge["summary"] = json!("ZSUMMARY tóm tắt.");
    charge["explanation"] = json!("ZEXPLAIN giải thích.");
    charge["evidence"] = json!([{"snippet_ids": ["s1"], "quote": "ZQUOTE is said here once."}]);
    charge["caveats"] = json!(["Source review: ZCAVEAT chỉ có một ví dụ."]);
    piece.knowledge["limitations"] = json!(["charge: ZCAVEAT chỉ có một ví dụ.", "Một giới hạn thường."]);
    let other = unit(&mut piece.knowledge, "dissolve")["evidence"].clone();
    unit(&mut piece.knowledge, "channel")["evidence"] = other;
    let shot = unit(&mut piece.knowledge, "shot");
    shot["evidence"][0]["quote"] = json!("A shot of about 36 grams usually runs in about 28 seconds.");
    piece.knowledge["relationships"].as_array_mut().unwrap().push(json!({"id": "charge_heat", "source": "charge", "target": "heat",
        "label": "ZLINK dẫn tới", "kind": "precedes", "explanation": "", "status": "inference",
        "evidence": [{"snippet_ids": ["s1"], "quote": "Green coffee goes in."}], "caveats": []}));
    piece.presentation["visuals"][1]["title"] = json!("ZVIEW các bước");
    let mut chart = chart_of("heat");
    chart["title"] = json!("ZFIGURE biểu đồ");
    unit(&mut piece.knowledge, "heat")["summary"] = json!("Bắc đạt 24 kg, Nam 16,5 kg, Đông 8 kg.");
    // A plan holds at most four figures.
    let figures = piece.figures["figures"].as_array_mut().unwrap();
    figures.truncate(3);
    figures.push(chart);
    piece
}

/// The three outputs of a page that leave the app. A page has no phone copy today: the share routes refuse it, and
/// the phone address answers that there is none, so no copy can hold anything.
async fn outputs(library: &Library, id: &str) -> [(&'static str, String); 3] {
    let (status, _) = body_of(share_to_phone(State(library.state.clone()), RoutePath(id.into()), HeaderMap::new()).await.into_response()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, phone) = body_of(shared_phone_copy(State(library.state.clone()), RoutePath(id.into())).await.into_response()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    [("page", page(library, id).await), ("export", export(library, id).await), ("phone copy", phone.to_string())]
}

/// AC-P4: each kind of part, hidden, leaves none of its words in any output; Show brings the same bytes back.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_part_is_absent_from_every_output_and_back_after_show() {
    let library = library().await;
    let (id, folder) = saved(&library, &marked_piece()).await;
    let before = page(&library, &id).await;
    let cases: [(Value, &[&str]); 7] = [
        (json!({"part": "idea", "id": "charge"}), &["ZIDEA", "ZSUMMARY", "ZEXPLAIN", "ZQUOTE", "ZCAVEAT", "ZLINK"]),
        (json!({"part": "view", "id": "steps"}), &["ZVIEW"]),
        (json!({"part": "figure", "id": "ranked_bar"}), &["ZFIGURE"]),
        (json!({"part": "quote", "of": "idea", "id": "charge", "at": 0}), &["ZQUOTE"]),
        (json!({"part": "caveat", "of": "idea", "id": "charge", "at": 0}), &["ZCAVEAT"]),
        (json!({"part": "transcript"}), &["ZTRANSCRIPT"]),
        (json!({"part": "idea", "id": "heat"}), &["Ba đường truyền nhiệt", "ZLINK", "ZFIGURE"]),
    ];
    for (mark, words) in cases {
        for word in words {
            assert!(before.contains(word), "{word} is on the page before");
        }
        let (status, value) = edit(&library, &id, &folder, json!({"hidden": [mark]})).await;
        assert_eq!((status, value), (StatusCode::OK, json!({"saved": 1})), "{mark}");
        for (name, html) in outputs(&library, &id).await {
            for word in words {
                assert!(!html.contains(word), "{word} is still in the {name} with {mark}");
            }
            assert!(!html.contains("page_edits"), "the marks stay out of the {name}");
            assert!(name == "phone copy" || !data_of(&html).to_string().contains(r#""hidden""#), "the marks stay out of the {name}");
        }
        assert_valid(&folder);
        assert_eq!(edit(&library, &id, &folder, json!({"hidden": []})).await.0, StatusCode::OK);
        assert_eq!(page(&library, &id).await, before, "Show brings back the same page after {mark}");
    }
    assert!(read(&folder, "presentation.json").get("page_edits").is_none());
}

/// AC-P4: the screen additions of an idea, with their frames.
#[tokio::test(flavor = "multi_thread")]
async fn hidden_screen_additions_take_their_text_and_frames_with_them() {
    let screen = crate::test_screen::Piece::new(crate::test_screen::Variant::Full, "vi").unwrap();
    let folder = screen.save().unwrap().to_path_buf();
    let file = folder.join("page.html");
    screen.render_page(&file).unwrap();
    let additions = screen.knowledge["screen_additions"].as_array().unwrap().clone();
    let idea = additions[0]["unit_id"].as_str().unwrap();
    let own: Vec<&Value> = additions.iter().filter(|addition| addition["unit_id"] == idea).collect();
    let before = std::fs::read_to_string(&file).unwrap();
    for mark in [json!({"part": "screen", "id": idea}), json!({"part": "idea", "id": idea})] {
        page_edits::save(&file, &page_edits::records_version(&folder).unwrap(), &[], Some(&json!([mark]))).unwrap();
        let after = std::fs::read_to_string(&file).unwrap();
        for addition in &own {
            let id = addition["id"].as_str().unwrap();
            assert!(before.contains(&format!("\"{id}\"")) && !after.contains(&format!("\"{id}\"")), "{id}");
            let frame = format!("\"{}\": \"data:image", addition["screen_id"].as_str().unwrap());
            assert!(before.contains(&frame));
            let shared = additions.iter().any(|other| other["unit_id"] != idea && other["screen_id"] == addition["screen_id"]);
            assert_eq!(after.contains(&frame), shared);
        }
        page_edits::save(&file, &page_edits::records_version(&folder).unwrap(), &[], Some(&json!([]))).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }
}

/// The page data that reader.js gets.
fn data_of(html: &str) -> Value {
    let open = r#"<script type="application/json" id="learning-data">"#;
    let start = html.find(open).unwrap() + open.len();
    serde_json::from_str(&html[start..start + html[start..].find("</script>").unwrap()]).unwrap()
}

/// AC-P3: what goes with a hidden idea, and what stays: its visible details take its place, and a chapter, section and
/// view that held only hidden ideas go.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_idea_takes_its_connections_and_nodes_and_leaves_its_details() {
    let library = library().await;
    let (id, folder) = saved(&library, &marked_piece()).await;
    let extraction = ["pressure", "preinfusion", "dissolve", "channel", "shot", "control_chart"];
    let marks: Vec<Value> = ["heat", "airflow"].iter().chain(&extraction).map(|id| json!({"part": "idea", "id": id})).collect();
    assert_eq!(edit(&library, &id, &folder, json!({"hidden": marks})).await.0, StatusCode::OK);
    let data = data_of(&page(&library, &id).await);
    let (knowledge, views) = (&data["knowledge"], &data["presentation"]["visuals"]);
    let connections: Vec<&str> = knowledge["relationships"].as_array().unwrap().iter().map(|item| item["id"].as_str().unwrap()).collect();
    assert_eq!(connections, ["convection_ror", "gas_ror", "ror_first_crack"]);
    assert_eq!(views[0]["node_ids"], json!(["convection", "gas", "ror", "first_crack_time"]));
    assert_eq!(views[0]["relationship_ids"], json!(["convection_ror", "gas_ror", "ror_first_crack"]));
    assert_eq!(knowledge["chapters"].as_array().unwrap().len(), 1);
    assert_eq!(knowledge["chapters"][0]["unit_ids"], json!(["charge", "drying", "crack", "chemistry"]));
    assert_eq!(knowledge["sections"].as_array().unwrap().len(), 1);
    // A view goes when its last idea goes.
    let marks = json!([{"part": "idea", "id": "charge"}, {"part": "idea", "id": "drying"}]);
    assert_eq!(edit(&library, &id, &folder, json!({"hidden": marks})).await.0, StatusCode::OK);
    let data = data_of(&page(&library, &id).await);
    assert_eq!(data["presentation"]["visuals"].as_array().unwrap().len(), 1);
}

/// The code of a changed page is put into reader.js at one line; without that line nothing would be added.
#[test]
fn reader_js_still_has_the_line_that_draws_the_page() {
    let reader = include_str!("../assets/reader/reader.js");
    assert_eq!(reader.matches(renderer::READER_BOOT).count(), 1);
}

/// AC-P3: the last idea and the last view stay, also when hiding ideas would empty the last view.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_idea_and_the_last_view_cannot_be_hidden() {
    let library = library().await;
    let piece = piece();
    let (id, folder) = saved(&library, &piece).await;
    let all: Vec<Value> = piece.knowledge["units"].as_array().unwrap().iter().map(|unit| json!({"part": "idea", "id": unit["id"]})).collect();
    let views = json!([{"part": "view", "id": "overview"}, {"part": "view", "id": "steps"}]);
    let emptied = json!([{"part": "view", "id": "overview"}, {"part": "idea", "id": "charge"}, {"part": "idea", "id": "drying"}]);
    let (idea, view) = ("A page needs at least one visible idea. Show another idea first.", "A page needs at least one visible view. Show another view or idea first.");
    for (hidden, message) in [(json!(all), idea), (views, view), (emptied, view)] {
        let (status, value) = edit(&library, &id, &folder, json!({"hidden": hidden})).await;
        assert_eq!((status, value["detail"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(message)));
    }
    let gone = json!([{"part": "quote", "of": "idea", "id": "charge", "at": 7}]);
    assert_eq!(edit(&library, &id, &folder, json!({"hidden": gone})).await.0, StatusCode::CONFLICT);
    let wrong = json!([{"part": "idea", "id": "charge", "colour": "red"}]);
    assert_eq!(edit(&library, &id, &folder, json!({"hidden": wrong})).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!folder.join("edit-history.json").exists());
}

/// AC-P4: without the transcript the file keeps the passages that visible quotes cite and no other words of the source.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_transcript_only_cited_passages_stay() {
    let library = library().await;
    let mut piece = marked_piece();
    piece.source["snippets"][14]["speaker"] = json!("ZSPEAKER");
    let (id, folder) = saved(&library, &piece).await;
    // Nothing visible cites the passage of the hidden quote but the connection, which cites it with other words.
    let marks = json!([{"part": "transcript"}, {"part": "idea", "id": "shot"}, {"part": "quote", "of": "idea", "id": "charge", "at": 0}]);
    assert_eq!(edit(&library, &id, &folder, json!({"hidden": marks})).await.0, StatusCode::OK);
    let html = page(&library, &id).await;
    for word in ["ZTRANSCRIPT", "ZSPEAKER", "ZQUOTE", "36 grams", "Toàn bộ nguồn"] {
        assert!(!html.contains(word), "{word}");
    }
    let data = data_of(&html);
    let passages: Vec<(&str, &str)> =
        data["source"]["snippets"].as_array().unwrap().iter().map(|item| (item["id"].as_str().unwrap(), item["text"].as_str().unwrap())).collect();
    assert_eq!(passages[0], ("s1", "Green coffee goes in. […] Then it falls."));
    assert!(!passages.iter().any(|(id, _)| *id == "s15"));
    assert_eq!(data["reader"]["left_out"], json!({"transcript": true, "without_quotes": ["charge"]}));
}
