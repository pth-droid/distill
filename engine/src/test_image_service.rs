//! A local stand-in for a picture service, for the tests of part B of change `local-sources-r2` (Gemini and OpenAI
//! compatible). It listens on a port of 127.0.0.1, records each request (path, headers, body) and answers as the
//! test says. No real service, key or network is used. This module exists only in test builds.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use serde_json::{json, Value};

/// A request that the stand-in received.
#[derive(Clone)]
pub struct Seen {
    pub method: String,
    /// The path and the query, as the client sent them.
    pub path: String,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Seen {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_string)
    }
}

/// What the stand-in answers.
#[derive(Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub delay: Duration,
}

impl Reply {
    pub fn json(value: Value) -> Self {
        Self { status: 200, headers: vec![("content-type".into(), "application/json".into())], body: value.to_string().into_bytes(), delay: Duration::ZERO }
    }

    pub fn status(status: u16) -> Self {
        Self { status, headers: Vec::new(), body: b"{}".to_vec(), delay: Duration::ZERO }
    }

    pub fn redirect(location: &str) -> Self {
        Self { status: 307, headers: vec![("location".into(), location.into())], body: Vec::new(), delay: Duration::ZERO }
    }

    pub fn raw(bytes: &[u8]) -> Self {
        Self { status: 200, headers: Vec::new(), body: bytes.to_vec(), delay: Duration::ZERO }
    }

    pub fn after(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

/// The reply of Gemini that holds one picture (and a line of text, as the model sends it).
pub fn gemini_picture(bytes: &[u8], mime: &str) -> Value {
    json!({
        "candidates": [{"content": {"role": "model", "parts": [
            {"text": "Here is the picture."},
            {"inlineData": {"mimeType": mime, "data": crate::renderer::base64(bytes)}}
        ]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 120, "candidatesTokenCount": 1290, "totalTokenCount": 1410},
        "modelVersion": "gemini-test-001"
    })
}

/// The reply of an OpenAI-compatible image API that holds one picture.
pub fn openai_picture(bytes: &[u8]) -> Value {
    json!({"created": 1, "data": [{"b64_json": crate::renderer::base64(bytes)}], "usage": {"input_tokens": 50, "output_tokens": 1056, "total_tokens": 1106}})
}

/// A running stand-in. `endpoint` is its address (`http://127.0.0.1:port`), and `seen` says what it received.
pub struct Service {
    pub endpoint: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Service {
    /// Starts a stand-in whose answer to each request is `reply(request, number of the request, from 1)`.
    pub async fn start(reply: impl Fn(&Seen, usize) -> Reply + Send + Sync + 'static) -> Service {
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let record = seen.clone();
        let reply = Arc::new(reply);
        let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
            let (record, reply) = (record.clone(), reply.clone());
            async move {
                let (parts, body) = request.into_parts();
                let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap_or_default().to_vec();
                let one = Seen { method: parts.method.to_string(), path: parts.uri.to_string(), headers: parts.headers, body: bytes };
                let number = {
                    let mut all = record.lock().unwrap();
                    all.push(one.clone());
                    all.len()
                };
                let answer = reply(&one, number);
                if !answer.delay.is_zero() {
                    tokio::time::sleep(answer.delay).await;
                }
                let mut response = axum::response::Response::builder().status(StatusCode::from_u16(answer.status).unwrap_or(StatusCode::OK));
                for (name, value) in &answer.headers {
                    response = response.header(name.as_str(), value.as_str());
                }
                response.body(axum::body::Body::from(answer.body)).unwrap()
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Service { endpoint: format!("http://{address}"), seen }
    }

    /// A stand-in that gives the same reply to every request.
    pub async fn always(reply: Reply) -> Service {
        Self::start(move |_, _| reply.clone()).await
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}
