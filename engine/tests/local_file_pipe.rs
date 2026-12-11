//! Process-level check of the private pipe from the desktop shell (change `local-sources`, T3; T0 folded in).
//!
//! The shell starts the engine with `--exit-on-stdin-close` and a piped standard input. For a file dropped on the
//! window it writes one line, `LOCAL-FILE <id> <path>`. This test starts the real engine binary the same way
//! (a build with `test-fixtures`, on scratch folders, worker off), writes such a line and a line that is not one,
//! asks the engine for the handle over HTTP with the page secret, and then closes the input: the engine must
//! still stop at the end of its input, as before.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Scratch {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let folder = std::env::temp_dir().join(format!("distill-local-pipe-{}-{nanos}", std::process::id()));
        for name in ["localappdata", "ui", "library", "config", "media"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("ui").join("index.html"), "<meta name=\"distill-token\" content=\"__CSRF_TOKEN__\">").unwrap();
        Scratch(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for _ in 0..30 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

struct Started(Child);

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One HTTP/1.1 request on the loopback; returns the status and the body.
fn request(port: u16, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(token) = token {
        head.push_str(&format!("X-Distill: {token}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"));
    } else {
        head.push_str("\r\n");
    }
    stream.write_all(head.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let text = String::from_utf8_lossy(&bytes).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.lines().next().and_then(|line| line.split(' ').nth(1)).and_then(|code| code.parse().ok()).unwrap_or(0);
    (status, body.to_string())
}

#[test]
fn a_dropped_file_reaches_the_engine_through_its_pipe_and_the_end_of_input_still_stops_it() {
    let scratch = Scratch::new();
    let dropped = scratch.path("media").join("Dropped talk.mkv");
    std::fs::write(&dropped, b"not opened by this test").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_distill-engine"));
    command
        .args(["--port", "0", "--exit-on-stdin-close", "--ui"])
        .arg(scratch.path("ui"))
        .env("LOCALAPPDATA", scratch.path("localappdata"))
        .env("DISTILL_TEST_FIXTURES", "1")
        .env("DISTILL_DATA_DIR", scratch.path("library"))
        .env("DISTILL_CONFIG_DIR", scratch.path("config"))
        .env_remove("DISTILL_WORKER")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut started = Started(command.spawn().expect("the engine starts"));
    let stdout = started.0.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(port) = line.strip_prefix("READY ") {
                let _ = send.send(port.trim().parse::<u16>().unwrap());
                return;
            }
        }
    });
    let port = receive.recv_timeout(Duration::from_secs(30)).expect("READY <port>");
    let (status, page) = request(port, "GET", "/", None);
    assert_eq!(status, 200);
    let token = page.split("content=\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_string();

    let id = "0123456789abcdef0123456789abcdef";
    let other = "fedcba9876543210fedcba9876543210";
    let mut stdin = started.0.stdin.take().unwrap();
    writeln!(stdin, "this is not a pipe line").unwrap();
    writeln!(stdin, "LOCAL-FILE {other} relative\\path.mkv").unwrap();
    writeln!(stdin, "LOCAL-FILE {id} {}", dropped.display()).unwrap();
    stdin.flush().unwrap();

    // The page may ask before the engine has read the line: it retries for a short time.
    let limit = Instant::now() + Duration::from_secs(5);
    let (status, body) = loop {
        let answer = request(port, "POST", &format!("/api/local-files/{id}"), Some(&token));
        if answer.0 == 200 || Instant::now() > limit {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"name\":\"Dropped talk.mkv\"") && body.contains("\"kind\":\"video\""), "{body}");
    assert!(!body.contains("media"), "no path reaches the page: {body}");
    let (status, _) = request(port, "POST", &format!("/api/local-files/{other}"), Some(&token));
    assert_eq!(status, 404, "a line with a relative path keeps nothing");

    drop(stdin);
    let limit = Instant::now() + Duration::from_secs(10);
    let code = loop {
        if let Some(status) = started.0.try_wait().unwrap() {
            break status.code();
        }
        assert!(Instant::now() < limit, "the engine did not stop at the end of its input");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(code, Some(0));
    let mut errors = String::new();
    started.0.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    assert!(errors.contains("was ignored"), "an unknown line is logged: {errors}");
    assert!(!errors.contains(&dropped.display().to_string()), "no path is written to the log: {errors}");
}
