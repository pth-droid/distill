use std::{io::Write, time::Duration};
fn main() {
    std::fs::write(std::env::var("DISTILL_FAKE_PID").unwrap(), std::process::id().to_string()).unwrap();
    if std::env::var("DISTILL_FAKE_TIMEOUT").is_err() {
        println!("READY invalid");
        std::io::stdout().flush().unwrap();
    }
    std::thread::sleep(Duration::from_secs(30));
}
