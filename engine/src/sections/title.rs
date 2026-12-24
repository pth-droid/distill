//! The title of a document (change `paper-profile`, R3): the title that the file names, when it is a real one, else the
//! largest text of its first page, else nothing (the caller takes the file name).

use super::*;

/// What a program writes when nobody gave a title, and what stands in a template.
const NOT_A_TITLE: [&str; 9] = ["microsoft word", "microsoft powerpoint", "powerpoint presentation", "untitled", "document1", "slide 1", "no title", "không có tiêu đề", "type the title"];
/// The ends of the names of files that documents are made from.
const FILE_ENDS: [&str; 13] = [".doc", ".docx", ".pdf", ".tex", ".dvi", ".ps", ".indd", ".qxd", ".rtf", ".odt", ".ppt", ".pptx", ".html"];
/// The most lines of the largest text that make one title.
const LINES: usize = 4;

fn flat(text: &str) -> String {
    text.chars().map(|ch| if ch.is_control() { ' ' } else { ch }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The title that the file names in its own data, when it can be one: at least two words, not the name of a file, not the
/// words that a program writes there itself.
fn real(named: &str, filename: &str) -> Option<String> {
    let title = flat(named);
    let small = title.to_lowercase();
    let stem = std::path::Path::new(filename).file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
    let is_file = FILE_ENDS.iter().any(|end| small.ends_with(end)) || !stem.is_empty() && key(&title) == key(stem);
    let words = title.split(' ').filter(|word| word.chars().any(char::is_alphabetic)).count();
    let broken = title.contains('\u{FFFD}') || title.chars().count() > 400;
    (words >= 2 && !is_file && !broken && !NOT_A_TITLE.iter().any(|start| small.starts_with(start))).then_some(title)
}

/// Do the words of a title stand in the first pages? A file made from another one often keeps the title of the other.
fn stands_in(title: &str, paragraphs: &[Paragraph]) -> bool {
    let words = |text: &str| -> HashSet<String> { text.split(|ch: char| !ch.is_alphanumeric()).filter(|word| word.chars().count() > 1).map(str::to_lowercase).collect() };
    let start: Vec<&str> = paragraphs.iter().take_while(|paragraph| paragraph.pages.first().map_or(true, |page| *page <= 2)).take(200).map(|paragraph| paragraph.text.as_str()).collect();
    let (wanted, there) = (words(title), words(&start.join(" ")));
    !wanted.is_empty() && wanted.iter().filter(|word| there.contains(*word)).count() * 10 >= wanted.len() * 8
}

/// The largest text of the first page, with the lines of the same style right under it; in a document without type sizes the
/// one heading that stands above all others.
fn largest(paragraphs: &[Paragraph]) -> Option<String> {
    let first = paragraphs.first()?.pages.first().copied();
    if let Some(at) = first.and_then(|page| Document::new(paragraphs).title(page)) {
        let own = &paragraphs[at];
        let same = |other: &&Paragraph| other.pages.first() == own.pages.first() && other.font == own.font && (other.size - own.size).abs() < 0.02;
        let before = paragraphs[..at].iter().rev().take_while(same).count();
        let lines: Vec<&str> = paragraphs[at - before..].iter().take_while(same).map(|paragraph| paragraph.text.as_str()).collect();
        return Some(flat(&if lines.len() <= LINES { lines.join(" ") } else { own.text.clone() }));
    }
    let top = paragraphs.iter().filter_map(|paragraph| paragraph.heading).min()?;
    let mut heads = paragraphs.iter().filter(|paragraph| paragraph.heading == Some(top));
    let (head, more) = (heads.next()?, heads.next().is_some());
    let text = flat(head.text.trim_start_matches('#').trim_end_matches(['#', '=', '-', '\n', ' ']));
    (!more && kind_of(&text) == Kind::Other && numbered(&text).is_none() && !text.is_empty()).then_some(text)
}

/// The title of a document, or `None` when neither the file nor its first page gives one. A title of the file that the first
/// pages do not hold counts only when they give no other.
pub fn title_of_document(named: Option<&str>, paragraphs: &[Paragraph], filename: &str) -> Option<String> {
    let named = named.and_then(|named| real(named, filename));
    match named {
        Some(title) if stands_in(&title, paragraphs) => Some(title),
        named => largest(paragraphs).or(named),
    }
    .map(|title| title.chars().take(500).collect())
}
