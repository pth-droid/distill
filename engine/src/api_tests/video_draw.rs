//! Change summary-video, task T2: the route that takes a drawing from the headless browser, through the real router
//! (AC-V13). No browser is started here: the test is the page.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use super::*;
use crate::video::draw::page::{Kit, KitFile};
use crate::video::draw::{watch, Limits};
use crate::video::draw::route::{Opened, Opening, MOST_IN_A_PART, POLICY};

struct MemoryListener(tokio::sync::mpsc::UnboundedReceiver<DuplexStream>);

impl axum::serve::Listener for MemoryListener {
    type Io = DuplexStream;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.0.recv().await {
            Some(stream) => (stream, "127.0.0.1:50000".parse().unwrap()),
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok("127.0.0.1:50000".parse().unwrap())
    }
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

/// The app with an empty library, and one drawing in a folder of its own.
struct Desk {
    library: Library,
    connections: tokio::sync::mpsc::UnboundedSender<DuplexStream>,
    file: PathBuf,
}

/// A picture of an H.264 stream, as far as the count goes: a start code, the head of a slice, and `rest` bytes.
fn picture(rest: usize) -> Vec<u8> {
    let mut bytes = vec![0, 0, 0, 1, 0x65, 0x88];
    bytes.resize(6 + rest, 7);
    bytes
}

impl Desk {
    async fn new() -> Self {
        let library = library().await;
        let ui = library.root.join("test-ui");
        std::fs::create_dir_all(&ui).unwrap();
        std::fs::write(ui.join("index.html"), "app").unwrap();
        let (connections, incoming) = tokio::sync::mpsc::unbounded_channel();
        let app = build_router(library.state.clone(), &ui);
        tokio::spawn(async move { axum::serve(MemoryListener(incoming), app).await });
        let file = library.root.join("Tiếng Việt 'x' 100%.part");
        Self { library, connections, file }
    }

    /// A drawing of 3 scenes and 4 pictures.
    fn open(&self, most_bytes: u64) -> Opened {
        let kit = Kit {
            templates: vec![("hook", "<p data-slot=\"line\"></p>")],
            files: vec![KitFile { name: "stage.js", media_type: "text/javascript; charset=utf-8", bytes: b"stage()" }],
        };
        let show = json!({"frames": 4, "scenes": [{"id": "s01"}, {"id": "s02"}, {"id": "s03"}]});
        Opened::new(Opening { kit, show: &show, order: json!({}), file: &self.file, most_bytes }).unwrap()
    }

    async fn raw(&self, request: Vec<u8>) -> Reply {
        let (mut client, server) = tokio::io::duplex(1 << 16);
        self.connections.send(server).unwrap();
        let (mut reads, mut writes) = tokio::io::split(client);
        // The app may answer before it has read the whole body.
        tokio::spawn(async move {
            let _ = writes.write_all(&request).await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let mut bytes = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), reads.read_to_end(&mut bytes)).await.expect("the app answers").unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head.split(' ').nth(1).and_then(|code| code.parse().ok()).unwrap_or(0);
        Reply { status, head: head.to_ascii_lowercase(), body: body.to_string() }
    }

    /// A request as the browser sends it: no app secret. `headers` come beside a local Host.
    async fn send(&self, method: &str, path: &str, headers: &str, body: &[u8]) -> Reply {
        let host = if headers.to_ascii_lowercase().contains("host:") { "" } else { "Host: 127.0.0.1:50000\r\n" };
        let length = if method == "GET" { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
        let mut request = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n{host}{headers}{length}\r\n").into_bytes();
        request.extend_from_slice(body);
        self.raw(request).await
    }

    async fn post(&self, path: &str, body: &[u8]) -> u16 {
        self.send("POST", path, "", body).await.status
    }

    async fn get(&self, path: &str) -> Reply {
        self.send("GET", path, "", b"").await
    }

    fn secret(&self) -> String {
        format!("X-Distill: {}\r\n", self.library.state.token)
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(&self.file).unwrap()
    }
}

/// The way of a good drawing: the page once, the files of the kit, the parts in order, the end. The file holds exactly
/// what was sent, and the pictures are counted from the bytes.
#[tokio::test(flavor = "multi_thread")]
async fn a_drawing_is_given_once_and_taken_part_by_part() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let place = opened.path();
    let key = place.strip_prefix("/video-draw/").unwrap();
    assert!(key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit()), "{key}");

    let page = desk.get(&place).await;
    assert_eq!(page.status, 200);
    assert!(page.head.contains(&format!("content-security-policy: {}", POLICY.to_ascii_lowercase())), "{}", page.head);
    assert!(page.head.contains("content-type: text/html; charset=utf-8") && page.head.contains("cache-control: no-store"), "{}", page.head);
    assert!(page.body.contains("<template data-kind=\"hook\">"));
    assert!(!page.body.contains(&desk.library.state.token), "the page holds the app secret");
    assert_eq!(desk.get(&place).await.status, 403, "the page was given twice");

    let script = desk.get(&format!("{place}/kit/stage.js")).await;
    assert_eq!((script.status, script.body.as_str()), (200, "stage()"));
    assert!(script.head.contains("content-type: text/javascript"), "{}", script.head);
    assert_eq!(desk.get(&format!("{place}/kit/draw.js")).await.status, 200);
    assert_eq!(desk.get(&format!("{place}/kit/other.js")).await.status, 404);

    let parts = [[picture(5), picture(0)].concat(), picture(3000), picture(1)];
    for (index, part) in parts.iter().enumerate() {
        assert_eq!(desk.post(&format!("{place}/part?n={index}"), part).await, 204);
        assert_eq!(opened.seen().signs, index as u64 + 1);
    }
    assert_eq!(opened.seen().frames, 4);
    assert_eq!(desk.post(&format!("{place}/done"), b"").await, 204);
    assert_eq!(opened.seen().end, Some(Ok(())));
    assert_eq!(desk.bytes(), parts.concat());
}

/// AC-V13: no key, a wrong key, the app secret in place of a key: nothing is taken and nothing is given.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_live_key_the_route_refuses_everything() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let secret = desk.secret();
    let strange = "/video-draw/00000000000000000000000000000000";
    for headers in ["", secret.as_str()] {
        for path in ["part?n=0", "alive?frame=1", "done", "failed"] {
            assert_eq!(desk.send("POST", &format!("{strange}/{path}"), headers, &picture(1)).await.status, 403, "{path} {headers}");
        }
        for path in ["", "/kit/stage.js", "/kit/draw.js"] {
            assert_eq!(desk.send("GET", &format!("{strange}{path}"), headers, b"").await.status, 403, "{path} {headers}");
        }
    }
    // The secret of the app in the place of the key.
    let token = &desk.library.state.token;
    assert_ne!(desk.send("POST", &format!("/video-draw/{token}/part?n=0"), &secret, &picture(1)).await.status, 204);
    assert_eq!((opened.seen().signs, desk.bytes().len()), (0, 0));
}

/// AC-V13: the key is dead for everything after `done`, after `failed`, and when the engine gave the drawing up (a
/// cancel, a time limit, a job that ended).
#[tokio::test(flavor = "multi_thread")]
async fn a_key_is_refused_everywhere_after_its_drawing() {
    let desk = Desk::new().await;
    for ending in ["done", "failed", "dropped", "closed"] {
        let opened = desk.open(1 << 20);
        let place = opened.path();
        assert_eq!(desk.post(&format!("{place}/part?n=0"), &[picture(1), picture(1), picture(1), picture(1)].concat()).await, 204);
        let mut kept = None;
        match ending {
            "dropped" => drop(opened),
            "closed" => opened.close().await,
            _ => {
                assert_eq!(desk.post(&format!("{place}/{ending}"), b"{}").await, 204);
                kept = Some(opened);
            }
        }
        let length = desk.bytes().len();
        for path in ["part?n=1", "part?n=0", "alive?frame=9", "done", "failed"] {
            assert_eq!(desk.post(&format!("{place}/{path}"), &picture(1)).await, 403, "{path} after {ending}");
        }
        for path in ["", "/kit/stage.js"] {
            assert_eq!(desk.get(&format!("{place}{path}")).await.status, 403, "{path} after {ending}");
        }
        assert_eq!(desk.bytes().len(), length, "after {ending}");
        drop(kept);
    }
}

/// AC-V13: the key of a drawing opens nothing else of the app, and the exception for results is no way around the secret.
#[tokio::test(flavor = "multi_thread")]
async fn the_key_of_a_drawing_opens_no_other_route() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let place = opened.path();
    let key = place.strip_prefix("/video-draw/").unwrap();
    for (method, path) in [
        ("POST", "/api/jobs".to_string()), ("PUT", "/api/settings".into()), ("DELETE", "/api/credentials/groq".into()),
        ("POST", format!("/api/jobs/{key}/cancel")), ("POST", format!("/api/jobs?{place}/part")), ("PUT", format!("{place}/part?n=0")),
        ("DELETE", format!("{place}/part")), ("POST", place.clone()), ("POST", format!("{place}/kit/stage.js")), ("POST", format!("{place}/part/../../../api/jobs")),
    ] {
        let reply = desk.send(method, &path, &format!("X-Distill: {key}\r\n"), b"{}").await;
        assert_eq!((reply.status, reply.body.contains("Refresh the app")), (403, true), "{method} {path}: {}", reply.body);
    }
    assert_eq!(opened.seen().signs, 0);
}

/// The checks of the app for every request hold here too.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_host_and_a_foreign_origin_are_refused_with_a_good_key() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let place = opened.path();
    for headers in ["Host: evil.example\r\n", "Host: 127.0.0.1.evil.example:50000\r\n", "Origin: http://evil.example\r\n", "Origin: null\r\n", "Origin: http://127.0.0.1:9\r\n"] {
        assert_eq!(desk.send("GET", &place, headers, b"").await.status, 403, "{headers}");
        assert_eq!(desk.send("POST", &format!("{place}/part?n=0"), headers, &picture(1)).await.status, 403, "{headers}");
    }
    assert_eq!((opened.seen().signs, desk.bytes().len()), (0, 0));
    assert_eq!(desk.send("POST", &format!("{place}/part?n=0"), "Origin: http://127.0.0.1:50000\r\n", &picture(1)).await.status, 204);
    assert_eq!(desk.get(&place).await.status, 200, "a refused request used the page up");
}

/// Parts come in their order: no gap and no repeat. A refused part leaves the file as it was, and the drawing can go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_gap_or_a_repeat_is_refused_and_writes_nothing() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let place = opened.path();
    assert_eq!(desk.post(&format!("{place}/part?n=1"), &picture(1)).await, 409, "a gap at the start");
    assert_eq!(desk.post(&format!("{place}/part?n=0"), &picture(1)).await, 204);
    for path in ["part?n=0", "part?n=2"] {
        assert_eq!(desk.post(&format!("{place}/{path}"), &picture(1)).await, 409, "{path}");
    }
    for path in ["part", "part?n=", "part?n=-1", "part?n=x", "part?n=99999999999999999999"] {
        assert_eq!(desk.post(&format!("{place}/{path}"), &picture(1)).await, 400, "{path}");
    }
    assert_eq!(desk.post(&format!("{place}/part?n=1"), b"").await, 400, "an empty part is no sign of life");
    assert_eq!((opened.seen().signs, opened.seen().frames, desk.bytes()), (1, 1, picture(1)));
    assert_eq!(desk.post(&format!("{place}/part?n=1"), &picture(2)).await, 204);
    assert_eq!(desk.bytes(), [picture(1), picture(2)].concat());
}

/// AC-V13: a part over its limit is refused before it is read. A stream over the limit of the whole ends the drawing.
#[tokio::test(flavor = "multi_thread")]
async fn the_limits_of_a_part_and_of_the_whole_hold() {
    let desk = Desk::new().await;
    let opened = desk.open(MOST_IN_A_PART * 3);
    let place = opened.path();
    let head = |length: &str| format!("POST {place}/part?n=0 HTTP/1.1\r\nConnection: close\r\nHost: 127.0.0.1:50000\r\n{length}\r\n").into_bytes();
    assert_eq!(desk.raw(head(&format!("Content-Length: {}\r\n", MOST_IN_A_PART + 1))).await.status, 413);
    let chunked = [head("Transfer-Encoding: chunked\r\n"), b"1\r\nx\r\n0\r\n\r\n".to_vec()].concat();
    assert_eq!(desk.raw(chunked).await.status, 411, "a part that does not say its length");
    assert_eq!((opened.seen().signs, desk.bytes().len(), opened.seen().end), (0, 0, None));
    drop(opened);

    let opened = desk.open(100);
    let place = opened.path();
    assert_eq!(desk.post(&format!("{place}/part?n=0"), &picture(94)).await, 204, "exactly the limit");
    assert_eq!(desk.post(&format!("{place}/part?n=1"), b"x").await, 413);
    assert_eq!(opened.seen().end.unwrap().unwrap_err().code, "too_large");
    assert_eq!(desk.bytes().len(), 100);
    assert_eq!(desk.post(&format!("{place}/part?n=1"), b"x").await, 403, "the key lives on");
}

/// A connection that breaks in the middle of a part leaves half a part in the file, so the drawing cannot go on.
#[tokio::test(flavor = "multi_thread")]
async fn half_a_part_ends_the_drawing() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let place = opened.path();
    let (mut client, server) = tokio::io::duplex(1 << 16);
    desk.connections.send(server).unwrap();
    client.write_all(format!("POST {place}/part?n=0 HTTP/1.1\r\nHost: 127.0.0.1:50000\r\nContent-Length: 1000\r\n\r\nabc").as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Another part does not slip in while this one is on its way.
    assert_eq!(desk.post(&format!("{place}/part?n=0"), &picture(1)).await, 409);
    drop(client);
    for _ in 0..100 {
        if opened.seen().end.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(opened.seen().end.unwrap().unwrap_err().code, "drawing_stopped");
}

/// A part that never ends does not hold the file of a drawing that was given up.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_on_its_way_does_not_hold_the_file() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let (mut client, server) = tokio::io::duplex(1 << 16);
    desk.connections.send(server).unwrap();
    client.write_all(format!("POST {}/part?n=0 HTTP/1.1\r\nHost: 127.0.0.1:50000\r\nContent-Length: 1000\r\n\r\nabc", opened.path()).as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    tokio::time::timeout(Duration::from_secs(5), opened.close()).await.expect("the part holds the drawing");
    std::fs::remove_file(&desk.file).unwrap();
    assert!(!desk.file.exists());
}

/// Fewer pictures than planned, or more, is no video, whatever the page says.
#[tokio::test(flavor = "multi_thread")]
async fn the_end_is_refused_with_the_wrong_number_of_pictures() {
    let desk = Desk::new().await;
    for count in [3, 5] {
        let opened = desk.open(1 << 20);
        let place = opened.path();
        assert_eq!(desk.post(&format!("{place}/part?n=0"), &picture(1).repeat(count)).await, 204);
        desk.post(&format!("{place}/done"), b"").await;
        assert_eq!(opened.seen().end.unwrap().unwrap_err().code, "drawing_wrong_length", "{count}");
    }
}

/// The page says why it stopped with a code and a number. No word of it reaches the message.
#[tokio::test(flavor = "multi_thread")]
async fn a_failure_is_told_in_the_words_of_the_app() {
    let desk = Desk::new().await;
    let long = format!("{{\"code\":\"drawing_still\",\"scene\":2,\"x\":\"{}\"}}", "x".repeat(4000));
    for (body, code, says) in [
        (r#"{"code":"text_does_not_fit","scene":3}"#, "text_does_not_fit", Some("scene 3")),
        (r#"{"code":"drawing_still","scene":2}"#, "drawing_still", Some("scene 2")),
        (r#"{"code":"browser_lacks_feature"}"#, "browser_lacks_feature", None),
        (r#"{"code":"drawing_stopped","step":"EVIL"}"#, "drawing_stopped", None),
        (r#"{"code":"text_does_not_fit","scene":4}"#, "text_does_not_fit", None),
        (r#"{"code":"drawing_still","scene":"EVIL"}"#, "drawing_still", None),
        (r#"{"code":"EVIL","scene":1}"#, "drawing_stopped", None),
        (r#"{"code":"storage"}"#, "drawing_stopped", None),
        ("EVIL", "drawing_stopped", None),
        (long.as_str(), "drawing_stopped", None),
    ] {
        let opened = desk.open(1 << 20);
        desk.post(&format!("{}/failed", opened.path()), body.as_bytes()).await;
        let error = opened.seen().end.unwrap().unwrap_err();
        assert_eq!(error.code, code, "{body}");
        assert!(!error.message.contains("EVIL") && !error.message.contains('\\'), "{error:?}");
        match says {
            Some(says) => assert!(error.message.contains(says), "{error:?}"),
            None => assert!(!error.message.contains("scene 1") && !error.message.contains("scene 4"), "{error:?}"),
        }
    }
}

/// A slow computer shows with `alive` that it goes on. Only a higher picture number counts, so a page that hangs while its
/// timers run is not taken for one that draws.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_later_picture_is_a_sign_of_life() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let place = opened.path();
    for (frame, signs) in [("1", 1), ("1", 1), ("3", 2), ("2", 2), ("4", 3), ("5", 3), ("x", 3), ("", 3)] {
        desk.post(&format!("{place}/alive?frame={frame}"), b"").await;
        assert_eq!(opened.seen().signs, signs, "picture {frame}");
    }
}

/// How `watch` ended for a drawing, with short limits, and the numbers it gave to `progress`.
async fn watched(opened: &Opened, start: u64, quiet: u64, cancelled: Option<&crate::providers::Cancelled>, gone: bool) -> (Result<u64, video::VideoError>, Vec<u64>) {
    let limits = Limits { start: Duration::from_millis(start), quiet: Duration::from_millis(quiet), ..Limits::default() };
    let told = std::sync::Mutex::new(Vec::new());
    let ended = tokio::time::timeout(Duration::from_secs(20), watch(opened, limits, cancelled, &|frames| told.lock().unwrap().push(frames), || gone)).await;
    (ended.expect("the watch goes on"), told.into_inner().unwrap())
}

/// AC-V11: 30 seconds without a sign end the drawing. The start has a longer limit of its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_stops_sending_is_given_up() {
    let real = Limits::default();
    assert_eq!((real.quiet, real.bytes), (Duration::from_secs(30), 40_000_000));
    assert!(real.start > real.quiet);

    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let begun = std::time::Instant::now();
    assert_eq!(watched(&opened, 300, 60_000, None, false).await.0.unwrap_err().code, "drawing_stopped", "a page that never starts");
    assert!(begun.elapsed() >= Duration::from_millis(300));

    let opened = desk.open(1 << 20);
    assert_eq!(desk.post(&format!("{}/part?n=0", opened.path()), &picture(1)).await, 204);
    let (ended, told) = watched(&opened, 60_000, 300, None, false).await;
    assert_eq!((ended.unwrap_err().code, told), ("drawing_stopped", vec![1]), "a page that stops after its first part");
}

/// A computer that draws slowly but goes on is waited for, far longer than the limit between two signs.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_page_that_goes_on_is_waited_for() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let place = opened.path();
    let work = async {
        for (request, body) in [
            ("part?n=0", picture(1)), ("alive?frame=2", vec![]), ("alive?frame=3", vec![]), ("part?n=1", picture(1).repeat(2)), ("alive?frame=4", vec![]),
            ("part?n=2", picture(1)), ("done", vec![]),
        ] {
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert_eq!(desk.post(&format!("{place}/{request}"), &body).await, 204, "{request}");
        }
    };
    let ((ended, told), ()) = tokio::join!(watched(&opened, 1500, 1500, None, false), work);
    assert_eq!((ended, told), (Ok(4), vec![1, 3, 4]));
}

/// A cancel, and a browser that ended by itself, end the watch at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_or_a_dead_browser_ends_the_wait_at_once() {
    let desk = Desk::new().await;
    let opened = desk.open(1 << 20);
    let cancelled: crate::providers::Cancelled = std::sync::Arc::new(|| true);
    assert_eq!(watched(&opened, 60_000, 60_000, Some(&cancelled), false).await.0.unwrap_err().code, "cancelled");
    assert_eq!(watched(&opened, 60_000, 60_000, None, true).await.0.unwrap_err().code, "drawing_stopped");
    // What the page said last still counts when the browser is gone.
    desk.post(&format!("{}/failed", opened.path()), br#"{"code":"browser_lacks_feature"}"#).await;
    assert_eq!(watched(&opened, 60_000, 60_000, None, true).await.0.unwrap_err().code, "browser_lacks_feature");
}
