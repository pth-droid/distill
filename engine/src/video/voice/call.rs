//! One request to a voice service (the documentation of both was read on 2026-12-23): the Interactions API of Gemini,
//! which is summed up in section 1 of the plan, and the Text-to-Speech REST API of Soniox.
//!
//! - The request holds the words, the name of the voice and the fixed fields of the protocol. Gemini finds the language
//!   itself, so it gets none, and `store: false` asks it not to keep the text. Soniox asks for the language, and its request
//!   has no field about keeping.
//! - The key goes in one header only (`x-goog-api-key`, or `Authorization` for Soniox), and a redirect is not followed,
//!   so it reaches no other host.
//! - One request, with nothing that repeats it: neither this file nor the client below it.
//! - Nothing of what the service writes comes out, apart from the sound, two numbers and, of a refusal, its short code.

use std::future::Future;
use std::time::Duration;

use reqwest::header::HeaderValue;
use serde_json::{json, Map, Value};

use super::{wav, Service};
use crate::providers::Cancelled;

/// The real address of a service, without the path. A test build never asks for it (`VoiceService::for_app`).
#[cfg_attr(any(test, feature = "test-fixtures"), allow(dead_code))]
pub fn home(service: Service) -> &'static str {
    match service {
        Service::Gemini => "https://generativelanguage.googleapis.com",
        Service::Soniox => "https://tts-rt.soniox.com",
    }
}

fn path(service: Service) -> &'static str {
    match service {
        Service::Gemini => "/v1beta/interactions",
        Service::Soniox => "/tts",
    }
}

pub fn model(service: Service) -> &'static str {
    match service {
        Service::Gemini => "gemini-3.8-flash-tts",
        Service::Soniox => "tts-rt-v2",
    }
}

/// The samples in a second that Soniox is asked for.
const SONIOX_RATE: u32 = 24_000;
/// Soniox makes two minutes of sound at most, and then ends the answer as if it were whole. A sound that comes within a
/// second of that was probably cut there. A clip of 30 words is far below it.
const SONIOX_CUT_BYTES: usize = SONIOX_RATE as usize * 2 * 119;
/// The most bytes of an answer. A clip of 30 words is about 0.8 MB in base64; this is room for about three minutes.
const MOST_BYTES: usize = 12 * 1024 * 1024;
/// The most bytes of a refusal that are read for its code, and the longest wait for them. The refusal itself is known by then.
const MOST_REASON_BYTES: usize = 64 * 1024;
const REASON_WAIT: Duration = Duration::from_secs(5);

/// What the service sent for the words: a sound that is not checked yet.
pub struct Sound {
    pub wav: Vec<u8>,
    pub usage: Value,
}

/// How a request ended without a sound. The difference is what the app knows of the money.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The request never left: nothing was paid.
    NotSent,
    /// The service answered with this status and made no sound. `code` is the service's own name for the reason.
    Refused { status: u16, code: Option<String> },
    /// A whole answer came, and it holds no sound that can be used. It counts as paid for.
    Unusable,
    /// No answer, or a part of one. Nobody here knows if the service did the work.
    Unknown,
    /// The person cancelled while the service worked: as unknown as a lost answer.
    Cancelled,
}

/// What a request asks for.
pub struct Request<'a> {
    pub service: Service,
    pub words: &'a str,
    pub voice: &'a str,
    pub language: &'a str,
}

/// The key as the value of its header, or `None` when it has characters that no header can hold. It is marked, so that no
/// debug print of a request shows it.
pub fn key_header(service: Service, key: &str) -> Option<HeaderValue> {
    let mut header = match service {
        Service::Gemini => HeaderValue::from_str(key),
        Service::Soniox => HeaderValue::from_str(&format!("Bearer {key}")),
    }
    .ok()?;
    header.set_sensitive(true);
    Some(header)
}

fn body(request: &Request) -> Value {
    let Request { service, words, voice, language } = request;
    match service {
        Service::Gemini => json!({
            "model": model(*service),
            "input": [{"type": "user_input", "content": [{"type": "text", "text": words}]}],
            "response_format": {"type": "audio"},
            "generation_config": {"speech_config": [{"voice": voice}]},
            "store": false,
        }),
        // Bare samples: a WAV file that is written while it is sent cannot declare its length, and `wav` refuses such a file.
        Service::Soniox => json!({
            "model": model(*service), "language": language, "voice": voice, "text": words,
            "audio_format": "pcm_s16le", "sample_rate": SONIOX_RATE,
        }),
    }
}

/// Sends the request and waits for the answer, for the time limit at most, or until the job is cancelled.
pub async fn ask(address: &str, key: &HeaderValue, request: &Request<'_>, limit: Duration, cancelled: Option<&Cancelled>) -> Result<Sound, Trouble> {
    let response = or_cancelled(send(address, key, request, limit), cancelled).await?;
    let status = response.status().as_u16();
    if response.status().is_success() {
        return or_cancelled(read(request.service, response), cancelled).await;
    }
    // These three come from a server on the way that lost touch with the service, or stopped waiting for it.
    if matches!(status, 408 | 502 | 504) {
        return Err(Trouble::Unknown);
    }
    // A cancel ends this wait too. The answer stays a refusal, which was not paid.
    let code = or_cancelled(async { Ok(refusal_code(response).await) }, cancelled).await.ok().flatten();
    // A name that is the key or a part of the words is not one of the service.
    let ours = |code: &String| key.to_str().is_ok_and(|key| key.contains(code.as_str()) || code.contains(key.trim_start_matches("Bearer "))) || request.words.contains(code.as_str());
    Err(Trouble::Refused { status, code: code.filter(|code| !ours(code)) })
}

async fn or_cancelled<T>(work: impl Future<Output = Result<T, Trouble>>, cancelled: Option<&Cancelled>) -> Result<T, Trouble> {
    tokio::select! {
        // An answer that is there already is taken, also when a cancel comes at the same moment: it is paid for.
        biased;
        answer = work => answer,
        () = until(cancelled) => Err(Trouble::Cancelled),
    }
}

async fn until(cancelled: Option<&Cancelled>) {
    while !cancelled.is_some_and(|cancelled| cancelled()) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A client for one request. It follows no redirect and sends nothing twice (the default client may repeat a request that
/// a server turned away).
fn client(address: &str, limit: Duration) -> Result<reqwest::Client, Trouble> {
    let mut client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(limit)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never());
    if address.starts_with("http://") {
        // The stand-in of a test, on this computer: its requests go through no proxy.
        client = client.no_proxy();
    }
    // Never the default client in its place: that one follows redirects.
    client.build().map_err(|_| Trouble::NotSent)
}

async fn send(address: &str, key: &HeaderValue, request: &Request<'_>, limit: Duration) -> Result<reqwest::Response, Trouble> {
    let service = request.service;
    let key_name = match service {
        Service::Gemini => "x-goog-api-key",
        Service::Soniox => "authorization",
    };
    let post = client(address, limit)?.post(format!("{address}{}", path(service))).header(key_name, key.clone()).json(&body(request));
    post.send().await.map_err(|error| {
        // A connection that could not start carried nothing. A time limit while it starts is of this kind too.
        if error.is_connect() || error.is_builder() { Trouble::NotSent } else { Trouble::Unknown }
    })
}

/// The service's own name for a refusal: `error.code` of Gemini (its older form has a number there and the name in
/// `status`), `error_type` of Soniox. `None` for a body that is missing, late, large or odd, and for a name that is not
/// made of a few letters, digits and `_`.
async fn refusal_code(mut response: reqwest::Response) -> Option<String> {
    let body = tokio::time::timeout(REASON_WAIT, async {
        let mut body = Vec::new();
        while let Some(part) = response.chunk().await.ok()? {
            if body.len() + part.len() > MOST_REASON_BYTES {
                return None;
            }
            body.extend_from_slice(&part);
        }
        Some(body)
    });
    let body: Value = serde_json::from_slice(&body.await.ok()??).ok()?;
    let error = if body["error"].is_object() { &body["error"] } else { &body };
    let name = ["code", "status", "error_type"].iter().find_map(|field| error[*field].as_str())?;
    let plain = (1..=64).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    plain.then(|| name.to_string())
}

/// The sound of an answer with a good status.
async fn read(service: Service, mut response: reqwest::Response) -> Result<Sound, Trouble> {
    if service == Service::Soniox && !(is_bare_sound(&response) && names_its_end(&response)) {
        return Err(Trouble::Unusable);
    }
    let mut answer = Vec::new();
    while let Some(part) = response.chunk().await.map_err(|_| Trouble::Unknown)? {
        if answer.len() + part.len() > MOST_BYTES {
            return Err(Trouble::Unusable);
        }
        answer.extend_from_slice(&part);
    }
    match service {
        Service::Gemini => sound(&answer),
        Service::Soniox => (answer.len() < SONIOX_CUT_BYTES).then(|| Sound { wav: wav::file(SONIOX_RATE, &answer), usage: json!({}) }),
    }
    .ok_or(Trouble::Unusable)
}

/// The kind of answer that Soniox documents for bare samples. Any other bytes would become a noise in a good WAV file.
fn is_bare_sound(response: &reqwest::Response) -> bool {
    let kind = response.headers().get("content-type").and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    kind.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("audio/pcm")
}

/// The answer has a length or comes in chunks, so an early end is an error of the connection. Soniox says that it failed
/// after the sound began only by closing the connection; without this, a part of a sound would look like all of it. (The
/// client speaks HTTP/1.1 only.)
fn names_its_end(response: &reqwest::Response) -> bool {
    response.headers().contains_key("content-length") || response.headers().contains_key("transfer-encoding")
}

/// The sound of a finished answer of Gemini: exactly one piece of audio.
fn sound(answer: &[u8]) -> Option<Sound> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    if answer["status"] != "completed" {
        return None;
    }
    let mut pieces = answer["steps"]
        .as_array()?
        .iter()
        .filter(|step| step["type"] == "model_output")
        .filter_map(|step| step["content"].as_array())
        .flatten()
        .filter(|piece| piece["type"] == "audio");
    let data = pieces.next()?["data"].as_str()?;
    if pieces.next().is_some() {
        return None;
    }
    let mut usage = Map::new();
    for (name, theirs) in [("input_tokens", "total_input_tokens"), ("output_tokens", "total_output_tokens")] {
        if let Some(count) = answer["usage"][theirs].as_u64() {
            usage.insert(name.into(), json!(count));
        }
    }
    Some(Sound { wav: crate::providers::image_call::base64_decode(data)?, usage: Value::Object(usage) })
}
