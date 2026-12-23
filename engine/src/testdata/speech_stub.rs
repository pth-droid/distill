// Test stand-in for transcribe-cli (change speech-engine-updates). The speech tests compile it with rustc.
// What it does is named by words in the `transcribe.dll` beside it, so a test package decides how its engine behaves:
// nocpu, broken, fail, garbled, unsupported, slow, card, two-cards, builtin-graphics, card-fails, card-garbled.
use std::io::Write;

const SPEECH: &str = "And so, my fellow Americans, ask not what your country can do for you; ask what you can do for your country.";

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let folder = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let mode = std::fs::read_to_string(folder.join("transcribe.dll")).unwrap_or_default();
    let has = |word: &str| mode.split_whitespace().any(|have| have == word);
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("calls.log")).unwrap();
    writeln!(log, "{}", arguments.join(" ")).unwrap();
    if has("broken") {
        std::process::exit(3);
    }
    let value = |name: &str| arguments.iter().position(|have| have == name).map(|at| arguments[at + 1].clone());
    if arguments.iter().any(|have| have == "--list-devices") {
        println!("compute device(s):");
        let mut index = 0;
        let mut device = |name: &str, id: &str, kind: &str, class: &str| {
            println!("  [{index}] {name}\n      name={id}  kind={kind}  type={class}  id=(none)  uuid=(none)");
            println!("      memory: 8.00 GiB total, 4.00 GiB free");
            index += 1;
        };
        if has("builtin-graphics") || has("two-cards") {
            device("AMD Radeon(TM) Graphics", "Vulkan0", "vulkan", "igpu");
        }
        if has("card") || has("two-cards") {
            device("NVIDIA GeForce RTX", "Vulkan1", "vulkan", "gpu");
        }
        if !has("nocpu") {
            device("Test Processor", "CPU", "cpu", "cpu");
        }
        return;
    }
    let card = value("--backend").as_deref() == Some("vulkan");
    if has("fail") || (card && has("card-fails")) {
        eprintln!("stub: out of memory");
        std::process::exit(1);
    }
    if has("slow") {
        std::thread::sleep(std::time::Duration::from_secs(20));
    }
    let list = std::fs::read_to_string(value("--batch").expect("--batch")).unwrap();
    let text = if has("garbled") || (card && has("card-garbled")) { "Something else entirely." } else { SPEECH };
    println!("{{\"type\":\"batch_header\",\"load_ms\":1.0}}");
    for file in list.lines() {
        let file = file.replace('\\', "\\\\").replace('"', "\\\"");
        if has("unsupported") {
            println!("{{\"file\":\"{file}\",\"text\":\"\",\"error\":\"unsupported language\"}}");
        } else {
            println!("{{\"file\":\"{file}\",\"text\":\"{text}\"}}");
        }
    }
    if has("unsupported") {
        std::process::exit(1);
    }
}
