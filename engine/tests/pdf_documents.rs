//! PDF files as sources, through the whole path (change `local-sources-r2`, T1): the real engine binary, its route,
//! the child process that reads the PDF with the real PDFium library, and the job that holds the source. The PDFs are
//! made at test time (`tests/support/pdf_maker.rs`); the owner's PDFs are never used here.
//!
//! PDFium: `DISTILL_PDFIUM` names `pdfium.dll`; without it the copy in `tools/pdfium/` is used.

#[path = "support/engine_process.rs"]
mod engine_process;
#[path = "support/pdf_maker.rs"]
mod pdf_maker;
#[path = "support/pdfium_for_tests.rs"]
mod pdfium_for_tests;

use engine_process::{Engine, Scratch};
use pdf_maker::PageSpec;
use serde_json::{json, Value};


/// AC-D1: three pages of Vietnamese with accents, a header and a footer on each, and a table on page 2.
fn report_pdf() -> Vec<u8> {
    let header = (50.0, 800.0, "Công ty Phở Hà Nội");
    let pages = vec![
        PageSpec::text(&[
            header,
            (50.0, 740.0, "Giới thiệu"),
            (50.0, 720.0, "Việt Nam là một đất nước có nền ẩm thực phong phú và đa dạng, trải dài"),
            (50.0, 704.0, "từ Bắc vào Nam."),
            (50.0, 680.0, "Phở bò là món ăn nổi tiếng của người Hà Nội từ rất lâu đời nay."),
            (500.0, 40.0, "Trang 1"),
        ]),
        PageSpec::text(&[
            header,
            (50.0, 740.0, "Bảng giá"),
            (50.0, 700.0, "Mặt hàng"),
            (200.0, 700.0, "Số lượng"),
            (350.0, 700.0, "Đơn giá"),
            (50.0, 680.0, "Cà phê sữa đá"),
            (200.0, 680.0, "12"),
            (350.0, 680.0, "45.000"),
            (50.0, 660.0, "Bánh mì thịt nướng"),
            (200.0, 660.0, "30"),
            (350.0, 660.0, "25.000"),
            (50.0, 620.0, "Giá đã bao gồm thuế giá trị gia tăng theo quy định hiện hành."),
            (500.0, 40.0, "Trang 2"),
        ])
        .with_rules(&[(45.0, 650.0, 400.0, 70.0)]),
        PageSpec::text(&[
            header,
            (50.0, 740.0, "Kết luận"),
            (50.0, 720.0, "Phở và cà phê sữa đá là hai món được yêu thích nhất ở thủ đô Hà Nội."),
            (50.0, 704.0, "Cảm ơn quý khách đã đọc báo cáo này."),
            (500.0, 40.0, "Trang 3"),
        ]),
    ];
    pdf_maker::pdf(&pages)
}

fn texts(source: &Value) -> Vec<String> {
    source["snippets"].as_array().unwrap().iter().map(|snippet| snippet["text"].as_str().unwrap().to_string()).collect()
}

/// AC-D1: a PDF with a text layer gives a source whose paragraphs keep the accents; the header and the footer are
/// dropped; the table cells are there, row by row. No snippet has a time (D2 = no page numbers).
#[tokio::test]
async fn a_pdf_with_a_text_layer_gives_a_source_with_accents_without_header_and_with_the_table() {
    let scratch = Scratch::new("d1");
    let dll = pdfium_for_tests::dll();
    let engine = Engine::start(&scratch, false, Some(&dll)).await;
    let (status, job) = engine.upload("report.pdf", report_pdf(), &[("title", "Báo cáo")]).await;
    assert_eq!(status, 201, "{job}");
    let source = engine.source_of(&job);
    let texts = texts(&source);
    assert!(
        texts.contains(&"Việt Nam là một đất nước có nền ẩm thực phong phú và đa dạng, trải dài từ Bắc vào Nam.".to_string()),
        "{texts:#?}"
    );
    assert!(texts.contains(&"Phở và cà phê sữa đá là hai món được yêu thích nhất ở thủ đô Hà Nội. Cảm ơn quý khách đã đọc báo cáo này.".to_string()), "{texts:#?}");
    for row in ["Mặt hàng | Số lượng | Đơn giá", "Cà phê sữa đá | 12 | 45.000", "Bánh mì thịt nướng | 30 | 25.000"] {
        assert!(texts.contains(&row.to_string()), "the table row {row}: {texts:#?}");
    }
    let all = texts.join("\n");
    assert!(!all.contains("Công ty Phở Hà Nội"), "the header is dropped: {texts:#?}");
    assert!(!all.contains("Trang "), "the footer is dropped: {texts:#?}");
    assert!(source["snippets"].as_array().unwrap().iter().all(|snippet| snippet["start"].is_null()), "no time");
    assert_eq!(source["metadata"]["filename"], "report.pdf");
    assert!(source["metadata"].get("document_note").is_none(), "{}", source["metadata"]);
    assert_eq!(source["title"], "Báo cáo");
}

/// A page of ordinary text with its own words (so that no line repeats on every page).
fn good_page(words: &str) -> PageSpec {
    PageSpec::text(&[
        (50.0, 800.0, "Công ty Phở Hà Nội"),
        (50.0, 720.0, "Việt Nam là một đất nước có nền ẩm thực phong phú và đa dạng."),
        (50.0, 700.0, words),
        (500.0, 40.0, "Trang 9"),
    ])
}

/// The text of a font without a character map (63 different characters at most on all such pages together).
const SAMPLE: &str = "Tôi yêu Việt Nam. Hà Nội là thủ đô của nước ta, một thành phố rất cổ kính.";

/// What the engine makes of a PDF whose pages mostly fail (T4): a job that waits to read the failed pages as pictures,
/// not a source: no source file, the upload kept for the drawing, nothing drawn and nothing sent (this engine has no
/// worker running and no provider).
fn assert_a_job_for_pictures(engine: &Engine, job: &Value, to_read: u64, pages: u64) {
    assert_eq!(job["job"]["input"]["kind"], "pdf_pages", "{job}");
    assert_eq!((job["job"]["input"]["pdf"]["pages"].as_u64(), job["job"]["input"]["pdf"]["to_read"].as_u64()), (Some(pages), Some(to_read)), "{job}");
    let folder = engine.library.join("jobs").join(job["job"]["id"].as_str().unwrap());
    assert!(!folder.join("source.json").exists(), "no source is made from the text that failed");
    assert!(folder.join("source.pdf").is_file(), "the upload is kept for the drawing");
    assert!(!folder.join("pages").exists(), "no picture is drawn before the person says yes");
}

/// AC-D2 (T4): a scanned PDF (a picture on every page) is detected; no source is made from its empty text; the job
/// that will read its pages as pictures is made instead. A scan with a short watermark (under 100 characters) is a
/// scan too.
#[tokio::test]
async fn a_scanned_pdf_is_detected_and_makes_a_job_for_pictures_not_a_source() {
    let scratch = Scratch::new("d2");
    let dll = pdfium_for_tests::dll();
    let engine = Engine::start(&scratch, false, Some(&dll)).await;
    let marked = PageSpec::text(&[(50.0, 30.0, "Scanned 2007, www.example.org, page")]).with_picture();
    for (name, pages) in [("scan.pdf", vec![PageSpec::scan(), PageSpec::scan(), PageSpec::scan()]), ("marked.pdf", vec![marked.clone(), marked.clone()])] {
        let count = pages.len() as u64;
        let (status, answer) = engine.upload(name, pdf_maker::pdf(&pages), &[]).await;
        assert_eq!(status, 201, "{name}: {answer}");
        assert_a_job_for_pictures(&engine, &answer, count, count);
    }
    assert_eq!(engine.job_count().await, 2);
    assert_eq!(engine.get("/api/health").await.0, 200, "the engine answers");
}

/// AC-D3 (T4): a font without a character map gives signs; the PDF is detected the same way and waits to be read as
/// pictures.
#[tokio::test]
async fn a_pdf_with_a_font_without_a_character_map_is_detected_the_same_way() {
    let scratch = Scratch::new("d3");
    let dll = pdfium_for_tests::dll();
    let engine = Engine::start(&scratch, false, Some(&dll)).await;
    let page = PageSpec::without_map(&[(50.0, 700.0, SAMPLE), (50.0, 680.0, SAMPLE)]);
    let (status, answer) = engine.upload("broken.pdf", pdf_maker::pdf(&[page.clone(), page.clone(), page]), &[]).await;
    assert_eq!(status, 201, "{answer}");
    assert_a_job_for_pictures(&engine, &answer, 3, 3);
}

/// AC-D12: half of the pages or fewer without readable text (a scan, a font without a map): a source from the good
/// pages only, with the note; no sign of a bad page reaches the source. More than half: no source.
#[tokio::test]
async fn half_of_the_pages_or_fewer_failing_gives_a_source_from_the_good_pages_with_the_note() {
    let scratch = Scratch::new("d12");
    let dll = pdfium_for_tests::dll();
    let engine = Engine::start(&scratch, false, Some(&dll)).await;
    let broken = PageSpec::without_map(&[(50.0, 700.0, SAMPLE), (50.0, 680.0, SAMPLE)]);
    let pages = vec![PageSpec::scan(), good_page("Phở bò là món ăn nổi tiếng."), broken.clone(), good_page("Bún chả là món ăn của Hà Nội.")];
    let (status, job) = engine.upload("half.pdf", pdf_maker::pdf(&pages), &[]).await;
    assert_eq!(status, 201, "{job}");
    let source = engine.source_of(&job);
    assert_eq!(source["metadata"]["document_note"], "2 pages had no readable text");
    let all = texts(&source).join("\n");
    assert!(all.contains("Phở bò là món ăn nổi tiếng.") && all.contains("Bún chả là món ăn của Hà Nội."), "{all}");
    assert!(!all.chars().any(|ch| "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~¡¢£¤¥¦§¨©ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿".contains(ch) && ch != '.' && ch != ',' && ch != '-'), "signs of a bad page: {all}");
    // One page in three.
    let pages = vec![good_page("Phở bò là món ăn nổi tiếng."), PageSpec::scan(), good_page("Bún chả là món ăn của Hà Nội.")];
    let (status, job) = engine.upload("one.pdf", pdf_maker::pdf(&pages), &[]).await;
    assert_eq!(status, 201, "{job}");
    assert_eq!(engine.source_of(&job)["metadata"]["document_note"], "1 page had no readable text");
    // More than half: two in three. No source is made from the text; the two failed pages wait to be read as pictures.
    let pages = vec![PageSpec::scan(), good_page("Phở bò là món ăn nổi tiếng."), broken];
    let (status, answer) = engine.upload("most.pdf", pdf_maker::pdf(&pages), &[]).await;
    assert_eq!(status, 201, "{answer}");
    assert_a_job_for_pictures(&engine, &answer, 2, 3);
}

/// AC-D9: a password PDF, a damaged PDF and a missing PDFium each give their message; the engine answers after each.
#[tokio::test]
async fn a_password_pdf_a_damaged_pdf_and_a_missing_reader_each_give_their_message() {
    let scratch = Scratch::new("d9");
    let dll = pdfium_for_tests::dll();
    let engine = Engine::start(&scratch, false, Some(&dll)).await;
    let whole = report_pdf();
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("locked.pdf", pdf_maker::locked(&[good_page("Một.")], "secret"), "This PDF is protected with a password."),
        ("cut.pdf", whole[..whole.len() / 2].to_vec(), "This file could not be read."),
        ("garbage.pdf", b"%PDF-1.4\nnot a PDF at all\n%%EOF".to_vec(), "This file could not be read."),
        ("empty.pdf", Vec::new(), "This file is empty."),
    ];
    for (name, bytes, message) in cases {
        let (status, answer) = engine.upload(name, bytes, &[]).await;
        assert_eq!((status, answer["detail"].as_str()), (422, Some(message)), "{name}: {answer}");
        assert_eq!(engine.get("/api/health").await.0, 200, "the engine answers after {name}");
    }
    assert_eq!(engine.job_count().await, 0);
    // No PDFium next to the app (the variable names a file that is not there).
    let missing = Engine::start(&scratch, false, Some(&scratch.path("not-there").join("pdfium.dll"))).await;
    let (status, answer) = missing.upload("report.pdf", report_pdf(), &[]).await;
    assert_eq!((status, answer["detail"].as_str()), (503, Some("The PDF reader is missing. Reinstall Distill.")), "{answer}");
    assert_eq!(missing.get("/api/health").await.0, 200);
    assert_eq!(missing.job_count().await, 0);
}

/// AC-D8 (PDF): in the Distill window the original is read where it is: after the import it has the same bytes and
/// the same time of last change, also when it is marked read-only. The library has one copy of it, in the folder of the job
/// (change `paper-profile`, T5, decision D1 = A), which can be deleted: it is not marked read-only.
#[tokio::test]
async fn a_pdf_chosen_in_the_window_is_read_in_place_and_left_as_it_was() {
    use sha2::Digest as _;
    let scratch = Scratch::new("d8");
    let dll = pdfium_for_tests::dll();
    let mut engine = Engine::start(&scratch, true, Some(&dll)).await;
    let file = scratch.file("Báo cáo tháng 12.pdf", &report_pdf());
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions).unwrap();
    let digest = |path: &std::path::Path| sha2::Sha256::digest(std::fs::read(path).unwrap()).to_vec();
    let (hash, modified) = (digest(&file), std::fs::metadata(&file).unwrap().modified().unwrap());

    let id = "0123456789abcdef0123456789abcdef";
    engine.drop_file(id, &file);
    let (status, chosen) = engine.handle(id).await;
    assert_eq!(status, 200, "{chosen}");
    assert_eq!((chosen["kind"].as_str(), chosen["route"].as_str()), (Some("document"), Some("document")), "{chosen}");
    assert!(chosen.get("path").is_none());
    let (status, job) = engine.post_json("/api/local-import", json!({"handle": id, "title": "Từ cửa sổ"})).await;
    assert_eq!(status, 201, "{job}");
    let source = engine.source_of(&job);
    assert!(texts(&source).contains(&"Cà phê sữa đá | 12 | 45.000".to_string()));
    assert_eq!(source["metadata"]["filename"], "Báo cáo tháng 12.pdf");
    assert_eq!(digest(&file), hash, "the original's bytes changed");
    let after = std::fs::metadata(&file).unwrap();
    assert_eq!(after.modified().unwrap(), modified, "the original's time of last change changed");
    assert!(after.permissions().readonly(), "the original is still read-only");
    assert!(!job.to_string().contains("Báo cáo tháng 12.pdf") || job["job"]["input"]["title"] == "Từ cửa sổ", "{job}");
    let copies: Vec<_> = walk(&engine.library).into_iter().filter(|(_, length)| *length == std::fs::metadata(&file).unwrap().len()).collect();
    let [(copy, _)] = &copies[..] else { panic!("one copy of the original in the library: {copies:?}") };
    assert!(copy.ends_with(std::path::Path::new(job["job"]["id"].as_str().unwrap()).join("original.pdf")), "{copy:?}");
    assert!(!std::fs::metadata(copy).unwrap().permissions().readonly());
    let (status, again) = engine.post_json("/api/local-import", json!({"handle": id})).await;
    assert_eq!(status, 404, "a used handle: {again}");
}

fn walk(folder: &std::path::Path) -> Vec<(std::path::PathBuf, u64)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let meta = entry.metadata().unwrap();
        if meta.is_dir() {
            found.extend(walk(&entry.path()));
        } else {
            found.push((entry.path(), meta.len()));
        }
    }
    found
}

/// Spec 4 point 7: more than 2,000 pages, or a file over 300 MB, is refused with its words; the engine answers.
#[tokio::test]
async fn a_pdf_with_too_many_pages_or_too_large_is_refused() {
    let scratch = Scratch::new("limits");
    let dll = pdfium_for_tests::dll();
    let mut engine = Engine::start(&scratch, true, Some(&dll)).await;
    let (status, answer) = engine.upload("long.pdf", pdf_maker::blank_pages(2001), &[]).await;
    assert_eq!((status, answer["detail"].as_str()), (413, Some("This PDF has more than 2,000 pages. The limit is 2,000 pages.")), "{answer}");
    // A file one byte over 300 MB (made by extending an empty file; the engine must refuse it from its size).
    let big = scratch.path("files").join("big.pdf");
    std::fs::File::create(&big).unwrap().set_len(300 * 1024 * 1024 + 1).unwrap();
    let id = "00112233445566778899aabbccddeeff";
    engine.drop_file(id, &big);
    let (status, chosen) = engine.handle(id).await;
    assert_eq!(status, 200, "{chosen}");
    let (status, answer) = engine.post_json("/api/local-import", json!({"handle": id})).await;
    assert_eq!((status, answer["detail"].as_str()), (413, Some("This document is too large. The limit is 300 MB.")), "{answer}");
    assert_eq!(engine.get("/api/health").await.0, 200);
    assert_eq!(engine.job_count().await, 0);
}
