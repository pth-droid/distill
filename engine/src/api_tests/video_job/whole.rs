//! The whole job with nothing of the drawing replaced: the scenes of the app, the installed Edge or Chrome, and FFmpeg.
//! Only what costs money is a stand-in: the text AI is the fixture provider, the voice is `test_voice_service`. Start these
//! tests from PowerShell, one at a time.

use std::time::{Duration, Instant};

use super::*;
use crate::providers::Cancelled;
use crate::video::draw::{Browser, DrawReport};
use crate::video::job::{Step, Steps};
use crate::video::sound::Placed;
use crate::video::voice::{ServiceInfo, VoiceService};
use crate::video::VideoError;

/// The steps of the app, with the voice of the stand-in. It keeps the time of each step.
struct RealSteps {
    app: Arc<dyn Steps>,
    voice: String,
    began: Mutex<Vec<(&'static str, Instant)>>,
    took: Mutex<Vec<(&'static str, Duration)>>,
}

impl RealSteps {
    fn timed<'a, T: 'a>(&'a self, name: &'static str, step: Step<'a, T>) -> Step<'a, T> {
        Box::pin(async move {
            let began = Instant::now();
            self.began.lock().unwrap().push((name, began));
            let made = step.await;
            self.took.lock().unwrap().push((name, began.elapsed()));
            made
        })
    }

    fn seconds(&self, name: &str) -> f64 {
        self.took.lock().unwrap().iter().rfind(|(step, _)| *step == name).map_or(0.0, |(_, took)| took.as_secs_f64())
    }

    fn since(&self, name: &str) -> f64 {
        self.began.lock().unwrap().iter().rfind(|(step, _)| *step == name).unwrap().1.elapsed().as_secs_f64()
    }
}

impl Steps for RealSteps {
    fn browser(&self) -> Result<Browser, VideoError> {
        self.app.browser()
    }

    fn ffmpeg<'a>(&'a self, say: &'a (dyn Fn(String) + Send + Sync), cancelled: &'a Cancelled) -> Step<'a, ()> {
        assert!(crate::ffmpeg::ready(), "a test never downloads FFmpeg: name it in DISTILL_FFMPEG and DISTILL_FFPROBE");
        self.app.ffmpeg(say, cancelled)
    }

    fn voice_info(&self, settings: &Map<String, Value>) -> Option<ServiceInfo> {
        crate::video::voice::service(settings).map(|info| ServiceInfo { ready: true, ..info })
    }

    fn voice(&self) -> VoiceService {
        VoiceService::at(&self.voice, Some(KEY))
    }

    fn show(&self, script: &Value, timeline: &Value, format: &str, look: &str, colours: &Value) -> Value {
        self.app.show(script, timeline, format, look, colours)
    }

    fn sound<'a>(&'a self, clips: &'a [Placed], seconds: f64, out: &'a Path, cancelled: &'a Cancelled) -> Step<'a, ()> {
        self.timed("sound", self.app.sound(clips, seconds, out, cancelled))
    }

    fn draw<'a>(
        &'a self, show: &'a Value, browser: &'a Browser, out: &'a Path, cancelled: &'a Cancelled, progress: &'a (dyn Fn(u64) + Send + Sync),
    ) -> Step<'a, DrawReport> {
        self.timed("draw", self.app.draw(show, browser, out, cancelled, progress))
    }

    fn mux<'a>(&'a self, h264: &'a Path, sound: Option<&'a Path>, frames: u64, out: &'a Path, cancelled: &'a Cancelled) -> Step<'a, ()> {
        self.timed("mux", self.app.mux(h264, sound, frames, out, cancelled))
    }
}

/// Six ideas about roasting, with a time in the source for each of them: enough for nine scenes.
const IDEAS: [(&str, &str, &str, &str, f64, &str); 6] = [
    ("heat", "Nhiệt quyết định tốc độ rang", "Nhiệt cao hơn làm các phản ứng trong hạt diễn ra nhanh hơn và khó dừng đúng lúc.", "concept", 12.4, "source"),
    ("steps", "Ba bước của một mẻ rang", "Gia nhiệt cho hạt, quan sát màu, rồi dừng khi hạt đạt màu mong muốn.", "mechanism", 185.0, "source"),
    ("time", "Thời gian đổi hương thơm", "Rang lâu hơn làm giảm một phần vị chua và làm hương thơm đậm hơn.", "concept", 754.0, "inference"),
    ("quote", "Màu là dấu hiệu dễ thấy nhất", "Người rang nhìn màu hạt trước khi nghe tiếng nổ.", "concept", 1204.9, "source"),
    ("origin", "Nguồn gốc hạt cũng quan trọng", "Hạt từ các vùng khác nhau cho vị khác nhau dù rang giống hệt nhau.", "example", 2410.0, "uncertain"),
    ("choice", "Rang nhạt hay rang đậm", "Rang nhạt giữ hương của vùng trồng, còn rang đậm cho vị mạnh của lửa.", "concept", 3725.0, "source"),
];
const QUOTE: &str = "Màu của hạt nói sự thật trước khi tiếng nổ đầu tiên vang lên.";

/// A studio whose piece has these six ideas, a deck in the look, and the app at a port of its own.
async fn real_studio(look: &str) -> (Studio, Arc<RealSteps>) {
    let mut studio = Studio::with("lecture", Some(look)).await;
    let read = |name: &str| -> Value { serde_json::from_str(&std::fs::read_to_string(studio.folder.join(name)).unwrap()).unwrap() };
    let (mut source, mut knowledge) = (read("source.json"), read("knowledge.json"));
    source["snippets"] = IDEAS.iter().map(|(id, _, summary, _, start, _)| json!({"id": format!("s-{id}"), "text": summary, "start": start, "end": start + 40.0})).collect();
    source["metadata"]["author"] = json!("Xưởng rang Cầu Đất");
    knowledge["units"] = IDEAS.iter()
        .map(|(id, title, summary, kind, _, status)| {
            // Only one of them has words short enough for the scene of a quote.
            let quote = if *id == "quote" { QUOTE.to_string() } else { format!("{summary} ").repeat(3) };
            json!({"id": id, "title": title, "summary": summary, "explanation": "", "kind": kind, "status": status, "caveats": [], "technical_terms": [], "child_ids": [],
                   "needs_visual": false, "evidence": [{"snippet_ids": [format!("s-{id}")], "quote": quote.trim()}]})
        })
        .collect();
    // The rest of the fixture names its own ideas.
    let ids: Vec<&str> = IDEAS.iter().map(|idea| idea.0).collect();
    (knowledge["overview_ids"], knowledge["relationships"], knowledge["sections"]) = (json!(ids), json!([]), json!([]));
    knowledge["source_coverage"] = source["snippets"].as_array().unwrap().iter().map(|snippet| snippet["id"].clone()).collect();
    knowledge["main_conclusion"] = json!("Nhiệt, thời gian và nguồn gốc hạt cùng định hình ly cà phê của bạn.");
    source["content_hash"] = json!(""); // The check of the records counts it again.
    crate::models::normalize_transcript(&mut source).unwrap();
    crate::models::normalize_knowledge(&mut knowledge).unwrap();
    pipeline::write_json(&studio.folder.join("source.json"), &source).unwrap();
    pipeline::write_json(&studio.folder.join("knowledge.json"), &knowledge).unwrap();

    let steps = Arc::new(RealSteps { app: StepSet::default().get(), voice: studio.voice.address.clone(), began: Mutex::default(), took: Mutex::default() });
    studio.library.state.video = StepSet::of(steps.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    crate::video::draw::served_at(listener.local_addr().unwrap().port());
    let app = crate::build_router(studio.library.state.clone(), &studio.library.root.join("ui"));
    tokio::spawn(async move { axum::serve(listener, app).await });
    (studio, steps)
}

/// What ffprobe says about a finished file, with the pictures counted.
fn probed(file: &Path) -> Value {
    let output = std::process::Command::new(crate::ffmpeg::find("ffprobe").unwrap())
        .args(["-v", "error", "-count_frames", "-show_entries", "stream=codec_name,width,height,nb_read_frames,duration", "-of", "json"])
        .arg(file)
        .output()
        .unwrap();
    assert!(output.status.success() && output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

/// A saved video is whole: the size of its format, all its pictures, and a sound as long as they are.
fn assert_whole(studio: &Studio, format: &str, made: &Value) {
    let found = probed(&studio.video(&format!("{format}.mp4")));
    let (picture, sound) = (&found["streams"][0], &found["streams"][1]);
    let size = if format == "upright" { (1080, 1920) } else { (1920, 1080) };
    assert_eq!((picture["codec_name"].as_str(), picture["width"].as_u64(), picture["height"].as_u64()), (Some("h264"), Some(size.0), Some(size.1)), "{found}");
    let seconds = made["seconds"].as_f64().unwrap();
    assert_eq!(picture["nb_read_frames"].as_str().unwrap().parse::<f64>().unwrap(), (seconds * 30.0).round(), "{found}");
    assert_eq!(sound["codec_name"], "aac", "{found}");
    assert!((sound["duration"].as_str().unwrap().parse::<f64>().unwrap() - seconds).abs() < 0.05, "{found}");
}

fn keep(studio: &Studio, format: &str, name: &str) {
    if let Some(folder) = std::env::var_os("DISTILL_TEST_PICTURES") {
        std::fs::copy(studio.video(&format!("{format}.mp4")), Path::new(&folder).join(name)).unwrap();
    }
}

/// AC-V02, AC-V06, AC-V20, AC-V28 with everything real but the AI and the voice: from the queue to the saved MP4 in both
/// formats. The second format asks neither the AI nor the voice service.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg"]
async fn the_whole_job_makes_both_formats_live() {
    let (studio, steps) = real_studio("forest").await;
    let before = records(&studio.folder);
    let mut paid = (0, 0);
    for format in ["upright", "wide"] {
        let began = Instant::now();
        let job = studio.made(spoken(format)).await;
        assert_eq!(job["state"], "complete", "{job}");
        let made = &studio.status().await["videos"][format];
        assert_whole(&studio, format, made);
        println!(
            "live whole job {format}: {:.1} s of video in {:.1} s (sound {:.1}, drawing {:.1}, joining {:.1}); {} script requests and {} voice requests so far",
            made["seconds"].as_f64().unwrap(), began.elapsed().as_secs_f64(), steps.seconds("sound"), steps.seconds("draw"), steps.seconds("mux"),
            studio.asked().len(), studio.voice.seen().len(),
        );
        if format == "upright" {
            paid = (studio.asked().len(), studio.voice.seen().len());
            assert_eq!(paid, (1, 8), "one script, and a clip for each scene but the source");
        }
        assert_eq!(studio.left_in(job["id"].as_str().unwrap()), ["finished.json"], "only the mark of the save stays, no picture and no sound");
        keep(&studio, format, &format!("whole-job-{format}.mp4"));
    }
    assert_eq!((studio.asked().len(), studio.voice.seen().len()), paid, "the second format was paid for");
    assert_eq!(records(&studio.folder), before, "the saved records changed");
    assert_eq!(names(&studio.folder.join("video")), ["script.json", "upright.mp4", "videos.json", "voice", "wide.mp4"]);
}

/// Words for a clip of this length: 27 words are 10 seconds of the stand-in.
fn say(words: usize, text: &str) -> String {
    text.split_whitespace().map(|word| word.trim_matches(['.', ','])).cycle().take(words).collect::<Vec<_>>().join(" ")
}

/// A script of nine scenes (the app adds the last one) that is 90 seconds long with its voice.
fn ninety_seconds() -> Value {
    let idea = |at: usize| {
        let (id, title, summary, ..) = IDEAS[at];
        let support = summary.split_whitespace().take(16).collect::<Vec<_>>().join(" ");
        json!({"kind": "idea", "unit_ids": [id], "texts": {"headline": title, "support": support}, "say": say(27, summary)})
    };
    let hook = "Vì sao hai mẻ rang giống nhau lại cho hai vị khác nhau?";
    let conclusion = "Nhiệt, thời gian và nguồn gốc hạt cùng định hình ly cà phê của bạn.";
    json!({"scenes": [
        {"kind": "hook", "unit_ids": [], "texts": {"line": hook}, "say": say(28, hook)},
        idea(0),
        {"kind": "steps", "unit_ids": ["steps"], "texts": {"title": "Một mẻ rang", "step": ["Gia nhiệt cho hạt", "Quan sát màu", "Dừng đúng lúc"]}, "say": say(28, IDEAS[1].2)},
        idea(2),
        {"kind": "quote", "unit_ids": ["quote"], "texts": {"quote": QUOTE}, "say": say(28, IDEAS[3].2)},
        idea(4),
        idea(5),
        {"kind": "takeaway", "unit_ids": [], "texts": {"line": conclusion}, "say": say(27, conclusion)},
    ]})
}

/// AC-V16: from "script and clips are ready" to the saved file of 90 seconds, under two minutes; three runs.
async fn ninety_seconds_in_time(format: &str) {
    let (studio, steps) = real_studio("maroon").await;
    let knowledge: Value = serde_json::from_str(&std::fs::read_to_string(studio.folder.join("knowledge.json")).unwrap()).unwrap();
    // A refused script would be written again by the fixture provider, and that one is shorter.
    assert_eq!(crate::video::script::check(crate::video::map::catalogue(), &ninety_seconds(), &knowledge), Ok(()));
    *studio.scripts.lock().unwrap() = vec![ninety_seconds()];
    let mut slowest = 0.0_f64;
    for run in 1..=3 {
        let job = studio.made(spoken(format)).await;
        // The sound is the first step after the clips.
        let whole = steps.since("sound");
        assert_eq!(job["state"], "complete", "{job}");
        let made = &studio.status().await["videos"][format];
        assert!((89.0..=92.0).contains(&made["seconds"].as_f64().unwrap()), "{made}");
        assert_whole(&studio, format, made);
        let parts = ["sound", "draw", "mux"].map(|step| steps.seconds(step));
        println!(
            "live 90 s {format} run {run}: {whole:.1} s for {:.1} s of video and {:.1} MB (sound {:.1}, drawing {:.1}, joining {:.1}, the rest {:.1})",
            made["seconds"].as_f64().unwrap(), made["bytes"].as_f64().unwrap() / 1e6, parts[0], parts[1], parts[2], whole - parts.iter().sum::<f64>(),
        );
        slowest = slowest.max(whole);
    }
    assert_eq!((studio.asked().len(), studio.voice.seen().len()), (1, 8), "a later run was paid for");
    keep(&studio, format, &format!("ninety-seconds-{format}.mp4"));
    assert!(slowest < 120.0, "{slowest}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg for minutes; the PC must be quiet"]
async fn ninety_seconds_upright_are_made_in_time_live() {
    ninety_seconds_in_time("upright").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg for minutes; the PC must be quiet"]
async fn ninety_seconds_wide_are_made_in_time_live() {
    ninety_seconds_in_time("wide").await;
}
