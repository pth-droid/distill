//! The requests and the checks of the digest: AC-P14, AC-P15, AC-P16 at the texts of a digest.

use super::super::tests::piece;
use super::*;

/// An answer of the AI that says what the digest of the fixture piece says.
pub(crate) fn answer_of(digest: &Value) -> Value {
    let stops: Vec<Value> = list(digest, "stops").iter().map(|stop| {
        let mut stop = stop.clone();
        let map = stop.as_object_mut().unwrap();
        let id = map.shift_remove("chapter_id").unwrap();
        map.insert("stop_id".into(), id);
        stop
    }).collect();
    let claims: Vec<Value> = digest["claims"].as_object().unwrap().iter().map(|(id, claim)| json!({"idea_id": id, "owner": claim["owner"], "citations": claim["citations"]})).collect();
    let card: Vec<Value> = list(digest, "card").iter().map(|line| json!({"field": line["field"], "text": line["text"], "evidence": line["evidence"]})).collect();
    json!({"stops": stops, "claims": claims, "terms": digest["terms"], "card": card})
}

fn with_writer(check: impl FnOnce(&Writer, &[Group], &Texts, &Value)) {
    let (source, knowledge, _) = piece();
    let writer = Writer::new(&source, &knowledge, "research");
    let groups = groups(&source, &knowledge, 100_000);
    let mut answer = answer_of(&knowledge[FIELD]);
    normalize_draft(&mut answer).unwrap();
    let texts = writer.texts(&groups[0], &answer);
    check(&writer, &groups, &texts, &knowledge);
}

#[test]
fn the_texts_of_the_fixture_pass_and_make_its_record() {
    with_writer(|writer, groups, texts, knowledge| {
        assert_eq!(groups.len(), 1);
        for (id, item) in texts {
            assert_eq!(writer.faults(id, item), Vec::<String>::new(), "{id}");
        }
        let record = writer.record(texts, &BTreeSet::new());
        // The record has the numbers as the document prints them, and nothing else is changed.
        let kept: Value = serde_json::from_str(&crate::pyjson::dumps(&knowledge[FIELD]).replace("91,4", "91.4").replace("62,8", "62.8").replace("1,2 m", "1.2 m")).unwrap();
        for part in ["card", "stops", "claims"] {
            assert_eq!(record[part], kept[part], "{part}");
        }
        assert_eq!(list(&record, "terms").len(), 2);
        let mut saved = with_digest(knowledge, Some(&record));
        models::normalize_knowledge(&mut saved).unwrap();
        check_stored(writer.source, &saved).unwrap();
    });
}

/// AC-P14: each wrong form of a number is refused in an answer, a question, a card line and a meaning; a decimal comma passes.
#[test]
fn a_wrong_form_of_a_number_is_refused_in_every_text() {
    with_writer(|writer, _, texts, _| {
        let refused = |id: &str, field: &str, text: &str| {
            let mut item = texts[id].clone();
            item[field] = json!(text);
            assert!(!writer.faults(id, &item).is_empty(), "{id} {field}: {text}");
        };
        refused("stop:chapter_01", "answer", "Có. Lát sấy ở 45 °C giữ 92,4% màu vàng.");
        refused("stop:chapter_01", "answer", "Có. Lát sấy ở 45 °C giữ khoảng 90% màu vàng.");
        refused("stop:chapter_01", "answer", "Có. Lát sấy ở 45 °F giữ 91,4% màu vàng.");
        refused("stop:chapter_01", "answer", "Có. Lát sấy ở 45 °C giữ thêm 28,6% màu vàng.");
        refused("stop:chapter_01", "question", "Vì sao sấy ở 50 °C giữ được màu?");
        refused("card:found", "text", "Lát sấy ở 45 °C giữ 91% màu vàng");
        refused("term:dsc", "meaning", "Cách đo dòng nhiệt ở 25 mẫu.");
        refused("term:tg", "meaning", "Nhiệt độ mà chất rắn mềm ra, thường dưới 0 °C.");
        let mut item = texts["stop:chapter_04"].clone();
        item["question"] = json!("Màu mất theo quy luật nào?");
        let quote = "a rate factor of 3.2·10⁻³ at 45 °C and 1.1·10⁻² at 65 °C";
        item["evidence"] = json!([{"snippet_ids": ["s000016"], "quote": quote}]);
        let faults = |answer: &str, item: &mut Value| {
            item["answer"] = json!(answer);
            writer.faults("stop:chapter_04", item)
        };
        assert_eq!(faults("Hệ số tốc độ là 3,2·10⁻³ ở 45 °C.", &mut item), Vec::<String>::new(), "a decimal comma passes");
        assert_eq!(faults("Hệ số tốc độ là 3,2·103 ở 45 °C.", &mut item).len(), 2, "a flattened power");
        assert_eq!(faults("Theo Holm và cộng sự [3], đu đủ có Tg 15,0 °C.", &mut item).len(), 1, "a lost minus sign");
    });
}

#[test]
fn a_text_needs_its_words_in_the_document() {
    with_writer(|writer, _, texts, _| {
        let mut item = texts["stop:chapter_01"].clone();
        item["evidence"][0]["quote"] = json!("Slices dried at 45 °C kept almost all of their colour.");
        assert!(writer.faults("stop:chapter_01", &item)[0].contains("word for word"));
        item["evidence"] = json!([{"snippet_ids": ["s000021"], "quote": "Mango Board."}]);
        assert!(writer.faults("stop:chapter_01", &item)[0].contains("does not exist"), "a passage that is set aside");
        item["evidence"] = json!([]);
        assert!(!writer.faults("stop:chapter_01", &item).is_empty());
        let mut item = texts["stop:chapter_01"].clone();
        item["result"] = json!("no");
        assert!(writer.faults("stop:chapter_01", &item)[0].contains("opposite"));
        item["result"] = Value::Null;
        item["answer"] = json!("Các đoạn được cung cấp không nêu nhiệt độ sấy.");
        assert!(!writer.faults("stop:chapter_01", &item).is_empty());
    });
}

/// AC-P15: a field that nothing supports is null, and one whose text failed says so: it is not "not stated".
#[test]
fn a_card_field_without_support_is_null() {
    with_writer(|writer, _, texts, _| {
        let mut texts = texts.clone();
        texts.remove("card:limits");
        texts.remove("card:how");
        let record = writer.record(&texts, &["card:how".to_string()].into());
        let line = |field: &str| list(&record, "card").iter().find(|line| line["field"] == field).unwrap().clone();
        assert_eq!(line("limits"), json!({"field": "limits", "state": "not_stated", "text": null, "evidence": []}));
        assert_eq!(line("how"), json!({"field": "how", "state": "left_out", "text": null, "evidence": []}));
        // The AI gives null for what it does not find: such a line is no text.
        let mut answer = json!({"card": [{"field": "limits", "text": null, "evidence": []}]});
        normalize_draft(&mut answer).unwrap();
        assert!(writer.texts(&groups(writer.source, writer.knowledge, 100_000)[0], &answer).is_empty());
    });
}

/// AC-P16: a value of a cited work is marked as such, and no text gives it as a result of this study.
#[test]
fn a_value_of_a_cited_work_is_never_a_result_of_this_study() {
    with_writer(|writer, _, texts, _| {
        let mut claim = texts["claim:u_papaya"].clone();
        claim["owner"] = json!("this_study");
        assert!(writer.faults("claim:u_papaya", &claim)[0].contains("[3]"));
        assert_eq!(writer.record(texts, &BTreeSet::new())["claims"]["u_papaya"], json!({"owner": "other_study", "citations": ["[3]"]}));
        // A passage of this study with one sentence about another work is not only of others.
        let mut item = texts["stop:chapter_04"].clone();
        item["evidence"] = json!([{"snippet_ids": ["s000016"], "quote": "Figure 1 shows the colour curves. Holm et al. [3] reported a Tg of −15.0 °C for papaya"}]);
        assert_eq!(writer.owner_fault("card:found", &item, |sentence| sentence.reported), None);
        // The quote is of this study and the number is Holm's.
        let mut item = texts["stop:chapter_04"].clone();
        item["evidence"] = json!([{"snippet_ids": ["s000016"], "quote": "Figure 1 shows the colour curves."}]);
        item["answer"] = json!("Tg là −15,0 °C.");
        assert!(writer.faults("stop:chapter_04", &item).iter().any(|fault| fault.contains("−15,0 °C is of another work ([3])")), "{:?}", writer.faults("stop:chapter_04", &item));
        item["answer"] = json!("Hệ số tốc độ là 3,2·10⁻³ ở 45 °C.");
        item["question"] = json!("Màu mất nhanh thế nào?");
        assert_eq!(writer.faults("stop:chapter_04", &item), Vec::<String>::new());
        // A mark that stands nowhere is replaced by the one of the sentence.
        let mut texts = texts.clone();
        texts.get_mut("claim:u_papaya").unwrap()["citations"] = json!(["[9]"]);
        assert_eq!(writer.record(&texts, &BTreeSet::new())["claims"]["u_papaya"]["citations"], json!(["[3]"]));
        let evidence = json!([{"snippet_ids": ["s000016"], "quote": "a Tg of −15.0 °C for papaya"}]);
        let stop = |answer: &str| json!({"stop_id": "chapter_04", "question": "Tg của đu đủ là bao nhiêu?", "answer": answer, "result": null, "evidence": evidence, "idea_ids": []});
        assert!(writer.faults("stop:chapter_04", &stop("Tg của đu đủ là −15,0 °C."))[0].contains("say so"));
        assert_eq!(writer.faults("stop:chapter_04", &stop("Theo Holm và cộng sự [3], Tg của đu đủ là −15,0 °C.")), Vec::<String>::new());
        let found = json!({"field": "found", "text": "Theo Holm [3], Tg là −15,0 °C", "evidence": evidence});
        assert!(writer.faults("card:found", &found)[0].contains("another work"), "not even with the name of the work");
    });
}

/// F18, F19 and F22 at the texts of an answer.
#[test]
fn a_text_has_the_numbers_of_the_document_and_the_words_of_the_reader() {
    with_writer(|writer, groups, texts, knowledge| {
        assert_eq!(texts["stop:chapter_01"]["answer"], "Có. Lát sấy ở 45 °C giữ 91.4% màu vàng, lát sấy ở 65 °C chỉ giữ 62.8%.");
        let mut answer = answer_of(&knowledge[FIELD]);
        answer["stops"][0]["answer"] = json!("Có. Lát sấy ở 45 and 65 °C giữ màu vàng.");
        let again = writer.texts(&groups[0], &answer);
        assert!(writer.faults("stop:chapter_01", &again["stop:chapter_01"])[0].contains("output language"));
        // A question about the wording goes back once and never takes a text away.
        let mut item = texts["stop:chapter_01"].clone();
        item["answer"] = json!("Nhiệt độ sấy có liên quan với màu vàng.");
        assert_eq!(writer.faults("stop:chapter_01", &item), Vec::<String>::new());
        assert!(writer.doubt("stop:chapter_01", &item).unwrap().contains("direction"));
        assert_eq!(writer.doubt("stop:chapter_01", &texts["stop:chapter_01"]), None);
    });
}

/// F25: a term that stands in no text of the piece has no button on the page, so the digest does not carry it.
#[test]
fn a_term_that_no_text_has_is_left_out_and_counted() {
    with_writer(|writer, _, texts, _| {
        let mut texts = texts.clone();
        for (at, word) in ["xoài chín", "glass transition"].iter().cycle().take(60).enumerate() {
            // Many unseen meanings of the document do not take the room of a seen one from Distill.
            let term = if *word == "xoài chín" { json!({"term": "Lát xoài", "meaning": "Miếng cắt mỏng.", "source": "distill", "evidence": []}) } else { json!({"term": format!("{word} {at}"), "meaning": "Một nhiệt độ.", "source": "document", "evidence": [{"snippet_ids": ["s000005"], "quote": "glass transition temperature"}]}) };
            texts.insert(format!("term:{}", text(&term, "term").to_lowercase()), term);
        }
        let record = writer.record(&texts, &BTreeSet::new());
        let names: Vec<&str> = list(&record, "terms").iter().map(|term| text(term, "term")).collect();
        assert!(names.contains(&"Lát xoài") && !names.iter().any(|name| name.starts_with("glass")), "{names:?}");
        assert_eq!(writer.unseen_terms(&texts, &record).len(), 30);
        // The texts of the ideas count too, as the page shows them.
        texts.insert("term:x".into(), json!({"term": text(&writer.knowledge["units"][0], "summary").split(' ').take(3).collect::<Vec<_>>().join(" "), "meaning": "Ba từ.", "source": "distill", "evidence": []}));
        assert_eq!(list(&writer.record(&texts, &BTreeSet::new()), "terms").len(), names.len() + 1);
        // An idea that no chapter leads to is not on the page.
        let mut knowledge = writer.knowledge.clone();
        let first = knowledge["units"][0]["id"].clone();
        for (part, field) in [("chapters", "unit_ids"), ("units", "child_ids")] {
            for item in knowledge[part].as_array_mut().unwrap() {
                item[field].as_array_mut().unwrap().retain(|id| *id != first);
            }
        }
        texts.values_mut().filter_map(|item| item.get_mut("idea_ids")?.as_array_mut()).for_each(|ids| ids.retain(|id| *id != first));
        let writer = Writer::new(writer.source, &knowledge, "research");
        assert_eq!(writer.unseen_terms(&texts, &writer.record(&texts, &BTreeSet::new())).len(), 31);
    });
}

/// F18: the writer and the reviewer read the same rules.
#[test]
fn the_guidance_asks_for_sums_and_directions() {
    let guidance = include_str!("../../../skills/paper-digest/SKILL.md");
    let (rules, review) = guidance.split_once("## Review").unwrap();
    for part in [rules, review] {
        assert!(part.contains("total") && part.contains("direction"), "{part}");
    }
    assert!(rules.contains("tổng cộng") && rules.contains("raised number"));
    assert!(rules.contains("as it stands in"), "F25: the page looks for the word of a term in the texts");
}

/// Every passage that the AI reads of a stop is in a request, also when the document is long.
#[test]
fn a_long_document_is_written_in_groups_that_hold_every_passage() {
    let (source, knowledge, _) = piece();
    let all: Vec<String> = crate::sections::read_by_ai(&source).iter().map(|snippet| text(snippet, "id").to_string()).collect();
    for room in [900, 1500, 2500, 100_000] {
        let groups = groups(&source, &knowledge, room);
        let sent: Vec<String> = groups.iter().flatten().flat_map(|part| &part.passages).map(|passage| text(passage, "id").to_string()).collect();
        assert_eq!(sent, all, "{room}");
        let ideas: BTreeSet<String> = groups.iter().flatten().flat_map(|part| &part.ideas).map(|idea| text(idea, "id").to_string()).collect();
        assert_eq!(ideas.len(), list(&knowledge, "units").len(), "{room}");
    }
    let small = groups(&source, &knowledge, 900);
    assert!(small.len() > 3 && small.iter().flatten().any(|part| part.of.is_some()), "a long stop is cut into parts");
    // The second part of a stop gets what was written for the first one.
    let writer = Writer::new(&source, &knowledge, "research");
    let texts = writer.texts(&groups(&source, &knowledge, 100_000)[0], &answer_of(&knowledge[FIELD]));
    let second = small.iter().find(|group| group[0].of.is_some_and(|(number, _)| number == 2)).unwrap();
    assert_eq!(writer.write_body(second, &texts, 100_000)["stops"][0]["earlier"]["question"], texts[&format!("stop:{}", second[0].chapter)]["question"]);
}

/// Many texts that go back at once make several requests: none is larger than the room, and no text is lost.
#[test]
fn many_texts_go_back_in_requests_that_fit() {
    with_writer(|writer, groups, texts, _| {
        let reasons: BTreeMap<String, Vec<String>> = texts.keys().map(|id| (id.clone(), vec!["the number 5 is not in the cited passages".into()])).collect();
        let whole = writer.repair_bodies(&groups[0], texts, &Texts::new(), &reasons, 1_000_000);
        assert_eq!(whole.len(), 1);
        let room = size(&whole[0]) - 1500;
        let parts = writer.repair_bodies(&groups[0], texts, &Texts::new(), &reasons, room);
        assert!(parts.len() > 1 && parts.iter().all(|body| size(body) <= room + 2 && body["original_passages"] == whole[0]["original_passages"]));
        assert_eq!(parts.iter().map(|body| list(body, "sent_back").len()).sum::<usize>(), texts.len());
    });
}

/// The card so far goes along only when it fits. A line that does not fit is not asked for again, so it stays as it is.
#[test]
fn a_card_line_without_room_is_not_asked_for_again() {
    with_writer(|writer, _, texts, _| {
        let small = groups(writer.source, writer.knowledge, 1500);
        let last = small.last().unwrap();
        let all = writer.write_body(last, texts, 100_000);
        assert_eq!(list(&all, "card_so_far").len(), texts.keys().filter(|id| id.starts_with("card:")).count());
        assert_eq!(list(&all, "card_fields").len(), CARD_FIELDS.len());
        assert_eq!(all["card_so_far"][0]["field"], "found", "the most important line comes first");
        let room = size(&all) - 200;
        let tight = writer.write_body(last, texts, room);
        assert!(size(&tight) <= room + 2);
        let sent: Vec<&str> = list(&tight, "card_so_far").iter().map(|line| text(line, "field")).collect();
        assert!(!sent.is_empty() && sent.len() < list(&all, "card_so_far").len());
        for field in CARD_FIELDS {
            let asked = list(&tight, "card_fields").contains(&json!(field));
            assert_eq!(asked, sent.contains(&field) || !texts.contains_key(&format!("card:{field}")), "{field}");
        }
    });
}

/// A review with much text is split, and each text is in one of its requests.
#[test]
fn a_large_review_is_split() {
    with_writer(|writer, groups, texts, _| {
        let whole = writer.review_bodies(&groups[0], texts, None, 1_000_000);
        assert_eq!(whole.len(), 1);
        let room = size(&whole[0]) - 1000;
        let parts = writer.review_bodies(&groups[0], texts, None, room);
        assert!(parts.len() > 1 && parts.iter().all(|body| size(body) <= room));
        assert_eq!(parts.iter().map(|body| list(body, "items").len()).sum::<usize>(), texts.len());
    });
}

#[test]
fn a_document_of_another_kind_is_asked_for_questions_only() {
    let (source, knowledge, _) = piece();
    let writer = Writer::new(&source, &knowledge, "other");
    let groups = groups(&source, &knowledge, 100_000);
    let body = writer.write_body(&groups[0], &Texts::new(), 100_000);
    assert_eq!((&body["card_fields"], &body["claims_wanted"], &body["terms_wanted"]), (&json!([]), &json!(false), &json!(false)));
    let texts = writer.texts(&groups[0], &answer_of(&knowledge[FIELD]));
    assert!(texts.keys().all(|id| id.starts_with("stop:")));
    let record = writer.record(&texts, &BTreeSet::new());
    assert_eq!((&record["card"], &record["claims"], &record["terms"]), (&Value::Null, &json!({}), &json!([])));
    assert!(normalize_stored(&record).unwrap());
    let review = Writer::new(&source, &knowledge, "review");
    assert!(!list(&review.write_body(&groups[0], &Texts::new(), 100_000), "card_fields").contains(&json!("how")));
}

/// The filled example of the guidance keeps the shape that the app asks for.
#[test]
fn the_example_of_the_guidance_has_the_shape_of_an_answer() {
    let guidance = crate::skills::instructions("digest");
    let example = guidance.split("```json").nth(1).unwrap().split("```").next().unwrap();
    let mut answer: Value = serde_json::from_str(example).unwrap();
    normalize_draft(&mut answer).unwrap();
    let schema = draft_schema();
    for (list_name, definition) in [("stops", "DigestStop"), ("claims", "DigestClaim"), ("terms", "DigestTerm"), ("card", "DigestCardLine")] {
        let known: BTreeSet<&String> = schema["$defs"][definition]["properties"].as_object().unwrap().keys().collect();
        for item in list(&answer, list_name) {
            assert_eq!(item.as_object().unwrap().keys().collect::<BTreeSet<_>>(), known, "{list_name}");
        }
    }
}

/// F33 and F35 on ideas with other passages.
#[test]
fn an_idea_with_two_works_names_both() {
    let (mut source, mut knowledge, _) = piece();
    source["snippets"][15]["text"] = json!("Holm et al. [3] dried papaya. They reported a loss of 29.3%. Dahl [4] dried guava. The loss was 7.5% from the first to the second day (Fig. 1) [2]. Reed [5] dried apples.");
    let unit = knowledge["units"].as_array_mut().unwrap().iter_mut().find(|unit| unit["id"] == "u_papaya").unwrap();
    unit["summary"] = json!("Đu đủ mất 29.3%, ổi cũng được sấy.");
    unit["evidence"] = json!([{"snippet_ids": ["s000016"], "quote": "They reported a loss of 29.3%."}, {"snippet_ids": ["s000016"], "quote": "Dahl [4] dried guava."}]);
    let writer = Writer::new(&source, &knowledge, "research");
    let marks = |named: Value| {
        let texts: Texts = [("claim:u_papaya".to_string(), json!({"idea_id": "u_papaya", "owner": "other_study", "citations": named}))].into();
        writer.record(&texts, &BTreeSet::new())["claims"]["u_papaya"]["citations"].clone()
    };
    assert_eq!(marks(json!(["[4]"])), json!(["[3]", "[4]"]));
    assert_eq!(marks(json!([])), json!(["[3]", "[4]"]));
    assert_eq!(marks(json!(["[5]", "[9]"])), json!(["[3]", "[4]", "[5]"]), "a work that the AI names stands in the passage");
}

#[test]
fn an_own_measurement_with_a_citation_is_of_this_study_when_the_ai_says_so_twice() {
    let (mut source, mut knowledge, _) = piece();
    source["snippets"][15]["text"] = json!("The slices were dry. The loss was 7.5% from the first to the second day (Fig. 1) [2]. The loss doubles to 9.5% with heat [3].");
    let unit = |knowledge: &mut Value, number: &str, quote: &str| {
        let unit = knowledge["units"].as_array_mut().unwrap().iter_mut().find(|unit| unit["id"] == "u_papaya").unwrap();
        unit["summary"] = json!(format!("Mất {number}."));
        unit["evidence"] = json!([{"snippet_ids": ["s000016"], "quote": "The slices were dry."}, {"snippet_ids": ["s000016"], "quote": quote}]);
    };
    let claim = json!({"idea_id": "u_papaya", "owner": "this_study", "citations": []});
    for (number, quote, stands) in [("7.5%", "The loss was 7.5% from the first to the second day", true), ("9.5%", "The loss doubles to 9.5% with heat", false)] {
        unit(&mut knowledge, number, quote);
        let writer = Writer::new(&source, &knowledge, "research");
        assert!(!writer.faults("claim:u_papaya", &claim).is_empty(), "{quote}: it is asked again");
        assert_eq!(writer.faults_again("claim:u_papaya", &claim).is_empty(), stands, "{quote}");
    }
}

/// F31: a review can speak only against the notes and limits that it was given.
#[test]
fn a_review_speaks_only_against_the_notes_that_it_read() {
    let (source, mut knowledge, _) = piece();
    knowledge["units"][3]["caveats"] = json!(["Chỉ một lần đo."]);
    let writer = Writer::new(&source, &knowledge, "research");
    let texts: Texts = [("claim:u_end".to_string(), json!({"idea_id": "u_end", "owner": "this_study", "citations": []}))].into();
    let issues: Vec<Value> = ["note:u_end:0", "note:u_end:4", "note:u_colour:0", "limit:0"].iter().map(|id| json!({"item_id": id, "verdict": "contradicts", "reason": "Sai.", "owner": null})).collect();
    let found = writer.issues(&texts, &json!({"issues": issues}));
    assert_eq!(found.notes.keys().collect::<Vec<_>>(), ["note:u_end:0"]);
    assert!(found.faults.is_empty());
}

/// F41: the review is asked for the title of an idea, and the answer to a repair has a place for it.
#[test]
fn the_title_of_an_idea_is_asked_for() {
    assert!(REVIEW.contains("Read the title, the summary and each note of an idea"));
    assert!(crate::skills::instructions("digest").contains("`contradicts`: the title or the summary of an idea"));
    assert!(REPAIR.contains("with its idea_id, title, summary and explanation"));
    assert!(list(&draft_schema()["$defs"]["DigestIdea"], "required").contains(&json!("title")));
}
