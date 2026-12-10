//! AC-06: closing the desktop app while a job runs leaves no engine or tool process,
//! and the library opens cleanly with the job recoverable.
//!
//! Windows only. It starts the real release shell (distill.exe) with a test-fixtures engine, a temporary
//! library and config, and in-memory credentials. yt-dlp is a stub (lifecycle-stub.exe, built with this crate)
//! that starts an ffmpeg stub and then waits, so the job has a live child and grandchild. No network use.
//!
//! For each way of ending the app, (a) WM_CLOSE to the window, (b) TerminateProcess on the shell and (c) the
//! engine alone with its stdin closed, it checks that every process of this run's tree has ended (handles
//! are opened before the close, so a reused PID cannot pass as alive), that PRAGMA integrity_check is ok,
//! and, for the shell modes, that a restarted engine reclaims the job when its lease ends and starts its
//! tool again.
//!
//!   verify-lifecycle --shell <distill.exe> --engine <distill-engine.exe> [--mode close|kill|alone|all]
//!                    [--lease-wait 150] [--keep] [--ui <ui folder>] [--stub <lifecycle-stub.exe>]
//!
//! Exit code 0 means every check passed. Only processes this program started are stopped; the work folder is
//! removed at the end unless --keep is given.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use distill_verify::engine::{self, log_tail};
use distill_verify::http::Api;
use distill_verify::procs::{listening_port, post_close, tree, window_of, KillOnCloseJob, Started, Watched};
use distill_verify::util::{absolute, default_ui_dir, py_bool, remove_folder, require_files, sibling, wait_for, wait_timeout, work_folder, Flags};
use distill_verify::Outcome;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

const TOOLS: [&str; 5] = ["distill-engine.exe", "yt-dlp.exe", "ffmpeg.exe", "ffprobe.exe", "transcribe-cli.exe"];
const VIDEO: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

/// What every mode needs: the programs under test, the folders to use and the recovery wait.
struct Setup {
    shell: PathBuf,
    engine: PathBuf,
    ui: PathBuf,
    stubs: PathBuf,
    work: PathBuf,
    lease_wait: u64,
}

fn main() {
    let code = match run_all() {
        Ok(code) => code,
        Err(reason) => {
            eprintln!("error: {reason}");
            2
        }
    };
    std::process::exit(code);
}

fn run_all() -> Outcome<i32> {
    let flags = Flags::parse(
        std::env::args().skip(1),
        &["shell", "engine", "mode", "lease-wait", "ui", "stub"],
        &["keep"],
    )?;
    let mode = flags.value("mode").unwrap_or("all").to_string();
    if !["close", "kill", "alone", "all"].contains(&mode.as_str()) {
        return Err(format!("--mode must be close, kill, alone or all, not {mode}"));
    }
    let ui = absolute(&flags.value("ui").map(PathBuf::from).unwrap_or_else(default_ui_dir))?;
    let stub_source = match flags.value("stub") {
        Some(path) => PathBuf::from(path),
        None => sibling("lifecycle-stub.exe")?,
    };
    let shell = absolute(&flags.required_path("shell")?)?;
    let engine = absolute(&flags.required_path("engine")?)?;
    let lease_wait = flags.number("lease-wait", 150)?;
    require_files(&[("--shell", &shell), ("--engine", &engine)], &ui)?;
    let work = work_folder("distill-lifecycle-")?;
    println!("work folder {}", work.display());
    let results = build_stubs(&work, &stub_source).map(|stubs| {
        let setup = Setup { shell, engine, ui, stubs, work: work.clone(), lease_wait };
        let modes: Vec<&str> = if mode == "all" { vec!["close", "kill", "alone"] } else { vec![mode.as_str()] };
        modes.iter().map(|&name| (name, run_mode(&setup, name))).collect::<Vec<(&str, bool)>>()
    });
    if !flags.switch("keep") {
        remove_folder(&work);
    }
    let results = results?;
    let all_passed = results.iter().all(|(_, passed)| *passed);
    let listing: Vec<String> = results.iter().map(|(name, passed)| format!("'{name}': {}", py_bool(Some(*passed)))).collect();
    println!("OVERALL {} {{{}}}", if all_passed { "PASS" } else { "FAIL" }, listing.join(", "));
    Ok(if all_passed { 0 } else { 1 })
}

/// One mode. A step that fails outright (no window, no engine) is a FAIL with its reason, not a crash.
fn run_mode(setup: &Setup, mode: &str) -> bool {
    let outcome = if mode == "alone" { run_alone(setup) } else { run_shell(setup, mode) };
    outcome.unwrap_or_else(|reason| {
        println!("  RESULT {mode}: FAIL (error: {reason})");
        false
    })
}

/// The stubs are one native program copied under the names of the tools it stands for.
fn build_stubs(work: &Path, source: &Path) -> Outcome<PathBuf> {
    let stubs = work.join("stubs");
    std::fs::create_dir_all(&stubs).map_err(|error| error.to_string())?;
    for name in ["yt-dlp.exe", "ffmpeg.exe"] {
        std::fs::copy(source, stubs.join(name)).map_err(|error| format!("cannot copy the stub {}: {error}", source.display()))?;
    }
    Ok(stubs)
}

/// The environment of the shell or the engine: the temporary library and config, stub tools, in-memory
/// credentials. Settings of the person running the check that would change the run are removed.
fn apply_env(command: &mut Command, setup: &Setup, pids: &Path, library: &Path, worker: bool) {
    for name in ["DISTILL_WORKER", "DISTILL_TRANSCRIBE", "DISTILL_FFPROBE", "DISTILL_MODEL_DIR"] {
        command.env_remove(name);
    }
    // An engine built with test-fixtures refuses to start unless both folders exist (engine/src/test_guard.rs).
    // The check only reads the library after the app ended, so making the folders first changes nothing else.
    let _ = std::fs::create_dir_all(library);
    let _ = std::fs::create_dir_all(setup.work.join("config"));
    command
        .env("DISTILL_ENGINE", &setup.engine)
        .env("DISTILL_UI", &setup.ui)
        .env("DISTILL_DATA_DIR", library)
        .env("DISTILL_CONFIG_DIR", setup.work.join("config"))
        .env("DISTILL_TEST_FIXTURES", "1") // in-memory credentials, fixture AI, captions fail without network
        .env("DISTILL_YTDLP", setup.stubs.join("yt-dlp.exe"))
        .env("DISTILL_FFMPEG", setup.stubs.join("ffmpeg.exe"))
        .env("DISTILL_STUB_PIDS", pids)
        .env("DISTILL_STUB_CHILD_OF_YT_DLP", setup.stubs.join("ffmpeg.exe"));
    if worker {
        command.env("DISTILL_WORKER", "1");
    }
}

/// The job as the API shows it, with or without a `job` wrapper.
fn job_row(api: &Api, id: &str) -> Outcome<Value> {
    let answer = api.get(&format!("/api/jobs/{id}"))?;
    Ok(answer.get("job").cloned().unwrap_or(answer))
}

/// A JSON value as one short word for the progress lines; a missing value reads as None.
fn shown(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The process IDs the stubs of one tool name have recorded in `folder` (one file `<name>-<pid>.pid` each).
fn stub_pids(folder: &Path, name: &str) -> BTreeSet<u32> {
    let prefix = format!("{name}-");
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().to_string();
            let pid = file.strip_prefix(&prefix)?.strip_suffix(".pid")?;
            pid.parse().ok()
        })
        .collect()
}

/// A YouTube job: fixture captions fail, the owner approves audio, and the worker starts yt-dlp (the stub),
/// which starts ffmpeg (the stub).
fn start_job(api: &Api, pids: &Path) -> Outcome<String> {
    api.put("/api/credentials/soniox", &json!({ "key": "lifecycle-test-key" }))?;
    let created = api.post("/api/jobs", &json!({ "url": VIDEO }))?;
    let id = created["id"].as_str().or(created["job"]["id"].as_str()).ok_or("the new job has no id")?.to_string();
    let waiting = wait_for("job waits for audio approval", 60, || {
        let row = job_row(api, &id)?;
        Ok((row["state"] == "awaiting_approval").then_some(row))
    })?;
    println!("  job {id}: awaiting_approval, provider {}", shown(&waiting["approval"]["provider"]));
    let approval = json!({ "approved": true, "free_account_confirmed": true, "paid_usage_approved": true });
    api.post(&format!("/api/jobs/{id}/approve"), &approval)?;
    wait_for("yt-dlp and ffmpeg stubs run", 60, || {
        let both = !stub_pids(pids, "yt-dlp").is_empty() && !stub_pids(pids, "ffmpeg").is_empty();
        Ok(both.then_some(()))
    })?;
    let row = job_row(api, &id)?;
    println!("  job {id}: {}, attempts {}, stage {}", shown(&row["state"]), shown(&row["attempts"]), shown(&row["progress"]["stage"]));
    Ok(id)
}

/// What the check reads from library.sqlite3 after the app ended.
struct LibraryState {
    integrity_ok: bool,
    attempts: i64,
    wal_bytes: Option<u64>,
}

fn library_check(library: &Path, job_id: &str) -> Outcome<LibraryState> {
    let database = library.join("library.sqlite3");
    let wal_bytes = std::fs::metadata(library.join("library.sqlite3-wal")).ok().map(|meta| meta.len());
    let sql_error = |error: rusqlite::Error| format!("library: {error}");
    let connection = Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql_error)?;
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0)).map_err(sql_error)?;
    let (state, attempts, lease, approval): (String, i64, Option<f64>, Option<String>) = connection
        .query_row("SELECT state, attempts, lease_until, approval FROM jobs WHERE id=?1", [job_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(sql_error)?;
    let approved = serde_json::from_str::<Value>(approval.as_deref().unwrap_or("{}")).unwrap_or(Value::Null)["approved"].as_bool();
    let wal_text = wal_bytes.map_or("None".to_string(), |size| size.to_string());
    let lease_text = if lease.is_some_and(|until| until != 0.0) { "set" } else { "none" };
    println!(
        "  library: integrity_check={integrity}, wal bytes before open={wal_text}, job state={state}, attempts={attempts}, lease_until={lease_text}, approved={}",
        py_bool(approved)
    );
    Ok(LibraryState { integrity_ok: integrity == "ok", attempts, wal_bytes })
}

/// Restarts the engine with its worker, as the shell would, and waits for the interrupted job to be claimed
/// again when its 90-second lease ends. The engine is in a Job Object of its own that ends every process in
/// it, so no stub outlives this step.
fn recover(setup: &Setup, pids: &Path, library: &Path, job_id: &str, attempts_before: i64) -> Outcome<()> {
    let before = stub_pids(pids, "yt-dlp");
    let job = KillOnCloseJob::new()?;
    let log = setup.work.join("engine-recover.log");
    let (child, port) = engine::start(&setup.engine, &setup.ui, &log, |command| apply_env(command, setup, pids, library, true))?;
    let mut engine = Started::new(child);
    let outcome = reclaim(&mut engine, &job, port, pids, job_id, attempts_before, &before, setup.lease_wait);
    drop(engine.child.stdin.take());
    if !wait_timeout(&mut engine.child, Duration::from_secs(10)) {
        let _ = engine.child.kill();
    }
    drop(job); // ends the stubs the engine left behind
    std::thread::sleep(Duration::from_secs(1));
    for process in engine.watched.iter().filter(|process| process.alive()) {
        println!("  recovery cleanup: {} {} still running; stopping it", process.exe, process.pid);
        process.stop();
    }
    outcome.map_err(|reason| format!("{reason} (engine log: {})", log_tail(&log, 5)))
}

#[allow(clippy::too_many_arguments)]
fn reclaim(engine: &mut Started, job: &KillOnCloseJob, port: u16, pids: &Path, job_id: &str, attempts_before: i64, before: &BTreeSet<u32>, wait: u64) -> Outcome<()> {
    job.assign(&engine.child)?;
    let api = Api::connect(port)?;
    api.put("/api/credentials/soniox", &json!({ "key": "lifecycle-test-key" }))?; // memory only, lost at exit
    let started = Instant::now();
    let row = wait_for("the restarted worker reclaims the job", wait, || {
        let row = job_row(&api, job_id)?;
        let claimed = row["attempts"].as_i64().unwrap_or(0) > attempts_before;
        let running = matches!(row["state"].as_str(), Some("retrieving") | Some("transcribing"));
        Ok((claimed && running).then_some(row))
    })?;
    let again = wait_for("the reclaimed job starts yt-dlp again", 30, || {
        let new: Vec<u32> = stub_pids(pids, "yt-dlp").difference(before).copied().collect();
        Ok((!new.is_empty()).then_some(new))
    })?;
    println!(
        "  recovered after {:.0}s: state={}, attempts={}, new yt-dlp pid(s)={again:?}",
        started.elapsed().as_secs_f64(),
        shown(&row["state"]),
        shown(&row["attempts"])
    );
    engine.watch_tree();
    Ok(())
}

/// Closing the window or killing the shell, with the real shell running a job.
fn run_shell(setup: &Setup, mode: &str) -> Outcome<bool> {
    let closing = mode == "close";
    println!("[{mode}] {}", if closing { "WM_CLOSE to the window" } else { "TerminateProcess on the shell" });
    let library = setup.work.join(format!("library-{mode}"));
    let pids = setup.work.join(format!("pids-{mode}"));
    std::fs::create_dir_all(&pids).map_err(|error| error.to_string())?;
    let mut command = Command::new(&setup.shell);
    apply_env(&mut command, setup, &pids, &library, false);
    command.current_dir(&setup.work).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let child = command.spawn().map_err(|error| format!("cannot start {}: {error}", setup.shell.display()))?;
    let mut shell = Started::new(child);
    let shell_pid = shell.child.id();

    let window = wait_for("the Distill window opens", 30, || Ok(window_of(shell_pid)))?;
    let engine_pid = wait_for("the engine starts", 15, || {
        Ok(tree(shell_pid).into_iter().find(|(_, exe)| exe == "distill-engine.exe").map(|(pid, _)| pid))
    })?;
    let api = Api::connect(listening_port(engine_pid, 20)?)?;
    let job_id = start_job(&api, &pids)?;
    std::thread::sleep(Duration::from_secs(1));
    let ours = shell.watch_tree();
    let shell_handle = Watched::open(shell_pid, "distill.exe");
    report_live(&ours, &shell);
    let has = |name: &str| ours.values().any(|exe| exe == name);
    if !(has("yt-dlp.exe") && has("ffmpeg.exe")) {
        return Err("the job's yt-dlp and ffmpeg are not in the shell's process tree".into());
    }

    if closing {
        post_close(window);
    } else {
        shell.child.kill().map_err(|error| format!("cannot kill the shell: {error}"))?; // TerminateProcess: no cleanup code in the shell runs
    }
    if !wait_timeout(&mut shell.child, Duration::from_secs(30)) {
        return Err("the shell did not exit within 30 s".into());
    }
    let survivors = shell.survivors_after(10);
    let code = shell.child.try_wait().ok().flatten().and_then(|status| status.code());
    println!(
        "  shell exit code {}; shell alive={}; survivors={}",
        code.map_or("None".to_string(), |code| code.to_string()),
        py_bool(Some(shell_handle.alive())),
        list_or_none(&survivors)
    );
    drop(shell_handle);

    let library_state = library_check(&library, &job_id)?;
    // Brief risk 20.5: a normal close lets the engine close its database, so the write-ahead log is folded
    // into library.sqlite3 (a copy of that file alone is current).
    let checkpointed = closing.then(|| library_state.wal_bytes.unwrap_or(0) == 0);
    let recovered = if setup.lease_wait > 0 { Some(recover_or_report(setup, &pids, &library, &job_id, library_state.attempts)) } else { None };
    let tool_survivors: Vec<&String> = survivors.iter().filter(|name| TOOLS.contains(&name.split(':').next().unwrap_or(""))).collect();
    let passed = survivors.is_empty() && library_state.integrity_ok && recovered != Some(false) && checkpointed != Some(false);
    println!(
        "  RESULT {mode}: {} (no {} child left: {}; all descendants ended: {}; integrity ok: {}; checkpointed on close: {}; job recovered: {})",
        if passed { "PASS" } else { "FAIL" },
        TOOLS.join("/"),
        py_bool(Some(tool_survivors.is_empty())),
        py_bool(Some(survivors.is_empty())),
        py_bool(Some(library_state.integrity_ok)),
        py_bool(checkpointed),
        py_bool(recovered)
    );
    Ok(passed)
}

/// The recovery step as a yes or no, with the reason printed when it fails.
fn recover_or_report(setup: &Setup, pids: &Path, library: &Path, job_id: &str, attempts: i64) -> bool {
    match recover(setup, pids, library, job_id, attempts) {
        Ok(()) => true,
        Err(reason) => {
            println!("  recovery failed: {reason}");
            false
        }
    }
}

fn report_live(ours: &std::collections::BTreeMap<u32, String>, shell: &Started) {
    let mut named: Vec<String> = ours.iter().filter(|(_, exe)| TOOLS.contains(&exe.as_str())).map(|(pid, exe)| format!("{exe}:{pid}")).collect();
    named.sort();
    println!("  live before close: {named:?} (+{} webview/other descendants)", ours.len() - named.len());
    let unreadable = shell.watched.iter().filter(|process| !process.is_watched()).count();
    if unreadable > 0 {
        println!("  note: {unreadable} descendant(s) could not be opened, so their end is not watched");
    }
}

fn list_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        format!("{items:?}")
    }
}

/// Brief risk 20.4: an engine outside the shell's Job Object (the shell failed before attaching it, or the
/// engine runs on its own). When its stdin closes it exits; its tools must end with it.
fn run_alone(setup: &Setup) -> Outcome<bool> {
    println!("[alone] engine without the shell's Job Object; its stdin is closed");
    let library = setup.work.join("library-alone");
    let pids = setup.work.join("pids-alone");
    std::fs::create_dir_all(&pids).map_err(|error| error.to_string())?;
    let log = setup.work.join("engine-alone.log");
    let (child, port) = engine::start(&setup.engine, &setup.ui, &log, |command| apply_env(command, setup, &pids, &library, true))?;
    let mut engine = Started::new(child);
    let api = Api::connect(port)?;
    let job_id = start_job(&api, &pids)?;
    std::thread::sleep(Duration::from_secs(1));
    let ours = engine.watch_tree();
    let mut live: Vec<String> = ours.iter().map(|(pid, exe)| format!("{exe}:{pid}")).collect();
    live.sort();
    println!("  live before close: {live:?}");

    drop(engine.child.stdin.take());
    let exited = wait_timeout(&mut engine.child, Duration::from_secs(10));
    if !exited {
        println!("  the engine did not exit within 10 s after its stdin closed");
    }
    let survivors = engine.survivors_after(10);
    let code = engine.child.try_wait().ok().flatten().and_then(|status| status.code());
    println!("  engine exit code {}; survivors={}", code.map_or("None".to_string(), |code| code.to_string()), list_or_none(&survivors));
    let clean = library_check(&library, &job_id).map(|state| state.integrity_ok).unwrap_or_else(|reason| {
        println!("  {reason}");
        false
    });
    let passed = exited && survivors.is_empty() && clean;
    println!(
        "  RESULT alone: {} (tools ended with the engine: {}; integrity ok: {})",
        if passed { "PASS" } else { "FAIL" },
        py_bool(Some(survivors.is_empty())),
        py_bool(Some(clean))
    );
    Ok(passed)
}
