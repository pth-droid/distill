//! The notes on the page of a document (change `paper-profile`, R2): a passage is named by its place, "section 3.4, page 8",
//! and no note has a gap where an id was or a word of the program's own language. Notes of other sources never come here.

use super::{id_end, opens_a_word};
use crate::sections::Places;

/// The names of fields that the AI sees in its requests, with what a reader understands by them.
const FIELDS: [(&str, &str, &str); 13] = [
    ("needs_visual", "the original figure is needed", "cần xem hình gốc"),
    ("main_conclusion_evidence", "the quotes for the main conclusion", "các trích dẫn của kết luận chính"),
    ("main_conclusion", "the main conclusion", "kết luận chính"),
    ("main_question", "the main question", "câu hỏi chính"),
    ("original_passages", "the original passages", "các đoạn gốc"),
    ("snippet_ids", "the cited passages", "các đoạn được trích"),
    ("source_ids", "the cited passages", "các đoạn được trích"),
    ("unit_ids", "the ideas", "các ý"),
    ("child_ids", "the ideas under it", "các ý con"),
    ("technical_terms", "the technical terms", "các thuật ngữ"),
    ("depends_on", "depends on", "phụ thuộc vào"),
    ("part_of", "is part of", "là một phần của"),
    ("learning_goal", "the learning goal", "mục tiêu học"),
];

/// What may stand between two ids of one list or range.
const BETWEEN: [&str; 16] = ["-", "–", "—", "..", "...", "…", " - ", " – ", " to ", " đến ", ", ", "; ", " and ", " và ", " & ", "/"];
/// The words for a passage that stood in front of its id, and would stand there twice in front of a place.
const BEFORE: [&str; 13] = ["source passages", "source passage", "passages", "passage", "snippets", "snippet", "source ids", "source id", "ids", "id", "các đoạn", "đoạn nguồn", "đoạn"];

/// Is this the id of a passage: `s000120` or `s000120.p002`?
fn is_passage(id: &str) -> bool {
    id.strip_prefix('s').is_some_and(|rest| rest.split_once(".p").map_or(rest, |(whole, _)| whole).bytes().all(|byte| byte.is_ascii_digit()))
}

/// The end of a bare number after a dash that closes a range: "s000120-124", "s000120–000124". Gives the id it means.
fn short_end(text: &str, from: usize, first: &str) -> Option<(String, usize)> {
    let digits = text[from..].bytes().take_while(u8::is_ascii_digit).count();
    let whole = first.split_once(".p").map_or(first, |(whole, _)| whole);
    if digits == 0 || digits > whole.len() - 1 || text[from + digits..].chars().next().is_some_and(|next| next.is_alphanumeric() || next == '_') {
        return None;
    }
    let id = format!("{}{}", &whole[..whole.len() - digits], &text[from..from + digits]);
    // "s000120-3" may be a range only when it goes on: 123, not 113.
    (id.as_str() > whole).then_some((id, from + digits))
}

/// The run of passage ids that starts at `at`: every passage in it, and where it ends.
fn run_of(text: &str, at: usize, places: &Places) -> Option<(Vec<String>, usize)> {
    let mut end = id_end(text, at).filter(|end| is_passage(&text[at..*end]))?;
    let mut last = text[at..end].to_string();
    let mut ids = vec![last.clone()];
    'next: loop {
        for sign in BETWEEN {
            // Ids may stand in marks of code: `s000120`, `s000121`.
            let after = &text[end..];
            let bare = after.strip_prefix('`').filter(|_| sign.starts_with([',', ';', ' '])).unwrap_or(after);
            let Some(rest) = bare.strip_prefix(sign) else { continue };
            let from = text.len() - rest.strip_prefix('`').unwrap_or(rest).len();
            let range = sign.contains(['-', '–', '—', '…']) || sign.starts_with("..") || sign == " to " || sign == " đến ";
            let next = id_end(text, from).filter(|end| is_passage(&text[from..*end])).map(|end| (text[from..end].to_string(), end)).or_else(|| if range { short_end(text, from, &last) } else { None });
            let Some((id, until)) = next else { continue };
            if range {
                ids.extend(places.between(&last, &id));
            }
            ids.push(id.clone());
            (last, end) = (id, until);
            continue 'next;
        }
        return Some((ids, end));
    }
}

/// A field name in plain words; another word with `_` in it loses that sign, unless the document itself writes it so.
fn plain_field(word: &str, vi: bool, in_source: &dyn Fn(&str) -> bool) -> Option<String> {
    if let Some((_, en, vietnamese)) = FIELDS.iter().find(|(field, ..)| *field == word) {
        return Some(if vi { vietnamese } else { en }.to_string());
    }
    let code = word.contains('_') && word.split('_').all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_lowercase()));
    (code && !in_source(word)).then(|| word.replace('_', " "))
}

/// A note with its passages named by their places and without field names. The ids of ideas are left for the caller, and so is
/// one id of a run that names no passage of the piece (it goes with its punctuation).
pub fn in_places(note: &str, places: &Places, vi: bool, in_source: &dyn Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(note.len());
    let mut at = 0;
    while let Some(ch) = note[at..].chars().next() {
        if opens_a_word(note, at) && ch.is_ascii_alphabetic() {
            if let Some((ids, mut end)) = (ch == 's').then(|| run_of(note, at, places)).flatten() {
                let quoted = out.ends_with('`');
                if quoted {
                    out.pop();
                    end += usize::from(note[end..].starts_with('`'));
                }
                match places.of(ids.iter().map(String::as_str)) {
                    Some(place) => {
                        drop_word_before(&mut out);
                        let starts = out.trim_end().is_empty() || out.trim_end().ends_with(['.', '!', '?']);
                        out.push_str(&if starts { crate::note_labels::capital(&place) } else { place });
                    }
                    None => out.push_str(&ids[0]),
                }
                at = end;
                continue;
            }
            let word = note[at..].split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_').next().unwrap_or_default();
            let is_id = id_end(note, at).is_some();
            if let Some(plain) = (!is_id).then(|| plain_field(word, vi, in_source)).flatten() {
                let quoted = out.ends_with('`');
                if quoted {
                    out.pop();
                }
                // "The `snippet_ids`": one article is enough.
                let article = plain.strip_prefix("the ").filter(|_| out.to_lowercase().ends_with("the "));
                out.push_str(article.unwrap_or(&plain));
                at += word.len();
                at += usize::from(quoted && note[at..].starts_with('`'));
                continue;
            }
            if !is_id && !word.is_empty() {
                out.push_str(word);
                at += word.len();
                continue;
            }
        }
        out.push(ch);
        at += ch.len_utf8();
    }
    out
}

/// "In passage s000120" becomes "In section 3.4, page 8": the word for a passage goes.
fn drop_word_before(out: &mut String) {
    let text = out.trim_end();
    if text.len() == out.len() {
        return;
    }
    for word in BEFORE {
        let Some((start, _)) = text.char_indices().rev().nth(word.chars().count() - 1) else { continue };
        if text[start..].to_lowercase() == word && opens_a_word(text, start) {
            out.truncate(start);
            return;
        }
    }
}
