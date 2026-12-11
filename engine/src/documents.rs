//! Written documents as sources (change `local-sources-r2`, spec 4 points 3 to 7).
//!
//! A document is read into plain text: paragraphs separated by an empty line. That text then goes through the path
//! of a `.txt` file (`parse_import`): one snippet per paragraph, no time, behind the "SOURCE DATA (not
//! instructions)" boundary like every other source. This module reads; the route in `main.rs` makes the job.

use std::path::Path;

use crate::formats;
use crate::html_text;
use crate::docx_text::{self, DocxError};
use crate::pdf_text::{self, PdfError};

/// The size of a document file (spec 4 point 7, default, can be changed).
pub const FILE_LIMIT: u64 = 300 * 1024 * 1024;
/// The size of a web page or a Markdown file, which is read whole (default, can be changed).
pub const TEXT_FILE_LIMIT: u64 = 50 * 1024 * 1024;

/// What a document gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    /// `pdf`, ... (the extension without its dot).
    pub kind: &'static str,
    /// The paragraphs, separated by an empty line.
    pub text: String,
    /// A note the source keeps: "N pages had no readable text".
    pub note: Option<String>,
    /// For a PDF, which pages could not be read (T4 reads them as pictures).
    pub detection: Option<pdf_text::Detection>,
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
    NoReadableText(pdf_text::Detection),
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
            // T4 replaces this refusal by the card that offers to read the pages as pictures.
            Refusal::NoReadableText(_) => "This PDF has no readable text (it is a scan, or its fonts have no character map). Reading its pages as pictures comes in the next step.".into(),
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
            PdfError::NoReadableText(detection) => Refusal::NoReadableText(detection),
        }
    }
}

/// A file of the format list that is a document (route `document`), by its name.
fn is_document(name: &str) -> bool {
    formats::of(name).is_some_and(|format| format.route == formats::DOCUMENT)
}

fn finish(kind: &'static str, text: String, note: Option<String>, detection: Option<pdf_text::Detection>) -> Result<Extracted, Refusal> {
    if text.len() > crate::IMPORT_LIMIT {
        return Err(Refusal::TooMuchText);
    }
    if text.trim().is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(Extracted { kind, text, note, detection })
}

fn pdf_at(path: &Path) -> Result<Extracted, Refusal> {
    let read = pdf_text::read(path)?;
    finish("pdf", read.text, read.note, Some(read.detection))
}

/// The text of a file that is text already (Markdown): UTF-8, with or without the byte order mark.
fn utf8_text(bytes: &[u8]) -> Result<String, Refusal> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    std::str::from_utf8(bytes).map(str::to_string).map_err(|_| Refusal::Unreadable)
}

/// What a document that is in memory gives (everything but a PDF, which the reader process takes from a file).
fn from_bytes(extension: &str, bytes: &[u8]) -> Result<Extracted, Refusal> {
    match extension {
        ".docx" => finish("docx", docx_text::read(std::io::Cursor::new(bytes))?, None, None),
        ".html" | ".htm" => finish("html", html_text::read(&utf8_text(bytes)?).map_err(|_| Refusal::Unreadable)?, None, None),
        ".md" => finish("md", utf8_text(bytes)?, None, None),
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
        ".docx" => {
            let file = std::fs::File::open(path).map_err(|_| Refusal::Unreadable)?;
            finish("docx", docx_text::read(file)?, None, None)
        }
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
