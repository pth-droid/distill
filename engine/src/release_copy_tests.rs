//! The release copy (change `editor-finishing`, M4): what it leaves out, what it keeps, and that nothing else moves.

use super::*;
use crate::test_notes;
use crate::test_screen::{Piece, Variant};
use sha2::Digest;

const SPEC: &str = include_str!("../../tests_app/fixtures/spec-pages.json");
const FILES: [&str; 6] = ["lecture.json", "source.json", "knowledge.json", "presentation.json", "page.html", "edit-history.json"];
/// Caveats that are no review note: they tell the reader where a statement holds.
const PLAIN: [&str; 2] = ["Chỉ đúng với máy rang trống. ZKEEPIDEA", "Mối liên hệ này yếu hơn ở mẻ nhỏ. ZKEEPLINK"];

/// The coffee piece with both kinds of caveat on an idea and on a connection, an uncertain overview, limitations, and a
/// deck with one shown slide that the presenter added. `language` changes the words of the app, not of the piece.
pub(super) fn noted(language: &str) -> test_notes::Bundle {
    let spec: Value = serde_json::from_str(SPEC).unwrap();
    let mut piece = test_notes::piece(&spec).unwrap();
    piece.knowledge["language"] = json!(language);
    for (list, id, plain) in [("units", "extraction_0000_u1", PLAIN[0]), ("relationships", "extraction_0000_r1", PLAIN[1])] {
        let item = piece.knowledge[list].as_array_mut().unwrap().iter_mut().find(|item| item["id"] == id).unwrap();
        // A connection of a causal view must stay grounded, so only the idea takes the status the review gives.
        if list == "units" {
            item["status"] = json!("uncertain");
        }
        item["caveats"].as_array_mut().unwrap().push(json!(plain));
    }
    let mut own = deck_edits::blank_slide("points", language).unwrap();
    own["placeholders"] = json!([]);
    piece.lecture["parts"][0]["slides"].as_array_mut().unwrap().insert(1, own);
    piece
}

pub(super) fn deck_page(piece: &test_notes::Bundle) -> String {
    renderer::lecture_page(&piece.source, &piece.knowledge, &piece.lecture, None, "forest", false, false).unwrap()
}

pub(super) fn study_page(piece: &test_notes::Bundle) -> String {
    renderer::study_page(&piece.source, &piece.knowledge, &piece.presentation, None).unwrap()
}

fn hash(page: &str) -> String {
    sha2::Sha256::digest(page.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// AC-R1: the hashes were taken on `1f1c6b6`, the commit before this milestone, by running this test there.
const BEFORE: [(&str, &str, &str); 2] = [
    ("vi", "c86ccdd43ca140e2003a105015c933b32f3c6e86edb5ff30aff6b306747d1339", "1d3e10ddcb150e34f9cd5e60b50b7e9f81e8de4514549f4b43399ebe99cf93d6"),
    ("en", "2b630a530d6f4a22afc803e1dc640750a67e350c4e007baa46e9ce56f3594588", "5537b7a31cb2b823a97e94edb4bd3ff0d767018a91e3cbb25ab664cd63e7c8eb"),
];

#[test]
fn a_page_and_a_deck_that_are_not_a_release_copy_have_the_bytes_of_before() {
    for (language, deck, page) in BEFORE {
        let piece = noted(language);
        let found = (hash(&deck_page(&piece)), hash(&study_page(&piece)));
        println!("BEFORE {language} {} {}", found.0, found.1);
        assert_eq!((found.0.as_str(), found.1.as_str()), (deck, page), "{language}");
    }
}

fn release_deck(piece: &test_notes::Bundle) -> String {
    renderer::lecture_page_for_release(&piece.source, &piece.knowledge, &piece.lecture, None, "forest").unwrap()
}

fn release_page(piece: &test_notes::Bundle) -> String {
    renderer::study_page_for_release(&piece.source, &piece.knowledge, &piece.presentation, None).unwrap()
}

/// The page without the parts between `open` and `close`, and those parts.
fn cut(page: &str, open: &str, close: &str) -> (String, Vec<String>) {
    let (mut rest, mut left, mut parts) = (page, String::new(), Vec::new());
    while let Some(at) = rest.find(open) {
        let end = at + rest[at..].find(close).unwrap() + close.len();
        left.push_str(&rest[..at]);
        parts.push(rest[at..end].to_string());
        rest = &rest[end..];
    }
    left.push_str(rest);
    (left, parts)
}

const MARK: &str = r#"<span class="added-mark">"#;
const NOTES: &str = r#"<aside class="notes""#;
const REVIEW: [&str; 2] = ["Source review:", "Kiểm tra nguồn:"];
const LIMITS: [(&str, &str); 2] = [
    ("vi", "Slide ghi “Người trình bày bổ sung” được viết từ nội dung của người trình bày, không đối chiếu với nguồn."),
    ("en", "Slides marked as added were written from the presenter's own content, which was not checked against the source."),
];

/// AC-R2, AC-R3, H1, H2 on a deck, in both languages.
#[test]
fn a_release_deck_leaves_out_the_foot_marks_and_the_review_notes_and_nothing_else() {
    for (language, sentence) in LIMITS {
        let piece = noted(language);
        let (usual, release) = (deck_page(&piece), release_deck(&piece));
        assert_eq!(cut(&usual, MARK, "</span>").1.len(), 1, "{language}: the usual deck marks the added slide");
        assert!(REVIEW.iter().any(|words| usual.contains(words)), "{language}: the usual deck has the review note");

        assert!(!release.contains(MARK), "{language}: a foot mark is left");
        assert!(!REVIEW.iter().any(|words| release.contains(words)), "{language}: a review note is left");
        for kept in [sentence, PLAIN[0], r#"<span class="status uncertain">"#, "Mọi con số là số liệu minh họa để kiểm thử.", "nguồn không nêu số liệu đo"] {
            assert!(usual.contains(kept) && release.contains(kept), "{language}: {kept}");
        }
        // The slides themselves are the same to the byte, but for the mark; the notes are the same but for the review note.
        let (usual_slides, usual_notes) = cut(&cut(&usual, MARK, "</span>").0, NOTES, "</aside>");
        let (release_slides, release_notes) = cut(&release, NOTES, "</aside>");
        assert_eq!(usual_slides, release_slides, "{language}");
        let changed: Vec<_> = usual_notes.iter().zip(&release_notes).filter(|(usual, release)| usual != release).collect();
        assert!(!changed.is_empty());
        for (usual, release) in changed {
            let (without, _) = cut(usual, "<li", "</li>");
            let (kept, _) = cut(release, "<li", "</li>");
            assert_eq!(without, kept, "{language}: only an entry of the caveats goes");
        }
    }
}

/// H2: the line of a screen slide that tells who read its text is a note to the presenter; what the slide says stays.
#[test]
fn a_release_deck_has_no_line_that_asks_to_check_the_text_read_from_a_frame() {
    for (language, words) in [("vi", "do phần mềm đọc từ khung hình gốc và có thể sai"), ("en", "was read from the original frame by software")] {
        let piece = Piece::new(Variant::Full, language).unwrap();
        let usual = piece.deck(false, false, "forest").unwrap();
        let release = renderer::lecture_page_for_release(&piece.source_with_frames(), &piece.knowledge, &piece.lecture, None, "forest").unwrap();
        assert!(usual.contains(words) && !release.contains(words), "{language}");
        let mut without = String::new();
        for part in usual.split_inclusive("</p>") {
            let kept = part.rfind("<p>").filter(|_| part.contains(words)).map_or(part, |at| &part[..at]);
            without.push_str(kept);
        }
        let nothing = if language == "vi" { "Slide này không có ghi chú." } else { "No presenter notes for this slide." };
        let nothing = format!(r#"<p class="muted">{nothing}</p>"#);
        assert_eq!(without.replace(&nothing, ""), release.replace(&nothing, ""), "{language}: every other word stays, also the differences");
    }
}

fn data(page: &str) -> Value {
    let from = page.find(r#"id="learning-data">"#).unwrap() + r#"id="learning-data">"#.len();
    serde_json::from_str(&page[from..from + page[from..].find("</script>").unwrap()]).unwrap()
}

/// AC-R3, H2 on a page, in both languages: in the page data, in the text for a reader without scripts, and in the script.
#[test]
fn a_release_page_leaves_out_the_label_and_the_review_notes_and_nothing_else() {
    for language in ["vi", "en"] {
        let piece = noted(language);
        let (usual, release) = (study_page(&piece), release_page(&piece));
        for words in ["Overview needs source review", "Cần kiểm tra toàn cảnh với nguồn", if language == "vi" { REVIEW[1] } else { REVIEW[0] }] {
            assert!(usual.contains(words) && !release.contains(words), "{language}: {words}");
        }
        assert_eq!(release.matches(PLAIN[0]).count(), 2, "{language}: in the data and in the no-script text");
        assert!(release.contains(PLAIN[1]));
        // The data differs in the review notes alone: the reasons in the overview and in the limitations stay (H2).
        let (mut before, after) = (data(&usual), data(&release));
        for list in ["units", "relationships"] {
            for item in before["knowledge"][list].as_array_mut().unwrap() {
                item["caveats"].as_array_mut().unwrap().retain(|note| !REVIEW.iter().any(|words| note.as_str().unwrap().starts_with(words)));
            }
        }
        assert_eq!(before, after, "{language}");
        assert!(!after["knowledge"]["main_conclusion_caveats"].as_array().unwrap().is_empty());
        assert_eq!(after["knowledge"]["main_conclusion_status"], "uncertain");
    }
}

/// The sign of a review note is the app's own prefix at the start, never words inside a caveat.
#[test]
fn a_caveat_that_a_person_or_the_source_wrote_is_not_taken_for_a_review_note() {
    let note = |status: &str, text: &str| {
        let knowledge = json!({"units": [{"id": "a", "status": status, "caveats": [text]}], "relationships": [], "main_conclusion_status": status, "main_conclusion_caveats": [text]});
        let after = release_copy::without_review_notes(&knowledge);
        (after["units"][0]["caveats"].as_array().unwrap().is_empty(), after["main_conclusion_caveats"].as_array().unwrap().is_empty())
    };
    for (status, text) in [("uncertain", "Source review: no figures."), ("source", "Source review: no figures."), ("uncertain", "Kiểm tra nguồn: không có số liệu."), ("uncertain", "Source review:")] {
        assert_eq!(note(status, text), (true, true), "{status}: {text}");
    }
    for (status, text) in [
        // The app stores its prefix in English; the Vietnamese one is stored only when a person saved a shown note, and the
        // review made that idea uncertain. On an idea that no review touched, the same words are the person's own.
        ("source", "Kiểm tra nguồn: xem lại bảng 2."),
        ("uncertain", "Nên kiểm tra nguồn: số liệu đã cũ."),
        ("uncertain", "The source review: it was done in 2020."),
        ("uncertain", "Source reviews differ."),
        ("uncertain", "Only one roaster was measured."),
    ] {
        assert_eq!(note(status, text), (false, false), "{status}: {text}");
    }
}

/// AC-R8: the sentence about added slides speaks of slides that are shown.
#[test]
fn the_sentence_about_added_slides_goes_when_every_added_slide_is_hidden() {
    for (language, sentence) in LIMITS {
        let mut piece = noted(language);
        assert!(deck_page(&piece).contains(sentence));
        piece.lecture["parts"][0]["slides"][1]["hidden"] = json!(true);
        for page in [deck_page(&piece), release_deck(&piece)] {
            assert!(!page.contains(sentence), "{language}");
        }
        let mut second = piece.lecture["parts"][0]["slides"][1].clone();
        second["hidden"] = json!(false);
        piece.lecture["parts"][0]["slides"].as_array_mut().unwrap().push(second);
        assert!(deck_page(&piece).contains(sentence) && release_deck(&piece).contains(sentence), "{language}: one is shown");
    }
}
