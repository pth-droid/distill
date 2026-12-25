//! Dates in a text (F42). A date in digits, "31/6/2020" or "2020-06-31", and one in words, "June 31, 2020" or "ngày 31 tháng 6
//! năm 2020", are the same number. Nobody judges here whether the day exists: the document may print it that way.

use super::{is_dash, plain, Kind, Number, Scan};

/// Day, month and year; a side of a range may lack some of them.
type Parts = (Option<u32>, Option<u32>, Option<u32>);

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const JOINS: [&str; 7] = ["to", "and", "until", "through", "đến", "tới", "và"];

impl Scan {
    /// The dates of a text that have a day, a month and a year, each as one number.
    pub(super) fn dates(&self) -> Vec<Number> {
        let (mut dates, mut index) = (Vec::new(), 0);
        while index < self.chars.len() {
            match self.date(index) {
                Some((values, end)) => {
                    dates.push(self.dated(values, index, end));
                    index = end;
                }
                None => index += 1,
            }
        }
        dates
    }

    /// The dates of a passage: also both ends of a range that says the month or the year once, "June 1–30, 2020".
    pub(super) fn dates_and_ranges(&self) -> Vec<Number> {
        let mut dates = self.dates();
        for index in 0..self.chars.len() {
            let Some((first, end)) = self.side(index) else { continue };
            let Some((last, end)) = self.join(end).and_then(|next| self.side(next)) else { continue };
            let (month, year) = (first.1.or(last.1), first.2.or(last.2));
            for (day, own_month, own_year) in [first, last] {
                if let (Some(day), Some(month), Some(year)) = (day, own_month.or(month), own_year.or(year)) {
                    dates.push(self.dated(vec![value(day, month, year)], index, end));
                }
            }
        }
        dates
    }

    fn dated(&self, values: Vec<String>, start: usize, end: usize) -> Number {
        let (direction, drawn, loose) = self.direction_before(start).map_or((None, false, false), |(direction, drawn, loose)| (Some(direction), drawn, loose));
        Number { kind: Kind::Date, direction, drawn, loose, unread: self.unread(start), ..plain(self.printed(start, end), values, start, end) }
    }

    /// The date that begins here, in each way it can be read, and where it ends.
    fn date(&self, start: usize) -> Option<(Vec<String>, usize)> {
        if let Some(found) = self.date_in_digits(start) {
            return Some(found);
        }
        match self.side(start)? {
            ((Some(day), Some(month), Some(year)), end) => Some((vec![value(day, month, year)], end)),
            _ => None,
        }
    }

    /// `31/6/2020`, `31.06.2020`, `2020-06-31`. A language that writes the month first can mean both by `3/12/2020`.
    fn date_in_digits(&self, start: usize) -> Option<(Vec<String>, usize)> {
        if !self.begins(start) {
            return None;
        }
        let sign = |index: usize| self.at(index).map(|character| if is_dash(character) { '-' } else { character }).filter(|character| matches!(character, '/' | '.' | '-'));
        let (first, end) = self.run(start, 4)?;
        let separator = sign(end)?;
        let (second, middle) = self.run(end + 1, 2)?;
        if sign(middle) != Some(separator) {
            return None;
        }
        let (third, last) = self.run(middle + 1, 4)?;
        if sign(last).is_some() && self.at(last + 1).is_some_and(|character| character.is_ascii_digit()) {
            return None;
        }
        let read = |day: u32, month: u32, year: u32| ((1..=31).contains(&day) && (1..=12).contains(&month)).then(|| value(day, month, year));
        let values: Vec<String> = match (end - start, last - middle - 1) {
            (4, 1 | 2) => read(third, second, first).into_iter().collect(),
            (1 | 2, 4) => {
                let (day_first, month_first) = (read(first, second, third), read(second, first, third));
                if self.dot_groups && day_first.is_some() { day_first.into_iter().collect() } else { day_first.into_iter().chain(month_first).collect() }
            }
            _ => return None,
        };
        (!values.is_empty()).then_some((values, last))
    }

    /// "June 31, 2020", "31st of June 2020", "31 tháng 6 năm 2020", or a part of it: "June 1", "1", "30, 2020".
    fn side(&self, start: usize) -> Option<(Parts, usize)> {
        if !self.begins(start) {
            return None;
        }
        let (day, month, end) = if let Some((month, end)) = self.month(start) {
            let (day, end) = self.day(self.after_spaces(end))?;
            (day, Some(month), end)
        } else {
            let (day, end) = self.day(start)?;
            let next = self.after_spaces(end);
            let next = self.reads(next, "of ", true).map_or(next, |next| self.after_spaces(next));
            match self.month(next) {
                Some((month, end)) => (day, Some(month), end),
                None => (day, None, end),
            }
        };
        let mut next = self.after_spaces(end);
        if matches!(self.at(next), Some(',' | '/')) {
            next = self.after_spaces(next + 1);
        }
        let next = self.reads(next, "năm ", true).map_or(next, |next| self.after_spaces(next));
        let year = self.run(next, 4).filter(|(_, end)| next > 0 && end - next == 4);
        Some(((Some(day), month, year.map(|(year, _)| year)), year.map_or(end, |(_, end)| end)))
    }

    /// Where the second side of a range begins.
    fn join(&self, end: usize) -> Option<usize> {
        let next = self.after_spaces(end);
        let next = if self.at(next).is_some_and(is_dash) { next + 1 } else { JOINS.iter().find_map(|word| self.reads(next, word, true).filter(|end| self.ends(*end)))? };
        let next = self.after_spaces(next);
        Some(self.reads(next, "ngày ", true).map_or(next, |next| self.after_spaces(next)))
    }

    /// Nothing before it belongs to the same word or number.
    fn begins(&self, index: usize) -> bool {
        !self.before(index).is_some_and(|character| character.is_alphanumeric() || matches!(character, '/' | '.' | ',') && index > 1 && self.chars[index - 2].is_ascii_digit())
    }

    /// All digits that stand here, when there are at most `most`.
    pub(super) fn run(&self, start: usize, most: usize) -> Option<(u32, usize)> {
        let end = (start..self.chars.len()).find(|index| !self.chars[*index].is_ascii_digit()).unwrap_or(self.chars.len());
        (start < end && end - start <= most).then(|| self.chars[start..end].iter().collect::<String>().parse().ok()).flatten().map(|number| (number, end))
    }

    fn day(&self, start: usize) -> Option<(u32, usize)> {
        let (day, end) = self.run(start, 2).filter(|(day, _)| (1..=31).contains(day))?;
        let end = ["st", "nd", "rd", "th"].iter().find_map(|ending| self.reads(end, ending, true)).unwrap_or(end);
        self.ends(end).then_some((day, end))
    }

    /// "June", "Jun.", "Sept.", "tháng 6".
    fn month(&self, start: usize) -> Option<(u32, usize)> {
        if let Some(next) = self.reads(start, "tháng ", true) {
            return self.run(self.after_spaces(next), 2).filter(|(month, _)| (1..=12).contains(month));
        }
        let end = (start..self.chars.len()).find(|index| !self.chars[*index].is_alphabetic()).unwrap_or(self.chars.len());
        let word: String = self.small[start..end].iter().collect();
        let at = MONTHS.iter().position(|month| *month == word || word.len() == 3 && month.starts_with(&word) || word == "sept" && *month == "september")?;
        Some((at as u32 + 1, if self.at(end) == Some('.') { end + 1 } else { end }))
    }
}

fn value(day: u32, month: u32, year: u32) -> String {
    format!("{year}-{month}-{day}")
}
