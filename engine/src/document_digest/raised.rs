//! Citations as raised numbers, "mango⁴⁶,⁴⁷" (change `paper-profile`, F21). They look like powers, so they are read only in a
//! document that cites in this way and in no other.

use std::collections::BTreeSet;

const RAISED: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";
/// Words of three letters or more that can have a power.
const MEASURES: [&str; 14] = ["mol", "mmol", "kcal", "min", "bar", "inch", "foot", "feet", "log", "sin", "cos", "tan", "chi", "eta"];
/// So many cited works make a style; fewer can be notes or powers that were not seen.
const FEWEST: usize = 5;

/// The document cites with raised numbers, and in no other way.
pub fn style<'t>(texts: impl Iterator<Item = &'t str>) -> bool {
    let mut works = BTreeSet::new();
    for text in texts {
        if !super::owner::citations(text).is_empty() {
            return false;
        }
        works.extend(marks(text).into_iter().flat_map(|(_, numbers)| numbers));
    }
    works.len() >= FEWEST
}

fn digit(character: char) -> Option<u32> {
    RAISED.chars().position(|raised| raised == character).map(|value| value as u32)
}

/// The cited works of a text, each group with the place of its first digit. A raised number is a citation behind a word, a
/// bracket or the point of a sentence. It is none behind a unit, a short sign (R², cm²), a digit (10⁴) or the name of an author
/// with a first name (Anna Holm¹), and none with a sign of its own (kg⁻¹, Ca²⁺).
pub fn marks(text: &str) -> Vec<(usize, Vec<u32>)> {
    let characters: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < characters.len() {
        if digit(characters[at].1).is_none() {
            at += 1;
            continue;
        }
        let start = at;
        // "⁴⁶,⁴⁷" and "²⁸⁻³⁰", also with a plain comma or dash between.
        let mut parts: Vec<(char, u32)> = vec![(',', 0)];
        let mut readable = true;
        while let Some((_, character)) = characters.get(at) {
            let more = characters.get(at + 1).is_some_and(|(_, next)| digit(*next).is_some());
            if let Some(value) = digit(*character) {
                let last = parts.last_mut().unwrap();
                last.1 = last.1.saturating_mul(10).saturating_add(value);
            } else if more && (*character == ',' || "⁻–-˒".contains(*character)) {
                parts.push((if ",˒".contains(*character) { ',' } else { '-' }, 0));
            } else {
                readable = !"⁺⁻".contains(*character);
                break;
            }
            at += 1;
        }
        let single = parts.len() == 1 && parts[0].1 < 4;
        if !readable || parts.iter().any(|(_, number)| *number == 0 || *number > 999) || !follows_words(&text[..characters[start].0], single) {
            continue;
        }
        let mut numbers: Vec<u32> = Vec::new();
        for (sign, number) in parts {
            match numbers.last() {
                Some(&from) if sign == '-' && from < number && number - from < 30 => numbers.extend(from + 1..=number),
                _ => numbers.push(number),
            }
        }
        found.push((characters[start].0, numbers));
    }
    found
}

fn follows_words(before: &str, single: bool) -> bool {
    if before.ends_with([')', ']']) {
        return !single; // "(a + b)²"
    }
    let word_at = |text: &str| text.char_indices().rev().take_while(|(_, character)| character.is_alphabetic()).last().map_or(text.len(), |(at, _)| at);
    let text = before.trim_end_matches(['.', ',']);
    let word = &text[word_at(text)..];
    if word.chars().count() < 3 || MEASURES.contains(&word.to_lowercase().as_str()) {
        return false;
    }
    // "Anna Holm¹", "C. Lind¹": a list of authors.
    let name = |word: &str| word.starts_with(char::is_uppercase) && word.chars().skip(1).all(char::is_lowercase);
    let earlier = text[..text.len() - word.len()].split_whitespace().next_back().unwrap_or_default();
    !(name(word) && text.len() == before.len() && name(earlier.trim_end_matches('.')))
}

/// Where a sentence begins that stands behind the citation of the one before: "… is dry.¹² Next".
pub fn next_sentence(text: &str) -> Option<usize> {
    marks(text).into_iter().find_map(|(at, _)| {
        let group = text[at..].find(char::is_whitespace)? + at;
        let next = text[group..].trim_start();
        (text[..at].ends_with('.') && next.starts_with(char::is_uppercase)).then_some(text.len() - next.len())
    })
}

#[cfg(test)]
mod tests {
    use super::super::owner::{only_of_others, sentences_of, Sentence};
    use super::*;

    fn numbers(text: &str) -> Vec<u32> {
        marks(text).into_iter().flat_map(|(_, numbers)| numbers).collect()
    }

    #[test]
    fn a_raised_number_after_a_word_is_a_citation() {
        assert_eq!(numbers("as others saw for mango⁴⁶,⁴⁷, and sugar (the main one)²⁸⁻³⁰ of AgCl²⁵."), [46, 47, 28, 29, 30, 25]);
        assert_eq!(numbers("The colour fades.¹² Next, we dried it, as in ref.⁶⁷."), [12, 67]);
        for no_citation in [
            "2 cm² and 3 kg m⁻³ at 1.1·10⁻² or 5·10¹⁰", "R² and RT² of a model, χ² and log² x", "kg/m², Ca²⁺, SO₄²⁻ and calcium²⁺", "¹³C and δ¹⁸O of the sample", "Anna Holm¹,², Bo Dahl³ and C. Lind¹", "¹ Department of Fruit", "(a + b)²",
        ] {
            assert_eq!(numbers(no_citation), Vec::<u32>::new(), "{no_citation}");
        }
    }

    #[test]
    fn a_document_cites_in_one_way() {
        let raised = ["Mango is sweet¹,². It dries slowly³.", "Heat takes the colour⁴⁻⁶."];
        assert!(style(raised.into_iter()));
        assert!(!style(raised.into_iter().chain(["Holm et al. [3] dried papaya."])), "brackets are the marks of this one");
        assert!(!style(raised.into_iter().chain(["Papaya is softer (Holm et al., 2019)."])));
        assert!(!style(["The area was 5 cm², R² was 0.99, and the colour²."].into_iter()), "one mark is no style");
    }

    #[test]
    fn a_sentence_with_a_raised_number_names_another_work() {
        const TEXT: &str = "Sugar holds water in dried mango.⁴⁶,⁴⁷ Holm⁴⁸ reported a Tg of −15.0 °C, lower than our value. We dried the slices at 45 °C.";
        let quoted = |quote: &str| -> Vec<Sentence> { sentences_of(TEXT, quote, true).into_iter().filter(|sentence| sentence.quoted).collect() };
        let marks = |quote: &str| quoted(quote).into_iter().flat_map(|sentence| sentence.marks).collect::<Vec<_>>();
        assert_eq!(marks("Sugar holds water"), ["[46]", "[47]"]);
        assert_eq!(marks("a Tg of −15.0 °C"), ["[48]"]);
        assert!(quoted("a Tg of −15.0 °C")[0].reported);
        assert!(marks("We dried the slices").is_empty() && !only_of_others(&sentences_of(TEXT, "We dried the slices", true)));
        assert!(sentences_of(TEXT, "Sugar", false).iter().all(|sentence| sentence.marks.is_empty()), "only where the document cites so");
    }
}
