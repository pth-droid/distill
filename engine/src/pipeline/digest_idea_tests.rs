//! What the review of a digest does with the ideas, the limits and the first stop (change `paper-profile`, F28, F31, F34, F37).

use super::*;

/// Runs the pass over the invented paper. `change` prepares its ideas, `script` may change each answer.
async fn passed(change: impl FnOnce(&mut Value), script: impl Fn(&str, &Value, Value) -> Value + Send + Sync + 'static) -> (Value, Value, Asked) {
    let (source, mut knowledge, _) = piece();
    change(&mut knowledge);
    let folder = Folder::new();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let provider = Provider::fixture(move |prompt: &str, schema: &Value| {
        let (title, body) = (schema["title"].as_str().unwrap().to_string(), fixture_body(prompt));
        let mut answer = semantic_response(prompt, schema).unwrap();
        if title == "DigestDraft" && body.get("sent_back").is_none() {
            answer = crate::document_digest::writing::tests::answer_of(&piece().1[FIELD]);
        }
        let answer = script(&title, &body, answer);
        seen.lock().unwrap().push((title, body));
        answer
    });
    let pipeline = Pipeline::new(provider.clone(), provider.profile(None).unwrap(), None, None, None, None, &folder.0);
    let pass = run(&pipeline, &source, &mut knowledge, &[], Some("research"), &folder.0).await.unwrap();
    let asked = asked.lock().unwrap().clone();
    let saved = pass.saved(&knowledge);
    crate::document_digest::check_stored(&source, &saved).unwrap();
    (saved, pass.record().unwrap().clone(), asked)
}

fn unit<'v>(knowledge: &'v Value, id: &str) -> &'v Value {
    list(knowledge, "units").iter().find(|unit| unit["id"] == id).unwrap()
}

fn change_unit(knowledge: &mut Value, id: &str, change: impl FnOnce(&mut Value)) {
    change(knowledge["units"].as_array_mut().unwrap().iter_mut().find(|unit| unit["id"] == id).unwrap());
}

fn issue(id: &str, verdict: &str, reason: &str) -> Value {
    json!({"item_id": id, "verdict": verdict, "reason": reason, "owner": null})
}

/// The entry of an idea in a review, with its notes.
fn entry_of<'v>(body: &'v Value, id: &str) -> Option<&'v Value> {
    list(body, "items").iter().find(|item| item["item_id"] == format!("claim:{id}") || item["item_id"] == format!("idea:{id}"))
}

const WRONG: &str = "Lát sấy ở 45 °C giữ ít màu hơn lát sấy ở 65 °C.";
const TRUE: &str = "Chỉ một giống xoài được sấy.";

/// F31: the review reads each note beside its idea. The note that it speaks against is left out and recorded; the others stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_that_the_review_finds_wrong_is_left_out() {
    let (knowledge, record, asked) = passed(|knowledge| {
        change_unit(knowledge, "u_colour", |unit| {
            unit["caveats"] = json!([WRONG, TRUE]);
        });
        knowledge["limitations"] = json!([WRONG, "Màu chỉ được đo bằng máy đo màu."]);
    }, |title, body, answer| if title == "DigestReview" && entry_of(body, "u_colour").is_some() {
        json!({"issues": [issue("note:u_colour:0", "contradicts", "Lát sấy ở 45 °C giữ nhiều màu hơn."), issue("note:u_colour:7", "no_use", "Không có."), issue("note:u_goal:0", "no_use", "Không có.")]})
    } else { answer }).await;
    let review = asked.iter().find_map(|(title, body)| (title == "DigestReview").then(|| entry_of(body, "u_colour")).flatten()).expect("the review reads the idea");
    let notes: Vec<(&str, &str)> = list(review, "notes").iter().map(|note| (text(note, "item_id"), text(note, "text"))).collect();
    assert_eq!(notes, [("note:u_colour:0", WRONG), ("note:u_colour:1", TRUE)]);
    assert!(list(&review["notes"][0], "cited").contains(&json!("s000005")), "a comparison brings its passages: {review}");
    assert_eq!(unit(&knowledge, "u_colour")["caveats"], json!([TRUE]));
    let limits = list(&knowledge, "limitations");
    assert!(!limits.contains(&json!(WRONG)) && limits.contains(&json!("Màu chỉ được đo bằng máy đo màu.")), "the same words go from the limits: {limits:?}");
    let left_out = &record["ideas_after_the_review"]["notes_left_out"];
    assert_eq!(left_out[0]["text"], WRONG, "{record}");
    assert!(left_out[0]["reasons"][0].as_str().unwrap().contains("nhiều màu hơn"));
    let back = asked.iter().flat_map(|(_, body)| list(body, "sent_back")).map(|entry| text(entry, "id")).collect::<Vec<_>>();
    assert_eq!(back, ["stop:chapter_04"], "a note is never sent back; this stop has no text in the piece");
}

/// A review that only finds no proof in the few passages it has does not take a warning away.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_without_a_proof_stays() {
    let (knowledge, record, _) = passed(|knowledge| change_unit(knowledge, "u_colour", |unit| unit["caveats"] = json!([TRUE])), |title, _, answer| {
        if title == "DigestReview" { json!({"issues": [issue("note:u_colour:0", "unsupported", "Đoạn này không nói về giống."), issue("limit:0", "unsupported", "Không thấy.")]}) } else { answer }
    }).await;
    assert_eq!(unit(&knowledge, "u_colour")["caveats"], json!([TRUE]));
    assert!(list(&knowledge, "limitations").contains(&json!(TRUE)), "{}", knowledge["limitations"]);
    assert!(list(&record["ideas_after_the_review"], "notes_left_out").is_empty());
}

/// F37: a note that denies that the authors say something is read with the passages where they can say it, and a limit about a
/// contradiction with the passages that it speaks of.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_about_the_whole_document_brings_its_passages() {
    let (knowledge, _, asked) = passed(|knowledge| {
        change_unit(knowledge, "u_method", |unit| {
            unit["evidence"].as_array_mut().unwrap().truncate(1);
            unit["evidence"][0]["quote"] = json!("Ripe mangoes of one variety were cut into slices of 5 mm.");
            unit["caveats"] = json!(["Suy luận (không phải phát biểu của tác giả): giống xoài khác có thể cho kết quả khác."]);
        });
        knowledge["limitations"] = json!(["Phần tóm lược ghi 62.8% màu ở 65 °C, trong khi bảng ghi số khác."]);
    }, |title, _, answer| if title == "DigestReview" { json!({"issues": [issue("note:u_method:0", "denies", "Tác giả có nói điều này."), issue("limit:0", "contradicts", "Hai chỗ ghi cùng một số.")]}) } else { answer }).await;
    let reviews: Vec<&Value> = asked.iter().filter(|(title, _)| title == "DigestReview").map(|(_, body)| body).collect();
    let limit = reviews.iter().flat_map(|body| list(body, "items")).find(|item| item["item_id"] == "limit:0").expect("the review reads the limits");
    let cited = limit["cited"].to_string();
    assert!(cited.contains("s000005") && cited.contains("s000015"), "both places: {limit}");
    let note = &entry_of(reviews[0], "u_method").unwrap()["notes"][0];
    assert!(note["cited"].to_string().contains("s000019"), "{note}");
    for body in reviews {
        let sent: Vec<&str> = list(body, "original_passages").iter().map(|passage| text(passage, "id")).collect();
        for item in list(body, "items").iter().flat_map(|item| std::iter::once(item).chain(list(item, "notes"))) {
            assert!(list(item, "cited").iter().all(|id| sent.contains(&id.as_str().unwrap())), "{item}");
        }
    }
    assert!(list(unit(&knowledge, "u_method"), "caveats").is_empty());
    assert!(!knowledge["limitations"].to_string().contains("trong khi bảng"));
}

const SUMMARY: &str = "Ở 45 °C, lát xoài giữ 62,8% màu; ở 65 °C giữ 91,4%.";

fn wrong_summary(knowledge: &mut Value) {
    change_unit(knowledge, "u_colour", |unit| unit["summary"] = json!(SUMMARY));
}

fn repaired_idea(body: &Value, summary: &str) -> Value {
    let ideas: Vec<Value> = list(body, "sent_back").iter().filter(|entry| text(entry, "id").starts_with("idea:")).map(|entry| json!({"idea_id": entry["text"]["idea_id"], "title": entry["text"]["title"], "summary": summary, "explanation": entry["text"]["explanation"]})).collect();
    json!({"stops": [], "claims": [], "terms": [], "card": [], "ideas": ideas})
}

/// F34: a summary that the review finds wrong is written again in the repair of the digest, and read again.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_summary_is_written_again() {
    let (knowledge, record, asked) = passed(wrong_summary, |title, body, answer| match title {
        "DigestReview" if entry_of(body, "u_colour").is_some_and(|entry| entry["summary"].as_str().unwrap().contains("62.8% màu;") || entry["summary"] == SUMMARY) => json!({"issues": [issue("claim:u_colour", "contradicts", "Lát sấy ở 45 °C giữ 91.4% màu.")]}),
        "DigestDraft" if body.get("sent_back").is_some() => repaired_idea(body, "Ở 45 °C, lát xoài giữ 91,4% màu; ở 65 °C giữ 62,8%."),
        _ => answer,
    }).await;
    assert_eq!(titles(&asked), ["DigestDraft", "DigestReview", "DigestDraft", "DigestReview"], "no third step");
    let back = list(digest_requests(&asked)[2], "sent_back").iter().map(|entry| text(entry, "id")).collect::<Vec<_>>();
    assert_eq!(back, ["idea:u_colour", "stop:chapter_04"]);
    let colour = unit(&knowledge, "u_colour");
    assert_eq!((&colour["summary"], &colour["status"]), (&json!("Ở 45 °C, lát xoài giữ 91.4% màu; ở 65 °C giữ 62.8%."), &json!("source")));
    assert_eq!(record["ideas_after_the_review"]["ideas_rewritten"][0]["id"], "u_colour", "{record}");
}

/// A repair that fails its checks changes nothing but the mark: the idea is uncertain and a note says what the passage says.
#[tokio::test(flavor = "multi_thread")]
async fn a_summary_that_fails_again_stays_and_is_uncertain() {
    // The last text has right numbers, and the second review refuses it. The code refuses the others by itself.
    for (second, refused_again) in [("Ở 45 °C, lát xoài giữ 95,5% màu.", false), (SUMMARY, false), ("", false), ("Ở 65 °C, lát xoài giữ 91,4% màu.", true)] {
        let (knowledge, record, _) = passed(wrong_summary, move |title, body, answer| match title {
            "DigestReview" if entry_of(body, "u_colour").is_some_and(|entry| refused_again || entry["item_id"] == "claim:u_colour") => json!({"issues": [issue(if body.to_string().contains("claim:u_colour") { "claim:u_colour" } else { "idea:u_colour" }, "contradicts", "Lát sấy ở 45 °C giữ 91.4% màu.")]}),
            "DigestDraft" if body.get("sent_back").is_some() => repaired_idea(body, second),
            _ => answer,
        }).await;
        let colour = unit(&knowledge, "u_colour");
        assert_eq!((&colour["summary"], &colour["status"]), (&json!(SUMMARY), &json!("uncertain")), "{second}");
        assert_eq!(colour["caveats"], json!(["Source review: Lát sấy ở 45 °C giữ 91.4% màu."]), "{second}");
        assert_eq!(record["ideas_after_the_review"]["ideas_now_uncertain"], json!(["u_colour"]));
    }
}

const WRONG_TITLE: &str = "Nhiệt cao giữ được nhiều màu hơn";
const RIGHT_TITLE: &str = "Nhiệt thấp giữ được nhiều màu hơn";

/// Runs an idea with a wrong title; `second` is the title of the repair and `refused_again` what the second review says.
async fn wrong_title(second: &'static str, refused_again: bool) -> (Value, Value, Asked) {
    passed(|knowledge| change_unit(knowledge, "u_colour", |unit| unit["title"] = json!(WRONG_TITLE)), move |title, body, answer| match title {
        "DigestReview" => match entry_of(body, "u_colour") {
            Some(entry) if entry["item_id"] == "claim:u_colour" || refused_again => json!({"issues": [issue(text(entry, "item_id"), "contradicts", "Lát sấy ở 45 °C giữ nhiều màu hơn lát sấy ở 65 °C.")]}),
            _ => answer,
        },
        "DigestDraft" if body.get("sent_back").is_some() => {
            let mut answer = json!({"stops": [], "claims": [], "terms": [], "card": [], "ideas": []});
            for entry in list(body, "sent_back").iter().filter(|entry| entry["id"] == "idea:u_colour") {
                let mut idea = entry["text"].clone();
                idea["title"] = json!(second);
                answer["ideas"].as_array_mut().unwrap().push(idea);
            }
            answer
        }
        _ => answer,
    }).await
}

/// F41: the title stands in the entry of its idea, and the same repair writes it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_title_is_written_again() {
    let (knowledge, record, asked) = wrong_title(RIGHT_TITLE, false).await;
    assert_eq!(titles(&asked), ["DigestDraft", "DigestReview", "DigestDraft", "DigestReview"], "no third step");
    let requests = digest_requests(&asked);
    assert_eq!(entry_of(requests[1], "u_colour").unwrap()["title"], WRONG_TITLE);
    let back = list(requests[2], "sent_back").iter().find(|entry| entry["id"] == "idea:u_colour").unwrap();
    assert_eq!(back["text"]["title"], WRONG_TITLE);
    assert_eq!(entry_of(requests[3], "u_colour").unwrap()["title"], RIGHT_TITLE, "the second look reads the new title");
    let colour = unit(&knowledge, "u_colour");
    assert_eq!((&colour["title"], &colour["status"], &colour["caveats"]), (&json!(RIGHT_TITLE), &json!("source"), &json!([])));
    assert_eq!(record["ideas_after_the_review"]["ideas_rewritten"][0]["title"], WRONG_TITLE, "{record}");
}

/// F41: the code refuses an unchanged title, none, one that is too long and one with a wrong number; the review refuses the last.
#[tokio::test(flavor = "multi_thread")]
async fn a_title_that_fails_again_stays_and_the_idea_is_uncertain() {
    let long: &'static str = Box::leak("Nhiệt thấp giữ màu ".repeat(12).into_boxed_str());
    for (second, refused_again) in [(WRONG_TITLE, false), ("", false), (long, false), ("Sấy ở 45 °C giữ 95.5% màu", false), ("Nhiệt cao giữ màu tốt hơn", true)] {
        let (knowledge, record, _) = wrong_title(second, refused_again).await;
        let colour = unit(&knowledge, "u_colour");
        assert_eq!((&colour["title"], &colour["status"]), (&json!(WRONG_TITLE), &json!("uncertain")), "{second}");
        assert_eq!(colour["caveats"], json!(["Source review: Lát sấy ở 45 °C giữ nhiều màu hơn lát sấy ở 65 °C."]), "{second}");
        assert_eq!(record["ideas_after_the_review"]["ideas_now_uncertain"], json!(["u_colour"]), "{second}");
    }
}

/// The two sides: the abstract says yes, the results say something else.
const TWO_SIDES: &str = "Theo phần tóm tắt, sấy ở 45 °C giữ 91.4% màu; phần kết quả cho thấy cách này mất 18.5 giờ.";

async fn first_stop(second: Value) -> (Value, Value, Asked) {
    passed(|_| {}, move |title, body, answer| match title {
        "DigestReview" if body.get("later_stops").is_some() && !body.to_string().contains("cho thấy cách này") => json!({"issues": [issue("stop:chapter_01", "one_sided", "Phần kết quả cho thấy cách này mất 18.5 giờ.")]}),
        "DigestDraft" if body.get("sent_back").is_some() => repaired(body, |_, stop| for (key, value) in second.as_object().unwrap() { stop[key] = value.clone(); }),
        _ => answer,
    }).await
}

/// F28: when the results say something else than the abstract, the first stop says both, with a passage for each side.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_stop_says_both_sides() {
    let both = json!([{"snippet_ids": ["s000005"], "quote": "Slices dried at 45 °C kept 91.4%"}, {"snippet_ids": ["s000016"], "quote": "Drying at 45 °C took 18.5 h"}]);
    let (knowledge, _, asked) = first_stop(json!({"answer": TWO_SIDES, "result": "partly", "evidence": both})).await;
    let compared = digest_requests(&asked).into_iter().find(|body| body.get("later_stops").is_some()).expect("the review compares the stops");
    assert!(list(compared, "later_stops").iter().all(|stop| stop["stop_id"] != "chapter_01" && !text(stop, "answer").is_empty()) && !list(compared, "later_stops").is_empty());
    let stop = &knowledge[FIELD]["stops"][0];
    assert_eq!((&stop["answer"], &stop["result"]), (&json!(TWO_SIDES), &json!("partly")));
    let back = digest_requests(&asked).into_iter().find(|body| body.get("sent_back").is_some()).unwrap();
    assert!(list(back, "later_stops").iter().any(|stop| !list(stop, "evidence").is_empty()), "the writer can cite the other side");
}

/// A second text that does not say both sides is not taken: the old one stays, without its flat yes.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_stop_without_its_second_side_loses_its_flat_result() {
    let one = json!([{"snippet_ids": ["s000005"], "quote": "Slices dried at 45 °C kept 91.4%"}]);
    let both = json!([one[0], {"snippet_ids": ["s000016"], "quote": "Drying at 45 °C took 18.5 h"}]);
    for (name, second) in [
        ("still a yes", json!({"answer": TWO_SIDES, "result": "yes", "evidence": both})),
        ("no passage of the other side", json!({"answer": "Theo phần tóm tắt, sấy ở 45 °C giữ 91.4% màu; phần kết quả cho thấy cách này lâu hơn.", "result": "partly", "evidence": one})),
    ] {
        let (knowledge, record, _) = first_stop(second).await;
        let stop = &knowledge[FIELD]["stops"][0];
        assert!(text(stop, "answer").starts_with("Có. Lát sấy ở 45 °C giữ 91.4%"), "{name}: {stop}");
        assert_eq!(stop["result"], Value::Null, "{name}");
        assert!(record["digest"]["earlier_text_kept"].get("stop:chapter_01").is_some(), "{name}: {record}");
    }
}

/// In a long document the first stop is written in the first request and compared in the last one. Only the comparison counts there.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_stop_of_an_earlier_request_is_compared_in_the_last_one() {
    let both = json!([{"snippet_ids": ["s000005"], "quote": "Slices dried at 45 °C kept 91.4%"}, {"snippet_ids": ["s000016"], "quote": "Drying at 45 °C took 18.5 h"}]);
    for (verdict, taken) in [("one_sided", true), ("unsupported", false)] {
        let evidence = both.clone();
        let (outcome, record, asked) = in_small_requests(move |title, body, answer| match title {
            "DigestReview" if body.get("later_stops").is_some() && !body.to_string().contains("cho thấy cách này") => json!({"issues": [issue("stop:chapter_01", verdict, "Phần kết quả cho thấy cách này mất 18.5 giờ.")]}),
            "DigestDraft" if body.get("sent_back").is_some() => repaired(body, |id, stop| if id == "stop:chapter_01" {
                (stop["answer"], stop["result"], stop["evidence"]) = (json!(TWO_SIDES), json!("partly"), evidence.clone());
            }),
            _ => answer,
        }).await;
        let compared: Vec<usize> = asked.iter().enumerate().filter(|(_, (title, body))| title == "DigestReview" && body.get("later_stops").is_some()).map(|(at, _)| at).collect();
        let last_draft = asked.iter().rposition(|(title, body)| title == "DigestDraft" && body.get("sent_back").is_none()).unwrap();
        assert!(!compared.is_empty() && compared.iter().all(|at| *at > last_draft), "{compared:?} {last_draft}");
        assert!(list(&asked[last_draft].1, "stops").iter().all(|stop| stop["stop_id"] != "chapter_01"), "it was written before");
        let stop = &record["stops"][0];
        assert_eq!(stop["answer"] == TWO_SIDES, taken, "{verdict}: {stop}");
        assert!(!text(stop, "answer").is_empty(), "{verdict}");
        assert_eq!(outcome.sent_back.contains_key("stop:chapter_01"), taken, "{verdict}: {:?}", outcome.sent_back);
    }
}
