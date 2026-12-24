//! T4 through the whole path: a scanned PDF made at test time, the real engine binary with its worker on, the real
//! PDFium library drawing the pages in the child process, and the picture provider of the test build, which opens no
//! connection: it answers each page with the size of the JPEG it was given. The page pictures are checked there:
//! JPEG, 1240 pixels wide, and gone when the job ends. Never a real provider, never a network.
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
use std::time::{Duration, Instant};

/// A picture provider connection of the kind that reads pictures (the settings of the browser tests use the same).
fn connection() -> Value {
    json!({"pic_claude": {"name": "Claude Vision", "endpoint": "https://api.anthropic.com/v1", "model": "claude-haiku-5-5", "protocol": "anthropic"}})
}

async fn waits_for(engine: &Engine, id: &str, wanted: &str) -> Value {
    let limit = Instant::now() + Duration::from_secs(90);
    loop {
        let (status, job) = engine.get(&format!("/api/jobs/{id}")).await;
        assert_eq!(status, 200, "{job}");
        if job["state"] == wanted {
            return job;
        }
        assert!(!["failed", "cancelled"].contains(&job["state"].as_str().unwrap_or_default()) || wanted == job["state"], "the job ended: {job}");
        assert!(Instant::now() < limit, "the job did not reach {wanted}: {job}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

fn jpegs_under(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(jpegs_under(&path));
        } else if path.extension().is_some_and(|ext| ext == "jpg") {
            found.push(path);
        }
    }
    found
}

/// AC-D2, AC-D10: a scanned PDF waits on a card; after the yes the failed pages are drawn by PDFium as JPEG pictures
/// 1240 pixels wide, each is sent alone, the text that comes back is put in page order around the page that had a text
/// layer (with its accents), and the pictures and the copy of the PDF are gone when the job ends.
#[tokio::test]
async fn a_scanned_pdf_is_drawn_by_pdfium_read_back_and_becomes_a_source() {
    let scratch = Scratch::new("pages");
    let dll = pdfium_for_tests::dll();
    let engine = Engine::start_with(&scratch, false, Some(&dll), true).await;
    assert_eq!(engine.put_json("/api/settings", json!({"api_connections": connection()})).await.0, 200);
    let (status, saved) = engine.put_json("/api/settings", json!({"picture_provider": "pic_claude"})).await;
    assert_eq!(status, 200, "{saved}");
    let pages = vec![
        PageSpec::scan(),
        PageSpec::text(&[
            (50.0, 800.0, "Công ty Phở Hà Nội"),
            (50.0, 700.0, "Việt Nam là một đất nước có nền ẩm thực phong phú và đa dạng, trải dài từ Bắc vào Nam."),
            (50.0, 680.0, "Phở bò là món ăn nổi tiếng nhất của người Hà Nội từ rất lâu đời nay rồi."),
        ]),
        PageSpec::scan(),
        PageSpec::scan(),
    ];
    let bytes = pdf_maker::pdf(&pages);
    let (status, answer) = engine.upload("bản quét.pdf", bytes.clone(), &[]).await;
    assert_eq!(status, 201, "{answer}");
    let id = answer["job"]["id"].as_str().unwrap().to_string();
    let waiting = waits_for(&engine, &id, "awaiting_approval").await;
    let card = &waiting["approval"];
    assert_eq!((card["kind"].as_str(), card["pages"].as_u64(), card["total_pages"].as_u64(), card["provider"].as_str()), (Some("screen_pictures"), Some(3), Some(4), Some("pic_claude")), "{card}");
    let folder = engine.library.join("jobs").join(&id);
    assert!(jpegs_under(&engine.library).is_empty(), "no picture before the yes");
    assert!(folder.join("source.pdf").is_file());

    let body = json!({"approved": true, "provider": card["provider"], "model": card["model"], "frames": card["frames"]});
    let (status, answer) = engine.post_json(&format!("/api/jobs/{id}/approve"), body).await;
    assert_eq!(status, 200, "{answer}");
    let done = waits_for(&engine, &id, "complete").await;
    assert_eq!(done["error"], Value::Null);
    let source: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("source.json")).unwrap()).unwrap();
    let texts: Vec<String> = source["snippets"].as_array().unwrap().iter().map(|snippet| snippet["text"].as_str().unwrap().to_string()).collect();
    // Page order: 0 (picture: two paragraphs), 1 (text layer: two paragraphs), 2 and 3 (pictures).
    assert_eq!(texts.len(), 8, "{texts:#?}");
    for index in [0usize, 4, 6] {
        assert_eq!(texts[index + 1], "Second paragraph of the fixture page.");
        let text = &texts[index];
        assert!(text.starts_with("Fixture page picture: JPEG 1240x17"), "{index}: {text}");
        let size = text.split("JPEG ").nth(1).unwrap().split(',').next().unwrap();
        let height: u32 = size.split('x').nth(1).unwrap().parse().unwrap();
        assert!((1750..=1760).contains(&height), "an A4 page at this width: {text}");
    }
    assert_eq!(texts[2], "Công ty Phở Hà Nội", "the page with a text layer keeps its text and its accents");
    assert!(texts[3].starts_with("Việt Nam là một đất nước có nền ẩm thực") && texts[3].contains("Phở bò là món ăn nổi tiếng nhất của người Hà Nội"), "{texts:#?}");
    assert!(source["metadata"]["document_note"].as_str().unwrap().starts_with("3 pages read from pictures by Claude Vision"), "{}", source["metadata"]);
    // The page of each passage is known; four short pages without a heading are one part (change paper-profile, T2).
    let record = &source["metadata"]["document_sections"];
    assert_eq!((&record["step"], &record["places"]["s000005"]), (&json!("parts"), &json!([[3]])));
    assert!(jpegs_under(&engine.library).is_empty(), "no picture is left in the library");
    assert!(!folder.join("source.pdf").exists(), "the copy of the PDF is gone");
    assert!(!folder.join("pages").exists());
    // The piece keeps its original all the same, for "Open the original" (change paper-profile, T5).
    assert_eq!(std::fs::read(folder.join("original.pdf")).unwrap(), bytes);
    assert_eq!(engine.get("/api/health").await.0, 200);
}
