//! AC-05: the local guard, response headers and the library gate, driven through
//! the real router over real HTTP/1.1 bytes. The connection is an in-memory
//! pipe, so nothing on the machine (a proxy or filter) can change the response.

use std::path::PathBuf;
use std::sync::OnceLock;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;

use super::*;

const APP_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; frame-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";
const GENERATION: &str = "0123456789abcdef0123456789abcdef";

/// The library move writes the config folder; tests must never reach the owner's.
fn isolate_config() {
    static CONFIG: OnceLock<PathBuf> = OnceLock::new();
    let folder = CONFIG.get_or_init(|| {
        let folder = std::env::temp_dir().join(format!("distill-sec-config-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        std::env::set_var("DISTILL_CONFIG_DIR", &folder);
        folder
    });
    assert_eq!(app_config_dir(), *folder);
}

struct MemoryListener(mpsc::UnboundedReceiver<DuplexStream>);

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
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn detail(&self) -> String {
        serde_json::from_str::<Value>(&self.body)
            .ok()
            .and_then(|value| value.get("detail").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default()
    }
}

struct TestApp {
    state: AppState,
    connections: mpsc::UnboundedSender<DuplexStream>,
    root: PathBuf,
    folder: PathBuf,
}

impl TestApp {
    async fn start() -> Self {
        isolate_config();
        let folder = std::env::temp_dir().join(format!("distill-sec-{}", random_hex(6)));
        let root = folder.join("library");
        let ui = folder.join("ui");
        std::fs::create_dir_all(&ui).unwrap();
        std::fs::write(ui.join("index.html"), "<meta name=\"distill-token\" content=\"__CSRF_TOKEN__\">").unwrap();
        std::fs::write(ui.join("app.js"), "console.log(1)").unwrap();
        let pool = create_library(&root).await.expect("library");
        let job = "fedcba9876543210fedcba9876543210";
        sqlx::query("INSERT INTO jobs(id,state,input,created_at,updated_at) VALUES(?,'complete','{}','2026-01-01','2026-01-01')")
            .bind(job)
            .execute(&pool)
            .await
            .unwrap();
        let page = format!("jobs/{job}/page.html");
        std::fs::create_dir_all(root.join("jobs").join(job)).unwrap();
        std::fs::write(root.join(&page), "<!doctype html><html><body><p>Saved page</p></body></html>").unwrap();
        sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
            .bind(GENERATION)
            .bind(job)
            .bind("source")
            .bind("Title")
            .bind("Summary")
            .bind("en")
            .bind("test")
            .bind("model")
            .bind(&page)
            .bind("{\"output_format\":\"page\"}")
            .bind("2026-01-01T00:00:00Z")
            .execute(&pool)
            .await
            .unwrap();
        let state = AppState {
            library: std::sync::Arc::new(std::sync::RwLock::new((Some(pool), root.clone()))),
            library_gate: Default::default(),
            token: random_hex(32),
            ytdlp_updating: Default::default(),
            illustrations: Default::default(),
            local_files: Default::default(),
            video: Default::default(),
        };
        let (connections, incoming) = mpsc::unbounded_channel();
        let app = build_router(state.clone(), &ui);
        tokio::spawn(async move { axum::serve(MemoryListener(incoming), app).await });
        Self { state, connections, root, folder }
    }

    /// Sends one request as raw HTTP/1.1 bytes; `headers` are written as given.
    async fn raw(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Reply {
        let (mut client, server) = tokio::io::duplex(1 << 20);
        self.connections.send(server).unwrap();
        let mut request = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if !body.is_empty() {
            request.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
        }
        request.push_str("\r\n");
        request.push_str(body);
        client.write_all(request.as_bytes()).await.unwrap();
        let mut bytes = Vec::new();
        client.read_to_end(&mut bytes).await.unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let mut lines = head.lines();
        let status = lines
            .next()
            .and_then(|line| line.split(' ').nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
            .collect();
        Reply { status, headers, body: body.to_string() }
    }

    async fn get(&self, path: &str, host: &str) -> Reply {
        self.raw("GET", path, &[("Host", host)], "").await
    }

    async fn post(&self, path: &str, headers: &[(&str, &str)]) -> Reply {
        self.raw("POST", path, headers, "").await
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn assert_security_headers(reply: &Reply, csp: &str) {
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"), "{:?}", reply.headers);
    assert_eq!(reply.header("referrer-policy"), Some("no-referrer"), "{:?}", reply.headers);
    assert_eq!(reply.header("cache-control"), Some("no-store"), "{:?}", reply.headers);
    assert_eq!(reply.header("content-security-policy"), Some(csp), "{:?}", reply.headers);
}

#[tokio::test(flavor = "multi_thread")]
async fn local_host_names_reach_the_app() {
    let app = TestApp::start().await;
    for host in ["127.0.0.1:50000", "localhost:50000", "[::1]:50000", "LOCALHOST:50000", "127.0.0.1"] {
        let reply = app.get("/api/health", host).await;
        assert_eq!(reply.status, 200, "{host}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_or_missing_host_is_refused() {
    let app = TestApp::start().await;
    for host in ["evil.example", "evil.example:50000", "127.0.0.1.evil.example", "localhost.evil.example:50000", "192.168.1.5:50000"] {
        let reply = app.get("/api/library", host).await;
        assert_eq!(reply.status, 403, "{host}");
        assert_eq!(reply.detail(), "This app accepts local requests only.", "{host}");
    }
    let reply = app.raw("GET", "/api/library", &[], "").await;
    assert_eq!(reply.status, 403, "missing Host");
    assert_eq!(reply.detail(), "This app accepts local requests only.");
    // The app page holds the token, so it is refused too.
    assert_eq!(app.get("/", "evil.example").await.status, 403);
}

/// Share to phone was the one feature that let another host in. No path does that now, for any method.
#[tokio::test(flavor = "multi_thread")]
async fn no_path_is_open_to_another_host() {
    let app = TestApp::start().await;
    let old = format!("/share/{GENERATION}");
    for path in [old.as_str(), "/share/x", "/shared/x", &format!("/api/generations/{GENERATION}/share/download"), "/no/such/path"] {
        for method in ["GET", "HEAD", "POST", "PUT", "DELETE", "OPTIONS"] {
            let reply = app.raw(method, path, &[("Host", "phone.tailnet.ts.net")], "").await;
            assert_eq!(reply.status, 403, "{method} {path}");
            assert!(method == "HEAD" || reply.detail() == "This app accepts local requests only.", "{method} {path}");
        }
    }
}

/// AC-S2, AC-S5: the routes of the share answer as a route that never was, also for a piece whose folder still holds a
/// phone copy of an earlier version. That file stays where it is.
#[tokio::test(flavor = "multi_thread")]
async fn the_share_routes_are_gone_and_an_old_phone_copy_is_not_served() {
    let app = TestApp::start().await;
    let file = app.root.join("jobs/fedcba9876543210fedcba9876543210/lecture-phone.html");
    std::fs::write(&file, "<!doctype html><p>Old phone copy</p>").unwrap();
    let headers = [("Host", "127.0.0.1:50000"), ("x-distill", app.state.token.as_str())];
    for (method, path, unknown) in [
        ("GET", format!("/share/{GENERATION}"), "/no/such/path".to_string()),
        ("HEAD", format!("/share/{GENERATION}"), "/no/such/path".to_string()),
        ("GET", format!("/api/generations/{GENERATION}/share/download"), format!("/api/generations/{GENERATION}/no/such")),
        ("POST", format!("/api/generations/{GENERATION}/share"), format!("/api/generations/{GENERATION}/nothing")),
    ] {
        let found = app.raw(method, &path, &headers, "").await;
        let expected = app.raw(method, &unknown, &headers, "").await;
        assert_eq!(expected.status, 404);
        assert_eq!((found.status, &found.body), (expected.status, &expected.body), "{method} {path}");
        assert_eq!(found.header("content-security-policy"), expected.header("content-security-policy"));
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "<!doctype html><p>Old phone copy</p>");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_needs_the_page_token() {
    let app = TestApp::start().await;
    let host = ("Host", "127.0.0.1:50000");
    let path = "/api/jobs/00000000000000000000000000000000/cancel";
    let missing = app.post(path, &[host]).await;
    assert_eq!(missing.status, 403);
    assert_eq!(missing.detail(), "Refresh the app and try again.");
    let wrong = app.post(path, &[host, ("x-distill", "0000")]).await;
    assert_eq!(wrong.status, 403);
    assert_eq!(wrong.detail(), "Refresh the app and try again.");
    let longer = format!("{}0", app.state.token);
    assert_eq!(app.post(path, &[host, ("x-distill", &longer)]).await.status, 403);
    let prefix = &app.state.token[..63];
    assert_eq!(app.post(path, &[host, ("x-distill", prefix)]).await.status, 403);
    // With the token the request reaches the route: no such job.
    let right = app.post(path, &[host, ("x-distill", &app.state.token)]).await;
    assert_eq!(right.status, 404);
    assert_eq!(right.detail(), "This job was not found.");
    for method in ["PUT", "DELETE", "PATCH"] {
        let reply = app.raw(method, "/api/settings", &[host], "").await;
        assert_eq!(reply.status, 403, "{method}");
    }
    // Reads need no token, as in Python.
    assert_eq!(app.get("/api/library", "127.0.0.1:50000").await.status, 200);
    // AC-S3: changing a deck's look is a change like any other; reading it is not.
    let look = "/api/generations/00000000000000000000000000000000/look";
    let body = r#"{"look":"navy"}"#;
    let json_type = ("Content-Type", "application/json");
    assert_eq!(app.raw("PUT", look, &[host, json_type], body).await.status, 403);
    assert_eq!(app.raw("PUT", look, &[host, json_type, ("x-distill", &app.state.token)], body).await.status, 404);
    assert_eq!(app.get(look, "127.0.0.1:50000").await.status, 404);
    // The last stop of a document (change paper-profile) is written only with the token, and never for another site.
    let stop = format!("/api/generations/{GENERATION}/last-stop");
    let token = ("x-distill", app.state.token.as_str());
    assert_eq!(app.raw("PUT", &stop, &[host], r#"{"stop":2}"#).await.status, 403);
    assert_eq!(app.raw("PUT", &stop, &[host, token, ("Origin", "null")], r#"{"stop":2}"#).await.status, 403);
    assert_eq!(app.get(&stop, "127.0.0.1:50000").await.body, r#"{"stop":null}"#);
    assert_eq!(app.raw("PUT", &stop, &[host, token], r#"{"stop":2}"#).await.status, 200);
    assert_eq!(app.get(&stop, "127.0.0.1:50000").await.body, r#"{"stop":2}"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_origin_is_refused_on_any_method() {
    let app = TestApp::start().await;
    let host = ("Host", "127.0.0.1:50000");
    let token = ("x-distill", app.state.token.as_str());
    let path = "/api/jobs/00000000000000000000000000000000/cancel";
    for origin in ["http://evil.example", "http://127.0.0.1:50001", "https://127.0.0.1:50000", "null", "http://localhost:50000"] {
        let reply = app.post(path, &[host, token, ("Origin", origin)]).await;
        assert_eq!(reply.status, 403, "{origin}");
        assert_eq!(reply.detail(), "This request came from a different site.", "{origin}");
        let read = app.raw("GET", "/api/library", &[host, ("Origin", origin)], "").await;
        assert_eq!(read.status, 403, "GET {origin}");
    }
    let matching = app.post(path, &[host, token, ("Origin", "http://127.0.0.1:50000")]).await;
    assert_eq!(matching.status, 404);
    let absent = app.post(path, &[host, token]).await;
    assert_eq!(absent.status, 404);
    // A matching origin does not replace the token.
    let no_token = app.post(path, &[host, ("Origin", "http://127.0.0.1:50000")]).await;
    assert_eq!(no_token.status, 403);
    assert_eq!(no_token.detail(), "Refresh the app and try again.");
}

#[test]
fn the_token_compare_takes_every_byte() {
    assert!(token_matches("abc123", "abc123"));
    assert!(!token_matches("abc124", "abc123"));
    assert!(!token_matches("abc12", "abc123"));
    assert!(!token_matches("abc1234", "abc123"));
    assert!(!token_matches("", "abc123"));
    assert!(token_matches("", ""));
}

#[tokio::test(flavor = "multi_thread")]
async fn html_json_static_and_missing_responses_carry_the_headers() {
    let app = TestApp::start().await;
    let host = "127.0.0.1:50000";
    let page = app.get("/", host).await;
    assert_eq!(page.status, 200);
    assert!(page.body.contains(&app.state.token));
    assert_security_headers(&page, APP_CSP);
    let json = app.get("/api/library", host).await;
    assert_eq!(json.status, 200);
    assert_security_headers(&json, APP_CSP);
    let asset = app.get("/static/app.js", host).await;
    assert_eq!(asset.status, 200);
    assert_security_headers(&asset, APP_CSP);
    let missing_job = app.get("/api/jobs/00000000000000000000000000000000", host).await;
    assert_eq!(missing_job.status, 404);
    assert_security_headers(&missing_job, APP_CSP);
    let no_route = app.get("/no/such/path", host).await;
    assert_eq!(no_route.status, 404);
    assert_security_headers(&no_route, APP_CSP);
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_requests_carry_the_headers_too() {
    let app = TestApp::start().await;
    let host = ("Host", "127.0.0.1:50000");
    let replies = [
        app.get("/api/library", "evil.example").await,
        app.raw("GET", "/api/library", &[host, ("Origin", "http://evil.example")], "").await,
        app.post("/api/jobs/x/cancel", &[host]).await,
        app.raw("POST", "/api/import", &[host, ("x-distill", &app.state.token), ("Content-Length", "999999999999")], "").await,
    ];
    assert_eq!(replies.iter().map(|reply| reply.status).collect::<Vec<_>>(), [403, 403, 403, 413]);
    for reply in &replies {
        assert_security_headers(reply, APP_CSP);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_page_keeps_the_reader_sandbox() {
    let app = TestApp::start().await;
    let reply = app.get(&format!("/api/generations/{GENERATION}/page"), "127.0.0.1:50000").await;
    assert_eq!(reply.status, 200);
    assert!(reply.body.contains("Saved page"));
    assert_eq!(reply.header("content-type"), Some("text/html; charset=utf-8"));
    assert_security_headers(&reply, READER_POLICY);
    assert!(READER_POLICY.starts_with("sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox;"));
}

/// Brief 12.4: a change sent while the library moves must land in the library
/// the app uses afterwards, not in the folder left behind.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_during_a_library_move_is_kept() {
    let app = TestApp::start().await;
    // Enough data that the copy takes a moment.
    let bulk = app.root.join("jobs").join("bulk");
    std::fs::create_dir_all(&bulk).unwrap();
    let block = vec![7u8; 8 * 1024 * 1024];
    for index in 0..24 {
        std::fs::write(bulk.join(format!("part-{index}.bin")), &block).unwrap();
    }
    let parent = app.folder.join("moved");
    std::fs::create_dir_all(&parent).unwrap();
    let target = parent.join("library");
    let token = app.state.token.clone();
    let body = serde_json::to_string(&json!({"path": target.display().to_string()})).unwrap();
    let app = std::sync::Arc::new(app);
    let mover = {
        let app = app.clone();
        let token = token.clone();
        tokio::spawn(async move {
            app.raw("PUT", "/api/library/location", &[("Host", "127.0.0.1:50000"), ("x-distill", &token)], &body).await
        })
    };
    // Wait until the move is copying files, then send a change.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let copying = std::fs::read_dir(&parent)
            .map(|entries| {
                entries.flatten().any(|entry| {
                    entry.file_name().to_string_lossy().starts_with(".distill-copy-")
                        && std::fs::read_dir(entry.path()).map(|mut inner| inner.next().is_some()).unwrap_or(false)
                })
            })
            .unwrap_or(false);
        if copying {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the move never started copying");
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    let change = app
        .raw(
            "PUT",
            "/api/settings",
            &[("Host", "127.0.0.1:50000"), ("x-distill", &token)],
            "{\"learning_goal\":\"written during the move\"}",
        )
        .await;
    let moved = mover.await.unwrap();
    assert_eq!(moved.status, 200, "{}", moved.body);
    assert_eq!(change.status, 200, "{}", change.body);
    assert_eq!(app.state.storage(), target);
    // Read the active library directly: GET /api/settings would also read Credential Manager.
    let settings = load_settings(app.state.pool().as_ref()).await;
    assert_eq!(settings["learning_goal"], "written during the move", "the change went to the old library");
}

/// Whether `parent` holds a folder that a library move is copying into, with something in it.
fn copy_in_progress(parent: &std::path::Path) -> bool {
    std::fs::read_dir(parent)
        .map(|entries| {
            entries.flatten().any(|entry| {
                entry.file_name().to_string_lossy().starts_with(".distill-copy-")
                    && std::fs::read_dir(entry.path()).map(|mut inner| inner.next().is_some()).unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// A page that is reloaded or closed while the library moves takes its request away. The move then runs to its
/// end all the same: the app uses the new library, the database is not left locked (the queue, a backup and a
/// later change work), and nothing saved afterwards is lost. Before, the move was cut in the middle with its
/// transaction open on the only connection, until the app was started again.
#[tokio::test(flavor = "multi_thread")]
async fn a_library_move_whose_page_goes_away_still_ends_and_leaves_the_library_usable() {
    let app = TestApp::start().await;
    let bulk = app.root.join("jobs").join("bulk");
    std::fs::create_dir_all(&bulk).unwrap();
    let block = vec![7u8; 8 * 1024 * 1024];
    for index in 0..24 {
        std::fs::write(bulk.join(format!("part-{index}.bin")), &block).unwrap();
    }
    let parent = app.folder.join("moved-away");
    std::fs::create_dir_all(&parent).unwrap();
    let target = parent.join("library");
    let token = app.state.token.clone();
    let body = serde_json::to_string(&json!({"path": target.display().to_string()})).unwrap();
    let app = std::sync::Arc::new(app);
    let mover = {
        let app = app.clone();
        let token = token.clone();
        tokio::spawn(async move {
            app.raw("PUT", "/api/library/location", &[("Host", "127.0.0.1:50000"), ("x-distill", &token)], &body).await
        })
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !copy_in_progress(&parent) {
        assert!(std::time::Instant::now() < deadline, "the move never started copying");
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    // The page goes away: its connection closes with no answer read.
    mover.abort();
    let _ = mover.await;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.state.storage() != target {
        assert!(std::time::Instant::now() < deadline, "the move did not end after its page went away");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(target.join("library.sqlite3").is_file());
    assert!(!copy_in_progress(&parent), "a copy folder is left");
    // The library answers: a change is saved, and a transaction of its own can start (the queue and a backup need one).
    let headers = [("Host", "127.0.0.1:50000"), ("x-distill", token.as_str())];
    let change = app.raw("PUT", "/api/settings", &headers, "{\"learning_goal\":\"written after the move\"}").await;
    assert_eq!(change.status, 200, "{}", change.body);
    let backup = app.raw("POST", "/api/backup", &headers, "").await;
    assert_eq!(backup.status, 200, "the library is locked: {}", backup.body);
    assert_eq!(load_settings(app.state.pool().as_ref()).await["learning_goal"], "written after the move");
}

/// A copy folder that an app left when it was closed in the middle of a move is removed by the next move to the
/// same place. Only a real folder of the exact name the app makes is removed.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_folder_left_by_a_move_that_was_cut_is_removed_by_the_next_move() {
    let app = TestApp::start().await;
    let parent = app.folder.join("moved-sweep");
    let left = parent.join(".distill-copy-0123456789abcdef");
    std::fs::create_dir_all(left.join("jobs")).unwrap();
    std::fs::write(left.join("jobs").join("part.bin"), b"left").unwrap();
    let others = [".distill-copy-old", ".distill-copy-0123456789abcdeg", ".distill-copy-0123456789abcdef0", "distill-copy-0123456789abcdef"];
    for name in others {
        std::fs::create_dir_all(parent.join(name)).unwrap();
    }
    let file = parent.join(".distill-copy-fedcba9876543210");
    std::fs::write(&file, b"a file, not a folder").unwrap();
    let target = parent.join("library");
    let body = serde_json::to_string(&json!({"path": target.display().to_string()})).unwrap();
    let moved = app.raw("PUT", "/api/library/location", &[("Host", "127.0.0.1:50000"), ("x-distill", &app.state.token)], &body).await;
    assert_eq!(moved.status, 200, "{}", moved.body);
    assert!(!left.exists(), "the copy folder that was left is still there");
    for name in others {
        assert!(parent.join(name).is_dir(), "{name} is not the app's to remove");
    }
    assert!(file.is_file());
}
