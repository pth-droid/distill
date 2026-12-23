//! The key of the voice service through the real engine (change summary-video, T5, AC-V30): set, replace and remove it over
//! the API of Settings. The engine is a build with `test-fixtures` and its switch on, so keys live in its memory and the
//! credential store of Windows is never opened.
#![cfg(feature = "test-fixtures")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{json, Value};

struct Engine {
    child: Child,
    folder: PathBuf,
    port: u16,
    token: String,
}

impl Engine {
    fn start() -> Engine {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let folder = std::env::temp_dir().join(format!("distill-key-{}-{nanos}", std::process::id()));
        for name in ["localappdata", "ui", "library", "config"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("ui").join("index.html"), "content=\"__CSRF_TOKEN__\"").unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_distill-engine"))
            .args(["--port", "0", "--exit-on-stdin-close", "--ui"])
            .arg(folder.join("ui"))
            .env("LOCALAPPDATA", folder.join("localappdata"))
            .env("DISTILL_TEST_FIXTURES", "1")
            .env("DISTILL_DATA_DIR", folder.join("library"))
            .env("DISTILL_CONFIG_DIR", folder.join("config"))
            .env_remove("DISTILL_WORKER")
            .env_remove("GEMINI_VOICE_API_KEY")
            .env_remove("SONIOX_API_KEY")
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

    /// What Settings gets about the key.
    fn status(&self) -> String {
        let (status, body) = self.send("GET", "/api/settings", None);
        assert_eq!(status, 200, "{body}");
        assert!(!body.contains("voice-key-"), "the key is in the settings answer");
        let start = body.find("\"gemini_voice\":").expect("the voice key is in the settings answer") + 15;
        body[start..].split_inclusive('}').next().unwrap().to_string()
    }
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
    let mut engine = Engine::start();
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

    let _ = engine.child.kill();
    let mut log = String::new();
    engine.child.stderr.take().unwrap().read_to_string(&mut log).unwrap();
    assert!(!log.contains("voice-key-"), "the key is in the log");
}
