//! The digest inside a whole run, with a provider that answers from a script (change `paper-profile`, T7).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::*;
use crate::document_digest::{list, tests::piece, text, FIELD};
use crate::fixture_provider::{fixture_body, semantic_response};
use crate::providers::Provider;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("distill-digest-pipeline-{}", crate::random_hex(6))))
    }

    fn read(&self, file: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.0.join(file)).unwrap()).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[path = "digest_idea_tests.rs"]
mod of_ideas;

type Asked = Vec<(String, Value)>;
type Answer = Result<crate::pipeline::RunResult, PipelineFailure>;

/// Runs a source in a folder. Each passage becomes an idea; `script` may change the answer of any request.
async fn run_in(folder: &Folder, source: &Value, preferences: Value, script: impl Fn(&str, &Value, Value) -> Value + Send + Sync + 'static) -> (Answer, Asked) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let provider = Provider::fixture(move |prompt: &str, schema: &Value| {
        let title = schema["title"].as_str().unwrap().to_string();
        let body = fixture_body(prompt);
        let answer = if title == "Extraction" { an_idea_for_each_passage(&body) } else { semantic_response(prompt, schema).unwrap() };
        let answer = script(&title, &body, answer);
        seen.lock().unwrap().push((title, body));
        answer
    });
    let pipeline = Pipeline::new(provider.clone(), provider.profile(None).unwrap(), None, None, None, None, &folder.0);
    let result = pipeline.run(source, &preferences).await;
    let asked = asked.lock().unwrap().clone();
    (result, asked)
}

fn an_idea_for_each_passage(body: &Value) -> Value {
    an_idea_for_each(list(body, "snippets"), list(body, "snippets"))
}

fn an_idea_for_each(passages: &[Value], all: &[Value]) -> Value {
    let units: Vec<Value> = passages.iter().map(|passage| json!({
        "id": format!("u_{}", text(passage, "id")), "title": "Source idea", "summary": "What this passage says.", "explanation": "", "kind": "claim",
        "status": "source", "evidence": [{"snippet_ids": [passage["id"]], "quote": passage["text"]}], "child_ids": [],
    })).collect();
    let mut sections: Vec<Value> = passages.iter().map(|passage| json!({
        "id": format!("sec_{}", text(passage, "id")), "title": "Source section", "snippet_ids": [passage["id"]], "unit_ids": [format!("u_{}", text(passage, "id"))],
    })).collect();
    // The passages without an own idea stand in the last section.
    let rest = all[passages.len()..].iter().map(|passage| passage["id"].clone());
    sections.last_mut().unwrap()["snippet_ids"].as_array_mut().unwrap().extend(rest);
    json!({"units": units, "sections": sections, "relationships": [], "limitations": ["Các đoạn được cung cấp không có hình."]})
}

fn digest_requests(asked: &Asked) -> Vec<&Value> {
    asked.iter().filter(|(title, _)| title.starts_with("Digest")).map(|(_, body)| body).collect()
}

fn titles(asked: &Asked) -> Vec<&str> {
    asked.iter().map(|(title, _)| title.as_str()).filter(|title| title.starts_with("Digest")).collect()
}

fn english() -> Value {
    json!({"language": "en"})
}

/// An answer to a repair: the texts that were sent back, changed by `change`.
fn repaired(body: &Value, change: impl Fn(&str, &mut Value)) -> Value {
    let mut answer = json!({"stops": [], "claims": [], "terms": [], "card": []});
    for entry in list(body, "sent_back") {
        let mut item = entry["text"].clone();
        change(text(entry, "id"), &mut item);
        let name = match text(entry, "id").split_once(':').unwrap().0 { "stop" => "stops", "claim" => "claims", "term" => "terms", _ => "card" };
        answer[name].as_array_mut().unwrap().push(item);
    }
    answer
}

fn stop_of<'v>(digest: &'v Value, words: &str) -> &'v Value {
    list(digest, "stops").iter().find(|stop| text(stop, "answer").contains(words)).unwrap_or_else(|| panic!("no stop says {words}: {digest}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_document_gets_its_digest_and_a_page() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, asked) = run_in(&folder, &source, english(), |_, _, answer| answer).await;
    let made = made.unwrap();
    assert!(std::fs::read_to_string(&made.page_path).unwrap().contains("Slow Drying"));
    let (knowledge, record) = (folder.read("knowledge.json"), folder.read("generation.json"));
    let digest = &knowledge[FIELD];
    assert_eq!((&digest["profile"], &digest["failed"]), (&json!("research"), &Value::Null), "{digest}");
    assert_eq!(list(digest, "stops").len(), list(&knowledge, "chapters").len());
    assert!(list(digest, "stops").iter().all(|stop| !list(stop, "idea_ids").is_empty()));
    assert_eq!(digest["claims"].as_object().unwrap().len(), list(&knowledge, "units").len());
    assert_eq!(record["document_checks"]["digest"]["status"], "written", "{}", record["document_checks"]);
    assert!(array_has_stage(&record, "digest"), "the usage of the digest is counted");
    // Every passage that is read is in the requests to write, and the references are in none.
    let sent = digest_requests(&asked).iter().map(|body| body.to_string()).collect::<String>();
    assert!(sent.contains("Only one variety was dried") && !sent.contains("Yearly report"));
    // AC-P24 and R1: a short list, without a word about what the AI was given.
    let limits = list(&knowledge, "limitations");
    assert!(limits.len() <= limits::MOST_LIMITS && !limits.iter().any(|line| line.as_str().unwrap().contains("được cung cấp")), "{limits:?}");
}

fn array_has_stage(record: &Value, stage: &str) -> bool {
    list(record, "usage").iter().chain(list(record, "request_sizes")).any(|entry| entry["stage"] == stage)
}

/// A wrong number is sent back once with its reason; the right text then stands. The reviewer has read it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_number_is_sent_back_and_the_right_text_stands() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, asked) = run_in(&folder, &source, english(), |title, body, mut answer| {
        let right = "Slices dried at 45 °C kept 91.4% of their colour.";
        let evidence = json!([{"snippet_ids": ["s000005"], "quote": "Slices dried at 45 °C kept 91.4%"}]);
        if title == "DigestDraft" && body.get("sent_back").is_none() {
            (answer["stops"][0]["answer"], answer["stops"][0]["evidence"]) = (json!(right.replace("91.4", "94.1")), evidence);
        } else if title == "DigestDraft" {
            answer = repaired(body, |_, item| item["answer"] = json!(right));
        }
        answer
    }).await;
    made.unwrap();
    assert_eq!(titles(&asked), ["DigestDraft", "DigestReview", "DigestDraft", "DigestReview"]);
    let requests = digest_requests(&asked);
    assert_eq!(list(requests[2], "sent_back").len(), 1, "{}", requests[2]["sent_back"]);
    assert!(requests[2]["sent_back"][0]["reasons"].to_string().contains("94.1"));
    assert_eq!(list(requests[3], "items").len(), 1, "only the new text is read again");
    assert_eq!(stop_of(&folder.read("knowledge.json")[FIELD], "91.4%")["question"], "What does this part say?");
}

/// A text that fails again is left out: the stop keeps its ideas, the line of the card says that it was left out.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_that_fails_again_is_left_out_and_the_stop_keeps_its_ideas() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, asked) = run_in(&folder, &source, english(), |title, body, mut answer| {
        if title == "DigestDraft" && body.get("sent_back").is_none() {
            answer["stops"][0]["answer"] = json!("It kept 94.1% of the colour.");
            for line in answer["card"].as_array_mut().unwrap().iter_mut().filter(|line| line["field"] == "found") {
                line["text"] = json!("The slices kept 91% of the colour");
            }
        } else if title == "DigestDraft" {
            answer = repaired(body, |id, item| if id.starts_with("stop:") { item["answer"] = json!("It kept about 95% of the colour.") });
        }
        answer
    }).await;
    made.unwrap();
    assert_eq!(titles(&asked), ["DigestDraft", "DigestReview", "DigestDraft"], "it is sent back once, and a text that code refuses is not read again");
    let knowledge = folder.read("knowledge.json");
    let digest = &knowledge[FIELD];
    let stop = &digest["stops"][0];
    assert_eq!((&stop["question"], &stop["answer"], &stop["evidence"]), (&json!(""), &json!(""), &json!([])));
    assert!(!list(stop, "idea_ids").is_empty());
    let found = list(digest, "card").iter().find(|line| line["field"] == "found").unwrap();
    assert_eq!((&found["state"], &found["text"]), (&json!("left_out"), &Value::Null));
    assert!(list(digest, "card").iter().any(|line| line["state"] == "not_stated"));
    assert!(!digest.to_string().contains("94.1") && !digest.to_string().contains("95%"));
    let record = folder.read("generation.json");
    assert_eq!(record["document_checks"]["digest"]["left_out"].as_object().unwrap().len(), 2);
}

/// What the reviewer refuses twice is left out too, although every number of it is right.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_that_the_review_refuses_twice_is_left_out() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, _) = run_in(&folder, &source, english(), |title, body, answer| match title {
        "DigestReview" => json!({"issues": [{"item_id": body["items"].as_array().unwrap().iter().find(|item| text(item, "item_id").starts_with("stop:")).unwrap()["item_id"], "verdict": "overstated", "reason": "Only one variety was dried.", "owner": null}]}),
        "DigestDraft" if body.get("sent_back").is_some() => repaired(body, |_, _| {}),
        _ => answer,
    }).await;
    made.unwrap();
    let knowledge = folder.read("knowledge.json");
    assert_eq!(list(&knowledge[FIELD], "stops").iter().filter(|stop| text(stop, "answer").is_empty()).count(), 1);
}

/// The first quoted sentence of the idea of the passage with the papaya, with the mark that `second` gives after a second look.
async fn papaya(second: &'static str, reviewer: Option<&'static str>) -> Value {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, asked) = run_in(&folder, &source, english(), move |title, body, mut answer| {
        match title {
            "Extraction" => for unit in answer["units"].as_array_mut().unwrap().iter_mut().filter(|unit| unit["id"] == "u_s000016") {
                unit["evidence"][0]["quote"] = json!("Holm et al. [3] reported a Tg of −15.0 °C for papaya");
            },
            "DigestDraft" if body.get("sent_back").is_some() => answer = repaired(body, |_, item| item["owner"] = json!(second)),
            "DigestReview" => if let Some(owner) = reviewer {
                let item = list(body, "items").iter().find(|item| item["owner"] == "this_study" && item["cited"] == json!(["s000016"])).cloned();
                answer = json!({"issues": item.into_iter().map(|item| json!({"item_id": item["item_id"], "verdict": "wrong_owner", "reason": "The sentence names Holm.", "owner": owner})).collect::<Vec<_>>()});
            },
            _ => {}
        }
        answer
    }).await;
    made.unwrap();
    assert!(digest_requests(&asked)[2]["sent_back"][0]["reasons"].to_string().contains("[3]"));
    let knowledge = folder.read("knowledge.json");
    let unit = list(&knowledge, "units").iter().find(|unit| unit["evidence"][0]["quote"].as_str().unwrap().contains("papaya")).unwrap();
    knowledge[FIELD]["claims"][text(unit, "id")].clone()
}

/// AC-P16: a claim of "this study" whose sentence is about another work is looked at again.
#[tokio::test(flavor = "multi_thread")]
async fn a_statement_of_another_work_is_looked_at_again() {
    assert_eq!(papaya("other_study", None).await, json!({"owner": "other_study", "citations": ["[3]"]}));
    assert_eq!(papaya("other_study", Some("other_study")).await["owner"], "other_study");
    assert_eq!(papaya("this_study", None).await, json!({"owner": "unclear", "citations": []}), "the AI insists, so nobody knows");
    assert_eq!(papaya("general", Some("other_study")).await["owner"], "unclear", "the two answers do not agree");
}

/// A stop that the answer forgets is asked for once.
#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_stop_is_asked_for_once() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, asked) = run_in(&folder, &source, english(), |title, body, mut answer| {
        if title == "DigestDraft" && body.get("sent_back").is_none() {
            answer["stops"].as_array_mut().unwrap().truncate(4);
        } else if title == "DigestDraft" {
            answer = repaired(body, |_, item| {
                (item["question"], item["answer"]) = (json!("Does it hold for every mango?"), json!("Only one variety was dried."));
                item["evidence"] = json!([{"snippet_ids": ["s000019"], "quote": "Only one variety was dried"}]);
            });
        }
        answer
    }).await;
    made.unwrap();
    assert_eq!(list(digest_requests(&asked)[2], "sent_back").iter().map(|entry| text(entry, "id")).collect::<Vec<_>>(), ["stop:chapter_05"]);
    assert_eq!(stop_of(&folder.read("knowledge.json")[FIELD], "Only one variety")["chapter_id"], "chapter_05");
}

/// A text whose sentence only names a work for its explanation is looked at once more, and stands when it comes back the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_with_a_doubt_stands_after_a_second_look() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, asked) = run_in(&folder, &source, english(), |title, body, mut answer| {
        if title == "DigestDraft" && body.get("sent_back").is_none() {
            answer["stops"][1]["answer"] = json!("Mango is sold dried in many countries.");
            answer["stops"][1]["evidence"] = json!([{"snippet_ids": ["s000007"], "quote": "Mango is sold dried in many countries [1]."}]);
        } else if title == "DigestDraft" {
            answer = repaired(body, |_, _| {});
        }
        answer
    }).await;
    made.unwrap();
    let requests = digest_requests(&asked);
    assert!(requests[2]["sent_back"][0]["reasons"][0].as_str().unwrap().contains("names another work ([1])"), "{}", requests[2]["sent_back"]);
    stop_of(&folder.read("knowledge.json")[FIELD], "sold dried in many countries");
}

/// The digest of the invented paper in requests with little room, so that its results come after the first request.
async fn in_small_requests(script: impl Fn(&str, &Value, Value) -> Value + Send + Sync + 'static) -> (Outcome, Value, Asked) {
    let (source, knowledge, _) = piece();
    let folder = Folder::new();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let provider = Provider::fixture(move |prompt: &str, schema: &Value| {
        let (title, body) = (schema["title"].as_str().unwrap().to_string(), fixture_body(prompt));
        let answer = script(&title, &body, semantic_response(prompt, schema).unwrap());
        seen.lock().unwrap().push((title, body));
        answer
    });
    let pipeline = Pipeline::new(provider.clone(), provider.profile(None).unwrap(), None, None, None, None, &folder.0);
    let writer = writing::Writer::new(&source, &knowledge, "research");
    let outcome = write(&pipeline, &writer, [4_500; 2], 0, &folder.0).await.unwrap();
    let record = writer.record(&outcome.texts, &outcome.left_out);
    let asked = asked.lock().unwrap().clone();
    (outcome, record, asked)
}

fn card_line(field: &str, text: &str, evidence: Value) -> Value {
    json!({"field": field, "text": text, "evidence": evidence})
}

fn line_of<'v>(record: &'v Value, field: &str) -> &'v Value {
    list(record, "card").iter().find(|line| line["field"] == field).unwrap()
}

const EARLY: &str = "Lát sấy ở 45 °C giữ 91.4% màu";
const WHOLE: &str = "Lát sấy ở 45 °C giữ 91.4% màu, và sấy mất 18.5 giờ";

/// The line `found` of the first request, and the longer one of the request with the table and its text.
fn found_by_parts(title: &str, body: &Value, mut answer: Value, later: &str) -> Value {
    if title != "DigestDraft" {
        return answer;
    }
    let early = json!({"snippet_ids": ["s000005"], "quote": "Slices dried at 45 °C kept 91.4%"});
    let late = json!({"snippet_ids": ["s000016"], "quote": "Drying at 45 °C took 18.5 h"});
    let has = |id: &str| list(body, "original_passages").iter().any(|passage| passage["id"] == id);
    if body.get("sent_back").is_some() {
        return repaired(body, |_, _| {});
    }
    answer["card"] = json!([]);
    if has("s000016") {
        answer["card"] = json!([card_line("found", later, json!([early, late]))]);
    } else if has("s000005") {
        answer["card"] = json!([card_line("found", EARLY, json!([early]))]);
    }
    answer
}

/// F12 of the live run: the card tells what the whole document found, not what its first pages found.
#[tokio::test(flavor = "multi_thread")]
async fn the_card_of_a_long_document_rests_on_all_of_its_requests() {
    let (outcome, record, asked) = in_small_requests(|title, body, answer| found_by_parts(title, body, answer, WHOLE)).await;
    let writes: Vec<&Value> = asked.iter().filter(|(title, body)| title == "DigestDraft" && body.get("sent_back").is_none()).map(|(_, body)| body).collect();
    assert!(writes.len() > 1, "{}", writes.len());
    assert!(writes[0].get("card_so_far").is_none());
    // A later request has the line so far, its evidence, and the passages of this evidence.
    let later = writes.iter().find(|body| body["card_so_far"][0]["field"] == "found").expect("no request has the line so far");
    assert_eq!((&later["card_so_far"][0]["text"], &later["card_so_far"][0]["evidence"][0]["snippet_ids"]), (&json!(EARLY), &json!(["s000005"])));
    assert!(list(later, "original_passages").iter().any(|passage| passage["id"] == "s000005"));
    let found = line_of(&record, "found");
    assert_eq!((&found["state"], &found["text"]), (&json!("stated"), &json!(WHOLE)));
    assert_eq!(list(found, "evidence").len(), 2);
    assert_eq!(outcome.replaced["card:found"], [EARLY]);
}

/// A later line that fails the checks twice does not take away the earlier one, which passed.
#[tokio::test(flavor = "multi_thread")]
async fn a_later_card_line_that_fails_leaves_the_earlier_one() {
    let (outcome, record, asked) = in_small_requests(|title, body, answer| found_by_parts(title, body, answer, "Lát sấy ở 45 °C giữ 91.4% màu, và sấy mất 19 giờ")).await;
    let sent_back = asked.iter().flat_map(|(_, body)| list(body, "sent_back")).find(|entry| entry["id"] == "card:found").unwrap();
    assert_eq!(sent_back["earlier"]["text"], EARLY, "the writer sees the line that stays");
    let found = line_of(&record, "found");
    assert_eq!((&found["state"], &found["text"]), (&json!("stated"), &json!(EARLY)));
    assert!(!outcome.left_out.contains("card:found") && !outcome.dropped.contains_key("card:found"));
    assert!(outcome.kept["card:found"][0].contains("19 giờ"), "{:?}", outcome.kept);
}

/// A line that comes back the same is not read again, so it cannot be lost.
#[tokio::test(flavor = "multi_thread")]
async fn an_unchanged_card_line_is_not_reviewed_again() {
    let (_, record, asked) = in_small_requests(|title, body, answer| found_by_parts(title, body, answer, EARLY)).await;
    assert_eq!(line_of(&record, "found")["text"], EARLY);
    let reviewed = asked.iter().filter(|(title, _)| title == "DigestReview").flat_map(|(_, body)| list(body, "items")).filter(|item| item["item_id"] == "card:found").count();
    assert_eq!(reviewed, 1);
}

/// F20: a Vietnamese page of a document tells in Vietnamese that a chart was left out. Other sources keep the English line
/// (`list_style_ideas_get_their_charts_and_a_dropped_chart_is_recorded`).
#[tokio::test(flavor = "multi_thread")]
async fn a_document_says_in_its_output_language_that_a_chart_was_left_out() {
    let (source, _, _) = piece();
    for (language, line) in [("vi", "1 biểu đồ đã bị bỏ vì app chưa đối chiếu được số và đơn vị của nó với tài liệu."), ("en", "1 chart was left out because its numbers could not be matched to the source.")] {
        let folder = Folder::new();
        let (made, _) = run_in(&folder, &source, json!({"language": language}), |title, body, answer| {
            if title != "FigureSet" {
                return answer;
            }
            let idea = &body["units"][0]["id"];
            let values: Vec<Value> = [901.0, 902.0, 903.0].iter().map(|value| json!({"value": value, "origin": "source", "unit_ids": [idea]})).collect();
            json!({"figures": [{"id": "made-up", "type": "chart", "title": "Numbers", "reader_question": "Which one is largest?", "unit_ids": [idea],
                "chart": {"form": "ranked_bar", "axis": "names", "finding": "C is largest.", "unit": "kg", "categories": ["A", "B", "C"], "series": [{"label": "Value", "values": values}]}}]})
        }).await;
        made.unwrap();
        let knowledge = folder.read("knowledge.json");
        let limits = list(&knowledge, "limitations");
        assert_eq!(limits.iter().filter(|shown| shown.as_str().unwrap() == line).count(), 1, "{limits:?}");
        assert_eq!(limits.iter().filter(|shown| { let shown = shown.as_str().unwrap(); shown.contains("chart") || shown.contains("biểu đồ") }).count(), 1, "{limits:?}");
    }
}

/// AC-P18: the digest fails and the piece is there, with all that it had without a digest, and the reason in a word.
#[tokio::test(flavor = "multi_thread")]
async fn a_digest_that_fails_leaves_the_piece_and_says_why() {
    let (source, _, _) = piece();
    let whole = Folder::new();
    run_in(&whole, &source, english(), |_, _, answer| answer).await.0.unwrap();
    let without = |folder: &Folder| {
        let mut knowledge = folder.read("knowledge.json");
        let digest = knowledge.as_object_mut().unwrap().shift_remove(FIELD).unwrap();
        (knowledge, digest)
    };
    let cases: [(&str, &str, Value, &str); 4] = [
        ("DigestDraft", "provider", json!({"fixture_error": "quota_exceeded"}), "quota_exceeded"),
        ("DigestReview", "provider", json!({"fixture_error": "provider_failed"}), "provider_failed"),
        ("DigestDraft", "checks", json!({"stops": "none"}), "invalid_answer"),
        ("DigestDraft", "checks", json!({"stops": [], "claims": [], "terms": [], "card": []}), "no_text_passed"),
    ];
    for (request, reason, wrong, detail) in cases {
        let folder = Folder::new();
        let (made, _) = run_in(&folder, &source, english(), move |title, _, answer| if title == request { wrong.clone() } else { answer }).await;
        assert!(made.unwrap().page_path.exists(), "{detail}");
        let (knowledge, digest) = without(&folder);
        assert_eq!(knowledge, without(&whole).0, "{detail}");
        assert_eq!(digest["failed"], json!({"reason": reason}), "{detail}");
        assert!(list(&digest, "stops").iter().all(|stop| text(stop, "answer").is_empty() && !list(stop, "idea_ids").is_empty()));
        assert_eq!(folder.read("generation.json")["document_checks"]["digest"]["detail"], detail);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_digest_cancels_the_run() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (made, _) = run_in(&folder, &source, english(), |title, _, answer| if title == "DigestDraft" { json!({"fixture_error": "cancelled"}) } else { answer }).await;
    assert!(matches!(made, Err(PipelineFailure::Provider(error)) if error.code == "cancelled"));
    assert!(!folder.0.join("knowledge.json").exists());
}

/// A run that stopped goes on from its saved answers, and another document type asks for the digest again and for nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn saved_answers_are_used_again_and_another_type_asks_only_for_the_digest() {
    let (source, _, _) = piece();
    let folder = Folder::new();
    let (failed, _) = run_in(&folder, &source, english(), |title, _, answer| if title == "DigestReview" { json!({"fixture_error": "cancelled"}) } else { answer }).await;
    assert!(failed.is_err());
    let (made, asked) = run_in(&folder, &source, english(), |_, _, answer| answer).await;
    made.unwrap();
    assert_eq!(titles(&asked), ["DigestReview"], "the written draft was kept");
    let saved = std::fs::read(folder.0.join("knowledge.json")).unwrap();
    let (made, asked) = run_in(&folder, &source, english(), |_, _, answer| answer).await;
    made.unwrap();
    assert!(asked.is_empty() && std::fs::read(folder.0.join("knowledge.json")).unwrap() == saved);
    let (made, asked) = run_in(&folder, &source, json!({"language": "en", "document_type": "other"}), |_, _, answer| answer).await;
    made.unwrap();
    assert_eq!(asked.iter().map(|(title, _)| title.as_str()).collect::<Vec<_>>(), ["DigestDraft", "DigestReview"]);
    let digest = &folder.read("knowledge.json")[FIELD];
    assert_eq!((&digest["profile"], &digest["card"], &digest["claims"]), (&json!("other"), &Value::Null, &json!({})));
}

/// A document without headings gets no request, and a source that is no document gets no field either.
#[tokio::test(flavor = "multi_thread")]
async fn no_other_source_asks_for_a_digest() {
    let (mut source, _, _) = piece();
    source["metadata"]["document_sections"]["sections"] = json!([]);
    for stop in source["metadata"]["document_sections"]["stops"].as_array_mut().unwrap() {
        stop["sections"] = json!([]);
    }
    let folder = Folder::new();
    let (made, asked) = run_in(&folder, &source, english(), |_, _, answer| answer).await;
    made.unwrap();
    assert!(titles(&asked).is_empty());
    let digest = &folder.read("knowledge.json")[FIELD];
    assert_eq!((&digest["profile"], &digest["failed"]), (&json!("none"), &Value::Null));
    source["metadata"].as_object_mut().unwrap().shift_remove("document_sections");
    let folder = Folder::new();
    let one_idea = |title: &str, body: &Value, answer: Value| if title == "Extraction" { an_idea_for_each(&list(body, "snippets")[..1], list(body, "snippets")) } else { answer };
    let (made, asked) = run_in(&folder, &source, english(), one_idea).await;
    made.unwrap();
    assert!(titles(&asked).is_empty());
    assert!(folder.read("knowledge.json").get(FIELD).is_none() && folder.read("generation.json").get("document_checks").is_none());
}
