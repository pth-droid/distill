//! The route of a document (change `paper-profile`, T4): the stops with their labels and pages, and where each section of the
//! full text belongs. The page draws one vertical line from it.

use super::places::pages_of;
use super::*;

/// Common headings and their Vietnamese name, for a piece in Vietnamese. The headings are in small letters, without a number.
const VIETNAMESE: &[(&[&str], &str)] = &[
    (&["abstract", "summary"], "Tóm tắt"),
    (&["author summary"], "Tóm tắt của tác giả"),
    (&["introduction", "general introduction"], "Mở đầu"),
    (&["background"], "Bối cảnh"),
    (&["introduction and background"], "Mở đầu và bối cảnh"),
    (&["method", "methods", "methodology"], "Phương pháp"),
    (&["materials and methods", "material and methods", "methods and materials"], "Vật liệu và phương pháp"),
    (&["patients and methods"], "Bệnh nhân và phương pháp"),
    (&["research methods", "research methodology"], "Phương pháp nghiên cứu"),
    (&["result", "results"], "Kết quả"),
    (&["results and discussion", "results and discussions"], "Kết quả và thảo luận"),
    (&["discussion", "discussions"], "Thảo luận"),
    (&["discussion and conclusion", "discussion and conclusions"], "Thảo luận và kết luận"),
    (&["conclusion", "conclusions"], "Kết luận"),
    (&["conclusions and recommendations"], "Kết luận và khuyến nghị"),
    (&["limitations"], "Hạn chế"),
    (&["recommendations"], "Khuyến nghị"),
    (&["literature review"], "Tổng quan tài liệu"),
    (&["related work"], "Nghiên cứu liên quan"),
    (&["appendix", "appendices"], "Phụ lục"),
    (&["references", "reference list", "bibliography"], "Tài liệu tham khảo"),
];

/// The number of a heading and its words, the words in Vietnamese when the table has them.
pub fn label(title: &str, vi: bool) -> (Option<String>, String) {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let (number, words) = names::parted(&title);
    let common = names::bare(&title);
    let name = VIETNAMESE.iter().find(|(headings, _)| vi && headings.contains(&common.as_str())).map_or(words, |(_, name)| (*name).to_string());
    (number, name)
}

/// A label in one line: "2 Methods".
fn in_a_line(title: &str, vi: bool) -> String {
    match label(title, vi) {
        (Some(number), name) => format!("{number} {name}"),
        (None, name) => name,
    }
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn ids(value: &Value, key: &str) -> Vec<String> {
    list(value, key).iter().filter_map(|id| id.as_str().map(str::to_string)).collect()
}

/// The parts of the page data that draw the route: `stops`, and for each figure of the piece the stop that holds it.
pub struct Route {
    pub stops: Vec<Value>,
    pub figures: Vec<Option<usize>>,
    starts: Vec<usize>,
    positions: HashMap<String, usize>,
}

impl Route {
    /// `whole` and `knowledge` are the piece before anything was hidden on the page. `needs` has the ideas of each figure.
    pub fn new(whole: &Value, knowledge: &Value, needs: &[Vec<String>], vi: bool) -> Option<Route> {
        let record = record(whole)?;
        let mut positions: HashMap<String, usize> = HashMap::new();
        for (at, snippet) in list(whole, "snippets").iter().enumerate() {
            positions.entry(whole_id(id_of(snippet)).to_string()).or_insert(at);
        }
        let at = |id: &str| positions.get(whole_id(id)).copied();
        let passages: HashMap<&str, Vec<String>> = list(knowledge, "sections").iter().map(|section| (id_of(section), ids(section, "snippet_ids"))).collect();
        // Each chapter with the place where it begins.
        let chapters: Vec<(usize, &Value)> = list(knowledge, "chapters")
            .iter()
            .map(|chapter| (list(chapter, "section_ids").iter().filter_map(|id| passages.get(id.as_str()?)).flatten().filter_map(|id| at(id)).min().unwrap_or(0), chapter))
            .collect();
        let page = |id: &str| pages_of(record, id).map(|(first, _)| first);
        let mut starts = Vec::new();
        let mut stops = Vec::new();
        let recorded: Vec<(usize, &Value)> = list(record, "stops").iter().filter_map(|stop| Some((at(stop["from"].as_str()?)?, stop))).collect();
        for (place, (start, stop)) in recorded.iter().enumerate() {
            let end = recorded.get(place + 1).map_or(usize::MAX, |(next, _)| *next);
            let chapter = chapters.iter().find(|(first, _)| (*start..end).contains(first)).map(|(_, chapter)| id_of(chapter));
            starts.push(*start);
            stops.push(stop_data(record, stop, chapter, vi));
        }
        // A document that is one part for Distill: the chapters of the piece, or the whole document.
        if stops.is_empty() {
            for (start, chapter) in &chapters {
                let first = list(whole, "snippets").get(*start).map(id_of).unwrap_or_default();
                starts.push(*start);
                stops.push(json!({"kind": "chapter", "chapter": id_of(chapter), "number": null, "name": chapter["title"], "title": null, "page": page(first), "by_figures": false, "above": null}));
            }
        }
        if stops.is_empty() {
            starts.push(0);
            stops.push(json!({"kind": "whole", "chapter": null, "number": null, "name": if vi { "Toàn bài" } else { "Whole document" }, "title": null, "page": page("s000001"), "by_figures": false, "above": null}));
        }
        let children: HashMap<&str, Vec<String>> = list(knowledge, "units").iter().map(|unit| (id_of(unit), ids(unit, "child_ids"))).collect();
        let ideas: Vec<HashSet<String>> = stops
            .iter()
            .map(|stop| {
                let own = chapters.iter().find(|(_, chapter)| stop["chapter"] == chapter["id"]).map(|(_, chapter)| ids(chapter, "unit_ids")).unwrap_or_default();
                let (mut held, mut open) = (HashSet::new(), own);
                while let Some(id) = open.pop() {
                    open.extend(children.get(id.as_str()).into_iter().flatten().filter(|child| !held.contains(*child)).cloned());
                    held.insert(id);
                }
                held
            })
            .collect();
        // The stop of a figure holds all its ideas, but for those above the chapters, which no stop holds.
        let figures = needs
            .iter()
            .map(|needs| {
                let mut held = needs.iter().filter_map(|id| ideas.iter().position(|ideas| ideas.contains(id)));
                let first = held.next()?;
                held.all(|stop| stop == first).then_some(first)
            })
            .collect();
        Some(Route { stops, figures, starts, positions })
    }

    /// The groups of the full text for the page, each with its label, its first page and its stop. The heading that stands over
    /// the parts of a divided section gets its group in `above`.
    pub fn groups(&mut self, whole: &Value, groups: Vec<TextGroup>, vi: bool) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for (index, group) in groups.into_iter().enumerate() {
            let first = group.head.as_deref().or(group.ids.first().map(String::as_str)).unwrap_or_default();
            let position = self.positions.get(whole_id(first)).copied().unwrap_or(0);
            let stop = (!group.aside).then(|| self.starts.iter().rposition(|start| *start <= position).unwrap_or(0));
            let same = |title: &Value| title.as_str().is_some_and(|title| key(title) == key(&group.title));
            // The first group with the name of its stop is the text of the stop itself; another one with that name is a section in it.
            let first_so_named = !out.iter().any(|other| other["own"] == true && json!(stop) == other["stop"]);
            let own = first_so_named && stop.is_some_and(|stop| same(&self.stops[stop]["title"]) || same(&self.stops[stop]["full"]));
            if let Some(stop) = stop.filter(|_| !own) {
                let above = &mut self.stops[stop]["above"];
                if same(&above["title"]) && above["group"].is_null() {
                    above["group"] = json!(index);
                }
            }
            let (number, name) = label(&group.title, vi);
            let page = record(whole).and_then(|record| pages_of(record, first)).map(|(page, _)| page);
            out.push(json!({"title": group.title, "heading": group.heading, "number": number, "name": name, "words": label(&group.title, false).1, "level": group.level, "page": page, "pages": group.pages, "aside": group.aside, "by_figures": group.by_figures, "stop": stop, "own": own, "head": group.head, "ids": group.ids}));
        }
        out
    }
}

fn stop_data(record: &Value, stop: &Value, chapter: Option<&str>, vi: bool) -> Value {
    let full = title_of(stop, vi);
    let kind = stop["kind"].as_str().unwrap_or_default();
    let by_figures = kind == "figures";
    let heading = stop["title"].as_str().unwrap_or_default();
    let (number, name) = match (&stop["title"], kind) {
        (Value::Array(ends), _) => (None, ends.iter().filter_map(Value::as_str).map(|title| in_a_line(title, vi)).collect::<Vec<_>>().join(" – ")),
        (Value::String(title), "section") => label(title, vi),
        // The figures alone: the section stands over them.
        _ if by_figures && !heading.is_empty() => (None, full.strip_prefix(&title_of(&json!({"title": heading}), vi)).unwrap_or(&full).trim_start_matches(", ").to_string()),
        _ => (None, full.clone()),
    };
    let heading_words = (kind == "section" && !heading.is_empty()).then(|| label(heading, false).1);
    let above = if by_figures { (!heading.is_empty()).then_some(heading) } else { parent(record, stop) };
    let above = above.map(|title| {
        let (number, name) = label(title, vi);
        json!({"title": title, "number": number, "name": name, "group": null})
    });
    json!({
        "kind": kind, "chapter": chapter, "number": number, "name": name, "full": full, "page": stop["page"], "last_page": stop["last_page"], "by_figures": by_figures, "above": above, "words": heading_words,
        // Only a heading of the document is a title; a name that Distill gives is none.
        "title": if kind == "section" { stop["title"].as_str() } else { None },
    })
}

/// The heading above the section of a stop, when that heading has no stop of its own.
fn parent<'a>(record: &'a Value, stop: &Value) -> Option<&'a str> {
    let title = stop["title"].as_str()?;
    let sections = list(record, "sections");
    let at = list(stop, "sections").iter().filter_map(|index| index.as_u64()).map(|index| index as usize).find(|index| sections.get(*index).is_some_and(|section| section["title"] == title))?;
    let level = sections[at]["level"].as_u64()?;
    let above = sections[..at].iter().rev().find(|section| section["level"].as_u64().is_some_and(|other| other < level))?;
    let has_a_stop = list(record, "stops").iter().any(|stop| stop["title"] == above["title"]);
    above["title"].as_str().filter(|_| !has_a_stop)
}
