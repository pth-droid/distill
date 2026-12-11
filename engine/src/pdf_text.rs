//! The text of a PDF (change `local-sources-r2`, task T1).
//!
//! PDFium reads the file in a separate child process of the engine (the engine's own executable with the hidden
//! switch `--pdf-text`), with a time limit, so a crash or a hang in a damaged PDF cannot stop the engine. The child
//! gives back the text of each page; this module then decides, page by page, whether the text is readable, removes
//! the header and footer lines that repeat, and joins the lines into paragraphs.

use serde_json::{json, Value};

/// Why a page gave no readable text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Under 100 characters: a scanned page has a picture and no text.
    NoTextLayer,
    /// Under 30% real words: the font has no character map, so the reader gets signs instead of letters.
    UnreadableFont,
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

/// What the text of a PDF gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfText {
    /// The paragraphs of the good pages, in order, separated by an empty line.
    pub text: String,
    /// "N pages had no readable text" when some pages failed.
    pub note: Option<String>,
    pub detection: Detection,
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
    /// More than half of the pages have no readable text.
    NoReadableText(Detection),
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

/// The text of the pages that the reader found (one text for each page, as PDFium gives it): the pages that cannot
/// be read are found and left out, the header and footer lines that repeat are dropped, and the rest becomes
/// paragraphs. More than half of the pages failing gives no text, only the detection.
pub fn analyse(pages: &[String]) -> Result<PdfText, PdfError> {
    if pages.is_empty() {
        return Err(PdfError::Unreadable);
    }
    let cleaned: Vec<String> = pages.iter().map(|page| clean_page(page)).collect();
    let failed: Vec<(usize, Fault)> = cleaned.iter().enumerate().filter_map(|(index, page)| classify(page).map(|fault| (index, fault))).collect();
    let detection = Detection { pages: cleaned.len(), failed };
    if detection.mostly_failed() {
        return Err(PdfError::NoReadableText(detection));
    }
    let mut good: Vec<Vec<String>> = cleaned
        .iter()
        .enumerate()
        .filter(|(index, _)| !detection.failed.iter().any(|(bad, _)| bad == index))
        .map(|(_, page)| lines_of(page))
        .collect();
    strip_repeated(&mut good);
    let paragraphs: Vec<String> = good.iter().flat_map(|lines| paragraphs(lines)).collect();
    if paragraphs.is_empty() {
        return Err(PdfError::NoReadableText(detection));
    }
    let note = match detection.failed.len() {
        0 => None,
        1 => Some("1 page had no readable text".to_string()),
        count => Some(format!("{count} pages had no readable text")),
    };
    Ok(PdfText { text: paragraphs.join("\n\n"), note, detection })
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

/// `pdfium.dll`: the file named by `DISTILL_PDFIUM` (when that variable is set, only that file counts), otherwise
/// the one next to this executable.
fn pdfium_library() -> Option<std::path::PathBuf> {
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
    if args.next().as_deref() != Some(std::ffi::OsStr::new(WORKER_SWITCH)) {
        return;
    }
    let answer = match args.next() {
        Some(path) => pages_of(std::path::Path::new(&path)),
        None => json!({"status": "unreadable"}),
    };
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(answer.to_string().as_bytes());
    let _ = out.flush();
    std::process::exit(0);
}

/// `{"status": "ok", "pages": [text of page 1, ...]}` or `{"status": <why not>}`: `password`, `unreadable`,
/// `reader_missing`, `too_many_pages`, `too_much_text`.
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
    let mut total = 0usize;
    let mut pages = Vec::with_capacity(count);
    for index in 0..count {
        // A page that cannot be loaded gives no text: it is found as a page without a text layer.
        let text = document
            .pages()
            .get(index as u16)
            .ok()
            .and_then(|page| page.text().ok().map(|text| text.all()))
            .unwrap_or_default();
        total += text.len();
        if total > crate::IMPORT_LIMIT {
            return json!({"status": "too_much_text"});
        }
        pages.push(text);
    }
    json!({"status": "ok", "pages": pages})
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

/// The most that the engine reads from the child's answer: three times the text limit covers the escapes of JSON.
const MAX_ANSWER: u64 = 3 * crate::IMPORT_LIMIT as u64;

/// Runs the child on a PDF and returns the text of each page. The child is stopped at the time limit. A child that
/// cannot start, that ends with an error, or whose answer is not the expected one gives `Unreadable`: the file
/// "could not be read", and the engine goes on.
pub fn run_worker(worker: &Worker, file: &std::path::Path, limit: std::time::Duration) -> Result<Vec<String>, PdfError> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut command = Command::new(&worker.program);
    command.args(&worker.args).arg(file).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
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
        Some("ok") => answer["pages"]
            .as_array()
            .map(|pages| pages.iter().map(|page| page.as_str().unwrap_or_default().to_string()).collect())
            .ok_or(PdfError::Unreadable),
        Some("password") => Err(PdfError::Password),
        Some("reader_missing") => Err(PdfError::ReaderMissing),
        Some("too_many_pages") => Err(PdfError::TooManyPages),
        Some("too_much_text") => Err(PdfError::TooMuchText),
        _ => Err(PdfError::Unreadable),
    }
}

/// Tests only: the reader that `read` starts (and its time limit) in place of the engine's own executable, so that a
/// test through the route can use a reader that hangs. The guard puts the engine's own reader back.
#[cfg(test)]
static TEST_WORKER: std::sync::Mutex<Option<(Worker, std::time::Duration)>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub struct TestWorker;

#[cfg(test)]
impl TestWorker {
    pub fn set(&self, worker: Worker, limit: std::time::Duration) {
        *TEST_WORKER.lock().unwrap() = Some((worker, limit));
    }
}

#[cfg(test)]
impl Drop for TestWorker {
    fn drop(&mut self) {
        *TEST_WORKER.lock().unwrap() = None;
    }
}

/// The text of a PDF on disk: read by the child process, then checked page by page (see `analyse`).
pub fn read(file: &std::path::Path) -> Result<PdfText, PdfError> {
    #[cfg(test)]
    {
        let chosen = TEST_WORKER.lock().unwrap().clone();
        if let Some((worker, limit)) = chosen {
            return analyse(&run_worker(&worker, file, limit)?);
        }
    }
    analyse(&run_worker(&Worker::engine(), file, READ_LIMIT)?)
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
        let Err(PdfError::NoReadableText(detection)) = analyse(&pages) else { panic!("a source was made") };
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
}
