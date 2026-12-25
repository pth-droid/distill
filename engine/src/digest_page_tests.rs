//! The digest on the page: what the page gets, what a hidden part takes with it, and what the editor can change.

use super::*;
use crate::document_digest::tests::piece;
use crate::page_hidden::{check, leave_out as hide, normalize};

/// The page data of a page, as its script reads them.
fn data_of(page: &str) -> Value {
    let data = page.split_once(r#"id="learning-data">"#).unwrap().1.split_once("</script>").unwrap().0;
    serde_json::from_str(data).unwrap()
}

fn page(knowledge: &Value, marks: Value) -> String {
    let (source, _, mut presentation) = piece();
    if marks != json!([]) {
        presentation["page_edits"] = json!({"hidden": marks});
    }
    crate::renderer::study_page(&source, knowledge, &presentation, None).unwrap()
}

fn plain(knowledge: &Value) -> Value {
    let mut plain = knowledge.clone();
    plain.as_object_mut().unwrap().shift_remove(FIELD);
    plain
}

#[test]
fn the_page_carries_the_digest_and_its_script_only_when_there_is_one() {
    let (_, knowledge, _) = piece();
    let with = page(&knowledge, json!([]));
    let data = data_of(&with);
    assert!(data["knowledge"].get(FIELD).is_none());
    assert_eq!(data["document"]["digest"]["stops"], knowledge[FIELD]["stops"]);
    assert_eq!(data["document"]["digest"]["claims"], knowledge[FIELD]["claims"]);
    assert!(with.contains(r#""document": {"kind": "PDF""#), "the page still says that it can open the original");
    assert!(with.contains(crate::renderer::READER_DIGEST_JS) && with.contains("<h3>Sấy chậm có giữ được màu xoài không?</h3>"));
    let without = page(&plain(&knowledge), json!([]));
    assert!(data_of(&without)["document"].get("digest").is_none() && !without.contains("digest"));
    // Nobody was asked: the page is the same as without the field.
    let mut empty = knowledge.clone();
    empty[FIELD] = crate::document_digest::empty("none", vec![], None);
    assert_eq!(page(&empty, json!([])), without);
}

/// AC-P18: the page of a digest that failed gets the reason and nothing else of it.
#[test]
fn a_failed_digest_gives_its_reason_alone() {
    let (_, mut knowledge, _) = piece();
    let stops = knowledge[FIELD]["stops"].as_array().unwrap().iter().map(|stop| json!({"chapter_id": stop["chapter_id"], "question": "", "result": null, "answer": "", "evidence": [], "idea_ids": stop["idea_ids"]})).collect();
    knowledge[FIELD] = crate::document_digest::empty("research", stops, Some("checks"));
    assert_eq!(data_of(&page(&knowledge, json!([])))["document"]["digest"], json!({"failed": {"reason": "checks"}}));
}

/// The marks of a page, in the one form and order, and only for what is there.
#[test]
fn the_new_parts_can_be_hidden() {
    let (_, knowledge, presentation) = piece();
    let marks = normalize(&json!([
        {"part": "meaning", "id": "Tg"}, {"part": "card", "id": "found"}, {"part": "answer", "id": "chapter_01"}, {"part": "question", "id": "chapter_01"},
        {"part": "quote", "of": "digest", "id": "stop.chapter_02", "at": 0},
    ])).unwrap();
    assert_eq!(marks.iter().map(|mark| text(mark, "part")).collect::<Vec<_>>(), ["quote", "question", "answer", "card", "meaning"]);
    check(&knowledge, &presentation, None, &marks).unwrap();
    for wrong in [json!({"part": "question", "id": "chapter_04"}), json!({"part": "card", "id": "price"}), json!({"part": "meaning", "id": "tg"}), json!({"part": "quote", "of": "digest", "id": "card.found", "at": 1})] {
        assert!(check(&knowledge, &presentation, None, &normalize(&json!([wrong])).unwrap()).is_err(), "{wrong}");
    }
    let page = page(&knowledge, json!(marks));
    let digest = &data_of(&page)["document"]["digest"];
    let stop = &digest["stops"][0];
    assert_eq!((&stop["question"], &stop["answer"], &stop["result"], &stop["evidence"]), (&json!(""), &json!(""), &Value::Null, &json!([])));
    assert_eq!(digest["stops"][1]["evidence"], json!([]));
    assert_eq!(list(digest, "card").len(), 6);
    assert_eq!(list(digest, "terms").iter().map(|term| text(term, "term")).collect::<Vec<_>>(), ["DSC"]);
    for gone in ["Sấy chậm có giữ được màu xoài không?</h3>", "lát sấy ở 65 °C chỉ giữ 62,8%", "bắt đầu mềm ra", "Nhiệt độ mà chất rắn"] {
        assert!(!page.contains(gone), "{gone}");
    }
}

/// A quote that a person hid on an idea is in no part of the digest, and its words are not in the page at all.
#[test]
fn a_hidden_quote_leaves_the_digest_too() {
    let (_, knowledge, _) = piece();
    let quote = "Slices dried at 45 °C kept 91.4% of their yellow colour, against 62.8% at 65 °C.";
    let colour = knowledge["units"].as_array().unwrap().iter().position(|unit| unit["evidence"][0]["quote"] == quote).expect("an idea has the quote of the answer");
    let mark = json!([{"part": "quote", "of": "idea", "id": knowledge["units"][colour]["id"], "at": 0}]);
    let whole = page(&knowledge, json!([]));
    assert!(whole.contains("kept 91.4% of their"));
    let hidden = page(&knowledge, mark.clone());
    assert!(!hidden.contains("kept 91.4% of their") && !hidden.contains("against 62.8%"));
    let digest = data_of(&hidden)["document"]["digest"].clone();
    assert_eq!(digest["stops"][0]["evidence"], json!([]));
    assert_eq!(digest["stops"][0]["answer"], knowledge[FIELD]["stops"][0]["answer"], "the answer stays, like the text of an idea");
    // A longer quote of the digest that holds the hidden words goes too, and the rest of its sentence stays in the full text.
    let mut longer = knowledge.clone();
    longer[FIELD]["stops"][0]["evidence"][0]["quote"] = json!(format!("{quote} They needed 18.5 h instead of 7.5 h."));
    let source = piece().0;
    let text5 = source["snippets"][4]["text"].as_str().unwrap();
    longer[FIELD]["stops"][0]["evidence"][0]["quote"] = json!(text5);
    let hidden = page(&longer, mark);
    assert!(!hidden.contains("kept 91.4% of their") && hidden.contains("Dried mango often turns brown."));
    assert_eq!(data_of(&hidden)["document"]["digest"]["stops"][0]["evidence"], json!([]));
}

/// A quote that only the digest shows keeps its passage when the full text is hidden.
#[test]
fn the_passages_of_the_digest_stay_when_the_full_text_is_hidden() {
    let (mut source, mut knowledge, mut presentation) = piece();
    hide(&mut source, &mut knowledge, &mut presentation, None, &[json!({"part": "transcript"})]);
    let words = |id: &str| list(&source, "snippets").iter().find(|snippet| snippet["id"] == id).map(|snippet| text(snippet, "text").to_string()).unwrap_or_default();
    for entry in evidence(&knowledge) {
        for id in entry["snippet_ids"].as_array().unwrap() {
            assert!(!words(id.as_str().unwrap()).is_empty(), "{id}");
        }
    }
}

#[test]
fn the_editor_names_only_texts_that_are_there() {
    let (_, mut knowledge, _) = piece();
    let mut read = |field: &str| slot(&mut knowledge, field).map(|slot| slot.as_str().unwrap().to_string());
    assert_eq!(read("stop.chapter_02.question").unwrap(), "Vì sao cần nghiên cứu này?");
    assert!(read("stop.chapter_01.answer").unwrap().starts_with("Có. Lát sấy"));
    assert_eq!(read("card.studied").unwrap(), "Lát xoài chín dày 5 mm, một giống");
    assert!(read("term.1").unwrap().starts_with("Nhiệt độ mà"));
    for wrong in ["stop.chapter_04.answer", "stop.chapter_01.result", "stop.chapter_09.answer", "card.price", "term.2", "term.Tg", "claims.u_end", "card"] {
        assert_eq!(read(wrong), None, "{wrong}");
    }
    assert_eq!(["stop.chapter_01.question", "stop.chapter_01.answer", "card.found", "term.0"].map(limit), [200, 500, 400, 240]);
}

/// Ask AI gets the passages of the text and of the main ideas of its stop; a meaning of Distill has none of its own.
#[test]
fn a_text_of_the_digest_brings_its_passages() {
    let (source, knowledge, presentation) = piece();
    let of = |field: &str| crate::ask_ai::page_evidence(&source, &knowledge, &presentation, field);
    assert!(of("digest.stop.chapter_02.answer").join(" ").contains("browning doubles for each 10 °C"));
    assert_eq!(of("digest.stop.chapter_02.answer").len(), 1);
    assert!(of("digest.card.limits").join(" ").contains("Only one variety was dried"));
    assert!(of("digest.term.0").join(" ").contains("differential scanning calorimetry"));
    assert_eq!(of("digest.term.1"), of("title"));
}

#[test]
fn the_words_of_the_edit_script_are_still_in_use() {
    let script = include_str!("../assets/reader/reader-edit.js");
    for (usual, _) in EDIT_SCRIPT {
        assert_eq!(script.matches(usual).count(), 1, "{usual}");
    }
}
