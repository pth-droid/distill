//! Numbers that name a cited work (F46): "tài liệu tham khảo 62–65", "refs. 62, 63", and the raised marks of a passage. They are
//! compared only with each other and with `[62]`, so a mark never proves a measured number.

use super::super::raised;
use super::{is_dash, plain, Kind, Number, Scan};

const NAMES: [&str; 6] = ["tài liệu tham khảo", "tài liệu tham khảo số", "ref.", "refs.", "ref", "refs"];
/// "The reference 28 samples" measures: behind these words the number must close what is said, or a word of `GOES_ON` follows.
const OPEN_NAMES: [&str; 2] = ["reference", "references"];
const TO: [&str; 3] = ["to", "đến", "tới"];
const AND: [&str; 6] = ["and", "or", "và", "hoặc", "hay", "&"];
/// Words behind a cited number that count nothing: "62 cho thấy", "62 and 63 show".
const GOES_ON: [&str; 16] = ["and", "or", "to", "và", "hoặc", "hay", "đến", "tới", "cho", "báo", "ghi", "nêu", "show", "shows", "report", "reports"];

/// The marks of the cited works that a passage prints as raised numbers.
pub(super) fn raised_marks(passage: &str) -> Vec<Number> {
    raised::marks(passage).into_iter().flat_map(|(_, numbers)| numbers).map(|number| mark(number, 0, 0)).collect()
}

fn mark(number: u32, start: usize, end: usize) -> Number {
    Number { kind: Kind::Citation, ..plain(number.to_string(), vec![number.to_string()], start, end) }
}

impl Scan {
    /// The numbers that the text names as references: where each list of them begins and ends, and its numbers.
    pub(super) fn named_references(&self) -> Vec<(usize, usize, Vec<Number>)> {
        (0..self.chars.len()).filter(|index| self.chars[*index].is_ascii_digit()).filter_map(|index| self.references(index)).collect()
    }

    fn references(&self, start: usize) -> Option<(usize, usize, Vec<Number>)> {
        let named = |names: &[&str]| names.iter().any(|name| self.preceded(start, name).is_some());
        let (mut found, mut end) = self.works(start).filter(|(_, end)| named(&NAMES) || named(&OPEN_NAMES) && self.closes(*end))?;
        loop {
            let next = self.after_spaces(end);
            let comma = matches!(self.at(next), Some(',' | ';'));
            let next = if comma { self.after_spaces(next + 1) } else { next };
            let word = AND.iter().find_map(|word| self.reads(next, word, true).filter(|end| self.ends(*end)));
            if !comma && word.is_none() {
                break;
            }
            // Only a number that nothing is counted with goes on with the list: "62, 63 slices" has one reference.
            let Some((more, after)) = self.works(word.map_or(next, |next| self.after_spaces(next))).filter(|(_, end)| self.closes(*end)) else {
                // "62,5%" is one number.
                if self.at(end) == Some(',') && self.at(end + 1).is_some_and(|character| character.is_ascii_digit()) {
                    return None;
                }
                break;
            };
            found.extend(more);
            end = after;
        }
        Some((start, end, found.into_iter().map(|number| mark(number, start, end)).collect()))
    }

    /// One cited number or a range of them, and where it ends.
    fn works(&self, start: usize) -> Option<(Vec<u32>, usize)> {
        let (from, end) = self.work(start)?;
        let next = self.after_spaces(end);
        let joined = if self.at(next).is_some_and(is_dash) { Some(next + 1) } else { TO.iter().find_map(|word| self.reads(next, word, true).filter(|end| self.ends(*end))) };
        match joined.map(|next| self.after_spaces(next)).filter(|next| self.at(*next).is_some_and(|character| character.is_ascii_digit())) {
            Some(next) => self.work(next).filter(|(to, _)| from < *to && to - from < 100).map(|(to, end)| ((from..=to).collect(), end)),
            None => Some((vec![from], end)),
        }
    }

    /// A whole number of up to three digits without a unit.
    fn work(&self, start: usize) -> Option<(u32, usize)> {
        let (number, end) = self.run(start, 3)?;
        let goes_on = matches!(self.at(end), Some('.' | ':' | '/')) && self.at(end + 1).is_some_and(|character| character.is_ascii_digit());
        (number > 0 && !goes_on && self.ends(end) && self.power(end).is_none() && self.unit(end).is_none()).then_some((number, end))
    }

    /// No word behind the number says what it counts.
    fn closes(&self, end: usize) -> bool {
        let next = self.after_spaces(end);
        self.ends(next) || GOES_ON.iter().any(|word| self.reads(next, word, true).is_some_and(|end| self.ends(end)))
    }
}
