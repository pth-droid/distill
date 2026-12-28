//! The release copy (change `editor-finishing`, M4): what it leaves out, what it keeps, and that nothing else moves.

use super::*;
use crate::test_notes;
use crate::test_screen::{Piece, Variant};
use sha2::Digest;

const SPEC: &str = include_str!("../../tests_app/fixtures/spec-pages.json");
/// A reason of the overview's review: the review writes it without a prefix.
const REASON: &str = "Kết luận dựa trên một nguồn duy nhất. ZREASON";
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
    renderer::lecture_page(&piece.source, &piece.knowledge, &piece.lecture, None, "forest", false).unwrap()
}

pub(super) fn study_page(piece: &test_notes::Bundle) -> String {
    renderer::study_page(&piece.source, &piece.knowledge, &piece.presentation, None).unwrap()
}

fn hash(page: &str) -> String {
    sha2::Sha256::digest(page.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// AC-R1: the hashes were taken on `1f1c6b6`, the commit before this milestone, by running this test there.
/// The page hash of both languages was measured again once, in change `golden-page-hashes` (2026-12-26): the reader script of a study page groups the
/// transcript into timed paragraphs (commit 784be4f). With the two reader files of the commit before it, the old page hashes came out again; the deck hashes did not move.
/// The deck hashes were measured again in change `slide-face-notes`: the summary and limits slides keep their long notes in the presenter notes,
/// and the style of every deck gained the lines that stand there now. The page hashes did not move.
const BEFORE: [(&str, &str, &str); 2] = [
    ("vi", "f80281422675cc5753183498622c531c33b7b01bb994616b71ac24984012abab", "12c94afd9a0b7de92c0492fbe8b7f646ddc055a63648feae33528b19d88d4d45"),
    ("en", "04788b412f827740affa0e63fed62ed4c5f3175b27818a25ca4c6eeb56e5acd3", "28334ab1c32d01edc2083a003b9a635204bb04baa2cfea391b4f7a39be96ac78"),
];

#[test]
fn a_page_and_a_deck_that_are_not_a_release_copy_have_the_bytes_of_before() {
    for (language, deck, page) in BEFORE {
        let piece = noted(language);
        // Every deck has one new line of style since then (AC-R8, the wordmark); nothing else differs.
        let deck_now = deck_page(&piece);
        assert_eq!(deck_now.matches(renderer::WORDMARK_LINE).count(), 1);
        let found = (hash(&deck_now.replace(renderer::WORDMARK_LINE, "")), hash(&study_page(&piece)));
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

/// H8: the sentence of a release copy, whose slides have no mark to speak of.
const RELEASE_LIMITS: [(&str, &str); 2] = [
    ("vi", "Một số slide do người trình bày bổ sung và chưa được đối chiếu với nguồn."),
    ("en", "Some slides were added by the presenter and were not checked against the source."),
];

fn release_sentence(language: &str) -> &'static str {
    RELEASE_LIMITS.iter().find(|(name, _)| *name == language).unwrap().1
}

/// AC-R2, AC-R3, H1, H2, H5, H8 on a deck, in both languages.
#[test]
fn a_release_deck_leaves_out_the_foot_marks_and_the_review_notes_and_nothing_else() {
    for (language, sentence) in LIMITS {
        let mut piece = noted(language);
        piece.knowledge["main_conclusion_caveats"].as_array_mut().unwrap().insert(0, json!(REASON));
        let (usual, release) = (deck_page(&piece), release_deck(&piece));
        assert_eq!(cut(&usual, MARK, "</span>").1.len(), 1, "{language}: the usual deck marks the added slide");
        assert!(REVIEW.iter().any(|words| usual.contains(words)), "{language}: the usual deck has the review note");

        assert!(!release.contains(MARK), "{language}: a foot mark is left");
        assert!(!REVIEW.iter().any(|words| release.contains(words)), "{language}: a review note is left");
        let own = release_sentence(language);
        assert!(usual.contains(sentence) && !usual.contains(own), "{language}: the usual deck keeps its sentence");
        assert!(release.contains(own) && !release.contains(sentence), "{language}: the sentence of a release copy");
        // H5: the reasons of the overview review stay, in the presenter notes of the summary slide (change slide-face-notes).
        for page in [&usual, &release] {
            let (slides, notes) = cut(page, NOTES, "</aside>");
            assert!(!slides.contains(REASON), "{language}: the reason is not on a slide");
            assert!(notes.iter().any(|note| note.contains(REASON)), "{language}: H5, the summary slide keeps the reason");
        }
        for kept in [PLAIN[0], r#"<span class="status uncertain">"#, "Mọi con số là số liệu minh họa để kiểm thử.", "nguồn không nêu số liệu đo"] {
            assert!(usual.contains(kept) && release.contains(kept), "{language}: {kept}");
        }
        // The slides themselves are the same to the byte, but for the mark; the notes are the same but for the review note.
        let (usual_slides, usual_notes) = cut(&cut(&usual, MARK, "</span>").0.replace(sentence, own), NOTES, "</aside>");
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
        let usual = piece.deck(false, "forest").unwrap();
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
        // H5: the reasons of the overview review stay, each one.
        assert!(!after["knowledge"]["main_conclusion_caveats"].as_array().unwrap().is_empty());
        assert_eq!(after["knowledge"]["main_conclusion_caveats"], data(&usual)["knowledge"]["main_conclusion_caveats"], "{language}");
        assert_eq!(after["knowledge"]["main_conclusion_status"], "uncertain");
    }
}

/// H6, H7: on a page the line that asks to check the text read from a frame goes and the empty cell of a comparison has
/// other words, in both languages of the script. Every other byte of a page with screen additions is the same, but for
/// the label.
#[test]
fn a_release_page_has_no_line_that_asks_to_check_and_an_empty_cell_that_says_what_it_is() {
    const CAPTIONS: [(&str, &str); 2] = [
        ("'. The text was read from this picture by software and can hold mistakes: check it here.'", "'.'"),
        ("'. Phần chữ do phần mềm đọc từ hình này và có thể sai: hãy đối chiếu tại đây.'", "'.'"),
    ];
    const CELL: [(&str, &str); 2] = [
        ("'No condition extracted; inspect source'", "'No condition stated'"),
        ("'Chưa trích xuất điều kiện; cần kiểm tra nguồn'", "'Không nêu điều kiện'"),
    ];
    for language in ["vi", "en"] {
        let piece = Piece::new(Variant::Full, language).unwrap();
        let usual = renderer::study_page(&piece.source_with_frames(), &piece.knowledge, &piece.presentation, None).unwrap();
        let release = renderer::study_page_for_release(&piece.source_with_frames(), &piece.knowledge, &piece.presentation, None).unwrap();
        let mut expected = usual.replace(release_copy::LABELLED, release_copy::UNLABELLED);
        for (old, new) in CAPTIONS.iter().chain(&CELL) {
            assert_eq!(usual.matches(old).count(), 1, "{old}");
            assert!(!release.contains(old), "{language}: {old}");
            expected = expected.replace(old, new);
        }
        assert!(release.contains("The original frame is not kept, so this text cannot be checked against the slide."), "another line, for an addition without its picture");
        assert!(expected == release, "{language}: something else changed");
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
            assert!(!page.contains(sentence) && !page.contains(release_sentence(language)), "{language}");
        }
        let mut second = piece.lecture["parts"][0]["slides"][1].clone();
        second["hidden"] = json!(false);
        piece.lecture["parts"][0]["slides"].as_array_mut().unwrap().push(second);
        assert!(deck_page(&piece).contains(sentence) && release_deck(&piece).contains(release_sentence(language)), "{language}: one is shown");
    }
}

fn library_metadata(library: &Library, id: &str) -> Value {
    let pool = library.state.pool().unwrap();
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(generation_record(&pool, id))).unwrap()["metadata"].clone()
}

fn reviewed(library: &Library, id: &str) -> bool {
    library_metadata(library, id)["reviewed"]["at"].is_string()
}

async fn mark(library: &Library, id: &str, on: bool) {
    let (status, value) = body_of(reviewed::set(State(library.state.clone()), RoutePath(id.into()), Json(json!({"reviewed": on}))).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["reviewed"]["at"].is_string(), on);
}

async fn get_export(library: &Library, id: &str, release: &str) -> (StatusCode, String, String) {
    let params = BTreeMap::from([("release".to_string(), release.to_string())]);
    let response = release_copy::export(State(library.state.clone()), RoutePath(id.into()), Query(params)).await;
    let name = response.headers().get(header::CONTENT_DISPOSITION).map(|value| value.to_str().unwrap().to_string()).unwrap_or_default();
    let (status, body) = body_of(response).await;
    (status, name, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

async fn preflight(library: &Library, id: &str) -> Value {
    let (status, value) = body_of(release_copy::state_get(State(library.state.clone()), RoutePath(id.into())).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    value
}

/// Every file of the piece with its bytes, and its row in the library.
fn everything(library: &Library, id: &str, folder: &Path) -> (Vec<(String, Vec<u8>)>, Value) {
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().filter(|entry| entry.path().is_file())
        .map(|entry| (entry.file_name().to_string_lossy().to_string(), std::fs::read(entry.path()).unwrap())).collect();
    files.sort();
    (files, library_metadata(library, id))
}

async fn add_blank(library: &Library, id: &str, folder: &Path, layout: &str) {
    let version = deck_edits::records_version(folder).unwrap();
    let (status, value) = structure_op(library, id, json!({"version": version, "op": {"type": "add", "layout": layout, "part": 0, "index": 1}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
}

/// AC-R1, AC-R4 on the routes: the switch off gives the saved bytes, the switch on gives the release copy under another
/// name, and neither changes a file or the row of the piece.
#[tokio::test(flavor = "multi_thread")]
async fn an_export_with_the_switch_changes_nothing_in_the_library() {
    let library = library().await;
    let id = deck(&library, Some("navy"), "lecture").await;
    let folder = deck_folder(&library, &id);
    add_blank(&library, &id, &folder, "points").await;
    let (page_id, page_folder) = page_edit_tests::saved(&library, &page_edit_tests::piece()).await;
    for (id, folder, mark) in [(&id, &folder, MARK), (&page_id, &page_folder, "Overview needs source review")] {
        let before = everything(&library, id, folder);
        let (_, usual) = body_of(generation_export(State(library.state.clone()), RoutePath(id.clone())).await.into_response()).await;
        for off in ["false"] {
            let (status, name, body) = get_export(&library, id, off).await;
            assert_eq!((status, Some(body.as_str())), (StatusCode::OK, usual.as_str()));
            assert!(!name.contains("release"));
        }
        let (status, name, body) = get_export(&library, id, "true").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(name.ends_with("-release.html\""), "{name}");
        assert!(usual.as_str().unwrap().contains(mark) && !body.contains(mark));
        assert_eq!(everything(&library, id, folder), before);
        assert_eq!(get_export(&library, id, "yes").await.0, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert!(get_export(&library, &id, "true").await.2.contains(r#"data-look="navy""#), "the look of the deck stays");
    std::fs::remove_file(folder.join("lecture.json")).unwrap();
    std::fs::remove_file(page_folder.join("presentation.json")).unwrap();
    for id in [&id, &page_id] {
        let (status, _, body) = get_export(&library, id, "true").await;
        assert_eq!(status, StatusCode::GONE);
        assert!(body.contains("so a release copy cannot be made"), "a piece that cannot be drawn is refused, never given with its marks: {body}");
        assert_eq!(get_export(&library, id, "false").await.0, StatusCode::OK);
    }
}

/// H3: the last choice is kept for each piece, apart from its records.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_choice_is_kept_for_each_piece() {
    let library = library().await;
    let (one, two) = (deck(&library, None, "lecture").await, deck(&library, None, "page").await);
    let put = |id: String, body: Value| release_copy::state_put(State(library.state.clone()), RoutePath(id), Json(body));
    assert_eq!(preflight(&library, &one).await["release"], false);
    let before = library_metadata(&library, &one);
    // A library made before this milestone has no table for the choice.
    sqlx::query("DROP TABLE IF EXISTS release_choices").execute(&library.state.pool().unwrap()).await.unwrap();
    assert_eq!(preflight(&library, &one).await["release"], false);
    assert_eq!(body_of(put(one.clone(), json!({"release": true})).await).await.0, StatusCode::OK);
    assert_eq!((preflight(&library, &one).await["release"].clone(), preflight(&library, &two).await["release"].clone()), (json!(true), json!(false)));
    assert_eq!(library_metadata(&library, &one), before);
    assert_eq!(body_of(put(one.clone(), json!({"release": false})).await).await.0, StatusCode::OK);
    assert_eq!(preflight(&library, &one).await["release"], false);
    for body in [json!({"release": 1}), json!({}), json!({"release": true, "extra": 1})] {
        assert_eq!(body_of(put(one.clone(), body).await).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert_eq!(body_of(put("missing".into(), json!({"release": true})).await).await.0, StatusCode::NOT_FOUND);
    assert_eq!(body_of(put(one.clone(), json!({"release": true})).await).await.0, StatusCode::OK);
    assert_eq!(delete_generation(State(library.state.clone()), RoutePath(one)).await.status(), StatusCode::OK, "a piece with a choice can be deleted");
}

/// AC-R7: the unfilled texts are named by the slide a reader sees and by their place; a filled or a hidden one is not.
#[tokio::test(flavor = "multi_thread")]
async fn the_unfilled_texts_are_named_before_a_release_copy() {
    let library = library().await;
    let id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &id);
    assert_eq!(preflight(&library, &id).await["unfilled"], json!([]));
    add_blank(&library, &id, &folder, "points").await;
    let release = get_export(&library, &id, "true").await.2;
    let number: usize = {
        let at = release.find(r#"data-slide="0.1""#).unwrap();
        let start = release[..at].rfind("id=\"slide-").unwrap() + 10;
        release[start..].split('"').next().unwrap().parse().unwrap()
    };
    let plan = saved_plan(&folder);
    let slide = &plan["parts"][0]["slides"][1];
    let named = |what: &str, text: &Value| json!({"slide": number, "what": what, "text": text});
    assert_eq!(preflight(&library, &id).await["unfilled"], json!([
        named("title", &slide["title"]), named("point 1", &slide["points"][0]), named("point 2", &slide["points"][1]), named("point 3", &slide["points"][2]),
    ]));
    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = structure_op(&library, &id, json!({"version": version, "changes": [{"field": "parts.0.slides.1.title", "text": "Đã điền"}], "op": {"type": "hide", "slide": [0, 0]}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let left = preflight(&library, &id).await["unfilled"].clone();
    assert_eq!(left.as_array().unwrap().iter().map(|item| (item["slide"].as_u64().unwrap() as usize, item["what"].as_str().unwrap())).collect::<Vec<_>>(),
        vec![(number - 1, "point 1"), (number - 1, "point 2"), (number - 1, "point 3")], "a hidden slide before it is not counted");
    let version = deck_edits::records_version(&folder).unwrap();
    structure_op(&library, &id, json!({"version": version, "op": {"type": "hide", "slide": [0, 1]}})).await;
    assert_eq!(preflight(&library, &id).await["unfilled"], json!([]), "a hidden slide is not in the copy");
}

/// AC-R5, AC-R6, H4 for a deck.
#[tokio::test(flavor = "multi_thread")]
async fn a_deck_stays_reviewed_until_its_content_changes() {
    let library = library().await;
    let id = deck(&library, Some("forest"), "lecture").await;
    let folder = deck_folder(&library, &id);
    let pool = library.state.pool().unwrap();
    let before = library_metadata(&library, &id);
    mark(&library, &id, true).await;
    assert!(reviewed(&library, &id) && preflight(&library, &id).await["reviewed"]["at"].is_string());
    mark(&library, &id, false).await;
    assert_eq!(library_metadata(&library, &id), before, "taken back leaves nothing");

    // A look, also one chosen on a record that was read before the mark was set.
    let stale = generation_record(&pool, &id).await.unwrap();
    mark(&library, &id, true).await;
    deck_edits::change_look(&pool, &library.root, &stale, "navy").await.map_err(|_| ()).unwrap();
    assert!(reviewed(&library, &id), "a look change keeps the state");
    assert_eq!(library_metadata(&library, &id)["slide_theme"], "navy");

    // Attempts that change nothing: refused, and saved with the same words.
    let op = |body: Value| structure_op(&library, &id, body);
    assert_ne!(op(json!({"version": "0".repeat(64), "op": {"type": "hide", "slide": [0, 0]}})).await.0, StatusCode::OK);
    let same = json!({"version": deck_edits::records_version(&folder).unwrap(), "changes": [{"field": "parts.0.slides.0.points.0", "text": "Một"}]});
    let _ = save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(same)).await;
    assert!(reviewed(&library, &id), "nothing changed");

    let edit = json!({"version": deck_edits::records_version(&folder).unwrap(), "changes": [{"field": "parts.0.slides.0.points.0", "text": "Một câu mới"}]});
    let (status, value) = body_of(save_slides(State(library.state.clone()), RoutePath(id.clone()), Json(edit)).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(!reviewed(&library, &id), "a saved edit");
    assert_eq!(library_metadata(&library, &id)["title"], "Rang cà phê", "other metadata stays");
    for change in [
        json!({"type": "undo"}),
        json!({"type": "redo"}),
        json!({"type": "add", "layout": "points", "part": 0, "index": 1}),
        json!({"type": "move", "slides": [[0, 1]], "to": [0, 0]}),
        json!({"type": "hide", "slide": [0, 0]}),
        json!({"type": "delete", "slide": [0, 0]}),
    ] {
        mark(&library, &id, true).await;
        let version = deck_edits::records_version(&folder).unwrap();
        let (status, value) = op(json!({"version": version, "op": change.clone()})).await;
        assert_eq!(status, StatusCode::OK, "{change}: {value}");
        assert!(!reviewed(&library, &id), "{change}");
    }
}

/// AC-R5, AC-R6 for a page.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_stays_reviewed_until_its_content_changes() {
    use page_edit_tests::{edit, piece, saved, take_step};
    let library = library().await;
    let (id, folder) = saved(&library, &piece()).await;
    let title = |text: &str| json!({"changes": [{"field": "title", "text": text}]});
    mark(&library, &id, true).await;
    assert_ne!(edit(&library, &id, &folder, json!({"changes": [{"field": "nope", "text": "x"}]})).await.0, StatusCode::OK);
    assert!(reviewed(&library, &id), "a refused save");
    let (status, value) = edit(&library, &id, &folder, title("Một tên mới")).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(!reviewed(&library, &id), "a saved edit");
    mark(&library, &id, true).await;
    assert_eq!(edit(&library, &id, &folder, title("Một tên mới")).await.0, StatusCode::OK);
    assert!(reviewed(&library, &id), "the same words change nothing");
    for step in ["undo", "redo"] {
        mark(&library, &id, true).await;
        assert_eq!(take_step(&library, &id, &folder, step).await.0, StatusCode::OK);
        assert!(!reviewed(&library, &id), "{step}");
    }
    for body in [json!({"reviewed": "yes"}), json!({}), json!({"reviewed": true, "at": "x"})] {
        let (status, _) = body_of(reviewed::set(State(library.state.clone()), RoutePath(id.clone()), Json(body)).await).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

/// AC-R6: an AI text clears the state when it is applied, not when it waits, is refused or is accepted as it stands.
#[tokio::test(flavor = "multi_thread")]
async fn an_applied_ai_text_a_moved_part_a_removed_block_and_a_hidden_part_clear_the_state() {
    use ask_ai_tests::{accept, answered, apply, version};
    let library = library().await;
    let deck_id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &deck_id);
    let (page_id, page_folder) = page_edit_tests::saved(&library, &page_edit_tests::piece()).await;
    for (id, folder, field) in [(&deck_id, &folder, "parts.0.slides.0.points.1"), (&page_id, &page_folder, "idea.heat.summary")] {
        mark(&library, id, true).await;
        answered(&library, id, folder, json!({"fields": [field], "request": "NUMBER"})).await;
        let job = answered(&library, id, folder, json!({"fields": [field], "request": "Nói rõ hơn"})).await;
        assert!(reviewed(&library, id), "{field}: an answer that waits has changed nothing");
        let (status, value) = apply(&library, id, json!({"version": version(folder), "job": job["id"]})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert!(!reviewed(&library, id), "{field}: applied");
        mark(&library, id, true).await;
        let (status, value) = accept(&library, id, json!({"version": version(folder), "fields": [field]})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert!(reviewed(&library, id), "{field}: accepting takes away a mark of the editor and changes no text");
    }
    let page = std::fs::read_to_string(folder.join("page.html")).unwrap();
    let class = page.split(r#"data-slide="0.0""#).nth(1).unwrap().split(r#"<section class="slide "#).nth(1).unwrap().split('"').next().unwrap();
    let word = |name: &str| class.split(' ').find_map(|word| word.strip_prefix(name)).unwrap().to_string();
    let on = format!("{}-{}", word("layout-"), word("variant-"));
    for body in [
        json!({"op": {"type": "offset", "frame": "0.0", "unit": "title", "by": [24, -8], "on": on}}),
        json!({"removals": ["parts.0.slides.0.points.0"], "op": {"type": "duplicate", "slide": [0, 1]}}),
    ] {
        mark(&library, &deck_id, true).await;
        let mut body = body;
        body["version"] = json!(version(&folder));
        let (status, value) = structure_op(&library, &deck_id, body.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}: {value}");
        assert!(!reviewed(&library, &deck_id), "{body}");
    }
    for hidden in [json!([{"part": "idea", "id": "charge"}]), json!([])] {
        mark(&library, &page_id, true).await;
        assert_eq!(page_edit_tests::edit(&library, &page_id, &page_folder, json!({"hidden": hidden})).await.0, StatusCode::OK);
        assert!(!reviewed(&library, &page_id), "{hidden}");
        mark(&library, &page_id, true).await;
        assert_eq!(page_edit_tests::edit(&library, &page_id, &page_folder, json!({"hidden": hidden})).await.0, StatusCode::OK);
        assert!(reviewed(&library, &page_id), "the same parts again change nothing");
    }
}
