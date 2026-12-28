//! Change `join-files`: several recordings or transcripts made into one page. Each file stays a job of its own until its text
//! is ready; the last one to be ready joins the texts, one after another, into one source with one chapter per file, and
//! only that job goes on to the analysis and the page. The others end as "joined".
//!
//! The join keeps the passages as they are, with their times moved along one line (the second file starts where the first
//! one ends), so every later step that reads a source of one long recording reads this one in the same way.

use std::cell::RefCell;

use serde_json::{json, Value};

use crate::models;

/// The most files of one page: the most chapters a page shows (`chapters::MAXIMUM_CHAPTERS`).
pub const MAX_FILES: usize = 12;
/// The longest joined recording, the same limit as one recording of the app.
pub const MAX_SECONDS: f64 = 6.0 * 3600.0;
/// The state of a file whose text is ready and that waits for the others.
pub const WAITING: &str = "joined_wait";
/// The state of a file whose text went into the joined page.
pub const JOINED: &str = "joined";

/// What a request says about the group its file belongs to (header `x-distill-join`, percent-encoded JSON).
#[derive(Clone, Debug, PartialEq)]
pub struct Membership {
    pub group: String,
    pub index: usize,
    pub total: usize,
    /// The file's name, for the chapter title.
    pub part: String,
    /// The title of the joined page; empty for "make one from the names".
    pub title: String,
}

impl Membership {
    pub fn from_header(value: &str) -> Option<Membership> {
        let decoded = percent_decode(value)?;
        let json: Value = serde_json::from_str(&decoded).ok()?;
        let group = json.get("group")?.as_str()?.to_string();
        if group.is_empty() || group.len() > 64 || !group.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_') {
            return None;
        }
        let index = json.get("index")?.as_u64()? as usize;
        let total = json.get("total")?.as_u64()? as usize;
        if total < 2 || total > MAX_FILES || index >= total {
            return None;
        }
        let text = |key: &str| json.get(key).and_then(Value::as_str).unwrap_or_default().chars().filter(|ch| !ch.is_control()).take(200).collect::<String>();
        Some(Membership { group, index, total, part: text("part"), title: text("title") })
    }

    pub fn of(input: &Value) -> Option<Membership> {
        let join = input.get("join")?;
        Some(Membership {
            group: join.get("group")?.as_str()?.to_string(),
            index: join.get("index")?.as_u64()? as usize,
            total: join.get("total")?.as_u64()? as usize,
            part: join.get("part").and_then(Value::as_str).unwrap_or_default().to_string(),
            title: join.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
        })
    }

    pub fn value(&self) -> Value {
        json!({"group": self.group, "index": self.index, "total": self.total, "part": self.part, "title": self.title})
    }
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let pair = text.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

tokio::task_local! {
    /// The group of the request that is being served; `create_job_row` writes it into the job it makes.
    pub static REQUEST: RefCell<Option<Membership>>;
}

/// The group of the request being served, if it has one.
pub fn current() -> Option<Membership> {
    REQUEST.try_with(|cell| cell.borrow().clone()).ok().flatten()
}

/// One file of the group: its chapter title and its source.
pub struct Part {
    pub name: String,
    pub source: Value,
}

fn clean(name: &str) -> String {
    name.chars().map(|ch| if ch.is_control() { ' ' } else { ch }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A file name without its extension, as a title.
pub fn title_from_name(name: &str) -> String {
    let stem = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 5 && ext.bytes().all(|byte| byte.is_ascii_alphanumeric()) => stem,
        _ => name,
    };
    clean(&stem.replace('_', " "))
}

/// How long a part is: the end of its last passage, or what its metadata says if that is longer.
fn length_of(source: &Value) -> f64 {
    let ends = source.get("snippets").and_then(Value::as_array).into_iter().flatten().filter_map(|snippet| {
        let start = snippet.get("start").and_then(Value::as_f64)?;
        Some(snippet.get("end").and_then(Value::as_f64).unwrap_or(start))
    });
    let last = ends.fold(0.0, f64::max);
    let stated = source.pointer("/metadata/duration").and_then(Value::as_f64).unwrap_or(0.0);
    last.max(if stated.is_finite() { stated } else { 0.0 })
}

/// Joins the parts, in the order given, into one source: passages named `f1_…`, `f2_…`, one chapter per part.
/// Refuses a part without times (a plain text or a document): its place among the others could not be shown.
pub fn combine(title: &str, parts: &[Part]) -> Result<Value, String> {
    if parts.len() < 2 {
        return Err("Joining needs at least two files.".into());
    }
    if parts.len() > MAX_FILES {
        return Err(format!("A joined page takes up to {MAX_FILES} files."));
    }
    let mut snippets = Vec::new();
    let mut chapters = Vec::new();
    let mut hashes = String::new();
    let mut offset = 0.0f64;
    let mut language = String::from("unknown");
    for (number, part) in parts.iter().enumerate() {
        let name = if part.name.trim().is_empty() { clean(part.source.get("title").and_then(Value::as_str).unwrap_or_default()) } else { clean(&part.name) };
        let name = if name.is_empty() { format!("{}", number + 1) } else { name };
        let list = part.source.get("snippets").and_then(Value::as_array).filter(|list| !list.is_empty()).ok_or_else(|| format!("{name} has no text to join."))?;
        if part.source.get("metadata").map_or(false, |metadata| crate::sections::is_document(&serde_json::json!({"metadata": metadata}))) {
            return Err(format!("{name} is a written document. Only recordings and transcripts with times can be joined for now."));
        }
        if list.iter().any(|snippet| snippet.get("start").and_then(Value::as_f64).is_none()) {
            return Err(format!("{name} has no times in it, so its place among the other files cannot be shown. Only recordings and transcripts with times can be joined for now."));
        }
        let length = length_of(&part.source);
        for snippet in list {
            let mut record = snippet.clone();
            let id = snippet.get("id").and_then(Value::as_str).unwrap_or_default();
            record["id"] = json!(format!("f{}_{id}", number + 1));
            for key in ["start", "end"] {
                if let Some(value) = snippet.get(key).and_then(Value::as_f64) {
                    record[key] = json!(value + offset);
                }
            }
            snippets.push(record);
        }
        chapters.push(json!({"start": offset, "end": offset + length, "title": name}));
        hashes.push_str(part.source.get("content_hash").and_then(Value::as_str).unwrap_or_default());
        hashes.push('|');
        if language == "unknown" {
            language = part.source.get("language").and_then(Value::as_str).unwrap_or("unknown").to_string();
        }
        offset += length;
    }
    if offset > MAX_SECONDS {
        return Err(format!("Together the files last more than {} hours, which is the most one page takes. Join fewer files.", (MAX_SECONDS / 3600.0) as u32));
    }
    let names: Vec<Value> = chapters.iter().map(|chapter| chapter["title"].clone()).collect();
    let title = clean(title);
    let title = if title.is_empty() { format!("{} – {}", names[0].as_str().unwrap_or_default(), names[names.len() - 1].as_str().unwrap_or_default()) } else { title };
    let mut source = json!({
        "schema_version": models::SCHEMA_VERSION,
        "source_id": format!("join:{}", crate::hash_text(&hashes)),
        "title": title,
        "language": language,
        "origin": "import",
        "snippets": snippets,
        "metadata": {"author_chapters": true, "chapters": chapters, "duration": offset, "joined_files": names},
        "content_hash": "",
    });
    models::normalize_transcript(&mut source)?;
    Ok(source)
}

/// The stops of a joined source: one per file, at its first passage. The pipeline cuts the sections of the AI there, so a
/// section never runs over two files and every chapter of the page is one file.
pub fn stops(source: &Value) -> Option<Vec<crate::sections::Chapter>> {
    let names: Vec<&str> = source.pointer("/metadata/joined_files")?.as_array()?.iter().filter_map(Value::as_str).collect();
    let mut firsts: Vec<Option<usize>> = vec![None; names.len()];
    for (at, snippet) in source.get("snippets")?.as_array()?.iter().enumerate() {
        let id = snippet.get("id").and_then(Value::as_str).unwrap_or_default();
        let number = id.strip_prefix('f').and_then(|rest| rest.split('_').next()).and_then(|number| number.parse::<usize>().ok())?;
        let slot = firsts.get_mut(number.checked_sub(1)?)?;
        slot.get_or_insert(at);
    }
    names.iter().zip(firsts).map(|(name, start)| Some(crate::sections::Chapter { title: name.to_string(), start: start? })).collect()
}

/// Is this source one that a join made? A retry of the joined job reads it again and must not join twice.
pub fn is_joined(source: &Value) -> bool {
    source.pointer("/metadata/joined_files").is_some_and(Value::is_array)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timed(id_text: &[(&str, f64, f64)], title: &str) -> Value {
        let snippets: Vec<Value> = id_text.iter().enumerate().map(|(at, (text, start, end))| json!({"id": format!("s{:06}", at + 1), "text": text, "start": start, "end": end})).collect();
        let mut source = json!({"source_id": title, "title": title, "language": "vi", "snippets": snippets, "metadata": {"duration": id_text.last().map(|last| last.2).unwrap_or(0.0)}});
        models::normalize_transcript(&mut source).unwrap();
        source
    }

    fn part(name: &str, source: Value) -> Part {
        Part { name: name.into(), source }
    }

    #[test]
    fn puts_the_files_one_after_another_with_a_chapter_each() {
        let one = timed(&[("a", 0.0, 100.0), ("b", 100.0, 200.0)], "one");
        let two = timed(&[("c", 0.0, 50.0), ("d", 50.0, 90.0)], "two");
        let joined = combine("Khóa học", &[part("Buổi 1", one), part("Buổi 2", two)]).unwrap();
        let snippets = joined["snippets"].as_array().unwrap();
        assert_eq!(snippets.iter().map(|snippet| snippet["id"].as_str().unwrap()).collect::<Vec<_>>(), ["f1_s000001", "f1_s000002", "f2_s000001", "f2_s000002"]);
        assert_eq!(snippets[2]["start"], 200.0);
        assert_eq!(snippets[3]["end"], 290.0);
        assert_eq!(joined["title"], "Khóa học");
        let chapters = crate::chapters::author_chapters(&joined).unwrap();
        assert_eq!(chapters.iter().map(|chapter| (chapter.title.as_str(), chapter.start)).collect::<Vec<_>>(), [("Buổi 1", 0.0), ("Buổi 2", 200.0)]);
        assert!(is_joined(&joined));
    }

    #[test]
    fn the_title_comes_from_the_first_and_last_name_when_none_is_given() {
        let one = timed(&[("a", 0.0, 100.0)], "one");
        let two = timed(&[("c", 0.0, 50.0)], "two");
        assert_eq!(combine("", &[part("A", one), part("B", two)]).unwrap()["title"], "A – B");
    }

    #[test]
    fn refuses_a_file_without_times_and_a_single_file_and_too_long() {
        let timed_one = timed(&[("a", 0.0, 100.0)], "one");
        let mut plain = json!({"source_id": "p", "title": "p", "snippets": [{"id": "s000001", "text": "x"}]});
        models::normalize_transcript(&mut plain).unwrap();
        assert!(combine("", &[part("A", timed_one.clone()), part("P", plain)]).unwrap_err().contains("no times"));
        assert!(combine("", &[part("A", timed_one.clone())]).is_err());
        let long = timed(&[("a", 0.0, 4.0 * 3600.0)], "long");
        assert!(combine("", &[part("A", long.clone()), part("B", long)]).unwrap_err().contains("hours"));
    }

    #[test]
    fn reads_the_header_and_refuses_a_bad_one() {
        let text = "%7B%22group%22%3A%22g-1%22%2C%22index%22%3A1%2C%22total%22%3A3%2C%22part%22%3A%22Bu%E1%BB%95i%202%22%7D";
        let member = Membership::from_header(text).unwrap();
        assert_eq!((member.group.as_str(), member.index, member.total, member.part.as_str()), ("g-1", 1, 3, "Buổi 2"));
        assert!(Membership::from_header("%7B%22group%22%3A%22g%22%2C%22index%22%3A3%2C%22total%22%3A3%7D").is_none());
        assert!(Membership::from_header("not json").is_none());
        assert_eq!(Membership::of(&json!({"join": member.value()})), Some(member));
    }

    #[test]
    fn names_from_files() {
        assert_eq!(title_from_name("Buoi_1.mp3"), "Buoi 1");
        assert_eq!(title_from_name("notes"), "notes");
    }
}
