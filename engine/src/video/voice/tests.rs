//! Tests of the clips with a stand-in for the voice service on this computer. No real service, network or credential store
//! is used.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::test_voice_service::{spoken, tone, Answer, VoiceStandIn};

const KEY: &str = "test-key-0123";
const ONE: &str = "Tiền gửi sinh lãi, và lãi lại sinh thêm lãi mỗi năm.";
const TWO: &str = "Bắt đầu sớm mười năm có lợi hơn gửi gấp đôi.";

struct Piece(PathBuf);

impl Piece {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("distill-voice-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn voice(&self) -> PathBuf {
        self.0.join("video").join("voice")
    }

    /// The names of the files in the clip folder that end so.
    fn files(&self, end: &str) -> Vec<String> {
        let Ok(folder) = std::fs::read_dir(self.voice()) else { return Vec::new() };
        let mut names: Vec<_> = folder.map(|file| file.unwrap().file_name().into_string().unwrap()).filter(|name| name.ends_with(end)).collect();
        names.sort();
        names
    }

    /// The one file with this ending.
    fn file(&self, end: &str) -> PathBuf {
        let names = self.files(end);
        assert_eq!(names.len(), 1, "{end}: {names:?}");
        self.voice().join(&names[0])
    }
}

impl Drop for Piece {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn script_of(says: &[&str]) -> Value {
    let scenes: Vec<Value> = says
        .iter()
        .enumerate()
        .map(|(at, say)| json!({"id": format!("s{:02}", at + 1), "kind": "idea", "unit_ids": ["UNIT-ID"], "texts": {"headline": "ON SCREEN"}, "say": say}))
        .collect();
    json!({"version": 1, "language": "vi", "provider": "PROVIDER", "title": "THE TITLE", "scenes": scenes})
}

fn reading<'a>(piece: &'a Piece, script: &'a Value, ask: Ask<'a>) -> Reading<'a> {
    Reading { piece: &piece.0, script, paid_use: paid_use(true, false), ask, cancelled: None }
}

async fn run(service: &VoiceStandIn, piece: &Piece, script: &Value) -> Result<BTreeMap<String, Clip>, VideoError> {
    // The worker runs its jobs on tasks, so the work must be able to move between threads.
    fn movable<T: Send>(work: T) -> T {
        work
    }
    movable(clips(&VoiceService::at(&service.address, Some(KEY)), &reading(piece, script, Ask::ByTheApp))).await
}

async fn again(service: &VoiceStandIn, piece: &Piece, script: &Value, press: &str) -> Result<BTreeMap<String, Clip>, VideoError> {
    clips(&VoiceService::at(&service.address, Some(KEY)), &reading(piece, script, Ask::TryAgain { press })).await
}

/// AC-V28: the whole request, field by field, and where the key is.
#[tokio::test]
async fn a_request_holds_the_words_and_the_voice_and_nothing_else_of_the_piece() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    let made = run(&service, &piece, &script_of(&[ONE, "", "  "])).await.unwrap();
    assert_eq!(made.keys().collect::<Vec<_>>(), ["s01"], "a scene with no words has no clip");
    let clip = &made["s01"];
    assert!((clip.seconds - 12.0 / 2.7).abs() < 0.01, "{}", clip.seconds);
    assert_eq!(std::fs::read(&clip.path).unwrap(), tone(12.0 / 2.7, 0.25));

    let seen = service.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].line, "POST /v1beta/interactions HTTP/1.1");
    assert_eq!(
        seen[0].body,
        json!({
            "model": "gemini-3.8-flash-tts",
            "input": [{"type": "user_input", "content": [{"type": "text", "text": ONE}]}],
            "response_format": {"type": "audio"},
            "generation_config": {"speech_config": [{"voice": "Charon"}]},
            "store": false
        })
    );
    let with_key: Vec<_> = seen[0].headers.iter().filter(|(_, value)| value.contains(KEY)).map(|(name, _)| name.as_str()).collect();
    assert_eq!(with_key, ["x-goog-api-key"]);
}

/// AC-V29: the rule, and that `clips` obeys it before anything is sent.
#[tokio::test]
async fn without_a_yes_no_request_is_made() {
    for (yes, standing, allowed) in [(false, false, false), (true, false, true), (false, true, true), (true, true, true)] {
        assert_eq!(paid_use(yes, standing).allowed, allowed, "{yes} {standing}");
    }
    let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
    let mut asked = reading(&piece, &script, Ask::ByTheApp);
    asked.paid_use = paid_use(false, false);
    let error = clips(&VoiceService::at(&service.address, Some(KEY)), &asked).await.unwrap_err();
    assert_eq!(error.code, "paid_approval");
    assert!(service.seen().is_empty() && piece.files("").is_empty());
}

#[tokio::test]
async fn without_a_key_that_can_be_sent_no_request_is_made() {
    let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
    for (key, code) in [(None, "voice_not_set_up"), (Some(""), "voice_not_set_up"), (Some("kh\u{f3}a\n"), "voice_key_refused")] {
        let error = clips(&VoiceService::at(&service.address, key), &reading(&piece, &script, Ask::ByTheApp)).await.unwrap_err();
        assert_eq!(error.code, code, "{key:?}");
    }
    assert!(service.seen().is_empty() && piece.files("").is_empty());
}

/// AC-V29, AC-V20: what is saved is used, with no key, no yes and no request.
#[tokio::test]
async fn saved_clips_are_used_and_only_the_missing_ones_are_asked_for() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    let first = run(&service, &piece, &script_of(&[ONE])).await.unwrap();
    let both = script_of(&[TWO, ONE, TWO]);
    let made = run(&service, &piece, &both).await.unwrap();
    assert_eq!(service.seen().iter().map(|seen| seen.words().to_string()).collect::<Vec<_>>(), [ONE, TWO], "the same words twice are one clip");
    assert_eq!(made["s02"], first["s01"]);
    assert_eq!(made["s01"], made["s03"]);

    let mut asked = reading(&piece, &both, Ask::ByTheApp);
    asked.paid_use = paid_use(false, false);
    assert_eq!(clips(&VoiceService::at(&service.address, None), &asked).await.unwrap(), made);
    assert_eq!(service.seen().len(), 2);
    assert_eq!((piece.files(".wav").len(), piece.files(".json").len(), piece.files("").len()), (2, 2, 4), "{:?}", piece.files(""));

    // Another language is another clip.
    let mut english = script_of(&[ONE]);
    english["language"] = json!("en");
    run(&service, &piece, &english).await.unwrap();
    assert_eq!(service.seen().len(), 3);
}

#[tokio::test]
async fn the_record_of_a_clip_holds_numbers_and_names_of_the_app_only() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    run(&service, &piece, &script_of(&[ONE])).await.unwrap();
    let text = std::fs::read_to_string(piece.file(".json")).unwrap();
    let record: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(record.as_object().unwrap().keys().collect::<Vec<_>>(), ["model", "voice", "language", "seconds", "usage", "made_at"]);
    assert_eq!(record["usage"], json!({"input_tokens": 12, "output_tokens": 80}));
    assert!(!text.contains("SERVICE") && !text.contains(KEY), "{text}");
}

fn names_nothing_secret(error: &VideoError) {
    let text = format!("{error:?}");
    for word in [KEY, "SERVICE", "said_by_the_service", "127.0.0.1", "http", ONE] {
        assert!(!text.contains(word), "{word} is in {text}");
    }
}

/// AC-V29: a refusal stops the run at the first clip that fails, is asked once, and leaves the finished clips and no mark.
#[tokio::test]
async fn a_refusal_stops_the_run_and_the_next_run_asks_only_for_the_missing_clips() {
    for (status, code) in [
        (401, "voice_key_refused"),
        (403, "voice_key_refused"),
        (429, "voice_limit"),
        (400, "voice_failed"),
        (404, "voice_failed"),
        (500, "voice_failed"),
        (503, "voice_failed"),
    ] {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE, TWO, "Ba"]));
        service.answer_next([Answer::Tone, Answer::Status(status)]);
        let error = run(&service, &piece, &script).await.unwrap_err();
        assert_eq!(error.code, code, "{status}");
        names_nothing_secret(&error);
        assert_eq!(service.seen().len(), 2, "{status}: one request for the clip, and none for the scene after it");
        assert_eq!(piece.files("").len(), 2, "{status}: {:?}", piece.files(""));

        assert_eq!(run(&service, &piece, &script).await.unwrap().len(), 3);
        let asked: Vec<_> = service.seen().iter().map(|seen| seen.words().to_string()).collect();
        assert_eq!(asked, [ONE, TWO, TWO, "Ba"], "{status}");
    }
}

/// None of the codes of the voice is one that the worker tries again by itself (`worker.rs`, `handle_error`).
#[test]
fn the_worker_repeats_none_of_the_codes() {
    let source = include_str!("../voice.rs");
    for code in ["quota", "rate_limit", "quota_exhausted", "rate_limited", "temporary", "timeout"] {
        assert!(!source.contains(&format!("\"{code}\"")), "{code}");
    }
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let (service, elsewhere, piece) = (VoiceStandIn::start(), VoiceStandIn::start(), Piece::new());
    service.answer_next([Answer::Redirect(elsewhere.address.clone())]);
    let error = run(&service, &piece, &script_of(&[ONE])).await.unwrap_err();
    assert_eq!(error.code, "voice_failed");
    assert!(elsewhere.seen().is_empty(), "the key and the words went to another address");
    assert!(piece.files("").is_empty());
}

#[tokio::test]
async fn a_service_that_cannot_be_reached_was_not_paid() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    // A port that was free a moment ago, so nothing listens on it.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let nobody = VoiceService::at(&format!("http://127.0.0.1:{port}/"), Some(KEY));
    let script = script_of(&[ONE]);
    let error = clips(&nobody, &reading(&piece, &script, Ask::ByTheApp)).await.unwrap_err();
    assert_eq!(error.code, "voice_failed");
    names_nothing_secret(&error);
    assert!(piece.files("").is_empty(), "no mark: nothing was sent");
    assert!(run(&service, &piece, &script).await.is_ok());
}

/// The app cannot know if such a call was paid for: the mark stays, and only a person may ask again.
#[tokio::test]
async fn a_lost_answer_is_not_asked_for_again_until_a_person_says_so() {
    for lost in [Answer::Drop, Answer::Cut, Answer::Hang, Answer::Status(504), Answer::Status(502), Answer::Status(408)] {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE, TWO]));
        run(&service, &piece, &script_of(&[ONE])).await.unwrap();
        service.answer_next([lost.clone()]);
        let mut voice = VoiceService::at(&service.address, Some(KEY));
        if matches!(lost, Answer::Hang) {
            voice = voice.with_time_limit(Duration::from_secs(3));
        }
        let error = clips(&voice, &reading(&piece, &script, Ask::ByTheApp)).await.unwrap_err();
        assert_eq!(error.code, "voice_unknown", "{lost:?}");
        names_nothing_secret(&error);
        assert_eq!((service.seen().len(), piece.files(".sent").len()), (2, 1), "{lost:?}");

        assert_eq!(run(&service, &piece, &script).await.unwrap_err().code, "voice_unknown", "{lost:?}");
        assert_eq!(service.seen().len(), 2, "{lost:?}: the app asked again by itself");

        assert_eq!(again(&service, &piece, &script, "press-1").await.unwrap().len(), 2);
        assert_eq!(service.seen().len(), 3);
        assert_eq!(piece.files("").len(), 4, "the mark is gone: {:?}", piece.files(""));
    }
}

/// A mark is found before anything is spent on another scene.
#[tokio::test]
async fn a_mark_on_a_late_scene_stops_the_run_before_the_first_request() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    service.answer_next([Answer::Drop]);
    run(&service, &piece, &script_of(&[TWO])).await.unwrap_err();
    assert_eq!(run(&service, &piece, &script_of(&[ONE, TWO])).await.unwrap_err().code, "voice_unknown");
    assert_eq!(service.seen().len(), 1);
}

/// The app ended during the call that a person asked for with "Try again", and the job goes on at the next start with the
/// same press in its input: that press is used up.
#[tokio::test]
async fn one_press_of_try_again_pays_for_one_call() {
    let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
    service.answer_next([Answer::Drop, Answer::Drop, Answer::Silent]);
    run(&service, &piece, &script).await.unwrap_err();
    assert_eq!(again(&service, &piece, &script, "press-1").await.unwrap_err().code, "voice_unknown");
    assert_eq!(again(&service, &piece, &script, "press-1").await.unwrap_err().code, "voice_unknown");
    assert_eq!(service.seen().len(), 2, "the same press asked twice");
    assert_eq!(again(&service, &piece, &script, "press-2").await.unwrap_err().code, "voice_bad_clip");
    assert_eq!(again(&service, &piece, &script, "press-2").await.unwrap_err().code, "voice_bad_clip");
    assert_eq!(service.seen().len(), 3, "the same press asked twice");
    assert!(again(&service, &piece, &script, "press-3").await.is_ok());
    assert_eq!(service.seen().len(), 4);
}

/// AC-V31, and the answers that hold no clip at all. All of them were paid for.
#[tokio::test]
async fn a_bad_clip_is_not_saved_and_not_asked_for_again_until_a_person_says_so() {
    let changed = |change: &dyn Fn(&mut Value)| {
        let mut answer = spoken(&tone(4.0, 0.25));
        change(&mut answer);
        Answer::Body(answer.to_string().into_bytes())
    };
    let bad = [
        Answer::Silent,
        Answer::Short,
        Answer::Body(b"<html>".to_vec()),
        Answer::Body(b"{}".to_vec()),
        Answer::Body(vec![b' '; 13 * 1024 * 1024]),
        changed(&|answer| answer["status"] = json!("incomplete")),
        changed(&|answer| answer["steps"][0]["content"][0]["data"] = json!("SERVICE!")),
        changed(&|answer| answer["steps"][0]["content"] = json!([])),
        changed(&|answer| {
            let step = answer["steps"][0].clone();
            answer["steps"].as_array_mut().unwrap().push(step);
        }),
    ];
    for (number, answer) in bad.into_iter().enumerate() {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
        service.answer_next([answer]);
        let error = run(&service, &piece, &script).await.unwrap_err();
        assert_eq!(error.code, "voice_bad_clip", "{number}");
        assert!(error.message.contains("scene 1"), "{}", error.message);
        names_nothing_secret(&error);
        assert_eq!((piece.files(".wav").len(), piece.files(".sent").len(), piece.files("").len()), (0, 0, 1), "{number}: {:?}", piece.files(""));

        assert_eq!(run(&service, &piece, &script).await.unwrap_err().code, "voice_bad_clip", "{number}");
        assert_eq!(service.seen().len(), 1, "{number}: the app asked again by itself");
        assert!(again(&service, &piece, &script, "press-1").await.is_ok(), "{number}");
        assert_eq!((service.seen().len(), piece.files("").len()), (2, 2), "{number}: {:?}", piece.files(""));
    }
}

/// A clip file that was damaged or taken away later: the app has paid for it, so it does not pay again by itself.
#[tokio::test]
async fn a_damaged_or_lost_clip_file_is_not_used_and_not_paid_for_again_by_the_app() {
    let empty = |path: &Path| std::fs::write(path, b"").unwrap();
    let cut = |path: &Path| std::fs::write(path, &std::fs::read(path).unwrap()[..5000]).unwrap();
    let gone = |path: &Path| std::fs::remove_file(path).unwrap();
    for (name, damage) in [("empty", &empty as &dyn Fn(&Path)), ("cut", &cut), ("gone", &gone)] {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
        run(&service, &piece, &script).await.unwrap();
        damage(&piece.file(".wav"));
        assert_eq!(run(&service, &piece, &script).await.unwrap_err().code, "voice_bad_clip", "{name}");
        assert_eq!(service.seen().len(), 1, "{name}");
        let made = again(&service, &piece, &script, "press-1").await.unwrap();
        assert_eq!(std::fs::read(&made["s01"].path).unwrap(), tone(12.0 / 2.7, 0.25), "{name}");
        // A person's "Try again" that the service refuses leaves the rule as it was.
        damage(&piece.file(".wav"));
        service.answer_next([Answer::Status(500)]);
        assert_eq!(again(&service, &piece, &script, "press-2").await.unwrap_err().code, "voice_failed", "{name}");
        assert_eq!(run(&service, &piece, &script).await.unwrap_err().code, "voice_bad_clip", "{name}");
        assert_eq!(service.seen().len(), 3, "{name}");
    }
}

/// The app ended at each point of a paid call. What lies on the disk then is made by hand here.
#[tokio::test]
async fn after_a_crash_nothing_is_paid_for_twice() {
    let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
    run(&service, &piece, &script).await.unwrap();
    let (wav, record) = (piece.file(".wav"), piece.file(".json"));
    let (mark, part) = (wav.with_extension("sent"), wav.with_extension("wav.part"));
    let sound = std::fs::read(&wav).unwrap();

    // The answer came and the clip is half written: the record may be there already.
    for with_record in [true, false] {
        std::fs::rename(&wav, &part).unwrap();
        std::fs::write(&part, &sound[..700]).unwrap();
        std::fs::write(&mark, b"{}").unwrap();
        if !with_record {
            std::fs::remove_file(&record).unwrap();
        }
        assert_eq!(run(&service, &piece, &script).await.unwrap_err().code, "voice_unknown");
        std::fs::write(&wav, &sound).unwrap();
        std::fs::write(&record, b"{}").unwrap();
    }
    // The clip is in place and the mark was not yet removed: the clip is good, so it is used and the mark goes.
    assert!(mark.exists());
    assert!(run(&service, &piece, &script).await.is_ok());
    assert!(!mark.exists());
    assert_eq!(service.seen().len(), 1);
}

/// The mark is on the disk while the service works, and it holds nothing of the words or the key.
#[tokio::test]
async fn the_mark_is_written_before_the_request_goes_out() {
    let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
    service.answer_next([Answer::Hang]);
    let stop = Arc::new(AtomicBool::new(false));
    let check = stop.clone();
    let mut asked = reading(&piece, &script, Ask::TryAgain { press: "press-1" });
    asked.cancelled = Some(Arc::new(move || check.load(Ordering::SeqCst)));
    let voice = VoiceService::at(&service.address, Some(KEY));
    let watch = async {
        while service.seen().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let mark = std::fs::read_to_string(piece.file(".sent")).unwrap();
        assert!(mark.contains("press-1") && !mark.contains(KEY) && !mark.contains("Tiền"), "{mark}");
        stop.store(true, Ordering::SeqCst);
        std::time::Instant::now()
    };
    let (result, stopped) = tokio::join!(clips(&voice, &asked), watch);
    // Cancel ends the wait soon. The call may have been paid for, so the mark stays.
    assert_eq!(result.unwrap_err().code, "cancelled");
    assert!(stopped.elapsed() < Duration::from_secs(2), "{:?}", stopped.elapsed());
    assert_eq!(piece.files(".sent").len(), 1);
    assert_eq!(run(&service, &piece, &script).await.unwrap_err().code, "voice_unknown");
}

#[tokio::test]
async fn a_cancel_between_two_clips_asks_for_no_more_and_keeps_the_first() {
    let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE, TWO]));
    let (folder, mut asked) = (piece.voice(), reading(&piece, &script, Ask::ByTheApp));
    // Cancelled as soon as the first clip is complete on the disk, with its mark gone.
    asked.cancelled = Some(Arc::new(move || {
        let names: Vec<String> = std::fs::read_dir(&folder).map(|all| all.flatten().map(|file| file.file_name().into_string().unwrap()).collect()).unwrap_or_default();
        names.iter().any(|name| name.ends_with(".wav")) && !names.iter().any(|name| name.ends_with(".sent"))
    }));
    let error = clips(&VoiceService::at(&service.address, Some(KEY)), &asked).await.unwrap_err();
    assert_eq!(error.code, "cancelled");
    assert_eq!((service.seen().len(), piece.files("").len()), (1, 2), "{:?}", piece.files(""));
    assert_eq!(run(&service, &piece, &script).await.unwrap().len(), 2);
    assert_eq!(service.seen().len(), 2);
}

/// A folder that cannot be written: with no mark on the disk, no request goes out.
#[tokio::test]
async fn without_room_for_the_mark_no_request_is_made() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    std::fs::create_dir_all(piece.0.join("video")).unwrap();
    std::fs::write(piece.voice(), b"a file where the folder should be").unwrap();
    let error = run(&service, &piece, &script_of(&[ONE])).await.unwrap_err();
    assert_eq!(error.code, "storage");
    names_nothing_secret(&error);
    assert!(service.seen().is_empty());
}

#[test]
fn two_different_sets_never_have_the_same_name() {
    let name = |words: &str, voice: &str, language: &str| store::Files::new(Path::new("x"), words, voice, language).wav();
    let names = [name("ab", "c", "vi"), name("a", "bc", "vi"), name("ab", "cv", "i"), name("ab", "c", "en"), name("", "abc", "vi"), name("abc", "", "vi")];
    for (at, one) in names.iter().enumerate() {
        assert!(!names[..at].contains(one), "{at}");
    }
    assert_eq!(names[0].file_stem().unwrap().len(), 64);
}

/// AC-V26 and AC-V30, the engine side: the name of the service, and ready only with a key.
#[test]
fn the_service_is_ready_when_a_key_is_saved() {
    let settings = Map::new();
    assert_eq!(service(&settings), Some(ServiceInfo { name: "Gemini", ready: false }));
    let _key = crate::providers::tool_seam::place_key(KEY_ID, KEY);
    assert_eq!(service(&settings), Some(ServiceInfo { name: "Gemini", ready: true }));
    // In a test build the app itself knows the stand-in only, with a key and without one.
    assert!(VoiceService::for_app().address.starts_with("http://127.0.0.1:"));
    assert_eq!(call::ADDRESS, "https://generativelanguage.googleapis.com/v1beta/interactions");
}

/// A saved connection may not take the name of the voice key: the text AI would send the key to the address of that
/// connection.
#[test]
fn no_connection_can_have_the_name_of_the_voice_key() {
    let connection = json!({"name": "Mine", "endpoint": "https://example.com/v1", "model": "m", "protocol": "openai"});
    let fields = |name: &str| crate::preference_fields(&json!({"api_connections": {name: connection.clone()}}), "body");
    assert!(fields("mine").is_ok());
    assert!(fields(KEY_ID).is_err());
}
