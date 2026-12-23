//! Change summary-video, task T3: the video job and its API, with the fixture provider, a stand-in for the voice service
//! (`test_voice_service`) and one for the browser, FFmpeg and the drawing (`test_video`). No program is started, and
//! nothing leaves this computer.

use std::sync::{Arc, Mutex};

use super::*;
use crate::test_video::{Act, VideoStandIn};
use crate::test_voice_service::{Answer, VoiceStandIn};
use crate::video::job::StepSet;
use crate::worker::screen_step::ScreenSeams;

const KEY: &str = "voice-key-of-a-test";

/// A library with one finished piece of five units, and the stand-ins.
struct Studio {
    library: Library,
    id: String,
    folder: PathBuf,
    steps: Arc<VideoStandIn>,
    voice: VoiceStandIn,
    /// The titles of the answers that the text AI was asked for.
    asked: Arc<Mutex<Vec<String>>>,
    /// The answers of the text AI to the next script requests, instead of the fixture's.
    scripts: Arc<Mutex<Vec<Value>>>,
}

impl Studio {
    async fn new() -> Self {
        Self::with("page", None).await
    }

    async fn with(output: &str, look: Option<&str>) -> Self {
        let mut library = library().await;
        let voice = VoiceStandIn::start();
        let steps = VideoStandIn::new(&voice.address, Some(KEY));
        library.state.video = StepSet::of(steps.clone());
        let id = deck(&library, look, output).await;
        let folder = deck_folder(&library, &id);
        Self { library, id, folder, steps, voice, asked: Arc::default(), scripts: Arc::default() }
    }

    fn pool(&self) -> SqlitePool {
        self.library.state.pool().unwrap()
    }

    async fn post(&self, body: Value) -> (StatusCode, Value) {
        body_of(video::routes::make(State(self.library.state.clone()), RoutePath(self.id.clone()), Json(body)).await).await
    }

    /// Queues a video and gives the id of its job.
    async fn queue(&self, body: Value) -> String {
        let (status, value) = self.post(body).await;
        assert_eq!(status, StatusCode::CREATED, "{value}");
        value["job"]["id"].as_str().unwrap().to_string()
    }

    async fn status(&self) -> Value {
        body_of(video::routes::status(State(self.library.state.clone()), RoutePath(self.id.clone())).await).await.1
    }

    fn seams(&self) -> ScreenSeams {
        let (asked, scripts) = (self.asked.clone(), self.scripts.clone());
        let mut seams = ScreenSeams::app();
        seams.ai = Some(Arc::new(move |prompt, schema| {
            asked.lock().unwrap().push(schema["title"].as_str().unwrap_or("?").to_string());
            let mut scripts = scripts.lock().unwrap();
            if schema["title"] == "VideoScript" && !scripts.is_empty() {
                return scripts.remove(0);
            }
            fixture_provider::semantic_response(prompt, schema).unwrap_or_else(|| json!({}))
        }));
        seams
    }

    /// Runs the next job of the queue.
    async fn run(&self) -> bool {
        worker::run_next_job_with(self.library.state.clone(), self.seams()).await
    }

    async fn job(&self, id: &str) -> Value {
        job_row(&self.pool(), id).await.unwrap().unwrap()
    }

    /// Queues a video, runs its job and gives the job as it ended.
    async fn made(&self, body: Value) -> Value {
        let id = self.queue(body).await;
        assert!(self.run().await);
        self.job(&id).await
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn video(&self, name: &str) -> PathBuf {
        self.folder.join("video").join(name)
    }

    fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.video(name)).unwrap_or_default()
    }

    /// The names in the folder of a job.
    fn left_in(&self, job: &str) -> Vec<String> {
        names(&self.library.root.join("jobs").join(job))
    }
}

/// The names of the files and folders in a folder, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(folder).into_iter().flatten().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Every file directly in the folder of a piece, with its bytes: the saved records and the page.
fn records(folder: &Path) -> Vec<(String, Vec<u8>)> {
    names(folder).into_iter().filter(|name| folder.join(name).is_file()).map(|name| (name.clone(), std::fs::read(folder.join(name)).unwrap())).collect()
}

fn silent(format: &str) -> Value {
    json!({"format": format, "voice": false})
}

fn spoken(format: &str) -> Value {
    json!({"format": format, "voice": true, "paid_usage_approved": true})
}

/// AC-V02, AC-V20 (silent), AC-V26: one script request and nothing else is asked for; the saved records keep their bytes.
/// The second format is made from the saved script with no request at all, and a video with the voice off asks for no voice.
#[tokio::test(flavor = "multi_thread")]
async fn a_video_is_made_from_the_saved_records_with_one_script_request() {
    let studio = Studio::new().await;
    let before = records(&studio.folder);
    let (status, value) = studio.post(silent("upright")).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    let input = &value["job"]["input"];
    assert_eq!((input["kind"].as_str(), input["generation_id"].as_str(), input["format"].as_str()), (Some("video"), Some(studio.id.as_str()), Some("upright")));
    assert_eq!((input["voice"].as_bool(), input["rewrite"].as_bool(), input["voice_approved"].as_bool()), (Some(false), Some(false), Some(false)));
    assert_eq!((value["job"]["state"].as_str(), input["title"].as_str()), (Some("queued"), Some("Rang cà phê")));
    let id = value["job"]["id"].as_str().unwrap().to_string();

    assert!(studio.run().await);
    let job = studio.job(&id).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!((job["generation_id"].as_str(), job["progress"]["step"].as_str()), (Some(studio.id.as_str()), Some("save")));
    assert_eq!(studio.asked(), ["VideoScript"]);
    assert_eq!(studio.steps.seen(), ["ffmpeg", "draw", "mux"]);
    assert_eq!(records(&studio.folder), before, "the saved records changed");
    assert!(studio.text("upright.mp4").starts_with("stand-in video upright silent "), "{}", studio.text("upright.mp4"));
    assert_eq!(names(&studio.folder.join("video")), ["script.json", "upright.mp4", "videos.json"]);

    let job = studio.made(silent("wide")).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!(studio.asked(), ["VideoScript"], "the second format asked the AI again");
    assert!(studio.voice.seen().is_empty(), "a silent video asked for a voice");
    let status = studio.status().await;
    for format in ["upright", "wide"] {
        let made = &status["videos"][format];
        assert_eq!((made["voice"].as_bool(), made["look"].as_str()), (Some(false), Some("forest")), "{status}");
        assert_eq!(made["bytes"].as_u64(), Some(studio.video(&format!("{format}.mp4")).metadata().unwrap().len()));
        assert!(made["seconds"].as_f64().unwrap() > 18.0, "{status}");
        assert!(made["url"].as_str().unwrap().starts_with(&format!("/api/generations/{}/video/{format}", studio.id)));
    }
    assert_eq!((status["script"].as_bool(), status["job"]["state"].as_str(), status["job"]["format"].as_str()), (Some(true), Some("complete"), Some("wide")));
    let generations: i64 = sqlx::query("SELECT count(*) FROM generations").fetch_one(&studio.pool()).await.unwrap().get(0);
    assert_eq!(generations, 1, "a video publishes no library page");
}

async fn job_count(studio: &Studio) -> i64 {
    sqlx::query("SELECT count(*) FROM jobs WHERE json_extract(input,'$.kind')='video'").fetch_one(&studio.pool()).await.unwrap().get(0)
}

/// AC-V29, AC-V12: a request that cannot be done is refused before there is a job, with its reason: no yes for the paid
/// voice (a subscription text AI is not a yes), no key, no browser. The standing setting is a yes.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_cannot_be_done_is_refused_and_queues_nothing() {
    let mut studio = Studio::new().await;
    assert_eq!(saved_settings(&studio.library).await["provider"], "codex");
    let (status, value) = studio.post(json!({"format": "upright", "voice": true})).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("paid_approval")), "{value}");
    assert!(value["detail"].as_str().unwrap().contains("Gemini"), "{value}");
    studio.library.state.video = StepSet::of(VideoStandIn::new(&studio.voice.address, None));
    let (status, value) = studio.post(spoken("upright")).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("voice_not_set_up")), "{value}");
    let old = VideoStandIn::new(&studio.voice.address, Some(KEY));
    old.set("browser", Act::Fail("browser_old"));
    studio.library.state.video = StepSet::of(old);
    let (status, value) = studio.post(silent("upright")).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("browser_old")), "{value}");
    let (_, value) = body_of(video::routes::available(State(studio.library.state.clone())).await).await;
    assert_eq!(value, json!({"available": false, "reason": "browser_old", "browser": null, "voice": {"ready": true, "service": "Gemini"}}));
    studio.library.state.video = StepSet::of(studio.steps.clone());
    let (_, value) = body_of(video::routes::available(State(studio.library.state.clone())).await).await;
    assert_eq!(value, json!({"available": true, "reason": null, "browser": "159.0.0.0", "voice": {"ready": true, "service": "Gemini"}}));
    let of_the_piece = studio.status().await;
    assert_eq!((of_the_piece["available"].as_bool(), of_the_piece["voice"]["service"].as_str()), (Some(true), Some("Gemini")), "{of_the_piece}");
    for (body, field) in [
        (json!({"voice": false}), "body.format"),
        (json!({"format": "square", "voice": false}), "body.format"),
        (json!({"format": "wide"}), "body.voice"),
        (json!({"format": "wide", "voice": "yes please"}), "body.voice"),
        (json!({"format": "wide", "voice": false, "path": "x"}), "body.path"),
        (json!({"format": "wide", "voice": false, "rewrite": "maybe"}), "body.rewrite"),
        (json!([]), "body"),
    ] {
        let (status, value) = studio.post(body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(value["fields"].as_array().unwrap().contains(&json!(field)), "{body}: {value}");
    }
    assert_eq!(job_count(&studio).await, 0, "a refused request left a job");

    let (status, _) = put_settings(&studio.library, json!({"allow_paid_llm": true})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, value) = studio.post(json!({"format": "upright", "voice": true})).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    assert_eq!(value["job"]["input"]["voice_approved"], false, "a yes that nobody gave was saved as given");
}

/// The rule of "add slides": a text AI that can charge needs the yes too, because the script is an AI request.
#[tokio::test(flavor = "multi_thread")]
async fn a_paid_text_ai_needs_the_yes_for_the_script() {
    let studio = Studio::new().await;
    let mut preferences = Value::Object(default_settings());
    preferences["provider"] = json!("deepseek");
    sqlx::query("UPDATE jobs SET input=?").bind(json!({"kind": "import", "preferences": preferences}).to_string()).execute(&studio.pool()).await.unwrap();
    let (status, value) = studio.post(silent("wide")).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("Approve API use for this page before continuing. Hosted providers may charge.")));
    let (status, value) = studio.post(json!({"format": "wide", "voice": false, "paid_usage_approved": true})).await;
    assert_eq!((status, value["job"]["input"]["preferences"]["provider"].as_str()), (StatusCode::CREATED, Some("deepseek")), "{value}");
}

/// AC-V20, AC-V28 (job): every scene with words gets its clip, the times follow the clips, and the second format asks
/// neither the AI nor the voice service.
#[tokio::test(flavor = "multi_thread")]
async fn a_spoken_video_asks_once_for_each_scene_and_the_second_format_for_nothing() {
    let studio = Studio::new().await;
    let job = studio.made(spoken("upright")).await;
    assert_eq!(job["state"], "complete", "{job}");
    let script: Value = serde_json::from_str(&studio.text("script.json")).unwrap();
    let says: Vec<&str> = script["scenes"].as_array().unwrap().iter().filter_map(|scene| scene["say"].as_str()).filter(|say| !say.is_empty()).collect();
    let mut different: Vec<&str> = Vec::new();
    says.iter().for_each(|say| if !different.contains(say) { different.push(say) });
    let words: Vec<String> = studio.voice.seen().iter().map(|seen| seen.words().to_string()).collect();
    assert_eq!(words, different, "one request for each clip that is missing");
    let show = &studio.steps.shows()[0];
    let seconds = show["frames"].as_f64().unwrap() / 30.0;
    assert_eq!(studio.steps.seen(), ["ffmpeg".to_string(), "sound".into(), format!("sound of {} clips, {seconds:.3} s", says.len()), "draw".into(), "mux".into()]);
    assert!(studio.text("upright.mp4").contains(" voice "));
    assert_eq!(studio.status().await["videos"]["upright"]["voice"], true);

    let job = studio.made(spoken("wide")).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!((studio.asked().len(), studio.voice.seen().len()), (1, words.len()), "the second format was paid for");
    assert_eq!(studio.steps.shows()[1]["frames"], show["frames"]);
    // A silent video of the same script has only the reading times.
    let job = studio.made(silent("upright")).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert!(studio.steps.shows()[2]["frames"].as_u64() <= show["frames"].as_u64());
    assert_eq!((studio.asked().len(), studio.voice.seen().len()), (1, words.len()));
}

/// AC-V29: what the request was allowed to do is looked at again when the job runs. The standing setting that let it in
/// is off by then, and nobody said yes: the job stops before the script, which is an AI request too.
#[tokio::test(flavor = "multi_thread")]
async fn a_standing_yes_that_was_taken_back_pays_for_nothing() {
    let studio = Studio::new().await;
    put_settings(&studio.library, json!({"allow_paid_llm": true})).await;
    let id = studio.queue(json!({"format": "upright", "voice": true})).await;
    put_settings(&studio.library, json!({"allow_paid_llm": false})).await;
    assert!(studio.run().await);
    let job = studio.job(&id).await;
    assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some("paid_approval")), "{job}");
    assert!(studio.asked().is_empty() && studio.voice.seen().is_empty());
}

/// What can fail without cost comes before everything that costs: no browser, no FFmpeg, no key.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_tool_is_found_before_anything_is_paid_for() {
    let mut studio = Studio::new().await;
    for (step, code) in [("browser", "browser_missing"), ("ffmpeg", "ffmpeg_missing")] {
        let id = studio.queue(spoken("upright")).await;
        studio.steps.set(step, Act::Fail(code));
        assert!(studio.run().await);
        studio.steps.set(step, Act::Work);
        let job = studio.job(&id).await;
        assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some(code)), "{job}");
    }
    let id = studio.queue(spoken("upright")).await;
    studio.library.state.video = StepSet::of(VideoStandIn::new(&studio.voice.address, None));
    assert!(studio.run().await);
    assert_eq!(studio.job(&id).await["error"]["code"], "voice_not_set_up");
    assert!(studio.asked().is_empty(), "the script was asked for");
    assert!(studio.voice.seen().is_empty(), "the voice was asked for");
    assert!(!studio.folder.join("video").exists());
}

/// AC-V03: a script that the check refuses twice ends the job; the message names the scene, and there is no clip and no
/// video.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_refused_twice_ends_the_job_before_the_voice() {
    let studio = Studio::new().await;
    let bad = json!({"scenes": [{"kind": "hook", "unit_ids": [], "texts": {"line": "<b>Nhiệt</b>"}, "say": "Nhiệt"}]});
    *studio.scripts.lock().unwrap() = vec![bad.clone(), bad];
    let job = studio.made(spoken("upright")).await;
    assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some("script_refused")), "{job}");
    assert!(job["error"]["message"].as_str().unwrap().contains("scene 1"), "{job}");
    assert_eq!(studio.asked(), ["VideoScript", "VideoScript"], "one request and at most one correction");
    assert!(studio.voice.seen().is_empty() && !studio.video("script.json").exists() && !studio.video("upright.mp4").exists());
}

async fn retry(studio: &Studio, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(retry_job(State(studio.library.state.clone()), RoutePath(id.to_string()), Json(body)).await).await
}

/// AC-V29, plan section 3.5: a clip whose call may have been paid for is asked for again only by a person. The app's own
/// next job stops at the mark; `again` asks for that clip and the ones after it, and never for the good ones. A video
/// without voice needs none of them.
#[tokio::test(flavor = "multi_thread")]
async fn only_try_again_asks_for_a_clip_that_may_be_paid_for() {
    let studio = Studio::new().await;
    studio.voice.answer_next([Answer::Tone, Answer::Drop]);
    let first = studio.made(spoken("upright")).await;
    assert_eq!((first["state"].as_str(), first["error"]["code"].as_str()), (Some("failed"), Some("voice_unknown")), "{first}");
    assert!(first["input"].get("press").is_none(), "nobody pressed Try again");
    assert_eq!(studio.voice.seen().len(), 2);
    let job = studio.made(spoken("upright")).await;
    assert_eq!((job["error"]["code"].as_str(), studio.voice.seen().len()), (Some("voice_unknown"), 2), "the app paid again by itself");

    // Without the voice there is a video, with no more requests.
    let job = studio.made(silent("upright")).await;
    assert_eq!((job["state"].as_str(), studio.voice.seen().len()), (Some("complete"), 2), "{job}");

    let mut again = spoken("upright");
    again["again"] = json!(true);
    let job = studio.made(again).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!(job["input"]["press"].as_str().map(str::len), Some(32), "{job}");
    let words: Vec<String> = studio.voice.seen().iter().map(|seen| seen.words().to_string()).collect();
    assert_eq!(words[1], words[2], "the clip with the mark is asked for once more");
    assert!(!words[2..].contains(&words[0]), "a good clip was asked for again: {words:?}");
    assert_eq!(studio.asked().len(), 1, "the script is the saved one");
}

/// The existing "retry" of a job is a press too. Its id is new for each press and is saved before the job can run: a job
/// that goes on after a crash holds the same id, and does not pay again.
#[tokio::test(flavor = "multi_thread")]
async fn a_press_is_saved_with_the_job_and_pays_once() {
    let studio = Studio::new().await;
    studio.voice.answer_next([Answer::Drop, Answer::Drop, Answer::Drop]);
    let id = studio.queue(spoken("upright")).await;
    assert!(studio.run().await);
    assert_eq!(studio.job(&id).await["error"]["code"], "voice_unknown");
    let (status, value) = retry(&studio, &id, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let press = value["input"]["press"].as_str().unwrap().to_string();
    assert!(studio.run().await);
    assert_eq!((studio.job(&id).await["error"]["code"].as_str(), studio.voice.seen().len()), (Some("voice_unknown"), 2));
    // The app ended in that paid call, and the job goes on at the next start.
    sqlx::query("UPDATE jobs SET state='rendering', error=NULL, lease_owner='gone', lease_until=1 WHERE id=?").bind(&id).execute(&studio.pool()).await.unwrap();
    assert!(studio.run().await);
    let job = studio.job(&id).await;
    assert_eq!((job["error"]["code"].as_str(), job["input"]["press"].as_str(), studio.voice.seen().len()), (Some("voice_unknown"), Some(press.as_str()), 2), "{job}");
    // The next press has another id and asks again.
    let (_, value) = retry(&studio, &id, json!({})).await;
    assert_ne!(value["input"]["press"].as_str(), Some(press.as_str()));
    assert!(studio.run().await);
    assert_eq!(studio.voice.seen().len(), 3);
}

/// "Try again" does not make a yes: a job that only the standing setting let in needs a yes when the setting is off.
#[tokio::test(flavor = "multi_thread")]
async fn try_again_asks_for_the_yes_that_was_never_given() {
    let studio = Studio::new().await;
    put_settings(&studio.library, json!({"allow_paid_llm": true})).await;
    let id = studio.queue(json!({"format": "upright", "voice": true})).await;
    put_settings(&studio.library, json!({"allow_paid_llm": false})).await;
    assert!(studio.run().await);
    let (status, value) = retry(&studio, &id, json!({})).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("paid_approval")), "{value}");
    assert_eq!(studio.job(&id).await["state"], "failed");
    let (status, value) = retry(&studio, &id, json!({"paid_usage_approved": true})).await;
    assert_eq!((status, value["input"]["voice_approved"].as_bool()), (StatusCode::OK, Some(true)), "{value}");
    assert!(studio.run().await);
    assert_eq!(studio.job(&id).await["state"], "complete");
}
