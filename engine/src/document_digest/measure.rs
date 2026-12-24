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
