//! Slides shared to a phone: a phone copy of a lecture deck, opened over the
//! owner's tailnet or downloaded as one file.
//!
//! The phone copy is rendered from the deck's saved records when the owner
//! shares it; no AI request is made. Tailscale serve proxies one path of this
//! computer's tailnet name to this app's /share routes, so the rest stays local.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{models, renderer};

pub const PHONE_PAGE: &str = "lecture-phone.html";
/// The tailnet path that reaches /share here. Other paths may belong to other services.
pub const TAILNET_PATH: &str = "/distill/share";

pub fn share_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// The records a deck is rendered from, saved beside it. The source record also carries, in memory only, the
/// frames of the piece's screen additions (task F5) and the pictures that its slides name (task I1), so every
/// drawing of the piece from its folder (the phone copy, a deck edit, a look change) shows them as the first
/// drawing did. No caller saves this source.
pub fn deck_records(folder: &Path) -> Result<(Value, Value, Value, Option<Value>), String> {
    let mut source = read_json(&folder.join("source.json"))?;
    models::normalize_transcript(&mut source)?;
    let mut knowledge = read_json(&folder.join("knowledge.json"))?;
    models::normalize_knowledge(&mut knowledge)?;
    crate::screen_frames::attach(&mut source, folder, &knowledge);
    let mut lecture = read_json(&folder.join("lecture.json"))?;
    if let Some(map) = lecture.as_object_mut() {
        map.shift_remove("questions"); // decks saved while they still ended in a quiz
    }
    models::normalize_lecture_plan(&mut lecture)?;
    // The pictures that slides of the saved deck name, as checked data for an `img` (change `ai-illustrations`).
    // A deck that names none gets nothing, so its drawing is the same as before pictures existed.
    crate::pictures::attach(&mut source, folder, &lecture);
    let figures_path = folder.join("figures.json");
    let figures = if figures_path.is_file() {
        let mut figures = read_json(&figures_path)?;
        models::normalize_figure_plan(&mut figures)?;
        Some(figures)
    } else {
        None
    };
    Ok((source, knowledge, lecture, figures))
}

pub fn deck_path(root: &Path, generation: &Value) -> Result<PathBuf, String> {
    let page_path = generation
        .get("page_path")
        .and_then(Value::as_str)
        .ok_or_else(|| "The saved page path is missing.".to_string())?;
    crate::managed_target(root, page_path).map_err(|status| status.to_string())
}

pub fn phone_page(root: &Path, generation: &Value) -> Result<PathBuf, String> {
    let deck = deck_path(root, generation)?;
    Ok(deck
        .parent()
        .map(|folder| folder.join(PHONE_PAGE))
        .unwrap_or_else(|| PathBuf::from(PHONE_PAGE)))
}

/// The look the deck was made in. Older decks carry it on their `<html>` tag.
pub fn deck_look(generation: &Value, deck: &Path) -> String {
    let mut look = generation
        .get("metadata")
        .and_then(|metadata| metadata.get("slide_theme"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if !renderer::SLIDE_THEMES.contains(&look.as_str()) && deck.is_file() {
        if let Ok(text) = std::fs::read_to_string(deck) {
            let head: String = text.chars().take(4000).collect();
            if let Some(found) = look_mark(&head) {
                look = found;
            }
        }
    }
    if renderer::SLIDE_THEMES.contains(&look.as_str()) {
        look
    } else {
        "forest".into()
    }
}

fn look_mark(page: &str) -> Option<String> {
    let starts = ["data-look=\"", "data-deck-theme=\""];
    let mut found: Option<(usize, &str)> = None;
    for needle in starts {
        if let Some(index) = page.find(needle) {
            if found.map(|(at, _)| index < at).unwrap_or(true) {
                found = Some((index, needle));
            }
        }
    }
    let (index, needle) = found?;
    let rest = &page[index + needle.len()..];
    let value: String = rest
        .chars()
        .take_while(|character| character.is_alphanumeric() || *character == '_' || *character == '-')
        .collect();
    (!value.is_empty()).then_some(value)
}

/// Write the phone copy beside the deck, from the records the deck was rendered from.
pub async fn render_phone(
    pool: Option<&SqlitePool>,
    root: &Path,
    generation: &Value,
) -> Result<PathBuf, String> {
    let deck = deck_path(root, generation)?;
    let folder = deck
        .parent()
        .ok_or_else(|| "The saved page folder is missing.".to_string())?;
    let (source, knowledge, lecture, figures) = deck_records(folder)?;
    let look = deck_look(generation, &deck);
    let page = renderer::lecture_page(
        &source,
        &knowledge,
        &lecture,
        figures.as_ref(),
        &look,
        true,
        false,
    )?;
    // The phone copy is served as it is, so the look's saved changes go into it now.
    let page = crate::with_custom_look(pool, page).await;
    renderer::write_page(&folder.join(PHONE_PAGE), &page)
}

/// An SVG QR code as a data URL, for a phone camera to open the link.
pub fn qr_image(url: &str) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(url.as_bytes(), EcLevel::M)
        .map_err(|error| error.to_string())?;
    let svg = code
        .render::<svg::Color>()
        .quiet_zone(true)
        .dark_color(svg::Color("#000"))
        .light_color(svg::Color("#fff"))
        .build();
    Ok(format!(
        "data:image/svg+xml;base64,{}",
        renderer::base64(svg.as_bytes())
    ))
}

fn exts() -> Vec<String> {
    std::env::var("PATHEXT")
        .ok()
        .map(|value| {
            value
                .split(';')
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_else(|| {
            [".COM", ".EXE", ".BAT", ".CMD"]
                .iter()
                .map(|ext| (*ext).to_string())
                .collect()
        })
}

/// `shutil.which`: the current folder, then PATH, trying the PATHEXT suffixes.
pub(crate) fn which(name: &str) -> Option<String> {
    let mut folders = Vec::new();
    if let Ok(current) = std::env::current_dir() {
        folders.push(current);
    }
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    let suffixes = exts();
    for folder in folders {
        let base = folder.join(name);
        if base.is_file() {
            return Some(base.display().to_string());
        }
        for suffix in &suffixes {
            let candidate = folder.join(format!("{name}{suffix}"));
            if candidate.is_file() {
                return Some(candidate.display().to_string());
            }
        }
    }
    None
}

pub fn tailscale_command() -> Option<String> {
    if let Some(found) = which("tailscale") {
        return Some(found);
    }
    let folder = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let installed = Path::new(&folder).join("Tailscale").join("tailscale.exe");
    installed.is_file().then(|| installed.display().to_string())
}

async fn read_tailscale(command: &str, args: &[&str]) -> Result<Value, ()> {
    let mut process = tokio::process::Command::new(command);
    process
        .args(args)
        .arg("--json")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    process.creation_flags(0x0800_0000);
    let output = tokio::time::timeout(Duration::from_secs(5), process.output())
        .await
        .map_err(|_| ())?
        .map_err(|_| ())?;
    if !output.status.success() {
        return Ok(json!({}));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(text.trim()).map_err(|_| ())
}

/// This computer's tailnet address for /share, when Tailscale serve proxies it to this app's port.
pub async fn tailscale_link(port: u16) -> Value {
    let target = format!("http://127.0.0.1:{port}/share");
    let mut result = json!({
        "installed": false,
        "connected": false,
        "url": Value::Null,
        "command": format!("tailscale serve --bg --set-path {TAILNET_PATH} {target}"),
    });
    let Some(command) = tailscale_command() else {
        return result;
    };
    result["installed"] = json!(true);
    let Ok(status) = read_tailscale(&command, &["status"]).await else {
        return result;
    };
    let Ok(serve) = read_tailscale(&command, &["serve", "status"]).await else {
        return result;
    };
    result["connected"] = json!(status.get("BackendState").and_then(Value::as_str) == Some("Running"));
    if let Some(web) = serve.get("Web").and_then(Value::as_object) {
        for (address, site) in web {
            let (host, listen) = match address.rsplit_once(':') {
                Some((host, listen)) => (host, listen),
                None => ("", address.as_str()),
            };
            let Some(handlers) = site.get("Handlers").and_then(Value::as_object) else {
                continue;
            };
            for (path, handler) in handlers {
                let proxy = handler
                    .get("Proxy")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim_end_matches('/');
                if proxy == target {
                    let suffix = if listen == "443" {
                        String::new()
                    } else {
                        format!(":{listen}")
                    };
                    let path = path.trim_end_matches('/');
                    result["url"] = json!(format!("https://{host}{suffix}{path}"));
                    return result;
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_ids_are_128_bits_of_lower_case_hex() {
        assert!(share_id("0123456789abcdef0123456789abcdef"));
        assert!(!share_id("0123456789ABCDEF0123456789abcdef"));
        assert!(!share_id("not-an-id"));
        assert!(!share_id("0123456789abcdef0123456789abcde"));
    }

    #[test]
    fn the_deck_look_comes_from_metadata_or_the_html_tag() {
        let deck = std::env::temp_dir().join("distill-look-test.html");
        std::fs::write(&deck, r#"<html data-look="slate">"#).unwrap();
        let metadata = json!({"metadata": {"slide_theme": "navy"}});
        assert_eq!(deck_look(&metadata, &deck), "navy");
        assert_eq!(deck_look(&json!({"metadata": {}}), &deck), "slate");
        std::fs::write(&deck, r#"<html data-deck-theme="maroon">"#).unwrap();
        assert_eq!(deck_look(&json!({"metadata": {"slide_theme": "gone"}}), &deck), "maroon");
        std::fs::remove_file(&deck).ok();
    }

    #[test]
    fn the_qr_is_an_svg_data_url() {
        let image = qr_image("https://pc.example.ts.net/distill/share/abc").unwrap();
        assert!(image.starts_with("data:image/svg+xml;base64,"));
    }
}
