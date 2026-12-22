//! Change speech-engine-updates: the Settings routes of the speech engine, through the real router. A test build has
//! no release source, so nothing here uses the network.

use super::local_sources::Http;
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn settings_reads_the_speech_engine_without_asking_github() {
    let library = library().await;
    let (status, value) = Http::start(&library).send("GET", "/api/tools/speech-engine", &[], b"").await;
    assert_eq!(status, 200, "{value}");
    assert_eq!(value["version"], crate::speech::BUILT_IN_VERSION);
    assert_eq!(value["source"], "built-in");
    assert_eq!(value["previous"], Value::Null);
    assert_eq!(value["graphics_card"], false);
    assert_eq!(value["changing"], false);
    assert!(value.get("latest").is_none() && value.get("latest_error").is_none(), "{value}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_speech_engine_changes_need_the_page_token_and_a_refusal_says_why() {
    let library = library().await;
    let http = Http::start(&library);
    for path in ["/api/tools/speech-engine/update", "/api/tools/speech-engine/previous"] {
        let (status, value) = http.send("POST", path, &[("X-Distill", "wrong")], b"").await;
        assert_eq!(status, 403, "{path}: {value}");
        let (status, value) = http.send("POST", path, &[], b"").await;
        assert_eq!(status, 409, "{path}: {value}");
        assert!(value["detail"].as_str().is_some_and(|detail| !detail.is_empty()), "{path}: {value}");
    }
}
