//! Change app-version: the engine says which copy it is, through the real router. Settings reads this answer.

use super::local_sources::Http;
use super::*;

/// One test, in steps: it is the only one that sets the variable of the window's number, so no other test sees it.
#[tokio::test(flavor = "multi_thread")]
async fn health_says_which_copy_this_is_and_which_window_started_it() {
    let library = library().await;
    let http = Http::start(&library);

    std::env::remove_var("DISTILL_SHELL_VERSION");
    let (status, health) = http.send("GET", "/api/health", &[], b"").await;
    assert_eq!(status, 200, "{health}");
    // What the answer had before stays: the installer check and the browser tests wait for it.
    assert_eq!(health["status"], "ok", "{health}");
    let app = &health["app"];
    assert_eq!(app["version"], env!("CARGO_PKG_VERSION"), "{health}");
    assert_eq!(app["build"], crate::version::BUILD, "{health}");
    assert_eq!(app["built"], crate::version::BUILT, "{health}");
    assert!(app["shell"].is_null(), "no window started this engine: {health}");

    // The window gives its own number when it starts the engine (src-tauri/src/main.rs).
    std::env::set_var("DISTILL_SHELL_VERSION", "0.1.0");
    let (_, health) = http.send("GET", "/api/health", &[], b"").await;
    assert_eq!(health["app"]["shell"], "0.1.0", "{health}");

    // Settings shows this text, so anything that is not a plain number is dropped.
    std::env::set_var("DISTILL_SHELL_VERSION", "<b>0.1.0</b>");
    let (_, health) = http.send("GET", "/api/health", &[], b"").await;
    assert!(health["app"]["shell"].is_null(), "{health}");
    std::env::remove_var("DISTILL_SHELL_VERSION");
}
