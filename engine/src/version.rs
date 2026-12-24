//! The version of the app (change app-version). The window, the engine and the installer carry one release number;
//! the build mark says which code a copy was built from. Settings shows both, so a person can tell an upgrade from
//! the copy they had.

use serde_json::{json, Value};

/// The release number, from `engine/Cargo.toml`. `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` carry the
/// same number: a test below and `package.ps1` both refuse a difference.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The commit a package was built from. `package.ps1` gives it to the build; any other build is "dev".
pub const BUILD: &str = env!("DISTILL_BUILD");
/// The day of the package build (yyyy-mm-dd), or nothing for a build that `package.ps1` did not make.
pub const BUILT: &str = env!("DISTILL_BUILT");

/// The name the window gives its own release number in (`src-tauri/src/main.rs`).
const SHELL_VARIABLE: &str = "DISTILL_SHELL_VERSION";

/// What `GET /api/health` says about this copy. `shell` is the number of the window that started the engine, or
/// null when no window did (a browser, a test).
pub fn info(shell: Option<&str>) -> Value {
    json!({ "version": VERSION, "build": BUILD, "built": BUILT, "shell": shell })
}

/// A release number from outside is kept only when it reads as one: digits, letters, dots, `-` and `+`.
fn plain(text: &str) -> Option<&str> {
    let text = text.trim();
    let fits = !text.is_empty() && text.len() <= 40 && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte));
    fits.then_some(text)
}

/// The release number of the window that started this engine, when it gave one.
pub fn shell() -> Option<String> {
    std::env::var(SHELL_VARIABLE).ok().as_deref().and_then(plain).map(str::to_string)
}

/// The answer to `distill-engine --version`, which `package.ps1` asks the packaged engine for: the release number,
/// the build mark and the build day on one line, with a space between them.
fn line() -> String {
    [VERSION, BUILD, BUILT].iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

fn answer(mut args: impl Iterator<Item = String>) -> Option<String> {
    args.any(|arg| arg == "--version").then(line)
}

/// A one-shot: prints the version and ends, before a folder or a database is touched.
pub fn print_if_requested() {
    if let Some(line) = answer(std::env::args().skip(1)) {
        println!("{line}");
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>().into_iter()
    }

    /// The `version = "..."` line of the `[package]` table of a Cargo manifest.
    fn package_version(manifest: &str) -> Option<String> {
        let package = manifest.split("[package]").nth(1)?;
        let table = package.split("\n[").next()?;
        let line = table.lines().find(|line| line.trim_start().starts_with("version"))?;
        Some(line.split('"').nth(1)?.to_string())
    }

    #[test]
    fn the_window_the_engine_and_the_installer_carry_one_release_number() {
        let shell = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src-tauri");
        let manifest = std::fs::read_to_string(shell.join("Cargo.toml")).unwrap();
        assert_eq!(package_version(&manifest).as_deref(), Some(VERSION), "src-tauri/Cargo.toml, the window");
        // package.ps1 names the installer from this file.
        let config: Value = serde_json::from_str(&std::fs::read_to_string(shell.join("tauri.conf.json")).unwrap()).unwrap();
        assert_eq!(config["version"].as_str(), Some(VERSION), "src-tauri/tauri.conf.json, the installer");
    }

    #[test]
    fn the_release_number_is_three_numbers() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "{VERSION}");
        assert!(parts.iter().all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())), "{VERSION}");
    }

    #[test]
    fn the_version_switch_answers_with_one_line_that_starts_with_the_release_number() {
        assert_eq!(answer(args(&["--ui", "ui"])), None);
        let line = answer(args(&["--version", "--exit-on-stdin-close"])).expect("an answer");
        let mut parts = line.split(' ');
        assert_eq!(parts.next(), Some(VERSION), "{line}");
        // A build that package.ps1 did not make has the mark "dev" and no day.
        assert_eq!(parts.next(), Some(BUILD), "{line}");
        assert!(!line.contains('\n') && !line.ends_with(' '), "{line:?}");
    }

    #[test]
    fn the_health_answer_names_the_window_only_when_a_window_gave_its_number() {
        let alone = info(None);
        assert_eq!((alone["version"].as_str(), alone["build"].as_str(), alone["built"].as_str()), (Some(VERSION), Some(BUILD), Some(BUILT)));
        assert!(alone["shell"].is_null(), "{alone}");
        assert_eq!(info(Some("0.1.0"))["shell"], "0.1.0");
    }

    #[test]
    fn a_window_number_that_is_not_a_plain_number_is_dropped() {
        assert_eq!(plain(" 0.2.0 "), Some("0.2.0"));
        assert_eq!(plain("1.0.0-beta+7"), Some("1.0.0-beta+7"));
        for bad in ["", "   ", "0.2.0<script>", "0.2 0", &"9".repeat(41)] {
            assert_eq!(plain(bad), None, "{bad:?}");
        }
    }
}
