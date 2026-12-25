//! The unit of a number that stands in a list (change `paper-profile`, F30): "38, 23, and 20 kg" gives each number the unit
//! that stands once at its end, and "7.8 ± 0.1 mg" gives it to the 7.8. Only the charts of a document use this.

/// The words that stand before the last number of a list.
const LAST: [&str; 4] = ["and", "và", "or", "hoặc"];

/// What stands between two numbers of a list.
#[derive(PartialEq)]
enum Between {
    Comma,
    /// The next number is the last one.
    Word,
}

/// The number at `start..end` takes `unit` from the end of its list, or from behind its own "± x".
pub(super) fn unit_follows(text: &str, start: usize, end: usize, unit: &str) -> bool {
    if unit.is_empty() || text[..start].trim_end().ends_with('±') {
        return false;
    }
    let spans: Vec<(usize, usize)> = super::chart_number_spans(text).collect();
    let Some(first) = spans.iter().position(|span| *span == (start, end)) else { return false };
    let mut at = first;
    let mut behind = own_end(text, &spans, &mut at);
    let spread = behind != end;
    let mut numbers = 1;
    let mut word = false;
    loop {
        if !super::chart_trailing_digits(&text[behind..]) && super::chart_unit_follows(&text[behind..], unit) {
            break;
        }
        let Some(next) = spans.get(at + 1) else { return false };
        match between(&text[behind..next.0]) {
            Some(link) if !word => word = link == Between::Word,
            _ => return false,
        }
        at += 1;
        numbers += 1;
        behind = own_end(text, &spans, &mut at);
    }
    // "38, 23 kg" can be one number with a decimal comma and a space too many. A third number, a word, a decimal mark, a sign
    // or a "±" shows that it is a list.
    let bare = |(start, end): (usize, usize)| text[start..end].bytes().all(|byte| byte.is_ascii_digit());
    let signed = numbers == 2 && text[..spans[at].0].ends_with(['-', '−', '+']);
    let one_number = numbers == 2 && !word && !spread && !signed && bare(spans[first]) && bare(spans[at]) && spans[at].1 == behind;
    !one_number || first > 0 && between(&text[spans[first - 1].1..start]) == Some(Between::Comma)
}

/// The end of a number with its own "± x"; `at` moves to the x.
fn own_end(text: &str, spans: &[(usize, usize)], at: &mut usize) -> usize {
    let end = spans[*at].1;
    match spans.get(*at + 1) {
        Some(next) if text[end..next.0].trim() == "±" => {
            *at += 1;
            next.1
        }
        _ => end,
    }
}

fn between(words: &str) -> Option<Between> {
    // The sign of the next number stands directly before it.
    let words = words.strip_suffix(['-', '−', '+']).unwrap_or(words);
    let inner = words.strip_prefix(',').unwrap_or(words);
    if !inner.starts_with(char::is_whitespace) || !words.ends_with(char::is_whitespace) {
        return None;
    }
    match inner.trim() {
        "" if inner.len() < words.len() => Some(Between::Comma),
        word if LAST.contains(&word) => Some(Between::Word),
        _ => None,
    }
}
