// Stand-in for yt-dlp, ffmpeg or transcribe-cli in verify-lifecycle (tests_app/verify).
// It answers a version check at once. Otherwise it records its PID, starts the
// child named in DISTILL_STUB_CHILD_OF_<NAME> (yt-dlp starts ffmpeg the same way),
// and waits ten minutes, so a job has a live child process. No network use.
use std::{env, fs, path::PathBuf, process::Command, thread, time::Duration};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-version") {
        println!("2099.01.01");
        return;
    }
    let exe = env::current_exe().expect("own path");
    let name = exe.file_stem().expect("own name").to_string_lossy().to_string();
    if let Ok(folder) = env::var("DISTILL_STUB_PIDS") {
        let record = PathBuf::from(folder).join(format!("{name}-{}.pid", std::process::id()));
        let _ = fs::write(record, args.join(" "));
    }
    let key = format!("DISTILL_STUB_CHILD_OF_{}", name.to_uppercase().replace('-', "_"));
    if let Ok(child) = env::var(key) {
        let _ = Command::new(child).arg("-stub-grandchild").spawn();
    }
    thread::sleep(Duration::from_secs(600));
}
