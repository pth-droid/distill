//! A test build never opens a real library (change `small-fixes`, item D).
//!
//! An engine built with the `test-fixtures` feature that is started without `DISTILL_DATA_DIR` falls back to the
//! owner's library (`data_dir` and `app_config_dir` in `main.rs`), and without `DISTILL_CONFIG_DIR` it reads the
//! owner's config folder. That happened once by mistake. A binary with the feature therefore refuses to start,
//! before any folder or database is opened or created, unless both variables name existing folders. It also
//! needs `DISTILL_TEST_FIXTURES=1`: without that switch the test hooks stay off and the engine would use the real
//! credential store (Windows Credential Manager).
//!
//! The check is `refusal`, a pure function of the three values and of a folder test. `enforce` applies it to the
//! process; `main` calls it first, and only in a build with the feature. A release build holds no call of it,
//! so its behaviour is unchanged.

use std::ffi::OsStr;
use std::path::Path;

pub const DATA: &str = "DISTILL_DATA_DIR";
pub const CONFIG: &str = "DISTILL_CONFIG_DIR";
/// The switch of the test hooks (`test_hooks::SWITCH`); the hooks act only when it is exactly `1`.
pub const SWITCH: &str = "DISTILL_TEST_FIXTURES";

/// The message to print when the build must not start, or `None` when the switch is `1` and both folders are
/// given and exist. A variable that is not set, or is set to nothing, counts as missing. `is_folder` says whether
/// a path is an existing folder (a file is not).
pub fn refusal(
    switch: Option<&OsStr>,
    data: Option<&OsStr>,
    config: Option<&OsStr>,
    is_folder: impl Fn(&Path) -> bool,
) -> Option<String> {
    let mut problems = Vec::new();
    if switch != Some(OsStr::new("1")) {
        problems.push(format!("  {SWITCH} is not 1."));
    }
    for (name, value) in [(DATA, data), (CONFIG, config)] {
        match value.filter(|value| !value.is_empty()) {
            None => problems.push(format!("  {name} is not set.")),
            Some(value) if !is_folder(Path::new(value)) => {
                problems.push(format!("  {name} is not an existing folder: {}", Path::new(value).display()));
            }
            Some(_) => {}
        }
    }
    if problems.is_empty() {
        return None;
    }
    Some(format!(
        "distill-engine: refusing to start. This build has the test-fixtures feature, so it must never run on a real library.\n{}\n\
         Set {SWITCH}=1, make two temporary folders, set {DATA} and {CONFIG} to them, and start it again.",
        problems.join("\n")
    ))
}

/// Ends the process with exit code 2 and the message on stderr when the build must not start.
#[cfg(feature = "test-fixtures")]
pub fn enforce() {
    let switch = std::env::var_os(SWITCH);
    let data = std::env::var_os(DATA);
    let config = std::env::var_os(CONFIG);
    if let Some(message) = refusal(switch.as_deref(), data.as_deref(), config.as_deref(), |path| path.is_dir()) {
        eprintln!("{message}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::PathBuf;

    fn os(text: &str) -> OsString {
        OsString::from(text)
    }

    /// Every path counts as a folder, or none does.
    fn all(answer: bool) -> impl Fn(&Path) -> bool {
        move |_| answer
    }

    /// The switch the test hooks need, as the process sees it.
    fn on() -> Option<OsString> {
        Some(os("1"))
    }

    #[test]
    fn the_switch_and_both_folders_given_and_existing_is_the_only_way_to_start() {
        assert_eq!(refusal(on().as_deref(), Some(&os("D:\\a")), Some(&os("D:\\b")), all(true)), None);
    }

    #[test]
    fn a_missing_variable_is_named_and_the_other_is_not() {
        let data_only = refusal(on().as_deref(), Some(&os("D:\\a")), None, all(true)).unwrap();
        assert!(data_only.contains("DISTILL_CONFIG_DIR is not set"), "{data_only}");
        assert!(!data_only.contains("DISTILL_DATA_DIR is not") && !data_only.contains("DISTILL_TEST_FIXTURES is not"), "{data_only}");
        let config_only = refusal(on().as_deref(), None, Some(&os("D:\\b")), all(true)).unwrap();
        assert!(config_only.contains("DISTILL_DATA_DIR is not set"), "{config_only}");
        assert!(!config_only.contains("DISTILL_CONFIG_DIR is not") && !config_only.contains("DISTILL_TEST_FIXTURES is not"), "{config_only}");
        let neither = refusal(on().as_deref(), None, None, all(true)).unwrap();
        assert!(neither.contains("DISTILL_DATA_DIR is not set") && neither.contains("DISTILL_CONFIG_DIR is not set"), "{neither}");
        assert!(neither.contains("refusing to start"), "{neither}");
    }

    #[test]
    fn a_variable_set_to_nothing_is_missing() {
        let message = refusal(on().as_deref(), Some(&os("")), Some(&os("D:\\b")), all(true)).unwrap();
        assert!(message.contains("DISTILL_DATA_DIR is not set"), "{message}");
    }

    #[test]
    fn a_path_that_is_not_an_existing_folder_is_refused_with_its_name() {
        let message = refusal(on().as_deref(), Some(&os("D:\\gone")), Some(&os("D:\\b")), |path| path != Path::new("D:\\gone")).unwrap();
        assert!(message.contains("DISTILL_DATA_DIR is not an existing folder: D:\\gone"), "{message}");
        assert!(!message.contains("DISTILL_CONFIG_DIR is not"), "{message}");
        let both = refusal(on().as_deref(), Some(&os("x")), Some(&os("y")), all(false)).unwrap();
        assert!(both.contains("DISTILL_DATA_DIR is not an existing folder: x") && both.contains("DISTILL_CONFIG_DIR is not an existing folder: y"), "{both}");
    }

    /// Only the exact value `1` turns the test hooks on (`test_hooks::enabled`), so only it lets a test build start.
    #[test]
    fn without_the_switch_the_build_is_refused_even_with_both_folders() {
        for switch in [None, Some(os("")), Some(os("0")), Some(os("true")), Some(os("1 ")), Some(os("11"))] {
            let message = refusal(switch.as_deref(), Some(&os("D:\\a")), Some(&os("D:\\b")), all(true))
                .unwrap_or_else(|| panic!("{switch:?} was accepted"));
            assert!(message.contains("DISTILL_TEST_FIXTURES is not 1"), "{switch:?}: {message}");
            assert!(!message.contains("DISTILL_DATA_DIR is not") && !message.contains("DISTILL_CONFIG_DIR is not"), "{message}");
        }
        // The switch and the folders are named together when all three are wrong.
        let all_three = refusal(None, None, None, all(true)).unwrap();
        assert!(all_three.contains("DISTILL_TEST_FIXTURES is not 1") && all_three.contains("DISTILL_DATA_DIR is not set"), "{all_three}");
        // The guard and the hooks agree on what the switch is (the hooks exist only in a build with the feature).
        #[cfg(feature = "test-fixtures")]
        assert_eq!(SWITCH, crate::test_hooks::SWITCH);
    }

    /// The folder test the process uses (`is_dir`): a real folder passes, a file and a missing path do not.
    #[test]
    fn the_real_folder_test_accepts_a_folder_only() {
        let root: PathBuf = std::env::temp_dir().join(format!("distill-guard-{}", crate::random_hex(6)));
        std::fs::create_dir_all(root.join("library")).unwrap();
        std::fs::write(root.join("file"), b"x").unwrap();
        let is_folder = |path: &Path| path.is_dir();
        let (library, file, missing) = (root.join("library"), root.join("file"), root.join("nothing"));
        let switch = on();
        assert_eq!(refusal(switch.as_deref(), Some(library.as_os_str()), Some(library.as_os_str()), is_folder), None);
        assert!(refusal(switch.as_deref(), Some(file.as_os_str()), Some(library.as_os_str()), is_folder).is_some());
        assert!(refusal(switch.as_deref(), Some(library.as_os_str()), Some(missing.as_os_str()), is_folder).is_some());
        assert!(!missing.exists(), "checking never makes a folder");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
