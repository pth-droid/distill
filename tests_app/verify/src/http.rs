//! A tiny HTTP client for the engine's local API.
//!
//! One request per connection with `Connection: close`: AdGuard on the development machine has corrupted
//! reused loopback connections. Nothing here needs more than std.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::Value;

use crate::Outcome;

const TIMEOUT: Duration = Duration::from_secs(30);

/// A failed request; a reset connection is worth another try, the rest is not.
enum Failure {
    Reset(String),
    Other(String),
}

impl Failure {
    fn text(self) -> String {
        match self {
            Failure::Reset(text) | Failure::Other(text) => text,
        }
    }
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::UnexpectedEof => Failure::Reset(error.to_string()),
            _ => Failure::Other(error.to_string()),
        }
    }
}

pub struct Api {
    port: u16,
    token: String,
}

impl Api {
    /// Reads the page token the engine puts in `/`; every request that changes something must send it.
    pub fn connect(port: u16) -> Outcome<Api> {
        let mut api = Api { port, token: String::new() };
        let (_, page) = api.send_retrying("GET", "/", None)?;
        api.token = page_token(&page).ok_or("the engine page has no distill-token")?;
        Ok(api)
    }

    pub fn get(&self, path: &str) -> Outcome<Value> {
        self.call("GET", path, None)
    }

    pub fn put(&self, path: &str, body: &Value) -> Outcome<Value> {
        self.call("PUT", path, Some(body))
    }

    pub fn post(&self, path: &str, body: &Value) -> Outcome<Value> {
        self.call("POST", path, Some(body))
    }

    /// The JSON answer, or an error when the status is not a success.
    fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Outcome<Value> {
        let (status, text) = match self.send_retrying(method, path, body) {
            Ok(answer) => answer,
            Err(reset) if method == "POST" && path == "/api/jobs" => return self.job_after_reset(body, reset),
            Err(other) => return Err(other),
        };
        if status >= 300 {
            return Err(format!("{method} {path} -> {status} {}", text.chars().take(300).collect::<String>()));
        }
        serde_json::from_str(&text).map_err(|error| format!("{method} {path}: the answer is not JSON ({error})"))
    }

    /// A job POST that was reset may still have created the job. Look it up by its URL, so no job is made twice.
    fn job_after_reset(&self, body: Option<&Value>, reset: String) -> Outcome<Value> {
        let url = body.and_then(|body| body.get("url")).and_then(Value::as_str).unwrap_or_default();
        let jobs = self.get("/api/jobs")?;
        let found = jobs["jobs"].as_array().into_iter().flatten().find(|job| job["input"]["url"] == url);
        match found {
            Some(job) => Ok(serde_json::json!({ "job": job })),
            None => Err(reset),
        }
    }

    /// Three tries while the connection is reset before any answer (AdGuard), then the last attempt's error.
    fn send_retrying(&self, method: &str, path: &str, body: Option<&Value>) -> Outcome<(u16, String)> {
        let mut last = String::new();
        for attempt in 1..=3 {
            match self.send_once(method, path, body) {
                Ok(answer) => return Ok(answer),
                Err(Failure::Reset(text)) => {
                    println!("  note: connection reset on {method} {path} (attempt {attempt}); retrying");
                    last = text;
                    std::thread::sleep(Duration::from_secs(1));
                }
                Err(other) => return Err(other.text()),
            }
        }
        match self.send_once(method, path, body) {
            Ok(answer) => Ok(answer),
            Err(failure) => Err(format!("{method} {path}: {} (after earlier resets: {last})", failure.text())),
        }
    }

    fn send_once(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, String), Failure> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port))?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let payload = body.map(Value::to_string).unwrap_or_default();
        let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nAccept-Encoding: identity\r\n", self.port);
        if method != "GET" {
            head.push_str(&format!("x-distill: {}\r\nContent-Length: {}\r\n", self.token, payload.len()));
        }
        if body.is_some() {
            head.push_str("Content-Type: application/json\r\n");
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes())?;
        stream.write_all(payload.as_bytes())?;
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply)?;
        parse_reply(&reply)
    }
}

/// The 64-character token from `<meta name="distill-token" content="...">`.
fn page_token(page: &str) -> Option<String> {
    let rest = page.split("name=\"distill-token\" content=\"").nth(1)?;
    let token: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
    (token.len() == 64).then_some(token)
}

/// Splits an HTTP/1.1 reply into its status and body text. A reply with no head at all means the peer hung up.
fn parse_reply(reply: &[u8]) -> Result<(u16, String), Failure> {
    let split = find(reply, b"\r\n\r\n").ok_or_else(|| Failure::Reset("empty reply: the server closed the connection".into()))?;
    let head = String::from_utf8_lossy(&reply[..split]).to_string();
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| Failure::Other(format!("bad status line: {}", head.lines().next().unwrap_or(""))))?;
    let chunked = head.lines().any(|line| {
        let line = line.to_ascii_lowercase();
        line.starts_with("transfer-encoding:") && line.contains("chunked")
    });
    let body = &reply[split + 4..];
    let body = if chunked { unchunk(body)? } else { body.to_vec() };
    Ok((status, String::from_utf8_lossy(&body).to_string()))
}

/// Joins the pieces of a `Transfer-Encoding: chunked` body.
fn unchunk(mut rest: &[u8]) -> Result<Vec<u8>, Failure> {
    let mut body = Vec::new();
    loop {
        let line_end = find(rest, b"\r\n").ok_or_else(|| Failure::Reset("the chunked body ended early".into()))?;
        let size_text = String::from_utf8_lossy(&rest[..line_end]).to_string();
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| Failure::Other(format!("bad chunk size: {size_text}")))?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            return Ok(body);
        }
        if rest.len() < size + 2 {
            return Err(Failure::Reset("the chunked body ended early".into()));
        }
        body.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_plain_reply() {
        let (status, body) = parse_reply(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").ok().unwrap();
        assert_eq!((status, body.as_str()), (200, "{}"));
    }

    #[test]
    fn reads_a_chunked_reply() {
        let (status, body) = parse_reply(b"HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n").ok().unwrap();
        assert_eq!((status, body.as_str()), (201, "abcde"));
    }

    #[test]
    fn an_empty_reply_counts_as_a_reset() {
        assert!(matches!(parse_reply(b""), Err(Failure::Reset(_))));
    }

    #[test]
    fn finds_the_page_token() {
        let token = "a".repeat(64);
        let page = format!("<meta name=\"distill-token\" content=\"{token}\">");
        assert_eq!(page_token(&page), Some(token));
        assert_eq!(page_token("<html></html>"), None);
    }
}
