//! The integrity check of Ask AI (change `editor-finishing`, M3, AC-A3): an answer may hold only numbers and names
//! that the old text or the source's own words hold.
//!
//! A NUMBER is a run of digits with its decimal or thousands sign, read by the rule of `screen::number_tokens`; a digit
//! of another kind (`½`, `²`); or a word that makes a number large (`twenty`, `million`, `mươi`, `triệu`).
//! A NAME is a run of words that begin with a capital letter and do not open a sentence, a word with two or more
//! capitals (`NATO`, `YouTube`), or a word of letters and digits (`Q4`). The words of a run must stand together, in the
//! same order, in the old text or the source; capitals are not compared, because captions often have none.
//!
//! What it cannot catch: a name that is only the first word of a sentence, or is written without a capital; the small
//! number words (`three`, `ba`); a number of the source that is put in the wrong place, or gets another unit or sign;
//! and a false statement that brings no new number or name. The person reads the answer before it is applied.

use std::collections::HashSet;

use crate::screen;

/// The words that make a number large, in English and Vietnamese. `tỷ` is also the first word of `tỷ lệ` (a ratio), so
/// it counts only after a number.
const LARGE: [&str; 38] = [
    "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty", "thirty", "forty",
    "fifty", "sixty", "seventy", "eighty", "ninety", "hundred", "hundreds", "thousand", "thousands", "million", "millions", "billion", "billions",
    "trillion", "trillions", "dozen", "dozens", "mười", "mươi", "chục", "trăm", "nghìn", "ngàn", "triệu", "vạn",
];
const BILLION: [&str; 2] = ["tỷ", "tỉ"];
const DIGIT_WORDS: [&str; 13] = ["một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín", "mấy", "vài", "mười", "mươi"];
/// A full stop after one of these does not end a sentence.
const SHORT: [&str; 14] = ["dr", "mr", "mrs", "ms", "prof", "st", "ts", "gs", "pgs", "ths", "bs", "ks", "tp", "vs"];

struct Word {
    shown: String,
    lower: String,
    /// It opens a sentence, so its capital says nothing.
    opens: bool,
    /// Only a space, a hyphen, an apostrophe or the full stop of a short form stands between it and the word before.
    joined: bool,
}

impl Word {
    fn capital(&self) -> bool {
        self.shown.chars().next().is_some_and(char::is_uppercase)
    }

    /// Marked as a name by its letters alone, wherever it stands: `NATO`, `YouTube`, `Q4`.
    fn marked(&self) -> bool {
        let capitals = self.shown.chars().filter(|letter| letter.is_uppercase()).count();
        capitals > 1 || (capitals == 1 && self.shown.chars().any(|letter| letter.is_ascii_digit()))
    }
}

fn words(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let (mut between, mut shown) = (String::new(), String::new());
    for letter in text.chars().chain(['\n']) {
        if letter.is_alphanumeric() {
            shown.push(letter);
            continue;
        }
        if !shown.is_empty() {
            let short = words.last().is_some_and(|word| {
                between.trim_end() == "." && (SHORT.contains(&word.lower.as_str()) || (word.capital() && word.shown.chars().count() == 1))
            });
            let dash = [" - ", " \u{2013} ", " \u{2014} "].iter().any(|dash| between.contains(dash));
            let ends = between.contains(['.', '!', '?', '\u{2026}', ':', '\n', '\u{2022}']);
            words.push(Word {
                lower: shown.to_lowercase(),
                opens: words.is_empty() || (!short && (dash || ends)),
                joined: short || (!between.is_empty() && !dash && between.chars().all(|sign| matches!(sign, ' ' | '-' | '\'' | '\u{2019}'))),
                shown: std::mem::take(&mut shown),
            });
            between.clear();
        }
        between.push(letter);
    }
    words
}

fn phrase(words: &[Word]) -> String {
    words.iter().map(|word| format!("{} ", word.lower)).collect()
}

fn other_digit(letter: &char) -> bool {
    letter.is_numeric() && !letter.is_ascii()
}

/// The numbers and words of the old texts and the source passages.
pub struct Known {
    numbers: HashSet<String>,
    digits: HashSet<char>,
    words: HashSet<String>,
    /// Every text as its words, in lower case, each with one space on both sides.
    phrases: Vec<String>,
}

impl Known {
    pub fn new<'a>(texts: impl IntoIterator<Item = &'a str>) -> Self {
        let mut known = Self { numbers: HashSet::new(), digits: HashSet::new(), words: HashSet::new(), phrases: Vec::new() };
        for text in texts {
            let text = screen::nfc(text);
            known.numbers.extend(screen::number_tokens(&text).into_iter().map(|token| token.canonical));
            known.digits.extend(text.chars().filter(other_digit));
            let words = words(&text);
            known.phrases.push(format!(" {}", phrase(&words)));
            known.words.extend(words.into_iter().map(|word| word.lower));
        }
        known
    }

    fn states(&self, words: &[Word]) -> bool {
        let wanted = format!(" {}", phrase(words));
        self.phrases.iter().any(|text| text.contains(&wanted))
    }
}

/// The first number or name of `text` that is not in the known texts.
pub fn first_unknown(text: &str, known: &Known) -> Option<String> {
    let text = screen::nfc(text);
    if let Some(token) = screen::number_tokens(&text).into_iter().find(|token| !known.numbers.contains(&token.canonical)) {
        return Some(token.printed);
    }
    if let Some(digit) = text.chars().find(|letter| other_digit(letter) && !known.digits.contains(letter)) {
        return Some(digit.to_string());
    }
    let words = words(&text);
    for (index, word) in words.iter().enumerate() {
        let before = index.checked_sub(1).map(|index| words[index].lower.as_str()).unwrap_or_default();
        let large = if BILLION.contains(&word.lower.as_str()) {
            before.chars().any(|letter| letter.is_ascii_digit()) || DIGIT_WORDS.contains(&before) || LARGE.contains(&before)
        } else {
            LARGE.contains(&word.lower.as_str()) && !(word.lower == "trăm" && before == "phần")
        };
        if large && !known.words.contains(&word.lower) {
            return Some(word.shown.clone());
        }
    }
    let mut at = 0;
    while at < words.len() {
        if !words[at].capital() && !words[at].marked() {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while end < words.len() && words[end].capital() && words[end].joined && !words[end].opens {
            end += 1;
        }
        // The word that opens a sentence has its capital from there, so it is no part of a name that must be known.
        let from = if words[at].opens && !words[at].marked() { at + 1 } else { at };
        let name = &words[from..end];
        let one_letter = name.len() == 1 && name[0].shown.chars().count() == 1;
        if !name.is_empty() && !one_letter && !known.states(name) {
            return Some(words[at..end].iter().map(|word| word.shown.as_str()).collect::<Vec<_>>().join(" "));
        }
        at = end;
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "Nhiệt đi trước, thời gian theo sau.";
    const SOURCE: &str = "Ông Nguyễn Văn Bình đo 24 phần trăm ở quầy Bắc năm 2019. The maillard reaction starts at 1,500 watts, says Ann Lee at NASA.";

    fn unknown(text: &str) -> Option<String> {
        first_unknown(text, &Known::new([OLD, SOURCE]))
    }

    #[test]
    fn a_number_that_is_nowhere_is_found() {
        for (text, number) in [
            ("Nhiệt tăng 25 phần trăm.", "25"),
            ("Nhiệt tăng 24,5 phần trăm.", "24,5"),
            ("In 2020 heat came first.", "2020"),
            ("Heat needs 1.6 kW.", "1.6"),
            ("Nhiệt tăng ½ lần.", "½"),
            ("Heat needs twenty minutes.", "twenty"),
            ("Heat reached millions of people.", "millions"),
            ("Nhiệt cần năm mươi giây.", "mươi"),
            ("Quầy bán hai tỷ cốc.", "tỷ"),
        ] {
            assert_eq!(unknown(text).as_deref(), Some(number), "{text}");
        }
    }

    #[test]
    fn a_name_that_is_nowhere_is_found() {
        for (text, name) in [
            ("Nhiệt đi trước, theo Einstein.", "Einstein"),
            ("Heat comes first, says Marie Curie.", "Marie Curie"),
            ("Nguyễn Văn Cường đo nhiệt.", "Nguyễn Văn Cường"),
            ("Quầy đó thuộc UNESCO.", "UNESCO"),
            ("YouTube shows the heat.", "YouTube"),
            ("Nhiệt theo Dr. Smith.", "Dr Smith"),
            ("Heat, by J. Rowling, comes first.", "J Rowling"),
            ("Kết quả của \u{201c}Robusta\u{201d} đến trước.", "Robusta"),
            // Each word is in the source, but not together.
            ("Nhiệt do ông Nguyễn Văn Lee đo.", "Nguyễn Văn Lee"),
        ] {
            assert_eq!(unknown(text).as_deref(), Some(name), "{text}");
        }
        // Letters that are written in two parts are the same letters.
        assert_eq!(unknown("Theo ông Nguye\u{302}\u{303}n Va\u{306}n Bi\u{300}nh."), None);
    }

    #[test]
    fn a_rewrite_with_only_known_numbers_and_names_passes() {
        for text in [
            "Nhiệt trước, thời gian sau.",
            "Tóm lại: Nhiệt quyết định. Sau đó đến thời gian.",
            "Theo Nguyễn Văn Bình, quầy Bắc đạt 24%.",
            "Năm 2019, NASA đo 1,500 watts.",
            "The Maillard reaction needs heat. I think Ann Lee's test shows it.",
            "Heat \u{2013} First of all.",
            "Tỷ lệ nhiệt là 24 phần trăm.",
            "Phương án A tốt hơn.",
        ] {
            assert_eq!(unknown(text), None, "{text}");
        }
    }

    /// What the check cannot see. These stay as a test so the limits in the notes are true.
    #[test]
    fn the_stated_limits_of_the_check() {
        for text in ["Einstein đo nhiệt.", "Nhiệt đi trước, theo einstein.", "Nhiệt có ba bước.", "Quầy Bắc đạt 2019 phần trăm."] {
            assert_eq!(unknown(text), None, "{text}");
        }
    }
}
