//! One request to the voice service: the Interactions API of Gemini (its documentation, read 2026-12-23, is summed up in
//! section 1 of the plan).
//!
//! - The request holds the words, the name of the voice and the fixed fields of the protocol. `store: false` asks the
//!   service not to keep the text. The service finds the language itself, so no language is sent.
//! - The key goes in the header `x-goog-api-key` only, and a redirect is not followed, so it reaches no other host.
//! - One request, with nothing that repeats it: neither this file nor the client below it.
//! - Nothing of what the service writes comes out, apart from the sound and two numbers.

use std::time::Duration;

use reqwest::header::HeaderValue;
use serde_json::{json, Map, Value};

use crate::providers::Cancelled;

#[cfg_attr(any(test, feature = "test-fixtures"), allow(dead_code))]
pub const ADDRESS: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
pub const MODEL: &str = "gemini-3.8-flash-tts";
/// The most bytes of an answer. A clip of 30 words is about 0.8 MB in base64; this is room for about three minutes.
const MOST_BYTES: usize = 12 * 1024 * 1024;

/// What the service sent for the words: a sound that is not checked yet.
pub struct Sound {
    pub wav: Vec<u8>,
    pub usage: Value,
}

/// How a request ended without a sound. The difference is what the app knows of the money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The request never left: nothing was paid.
    NotSent,
    /// The service answered with this status and made no sound.
    Refused(u16),
    /// A whole answer came, and it holds no sound that can be used. It counts as paid for.
    Unusable,
    /// No answer, or a part of one. Nobody here knows if the service did the work.
    Unknown,
    /// The person cancelled while the service worked: as unknown as a lost answer.
    Cancelled,
}

/// The key as a header, or `None` when it has characters that no header can hold. It is marked, so that no debug print
/// of a request shows it.
pub fn key_header(key: &str) -> Option<HeaderValue> {
    let mut header = HeaderValue::from_str(key).ok()?;
    header.set_sensitive(true);
    Some(header)
}

fn body(words: &str, voice: &str) -> Value {
    json!({
        "model": MODEL,
        "input": [{"type": "user_input", "content": [{"type": "text", "text": words}]}],
        "response_format": {"type": "audio"},
        "generation_config": {"speech_config": [{"voice": voice}]},
        "store": false,
    })
}

/// Sends the request and waits for the answer, for the time limit at most, or until the job is cancelled.
pub async fn ask(address: &str, key: &HeaderValue, words: &str, voice: &str, limit: Duration, cancelled: Option<&Cancelled>) -> Result<Sound, Trouble> {
    tokio::select! {
        // An answer that is there already is taken, also when a cancel comes at the same moment: it is paid for.
        biased;
        answer = exchange(address, key, words, voice, limit) => answer,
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

async fn exchange(address: &str, key: &HeaderValue, words: &str, voice: &str, limit: Duration) -> Result<Sound, Trouble> {
    let request = client(address, limit)?.post(address).header("x-goog-api-key", key.clone()).json(&body(words, voice));
    let mut response = request.send().await.map_err(|error| {
        // A connection that could not start carried nothing. A time limit while it starts is of this kind too.
        if error.is_connect() || error.is_builder() { Trouble::NotSent } else { Trouble::Unknown }
    })?;
    let status = response.status();
    if !status.is_success() {
        // These three come from a server on the way that lost touch with the service, or stopped waiting for it.
        return Err(if matches!(status.as_u16(), 408 | 502 | 504) { Trouble::Unknown } else { Trouble::Refused(status.as_u16()) });
    }
    let mut answer = Vec::new();
    while let Some(part) = response.chunk().await.map_err(|_| Trouble::Unknown)? {
        if answer.len() + part.len() > MOST_BYTES {
            return Err(Trouble::Unusable);
        }
        answer.extend_from_slice(&part);
    }
    sound(&answer).ok_or(Trouble::Unusable)
}

/// The sound of a finished answer: exactly one piece of audio.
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
