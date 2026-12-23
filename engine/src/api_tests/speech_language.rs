//! Change speech-language-hint: a local transcription in a language that the speech model does not know, as a whole
//! job: import, approval and worker, with the stub engine in place of the real one.

use super::local_sources::{approve, futures_job, upload_audio, Media};
use super::*;

const IN_CHILD: &str = "DISTILL_TEST_SPEECH_LANGUAGE";

/// The engine and the model are named by environment variables, and other tests replace speech recognition for the
/// whole process (`audio::use_fixture_asr`). So the job runs in a process of its own.
#[test]
fn a_job_in_a_language_the_speech_model_does_not_know_stops_and_says_so() {
    let folder = std::env::temp_dir().join(format!("distill-language-test-{}", random_hex(8)));
    let (engine, model, config) = (folder.join("engine"), folder.join("model"), folder.join("config"));
    for made in [&engine, &model, &config] {
        std::fs::create_dir_all(made).unwrap();
    }
    let program = engine.join("transcribe-cli.exe");
    std::fs::copy(crate::speech::tests::stub_engine(), &program).unwrap();
    std::fs::write(engine.join("transcribe.dll"), "unsupported").unwrap();
    // Only the size of a model that is already there is checked; the stub never reads it. A file of the real size
    // (1.3 GB) slows the computer enough to fail tests that measure time.
    std::fs::write(model.join(crate::audio::MODEL_FILE), b"model").unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["api_tests::speech_language::the_job", "--exact", "--ignored", "--nocapture"])
        .env(IN_CHILD, "1")
        .env("DISTILL_TRANSCRIBE", &program)
        .env("DISTILL_MODEL_DIR", &model)
        .env(crate::speech::model::TEST_SIZE, "5")
        .env("DISTILL_CONFIG_DIR", &config)
        .env_remove("DISTILL_TEST_FIXTURES")
        .output()
        .unwrap();
    let calls = std::fs::read_to_string(engine.join("calls.log")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&folder);
    let said = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success() && said.contains("1 passed"), "engine calls:\n{calls}\n{said}");
    let runs: Vec<&str> = calls.lines().filter(|call| call.contains("--batch ")).collect();
    assert!(runs.len() == 1 && runs[0].ends_with(" -l uk"), "one run, with the language and no second try:\n{calls}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by the test above, in its own process"]
async fn the_job() {
    if std::env::var_os(IN_CHILD).is_none() {
        return;
    }
    let media = Media::new();
    let library = library().await;
    let (status, value) = put_settings(&library, json!({"transcription_providers": {"meeting": "local", "lecture": "local", "video": "local"}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let bytes = std::fs::read(media.video("talk.mp4", 440)).unwrap();
    let preferences = json!({"source_language": "uk"}).to_string();
    let (status, value) = upload_audio(&library, "talk.mp4", &bytes, &[("recording_type", "meeting"), ("preference_json", &preferences)]).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    let id = value["job"]["id"].as_str().unwrap().to_string();
    assert_eq!(value["job"]["approval"]["source_language"], "uk", "{value}");
    let (status, value) = approve(&library, &id, json!({"approved": true})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(worker::run_next_job(library.state.clone()).await);
    let pool = library.state.pool().unwrap();
    assert!(load_checkpoint_value(&pool, &id, "source").await.is_none(), "no transcript is made");
    let job = futures_job(&pool, &id).unwrap();
    assert_eq!(job["state"], "failed", "{job}");
    assert_eq!(
        job["error"]["message"],
        "The local speech model does not support the language \"uk\". Add this source again with another language, or \
         with the source caption language left empty. For this language, choose a cloud service in Settings first."
    );
}
