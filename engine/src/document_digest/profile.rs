//! Which document gets what: the selection map of `docs/changes/paper-profile.md`, 4e. Code decides from the signals of the
//! document, never the AI, and a person can name the type instead.
//!
//! | Profile | Signals, checked in this order | Card and claim marks |
//! | --- | --- | --- |
//! | none | the document has no headings (it was divided by its figures or into parts) | no, and no request to the AI |
//! | thesis | a reference list, and more than 60 pages, or headings of 3 levels with more than 30 pages | yes |
//! | review | an abstract and a reference list, and no methods and no results | yes, without the line "how" |
//! | research | at least 3 of: abstract, introduction, methods, results or discussion, reference list, DOI | yes |
//! | other | none of these | no: questions with answers only |
//!
//! The review comes before the research article, because a review with an introduction and a DOI has four of its six signals.
//! Three levels of headings alone make no thesis: many short papers have "2.1.1".

use serde_json::Value;

use super::{list, text};

const THESIS_PAGES: u64 = 60;
const THESIS_PAGES_WITH_LEVELS: u64 = 30;

/// What a document shows about its kind.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Signals {
    pub headings: bool,
    pub abstract_: bool,
    pub introduction: bool,
    pub methods: bool,
    pub results: bool,
    pub references: bool,
    pub doi: bool,
    pub levels: u64,
    pub pages: u64,
}

pub fn signals(source: &Value) -> Signals {
    let headings = crate::sections::headings(source);
    let mut signals = Signals { headings: !headings.is_empty(), ..Signals::default() };
    for (title, level) in &headings {
        let small = title.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| small.contains(word));
        match crate::sections::common_name(title) {
            "front" => signals.abstract_ |= has(&["abstract", "summary", "tóm tắt"]),
            "introduction" | "background" => signals.introduction = true,
            "methods" => signals.methods = true,
            "body" => signals.results |= has(&["result", "finding", "discussion", "kết quả", "thảo luận", "bàn luận"]),
            "references" => signals.references = true,
            _ => {}
        }
        signals.levels = signals.levels.max(*level);
    }
    let snippets = list(source, "snippets");
    for snippet in snippets {
        signals.references |= crate::sections::set_aside(source, text(snippet, "id")) == Some("references");
        signals.pages = signals.pages.max(crate::sections::last_page(source, text(snippet, "id")).unwrap_or(0));
    }
    for snippet in snippets.iter().take(40) {
        let small = text(snippet, "text").to_lowercase();
        // Some papers print "Abstract:" in front of the text and give it no heading.
        signals.abstract_ |= ["abstract:", "abstract.", "abstract—", "tóm tắt:", "tóm tắt."].iter().any(|label| small.starts_with(label));
        signals.doi |= small.contains("doi.org/10.") || small.contains("doi:10.") || small.contains("doi: 10.");
    }
    signals
}

/// The profile of a document. `wanted` is the type that a person named (`document_type`); "auto" and nothing let code decide.
pub fn of(source: &Value, wanted: Option<&str>) -> &'static str {
    if let Some(named) = super::PROFILES.iter().find(|profile| Some(**profile) == wanted && **profile != "none") {
        return named;
    }
    from(&signals(source))
}

pub fn from(signals: &Signals) -> &'static str {
    let count = [signals.abstract_, signals.introduction, signals.methods, signals.results, signals.references, signals.doi].iter().filter(|signal| **signal).count();
    let long = signals.pages > THESIS_PAGES || signals.levels >= 3 && signals.pages > THESIS_PAGES_WITH_LEVELS;
    if !signals.headings {
        "none"
    } else if signals.references && long {
        "thesis"
    } else if signals.abstract_ && signals.references && !signals.methods && !signals.results {
        "review"
    } else if count >= 3 {
        "research"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: Signals = Signals { headings: true, abstract_: true, introduction: true, methods: true, results: true, references: true, doi: true, levels: 2, pages: 12 };

    #[test]
    fn each_row_of_the_map_gives_its_profile() {
        assert_eq!(from(&PAPER), "research");
        assert_eq!(from(&Signals { levels: 3, ..PAPER }), "research", "a paper with 2.1.1 is no thesis");
        assert_eq!(from(&Signals { methods: false, results: false, ..PAPER }), "review");
        assert_eq!(from(&Signals { pages: 61, ..PAPER }), "thesis");
        assert_eq!(from(&Signals { levels: 3, pages: 45, ..PAPER }), "thesis");
        assert_eq!(from(&Signals { pages: 200, references: false, ..PAPER }), "research", "a thesis has a reference list");
        assert_eq!(from(&Signals { headings: true, introduction: true, doi: true, ..Signals::default() }), "other");
        assert_eq!(from(&Signals { headings: false, ..PAPER }), "none");
    }

    #[test]
    fn the_signals_come_from_the_sections_and_the_first_passages() {
        let (source, _, _) = super::super::tests::piece();
        assert_eq!(signals(&source), Signals { levels: 1, pages: 4, ..PAPER });
        assert_eq!(of(&source, None), "research");
        assert_eq!(of(&source, Some("auto")), "research");
        assert_eq!(of(&source, Some("review")), "review", "a person corrects it");
        let mut parts = source.clone();
        parts["metadata"]["document_sections"]["step"] = serde_json::json!("parts");
        assert_eq!(of(&parts, None), "none");
    }
}
