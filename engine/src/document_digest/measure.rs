//! The checks on saved pieces, for a person who reads each alarm. Run by hand:
//! `DISTILL_MEASURE=<folder of a piece>;<another> cargo test --features test-fixtures --bins measure -- --ignored --nocapture`.

use serde_json::Value;

use super::numbers::{Passages, Whole};
use super::{list, text};

fn read(folder: &str, name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(std::path::Path::new(folder).join(name)).unwrap()).unwrap()
}

#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_the_numbers() {
    for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
        let (source, knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let read = crate::sections::read_by_ai(&source);
        let words = |ids: &dyn Fn(&str) -> bool| read.iter().filter(|snippet| ids(text(snippet, "id"))).map(|snippet| text(snippet, "text")).collect::<Vec<_>>().join("\n");
        let (language, output) = (text(&source, "language"), text(&knowledge, "language"));
        let whole = Whole::new(&words(&|_| true), language);
        let everywhere = Passages::new(&words(&|_| true), &whole, language);
        let conclusion = serde_json::json!({"id": "conclusion", "summary": knowledge["main_conclusion"], "evidence": knowledge["main_conclusion_evidence"]});
        let (mut texts, mut numbers) = (0, 0);
        for (kind, items) in [("idea", list(&knowledge, "units")), ("connection", list(&knowledge, "relationships")), ("conclusion", std::slice::from_ref(&conclusion))] {
            for item in items {
                let cited: Vec<&str> = list(item, "evidence").iter().flat_map(|entry| list(entry, "snippet_ids")).filter_map(Value::as_str).collect();
                let passages = Passages::new(&words(&|id| cited.contains(&id)), &whole, language);
                for field in ["title", "label", "summary", "explanation"] {
                    let written = text(item, field);
                    texts += usize::from(!written.is_empty());
                    numbers += Whole::new(written, output).count();
                    for alarm in everywhere.alarms(written, output) {
                        println!("NOWHERE {kind} {} {field} | {:?} | {} || {}", text(item, "id"), alarm.fault, alarm.printed, sentence(written, &alarm.printed));
                    }
                    for alarm in passages.alarms(written, output) {
                        println!("ALARM {kind} {} {field} | {:?} | {} || {}", text(item, "id"), alarm.fault, alarm.printed, sentence(written, &alarm.printed));
                    }
                }
            }
        }
        println!("TOTAL {folder}: {texts} texts, {numbers} numbers");
    }
}

#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_the_denials() {
    for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
        let (source, knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let document = super::absence::Document::new(&source, &knowledge);
        let mut texts: Vec<(String, String)> = Vec::new();
        for item in list(&knowledge, "units").iter().chain(list(&knowledge, "relationships")) {
            for field in ["title", "label", "summary", "explanation"] {
                texts.extend(super::absence::sentences(text(item, field)).into_iter().map(|sentence| (format!("{} {field}", text(item, "id")), sentence.to_string())));
            }
            texts.extend(list(item, "caveats").iter().filter_map(Value::as_str).flat_map(super::absence::sentences).map(|note| (format!("{} caveat", text(item, "id")), note.to_string())));
        }
        texts.extend(list(&knowledge, "main_conclusion_caveats").iter().filter_map(Value::as_str).map(|note| ("conclusion caveat".into(), note.to_string())));
        texts.extend(list(&knowledge, "limitations").iter().filter_map(Value::as_str).flat_map(super::absence::sentences).map(|note| ("limit".into(), note.to_string())));
        for (place, sentence) in &texts {
            if let Some(refusal) = document.refusal(sentence) {
                println!("REFUSED {place} | {refusal:?} || {}", sentence.trim());
            }
        }
        println!("TOTAL {folder}: {} sentences", texts.len());
    }
}

#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_what_the_reader_sees() {
    for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
        let (source, mut knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let document = super::absence::Document::new(&source, &knowledge);
        let before = knowledge.clone();
        let ideas = super::limits::clean_ideas(&document, &mut knowledge);
        let own = vec![crate::document_words::checked_against(true).to_string()];
        let limits = super::limits::choose(&document, &mut knowledge, &own);
        println!("FOLDER {folder} profile {}", super::profile::of(&source, None));
        for (kind, items) in [("units", &ideas), ("limits", &limits)] {
            println!("RECORD {kind} {}", serde_json::to_string_pretty(items).unwrap());
        }
        for line in list(&knowledge, "limitations") {
            println!("SHOWN {}", line.as_str().unwrap());
        }
        for (old, new) in ["units", "relationships"].iter().flat_map(|name| list(&before, name).iter().zip(list(&knowledge, name))) {
            for field in ["summary", "explanation"] {
                if old[field] != new[field] {
                    println!("CHANGED {} {field}\n   {}\n-> {}", text(old, "id"), text(old, field), text(new, field));
                }
            }
            for note in list(new, "caveats") {
                println!("CAVEAT {} | {}", text(new, "id"), note.as_str().unwrap());
            }
        }
    }
}

fn sentence<'a>(text: &'a str, printed: &str) -> &'a str {
    text.split_inclusive(['.', ';']).fold((0, ""), |(at, found), part| {
        let start = at + part.len();
        if found.is_empty() && text[at..].find(printed).is_some_and(|place| place < part.len()) { (start, part) } else { (start, found) }
    }).1.trim()
}

/// The size of the requests of a digest on a saved piece, with answers as long as the schema allows, and the ideas whose
/// sentences are only about other works.
#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_the_requests() {
    use super::writing::{self, Texts, Writer};
    for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
        let (source, knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        if !crate::sections::is_document(&source) {
            println!("SKIPPED {folder}: no sections");
            continue;
        }
        let writer = Writer::new(&source, &knowledge, "research");
        let schema = crate::pyjson::dumps_ascii(&writing::draft_schema()).chars().count();
        let fixed = schema + 3500 + crate::document_words::stage_instructions("digest", &crate::skills::instructions("digest")).chars().count();
        for maximum in [36_000usize, 60_000, 120_000] {
            let room = maximum - fixed - writing::WRITE.len();
            let groups = writing::groups(&source, &knowledge, writing::room_of_a_group(room));
            for (number, group) in groups.iter().enumerate() {
                let write = writer.write_body(group, &Texts::new(), room);
                let long = |most: usize| "ă".repeat(most);
                let mut answer = serde_json::json!({"stops": [], "claims": [], "terms": [], "card": []});
                for stop in list(&write, "stops") {
                    let evidence = serde_json::json!([{"snippet_ids": [stop["passages"][0]], "quote": long(300)}]);
                    answer["stops"].as_array_mut().unwrap().push(serde_json::json!({"stop_id": stop["stop_id"], "question": long(200), "answer": long(500), "result": null, "evidence": evidence, "idea_ids": []}));
                    for idea in list(stop, "ideas") {
                        answer["claims"].as_array_mut().unwrap().push(serde_json::json!({"idea_id": idea["id"], "owner": "this_study", "citations": []}));
                    }
                    for term in 0..5 {
                        answer["terms"].as_array_mut().unwrap().push(serde_json::json!({"term": format!("{} {term}", text(stop, "stop_id")), "meaning": long(240), "source": "document", "evidence": evidence}));
                    }
                }
                let texts = writer.texts(group, &answer);
                let every = texts.keys().map(|id| (id.clone(), vec!["a".repeat(150)])).collect();
                let size = |body: &Value| crate::pyjson::dumps(body).chars().count() + fixed;
                println!("REQUEST limit {maximum} group {} of {}: write {}, review {}, repair of every text {}", number + 1, groups.len(), size(&write), writer.review_bodies(group, &texts, None, room).iter().map(size).max().unwrap(), writer.repair_bodies(group, &texts, &Texts::new(), &every, room).iter().map(size).collect::<Vec<_>>().iter().map(usize::to_string).collect::<Vec<_>>().join(" + "));
            }
        }
        for unit in list(&knowledge, "units") {
            let claim = serde_json::json!({"idea_id": unit["id"], "owner": "this_study", "citations": []});
            for fault in writer.faults("claim:x", &claim) {
                println!("OWNER {} | {} | {fault}", text(unit, "id"), text(unit, "title"));
            }
        }
        println!("OWNERS of {} ideas", list(&knowledge, "units").len());
        for snippet in &crate::sections::read_by_ai(&source) {
            for sentence in super::owner::sentences_of(text(snippet, "text"), "", writer.raised()).iter().filter(|sentence| sentence.of_others || !sentence.marks.is_empty()) {
                println!("SENTENCE {} of_others {} reported {} {:?} | {}", text(snippet, "id"), sentence.of_others, sentence.reported, sentence.marks, sentence.text);
            }
        }
    }
}

/// The profile that the app finds for lists of headings, `[{"title", "level", "page", "aside"}]`, in the files of
/// `DISTILL_MEASURE_HEADINGS` (separated by ";"). The printed "Abstract:" and the DOI are not in such a list.
#[test]
#[ignore = "needs lists of headings on this machine"]
fn measure_the_profiles() {
    for path in std::env::var("DISTILL_MEASURE_HEADINGS").unwrap().split(';') {
        let headings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let headings = headings.as_array().unwrap();
        let mut signals = super::profile::signals(&serde_json::json!({"snippets": [], "metadata": {"document_sections": {"version": 1, "sections": headings, "stops": [], "aside": {}, "places": {}}}}));
        signals.pages = headings.iter().filter_map(|heading| heading["page"].as_u64()).max().unwrap_or(0);
        println!("PROFILE {path}: {} from {signals:?}", super::profile::from(&signals));
    }
}

/// A second pass over the record of a saved piece, what is uncertain without a reason, and the later requests of its digest
/// with the card so far, when its saved answers are there.
#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_a_second_pass() {
    use super::writing::{self, Texts, Writer};
    for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
        let (source, mut knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let document = super::absence::Document::new(&source, &knowledge);
        let own: Vec<String> = list(&knowledge, "limitations").last().and_then(Value::as_str).map(str::to_string).into_iter().collect();
        let bare = |knowledge: &Value| list(knowledge, "units").iter().chain(list(knowledge, "relationships")).filter(|item| item["status"] == "uncertain" && list(item, "caveats").is_empty()).count();
        let before = bare(&knowledge);
        let record = super::limits::clean_ideas(&document, &mut knowledge);
        super::limits::choose(&document, &mut knowledge, &own);
        let first = knowledge.clone();
        super::limits::clean_ideas(&document, &mut knowledge);
        super::limits::choose(&document, &mut knowledge, &own);
        println!("PASS {folder}: uncertain without a reason {before} before, {} after; reasons added {}; the next pass changes something: {}", bare(&knowledge), record["reasons_added"], first != knowledge);
        let answer = |name: &str| std::fs::read_to_string(std::path::Path::new(folder).join("checkpoints").join(name)).ok().map(|text| serde_json::from_str::<Value>(&text).unwrap()["data"]["answer"].clone());
        let Some(written) = answer("digest_r1_000_write.json") else { continue };
        let writer = Writer::new(&source, &knowledge, "research");
        let fixed = crate::pyjson::dumps_ascii(&writing::draft_schema()).chars().count() + 3500 + crate::document_words::stage_instructions("digest", &crate::skills::instructions("digest")).chars().count();
        let room = 60_000 - fixed - writing::WRITE.len();
        let groups = writing::groups(&source, &knowledge, writing::room_of_a_group(room));
        let mut so_far = Texts::new();
        for (number, group) in groups.iter().enumerate() {
            let body = writer.write_body(group, &so_far, room);
            let fields: Vec<&str> = list(&body, "card_so_far").iter().map(|line| text(line, "field")).collect();
            println!("REQUEST {} of {}: {} characters of {room}, card so far {fields:?}", number + 1, groups.len(), crate::pyjson::dumps(&body).chars().count());
            if number == 0 {
                so_far = writer.texts(group, &written);
            }
        }
        // The two lines `found` of the live run as one line: do the checks let it through?
        let Some(second) = answer("digest_r1_001_write.json") else { continue };
        let line = |answer: &Value| list(answer, "card").iter().find(|line| line["field"] == "found").cloned().unwrap();
        let (early, late) = (line(&written), line(&second));
        let evidence: Vec<Value> = list(&early, "evidence").iter().chain(list(&late, "evidence")).cloned().collect();
        let both = serde_json::json!({"field": "found", "text": format!("{}. {}", text(&late, "text"), text(&early, "text")), "evidence": evidence});
        println!("FOUND {} | faults {:?} | doubt {:?}", text(&both, "text"), writer.faults("card:found", &both), writer.doubt("card:found", &both));
    }
}

/// The texts of the saved digests as an answer of today: what the form of the numbers changes, and what is refused or asked again.
#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_the_digest_texts() {
    use super::writing::{self, groups, Writer};
    for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
        let (source, knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let saved = &knowledge[super::FIELD];
        let writer = Writer::new(&source, &knowledge, super::profile::of(&source, None));
        println!("FOLDER {folder} raised {}", writer.raised());
        let answer = writing::tests::answer_of(saved);
        let whole: Vec<writing::Part> = groups(&source, &knowledge, 10_000_000).into_iter().flatten().collect();
        let texts = writer.texts(&whole, &answer);
        println!("TERMS {} in the digest, in no text: {:?}", list(saved, "terms").len(), writer.unseen_terms(&texts, saved));
        for (id, item) in &texts {
            for field in ["question", "answer", "text", "meaning"] {
                let name = id.split_once(':').unwrap().1;
                let before = ["stops", "card"].iter().flat_map(|part| list(saved, part)).find(|old| old["chapter_id"] == name || old["field"] == name);
                if let Some(old) = before.filter(|old| old[field].is_string() && old[field] != item[field]) {
                    println!("CHANGED {id} {field}: {} -> {}", old[field], item[field]);
                }
            }
            for fault in writer.faults(id, item) {
                println!("FAULT {id}: {fault}");
            }
            if let Some(doubt) = writer.doubt(id, item) {
                println!("DOUBT {id}: {doubt} | {} {}", text(item, "answer"), text(item, "text"));
            }
        }
    }
}

/// The passages that come into the review for each note about the whole document.
#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_the_passages_of_a_note() {
    use super::ideas::{notes, quotes, Finder};
    for folder in std::env::var("DISTILL_MEASURE").unwrap().split(';') {
        let (source, mut knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let document = super::absence::Document::new(&source, &knowledge);
        super::limits::clean_ideas(&document, &mut knowledge);
        super::limits::choose(&document, &mut knowledge, &[]);
        let finder = Finder::new(&source, &knowledge);
        for unit in list(&knowledge, "units") {
            for (id, note) in notes(unit) {
                println!("NOTE {folder} {id} {:?} | {note}", finder.passages(note, &quotes(unit)));
            }
        }
        for line in list(&knowledge, "limitations").iter().filter_map(Value::as_str) {
            println!("LIMIT {folder} {:?} | {line}", finder.passages(line, ""));
        }
    }
}

/// How much the ideas, the limits and the comparison of the first stop add to the reviews of the saved answers (F31, F34).
#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_what_the_ideas_add_to_the_reviews() {
    use super::writing::{self, Texts, Writer};
    let jobs = std::env::var("DISTILL_MEASURE_JOBS").unwrap();
    for (folder, job) in std::env::var("DISTILL_MEASURE").unwrap().split(';').zip(jobs.split(';')) {
        let (source, mut knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let document = super::absence::Document::new(&source, &knowledge);
        super::limits::clean_ideas(&document, &mut knowledge);
        let own = super::limits::choose(&document, &mut knowledge, &[])["of_the_app"].as_u64().unwrap() as usize;
        for item in list(&knowledge, "units").iter().chain(list(&knowledge, "relationships")) {
            for part in crate::pyjson::dumps(&serde_json::json!([item["title"], item["label"], item["summary"], item["explanation"], item["caveats"]])).split(" to ").collect::<Vec<_>>().windows(2) {
                if part[0].ends_with(|character: char| character.is_ascii_digit() || character == '%') && part[1].starts_with(|character: char| character.is_ascii_digit()) {
                    println!("ENGLISH {folder} {} | {}", text(item, "id"), part[0].chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect::<String>());
                }
            }
        }
        let writer = Writer::new(&source, &knowledge, "research");
        let fixed = crate::pyjson::dumps_ascii(&writing::draft_schema()).chars().count() + 3500 + crate::document_words::stage_instructions("digest", &crate::skills::instructions("digest")).chars().count();
        let room = 60_000 - fixed - writing::REPAIR.len().max(writing::WRITE.len());
        let review_room = room + writing::WRITE.len() - writing::REVIEW.len() + crate::pyjson::dumps_ascii(&writing::draft_schema()).chars().count() - crate::pyjson::dumps_ascii(&writing::review_schema()).chars().count();
        let groups = writing::groups(&source, &knowledge, writing::room_of_a_group(room));
        let size = |body: &Value| crate::pyjson::dumps(body).chars().count();
        let mut so_far = Texts::new();
        for (number, group) in groups.iter().enumerate() {
            let path = std::path::Path::new(job).join(format!("checkpoints/digest_r3_{number:03}_write.json"));
            let Ok(saved) = std::fs::read_to_string(path) else { println!("NOTHING SAVED {folder} {number}"); continue };
            let answer = serde_json::from_str::<Value>(&saved).unwrap()["data"]["answer"].clone();
            let texts = writer.texts(group, &answer);
            super::writing::join(&mut so_far, texts.clone());
            let mut to_read = texts.clone();
            to_read.extend(writer.ideas_without_a_claim(group, &texts));
            let last = number + 1 == groups.len();
            if last {
                to_read.extend(writer.limits(own));
                if let Some(first) = writer.first_stop_to_compare(&so_far) {
                    to_read.entry(first.clone()).or_insert_with(|| so_far[&first].clone());
                }
            }
            let new = writer.review_bodies(group, &to_read, last.then_some(&so_far), review_room);
            // DISTILL_MEASURE_PAIRS: "idea+passage;…": is the passage in the request that reviews the idea?
            for pair in std::env::var("DISTILL_MEASURE_PAIRS").unwrap_or_default().split(';').filter_map(|pair| pair.split_once('+')) {
                for body in &new {
                    if list(body, "items").iter().any(|item| [format!("claim:{}", pair.0), format!("idea:{}", pair.0)].contains(&text(item, "item_id").to_string())) {
                        println!("PAIR {folder} {} with {}: {}", pair.0, pair.1, list(body, "original_passages").iter().any(|passage| passage["id"] == pair.1));
                    }
                }
            }
            // The same request without what is new in it.
            let mut old = writer.review_bodies(group, &texts, None, 1_000_000).remove(0);
            let own_passages: Vec<Value> = writer.write_body(group, &Texts::new(), room)["original_passages"].as_array().unwrap().iter().map(|passage| passage["id"].clone()).collect();
            let cited: Vec<Value> = texts.iter().filter(|(id, _)| !id.starts_with("claim:")).flat_map(|(_, item)| list(item, "evidence")).flat_map(|entry| list(entry, "snippet_ids")).cloned().collect();
            old["original_passages"].as_array_mut().unwrap().retain(|passage| own_passages.contains(&passage["id"]) || cited.contains(&passage["id"]));
            for item in old["items"].as_array_mut().unwrap() {
                item.as_object_mut().unwrap().shift_remove("notes");
            }
            let whole = writer.review_bodies(group, &to_read, last.then_some(&so_far), 1_000_000).remove(0);
            let passages = |body: &Value, keep: &dyn Fn(&Value) -> bool| list(body, "original_passages").iter().filter(|passage| keep(&passage["id"])).map(size).sum::<usize>();
            println!("PARTS {folder} {number}: whole {} passages of the group {} others {} notes {} limits {} later stops {}", size(&whole), passages(&whole, &|id| own_passages.contains(id)), passages(&whole, &|id| !own_passages.contains(id)),
                list(&whole, "items").iter().filter_map(|item| item.get("notes")).map(size).sum::<usize>(), list(&whole, "items").iter().filter(|item| item.get("limit").is_some()).map(size).sum::<usize>(), whole.get("later_stops").map(size).unwrap_or(0));
            println!("REVIEW {folder} {number}: before {} now {:?} of {review_room} | first stop {}", size(&old), new.iter().map(size).collect::<Vec<_>>(), new.iter().any(|body| body.get("later_stops").is_some()));
        }
    }
}

/// The owner marks of the saved answers with the rules of now, where they differ from the saved digest (F33, F35).
#[test]
#[ignore = "needs saved pieces on this machine"]
fn measure_the_owner_marks() {
    use super::writing::{Texts, Writer};
    let jobs = std::env::var("DISTILL_MEASURE_JOBS").unwrap();
    for (folder, job) in std::env::var("DISTILL_MEASURE").unwrap().split(';').zip(jobs.split(';')) {
        let (source, knowledge) = (read(folder, "source.json"), read(folder, "knowledge.json"));
        let saved = read(job, "knowledge.json")["document_digest"]["claims"].clone();
        let writer = Writer::new(&source, &knowledge, "research");
        let mut texts = Texts::new();
        let mut second = Texts::new();
        for file in std::fs::read_dir(std::path::Path::new(job).join("checkpoints")).unwrap().flatten() {
            let name = file.file_name().to_string_lossy().to_string();
            if !name.starts_with("digest_r3_") || name.contains("review") {
                continue;
            }
            let answer = serde_json::from_str::<Value>(&std::fs::read_to_string(file.path()).unwrap()).unwrap()["data"]["answer"].clone();
            for claim in list(&answer, "claims") {
                let id = format!("claim:{}", text(claim, "idea_id"));
                if name.contains("repair") { second.insert(id, claim.clone()) } else { texts.insert(id, claim.clone()) };
            }
        }
        for (id, claim) in &second {
            let mut claim = claim.clone();
            if !writer.faults_again(id, &claim).is_empty() || !writer.faults(id, &claim).is_empty() && saved[&id[6..]]["owner"] != "unclear" {
                claim["owner"] = saved[&id[6..]]["owner"].clone();
            }
            texts.insert(id.clone(), claim);
        }
        let now = writer.record(&texts, &Default::default())["claims"].clone();
        println!("OWNERS {folder}: {} ideas", now.as_object().unwrap().len());
        for (id, claim) in now.as_object().unwrap().iter().filter(|(id, claim)| saved[id.as_str()] != **claim) {
            println!("OWNER {folder} {id}: {} -> {claim}", saved[id.as_str()]);
        }
    }
}
