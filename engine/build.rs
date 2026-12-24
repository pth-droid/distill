//! Compiles the templates of the summary video in. The list comes from the selection map and the folder, so nobody
//! keeps it by hand. The build stops when a kind has no template file or a file has no kind (AC-V21).

use std::{env, fs, path::Path};

#[path = "src/video/kit_check.rs"]
mod kit_check;

const MAP: &str = "src/video/video_map.json";
const TEMPLATES: &str = "assets/video/templates";

/// The build mark and the build day of a package (change app-version). `package.ps1` sets both for its build; any
/// other build is "dev" with no day. Only letters, digits, dots, `-` and `+` are let in, because Settings shows them.
fn build_marks() {
    for (name, fallback) in [("DISTILL_BUILD", "dev"), ("DISTILL_BUILT", "")] {
        println!("cargo:rerun-if-env-changed={name}");
        let value = env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        let value = value.unwrap_or_else(|| fallback.to_string());
        let plain = value.len() <= 40 && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte));
        assert!(plain, "{name} is {value:?}: use letters, digits, dots, '-' and '+' only, 40 at most.");
        println!("cargo:rustc-env={name}={value}");
    }
}

fn main() {
    build_marks();
    for path in ["build.rs", "src/video/kit_check.rs", MAP, TEMPLATES] {
        println!("cargo:rerun-if-changed={path}");
    }
    let map = fs::read_to_string(MAP).unwrap_or_else(|error| panic!("{MAP}: {error}"));
    let map = serde_json::from_str(&map).unwrap_or_else(|error| panic!("{MAP}: {error}"));
    let mut files: Vec<String> = fs::read_dir(TEMPLATES)
        .unwrap_or_else(|error| panic!("{TEMPLATES}: {error}"))
        .map(|entry| entry.expect("a template file").file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let pairs = kit_check::pair(&map, &files)
        .unwrap_or_else(|fault| panic!("The map and the templates of the summary video do not match: {fault}."));

    let mut list = String::from("&[\n");
    for (kind, file) in pairs {
        let path = format!("/{TEMPLATES}/{file}");
        list.push_str(&format!("    ({kind:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {path:?}))),\n"));
    }
    list.push_str("]\n");
    let out = env::var("OUT_DIR").expect("OUT_DIR");
    fs::write(Path::new(&out).join("video_templates.rs"), list).expect("write the list of templates");
}
