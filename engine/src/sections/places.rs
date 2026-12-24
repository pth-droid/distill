//! Where a passage of a document stands, in the words of a reader ("section 3.4, page 8"), and the full text of a document in
//! the groups of the page (change `paper-profile`, T3). Both come from the record beside the passages.

use super::*;

/// The most characters of a heading inside the name of a place.
const LABEL: usize = 70;
/// A run of passages in a note may name this many places; a longer one names the first and the last.
const NAMED: usize = 3;

/// The place of one passage: its section, and its first and last page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Place {
    section: Option<String>,
    pages: Option<(u64, u64)>,
}

/// The places of the passages of a document.
pub struct Places {
    vi: bool,
    order: Vec<String>,
    by_id: HashMap<String, Place>,
}

/// "page 8", "pages 8–9".
pub fn pages_word(first: u64, last: u64, vi: bool) -> String {
    match (vi, first == last) {
        (true, true) => format!("trang {first}"),
        (true, false) => format!("trang {first}–{last}"),
        (false, true) => format!("page {first}"),
        (false, false) => format!("pages {first}–{last}"),
    }
}

/// "page 8", "pages 8–9", and with a gap "pages 1, 10–12": what stands at the start and at the end does not stand between.
fn page_list(pages: &std::collections::BTreeSet<u64>, vi: bool) -> Option<String> {
    let mut runs: Vec<(u64, u64)> = Vec::new();
    for page in pages {
        match runs.last_mut() {
            Some(run) if run.1 + 1 == *page => run.1 = *page,
            _ => runs.push((*page, *page)),
        }
    }
    match runs.as_slice() {
        [] => None,
        [(first, last)] => Some(pages_word(*first, *last, vi)),
        _ => {
            let runs: Vec<String> = runs.iter().map(|(first, last)| if first == last { first.to_string() } else { format!("{first}–{last}") }).collect();
            Some(format!("{} {}", if vi { "trang" } else { "pages" }, runs.join(", ")))
        }
    }
}

/// Is this source a document that Distill read with its sections? A piece made before has no record, and stays as it was.
pub fn is_document(source: &Value) -> bool {
    record(source).is_some()
}

/// Did Distill divide the document itself, because it has no clear sections?
pub fn divided_by_distill(source: &Value) -> bool {
    record(source).is_some_and(|record| record["step"] == "figures" || record["step"] == "parts")
}

fn shortened(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.chars().count() <= LABEL {
        return title;
    }
    let cut: String = title.chars().take(LABEL).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(whole, _)| whole))
}

/// "section 3.4" when the heading has a number, else the heading in quotation marks.
fn section_label(title: &str, vi: bool) -> String {
    let name = names::numbered(title).filter(|numbered| !numbered.chapter).map(|numbered| numbered.number.iter().map(u32::to_string).collect::<Vec<_>>().join("."));
    format!("{} {}", if vi { "mục" } else { "section" }, name.unwrap_or_else(|| format!("“{}”", shortened(title))))
}

/// The pages of a passage in the record: the first and the last.
fn pages_of(record: &Value, id: &str) -> Option<(u64, u64)> {
    let pages: Vec<u64> = record["places"][whole_id(id)].as_array()?.iter().filter_map(|place| place[0].as_u64()).collect();
    Some((*pages.iter().min()?, *pages.iter().max()?))
}

fn wider(one: Option<(u64, u64)>, two: Option<(u64, u64)>) -> Option<(u64, u64)> {
    match (one, two) {
        (Some(one), Some(two)) => Some((one.0.min(two.0), one.1.max(two.1))),
        (one, two) => one.or(two),
    }
}

/// The items of a list of the record, each by the id of its first passage.
fn starts<'a>(record: &'a Value, list: &str) -> HashMap<&'a str, &'a Value> {
    record[list].as_array().into_iter().flatten().filter_map(|item| Some((item["from"].as_str()?, item))).collect()
}

fn snippet_ids(source: &Value) -> Vec<String> {
    source.get("snippets").and_then(Value::as_array).into_iter().flatten().map(|snippet| id_of(snippet).to_string()).collect()
}

impl Places {
    /// `None` for a source that is no document.
    pub fn new(source: &Value, vi: bool) -> Option<Self> {
        let record = record(source)?;
        let (sections, stops) = (starts(record, "sections"), starts(record, "stops"));
        let without_sections = sections.is_empty();
        let mut section = None;
        let mut places = Places { vi, order: snippet_ids(source), by_id: HashMap::new() };
        for id in &places.order {
            let pages = pages_of(record, id);
            if let Some(found) = sections.get(whole_id(id)) {
                section = Some(section_label(found["title"].as_str().unwrap_or_default(), vi));
            } else if let Some(stop) = stops.get(whole_id(id)).filter(|_| without_sections) {
                section = match (stop["kind"].as_str(), pages) {
                    (Some("part"), _) => Some(format!("{} {}", if vi { "phần" } else { "part" }, stop["number"])),
                    // A document without headings and without pages still has a place to name.
                    (_, None) => Some(format!("{} “{}”", if vi { "phần" } else { "part" }, title_of(stop, vi))),
                    _ => None,
                };
            }
            places.by_id.insert(id.clone(), Place { section: section.clone(), pages });
        }
        Some(places)
    }

    fn word(&self, section: Option<&str>, pages: Option<(u64, u64)>) -> String {
        let pages = pages.map(|(first, last)| pages_word(first, last, self.vi));
        match (section, pages) {
            (Some(section), Some(pages)) => format!("{section}, {pages}"),
            (Some(section), None) => section.to_string(),
            (None, Some(pages)) => pages,
            (None, None) => if self.vi { "phần mở đầu" } else { "the opening part" }.to_string(),
        }
    }

    /// The place of some passages: "section 3.4, pages 8–9", "section 3.4, page 8; section 4, page 10". `None` when none of them
    /// is a passage of the document.
    pub fn of<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Option<String> {
        let mut found: Vec<Place> = Vec::new();
        for id in ids {
            // A passage that was cut for the AI has its parts in the source, or its whole, not always both.
            let place = self.by_id.get(id).or_else(|| self.by_id.get(whole_id(id))).or_else(|| self.order.iter().find(|known| whole_id(known) == id).and_then(|known| self.by_id.get(known)));
            let Some(place) = place else { continue };
            match found.iter_mut().find(|other| other.section == place.section) {
                Some(other) => other.pages = wider(other.pages, place.pages),
                None => found.push(place.clone()),
            }
        }
        let words: Vec<String> = found.iter().map(|place| self.word(place.section.as_deref(), place.pages)).collect();
        match words.as_slice() {
            [] => None,
            [first, .., last] if words.len() > NAMED => Some(format!("{first} {} {last}", if self.vi { "đến" } else { "to" })),
            _ => Some(words.join("; ")),
        }
    }

    /// The ids from one passage to another, both of the document, in the order of the document.
    pub fn between(&self, first: &str, last: &str) -> Vec<String> {
        let at = |id: &str, from_the_end: bool| {
            let found = |known: &String| known == id || whole_id(known) == id;
            if from_the_end { self.order.iter().rposition(found) } else { self.order.iter().position(found) }
        };
        match (at(first, false), at(last, true)) {
            (Some(from), Some(to)) if from <= to => self.order[from..=to].to_vec(),
            _ => vec![first.to_string(), last.to_string()],
        }
    }

    /// What the script of the page needs: each passage with its section and its pages.
    fn to_value(&self) -> Value {
        self.by_id.iter().map(|(id, place)| (id, json!([place.section, place.pages.map(|pages| pages.0), place.pages.map(|pages| pages.1)]))).collect::<std::collections::BTreeMap<_, _>>().into_iter().map(|(id, place)| (id.clone(), place)).collect::<Map<_, _>>().into()
    }
}

/// A group of the full text on the page: a section, or a part that the AI does not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextGroup {
    pub title: String,
    pub level: usize,
    /// "page 8", "pages 8–10", "pages 1, 10"; `None` for a document without pages.
    pub pages: Option<String>,
    /// Not read by the AI.
    pub aside: bool,
    /// Distill made this group, at the figures.
    pub by_figures: bool,
    /// The passage that is the heading itself.
    pub head: Option<String>,
    pub ids: Vec<String>,
}

/// The full text of a document by section, and at the end what the AI did not read.
pub fn full_text(source: &Value, vi: bool) -> Vec<TextGroup> {
    let Some(record) = record(source) else { return Vec::new() };
    let (sections, stops) = (starts(record, "sections"), starts(record, "stops"));
    let group = |title: String, level: usize| TextGroup { title, level, pages: None, aside: false, by_figures: false, head: None, ids: Vec::new() };
    let mut asides = [("title_page", "Title page details", "Thông tin trang đầu"), ("author_statements", "Author statements", "Phần ghi của tác giả"), ("references", "References", "Tài liệu tham khảo")]
        .map(|(code, en, vietnamese)| (code, TextGroup { aside: true, ..group(if vi { vietnamese } else { en }.into(), 1) }));
    let mut groups: Vec<TextGroup> = Vec::new();
    let mut level = 1;
    // A stop may start at a passage that is set aside (the name of the journal above the title): the next one opens its group.
    let mut waiting = None;
    for snippet in source.get("snippets").and_then(Value::as_array).into_iter().flatten() {
        let (id, text) = (id_of(snippet), snippet["text"].as_str().unwrap_or_default());
        if let Some((_, aside)) = set_aside(source, id).and_then(|code| asides.iter_mut().find(|(known, _)| *known == code)) {
            aside.ids.push(id.to_string());
            waiting = stops.get(whole_id(id)).or(waiting);
            continue;
        }
        // The parts of one passage stay together: only the first opens a group.
        let first = id == whole_id(id) || id.ends_with(".p001");
        let (section, stop) = (sections.get(whole_id(id)).filter(|_| first), stops.get(whole_id(id)).filter(|_| first).or(waiting.take()));
        let by_figures = stop.is_some_and(|stop| stop["kind"] == "figures");
        if let Some(section) = section {
            let title = section["title"].as_str().unwrap_or_default();
            level = section["level"].as_u64().unwrap_or(1).clamp(1, 4) as usize;
            // A heading that shares its passage with other text stays in the text too.
            let alone = key(text) == key(title);
            groups.push(TextGroup { by_figures, head: alone.then(|| id.to_string()), ..group(title.to_string(), level) });
            if alone {
                continue;
            }
        } else if let Some(stop) = stop.filter(|stop| ["overview", "opening", "figures", "part"].contains(&stop["kind"].as_str().unwrap_or_default())) {
            let own = if by_figures && !sections.is_empty() { (level + 1).min(4) } else { 1 };
            groups.push(TextGroup { by_figures, ..group(title_of(stop, vi), own) });
        } else if groups.is_empty() {
            groups.push(group(if vi { "Phần mở đầu" } else { "Opening" }.into(), 1));
        }
        if let Some(group) = groups.last_mut() {
            group.ids.push(id.to_string());
        }
    }
    groups.extend(asides.into_iter().map(|(_, aside)| aside).filter(|aside| !aside.ids.is_empty()));
    for group in &mut groups {
        let pages = group.head.iter().chain(&group.ids).filter_map(|id| pages_of(record, id)).flat_map(|(first, last)| first..=last).collect();
        // The name of an even part holds its pages.
        group.pages = page_list(&pages, vi).filter(|pages| !group.title.ends_with(pages.as_str()));
    }
    groups
}

/// What the page of a document needs beside its records: the groups of the full text, the place of each passage, and for each
/// chapter its pages and whether Distill made it at the figures. `whole` is the piece before anything was hidden on the page.
pub fn page_data(source: &Value, whole: &Value, knowledge: &Value, vi: bool) -> Option<Value> {
    let record = record(whole)?;
    let places = Places::new(source, vi)?;
    let figure_stops: Vec<&str> = record["stops"].as_array().into_iter().flatten().filter(|stop| stop["kind"] == "figures").filter_map(|stop| stop["from"].as_str()).collect();
    let list = |value: &Value, key: &str| -> Vec<Value> { value.get(key).and_then(Value::as_array).cloned().unwrap_or_default() };
    let sections: HashMap<String, Value> = list(knowledge, "sections").into_iter().map(|section| (id_of(&section).to_string(), section)).collect();
    let mut chapters = Map::new();
    for chapter in list(knowledge, "chapters") {
        let ids: Vec<String> = list(&chapter, "section_ids").iter().filter_map(|id| sections.get(id.as_str()?)).flat_map(|section| list(section, "snippet_ids")).filter_map(|id| id.as_str().map(str::to_string)).collect();
        let pages = ids.iter().fold(None, |pages, id| wider(pages, pages_of(record, id))).map(|(first, last)| pages_word(first, last, vi));
        let by_figures = ids.iter().any(|id| figure_stops.contains(&whole_id(id)));
        chapters.insert(id_of(&chapter).to_string(), json!({"pages": pages, "by_figures": by_figures}));
    }
    let groups: Vec<Value> = full_text(source, vi)
        .into_iter()
        .map(|group| json!({"title": group.title, "level": group.level, "pages": group.pages, "aside": group.aside, "by_figures": group.by_figures, "head": group.head, "ids": group.ids}))
        .collect();
    let kind = match whole.pointer("/metadata/document_kind").and_then(Value::as_str) {
        Some("pdf") => "PDF",
        Some("docx") => "Word",
        Some("html") => if vi { "Trang web" } else { "Web page" },
        Some("md") => "Markdown",
        _ => if vi { "Văn bản" } else { "Text" },
    };
    Some(json!({"kind": kind, "divided": divided_by_distill(whole), "groups": groups, "places": places.to_value(), "chapters": chapters}))
}

/// A passage for the panel of the original (T5): its words, its place in words, and its boxes on the pages (from 1): left,
/// bottom, right, top in points; `None` when only the page is known.
pub struct ShownPassage {
    pub id: String,
    pub text: String,
    pub place: Option<String>,
    pub boxes: Vec<(usize, Option<[f64; 4]>)>,
}

/// The wanted passages that the source has, in the order of the document. A piece made before has no places.
pub fn shown_passages(source: &Value, ids: &[String], vi: bool) -> Vec<ShownPassage> {
    let places = Places::new(source, vi);
    let wanted: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut boxed = std::collections::HashSet::new();
    let snippets = source.get("snippets").and_then(Value::as_array).into_iter().flatten();
    snippets
        .filter(|snippet| wanted.contains(id_of(snippet)) || wanted.contains(whole_id(id_of(snippet))))
        .map(|snippet| {
            let id = id_of(snippet);
            // The parts of one passage have the boxes of the whole.
            let list = record(source).filter(|_| boxed.insert(whole_id(id))).and_then(|record| record["places"][whole_id(id)].as_array());
            let boxes = list.into_iter().flatten().filter_map(|place| {
                let at = |index: usize| place[index].as_f64();
                let bounds = (|| Some([at(1)?, at(2)?, at(3)?, at(4)?]))();
                Some((place[0].as_u64()? as usize, bounds))
            });
            ShownPassage { id: id.to_string(), text: snippet["text"].as_str().unwrap_or_default().to_string(), place: places.as_ref().and_then(|places| places.of([id])), boxes: boxes.collect() }
        })
        .collect()
}
