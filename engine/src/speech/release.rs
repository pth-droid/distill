//! The author's releases on GitHub: which package a release holds, and the download of it (change
//! speech-engine-updates, AC-02 and D7).

use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use sha2::Digest;
use tokio::io::AsyncWriteExt;

use super::Version;

/// One downloadable Windows package, as the release data names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// Far above the real package (18 MB).
const MAX_DOWNLOAD: u64 = 200 * 1024 * 1024;

/// Reads GitHub's data for one release. `downloads` is what every download address must start with.
pub fn read(body: &Value, downloads: &str) -> Result<Release, String> {
    let text = |value: &Value, name: &str| value.get(name).and_then(Value::as_str).unwrap_or_default().to_string();
    let unusable = |what: &str| format!("The newest release of the speech engine cannot be used: {what}.");
    let tag = text(body, "tag_name");
    let version = Version::parse(&tag).ok_or_else(|| unusable("it has no plain version number"))?;
    if ["draft", "prerelease"].iter().any(|name| body.get(name).and_then(Value::as_bool) == Some(true)) {
        return Err(unusable("it is not a final release"));
    }
    let name = format!("{}-{version}-windows-x86_64-cpu-vulkan.tar.gz", "transcribe-native");
    let asset = body
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| assets.iter().find(|asset| text(asset, "name") == name))
        .ok_or_else(|| unusable("it has no Windows package"))?;
    let size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
    if size == 0 || size > MAX_DOWNLOAD {
        return Err(unusable("the size of the package is not usable"));
    }
    let sha256 = text(asset, "digest")
        .strip_prefix("sha256:")
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| unusable("GitHub gives no SHA-256 to check the download against"))?;
    let url = text(asset, "browser_download_url");
    if !url.starts_with(downloads) {
        return Err(unusable("the download address is not the author's"));
    }
    Ok(Release { version, url, size, sha256 })
}

const ATTEMPTS: u32 = 3;
const PAUSE: Duration = if cfg!(test) { Duration::from_millis(10) } else { Duration::from_secs(3) };

/// Downloads the package into the file `into` and checks its size and SHA-256 against the release data (AC-02).
/// A connection can drop part way: the download starts again, a few times.
pub async fn download(release: &Release, into: &Path, say: &(dyn Fn(String) + Send + Sync)) -> Result<(), String> {
    let mut attempt = 1;
    loop {
        match download_once(release, into, say).await {
            Err(error) if attempt < ATTEMPTS => {
                attempt += 1;
                say(format!("{error} Trying again ({attempt} of {ATTEMPTS})"));
                tokio::time::sleep(PAUSE).await;
            }
            result => return result,
        }
    }
}

async fn download_once(release: &Release, into: &Path, say: &(dyn Fn(String) + Send + Sync)) -> Result<(), String> {
    let network = || "The speech engine could not be downloaded. Check the internet connection and try again.".to_string();
    let disk = |_| "The speech engine could not be saved. Check the free space on the disk.".to_string();
    let wrong = || "The download of the speech engine failed its integrity check, so it was not installed.".to_string();
    let mut response = crate::http_client()
        .get(&release.url)
        .header("User-Agent", "distill")
        .timeout(Duration::from_secs(1800))
        .send()
        .await
        .map_err(|_| network())?;
    if !response.status().is_success() {
        return Err(network());
    }
    let mut file = tokio::fs::File::create(into).await.map_err(disk)?;
    let mut hasher = sha2::Sha256::new();
    let (mut written, mut reported) = (0u64, 0u64);
    while let Some(chunk) = response.chunk().await.map_err(|_| network())? {
        written += chunk.len() as u64;
        if written > release.size {
            return Err(wrong());
        }
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(disk)?;
        if written - reported >= release.size / 10 {
            reported = written;
            say(format!("Downloading speech engine {}: {}%", release.version, (written * 100 / release.size).min(99)));
        }
    }
    file.flush().await.map_err(disk)?;
    if written != release.size || format!("{:x}", hasher.finalize()) != release.sha256 {
        return Err(wrong());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BASE: &str = "https://github.com/handy-computer/transcribe.cpp/releases/download/";

    fn body() -> Value {
        json!({
            "tag_name": "v0.7.1",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": "transcribe-native-0.7.1-macos-arm64-metal.tar.gz", "size": 5, "digest": format!("sha256:{}", "b".repeat(64)), "browser_download_url": format!("{BASE}v0.7.1/mac.tar.gz")},
                {"name": "transcribe-native-0.7.1-windows-x86_64-cpu-vulkan.tar.gz", "size": 18_044_508u64, "digest": format!("sha256:{}", "A".repeat(64)), "browser_download_url": format!("{BASE}v0.7.1/win.tar.gz")},
            ],
        })
    }

    #[test]
    fn finds_the_windows_package_with_its_size_and_hash() {
        let release = read(&body(), BASE).unwrap();
        assert_eq!(release, Release {
            version: Version::parse("0.7.1").unwrap(),
            url: format!("{BASE}v0.7.1/win.tar.gz"),
            size: 18_044_508,
            sha256: "a".repeat(64),
        });
    }

    #[test]
    fn refuses_release_data_that_cannot_be_checked() {
        let windows = 1usize;
        let cases: Vec<(&str, Box<dyn Fn(&mut Value)>)> = vec![
            ("no digest", Box::new(move |body| body["assets"][windows]["digest"] = Value::Null)),
            ("other digest kind", Box::new(move |body| body["assets"][windows]["digest"] = json!(format!("sha1:{}", "a".repeat(40))))),
            ("short digest", Box::new(move |body| body["assets"][windows]["digest"] = json!("sha256:abc"))),
            ("no size", Box::new(move |body| body["assets"][windows]["size"] = json!(0))),
            ("far too large", Box::new(move |body| body["assets"][windows]["size"] = json!(5_000_000_000u64))),
            ("another host", Box::new(move |body| body["assets"][windows]["browser_download_url"] = json!("https://example.com/win.tar.gz"))),
            ("no package", Box::new(move |body| body["assets"][windows]["name"] = json!("transcribe-native-0.7.1-windows-x86_64-cpu.tar.gz"))),
            ("odd version", Box::new(|body| body["tag_name"] = json!("v0.8.0-rc1"))),
            ("prerelease", Box::new(|body| body["prerelease"] = json!(true))),
            ("not a release", Box::new(|body| *body = json!({"message": "Not Found"}))),
        ];
        for (label, change) in cases {
            let mut data = body();
            change(&mut data);
            assert!(read(&data, BASE).is_err(), "{label} was accepted");
        }
    }

    #[test]
    fn a_version_is_three_numbers_and_compares_by_number() {
        let version = |text: &str| Version::parse(text);
        assert_eq!(version("v0.10.2").unwrap().to_string(), "0.10.2");
        assert!(version("0.10.0") > version("0.9.9"));
        for wrong in ["", "0.6", "0.6.0.1", "0.6.x", "..", "v", "0.6.0-rc1", " 0.6.0", "0.+6.0"] {
            assert_eq!(version(wrong), None, "{wrong}");
        }
    }
}
