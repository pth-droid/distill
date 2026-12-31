//! Slides as a PDF or as PNG pictures, drawn by the Edge or Chrome already on
//! this computer.
//!
//! The saved deck is prepared for the browser (every slide at 1280x720, no
//! controls or motion, every build step shown) and printed headless: one launch
//! prints all slides to a PDF, and one launch per slide takes a screenshot.
//! Several pictures arrive together as a ZIP. Nothing leaves this computer.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncReadExt;

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;
pub const SCALES: [u32; 3] = [1, 2, 3];
const PARALLEL: usize = 3;
const TIMEOUT: u64 = 90;
/// Page ready: fonts and the fit that shrinks long text finish within the
/// virtual time the browser is given.
const VIRTUAL_TIME: u32 = 5000;
const NO_BROWSER: &str = "Exporting needs Microsoft Edge or Google Chrome, and neither was found on this computer. Install one, or set the DISTILL_BROWSER environment variable to the path of its program, then try again.";

/// Applied on top of the deck page: the slide at its own size at the top left,
/// with no controls, motion or waiting build steps.
const EXPORT_CSS: &str = r#"
.deck-bar,.deck-nav,.notes,.to-notes,dialog,.controls-toggle,.rotate-hint,.sr-only{display:none!important}
*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent}
html,body{height:auto!important;overflow:visible!important;background:var(--surface)!important}
body{display:block!important;margin:0!important}
.deck{display:block!important;position:static!important;max-width:none!important;width:auto!important;margin:0!important;padding:0!important}
.slide-frame{position:static!important;display:block!important;visibility:visible!important;padding:0!important;break-after:page}
.slide-frame:last-child{break-after:auto}
.slide-box{width:1280px!important;height:720px!important}
.slide{width:1280px!important;height:720px!important;transform:none!important;border:0!important;border-radius:0!important;box-shadow:none!important;user-select:text!important}
.build-pending{opacity:1!important}
@page{size:1280px 720px;margin:0}
"#;
/// One slide alone: the one the address names.
const ONE_CSS: &str = ":root:has(.slide-frame:target) .slide-frame:not(:target){display:none!important}";
/// A preview inside the editor shows the slide alone at the canvas's own size.
const PREVIEW_CSS: &str = ".deck-bar,.deck-nav,.notes{display:none!important}\
.js-deck .deck{--scale:1!important}.js-deck .slide-frame{padding:0!important}";

/// The slides of a file: every one; the short version, which is the slides up to one and the last slide, with the limits
/// and the source; or a single one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pages {
    All,
    Short(usize),
    One(usize),
}

impl Pages {
    /// The rules that leave the other slides out. Only a single slide goes by the address: the deck's script writes the
    /// slide in view there, and a browser that then takes it as the target would print that slide alone.
    fn css(self) -> String {
        match self {
            Pages::All => String::new(),
            Pages::Short(end) => format!(".slide-frame:nth-child(n+{}):not(:last-child){{display:none!important}}", end + 1),
            Pages::One(_) => ONE_CSS.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportError {
    pub message: String,
    pub status: u16,
}

impl ExportError {
    fn new(message: impl Into<String>, status: u16) -> Self {
        Self {
            message: message.into(),
            status,
        }
    }
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ExportError {}

/// The browsers of this computer, the one to use first: DISTILL_BROWSER alone when it is set, else Edge and
/// Chrome in their usual folders, then the PATH. The PATH is searched only when the caller asks for more.
pub fn browsers() -> Result<Box<dyn Iterator<Item = String>>, ExportError> {
    let chosen = std::env::var("DISTILL_BROWSER")
        .unwrap_or_default()
        .trim()
        .trim_matches('"')
        .to_string();
    if !chosen.is_empty() {
        if Path::new(&chosen).is_file() {
            return Ok(Box::new(std::iter::once(chosen)));
        }
        return Err(ExportError::new(
            format!("DISTILL_BROWSER points to {chosen}, which is not a file. Fix it or remove it."),
            424,
        ));
    }
    let folders: Vec<String> = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .filter(|folder| !folder.is_empty())
        .collect();
    let usual = [
        r"Microsoft\Edge\Application\msedge.exe",
        r"Google\Chrome\Application\chrome.exe",
    ]
    .into_iter()
    .flat_map(move |suffix| {
        folders
            .iter()
            .map(|folder| Path::new(folder).join(suffix))
            .collect::<Vec<_>>()
    })
    .filter(|path| path.is_file())
    .map(|path| path.display().to_string());
    let on_path = [
        "msedge",
        "chrome",
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
    ]
    .into_iter()
    .filter_map(crate::share::which);
    Ok(Box::new(usual.chain(on_path)))
}

/// The browser to print with: the first one.
pub fn find_browser() -> Result<String, ExportError> {
    browsers()?.next().ok_or_else(|| ExportError::new(NO_BROWSER, 424))
}

/// The deck page prepared for the browser; paper and projectors are light, so
/// that is the look drawn unless asked.
pub fn export_page(page: &str, theme: &str, pages: Pages) -> String {
    let theme = if theme == "dark" { "dark" } else { "light" };
    let pick = format!(
        "document.documentElement.dataset.theme=\"{theme}\";document.documentElement.style.colorScheme=\"{theme}\""
    );
    let head = format!(
        "<style id=\"export\">{EXPORT_CSS}{}</style><script>{pick};document.addEventListener(\"DOMContentLoaded\",()=>{{{pick}}})</script>",
        pages.css()
    );
    // The canvas rules are for screens wider than a phone. Edge measures that width on its own paper size, before it reads
    // the page's 1280x720, so a PDF took the phone's stacked reading: no layout and no moved part. Here they always apply.
    let (styles, body) = page.split_at(page.find("</head>").unwrap_or(0));
    let styles = styles.replace("@media (min-width:761px)", "@media (min-width:0px)");
    format!("{styles}{}", body.replacen("</head>", &format!("{head}</head>"), 1))
}

pub fn slide_count(page: &str) -> usize {
    page.matches("class=\"slide-frame\"").count()
}

/// The last slide of the short version at the front of the deck, as the deck was drawn; none for a deck without one.
pub fn summary_end(page: &str) -> Option<usize> {
    let (_, deck) = page.split_once("<main id=\"deck\"")?;
    let (tag, _) = deck.split_once('>')?;
    tag.split_once(" data-summary=\"")?.1.split_once('"')?.0.parse().ok()
}

/// The deck page with only the slide at "P.S" in view, for a preview in the editor.
pub fn only_slide(page: &str, at: &str) -> Result<String, ExportError> {
    let marker = format!("data-slide=\"{at}\"");
    let mut from = 0;
    let mut number = None;
    while let Some(offset) = page[from..].find(&marker) {
        let position = from + offset;
        if let Some(start) = page[..position].rfind("id=\"slide-") {
            let digits_at = start + "id=\"slide-".len();
            let digits: String = page[digits_at..]
                .chars()
                .take_while(|character| character.is_ascii_digit())
                .collect();
            let close = digits_at + digits.len();
            if !digits.is_empty()
                && page[close..].starts_with('"')
                && !page[close..position].contains('>')
            {
                number = Some(digits);
                break;
            }
        }
        from = position + marker.len();
    }
    let Some(number) = number else {
        return Err(ExportError::new("This slide is not in the deck.", 404));
    };
    let hide = format!(
        "<style id=\"only\">{PREVIEW_CSS}.slide-frame:not([data-slide=\"{at}\"]){{display:none!important}}</style>"
    );
    let jump = format!("<script>location.hash='#slide-{number}'</script>");
    Ok(page
        .replacen("</head>", &format!("{hide}</head>"), 1)
        .replacen("</body>", &format!("{jump}</body>"), 1))
}

/// One headless launch in its own empty profile, so no other browser window is
/// touched or waited for.
fn command(browser: &str, profile: &Path, flags: &[String]) -> Vec<String> {
    let mut arguments = vec![
        browser.to_string(),
        "--headless=new".into(),
        "--disable-gpu".into(),
        "--hide-scrollbars".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-extensions".into(),
        "--disable-sync".into(),
        "--mute-audio".into(),
        format!("--user-data-dir={}", profile.display()),
        format!("--virtual-time-budget={VIRTUAL_TIME}"),
    ];
    arguments.extend(flags.iter().cloned());
    arguments
}

/// Print the prepared page, or the one slide it was prepared for, to a PDF without headers and footers.
pub fn pdf_command(
    browser: &str,
    profile: &Path,
    page: &Path,
    output: &Path,
    pages: Pages,
) -> Vec<String> {
    let slide = if let Pages::One(number) = pages { Some(number) } else { None };
    let flags = vec![
        format!("--print-to-pdf={}", output.display()),
        "--no-pdf-header-footer".into(),
        address(page, slide),
    ];
    command(browser, profile, &flags)
}

/// Screenshot one slide in a window of the canvas's size; scale 2 gives 2560x1440.
pub fn png_command(
    browser: &str,
    profile: &Path,
    page: &Path,
    output: &Path,
    slide: usize,
    scale: u32,
) -> Vec<String> {
    let flags = vec![
        format!("--screenshot={}", output.display()),
        format!("--window-size={WIDTH},{HEIGHT}"),
        format!("--force-device-scale-factor={scale}"),
        address(page, Some(slide)),
    ];
    command(browser, profile, &flags)
}

fn address(page: &Path, slide: Option<usize>) -> String {
    let path = page.canonicalize().unwrap_or_else(|_| page.to_path_buf());
    let mut uri = file_uri(&path);
    if let Some(number) = slide {
        uri.push_str(&format!("#slide-{number}"));
    }
    uri
}

/// `Path.resolve().as_uri()` on Windows: UTF-8, forward slashes, percent-encoded.
fn file_uri(path: &Path) -> String {
    let mut text = path.display().to_string().replace('\\', "/");
    if let Some(rest) = text.strip_prefix("//?/") {
        text = rest.to_string();
    }
    if let Some(rest) = text.strip_prefix("UNC/") {
        text = format!("//{rest}");
    }
    let mut encoded = String::from("file://");
    if text.starts_with("//") {
        encoded.push_str(&text);
    } else {
        encoded.push('/');
        encoded.push_str(&text);
    }
    let safe = |character: char| {
        character.is_ascii_alphanumeric()
            || matches!(character, '-' | '_' | '.' | '~' | '/' | ':')
    };
    let mut out = String::with_capacity(encoded.len());
    for character in encoded.chars() {
        if safe(character) {
            out.push(character);
        } else {
            let mut buffer = [0u8; 4];
            for byte in character.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

/// Windows gives an app that was opened from the desktop or the Start menu the variable `__COMPAT_LAYER`, and what
/// the app starts inherits it. Edge then starts itself again as a second process and the first one ends at once with
/// code 0, so the app took the browser for gone: no video, and an export that ended before its file was there. Every
/// browser that the app starts goes without it.
pub(crate) fn without_compat_layer(command: &mut std::process::Command) {
    command.env_remove("__COMPAT_LAYER");
}

/// The process of one launch: its output is dropped, its errors are kept, and it ends with the request.
fn launch_command(program: &str, arguments: &[String]) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program);
    command
        .args(arguments)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    without_compat_layer(command.as_std_mut());
    creation_flags(&mut command);
    command
}

fn creation_flags(command: &mut tokio::process::Command) {
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
}

/// Run one launch and read what it wrote. A launch that hangs is ended with
/// everything it started.
async fn launch(arguments: &[String], output: &Path) -> Result<Vec<u8>, ExportError> {
    let Some((program, rest)) = arguments.split_first() else {
        return Err(ExportError::new("The browser could not start: no program.", 502));
    };
    let mut child = launch_command(program, rest)
        .spawn()
        .map_err(|error| ExportError::new(format!("The browser could not start: {error}"), 502))?;
    let pid = child.id();
    match tokio::time::timeout(Duration::from_secs(TIMEOUT), child.wait()).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => {
            return Err(ExportError::new(
                format!("The browser did not draw the slides: {error}"),
                502,
            ))
        }
        Err(_) => {
            if let Some(pid) = pid {
                let mut kill = tokio::process::Command::new("taskkill");
                kill.args(["/F", "/T", "/PID", &pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                creation_flags(&mut kill);
                let _ = tokio::time::timeout(Duration::from_secs(10), kill.status()).await;
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            return Err(ExportError::new(
                "The browser took too long to draw the slides. Close other windows and try again.",
                504,
            ));
        }
    }
    let mut errors = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut errors).await;
    }
    if !output.is_file() || output.metadata().map(|data| data.len()).unwrap_or(0) == 0 {
        let detail = errors
            .trim()
            .lines()
            .last()
            .map(str::to_string)
            .unwrap_or_default();
        let detail: String = detail.chars().take(200).collect();
        return Err(ExportError::new(
            if detail.is_empty() {
                "The browser did not draw the slides.".to_string()
            } else {
                format!("The browser did not draw the slides: {detail}")
            },
            502,
        ));
    }
    std::fs::read(output)
        .map_err(|error| ExportError::new(format!("The browser did not draw the slides: {error}"), 502))
}

fn work_folder() -> Result<PathBuf, ExportError> {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| ExportError::new(format!("The export folder could not be made: {error}"), 500))?;
    let name: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let folder = std::env::temp_dir().join(format!("distill-export-{name}"));
    std::fs::create_dir(&folder)
        .map_err(|error| ExportError::new(format!("The export folder could not be made: {error}"), 500))?;
    Ok(folder)
}

fn clean(folder: &Path) {
    let _ = std::fs::remove_dir_all(folder);
}

pub async fn render_pdf(
    page: &str,
    pages: Pages,
    theme: &str,
    browser: Option<&str>,
) -> Result<Vec<u8>, ExportError> {
    let browser = match browser {
        Some(browser) => browser.to_string(),
        None => find_browser()?,
    };
    let folder = work_folder()?;
    let result = async {
        let file = folder.join("deck.html");
        std::fs::write(&file, export_page(page, theme, pages))
            .map_err(|error| ExportError::new(error.to_string(), 500))?;
        let output = folder.join("slides.pdf");
        launch(
            &pdf_command(&browser, &folder.join("profile"), &file, &output, pages),
            &output,
        )
        .await
    }
    .await;
    clean(&folder);
    result
}

/// One picture per slide, three launches at a time.
pub async fn render_png(
    page: &str,
    slides: &[usize],
    scale: u32,
    theme: &str,
    browser: Option<&str>,
) -> Result<Vec<(usize, Vec<u8>)>, ExportError> {
    let browser = match browser {
        Some(browser) => browser.to_string(),
        None => find_browser()?,
    };
    let folder = work_folder()?;
    let result = async {
        let file = folder.join("deck.html");
        std::fs::write(&file, export_page(page, theme, Pages::One(1)))
            .map_err(|error| ExportError::new(error.to_string(), 500))?;
        let mut pictures = Vec::new();
        for chunk in slides.chunks(PARALLEL) {
            let mut jobs = tokio::task::JoinSet::new();
            for number in chunk.iter().copied() {
                let browser = browser.clone();
                let folder = folder.clone();
                let file = file.clone();
                jobs.spawn(async move {
                    let output = folder.join(format!("slide-{number}.png"));
                    let data = launch(
                        &png_command(
                            &browser,
                            &folder.join(format!("profile-{number}")),
                            &file,
                            &output,
                            number,
                            scale,
                        ),
                        &output,
                    )
                    .await?;
                    Ok::<(usize, Vec<u8>), ExportError>((number, data))
                });
            }
            while let Some(job) = jobs.join_next().await {
                let picture = job.map_err(|error| ExportError::new(error.to_string(), 500))??;
                pictures.push(picture);
            }
        }
        pictures.sort_by_key(|(number, _)| {
            slides
                .iter()
                .position(|wanted| wanted == number)
                .unwrap_or(usize::MAX)
        });
        Ok(pictures)
    }
    .await;
    clean(&folder);
    result
}

/// Several pictures in one file, numbered so they sort in deck order.
pub fn pictures_zip(pictures: &[(usize, Vec<u8>)], name: &str) -> Result<Vec<u8>, ExportError> {
    let biggest = pictures
        .iter()
        .map(|(number, _)| number.to_string().len())
        .max()
        .unwrap_or(0);
    let width = biggest.max(2);
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut archive = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (number, data) in pictures {
            archive
                .start_file(format!("{name}-{number:0width$}.png"), options)
                .map_err(|error| ExportError::new(error.to_string(), 500))?;
            archive
                .write_all(data)
                .map_err(|error| ExportError::new(error.to_string(), 500))?;
        }
        archive
            .finish()
            .map_err(|error| ExportError::new(error.to_string(), 500))?;
    }
    Ok(buffer.into_inner())
}

/// `re.sub(r"[^\w-]+", "-", title, flags=re.ASCII).strip("-").lower()[:40] or "slides"`
pub fn file_name(title: &str) -> String {
    let mut name = String::new();
    let mut dash = false;
    for character in title.chars() {
        if character.is_ascii_alphanumeric() || character == '_' || character == '-' {
            if dash {
                name.push('-');
                dash = false;
            }
            name.push(character);
        } else {
            dash = true;
        }
    }
    let name = name.trim_matches('-').to_lowercase();
    let name: String = name.chars().take(40).collect();
    if name.is_empty() {
        "slides".into()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "test-fixtures")]
    #[tokio::test]
    #[ignore = "runs the installed headless browser and writes export evidence"]
    async fn exports_pie_line_and_waterfall() {
        let evidence = PathBuf::from(std::env::var_os("DISTILL_CHART_EXPORT_DIR")
            .expect("Set DISTILL_CHART_EXPORT_DIR to the export evidence folder"));
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests_app/fixtures/spec-pages.json"
        )).unwrap();
        let (source, knowledge) = crate::test_pages::data_chart_records(&fixture).unwrap();
        let ids = ["pie", "line", "waterfall"];
        let forms: Vec<_> = ids.iter().map(|id| &fixture["data_charts"]["plans"][id]).collect();
        let plan = serde_json::json!({"figures": forms});
        let page = crate::renderer::lecture_page(
            &source, &knowledge, &fixture["figures"]["lecture"], Some(&plan), "forest", false,
        ).unwrap();
        let slides: Vec<usize> = page.split("class=\"slide-frame\"").skip(1).enumerate()
            .filter(|(_, frame)| frame.contains("data-chart-mode=\"slide\""))
            .map(|(index, _)| index + 1).collect();
        assert_eq!(slides.len(), ids.len());
        let browser = find_browser().unwrap();
        let pdf = render_pdf(&page, Pages::All, "light", Some(&browser)).await.unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        std::fs::write(evidence.join("chart-forms.pdf"), &pdf).unwrap();
        let mut manifest = serde_json::Map::new();
        let pngs = render_png(&page, &slides, 1, "light", Some(&browser)).await.unwrap();
        for ((number, data), id) in pngs.iter().zip(ids) {
            assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
            std::fs::write(evidence.join(format!("{id}.png")), data).unwrap();
            println!("{id}: slide {number}, PNG {} bytes", data.len());
            manifest.insert(id.into(), serde_json::json!(number));
        }
        std::fs::write(evidence.join("chart-pages.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
        println!("{} exported PDF pages, {} bytes", slide_count(&page), pdf.len());
    }

    #[cfg(feature = "test-fixtures")]
    #[tokio::test]
    #[ignore = "runs the installed headless browser and writes export evidence"]
    async fn exports_ranked_chart_fixture() {
        let evidence = PathBuf::from(std::env::var_os("DISTILL_CHART_EXPORT_DIR")
            .expect("Set DISTILL_CHART_EXPORT_DIR to the export evidence folder"));
        let browser = find_browser().unwrap();
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests_app/fixtures/spec-pages.json"
        )).unwrap();
        let figures = &fixture["figures"];
        let page = crate::renderer::lecture_page(
            &figures["source"], &figures["knowledge"], &figures["lecture"],
            fixture.get("ranked_chart"), "forest", false,
        ).unwrap();
        let chart_slide = page.split("class=\"slide-frame\"").skip(1)
            .position(|frame| frame.contains("data-chart-mode=\"slide\""))
            .expect("the chart has its own slide") + 1;
        let pdf = render_pdf(&page, Pages::All, "light", Some(&browser)).await.unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        std::fs::write(evidence.join("ranked-chart.pdf"), &pdf).unwrap();
        println!("exported slide {chart_slide} of {} with {browser}; PDF {} bytes",
            slide_count(&page), pdf.len());
        for scale in [1, 2] {
            let png = render_png(&page, &[chart_slide], scale, "light", Some(&browser)).await.unwrap();
            let data = &png[0].1;
            assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
            std::fs::write(evidence.join(format!("ranked-chart-{scale}x.png")), data).unwrap();
            println!("PNG {scale}x {} bytes", data.len());
        }
    }

    /// Y4b (AC-M7): PDF and PNG export keep the "often replayed" label and the source card. Writes
    /// the first slide and a labelled slide as PNG, and the deck as PDF, for a person to look at.
    #[cfg(feature = "test-fixtures")]
    #[tokio::test]
    #[ignore = "runs the installed headless browser and writes export evidence"]
    async fn exports_the_youtube_card_and_label() {
        let evidence = PathBuf::from(std::env::var_os("DISTILL_YOUTUBE_EXPORT_DIR")
            .expect("Set DISTILL_YOUTUBE_EXPORT_DIR to the export evidence folder"));
        let browser = find_browser().unwrap();
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests_app/fixtures/spec-pages.json"
        )).unwrap();
        let variants = &fixture["variants"];
        let mut source = variants["source"].clone();
        source["origin"] = serde_json::json!("generated_captions");
        source["metadata"] = crate::test_pages::youtube_metadata(480.0, &[(210.0, 235.0, 1.0), (390.0, 412.0, 0.8)]);
        let page = crate::renderer::lecture_page(
            &source, &variants["knowledge"], &variants["decks"][0]["lecture"], None, "forest", false,
        ).unwrap();
        let labelled = page.split("class=\"slide-frame\"").skip(1)
            .position(|frame| frame.contains("<span class=\"replayed\""))
            .expect("a slide has the label") + 1;
        let pdf = render_pdf(&page, Pages::All, "light", Some(&browser)).await.unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        std::fs::write(evidence.join("youtube-deck.pdf"), &pdf).unwrap();
        for (theme, scale) in [("light", 1), ("dark", 2)] {
            let pngs = render_png(&page, &[1, labelled], scale, theme, Some(&browser)).await.unwrap();
            for (number, data) in &pngs {
                assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
                std::fs::write(evidence.join(format!("youtube-slide-{number}-{theme}-{scale}x.png")), data).unwrap();
            }
        }
        println!("exported slide 1 and labelled slide {labelled} of {}; PDF {} bytes", slide_count(&page), pdf.len());
    }

    /// Task I1 (change ai-illustrations): PDF and PNG export keep each picture and its label. Writes the three
    /// picture slides as PNG (light and dark) and the whole deck as PDF, for a person to look at.
    #[cfg(feature = "test-fixtures")]
    #[tokio::test]
    #[ignore = "runs the installed headless browser and writes export evidence"]
    async fn exports_the_picture_slides_with_their_label() {
        use crate::test_picture_deck::{PictureDeck, PIECE_PLACES, PIECE_STYLES};
        let evidence = PathBuf::from(std::env::var_os("DISTILL_PICTURE_EXPORT_DIR")
            .expect("Set DISTILL_PICTURE_EXPORT_DIR to the export evidence folder"));
        let browser = find_browser().unwrap();
        let deck = PictureDeck::variants("en", &PIECE_PLACES, &PIECE_STYLES).unwrap();
        let page = deck.page("forest", false).unwrap();
        let slides: Vec<usize> = page.split("class=\"slide-frame\"").skip(1).enumerate()
            .filter(|(_, frame)| frame.contains("picture-slide-frame"))
            .map(|(index, _)| index + 1).collect();
        assert_eq!(slides.len(), 3);
        assert_eq!(page.matches("<img src=\"data:image/").count(), 3);
        let pdf = render_pdf(&page, Pages::All, "light", Some(&browser)).await.unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        std::fs::write(evidence.join("picture-deck.pdf"), &pdf).unwrap();
        for theme in ["light", "dark"] {
            let pngs = render_png(&page, &slides, 1, theme, Some(&browser)).await.unwrap();
            assert_eq!(pngs.len(), 3);
            for (number, data) in &pngs {
                assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
                std::fs::write(evidence.join(format!("picture-slide-{number}-{theme}.png")), data).unwrap();
            }
        }
        println!("picture slides {slides:?} of {}; PDF {} bytes", slide_count(&page), pdf.len());
    }

    #[test]
    fn the_export_page_sets_the_canvas_and_the_light_theme() {
        let page = "<html><head><script>x</script></head><body></body></html>";
        let prepared = export_page(page, "light", Pages::All);
        assert_eq!(prepared.matches("<style id=\"export\">").count(), 1);
        assert!(prepared.contains("@page{size:1280px 720px;margin:0}"));
        assert!(prepared.contains("dataset.theme=\"light\""));
        assert!(export_page(page, "dark", Pages::All).contains("dataset.theme=\"dark\""));
        assert!(export_page(page, "sepia", Pages::All).contains("dataset.theme=\"light\""));
    }

    /// The paper's width must not decide between the canvas and the phone's stacked reading. The slides' own words stay.
    #[test]
    fn the_export_page_draws_the_canvas_at_every_paper_width() {
        let rule = "@media (min-width:761px)";
        let page = format!("<html><head><style>{rule}{{.a{{top:0}}}}@media screen and (min-width:761px){{.b{{top:0}}}}</style></head><body>{rule}</body></html>");
        let prepared = export_page(&page, "light", Pages::All);
        assert!(prepared.contains("<style>@media (min-width:0px){.a{top:0}}@media screen and (min-width:761px){.b{top:0}}</style>"));
        assert!(prepared.ends_with(&format!("<body>{rule}</body></html>")));
        assert_eq!(export_page("no head", "light", Pages::All), "no head");
    }

    /// Every slide, or those of the short version, does not go by the address the deck's script writes; one slide does.
    #[test]
    fn a_file_holds_every_slide_the_short_version_or_one_slide() {
        let page = "<html><head></head><body><main id=\"deck\" class=\"deck\" data-summary=\"6\" aria-label=\"x\"></main></body></html>";
        assert_eq!(summary_end(page), Some(6));
        assert_eq!(summary_end(&page.replace(" data-summary=\"6\"", "")), None);
        assert_eq!(summary_end("no deck"), None);
        assert!(!export_page(page, "light", Pages::All).contains(":target"));
        let short = export_page(page, "light", Pages::Short(6));
        assert!(!short.contains(":target") && short.contains(".slide-frame:nth-child(n+7):not(:last-child){display:none!important}"));
        assert!(export_page(page, "light", Pages::One(2)).contains(":not(:target){display:none!important}"));
        let short = pdf_command("edge", Path::new("p"), Path::new("deck.html"), Path::new("out.pdf"), Pages::Short(6));
        assert!(short.last().unwrap().ends_with("deck.html"));
    }

    /// The PDF of a deck has a page for each slide asked for.
    #[cfg(feature = "test-fixtures")]
    #[tokio::test]
    #[ignore = "runs the installed headless browser"]
    async fn the_pdf_has_a_page_for_each_slide_asked_for() {
        let spec: serde_json::Value = serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).unwrap();
        let piece = &spec["figures"];
        let lecture = crate::test_pages::front_summary(&spec).unwrap();
        let page = crate::renderer::lecture_page(&piece["source"], &piece["knowledge"], &lecture, None, "forest", false).unwrap();
        for (pages, expected) in [(Pages::All, slide_count(&page)), (Pages::Short(6), 7), (Pages::One(3), 1)] {
            let pdf = render_pdf(&page, pages, "light", None).await.unwrap();
            let text = String::from_utf8_lossy(&pdf);
            let count = text.matches("/Type /Page").count() - text.matches("/Type /Pages").count();
            assert_eq!(count, expected, "{pages:?}");
        }
    }

    #[test]
    fn a_preview_shows_only_the_slide_it_names() {
        let page = "<html><head></head><body><article id=\"slide-7\" data-slide=\"0.1\">x</article></body></html>";
        assert_eq!(slide_count("<article class=\"slide-frame\"></article>"), 1);
        let only = only_slide(page, "0.1").unwrap();
        assert!(only.contains("location.hash='#slide-7'"));
        assert!(only.contains(".slide-frame:not([data-slide=\"0.1\"])"));
        assert_eq!(only_slide(page, "9.9").unwrap_err().status, 404);
    }

    #[test]
    fn the_browser_arguments_print_one_page_or_one_picture() {
        let page = Path::new(r"C:\Temp\deck.html");
        let pdf = pdf_command("edge", Path::new(r"C:\Temp\profile"), page, Path::new(r"C:\Temp\out.pdf"), Pages::One(4));
        assert_eq!(pdf[0], "edge");
        assert!(pdf.contains(&"--headless=new".to_string()));
        assert!(pdf.contains(&"--user-data-dir=C:\\Temp\\profile".to_string()));
        assert!(pdf.contains(&"--print-to-pdf=C:\\Temp\\out.pdf".to_string()));
        assert!(pdf.iter().any(|flag| flag.starts_with("--virtual-time-budget=")));
        assert!(pdf.last().unwrap().ends_with("#slide-4"));
        let png = png_command("edge", Path::new("profile"), page, Path::new("s.png"), 7, 2);
        assert!(png.contains(&"--window-size=1280,720".to_string()));
        assert!(png.contains(&"--force-device-scale-factor=2".to_string()));
        assert!(png.last().unwrap().ends_with("#slide-7"));
    }

    #[test]
    fn the_file_name_is_short_and_safe() {
        assert_eq!(file_name("Rang và chiết"), "rang-v-chi-t");
        assert_eq!(file_name("  !!!  "), "slides");
        assert_eq!(file_name("A_b-12"), "a_b-12");
    }

    #[test]
    fn pictures_are_numbered_so_they_sort_in_deck_order() {
        let zip = pictures_zip(&[(1, b"a".to_vec()), (2, b"b".to_vec())], "deck").unwrap();
        assert!(zip.starts_with(b"PK"));
        assert!(zip.windows(11).any(|window| window == b"deck-01.png"));
    }

    /// test_slide_export.py::test_a_launch_that_draws_nothing_or_hangs_is_an_error_the_person_can_read
    /// (characterization, T3): a launch that writes nothing, one that writes, one that cannot start.
    /// The 90-second limit (504) is not run here.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_launch_that_draws_nothing_or_cannot_start_is_an_error_the_person_can_read() {
        // Starts `cmd` by name: PATH must be as it is, so this waits for a test that changes it.
        let _lock = crate::api_tests::env_as_it_is();
        let folder = work_folder().unwrap();
        let output = folder.join("out.png");
        let quiet = ["cmd".to_string(), "/C".to_string(), "exit 0".to_string()];
        let error = launch(&quiet, &output).await.unwrap_err();
        assert_eq!(error.status, 502);
        assert!(error.message.contains("did not draw"), "{}", error.message);
        std::fs::write(&output, b"png").unwrap();
        assert_eq!(launch(&quiet, &output).await.unwrap(), b"png");
        let missing = [folder.join("nothing.exe").display().to_string()];
        let error = launch(&missing, &output).await.unwrap_err();
        assert_eq!(error.status, 502);
        assert!(error.message.contains("could not start"), "{}", error.message);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_browser_for_an_export_does_not_get_the_compatibility_flag_of_windows() {
        let command = launch_command("msedge", &[]);
        assert!(command.as_std().get_envs().any(|(name, value)| name == "__COMPAT_LAYER" && value.is_none()));
    }

    /// test_slide_export.py::test_the_browser_is_found_from_the_environment_then_the_usual_folders_then_the_path
    /// (characterization, T3). The api_parity harness covers a missing and a quoted DISTILL_BROWSER between the
    /// two apps; the folders and the PATH are changed here, inside the test process.
    #[test]
    fn the_browser_is_found_from_the_environment_then_the_usual_folders_then_the_path() {
        if !crate::api_tests::alone("slide_export::tests::the_browser_is_found_from_the_environment_then_the_usual_folders_then_the_path") {
            return;
        }
        let _lock = crate::api_tests::env_changes();
        let folder = work_folder().unwrap();
        let program = folder.join("msedge.exe");
        std::fs::write(&program, b"").unwrap();
        let mut env = crate::api_tests::EnvChange::new();
        env.set("DISTILL_BROWSER", Some(std::ffi::OsStr::new(&format!("\"{}\"", program.display()))));
        assert_eq!(find_browser().unwrap(), program.display().to_string());
        let missing = folder.join("missing.exe");
        env.set("DISTILL_BROWSER", Some(missing.as_os_str()));
        let named = find_browser().unwrap_err();
        assert_eq!(named.status, 424);
        assert!(named.message.contains("DISTILL_BROWSER"), "{}", named.message);

        env.set("DISTILL_BROWSER", None);
        let edge = folder.join("Microsoft").join("Edge").join("Application");
        std::fs::create_dir_all(&edge).unwrap();
        std::fs::write(edge.join("msedge.exe"), b"").unwrap();
        let none = folder.join("none");
        let bin = folder.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        env.set("ProgramFiles(x86)", Some(folder.as_os_str()));
        env.set("ProgramFiles", Some(none.as_os_str()));
        env.set("LOCALAPPDATA", Some(none.as_os_str()));
        env.set("PATH", Some(bin.as_os_str()));
        assert_eq!(find_browser().unwrap(), edge.join("msedge.exe").display().to_string());

        std::fs::remove_file(edge.join("msedge.exe")).unwrap();
        std::fs::write(bin.join("chrome.exe"), b"").unwrap();
        // PATHEXT decides the case of the suffix, as in shutil.which; Windows paths ignore case.
        assert!(find_browser().unwrap().eq_ignore_ascii_case(&bin.join("chrome.exe").display().to_string()));

        std::fs::remove_file(bin.join("chrome.exe")).unwrap();
        let nothing = find_browser().unwrap_err();
        drop(env);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(nothing.status, 424);
        assert!(nothing.message.contains("Edge or Google Chrome"), "{}", nothing.message);
    }
}
