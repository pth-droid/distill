//! Change `local-sources-r2`, T2: Word, web page and Markdown files as sources, through the real router. The files are
//! made at test time (`tests/support/docx_maker.rs` and plain text); the PDF path has its own tests in `tests/`.

use super::local_sources::{choose, multipart, sha256_of, Http};
use super::*;

/// The upload of an ordinary browser: `POST /api/import` with the file.
async fn import(library: &Library, filename: &str, bytes: &[u8]) -> (u16, Value) {
    let (content_type, body) = multipart(filename, bytes, &[]);
    Http::start(library).send("POST", "/api/import", &[("Content-Type", &content_type)], &body).await
}

/// The source that the job of an answer holds.
async fn source_of(library: &Library, answer: &Value) -> Value {
    let pool = library.state.pool().unwrap();
    let id = answer["job"]["id"].as_str().expect("a job");
    load_checkpoint_value(&pool, id, "source").await.expect("the source of the job")
}

fn texts(source: &Value) -> Vec<String> {
    source["snippets"].as_array().unwrap().iter().map(|snippet| snippet["text"].as_str().unwrap().to_string()).collect()
}

/// AC-D6: a Markdown file gives one snippet per paragraph (paragraphs are separated by an empty line), with no time,
/// through the path of a `.txt` file.
#[tokio::test(flavor = "multi_thread")]
async fn a_markdown_file_gives_one_snippet_per_paragraph() {
    let library = library().await;
    let markdown = "# Cà phê\r\n\r\nNhiệt bắt đầu quá trình rang.\r\nNhiệt cao thì nhanh hơn.\r\n\r\n- một\r\n- hai\r\n\r\nMàu sắc thay đổi sau đó.\r\n";
    let (status, answer) = import(&library, "ghi chú.md", markdown.as_bytes()).await;
    assert_eq!(status, 201, "{answer}");
    let source = source_of(&library, &answer).await;
    assert_eq!(
        texts(&source),
        ["# Cà phê", "Nhiệt bắt đầu quá trình rang.\nNhiệt cao thì nhanh hơn.", "- một\n- hai", "Màu sắc thay đổi sau đó."]
    );
    assert!(source["snippets"].as_array().unwrap().iter().all(|snippet| snippet["start"].is_null() && snippet["timing_basis"] == "unknown"));
    assert_eq!(source["metadata"]["filename"], "ghi chú.md");
    assert_eq!(source["metadata"]["timing_note"], "Plain text has no verified timestamps.");
}

/// Change paper-profile, T2: a Word file, a web page and a Markdown file have the sections of their headings and no page; a
/// transcript has no such record, and a file cannot bring one.
#[tokio::test(flavor = "multi_thread")]
async fn a_document_has_its_sections_and_a_file_cannot_bring_them() {
    use crate::docx_maker::{docx, heading, p};
    let library = library().await;
    let files = [
        ("a.docx", docx(&[heading(1, "Mở đầu"), p("Một."), heading(1, "Kết luận"), p("Hai.")].concat())),
        ("a.html", "<body><h1>Mở đầu</h1><p>Một.</p><h1>Kết luận</h1><p>Hai.</p></body>".into()),
        ("a.md", "Mở đầu\n===\nMột.\n\n# Kết luận\nHai.\n".into()),
    ];
    for (name, bytes) in files {
        let (status, answer) = import(&library, name, &bytes).await;
        assert_eq!(status, 201, "{name}: {answer}");
        let record = source_of(&library, &answer).await["metadata"]["document_sections"].clone();
        assert_eq!(record["step"], "headings", "{name}");
        assert_eq!(record["sections"][1], json!({"title": "Kết luận", "level": 1, "page": null, "from": "s000003"}), "{name}");
        assert_eq!((&record["places"], &record["aside"]), (&json!({}), &json!({})), "{name}");
    }
    let (_, answer) = import(&library, "a.txt", "Introduction\n\nOne.\n\nConclusion\n\nTwo.\n".as_bytes()).await;
    assert!(source_of(&library, &answer).await["metadata"].get("document_sections").is_none());
    let forged = json!({"source_id": "own", "title": "T", "snippets": [{"id": "a", "text": "One."}, {"id": "b", "text": "Two."}],
        "metadata": {"note": "kept", "document_sections": {"version": 1, "aside": {"a": "references"}, "stops": []}}});
    let (status, answer) = import(&library, "a.json", forged.to_string().as_bytes()).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(source_of(&library, &answer).await["metadata"], json!({"note": "kept"}));
}

/// A paragraph that carries what a reader must not take for text: a deleted insertion, a field instruction, and a
/// text box that Word writes twice (`Choice` for new readers, `Fallback` for old ones).
const NOISE: &str = "<w:p><w:r><w:t xml:space=\"preserve\">Giữ lại </w:t></w:r><w:del w:id=\"1\"><w:r><w:delText>đã xóa</w:delText></w:r></w:del>\
    <w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r><w:r><w:t>và tab</w:t><w:tab/><w:t>sau tab</w:t></w:r></w:p>\
    <w:p><w:r><mc:AlternateContent><mc:Choice Requires=\"wps\"><w:drawing><wps:wsp><wps:txbx><w:txbxContent><w:p><w:r><w:t>Hộp văn bản</w:t></w:r></w:p></w:txbxContent></wps:txbx></wps:wsp></w:drawing></mc:Choice>\
    <mc:Fallback><w:pict><v:shape><v:textbox><w:txbxContent><w:p><w:r><w:t>Hộp văn bản</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>\
    <w:p/><w:p><w:r><w:t> </w:t></w:r></w:p>";

/// AC-D4: a Word file gives its headings, paragraphs, list items and table cells, in the order of the document. A
/// table row is one paragraph, its cells apart by " | ". Text that Word keeps but does not show (deleted text, field
/// codes, the copy of a text box for old readers) is not in the source.
#[tokio::test(flavor = "multi_thread")]
async fn a_docx_gives_headings_paragraphs_list_items_and_table_cells_in_order() {
    use crate::docx_maker::{docx, heading, list_item, p, runs, table};
    let library = library().await;
    let body = [
        heading(1, "Cà phê Việt Nam"),
        p("Đoạn một."),
        runs(&["Đoạn ", "hai ", "gồm nhiều run."]),
        list_item("Mục một"),
        list_item("Mục hai"),
        table(&[&["Món", "Giá"], &["Phở", "50.000"], &["Cà phê", "25.000"]]),
        NOISE.to_string(),
        heading(2, "Kết luận"),
        p("Hết."),
    ]
    .concat();
    let (status, answer) = import(&library, "báo cáo.docx", &docx(&body)).await;
    assert_eq!(status, 201, "{answer}");
    let source = source_of(&library, &answer).await;
    assert_eq!(
        texts(&source),
        [
            "Cà phê Việt Nam",
            "Đoạn một.",
            "Đoạn hai gồm nhiều run.",
            "Mục một",
            "Mục hai",
            "Món | Giá",
            "Phở | 50.000",
            "Cà phê | 25.000",
            "Giữ lại và tab sau tab",
            "Hộp văn bản",
            "Kết luận",
            "Hết.",
        ]
    );
    assert_eq!(source["metadata"]["filename"], "báo cáo.docx");
}

/// A Word file that is not one, and one with no text: the words of each refusal, and no job.
#[tokio::test(flavor = "multi_thread")]
async fn a_docx_that_cannot_be_read_or_has_no_text_is_refused_with_words() {
    use crate::docx_maker::{docx, zip_of};
    let library = library().await;
    let jobs = |library: &Library| {
        let pool = library.state.pool().unwrap();
        async move { sqlx::query("SELECT count(*) FROM jobs").fetch_one(&pool).await.unwrap().get::<i64, _>(0) }
    };
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("renamed.docx", b"%PDF-1.4 this is not a Word file".to_vec(), "This file could not be read."),
        ("old.docx", zip_of(&[("word/other.xml", "<a/>")]), "This file could not be read."),
        ("blank.docx", docx("<w:p/><w:p><w:r><w:t>   </w:t></w:r></w:p>"), "This document has no text to read."),
    ];
    for (name, bytes, message) in cases {
        let (status, answer) = import(&library, name, &bytes).await;
        assert_eq!((status, answer["detail"].as_str()), (422, Some(message)), "{name}: {answer}");
    }
    assert_eq!(jobs(&library).await, 0, "no job is made");
}

/// A saved web page with everything that is not its main text: a script, a style, a menu, a header and a footer of
/// the site, a sidebar, a form, a frame, a hidden paragraph, and links and pictures that point at `{base}`.
fn web_page(base: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"vi\"><head><meta charset=\"utf-8\"><title>TIEU-DE-TRANG</title>\
         <style>body {{ color: red }} .x::after {{ content: 'STYLE-TEXT' }}</style>\
         <script>var secret = \"SCRIPT-TEXT\";</script><link rel=\"stylesheet\" href=\"{base}/style.css\"></head>\
         <body><nav><a href=\"{base}/\">NAV-TEXT Trang chủ</a></nav><header><div>LOGO-TEXT</div></header>\
         <main><article><h1>Cà phê Việt Nam</h1>\
         <p>Đoạn một của bài viết, có <b>chữ đậm</b> và <a href=\"{base}/x\">liên kết</a>.</p>\
         <p>Đoạn hai.<br>Dòng sau br.</p>\
         <ul><li>Mục một</li><li>Mục hai</li></ul>\
         <table><tr><th>Món</th><th>Giá</th></tr><tr><td>Phở</td><td>50.000</td></tr></table>\
         <img src=\"{base}/pic.png\" alt=\"ALT-TEXT\"><iframe src=\"{base}/frame.html\">IFRAME-TEXT</iframe>\
         <form><label>Tên</label><input name=\"n\" value=\"FORM-VALUE\"><button>Gửi</button></form>\
         <p hidden>HIDDEN-TEXT</p><p aria-hidden=\"true\">ARIA-HIDDEN-TEXT</p>\
         <script>var inner = \"INNER-SCRIPT-TEXT\";</script><style>.i::after {{ content: \"INNER-STYLE-TEXT\" }}</style><nav>INNER-NAV-TEXT</nav>\
         <pre>dòng 1\ndòng 2</pre></article><aside>SIDEBAR-TEXT</aside></main>\
         <footer>FOOTER-TEXT</footer><noscript>NOSCRIPT-TEXT</noscript><script src=\"{base}/app.js\"></script></body></html>"
    )
}

/// AC-D5: a web page gives its main text; no script, style, menu, site header or footer, sidebar, form or frame text;
/// and nothing that the page points at is fetched (a local listener counts the connections).
#[tokio::test(flavor = "multi_thread")]
async fn a_web_page_gives_its_main_text_and_fetches_nothing() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let library = library().await;
    for name in ["page.html", "PAGE.HTM"] {
        let (status, answer) = import(&library, name, web_page(&base).as_bytes()).await;
        assert_eq!(status, 201, "{name}: {answer}");
        let source = source_of(&library, &answer).await;
        assert_eq!(
            texts(&source),
            [
                "Cà phê Việt Nam",
                "Đoạn một của bài viết, có chữ đậm và liên kết.",
                "Đoạn hai.\nDòng sau br.",
                "Mục một",
                "Mục hai",
                "Món | Giá",
                "Phở | 50.000",
                "dòng 1\ndòng 2",
            ],
            "{name}"
        );
        let everything = texts(&source).join("\n");
        for noise in ["SCRIPT-TEXT", "STYLE-TEXT", "NAV-TEXT", "LOGO-TEXT", "SIDEBAR-TEXT", "FOOTER-TEXT", "FORM-VALUE", "IFRAME-TEXT", "HIDDEN-TEXT", "NOSCRIPT-TEXT", "TIEU-DE-TRANG", "ALT-TEXT", "INNER-SCRIPT-TEXT", "INNER-STYLE-TEXT", "INNER-NAV-TEXT", "ARIA-HIDDEN-TEXT"] {
            assert!(!everything.contains(noise), "{name}: {noise} is in the source");
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock), "the page made the engine connect to a link");
}

/// A page without `main` or `article`: the body, minus the menu, the header and footer of the site, and the forms.
#[tokio::test(flavor = "multi_thread")]
async fn a_web_page_without_a_main_part_gives_its_body_without_the_site_around_it() {
    let library = library().await;
    let page = "<html><body><header>Site</header><div><h2>Tiêu đề</h2><p>Nội dung   một\n   hai.</p></div><div>Rời rạc</div><footer>Chân trang</footer></body></html>";
    let (status, answer) = import(&library, "plain.html", page.as_bytes()).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(texts(&source_of(&library, &answer).await), ["Tiêu đề", "Nội dung một hai.", "Rời rạc"]);
}

/// Spec 4 point 1: an old Word file (`.doc`) is not read; the person is told what to do. The same words come from the
/// upload, from a file chosen in the window, and from the format list that the page reads. Other kinds that are not
/// accepted (`.pptx`, `.epub`, `.odt`, `.rtf`) get the general refusal, not this one.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_word_file_is_refused_with_what_to_do() {
    let library = library().await;
    let (status, answer) = import(&library, "cũ.DOC", b"\xD0\xCF\x11\xE0 an old Word file").await;
    assert_eq!((status, answer["detail"].as_str()), (422, Some("Save it as .docx and try again.")), "{answer}");
    let http = Http::start(&library);
    let (status, list) = http.send("GET", "/api/formats", &[], b"").await;
    assert_eq!(status, 200);
    assert_eq!(list["refused"], json!([{"ext": ".doc", "message": "Save it as .docx and try again."}]));
    assert!(list["formats"].as_array().unwrap().iter().all(|format| format["ext"] != ".doc"), ".doc is not an accepted kind");
    // In the window: the chosen file is a handle; the import is refused with the same words.
    library.state.local_files.set_desktop(true);
    let folder = std::env::temp_dir().join(format!("distill-doc-{}", random_hex(6)));
    std::fs::create_dir_all(&folder).unwrap();
    let old = folder.join("cũ.doc");
    std::fs::write(&old, b"\xD0\xCF\x11\xE0 an old Word file").unwrap();
    let id = choose(&library, &old);
    let (status, answer) = http.post_json("/api/local-import", json!({"handle": id})).await;
    assert_eq!((status, answer["detail"].as_str()), (422, Some("Save it as .docx and try again.")), "{answer}");
    let (status, answer) = import(&library, "slides.pptx", b"PK not read").await;
    assert_ne!(answer["detail"].as_str(), Some("Save it as .docx and try again."), "{status} {answer}");
    let _ = std::fs::remove_dir_all(&folder);
}

/// AC-D8 (Word, web page, Markdown): a document chosen in the Distill window is read where it is. After the import
/// it has the same bytes and the same time of last change, also when it is marked read-only, and no copy of it is in
/// the library or the temporary folder. A file changed between the choice and the import is refused.
#[tokio::test(flavor = "multi_thread")]
async fn documents_chosen_in_the_window_are_read_in_place_and_left_as_they_were() {
    use crate::docx_maker::{docx, p};
    use super::local_sources::files_under;
    let folder = std::env::temp_dir().join(format!("distill-docs-{}", random_hex(6)));
    std::fs::create_dir_all(&folder).unwrap();
    let files: Vec<(&str, Vec<u8>, &str)> = vec![
        ("báo cáo.docx", docx(&p("Đoạn trong Word.")), "Đoạn trong Word."),
        ("trang.html", "<body><main><p>Đoạn trong trang web.</p></main></body>".as_bytes().to_vec(), "Đoạn trong trang web."),
        ("trang.htm", "<body><p>Đoạn trong trang htm.</p></body>".as_bytes().to_vec(), "Đoạn trong trang htm."),
        ("ghi chú.md", "# Tựa\n\nĐoạn trong Markdown.\n".as_bytes().to_vec(), "Đoạn trong Markdown."),
    ];
    for (name, bytes, wanted) in files {
        let library = library().await;
        library.state.local_files.set_desktop(true);
        let http = Http::start(&library);
        let path = folder.join(name);
        std::fs::write(&path, &bytes).unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();
        let (hash, modified) = (sha256_of(&path), std::fs::metadata(&path).unwrap().modified().unwrap());
        let id = choose(&library, &path);
        let (status, answer) = http.post_json("/api/local-import", json!({"handle": id, "title": "Từ cửa sổ"})).await;
        assert_eq!(status, 201, "{name}: {answer}");
        assert!(texts(&source_of(&library, &answer).await).iter().any(|text| text == wanted), "{name}");
        assert_eq!(sha256_of(&path), hash, "{name}: the original's bytes changed");
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), modified, "{name}: the time of last change changed");
        assert!(std::fs::metadata(&path).unwrap().permissions().readonly(), "{name}: no longer read-only");
        let copies: Vec<_> = files_under(&library.root).into_iter().filter(|(_, length)| *length == bytes.len() as u64).collect();
        assert!(copies.is_empty(), "{name}: a copy in the library: {copies:?}");
        let (status, _) = http.post_json("/api/local-import", json!({"handle": id})).await;
        assert_eq!(status, 404, "{name}: a used handle");
        // Changed between the choice and the import.
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&path, permissions).unwrap();
        let again = choose(&library, &path);
        std::fs::write(&path, [bytes.as_slice(), b" "].concat()).unwrap();
        let (status, answer) = http.post_json("/api/local-import", json!({"handle": again})).await;
        assert_eq!((status, answer["detail"].as_str()), (409, Some(crate::local_files::CHANGED)), "{name}: {answer}");
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// What cannot be read as text, has no text, or is too large: the words of each refusal, and no job. A web page or a
/// Markdown file is read whole, so it is held to 50 MB (a PDF and a Word file to 300 MB).
#[tokio::test(flavor = "multi_thread")]
async fn a_document_that_is_not_text_is_empty_or_too_large_is_refused_with_words() {
    let library = library().await;
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("latin1.md", b"Gi\xe1\xbb\x9d is not valid: \xff\xfe".to_vec(), "This file could not be read."),
        ("latin1.html", b"<p>caf\xe9</p>".to_vec(), "This file could not be read."),
        ("blank.md", b"  \r\n\r\n  \r\n".to_vec(), "This document has no text to read."),
        ("blank.html", b"<html><head><script>x()</script></head><body>  </body></html>".to_vec(), "This document has no text to read."),
    ];
    for (name, bytes, message) in cases {
        let (status, answer) = import(&library, name, &bytes).await;
        assert_eq!((status, answer["detail"].as_str()), (422, Some(message)), "{name}: {answer}");
    }
    // A page one byte over 50 MB, chosen in the window (made by extending an empty file; it is refused from its size).
    library.state.local_files.set_desktop(true);
    let folder = std::env::temp_dir().join(format!("distill-big-docs-{}", random_hex(6)));
    std::fs::create_dir_all(&folder).unwrap();
    for (name, limit) in [("big.html", 50u64), ("big.md", 50), ("big.docx", 300)] {
        let path = folder.join(name);
        std::fs::File::create(&path).unwrap().set_len(limit * 1024 * 1024 + 1).unwrap();
        let id = choose(&library, &path);
        let (status, answer) = Http::start(&library).post_json("/api/local-import", json!({"handle": id})).await;
        assert_eq!((status, answer["detail"].as_str().map(str::to_string)), (413, Some(format!("This document is too large. The limit is {limit} MB."))), "{name}: {answer}");
    }
    let _ = std::fs::remove_dir_all(&folder);
    let pool = library.state.pool().unwrap();
    assert_eq!(sqlx::query("SELECT count(*) FROM jobs").fetch_one(&pool).await.unwrap().get::<i64, _>(0), 0, "no job is made");
}

/// AC-D9, a reader that hangs, through the route: the person gets "This file could not be read." at the time limit,
/// the reader really ran and is stopped, the engine answers afterwards and reads the next PDF.
#[tokio::test(flavor = "multi_thread")]
async fn a_reader_that_hangs_gives_its_message_and_the_engine_goes_on() {
    use crate::pdf_text::{TestWorker, Worker};
    let folder = std::env::temp_dir().join(format!("distill-hang-api-{}", random_hex(8)));
    std::fs::create_dir_all(&folder).unwrap();
    let (started, finished) = (folder.join("started.txt"), folder.join("finished.txt"));
    let script = format!("Set-Content -LiteralPath '{}' go; Start-Sleep -Seconds 20; Set-Content -LiteralPath '{}' done #", started.display(), finished.display());
    let hang = Worker {
        program: "powershell.exe".into(),
        args: vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script.into()],
        env: Vec::new(),
    };
    let reader = TestWorker::new();
    reader.set(hang, std::time::Duration::from_secs(3));
    let library = library().await;
    let (status, answer) = import(&library, "slow.pdf", b"%PDF-1.4 any bytes").await;
    assert_eq!((status, answer["detail"].as_str()), (422, Some("This file could not be read.")), "{answer}");
    assert!(started.exists(), "the reader that hangs did not run");
    let (status, health) = Http::start(&library).send("GET", "/api/health", &[], b"").await;
    assert_eq!(status, 200, "{health}");
    // The next PDF is read: this reader answers at once with the text of one page.
    let page = "The reader answers with one page of plain words, and this page is long enough to be read as a page of text.";
    std::fs::write(folder.join("reader.cmd"), format!("@echo off\r\necho {{\"status\":\"ok\",\"pages\":[\"{page}\"]}}\r\n")).unwrap();
    reader.set(Worker { program: folder.join("reader.cmd"), args: Vec::new(), env: Vec::new() }, std::time::Duration::from_secs(30));
    let (status, answer) = import(&library, "fine.pdf", b"%PDF-1.4 any bytes").await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(texts(&source_of(&library, &answer).await), [page]);
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(!finished.exists(), "the reader that hung was not stopped");
    drop(reader);
    let _ = std::fs::remove_dir_all(&folder);
}

/// Change paper-profile, F4: what a job writes when it fails, and what it answers to a new import, says document for a
/// document. For a transcript the words stay as they were.
#[tokio::test(flavor = "multi_thread")]
async fn the_messages_of_a_job_say_document_only_for_a_document() {
    let library = library().await;
    let pool = library.state.pool().unwrap();
    for (name, lost, failed, wait, imported) in [
        ("a.md", "The saved text of this document cannot be read. Import the document again.", "Processing could not finish. Your document and completed sections are saved. Retry, switch provider, or import the document as text.",
         "Wait for processing to stop before importing the document as text.", "Document imported as text. Waiting for analysis."),
        ("a.txt", "", "Processing could not finish. Your transcript and completed sections are saved. Retry, switch provider, or import a transcript.",
         "Wait for processing to stop before importing a replacement transcript.", "Transcript imported. Waiting for analysis."),
    ] {
        let (status, answer) = import(&library, name, b"# Title\n\nA paragraph.\n").await;
        assert_eq!(status, 201, "{answer}");
        let id = answer["job"]["id"].as_str().unwrap().to_string();
        let again = |bytes: &'static [u8]| {
            let (content_type, body) = multipart("again.txt", bytes, &[]);
            let (library, path) = (&library, format!("/api/jobs/{id}/import"));
            async move { Http::start(library).send("POST", &path, &[("Content-Type", &content_type)], &body).await }
        };
        let (status, answer) = again(b"Plain words.").await;
        assert_eq!((status, answer["detail"].as_str()), (409, Some(wait)), "{name}");
        assert_eq!(crate::worker::failed_for_tests(&library.state, &pool, &id).await, failed, "{name}");
        // A document whose saved text is lost never goes to the step that looks for captions.
        if !lost.is_empty() {
            clear_checkpoints(&pool, &id, &[]).await;
            sqlx::query("UPDATE jobs SET state='queued' WHERE id=?").bind(&id).execute(&pool).await.unwrap();
            assert!(crate::worker::run_next_job(library.state.clone()).await);
            let job = job_row(&pool, &id).await.unwrap().unwrap();
            assert_eq!((job["state"].as_str(), job["error"]["message"].as_str()), (Some("failed"), Some(lost)));
            assert_eq!(crate::worker::caption_fetches(&id), 0);
        }
        let (status, job) = again(b"Plain words.").await;
        assert_eq!((status, job["progress"]["message"].as_str()), (200, Some(imported)), "{name}: {job}");
    }
}

/// The job of a document says so in its input, so that the job view names its first stop "Document" (not "Captions").
/// A transcript, which is not a document, does not.
#[tokio::test(flavor = "multi_thread")]
async fn the_job_of_a_document_says_what_kind_of_document_it_is() {
    use crate::docx_maker::{docx, p};
    let library = library().await;
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("a.md", b"# Title\n\nA paragraph.\n".to_vec(), "md"),
        ("a.html", b"<body><p>A paragraph.</p></body>".to_vec(), "html"),
        ("a.docx", docx(&p("A paragraph.")), "docx"),
    ];
    for (name, bytes, kind) in cases {
        let (status, answer) = import(&library, name, &bytes).await;
        assert_eq!(status, 201, "{name}: {answer}");
        assert_eq!(answer["job"]["input"]["document_kind"], kind, "{name}");
    }
    let (status, answer) = import(&library, "talk.txt", b"Plain words of a talk.\n").await;
    assert_eq!(status, 201, "{answer}");
    assert!(answer["job"]["input"].get("document_kind").is_none(), "a transcript is not a document: {answer}");
}
