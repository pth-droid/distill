//! Whose claim it is (change `paper-profile`, 4c.4). The AI marks each idea; code looks at the sentence of the quote. A
//! sentence that names a cited work and does not name this study belongs to that work, and a text that gives its value must
//! say so.

use super::absence::sentences;

/// Words by which the authors speak of their own work.
const OWN: [&str; 30] = [
    " we ", " our ", " ours ", " us ", "this study", "this work", "this paper", "this article", "this thesis", "this research", "this investigation", "present study", "present work", "present paper", "current study", "current work", "in this experiment",
    "chúng tôi", "nhóm tác giả", "nghiên cứu này", "bài báo này", "bài này", "luận văn này", "luận án này", "đề tài này", "công trình này", "khảo sát này", "thí nghiệm này", "của nghiên cứu", "table 1 shows",
];

/// Words by which a text says that something comes from another work.
const OTHER: [&str; 36] = [
    "theo ", "nghiên cứu khác", "nghiên cứu trước", "một nghiên cứu", "các nghiên cứu", "những nghiên cứu", "công trình khác", "công trình trước", "các công trình", "công trình của", "cộng sự", "tác giả khác", "nhóm khác", "được trích dẫn", "tài liệu khác", "được dẫn", "trước đây", "trước đó",
    "according to", "other stud", "another stud", "other work", "another work", "other author", "earlier", "previous", "et al", "cited", "reported by", "others", "and co-workers", "and colleagues", "in the literature", "known from", "prior ", "a study by",
];

/// The marks of cited works in a text: `[24]`, `[42,43]` as two marks, `(Smith et al., 2019)`.
pub fn citations(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut add = |mark: String| {
        if !found.contains(&mark) {
            found.push(mark);
        }
    };
    let characters: Vec<char> = text.chars().collect();
    let mut open: Option<(usize, char)> = None;
    for (at, character) in characters.iter().enumerate() {
        match (character, open) {
            ('[' | '(', _) => open = Some((at, *character)),
            (']', Some((start, '['))) => {
                let inside: String = characters[start + 1..at].iter().map(|character| if "–—−‒".contains(*character) { '-' } else { *character }).collect();
                let ends = |part: &str| -> Option<Vec<u32>> { part.split('-').map(|number| number.trim().parse().ok()).collect() };
                if let Some(parts) = inside.split([',', ';']).map(ends).collect::<Option<Vec<_>>>() {
                    for part in parts {
                        match part[..] {
                            [one] => add(format!("[{one}]")),
                            [from, to] if from <= to && to - from < 30 => (from..=to).for_each(|number| add(format!("[{number}]"))),
                            _ => {}
                        }
                    }
                }
                open = None;
            }
            (')', Some((start, '('))) => {
                let inside: String = characters[start + 1..at].iter().collect();
                let year = inside.split(|character: char| !character.is_ascii_digit()).any(|part| part.len() == 4 && (part.starts_with("19") || part.starts_with("20")));
                // "(Smith et al., 2019)" and "Smith (2019)", but not "(2 March 2019)".
                let name = inside.chars().next().is_some_and(char::is_uppercase) && inside.contains(',');
                let before: String = characters[..start].iter().collect();
                let before = before.split_whitespace().next_back().unwrap_or_default();
                let named = inside.len() == 4 && (before.starts_with(char::is_uppercase) || before.starts_with("al"));
                if year && (name || named) {
                    add(format!("({inside})"));
                }
                open = None;
            }
            _ => {}
        }
    }
    found
}

pub fn speaks_of_this_study(sentence: &str) -> bool {
    let small = format!(" {} ", sentence.to_lowercase().replace(['(', ',', ';', '\n'], " "));
    OWN.iter().any(|words| small.contains(words))
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The sentences of the cited passages that the quote stands in, whole: a quote is often cut before its citation mark.
pub fn quoted_sentences(cited: &str, quote: &str) -> String {
    let (cited, quote) = (flat(cited), flat(quote));
    // The same comparison as the check of a quote: the letter case does not count.
    let small = |text: &str| text.chars().map(|character| character.to_lowercase().next().unwrap_or(character)).collect::<Vec<char>>();
    let (all, part) = (small(&cited), small(&quote));
    let Some(start) = (!part.is_empty()).then(|| all.windows(part.len()).position(|window| window == part)).flatten() else { return quote };
    let end = start + part.len();
    let mut at = 0;
    let mut found = String::new();
    for sentence in sentences(&cited) {
        let next = at + sentence.chars().count();
        if at < end && next > start {
            found.push_str(sentence);
        }
        at = next;
    }
    found.trim().to_string()
}

/// Verbs with which a sentence hands its value to the work that it names.
const REPORTS: [&str; 14] = [" reported", " report ", " found", " observed", " showed", " measured", " obtained", " determined", " described", " noted", " ghi nhận", " báo cáo", " cho thấy", " tìm thấy"];

/// "Holm et al. [3] reported 5 °C, lower than our values": the value is Holm's, although the sentence also names this study.
/// "Compared with Holm [3], our values were lower" is not such a sentence.
fn another_work_reports(sentence: &str) -> bool {
    let small = format!(" {} ", sentence.to_lowercase());
    let bracket = small.match_indices('[').find(|(at, _)| small[at + 1..].starts_with(|next: char| next.is_ascii_digit())).map(|(at, _)| at);
    let Some(mark) = [small.find(" et al"), bracket].into_iter().flatten().min() else { return false };
    let own = OWN.iter().filter_map(|words| small.find(words)).min().unwrap_or(small.len());
    own > mark && REPORTS.iter().any(|verb| small[mark..own].contains(verb))
}

/// Every quoted sentence names a cited work, and none gives its value to this study.
pub fn only_of_others(sentences: &[String]) -> bool {
    !sentences.is_empty() && sentences.iter().all(|sentence| (!citations(sentence).is_empty() || sentence.contains(" et al")) && (!speaks_of_this_study(sentence) || another_work_reports(sentence)))
}

/// The text says that what it tells comes from another work.
pub fn says_so(text: &str) -> bool {
    let small = text.to_lowercase();
    !citations(text).is_empty() || OTHER.iter().any(|words| small.contains(words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comparison_with_this_study_leaves_the_value_with_the_work_that_reports_it() {
        let only = |sentence: &str| only_of_others(&[sentence.to_string()]);
        assert!(only("Holm et al. [3] reported a Tg of −15.0 °C for papaya, which is lower than any of our values."));
        assert!(only("Dahl [44] found 7.1%, more than in this study."));
        assert!(!only("Compared with Holm et al. [3], our values were lower."));
        assert!(!only("Our samples had 5.1%, and Holm et al. [3] reported 7%."));
        assert!(!only("In this study the Tg was 5 °C, as Dahl [44] found."));
    }

    const PASSAGE: &str = "The midpoint varied from –11.2 to –11.9 °C. Holm et al. [24] reported a range between –5.8 and –4.1 °C for beans of another island. Our result confirms the finding of Dahl [44].";

    #[test]
    fn a_quote_that_is_cut_before_its_citation_still_belongs_to_the_cited_work() {
        let sentence = quoted_sentences(PASSAGE, "a range between –5.8 and –4.1 °C");
        assert_eq!(citations(&sentence), ["[24]"]);
        assert!(only_of_others(&[sentence.clone()]));
        assert!(!only_of_others(&[quoted_sentences(PASSAGE, "The midpoint varied")]));
        assert!(!only_of_others(&[sentence, quoted_sentences(PASSAGE, "The midpoint varied")]), "one quote is of this study");
        assert!(!only_of_others(&[quoted_sentences(PASSAGE, "confirms the finding")]), "the authors speak of their own result");
    }

    #[test]
    fn marks_of_cited_works_are_read_in_every_form() {
        assert_eq!(citations("as shown [3,5–7] and [1]"), ["[3]", "[5]", "[6]", "[7]", "[1]"]);
        assert_eq!(citations("as shown (Holm et al., 2019) and by Dahl (2021)"), ["(Holm et al., 2019)", "(2021)"]);
        assert_eq!(citations("dried (45 °C, 2 h) in March (Figure 1) [°C]"), Vec::<String>::new());
    }

    #[test]
    fn a_text_says_that_a_value_is_of_another_work() {
        assert!(says_so("Theo Holm và cộng sự, giá trị là −5,8 °C."));
        assert!(says_so("Another study gives −5.8 °C."));
        assert!(says_so("Giá trị là −5,8 °C [24]."));
        assert!(!says_so("Tg của mẫu là −5,8 °C."));
    }
}
