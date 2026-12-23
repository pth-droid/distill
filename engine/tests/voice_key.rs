//! The key of the voice service through the real engine (change summary-video, T5, AC-V30): set, replace and remove it over
//! the API of Settings. The engine is a build with `test-fixtures` and its switch on, so keys live in its memory and the
//! credential store of Windows is never opened. The keys that this computer has in its environment are taken away from the
//! engine, and each test gives it the values that it needs (AC-V36).
#![cfg(feature = "test-fixtures")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{json, Value};

/// Every variable that the engine reads a key from.
const KEY_VARIABLES: [&str; 11] = [
    "GEMINI_VOICE_API_KEY", "GEMINI_API_KEY", "SONIOX_API_KEY", "GROQ_API_KEY", "DEEPSEEK_API_KEY", "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY", "XAI_API_KEY", "MUSE_API_KEY", "GLM_API_KEY", "DISTILL_SELFHOST_API_KEY",
];

struct Engine {
    child: Child,
    folder: PathBuf,
    port: u16,
    token: String,
}

impl Engine {
    fn start() -> Engine {
        Self::start_with(&[])
    }

    /// An engine with these values in its environment, and no other key.
    fn start_with(variables: &[(&str, &str)]) -> Engine {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let folder = std::env::temp_dir().join(format!("distill-key-{}-{nanos}", std::process::id()));
        for name in ["localappdata", "ui", "library", "config"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("ui").join("index.html"), "content=\"__CSRF_TOKEN__\"").unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_distill-engine"));
        for name in KEY_VARIABLES {
            command.env_remove(name);
        }
        let mut child = command
            .args(["--port", "0", "--exit-on-stdin-close", "--ui"])
            .arg(folder.join("ui"))
            .env("LOCALAPPDATA", folder.join("localappdata"))
            .env("DISTILL_TEST_FIXTURES", "1")
            .env("DISTILL_DATA_DIR", folder.join("library"))
            .env("DISTILL_CONFIG_DIR", folder.join("config"))
            .env_remove("DISTILL_WORKER")
            .envs(variables.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the engine starts");
        let stdout = child.stdout.take().unwrap();
        let mut engine = Engine { child, folder, port: 0, token: String::new() };
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(port) = line.strip_prefix("READY ") {
                    let _ = send.send(port.trim().parse::<u16>().unwrap());
                }
            }
        });
        engine.port = receive.recv_timeout(Duration::from_secs(30)).expect("READY <port>");
        engine.token = engine.send("GET", "/", None).1.split('"').nth(1).unwrap().to_string();
        engine
    }

    fn send(&self, method: &str, path: &str, body: Option<Value>) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let body = body.map(|body| body.to_string()).unwrap_or_default();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nX-Distill: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.port,
            self.token,
            body.len()
        )
        .unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        (head.split(' ').nth(1).unwrap().parse().unwrap(), body.to_string())
    }

    /// What Settings gets about all keys.
    fn credentials(&self) -> Value {
        let (status, body) = self.send("GET", "/api/settings", None);
        assert_eq!(status, 200, "{body}");
        assert!(!body.contains("voice-key-"), "a key is in the settings answer");
        json_in(&body)["credentials"].clone()
    }

    /// The engine ends, and no key is in what it wrote.
    fn end(mut self) {
        let _ = self.child.kill();
        let mut log = String::new();
        self.child.stderr.take().unwrap().read_to_string(&mut log).unwrap();
        assert!(!log.contains("voice-key-"), "a key is in the log");
    }

    /// What Settings gets about the key.
    fn status(&self) -> String {
        let (status, body) = self.send("GET", "/api/settings", None);
        assert_eq!(status, 200, "{body}");
        assert!(!body.contains("voice-key-"), "the key is in the settings answer");
        let start = body.find("\"gemini_voice\":").expect("the voice key is in the settings answer") + 15;
        body[start..].split_inclusive('}').next().unwrap().to_string()
    }
}

/// The JSON of an answer, which can come in chunks.
fn json_in(body: &str) -> Value {
    if let Ok(value) = serde_json::from_str(body) {
        return value;
    }
    let (mut rest, mut whole) = (body, String::new());
    while let Some((size, after)) = rest.split_once("\r\n") {
        let size = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        whole.push_str(&after[..size]);
        rest = &after[size + 2..];
    }
    serde_json::from_str(&whole).unwrap_or_else(|_| panic!("{body}"))
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn the_voice_key_is_set_replaced_and_removed_and_never_shown() {
    let engine = Engine::start();
    let path = "/api/credentials/gemini_voice";
    let is = |configured: bool| json!({"configured": configured, "source": "credential_store"});
    let read = |text: &str| serde_json::from_str::<Value>(text).unwrap_or_else(|_| panic!("{text}"));
    assert_eq!(read(&engine.status()), is(false));
    for key in ["voice-key-one", "voice-key-two"] {
        let (status, body) = engine.send("PUT", path, Some(json!({"key": key})));
        assert_eq!((status, read(&body)), (200, is(true)));
        assert_eq!(read(&engine.status()), is(true));
    }
    let (status, body) = engine.send("DELETE", path, None);
    assert_eq!((status, read(&body)), (200, is(false)));
    assert_eq!(read(&engine.status()), is(false));

    // Soniox takes the key of the transcription (AC-V35), and each service is ready with its own key only.
    let voice = |engine: &Engine| read(&engine.send("GET", "/api/video", None).1)["voice"].clone();
    assert_eq!(engine.send("PUT", path, Some(json!({"key": "voice-key-three"}))).0, 200);
    assert_eq!(voice(&engine), json!({"ready": true, "service": "Gemini", "id": "gemini"}));
    assert_eq!(engine.send("PUT", "/api/settings", Some(json!({"voice_service": "soniox"}))).0, 200);
    assert_eq!(voice(&engine), json!({"ready": false, "service": "Soniox", "id": "soniox"}));
    assert_eq!(engine.send("PUT", "/api/credentials/soniox", Some(json!({"key": "voice-key-four"}))).0, 200);
    assert_eq!(engine.send("DELETE", path, None).0, 200);
    assert_eq!(voice(&engine), json!({"ready": true, "service": "Soniox", "id": "soniox"}));
    engine.status();

    // The stand-in of the voice services is there for the browser tests.
    assert_eq!(engine.send("POST", "/api/_test/voice", Some(json!({"answers": ["silent", 429, "tone"]}))).0, 200);
    assert_eq!(engine.send("POST", "/api/_test/voice", Some(json!({"answers": ["sing"]}))).0, 422);
    let (status, body) = engine.send("GET", "/api/_test/voice", None);
    assert_eq!((status, read(&body)), (200, json!({"requests": []})));

    engine.end();
}

const PATH: &str = "/api/credentials/gemini_voice";

fn from_the_variable(name: &str) -> Value {
    json!({"configured": true, "source": "environment", "variable": name})
}

fn from_the_store(configured: bool) -> Value {
    json!({"configured": configured, "source": "credential_store"})
}

/// AC-V36: the general key of the computer is used while no key is saved, and it comes back when the saved one is removed.
#[test]
fn the_general_gemini_key_is_used_after_the_saved_one() {
    let engine = Engine::start_with(&[("GEMINI_API_KEY", "voice-key-general")]);
    let voice = |engine: &Engine| json_in(&engine.send("GET", "/api/video", None).1)["voice"]["ready"].clone();
    assert_eq!(engine.credentials()["gemini_voice"], from_the_variable("GEMINI_API_KEY"));
    assert_eq!(voice(&engine), true);
    let (status, body) = engine.send("PUT", PATH, Some(json!({"key": "voice-key-saved"})));
    assert_eq!((status, json_in(&body)), (200, from_the_store(true)));
    assert_eq!(engine.credentials()["gemini_voice"], from_the_store(true));
    let (status, body) = engine.send("DELETE", PATH, None);
    assert_eq!((status, json_in(&body)), (200, from_the_variable("GEMINI_API_KEY")));
    assert_eq!(voice(&engine), true);
    engine.end();
}

/// AC-V36: the key for the voice alone comes before the saved one and before the general one.
#[test]
fn the_variable_of_the_voice_comes_first_and_is_named() {
    let engine = Engine::start_with(&[("GEMINI_VOICE_API_KEY", "voice-key-own"), ("GEMINI_API_KEY", "voice-key-general")]);
    assert_eq!(engine.credentials()["gemini_voice"], from_the_variable("GEMINI_VOICE_API_KEY"));
    let (_, body) = engine.send("PUT", PATH, Some(json!({"key": "voice-key-saved"})));
    assert_eq!(json_in(&body), from_the_variable("GEMINI_VOICE_API_KEY"));
    engine.end();
}

/// AC-V36: a value of only spaces is no value, in the status too.
#[test]
fn a_variable_with_only_spaces_is_no_key() {
    let engine = Engine::start_with(&[("GEMINI_VOICE_API_KEY", "  "), ("GEMINI_API_KEY", " \t ")]);
    assert_eq!(engine.credentials()["gemini_voice"], from_the_store(false));
    let (_, body) = engine.send("PUT", PATH, Some(json!({"key": "voice-key-saved"})));
    assert_eq!(json_in(&body), from_the_store(true));
    engine.end();
    let engine = Engine::start_with(&[("GEMINI_VOICE_API_KEY", "  "), ("GEMINI_API_KEY", "voice-key-general")]);
    assert_eq!(engine.credentials()["gemini_voice"], from_the_variable("GEMINI_API_KEY"));
    engine.end();
}

/// AC-V36: nothing changes for the other providers. The general key connects none of them, a saved Gemini connection
/// included, and their status stays as it was, also for a value of only spaces.
#[test]
fn the_general_gemini_key_connects_nothing_else() {
    let engine = Engine::start_with(&[("GEMINI_API_KEY", "voice-key-general"), ("GROQ_API_KEY", "voice-key-groq"), ("SONIOX_API_KEY", "  ")]);
    let connection = json!({"name": "Mine", "endpoint": "https://example.com/v1beta", "model": "m", "protocol": "gemini"});
    let (status, body) = engine.send("PUT", "/api/settings", Some(json!({"api_connections": {"gemini": connection}})));
    assert_eq!(status, 200, "{body}");
    let mut others = engine.credentials();
    others.as_object_mut().unwrap().remove("gemini_voice");
    let none = from_the_store(false);
    assert_eq!(
        others,
        json!({
            "deepseek": none, "groq": {"configured": true, "source": "environment"}, "soniox": {"configured": false, "source": "environment"},
            "openai_compatible": none, "claude": none, "grok": none, "muse": none, "glm": none, "selfhost": none, "gemini": none,
        })
    );
    engine.end();
}

/// AC-V36, AC-V29: a key that is found is not a yes.
#[test]
fn a_key_that_is_found_is_not_a_yes() {
    let engine = Engine::start_with(&[("GEMINI_API_KEY", "voice-key-general")]);
    assert_eq!(engine.send("POST", "/api/_test/video", Some(json!({"on": true}))).0, 200);
    let video = json!({"url": "https://www.youtube.com/watch?v=L_Guz73e6fw", "video": {"format": "wide", "voice": true}});
    let (status, body) = engine.send("POST", "/api/jobs", Some(video));
    assert_eq!((status, json_in(&body)["code"].as_str()), (409, Some("paid_approval")), "{body}");
    assert_eq!(json_in(&engine.send("GET", "/api/_test/voice", None).1), json!({"requests": []}));
    engine.end();
}
