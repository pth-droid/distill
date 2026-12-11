//! The text of a Word file (`.docx`), change `local-sources-r2`, task T2.
//!
//! A `.docx` is a zip; the text of the body is in `word/document.xml`. The reader walks that part once and keeps the
//! paragraphs (headings and list items are paragraphs too) and the table cells, in the order of the document. A table
//! row is one paragraph with its cells apart by " | ". Text that Word keeps but does not show is left out: deleted
//! text (`w:delText`), field codes (`w:instrText`), and the copy of a drawing for old readers (`mc:Fallback`).
//! Headers, footers, footnotes and comments are other parts and are not read.

use std::io::{BufRead, BufReader, Read, Seek};

use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;
use quick_xml::NsReader;

/// The part that holds the body.
const MAIN_PART: &str = "word/document.xml";
/// The two namespaces of WordprocessingML (the usual one and the one of the strict variant).
const WORD: [&str; 2] = ["http://schemas.openxmlformats.org/wordprocessingml/2006/main", "http://purl.oclc.org/ooxml/wordprocessingml/main"];
const MARKUP_COMPATIBILITY: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
/// The most of the part that is read: a zip made to expand without end stops here.
const PART_LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxError {
    /// Not a zip, no body part, or a body that is not well-formed XML.
    Unreadable,
    /// More than the text limit.
    TooMuchText,
}

/// The paragraphs of a `.docx`, separated by an empty line.
pub fn read<R: Read + Seek>(source: R) -> Result<String, DocxError> {
    read_limited(source, PART_LIMIT)
}

/// The same, reading at most `limit` bytes of the body part (a test uses a small limit).
fn read_limited<R: Read + Seek>(source: R, limit: u64) -> Result<String, DocxError> {
    let mut archive = zip::ZipArchive::new(source).map_err(|_| DocxError::Unreadable)?;
    let part = archive.by_name(MAIN_PART).map_err(|_| DocxError::Unreadable)?;
    text_of(BufReader::new(part.take(limit)))
}

fn is_word(namespace: &ResolveResult) -> bool {
    matches!(namespace, ResolveResult::Bound(name) if WORD.contains(&name.as_ref()))
}

/// Folds the runs of spaces and line ends of a paragraph into single spaces.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where the walk through the body stands.
#[derive(Default)]
struct Walk {
    /// The paragraphs being read, the innermost last (a text box holds paragraphs inside a paragraph).
    paragraphs: Vec<String>,
    /// Where finished paragraphs go: the body, or the cell being read.
    containers: Vec<Vec<String>>,
    /// The rows of the tables being read, the innermost last.
    rows: Vec<Vec<String>>,
    /// Inside `mc:Fallback`: the depth of the elements that are skipped.
    fallback: usize,
    in_text: bool,
    /// The size of the text of the body so far.
    size: usize,
}

impl Walk {
    fn push_text(&mut self, text: &str) {
        if self.in_text {
            if let Some(paragraph) = self.paragraphs.last_mut() {
                paragraph.push_str(text);
            }
        }
    }

    fn open(&mut self, word: bool, markup: bool, name: &str, empty: bool) {
        if markup && name == "Fallback" {
            if !empty {
                self.fallback = 1;
            }
            return;
        }
        if !word {
            return;
        }
        match name {
            "p" => self.paragraphs.push(String::new()),
            "t" => self.in_text = true,
            "tab" | "br" | "cr" => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.push(' ');
                }
            }
            "noBreakHyphen" => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.push('-');
                }
            }
            "tr" => self.rows.push(Vec::new()),
            "tc" => self.containers.push(Vec::new()),
            _ => {}
        }
    }

    /// Adds a finished paragraph or row to the body or the cell being read.
    fn emit(&mut self, text: String) -> Result<(), DocxError> {
        if self.containers.len() == 1 {
            self.size += text.len() + 2;
            if self.size > crate::IMPORT_LIMIT {
                return Err(DocxError::TooMuchText);
            }
        }
        if let Some(container) = self.containers.last_mut() {
            container.push(text);
        }
        Ok(())
    }

    fn close(&mut self, word: bool, name: &str) -> Result<(), DocxError> {
        if !word {
            return Ok(());
        }
        match name {
            "t" => self.in_text = false,
            "p" => {
                let text = tidy(&self.paragraphs.pop().unwrap_or_default());
                if !text.is_empty() {
                    self.emit(text)?;
                }
            }
            "tc" => {
                if self.containers.len() > 1 {
                    let cell = self.containers.pop().unwrap_or_default().join(" ");
                    if let Some(row) = self.rows.last_mut() {
                        row.push(cell);
                    }
                }
            }
            "tr" => {
                let row = self.rows.pop().unwrap_or_default();
                if row.iter().any(|cell| !cell.is_empty()) {
                    self.emit(row.join(" | "))?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// The text of the body part (`word/document.xml`), paragraphs separated by an empty line.
pub fn text_of<R: BufRead>(source: R) -> Result<String, DocxError> {
    let mut reader = NsReader::from_reader(source);
    let mut buffer = Vec::new();
    let mut walk = Walk { containers: vec![Vec::new()], ..Walk::default() };
    // The elements still open: a body that ends inside one is cut short (a part stopped at its limit, a damaged file).
    let mut open = 0usize;
    loop {
        buffer.clear();
        let (namespace, event) = reader.read_resolved_event_into(&mut buffer).map_err(|_| DocxError::Unreadable)?;
        if walk.fallback > 0 {
            match event {
                Event::Start(_) => walk.fallback += 1,
                Event::End(_) => {
                    walk.fallback -= 1;
                    // The end of `mc:Fallback` itself closes the element that was counted when it opened.
                    if walk.fallback == 0 {
                        open = open.saturating_sub(1);
                    }
                }
                Event::Eof => return Err(DocxError::Unreadable),
                _ => {}
            }
            continue;
        }
        let word = is_word(&namespace);
        let markup = matches!(&namespace, ResolveResult::Bound(name) if name.as_ref() == MARKUP_COMPATIBILITY);
        match event {
            Event::Eof if open == 0 => break,
            Event::Eof => return Err(DocxError::Unreadable),
            Event::Start(tag) => {
                open += 1;
                walk.open(word, markup, tag.local_name().as_ref(), false)
            }
            Event::Empty(tag) => {
                walk.open(word, markup, tag.local_name().as_ref(), true);
                walk.close(word, tag.local_name().as_ref())?;
            }
            Event::End(tag) => {
                open = open.saturating_sub(1);
                walk.close(word, tag.local_name().as_ref())?
            }
            Event::Text(text) => walk.push_text(&text),
            Event::GeneralRef(reference) => match reference.resolve_char_ref() {
                Ok(Some(ch)) => walk.push_text(ch.encode_utf8(&mut [0; 4])),
                _ => {
                    if let Some(text) = resolve_xml_entity(&reference) {
                        walk.push_text(text);
                    }
                }
            },
            _ => {}
        }
    }
    let body = walk.containers.into_iter().next().unwrap_or_default();
    Ok(body.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docx_maker::{docx, p, zip_of};
    use std::io::Cursor;

    fn text_of_body(body: &str) -> Result<String, DocxError> {
        read(Cursor::new(docx(body)))
    }

    /// Entities and character references are text (`&amp;`, `&#233;`), also when they split a run; a paragraph is
    /// tidied (runs of spaces and a break become one space).
    #[test]
    fn entities_references_and_spaces_are_read_as_text() {
        let body = "<w:p><w:r><w:t>Tom &amp; Jerry &#233;t&#xE9;</w:t></w:r><w:r><w:t xml:space=\"preserve\">   hai\n  chữ </w:t><w:br/><w:t>sau</w:t></w:r></w:p>";
        assert_eq!(text_of_body(body).unwrap(), "Tom & Jerry été hai chữ sau");
    }

    /// A table inside a table cell is part of that cell; a row of empty cells gives nothing.
    #[test]
    fn a_nested_table_stays_in_its_cell_and_an_empty_row_gives_nothing() {
        let inner = "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
        let body = format!("<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Ngoài</w:t></w:r></w:p>{inner}</w:tc><w:tc><w:p><w:r><w:t>Hai</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p/></w:tc><w:tc/></w:tr></w:tbl>{}", p("Sau bảng"));
        assert_eq!(text_of_body(&body).unwrap(), "Ngoài a | b | Hai\n\nSau bảng");
    }

    /// Not a Word file: a zip without the body part, text that is not a zip, a body that is not well-formed XML.
    #[test]
    fn what_is_not_a_word_file_is_unreadable() {
        assert_eq!(read(Cursor::new(b"%PDF-1.4 not a zip".to_vec())), Err(DocxError::Unreadable));
        assert_eq!(read(Cursor::new(zip_of(&[("word/other.xml", "<a/>")]))), Err(DocxError::Unreadable));
        assert_eq!(read(Cursor::new(zip_of(&[("word/document.xml", "<w:document><w:body><w:p>")]))), Err(DocxError::Unreadable));
    }

    /// More than the text limit gives "too much text" while the body is read, not after it.
    #[test]
    fn more_than_twenty_megabytes_of_text_is_refused() {
        let paragraph = format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", "a".repeat(1000));
        let body = paragraph.repeat(21 * 1024);
        assert_eq!(text_of_body(&body), Err(DocxError::TooMuchText));
    }

    /// A zip that expands without end is stopped at the limit of the part: 6 MB of empty paragraphs, read with a limit of 1 MB (the real limit is 256 MB), which a
    /// small zip holds, are not read to the end.
    #[test]
    fn a_zip_that_expands_without_end_is_stopped() {
        use std::io::Write;
        let mut out = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut out);
            zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
            zip.write_all(b"<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>").unwrap();
            let chunk = "<w:p/>".repeat(100_000);
            for _ in 0..10 {
                zip.write_all(chunk.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        let bytes = out.into_inner();
        assert!(bytes.len() < 5 * 1024 * 1024, "the test zip is small: {} bytes", bytes.len());
        let started = std::time::Instant::now();
        assert_eq!(read_limited(Cursor::new(bytes), 1024 * 1024), Err(DocxError::Unreadable));
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }
}
