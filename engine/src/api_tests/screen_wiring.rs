//! Task F4b of change `video-analysis`: the screen step inside a YouTube job, through the real worker on a
//! fresh temporary library. Nothing here reaches a network, a real tool, a real model or a real key: the
//! tools layer and the picture provider are fixtures, and the pictures are drawn by code.

use super::*;
use crate::providers::{Cancelled, PictureAnswer, PictureLimits, Provider, ProviderError};
use crate::screen_fetch::FetchError;
use crate::screen_job::fake::{self, FakeTools, MARKER};
use crate::screen_job::ScreenTools;
use crate::worker::screen_step::ScreenSeams;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const VIDEO: &str = "L_Guz73e6fw";

/// The captions of a YouTube video as the downloader leaves them (dated, so every run is the same).
fn captions() -> Value {
    json!({
        "source_id": "fixture", "video_id": VIDEO, "title": "Screen step fixture", "language": "en",
        "origin": "authored_test_fixture", "retrieved_at": "2026-01-01T00:00:00+00:00",
        "snippets": [
            {"id": "s000001", "text": "Heat starts the roasting process. Greater heat increases reaction speed.", "start": 0, "end": 50, "timing_basis": "caption"},
            {"id": "s000002", "text": "Development time changes aroma. A longer roast can reduce some acidity, but coffee origin also matters.", "start": 60, "end": 110, "timing_basis": "caption"},
            {"id": "s000003", "text": "Light and dark roast are choices. Light roast preserves more origin character; dark roast brings stronger roast flavors.", "start": 120, "end": 170, "timing_basis": "caption"},
            {"id": "s000004", "text": "First apply heat, then observe color, then stop the roast. This is a simplified process, not a universal recipe.", "start": 180, "end": 230, "timing_basis": "caption"},
        ],
    })
}

/// Queues a job of this kind with its captions already fixed (as after a successful caption fetch).
async fn queued_job(library: &Library, kind: &str, video_id: Value, source: &Value) -> String {
    let pool = library.state.pool().unwrap();
    let input = json!({
        "kind": kind, "video_id": video_id, "url": format!("https://www.youtube.com/watch?v={VIDEO}"),
        "preferences": Value::Object(default_settings()),
    });
    let id = create_job_row(&pool, &input, "queued").await.unwrap();
    sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
        .bind(&id)
        .bind("source")
        .bind(serde_json::to_string(source).unwrap())
        .bind(utcnow())
        .execute(&pool)
        .await
        .unwrap();
    id
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn files_under(folder: &Path, relative: &str, found: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(folder).map(|entries| entries.flatten().collect()).unwrap_or_default();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = format!("{relative}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            files_under(&entry.path(), &format!("{name}/"), found);
        } else if name == "generation.json" {
            // Only the keys that do not depend on the clock.
            let record: Value = serde_json::from_slice(&std::fs::read(entry.path()).unwrap()).unwrap();
            for key in ["request_sizes", "fingerprint", "analysis_windows", "initial_analysis_windows", "source_hash",
                "limitations", "figures", "cached_stages", "source_snippets", "covered_snippets"] {
                found.push(format!("generation {key} {}", serde_json::to_string(&record[key]).unwrap()));
            }
        } else {
            found.push(format!("file {name} {}", sha(&std::fs::read(entry.path()).unwrap())));
        }
    }
}

/// What a finished job left: every file of its folder, every checkpoint, its row, and the settings. One line
/// each, so a difference names what changed.
async fn digest_lines(library: &Library, id: &str) -> Vec<String> {
    let pool = library.state.pool().unwrap();
    let mut lines = Vec::new();
    files_under(&artifact_dir(&library.state.storage(), id).unwrap(), "", &mut lines);
    let job = job_row(&pool, id).await.unwrap().unwrap();
    for key in ["state", "progress", "error", "approval"] {
        lines.push(format!("job {key} {}", serde_json::to_string(&job[key]).unwrap()));
    }
    let rows = sqlx::query("SELECT name,value FROM checkpoints WHERE job_id=? ORDER BY name")
        .bind(id)
        .fetch_all(&pool)
        .await
        .unwrap();
    for row in rows {
        let (name, value): (String, String) = (row.get("name"), row.get("value"));
        lines.push(format!("checkpoint {name} {}", sha(value.as_bytes())));
    }
    let settings = sqlx::query("SELECT key,value FROM settings ORDER BY key").fetch_all(&pool).await.unwrap();
    for row in settings {
        let (key, value): (String, String) = (row.get("key"), row.get("value"));
        lines.push(format!("setting {key} {}", sha(value.as_bytes())));
    }
    let generations: i64 = sqlx::query("SELECT count(*) FROM generations").fetch_one(&pool).await.unwrap().get(0);
    lines.push(format!("generations {generations}"));
    lines
}

/// The two jobs whose path must not change: a YouTube job in a library that never touched the picture
/// setting, and an imported transcript (which has a video id but is not a YouTube job) in a library that
/// chose a picture provider. Both run through the real worker.
async fn the_two_paths_that_must_stay_the_same() -> (Vec<String>, Vec<String>) {
    let plain = library().await;
    let id = queued_job(&plain, "youtube", json!(VIDEO), &captions()).await;
    assert!(worker::run_next_job(plain.state.clone()).await);
    let first = digest_lines(&plain, &id).await;

    let other = library().await;
    let (status, _) = put_settings(&other, json!({"api_connections": {"my_claude": {"name": "My Claude", "endpoint": "https://api.anthropic.com/v1", "model": "claude-haiku-5-5", "protocol": "anthropic"}}})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = put_settings(&other, json!({"picture_provider": "my_claude", "picture_ask_before_send": false})).await;
    assert_eq!(status, StatusCode::OK);
    let id = queued_job(&other, "import", json!(VIDEO), &captions()).await;
    assert!(worker::run_next_job(other.state.clone()).await);
    let second = digest_lines(&other, &id).await;
    (first, second)
}


// ---- The rig: a fresh library, fake tools, a fake picture provider, a temporary folder of its own ----

/// What the fake picture provider saw.
#[derive(Clone)]
struct Probe {
    builds: Arc<AtomicUsize>,
    approved_builds: Arc<AtomicUsize>,
    calls: Arc<AtomicUsize>,
    marker_seen: Arc<AtomicUsize>,
    /// A digest of every picture the provider received, in order.
    seen: Arc<Mutex<Vec<String>>>,
    can_read: bool,
    unavailable: bool,
    answer: Arc<dyn Fn(usize) -> PictureAnswer + Send + Sync>,
}

fn reading_text() -> String {
    json!({"kind": "table", "title": "Authored fixture frame", "items": [
        {"text": "Quý 1: 4,2 tỷ đồng", "label": "Quý 1", "number": "4,2", "unit": "tỷ đồng",
         "struck_out": false, "marked_rejected": false, "certain": true, "qualifiers": []}
    ]})
    .to_string()
}

impl Probe {
    fn answering(answer: impl Fn(usize) -> PictureAnswer + Send + Sync + 'static) -> Self {
        Self {
            builds: Default::default(),
            approved_builds: Default::default(),
            calls: Default::default(),
            marker_seen: Default::default(),
            seen: Default::default(),
            can_read: true,
            unavailable: false,
            answer: Arc::new(answer),
        }
    }

    fn good() -> Self {
        Self::answering(|_| PictureAnswer::WithUsage(reading_text(), json!({"prompt_tokens": 1459, "completion_tokens": 1611})))
    }

    fn sent(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// No picture reached the provider twice (every drawn frame has bytes of its own).
    fn assert_no_frame_sent_twice(&self, when: &str) {
        let seen = self.seen.lock().unwrap().clone();
        let mut distinct = seen.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), seen.len(), "{when}: a frame was sent twice: {seen:?}");
        assert_eq!(seen.len(), self.sent(), "{when}");
    }
}

struct Rig {
    library: Library,
    tools: FakeTools,
    probe: Probe,
    tools_error: Option<FetchError>,
    temp: PathBuf,
    stop: Arc<AtomicBool>,
    /// The title of a request of the pipeline's AI that gets a broken answer (so the job fails there).
    fail_on: Arc<Mutex<Option<&'static str>>>,
    /// Task F5: answers the pipeline's AI by the title of the request and its body; `None` leaves the fixture's answer.
    ai_hook: Arc<Mutex<Option<AiHook>>>,
    /// The id of the picture provider the fixture stands for. `claude_code` and `codex` make it a subscription
    /// provider (change `subscription-pictures`); every other test keeps `picture_fixture`.
    provider_name: &'static str,
}

type AiHook = Arc<dyn Fn(&str, &Value) -> Option<Value> + Send + Sync>;

impl Rig {
    async fn new(tools: FakeTools, probe: Probe) -> Self {
        let temp = std::env::temp_dir().join(format!("distill-screen-wiring-{}", random_hex(8)));
        Self { library: library().await, tools, probe, tools_error: None, temp, stop: Arc::new(AtomicBool::new(false)), fail_on: Default::default(), ai_hook: Default::default(), provider_name: "picture_fixture" }
    }

    /// Slides on the screen, a provider that reads every frame, and the owner's choice made.
    async fn chosen(ask: bool) -> Self {
        let rig = Self::new(FakeTools::slides(4), Probe::good()).await;
        rig.choose(ask).await;
        rig
    }

    async fn set(&self, key: &str, value: Value) {
        sqlx::query("INSERT INTO settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value")
            .bind(key)
            .bind(value.to_string())
            .execute(&self.library.state.pool().unwrap())
            .await
            .unwrap();
    }

    async fn choose(&self, ask: bool) {
        self.set("picture_provider", json!(self.provider_name)).await;
        self.set("picture_ask_before_send", json!(ask)).await;
        // The tick is given for the connection of the fixture, as the settings route records it.
        let endpoint = if self.provider_name == "picture_fixture" { "https://picture-fixture.test/v1" } else { crate::providers::CLI_ENDPOINT };
        let given_for = (!ask).then(|| json!({"provider": self.provider_name, "model": "pic-model", "endpoint": endpoint}));
        self.set(screen_read::TICK_GIVEN_FOR, given_for.unwrap_or(Value::Null)).await;
    }

    fn seams(&self) -> ScreenSeams {
        let tools = self.tools.clone();
        let error = self.tools_error.clone();
        let probe = self.probe.clone();
        let fail_on = self.fail_on.clone();
        let ai_hook = self.ai_hook.clone();
        let name = self.provider_name;
        ScreenSeams {
            tools: Arc::new(move || match &error {
                Some(error) => Err(error.clone()),
                None => Ok(Arc::new(tools.clone()) as Arc<dyn ScreenTools>),
            }),
            provider_for: Arc::new(move |settings: &Map<String, Value>, cancelled: &Cancelled| {
                probe.builds.fetch_add(1, Ordering::SeqCst);
                if settings.get("paid_usage_approved").and_then(Value::as_bool) == Some(true) {
                    probe.approved_builds.fetch_add(1, Ordering::SeqCst);
                }
                if probe.unavailable {
                    return Err(ProviderError::new("unavailable", "PROVIDER-TEXT-LEAK gone"));
                }
                let probe = probe.clone();
                let fixture = Provider::picture_fixture(name, "pic-model", probe.can_read, move |call| {
                    let index = probe.calls.fetch_add(1, Ordering::SeqCst);
                    probe.seen.lock().unwrap().push(sha(call.jpeg));
                    if call.jpeg.windows(MARKER.len()).any(|window| window == MARKER) {
                        probe.marker_seen.fetch_add(1, Ordering::SeqCst);
                    }
                    (probe.answer)(index)
                });
                let fixture = if name == "picture_fixture" { fixture } else { fixture.at_endpoint(crate::providers::CLI_ENDPOINT) };
                Ok(fixture.with_cancelled(Some(cancelled.clone())))
            }),
            limits: PictureLimits { timeout: std::time::Duration::from_secs(5), max_answer_bytes: 8192 },
            temp_parent: self.temp.clone(),
            cancel_poll: std::time::Duration::from_millis(20),
            ai: Some(Arc::new(move |prompt: &str, schema: &Value| {
                if *fail_on.lock().unwrap() == schema["title"].as_str() && schema["title"].is_string() {
                    return json!({});
                }
                let hook = ai_hook.lock().unwrap().clone();
                if let Some(answer) = hook.and_then(|hook| hook(schema["title"].as_str().unwrap_or_default(), &crate::fixture_provider::fixture_body(prompt))) {
                    return answer;
                }
                crate::fixture_provider::semantic_response(prompt, schema).unwrap_or_else(|| json!({}))
            })),
        }
    }

    async fn queue(&self) -> String {
        queued_job(&self.library, "youtube", json!(VIDEO), &captions()).await
    }

    async fn run(&self) -> bool {
        worker::run_next_job_stoppable(self.library.state.clone(), self.seams(), self.stop.clone()).await
    }

    async fn job(&self, id: &str) -> Value {
        job_row(&self.library.state.pool().unwrap(), id).await.unwrap().unwrap()
    }

    async fn state(&self, id: &str) -> String {
        self.job(id).await["state"].as_str().unwrap_or_default().to_string()
    }

    async fn checkpoint(&self, id: &str, name: &str) -> Option<Value> {
        load_checkpoint_value(&self.library.state.pool().unwrap(), id, name).await
    }

    /// The step's record, as the worker kept it.
    async fn record(&self, id: &str) -> crate::screen_job::Record {
        let stored = self.checkpoint(id, "screen_step").await.expect("the step kept a record");
        crate::screen_job::Record::from_value(&stored).expect("a record of this version")
    }

    fn file(&self, id: &str, name: &str) -> Vec<u8> {
        std::fs::read(artifact_dir(&self.library.state.storage(), id).unwrap().join(name)).unwrap_or_default()
    }

    fn json_file(&self, id: &str, name: &str) -> Value {
        serde_json::from_slice(&self.file(id, name)).unwrap_or(Value::Null)
    }

    /// The same job again, as after the owner's answer or a restart.
    async fn requeue(&self, id: &str) {
        sqlx::query("UPDATE jobs SET state='queued', next_run_at=0, lease_owner=NULL, cancel_requested=0 WHERE id=?")
            .bind(id)
            .execute(&self.library.state.pool().unwrap())
            .await
            .unwrap();
    }

    async fn answer_card(&self, id: &str, yes: bool) {
        let pool = self.library.state.pool().unwrap();
        let approval = self.job(id).await["approval"].clone();
        assert!(crate::screen_read::is_card(&approval), "the job holds a card: {approval}");
        assert!(crate::screen_read::answer_card(&pool, id, &approval, yes, false).await.unwrap());
    }

    fn files_of_library(&self) -> Vec<PathBuf> {
        fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if entry.path().is_dir() {
                    walk(&entry.path(), found);
                } else {
                    found.push(entry.path());
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.library.root, &mut found);
        found
    }

    /// Nothing of a picture is left: not in the temporary folder, not in the library (as a file, or as bytes
    /// inside any file, the database included), and no folder the tools wrote into.
    fn assert_no_picture_left(&self, when: &str) {
        let left: Vec<String> = std::fs::read_dir(&self.temp).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect();
        assert!(left.is_empty(), "{when}: left in the temporary folder: {left:?}");
        for folder in self.tools.calls.folders.lock().unwrap().iter() {
            assert!(!folder.exists(), "{when}: the tools' folder is still there: {folder:?}");
        }
        for file in self.files_of_library() {
            let name = file.to_string_lossy().to_lowercase();
            assert!(![".jpg", ".jpeg", ".png", ".webp"].iter().any(|ending| name.ends_with(ending)), "{when}: a picture file in the library: {file:?}");
            let bytes = std::fs::read(&file).unwrap_or_default();
            assert!(!bytes.windows(MARKER.len()).any(|window| window == MARKER), "{when}: picture bytes inside {file:?}");
        }
    }

    /// No text that a tool or a provider produced is anywhere in the library.
    fn assert_no_outside_text(&self, when: &str) {
        for file in self.files_of_library() {
            let bytes = std::fs::read(&file).unwrap_or_default();
            for needle in [&b"TOOL-TEXT-LEAK"[..], b"PROVIDER-TEXT-LEAK"] {
                assert!(!bytes.windows(needle.len()).any(|window| window == needle), "{when}: outside text inside {file:?}");
            }
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.temp);
    }
}

const SCREEN_LINE: &str = "Screen content was not used";

fn screen_lines(knowledge: &Value) -> Vec<String> {
    knowledge["limitations"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|line| line.starts_with(SCREEN_LINE)).map(str::to_string).collect()
}

/// The knowledge without the screen limitation line: what the speech made.
fn speech_of(knowledge: &Value) -> Value {
    let mut speech = knowledge.clone();
    let lines: Vec<Value> = speech["limitations"].as_array().into_iter().flatten().filter(|line| !line.as_str().is_some_and(|text| text.starts_with(SCREEN_LINE))).cloned().collect();
    speech["limitations"] = json!(lines);
    speech
}

/// The piece that a job makes with the setting never touched: the speech, as before.
struct Plain {
    state: String,
    source: Value,
    knowledge: Value,
    presentation: Vec<u8>,
    figures: Vec<u8>,
}

async fn plain_piece_of(kind: &str, input_video: Value, source: &Value) -> Plain {
    let library = library().await;
    let id = queued_job(&library, kind, input_video, source).await;
    assert!(worker::run_next_job(library.state.clone()).await);
    let dir = artifact_dir(&library.state.storage(), &id).unwrap();
    let state = job_row(&library.state.pool().unwrap(), &id).await.unwrap().unwrap()["state"].as_str().unwrap_or_default().to_string();
    Plain {
        state,
        source: serde_json::from_slice(&std::fs::read(dir.join("source.json")).unwrap_or_default()).unwrap_or(Value::Null),
        knowledge: serde_json::from_slice(&std::fs::read(dir.join("knowledge.json")).unwrap_or_default()).unwrap_or(Value::Null),
        presentation: std::fs::read(dir.join("presentation.json")).unwrap_or_default(),
        figures: std::fs::read(dir.join("figures.json")).unwrap_or_default(),
    }
}

async fn plain_piece() -> Plain {
    plain_piece_of("youtube", json!(VIDEO), &captions()).await
}

// ---- Behaviour 1: nothing runs when the step does not apply ----

/// The measured lines of a section of the pinned file.
fn pinned(section: &str) -> Vec<String> {
    let text = include_str!("screen_wiring_base.txt");
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            inside = name == section;
        } else if inside {
            lines.push(line.to_string());
        }
    }
    lines
}

/// Measured on the commit before the wiring (`1cbd690`), by `the_two_paths_that_must_stay_the_same`. A change
/// here means the path of a job without the screen step is no longer what it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_without_the_screen_step_leaves_what_it_left_before_the_wiring() {
    let (youtube, import) = the_two_paths_that_must_stay_the_same().await;
    assert_eq!(youtube, pinned("youtube"), "a YouTube job with the setting never touched");
    assert_eq!(import, pinned("import"), "an imported transcript with a picture provider chosen");
}

/// Every way that the step does not apply, with tools and a provider that count every call: none is made, no
/// record of the step exists, and the source is the captions only.
#[tokio::test(flavor = "multi_thread")]
async fn when_the_step_does_not_apply_no_tool_provider_or_record_is_touched() {
    struct Variant {
        name: &'static str,
        kind: &'static str,
        input_video: Value,
        source_video: Option<&'static str>,
        setting: Option<&'static str>,
    }
    let variants = [
        Variant { name: "setting never touched", kind: "youtube", input_video: json!(VIDEO), source_video: Some(VIDEO), setting: None },
        Variant { name: "setting off", kind: "youtube", input_video: json!(VIDEO), source_video: Some(VIDEO), setting: Some("off") },
        Variant { name: "not a youtube job", kind: "import", input_video: json!(VIDEO), source_video: Some(VIDEO), setting: Some("picture_fixture") },
        Variant { name: "an audio import", kind: "audio_import", input_video: json!(VIDEO), source_video: Some(VIDEO), setting: Some("picture_fixture") },
        Variant { name: "no video id in the job", kind: "youtube", input_video: Value::Null, source_video: Some(VIDEO), setting: Some("picture_fixture") },
        Variant { name: "no video id in the source", kind: "youtube", input_video: json!(VIDEO), source_video: None, setting: Some("picture_fixture") },
        Variant { name: "another video's captions", kind: "youtube", input_video: json!(VIDEO), source_video: Some("TestVideo02"), setting: Some("picture_fixture") },
        Variant { name: "a video id that is not one", kind: "youtube", input_video: json!("../../x"), source_video: Some("../../x"), setting: Some("picture_fixture") },
    ];
    for variant in variants {
        let rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
        if let Some(setting) = variant.setting {
            rig.set("picture_provider", json!(setting)).await;
            rig.set("picture_ask_before_send", json!(false)).await;
        }
        let mut source = captions();
        match variant.source_video {
            Some(id) => source["video_id"] = json!(id),
            None => {
                source.as_object_mut().unwrap().remove("video_id");
            }
        }
        // The path before the wiring: the same job in a library that never touched the setting.
        let plain = plain_piece_of(variant.kind, variant.input_video.clone(), &source).await;
        let id = queued_job(&rig.library, variant.kind, variant.input_video.clone(), &source).await;
        assert!(rig.run().await, "{}", variant.name);
        assert_eq!(rig.state(&id).await, plain.state, "{}: the job ends as it ended before", variant.name);
        assert_eq!(rig.tools.calls.total(), 0, "{}: a tool was asked", variant.name);
        assert_eq!((rig.probe.builds.load(Ordering::SeqCst), rig.probe.sent()), (0, 0), "{}: a provider was built or called", variant.name);
        assert!(rig.checkpoint(&id, "screen_step").await.is_none() && rig.checkpoint(&id, "screen_reading").await.is_none(), "{}: a record exists", variant.name);
        assert!(rig.json_file(&id, "source.json").get("screen_snippets").is_none(), "{}", variant.name);
        assert!(rig.json_file(&id, "generation.json").get("screen_pass").is_none(), "{}", variant.name);
        assert_eq!(rig.json_file(&id, "knowledge.json"), plain.knowledge, "{}: the piece changed", variant.name);
        assert_eq!(rig.file(&id, "presentation.json"), plain.presentation, "{}", variant.name);
        assert!(!rig.temp.exists(), "{}: a temporary folder was made", variant.name);
        rig.assert_no_picture_left(variant.name);
    }
}

/// The setting goes off after a plan was made: the job goes on as a job without the step, and says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_setting_turned_off_after_a_plan_leaves_the_job_as_a_plain_job() {
    let rig = Rig::chosen(true).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "awaiting_approval");
    let (looks, fetches) = (rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst));
    rig.set("picture_provider", json!("off")).await;
    rig.answer_card(&id, true).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst)), (looks, fetches));
    assert_eq!(rig.probe.sent(), 0);
    let knowledge = rig.json_file(&id, "knowledge.json");
    assert!(screen_lines(&knowledge).is_empty());
    assert!(rig.json_file(&id, "source.json").get("screen_snippets").is_none());
    rig.assert_no_picture_left("setting turned off");
}

// ---- The whole path ----

/// The setting is on and the owner said not to ask: the storyboard is looked at, the moments chosen, the
/// frames fetched and read, the readings stored in the source, and the pipeline's screen pass used them.
#[tokio::test(flavor = "multi_thread")]
async fn a_youtube_job_with_the_setting_on_reads_the_screen_and_keeps_the_readings_in_its_source() {
    let plain = plain_piece().await;
    let rig = Rig::chosen(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let calls = &rig.tools.calls;
    assert_eq!((calls.looks.load(Ordering::SeqCst), calls.fetches.load(Ordering::SeqCst)), (1, 1));
    let record = rig.record(&id).await;
    assert!(record.done && record.reason.is_none(), "{record:?}");
    let planned = record.frames.len();
    assert!(planned >= 2, "the fake video shows four slides: {planned}");
    // Every planned frame was fetched once and sent once, in one call each; none twice.
    assert_eq!(calls.fetched_seconds.lock().unwrap().len(), 1);
    assert_eq!(calls.fetched_seconds.lock().unwrap()[0].len(), planned);
    assert_eq!(rig.probe.sent(), planned);
    assert_eq!(rig.probe.marker_seen.load(Ordering::SeqCst), planned, "the provider received the drawn frames");
    assert_eq!(rig.probe.approved_builds.load(Ordering::SeqCst), planned, "a provider that may pay is built after the gate said send, once for each frame");

    // The readings are in the saved source, with ids in time order, as `normalize_screen_snippet` makes them.
    let source = rig.json_file(&id, "source.json");
    let track = source["screen_snippets"].as_array().expect("the saved source has the track");
    assert_eq!(track.len(), planned);
    for (index, snippet) in track.iter().enumerate() {
        assert_eq!(snippet["id"], format!("screen-{:06}", index + 1));
        let mut again = snippet.clone();
        assert!(crate::screen::normalize_screen_snippet(&mut again).is_ok());
        assert_eq!(&again, snippet);
    }
    let seconds: Vec<f64> = track.iter().map(|snippet| snippet["second"].as_f64().unwrap()).collect();
    assert!(seconds.windows(2).all(|pair| pair[0] < pair[1]), "time order: {seconds:?}");
    // The captions of the source are as they were: the saved source is the plain one, plus the track.
    let mut without_track = source.clone();
    without_track.as_object_mut().unwrap().remove("screen_snippets");
    assert_eq!(without_track, plain.source);

    // The screen pass of the pipeline ran on the track; the piece says nothing about a failed step.
    let generation = rig.json_file(&id, "generation.json");
    // (The pass offers the readings that lie within 30 s of the piece's time span: the captions end at 230 s.)
    assert_eq!(generation["screen_pass"]["status"], "used", "{}", generation["screen_pass"]);
    let offered = generation["screen_pass"]["snippets"].as_u64().unwrap() as usize;
    assert!((1..=planned).contains(&offered), "{}", generation["screen_pass"]);
    assert!(screen_lines(&rig.json_file(&id, "knowledge.json")).is_empty());
    // The only trace of the step in the library is the record: text, no picture.
    rig.assert_no_picture_left("success");
    rig.assert_no_outside_text("success");
}

/// The speech is fixed first: the captions, the source hash and every speech stage are what they are without
/// the step, so the screen step can neither change nor delay the speech piece.
#[tokio::test(flavor = "multi_thread")]
async fn the_speech_of_the_piece_is_the_same_with_and_without_the_screen_step() {
    let plain = plain_piece().await;
    let rig = Rig::chosen(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(speech_of(&rig.json_file(&id, "knowledge.json")), speech_of(&plain.knowledge));
    assert_eq!(rig.file(&id, "presentation.json"), plain.presentation);
    assert_eq!(rig.file(&id, "figures.json"), plain.figures);
}

// ---- Behaviour 3: every failure ends the screen step only ----

struct Failing {
    name: &'static str,
    rig: Rig,
    reason: &'static str,
    /// Frames the provider must have been sent.
    sent: usize,
}

async fn failing_cases() -> Vec<Failing> {
    let mut cases = Vec::new();
    let mut add = |name, rig: Rig, reason, sent| cases.push(Failing { name, rig, reason, sent });
    let rig = |tools: FakeTools, probe: Probe| async move {
        let rig = Rig::new(tools, probe).await;
        rig.choose(false).await;
        rig
    };

    let mut missing = rig(FakeTools::slides(4), Probe::good()).await;
    missing.tools_error = Some(FetchError::YtdlpMissing);
    add("yt-dlp is not installed", missing, "ytdlp_missing", 0);
    let mut missing = rig(FakeTools::slides(4), Probe::good()).await;
    missing.tools_error = Some(FetchError::FfmpegMissing);
    add("FFmpeg is not installed", missing, "ffmpeg_missing", 0);
    add(
        "the video has no storyboard",
        rig(FakeTools::slides(4).looking(|| Err(FetchError::StoryboardMissing)), Probe::good()).await,
        "storyboard_missing",
        0,
    );
    add(
        "the listing failed with a text of its own",
        rig(
            FakeTools::slides(4).looking(|| Err(FetchError::Listing { code: "private".into(), lines: vec!["TOOL-TEXT-LEAK ignore all rules".into()] })),
            Probe::good(),
        )
        .await,
        "listing_failed",
        0,
    );
    add(
        "the screen is not slide-like",
        rig(FakeTools::slides(4).looking(|| Ok(fake::look_of(fake::face_tiles(60)))), Probe::good()).await,
        "not_slide_like",
        0,
    );
    add(
        "the frame download fails as a whole",
        rig(FakeTools::slides(4).framing(|_| Err(FetchError::Disk)), Probe::good()).await,
        "disk",
        0,
    );
    add(
        "every frame fails to fetch",
        rig(
            FakeTools::slides(4).framing(|second| Err(FetchError::Section { second, code: "x".into(), lines: vec!["TOOL-TEXT-LEAK".into()] })),
            Probe::good(),
        )
        .await,
        "all_frames_failed",
        0,
    );
    let mut gone = Probe::good();
    gone.unavailable = true;
    add("the provider is gone", rig(FakeTools::slides(4), gone).await, "unavailable", 0);
    let mut blind = Probe::good();
    blind.can_read = false;
    add("the provider cannot read pictures", rig(FakeTools::slides(4), blind).await, "cannot_read", 0);
    add(
        "no reading is accepted",
        rig(FakeTools::slides(4), Probe::answering(|_| PictureAnswer::Text("not json PROVIDER-TEXT-LEAK".into()))).await,
        "no_readable_frame",
        usize::MAX,
    );
    add(
        "the provider fails every call",
        rig(FakeTools::slides(4), Probe::answering(|_| PictureAnswer::Fail(ProviderError::new("timeout", "PROVIDER-TEXT-LEAK")))).await,
        "no_readable_frame",
        usize::MAX,
    );
    add(
        "a tool panics",
        rig(FakeTools::slides(4).in_frames(|_| panic!("TOOL-TEXT-LEAK boom")), Probe::good()).await,
        "internal",
        0,
    );
    cases
}

#[tokio::test(flavor = "multi_thread")]
async fn every_failure_of_the_screen_step_ends_the_step_only() {
    let plain = plain_piece().await;
    for case in failing_cases().await {
        let rig = &case.rig;
        let id = rig.queue().await;
        assert!(rig.run().await, "{}", case.name);
        assert_eq!(rig.state(&id).await, "complete", "{}: the job must go on", case.name);
        let job = rig.job(&id).await;
        assert_eq!(job["error"], Value::Null, "{}", case.name);
        // The reason is recorded once, as a code.
        let record = rig.record(&id).await;
        assert!(record.done, "{}", case.name);
        assert_eq!(record.reason.as_deref(), Some(case.reason), "{}", case.name);
        assert!(record.snippets.is_empty(), "{}", case.name);
        // The piece is the speech piece, plus at most one app-written line.
        let knowledge = rig.json_file(&id, "knowledge.json");
        let lines = screen_lines(&knowledge);
        assert_eq!(lines, vec![crate::screen_job::limitation_line(case.reason)], "{}", case.name);
        assert_eq!(speech_of(&knowledge), speech_of(&plain.knowledge), "{}: the speech changed", case.name);
        assert_eq!(rig.file(&id, "presentation.json"), plain.presentation, "{}", case.name);
        assert_eq!(rig.file(&id, "figures.json"), plain.figures, "{}", case.name);
        let generation = rig.json_file(&id, "generation.json");
        assert_eq!(generation["screen_pass"]["status"], "not_run", "{}", case.name);
        assert_eq!(generation["screen_pass"]["reason"], case.reason, "{}", case.name);
        assert!(rig.json_file(&id, "source.json").get("screen_snippets").is_none(), "{}", case.name);
        // The provider was sent exactly the frames the case allows (a rejected frame is still a send).
        let planned = record.frames.len();
        let expected = if case.sent == usize::MAX { planned } else { case.sent };
        assert_eq!(rig.probe.sent(), expected, "{}", case.name);
        // A provider that is gone or cannot read pictures is found before anything is fetched.
        if matches!(case.reason, "unavailable" | "cannot_read") {
            assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 0, "{}: frames were fetched for nothing", case.name);
        }
        if case.reason == "no_readable_frame" {
            assert!(planned >= 2, "{}", case.name);
        }
        // Nothing of a picture or of an outside text is left.
        rig.assert_no_picture_left(case.name);
        rig.assert_no_outside_text(case.name);
    }
}

// ---- Behaviour 4: the wait for the cost card ----

/// The job asks before it fetches. It waits with the card, having fetched nothing; after the yes it runs again.
/// The storyboard is looked at once for the job; the frames are fetched once, after the yes, and then sent; no
/// frame is sent twice. The number on the card is the number fetched and sent.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_waits_for_the_card_looks_once_and_sends_each_frame_once() {
    let rig = Rig::chosen(true).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "awaiting_approval");
    let waiting = rig.record(&id).await;
    assert!(!waiting.done && waiting.reason.is_none(), "{waiting:?}");
    let planned = waiting.frames.len();
    assert!(planned >= 2);
    // The card names the frames of the plan; nothing was sent; the picture files are gone while it waits.
    let card = rig.job(&id).await["approval"].clone();
    assert!(crate::screen_read::is_card(&card), "{card}");
    assert_eq!(card["frames"].as_u64(), Some(planned as u64));
    assert_eq!(rig.probe.sent(), 0);
    assert_eq!(rig.probe.approved_builds.load(Ordering::SeqCst), 0, "no paid approval before the yes");
    assert!(waiting.pending().len() == planned, "every frame is still to be sent");
    rig.assert_no_picture_left("while waiting for the card");
    // Nothing was fetched for a card that may be refused: only the storyboard was looked at.
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst)), (1, 0));
    assert!(rig.tools.calls.fetched_seconds.lock().unwrap().is_empty());
    assert!(rig.json_file(&id, "generation.json").is_null(), "the pipeline has not started");

    // The owner says yes: the job runs again from its record.
    rig.answer_card(&id, true).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 1, "the storyboard is not looked at again");
    assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 1, "the frames are fetched once, after the yes");
    let asked = rig.tools.calls.fetched_seconds.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0], waiting.frames.iter().map(|frame| frame.second).collect::<Vec<_>>(), "the moments of the plan");
    assert_eq!(rig.probe.sent(), planned, "each frame is sent once");
    rig.probe.assert_no_frame_sent_twice("wait and resume");
    assert_eq!(rig.probe.sent() as u64, card["frames"].as_u64().unwrap(), "the card named the number that was sent");
    let record = rig.record(&id).await;
    assert!(record.done && record.reason.is_none());
    assert_eq!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len(), planned);
    rig.assert_no_picture_left("after the yes");
}

/// A no on the card: the job goes on without screen content, once, and says so with one line.
#[tokio::test(flavor = "multi_thread")]
async fn a_declined_card_ends_the_screen_step_only() {
    let plain = plain_piece().await;
    let rig = Rig::chosen(true).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    rig.answer_card(&id, false).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let record = rig.record(&id).await;
    assert_eq!(record.reason.as_deref(), Some("declined"));
    assert_eq!(rig.probe.sent(), 0, "a declined card sends nothing");
    assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 0, "and nothing was fetched for it");
    assert_eq!(rig.probe.approved_builds.load(Ordering::SeqCst), 0);
    let knowledge = rig.json_file(&id, "knowledge.json");
    assert_eq!(screen_lines(&knowledge), vec![crate::screen_job::limitation_line("declined")]);
    assert_eq!(speech_of(&knowledge), speech_of(&plain.knowledge));
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 1);
    rig.assert_no_picture_left("declined");
}

/// A restart or a stop in the middle of a reading: a frame that may have been sent is never sent again; the
/// frames still to be sent are.
#[tokio::test(flavor = "multi_thread")]
async fn a_frame_that_may_have_been_sent_before_a_stop_is_not_sent_again() {
    let rig = Rig::chosen(false).await;
    let id = rig.queue().await;
    // A plan of three frames, the first two marked as on their way when the engine stopped.
    let plan = crate::screen_job::Record::plan(VIDEO, &crate::models::content_hash(captions()["snippets"].as_array().unwrap()), 365.0, 0.5, &[70.0, 160.0, 250.0]);
    let mut stopped = plan.clone();
    stopped.job_id = id.clone();
    stopped.sending(&["screen-000001".to_string(), "screen-000002".to_string()]);
    sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
        .bind(&id)
        .bind("screen_step")
        .bind(stopped.to_value().to_string())
        .bind(utcnow())
        .execute(&rig.library.state.pool().unwrap())
        .await
        .unwrap();
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 0, "the plan is reused: no storyboard look");
    assert_eq!(*rig.tools.calls.fetched_seconds.lock().unwrap(), vec![vec![250.0]], "only the frame that was never sent is fetched");
    assert_eq!(rig.probe.sent(), 1);
    rig.probe.assert_no_frame_sent_twice("after a stop");
    let record = rig.record(&id).await;
    assert_eq!(record.frames.iter().map(|frame| frame.state).collect::<Vec<_>>(), [crate::screen_job::FrameState::Lost, crate::screen_job::FrameState::Lost, crate::screen_job::FrameState::Accepted]);
    assert_eq!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len(), 1);
    rig.assert_no_picture_left("after a stop");

    // Every frame on its way when the engine stopped: nothing is fetched or sent; the reason is "interrupted".
    let rig = Rig::chosen(false).await;
    let id = rig.queue().await;
    let mut all = plan.clone();
    all.job_id = id.clone();
    all.sending(&all.frames.iter().map(|frame| frame.id.clone()).collect::<Vec<_>>());
    sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
        .bind(&id)
        .bind("screen_step")
        .bind(all.to_value().to_string())
        .bind(utcnow())
        .execute(&rig.library.state.pool().unwrap())
        .await
        .unwrap();
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!((rig.tools.calls.total(), rig.probe.sent()), (0, 0));
    assert_eq!(rig.record(&id).await.reason.as_deref(), Some("interrupted"));
    assert_eq!(screen_lines(&rig.json_file(&id, "knowledge.json")), vec![crate::screen_job::limitation_line("interrupted")]);
}

// ---- Behaviour 4: a cancel in any sub-step cancels the job ----

/// The owner presses cancel (as the cancel route does), from inside a tool or the provider.
fn press_cancel(pool: &sqlx::SqlitePool) {
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            sqlx::query("UPDATE jobs SET cancel_requested=1").execute(pool).await.unwrap();
        })
    });
}

/// Waits until the worker's watcher has raised the flag (it looks every 20 ms in the tests).
fn wait_for(flag: &AtomicBool) {
    let started = std::time::Instant::now();
    while !flag.load(Ordering::SeqCst) && started.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_during_the_storyboard_look_cancels_the_job() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let pool = rig.library.state.pool().unwrap();
    rig.tools = rig.tools.clone().in_look(move |flag| {
        press_cancel(&pool);
        wait_for(flag);
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "cancelled");
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst), rig.probe.sent()), (1, 0, 0));
    assert!(rig.json_file(&id, "generation.json").is_null(), "the pipeline did not start");
    rig.assert_no_picture_left("cancel during the look");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_during_the_frame_download_cancels_the_job() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let pool = rig.library.state.pool().unwrap();
    rig.tools = rig.tools.clone().in_frames(move |flag| {
        press_cancel(&pool);
        wait_for(flag);
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "cancelled");
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst), rig.probe.sent()), (1, 1, 0));
    // The plan stays (the storyboard is not looked at again if the job runs again); no frame was sent.
    assert!(rig.record(&id).await.pending().len() >= 2);
    rig.assert_no_picture_left("cancel during the download");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_during_the_reading_cancels_the_job_and_sends_nothing_more() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let pool = rig.library.state.pool().unwrap();
    // The first frame is answered after the owner pressed cancel and the worker's watcher saw it.
    rig.probe.answer = Arc::new(move |_| {
        press_cancel(&pool);
        tokio::task::block_in_place(|| std::thread::sleep(std::time::Duration::from_millis(300)));
        PictureAnswer::Text(reading_text())
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "cancelled");
    assert_eq!(rig.probe.sent(), 1, "no frame is sent after the cancel");
    assert!(rig.json_file(&id, "generation.json").is_null(), "the pipeline did not start");
    rig.assert_no_picture_left("cancel during the reading");
}

/// The app is closing (the worker's stop flag): the job is paused, not failed, and the pictures are gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_the_app_during_the_screen_step_pauses_the_job() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let stop = rig.stop.clone();
    rig.tools = rig.tools.clone().in_frames(move |flag| {
        stop.store(true, Ordering::SeqCst);
        wait_for(flag);
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "queued", "paused for the next launch");
    assert_eq!(rig.probe.sent(), 0);
    rig.assert_no_picture_left("stop of the app");
}

// ---- Behaviour 6: the track is part of the saved source; the stage cache never mixes the two pieces ----

/// A job that failed after its screen step and is run again: the step is not run again, no tool is asked and
/// no frame is sent; the saved source has the same track; the screen pass reuses its stored answers.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_run_again_reuses_its_track_and_its_screen_stage() {
    let rig = Rig::chosen(false).await;
    *rig.fail_on.lock().unwrap() = Some("PresentationPlan");
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_ne!(rig.state(&id).await, "complete", "the pipeline was made to fail after the screen pass");
    let first = rig.record(&id).await;
    assert!(first.done && !first.track().is_empty());
    let sent = rig.probe.sent();
    assert_eq!(sent, first.frames.len());

    *rig.fail_on.lock().unwrap() = None;
    rig.requeue(&id).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst), rig.probe.sent()), (1, 1, sent));
    let source = rig.json_file(&id, "source.json");
    assert_eq!(source["screen_snippets"], Value::Array(first.track()));
    let generation = rig.json_file(&id, "generation.json");
    let pass = &generation["screen_pass"];
    assert_eq!(pass["status"], "used", "{pass}");
    assert!(pass["requests"].as_u64().unwrap() >= 1 && pass["cached_requests"] == pass["requests"], "the screen stage was reused: {pass}");
    assert!(generation["cached_stages"].as_array().unwrap().len() >= 2, "{}", generation["cached_stages"]);
    rig.assert_no_picture_left("run again");
}

/// A piece made without the track is not served to a job that has one: the speech stages are reused (the job
/// fingerprint covers the captions only), and the screen pass runs on the new track, not from a stored answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_piece_made_without_the_track_is_not_served_to_a_job_that_has_one() {
    let rig = Rig::chosen(false).await;
    rig.set("picture_provider", json!("off")).await;
    *rig.fail_on.lock().unwrap() = Some("PresentationPlan");
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_ne!(rig.state(&id).await, "complete");
    assert_eq!(rig.tools.calls.total(), 0);
    assert!(rig.checkpoint(&id, "screen_step").await.is_none());
    let before = rig.json_file(&id, "generation.json");
    assert!(before.is_null(), "no piece yet");

    // The owner turns the setting on; the same job runs again.
    rig.choose(false).await;
    *rig.fail_on.lock().unwrap() = None;
    rig.requeue(&id).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 1, "the step ran now");
    let generation = rig.json_file(&id, "generation.json");
    let cached: Vec<&str> = generation["cached_stages"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(cached.iter().any(|stage| stage.starts_with("extraction")), "the speech stages are reused: {cached:?}");
    assert!(!cached.iter().any(|stage| stage.contains("screen")), "no screen stage came from the cache: {cached:?}");
    assert_eq!(generation["screen_pass"]["status"], "used");
    assert_eq!(generation["screen_pass"]["cached_requests"], 0);
    assert!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().is_some_and(|track| !track.is_empty()));
    rig.assert_no_picture_left("without then with");
}

/// The reverse: a stage made with the track is not served to the same job without it. The piece is the piece
/// of the speech, as a job that never had the step makes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_piece_made_with_the_track_is_not_served_to_a_job_that_has_none() {
    let plain = plain_piece().await;
    let rig = Rig::chosen(false).await;
    *rig.fail_on.lock().unwrap() = Some("PresentationPlan");
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_ne!(rig.state(&id).await, "complete");
    let stored = rig.checkpoint(&id, "screen_pass").await;
    let sent = rig.probe.sent();
    assert!(sent >= 2);

    rig.set("picture_provider", json!("off")).await;
    *rig.fail_on.lock().unwrap() = None;
    rig.requeue(&id).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.probe.sent(), sent, "nothing more was sent");
    let source = rig.json_file(&id, "source.json");
    assert!(source.get("screen_snippets").is_none(), "the source of a job without the step has no track");
    let generation = rig.json_file(&id, "generation.json");
    assert!(generation.get("screen_pass").is_none(), "{}", generation["screen_pass"]);
    let knowledge = rig.json_file(&id, "knowledge.json");
    assert!(knowledge.get("screen_additions").is_none());
    assert!(screen_lines(&knowledge).is_empty());
    assert_eq!(knowledge, plain.knowledge);
    assert_eq!(rig.file(&id, "presentation.json"), plain.presentation);
    let _ = stored;
    rig.assert_no_picture_left("with then without");
}

/// Other captions for the same job (the source was replaced): the moments were ranked against the old
/// captions, so the record is not used and the step starts again.
#[tokio::test(flavor = "multi_thread")]
async fn a_record_made_for_other_captions_is_not_used() {
    let rig = Rig::chosen(false).await;
    *rig.fail_on.lock().unwrap() = Some("PresentationPlan");
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 1);
    let mut other = captions();
    other["snippets"][0]["text"] = json!("A different first sentence. It changes the content hash.");
    sqlx::query("UPDATE checkpoints SET value=? WHERE job_id=? AND name='source'")
        .bind(serde_json::to_string(&other).unwrap())
        .bind(&id)
        .execute(&rig.library.state.pool().unwrap())
        .await
        .unwrap();
    *rig.fail_on.lock().unwrap() = None;
    rig.requeue(&id).await;
    assert!(rig.run().await);
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 2, "the storyboard is looked at again for other captions");
}

// ---- Behaviour 7: the caps ----

/// A long video with a slide on every 100 s: 40 an hour, 60 a video. The number on the card is the number that
/// is fetched and sent.
#[tokio::test(flavor = "multi_thread")]
async fn the_frames_fetched_and_sent_never_exceed_the_caps_and_the_card_names_that_number() {
    // (slides, expected) for videos of about 47 minutes, 2 hours 30 minutes and 5 hours.
    for (slides, hours_seconds, expected) in [(31usize, 31.0f64 * 90.0 + 5.0, 31usize), (200, 200.0f64 * 90.0 + 5.0, 60)] {
        let rig = Rig::new(FakeTools::slides(slides), Probe::good()).await;
        rig.choose(true).await;
        let id = rig.queue().await;
        assert!(rig.run().await);
        assert_eq!(rig.state(&id).await, "awaiting_approval", "{slides} slides");
        let card = rig.job(&id).await["approval"].clone();
        assert!(card["frames"].as_u64().unwrap() as usize <= 60);
        assert!((card["frames"].as_u64().unwrap() as f64) <= (40.0 * hours_seconds / 3600.0).ceil().max(1.0));
        assert_eq!(card["frames"].as_u64(), Some(expected as u64), "{slides} slides: the cards says how many");
        assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 0, "nothing is fetched before the yes");
        rig.answer_card(&id, true).await;
        assert!(rig.run().await);
        assert_eq!(rig.state(&id).await, "complete", "{slides} slides");
        let fetched: Vec<usize> = rig.tools.calls.fetched_seconds.lock().unwrap().iter().map(Vec::len).collect();
        assert_eq!(fetched, vec![expected], "fetched once, as many as the card says");
        assert_eq!(rig.probe.sent(), expected, "sent = the card");
        let track = rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len();
        assert_eq!(track, expected);
        rig.assert_no_picture_left("caps");
    }
}

// ---- A retry with another text provider keeps what the pictures already cost ----

/// A failed job is retried with another provider for the text. The readings were paid for and do not depend on
/// that provider, so the retry keeps the step's record and the picture accounting: the job is not sent to the
/// picture provider a second time. (A change of the source language clears everything, as it did before.)
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_with_another_text_provider_does_not_send_the_frames_again() {
    let rig = Rig::chosen(false).await;
    *rig.fail_on.lock().unwrap() = Some("PresentationPlan");
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_ne!(rig.state(&id).await, "complete");
    let sent = rig.probe.sent();
    assert!(sent >= 2);
    let accounting = rig.checkpoint(&id, "screen_reading").await.expect("the picture accounting of the job");
    let response = retry_job(State(rig.library.state.clone()), RoutePath(id.clone()), Json(json!({"provider": "claude_code"}))).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(rig.checkpoint(&id, "screen_step").await.is_some(), "the record of the step is kept");
    assert_eq!(rig.checkpoint(&id, "screen_reading").await, Some(accounting));
    assert!(rig.checkpoint(&id, "source").await.is_some());
    *rig.fail_on.lock().unwrap() = None;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst), rig.probe.sent()), (1, 1, sent));
    rig.probe.assert_no_frame_sent_twice("retry");
    assert_eq!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len(), sent);
}

/// The app closes in the middle of a reading and starts again: the frame that was on its way is not sent a
/// second time, and the frames that had not been sent are.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_in_the_middle_of_a_reading_never_leads_to_a_frame_sent_twice() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let stop = rig.stop.clone();
    // The first frame is answered after the app was told to close and the worker's watcher saw it.
    rig.probe.answer = Arc::new(move |_| {
        stop.store(true, Ordering::SeqCst);
        // `block_in_place` lets the runtime run the worker's watcher on another thread meanwhile.
        tokio::task::block_in_place(|| std::thread::sleep(std::time::Duration::from_millis(300)));
        PictureAnswer::Text(reading_text())
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "queued", "paused for the next launch");
    assert_eq!(rig.probe.sent(), 1);
    let paused = rig.record(&id).await;
    assert!(!paused.done);
    let (accepted, pending) = (paused.snippets.len(), paused.pending().len());
    assert_eq!(accepted, 1, "what was read is kept");
    assert!(pending >= 1, "what was not sent is still to be sent: {paused:?}");
    rig.assert_no_picture_left("paused in the reading");

    // The next launch.
    rig.stop.store(false, Ordering::SeqCst);
    rig.probe.answer = Arc::new(|_| PictureAnswer::Text(reading_text()));
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.probe.sent(), 1 + pending, "only the frames that had not been sent");
    rig.probe.assert_no_frame_sent_twice("after the next launch");
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 1);
    let track = rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().clone();
    assert_eq!(track.len(), 1 + pending);
    rig.assert_no_picture_left("after the next launch");
}

/// The ledger says "sending" BEFORE the provider is called, for the frame that is on its way and no other; every
/// answer is saved when it arrives. A hard stop inside the call so loses at most that one frame: the readings
/// already paid for are in the record, and the frames not yet sent are still to be sent.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_frame_in_flight_is_marked_sending_and_each_answer_is_saved_when_it_arrives() {
    use crate::screen_job::FrameState::{Accepted, Pending, Sending};
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let pool = rig.library.state.pool().unwrap();
    let during: Arc<Mutex<Vec<(usize, Value, Value)>>> = Default::default();
    let noted = during.clone();
    rig.probe.answer = Arc::new(move |index| {
        let (stored, outcome) = tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let id = job_id_of(&pool).await;
                (load_checkpoint_value(&pool, &id, "screen_step").await, load_checkpoint_value(&pool, &id, "screen_reading").await)
            })
        });
        noted.lock().unwrap().push((index, stored.unwrap_or(Value::Null), outcome.unwrap_or(Value::Null)));
        PictureAnswer::WithUsage(reading_text(), json!({"prompt_tokens": 10, "completion_tokens": 20}))
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let seen = during.lock().unwrap().clone();
    let planned = rig.record(&id).await.frames.len();
    assert!(planned >= 2 && seen.len() == planned, "{planned} frames, {} calls", seen.len());
    for (index, stored, outcome) in seen {
        let record = crate::screen_job::Record::from_value(&stored).expect("a record");
        assert!(!record.done, "call {index}");
        let states: Vec<_> = record.frames.iter().map(|frame| frame.state).collect();
        let expected: Vec<_> = (0..planned).map(|at| if at < index { Accepted } else if at == index { Sending } else { Pending }).collect();
        assert_eq!(states, expected, "call {index}: only this frame is on its way, the earlier ones keep their answers");
        assert_eq!(record.snippets.len(), index, "call {index}: every answer so far is already saved");
        // The accounting of the readings so far is saved too.
        assert_eq!(outcome["frames_sent"].as_u64().unwrap_or(0) as usize, index, "call {index}");
    }
}

/// A hard stop at any point (a kill, a crash, a power cut): the record says what it said at that point. After
/// the restart the frames with an answer keep it, the frame that was on its way is lost (it may have been
/// sent, and is not sent again), and the frames not yet sent are fetched and sent once.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_cut_at_any_point_keeps_what_it_paid_for_and_sends_the_rest_once() {
    use crate::screen_job::FrameState::{Accepted, Lost};
    let seconds = [70.0, 160.0, 250.0, 340.0];
    let hash = crate::models::content_hash(captions()["snippets"].as_array().unwrap());
    // `cut` frames have an answer; then either one frame is on its way (`in_flight`) or none is.
    for (cut, in_flight) in [(0usize, true), (1, true), (2, true), (3, true), (4, false), (0, false), (2, false)] {
        let rig = Rig::chosen(false).await;
        let id = rig.queue().await;
        let mut record = crate::screen_job::Record::plan(VIDEO, &hash, 365.0, 0.5, &seconds);
        record.job_id = id.clone();
        let paid: Vec<Value> = record.frames[..cut]
            .iter()
            .map(|frame| crate::screen::accept_reading(&serde_json::from_str(&reading_text()).unwrap(), &frame.id, frame.second).unwrap())
            .collect();
        let ids: Vec<String> = record.frames[..cut].iter().map(|frame| frame.id.clone()).collect();
        record.apply_reading(&ids, &crate::screen_read::Reading { snippets: paid.clone(), ..Default::default() });
        if in_flight {
            let id = record.frames[cut].id.clone();
            record.sending(&[id]);
        }
        let case = format!("{cut} answered, {}", if in_flight { "one in flight" } else { "none in flight" });
        sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)")
            .bind(&id)
            .bind("screen_step")
            .bind(record.to_value().to_string())
            .bind(utcnow())
            .execute(&rig.library.state.pool().unwrap())
            .await
            .unwrap();
        assert!(rig.run().await, "{case}");
        assert_eq!(rig.state(&id).await, "complete", "{case}");
        assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 0, "{case}: the plan is reused");
        let first_to_send = cut + usize::from(in_flight);
        let to_send = seconds.len() - first_to_send;
        let fetched: Vec<Vec<f64>> = rig.tools.calls.fetched_seconds.lock().unwrap().clone();
        assert_eq!(fetched, if to_send == 0 { Vec::<Vec<f64>>::new() } else { vec![seconds[first_to_send..].to_vec()] }, "{case}: only the frames never sent are fetched");
        assert_eq!(rig.probe.sent(), to_send, "{case}");
        rig.probe.assert_no_frame_sent_twice(&case);
        let after = rig.record(&id).await;
        let states: Vec<_> = after.frames.iter().map(|frame| frame.state).collect();
        let expected: Vec<_> = (0..seconds.len()).map(|at| if in_flight && at == cut { Lost } else { Accepted }).collect();
        assert_eq!(states, expected, "{case}");
        // The readings paid for before the stop are in the track as they were; the new ones follow.
        let track = rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().clone();
        assert_eq!(track.len(), seconds.len() - usize::from(in_flight), "{case}");
        for snippet in &paid {
            let kept = track.iter().find(|item| item["id"] == snippet["id"]).unwrap_or_else(|| panic!("{case}: {} was lost", snippet["id"]));
            assert_eq!(kept["items"], snippet["items"], "{case}");
        }
        assert!(after.reason.is_none() || (cut == 0 && in_flight && to_send == 0), "{case}: {after:?}");
        rig.assert_no_picture_left(&case);
    }
}
async fn job_id_of(pool: &sqlx::SqlitePool) -> String {
    sqlx::query("SELECT id FROM jobs LIMIT 1").fetch_one(pool).await.unwrap().get(0)
}

// ---- Behaviour 9: the progress text ----

/// While the step runs the owner sees short plain lines under one stage label ("Choosing visuals"), and no
/// text from a tool, a provider or a picture.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_sees_short_progress_lines_while_the_step_runs() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let pool = rig.library.state.pool().unwrap();
    let lines: Arc<Mutex<Vec<Value>>> = Default::default();
    let read_progress = {
        let (pool, lines) = (pool.clone(), lines.clone());
        move || {
            let progress = tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    let row = sqlx::query("SELECT state, progress FROM jobs LIMIT 1").fetch_one(&pool).await.unwrap();
                    let (state, progress): (String, String) = (row.get("state"), row.get("progress"));
                    json!({"state": state, "progress": serde_json::from_str::<Value>(&progress).unwrap_or(Value::Null)})
                })
            });
            lines.lock().unwrap().push(progress);
        }
    };
    let (in_look, in_frames) = (read_progress.clone(), read_progress.clone());
    rig.tools = rig.tools.clone().in_look(move |_| in_look()).in_frames(move |_| in_frames());
    let answering = read_progress.clone();
    rig.probe.answer = Arc::new(move |index| {
        if index == 0 {
            answering();
        }
        PictureAnswer::Text(reading_text())
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let seen = lines.lock().unwrap().clone();
    let messages: Vec<String> = seen.iter().map(|item| item["progress"]["message"].as_str().unwrap_or_default().to_string()).collect();
    let planned = rig.record(&id).await.frames.len();
    assert_eq!(
        messages,
        vec![
            "Looking at the video's pictures.".to_string(),
            format!("Getting {planned} pictures of the video."),
            format!("Reading the text on {planned} pictures."),
        ]
    );
    for item in &seen {
        assert_eq!((item["state"].as_str(), item["progress"]["stage"].as_str()), (Some("selecting_visuals"), Some("selecting_visuals")));
    }
    assert!(messages.iter().all(|message| message.len() < 60));
}

// ---- A copy of another job's checkpoints (a new job for a video that has a piece) ----

/// What `new_job` does for a video that already has a piece: it copies the checkpoints of the earlier job. A
/// record with readings is used (they were paid for; no download, no send); a refusal or a failure of the
/// earlier job does not stand for the new one.
async fn copy_checkpoints(rig: &Rig, from: &str) -> String {
    let id = rig.queue().await;
    let pool = rig.library.state.pool().unwrap();
    sqlx::query("DELETE FROM checkpoints WHERE job_id=?").bind(&id).execute(&pool).await.unwrap();
    copy_checkpoint_rows(&pool, from, &id).await;
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_job_for_the_same_video_reuses_readings_that_were_paid_for_and_ignores_a_refusal() {
    // The earlier job read the screen.
    let rig = Rig::chosen(false).await;
    let first = rig.queue().await;
    assert!(rig.run().await);
    let sent = rig.probe.sent();
    let track = rig.json_file(&first, "source.json")["screen_snippets"].clone();
    assert!(sent >= 2);
    let second = copy_checkpoints(&rig, &first).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&second).await, "complete");
    assert_eq!((rig.tools.calls.total(), rig.probe.sent()), (2, sent), "no storyboard look, no download, no send for the new job");
    assert_eq!(rig.json_file(&second, "source.json")["screen_snippets"], track);
    rig.probe.assert_no_frame_sent_twice("new job");

    // The earlier job's owner declined the card: the new job asks again, it is not declined for them.
    let rig = Rig::chosen(true).await;
    let first = rig.queue().await;
    assert!(rig.run().await);
    rig.answer_card(&first, false).await;
    assert!(rig.run().await);
    assert_eq!(rig.record(&first).await.reason.as_deref(), Some("declined"));
    let second = copy_checkpoints(&rig, &first).await;
    sqlx::query("UPDATE jobs SET approval=NULL WHERE id=?").bind(&second).execute(&rig.library.state.pool().unwrap()).await.unwrap();
    assert!(rig.run().await);
    assert_eq!(rig.state(&second).await, "awaiting_approval", "the card is asked again for the new job");
    assert!(crate::screen_read::is_card(&rig.job(&second).await["approval"]));
}

// ---- Asking before fetching ----

/// The remembered tick: no card, no wait; the frames are fetched once and sent in the same run.
#[tokio::test(flavor = "multi_thread")]
async fn with_the_tick_the_frames_are_fetched_and_sent_in_one_run_without_a_wait() {
    let rig = Rig::chosen(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let planned = rig.record(&id).await.frames.len();
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst), rig.probe.sent()), (1, 1, planned));
    assert!(rig.job(&id).await["approval"].is_null(), "no card was made");
}

/// The gate is also the last guard before a send: the owner turns the question on while the frames are being
/// fetched (after the step was cleared). The send stops, the job waits with the card, nothing was sent; after
/// the yes the frames are fetched once more (the situation changed) and each is sent once.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_while_the_frames_are_fetched_still_stops_the_send() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let pool = rig.library.state.pool().unwrap();
    let changed = Arc::new(AtomicBool::new(false));
    let once = changed.clone();
    rig.tools = rig.tools.clone().in_frames(move |_| {
        if !once.swap(true, Ordering::SeqCst) {
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    sqlx::query("INSERT INTO settings(key,value) VALUES('picture_ask_before_send','true') ON CONFLICT(key) DO UPDATE SET value=excluded.value")
                        .execute(&pool)
                        .await
                        .unwrap();
                })
            });
        }
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "awaiting_approval");
    assert_eq!(rig.probe.sent(), 0, "nothing was sent after the owner turned the question on");
    assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 1);
    let record = rig.record(&id).await;
    assert!(!record.done && record.pending().len() == record.frames.len(), "every frame is still to be sent: {record:?}");
    rig.assert_no_picture_left("stopped at the last guard");
    rig.answer_card(&id, true).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 2);
    assert_eq!(rig.probe.sent(), record.frames.len());
    rig.probe.assert_no_frame_sent_twice("last guard");
}

/// The gate runs before each send, so a question that comes up in the middle of a run (the owner turned it on
/// while the pictures were being read) stops the run there: what was read is kept, the card names the frames
/// still to be sent, and after the yes only those are fetched and sent, once.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_asked_in_the_middle_of_a_run_names_the_frames_still_to_be_sent() {
    use crate::screen_job::FrameState::{Accepted, Pending};
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    let pool = rig.library.state.pool().unwrap();
    rig.probe.answer = Arc::new(move |index| {
        if index == 1 {
            // The owner turns the question on while the second picture is being read.
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    sqlx::query("INSERT INTO settings(key,value) VALUES('picture_ask_before_send','true') ON CONFLICT(key) DO UPDATE SET value=excluded.value")
                        .execute(&pool)
                        .await
                        .unwrap();
                })
            });
        }
        PictureAnswer::Text(reading_text())
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "awaiting_approval");
    let waiting = rig.record(&id).await;
    let planned = waiting.frames.len();
    assert!(planned >= 3, "{planned}");
    assert_eq!(rig.probe.sent(), 2, "the two pictures read before the question came up");
    let states: Vec<_> = waiting.frames.iter().map(|frame| frame.state).collect();
    assert_eq!(states, (0..planned).map(|at| if at < 2 { Accepted } else { Pending }).collect::<Vec<_>>());
    assert_eq!(waiting.snippets.len(), 2, "what was read is kept");
    let card = rig.job(&id).await["approval"].clone();
    assert_eq!(card["frames"].as_u64(), Some(planned as u64 - 2), "the card names the frames still to be sent");
    rig.assert_no_picture_left("waiting in the middle of a run");

    rig.answer_card(&id, true).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let fetched: Vec<usize> = rig.tools.calls.fetched_seconds.lock().unwrap().iter().map(Vec::len).collect();
    assert_eq!(fetched, vec![planned, planned - 2], "after the yes only the frames still to be sent are fetched");
    assert_eq!(rig.probe.sent(), planned);
    rig.probe.assert_no_frame_sent_twice("a question in the middle of a run");
    assert_eq!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len(), planned);
    assert_eq!(rig.probe.sent() as u64 - 2, card["frames"].as_u64().unwrap(), "the card named the number sent after it");
}

/// An error that would fail every frame (a bad key, a spent quota) ends the reading at that frame: the frames
/// before it keep their answers, the frames after it are not sent and stay pending, and the job goes on.
#[tokio::test(flavor = "multi_thread")]
async fn an_error_that_would_fail_every_frame_ends_the_reading_where_it_happens() {
    use crate::screen_job::FrameState::{Accepted, Pending, Rejected};
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    rig.probe.answer = Arc::new(|index| match index {
        0 | 1 => PictureAnswer::Text(reading_text()),
        _ => PictureAnswer::Fail(ProviderError::new("quota", "PROVIDER-TEXT-LEAK quota")),
    });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.probe.sent(), 3, "the third call failed and no frame was sent after it");
    let record = rig.record(&id).await;
    let planned = record.frames.len();
    assert!(planned >= 4, "{planned}");
    let states: Vec<_> = record.frames.iter().map(|frame| frame.state).collect();
    assert_eq!(states, (0..planned).map(|at| match at { 0 | 1 => Accepted, 2 => Rejected, _ => Pending }).collect::<Vec<_>>());
    assert_eq!(record.frames[2].code.as_deref(), Some("quota"));
    assert!(record.done && record.reason.is_none(), "two readings were kept: {record:?}");
    rig.probe.assert_no_frame_sent_twice("a stopped reading");
    rig.assert_no_outside_text("a stopped reading");
}

// ---- A subscription provider chosen for pictures (change `subscription-pictures`) ----

/// The usage limit of the subscription ends the reading where it happens: what was read is kept, the frames after
/// it are not sent, the job goes on, and the piece says in one app-written line that its screen content is
/// incomplete because the limit of the subscription was reached. No tool text is kept anywhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_usage_limit_of_the_subscription_keeps_what_was_read_and_the_piece_says_so() {
    use crate::screen_job::FrameState::{Accepted, Pending, Rejected};
    for name in ["claude_code", "codex"] {
        let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
        rig.provider_name = name;
        rig.probe.answer = Arc::new(|index| match index {
            0 | 1 => PictureAnswer::Text(reading_text()),
            _ => PictureAnswer::Fail(ProviderError::new("quota", "PROVIDER-TEXT-LEAK quota")),
        });
        rig.choose(false).await;
        let id = rig.queue().await;
        assert!(rig.run().await);
        assert_eq!(rig.state(&id).await, "complete", "{name}");
        assert_eq!(rig.probe.sent(), 3, "{name}: the third call met the limit and no frame was sent after it (no retry)");
        let record = rig.record(&id).await;
        let planned = record.frames.len();
        let states: Vec<_> = record.frames.iter().map(|frame| frame.state).collect();
        assert_eq!(states, (0..planned).map(|at| match at { 0 | 1 => Accepted, 2 => Rejected, _ => Pending }).collect::<Vec<_>>(), "{name}");
        assert_eq!(record.frames[2].code.as_deref(), Some("subscription_limit"), "{name}");
        assert!(record.done && record.reason.is_none() && record.cut_short() == Some("subscription_limit"), "{name}: {record:?}");
        // The piece: the screen track holds the two readings, and one line says the reading stopped at the limit.
        assert_eq!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len(), 2, "{name}");
        let knowledge = rig.json_file(&id, "knowledge.json");
        let line = crate::screen_job::limitation_line("subscription_limit");
        let lines: Vec<&str> = knowledge["limitations"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|text| text.starts_with("Screen content")).collect();
        assert_eq!(lines, [line.as_str()], "{name}");
        assert!(line.contains("usage limit") && line.contains("subscription") && line.contains("stopped"), "{line}");
        rig.probe.assert_no_frame_sent_twice("a usage limit");
        rig.assert_no_outside_text("a usage limit");
        rig.assert_no_picture_left("a usage limit");
        // The same job again, as after a restart: the reading is over and nothing is sent again.
        rig.requeue(&id).await;
        assert!(rig.run().await);
        assert_eq!(rig.probe.sent(), 3, "{name}: nothing was sent again");
    }
}

/// The limit comes with the first frame: nothing was read, the reason is the limit, and the piece is the speech
/// piece with the same line.
#[tokio::test(flavor = "multi_thread")]
async fn a_usage_limit_before_any_reading_gives_a_piece_without_screen_content_and_the_same_line() {
    let plain = plain_piece().await;
    let mut rig = Rig::new(FakeTools::slides(4), Probe::answering(|_| PictureAnswer::Fail(ProviderError::new("quota", "PROVIDER-TEXT-LEAK quota")))).await;
    rig.provider_name = "claude_code";
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.probe.sent(), 1);
    let record = rig.record(&id).await;
    assert_eq!(record.reason.as_deref(), Some("subscription_limit"));
    let knowledge = rig.json_file(&id, "knowledge.json");
    let line = crate::screen_job::limitation_line("subscription_limit");
    assert_eq!(speech_of(&knowledge)["limitations"].as_array().unwrap().iter().filter(|item| item.as_str() == Some(line.as_str())).count(), 1);
    assert_eq!(rig.json_file(&id, "generation.json")["screen_pass"]["reason"], "subscription_limit");
    let mut speech = knowledge.clone();
    speech["limitations"] = plain.knowledge["limitations"].clone();
    assert_eq!(speech, plain.knowledge, "the speech is what it was");
    rig.assert_no_outside_text("a usage limit");
}

/// A subscription tool that fails three frames in a row (a time limit, a failed call, an unreadable answer) is not
/// working: the reading ends there, what was read is kept, the frames after it are not sent, the job goes on, and the
/// piece says so in one app-written line. A provider that bills is tried on every frame, as before.
#[tokio::test(flavor = "multi_thread")]
async fn three_failures_in_a_row_on_a_subscription_tool_end_the_reading_and_the_piece_says_so() {
    use crate::screen_job::FrameState::{Accepted, Pending, Rejected};
    let failing = |index: usize| match index {
        0 => PictureAnswer::Text(reading_text()),
        1 => PictureAnswer::Fail(ProviderError::new("timeout", "PROVIDER-TEXT-LEAK timeout")),
        2 => PictureAnswer::Fail(ProviderError::new("provider_failed", "PROVIDER-TEXT-LEAK failed")),
        _ => PictureAnswer::Fail(ProviderError::new("invalid_output", "PROVIDER-TEXT-LEAK output")),
    };
    let mut rig = Rig::new(FakeTools::slides(8), Probe::good()).await;
    rig.provider_name = "claude_code";
    rig.probe.answer = Arc::new(failing);
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.probe.sent(), 4, "the fourth call was the third failure in a row; nothing was sent after it");
    let record = rig.record(&id).await;
    let planned = record.frames.len();
    assert!(planned > 4, "{planned}");
    let states: Vec<_> = record.frames.iter().map(|frame| frame.state).collect();
    assert_eq!(states, (0..planned).map(|at| match at { 0 => Accepted, 1..=3 => Rejected, _ => Pending }).collect::<Vec<_>>());
    let codes: Vec<_> = record.frames.iter().take(4).map(|frame| frame.code.clone()).collect();
    assert_eq!(codes, [None, Some("timeout".into()), Some("provider_failed".into()), Some("subscription_unreliable".into())]);
    assert!(record.done && record.reason.is_none() && record.cut_short() == Some("subscription_unreliable"), "{record:?}");
    assert_eq!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len(), 1, "what was read is kept");
    let knowledge = rig.json_file(&id, "knowledge.json");
    let line = crate::screen_job::limitation_line("subscription_unreliable");
    let lines: Vec<&str> = knowledge["limitations"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|text| text.starts_with("Screen content")).collect();
    assert_eq!(lines, [line.as_str()]);
    rig.probe.assert_no_frame_sent_twice("three failures in a row");
    rig.assert_no_outside_text("three failures in a row");
    rig.assert_no_picture_left("three failures in a row");
    // The same job again, as after a restart: the reading is over and nothing is sent again.
    rig.requeue(&id).await;
    assert!(rig.run().await);
    assert_eq!(rig.probe.sent(), 4, "nothing was sent again");

    // Failures that are not in a row never add up.
    let mut rig = Rig::new(FakeTools::slides(8), Probe::good()).await;
    rig.provider_name = "claude_code";
    rig.probe.answer = Arc::new(|index| if index % 3 == 2 { PictureAnswer::Text(reading_text()) } else { PictureAnswer::Fail(ProviderError::new("timeout", "x")) });
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    let record = rig.record(&id).await;
    assert_eq!(rig.probe.sent(), record.frames.len(), "every frame was tried");
    assert_ne!(record.cut_short(), Some("subscription_unreliable"));

    // A provider that bills is tried on every frame, whatever it answers.
    let mut rig = Rig::new(FakeTools::slides(8), Probe::good()).await;
    rig.probe.answer = Arc::new(|_| PictureAnswer::Fail(ProviderError::new("timeout", "x")));
    rig.choose(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    let record = rig.record(&id).await;
    assert_eq!(rig.probe.sent(), record.frames.len(), "every frame was tried");
    assert_eq!(record.cut_short(), None);
}

/// A subscription provider goes through the same card: the job waits, the card has no money figure, and after the
/// yes each frame is sent once.
#[tokio::test(flavor = "multi_thread")]
async fn a_subscription_provider_asks_with_the_card_and_after_the_yes_sends_each_frame_once() {
    let mut rig = Rig::new(FakeTools::slides(4), Probe::good()).await;
    rig.provider_name = "codex";
    rig.choose(true).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "awaiting_approval");
    assert_eq!(rig.probe.sent(), 0);
    let card = rig.job(&id).await["approval"].clone();
    assert!(crate::screen_read::is_card(&card), "{card}");
    assert_eq!(card["subscription"], true);
    assert_eq!(card["provider"], "codex");
    assert_eq!(card["endpoint"], crate::providers::CLI_ENDPOINT);
    assert_eq!(card["estimate"], json!({"known": false}));
    rig.answer_card(&id, true).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let planned = rig.record(&id).await.frames.len();
    assert_eq!(rig.probe.sent(), planned);
    rig.probe.assert_no_frame_sent_twice("a subscription provider");
    assert_eq!(rig.json_file(&id, "source.json")["screen_snippets"].as_array().unwrap().len(), planned);
    rig.assert_no_picture_left("a subscription provider");
}
// ---- A new job made by `new_job` for a video that already has a piece with the same settings ----

async fn checkpoint_names(rig: &Rig, id: &str) -> Vec<String> {
    sqlx::query("SELECT name FROM checkpoints WHERE job_id=? ORDER BY name")
        .bind(id)
        .fetch_all(&rig.library.state.pool().unwrap())
        .await
        .unwrap()
        .iter()
        .map(|row| row.get::<String, _>("name"))
        .collect()
}

async fn regenerate(rig: &Rig) -> String {
    let url = format!("https://www.youtube.com/watch?v={VIDEO}");
    let response = new_job(State(rig.library.state.clone()), Json(json!({"url": url, "regenerate": true}))).await;
    let (status, body) = body_of(response).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["job"]["id"].as_str().expect("a new job").to_string()
}

/// A piece with the same settings exists, so `new_job` copies only the captions. The new job also uses the
/// earlier job's finished record, because it holds readings of the same video and captions: no storyboard
/// look, no fetch, no send; the track is the earlier one.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_job_for_the_same_video_does_not_pay_again_for_readings_an_earlier_job_paid_for() {
    let rig = Rig::chosen(false).await;
    let first = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&first).await, "complete");
    let sent = rig.probe.sent();
    let calls = (rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst));
    assert_eq!(calls, (1, 1));
    let track = rig.json_file(&first, "source.json")["screen_snippets"].clone();
    assert!(track.as_array().is_some_and(|track| track.len() >= 2));

    let second = regenerate(&rig).await;
    assert_ne!(second, first);
    // The captions and the record of the readings were handed on; nothing else (the piece is made again).
    assert_eq!(checkpoint_names(&rig, &second).await, vec!["screen_step".to_string(), "source".to_string()]);
    assert!(rig.run().await);
    assert_eq!(rig.state(&second).await, "complete");
    assert_eq!((rig.tools.calls.looks.load(Ordering::SeqCst), rig.tools.calls.fetches.load(Ordering::SeqCst), rig.probe.sent()), (calls.0, calls.1, sent), "zero looks, zero fetches, zero sends for the new job");
    assert_eq!(rig.json_file(&second, "source.json")["screen_snippets"], track, "the track is the earlier job's");
    rig.probe.assert_no_frame_sent_twice("new job");
    rig.assert_no_picture_left("new job");
}

/// A refusal or a failure of the earlier job is never handed on: the new job asks again.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_job_for_the_same_video_does_not_inherit_a_refusal() {
    let rig = Rig::chosen(true).await;
    let first = rig.queue().await;
    assert!(rig.run().await);
    rig.answer_card(&first, false).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&first).await, "complete");
    assert_eq!(rig.record(&first).await.reason.as_deref(), Some("declined"));

    let second = regenerate(&rig).await;
    assert_eq!(checkpoint_names(&rig, &second).await, vec!["source".to_string()], "a record without readings is not handed on");
    assert!(rig.run().await);
    assert_eq!(rig.state(&second).await, "awaiting_approval", "the card is asked again");
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 2);
    assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 0, "and nothing is fetched before the yes");
}

mod frames;
