//! Tools the engine starts must not share the engine's stdin (T5 regression check).
//!
//! With --exit-on-stdin-close the engine keeps a blocking read on its stdin pipe. On Windows a child that
//! inherits that same pipe as its stdin can block in its own start-up until the read ends, so yt-dlp (a Python
//! program) never answered and every YouTube job failed after the 90 s timeout. This check starts a release
//! engine the way the desktop shell does (stdin pipe held open, worker on), points DISTILL_YTDLP at a small
//! native stub (stdin-stub.exe, which makes the call that blocked Python) that prints an empty video
//! description, submits a YouTube job and measures how long the job stays in "retrieving". No network request
//! is made: the stub answers locally. PASS: the job leaves "retrieving" within the limit (20 s). FAIL: it is
//! still retrieving after that.
//!
//!   verify-child-stdin --engine <release distill-engine.exe> [--limit 20] [--ui <ui folder>] [--stub <stdin-stub.exe>]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use distill_verify::engine::{self, log_tail};
use distill_verify::http::Api;
use distill_verify::util::{absolute, default_ui_dir, remove_folder, require_files, sibling, wait_timeout, work_folder, Flags};
use distill_verify::Outcome;
use serde_json::{json, Value};

const VIDEO: &str = "https://www.youtube.com/watch?v=0qqW3vxOC-g";

fn main() {
    let passed = match run() {
        Ok(true) => {
            println!("RESULT: PASS");
            true
        }
        Ok(false) => {
            println!("RESULT: FAIL (a tool started by the engine waited on the engine's stdin)");
            false
        }
        Err(reason) => {
            println!("error: {reason}");
            println!("RESULT: FAIL (the check could not finish)");
            false
        }
    };
    std::process::exit(if passed { 0 } else { 1 });
}

fn run() -> Outcome<bool> {
    let flags = Flags::parse(std::env::args().skip(1), &["engine", "limit", "ui", "stub"], &[])?;
    let engine_path = absolute(&flags.required_path("engine")?)?;
    let limit: f64 = flags.number("limit", 20.0)?;
    let ui = absolute(&flags.value("ui").map(PathBuf::from).unwrap_or_else(default_ui_dir))?;
    let stub_source = match flags.value("stub") {
        Some(path) => PathBuf::from(path),
        None => sibling("stdin-stub.exe")?,
    };
    require_files(&[("--engine", &engine_path)], &ui)?;
    let work = work_folder("distill-child-stdin-")?;
    let result = check(&engine_path, &ui, &stub_source, &work, limit);
    remove_folder(&work);
    result
}

fn check(engine_path: &Path, ui: &Path, stub_source: &Path, work: &Path, limit: f64) -> Outcome<bool> {
    let stub = work.join("yt-dlp.exe");
    std::fs::copy(stub_source, &stub).map_err(|error| format!("cannot copy the stub: {error}"))?;
    let log = work.join("engine.log");
    let library = work.join("library");
    let config = work.join("config");
    let (mut engine, port) = engine::start(engine_path, ui, &log, |command| {
        command
            .env("DISTILL_DATA_DIR", &library)
            .env("DISTILL_CONFIG_DIR", &config)
            .env("DISTILL_WORKER", "1")
            .env("DISTILL_YTDLP", &stub);
    })?;
    let outcome = measure(port, limit);
    // Closing stdin is the clean stop the shell uses; a stuck engine is killed after 20 s.
    drop(engine.stdin.take());
    if !wait_timeout(&mut engine, Duration::from_secs(20)) {
        let _ = engine.kill();
        let _ = engine.wait();
    }
    let passed = outcome?;
    if !passed {
        println!("  engine log: {}", log_tail(&log, 5));
    }
    Ok(passed)
}

/// Submits the job and waits until it leaves "queued" and "retrieving", or the limit passes.
fn measure(port: u16, limit: f64) -> Outcome<bool> {
    let api = Api::connect(port)?;
    let settings = api.get("/api/settings")?;
    let preferences = settings.get("preferences").unwrap_or(&settings).clone();
    let created = api.post("/api/jobs", &json!({ "url": VIDEO, "preferences": preferences }))?;
    let id = created["job"]["id"].as_str().ok_or("the new job has no id")?.to_string();
    let start = Instant::now();
    let mut current = Value::Null;
    let mut state = "queued".to_string();
    while start.elapsed().as_secs_f64() < limit {
        let answer = api.get(&format!("/api/jobs/{id}"))?;
        current = answer.get("job").unwrap_or(&answer).clone();
        state = current["state"].as_str().unwrap_or("").to_string();
        if state != "queued" && state != "retrieving" {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let elapsed = start.elapsed().as_secs_f64();
    let code = current["error"]["code"].as_str();
    println!("job state after {elapsed:.1}s: {state} (error code: {})", code.unwrap_or("None"));
    // The stub must have run: a tool that cannot start also leaves "retrieving" at once.
    Ok(state != "queued" && state != "retrieving" && code != Some("missing_dependency"))
}
