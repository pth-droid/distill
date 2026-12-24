//! A local stand-in for the voice services (change summary-video, tasks T5 and T8). It listens on a port of 127.0.0.1,
//! keeps each request, and answers with a tone whose length follows the number of words, or fails in the way that a test
//! asks for. It speaks the protocols of both services: the path of a request says which one was called. Gemini answers with
//! a WAV file in JSON, Soniox with the bare samples in chunks. No real service, key or network is used. It exists only in test builds, and there the app has no other voice service
//! (`video::voice::VoiceService::for_app`).
//!
//! A cargo test starts its own (`VoiceStandIn::start`). The browser tests use the one of the app (`of_the_app`), and
//! steer and read it over `/api/_test/voice`. It answers on threads of its own, so it needs no async runtime and lives
//! as long as the process.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

/// The rate of the tone, which is the one of the real service.
const RATE: u32 = 24_000;
/// The owner's films run at about this many words a second.
const WORDS_PER_SECOND: f64 = 2.7;

/// What the stand-in does with one request.
#[cfg_attr(not(test), allow(dead_code))] // The browser tests use only some of them.
#[derive(Clone, Debug)]
pub enum Answer {
    /// A tone as long as the words need.
    Tone,
    /// The same length, with no sound in it.
    Silent,
    /// A tone of a tenth of a second.
    Short,
    /// An error with this status. Its text repeats the key, so that a test sees if any of it comes out.
    Status(u16),
    /// An error with this status and exactly these bytes as its body.
    Refusal(u16, Vec<u8>),
    /// Sends these bytes and then nothing, with the connection left open.
    Stall(Vec<u8>),
    /// Sends the client on to another address.
    Redirect(String),
    /// Never answers.
    Hang,
    /// Closes the connection with no answer.
    Drop,
    /// Closes the connection in the middle of a good answer. With Soniox the cut is between two chunks, so every part that
    /// came is whole and only the end is missing.
    Cut,
    /// A good status with these bytes as the body.
    Body(Vec<u8>),
    /// These bytes as the whole answer, with its first line and its headers.
    Raw(Vec<u8>),
}

/// One request that the stand-in received.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct Seen {
    /// The first line: method, path and version.
    pub line: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    /// The id of the service whose protocol the request speaks.
    pub fn service(&self) -> &'static str {
        match self.line.split(' ').nth(1) {
            Some("/v1beta/interactions") => "gemini",
            Some("/tts") => "soniox",
            _ => "unknown",
        }
    }

    /// The header that carries the key of this service.
    fn key(&self) -> Option<&str> {
        self.header(if self.service() == "soniox" { "authorization" } else { "x-goog-api-key" })
    }

    /// The words that the request asks to say.
    pub fn words(&self) -> &str {
        let words = if self.service() == "soniox" { &self.body["text"] } else { &self.body["input"][0]["content"][0]["text"] };
        words.as_str().unwrap_or_default()
    }
}

#[derive(Default)]
struct State {
    next: VecDeque<Answer>,
    seen: Vec<Seen>,
}

#[derive(Clone)]
pub struct VoiceStandIn {
    /// The address of both services, without a path.
    pub address: String,
    state: Arc<Mutex<State>>,
}

impl VoiceStandIn {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port on this computer");
        let address = format!("http://{}", listener.local_addr().expect("a local address"));
        let state: Arc<Mutex<State>> = Arc::default();
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = shared.clone();
                std::thread::spawn(move || {
                    let _ = serve(stream, &state);
                });
            }
        });
        Self { address, state }
    }

    /// The answers to the next requests, in this order. After them each answer is a tone.
    pub fn answer_next(&self, answers: impl IntoIterator<Item = Answer>) {
        self.state.lock().unwrap().next = answers.into_iter().collect();
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.state.lock().unwrap().seen.clone()
    }
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    let Some(request) = receive(&mut stream)? else { return Ok(()) };
    let answer = {
        let mut state = state.lock().unwrap();
        state.seen.push(request.clone());
        state.next.pop_front().unwrap_or(Answer::Tone)
    };
    let seconds = request.words().split_whitespace().count() as f64 / WORDS_PER_SECOND;
    let soniox = request.service() == "soniox";
    let good = |seconds: f64, level: f64| {
        let wav = tone(seconds, level);
        if soniox { wav[44..].to_vec() } else { spoken(&wav).to_string().into_bytes() }
    };
    let send_good = |stream: &mut TcpStream, body: &[u8]| if soniox { stream_sound(stream, body, true) } else { send(stream, 200, "", body) };
    match answer {
        Answer::Tone => send_good(&mut stream, &good(seconds, 0.25)),
        Answer::Silent => send_good(&mut stream, &good(seconds, 0.0)),
        Answer::Short => send_good(&mut stream, &good(0.1, 0.25)),
        Answer::Body(body) => send_good(&mut stream, &body),
        Answer::Raw(answer) => stream.write_all(&answer),
        Answer::Status(status) => {
            let words = format!("SERVICE WORDS about {}", request.key().unwrap_or_default());
            let body = if soniox {
                json!({"error_code": status, "error_type": "said_by_the_service", "error_message": words, "request_id": "SERVICE ID"})
            } else {
                json!({"error": {"code": "said_by_the_service", "message": words}})
            };
            send(&mut stream, status, "Retry-After: 1\r\n", body.to_string().as_bytes())
        }
        Answer::Refusal(status, body) => send(&mut stream, status, "", &body),
        Answer::Stall(bytes) => {
            stream.write_all(&bytes)?;
            // Until the client goes away.
            let _ = stream.read(&mut [0; 1]);
            Ok(())
        }
        Answer::Redirect(address) => send(&mut stream, 307, &format!("Location: {address}\r\n"), b""),
        Answer::Hang => {
            // Until the client goes away.
            let _ = stream.read(&mut [0; 1]);
            Ok(())
        }
        Answer::Drop => Ok(()),
        Answer::Cut => {
            let body = good(seconds, 0.25);
            if soniox {
                return stream_sound(&mut stream, &body[..body.len() / 4 * 2], false);
            }
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len())?;
            stream.write_all(&body[..body.len() / 2])
        }
    }
}

fn receive(stream: &mut TcpStream) -> std::io::Result<Option<Seen>> {
    let (mut bytes, mut part) = (Vec::new(), [0; 4096]);
    let head_end = loop {
        if let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
        match stream.read(&mut part)? {
            0 => return Ok(None),
            count => bytes.extend_from_slice(&part[..count]),
        }
    };
    let head = String::from_utf8_lossy(&bytes[..head_end]).to_string();
    let mut lines = head.lines();
    let line = lines.next().unwrap_or_default().to_string();
    let headers: Vec<(String, String)> =
        lines.filter_map(|line| line.split_once(':')).map(|(name, value)| (name.to_string(), value.trim().to_string())).collect();
    let mut seen = Seen { line, headers, body: Value::Null };
    let length: usize = seen.header("content-length").and_then(|value| value.parse().ok()).unwrap_or(0);
    let mut body = bytes.split_off(head_end + 4);
    while body.len() < length {
        match stream.read(&mut part)? {
            0 => break,
            count => body.extend_from_slice(&part[..count]),
        }
    }
    seen.body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Ok(Some(seen))
}

fn send(stream: &mut TcpStream, status: u16, headers: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status} Stand-in\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

/// Bare samples in chunks, as Soniox streams them. Without its `end` the connection closes in the middle of the sound.
fn stream_sound(stream: &mut TcpStream, sound: &[u8], end: bool) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 200 Stand-in\r\nContent-Type: audio/pcm\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")?;
    for part in sound.chunks(16 * 1024) {
        write!(stream, "{:x}\r\n", part.len())?;
        stream.write_all(part)?;
        stream.write_all(b"\r\n")?;
    }
    if end { stream.write_all(b"0\r\n\r\n") } else { Ok(()) }
}

/// The answer of Gemini that holds this WAV file.
pub fn spoken(wav: &[u8]) -> Value {
    json!({
        "status": "completed",
        "steps": [{"type": "model_output", "content": [{"type": "audio", "mime_type": "audio/wav", "data": crate::renderer::base64(wav)}]}],
        "usage": {"total_input_tokens": 12, "total_output_tokens": 80, "note": "SERVICE WORDS"}
    })
}

/// A WAV file with one tone: 16 bit, one channel.
pub fn tone(seconds: f64, level: f64) -> Vec<u8> {
    let count = (seconds * f64::from(RATE)) as u32;
    let mut wav = Vec::with_capacity(44 + count as usize * 2);
    wav.extend(b"RIFF");
    wav.extend((36 + count * 2).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend((count * 2).to_le_bytes());
    for at in 0..count {
        let sample = (f64::from(at) / f64::from(RATE) * 220.0 * std::f64::consts::TAU).sin() * level;
        wav.extend(((sample * 32767.0) as i16).to_le_bytes());
    }
    wav
}

/// The one stand-in of this process, which the app uses in a test build.
pub fn of_the_app() -> &'static VoiceStandIn {
    static ONE: std::sync::OnceLock<VoiceStandIn> = std::sync::OnceLock::new();
    ONE.get_or_init(VoiceStandIn::start)
}

/// `POST /api/_test/voice {"answers": ["tone", "silent", "short", "hang", "drop", "cut", 429]}`: what the stand-in of the
/// app does with the next requests, whichever service they are for (a number is a status, and `{"status", "body"}` is one with
/// this body). After them each answer is a tone.
#[cfg(feature = "test-fixtures")]
pub async fn steer(axum::Json(body): axum::Json<Value>) -> axum::response::Response {
    use axum::{http::StatusCode, response::IntoResponse};
    if !crate::test_hooks::enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let answers: Option<Vec<Answer>> = body["answers"].as_array().and_then(|names| names.iter().map(named).collect());
    let Some(answers) = answers else { return StatusCode::UNPROCESSABLE_ENTITY.into_response() };
    of_the_app().answer_next(answers);
    axum::Json(json!({"ok": true})).into_response()
}

#[cfg(feature = "test-fixtures")]
fn named(name: &Value) -> Option<Answer> {
    if let Some(status) = name.as_u64() {
        return (400..600).contains(&status).then_some(Answer::Status(status as u16));
    }
    if let Some(status) = name["status"].as_u64() {
        return (400..600).contains(&status).then(|| Answer::Refusal(status as u16, name["body"].to_string().into_bytes()));
    }
    Some(match name.as_str()? {
        "tone" => Answer::Tone,
        "silent" => Answer::Silent,
        "short" => Answer::Short,
        "hang" => Answer::Hang,
        "drop" => Answer::Drop,
        "cut" => Answer::Cut,
        _ => return None,
    })
}

/// `GET /api/_test/voice`: all requests since the engine started, `{"requests": [{"service": id, "key": bool, "body"}]}`.
/// Of the key it says only that there was one.
#[cfg(feature = "test-fixtures")]
pub async fn received() -> axum::response::Response {
    use axum::{http::StatusCode, response::IntoResponse};
    if !crate::test_hooks::enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let requests: Vec<Value> =
        of_the_app().seen().iter().map(|seen| json!({"service": seen.service(), "key": seen.key().is_some(), "body": seen.body})).collect();
    axum::Json(json!({"requests": requests})).into_response()
}
