//! Written documents as sources (change `local-sources-r2`, spec 4 points 3 to 7).
//!
//! A document is read into plain text: paragraphs separated by an empty line. That text then goes through the path
//! of a `.txt` file (`parse_import`): one snippet per paragraph, no time, behind the "SOURCE DATA (not
//! instructions)" boundary like every other source. This module reads; the route in `main.rs` makes the job.

use std::path::Path;

use crate::formats;
use crate::html_text;
use crate::docx_text::{self, DocxError};
use crate::pdf_layout::Entry;
use crate::pdf_text::{self, PdfError};
use crate::sections::Paragraph;

/// The size of a document file (spec 4 point 7, default, can be changed).
pub const FILE_LIMIT: u64 = 300 * 1024 * 1024;
/// The size of a web page or a Markdown file, which is read whole (default, can be changed).
pub const TEXT_FILE_LIMIT: u64 = 50 * 1024 * 1024;

/// What a document gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Extracted {
    /// `pdf`, ... (the extension without its dot).
    pub kind: &'static str,
    /// The paragraphs, separated by an empty line.
    pub text: String,
    /// The same paragraphs, each with its place, its style and its level, and the outline of the file: the sections of the
    /// document come from them (`sections`).
    pub paragraphs: Vec<Paragraph>,
    pub outline: Vec<Entry>,
    /// A note the source keeps: "N pages had no readable text".
    pub note: Option<String>,
    /// For a PDF, which pages could not be read (T4 reads them as pictures).
    pub detection: Option<pdf_text::Detection>,
    /// The title that the file names in its own data, as it is written there (`sections::title_of_document` judges it).
    pub title: Option<String>,
}

/// Why a document gave no source. `message` is what the person reads; `status` is the HTTP status of the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Password,
    Unreadable,
    ReaderMissing,
    TooManyPages,
    TooMuchText,
    /// The file is over the limit of its kind (the limit, in bytes).
    TooLarge(u64),
    /// The document has no text at all (an empty page, a Word file with only pictures).
    Empty,
    /// A PDF where more than half of the pages have no readable text.
    NoReadableText(pdf_text::Unreadable),
    /// The extension is not a document kind of the format list.
    NotADocument,
}

impl Refusal {
    pub fn status(&self) -> u16 {
        match self {
            Refusal::ReaderMissing => 503,
            Refusal::TooManyPages | Refusal::TooMuchText | Refusal::TooLarge(_) => 413,
            _ => 422,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Refusal::Password => "This PDF is protected with a password.".into(),
            Refusal::Unreadable => "This file could not be read.".into(),
            Refusal::ReaderMissing => "The PDF reader is missing. Reinstall Distill.".into(),
            Refusal::TooManyPages => "This PDF has more than 2,000 pages. The limit is 2,000 pages.".into(),
            Refusal::TooMuchText => format!("The text of this document is more than {} MB. The limit is {} MB.", crate::IMPORT_LIMIT / 1024 / 1024, crate::IMPORT_LIMIT / 1024 / 1024),
            Refusal::TooLarge(limit) => format!("This document is too large. The limit is {} MB.", limit / 1024 / 1024),
            Refusal::Empty => "This document has no text to read.".into(),
            // A PDF without readable text makes a job that reads its pages as pictures (T4); this is the answer only when
            // there is no failed page to read.
            Refusal::NoReadableText(_) => "This file could not be read.".into(),
            Refusal::NotADocument => "This kind of file is not a document.".into(),
        }
    }
}

impl From<DocxError> for Refusal {
    fn from(error: DocxError) -> Self {
        match error {
            DocxError::Unreadable => Refusal::Unreadable,
            DocxError::TooMuchText => Refusal::TooMuchText,
        }
    }
}

impl From<PdfError> for Refusal {
    fn from(error: PdfError) -> Self {
        match error {
            PdfError::Password => Refusal::Password,
            PdfError::Unreadable => Refusal::Unreadable,
            PdfError::ReaderMissing => Refusal::ReaderMissing,
            PdfError::TooManyPages => Refusal::TooManyPages,
            PdfError::TooMuchText => Refusal::TooMuchText,
            PdfError::NoReadableText(unreadable) => Refusal::NoReadableText(unreadable),
        }
    }
}

/// A file of the format list that is a document (route `document`), by its name.
fn is_document(name: &str) -> bool {
    formats::of(name).is_some_and(|format| format.route == formats::DOCUMENT)
}

/// Paragraphs that have a level when they are headings, and no page.
fn leveled(paragraphs: Vec<(String, Option<usize>)>) -> Vec<Paragraph> {
    paragraphs.into_iter().map(|(text, heading)| Paragraph { text, heading, ..Paragraph::default() }).collect()
}

fn finish(kind: &'static str, paragraphs: Vec<Paragraph>, outline: Vec<Entry>, note: Option<String>, detection: Option<pdf_text::Detection>) -> Result<Extracted, Refusal> {
    let text = paragraphs.iter().map(|paragraph| paragraph.text.as_str()).collect::<Vec<_>>().join("\n\n");
    if text.len() > crate::IMPORT_LIMIT {
        return Err(Refusal::TooMuchText);
    }
    if text.trim().is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(Extracted { kind, text, paragraphs, outline, note, detection, title: None })
}

fn pdf_at(path: &Path) -> Result<Extracted, Refusal> {
    let read = pdf_text::read(path)?;
    let extracted = finish("pdf", read.passages.iter().map(Paragraph::from).collect(), read.outline, read.note, Some(read.detection))?;
    Ok(Extracted { title: read.title, ..extracted })
}

/// A Word file, in memory or on disk.
fn word<R: std::io::Read + std::io::Seek>(mut source: R) -> Result<Extracted, Refusal> {
    let title = docx_text::title(&mut source);
    let extracted = finish("docx", leveled(docx_text::paragraphs(source)?), Vec::new(), None, None)?;
    Ok(Extracted { title, ..extracted })
}

fn web_page(text: &str) -> Result<Extracted, Refusal> {
    let extracted = finish("html", leveled(html_text::paragraphs(text).map_err(|_| Refusal::Unreadable)?), Vec::new(), None, None)?;
    Ok(Extracted { title: html_text::title(text), ..extracted })
}

/// The text of a file that is text already (Markdown): UTF-8, with or without the byte order mark.
fn utf8_text(bytes: &[u8]) -> Result<String, Refusal> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    std::str::from_utf8(bytes).map(str::to_string).map_err(|_| Refusal::Unreadable)
}

/// The paragraphs of a Markdown file, as they are written, each with its level when it is a heading. A heading is a
/// paragraph of its own, also when no empty line parts it from the text. In a block of code nothing is a heading.
fn markdown_paragraphs(text: &str) -> Vec<(String, Option<usize>)> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut paragraphs: Vec<(String, Option<usize>)> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let end = |current: &mut Vec<&str>, paragraphs: &mut Vec<(String, Option<usize>)>, level: Option<usize>| {
        let text = std::mem::take(current).join("\n").trim().to_string();
        if !text.is_empty() {
            paragraphs.push((text, level));
        }
    };
    let mut code: Option<&str> = None;
    for line in normalized.split('\n') {
        let small = line.trim_start();
        let fence = ["```", "~~~"].into_iter().find(|fence| small.starts_with(fence));
        let was_code = code.is_some();
        match (code, fence) {
            (Some(open), Some(fence)) if open == fence => code = None,
            (None, Some(fence)) => code = Some(fence),
            _ => {}
        }
        let signs = small.bytes().take_while(|byte| *byte == b'#').count();
        // Four spaces in front make a block of code.
        let indented = line.starts_with("    ") || line.starts_with('\t');
        if line.trim().is_empty() {
            end(&mut current, &mut paragraphs, None);
        } else if !was_code && fence.is_none() && !indented && (1..=6).contains(&signs) && small[signs..].starts_with([' ', '\t']) && !small[signs..].trim_matches(['#', ' ', '\t']).is_empty() {
            end(&mut current, &mut paragraphs, None);
            current.push(line);
            end(&mut current, &mut paragraphs, Some(signs));
        } else {
            current.push(line);
            // A title with a line of "=" or "-" under it.
            let rule = line.trim();
            if !was_code && fence.is_none() && current.len() == 2 && rule.len() >= 2 && !current[0].trim().starts_with(['-', '|', '>', '*']) {
                let level = if rule.bytes().all(|byte| byte == b'=') { Some(1) } else if rule.bytes().all(|byte| byte == b'-') { Some(2) } else { None };
                if level.is_some() {
                    end(&mut current, &mut paragraphs, level);
                }
            }
        }
    }
    end(&mut current, &mut paragraphs, None);
    paragraphs
}

/// What a document that is in memory gives (everything but a PDF, which the reader process takes from a file).
fn from_bytes(extension: &str, bytes: &[u8]) -> Result<Extracted, Refusal> {
    match extension {
        ".docx" => word(std::io::Cursor::new(bytes)),
        ".html" | ".htm" => web_page(&utf8_text(bytes)?),
        ".md" => finish("md", leveled(markdown_paragraphs(&utf8_text(bytes)?)), Vec::new(), None, None),
        _ => Err(Refusal::NotADocument),
    }
}

/// The size limit of a kind of file: a PDF or a Word file up to 300 MB (the reader does not hold it in memory); a
/// web page or a Markdown file is read whole, so it is held to 50 MB (default, can be changed).
fn file_limit(extension: &str) -> u64 {
    match extension {
        ".html" | ".htm" | ".md" => TEXT_FILE_LIMIT,
        _ => FILE_LIMIT,
    }
}

/// The text of a document on disk, read where it is and only read. Blocking: it can wait for the PDF reader.
pub fn read_file(path: &Path, name: &str) -> Result<Extracted, Refusal> {
    if !is_document(name) {
        return Err(Refusal::NotADocument);
    }
    let extension = formats::extension_of(name);
    let size = std::fs::metadata(path).map_err(|_| Refusal::Unreadable)?.len();
    if size > file_limit(&extension) {
        return Err(Refusal::TooLarge(file_limit(&extension)));
    }
    match extension.as_str() {
        ".pdf" => pdf_at(path),
        // A Word file is opened where it is and read through the zip, never held whole in memory.
        ".docx" => word(std::fs::File::open(path).map_err(|_| Refusal::Unreadable)?),
        _ => from_bytes(&extension, &std::fs::read(path).map_err(|_| Refusal::Unreadable)?),
    }
}

/// A temporary file that is removed when it goes out of scope.
struct Temporary(std::path::PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The text of a document that arrived as an upload (an ordinary browser). A PDF is written to a temporary file for
/// the reader and the file is removed after.
pub fn read_upload(bytes: &[u8], name: &str) -> Result<Extracted, Refusal> {
    if !is_document(name) {
        return Err(Refusal::NotADocument);
    }
    let extension = formats::extension_of(name);
    if bytes.len() as u64 > file_limit(&extension) {
        return Err(Refusal::TooLarge(file_limit(&extension)));
    }
    match extension.as_str() {
        ".pdf" => {
            let temporary = Temporary(std::env::temp_dir().join(format!("distill-pdf-{}.pdf", crate::random_hex(16))));
            std::fs::write(&temporary.0, bytes).map_err(|_| Refusal::Unreadable)?;
            pdf_at(&temporary.0)
        }
        _ => from_bytes(&extension, bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headings(bytes: &[u8], name: &str) -> Vec<(String, usize)> {
        let read = read_upload(bytes, name).unwrap();
        assert_eq!(read.text, read.paragraphs.iter().map(|paragraph| paragraph.text.as_str()).collect::<Vec<_>>().join("\n\n"));
        read.paragraphs.into_iter().filter_map(|paragraph| Some((paragraph.text, paragraph.heading?))).collect()
    }

    /// The heading styles of a Word file: by the name that Word keeps in English whatever its language (`u1` is "Đầu đề 1"),
    /// by the style it is based on, by an outline level, and by the usual id when the file has no list of styles.
    #[test]
    fn a_word_file_gives_the_levels_of_its_headings() {
        use crate::docx_maker::{docx, heading, p, table, zip_of};
        let styled = |style: &str, text: &str| format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>");
        let body = [
            styled("u1", "Mở đầu"),
            p("Văn bản."),
            styled("Own", "Phần của tôi"),
            "<w:p><w:pPr><w:outlineLvl w:val=\"2\"/></w:pPr><w:r><w:t>Mục nhỏ</w:t></w:r></w:p>".into(),
            styled("Plain", "Không phải tiêu đề"),
            table(&[&["Ô 1", "Ô 2"]]),
        ]
        .concat();
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let styles = format!(
            "<w:styles xmlns:w=\"{w}\"><w:style w:styleId=\"u1\"><w:name w:val=\"heading 1\"/></w:style>\
             <w:style w:styleId=\"u2\"><w:name w:val=\"heading 2\"/></w:style><w:style w:styleId=\"Own\"><w:name w:val=\"My part\"/><w:basedOn w:val=\"u2\"/></w:style>\
             <w:style w:styleId=\"Plain\"><w:name w:val=\"Normal\"/><w:pPr><w:outlineLvl w:val=\"9\"/></w:pPr></w:style></w:styles>"
        );
        let document = format!("<w:document xmlns:w=\"{w}\"><w:body>{body}</w:body></w:document>");
        let file = zip_of(&[("word/document.xml", &document), ("word/styles.xml", &styles)]);
        assert_eq!(headings(&file, "a.docx"), [("Mở đầu".into(), 1), ("Phần của tôi".into(), 2), ("Mục nhỏ".into(), 3)]);
        assert_eq!(headings(&docx(&[heading(1, "One"), p("Text"), heading(2, "Two")].concat()), "b.docx"), [("One".into(), 1), ("Two".into(), 2)]);
    }

    /// AC-P23: the title in the data of a Word file and in the head of a web page.
    #[test]
    fn a_word_file_and_a_web_page_name_their_title() {
        use crate::docx_maker::{docx, p, zip_of};
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let document = format!("<w:document xmlns:w=\"{w}\"><w:body>{}</w:body></w:document>", p("Văn bản."));
        let core = "<cp:coreProperties xmlns:cp=\"c\" xmlns:dc=\"d\"><dc:creator>Lan</dc:creator><dc:title>Nhiệt &amp; nước</dc:title></cp:coreProperties>";
        let file = zip_of(&[("word/document.xml", &document), ("docProps/core.xml", core)]);
        assert_eq!(read_upload(&file, "a.docx").unwrap().title.as_deref(), Some("Nhiệt & nước"));
        assert_eq!(read_upload(&docx(&p("Văn bản.")), "a.docx").unwrap().title, None);
        let page = "<html><head><title>Nhiệt &amp; nước</title></head><body><p>Văn bản.</p></body></html>";
        assert_eq!(read_upload(page.as_bytes(), "a.html").unwrap().title.as_deref(), Some("Nhiệt & nước"));
        assert_eq!(read_upload("<p>Văn bản.</p>".as_bytes(), "a.html").unwrap().title, None);
    }

    #[test]
    fn a_web_page_and_a_markdown_file_give_the_levels_of_their_headings() {
        let page = "<body><h1>Rang <b>cà phê</b></h1><p>Văn bản.</p><h3>Nhiệt</h3>Lời trần.<table><tr><td><h2>Ô</h2></td></tr></table></body>";
        assert_eq!(headings(page.as_bytes(), "a.html"), [("Rang cà phê".into(), 1), ("Nhiệt".into(), 3)]);
        // A heading stands alone, also without an empty line; the signs in a block of code and "#tag" are no heading.
        let text = "# Tựa\nĐoạn một\nvẫn đoạn một.\n\n```\n# not a heading\n```\n#tag\n\nKết quả\n=======\nĐoạn hai.\r\n\r\n### Nhỏ ###\r\nĐoạn ba.\n\n- một\n---\n";
        assert_eq!(headings(text.as_bytes(), "a.md"), [("# Tựa".into(), 1), ("Kết quả\n=======".into(), 1), ("### Nhỏ ###".into(), 3)]);
        let read = read_upload(text.as_bytes(), "a.md").unwrap();
        assert_eq!(read.paragraphs[1].text, "Đoạn một\nvẫn đoạn một.");
    }

    /// Spec 4 point 7: a document over 300 MB is refused from its size alone; it is not opened. (A file of that size
    /// is made by extending an empty file; no byte is written.)
    #[test]
    fn a_file_over_the_size_limit_is_refused_without_being_opened() {
        let folder = std::env::temp_dir().join(format!("distill-big-{}", crate::random_hex(8)));
        std::fs::create_dir_all(&folder).unwrap();
        let big = folder.join("big.pdf");
        std::fs::File::create(&big).unwrap().set_len(FILE_LIMIT + 1).unwrap();
        assert_eq!(read_file(&big, "big.pdf"), Err(Refusal::TooLarge(FILE_LIMIT)));
        assert_eq!(Refusal::TooLarge(FILE_LIMIT).message(), "This document is too large. The limit is 300 MB.");
        assert_eq!(Refusal::TooLarge(FILE_LIMIT).status(), 413);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The words of every refusal (spec 4 point 6) and the status of its answer.
    #[test]
    fn each_refusal_has_its_words_and_its_status() {
        assert_eq!((Refusal::Password.status(), Refusal::Password.message().as_str()), (422, "This PDF is protected with a password."));
        assert_eq!((Refusal::Unreadable.status(), Refusal::Unreadable.message().as_str()), (422, "This file could not be read."));
        assert_eq!((Refusal::ReaderMissing.status(), Refusal::ReaderMissing.message().as_str()), (503, "The PDF reader is missing. Reinstall Distill."));
        assert_eq!(Refusal::TooManyPages.message(), "This PDF has more than 2,000 pages. The limit is 2,000 pages.");
        assert_eq!(Refusal::TooManyPages.status(), 413);
        assert_eq!(Refusal::TooMuchText.message(), "The text of this document is more than 20 MB. The limit is 20 MB.");
        assert_eq!(read_file(std::path::Path::new("notes.txt"), "notes.txt"), Err(Refusal::NotADocument));
    }
}
