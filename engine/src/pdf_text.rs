//! The text of a PDF (change `local-sources-r2`, task T1).
//!
//! PDFium reads the file in a separate child process of the engine (the engine's own executable with the hidden
//! switch `--pdf-text`), with a time limit, so a crash or a hang in a damaged PDF cannot stop the engine. The child
//! gives back the text of each page; this module then decides, page by page, whether the text is readable. The good
//! pages are read by the place, size and font of their letters (`pdf_layout`, change `paper-profile`). A page that cannot
//! be read so, and a file whose pages go to the reading as pictures, keep the older rule of this module: the header and
//! footer lines that repeat are removed, and the lines are joined into paragraphs by their length.

use crate::pdf_layout::{self, Entry, Layout, Passage};
use serde_json::{json, Value};

/// Why a page gave no readable text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Under 100 characters: a scanned page has a picture and no text.
    NoTextLayer,
    /// Under 30% real words: the font has no character map, so the reader gets signs instead of letters.
    UnreadableFont,
}

impl Fault {
    /// The word a job keeps for the fault of a page.
    pub fn code(self) -> &'static str {
        match self {
            Fault::NoTextLayer => "no_text_layer",
            Fault::UnreadableFont => "unreadable_font",
        }
    }

    pub fn from_code(code: &str) -> Option<Fault> {
        match code {
            "no_text_layer" => Some(Fault::NoTextLayer),
            "unreadable_font" => Some(Fault::UnreadableFont),
            _ => None,
        }
    }
}

/// A page with fewer characters than this has no text layer (spec 4 point 5).
const MIN_CHARACTERS: usize = 100;
/// A page with a smaller share of real words than this has an unreadable font (spec 4 point 5).
const MIN_WORD_SHARE: f64 = 0.30;

/// The letters of a real word: Latin and Vietnamese, the set used for the measurement of the owner's files
/// (`probe2.py`, evidence folder). Other Latin letters (for example `ü` or `ñ`) and other scripts are not in it.
const VIETNAMESE_LETTERS: &str = "ăâđêôơưĂÂĐÊÔƠƯàáảãạằắẳẵặầấẩẫậèéẻẽẹềếểễệìíỉĩịòóỏõọồốổỗộờớởỡợùúủũụừứửữựỳýỷỹỵÀÁẢÃẠẰẮẲẴẶẦẤẨẪẬÈÉẺẼẸỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌỒỐỔỖỘỜỚỞỠỢÙÚỦŨỤỪỨỬỮỰỲÝỶỸỴ";

fn is_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || VIETNAMESE_LETTERS.contains(ch)
}

/// The share of real words among the tokens that are not numbers, or `None` when the page has only numbers.
/// A token is the text between spaces, without the punctuation around it; a real word is a token of letters only.
fn word_share(text: &str) -> Option<f64> {
    let (mut words, mut others) = (0usize, 0usize);
    for token in text.split_whitespace() {
        let token = token.trim_matches(|ch: char| ".,;:!?()\"'“”–-".contains(ch));
        if token.is_empty() || token.chars().all(|ch| ch.is_ascii_digit() || ".,%/:-".contains(ch)) {
            continue;
        }
        if token.chars().all(is_letter) {
            words += 1;
        } else {
            others += 1;
        }
    }
    (words + others > 0).then(|| words as f64 / (words + others) as f64)
}

/// Whether the text that the reader found on one page can be used (spec 4 point 5), by its text alone.
pub fn classify(text: &str) -> Option<Fault> {
    if text.trim().chars().count() < MIN_CHARACTERS {
        return Some(Fault::NoTextLayer);
    }
    match word_share(text) {
        Some(share) if share < MIN_WORD_SHARE => Some(Fault::UnreadableFont),
        _ => None,
    }
}

/// Which pages failed, and how many pages the file has. T4 (reading the pages as pictures) starts from this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub pages: usize,
    /// The pages (counted from 0) without readable text, in order, with the reason.
    pub failed: Vec<(usize, Fault)>,
}

impl Detection {
    /// More than half of the pages failed: no source is made from the text (spec 4 point 5).
    pub fn mostly_failed(&self) -> bool {
        self.failed.len() * 2 > self.pages
    }
}

/// A PDF whose text cannot be used as it is: which pages failed, and the paragraphs of the pages that are good, with
/// their page numbers (counted from 0), in page order, without the header and footer lines. The reading of the failed
/// pages as pictures (T4) starts from this: the good pages keep their text, and the pictures fill the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub detection: Detection,
    pub good: Vec<(usize, Vec<String>)>,
    /// The title in the data of the file, as it is written there.
    pub title: Option<String>,
}

/// What the text of a PDF gives.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfText {
    /// The paragraphs of the good pages, in order, separated by an empty line.
    pub text: String,
    /// The same paragraphs, each with its pages, its places there and its style (for the sections).
    pub passages: Vec<Passage>,
    /// The outline of the file, as it is written there.
    pub outline: Vec<Entry>,
    /// "N pages had no readable text" when some pages failed.
    pub note: Option<String>,
    pub detection: Detection,
    /// The title in the data of the file, as it is written there.
    pub title: Option<String>,
}

/// Why a PDF gave no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfError {
    /// The file needs a password.
    Password,
    /// The reader could not open the file, stopped on it, or took longer than the time limit.
    Unreadable,
    /// `pdfium.dll` is not next to the app.
    ReaderMissing,
    /// More than 2,000 pages.
    TooManyPages,
    /// More than 20 MB of text.
    TooMuchText,
    /// More than half of the pages have no readable text (the pages are read as pictures: change local-sources-r2, T4).
    NoReadableText(Unreadable),
}

/// A line shorter than this never continues into the next one.
const WIDE_LINE: usize = 40;

/// The lines of a page joined into paragraphs. PDFium gives one line per printed line and no empty lines, so the
/// length tells: a line that fills at least 60% of the longest line of the page (and 40 characters) continues into
/// the next; a shorter line ends its paragraph. A heading and a row of a table are short, so each stands alone.
pub fn paragraphs(lines: &[String]) -> Vec<String> {
    let longest = lines.iter().map(|line| line.chars().count()).max().unwrap_or(0);
    let wide = WIDE_LINE.max(longest * 6 / 10);
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    for line in lines {
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(line);
        if line.chars().count() < wide {
            paragraphs.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    paragraphs
}

/// `clean_page` for the text that the child gives of what a person can see: a sign without a name that is still there is printed
/// on the page, so it stays.
fn clean_visible(raw: &str) -> String {
    raw.split('\u{FFFD}').map(clean_page).collect::<Vec<_>>().join("\u{FFFD}")
}

/// The text of one page without the signs that PDFium adds for its own use (a mark for a hyphen at the end of a
/// line, other control characters), with one `\n` between lines.
fn clean_page(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter_map(|ch| match ch {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            ch if ch.is_control() => None,
            '\u{00AD}' | '\u{FFFD}' | '\u{FFFE}' | '\u{FFFF}' => None,
            ch => Some(ch),
        })
        .collect()
}

/// The trimmed lines of a cleaned page, without the empty ones and with the runs of spaces folded.
fn lines_of(page: &str) -> Vec<String> {
    page.split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect()
}

/// `analyse_with` for a reader that gives only the text of the pages.
#[cfg(test)]
pub fn analyse(pages: &[String]) -> Result<PdfText, PdfError> {
    analyse_with(pages, None)
}

/// The text of the pages that the reader found (one text for each page, as PDFium gives it): the pages that cannot
/// be read are found and left out, the header and footer lines that repeat are dropped, and the rest becomes
/// paragraphs. More than half of the pages failing gives no text, only the detection. Which pages are good, the note and
/// the decision about the file come from the text alone; the lines of the pages (`layout`) only make the paragraphs.
pub fn analyse_with(pages: &[String], layout: Option<&Layout>) -> Result<PdfText, PdfError> {
    if pages.is_empty() {
        return Err(PdfError::Unreadable);
    }
    let cleaned: Vec<String> = pages.iter().map(|page| clean_page(page)).collect();
    let failed: Vec<(usize, Fault)> = cleaned.iter().enumerate().filter_map(|(index, page)| classify(page).map(|fault| (index, fault))).collect();
    let mut detection = Detection { pages: cleaned.len(), failed };
    // The whole-file decision counts every page under 100 characters as failed (a scan whose pages hold only a watermark
    // of real words is still found). Only when the file passes (D5 = A), a short page whose text is real words (a cover,
    // a title page) is not a failed page: its text stays in its place and it is not in the note. A short page that has
    // no word at all (empty, signs, only numbers) or too few real words stays failed. In a file that fails, every
    // failed page, short ones included, is offered to be read as a picture.
    if !detection.mostly_failed() {
        detection.failed.retain(|(index, fault)| !(*fault == Fault::NoTextLayer && word_share(&cleaned[*index]).is_some_and(|share| share >= MIN_WORD_SHARE)));
    }
    let good_pages: Vec<usize> = (0..cleaned.len()).filter(|index| !detection.failed.iter().any(|(bad, _)| bad == index)).collect();
    // Which pages are good is decided on the whole text; what is read from them is only what a person can see there.
    let visible = |index: usize| layout.and_then(|layout| layout.pages.get(index)?.as_ref()?.visible.as_deref()).map(clean_visible);
    let mut lines: Vec<Vec<String>> = good_pages.iter().map(|index| lines_of(visible(*index).as_ref().unwrap_or(&cleaned[*index]))).collect();
    strip_repeated(&mut lines);
    // The paragraphs of each good page, with its page number: the text of the file when the pages fail in the
    // minority, and what the pictures of the failed pages are put between when they fail in the majority.
    let good: Vec<(usize, Vec<String>)> = good_pages
        .iter()
        .copied()
        .zip(lines.iter().map(|page| paragraphs(page)))
        .filter(|(_, paragraphs)| !paragraphs.is_empty())
        .collect();
    // A file whose text is all hidden has pages with text and nothing to read; pictures of its pages would not help.
    let all_hidden = good_pages.iter().any(|page| layout.and_then(|layout| layout.pages.get(*page)?.as_ref()).is_some_and(|page| !page.hidden.is_empty()));
    if detection.mostly_failed() || good.is_empty() && !all_hidden {
        return Err(PdfError::NoReadableText(Unreadable { detection, good, title: None }));
    }
    let passages = passages_of(&good, &good_pages, pages, layout);
    let text = passages.iter().map(|passage| passage.text.as_str()).collect::<Vec<_>>().join("\n\n");
    let note = match detection.failed.len() {
        0 => None,
        1 => Some("1 page had no readable text".to_string()),
        count => Some(format!("{count} pages had no readable text")),
    };
    Ok(PdfText { text, passages, outline: layout.map(|layout| layout.outline.clone()).unwrap_or_default(), note, detection, title: None })
}

/// The passages of the good pages: by geometry, and by the paragraphs of the older rule (`good`) for a page that has no lines
/// or whose letters are not all there. When the geometry finds nothing, or more than a source may hold, the older rule
/// counts for the whole file.
/// `texts` is the text of the pages as PDFium gives it.
fn passages_of(good: &[(usize, Vec<String>)], good_pages: &[usize], texts: &[String], layout: Option<&Layout>) -> Vec<Passage> {
    let by_length = |wanted: &dyn Fn(usize) -> bool| -> Vec<Passage> {
        good.iter()
            .filter(|(page, _)| wanted(*page))
            .flat_map(|(page, paragraphs)| paragraphs.iter().map(|text| Passage { page: *page, text: text.clone(), parts: vec![(*page, 0)], ..Passage::default() }))
            .collect()
    };
    let Some(layout) = layout else { return by_length(&|_| true) };
    let reading = pdf_layout::read(layout, texts, good_pages);
    let mut passages = reading.passages;
    passages.extend(by_length(&|page| reading.old.contains(&page)));
    passages.sort_by_key(|passage| passage.page);
    let size: usize = passages.iter().map(|passage| passage.text.len() + 2).sum();
    if passages.is_empty() || size > crate::IMPORT_LIMIT {
        return by_length(&|_| true);
    }
    passages
}

/// How many lines at the top and at the bottom of a page can be a header or a footer.
const ZONE: usize = 2;

/// A line without its digits and extra spaces: "Trang 1" and "Trang 12" are the same line.
fn line_key(line: &str) -> String {
    line.split_whitespace()
        .map(|word| word.chars().map(|ch| if ch.is_ascii_digit() { '#' } else { ch }).collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Removes the header and footer lines: a line that is among the first two (or the last two) lines of more than half
/// of the pages (at least two pages), with its digits ignored ("Trang 1", "Trang 2"). The top and the bottom are
/// counted apart. `pages` are the lines of the good pages, each trimmed and not empty.
pub fn strip_repeated(pages: &mut [Vec<String>]) {
    if pages.len() < 2 {
        return;
    }
    let zone = |lines: &[String], top: bool| -> Vec<String> {
        let range = if top { 0..lines.len().min(ZONE) } else { lines.len().saturating_sub(ZONE)..lines.len() };
        range.map(|index| line_key(&lines[index])).collect()
    };
    let repeated = |top: bool| -> std::collections::HashSet<String> {
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for lines in pages.iter() {
            let keys: std::collections::HashSet<String> = zone(lines, top).into_iter().collect();
            for key in keys {
                *counts.entry(key).or_default() += 1;
            }
        }
        counts.into_iter().filter(|(_, count)| count * 2 > pages.len()).map(|(key, _)| key).collect()
    };
    let (headers, footers) = (repeated(true), repeated(false));
    for lines in pages.iter_mut() {
        let count = lines.len();
        let mut index = 0;
        lines.retain(|line| {
            let key = line_key(line);
            let in_top = index < ZONE;
            let in_bottom = index + ZONE >= count;
            index += 1;
            !((in_top && headers.contains(&key)) || (in_bottom && footers.contains(&key)))
        });
    }
}


// ---------------------------------------------------------------------------------------------------------------
// The child process (the engine's own executable, started by the engine with `--pdf-text <file>`)
// ---------------------------------------------------------------------------------------------------------------

/// The hidden switch of the child process.
pub const WORKER_SWITCH: &str = "--pdf-text";
/// Names `pdfium.dll` for tests and development; the app finds it next to its own executable.
pub const PDFIUM_VARIABLE: &str = "DISTILL_PDFIUM";
/// A PDF with more pages than this is refused (spec 4 point 7).
pub const MAX_PAGES: usize = 2000;
/// The hidden switch of the child that draws pages as pictures (T4): `--pdf-pages <file> <folder> <page,page,...>`.
pub const DRAW_SWITCH: &str = "--pdf-pages";
/// The width of a page picture in pixels (about 150 dpi on A4; measured in T0) and the most it may be high.
pub const PICTURE_WIDTH: u32 = 1240;
pub const PICTURE_MAX_HEIGHT: u32 = 3200;

/// `pdfium.dll`: the file named by `DISTILL_PDFIUM` (when that variable is set, only that file counts), otherwise
/// the one next to this executable.
pub(crate) fn pdfium_library() -> Option<std::path::PathBuf> {
    let named = std::env::var_os(PDFIUM_VARIABLE).filter(|value| !value.is_empty());
    let path = match named {
        Some(value) => std::path::PathBuf::from(value),
        None => std::env::current_exe().ok()?.parent()?.join("pdfium.dll"),
    };
    path.is_file().then_some(path)
}

/// Called first thing in `main`: when the command line is `--pdf-text <file>`, reads the PDF, writes one JSON
/// object on the standard output and ends the process. Otherwise returns at once.
pub fn run_worker_if_requested() {
    use std::io::Write;
    let mut args = std::env::args_os().skip(1);
    let switch = args.next();
    let answer = if switch.as_deref() == Some(std::ffi::OsStr::new(WORKER_SWITCH)) {
        match args.next() {
            Some(path) => pages_of(std::path::Path::new(&path)),
            None => json!({"status": "unreadable"}),
        }
    } else if switch.as_deref() == Some(std::ffi::OsStr::new(DRAW_SWITCH)) {
        match (args.next(), args.next(), args.next()) {
            (Some(path), Some(folder), Some(list)) => {
                let pages: Vec<usize> = list.to_string_lossy().split(',').filter_map(|page| page.trim().parse().ok()).collect();
                pictures_of(std::path::Path::new(&path), std::path::Path::new(&folder), &pages)
            }
            _ => json!({"status": "unreadable"}),
        }
    } else if switch.as_deref() == Some(std::ffi::OsStr::new(crate::originals::page::SWITCH)) {
        crate::originals::page::picture_of(args)
    } else {
        return;
    };
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(answer.to_string().as_bytes());
    let _ = out.flush();
    std::process::exit(0);
}

/// How long the child works on the lines of the pages. The pages after that have no lines and are read by the older rule, so
/// a slow file gives the text that it gave before and does not reach `READ_LIMIT`.
const LAYOUT_TIME: std::time::Duration = std::time::Duration::from_secs(40);
/// The most bytes of lines in the answer (measured on four papers: 1.5 to 1.8 times the text). The pages after that have none.
const MAX_LAYOUT: usize = 2 * crate::IMPORT_LIMIT;
/// The most entries of an outline, and the most levels, that are read.
const MAX_ENTRIES: usize = 5000;
const MAX_LEVELS: usize = 12;

/// The outline of the file in its order: `[title, level (from 0), page (from 0) or null]`. A chain that turns back to itself
/// ends at the limit.
fn outline_of(document: &pdfium_render::prelude::PdfDocument) -> Vec<Value> {
    let mut entries = Vec::new();
    let mut waiting: Vec<_> = document.bookmarks().root().map(|first| (first, 0usize)).into_iter().collect();
    while let Some((entry, level)) = waiting.pop() {
        if entries.len() >= MAX_ENTRIES {
            break;
        }
        let title: String = entry.title().unwrap_or_default().chars().take(300).collect();
        let page = entry.destination().and_then(|place| place.page_index().ok());
        entries.push(json!([title, level, page]));
        if let Some(next) = entry.next_sibling() {
            waiting.push((next, level));
        }
        if level + 1 < MAX_LEVELS {
            if let Some(child) = entry.first_child() {
                waiting.push((child, level + 1));
            }
        }
    }
    entries
}

/// The title in the data of the file.
fn title_of(document: &pdfium_render::prelude::PdfDocument) -> Option<String> {
    let title = document.metadata().get(pdfium_render::prelude::PdfDocumentMetadataTagType::Title)?;
    Some(title.value().chars().take(500).collect::<String>()).filter(|title| !title.trim().is_empty())
}

/// `{"status": "ok", "pages": [text of page 1, ...], "layout": [lines of page 1 or null, ...], "fonts": [...], "outline":
/// [...], "title": "..." or null}` (see `pdf_layout::Layout::from_answer`) or `{"status": <why not>}`: `password`, `unreadable`, `reader_missing`,
/// `too_many_pages`, `too_much_text`.
fn pages_of(path: &std::path::Path) -> Value {
    use pdfium_render::prelude::*;
    let Some(library) = pdfium_library() else {
        return json!({"status": "reader_missing"});
    };
    let Ok(bindings) = Pdfium::bind_to_library(&library) else {
        return json!({"status": "reader_missing"});
    };
    let pdfium = Pdfium::new(bindings);
    let opened = pdfium.load_pdf_from_file(path, None);
    let document = match opened {
        Ok(document) => document,
        Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => return json!({"status": "password"}),
        Err(_) => return json!({"status": "unreadable"}),
    };
    let count = document.pages().len() as usize;
    if count > MAX_PAGES {
        return json!({"status": "too_many_pages"});
    }
    let until = std::time::Instant::now() + LAYOUT_TIME;
    let mut total = 0usize;
    let mut pages = Vec::with_capacity(count);
    for index in 0..count {
        // A page that cannot be loaded gives no text: it is found as a page without a text layer.
        let text = document
            .pages()
            .get(index as u16)
            .ok()
            .and_then(|page| page.text().ok().map(|text| text.inside_rect(pdf_layout::shown_part(&page))))
            .unwrap_or_default();
        total += text.len();
        if total > crate::IMPORT_LIMIT {
            return json!({"status": "too_much_text"});
        }
        pages.push(text);
    }
    // The lines come after all of the texts, so that they can only add to the answer.
    let mut fonts = pdf_layout::Fonts::default();
    let mut size = 0usize;
    let mut layout = Vec::with_capacity(count);
    for index in 0..count {
        let lines = (size < MAX_LAYOUT && std::time::Instant::now() < until)
            .then(|| document.pages().get(index as u16).ok().and_then(|page| pdf_layout::page_of(&page, &mut fonts, until)))
            .flatten()
            .map(|page| pdf_layout::page_to_value(&page).to_string())
            .filter(|page| size + page.len() <= MAX_LAYOUT);
        size += lines.as_ref().map_or(0, String::len);
        layout.push(lines.and_then(|lines| serde_json::from_str(&lines).ok()).unwrap_or(Value::Null));
    }
    json!({"status": "ok", "pages": pages, "layout": layout, "fonts": fonts.to_value(), "outline": outline_of(&document), "title": title_of(&document)})
}

/// Draws the pages asked for (counted from 0) as JPEG pictures `page-NNNNN.jpg` (NNNNN is the page number from 1) in
/// the folder: `{"status": "ok", "pages": [{"page": 0, "file": "page-00001.jpg"}], "missing": [pages not in the file or
/// not drawn]}`, or `{"status": <why not>}` as `pages_of` gives. Nothing else is written, and the PDF is only read.
fn pictures_of(path: &std::path::Path, folder: &std::path::Path, wanted: &[usize]) -> Value {
    use pdfium_render::prelude::*;
    let Some(library) = pdfium_library() else {
        return json!({"status": "reader_missing"});
    };
    let Ok(bindings) = Pdfium::bind_to_library(&library) else {
        return json!({"status": "reader_missing"});
    };
    let pdfium = Pdfium::new(bindings);
    let opened = pdfium.load_pdf_from_file(path, None);
    let document = match opened {
        Ok(document) => document,
        Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => return json!({"status": "password"}),
        Err(_) => return json!({"status": "unreadable"}),
    };
    let config = PdfRenderConfig::new().set_target_width(PICTURE_WIDTH as i32).set_maximum_height(PICTURE_MAX_HEIGHT as i32);
    let (mut drawn, mut missing) = (Vec::new(), Vec::new());
    for &index in wanted {
        let name = format!("page-{:05}.jpg", index + 1);
        let saved = u16::try_from(index).ok().and_then(|index| document.pages().get(index).ok()).and_then(|page| {
            let bitmap = page.render_with_config(&config).ok()?;
            // A JPEG has no transparency: the page is drawn on white and saved as RGB.
            bitmap.as_image().into_rgb8().save(folder.join(&name)).ok()
        });
        match saved {
            Some(()) => drawn.push(json!({"page": index, "file": name})),
            None => missing.push(index),
        }
    }
    json!({"status": "ok", "pages": drawn, "missing": missing})
}


// ---------------------------------------------------------------------------------------------------------------
// The engine's side: starts the child, waits for it with a time limit
// ---------------------------------------------------------------------------------------------------------------

/// The time the child may take (spec 4 point 6): a longer read is stopped and the file "could not be read".
pub const READ_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// A program that reads a PDF as the child does: it is started with `args`, then the path of the PDF, and answers
/// with one JSON object on its standard output.
#[derive(Debug, Clone)]
pub struct Worker {
    pub program: std::path::PathBuf,
    pub args: Vec<std::ffi::OsString>,
    pub env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}

impl Worker {
    /// The engine's own executable with the hidden switch.
    pub fn engine() -> Worker {
        Worker {
            program: std::env::current_exe().unwrap_or_else(|_| "distill-engine.exe".into()),
            args: vec![WORKER_SWITCH.into()],
            env: Vec::new(),
        }
    }
}

/// The most that the engine reads from the child's answer: three times the text limit covers the text with the escapes of
/// JSON, and one more the fonts and the outline.
const MAX_ANSWER: u64 = (4 * crate::IMPORT_LIMIT + MAX_LAYOUT) as u64;

/// Runs the child on a PDF and returns the text of each page. The child is stopped at the time limit. A child that
/// cannot start, that ends with an error, or whose answer is not the expected one gives `Unreadable`: the file
/// "could not be read", and the engine goes on.
#[cfg(test)]
pub fn run_worker(worker: &Worker, file: &std::path::Path, limit: std::time::Duration) -> Result<Vec<String>, PdfError> {
    run_worker_with_lines(worker, file, limit).map(|(pages, ..)| pages)
}

/// `run_worker`, with the lines of the pages when the answer has them, and the title in the data of the file.
fn run_worker_with_lines(worker: &Worker, file: &std::path::Path, limit: std::time::Duration) -> Result<(Vec<String>, Option<Layout>, Option<String>), PdfError> {
    let answer = run_child(worker, &[file.as_os_str()], limit)?;
    let pages: Vec<String> = answer["pages"]
        .as_array()
        .map(|pages| pages.iter().map(|page| page.as_str().unwrap_or_default().to_string()).collect())
        .ok_or(PdfError::Unreadable)?;
    let layout = Layout::from_answer(&answer, pages.len());
    let title = answer["title"].as_str().map(str::to_string);
    Ok((pages, layout, title))
}

/// Starts the child with these arguments after its own, waits for it (at most `limit`) and returns its answer when
/// the status is `ok`; any other status is the reason (`password`, `reader_missing`, ...).
pub(crate) fn run_child(worker: &Worker, extra: &[&std::ffi::OsStr], limit: std::time::Duration) -> Result<Value, PdfError> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut command = Command::new(&worker.program);
    command.args(&worker.args).args(extra).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    for (name, value) in &worker.env {
        command.env(name, value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // no console window
    }
    let mut child = command.spawn().map_err(|_| PdfError::Unreadable)?;
    let stdout = child.stdout.take().ok_or(PdfError::Unreadable)?;
    // The answer is read while the child runs, so a large answer never fills the pipe and stops the child.
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.take(MAX_ANSWER).read_to_end(&mut bytes);
        bytes
    });
    let started = std::time::Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let bytes = reader.join().unwrap_or_default();
    if !ended {
        return Err(PdfError::Unreadable);
    }
    let answer: Value = serde_json::from_slice(&bytes).map_err(|_| PdfError::Unreadable)?;
    match answer["status"].as_str() {
        Some("ok") => Ok(answer),
        Some("password") => Err(PdfError::Password),
        Some("reader_missing") => Err(PdfError::ReaderMissing),
        Some("too_many_pages") => Err(PdfError::TooManyPages),
        Some("too_much_text") => Err(PdfError::TooMuchText),
        _ => Err(PdfError::Unreadable),
    }
}

/// A page picture that the child drew: the page (counted from 0) and its JPEG file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    pub page: usize,
    pub path: std::path::PathBuf,
}

/// What the child drew for a list of pages: the pictures, and the pages that were not in the file or could not be drawn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Drawing {
    pub drawn: Vec<Drawn>,
    pub missing: Vec<usize>,
}

/// Asks the child (`worker` with the drawing switch) to draw pages as pictures into a folder. It stops at the time
/// limit; a page that is not in the file or cannot be drawn is in `missing`.
pub fn draw_with(worker: &Worker, file: &std::path::Path, folder: &std::path::Path, pages: &[usize], limit: std::time::Duration) -> Result<Drawing, PdfError> {
    let list = pages.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
    let answer = run_child(worker, &[file.as_os_str(), folder.as_os_str(), list.as_ref()], limit)?;
    let drawn = answer["pages"]
        .as_array()
        .ok_or(PdfError::Unreadable)?
        .iter()
        .map(|item| match (item["page"].as_u64(), item["file"].as_str()) {
            (Some(page), Some(name)) if !name.contains(['/', '\\']) => Ok(Drawn { page: page as usize, path: folder.join(name) }),
            _ => Err(PdfError::Unreadable),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let missing = answer["missing"].as_array().map(|list| list.iter().filter_map(Value::as_u64).map(|page| page as usize).collect()).unwrap_or_default();
    Ok(Drawing { drawn, missing })
}

/// The engine's own executable with the switch that draws pages.
pub fn drawing_worker() -> Worker {
    Worker { args: vec![DRAW_SWITCH.into()], ..Worker::engine() }
}

/// Tests only: the reader that `read` starts (and its time limit) in place of the engine's own executable, so that a
/// test through the route can use a reader that hangs, and the drawing of pages (T4) that a test replaces by files of
/// its own. There is one of each for the whole test process, so a test holds `TestWorker` for as long as it uses
/// them: tests that do run one after the other. Dropping it puts the engine's own reader and drawing back.
#[cfg(test)]
static TEST_WORKER: std::sync::Mutex<Option<(Worker, std::time::Duration)>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub type DrawHook = std::sync::Arc<dyn Fn(&std::path::Path, &std::path::Path, &[usize]) -> Result<Drawing, PdfError> + Send + Sync>;

#[cfg(test)]
static TEST_DRAWER: std::sync::Mutex<Option<DrawHook>> = std::sync::Mutex::new(None);

#[cfg(test)]
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
pub struct TestWorker {
    _turn: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl TestWorker {
    /// Waits for the other tests that use the seams, then holds them.
    pub fn new() -> Self {
        Self { _turn: TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) }
    }

    pub fn set(&self, worker: Worker, limit: std::time::Duration) {
        *TEST_WORKER.lock().unwrap() = Some((worker, limit));
    }

    /// The pictures of pages are made by this function: the PDF, the folder, the pages (from 0).
    pub fn set_drawer(&self, hook: impl Fn(&std::path::Path, &std::path::Path, &[usize]) -> Result<Drawing, PdfError> + Send + Sync + 'static) {
        *TEST_DRAWER.lock().unwrap() = Some(std::sync::Arc::new(hook));
    }
}

#[cfg(test)]
impl Drop for TestWorker {
    fn drop(&mut self) {
        *TEST_WORKER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        *TEST_DRAWER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// Draws pages of a PDF on disk as pictures into a folder, by the child process (see `draw_with`).
pub fn draw_pages(file: &std::path::Path, folder: &std::path::Path, pages: &[usize]) -> Result<Drawing, PdfError> {
    #[cfg(test)]
    {
        let chosen = TEST_DRAWER.lock().unwrap().clone();
        if let Some(hook) = chosen {
            return hook(file, folder, pages);
        }
    }
    draw_with(&drawing_worker(), file, folder, pages, READ_LIMIT)
}

/// The text of a PDF on disk: read by the child process, then checked page by page (see `analyse_with`).
pub fn read(file: &std::path::Path) -> Result<PdfText, PdfError> {
    #[cfg(test)]
    {
        let chosen = TEST_WORKER.lock().unwrap().clone();
        if let Some((worker, limit)) = chosen {
            return read_by(&worker, file, limit);
        }
    }
    read_by(&Worker::engine(), file, READ_LIMIT)
}

fn read_by(worker: &Worker, file: &std::path::Path, limit: std::time::Duration) -> Result<PdfText, PdfError> {
    let (pages, layout, title) = run_worker_with_lines(worker, file, limit)?;
    match analyse_with(&pages, layout.as_ref()) {
        Ok(text) => Ok(PdfText { title, ..text }),
        Err(PdfError::NoReadableText(unreadable)) => Err(PdfError::NoReadableText(Unreadable { title, ..unreadable })),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 45 characters of ordinary Vietnamese.
    const SENTENCE: &str = "Việt Nam là một nước có nền văn hóa lâu đời. ";

    fn of_length(count: usize) -> String {
        SENTENCE.repeat(count / 45 + 1).chars().take(count).collect()
    }

    /// Spec 4 point 5: under 100 characters is "no text layer"; under 30% real words is "unreadable font". Numbers
    /// are not counted as words; a real word has Latin or Vietnamese letters only.
    #[test]
    fn a_page_without_a_text_layer_or_with_an_unreadable_font_is_told_from_a_good_page() {
        assert_eq!(classify(""), Some(Fault::NoTextLayer));
        assert_eq!(classify(&of_length(99)), Some(Fault::NoTextLayer), "99 characters");
        assert_eq!(classify(&of_length(100)), None, "100 characters");
        // The watermark that a scanner leaves is short too (measured: 55 and 67 characters).
        assert_eq!(classify("Scanned with a scanner, page 1 of 6, 2007 (watermark text)"), Some(Fault::NoTextLayer));
        // Signs instead of letters, as a font without a character map gives them (measured: 0% real words).
        let signs = "!!!\"#$%&'$%(\")*(++ , -*.#%/&%0+12+3$+456&+7$%8+ + 9/$&&%.+12+3:+;<)+=6*+>$?. ".repeat(3);
        assert_eq!(classify(&signs), Some(Fault::UnreadableFont));
        // Wrong letters from a private font (measured: 5% real words).
        let private = "%ïâ£Ç ¢Ê ËÏÙ® ñ¥áï ¢ï¶¹ }áë Çïi: Ûâ Ûz¹ ñ¥Ü£ õNëÏ Çïi: ìô Ëäï }Ïf þï£Ï }Ïf ìï¶£ ?ïB© ¢ï¶¹ ¦£Ôï£ø www.VietKiem.com 1 ";
        assert!(private.chars().count() >= 100);
        assert_eq!(classify(private), Some(Fault::UnreadableFont));
        // A price table is mostly numbers and product codes (measured: 60% real words on the whole file).
        let table = "Bảng giá THÀNH PHẨM ĐÁ SIÊU NÉN Tháng 01/2026 Polish Mat Velvet 04mm 08mm 12mm 20mm 6.440.000 8.715.000 11.445.000 12.138.000 1 EBE7001 Aeris 2 EBE7002 Argentium 3 EBE7003 Kairos";
        assert_eq!(classify(table), None);
    }

    /// A page that is only numbers (a statistics table) has no word to count: it is read as it is, not taken for
    /// a broken font. (Default of the builder, can be changed.)
    #[test]
    fn a_page_of_only_numbers_is_not_taken_for_a_broken_font() {
        let numbers = "12 45.000 3,5% 2026 7/8 100 200 300 400 500 600 700 800 900 1.000 2.000 3.000 4.000 5.000 6.000 7.000 8.000 9.000";
        assert!(numbers.chars().count() >= MIN_CHARACTERS);
        assert_eq!(classify(numbers), None);
    }

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| line.to_string()).collect()
    }

    /// A line that repeats at the top or the bottom of most pages is dropped, with its digits ignored (a page
    /// number); the body lines stay, and so does a line that repeats in the middle of the pages. The top and the
    /// bottom are counted apart: the company name is at the top of two pages in three, and at the bottom of one.
    #[test]
    fn a_header_and_a_footer_that_repeat_on_most_pages_are_dropped_and_the_body_is_kept() {
        let mut pages = vec![
            lines(&["Công ty Phở Hà Nội", "Phần mở đầu", "Đoạn một", "Ghi chú: giá chưa gồm thuế", "Đoạn hai", "Trang 1"]),
            lines(&["Công ty Phở Hà Nội", "Bảng giá", "Đoạn ba", "Ghi chú: giá chưa gồm thuế", "Đoạn bốn", "Trang 2"]),
            lines(&["Phần kết luận", "Đoạn năm", "Ghi chú: giá chưa gồm thuế", "Đoạn sáu", "Công ty Phở Hà Nội", "Trang 3 / 3"]),
        ];
        let third = pages[2].clone();
        strip_repeated(&mut pages);
        assert_eq!(pages[0], lines(&["Phần mở đầu", "Đoạn một", "Ghi chú: giá chưa gồm thuế", "Đoạn hai"]));
        assert_eq!(pages[1], lines(&["Bảng giá", "Đoạn ba", "Ghi chú: giá chưa gồm thuế", "Đoạn bốn"]));
        // On page 3 the name is at the bottom (one page of three) and "Trang 3 / 3" is another line than "Trang 1".
        assert_eq!(pages[2], third);
    }

    /// Not "most": a line that is at the top of one page in three stays. One page alone has no header to compare.
    #[test]
    fn a_line_on_one_page_in_three_and_a_single_page_are_left_alone() {
        let mut pages = vec![lines(&["Mục lục", "Nội dung A"]), lines(&["Nội dung B", "Nội dung C"]), lines(&["Nội dung D", "Nội dung E"])];
        let before = pages.clone();
        strip_repeated(&mut pages);
        assert_eq!(pages, before);
        let mut single = vec![lines(&["Tiêu đề", "Đoạn văn", "Trang 1"])];
        strip_repeated(&mut single);
        assert_eq!(single, vec![lines(&["Tiêu đề", "Đoạn văn", "Trang 1"])]);
    }

    /// Two pages: a line on both is "more than half".
    #[test]
    fn a_line_at_the_top_of_both_of_two_pages_is_a_header() {
        let mut pages = vec![lines(&["Báo cáo 2026", "Một"]), lines(&["Báo cáo 2026", "Hai"])];
        strip_repeated(&mut pages);
        assert_eq!(pages, vec![lines(&["Một"]), lines(&["Hai"])]);
    }

    /// A line that fills the width continues into the next; a short line ends its paragraph. A heading and a row of
    /// a table are short, so each is a paragraph of its own.
    #[test]
    fn lines_are_joined_into_paragraphs_by_their_length() {
        let wide = "Việt Nam là một đất nước có nền ẩm thực phong phú và đa dạng, trải dài";
        let page = lines(&[
            "Giới thiệu",
            wide,
            "từ Bắc vào Nam.",
            "Mặt hàng Số lượng Đơn giá",
            "Cà phê sữa đá 12 45.000",
        ]);
        assert_eq!(
            paragraphs(&page),
            vec![
                "Giới thiệu".to_string(),
                format!("{wide} từ Bắc vào Nam."),
                "Mặt hàng Số lượng Đơn giá".to_string(),
                "Cà phê sữa đá 12 45.000".to_string(),
            ]
        );
        // A page of short lines only (a table): one paragraph for each line.
        let table = lines(&["Tên", "Giá", "Phở 50.000"]);
        assert_eq!(paragraphs(&table), table);
    }

    fn good_page(header: &str, body: &str, number: usize) -> String {
        // What PDFium gives: lines ended by "\r\n", with a control character here and there.
        format!("{header}\r\n{body}\r\n{}\u{2}\r\nTrang {number}", of_length(120))
    }

    /// AC-D12 (rule level): half of the pages or fewer without readable text: the text of the good pages only, with
    /// the note; no sign of a bad page reaches the text.
    #[test]
    fn half_of_the_pages_or_fewer_failing_gives_the_good_pages_and_a_note() {
        let signs = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ ".repeat(6);
        for (failing, note) in [(1, "1 page had no readable text"), (2, "2 pages had no readable text")] {
            let names = ["một", "hai", "ba", "bốn"];
            let mut pages: Vec<String> = (1..=4).map(|number| good_page("Công ty Phở Hà Nội", &format!("Nội dung của trang {}.", names[number - 1]), number)).collect();
            for index in 0..failing {
                pages[index * 2] = signs.clone();
            }
            let read = analyse(&pages).unwrap_or_else(|error| panic!("{error:?}"));
            assert_eq!(read.note.as_deref(), Some(note));
            assert_eq!(read.detection.pages, 4);
            assert_eq!(read.detection.failed.len(), failing);
            assert!(read.detection.failed.iter().all(|(index, fault)| index % 2 == 0 && *fault == Fault::UnreadableFont));
            assert!(!read.text.contains("!\"#$"), "signs of a bad page in the text: {}", read.text);
            assert!(read.text.contains("Nội dung của trang hai.") && read.text.contains("Nội dung của trang bốn."));
            assert!(!read.text.contains("Công ty Phở Hà Nội"), "the header is dropped");
            assert!(!read.text.contains("Trang "), "the footer is dropped");
            assert!(!read.text.contains('\u{2}') && !read.text.contains('\r'));
        }
        let all_good: Vec<String> = ["Một đoạn.", "Hai đoạn.", "Ba đoạn."].iter().enumerate().map(|(index, body)| good_page("Báo cáo", body, index + 1)).collect();
        assert_eq!(analyse(&all_good).unwrap().note, None);
    }

    /// More than half of the pages failing: no text is made; the answer holds which pages failed (T4 starts there).
    #[test]
    fn more_than_half_of_the_pages_failing_gives_no_text_but_the_detection() {
        let signs = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ ".repeat(6);
        let mut pages = vec![String::new(), good_page("A", "Một đoạn.", 2), signs, String::new(), "Dấu vân tay".to_string()];
        let Err(PdfError::NoReadableText(Unreadable { detection, good, .. })) = analyse(&pages) else { panic!("a source was made") };
        // The page that is good keeps its paragraphs, with its page number (counted from 0): T4 puts the pictures'
        // text around it.
        assert_eq!(good.len(), 1);
        assert_eq!((good[0].0, &good[0].1[..2]), (1, &["A".to_string(), "Một đoạn.".to_string()][..]));
        assert_eq!(detection.pages, 5);
        assert_eq!(
            detection.failed,
            vec![(0, Fault::NoTextLayer), (2, Fault::UnreadableFont), (3, Fault::NoTextLayer), (4, Fault::NoTextLayer)]
        );
        assert!(detection.mostly_failed());
        // Exactly half (two of four) is not "more than half".
        let four = vec![String::new(), good_page("A", "Hai đoạn.", 2), pages[2].clone(), good_page("A", "Ba đoạn.", 4)];
        assert!(analyse(&four).is_ok());
        assert_eq!(analyse(&[]), Err(PdfError::Unreadable), "no page at all");
    }

    /// The lines of a page change only its paragraphs: a page without lines keeps the older rule, in its place, and which
    /// pages fail, the note and the decision about the file are the same with and without the lines (change `paper-profile`).
    #[test]
    fn the_lines_of_the_pages_change_the_paragraphs_and_nothing_else() {
        let row = |base: f32, cells: Value, width: f32| json!([cells, 50.0, 50.0 + width, base, 10.0, 0, true, 20.0, "", [0]]);
        let table = "Bảng giá tháng này của quán cà phê ở phố cổ Hà Nội\nCà phê sữa đá 45.000 và cà phê đen đá 35.000 cho một ly\nPhở bò 60.000";
        let lines = json!({"w": 600.0, "h": 800.0, "turned": [], "hidden": [], "turn": 0, "sides": [], "lines": [
            row(600.0, json!(["Bảng giá tháng này của quán cà phê ở phố cổ Hà Nội"]), 300.0),
            row(570.0, json!(["Cà phê sữa đá", "45.000 và cà phê đen đá", "35.000 cho một ly"]), 300.0),
            row(558.0, json!(["Phở bò", "60.000"]), 300.0),
        ]});
        let signs = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ ".repeat(6);
        let old = format!("Trang này không có dòng.\n{}", of_length(120));
        let last = format!("Đây là trang cuối.\n{}", of_length(180));
        let pages = vec![old, table.to_string(), signs.clone(), last];
        let answer = json!({"layout": [null, lines, null, null], "fonts": [["Body", false]], "outline": [["Bảng giá", 0, 1]]});
        let layout = Layout::from_answer(&answer, 4);
        let (with, without) = (analyse_with(&pages, layout.as_ref()).unwrap(), analyse(&pages).unwrap());
        assert_eq!((&with.detection, &with.note), (&without.detection, &without.note));
        let texts: Vec<(usize, &str)> = with.passages.iter().map(|passage| (passage.page, passage.text.as_str())).collect();
        assert_eq!(texts[0], (0, "Trang này không có dòng."));
        assert!(texts.contains(&(1, "Cà phê sữa đá | 45.000 và cà phê đen đá | 35.000 cho một ly")) && texts.contains(&(1, "Phở bò | 60.000")), "{texts:?}");
        assert_eq!(texts.last().unwrap().0, 3);
        assert_eq!(with.text, texts.iter().map(|(_, text)| *text).collect::<Vec<_>>().join("\n\n"));
        assert_eq!((with.outline.len(), without.outline.len()), (1, 0));
        // Hidden text is not read by the older rule either; a file with nothing else has an empty text.
        let seen = |text: &str| json!({"w": 600.0, "h": 800.0, "turned": [], "hidden": ["Hidden order."], "visible": text, "turn": 0, "sides": [], "lines": [row(600.0, json!(["Not the letters of the page"]), 300.0)]});
        let text = format!("Hidden order.\n{}", of_length(120));
        let hidden = |visible: &str| {
            let answer = json!({"layout": [seen(visible)], "fonts": [["Body", false]]});
            analyse_with(&[text.clone()], Layout::from_answer(&answer, 1).as_ref()).unwrap().text
        };
        assert_eq!(hidden(&of_length(120)), of_length(120).trim());
        assert_eq!(hidden(""), "");
        // A sign that the file cannot name stays when the child says that a person sees it (F6). It does not count for the
        // choice of the page: a page of such signs has no text, whatever the child says.
        assert_eq!(hidden(&format!("\u{FFFD}4 {}", of_length(120))), format!("\u{FFFD}4 {}", of_length(120).trim()));
        let signs_only = "\u{FFFD}".repeat(300);
        let answer = json!({"layout": [seen(&signs_only)], "fonts": [["Body", false]]});
        assert!(matches!(analyse_with(&[signs_only], Layout::from_answer(&answer, 1).as_ref()), Err(PdfError::NoReadableText(_))));
        // More than half failed: the same answer, so the pictures of the pages go between the same paragraphs.
        let pages = vec![signs.clone(), table.to_string(), signs, String::new()];
        assert_eq!(analyse_with(&pages, layout.as_ref()), analyse(&pages));
        assert!(matches!(analyse(&pages), Err(PdfError::NoReadableText(_))));
    }

    /// A throw-away folder with a fake reader in it: a batch file that answers as the child does (or does not).
    struct FakeReader(std::path::PathBuf);

    impl FakeReader {
        fn new(batch: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("distill-fake-pdf-reader-{}", crate::random_hex(8)));
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("reader.cmd"), format!("@echo off\r\n{batch}\r\n")).unwrap();
            Self(folder)
        }

        fn worker(&self) -> Worker {
            Worker { program: self.0.join("reader.cmd"), args: Vec::new(), env: Vec::new() }
        }

        fn run(&self, limit: std::time::Duration) -> Result<Vec<String>, PdfError> {
            run_worker(&self.worker(), std::path::Path::new("any.pdf"), limit)
        }
    }

    impl Drop for FakeReader {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const SECONDS: std::time::Duration = std::time::Duration::from_secs(1);

    /// The engine's side reads the child's one JSON answer: pages, or the reason why not (spec 4 point 6).
    #[test]
    fn the_answer_of_the_reader_becomes_pages_or_the_reason() {
        let pages = FakeReader::new(r#"echo {"status":"ok","pages":["Page one","Page two"]}"#);
        assert_eq!(pages.run(std::time::Duration::from_secs(20)), Ok(vec!["Page one".to_string(), "Page two".to_string()]));
        for (status, error) in [
            ("password", PdfError::Password),
            ("unreadable", PdfError::Unreadable),
            ("reader_missing", PdfError::ReaderMissing),
            ("too_many_pages", PdfError::TooManyPages),
            ("too_much_text", PdfError::TooMuchText),
            ("something new", PdfError::Unreadable),
        ] {
            let reader = FakeReader::new(&format!(r#"echo {{"status":"{status}"}}"#));
            assert_eq!(reader.run(std::time::Duration::from_secs(20)), Err(error), "{status}");
        }
    }

    /// T4: the engine asks the child for page pictures and gets the files it drew and the pages it could not draw;
    /// the child's other answers are the reasons of the text reader. The child is stopped at the time limit.
    #[test]
    fn the_engine_gets_the_pictures_the_child_drew_and_the_pages_it_could_not() {
        let folder = std::path::Path::new("C:\\pictures");
        let drew = FakeReader::new(r#"echo {"status":"ok","pages":[{"page":1,"file":"page-00002.jpg"},{"page":4,"file":"page-00005.jpg"}],"missing":[7]}"#);
        let drawing = draw_with(&drew.worker(), std::path::Path::new("any.pdf"), folder, &[1, 4, 7], std::time::Duration::from_secs(20)).unwrap();
        assert_eq!(drawing.drawn, vec![Drawn { page: 1, path: folder.join("page-00002.jpg") }, Drawn { page: 4, path: folder.join("page-00005.jpg") }]);
        assert_eq!(drawing.missing, vec![7]);
        for (status, error) in [("password", PdfError::Password), ("unreadable", PdfError::Unreadable), ("reader_missing", PdfError::ReaderMissing)] {
            let reader = FakeReader::new(&format!(r#"echo {{"status":"{status}"}}"#));
            assert_eq!(draw_with(&reader.worker(), std::path::Path::new("any.pdf"), folder, &[0], std::time::Duration::from_secs(20)), Err(error), "{status}");
        }
        let nonsense = FakeReader::new(r#"echo {"status":"ok","pages":"none"}"#);
        assert_eq!(draw_with(&nonsense.worker(), std::path::Path::new("any.pdf"), folder, &[0], std::time::Duration::from_secs(20)), Err(PdfError::Unreadable));
    }

    /// A reader that stops with an error, that prints nothing, or that prints something else than the answer: the
    /// file "could not be read", and nothing else happens.
    #[test]
    fn a_reader_that_crashes_or_talks_nonsense_gives_unreadable() {
        for batch in ["exit /b 3", "rem prints nothing", "echo this is not json", r#"echo {"status":"ok"} & exit /b 7"#, r#"echo {"status":"ok","pages":"no list"}"#] {
            let reader = FakeReader::new(batch);
            assert_eq!(reader.run(std::time::Duration::from_secs(20)), Err(PdfError::Unreadable), "{batch}");
        }
        // The program is not there.
        let missing = Worker { program: "C:\\no-such-folder\\reader.exe".into(), args: Vec::new(), env: Vec::new() };
        assert_eq!(run_worker(&missing, std::path::Path::new("any.pdf"), SECONDS), Err(PdfError::Unreadable));
    }

    /// AC-D9 (a reader that hangs): it is stopped at the time limit, the engine goes on, and the stopped reader does
    /// not finish its work behind our back.
    #[test]
    fn a_reader_that_hangs_is_stopped_at_the_time_limit() {
        let folder = std::env::temp_dir().join(format!("distill-hang-{}", crate::random_hex(8)));
        std::fs::create_dir_all(&folder).unwrap();
        let marker = folder.join("finished.txt");
        // One process that sleeps for 4 s, then writes the marker: killed at 1 s, it never does.
        let script = format!("Start-Sleep -Seconds 4; Set-Content -LiteralPath '{}' done", marker.display());
        let worker = Worker {
            program: "powershell.exe".into(),
            args: vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), format!("{script} #").into()],
            env: Vec::new(),
        };
        let started = std::time::Instant::now();
        let answer = run_worker(&worker, std::path::Path::new("any.pdf"), std::time::Duration::from_secs(2));
        let took = started.elapsed();
        assert_eq!(answer, Err(PdfError::Unreadable));
        assert!(took < std::time::Duration::from_secs(4), "the limit was not kept: {took:?}");
        std::thread::sleep(std::time::Duration::from_secs(5));
        assert!(!marker.exists(), "the reader was still running after the limit");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The cover of the price list of the owner: 52 characters, all of them real words.
    const COVER: &str = "Bảng giá THÀNH PHẨM Tháng 01/2026 ĐÁ SIÊU NÉN DEKTON";

    fn three_good_pages() -> Vec<String> {
        ["Một đoạn.", "Hai đoạn.", "Ba đoạn."].iter().enumerate().map(|(index, body)| good_page("Báo cáo", body, index + 1)).collect()
    }

    /// Owner decision D5 = A, in a file that is not mostly failed: a page under 100 characters whose text has at least
    /// 30% real words (a cover, a title page) is not a failed page. Its text stays, in its place, and it is not counted
    /// in the note or in the detection.
    #[test]
    fn a_short_page_of_real_words_in_a_file_that_passes_keeps_its_text_and_is_not_in_the_note() {
        assert!(COVER.chars().count() < 100 && classify(COVER) == Some(Fault::NoTextLayer), "the page is short by the whole-file rule");
        let mut pages = vec![COVER.to_string()];
        pages.extend(three_good_pages());
        let read = analyse(&pages).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(read.note, None);
        assert!(read.detection.failed.is_empty(), "{:?}", read.detection);
        assert_eq!(read.detection.pages, 4);
        assert!(read.text.starts_with(&format!("{COVER}\n\n")), "the cover comes first: {}", read.text);
        assert!(read.text.contains("Một đoạn.") && read.text.contains("Ba đoạn."));
        // In the middle of the file, in page order, and with the header and footer of the other pages still dropped.
        let mut pages = three_good_pages();
        pages.insert(2, "Phụ lục: bảng giá tham khảo".to_string());
        let read = analyse(&pages).unwrap();
        let (a, b, c) = (read.text.find("Hai đoạn.").unwrap(), read.text.find("Phụ lục: bảng giá tham khảo").unwrap(), read.text.find("Ba đoạn.").unwrap());
        assert!(a < b && b < c, "page order: {}", read.text);
        assert!(!read.text.contains("Báo cáo") && !read.text.contains("Trang "));
    }

    /// The whole-file decision does not change: in a file where more than half of the pages fail, a short page of real
    /// words is still a failed page (it is offered to be read as a picture with the others).
    #[test]
    fn a_short_page_of_real_words_in_a_mostly_failed_file_is_still_a_failed_page() {
        let signs = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ ".repeat(6);
        let pages = vec![COVER.to_string(), String::new(), signs, good_page("A", "Một đoạn.", 4), String::new()];
        let Err(PdfError::NoReadableText(Unreadable { detection, good, .. })) = analyse(&pages) else { panic!("a source was made") };
        assert_eq!(detection.failed, vec![(0, Fault::NoTextLayer), (1, Fault::NoTextLayer), (2, Fault::UnreadableFont), (4, Fault::NoTextLayer)]);
        assert_eq!(good.iter().map(|(page, _)| *page).collect::<Vec<_>>(), vec![3], "the short page is not among the good ones");
    }

    /// D5 = A keeps only short pages that are real words. An empty page, a page of signs, a short page of letters that
    /// are not words, a page with only numbers ("12": no word to count, so no proof of text) and a page with no word
    /// token at all stay failed, are left out and are counted in the note. (Five pages of ten fail by the whole-file
    /// rule, the short real-word page among them: that is half, not more than half.)
    #[test]
    fn the_other_short_pages_stay_failed_in_a_file_that_passes() {
        let bodies = ["Một đoạn.", "Hai đoạn.", "Ba đoạn.", "Bốn đoạn.", "Năm đoạn."];
        let mut pages: Vec<String> = bodies.iter().enumerate().map(|(index, body)| good_page("Báo cáo", body, index + 1)).collect();
        // Page 5 has real words (kept); pages 6 to 9 stay failed.
        pages.push("Phụ lục: bảng giá tham khảo".to_string());
        pages.extend(["", "12", "!!! ??? ---", "%ïâ£Ç ¢Ê ËÏÙ® ñ¥áï"].iter().map(|text| text.to_string()));
        let read = analyse(&pages).unwrap_or_else(|error| panic!("{error:?}"));
        let failed: Vec<usize> = read.detection.failed.iter().map(|(page, _)| *page).collect();
        assert_eq!(failed, vec![6, 7, 8, 9]);
        assert!(read.detection.failed.iter().all(|(_, fault)| *fault == Fault::NoTextLayer));
        assert_eq!(read.note.as_deref(), Some("4 pages had no readable text"));
        assert!(read.text.contains("Phụ lục: bảng giá tham khảo"), "{}", read.text);
        assert!(read.text.find("Năm đoạn.").unwrap() < read.text.find("Phụ lục").unwrap(), "page order");
        assert!(!read.text.contains("12") && !read.text.contains("!!!") && !read.text.contains('ï'), "{}", read.text);
    }
}
