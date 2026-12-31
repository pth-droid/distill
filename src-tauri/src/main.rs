#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use tauri::webview::DownloadEvent;
use tauri::{DragDropEvent, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
#[cfg(windows)]
mod job;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

struct RunningEngine {
    child: Child,
    #[cfg(windows)]
    _job: job::ProcessJob,
}
struct Engine(std::sync::Mutex<Option<RunningEngine>>);

fn engine_path() -> PathBuf {
    if let Ok(path) = std::env::var("DISTILL_ENGINE") {
        return PathBuf::from(path);
    }
    if let Ok(exe) = std::env::current_exe() {
        let beside = exe.with_file_name("distill-engine.exe");
        if beside.is_file() {
            return beside;
        }
    }
    PathBuf::from("engine/target/release/distill-engine.exe")
}

fn ui_dir() -> PathBuf {
    if let Ok(path) = std::env::var("DISTILL_UI") {
        return PathBuf::from(path);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let beside = parent.join("ui");
            if beside.join("index.html").is_file() {
                return beside;
            }
        }
    }
    PathBuf::from("ui")
}

/// The port the app asks for. The page's address includes it, and the window keeps the theme, the shortcuts and the
/// notes choice by address, so a new port at each start lost them. The engine takes another one when this is held.
const ENGINE_PORT: &str = "47821";

/// The engine runs its job worker in the desktop app; without it a submitted
/// job stays queued. The window also gives its release number, so that Settings can say when the window and the
/// engine come from different releases (change app-version).
fn engine_command(engine: &Path, ui: &Path) -> Command {
    #[cfg(windows)]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut command = Command::new(engine);
    command
        .arg("--ui")
        .arg(ui)
        .arg("--exit-on-stdin-close")
        .args(["--port", ENGINE_PORT])
        .env("DISTILL_WORKER", "1")
        .env("DISTILL_SHELL_VERSION", env!("CARGO_PKG_VERSION"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// The wanted path, or the same name with " (1)", " (2)"... added, so a download never replaces an older file.
fn free_path(wanted: &Path) -> PathBuf {
    if !wanted.exists() {
        return wanted.to_path_buf();
    }
    let folder = wanted.parent().unwrap_or(Path::new(""));
    let stem = wanted.file_stem().unwrap_or_default().to_string_lossy();
    let extension = wanted.extension().map(|value| format!(".{}", value.to_string_lossy())).unwrap_or_default();
    (1..)
        .map(|number| folder.join(format!("{stem} ({number}){extension}")))
        .find(|candidate| !candidate.exists())
        .expect("an unused name")
}

/// Text as a JavaScript string literal that cannot close a script or break out of the string.
fn js_string(text: &str) -> String {
    let mut literal = String::from("\"");
    for character in text.chars() {
        match character {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '<' => literal.push_str("\\u003c"),
            '>' => literal.push_str("\\u003e"),
            '\u{2028}' => literal.push_str("\\u2028"),
            '\u{2029}' => literal.push_str("\\u2029"),
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

/// A random 128-bit id for a dropped file, as 32 lower-case hex digits (Windows' system random generator), or
/// `None` when the generator fails.
fn random_id() -> Option<String> {
    let mut bytes = [0u8; 16];
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
        if BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0 {
            return None;
        }
    }
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn tell_page(message: &str) -> String {
    format!("typeof distillDrop==='function'&&distillDrop({message})")
}

/// What the shell does for one drag-and-drop event of the window (change local-sources, spec 4a points 1 and 7):
/// the line for the engine's private pipe, if any, and the script that tells the page. The page gets the id of a
/// dropped file, never its path. Two or more files get one pipe line and one id each, all in one write, and the page
/// is told `{"type":"drop","ids":[...]}`; if one of them cannot be sent, none is. Pure, so it is tested without a
/// window. `new_id` gives the random id of a dropped file.
fn drop_actions(event: &DragDropEvent, mut new_id: impl FnMut() -> Option<String>) -> (Option<String>, Option<String>) {
    match event {
        DragDropEvent::Enter { paths, .. } => (None, Some(tell_page(&format!(r#"{{"type":"over","count":{}}}"#, paths.len())))),
        DragDropEvent::Leave => (None, Some(tell_page(r#"{"type":"leave"}"#))),
        DragDropEvent::Drop { paths, .. } if paths.len() == 1 => {
            // One pipe line per file: a path that is not text, or holds a line break, cannot be sent.
            match paths[0].to_str().filter(|text| !text.contains(['\n', '\r'])) {
                // Without a random id nothing is sent: an all-zero id could reuse an earlier handle (N-01).
                Some(text) => match new_id() {
                    Some(id) => (Some(format!("LOCAL-FILE {id} {text}\n")), Some(tell_page(&format!(r#"{{"type":"drop","id":{}}}"#, js_string(&id))))),
                    None => (None, Some(tell_page(r#"{"type":"drop","error":"engine"}"#))),
                },
                None => (None, Some(tell_page(r#"{"type":"drop","error":"unreadable"}"#))),
            }
        }
        DragDropEvent::Drop { paths, .. } if paths.is_empty() => (None, Some(tell_page(r#"{"type":"leave"}"#))),
        DragDropEvent::Drop { paths, .. } => {
            let mut lines = String::new();
            let mut ids = Vec::new();
            for path in paths {
                let Some(text) = path.to_str().filter(|text| !text.contains(['\n', '\r'])) else {
                    return (None, Some(tell_page(r#"{"type":"drop","error":"unreadable"}"#)));
                };
                let Some(id) = new_id() else {
                    return (None, Some(tell_page(r#"{"type":"drop","error":"engine"}"#)));
                };
                lines.push_str(&format!("LOCAL-FILE {id} {text}\n"));
                ids.push(js_string(&id));
            }
            (Some(lines), Some(tell_page(&format!(r#"{{"type":"drop","ids":[{}]}}"#, ids.join(",")))))
        }
        _ => (None, None),
    }
}

/// Writes one line to the engine's private pipe (its standard input) and flushes it.
fn send_to_engine(app: &tauri::AppHandle, line: &str) -> bool {
    use std::io::Write;
    let Some(state) = app.try_state::<Engine>() else { return false };
    let Ok(mut slot) = state.0.lock() else { return false };
    let Some(stdin) = slot.as_mut().and_then(|engine| engine.child.stdin.as_mut()) else { return false };
    stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush()).is_ok()
}

/// WebView2 alone keeps a download in its own small panel, which an app window does not show, and holds an
/// .html file there for a "keep" check, so an export seemed to do nothing. The shell saves every download to
/// the Downloads folder itself, tells the page where the file went and shows the file in File Explorer.
fn on_download<R: tauri::Runtime>(webview: tauri::Webview<R>, event: DownloadEvent<'_>) -> bool {
    match event {
        DownloadEvent::Requested { destination, .. } => {
            let name = destination.file_name().map(PathBuf::from).unwrap_or_else(|| "distill-download".into());
            let folder = webview.path().download_dir().ok().or_else(|| destination.parent().map(Path::to_path_buf));
            if let Some(folder) = folder {
                *destination = free_path(&folder.join(name));
            }
        }
        DownloadEvent::Finished { path, success, .. } => {
            let message = match (success, path) {
                (true, Some(path)) => {
                    #[cfg(windows)]
                    let _ = Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
                    format!("Saved to {}", path.display())
                }
                (true, None) => "Saved to your Downloads folder.".to_string(),
                (false, _) => "The download did not finish. Try again.".to_string(),
            };
            let _ = webview.eval(format!("typeof notice==='function'&&notice({},{})", js_string(&message), !success));
        }
        _ => {}
    }
    true
}

fn spawn_engine() -> Result<(RunningEngine, u16), String> {
    let mut command = engine_command(&engine_path(), &ui_dir());
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    #[cfg(windows)]
    let job = match job::ProcessJob::attach(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Cannot protect engine process: {error}"));
        }
    };
    let stdout = child.stdout.take().ok_or("engine has no stdout")?;

    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(port) = line.strip_prefix("READY ") {
                let _ = sender.send(port.trim().parse::<u16>());
                return;
            }
        }
    });
    match receiver.recv_timeout(Duration::from_secs(15)) {
        Ok(Ok(port)) => Ok((
            RunningEngine {
                child,
                #[cfg(windows)]
                _job: job,
            },
            port,
        )),
        result => {
            let _ = child.kill();
            let _ = child.wait();
            match result {
                Ok(Err(_)) => Err("engine sent an invalid port".into()),
                _ => Err("engine did not become ready within 15 seconds".into()),
            }
        }
    }
}

fn main() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let (engine, port) = spawn_engine()?;
            app.manage(Engine(std::sync::Mutex::new(Some(engine))));
            let url = format!("http://127.0.0.1:{port}")
                .parse()
                .map_err(|error| format!("bad url: {error}"))?;
            // The page uses the engine's picker and the drop path only in this window (change local-sources).
            // The Paste button reads the clipboard. When the engine has to take another port, WebView2 sees a new
            // site and would ask again; the window allows the read itself. Only the clipboard read is
            // allowed, and the sandboxed frames (reader, previews) have no right to it.
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .enable_clipboard_access()
                .title("Distill")
                .inner_size(1440.0, 920.0)
                .on_download(on_download)
                .initialization_script("window.distillDesktop=true;")
                .build()?;
            // Tauri's own drop handling stays on: it gives the path of a dropped file. The path goes to the engine
            // through the private pipe; the page is told only that a drag is over the window, left it, or dropped
            // the file with this id.
            let handle = app.handle().clone();
            let target = window.clone();
            window.on_window_event(move |event| {
                if let WindowEvent::DragDrop(drop) = event {
                    let (line, script) = drop_actions(drop, random_id);
                    let sent = line.as_deref().map(|line| send_to_engine(&handle, line));
                    let script = match sent {
                        Some(false) => Some(tell_page(r#"{"type":"drop","error":"engine"}"#)),
                        _ => script,
                    };
                    if let Some(script) = script {
                        let _ = target.eval(script);
                    }
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build Distill");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<Engine>() {
                if let Ok(mut slot) = state.0.lock() {
                    if let Some(mut engine) = slot.take() {
                        let child = &mut engine.child;
                        // Closing stdin asks the engine to stop; bound the wait.
                        drop(child.stdin.take());
                        let deadline = std::time::Instant::now() + Duration::from_secs(3);
                        while std::time::Instant::now() < deadline {
                            if matches!(child.try_wait(), Ok(Some(_))) {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_the_engine_with_its_worker_on() {
        let command = engine_command(&PathBuf::from("engine.exe"), &PathBuf::from("ui"));
        let worker = command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new("DISTILL_WORKER"))
            .and_then(|(_, value)| value);
        assert_eq!(worker, Some(std::ffi::OsStr::new("1")));
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["--ui", "ui", "--exit-on-stdin-close", "--port", "47821"]);
    }

    /// Change app-version: Settings compares this number with the engine's own and says when the two parts of the
    /// app come from different releases.
    #[test]
    fn tells_the_engine_the_release_number_of_the_window() {
        let command = engine_command(&PathBuf::from("engine.exe"), &PathBuf::from("ui"));
        let number = command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new("DISTILL_SHELL_VERSION"))
            .and_then(|(_, value)| value);
        assert_eq!(number, Some(std::ffi::OsStr::new(env!("CARGO_PKG_VERSION"))));
    }

    #[test]
    fn a_download_never_replaces_an_older_file() {
        let folder = std::env::temp_dir().join(format!("distill-free-path-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let wanted = folder.join("learning-page.html");
        assert_eq!(free_path(&wanted), wanted);
        std::fs::write(&wanted, "old").unwrap();
        assert_eq!(free_path(&wanted), folder.join("learning-page (1).html"));
        std::fs::write(folder.join("learning-page (1).html"), "old").unwrap();
        assert_eq!(free_path(&wanted), folder.join("learning-page (2).html"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn path(text: &str) -> PathBuf {
        PathBuf::from(text)
    }

    /// The pipe line is the one the engine reads (engine/src/local_files.rs, parse_line); the page gets the id
    /// only, never the path.
    #[test]
    fn one_dropped_file_goes_to_the_engine_by_its_pipe_and_the_page_gets_its_id() {
        let id = "0123456789abcdef0123456789abcdef";
        let drop = DragDropEvent::Drop { paths: vec![path(r"C:\Videos\My talk.mkv")], position: Default::default() };
        let (line, script) = drop_actions(&drop, || Some(id.to_string()));
        assert_eq!(line.as_deref(), Some("LOCAL-FILE 0123456789abcdef0123456789abcdef C:\\Videos\\My talk.mkv\n"));
        let script = script.unwrap();
        assert_eq!(script, format!("typeof distillDrop==='function'&&distillDrop({{\"type\":\"drop\",\"id\":\"{id}\"}})"));
        assert!(!script.contains("Videos"), "no path reaches the page");
    }

    #[test]
    fn several_files_each_get_an_id_and_drag_over_and_leave_reach_the_page() {
        let two = DragDropEvent::Drop { paths: vec![path(r"C:\a.mkv"), path(r"C:\b.mkv")], position: Default::default() };
        let mut ids = ["0123456789abcdef0123456789abcdef", "fedcba9876543210fedcba9876543210"].into_iter();
        let (line, script) = drop_actions(&two, || ids.next().map(String::from));
        assert_eq!(line.as_deref(), Some("LOCAL-FILE 0123456789abcdef0123456789abcdef C:\\a.mkv\nLOCAL-FILE fedcba9876543210fedcba9876543210 C:\\b.mkv\n"));
        assert_eq!(script.as_deref(), Some(r#"typeof distillDrop==='function'&&distillDrop({"type":"drop","ids":["0123456789abcdef0123456789abcdef","fedcba9876543210fedcba9876543210"]})"#));
        // One path that cannot be a pipe line stops the whole drop: nothing is sent.
        let mixed = DragDropEvent::Drop { paths: vec![path(r"C:\a.mkv"), path("C:\\new\nline.mkv")], position: Default::default() };
        let (line, script) = drop_actions(&mixed, || Some("0123456789abcdef0123456789abcdef".into()));
        assert_eq!(line, None);
        assert_eq!(script.as_deref(), Some(r#"typeof distillDrop==='function'&&distillDrop({"type":"drop","error":"unreadable"})"#));
        let enter = DragDropEvent::Enter { paths: vec![path(r"C:\a.mkv")], position: Default::default() };
        assert_eq!(drop_actions(&enter, || None), (None, Some(r#"typeof distillDrop==='function'&&distillDrop({"type":"over","count":1})"#.to_string())));
        assert_eq!(drop_actions(&DragDropEvent::Leave, || None), (None, Some(r#"typeof distillDrop==='function'&&distillDrop({"type":"leave"})"#.to_string())));
        assert_eq!(drop_actions(&DragDropEvent::Over { position: Default::default() }, || None), (None, None));
        // A path that cannot be one pipe line is not sent; the page is told the drop failed.
        let broken = DragDropEvent::Drop { paths: vec![path("C:\\new\nline.mkv")], position: Default::default() };
        let (line, script) = drop_actions(&broken, || Some("0123456789abcdef0123456789abcdef".into()));
        assert_eq!(line, None);
        assert_eq!(script.as_deref(), Some(r#"typeof distillDrop==='function'&&distillDrop({"type":"drop","error":"unreadable"})"#));
    }

    /// N-01: without a random id nothing is sent to the engine (an all-zero id could reuse an earlier handle); the
    /// page is told the drop failed.
    #[test]
    fn without_a_random_id_nothing_is_sent_and_the_page_is_told() {
        let drop = DragDropEvent::Drop { paths: vec![path(r"C:\Videos\talk.mkv")], position: Default::default() };
        let (line, script) = drop_actions(&drop, || None);
        assert_eq!(line, None);
        assert_eq!(script.as_deref(), Some(r#"typeof distillDrop==='function'&&distillDrop({"type":"drop","error":"engine"})"#));
    }

    #[test]
    fn a_dropped_file_id_is_128_random_bits() {
        let (first, second) = (random_id().unwrap(), random_id().unwrap());
        assert_eq!(first.len(), 32);
        assert!(first.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)), "{first}");
        assert_ne!(first, second);
    }

    #[test]
    fn a_message_reaches_the_page_as_one_safe_string() {
        assert_eq!(js_string(r#"C:\a "b"</script>"#), r#""C:\\a \"b\"\u003c/script\u003e""#);
        assert_eq!(js_string("line\nnext"), r#""line\nnext""#);
    }
}
