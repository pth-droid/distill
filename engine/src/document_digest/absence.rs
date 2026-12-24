//! "Not stated" against the whole document (change `paper-profile`, R1). The AI reads a paper in parts, so a sentence that
//! says "the document does not give the test conditions" was often wrong: another part gave them. Here such a sentence is
//! refused when a number or a term that it names stands in the read text, or in an idea that cites the text. It is refused as
//! well when nothing in it can be looked up: a denial that nobody can check is not shown.
//!
//! What is only drawn may be said with the number of its figure: "only in Figure 2". And no text for a reader speaks of the
//! input of the AI ("the passages provided").

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::numbers::{Passages, Whole};
use super::{list, text};

/// Why a sentence is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It speaks of the passages that the AI was given.
    Input,
    /// It says that something is missing, and this stands in the document.
    Found(String),
    /// It says that something is missing, and nothing in it can be looked up.
    Unchecked,
}

impl Refusal {
    pub fn reason(&self) -> String {
        match self {
            Self::Input => "it speaks of the passages or the text that you were given; write only about the document".into(),
            Self::Found(term) => format!("it says that the document lacks something, but the document has “{term}”"),
            Self::Unchecked => "it says that the document lacks something, and that cannot be checked; leave it out".into(),
        }
    }
}

/// The words of the AI about its own input.
const INPUT: [&str; 47] = [
    "đoạn được cung cấp", "đoạn văn được cung cấp", "đoạn gốc", "đoạn nguồn", "đoạn trích", "phần trích", "đoạn này", "đoạn hiện có", "đoạn đã cho", "đoạn được cho", "đoạn đã dẫn", "đoạn được dẫn", "đoạn được trích",
    "văn bản được cung cấp", "văn bản trích xuất", "văn bản đã cho", "nguồn được cung cấp", "nguồn đã cho", "tài liệu được cung cấp", "bài viết được cung cấp", "bài báo được cung cấp", "dữ liệu được cung cấp",
    "nội dung được cung cấp", "phần được cung cấp", "thông tin được cung cấp", "không có trong dữ liệu", "cửa sổ này", "trong các đoạn", "original_passages",
    "passages provided", "provided passage", "supplied passage", "passages supplied", "given passage", "passages given", "text provided", "provided text", "supplied text", "supplied source", "provided source",
    "source provided", "provided excerpt", "supplied excerpt", "excerpt", "these passages", "in the passages", "this window",
];

/// The start of a sentence that says that the document lacks something; what is lacking stands behind it.
const LACKS: [&str; 71] = [
    "không nêu", "chưa nêu", "không ghi rõ", "không ghi", "không cho biết", "chưa cho biết", "không đề cập", "không nhắc", "không trình bày", "không cung cấp", "không báo cáo", "không mô tả", "không nói rõ", "không nói đến", "không nói về",
    "không bàn", "không giải thích", "không chỉ rõ", "không đưa ra", "không đưa số", "không liệt kê", "không kèm", "không thấy", "không có số liệu", "không có kết quả", "không có thông tin", "không có giá trị",
    "không có dữ liệu", "không có chi tiết", "không có bảng", "không có phần", "không có con số", "không có hình", "chưa có kết quả", "chưa có số liệu", "thiếu số liệu", "thiếu thông tin", "thiếu giá trị", "thiếu dữ liệu", "thiếu chi tiết",
    "not state", "not report", "not give", "not mention", "not describe", "not specify", "not provide", "not explain", "not discuss", "not say", "not include", "not contain", "not list", "not name", "not indicate",
    "no data", "no information", "no value", "no result", "no detail", "no figure for", "no number", "no mention", "lacks", "lack of data", "lack of information", "without stating", "without giving", "fails to state", "leaves out", "omits",
];
/// The same with what is lacking before it.
const LACKING: [&str; 34] = [
    "không có trong", "không nằm trong", "không được nêu", "chưa được nêu", "không được ghi", "không được trình bày", "không được cung cấp", "không được mô tả", "không được báo cáo", "không được đề cập", "không được nhắc", "không được cho biết", "không được giải thích", "không thấy trong", "không xuất hiện trong",
    "not stated", "not given", "not reported", "not mentioned", "not described", "not specified", "not provided", "not explained", "not discussed", "not included", "not listed", "not named", "not found in", "not in the document", "not in the paper", "not in the text", "is missing", "are missing", "nowhere",
];

/// Words that name nothing, so they prove nothing.
const EMPTY: [&str; 101] = [
    "các", "những", "một", "cho", "của", "và", "hay", "hoặc", "về", "trong", "khi", "này", "đó", "với", "từ", "đến", "được", "bằng", "theo", "tài", "liệu", "bài", "báo", "viết", "nghiên", "cứu", "tác", "giả", "số", "giá", "trị", "thông", "tin", "chi", "tiết",
    "cụ", "thể", "kết", "quả", "dữ", "rõ", "là", "ở", "có", "không", "như", "nên", "nào", "cũng", "đã", "phần", "văn", "bản", "nguồn", "đo", "riêng", "khác", "thêm", "cách", "việc",
    "the", "a", "an", "of", "and", "or", "in", "on", "for", "to", "any", "its", "their", "this", "that", "these", "how", "what", "which", "value", "values", "data", "result", "results", "detail", "details", "information", "exact", "paper", "document", "study", "authors", "text", "article", "used", "about", "is", "are", "was", "were", "been",
];

/// The sentences of a text with their spaces, so that they join to the text again. A point inside a number ends nothing, and
/// a semicolon in brackets or before a digit parts a list ("(2,5; 4,0 và 5,0 °C)").
pub fn sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    let characters: Vec<(usize, char)> = text.char_indices().collect();
    let mut open = 0usize;
    for (number, (at, character)) in characters.iter().enumerate() {
        if *at < from {
            continue; // a space behind the last sentence
        }
        match character {
            '(' => open += 1,
            ')' => open = open.saturating_sub(1),
            _ => {}
        }
        let in_a_list = *character == ';' && (open > 0 || characters.get(number + 2).is_some_and(|(_, next)| next.is_ascii_digit() || matches!(next, '−' | '–' | '-')));
        let ends = !in_a_list && matches!(character, '.' | ';' | '!' | '?') && characters.get(number + 1).is_some_and(|(_, next)| next.is_whitespace());
        // "et al. [24]", "Fig. 2", "approx. 5": the point belongs to the word.
        let word = text[from..*at].rsplit(char::is_whitespace).next().unwrap_or_default().to_lowercase();
        let short = *character == '.' && ["al", "fig", "figs", "eq", "eqs", "approx", "ca", "vs", "e.g", "i.e", "no", "tab", "ref"].contains(&word.trim_start_matches('('));
        if ends && !short || *character == '\n' {
            let end = characters[number + 1..].iter().find(|(_, next)| !next.is_whitespace()).map_or(text.len(), |(at, _)| *at);
            if end > from {
                parts.push(&text[from..end]);
                from = end;
            }
        }
    }
    if from < text.len() {
        parts.push(&text[from..]);
    }
    parts
}

pub fn speaks_of_input(sentence: &str) -> bool {
    let small = sentence.to_lowercase();
    INPUT.iter().any(|words| small.contains(words))
}

/// The part of a sentence that says what is missing. None when it says no such thing.
fn missing_part(sentence: &str) -> Option<String> {
    let small = sentence.to_lowercase();
    // What stands behind the words, up to the next clause. The comma of "7,5" ends nothing.
    let behind = |at: usize| small[at..].split(", ").next().unwrap_or_default().split(['(', ':']).next().unwrap_or_default().split(" but ").next().unwrap_or_default().split(" nhưng ").next().unwrap_or_default().to_string();
    if let Some(at) = LACKING.iter().filter_map(|words| small.find(words)).min() {
        let before = small[..at].rsplit(", ").next().unwrap_or_default().rsplit(['(', ':']).next().unwrap_or_default().trim();
        // A comma may stand inside a list: "các điều kiện 120 °C, 1400 kPa không có trong …".
        return Some(if before.split_whitespace().count() > 3 { before.to_string() } else { small[..at].to_string() });
    }
    LACKS.iter().filter_map(|words| small.find(words).map(|at| at + words.len())).min().map(|at| {
        let part = behind(at);
        // "does not state it, the pressure" and other empty ends: then the whole rest counts.
        if part.split_whitespace().count() < 2 { small[at..].to_string() } else { part }
    })
}

/// The text that the AI has read of a document, and its ideas that cite it, to look things up in.
pub struct Document {
    numbers: Passages,
    /// Every passage as words in small letters between single spaces.
    passages: Vec<String>,
    /// Words with a capital inside or a digit, as they are printed: `Tmax`, `TGA`, `omega-6`.
    names: HashSet<String>,
    ideas: Vec<String>,
    /// The texts are in the language of the document, so a word of one can be looked up in the other.
    same_language: bool,
    output: String,
    language: String,
    whole: Whole,
    by_id: HashMap<String, String>,
    figures: Vec<u32>,
}

fn words(text: &str) -> Vec<String> {
    text.split(|character: char| !(character.is_alphanumeric() || matches!(character, '-' | '−' | '–'))).map(|word| word.trim_matches(['-', '−', '–'])).filter(|word| !word.is_empty()).map(str::to_string).collect()
}

fn stem(word: &str) -> &str {
    let cut = ["ing", "ed", "es", "s"].iter().find_map(|ending| word.strip_suffix(ending)).filter(|stem| word.is_ascii() && stem.len() >= 3);
    cut.unwrap_or(word)
}

fn joined(text: &str) -> String {
    format!(" {} ", words(&text.to_lowercase()).join(" "))
}

/// A word that names one thing in every language: a capital that is not only the first letter, or a letter with a digit.
fn is_name(word: &str) -> bool {
    let inside = word.chars().skip(1).any(|character| character.is_uppercase());
    let mixed = word.chars().any(|character| character.is_ascii_digit()) && word.chars().any(char::is_alphabetic);
    // `Tg`, `Ea`, `pH`: a short word with a capital.
    let short = word.chars().count() == 2 && word.chars().any(char::is_uppercase) && word.is_ascii();
    inside || mixed || short
}

impl Document {
    pub fn new(source: &Value, knowledge: &Value) -> Self {
        let read = crate::sections::read_by_ai(source);
        let language = text(source, "language");
        let output = text(knowledge, "language");
        let whole: Vec<&str> = read.iter().map(|snippet| text(snippet, "text")).collect();
        let all = whole.join("\n");
        let numbers_of_all = Whole::new(&all, language);
        let numbers = Passages::new(&all, &numbers_of_all, language);
        let names = words(&all).into_iter().filter(|word| is_name(word)).map(|word| word.to_lowercase()).collect();
        let units = list(knowledge, "units").iter().filter(|unit| !list(unit, "evidence").is_empty());
        let mut ideas = Vec::new();
        for unit in units {
            for field in ["title", "summary", "explanation"] {
                // A sentence that denies proves nothing.
                ideas.extend(sentences(text(unit, field)).into_iter().filter(|sentence| !speaks_of_input(sentence) && missing_part(sentence).is_none()).map(joined));
            }
        }
        let known = |language: &str| language.to_lowercase().chars().take(2).collect::<String>();
        Self {
            numbers, passages: whole.into_iter().map(joined).collect(), names, ideas, same_language: known(language) == known(output), output: output.to_string(),
            language: language.to_string(), whole: numbers_of_all, figures: crate::sections::drawn_figures(source),
            by_id: read.iter().map(|snippet| (text(snippet, "id").to_string(), text(snippet, "text").to_string())).collect(),
        }
    }

    /// Why a sentence for the reader is refused.
    pub fn refusal(&self, sentence: &str) -> Option<Refusal> {
        if speaks_of_input(sentence) {
            return Some(Refusal::Input);
        }
        let missing = missing_part(sentence)?;
        // The numbers that it calls missing, each as the document prints it.
        if let Some(number) = self.numbers.known(&missing, &self.output).into_iter().next() {
            return Some(Refusal::Found(number));
        }
        if self.numbers.names_a_figure(sentence, &self.output) {
            return None;
        }
        // The name in the case of the sentence: `missing` is in small letters.
        let printed: Vec<String> = words(sentence).into_iter().filter(|word| is_name(word) && missing.contains(&word.to_lowercase())).collect();
        if let Some(name) = printed.iter().find(|word| self.has_name(word)) {
            return Some(Refusal::Found(name.clone()));
        }
        let parts = words(&missing);
        let says: Vec<&String> = parts.iter().filter(|word| !EMPTY.contains(&word.as_str())).collect();
        // Long plain words of the document inside a text in another language: "acid", "linoleic".
        let foreign = parts.iter().find(|word| !self.same_language && word.is_ascii() && word.len() >= 6 && self.has(word));
        if let Some(word) = foreign {
            return Some(Refusal::Found(word.clone()));
        }
        let near = |places: &[String], size: usize| {
            parts.windows(size).filter(|run| run.iter().filter(|word| !EMPTY.contains(&word.as_str())).count() >= 2).map(|run| run.join(" ")).find(|run| places.iter().any(|place| place.contains(&format!(" {run} "))))
        };
        if let Some(run) = near(&self.ideas, if self.output == "vi" { 3 } else { 2 }) {
            return Some(Refusal::Found(run));
        }
        if self.same_language {
            if let Some(run) = near(&self.passages, if self.output == "vi" { 3 } else { 2 }) {
                return Some(Refusal::Found(run));
            }
            // "heating rates" stand in "heated at the rates": the words of a denial without their endings.
            let together = |place: &String| says.iter().all(|word| place.contains(&format!(" {}", stem(word))));
            if !says.is_empty() && self.passages.iter().any(together) {
                return Some(Refusal::Found(says.iter().map(|word| word.as_str()).collect::<Vec<_>>().join(" ")));
            }
        }
        // Something was looked up and is not there: a name, a number, or words in the language of the document.
        let looked_up = !printed.is_empty() || self.numbers.count(&missing, &self.output) > 0 || self.same_language && !says.is_empty();
        (!looked_up).then_some(Refusal::Unchecked)
    }

    /// The first refusal of a whole text.
    pub fn refused(&self, text: &str) -> Option<Refusal> {
        sentences(text).into_iter().find_map(|sentence| self.refusal(sentence))
    }

    /// The numbers of a text against the whole document.
    pub fn numbers(&self) -> &Passages {
        &self.numbers
    }

    /// The text of the passages that an item cites, one line for each entry of its evidence.
    pub fn cited_text(&self, item: &Value) -> String {
        let entry = |entry: &Value| list(entry, "snippet_ids").iter().filter_map(|id| self.by_id.get(id.as_str()?)).cloned().collect::<Vec<_>>().join("\n");
        list(item, "evidence").iter().map(entry).collect::<Vec<_>>().join("\n")
    }

    /// The numbers of the passages that an item cites.
    pub fn cited(&self, item: &Value) -> Passages {
        self.passages(&self.cited_text(item))
    }

    /// The numbers of some words of the document.
    pub fn passages(&self, words: &str) -> Passages {
        Passages::new(words, &self.whole, &self.language)
    }

    /// The ids of the passages that the AI has read.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.by_id.keys().map(String::as_str)
    }

    /// The numbers of its figures, from their captions.
    pub fn figures(&self) -> &[u32] {
        &self.figures
    }

    fn has(&self, word: &str) -> bool {
        self.passages.iter().any(|passage| passage.contains(&format!(" {word} ")))
    }

    fn has_name(&self, word: &str) -> bool {
        let word = word.to_lowercase();
        self.names.contains(&word) || self.has(&word) || word.split('/').any(|part| self.names.contains(part))
    }
}

#[cfg(test)]
#[path = "absence_tests.rs"]
mod tests;
