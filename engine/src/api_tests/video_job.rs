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
    /// The whole text of each of those requests.
    prompts: Arc<Mutex<Vec<String>>>,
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
        Self { library, id, folder, steps, voice, asked: Arc::default(), prompts: Arc::default(), scripts: Arc::default() }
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
        let (asked, prompts, scripts) = (self.asked.clone(), self.prompts.clone(), self.scripts.clone());
        let mut seams = ScreenSeams::app();
        seams.ai = Some(Arc::new(move |prompt, schema| {
            asked.lock().unwrap().push(schema["title"].as_str().unwrap_or("?").to_string());
            prompts.lock().unwrap().push(prompt.to_string());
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
    assert_eq!(value, json!({"available": false, "reason": "browser_old", "browser": null, "voice": {"ready": true, "service": "Gemini", "id": "gemini"}}));
    studio.library.state.video = StepSet::of(studio.steps.clone());
    let (_, value) = body_of(video::routes::available(State(studio.library.state.clone())).await).await;
    assert_eq!(value, json!({"available": true, "reason": null, "browser": "159.0.0.0", "voice": {"ready": true, "service": "Gemini", "id": "gemini"}}));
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

/// Starts the next job on its own task and waits until the stand-in reaches a step.
async fn started(studio: &Studio, step: &str) -> tokio::task::JoinHandle<bool> {
    let already = studio.steps.seen().iter().filter(|seen| *seen == step).count();
    let running = tokio::spawn(worker::run_next_job_with(studio.library.state.clone(), studio.seams()));
    for _ in 0..500 {
        if studio.steps.seen().iter().filter(|seen| *seen == step).count() > already {
            return running;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("the job did not reach {step}: {:?}", studio.steps.seen());
}

async fn cancel(studio: &Studio, id: &str) -> StatusCode {
    cancel_job(State(studio.library.state.clone()), RoutePath(id.to_string())).await.status()
}

/// One at a time (AC-V01): while a video of the piece waits or runs, a second request gets a message and no job, also
/// when two requests come at the same moment, and so does "Try again" of an older one.
#[tokio::test(flavor = "multi_thread")]
async fn one_video_of_a_piece_at_a_time() {
    let studio = Studio::new().await;
    studio.steps.set("draw", Act::Fail("drawing_stopped"));
    let failed = studio.made(silent("upright")).await;
    assert_eq!(failed["state"], "failed", "{failed}");
    let answers = tokio::join!(studio.post(silent("upright")), studio.post(silent("wide")), studio.post(silent("wide")));
    let mut statuses = [answers.0 .0, answers.1 .0, answers.2 .0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT, StatusCode::CONFLICT]);
    let (status, value) = studio.post(silent("wide")).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("running")), "{value}");
    assert_eq!(job_count(&studio).await, 2);
    let (status, value) = retry(&studio, failed["id"].as_str().unwrap(), json!({})).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("running")), "{value}");
    assert_eq!(studio.job(failed["id"].as_str().unwrap()).await["state"], "failed");

    // The same while it runs, and after its row says "cancelled" but its worker still works.
    studio.steps.set("draw", Act::Wait);
    let running = started(&studio, "draw").await;
    assert_eq!(studio.post(silent("wide")).await.0, StatusCode::CONFLICT);
    let id = studio.status().await["job"]["id"].as_str().unwrap().to_string();
    sqlx::query("UPDATE jobs SET state='cancelled' WHERE id=?").bind(&id).execute(&studio.pool()).await.unwrap();
    assert_eq!(studio.post(silent("wide")).await.0, StatusCode::CONFLICT);
    studio.steps.set("draw", Act::Work);
    assert!(running.await.unwrap());
    assert_eq!(studio.post(silent("wide")).await.0, StatusCode::CREATED);
}

/// AC-V10: Cancel ends the drawing and leaves no part of a video; the good one of the same format is still there.
#[tokio::test(flavor = "multi_thread")]
async fn cancel_and_failure_leave_no_part_and_keep_the_earlier_video() {
    let studio = Studio::new().await;
    assert_eq!(studio.made(spoken("upright")).await["state"], "complete");
    let good = studio.text("upright.mp4");
    let list = studio.text("videos.json");
    let paid = studio.voice.seen().len();
    let folder = names(&studio.folder.join("video"));

    studio.steps.set("draw", Act::Wait);
    let id = studio.queue(silent("upright")).await;
    let running = started(&studio, "draw").await;
    assert!(studio.left_in(&id).contains(&"pictures.h264".to_string()), "the unfinished drawing is in the folder of the job");
    assert_eq!(cancel(&studio, &id).await, StatusCode::OK);
    assert!(running.await.unwrap());
    assert_eq!(studio.job(&id).await["state"], "cancelled");
    assert!(studio.left_in(&id).is_empty(), "{:?}", studio.left_in(&id));

    // A drawing that fails, one of the wrong length, and a file that fails.
    for (step, code) in [("draw", "browser_lacks_feature"), ("mux", "drawing_wrong_length"), ("sound", "sound_bad")] {
        studio.steps.set("draw", Act::Work);
        studio.steps.set(step, Act::Fail(code));
        let job = studio.made(spoken("upright")).await;
        studio.steps.set(step, Act::Work);
        assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some(code)), "{job}");
        assert!(studio.left_in(job["id"].as_str().unwrap()).is_empty());
        let shown = studio.status().await;
        assert_eq!((shown["job"]["state"].as_str(), shown["job"]["error"]["code"].as_str()), (Some("failed"), Some(code)), "{shown}");
        assert_eq!(shown["videos"]["upright"]["voice"], true, "the earlier video is not offered");
    }
    studio.steps.set("draw", Act::Short);
    let job = studio.made(silent("upright")).await;
    studio.steps.set("draw", Act::Work);
    assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some("drawing_wrong_length")), "{job}");
    assert_eq!((studio.text("upright.mp4"), studio.text("videos.json")), (good, list));
    assert_eq!(names(&studio.folder.join("video")), folder);
    assert_eq!((studio.asked().len(), studio.voice.seen().len()), (1, paid), "a repeat after a failed drawing was paid for");
}

/// The voice service's own "wait" codes must not make the worker ask again by itself: the calls cost money.
#[tokio::test(flavor = "multi_thread")]
async fn the_worker_never_repeats_a_paid_step_by_itself() {
    let studio = Studio::new().await;
    for answer in [Answer::Status(429), Answer::Status(503), Answer::Cut] {
        studio.voice.answer_next([answer.clone()]);
        let mut body = spoken("upright");
        body["again"] = json!(true);
        let job = studio.made(body).await;
        assert_eq!(job["state"], "failed", "{answer:?}: {job}");
        assert!(!studio.run().await, "{answer:?} left something in the queue");
    }
    assert_eq!(studio.asked().len(), 1);
}

/// A person who helps sees which refusal it was: the job keeps the service, the status and the service's own code, and
/// nothing else of the answer. The person is told what to do, and the app does not ask again.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_keeps_the_code_of_a_refusal_and_none_of_its_words() {
    let studio = Studio::new().await;
    let refusal = |status: u16, code: &str| Answer::Refusal(status, json!({"error": {"code": code, "message": format!("SERVICE WORDS {KEY}")}}).to_string().into_bytes());
    for (answer, code, kept) in [
        (refusal(429, "quota_exceeded"), "voice_limit_day", json!({"service": "Gemini", "status": 429, "code": "quota_exceeded"})),
        (refusal(429, "rate_limit_exceeded"), "voice_limit_short", json!({"service": "Gemini", "status": 429, "code": "rate_limit_exceeded"})),
        (refusal(402, "not a code"), "voice_limit", json!({"service": "Gemini", "status": 402})),
    ] {
        studio.voice.answer_next([answer]);
        let asked = studio.voice.seen().len();
        let job = studio.made(spoken("upright")).await;
        assert_eq!((job["state"].as_str(), job["error"]["code"].as_str(), &job["error"]["diagnostics"]), (Some("failed"), Some(code), &kept), "{job}");
        let error = job["error"].to_string();
        assert!(!error.contains("SERVICE") && !error.contains(KEY), "{error}");
        assert!(!studio.run().await, "something is left in the queue");
        assert_eq!(studio.voice.seen().len(), asked + 1);
        assert!(!studio.left_in(job["id"].as_str().unwrap()).iter().any(|name| std::fs::read(studio.library.root.join("jobs").join(job["id"].as_str().unwrap()).join(name)).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains("SERVICE"))));
    }
}

/// A wait of the text AI keeps today's behaviour, and it is safe: the script comes before every paid call, so nothing has
/// been paid for when it fails.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_ai_that_must_wait_fails_before_the_voice() {
    #[derive(Debug)]
    struct Code(String);
    impl From<crate::providers::ProviderError> for Code {
        fn from(error: crate::providers::ProviderError) -> Self {
            Self(error.code)
        }
    }
    impl From<video::VideoError> for Code {
        fn from(error: video::VideoError) -> Self {
            Self(format!("video {}", error.code))
        }
    }
    let studio = Studio::new().await;
    let work = studio.library.root.join("jobs").join("work");
    std::fs::create_dir_all(&work).unwrap();
    let input = json!({"kind": "video", "generation_id": studio.id, "format": "wide", "voice": true, "voice_approved": true});
    let cancelled: crate::providers::Cancelled = Arc::new(|| false);
    let ended = video::job::run::<Code>(&video::job::Job {
        pool: &studio.pool(),
        storage: &studio.library.state.storage(),
        input: &input,
        work: &work,
        steps: studio.steps.as_ref(),
        cancelled: &cancelled,
        say: &|_, _, _| {},
        provider: &|| Err(crate::providers::ProviderError::new("rate_limit", "Wait.").into()),
    })
    .await;
    assert_eq!(ended.unwrap_err().0, "rate_limit");
    assert!(studio.voice.seen().is_empty() && !studio.video("script.json").exists());
}

/// Puts a job back as a crash leaves it: still running, with a lease that ended.
async fn crashed(studio: &Studio, id: &str) {
    sqlx::query("UPDATE jobs SET state='rendering', generation_id=NULL, lease_owner='gone', lease_until=1 WHERE id=?").bind(id).execute(&studio.pool()).await.unwrap();
}

/// A crash while the video is saved: the file is there and the list is not, or the file is still in the folder of the job,
/// or only the job's row is behind. The next run ends the save and draws nothing again.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_while_saving_is_put_right_without_a_new_drawing() {
    let studio = Studio::new().await;
    assert_eq!(studio.made(silent("upright")).await["state"], "complete");
    let old_list = studio.text("videos.json");
    let job = studio.made(spoken("upright")).await;
    let id = job["id"].as_str().unwrap();
    let (list, bytes, steps) = (studio.text("videos.json"), studio.text("upright.mp4"), studio.steps.seen());
    let work = studio.library.root.join("jobs").join(id);
    // 1. The file moved, the list did not follow. Until the next run no wrong entry is offered.
    std::fs::write(studio.video("videos.json"), &old_list).unwrap();
    crashed(&studio, id).await;
    assert!(studio.status().await["videos"].as_object().unwrap().is_empty(), "the list describes another file");
    assert!(studio.run().await);
    assert_eq!((studio.job(id).await["state"].as_str(), studio.text("videos.json")), (Some("complete"), list.clone()));
    // 2. The file is ready and did not move.
    std::fs::rename(studio.video("upright.mp4"), work.join("upright.mp4")).unwrap();
    std::fs::write(studio.video("videos.json"), &old_list).unwrap();
    crashed(&studio, id).await;
    assert!(studio.run().await);
    assert_eq!((studio.text("videos.json"), studio.text("upright.mp4")), (list.clone(), bytes.clone()));
    // 3. All is saved, only the row is behind.
    crashed(&studio, id).await;
    assert!(studio.run().await);
    assert_eq!((studio.job(id).await["state"].as_str(), studio.text("videos.json")), (Some("complete"), list));
    assert_eq!(studio.steps.seen(), steps, "something was made again");
    // 4. A crash in the drawing: a part is left, and the job draws again from the start.
    std::fs::remove_file(work.join("finished.json")).unwrap();
    std::fs::write(work.join("pictures.h264"), "part").unwrap();
    std::fs::write(work.join("upright.mp4"), "part").unwrap();
    crashed(&studio, id).await;
    assert!(studio.run().await);
    assert_eq!((studio.job(id).await["state"].as_str(), studio.text("upright.mp4")), (Some("complete"), bytes));
    assert_eq!(studio.asked().len(), 1);
}

/// AC-V20, spec section 9: "Write a new script" takes the old script, clips and videos away, but only when the new script
/// passed its check. A drawing that fails after it, and "Try again", use the new script and write no third one.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_script_replaces_the_old_one_only_when_it_is_good() {
    let studio = Studio::new().await;
    studio.made(spoken("upright")).await;
    studio.made(spoken("wide")).await;
    let everything = |studio: &Studio| {
        let own = studio.folder.join("video");
        let mut all = records(&own);
        all.extend(records(&own.join("voice")));
        all
    };
    let before = everything(&studio);
    let paid = studio.voice.seen().len();
    let mut rewrite = spoken("upright");
    rewrite["rewrite"] = json!(true);

    let bad = json!({"scenes": []});
    *studio.scripts.lock().unwrap() = vec![bad.clone(), bad];
    let job = studio.made(rewrite.clone()).await;
    assert_eq!(job["error"]["code"], "script_refused", "{job}");
    assert_eq!(everything(&studio), before, "a refused script took something away");
    assert_eq!(studio.asked().len(), 3);

    // The same script with other words to say in its first scene.
    let mut script: Value = serde_json::from_str(&studio.text("script.json")).unwrap();
    let scenes = script["scenes"].as_array_mut().unwrap();
    scenes.pop();
    for scene in scenes.iter_mut() {
        let scene = scene.as_object_mut().unwrap();
        scene.retain(|key, _| ["kind", "unit_ids", "texts", "say"].contains(&key.as_str()));
    }
    scenes[0]["say"] = json!("Cà phê thay đổi thế nào?");
    *studio.scripts.lock().unwrap() = vec![json!({ "scenes": scenes })];
    studio.steps.set("draw", Act::Fail("drawing_stopped"));
    let job = studio.made(rewrite).await;
    assert_eq!(job["error"]["code"], "drawing_stopped", "{job}");
    assert_eq!(studio.asked().len(), 4);
    assert!(studio.text("script.json").contains("Cà phê thay đổi thế nào?"));
    assert!(studio.status().await["videos"].as_object().unwrap().is_empty(), "a video of the old script is still offered");
    assert_eq!(names(&studio.folder.join("video")), ["script.json", "voice"]);
    let spoken_now = studio.voice.seen().len();
    assert_eq!(spoken_now, paid * 2, "the clips of the old script went with it");

    studio.steps.set("draw", Act::Work);
    let id = job["id"].as_str().unwrap();
    assert_eq!(retry(&studio, id, json!({})).await.0, StatusCode::OK);
    assert!(studio.run().await);
    assert_eq!(studio.job(id).await["state"], "complete");
    assert_eq!((studio.asked().len(), studio.voice.seen().len()), (4, spoken_now), "Try again wrote or read something again");
}

/// A saved script that cannot be used is never used and never replaced in silence: it is damaged, of an older version, or
/// the piece changed after it. The status says so, a request is refused before a job, and "Write a new script" helps.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_that_no_longer_fits_is_not_used_in_silence() {
    let studio = Studio::new().await;
    assert_eq!(studio.made(silent("upright")).await["state"], "complete");
    let good = studio.text("script.json");
    let id = studio.queue(silent("wide")).await;
    let mut other_words: Value = serde_json::from_str(&good).unwrap();
    other_words["scenes"][0]["texts"] = json!({"line": "<b>no</b>"});
    let mut other_units: Value = serde_json::from_str(&good).unwrap();
    other_units["scenes"][1]["unit_ids"] = json!(["a_unit_that_is_gone"]);
    for bad in ["{\"version\": 1, \"sce".to_string(), good.replacen("\"version\":1", "\"version\":0", 1), other_words.to_string(), other_units.to_string()] {
        assert_ne!(bad, good);
        std::fs::write(studio.video("script.json"), &bad).unwrap();
        let status = studio.status().await;
        assert_eq!((status["script"].as_bool(), status["script_outdated"].as_bool()), (Some(false), Some(true)), "{bad}");
        assert_eq!(status["videos"]["upright"]["voice"], false, "the saved video can still be watched");
    }
    assert!(studio.run().await);
    let job = studio.job(&id).await;
    assert_eq!((job["state"].as_str(), job["error"]["code"].as_str()), (Some("failed"), Some("script_refused")), "{job}");
    let (status, value) = studio.post(silent("wide")).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("script_refused")), "{value}");
    assert_eq!(studio.asked().len(), 1, "a new script was asked for in silence");
    let job = studio.made(json!({"format": "wide", "voice": false, "rewrite": true})).await;
    assert_eq!((job["state"].as_str(), studio.asked().len()), (Some("complete"), 2), "{job}");
    let status = studio.status().await;
    assert_eq!((status["script"].as_bool(), status["script_outdated"].as_bool()), (Some(true), Some(false)));
}

/// AC-V15: deleting the piece takes its script, clips and videos away, with the jobs that made them. One that runs is
/// stopped and leaves nothing behind.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_piece_takes_its_videos_and_stops_the_one_that_runs() {
    let studio = Studio::new().await;
    let done = studio.made(spoken("upright")).await;
    studio.steps.set("draw", Act::Wait);
    let id = studio.queue(silent("wide")).await;
    let running = started(&studio, "draw").await;
    let answer = delete_generation(State(studio.library.state.clone()), RoutePath(studio.id.clone())).await;
    assert_eq!(answer.status(), StatusCode::OK);
    assert!(!studio.folder.exists());
    assert!(!studio.library.root.join("jobs").join(done["id"].as_str().unwrap()).exists());
    let ended = tokio::time::timeout(std::time::Duration::from_secs(10), running).await;
    assert!(ended.expect("the running job was not stopped").unwrap());
    assert_eq!(studio.job(&id).await["state"], "cancelled");
    assert!(!studio.folder.exists(), "the job made the folder of the piece again");
    assert!(studio.left_in(&id).is_empty());
    assert_eq!(job_count(&studio).await, 1, "only the row of the stopped job is left, as with added slides");

    // A piece that goes while a clip is being saved. The job is held in a step until the late clip is there.
    let studio = Studio::new().await;
    studio.steps.set("ffmpeg", Act::Wait);
    let id = studio.queue(spoken("wide")).await;
    let running = started(&studio, "ffmpeg").await;
    sqlx::query("DELETE FROM generations WHERE id=?").bind(&studio.id).execute(&studio.pool()).await.unwrap();
    std::fs::remove_dir_all(&studio.folder).unwrap();
    let voice = studio.folder.join("video").join("voice");
    std::fs::create_dir_all(&voice).unwrap();
    std::fs::write(voice.join("late.wav"), "late").unwrap();
    studio.steps.set("ffmpeg", Act::Fail("ffmpeg_missing"));
    assert!(running.await.unwrap());
    assert_eq!(studio.job(&id).await["state"], "failed");
    assert!(!studio.folder.exists(), "a late clip kept the folder of a deleted piece");
}

/// AC-V15: a backup of the library holds the script, the clips and the videos.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_holds_the_videos() {
    let studio = Studio::new().await;
    studio.made(spoken("upright")).await;
    let answer = backup_library(State(studio.library.state.clone())).await;
    assert!(answer.status().is_success(), "{}", answer.status());
    let backups = studio.library.root.join("backups");
    let file = std::fs::File::open(backups.join(names(&backups).pop().unwrap())).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let held: Vec<String> = (0..archive.len()).map(|at| archive.by_index(at).unwrap().name().replace('\\', "/")).collect();
    for name in ["/video/upright.mp4", "/video/script.json", "/video/videos.json"] {
        assert!(held.iter().any(|held| held.ends_with(name)), "{name}: {held:?}");
    }
    assert!(held.iter().any(|held| held.contains("/video/voice/") && held.ends_with(".wav")), "{held:?}");
}

/// AC-V19: the piece is whole whatever becomes of its video, and a video job is not an import that a transcript can save.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_video_never_touches_the_piece() {
    let studio = Studio::with("lecture", Some("navy")).await;
    let before = records(&studio.folder);
    let row = || async { crate::generation_record(&studio.pool(), &studio.id).await.unwrap() };
    let saved = row().await;
    studio.steps.set("draw", Act::Fail("text_does_not_fit"));
    let job = studio.made(silent("wide")).await;
    assert_eq!(job["state"], "failed");
    assert_eq!((records(&studio.folder), row().await), (before, saved));
    let boundary = "x";
    let request = axum::http::Request::builder()
        .method("POST")
        .uri(format!("/api/jobs/{}/recover", job["id"].as_str().unwrap()))
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(axum::body::Body::from("--x--\r\n"))
        .unwrap();
    let multipart = <UploadForm as axum::extract::FromRequest<AppState>>::from_request(request, &studio.library.state).await.unwrap_or_else(|_| panic!("no form"));
    let answer = recover_import(State(studio.library.state.clone()), RoutePath(job["id"].as_str().unwrap().to_string()), multipart).await;
    let (status, value) = body_of(answer).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("A video uses no transcript. Try the video again.")));
}

/// AC-V09 (job): a deck's video has the look of the deck and the colours that the person changed in it; a page's has the
/// look of the settings.
#[tokio::test(flavor = "multi_thread")]
async fn the_video_has_the_look_of_its_piece() {
    let studio = Studio::with("lecture", Some("navy")).await;
    sqlx::query("INSERT INTO looks(id, changes, updated_at) VALUES('navy', ?, '')")
        .bind(json!({"light": {"brand": "#123456"}, "dark": {"brand": "#654321"}}).to_string())
        .execute(&studio.pool())
        .await
        .unwrap();
    put_settings(&studio.library, json!({"slide_theme": "maroon"})).await;
    studio.made(silent("wide")).await;
    let show = &studio.steps.shows()[0];
    assert_eq!((show["look"].as_str(), &show["colours"], show["format"].as_str()), (Some("navy"), &json!({"brand": "#123456"}), Some("wide")));
    let studio = Studio::new().await;
    put_settings(&studio.library, json!({"slide_theme": "maroon"})).await;
    studio.made(silent("wide")).await;
    let show = &studio.steps.shows()[0];
    assert_eq!((show["look"].as_str(), &show["colours"]), (Some("maroon"), &json!({})));
}

mod create;
mod file;
mod hidden;
mod music;
mod service;
mod whole;
