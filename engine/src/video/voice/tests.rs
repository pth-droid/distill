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

const BOTH: [Service; 2] = [Service::Gemini, Service::Soniox];

/// The folder of a piece, and the voice service that its clips are asked from.
struct Piece {
    folder: PathBuf,
    service: Service,
}

impl Piece {
    fn new() -> Self {
        Self::of(Service::Gemini)
    }

    fn of(service: Service) -> Self {
        let folder = std::env::temp_dir().join(format!("distill-voice-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder, service }
    }

    fn voice(&self) -> PathBuf {
        self.folder.join("video").join("voice")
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
        let _ = std::fs::remove_dir_all(&self.folder);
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
    Reading { piece: &piece.folder, script, paid_use: paid_use(piece.service, true, false), ask, cancelled: None }
}

async fn run(service: &VoiceStandIn, piece: &Piece, script: &Value) -> Result<BTreeMap<String, Clip>, VideoError> {
    // The worker runs its jobs on tasks, so the work must be able to move between threads.
    fn movable<T: Send>(work: T) -> T {
        work
    }
    movable(clips(&VoiceService::at(piece.service, &service.address, Some(KEY)), &reading(piece, script, Ask::ByTheApp))).await
}

async fn again(service: &VoiceStandIn, piece: &Piece, script: &Value, press: &str) -> Result<BTreeMap<String, Clip>, VideoError> {
    clips(&VoiceService::at(piece.service, &service.address, Some(KEY)), &reading(piece, script, Ask::TryAgain { press })).await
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

/// AC-V35, AC-V28: the whole request to Soniox, and the bare samples that it sends become the clip.
#[tokio::test]
async fn a_request_to_soniox_holds_the_words_the_language_and_the_voice_and_nothing_else() {
    let (service, piece) = (VoiceStandIn::start(), Piece::of(Service::Soniox));
    let made = run(&service, &piece, &script_of(&[ONE])).await.unwrap();
    assert_eq!(std::fs::read(&made["s01"].path).unwrap(), tone(12.0 / 2.7, 0.25));
    assert!((made["s01"].seconds - 12.0 / 2.7).abs() < 0.01, "{}", made["s01"].seconds);
    let seen = service.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].line, "POST /tts HTTP/1.1");
    assert_eq!(
        seen[0].body,
        json!({"model": "tts-rt-v2", "language": "vi", "voice": "Adrian", "text": ONE, "audio_format": "pcm_s16le", "sample_rate": 24000})
    );
    let with_key: Vec<_> = seen[0].headers.iter().filter(|(_, value)| value.contains(KEY)).cloned().collect();
    assert_eq!(with_key, [("authorization".to_string(), format!("Bearer {KEY}"))]);
    let record: Value = serde_json::from_slice(&std::fs::read(piece.file(".json")).unwrap()).unwrap();
    assert_eq!((record["service"].as_str(), record["model"].as_str(), record["voice"].as_str(), &record["usage"]), (Some("soniox"), Some("tts-rt-v2"), Some("Adrian"), &json!({})));
    // The key is in no file, and a mark holds no word of the piece either.
    service.answer_next([Answer::Drop]);
    run(&service, &piece, &script_of(&[TWO])).await.unwrap_err();
    for name in piece.files("") {
        let bytes = std::fs::read(piece.voice().join(&name)).unwrap();
        assert!(!bytes.windows(KEY.len()).any(|window| window == KEY.as_bytes()), "{name}");
    }
    let mark = std::fs::read_to_string(piece.file(".sent")).unwrap();
    assert!(!mark.contains("mười"), "{mark}");
}

/// A whole answer of the stand-in with these headers and this body, after which the connection closes.
fn raw(headers: &str, body: &[u8]) -> Answer {
    Answer::Raw([format!("HTTP/1.1 200 OK\r\n{headers}\r\n").as_bytes(), body].concat())
}

/// AC-V31, AC-V35: Soniox cannot say that it failed after the sound began. It closes the connection, or at its limit of two
/// minutes it ends the answer as if it were whole. A part of a sound is long and loud enough to pass every other check here,
/// so only the end of the answer shows it. It is never saved, and the app does not ask again by itself.
#[tokio::test]
async fn a_part_of_a_sound_from_soniox_is_never_saved() {
    let sound = tone(12.0 / 2.7, 0.25)[44..].to_vec();
    let half = &sound[..sound.len() / 4 * 2];
    let whole = |kind: &str, body: &[u8]| raw(&format!("{kind}Content-Length: {}\r\n", body.len()), body);
    let pcm = "Content-Type: audio/pcm\r\n";
    for (name, answer, code) in [
        ("between two chunks", Answer::Cut, "voice_unknown"),
        ("inside a chunk", raw(&format!("{pcm}Transfer-Encoding: chunked\r\n"), &[format!("{:x}\r\n", sound.len()).as_bytes(), half].concat()), "voice_unknown"),
        ("before the length that was named", raw(&format!("{pcm}Content-Length: {}\r\n", sound.len()), half), "voice_unknown"),
        ("an answer that names no end", raw(pcm, half), "voice_bad_clip"),
        ("two minutes", whole(pcm, &tone(120.0, 0.25)[44..]), "voice_bad_clip"),
        ("just below two minutes", whole(pcm, &tone(119.5, 0.25)[44..]), "voice_bad_clip"),
        ("half a sample", whole(pcm, &sound[..sound.len() - 1]), "voice_bad_clip"),
        ("nothing", whole(pcm, b""), "voice_bad_clip"),
        ("a page", whole("Content-Type: text/html\r\n", &sound), "voice_bad_clip"),
        ("an error with a good status", whole("Content-Type: application/json\r\n", &sound), "voice_bad_clip"),
        ("another sound format", whole("Content-Type: audio/wav\r\n", &tone(4.0, 0.25)), "voice_bad_clip"),
        ("no kind", whole("", &sound), "voice_bad_clip"),
        ("silence", Answer::Silent, "voice_bad_clip"),
        ("too short", Answer::Short, "voice_bad_clip"),
        ("too many bytes", Answer::Body(vec![1; 13 * 1024 * 1024]), "voice_bad_clip"),
    ] {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(Service::Soniox), script_of(&[ONE]));
        service.answer_next([answer]);
        let error = run(&service, &piece, &script).await.map(|made| made["s01"].seconds).expect_err(name);
        assert_eq!(error.code, code, "{name}");
        names_nothing_secret(&error);
        let mark = if code == "voice_unknown" { ".sent" } else { ".bad" };
        assert_eq!((piece.files("").len(), piece.files(mark).len()), (1, 1), "{name}: {:?}", piece.files(""));
        assert_eq!(run(&service, &piece, &script).await.unwrap_err().code, code, "{name}");
        assert_eq!(service.seen().len(), 1, "{name}: the app asked again by itself");
        assert!(again(&service, &piece, &script, "press-1").await.is_ok(), "{name}");
        assert_eq!((service.seen().len(), piece.files("").len()), (2, 2), "{name}: {:?}", piece.files(""));
    }
    // A sound just as good with a named length, and a kind with a detail after it.
    let (service, piece) = (VoiceStandIn::start(), Piece::of(Service::Soniox));
    service.answer_next([whole("Content-Type: Audio/PCM; rate=24000\r\n", &sound)]);
    assert!(run(&service, &piece, &script_of(&[ONE])).await.is_ok());
}

/// AC-V35: a yes pays for the service that it named and for no other, also when that service has a key.
#[tokio::test]
async fn a_yes_for_one_service_never_pays_for_the_other() {
    for (named, other) in [(Service::Gemini, Service::Soniox), (Service::Soniox, Service::Gemini)] {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(other), script_of(&[ONE]));
        let mut asked = reading(&piece, &script, Ask::ByTheApp);
        asked.paid_use = paid_use(named, true, true);
        let error = clips(&VoiceService::at(other, &service.address, Some(KEY)), &asked).await.unwrap_err();
        assert_eq!(error.code, "paid_approval");
        assert!(service.seen().is_empty() && piece.files("").is_empty());
    }
}

/// A refused key: the message names the place where the key of this service is saved.
#[tokio::test]
async fn a_refused_key_names_the_place_of_that_key() {
    for (which, place) in [(Service::Gemini, "Settings, under Services API Key,"), (Service::Soniox, "Settings, under Services API Key,")] {
        let (service, piece) = (VoiceStandIn::start(), Piece::of(which));
        service.answer_next([Answer::Status(401)]);
        let error = run(&service, &piece, &script_of(&[ONE])).await.unwrap_err();
        assert!(error.message.contains(place), "{}", error.message);
        let error = clips(&VoiceService::at(which, &service.address, None), &reading(&piece, &script_of(&[ONE]), Ask::ByTheApp)).await.unwrap_err();
        assert!(error.message.contains(place.trim_end_matches(',')), "{}", error.message);
    }
}

/// The clips that a person has paid for before there was a second service: the name is worked out here by hand (SHA-256 of
/// the words, the voice and the language, each after its length), and the record has no service in it.
#[tokio::test]
async fn a_clip_of_gemini_from_before_is_still_found() {
    let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
    let old = piece.voice().join("970105c1b8b39b4e14090e885c111a5408600bd5f457e5df0895b3c338ea0d41.wav");
    std::fs::create_dir_all(piece.voice()).unwrap();
    std::fs::write(&old, tone(4.0, 0.25)).unwrap();
    std::fs::write(old.with_extension("json"), br#"{"model":"gemini-3.8-flash-tts","voice":"Charon"}"#).unwrap();
    assert_eq!(run(&service, &piece, &script).await.unwrap()["s01"].path, old);
    assert!(service.seen().is_empty());
}

/// AC-V29: the rule, and that `clips` obeys it before anything is sent.
#[tokio::test]
async fn without_a_yes_no_request_is_made() {
    for which in BOTH {
        for (yes, standing, allowed) in [(false, false, false), (true, false, true), (false, true, true), (true, true, true)] {
            assert_eq!(paid_use(Service::Gemini, yes, standing).allowed, allowed, "{yes} {standing}");
        }
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE]));
        let mut asked = reading(&piece, &script, Ask::ByTheApp);
        asked.paid_use = paid_use(piece.service, false, false);
        let error = clips(&VoiceService::at(piece.service, &service.address, Some(KEY)), &asked).await.unwrap_err();
        assert_eq!(error.code, "paid_approval");
        assert!(service.seen().is_empty() && piece.files("").is_empty());
    }
}

#[tokio::test]
async fn without_a_key_that_can_be_sent_no_request_is_made() {
    for which in BOTH {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE]));
        for (key, code) in [(None, "voice_not_set_up"), (Some(""), "voice_not_set_up"), (Some("kh\u{f3}a\n"), "voice_key_refused")] {
            let error = clips(&VoiceService::at(piece.service, &service.address, key), &reading(&piece, &script, Ask::ByTheApp)).await.unwrap_err();
            assert_eq!(error.code, code, "{key:?}");
        }
        assert!(service.seen().is_empty() && piece.files("").is_empty());
    }
}

/// AC-V29, AC-V20: what is saved is used, with no key, no yes and no request.
#[tokio::test]
async fn saved_clips_are_used_and_only_the_missing_ones_are_asked_for() {
    for which in BOTH {
        let (service, piece) = (VoiceStandIn::start(), Piece::of(which));
        let first = run(&service, &piece, &script_of(&[ONE])).await.unwrap();
        let both = script_of(&[TWO, ONE, TWO]);
        let made = run(&service, &piece, &both).await.unwrap();
        assert_eq!(service.seen().iter().map(|seen| seen.words().to_string()).collect::<Vec<_>>(), [ONE, TWO], "the same words twice are one clip");
        assert_eq!(made["s02"], first["s01"]);
        assert_eq!(made["s01"], made["s03"]);

        let mut asked = reading(&piece, &both, Ask::ByTheApp);
        asked.paid_use = paid_use(piece.service, false, false);
        assert_eq!(clips(&VoiceService::at(piece.service, &service.address, None), &asked).await.unwrap(), made);
        assert_eq!(service.seen().len(), 2);
        assert_eq!((piece.files(".wav").len(), piece.files(".json").len(), piece.files("").len()), (2, 2, 4), "{:?}", piece.files(""));

        // Another language is another clip.
        let mut english = script_of(&[ONE]);
        english["language"] = json!("en");
        run(&service, &piece, &english).await.unwrap();
        assert_eq!(service.seen().len(), 3);
    }
}

#[tokio::test]
async fn the_record_of_a_clip_holds_numbers_and_names_of_the_app_only() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    run(&service, &piece, &script_of(&[ONE])).await.unwrap();
    let text = std::fs::read_to_string(piece.file(".json")).unwrap();
    let record: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(record.as_object().unwrap().keys().collect::<Vec<_>>(), ["service", "model", "voice", "language", "seconds", "usage", "made_at"]);
    assert_eq!(record["usage"], json!({"input_tokens": 12, "output_tokens": 80}));
    assert!(!text.contains("SERVICE") && !text.contains(KEY), "{text}");
}

fn names_nothing_secret(error: &VideoError) {
    assert!(!error.message.contains("said_by_the_service"), "{}", error.message);
    let text = format!("{error:?}");
    for word in [KEY, "SERVICE", "127.0.0.1", "http", ONE] {
        assert!(!text.contains(word), "{word} is in {text}");
    }
}

/// AC-V29: a refusal stops the run at the first clip that fails, is asked once, and leaves the finished clips and no mark.
#[tokio::test]
async fn a_refusal_stops_the_run_and_the_next_run_asks_only_for_the_missing_clips() {
    for which in BOTH {
        for (status, code) in [
            (401, "voice_key_refused"),
            (403, "voice_key_refused"),
            (402, "voice_limit"),
            (429, "voice_limit"),
            (400, "voice_failed"),
            (404, "voice_failed"),
            (500, "voice_failed"),
            (503, "voice_failed"),
        ] {
            let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE, TWO, "Ba"]));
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
}

fn body_of(value: Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

/// The service says which limit it is, and the person is told what to do about that one. The names are those of the error
/// pages of both services (read 2026-12-24). The answer is a refusal, so nothing was paid and nothing is asked again.
#[tokio::test]
async fn a_refusal_says_which_limit_it_is() {
    let gemini = |code: &str| json!({"error": {"code": code, "message": format!("SERVICE WORDS {KEY}")}});
    let soniox = |status: u16, kind: &str| json!({"error_code": status, "error_type": kind, "error_message": format!("SERVICE WORDS {KEY}"), "more_info": "http://x", "request_id": "SERVICE ID"});
    use Service::{Gemini, Soniox};
    for (which, status, body, code) in [
        (Gemini, 429, gemini("rate_limit_exceeded"), "voice_limit_short"),
        (Gemini, 429, gemini("too_many_requests"), "voice_limit_short"),
        (Gemini, 429, gemini("quota_exceeded"), "voice_limit_day"),
        (Gemini, 402, gemini("payment_required"), "voice_no_credit"),
        (Gemini, 403, gemini("permission_denied"), "voice_not_allowed"),
        (Gemini, 403, gemini("payment_required"), "voice_no_credit"),
        // Without the wrapping, and in the older form.
        (Gemini, 429, json!({"code": "quota_exceeded", "message": "SERVICE WORDS"}), "voice_limit_day"),
        (Gemini, 429, json!({"error": {"code": 429, "message": "SERVICE WORDS", "status": "RESOURCE_EXHAUSTED"}}), "voice_limit"),
        (Gemini, 403, json!({"error": {"code": 403, "message": "SERVICE WORDS", "status": "PERMISSION_DENIED"}}), "voice_not_allowed"),
        (Gemini, 429, gemini("a_new_limit"), "voice_limit"),
        (Gemini, 403, gemini("a_new_reason"), "voice_key_refused"),
        (Gemini, 401, gemini("authentication"), "voice_key_refused"),
        (Gemini, 401, gemini("permission_denied"), "voice_key_refused"),
        (Gemini, 500, gemini("quota_exceeded"), "voice_failed"),
        (Soniox, 429, soniox(429, "limit_exceeded"), "voice_limit_short"),
        (Soniox, 402, soniox(402, "organization_balance_exhausted"), "voice_no_credit"),
        (Soniox, 402, soniox(402, "organization_monthly_budget_exhausted"), "voice_no_credit"),
        (Soniox, 402, soniox(402, "project_monthly_budget_exhausted"), "voice_no_credit"),
        (Soniox, 403, soniox(403, "permission_denied"), "voice_not_allowed"),
        (Soniox, 403, soniox(403, "temp_api_key_session_expired"), "voice_key_refused"),
        (Soniox, 401, soniox(401, "unauthenticated"), "voice_key_refused"),
    ] {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE]));
        service.answer_next([Answer::Refusal(status, body_of(body.clone()))]);
        let error = run(&service, &piece, &script).await.unwrap_err();
        assert_eq!(error.code, code, "{status} {body}");
        names_nothing_secret(&error);
        if code.starts_with("voice_limit_") || matches!(code, "voice_no_credit" | "voice_not_allowed") {
            assert!(error.message.contains(which.name()), "{}", error.message);
        }
        assert_eq!((service.seen().len(), piece.files("").len()), (1, 0), "{status} {body}");
    }
}

/// A body that is missing, cut, huge or odd changes nothing: the status alone says what it said before.
#[tokio::test]
async fn an_odd_body_of_a_refusal_changes_nothing() {
    let named = |code: &str| body_of(json!({"error": {"code": code}}));
    let huge = body_of(json!({"error": {"code": "quota_exceeded", "message": "x".repeat(80 * 1024)}}));
    let good = String::from_utf8(named("quota_exceeded")).unwrap();
    for (status, code) in [(429, "voice_limit"), (402, "voice_limit"), (403, "voice_key_refused")] {
        let head = |length: usize| format!("HTTP/1.1 {status} No\r\nContent-Length: {length}\r\n\r\n");
        for (name, answer) in [
            ("nothing", Answer::Refusal(status, Vec::new())),
            ("no JSON", Answer::Refusal(status, b"<html>quota_exceeded</html>".to_vec())),
            ("no UTF-8", Answer::Refusal(status, vec![0xff; 100])),
            ("a list", Answer::Refusal(status, b"[\"quota_exceeded\"]".to_vec())),
            ("a text", Answer::Refusal(status, b"\"quota_exceeded\"".to_vec())),
            ("a number", Answer::Refusal(status, body_of(json!({"error": {"code": 7}})))),
            ("huge", Answer::Refusal(status, huge.clone())),
            ("cut", Answer::Raw(format!("{}{good}", head(good.len() + 5)).into_bytes())),
            ("other marks", Answer::Refusal(status, named("quota exceeded"))),
            ("a tag", Answer::Refusal(status, named("<b>quota_exceeded</b>"))),
            ("too long", Answer::Refusal(status, named(&"q".repeat(65)))),
            ("empty", Answer::Refusal(status, named(""))),
        ] {
            let (service, piece) = (VoiceStandIn::start(), Piece::new());
            service.answer_next([answer]);
            let error = run(&service, &piece, &script_of(&[ONE])).await.unwrap_err();
            assert_eq!(error.code, code, "{status} {name}");
            assert!(!format!("{error:?}").contains("quota"), "{name}: {error:?}");
            assert_eq!((service.seen().len(), piece.files("").len()), (1, 0), "{status} {name}");
        }
    }
}

/// A body that does not come ends after a few seconds, or at the time limit when that is sooner. It stays a refusal, which
/// was not paid. A cancel ends the wait at once, and it is not a cancel of paid work: no mark stays.
#[tokio::test]
async fn a_late_body_of_a_refusal_is_not_waited_for() {
    let head = b"HTTP/1.1 429 No\r\nContent-Length: 100\r\n\r\n{\"error\"".to_vec();
    let late = |limit: Option<u64>| {
        let head = head.clone();
        async move {
            let (service, piece) = (VoiceStandIn::start(), Piece::new());
            service.answer_next([Answer::Stall(head)]);
            let mut voice = VoiceService::at(piece.service, &service.address, Some(KEY));
            if let Some(seconds) = limit {
                voice = voice.with_time_limit(Duration::from_secs(seconds));
            }
            let start = std::time::Instant::now();
            let error = clips(&voice, &reading(&piece, &script_of(&[ONE]), Ask::ByTheApp)).await.unwrap_err();
            assert_eq!((error.code, piece.files("").len()), ("voice_limit", 0));
            start.elapsed()
        }
    };
    let cancel = async {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::new(), script_of(&[ONE]));
        service.answer_next([Answer::Stall(head.clone())]);
        let start = std::time::Instant::now();
        let mut asked = reading(&piece, &script, Ask::ByTheApp);
        asked.cancelled = Some(Arc::new(move || start.elapsed() > Duration::from_secs(1)));
        let error = clips(&VoiceService::at(piece.service, &service.address, Some(KEY)), &asked).await.unwrap_err();
        assert_eq!((error.code, piece.files("").len()), ("cancelled", 0));
        assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
        assert!(run(&service, &piece, &script).await.is_ok());
    };
    let (alone, limited, ()) = tokio::join!(late(None), late(Some(2)), cancel);
    assert!(alone < Duration::from_secs(9), "{alone:?}");
    assert!(limited < Duration::from_secs(4), "{limited:?}");
}

/// A service that writes the key or the words where its code should be.
#[tokio::test]
async fn a_code_that_is_the_key_or_the_words_is_not_kept() {
    for which in BOTH {
        let (service, piece) = (VoiceStandIn::start(), Piece::of(which));
        let key = "AIzaTESTkey_0123456789";
        service.answer_next(["AIzaTESTkey_0123456789", "xAIzaTESTkey_0123456789", "Hello"].map(|code| Answer::Refusal(429, body_of(json!({"error": {"code": code}})))));
        for _ in 0..3 {
            let voice = VoiceService::at(which, &service.address, Some(key));
            let error = clips(&voice, &reading(&piece, &script_of(&["Hello"]), Ask::ByTheApp)).await.unwrap_err();
            let text = format!("{error:?}");
            assert!(error.code == "voice_limit" && !text.contains(key) && !text.contains("Hello"), "{text}");
        }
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
    for which in BOTH {
        let (service, elsewhere, piece) = (VoiceStandIn::start(), VoiceStandIn::start(), Piece::of(which));
        service.answer_next([Answer::Redirect(elsewhere.address.clone())]);
        let error = run(&service, &piece, &script_of(&[ONE])).await.unwrap_err();
        assert_eq!(error.code, "voice_failed");
        assert!(elsewhere.seen().is_empty(), "the key and the words went to another address");
        assert!(piece.files("").is_empty());
    }
}

#[tokio::test]
async fn a_service_that_cannot_be_reached_was_not_paid() {
    for which in BOTH {
        let (service, piece) = (VoiceStandIn::start(), Piece::of(which));
        // A port that was free a moment ago, so nothing listens on it.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let nobody = VoiceService::at(piece.service, &format!("http://127.0.0.1:{port}"), Some(KEY));
        let script = script_of(&[ONE]);
        let error = clips(&nobody, &reading(&piece, &script, Ask::ByTheApp)).await.unwrap_err();
        assert_eq!(error.code, "voice_failed");
        names_nothing_secret(&error);
        assert!(piece.files("").is_empty(), "no mark: nothing was sent");
        assert!(run(&service, &piece, &script).await.is_ok());
    }
}

/// The app cannot know if such a call was paid for: the mark stays, and only a person may ask again.
#[tokio::test]
async fn a_lost_answer_is_not_asked_for_again_until_a_person_says_so() {
    for which in BOTH {
        for lost in [Answer::Drop, Answer::Cut, Answer::Hang, Answer::Status(504), Answer::Status(502), Answer::Status(408)] {
            let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE, TWO]));
            run(&service, &piece, &script_of(&[ONE])).await.unwrap();
            service.answer_next([lost.clone()]);
            let mut voice = VoiceService::at(piece.service, &service.address, Some(KEY));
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
    for which in BOTH {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE]));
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
    for which in BOTH {
        let empty = |path: &Path| std::fs::write(path, b"").unwrap();
        let cut = |path: &Path| std::fs::write(path, &std::fs::read(path).unwrap()[..5000]).unwrap();
        let gone = |path: &Path| std::fs::remove_file(path).unwrap();
        for (name, damage) in [("empty", &empty as &dyn Fn(&Path)), ("cut", &cut), ("gone", &gone)] {
            let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE]));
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
}

/// The app ended at each point of a paid call. What lies on the disk then is made by hand here.
#[tokio::test]
async fn after_a_crash_nothing_is_paid_for_twice() {
    for which in BOTH {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE]));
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
}

/// The mark is on the disk while the service works, and it holds nothing of the words or the key.
#[tokio::test]
async fn the_mark_is_written_before_the_request_goes_out() {
    for which in BOTH {
        let (service, piece, script) = (VoiceStandIn::start(), Piece::of(which), script_of(&[ONE]));
        service.answer_next([Answer::Hang]);
        let stop = Arc::new(AtomicBool::new(false));
        let check = stop.clone();
        let mut asked = reading(&piece, &script, Ask::TryAgain { press: "press-1" });
        asked.cancelled = Some(Arc::new(move || check.load(Ordering::SeqCst)));
        let voice = VoiceService::at(piece.service, &service.address, Some(KEY));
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
    let error = clips(&VoiceService::at(piece.service, &service.address, Some(KEY)), &asked).await.unwrap_err();
    assert_eq!(error.code, "cancelled");
    assert_eq!((service.seen().len(), piece.files("").len()), (1, 2), "{:?}", piece.files(""));
    assert_eq!(run(&service, &piece, &script).await.unwrap().len(), 2);
    assert_eq!(service.seen().len(), 2);
}

/// A folder that cannot be written: with no mark on the disk, no request goes out.
#[tokio::test]
async fn without_room_for_the_mark_no_request_is_made() {
    let (service, piece) = (VoiceStandIn::start(), Piece::new());
    std::fs::create_dir_all(piece.folder.join("video")).unwrap();
    std::fs::write(piece.voice(), b"a file where the folder should be").unwrap();
    let error = run(&service, &piece, &script_of(&[ONE])).await.unwrap_err();
    assert_eq!(error.code, "storage");
    names_nothing_secret(&error);
    assert!(service.seen().is_empty());
}

#[test]
fn two_different_sets_never_have_the_same_name() {
    let name = |words: &str, voice: &str, language: &str| store::Files::new(Path::new("x"), Service::Gemini, words, voice, language).wav();
    let names = [name("ab", "c", "vi"), name("a", "bc", "vi"), name("ab", "cv", "i"), name("ab", "c", "en"), name("", "abc", "vi"), name("abc", "", "vi")];
    for (at, one) in names.iter().enumerate() {
        assert!(!names[..at].contains(one), "{at}");
    }
    assert_eq!(names[0].file_stem().unwrap().len(), 64);
    // The service is a part of the name too, whatever the voice is called.
    let of_soniox = store::Files::new(Path::new("x"), Service::Soniox, "ab", "c", "vi").wav();
    assert!(!names.contains(&of_soniox));
}

/// AC-V26 and AC-V30, the engine side: the name of the service, and ready only with a key.
#[test]
fn the_service_is_ready_when_a_key_is_saved() {
    // Each service has its own key; the one of Soniox is the key of the transcription.
    for (service, key_id, other) in [(Service::Gemini, "gemini_voice", Service::Soniox), (Service::Soniox, "soniox", Service::Gemini)] {
        assert!(!service.ready());
        let _key = crate::providers::tool_seam::place_key(key_id, KEY);
        assert!(service.ready() && !other.ready());
        // In a test build the app itself knows the stand-in only, with a key and without one.
        for service in [service, other] {
            assert!(VoiceService::for_app(service).address.starts_with("http://127.0.0.1:"));
        }
        assert_eq!((VoiceService::for_app(service).key.as_deref(), VoiceService::for_app(other).key), (Some(KEY), None));
    }
    assert_eq!(call::home(Service::Gemini), "https://generativelanguage.googleapis.com");
    assert_eq!(call::home(Service::Soniox), "https://tts-rt.soniox.com");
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
