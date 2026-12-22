//! Change speech-engine-updates: the Settings routes of the speech engine and model, through the real router. A test
//! build has no release or model source, so nothing here uses the network.

use super::local_sources::Http;
use super::*;

/// Some of these routes change files under the config folder, so they never run on the owner's.
fn isolate_config() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("DISTILL_CONFIG_DIR").is_none() {
            let folder = std::env::temp_dir().join(format!("distill-speech-config-{}", random_hex(6)));
            std::fs::create_dir_all(&folder).unwrap();
            std::env::set_var("DISTILL_CONFIG_DIR", folder);
        }
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_reads_the_speech_engine_without_asking_github() {
    isolate_config();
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
    isolate_config();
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

#[tokio::test(flavor = "multi_thread")]
async fn the_graphics_card_choice_is_read_from_the_request() {
    isolate_config();
    let library = library().await;
    let http = Http::start(&library);
    let path = "/api/tools/speech-engine/gpu";
    let (status, value) = http.send("POST", path, &[("X-Distill", "wrong"), ("Content-Type", "application/json")], br#"{"on":true}"#).await;
    assert_eq!(status, 403, "{value}");
    for body in [json!({}), json!({"on": "yes"}), json!({"on": true, "extra": 1}), json!([true])] {
        let (status, value) = http.post_json(path, body.clone()).await;
        assert_eq!(status, 422, "{body}: {value}");
    }
    let (status, value) = http.post_json(path, json!({"on": false})).await;
    assert_eq!((status, value["graphics_card"].clone()), (200, json!(false)), "{value}");
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_reads_downloads_and_removes_the_speech_model_with_the_page_token() {
    isolate_config();
    let library = library().await;
    let http = Http::start(&library);
    let (status, value) = http.send("GET", "/api/tools/speech-model", &[], b"").await;
    assert_eq!(status, 200, "{value}");
    assert_eq!(value["size"], crate::audio::MODEL_SIZE);
    assert_eq!(value["downloading"], false);
    for (method, path) in [("POST", "/api/tools/speech-model/download"), ("DELETE", "/api/tools/speech-model")] {
        let (status, value) = http.send(method, path, &[("X-Distill", "wrong")], b"").await;
        assert_eq!(status, 403, "{method} {path}: {value}");
        // A test build downloads nothing (409), unless the model is already there.
        let (status, value) = http.send(method, path, &[], b"").await;
        assert!(status == 200 || status == 409, "{method} {path}: {status} {value}");
        assert!(status == 200 || value["detail"].as_str().is_some_and(|detail| !detail.is_empty()), "{value}");
    }
}
