//! The ideas of a document in the review of its digest (change `paper-profile`, F31, F34 and F37). The notes of an idea come
//! from every step, and nothing read them again: one said that a value is lower where the document says higher, another that the
//! authors do not say what they say two sections later. The review reads them beside the idea and its passages, and the app
//! leaves out what is wrong. A note is only left out, never written again.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::{json, Value};

use super::{limits, list, text};

/// The notes and limits that the review spoke against, by `note:<idea>:<number>` and `limit:<number>`, with its reasons.
pub type LeftOut = BTreeMap<String, Vec<String>>;

/// The notes of an idea that the review reads, with their names. The app checks its own notes itself.
pub fn notes(unit: &Value) -> Vec<(String, &str)> {
    let written = list(unit, "caveats").iter().enumerate().filter_map(|(number, note)| Some((number, note.as_str()?)));
    written.filter(|(_, note)| !limits::of_the_app(note)).map(|(number, note)| (format!("note:{}:{number}", text(unit, "id")), note)).collect()
}

/// Claims about the whole document: the authors do not say it, or the document contradicts itself.
const ABOUT_THE_AUTHORS: [&str; 12] = [
    "không phải phát biểu của tác giả", "không phải điều tác giả", "không phải ý của tác giả", "không phải lời tác giả", "không phải của tác giả", "tác giả không n", "các tác giả không n",
    "not a statement of the author", "not stated by the author", "the authors do not", "the authors did not", "not said by the author",
];

/// A value is higher, lower or the same as another one: the note can have the direction wrong.
const COMPARING: [&str; 9] = [" hơn", "tương đương", "bằng nhau", "higher", "lower", "larger", "smaller", "equal to", " than "];

/// How many passages a note brings into the review beside those of its idea, because nobody can judge it without them. They make
/// the request longer, so a note that only adds a condition brings none.
fn passages_for(small: &str) -> usize {
    if ABOUT_THE_AUTHORS.iter().any(|words| small.contains(words)) {
        4
    } else if limits::disagrees(small) {
        3
    } else if COMPARING.iter().any(|words| small.contains(words)) {
        2
    } else {
        0
    }
}

/// What a review changes in the ideas and the limits.
#[derive(Default)]
pub struct Changes {
    pub left_out: LeftOut,
    /// The new title, summary and explanation of an idea, by its id.
    pub rewritten: BTreeMap<String, Value>,
    /// The ideas whose text the review finds wrong and that got no better one, each with what the passage says.
    pub uncertain: BTreeMap<String, String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.left_out.is_empty() && self.rewritten.is_empty() && self.uncertain.is_empty()
    }

    /// Makes the changes and tells what was there before.
    pub fn apply(&self, knowledge: &mut Value) -> Value {
        let vi = text(knowledge, "language") == "vi";
        let (mut gone, mut rewritten): (Vec<Value>, Vec<Value>) = Default::default();
        for unit in knowledge["units"].as_array_mut().into_iter().flatten() {
            let id = text(unit, "id").to_string();
            let kept: Vec<Value> = list(unit, "caveats").iter().enumerate().filter(|(number, note)| match self.left_out.get(&format!("note:{id}:{number}")) {
                Some(reasons) => {
                    gone.push(json!({"id": id, "text": note, "reasons": reasons}));
                    false
                }
                None => true,
            }).map(|(_, note)| note.clone()).collect();
            if kept.len() < list(unit, "caveats").len() {
                // Its reason was false, and nobody said that the idea is right.
                let no_reason = kept.is_empty() && unit["status"] == "uncertain" && !self.uncertain.contains_key(&id);
                unit["caveats"] = if no_reason { json!([limits::remarked(vi)]) } else { json!(kept) };
            }
            if let Some(new) = self.rewritten.get(&id) {
                rewritten.push(json!({"id": id, "title": unit["title"], "summary": unit["summary"], "explanation": unit["explanation"]}));
                for field in ["title", "summary", "explanation"] {
                    unit[field] = new[field].clone();
                }
            }
            if let Some(said) = self.uncertain.get(&id) {
                unit["status"] = json!("uncertain");
                if let Some(notes) = unit["caveats"].as_array_mut().filter(|_| !said.is_empty()) {
                    notes.push(json!(format!("Source review: {said}")));
                }
            }
        }
        let same = |line: &Value| gone.iter().find(|entry| plain(&entry["text"]) == plain(line)).map(|entry| entry["reasons"].clone());
        let mut lines = Vec::new();
        let mut lines_gone = Vec::new();
        for (number, line) in list(knowledge, "limitations").iter().enumerate() {
            let id = format!("limit:{number}");
            match self.left_out.get(&id).map(|reasons| json!(reasons)).or_else(|| same(line)) {
                Some(reasons) => lines_gone.push(json!({"id": id, "text": line, "reasons": reasons})),
                None => lines.push(line.clone()),
            }
        }
        if !lines_gone.is_empty() {
            knowledge["limitations"] = json!(lines);
        }
        gone.extend(lines_gone);
        json!({"notes_left_out": gone, "ideas_rewritten": rewritten, "ideas_now_uncertain": self.uncertain.keys().collect::<Vec<_>>()})
    }
}

/// A note without the word of the step that wrote it.
fn plain(note: &Value) -> &str {
    let note = note.as_str().unwrap_or_default().trim();
    note.strip_prefix("Source review: ").or(note.strip_prefix("Kiểm tra nguồn: ")).unwrap_or(note)
}

/// Words with which a paper tells its own limits.
const LIMITING: [&str; 10] = ["limitation", "may not", "cannot be", "could not", "should be interpreted", "caution", "hạn chế", "không thể", "có thể không", "thận trọng"];

/// Finds the passages that a note speaks of. The note is often in another language than the document, so the words of the quotes
/// of its idea and the numbers of the note lead there.
pub struct Finder {
    passages: Vec<(String, String, HashSet<String>)>,
    /// In how many passages a word stands.
    common: HashMap<String, usize>,
    /// The passages of the abstract.
    overview: HashSet<String>,
}

fn words(text: &str) -> HashSet<String> {
    text.to_lowercase().split(|character: char| !character.is_alphanumeric()).filter(|word| word.chars().count() > 3).map(|word| word.trim_end_matches('s').to_string()).collect()
}

fn values(text: &str) -> BTreeSet<String> {
    let numbers = text.split(|character: char| !(character.is_ascii_digit() || matches!(character, '.' | ','))).map(|number| number.trim_matches(['.', ',']).replace(',', "."));
    numbers.filter(|number| number.len() > 2).collect()
}

impl Finder {
    pub fn new(source: &Value, knowledge: &Value) -> Self {
        let read = crate::sections::read_by_ai(source);
        let passages: Vec<(String, String, HashSet<String>)> = read.iter().map(|snippet| (text(snippet, "id").to_string(), text(snippet, "text").to_lowercase(), words(text(snippet, "text")))).collect();
        let mut common: HashMap<String, usize> = HashMap::new();
        for word in passages.iter().flat_map(|(_, _, words)| words) {
            *common.entry(word.clone()).or_default() += 1;
        }
        let sections: HashSet<&str> = list(knowledge, "chapters").first().map(|chapter| list(chapter, "section_ids").iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let overview = list(knowledge, "sections").iter().filter(|section| sections.contains(text(section, "id"))).flat_map(|section| list(section, "snippet_ids")).filter_map(Value::as_str).map(str::to_string).collect();
        Self { passages, common, overview }
    }

    /// `quotes`: the quoted words of the idea of the note, or nothing for a limit.
    pub fn passages(&self, note: &str, quotes: &str) -> Vec<String> {
        let small = note.to_lowercase();
        let most = passages_for(&small);
        if most == 0 {
            return Vec::new();
        }
        let (wanted, numbers) = (words(&format!("{quotes} {note}")), values(note));
        let rare = |word: &String| (self.passages.len() as f64 / self.common.get(word).copied().unwrap_or(1) as f64).ln();
        let of_the_authors = ABOUT_THE_AUTHORS.iter().any(|words| small.contains(words));
        let of_the_abstract = ["tóm tắt", "tóm lược", "abstract"].iter().any(|word| small.contains(word));
        let mut found: Vec<(f64, &String)> = self.passages.iter().map(|(id, passage, own)| {
            let shared: f64 = own.iter().filter(|word| wanted.contains(*word)).map(rare).sum();
            let printed = values(passage);
            let numbers = numbers.iter().filter(|number| printed.contains(*number)).count() as f64;
            let limiting = of_the_authors && LIMITING.iter().any(|words| passage.contains(words));
            let overview = of_the_abstract && self.overview.contains(id);
            let score = shared / (own.len() as f64 + 20.0).sqrt() + 2.0 * numbers;
            (score * if limiting { 2.0 } else { 1.0 } * if overview { 2.0 } else { 1.0 }, id)
        }).filter(|(score, _)| *score > 0.5).collect();
        found.sort_by(|one, other| other.0.total_cmp(&one.0));
        found.into_iter().take(most).map(|(_, id)| id.clone()).collect()
    }
}

/// The quoted words of the idea that speaks most of the same as a limit: the ideas and the limits are in one language.
pub fn quotes_near(limit: &str, units: &[Value]) -> String {
    let wanted = words(limit);
    let shared = |unit: &&Value| {
        let notes = list(unit, "caveats").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
        words(&format!("{} {} {notes}", text(unit, "title"), text(unit, "summary"))).intersection(&wanted).count()
    };
    units.iter().rev().max_by_key(shared).map(quotes).unwrap_or_default()
}

/// The quoted words of an item as one text.
pub fn quotes(item: &Value) -> String {
    list(item, "evidence").iter().map(|entry| text(entry, "quote")).collect::<Vec<_>>().join(" ")
}
