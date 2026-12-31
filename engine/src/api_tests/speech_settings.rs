//! Change speech-engine-updates: the Settings routes of the speech engine and model, through the real router. A test
//! build has no release or model source, so nothing here uses the network.

use super::local_sources::Http;
use super::*;

/// Some of these routes change files under the config folder, so they never run on the owner's. All of them use the
/// one speech state of the process: while one test makes a change, another reads "changing" or is refused. So the
/// tests here run one after the other, each for as long as it keeps the answer.
async fn isolate_config() -> tokio::sync::MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let turn = ONE_AT_A_TIME.lock().await;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("DISTILL_CONFIG_DIR").is_none() {
            let folder = std::env::temp_dir().join(format!("distill-speech-config-{}", random_hex(6)));
            std::fs::create_dir_all(&folder).unwrap();
            std::env::set_var("DISTILL_CONFIG_DIR", folder);
        }
    });
    turn
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_reads_the_speech_engine_without_asking_github() {
    let _turn = isolate_config().await;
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
    let _turn = isolate_config().await;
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
    let _turn = isolate_config().await;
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
async fn settings_reads_downloads_and_removes_each_speech_model_with_the_page_token() {
    let _turn = isolate_config().await;
    let library = library().await;
    let http = Http::start(&library);
    let (status, value) = http.send("GET", "/api/tools/speech-models", &[], b"").await;
    assert_eq!(status, 200, "{value}");
    assert_eq!(value["models"][0]["id"], "cohere-transcribe-2.0-q8");
    assert_eq!(value["models"][0]["size"], 2_352_361_856u64);
    assert_eq!(value["models"][1]["id"], "qwen3-asr-1.7b-q8");
    assert_eq!(value["models"][1]["size"], crate::audio::MODEL_SIZE);
    for model in ["cohere-transcribe-2.0-q8", "qwen3-asr-1.7b-q8"] {
        let one = format!("/api/tools/speech-models/{model}");
        for (method, path) in [("POST", format!("{one}/download")), ("DELETE", one.clone())] {
            let (status, value) = http.send(method, &path, &[("X-Distill", "wrong")], b"").await;
            assert_eq!(status, 403, "{method} {path}: {value}");
            // A test build downloads nothing (409), unless the model is already there.
            let (status, value) = http.send(method, &path, &[], b"").await;
            assert!(status == 200 || status == 409, "{method} {path}: {status} {value}");
            assert!(status == 200 || value["detail"].as_str().is_some_and(|detail| !detail.is_empty()), "{value}");
        }
    }
    let (status, value) = http.send("DELETE", "/api/tools/speech-models/small", &[], b"").await;
    assert_eq!(status, 404, "{value}");
}
