//! The numbers of a text against the passages it cites (change `paper-profile`, 4d). A number in a text for the reader must
//! stand in a cited passage with the same value, sign, power of ten and unit, and a word that gives it a direction ("at least",
//! "khoảng") must stand there too. A decimal comma is a decimal point. Nothing is calculated and nothing is rounded.
//!
//! How a text is read:
//! - A sign that belongs to a name is no number: `O₂`, `N2`, `C18:2`, `Tg1`. So is a mark such as `(1)` that counts a list.
//! - "four" and "bốn" are 4. Words that mean something else as well ("năm" is also a year) count only in a passage.
//! - `[24]` is a citation: the passage must have the same one. So is "tài liệu tham khảo 24", and a passage can print it raised.
//! - "Table 1" and "Hình 2" are labels: the document must have the same one, in any passage.
//! - `1.400` and `1,400` can be a thousand or a decimal number. Both readings count, unless the language allows only one.
//! - A list shares its unit and a range its unit and its direction: "2.5, 4.0 and 5.0 °C", "about 4–6%".
//! - A date is one number in every form: "June 31, 2020", "31/6/2020", "ngày 31 tháng 6 năm 2020". The parts of a date in a
//!   passage also count alone.
//! - U+FFFD before a number is a printed sign that nobody could read. A text may give such a number only when it says so.
//!
//! What it cannot see: a right number that is given to the wrong thing, when both stand in the cited passage. That is the
//! work of the review step.

use std::collections::BTreeSet;

mod dates;
mod references;

/// The printed sign that the reader of the file could not name.
pub const UNREAD: char = '\u{FFFD}';

/// What stands before a number, or behind it, and changes what the number says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    AtLeast,
    AtMost,
    More,
    Less,
    About,
    PlusMinus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The number stands in no cited passage: another number, a rounded one, or one that was calculated.
    Missing,
    Sign,
    Power,
    Unit,
    /// The text gives no own unit, only the one of the next number in its list; or the passage has no unit there (F36).
    NoUnit,
    /// "at least", "about", "≥" that the passage does not have.
    Direction,
    /// The passage has "≥", "<" and so on, and the text gives the bare number.
    LostDirection,
    /// The passage has a sign that could not be read, and the text gives it a direction or does not say so.
    Unread,
    Citation,
    Label,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alarm {
    pub printed: String,
    pub fault: Fault,
}

impl Alarm {
    /// What the writer is told about the number.
    pub fn reason(&self) -> String {
        let printed = &self.printed;
        match self.fault {
            Fault::Missing => format!("the number {printed} is not in the cited passages; do not round or calculate, and cite the passage that has it"),
            Fault::Sign => format!("the number {printed} has another sign (minus or plus) in the cited passages"),
            Fault::Power => format!("the number {printed} has another power of ten in the cited passages"),
            Fault::Unit | Fault::NoUnit => format!("the number {printed} has another unit in the cited passages"),
            Fault::Direction => format!("the cited passages have no such direction (about, at least, less than) for the number {printed}"),
            Fault::LostDirection => format!("the cited passages have a sign such as ≥ or < before the number {printed}, and the text leaves it out"),
            Fault::Unread => format!("the printed sign before the number {printed} could not be read; say so and do not guess it"),
            Fault::Citation => format!("the citation {printed} is not in the cited passages"),
            Fault::Label => format!("the document has no {printed}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plain,
    /// `27:1`, `1/3`, `12/3/2020`: the digits as they are printed.
    Joined,
    /// A day, a month and a year, as `2020-6-31`.
    Date,
    Citation,
    Label(&'static str),
}

/// A unit as its parts with their powers: `kJ mol⁻¹` and `kJ/mol` are [("kj", 1), ("mol", -1)].
type Unit = BTreeSet<(String, i32)>;

#[derive(Clone, Debug)]
struct Number {
    printed: String,
    kind: Kind,
    /// The digits in every way they can be read, without zeros that say nothing.
    values: Vec<String>,
    minus: bool,
    power: Option<i32>,
    unit: Option<Unit>,
    direction: Option<Direction>,
    /// The direction is a printed sign, not a word.
    drawn: bool,
    /// The direction word may mean something else here ("trên 45 mẫu" is "on 45 samples").
    loose: bool,
    unread: bool,
    /// A counting word ("hai", "four") and not digits.
    word: bool,
    /// The word can mean something else, so it proves a number and never claims one.
    weak: bool,
    /// The unit is the one of a later number behind a semicolon ("60.4 ± 5.1; 45.7%"), so it may belong to another statement.
    unsure_unit: bool,
    /// The unit is the one of a later number of the list.
    borrowed: bool,
    /// "5 lần lặp", "3 times": a count of repetitions, which a passage counts with another word or with none.
    repeats: bool,
    /// The other numbers of its list, when a direction stands before the first: "khoảng 200 và 425 °C".
    list: Vec<String>,
    start: usize,
    end: usize,
}

const SUPERSCRIPTS: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";
const SUBSCRIPTS: &str = "₀₁₂₃₄₅₆₇₈₉";

fn raised(character: char) -> Option<u32> {
    SUPERSCRIPTS.chars().position(|digit| digit == character).map(|at| at as u32)
}

fn is_dash(character: char) -> bool {
    matches!(character, '-' | '−' | '–' | '—' | '‐' | '‑' | '‒' | '﹣' | '－')
}

fn is_minus(character: char) -> bool {
    is_dash(character) || character == '⁻'
}

/// Units with their spellings, in small letters where the letter case carries nothing.
const UNITS: [(&str, &[&str]); 46] = [
    ("%", &["%", "percent", "per cent", "phần trăm", "wt%", "wt.%", "wt %", "vol%", "mol%"]),
    ("pp", &["percentage points", "percentage point", "điểm phần trăm", "điểm %"]),
    ("‰", &["‰"]),
    ("°c", &["°C", "° C", "ºC", "º C", "℃", "˚C", "◦C", "◦ C", "∘C", "∘ C", "oC", "độ C", "độ c", "degrees C", "degrees Celsius", "degree Celsius", "độ"]),
    ("°f", &["°F", "℉", "độ F", "degrees Fahrenheit"]),
    ("k", &["K"]),
    ("kpa", &["kPa"]),
    ("mpa", &["MPa"]),
    ("hpa", &["hPa"]),
    ("gpa", &["GPa"]),
    ("pa", &["Pa"]),
    ("bar", &["bar", "bars"]),
    ("atm", &["atm"]),
    ("kg", &["kg", "kilograms", "kilogram"]),
    ("mg", &["mg", "milligrams", "milligram"]),
    ("µg", &["µg", "μg", "mcg", "ug"]),
    ("ng", &["ng"]),
    ("g", &["g", "gam", "gram", "grams"]),
    ("tonne", &["tonnes", "tonne", "tấn", "tons"]),
    ("ml", &["mL", "ml", "milliliters", "millilitres"]),
    ("µl", &["µL", "μL", "µl", "μl"]),
    ("l", &["L", "l", "lít", "liters", "litres", "liter", "litre"]),
    ("km", &["km"]),
    ("cm", &["cm"]),
    ("mm", &["mm"]),
    ("µm", &["µm", "μm"]),
    ("nm", &["nm"]),
    ("m", &["m", "mét", "metres", "meters"]),
    ("ms", &["ms"]),
    ("s", &["s", "sec", "giây", "seconds", "second"]),
    ("min", &["min", "mins", "minutes", "minute", "phút"]),
    ("h", &["h", "hr", "hrs", "hours", "hour", "giờ", "tiếng"]),
    ("day", &["days", "day", "d", "ngày"]),
    ("week", &["weeks", "week", "tuần"]),
    ("month", &["months", "month", "tháng"]),
    ("year", &["years", "year", "năm"]),
    ("kj", &["kJ"]),
    ("j", &["J"]),
    ("kcal", &["kcal"]),
    ("kw", &["kW"]),
    ("w", &["W"]),
    ("mmol", &["mmol"]),
    ("mol", &["mol"]),
    ("hz", &["Hz"]),
    ("ppm", &["ppm"]),
    ("time", &["times", "lần", "-fold", " fold", "fold"]),
];

/// Counting words. The last value says that the word means something else as well, so it only proves a number.
const WORDS: [(&str, &str, bool); 58] = [
    ("one", "1", true), ("two", "2", true), ("three", "3", false), ("four", "4", false), ("five", "5", false), ("six", "6", false),
    ("seven", "7", false), ("eight", "8", false), ("nine", "9", false), ("ten", "10", false), ("eleven", "11", false), ("twelve", "12", false),
    ("fifteen", "15", false), ("twenty", "20", false), ("thirty", "30", false), ("forty", "40", false), ("fifty", "50", false), ("sixty", "60", false),
    ("seventy", "70", false), ("eighty", "80", false), ("ninety", "90", false), ("hundred", "100", true), ("thousand", "1000", true), ("million", "1000000", true),
    ("once", "1", true), ("twice", "2", true), ("double", "2", true), ("doubled", "2", true), ("doubles", "2", true), ("both", "2", true), ("triple", "3", true), ("triplicate", "3", true), ("duplicate", "2", true), ("quadruplicate", "4", true), ("quintuplicate", "5", true), ("pentaplicate", "5", true), ("sextuplicate", "6", true), ("half", "0.5", true),
    ("first", "1", true), ("second", "2", true), ("third", "3", true), ("fourth", "4", true),
    ("một", "1", true), ("hai", "2", true), ("ba", "3", false), ("bốn", "4", false), ("tư", "4", true), ("năm", "5", true), ("sáu", "6", false),
    ("bảy", "7", false), ("tám", "8", false), ("chín", "9", true), ("mười", "10", true), ("đôi", "2", true), ("nửa", "0.5", true), ("trăm", "100", true), ("nghìn", "1000", true), ("triệu", "1000000", true),
];

/// Words before a number, longest first. The last value: the word may mean something else ("trên", "higher than" compares).
const BEFORE: [(&str, Direction, bool); 74] = [
    ("greater than or equal to", Direction::AtLeast, false), ("less than or equal to", Direction::AtMost, false),
    ("not less than", Direction::AtLeast, false), ("no less than", Direction::AtLeast, false), ("no fewer than", Direction::AtLeast, false),
    ("not more than", Direction::AtMost, false), ("no more than", Direction::AtMost, false),
    ("at least", Direction::AtLeast, false), ("a minimum of", Direction::AtLeast, false), ("minimum of", Direction::AtLeast, false),
    ("at most", Direction::AtMost, false), ("a maximum of", Direction::AtMost, false), ("maximum of", Direction::AtMost, false), ("up to", Direction::AtMost, false),
    ("more than", Direction::More, false), ("greater than", Direction::More, true), ("higher than", Direction::More, true), ("exceeding", Direction::More, false),
    ("exceeds", Direction::More, false), ("exceeded", Direction::More, false), ("over", Direction::More, false), ("above", Direction::More, false),
    ("longer than", Direction::More, true), ("older than", Direction::More, true), ("larger than", Direction::More, true), ("beyond", Direction::More, true), ("in excess of", Direction::More, false),
    ("younger than", Direction::Less, true), ("shorter than", Direction::Less, true), ("smaller than", Direction::Less, true), ("under the age of", Direction::Less, false), ("over the age of", Direction::More, false), ("above the age of", Direction::More, false), ("below the age of", Direction::Less, false),
    ("trẻ hơn", Direction::Less, true), ("ngắn hơn", Direction::Less, true), ("dài hơn", Direction::More, true),
    ("less than", Direction::Less, false), ("fewer than", Direction::Less, false), ("lower than", Direction::Less, true), ("below", Direction::Less, false), ("under", Direction::Less, false),
    ("approximately", Direction::About, false), ("approx.", Direction::About, false), ("about", Direction::About, false), ("around", Direction::About, false),
    ("roughly", Direction::About, false), ("circa", Direction::About, false), ("ca.", Direction::About, false), ("nearly", Direction::About, false),
    ("almost", Direction::About, false), ("close to", Direction::About, true), ("some", Direction::About, true),
    ("ít nhất là", Direction::AtLeast, false), ("ít nhất", Direction::AtLeast, false), ("tối thiểu", Direction::AtLeast, false), ("không dưới", Direction::AtLeast, false), ("không ít hơn", Direction::AtLeast, false),
    ("nhiều nhất là", Direction::AtMost, false), ("nhiều nhất", Direction::AtMost, false), ("tối đa", Direction::AtMost, false), ("không quá", Direction::AtMost, false), ("lên đến", Direction::AtMost, true), ("lên tới", Direction::AtMost, true),
    ("nhiều hơn", Direction::More, true), ("lớn hơn", Direction::More, true), ("vượt quá", Direction::More, false), ("vượt", Direction::More, false),
    ("dưới", Direction::Less, false), ("chưa đến", Direction::Less, false), ("chưa tới", Direction::Less, false),
    ("khoảng", Direction::About, false), ("xấp xỉ", Direction::About, false), ("gần", Direction::About, true),
];
/// Words of a direction that are read as such only when nothing longer stands there, and never refuse a text by themselves.
const LOOSE: [(&str, Direction); 5] =
    [("nhỏ hơn", Direction::Less), ("thấp hơn", Direction::Less), ("cao hơn", Direction::More), ("hơn", Direction::More), ("trên", Direction::More)];
const COMPARED: [&str; 24] = [
    "cao", "thấp", "lớn", "nhỏ", "nhiều", "ít", "nhanh", "chậm", "dài", "ngắn", "tốt", "kém", "mạnh", "yếu", "nặng", "nhẹ", "dày", "mỏng", "sâu", "rộng", "âm", "ổn định", "bền", "tăng",
];
/// Words behind a number and its unit.
const AFTER: [(&str, Direction); 25] = [
    ("or more", Direction::AtLeast), ("or higher", Direction::AtLeast), ("or above", Direction::AtLeast), ("and above", Direction::AtLeast),
    ("or older", Direction::AtLeast), ("and older", Direction::AtLeast), ("or over", Direction::AtLeast), ("and over", Direction::AtLeast), ("or longer", Direction::AtLeast), ("or larger", Direction::AtLeast), ("or greater", Direction::AtLeast),
    ("or younger", Direction::AtMost), ("and younger", Direction::AtMost), ("and under", Direction::AtMost), ("or shorter", Direction::AtMost), ("or smaller", Direction::AtMost), ("and below", Direction::AtMost),
    ("or less", Direction::AtMost), ("or fewer", Direction::AtMost), ("or lower", Direction::AtMost), ("or below", Direction::AtMost),
    ("trở lên", Direction::AtLeast), ("hoặc hơn", Direction::AtLeast), ("trở xuống", Direction::AtMost), ("hoặc ít hơn", Direction::AtMost),
];

const LABELS: [(&str, &str); 30] = [
    ("table", "table"), ("tables", "table"), ("tab.", "table"), ("bảng", "table"), ("figure", "figure"), ("figures", "figure"), ("fig.", "figure"), ("figs.", "figure"), ("fig", "figure"), ("figs", "figure"), ("hình", "figure"),
    ("section", "section"), ("sections", "section"), ("mục", "section"), ("chapter", "section"), ("chương", "section"), ("phần", "section"),
    ("equation", "equation"), ("equations", "equation"), ("eq.", "equation"), ("eqs.", "equation"), ("phương trình", "equation"), ("công thức", "equation"),
    ("page", "page"), ("pages", "page"), ("trang", "page"), ("appendix", "section"), ("phụ lục", "section"), ("scheme", "figure"), ("sơ đồ", "figure"),
];

/// Words of a text that say that a printed sign could not be read.
const SAYS_UNREAD: [&str; 12] = [
    "không đọc được", "không đọc ra", "chưa đọc được", "không nhận ra dấu", "dấu không rõ", "không rõ dấu",
    "could not be read", "cannot be read", "can not be read", "not readable", "unreadable", "\u{FFFD}",
];

struct Scan {
    chars: Vec<char>,
    /// The same text in small letters, one for one.
    small: Vec<char>,
    /// `1.400` can be a thousand here.
    dot_groups: bool,
    /// `1,400` is a thousand here and never a decimal number.
    comma_groups: bool,
}

impl Scan {
    fn new(text: &str, language: &str) -> Self {
        let chars: Vec<char> = crate::screen::nfc(text).chars().map(|character| if matches!(character, '\u{A0}' | '\u{202F}' | '\u{2009}' | '\u{2007}') { ' ' } else { character }).collect();
        let small = chars.iter().map(|character| character.to_lowercase().next().unwrap_or(*character)).collect();
        let dot_groups = ["vi", "de", "fr", "es", "it", "pt", "nl", "id", "da", "sv"].iter().any(|with| language.to_lowercase().starts_with(with));
        Self { chars, small, dot_groups, comma_groups: language.to_lowercase().starts_with("en") }
    }

    fn at(&self, index: usize) -> Option<char> {
        self.chars.get(index).copied()
    }

    fn before(&self, index: usize) -> Option<char> {
        index.checked_sub(1).and_then(|index| self.at(index))
    }

    fn printed(&self, from: usize, to: usize) -> String {
        self.chars[from..to.min(self.chars.len())].iter().collect::<String>().trim().to_string()
    }

    fn after_spaces(&self, mut index: usize) -> usize {
        while self.at(index).is_some_and(char::is_whitespace) {
            index += 1;
        }
        index
    }

    /// Does the word end here: is the next character no letter?
    fn ends(&self, index: usize) -> bool {
        self.at(index).is_none_or(|character| !character.is_alphabetic())
    }

    /// The word stands at `index`, in small letters when `small`.
    fn reads(&self, index: usize, word: &str, small: bool) -> Option<usize> {
        let text = if small { &self.small } else { &self.chars };
        let word: Vec<char> = word.chars().collect();
        let end = index + word.len();
        (end <= text.len() && text[index..end] == word[..]).then_some(end)
    }

    /// The word stands right before `index`; spaces between them do not count.
    fn preceded(&self, index: usize, word: &str) -> Option<usize> {
        let mut end = index;
        while end > 0 && self.chars[end - 1].is_whitespace() {
            end -= 1;
        }
        let start = end.checked_sub(word.chars().count())?;
        self.reads(start, word, true)?;
        (start == 0 || !self.chars[start - 1].is_alphabetic()).then_some(start)
    }

    /// The end of a number that begins here with a digit: `1,400.5`, `1 400`. A separator counts only between digits.
    fn digits(&self, start: usize) -> usize {
        let run = |mut index: usize| {
            while self.at(index).is_some_and(|character| character.is_ascii_digit()) {
                index += 1;
            }
            index
        };
        let mut end = run(start);
        let first = end - start;
        let mut spaced = first <= 3;
        while let Some(separator) = self.at(end) {
            let next = run(end + 1);
            let size = next - (end + 1);
            match separator {
                '.' | ',' if size > 0 => {
                    spaced = false;
                    end = next;
                }
                // `1 400`: a space groups only three digits, and only when no other digit or unit of the row begins there.
                ' ' if spaced && size == 3 && first > 0 && self.chars[start] != '0' && !matches!(self.at(next), Some('.' | ',' | ':')) && self.groups_by_space(start) => end = next,
                _ => break,
            }
        }
        end
    }

    /// A space groups digits only where no list and no table row stands around it.
    fn groups_by_space(&self, start: usize) -> bool {
        !self.before(start).is_some_and(|character| character.is_ascii_digit()) && !(start >= 2 && self.chars[start - 1] == ' ' && self.chars[start - 2].is_ascii_digit())
    }

    /// Every way to read the digits of a number, without a zero that says nothing.
    fn values(&self, digits: &str) -> Vec<String> {
        let digits: String = digits.chars().filter(|character| *character != ' ').collect();
        let plain = |whole: &str, rest: &str| {
            let whole = whole.trim_start_matches('0');
            let rest = rest.trim_end_matches('0');
            let whole = if whole.is_empty() { "0" } else { whole };
            if rest.is_empty() { whole.to_string() } else { format!("{whole}.{rest}") }
        };
        let without = |text: &str| text.replace(['.', ','], "");
        let separators: Vec<(usize, char)> = digits.char_indices().filter(|(_, character)| matches!(character, '.' | ',')).collect();
        let Some(&(last, separator)) = separators.last() else { return vec![plain(&digits, "")] };
        let (whole, rest) = (&digits[..last], &digits[last + 1..]);
        if separators.len() > 1 {
            // `1.400.000` groups with one sign; `1,400.5` has the decimal sign last.
            let same = separators.iter().all(|(_, other)| *other == separator);
            return vec![if same { plain(&without(&digits), "") } else { plain(&without(whole), rest) }];
        }
        let can_group = rest.len() == 3 && (1..=3).contains(&whole.len()) && !whole.starts_with('0');
        let (decimal, grouped) = (plain(whole, rest), plain(&without(&digits), ""));
        match (can_group, separator) {
            (true, ',') if self.comma_groups => vec![grouped],
            (true, ',') => vec![decimal, grouped],
            (true, _) if self.dot_groups => vec![decimal, grouped],
            _ => vec![decimal],
        }
    }

    /// A power of ten behind the digits: `·10¹⁰`, `× 10^-3`, `x10−3`, `e-5`. The power and where it ends.
    fn power(&self, end: usize) -> Option<(i32, usize)> {
        let mut index = self.after_spaces(end);
        if !matches!(self.at(index), Some('·' | '×' | 'x' | 'X' | '*' | '∙' | '⋅' | '•' | '.')) {
            return None;
        }
        index = self.after_spaces(index + 1);
        self.reads(index, "10", false)?;
        self.exponent(index + 2)
    }

    /// The exponent that begins here: raised digits, or `^` with digits.
    fn exponent(&self, mut index: usize) -> Option<(i32, usize)> {
        let caret = self.at(index) == Some('^');
        if caret {
            index += 1;
            if matches!(self.at(index), Some('{' | '(')) {
                index += 1;
            }
        }
        let signed = self.at(index).is_some_and(|character| character == '⁻' || caret && is_minus(character) || is_dash(character) && self.at(index + 1).and_then(raised).is_some());
        if signed || self.at(index) == Some('⁺') {
            index += 1;
        }
        let (mut value, begin) = (0i32, index);
        while let Some(digit) = self.at(index).and_then(|character| raised(character).or(if caret { character.to_digit(10) } else { None })) {
            value = value.saturating_mul(10).saturating_add(digit as i32);
            index += 1;
        }
        if index == begin {
            return None;
        }
        if caret && matches!(self.at(index), Some('}' | ')')) {
            index += 1;
        }
        Some((if signed { -value } else { value }, index))
    }

    /// One unit word at `index`, the longest that stands there.
    fn unit_word(&self, index: usize) -> Option<(&'static str, usize)> {
        let mut best: Option<(&'static str, usize)> = None;
        for (unit, spellings) in &UNITS {
            for spelling in *spellings {
                let long = spelling.chars().count() > 3;
                let Some(end) = self.reads(index, spelling, false).or_else(|| self.reads(index, spelling, true).filter(|_| long)) else { continue };
                // "15 lần lượt" is "15, in turn", not fifteen times.
                if *spelling == "lần" && self.reads(self.after_spaces(end), "lượt", true).is_some() { continue; }
                let letter = spelling.chars().last().is_some_and(char::is_alphabetic);
                if (!letter || self.ends(end)) && best.is_none_or(|(_, longest)| end > longest) {
                    best = Some((unit, end));
                }
            }
        }
        best
    }

    /// The unit behind a number: `kJ mol⁻¹`, `kJ/mol`, `°C per min`, `°C mỗi phút`.
    fn unit(&self, end: usize) -> Option<(Unit, usize)> {
        // "30-min intervals": the dash joins the number and its unit.
        let joined = || self.at(end).filter(|sign| matches!(sign, '-' | '‐' | '‑')).and_then(|_| self.unit_word(end + 1));
        let (first, mut end) = self.unit_word(end).or_else(|| self.unit_word(self.after_spaces(end))).or_else(joined)?;
        let mut unit = Unit::new();
        let own = |scan: &Self, end: usize| scan.unit_power(end).unwrap_or((1, end));
        let (power, next) = own(self, end);
        end = next;
        unit.insert((first.to_string(), power));
        for _ in 0..3 {
            let mut index = self.after_spaces(end);
            let mut under = false;
            for word in ["/", "per ", "mỗi ", "trên mỗi ", "một "] {
                // "10 °C một phút" is a rate; "3 g một mẫu" is not known here and stays as it is.
                if let Some(after) = self.reads(index, word, true) {
                    (index, under) = (self.after_spaces(after), true);
                    break;
                }
            }
            if !under && matches!(self.at(index), Some('·' | '⋅' | '∙' | '•')) {
                index = self.after_spaces(index + 1);
            }
            // `g/100 g`: the amount is a part of the unit.
            let mut amount = String::new();
            if under {
                while let Some(digit) = self.at(index).filter(char::is_ascii_digit) {
                    amount.push(digit);
                    index += 1;
                }
                index = self.after_spaces(index);
            }
            // "8 min mỗi lần đo" is 8 min.
            let Some((next, after)) = self.unit_word(index).filter(|(next, _)| *next != "time") else { break };
            let power = self.unit_power(after);
            // Without "per" only a raised power says that the word belongs to the unit.
            if !under && power.is_none() {
                break;
            }
            let (power, after) = power.unwrap_or((1, after));
            unit.insert((format!("{amount}{next}"), if under { -power } else { power }));
            end = after;
        }
        Some((unit, end))
    }

    /// The power of a unit word: `⁻¹`, `²`, `^-1`, `-1` when nothing else follows.
    fn unit_power(&self, end: usize) -> Option<(i32, usize)> {
        if let Some(found) = self.exponent(end) {
            return Some(found);
        }
        let digit = self.at(end + 1).and_then(|character| character.to_digit(10)).filter(|digit| (1..=3).contains(digit))?;
        let alone = self.at(end + 2).is_none_or(|character| !character.is_ascii_digit() && !(matches!(character, '.' | ',') && self.at(end + 3).is_some_and(|next| next.is_ascii_digit())));
        (self.at(end).is_some_and(is_dash) && alone).then_some((-(digit as i32), end + 2))
    }

    /// The direction before `start`, and where it begins.
    fn direction_before(&self, start: usize) -> Option<(Direction, bool, bool)> {
        let mut index = start;
        while index > 0 && self.chars[index - 1].is_whitespace() {
            index -= 1;
        }
        let drawn = match self.before(index) {
            Some('≥' | '⩾' | '≧') => Some(Direction::AtLeast),
            Some('≤' | '⩽' | '≦') => Some(Direction::AtMost),
            Some('>') => Some(Direction::More),
            Some('<') => Some(Direction::Less),
            Some('~' | '∼' | '≈' | '≃' | '≅') => Some(Direction::About),
            Some('±') => Some(Direction::PlusMinus),
            _ => None,
        };
        if let Some(direction) = drawn {
            return Some((direction, true, false));
        }
        for (word, direction, loose) in BEFORE {
            if self.preceded(index, word).is_some() {
                // "between 10 and more than 20" has the number behind the word; "không dưới" is longer than "dưới".
                return Some((direction, false, loose));
            }
        }
        let (word, direction) = LOOSE.iter().find(|(word, _)| self.preceded(index, word).is_some())?;
        // "hơn 30%" is more than 30%, "cao hơn 30%" and "chậm hơn 2 lần" compare.
        let compares = *word != "hơn" || self.preceded(index, word).is_some_and(|at| COMPARED.iter().any(|word| self.preceded(at, word).is_some()));
        Some((*direction, false, compares))
    }

    fn direction_after(&self, end: usize) -> Option<Direction> {
        let index = self.after_spaces(end);
        if self.at(end) == Some('+') && !self.at(end + 1).is_some_and(|character| character.is_alphanumeric()) {
            return Some(Direction::AtLeast);
        }
        // A noun may stand between: "4 cups or more", "4 tách mỗi ngày trở lên".
        let mut index = index;
        for _ in 0..5 {
            if let Some((_, direction)) = AFTER.iter().find(|(word, _)| self.reads(index, word, true).is_some_and(|end| self.ends(end))) {
                return Some(*direction);
            }
            let mut next = index;
            while self.at(next).is_some_and(|character| character.is_alphabetic() || character == '/') {
                next += 1;
            }
            if next == index {
                return None;
            }
            index = self.after_spaces(next);
        }
        None
    }

    fn label(&self, start: usize) -> Option<&'static str> {
        let start = if self.before(start) == Some('(') { start - 1 } else { start };
        LABELS.iter().find(|(word, _)| self.preceded(start, word).is_some()).map(|(_, label)| *label)
    }

    /// The numbers of the text, in order.
    fn numbers(&self) -> Vec<Number> {
        self.read().0
    }

    /// The numbers of the text, in order, and the lengths of its lists of numbers.
    fn read(&self) -> (Vec<Number>, BTreeSet<String>) {
        let mut numbers: Vec<Number> = Vec::new();
        let mut index = 0;
        while let Some(character) = self.at(index) {
            if character == '[' {
                if let Some(end) = self.citation(index, &mut numbers) {
                    index = end;
                    continue;
                }
            }
            if character.is_alphabetic() {
                index = self.word(index, &mut numbers);
                continue;
            }
            if !character.is_ascii_digit() {
                index += 1;
                continue;
            }
            index = self.number(index, &mut numbers);
        }
        let mut lists = BTreeSet::new();
        self.share(&mut numbers, &mut lists);
        (numbers, lists)
    }

    /// As `read`, with each date as one number in the place of its parts, and each named reference as a citation.
    fn with_names(&self) -> (Vec<Number>, BTreeSet<String>) {
        let (mut numbers, lists) = self.read();
        for (start, end, named) in self.dates().into_iter().map(|date| (date.start, date.end, vec![date])).chain(self.named_references()) {
            let at = numbers.iter().position(|number| number.end > start).unwrap_or(numbers.len());
            numbers.retain(|number| number.end <= start || number.start >= end);
            numbers.splice(at..at, named);
        }
        (numbers, lists)
    }

    /// `[24]`, `[42,43]`, `[5–8]`: each number of it is a citation. Where it ends.
    fn citation(&self, start: usize, numbers: &mut Vec<Number>) -> Option<usize> {
        let end = (start + 1..(start + 60).min(self.chars.len())).find(|index| self.chars[*index] == ']')?;
        let inside: String = self.chars[start + 1..end].iter().map(|character| if is_dash(*character) { '-' } else { *character }).collect();
        if inside.is_empty() || !inside.chars().all(|character| character.is_ascii_digit() || matches!(character, ',' | ';' | '-' | ' ')) {
            return None;
        }
        let mut found = Vec::new();
        for part in inside.split([',', ';']) {
            let ends: Vec<u32> = part.split('-').map(|number| number.trim().parse().ok()).collect::<Option<_>>()?;
            match ends[..] {
                [one] => found.push(one),
                [from, to] if from <= to && to - from < 100 => found.extend(from..=to),
                _ => return None,
            }
        }
        numbers.extend(found.into_iter().map(|number| Number { kind: Kind::Citation, ..plain(format!("[{number}]"), vec![number.to_string()], start, end + 1) }));
        Some(end + 1)
    }

    /// Steps over a word. A counting word is a number, a name with digits in it is none.
    fn word(&self, start: usize, numbers: &mut Vec<Number>) -> usize {
        let mut end = start;
        while self.at(end).is_some_and(char::is_alphabetic) {
            end += 1;
        }
        if self.at(end).is_some_and(|character| character.is_ascii_digit() || SUBSCRIPTS.contains(character)) {
            // `C18:2`, `CO2`, `s000040`; the sign between the digits belongs to the name.
            while self.at(end).is_some_and(|character| {
                character.is_alphanumeric() || SUBSCRIPTS.contains(character) || matches!(character, ':' | '.' | '_') && self.at(end + 1).is_some_and(|next| next.is_ascii_digit())
            }) {
                end += 1;
            }
            return end;
        }
        let word: String = self.small[start..end].iter().collect();
        if let Some((_, value, weak)) = WORDS.iter().find(|(name, _, _)| *name == word) {
            // "phần trăm" is a unit, "thứ hai" and "ba lan" are names.
            let name = self.preceded(start, "phần").is_some() || self.preceded(start, "thứ").is_some() || self.reads(start, "ba lan", true).is_some();
            if !name {
                let unit = self.unit(end);
                let (direction, _, loose) = self.direction_before(start).map_or((None, false, false), |(direction, drawn, loose)| (Some(direction), drawn, loose));
                numbers.push(Number { word: true, weak: *weak, unit: unit.map(|(unit, _)| unit), direction, loose, ..plain(word, vec![value.to_string()], start, end) });
            }
        }
        end
    }

    /// Reads the number that begins at `start`. Where it ends.
    fn number(&self, start: usize, numbers: &mut Vec<Number>) -> usize {
        let mut end = self.digits(start);
        // `27:1`, `1/3`, `12/3/2020`.
        let mut joined = end;
        while matches!(self.at(joined), Some(':' | '/')) && self.at(joined + 1).is_some_and(|character| character.is_ascii_digit()) {
            joined = self.digits(joined + 1);
        }
        // `94.11/30.72` are two values with a sign between them.
        if self.chars[start..joined].contains(&'/') && self.chars[start..joined].iter().any(|character| matches!(character, '.' | ',')) {
            joined = end;
        }
        // `5/10/15%` are levels that share a unit, not a ratio; two shares of a whole, `80/20%`, stay one.
        let shares: u32 = self.chars[start..joined].iter().collect::<String>().split('/').filter_map(|part| part.parse::<u32>().ok()).sum();
        if self.chars[start..joined].contains(&'/') && self.at(self.after_spaces(joined)) == Some('%') && shares != 100 {
            joined = end;
        }
        if joined > end {
            let printed = self.printed(start, joined);
            let (direction, drawn, loose) = self.direction_before(start).map_or((None, false, false), |(direction, drawn, loose)| (Some(direction), drawn, loose));
            let mut value = printed.replace(',', ".").replace(' ', "");
            // "80:20" and "80/20" are the same mixture; "1:3" and "1/3" are not the same.
            if value.split(['/', ':']).filter_map(|part| part.parse::<u32>().ok()).sum::<u32>() == 100 {
                value = value.replace('/', ":");
            }
            numbers.push(Number { kind: Kind::Joined, direction, drawn, loose, unread: self.unread(start), ..plain(printed, vec![value], start, joined) });
            return joined;
        }
        let digits: String = self.chars[start..end].iter().collect();
        // A list mark such as `(1)` or `2)` counts, it measures nothing.
        let marks = self.before(start) == Some('(') && self.at(end) == Some(')') && digits.len() <= 2;
        // The minus: a dash that touches the digit and has no number before it.
        let dash = self.before(start).filter(|character| is_dash(*character)).map(|_| start - 1).or_else(|| (start >= 2 && self.chars[start - 1] == ' ' && self.chars[start - 2] == '−' && !self.follows_a_number(start - 2)).then(|| start - 2));
        let minus = dash.is_some_and(|dash| !self.follows_a_number(dash) && !self.before(dash).is_some_and(char::is_alphabetic));
        let begin = if minus { dash.unwrap_or(start) } else { start };
        let label = self.label(begin);
        let (mut values, mut power) = (self.values(&digits), None);
        if let Some((exponent, after)) = self.power(end) {
            (power, end) = (Some(exponent), after);
        } else if digits == "10" {
            if let Some((exponent, after)) = self.exponent(end) {
                (values, power, end) = (vec!["1".into()], Some(exponent), after);
            }
        } else if matches!(self.at(end), Some('e' | 'E')) {
            let sign = self.at(end + 1).filter(|character| is_minus(*character) || *character == '+');
            let from = end + 1 + usize::from(sign.is_some());
            let stop = (from..self.chars.len()).find(|index| !self.chars[*index].is_ascii_digit()).unwrap_or(self.chars.len());
            if let Ok(exponent) = self.chars[from.min(stop)..stop].iter().collect::<String>().parse::<i32>() {
                (power, end) = (Some(if sign.is_some_and(is_minus) { -exponent } else { exponent }), stop);
            }
        }
        // `3D`, `5a`: letters that are no unit belong to a name.
        let unit = self.unit(end);
        let touches = self.at(end).is_some_and(char::is_alphabetic);
        if touches && unit.as_ref().is_none_or(|_| self.unit_word(end).is_none()) && !["st", "nd", "rd", "th"].iter().any(|ending| self.reads(end, ending, true).is_some()) {
            while self.at(end).is_some_and(char::is_alphanumeric) {
                end += 1;
            }
            return end;
        }
        let after = unit.as_ref().map_or(end, |(_, after)| *after);
        let repeats = unit.as_ref().is_some_and(|(unit, _)| unit.iter().all(|(name, _)| name == "time")) && !self.compares_times(begin, after);
        let behind = self.direction_after(after);
        let (direction, drawn, loose) = match (self.direction_before(begin), behind) {
            (_, Some(direction)) => (Some(direction), false, false),
            (Some((direction, drawn, loose)), _) => {
                let named = |names: &[&str]| unit.as_ref().is_some_and(|(unit, _)| unit.iter().any(|(name, _)| names.contains(&name.as_str())));
                // "over 3 months" can be "during 3 months"; "trên 30%" is over 30%, "trên 45 mẫu" is on 45 samples.
                let during = self.preceded(begin, "over").is_some() && named(&["s", "min", "h", "day", "week", "month", "year"]);
                let share = self.preceded(begin, "trên").is_some() && named(&["%"]);
                // "khoảng" is "about" and also "the range": "trong khoảng 94–105", "khoảng 4 đến 6".
                let range = self.preceded(begin, "khoảng").is_some_and(|at| self.preceded(at, "trong").is_some() || self.opens_a_range(after));
                (Some(direction), drawn, during || range || loose && !share)
            }
            _ => (None, false, false),
        };
        if !marks || label.is_some() {
            numbers.push(Number {
                kind: label.map_or(Kind::Plain, Kind::Label),
                minus, power, direction, drawn, loose, repeats,
                unit: unit.map(|(unit, _)| unit),
                unread: self.unread(begin),
                ..plain(self.printed(begin, after), values, begin, after)
            });
        }
        after.max(end)
    }

    /// "Tăng 5 lần", "5 times higher": the number compares, it does not count repetitions.
    fn compares_times(&self, start: usize, end: usize) -> bool {
        let before = ["tăng", "giảm", "gấp", "hơn", "lên", "nhanh", "chậm", "increased", "decreased", "rose", "fell", "by", "grew", "khoảng", "about"].iter().any(|word| self.preceded(start, word).is_some());
        let fold = self.chars[start..end].iter().collect::<String>().to_lowercase().contains("fold");
        let behind = self.after_spaces(end);
        fold || before || ["higher", "lower", "more", "less", "greater", "larger", "smaller", "faster", "slower", "as ", "the ", "cao", "thấp", "nhiều", "ít", "lớn", "nhỏ", "nhanh", "so với"].iter().any(|word| self.reads(behind, word, true).is_some())
    }

    /// The number that ends here is the first one of a range.
    fn opens_a_range(&self, end: usize) -> bool {
        let index = self.after_spaces(end);
        let after = ["–", "-", "−", "—", "đến ", "tới "].iter().find_map(|sign| self.reads(index, sign, true));
        after.map(|after| self.after_spaces(after)).is_some_and(|next| self.at(next).is_some_and(|character| character.is_ascii_digit() || is_dash(character)))
    }

    /// A sign that could not be read stands right before the number.
    fn unread(&self, start: usize) -> bool {
        let mut index = start;
        while index > 0 && self.chars[index - 1].is_whitespace() {
            index -= 1;
        }
        self.before(index) == Some(UNREAD)
    }

    /// A number, its unit or a closing bracket stands before the dash: the dash makes a range.
    fn follows_a_number(&self, dash: usize) -> bool {
        let Some(before) = self.before(dash) else { return false };
        if before.is_ascii_digit() || matches!(before, '%' | '°' | ')') || raised(before).is_some() {
            return true;
        }
        // "4 – 6%": spaces on both sides.
        before == ' ' && self.at(dash + 1) == Some(' ') && dash >= 2 && (self.chars[dash - 2].is_ascii_digit() || self.chars[dash - 2] == '%')
    }

    /// A list shares its unit, a range its unit and its direction.
    fn share(&self, numbers: &mut [Number], lists: &mut BTreeSet<String>) {
        let between = |left: &Number, right: &Number| -> String { self.small[left.end.min(right.start)..right.start].iter().collect::<String>().trim().to_string() };
        for index in (1..numbers.len()).rev() {
            let (left, right) = (&numbers[index - 1], &numbers[index]);
            let list = [",", ";", "and", "or", "to", "và", "hoặc", "hay", "đến", "tới", ", and", ", or", "và khoảng", "–", "-", "−", "—", "±", "/"].contains(&between(left, right).as_str());
            if list && left.kind == Kind::Plain && right.kind == Kind::Plain && left.unit.is_none() {
                let unsure = between(left, right) == ";" && (left.direction == Some(Direction::PlusMinus) || right.unit.as_ref().is_some_and(|unit| unit.iter().any(|(name, _)| name == "%"))) || right.unsure_unit;
                (numbers[index - 1].unit, numbers[index - 1].unsure_unit, numbers[index - 1].borrowed) = (right.unit.clone(), unsure, right.unit.is_some());
            }
        }
        // "Hình 2 và 3", "Figures 2, 3": the label is said once.
        for index in 1..numbers.len() {
            let (left, right) = (&numbers[index - 1], &numbers[index]);
            let goes_on = [",", "and", "và", ", and", ", và", "–", "-", "to", "đến", "&"].contains(&between(left, right).as_str());
            if matches!(left.kind, Kind::Label(_)) && right.kind == Kind::Plain && goes_on && right.unit.is_none() && right.power.is_none() && !right.word && right.values.iter().all(|value| value.len() < 3 && !value.contains('.')) {
                numbers[index].kind = left.kind;
            }
        }
        // How many numbers a list has: "six rates" may be said of a list of six.
        let mut from = 0;
        for index in 1..=numbers.len() {
            let goes_on = index < numbers.len() && [",", ";", "and", "và", ", and", ", và", "or", "hoặc"].contains(&between(&numbers[index - 1], &numbers[index]).as_str());
            if !goes_on {
                if index - from > 1 && numbers[from].direction.is_some() {
                    numbers[from].list = numbers[from + 1..index].iter().flat_map(|number| number.values.clone()).collect();
                }
                if index - from > 2 {
                    lists.insert((index - from).to_string());
                }
                from = index;
            }
        }
        for index in 1..numbers.len() {
            let (left, right) = (&numbers[index - 1], &numbers[index]);
            let range = ["to", "đến", "tới", "–", "-", "−", "—"].contains(&between(left, right).as_str());
            if range && right.direction.is_none() && left.direction == Some(Direction::About) {
                // The second number of "about 4–6%" is about 6%; a text may also give it bare.
                (numbers[index].direction, numbers[index].loose) = (left.direction, true);
            }
        }
    }
}

fn plain(printed: String, values: Vec<String>, start: usize, end: usize) -> Number {
    Number {
        printed, kind: Kind::Plain, values, minus: false, power: None, unit: None, direction: None, drawn: false, loose: false,
        unread: false, word: false, weak: false, unsure_unit: false, borrowed: false, repeats: false, list: Vec::new(), start, end,
    }
}

/// The values of a text that can tell two texts apart: without the numbers of figures, tables and citations, and without 1.
pub fn values(text: &str, language: &str) -> Vec<String> {
    let measured = |number: &Number| matches!(number.kind, Kind::Plain | Kind::Joined) && !(number.weak && number.unit.is_none());
    Scan::new(text, language).numbers().into_iter().filter(measured).filter_map(|number| number.values.into_iter().next()).filter(|value| value != "1").collect()
}

/// The passages that a text cites, and the whole document for the names of its tables and figures.
pub struct Passages {
    cited: Vec<Number>,
    lists: BTreeSet<String>,
    /// A row of a table has its units in the heading of the table, so a number there may have no unit.
    row: bool,
    whole: Vec<Number>,
}

/// The numbers of the whole text that is read, once for a document.
#[derive(Clone)]
pub struct Whole(Vec<Number>);

impl Whole {
    pub fn new(text: &str, language: &str) -> Self {
        Self(Scan::new(text, language).numbers())
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.0.len()
    }
}

impl Passages {
    /// `cited`: the texts of the cited passages, in order.
    pub fn new(cited: &str, whole: &Whole, language: &str) -> Self {
        let scan = Scan::new(cited, language);
        let (mut numbers, lists) = scan.read();
        numbers.extend(scan.dates_and_ranges());
        numbers.extend(scan.named_references().into_iter().flat_map(|(_, _, marks)| marks));
        numbers.extend(references::raised_marks(cited));
        Self { cited: numbers, lists, row: cited.contains(" | "), whole: whole.0.clone() }
    }

    /// The numbers of a text (in the output language) that the cited passages do not have as the text gives them.
    pub fn alarms(&self, text: &str, language: &str) -> Vec<Alarm> {
        let small = text.to_lowercase();
        let says_unread = SAYS_UNREAD.iter().any(|words| small.contains(words));
        let (numbers, own_lists) = Scan::new(text, language).with_names();
        let mut alarms: Vec<Alarm> = Vec::new();
        for number in numbers.iter().filter(|number| !number.weak || number.unit.is_some() && number.printed != "một") {
            // "Six rates" of a passage that lists six, "three rates (7.5, 10 and 12.5)": the list is there to count.
            if number.word && number.unit.is_none() && number.values.iter().any(|value| self.lists.contains(value) || own_lists.contains(value)) {
                continue;
            }
            if let Some(fault) = self.fault(number, says_unread) {
                let alarm = Alarm { printed: number.printed.clone(), fault };
                if !alarms.contains(&alarm) {
                    alarms.push(alarm);
                }
            }
        }
        alarms
    }

    /// The numbers of a text that stand in the passages, each as the text prints it. A small count ("3 groups") names nothing.
    pub fn known(&self, text: &str, language: &str) -> Vec<String> {
        let names = |number: &Number| !matches!(number.kind, Kind::Citation | Kind::Label(_)) && !number.word && (number.unit.is_some() || number.values.iter().any(|value| value.len() > 1));
        Scan::new(text, language).with_names().0.into_iter().filter(|number| names(number) && self.fault(number, true).is_none()).map(|number| number.printed).collect()
    }

    /// How many numbers of a text could be looked up.
    pub fn count(&self, text: &str, language: &str) -> usize {
        Scan::new(text, language).numbers().iter().filter(|number| matches!(number.kind, Kind::Plain | Kind::Joined) && !number.word).count()
    }

    /// The text names a figure of the document by its number: "only in Figure 2".
    pub fn names_a_figure(&self, text: &str, language: &str) -> bool {
        Scan::new(text, language).numbers().iter().any(|number| number.kind == Kind::Label("figure") && self.fault(number, true).is_none())
    }

    fn fault(&self, number: &Number, says_unread: bool) -> Option<Fault> {
        let same = |other: &&Number| other.values.iter().any(|value| number.values.contains(value));
        match number.kind {
            Kind::Citation => return (!self.cited.iter().filter(|other| other.kind == Kind::Citation).any(|other| same(&other))).then_some(Fault::Citation),
            Kind::Label(_) => {
                // A heading prints the bare number of its section.
                let known = self.whole.iter().chain(&self.cited).filter(|other| other.kind == number.kind || number.kind == Kind::Label("section")).any(|other| same(&other));
                return (!known).then_some(Fault::Label);
            }
            _ => {}
        }
        let found: Vec<&Number> = self.cited.iter().filter(|other| !matches!(other.kind, Kind::Citation | Kind::Label(_))).filter(same).collect();
        // Each check leaves the numbers of the passage that still fit; the first one that leaves none names the fault.
        let mut left = found;
        for (fault, fits) in [
            (Fault::Missing, &(|_: &Number| true) as &dyn Fn(&Number) -> bool),
            (Fault::Sign, &|other: &Number| other.minus == number.minus),
            (Fault::Power, &|other: &Number| other.power == number.power),
            (Fault::Unit, &|other: &Number| self.unit_fits(number, other)),
            (Fault::Unread, &|other: &Number| !other.unread || says_unread && number.direction.is_none()),
            (Fault::Direction, &|other: &Number| number.loose || number.direction.is_none() || number.direction == other.direction || self.said_of_the_list(number)),
            (Fault::LostDirection, &|other: &Number| number.direction.is_some() || !(other.drawn && lost_matters(other.direction))),
        ] {
            let known_unit = left.iter().any(|other| other.unit.is_some());
            left.retain(|other| fits(other));
            if left.is_empty() {
                return Some(if fault == Fault::Unit && (number.borrowed || !known_unit) { Fault::NoUnit } else { fault });
            }
        }
        None
    }

    /// "khoảng 200 và 425 °C" for "200 °C and about 425 °C": the word stands before the list, the passage has it further on.
    fn said_of_the_list(&self, number: &Number) -> bool {
        self.cited.iter().any(|other| other.direction == number.direction && other.values.iter().any(|value| number.list.contains(value)))
    }

    fn unit_fits(&self, number: &Number, other: &Number) -> bool {
        if number.unsure_unit || other.unsure_unit || number.repeats && other.unit.is_none() {
            return true;
        }
        match (&number.unit, &other.unit) {
            (None, _) => true,
            (Some(unit), Some(other)) => unit == other,
            // "18.5" in a row, "four times" that a text counts: the passage has no unit there.
            (Some(unit), None) => self.row || other.word && unit.iter().all(|(name, _)| name == "time"),
        }
    }
}

/// A lost "≥" or "<" is another statement. A lost "~" or "±" is not.
fn lost_matters(direction: Option<Direction>) -> bool {
    matches!(direction, Some(Direction::AtLeast | Direction::AtMost | Direction::More | Direction::Less))
}

#[cfg(test)]
#[path = "number_tests.rs"]
mod tests;
