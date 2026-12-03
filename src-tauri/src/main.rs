#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use tauri::webview::DownloadEvent;
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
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
    PathBuf::from("distill/web")
}

/// The engine runs its job worker in the desktop app; without it a submitted
/// job stays queued.
fn engine_command(engine: &Path, ui: &Path) -> Command {
    #[cfg(windows)]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut command = Command::new(engine);
    command
        .arg("--ui")
        .arg(ui)
        .arg("--exit-on-stdin-close")
        .env("DISTILL_WORKER", "1")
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
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Distill")
                .inner_size(1440.0, 920.0)
                .on_download(on_download)
                .build()?;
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
        assert_eq!(args, ["--ui", "ui", "--exit-on-stdin-close"]);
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

    #[test]
    fn a_message_reaches_the_page_as_one_safe_string() {
        assert_eq!(js_string(r#"C:\a "b"</script>"#), r#""C:\\a \"b\"\u003c/script\u003e""#);
        assert_eq!(js_string("line\nnext"), r#""line\nnext""#);
    }
}
