//! What Distill asks the `transcribe-cli` program: its devices, and the text of the built-in test clip.

use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;

use super::{Kind, Speech};

/// Where the engine runs. Every run names it (AC-11): the program would otherwise choose by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Cpu,
    /// The graphics card with this number in `--list-devices`.
    Card(u32),
}

impl Device {
    pub fn args(self) -> Vec<String> {
        match self {
            Self::Cpu => vec!["--backend".into(), "cpu".into()],
            Self::Card(index) => vec!["--backend".into(), "vulkan".into(), "--device".into(), index.to_string()],
        }
    }
}

/// One line of `--list-devices`.
struct Found {
    index: u32,
    kind: String,
    class: String,
}

/// Reads `--list-devices`: a `[number] name` line, then a line with `kind=` and `type=`.
fn read_devices(text: &str) -> Vec<Found> {
    let mut found = Vec::new();
    let mut index = None;
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix('[') {
            index = rest.split_once(']').and_then(|(number, _)| number.parse().ok());
        } else if line.starts_with("name=") {
            let value = |name: &str| line.split_whitespace().find_map(|part| part.strip_prefix(name)).unwrap_or_default().to_string();
            if let Some(index) = index.take() {
                found.push(Found { index, kind: value("kind="), class: value("type=") });
            }
        }
    }
    found
}

/// The number of the first dedicated card (AC-10). Built-in graphics does not count: it is slower than the processor.
fn card_of(found: &[Found]) -> Result<u32, String> {
    let vulkan = || found.iter().filter(|device| device.kind == "vulkan");
    match vulkan().find(|device| device.class == "gpu") {
        Some(device) => Ok(device.index),
        None if vulkan().next().is_some() => Err("only the built-in graphics of the processor were found.".into()),
        None => Err("no dedicated graphics card was found.".into()),
    }
}

/// Runs the engine program without a window, for at most `limit`.
async fn run_program(program: &Path, args: &[OsString], limit: Duration) -> Result<std::process::Output, String> {
    let mut command = tokio::process::Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // No console window.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    match tokio::time::timeout(limit, command.output()).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(_)) => Err("it did not start.".into()),
        Err(_) => Err("it did not answer in time.".into()),
    }
}

async fn devices(program: &Path) -> Result<Vec<Found>, String> {
    let output = run_program(program, &["--list-devices".into(), "-q".into()], Duration::from_secs(120)).await?;
    if !output.status.success() {
        return Err("it did not start.".into());
    }
    Ok(read_devices(&String::from_utf8_lossy(&output.stdout)))
}

/// The number of the dedicated card, read for this run: numbers move when devices change (AC-11).
pub(super) async fn card_number(program: &Path) -> Result<u32, String> {
    card_of(&devices(program).await?)
}

/// The built-in clip: the first words of President Kennedy's inaugural speech (public domain), 11 seconds.
const CLIP: &[u8] = include_bytes!("../../assets/speech-check/jfk.wav");
/// Parts of the clip that any good transcription holds, whatever its punctuation and capitals.
const CLIP_PHRASES: [&str; 3] = ["fellow americans", "ask not what your country can do for you", "what you can do for your country"];

pub(super) fn says_the_clip(text: &str) -> bool {
    let lower = text.to_lowercase();
    let heard = lower.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    CLIP_PHRASES.iter().all(|phrase| heard.contains(phrase))
}

/// What the engine writes for the built-in clip.
async fn hear(program: &Path, model: &Path, device: Device) -> Result<String, String> {
    let folder = std::env::temp_dir().join(format!("distill-speech-check-{}", crate::random_hex(8)));
    let (clip, list) = (folder.join("clip.wav"), folder.join("batch.txt"));
    let written = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&clip, CLIP))
        .and_then(|()| std::fs::write(&list, format!("{}\n", clip.to_string_lossy())));
    let mut args: Vec<OsString> = vec!["-m".into(), model.into(), "--batch".into(), (&list).into(), "--batch-jsonl".into(), "-q".into()];
    args.extend(device.args().into_iter().map(Into::into));
    let output = match written {
        Ok(()) => run_program(program, &args, Duration::from_secs(600)).await,
        Err(_) => Err("the test clip could not be saved.".into()),
    };
    let _ = std::fs::remove_dir_all(&folder);
    let output = output?;
    if !output.status.success() {
        return Err("it failed on the test clip.".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|line| line.get("text").and_then(Value::as_str).map(str::to_string))
        .collect::<Vec<_>>()
        .join(" "))
}

impl Speech {
    /// The engine starts and lists the device and, with the speech model here, writes the test clip on it
    /// (AC-03, AC-10). The error completes the sentence "the engine did not work: ...".
    pub(super) async fn check(&self, program: &Path, kind: Kind) -> Result<(), String> {
        let found = devices(program).await?;
        let device = match kind {
            Kind::Cpu if found.iter().any(|device| device.kind == "cpu") => Device::Cpu,
            Kind::Cpu => return Err("it lists no processor to run on.".into()),
            Kind::Gpu => Device::Card(card_of(&found)?),
        };
        let Some(model) = &self.model else {
            return Ok(());
        };
        let heard = hear(program, model, device).await?;
        if !says_the_clip(&heard) {
            return Err("it did not write the test clip correctly.".into());
        }
        Ok(())
    }
}
