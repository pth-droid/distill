#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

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
}
