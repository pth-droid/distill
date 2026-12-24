//! The record of the digest: its shape, its checks, and a piece without it.

use super::*;

/// An invented paper with a whole digest: the piece that the display is built with.
pub(crate) fn piece() -> (Value, Value, Value) {
    let piece: Value = serde_json::from_str(include_str!("../testdata/digest/piece.json")).unwrap();
    let mut source = piece["source"].clone();
    models::normalize_transcript(&mut source).unwrap();
    (source, piece["knowledge"].clone(), piece["presentation"].clone())
}

#[test]
fn a_piece_with_a_digest_is_read_again_as_it_was_written() {
    let (source, mut knowledge, presentation) = piece();
    let written = knowledge.clone();
    models::normalize_knowledge(&mut knowledge).unwrap();
    assert_eq!(crate::pyjson::dumps(&knowledge), crate::pyjson::dumps(&written));
    models::validate_bundle(&source, &knowledge, &presentation).unwrap();
}

/// AC-P8: the field exists only when there is a digest, so every other piece keeps its bytes.
#[test]
fn a_piece_without_a_digest_has_no_such_field() {
    let (source, knowledge, presentation) = piece();
    let mut plain = knowledge.clone();
    plain.as_object_mut().unwrap().shift_remove(FIELD);
    let before = crate::pyjson::dumps(&plain);
    models::normalize_knowledge(&mut plain).unwrap();
    assert_eq!(crate::pyjson::dumps(&plain), before);
    assert_eq!(with_digest(&plain, None), plain);
    assert_eq!(with_digest(&plain, Some(&knowledge[FIELD])), knowledge);
    models::validate_bundle(&source, &plain, &presentation).unwrap();
    let mut null = plain.clone();
    null[FIELD] = Value::Null;
    models::normalize_knowledge(&mut null).unwrap();
    assert_eq!(null, plain);
}

#[test]
fn a_digest_with_a_wrong_shape_is_refused() {
    let (_, knowledge, _) = piece();
    let refused = |name: &str, change: &dyn Fn(&mut Value)| {
        let mut changed = knowledge.clone();
        change(&mut changed[FIELD]);
        assert!(models::normalize_knowledge(&mut changed).is_err(), "{name}");
    };
    refused("another version", &|digest| digest["version"] = json!(2));
    refused("an unknown profile", &|digest| digest["profile"] = json!("novel"));
    refused("a card where there may be none", &|digest| digest["profile"] = json!("other"));
    refused("a field of the card twice", &|digest| digest["card"][0]["field"] = json!("limits"));
    refused("not stated, with a text", &|digest| digest["card"][0]["state"] = json!(NOT_STATED));
    refused("a card line without evidence", &|digest| digest["card"][0]["evidence"] = json!([]));
    refused("an answer without evidence", &|digest| digest["stops"][0]["evidence"] = json!([]));
    refused("a question without its answer", &|digest| digest["stops"][3]["question"] = json!("Vì sao?"));
    refused("another result", &|digest| digest["stops"][0]["result"] = json!("maybe"));
    refused("four ideas", &|digest| digest["stops"][0]["idea_ids"] = json!(["u_goal", "u_colour", "u_rate", "u_end"]));
    refused("another owner", &|digest| digest["claims"]["u_goal"]["owner"] = json!("nobody"));
    refused("a meaning of the document without evidence", &|digest| digest["terms"][0]["evidence"] = json!([]));
    refused("a meaning of Distill with evidence", &|digest| digest["terms"][0]["source"] = json!("distill"));
    refused("another reason", &|digest| digest["failed"] = json!({"reason": "bad luck"}));
    refused("an unknown field", &|digest| digest["note"] = json!(""));
}

#[test]
fn a_digest_that_does_not_belong_to_its_piece_is_refused() {
    let (source, knowledge, _) = piece();
    let refused = |name: &str, change: &dyn Fn(&mut Value)| {
        let mut changed = knowledge.clone();
        change(&mut changed[FIELD]);
        assert!(check_stored(&source, &changed).is_err(), "{name}");
    };
    refused("words that are not in the passage", &|digest| digest["stops"][0]["evidence"][0]["quote"] = json!("Slices dried at 45 °C kept 95% of their colour."));
    refused("a passage that is set aside", &|digest| digest["card"][0]["evidence"][0] = json!({"snippet_ids": ["s000021"], "quote": "Mango Board."}));
    refused("an unknown chapter", &|digest| digest["stops"][0]["chapter_id"] = json!("chapter_09"));
    refused("a chapter twice", &|digest| digest["stops"][0]["chapter_id"] = json!("chapter_02"));
    refused("an unknown idea", &|digest| digest["stops"][0]["idea_ids"] = json!(["u_none"]));
    refused("a mark on an unknown idea", &|digest| digest["claims"]["u_none"] = json!({"owner": "unclear", "citations": []}));
}

/// The page of today does not show the digest, so it does not carry it. An idea that a person hid leaves the digest too.
#[test]
fn the_page_has_no_digest_yet_and_a_hidden_idea_leaves_it() {
    let (source, knowledge, presentation) = piece();
    let mut plain = knowledge.clone();
    plain.as_object_mut().unwrap().shift_remove(FIELD);
    let page = |knowledge: &Value| crate::renderer::study_page(&source, knowledge, &presentation, None).unwrap();
    assert_eq!(page(&knowledge), page(&plain));
    let (mut source, mut left, mut presentation) = (source.clone(), knowledge.clone(), presentation.clone());
    let marks = [json!({"part": "idea", "id": "u_colour"}), json!({"part": "idea", "id": "u_apple"})];
    crate::page_hidden::leave_out(&mut source, &mut left, &mut presentation, None, &marks);
    let digest = &left[FIELD];
    assert!(digest["claims"].get("u_colour").is_none() && digest["claims"].get("u_goal").is_some());
    assert_eq!(digest["stops"][0]["idea_ids"], json!(["u_goal"]));
    assert!(list(digest, "stops").iter().all(|stop| list(&left, "chapters").iter().any(|chapter| chapter["id"] == stop["chapter_id"])));
}

/// A person can name the kind of a document. "none" is no choice: it is what the app says of a document without headings.
#[test]
fn the_document_type_is_a_preference_with_known_values() {
    for kind in ["auto", "research", "review", "thesis", "other"] {
        assert_eq!(crate::preferences_value(&json!({"document_type": kind})).unwrap()["document_type"], kind);
    }
    for wrong in [json!("none"), json!("Research"), json!(""), json!(1), json!(["thesis"])] {
        assert!(crate::preferences_value(&json!({"document_type": wrong})).is_err(), "{wrong}");
    }
    assert!(crate::preferences_value(&json!({"document_type": null})).unwrap().is_empty());
    let (source, _, _) = piece();
    assert_eq!(profile::of(&source, None), "research");
    assert_eq!(profile::of(&source, Some("auto")), "research");
    assert_eq!(profile::of(&source, Some("thesis")), "thesis");
}
