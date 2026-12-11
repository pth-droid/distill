//! The PDF reader process (change `local-sources-r2`, T1). The engine reads a PDF in a child process, its own
//! executable with the hidden switch `--pdf-text <file>`; the child answers with one JSON object on its standard
//! output. These tests run the real engine binary on PDFs made at test time, with the real PDFium library.
//!
//! PDFium: `DISTILL_PDFIUM` names `pdfium.dll` (see `tools/pdfium/pinned.json`); without it the copy in
//! `tools/pdfium/` is used.

#[path = "support/pdf_maker.rs"]
mod pdf_maker;
#[path = "support/pdfium_for_tests.rs"]
mod pdfium_for_tests;

use pdf_maker::PageSpec;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let folder = std::env::temp_dir().join(format!("distill-pdf-worker-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Scratch(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `distill-engine --pdf-text <file>` and returns its answer. The engine's own folders point into the scratch
/// folder, so a failure of the switch can never open the owner's library.
fn worker(scratch: &Scratch, file: &Path, pdfium: Option<&Path>) -> Value {
    let mut command = Command::new(env!("CARGO_BIN_EXE_distill-engine"));
    command
        .arg("--pdf-text")
        .arg(file)
        .env("LOCALAPPDATA", &scratch.0)
        .env("DISTILL_DATA_DIR", scratch.0.join("library"))
        .env("DISTILL_CONFIG_DIR", scratch.0.join("config"))
        .env_remove("DISTILL_WORKER")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    match pdfium {
        Some(path) => command.env("DISTILL_PDFIUM", path),
        None => command.env_remove("DISTILL_PDFIUM"),
    };
    let mut child = command.spawn().expect("the engine starts");
    let limit = Instant::now() + Duration::from_secs(30);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() > limit {
            let _ = child.kill();
            panic!("the switch --pdf-text did not end: the engine started as a server");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let output = child.wait_with_output().unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("no JSON answer: {:?}", String::from_utf8_lossy(&output.stdout)))
}

fn write(scratch: &Scratch, name: &str, bytes: &[u8]) -> PathBuf {
    let path = scratch.0.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn sample_pages() -> Vec<PageSpec> {
    vec![
        PageSpec::text(&[(50.0, 800.0, "Báo cáo nội bộ"), (50.0, 700.0, "Việt Nam có nền ẩm thực phong phú."), (500.0, 40.0, "Trang 1")]),
        PageSpec::text(&[(50.0, 800.0, "Báo cáo nội bộ"), (50.0, 700.0, "Cà phê sữa đá"), (500.0, 40.0, "Trang 2")]),
    ]
}

/// The child reads the text of each page, with the accents, and says how many pages there are.
#[test]
fn the_worker_gives_the_text_of_every_page() {
    let scratch = Scratch::new("text");
    let dll = pdfium_for_tests::dll();
    let file = write(&scratch, "text.pdf", &pdf_maker::pdf(&sample_pages()));
    let answer = worker(&scratch, &file, Some(&dll));
    assert_eq!(answer["status"], "ok", "{answer}");
    let pages = answer["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2);
    assert!(pages[0].as_str().unwrap().contains("Việt Nam có nền ẩm thực phong phú."), "{answer}");
    assert!(pages[1].as_str().unwrap().contains("Cà phê sữa đá"), "{answer}");
}

/// AC-D9 (the child's side): a password PDF, a damaged file and a missing PDFium each have their own answer.
#[test]
fn the_worker_names_a_password_a_damaged_file_and_a_missing_reader() {
    let scratch = Scratch::new("errors");
    let dll = pdfium_for_tests::dll();
    let locked = write(&scratch, "locked.pdf", &pdf_maker::locked(&sample_pages(), "secret"));
    assert_eq!(worker(&scratch, &locked, Some(&dll))["status"], "password");
    let whole = pdf_maker::pdf(&sample_pages());
    let cut = write(&scratch, "cut.pdf", &whole[..whole.len() / 2]);
    let garbage = write(&scratch, "garbage.pdf", b"%PDF-1.4\nthis is not a PDF\n%%EOF");
    let empty = write(&scratch, "empty.pdf", b"");
    for file in [cut, garbage, empty, scratch.0.join("not-there.pdf")] {
        assert_eq!(worker(&scratch, &file, Some(&dll))["status"], "unreadable", "{}", file.display());
    }
    let fine = write(&scratch, "fine.pdf", &whole);
    // The variable names a file that is not there: no fall back to another copy.
    assert_eq!(worker(&scratch, &fine, Some(&scratch.0.join("no-pdfium.dll")))["status"], "reader_missing");
    // No variable and no pdfium.dll next to the executable (the test build's folder has none).
    assert_eq!(worker(&scratch, &fine, None)["status"], "reader_missing");
}

/// Spec 4 point 7: 2,000 pages are read, 2,001 are refused.
#[test]
fn the_worker_reads_two_thousand_pages_and_refuses_one_more() {
    let scratch = Scratch::new("pages");
    let dll = pdfium_for_tests::dll();
    let limit = write(&scratch, "2000.pdf", &pdf_maker::blank_pages(2000));
    let answer = worker(&scratch, &limit, Some(&dll));
    assert_eq!((answer["status"].as_str(), answer["pages"].as_array().map(Vec::len)), (Some("ok"), Some(2000)));
    let over = write(&scratch, "2001.pdf", &pdf_maker::blank_pages(2001));
    assert_eq!(worker(&scratch, &over, Some(&dll))["status"], "too_many_pages");
}

/// What the detection works from: a scan has no text; a font without a character map gives signs.
#[test]
fn a_scan_gives_no_text_and_a_font_without_a_map_gives_signs() {
    let scratch = Scratch::new("kinds");
    let dll = pdfium_for_tests::dll();
    let scan = write(&scratch, "scan.pdf", &pdf_maker::pdf(&[PageSpec::scan(), PageSpec::scan()]));
    let answer = worker(&scratch, &scan, Some(&dll));
    assert_eq!(answer["pages"], serde_json::json!(["", ""]));
    let sample = "Tôi yêu Việt Nam. Hà Nội là thủ đô của nước ta, một thành phố rất cổ kính.";
    let broken = write(&scratch, "broken.pdf", &pdf_maker::pdf(&[PageSpec::without_map(&[(50.0, 700.0, sample)])]));
    let answer = worker(&scratch, &broken, Some(&dll));
    let text = answer["pages"][0].as_str().unwrap();
    assert!(!text.contains("Việt") && !text.contains("yêu"), "the letters come out as signs: {text}");
    assert!(text.chars().count() >= 70, "{text}");
}
