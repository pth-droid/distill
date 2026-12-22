//! The local speech engine: which copy of `transcribe-cli` runs, and the downloads that replace it.

/// The version of the speech engine that ships with this Distill (`tools/transcribe/build.ps1` builds it).
/// `package.ps1` refuses to package another version.
pub const BUILT_IN_VERSION: &str = "0.6.0";

/// The answer to `distill-engine --speech-version`, which `package.ps1` asks for.
fn version_answer(mut args: impl Iterator<Item = String>) -> Option<&'static str> {
    args.any(|arg| arg == "--speech-version").then_some(BUILT_IN_VERSION)
}

/// A one-shot: prints the version and ends, before a folder or a database is touched.
pub fn print_version_if_requested() {
    if let Some(version) = version_answer(std::env::args().skip(1)) {
        println!("{version}");
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_switch_answers_with_the_built_in_version() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>().into_iter();
        assert_eq!(version_answer(args(&["--speech-version", "--exit-on-stdin-close"])), Some(BUILT_IN_VERSION));
        assert_eq!(version_answer(args(&["--ui", "web"])), None);
    }
}
