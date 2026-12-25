//! Change `paper-profile`, T5: the original of a piece where no real PDF is needed. The whole path is in `tests/originals.rs`.

use super::local_sources::{multipart, Http};
use super::*;
use crate::originals::{keep, Origin, COPY};

/// A job of a PDF in this state with its copy, and its folder.
async fn job_with_copy(library: &Library, state: &str) -> (String, PathBuf) {
    let pool = library.state.pool().unwrap();
    let id = create_job_row(&pool, &json!({"kind": "import", "document_kind": "pdf", "title": "T", "preferences": {"retain_audio": true}}), state).await.unwrap();
    let folder = artifact_dir(&library.state.storage(), &id).unwrap();
    keep(&folder, "own.pdf", Origin::Upload(b"%PDF-1.5"));
    assert!(folder.join(COPY).is_file());
    (id, folder)
}

/// The page of a private file goes to the app window only.
#[tokio::test(flavor = "multi_thread")]
async fn an_ordinary_browser_gets_no_page_of_the_original() {
    let library = library().await;
    let path = format!("/api/generations/{}/original?ids=s000001", "a".repeat(32));
    let (status, answer) = Http::start(&library).send("GET", &path, &[], b"").await;
    assert_eq!((status, answer["detail"].as_str()), (409, Some(local_files::DESKTOP_ONLY)));
    library.state.local_files.set_desktop(true);
    assert_eq!(Http::start(&library).send("GET", &path, &[], b"").await.0, 404, "no such piece");
}

/// A job that failed keeps its copy for a retry, and the cleaning of old jobs takes it.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_failed_job_loses_its_copy() {
    let library = library().await;
    let pool = library.state.pool().unwrap();
    let (_, failed) = job_with_copy(&library, "failed").await;
    let (_, complete) = job_with_copy(&library, "complete").await;
    worker::cleanup_audio(&pool, &library.state.storage(), 86400.0).await;
    assert!(failed.join(COPY).is_file(), "a retry can still use it");
    worker::cleanup_audio(&pool, &library.state.storage(), -10.0).await;
    assert!(!failed.join(COPY).exists() && complete.join(COPY).is_file());
}

/// A stopped job that gets another text: the PDF of before is not the original of that text.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_text_has_no_original() {
    let library = library().await;
    let (id, folder) = job_with_copy(&library, "failed").await;
    let (content_type, body) = multipart("other.txt", b"Another text.", &[]);
    let (status, answer) = Http::start(&library).send("POST", &format!("/api/jobs/{id}/import"), &[("Content-Type", &content_type)], &body).await;
    assert_eq!(status, 200, "{answer}");
    assert!(folder.join("source.json").is_file() && !folder.join(COPY).exists());
}
