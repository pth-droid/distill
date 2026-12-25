//! Which terms a reader can open (change `paper-profile`, F25). The page makes a button of the first place where a term stands in
//! a text of the piece; a term that stands in none has no button, so nobody would ever see its meaning.

/// The whole term, and for "water activity (aw)" also the part around the bracket and the part in it.
fn forms(term: &str) -> Vec<String> {
    let term = flat(term);
    let mut forms = vec![term.clone()];
    if let Some((before, rest)) = term.split_once('(') {
        if let Some((inside, after)) = rest.split_once(')').filter(|(inside, _)| !inside.is_empty() && !inside.contains('(')) {
            forms.extend([format!("{} {}", before.trim(), after.trim()).trim().to_string(), inside.to_string()]);
        }
    }
    forms.retain(|form| form.chars().count() > 1);
    forms
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The page finds this term in one of the texts: as a whole word, and in any letter case when it has six characters or more
/// ("Tg" is another word in small letters).
pub fn stands_in(term: &str, texts: &[String]) -> bool {
    let whole = |text: &str, form: &str| text.match_indices(form).any(|(at, _)| {
        !text[..at].ends_with(char::is_alphanumeric) && !text[at + form.len()..].starts_with(char::is_alphanumeric)
    });
    forms(term).iter().any(|form| texts.iter().any(|text| {
        let text = flat(text);
        if form.chars().count() < 6 { whole(&text, form) } else { whole(&text.to_lowercase(), &form.to_lowercase()) }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules of `termPattern` in `assets/reader/reader-digest.js`.
    #[test]
    fn a_term_is_found_as_the_page_finds_it() {
        let texts = ["Hoạt độ  nước giảm.".to_string(), "Tg của lát xoài và DSC (một cách đo) là 5 °C.".to_string()];
        for found in ["hoạt độ nước", "Hoạt độ nước (water activity)", "water activity (hoạt độ nước)", "Tg", "nhiệt độ hóa kính (Tg)", "DSC"] {
            assert!(stands_in(found, &texts), "{found}");
        }
        for missed in ["water activity", "tg", "dsc", "giảm Tg", "C", ""] {
            assert!(!stands_in(missed, &texts), "{missed}");
        }
        assert!(!stands_in("xoà", &["xoài".into()]) && !stands_in("mango", &["mangoes".into()]), "whole words only");
    }
}
