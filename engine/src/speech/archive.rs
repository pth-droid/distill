//! The author's package is a gzip'd tar file with one top folder. This reader is strict on purpose (change
//! speech-engine-updates, D4): plain files with expected names only, and no path can leave the target folder.

use std::io::Read;
use std::path::Path;

/// The one top folder of the Windows package.
pub const TOP: &str = "transcribe-native-windows-x86_64-cpu-vulkan";
/// The graphics card module. It never goes into a folder that processor runs use (AC-11).
pub const VULKAN: &str = "ggml-vulkan.dll";
/// What a package must hold to be used. `ggml-cpu-x64.dll` is the module that runs on every processor.
pub const REQUIRED: [&str; 6] = ["transcribe.dll", "ggml.dll", "ggml-base.dll", "ggml-cpu-x64.dll", VULKAN, "contract.json"];

const BLOCK: usize = 512;
/// Limits far above the real package (about 57 MB unpacked, the largest file 43 MB).
const MAX_FILE: u64 = 200 * 1024 * 1024;
const MAX_TOTAL: u64 = 400 * 1024 * 1024;

fn damaged() -> String {
    "The package is damaged.".into()
}

/// The path below the top folder, when it is one that the package may hold.
fn below_top(path: &str, directory: bool) -> Option<&str> {
    let path = if directory { path.strip_suffix('/').unwrap_or(path) } else { path };
    let parts: Vec<&str> = path.split('/').collect();
    // Windows drops a trailing dot or space, so such a part is another name for a different file.
    let plain = |part: &&str| {
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && part.chars().all(|character| character.is_ascii_alphanumeric() || "._- ".contains(character))
    };
    if parts.first() != Some(&TOP) || !parts.iter().all(plain) {
        return None;
    }
    let below = path.get(TOP.len() + 1..).unwrap_or("");
    let module = below
        .strip_prefix("ggml-cpu-")
        .and_then(|rest| rest.strip_suffix(".dll"))
        .is_some_and(|name| !name.is_empty() && name.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'));
    let wanted = if directory {
        below.is_empty() || below == "licenses" || below.starts_with("licenses/")
    } else {
        below.starts_with("licenses/") || module || ["transcribe.dll", "ggml.dll", "ggml-base.dll", VULKAN, "contract.json"].contains(&below)
    };
    wanted.then_some(below)
}

fn text(field: &[u8]) -> Result<&str, String> {
    let end = field.iter().position(|byte| *byte == 0).unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).map_err(|_| damaged())
}

fn octal(field: &[u8]) -> Result<u64, String> {
    u64::from_str_radix(text(field)?.trim(), 8).map_err(|_| damaged())
}

/// Unpacks into `into`, which must be a new, empty folder. Returns the paths of the files below the top folder.
/// On an error the caller removes the folder: it can hold part of the package.
pub fn unpack(package: impl Read, into: &Path) -> Result<Vec<String>, String> {
    let mut tar = flate2::read::GzDecoder::new(package);
    let mut written: Vec<String> = Vec::new();
    let mut total = 0u64;
    loop {
        let mut header = [0u8; BLOCK];
        tar.read_exact(&mut header).map_err(|_| damaged())?;
        if header.iter().all(|byte| *byte == 0) {
            break;
        }
        let sum: u64 = header.iter().enumerate().map(|(at, byte)| u64::from(if (148..156).contains(&at) { b' ' } else { *byte })).sum();
        if octal(&header[148..156])? != sum || &header[257..262] != b"ustar" {
            return Err(damaged());
        }
        let (prefix, name) = (text(&header[345..500])?, text(&header[..100])?);
        let path = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
        let size = octal(&header[124..136])?;
        let directory = match header[156] {
            b'0' | 0 => false,
            b'5' if size == 0 => true,
            _ => return Err(format!("The package holds an entry that is not a plain file: {path}")),
        };
        let Some(below) = below_top(&path, directory) else {
            return Err(format!("The package holds an unexpected file: {path}"));
        };
        if directory {
            continue;
        }
        total = total.saturating_add(size);
        if size > MAX_FILE || total > MAX_TOTAL || written.iter().any(|name| name.eq_ignore_ascii_case(below)) {
            return Err(format!("The package holds an unexpected file: {path}"));
        }
        let target = into.join(below);
        let disk = |_| "The package could not be saved. Check the free space on the disk.".to_string();
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).map_err(disk)?;
        }
        let mut file = std::fs::File::options().write(true).create_new(true).open(&target).map_err(disk)?;
        if std::io::copy(&mut (&mut tar).take(size), &mut file).map_err(|_| damaged())? != size {
            return Err(damaged());
        }
        let padding = (BLOCK as u64 - size % BLOCK as u64) % BLOCK as u64;
        if std::io::copy(&mut (&mut tar).take(padding), &mut std::io::sink()).map_err(|_| damaged())? != padding {
            return Err(damaged());
        }
        written.push(below.to_string());
    }
    // The gzip check at the end of the file: a cut download does not pass as a whole package.
    std::io::copy(&mut tar.take(MAX_TOTAL), &mut std::io::sink()).map_err(|_| damaged())?;
    if let Some(missing) = REQUIRED.iter().find(|name| !written.iter().any(|written| written == *name)) {
        return Err(format!("The package has no {missing}."));
    }
    Ok(written)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// One tar entry: path, type flag and content.
    pub(crate) fn tar_gz(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, kind, data) in entries {
            let mut header = [0u8; 512];
            header[..name.len()].copy_from_slice(name.as_bytes());
            header[100..108].copy_from_slice(b"0000644\0");
            header[108..116].copy_from_slice(b"0000000\0");
            header[116..124].copy_from_slice(b"0000000\0");
            header[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
            header[136..148].copy_from_slice(b"00000000000\0");
            header[156] = *kind;
            header[257..265].copy_from_slice(b"ustar\x0000");
            header[148..156].copy_from_slice(b"        ");
            let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
            header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            tar.extend_from_slice(&header);
            tar.extend_from_slice(data);
            tar.resize(tar.len() + (512 - data.len() % 512) % 512, 0);
        }
        tar.resize(tar.len() + 1024, 0);
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gzip.write_all(&tar).unwrap();
        gzip.finish().unwrap()
    }

    /// The layout of the author's package. `library` is the content of transcribe.dll, which the test stub reads.
    pub(crate) fn package(version: &str, library: &str) -> Vec<u8> {
        let contract = format!("{{\"version\": \"{version}\", \"header_hash\": \"x\", \"backends\": [\"vulkan\", \"cpu\"]}}");
        let name = |file: &str| format!("{TOP}/{file}");
        let files: Vec<(String, Vec<u8>)> = vec![
            (name("contract.json"), contract.into_bytes()),
            (name("ggml-base.dll"), b"base".to_vec()),
            (name("ggml-cpu-haswell.dll"), b"haswell".to_vec()),
            (name("ggml-cpu-x64.dll"), b"x64".to_vec()),
            (name("ggml-vulkan.dll"), vec![7u8; 1500]),
            (name("ggml.dll"), b"ggml".to_vec()),
            (name("licenses/LICENSE"), b"MIT".to_vec()),
            (name("licenses/src/third_party/miniz/LICENSE"), b"miniz".to_vec()),
            (name("transcribe.dll"), library.as_bytes().to_vec()),
        ];
        let entries: Vec<(&str, u8, &[u8])> = files.iter().map(|(name, data)| (name.as_str(), b'0', data.as_slice())).collect();
        tar_gz(&entries)
    }

    fn folder(label: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("distill-tar-{label}-{}", crate::random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The package entries without one of them, or with one more.
    fn changed(drop: &str, add: Option<(&str, u8, &[u8])>) -> Vec<u8> {
        let mut entries: Vec<(String, u8, Vec<u8>)> = REQUIRED
            .iter()
            .filter(|name| **name != drop)
            .map(|name| (format!("{TOP}/{name}"), b'0', name.as_bytes().to_vec()))
            .collect();
        if let Some((name, kind, data)) = add {
            entries.push((name.to_string(), kind, data.to_vec()));
        }
        let borrowed: Vec<(&str, u8, &[u8])> = entries.iter().map(|(name, kind, data)| (name.as_str(), *kind, data.as_slice())).collect();
        tar_gz(&borrowed)
    }

    #[test]
    fn unpacks_the_files_of_the_package_and_nothing_outside_the_folder() {
        let into = folder("ok");
        let mut names = unpack(package("0.7.0", "cpu").as_slice(), &into).unwrap();
        names.sort();
        assert_eq!(
            names,
            [
                "contract.json",
                "ggml-base.dll",
                "ggml-cpu-haswell.dll",
                "ggml-cpu-x64.dll",
                "ggml-vulkan.dll",
                "ggml.dll",
                "licenses/LICENSE",
                "licenses/src/third_party/miniz/LICENSE",
                "transcribe.dll",
            ]
        );
        assert_eq!(std::fs::read(into.join("transcribe.dll")).unwrap(), b"cpu");
        assert_eq!(std::fs::read(into.join("ggml-vulkan.dll")).unwrap(), vec![7u8; 1500]);
        assert_eq!(std::fs::read(into.join("licenses/src/third_party/miniz/LICENSE")).unwrap(), b"miniz");
        std::fs::remove_dir_all(&into).unwrap();
    }

    #[test]
    fn a_directory_entry_of_the_package_is_accepted() {
        let into = folder("dirs");
        let package = changed("", Some((&format!("{TOP}/licenses/"), b'5', b"")));
        assert_eq!(unpack(package.as_slice(), &into).unwrap().len(), REQUIRED.len());
        std::fs::remove_dir_all(&into).unwrap();
    }

    #[test]
    fn refuses_a_missing_file_and_an_unexpected_entry() {
        let top = |name: &str| format!("{TOP}/{name}");
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("missing library", changed("transcribe.dll", None)),
            ("missing contract", changed("contract.json", None)),
            ("missing baseline module", changed("ggml-cpu-x64.dll", None)),
            ("missing card module", changed("ggml-vulkan.dll", None)),
            ("program", changed("", Some((&top("evil.exe"), b'0', b"x")))),
            ("other library", changed("", Some((&top("ggml-blas.dll"), b'0', b"x")))),
            ("odd module name", changed("", Some((&top("ggml-cpu-a.b.dll"), b'0', b"x")))),
            ("climbs out", changed("", Some((&top("../out.dll"), b'0', b"x")))),
            ("climbs out below licences", changed("", Some((&top("licenses/../../out"), b'0', b"x")))),
            ("backslash", changed("", Some((&top("licenses\\out"), b'0', b"x")))),
            ("drive", changed("", Some((&top("licenses/c:out"), b'0', b"x")))),
            ("absolute", changed("", Some(("/out.dll", b'0', b"x")))),
            ("other top folder", changed("", Some(("elsewhere/transcribe.dll", b'0', b"x")))),
            ("outside the top folder", changed("", Some(("transcribe.dll", b'0', b"x")))),
            ("twice", changed("", Some((&top("transcribe.dll"), b'0', b"x")))),
            ("twice in other letter case", changed("", Some((&top("Transcribe.dll"), b'0', b"x")))),
            ("symbolic link", changed("", Some((&top("licenses/link"), b'2', b"")))),
            ("hard link", changed("", Some((&top("licenses/hard"), b'1', b"")))),
            ("long name header", changed("", Some(("././@LongLink", b'L', b"x")))),
        ];
        for (label, package) in cases {
            let into = folder("bad");
            assert!(unpack(package.as_slice(), &into).is_err(), "{label} was accepted");
            assert!(!into.parent().unwrap().join("out.dll").exists(), "{label} left the folder");
            std::fs::remove_dir_all(&into).unwrap();
        }
    }

    #[test]
    fn refuses_a_damaged_archive() {
        let whole = package("0.7.0", "cpu");
        let mut tar = Vec::new();
        flate2::read::GzDecoder::new(whole.as_slice()).read_to_end(&mut tar).unwrap();
        let gzip = |data: &[u8]| {
            let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gzip.write_all(data).unwrap();
            gzip.finish().unwrap()
        };
        let mut flipped = tar.clone();
        flipped[0] ^= 1;
        for (label, data) in [
            ("not gzip", b"hello".to_vec()),
            ("cut gzip", whole[..whole.len() / 2].to_vec()),
            ("header checksum", gzip(&flipped)),
            ("cut tar", gzip(&tar[..tar.len() / 2])),
            ("no end mark", gzip(&tar[..tar.len() - 1024])),
            ("empty", gzip(&[0u8; 1024])),
        ] {
            let into = folder("cut");
            assert!(unpack(data.as_slice(), &into).is_err(), "{label} was accepted");
            std::fs::remove_dir_all(&into).unwrap();
        }
    }

    /// Manual: reads the author's real package. `DISTILL_SPEECH_PACKAGE` names the downloaded .tar.gz file.
    /// `cargo test reads_the_real_package -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_the_real_package() {
        let file = std::fs::File::open(std::env::var("DISTILL_SPEECH_PACKAGE").unwrap()).unwrap();
        let into = folder("real");
        let mut names = unpack(std::io::BufReader::new(file), &into).unwrap();
        names.sort();
        for name in &names {
            println!("{:>10}  {name}", std::fs::metadata(into.join(name)).unwrap().len());
        }
        std::fs::remove_dir_all(&into).unwrap();
    }
}
