//! Starts the engine the way the desktop shell does: no window, stdin and stdout pipes held by this check,
//! `--exit-on-stdin-close`, and the port read from the `READY <port>` line.

use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::Outcome;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Starts the engine. `configure` sets its environment. The engine's own error output goes to `log`, so a tool
/// it starts can never hold a pipe of this program open. Returns the running engine and its port; on a failure
/// the engine is stopped.
pub fn start(engine: &Path, ui: &Path, log: &Path, configure: impl FnOnce(&mut Command)) -> Outcome<(Child, u16)> {
    let log_file = std::fs::File::create(log).map_err(|error| format!("cannot create {}: {error}", log.display()))?;
    let mut command = Command::new(engine);
    command
        .arg("--ui")
        .arg(ui)
        .arg("--exit-on-stdin-close")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log_file))
        .creation_flags(CREATE_NO_WINDOW);
    configure(&mut command);
    let mut child = command.spawn().map_err(|error| format!("cannot start {}: {error}", engine.display()))?;
    let stdout = child.stdout.take().ok_or("the engine has no stdout pipe")?;
    match read_ready(stdout, 30) {
        Ok(port) => Ok((child, port)),
        Err(reason) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(reason)
        }
    }
}

/// Reads the READY line without waiting for ever. The pipe is then read to its end by a helper thread: the
/// engine must never find its stdout closed, and a full pipe must never block it.
fn read_ready(stdout: ChildStdout, seconds: u64) -> Outcome<u16> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut lines = BufReader::new(stdout);
        let mut first = String::new();
        let _ = lines.read_line(&mut first);
        let _ = send.send(first);
        let mut rest = String::new();
        while lines.read_line(&mut rest).map(|count| count > 0).unwrap_or(false) {
            rest.clear();
        }
    });
    let line = receive
        .recv_timeout(Duration::from_secs(seconds))
        .map_err(|_| format!("the engine printed no READY line within {seconds} s"))?;
    line.trim()
        .strip_prefix("READY ")
        .and_then(|port| port.trim().parse().ok())
        .ok_or_else(|| format!("expected a READY line, got: {:?}", line.trim()))
}

/// The tail of a log file, for the reason line of a failed check.
pub fn log_tail(log: &Path, lines: usize) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join(" | ")
}
