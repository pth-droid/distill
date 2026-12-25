//! Small things in a text of the digest that a reader gets wrong: a decimal sign that is not the one of the document, words of
//! the other language at a number, a sum that reads like the amount of each part, and an association without its direction
//! (change `paper-profile`, F18, F19 and F22).

use std::collections::HashSet;

/// The numbers of a text with a decimal sign or a sign between thousands, as they are printed, with their places.
fn printed(text: &str) -> Vec<(usize, &str)> {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if !digit(at) {
            at += 1;
            continue;
        }
        let start = at;
        while digit(at) || matches!(bytes.get(at), Some(b'.' | b',')) && digit(at + 1) {
            at += 1;
        }
        if text[start..at].contains(['.', ',']) {
            found.push((start, &text[start..at]));
        }
    }
    found
}

/// The text with each number in the form that the cited passages print: "91,4%" becomes "91.4%" only when a passage has 91.4 and
/// none has 91,4. In a Vietnamese text "2 to 3" becomes "2 đến 3". Nothing else changes.
pub fn tidy(text: &str, cited: &str, output: &str) -> String {
    let known: HashSet<&str> = printed(cited).into_iter().map(|(_, number)| number).collect();
    let mut tidied = String::with_capacity(text.len());
    let mut from = 0;
    for (at, number) in printed(text) {
        let other: String = number.chars().map(|character| match character { '.' => ',', ',' => '.', digit => digit }).collect();
        tidied.push_str(&text[from..at]);
        tidied.push_str(if !known.contains(number) && known.contains(other.as_str()) { &other } else { number });
        from = at + number.len();
    }
    tidied.push_str(&text[from..]);
    if vietnamese(output) { with_ranges(&tidied) } else { tidied }
}

/// An idea in a Vietnamese piece with Vietnamese words at its numbers: "2 to 3", "50 years old" and "about 60%" (F38). What stands
/// in quotation marks is copied and stays, and so does a word right behind a bracket, which gives the words of the document.
pub fn own_words(text: &str, output: &str) -> String {
    if !vietnamese(output) {
        return text.to_string();
    }
    let (mut left, mut from, mut quoted) = (String::with_capacity(text.len()), 0, false);
    let part = |part: &str, quoted: bool| if quoted { part.to_string() } else { at_numbers(&with_ranges(part)) };
    for (at, character) in text.char_indices() {
        let now = match character { '“' | '«' => true, '”' | '»' => false, '"' => !quoted, _ => quoted };
        if now != quoted {
            left.push_str(&part(&text[from..at], quoted));
            (from, quoted) = (at, now);
        }
    }
    left.push_str(&part(&text[from..], quoted));
    left
}

fn at_numbers(text: &str) -> String {
    let digit = |character: Option<char>| character.is_some_and(|character| character.is_ascii_digit());
    let mut left = text.to_string();
    for (english, own, before) in [(" years old", " tuổi", true), (" about ", " khoảng ", false)] {
        let mut parts = left.split(english);
        let mut joined = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let at_a_number = if before { digit(joined.chars().next_back()) && !part.starts_with(char::is_alphanumeric) } else { digit(part.chars().next()) && !joined.ends_with("khoảng") };
            joined.push_str(if at_a_number { own } else { english });
            joined.push_str(part);
        }
        left = joined;
    }
    left
}

fn vietnamese(output: &str) -> bool {
    output.to_lowercase().starts_with("vi")
}

fn with_ranges(text: &str) -> String {
    const TO: &str = " to ";
    let mut parts = text.split(TO);
    let mut joined = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let ends = joined.ends_with(|character: char| character.is_ascii_digit() || character == '%');
        let begins = part.trim_start_matches(['−', '–', '-']).starts_with(|character: char| character.is_ascii_digit());
        joined.push_str(if ends && begins { " đến " } else { TO });
        joined.push_str(part);
    }
    joined
}

/// Words that join or explain numbers in the language that the output is not in. "to" (large) and "than" (coal) are Vietnamese
/// words too, so they are not here.
const ENGLISH: [&str; 14] = ["and", "or", "per", "of", "with", "from", "between", "about", "day", "days", "year", "years", "hour", "hours"];
const VIETNAMESE: [&str; 11] = ["đến", "tới", "và", "hoặc", "mỗi", "khoảng", "từ", "với", "ngày", "năm", "giờ"];

/// The words around a number that are not of the output language. What stands in quotation marks is copied and may be so.
pub fn other_language(text: &str, output: &str) -> Option<String> {
    let mut quoted = false;
    let own: String = text.chars().map(|character| {
        quoted = match character { '“' | '«' => true, '”' | '»' => false, '"' => !quoted, _ => quoted };
        if quoted { ' ' } else { character }
    }).collect();
    let foreign: &[&str] = if vietnamese(output) { &ENGLISH } else { &VIETNAMESE };
    let words: Vec<&str> = own.split_whitespace().map(|word| word.trim_matches(|character: char| !character.is_alphanumeric())).collect();
    let number = |at: usize| words.get(at).is_some_and(|word| word.starts_with(|character: char| character.is_ascii_digit()));
    // "45 °C and 65", "3 quả per day": one word may stand between the number and the word.
    let near = |at: usize| number(at + 1) || at > 0 && (number(at - 1) || at > 1 && number(at - 2));
    let at = (0..words.len()).find(|at| foreign.contains(&words[*at]) && near(*at))?;
    Some(format!("\"{}\" at a number is not a word of the output language; write the whole text in the output language", words[at]))
}

const ASSOCIATED: [&str; 9] = ["liên quan với", "liên quan đến", "liên quan tới", "gắn với nguy cơ", "associated with", "association with", "association between", "linked to", "linked with"];
/// The text gives a direction, or says that there is none.
const DIRECTIONS: [&str; 41] = [
    "thấp", "cao", "giảm", "tăng", "ít ", "nhiều", "ngược", "nghịch", "thuận", "tỉ lệ", "tỷ lệ", "tốt", "kém", "nhanh", "chậm", "không liên quan", "không có liên quan", "chưa rõ", "chiều",
    "lower", "higher", "reduc", "decreas", "increas", " less ", " more ", "fewer", "invers", "positive", "negative", "proportion", "better", "worse", "faster", "slower", "not associated", "no association", "not linked", "unclear", "unknown", "direction",
];

/// What a reader can take in two ways. It is a reason to look at the text again, never one to take it away.
pub fn unclear(text: &str) -> Option<&'static str> {
    let small = text.to_lowercase();
    if ASSOCIATED.iter().any(|words| small.contains(words)) && !DIRECTIONS.iter().any(|words| small.contains(words)) {
        return Some("the text tells an association without its direction; say which way it goes (lower or higher), or that the passages give no direction");
    }
    let sum = !["tổng", "total", "combined", "together", "mỗi loại", "each"].iter().any(|word| small.contains(word));
    let words: Vec<&str> = small.split_whitespace().map(|word| word.trim_end_matches(['.', ',', ';', ')'])).collect();
    // "3 pieces of both", "3 miếng cả hai", but not "at 45 °C both ..." and "2 pieces, against none of both".
    let of_both = |at: usize| {
        let both = words[at..].starts_with(&["cả", "hai"]) && !words.get(at + 2).is_some_and(|next| next.starts_with("đều")) || words[at..].starts_with(&["of", "both"]);
        both && at > 1 && words[at - 2].chars().all(|character| character.is_ascii_digit() || ".,–-".contains(character)) && !words[at - 1].starts_with('°')
    };
    (sum && (0..words.len()).any(of_both)).then_some("the text gives a number for two things together; when it is their total, say so (\"tổng cộng\", \"in total\"), else give the number of each")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F19: a page has the quotes of the document beside the digest, so both have the same decimal sign.
    #[test]
    fn a_number_has_the_decimal_sign_of_its_passage() {
        let english = "Slices kept 91.4% (0.68 to 0.80) of 1,250 g.";
        assert_eq!(tidy("Lát sấy giữ 91,4% (0,68–0.80) trong 1.250 g.", english, "vi"), "Lát sấy giữ 91.4% (0.68–0.80) trong 1,250 g.");
        assert_eq!(tidy("Giữ 91.4% ở 45, 55 và 65 °C.", "Giữ 91,4% ở 45, 55 và 65 °C.", "vi"), "Giữ 91,4% ở 45, 55 và 65 °C.");
        // A number that no passage prints in either form is left for the check of the numbers.
        assert_eq!(tidy("Lát sấy giữ 92,4%, bản 1.2.3.", english, "vi"), "Lát sấy giữ 92,4%, bản 1.2.3.");
    }

    /// F22: words of the document's language that stay at a number.
    #[test]
    fn a_number_has_the_words_of_the_output_language() {
        assert_eq!(tidy("Ăn 2 to 3 quả, từ −5 to −4 °C.", "2 to 3 fruits", "vi"), "Ăn 2 đến 3 quả, từ −5 đến −4 °C.");
        assert_eq!(tidy("2 to 3 fruits", "2 to 3 fruits", "en"), "2 to 3 fruits");
        for wrong in ["Ăn 3 quả per day.", "Ăn 3 or 4 quả.", "Người 50 years old.", "Sấy between 45 và 65 °C.", "Sấy ở 45 and 65 °C."] {
            assert!(other_language(wrong, "vi").is_some(), "{wrong}");
        }
        for right in ["Hạt 5 mm to hơn hạt 3 mm.", "Dùng 10 g than hoạt tính.", "Câu trong bài là “45 and 65 °C”.", "Theo Slices and Colour, giữ 91,4%.", "Có 3 mẫu."] {
            assert_eq!(other_language(right, "vi"), None, "{right}");
        }
        assert!(other_language("Slices dried at 45 đến 65 °C.", "en").is_some());
        assert_eq!(other_language("Slices dried at 45 and 65 °C for 2 days.", "en"), None);
    }

    /// F38: the same in an idea, where a quote may stand in the text.
    #[test]
    fn an_idea_has_the_words_of_the_output_language_outside_its_quotes() {
        for (written, right) in [
            ("Ăn 2 to 3 quả (HR 0.68, 95% CI, 0.59 to 0.79).", "Ăn 2 đến 3 quả (HR 0.68, 95% CI, 0.59 đến 0.79)."),
            ("Người 50 to 74 years old, about 60% là nữ.", "Người 50 đến 74 tuổi, khoảng 60% là nữ."),
            ("Bài viết “2 to 3 fruits”, tức 2 to 3 quả.", "Bài viết “2 to 3 fruits”, tức 2 đến 3 quả."),
            ("Câu \"about 5 to 6\" nghĩa là 5 to 6.", "Câu \"about 5 to 6\" nghĩa là 5 đến 6."),
            ("Thấp hơn khoảng 30% (about 30%).", "Thấp hơn khoảng 30% (about 30%)."),
            ("Hạt 5 mm to hơn.", "Hạt 5 mm to hơn."),
        ] {
            assert_eq!(own_words(written, "vi"), right);
            assert_eq!(own_words(written, "en"), written);
        }
    }

    /// F18: what a text must say, so that nobody reads the sum as the amount of each, or an association in the wrong direction.
    #[test]
    fn a_sum_and_a_direction_are_said() {
        let says = |text: &str, word: &str| assert!(unclear(text).is_some_and(|reason| reason.contains(word)), "{text}");
        says("Nguy cơ thấp nhất ở 4 đến 6 quả cả hai mỗi ngày.", "total");
        says("Thấp nhất ở 3 quả xoài, hoặc 4 đến 6 quả cả hai.", "total");
        says("The risk is lowest at 4 to 6 fruits of both a day.", "total");
        says("Ăn xoài có liên quan với nguy cơ mất ngủ.", "direction");
        says("Eating mango is associated with the risk of sleeplessness.", "direction");
        for right in [
            "Nguy cơ thấp nhất ở tổng cộng 4 đến 6 quả cả hai mỗi ngày.", "Ăn 2 quả xoài và 3 quả chuối, so với không ăn cả hai, có nguy cơ thấp hơn.", "Sấy ở 45 °C thì cả hai đều vàng.",
            "Ăn xoài có liên quan với nguy cơ mất ngủ thấp hơn.", "Ăn xoài không liên quan với mất ngủ.", "Đoạn này không nêu chiều của mối liên quan với mất ngủ.", "Mối liên quan với mất ngủ vẫn chưa rõ.",
            "Eating mango is associated with a lower risk.", "Mối liên quan được ước tính bằng mô hình Cox.",
        ] {
            assert_eq!(unclear(right), None, "{right}");
        }
    }
}
