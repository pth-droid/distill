//! The start row (AC-V01, AC-V17, AC-V19): a video that is chosen before the piece exists.

use super::super::local_sources::{approve, choose, local_library, multipart, upload_audio, Http, Media};
use super::*;

/// A transcript that gives a piece with four units, enough for a script.
pub(super) fn chart_srt() -> String {
    let rows = fixture_provider::CHART_FIXTURE_ROWS;
    rows.iter().enumerate().map(|(at, (_, quote, _, _))| format!("{}\n00:00:{:02},000 --> 00:00:{:02},000\n{quote}\n\n", at + 1, at * 10, at * 10 + 9)).collect()
}

/// A new library with the stand-ins, and no piece.
pub(super) struct Start {
    pub(super) library: Library,
    steps: Arc<VideoStandIn>,
    pub(super) voice: VoiceStandIn,
    /// Every request to the text AI: the title of its answer, and its words.
    asked: Arc<Mutex<Vec<(String, String)>>>,
}

impl Start {
    pub(super) async fn new() -> Self {
        let mut library = library().await;
        let voice = VoiceStandIn::start();
        let steps = VideoStandIn::new(&voice.address, Some(KEY));
        library.state.video = StepSet::of(steps.clone());
        Self { library, steps, voice, asked: Arc::default() }
    }

    pub(super) async fn import(&self, fields: &[(&str, &str)]) -> (u16, Value) {
        let (content_type, body) = multipart("quay.srt", chart_srt().as_bytes(), fields);
        Http::start(&self.library).send("POST", "/api/import", &[("Content-Type", &content_type)], &body).await
    }

    pub(super) async fn run(&self) -> bool {
        let asked = self.asked.clone();
        let mut seams = ScreenSeams::app();
        seams.ai = Some(Arc::new(move |prompt, schema| {
            asked.lock().unwrap().push((schema["title"].as_str().unwrap_or("?").to_string(), prompt.to_string()));
            fixture_provider::semantic_response(prompt, schema).unwrap_or_else(|| json!({}))
        }));
        worker::run_next_job_with(self.library.state.clone(), seams).await
    }

    /// The rows of the jobs, oldest first.
    pub(super) async fn jobs(&self) -> Vec<Value> {
        let pool = self.library.state.pool().unwrap();
        let ids = sqlx::query("SELECT id FROM jobs ORDER BY created_at, rowid").fetch_all(&pool).await.unwrap();
        let mut jobs = Vec::new();
        for row in ids {
            jobs.push(job_row(&pool, &row.get::<String, _>("id")).await.unwrap().unwrap());
        }
        jobs
    }
}

/// AC-V01, AC-V17: with Off there is no key for a video, and one job that asks the AI for the same as before. With a
/// format, the piece is made with the very same preferences and requests, is published first, and its video waits as one
/// job after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_video_waits_behind_the_finished_piece_and_off_changes_nothing() {
    let off = Start::new().await;
    let (status, value) = off.import(&[]).await;
    assert_eq!(status, 201, "{value}");
    let input = value["job"]["input"].as_object().unwrap().clone();
    assert_eq!(input.keys().collect::<Vec<_>>(), ["kind", "video_id", "url", "preferences", "title"]);
    assert!(off.run().await);
    assert_eq!(off.jobs().await.len(), 1);
    assert!(!off.run().await);

    let on = Start::new().await;
    let (status, value) = on.import(&[("video_json", r#"{"format": "wide", "voice": true}"#), ("paid_usage_approved", "true")]).await;
    assert_eq!(status, 201, "{value}");
    let mut with = value["job"]["input"].as_object().unwrap().clone();
    assert_eq!(with.remove("video"), Some(json!({"format": "wide", "voice": true, "voice_service": "gemini", "voice_approved": true})));
    assert_eq!(with["preferences"]["paid_usage_approved"], true);
    with["preferences"]["paid_usage_approved"] = input["preferences"]["paid_usage_approved"].clone();
    assert_eq!(with, input, "the choice is only in input.video");
    assert!(on.run().await);
    assert_eq!(*on.asked.lock().unwrap(), *off.asked.lock().unwrap(), "the analysis asked for something else");

    let jobs = on.jobs().await;
    let piece = jobs[0]["generation_id"].as_str().expect("the piece is published").to_string();
    assert_eq!((jobs.len(), jobs[0]["state"].as_str(), jobs[1]["state"].as_str()), (2, Some("complete"), Some("queued")));
    let video = &jobs[1]["input"];
    assert_eq!(video.as_object().unwrap().keys().collect::<Vec<_>>(), ["kind", "generation_id", "title", "format", "voice", "voice_service", "rewrite", "voice_approved", "preferences"]);
    assert_eq!((video["generation_id"].as_str(), video["format"].as_str(), video["voice"].as_bool(), video["rewrite"].as_bool(), video["voice_approved"].as_bool()), (Some(piece.as_str()), Some("wide"), Some(true), Some(false), Some(true)));
    assert_eq!(video["preferences"], jobs[0]["input"]["preferences"]);
    assert!(on.steps.seen().is_empty() && on.voice.seen().is_empty(), "the piece is there before anything of the video");
    assert!(on.run().await);
    let jobs = on.jobs().await;
    assert_eq!((jobs[1]["state"].as_str(), jobs[1]["generation_id"].as_str()), (Some("complete"), Some(piece.as_str())), "{}", jobs[1]);
    let asked = on.asked.lock().unwrap().clone();
    assert_eq!((asked.len(), asked.last().unwrap().0.as_str()), (off.asked.lock().unwrap().len() + 1, "VideoScript"));
}

/// AC-V01: the piece and its video job are saved in one database step. Here the step fails at its very end because of the
/// row of the video job: neither is there.
#[tokio::test(flavor = "multi_thread")]
async fn the_piece_and_its_video_job_are_saved_together_or_not_at_all() {
    let start = Start::new().await;
    start.import(&[("video_json", r#"{"format": "upright", "voice": false}"#)]).await;
    let pool = start.library.state.pool().unwrap();
    for sql in [
        "CREATE TABLE late(job TEXT REFERENCES jobs(id) DEFERRABLE INITIALLY DEFERRED)",
        "CREATE TRIGGER refuse AFTER INSERT ON jobs WHEN json_extract(NEW.input,'$.kind')='video' BEGIN INSERT INTO late VALUES('no such job'); END",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    assert!(start.run().await);
    let jobs = start.jobs().await;
    let pieces: i64 = sqlx::query("SELECT count(*) FROM generations").fetch_one(&pool).await.unwrap().get(0);
    assert_eq!((jobs.len(), jobs[0]["state"].as_str(), pieces), (1, Some("failed"), 0), "{jobs:?}");
}

/// AC-V19: the video fails, the piece does not. A piece that is cancelled before it is published queues no video.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_video_leaves_the_piece_and_a_cancelled_piece_has_none() {
    let start = Start::new().await;
    let video = [("video_json", r#"{"format": "upright", "voice": false}"#)];
    let (_, value) = start.import(&video).await;
    let id = value["job"]["id"].as_str().unwrap().to_string();
    cancel_job(State(start.library.state.clone()), RoutePath(id)).await;
    assert!(!start.run().await);
    start.import(&video).await;
    start.steps.set("draw", Act::Fail("drawing_stopped"));
    assert!(start.run().await && start.run().await);
    let jobs = start.jobs().await;
    let states: Vec<_> = jobs.iter().map(|job| job["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["cancelled", "complete", "failed"], "{jobs:?}");
    let pool = start.library.state.pool().unwrap();
    let piece = crate::generation_record(&pool, jobs[1]["generation_id"].as_str().unwrap()).await.unwrap();
    assert!(crate::share::deck_path(&start.library.state.storage(), &piece).unwrap().is_file());
}

/// AC-V01, AC-V12, AC-V29 at Create: a wrong choice, one that cannot be made and a voice without a yes are refused before
/// there is a job; with Off the same import works.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_that_cannot_be_made_is_refused_before_there_is_a_job() {
    let start = Start::new().await;
    for wrong in ["{", "[]", "true", r#"{"format": "square", "voice": false}"#, r#"{"format": "wide"}"#, r#"{"format": "wide", "voice": false, "voice_approved": true}"#] {
        let (status, value) = start.import(&[("video_json", wrong)]).await;
        assert_eq!(status, 422, "{wrong}: {value}");
        assert!(value["fields"][0].as_str().unwrap().starts_with("body.video"), "{value}");
    }
    let (status, value) = start.import(&[("video_json", r#"{"format": "wide", "voice": true}"#)]).await;
    assert_eq!((status, value["code"].as_str()), (409, Some("paid_approval")), "{value}");
    start.steps.set("browser", Act::Fail("browser_missing"));
    let (status, value) = start.import(&[("video_json", r#"{"format": "wide", "voice": false}"#)]).await;
    assert_eq!((status, value["code"].as_str()), (409, Some("browser_missing")), "{value}");
    assert!(start.jobs().await.is_empty());
    for off in ["", "null"] {
        let (status, value) = start.import(&[("video_json", off)]).await;
        assert_eq!(status, 201, "{value}");
        assert!(value["job"]["input"].get("video").is_none());
    }
}

/// Plan section 5: a YouTube video that is already in the library is offered as it is, and starts nothing. "Create a new
/// version" carries the choice.
#[tokio::test(flavor = "multi_thread")]
async fn an_existing_piece_is_offered_and_a_new_version_carries_the_choice() {
    let start = Start::new().await;
    let id = deck(&start.library, None, "page").await;
    let pool = start.library.state.pool().unwrap();
    sqlx::query("UPDATE jobs SET input=json_set(input,'$.video_id','L_Guz73e6fw') WHERE id=(SELECT job_id FROM generations WHERE id=?)").bind(&id).execute(&pool).await.unwrap();
    let before = start.jobs().await.len();
    let http = Http::start(&start.library);
    let url = "https://www.youtube.com/watch?v=L_Guz73e6fw";
    let video = json!({"format": "upright", "voice": false});
    // An existing piece is answered whatever can be made here.
    start.steps.set("browser", Act::Fail("browser_missing"));
    let (status, value) = http.post_json("/api/jobs", json!({"url": url, "video": video})).await;
    assert_eq!((status, value["existing"][0]["id"].as_str(), &value["job"]), (201, Some(id.as_str()), &Value::Null), "{value}");
    let (status, value) = http.post_json("/api/jobs", json!({"url": url, "video": video, "regenerate": true})).await;
    assert_eq!((status, value["code"].as_str()), (409, Some("browser_missing")), "{value}");
    assert_eq!(start.jobs().await.len(), before);
    start.steps.set("browser", Act::Work);
    let (status, value) = http.post_json("/api/jobs", json!({"url": url, "video": video, "regenerate": true})).await;
    assert_eq!((status, &value["job"]["input"]["video"]), (201, &json!({"format": "upright", "voice": false, "voice_service": "gemini", "voice_approved": false})), "{value}");
    let (status, value) = http.post_json("/api/jobs", json!({"url": url, "regenerate": true, "video": null})).await;
    assert_eq!((status, value["job"]["input"].get("video")), (201, None), "{value}");
    let (status, value) = http.post_json("/api/jobs", json!({"url": url, "video": {"format": "tall", "voice": false}})).await;
    assert_eq!((status, &value["fields"]), (422, &json!(["body.video.format"])), "{value}");
}

/// The other ways in carry the same choice: an uploaded recording, a recording read in place, and a chosen transcript.
#[tokio::test(flavor = "multi_thread")]
async fn every_import_keeps_the_choice() {
    let media = Media::new();
    let mut library = local_library().await;
    library.state.video = StepSet::of(VideoStandIn::new("http://127.0.0.1:9", Some(KEY)));
    library.state.local_files.set_desktop(true);
    let wanted = json!({"format": "upright", "voice": true, "voice_service": "gemini", "voice_approved": true});
    let path = media.video("talk.mkv", 440);
    let (status, value) = upload_audio(
        &library,
        "talk.mkv",
        &std::fs::read(&path).unwrap(),
        &[("recording_type", "meeting"), ("video_json", r#"{"format":"upright","voice":true}"#), ("paid_usage_approved", "true")],
    )
    .await;
    assert_eq!((status, &value["job"]["input"]["video"]), (StatusCode::CREATED, &wanted), "{value}");
    let (_, value) = approve(&library, value["job"]["id"].as_str().unwrap(), json!({"approved": true})).await;
    assert_eq!(value["input"]["video"], wanted, "the approval lost the choice");

    let http = Http::start(&library);
    let notes = media.folder.join("notes.srt");
    std::fs::write(&notes, chart_srt()).unwrap();
    for path in [path, notes] {
        let handle = choose(&library, &path);
        let video = json!({"format": "upright", "voice": true});
        let (status, value) = http.post_json("/api/local-import", json!({"handle": handle, "recording_type": "meeting", "video": {"format": "no", "voice": true}})).await;
        assert_eq!((status, &value["fields"]), (422, &json!(["body.video.format"])), "{value}");
        let (status, value) = http.post_json("/api/local-import", json!({"handle": handle, "recording_type": "meeting", "video": video})).await;
        assert_eq!((status, value["code"].as_str()), (409, Some("paid_approval")), "{value}");
        let (status, value) = http.post_json("/api/local-import", json!({"handle": handle, "recording_type": "meeting", "video": video, "paid_usage_approved": true})).await;
        assert_eq!((status, &value["job"]["input"]["video"]), (201, &wanted), "a refusal of the form keeps the file: {value}");
    }
}
