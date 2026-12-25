//! Whose claim it is (change `paper-profile`, 4c.4). The AI marks each idea; code looks at the sentence of the quote. A
//! sentence that names a cited work and does not name this study belongs to that work, and a text that gives its value must
//! say so.

use super::absence::sentences;
use super::raised;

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

/// A sentence of a passage, and whose it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentence {
    pub text: String,
    /// The cited works that it names. A sentence that says "in their study" has the marks of the sentence before it.
    pub marks: Vec<String>,
    /// It names another work, so it can tell what that work says. A result of this study with a citation for its explanation
    /// looks the same ("the peak stood at 80 °C, which comes from water [30]").
    pub of_others: bool,
    /// It surely tells what another work says: "X et al. [3] reported", "in their study", "According to X [3]".
    pub reported: bool,
    /// It holds a part of the quote.
    pub quoted: bool,
}

/// Words that point back to a work that an earlier sentence named.
const THEIRS: [&str; 17] = [
    " their study", " their work", " their research", " their paper", " their results", " their samples", " their experiment", " these authors", " those authors", " the same authors", " the cited study", " that study",
    " nghiên cứu của họ", " kết quả của họ", " mẫu của họ", " các tác giả này", " các tác giả đó",
];

/// "They reported …" right behind a sentence that names a work speaks of its authors. Without such a sentence "they" can be the
/// people of the study.
const THEY: [&str; 8] = [" they reported ", " they found ", " they showed ", " they observed ", " they concluded ", " they demonstrated ", " they noted ", " họ báo cáo "];

/// The sentence tells what was done or shown here, although it cites a tool, a method or a comparison (F35): "(Fig. 1b) [48]",
/// "were calculated with the program of [68]".
pub fn is_done_here(sentence: &Sentence) -> bool {
    let small = format!(" {} ", sentence.text.to_lowercase());
    let taken = ["adapted from", "reproduced from", "taken from", "according to", "phỏng theo", " et al"].iter().any(|words| small.contains(words));
    let shown = ["(fig", "(table", "(supplementary fig", "(hình", "(bảng"].iter().any(|words| small.contains(words));
    const DONE: [&str; 9] = ["performed", "carried", "calculated", "measured", "conducted", "computed", "optimized", "modeled", "modelled"];
    let words: Vec<&str> = small.split_whitespace().collect();
    // "were geometrically optimized": a word may stand between. A raised mark can part a sentence before "using …".
    let done = small.trim_start_matches([' ', ',']).starts_with("using ") || words.iter().enumerate().any(|(at, word)| matches!(*word, "was" | "were") && words[at + 1..].iter().take(2).any(|word| DONE.contains(word)));
    !sentence.reported && !taken && (shown || done || small.contains(" we "))
}

/// Every sentence of a passage. The ones that a quote stands in are named, whole: a quote is often cut before its citation mark.
/// `raised` says that the document cites with raised numbers; their marks are written like the others: `[46]`.
pub fn sentences_of(passage: &str, quote: &str, raised: bool) -> Vec<Sentence> {
    let (passage, quote) = (flat(passage), flat(quote));
    // The same comparison as the check of a quote: the letter case does not count.
    let small = |text: &str| text.chars().map(|character| character.to_lowercase().next().unwrap_or(character)).collect::<Vec<char>>();
    let (all, part) = (small(&passage), small(&quote));
    let start = (!part.is_empty()).then(|| all.windows(part.len()).position(|window| window == part)).flatten();
    let mut at = 0;
    let mut found: Vec<Sentence> = Vec::new();
    for text in sentences(&passage).into_iter().flat_map(|text| if raised { parted(text) } else { vec![text] }) {
        let next = at + text.chars().count();
        let quoted = start.is_some_and(|start| at < start + part.len() && next > start);
        at = next;
        let small = format!(" {} ", text.to_lowercase());
        let own = OWN.iter().filter_map(|words| small.find(words)).min().unwrap_or(small.len());
        let theirs = THEIRS.iter().filter_map(|words| small.find(words)).min().is_some_and(|theirs| theirs < own);
        let theirs = theirs || found.last().is_some_and(|before| !before.marks.is_empty()) && THEY.iter().any(|words| small.trim_start().starts_with(words.trim_start()));
        let mut marks = if raised { raised_citations(text) } else { citations(text) };
        let named = !marks.is_empty() || text.contains(" et al");
        if theirs && !named {
            marks = found.iter().rev().take(3).map(|sentence| &sentence.marks).find(|marks| !marks.is_empty()).cloned().unwrap_or_default();
        }
        let begins = [" according to ", " theo "].iter().any(|words| format!(" {}", small.trim_start()).starts_with(words));
        let reported = theirs || named && (another_work_reports(text, raised) || begins && !speaks_of_this_study(text));
        let of_others = reported || named && !speaks_of_this_study(text);
        found.push(Sentence { text: text.trim().to_string(), marks, of_others, reported, quoted });
    }
    found.retain(|sentence| !sentence.text.is_empty());
    found
}

/// The point of a sentence can stand before its raised citation, and then it does not end there.
fn parted(mut text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    while let Some(next) = raised::next_sentence(text) {
        let (one, rest) = text.split_at(next);
        parts.push(one);
        text = rest;
    }
    parts.push(text);
    parts
}

fn raised_citations(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for mark in raised::marks(text).into_iter().flat_map(|(_, numbers)| numbers).map(|number| format!("[{number}]")) {
        if !found.contains(&mark) {
            found.push(mark);
        }
    }
    found
}

/// The marks that the AI names for an idea. In a document with raised numbers they can be "46", "⁴⁶" or "[46]".
pub fn named_marks(mark: &str, raised: bool) -> Vec<String> {
    let found = citations(mark);
    if !raised || !found.is_empty() {
        return found;
    }
    let plain: String = mark.chars().map(|character| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|raised| raised == character).map_or(character, |value| (b'0' + value as u8) as char)).collect();
    citations(&format!("[{}]", plain.replace('⁻', "-").trim()))
}

/// Verbs with which a sentence hands its value to the work that it names.
const REPORTS: [&str; 14] = [" reported", " report ", " found", " observed", " showed", " measured", " obtained", " determined", " described", " noted", " ghi nhận", " báo cáo", " cho thấy", " tìm thấy"];

/// "Holm et al. [3] reported 5 °C, lower than our values": the value is Holm's, although the sentence also names this study.
/// "Compared with Holm [3], our values were lower" is not such a sentence.
fn another_work_reports(sentence: &str, raised: bool) -> bool {
    let small = format!(" {} ", sentence.to_lowercase());
    let bracket = small.match_indices('[').find(|(at, _)| small[at + 1..].starts_with(|next: char| next.is_ascii_digit())).map(|(at, _)| at);
    let bracket = if raised { raised::marks(&small).first().map(|(at, _)| *at) } else { bracket };
    let Some(mark) = [small.find(" et al"), bracket].into_iter().flatten().min() else { return false };
    let own = OWN.iter().filter_map(|words| small.find(words)).min().unwrap_or(small.len());
    own > mark && REPORTS.iter().any(|verb| small[mark..own].contains(verb))
}

/// Every quoted sentence names another work, and `which` holds for it.
pub fn only(sentences: &[Sentence], which: fn(&Sentence) -> bool) -> bool {
    let mut quoted = sentences.iter().filter(|sentence| sentence.quoted).peekable();
    quoted.peek().is_some() && quoted.all(which)
}

pub fn only_of_others(sentences: &[Sentence]) -> bool {
    only(sentences, |sentence| sentence.of_others)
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
        let only = |sentence: &str| only_of_others(&sentences_of(sentence, sentence, false));
        assert!(only("Holm et al. [3] reported a Tg of −15.0 °C for papaya, which is lower than any of our values."));
        assert!(only("Dahl [44] found 7.1%, more than in this study."));
        assert!(!only("Compared with Holm et al. [3], our values were lower."));
        assert!(!only("Our samples had 5.1%, and Holm et al. [3] reported 7%."));
        assert!(!only("In this study the Tg was 5 °C, as Dahl [44] found."));
        // A mark alone does not say whose the value is.
        let sure = |sentence: &str| super::only(&sentences_of(sentence, sentence, false), |sentence| sentence.reported);
        assert!(sure("According to Holm et al. [25], sugar lowers the value."));
        assert!(sure("Dahl [44] found 7.1%, more than in this study."));
        assert!(only("The first peak stood at 80 °C and comes from water [30].") && !sure("The first peak stood at 80 °C and comes from water [30]."));
        assert!(!sure("A heating rate of 10 °C per min was used, according to the method of Holm et al. [21]."));
    }

    const PASSAGE: &str = "The midpoint varied from –11.2 to –11.9 °C. Holm et al. [24] reported a range between –5.8 and –4.1 °C for beans of another island. Our result confirms the finding of Dahl [44].";

    #[test]
    fn a_quote_that_is_cut_before_its_citation_still_belongs_to_the_cited_work() {
        let quoted = |quote: &str| sentences_of(PASSAGE, quote, false);
        let marks = |quote: &str| quoted(quote).into_iter().filter(|sentence| sentence.quoted).flat_map(|sentence| sentence.marks).collect::<Vec<_>>();
        assert_eq!(marks("a range between –5.8 and –4.1 °C"), ["[24]"]);
        assert!(only_of_others(&quoted("a range between –5.8 and –4.1 °C")));
        assert!(!only_of_others(&quoted("The midpoint varied")));
        assert!(!only_of_others(&quoted("The midpoint varied from –11.2 to –11.9 °C. Holm et al. [24] reported a range")), "one sentence is of this study");
        assert!(!only_of_others(&quoted("confirms the finding")), "the authors speak of their own result");
        assert!(!only_of_others(&quoted("words that stand nowhere")));
    }

    /// F33: the authors of the work that the sentence before names. People who are asked in this study are "they" too.
    #[test]
    fn they_are_the_authors_of_the_work_that_was_just_named() {
        const TWO: &str = "Holm et al. [24] dried papaya. They reported a loss of 7%. The slices were tasted by ten people. They reported a sweet taste.";
        let found = sentences_of(TWO, "They reported a loss of 7%", false);
        assert_eq!(found.iter().map(|sentence| (sentence.reported, sentence.marks.len())).collect::<Vec<_>>()[1..], [(true, 1), (false, 0), (false, 0)]);
    }

    /// F35: a citation of a tool or for a comparison does not make the own work of the authors the work of others.
    #[test]
    fn work_that_was_done_here_can_cite_a_tool() {
        let here = |text: &str| is_done_here(&sentences_of(text, text, false)[0]);
        for text in ["The loss was 34% from the first to the second day (Fig. 1b) [48].", "All values were calculated with the program Slice 5.4 [68].", "The slices were measured at 20 °C as in [7].", "Both shapes were roughly optimized with the method of [70]."] {
            assert!(here(text), "{text}");
        }
        for text in ["The loss doubles for each 10 °C [2].", "Holm et al. [3] reported 7% (Fig. 2).", "The loss was 34% (Fig. 1, adapted from [48]).", "According to [3], the slices were measured at 20 °C."] {
            assert!(!here(text), "{text}");
        }
    }

    /// The form of the sample paper: the work is named in one sentence, and its values stand in the next one.
    #[test]
    fn their_study_is_the_work_that_was_named_before() {
        const TWO: &str = "Our results agree with Holm et al. [24], who also saw small changes. However, the beans of the islands, in their study, had a Tg between –5.8 and –4.1 °C. The beans of this study were dry.";
        let found = sentences_of(TWO, "a Tg between –5.8 and –4.1 °C", false);
        assert_eq!(found.iter().map(|sentence| (sentence.of_others, sentence.quoted)).collect::<Vec<_>>(), [(false, false), (true, true), (false, false)]);
        assert_eq!(found[1].marks, ["[24]"]);
        assert!(only_of_others(&found));
        assert!(!only_of_others(&sentences_of("In this study the authors of [3] sent their samples.", "In this study", false)));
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
