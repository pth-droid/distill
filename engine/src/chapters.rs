//! Deterministic chapters: duration sets how many there are, content sets how much each shows.

use crate::sections::Chapter;
use serde_json::Value;

// Leaf ideas shown inline under each chapter key idea, per detail level. The renderer
// embeds this table in the page, so the reader and the Python metrics agree.
pub const LEVELS: [&str; 3] = ["brief", "standard", "detailed"];
pub const TECHNICAL_KINDS: [&str; 4] = ["mechanism", "evidence", "step", "prerequisite"];
pub const MINUTES_PER_CHAPTER: f64 = 8.0;
pub const CHARACTERS_PER_CHAPTER: f64 = 7500.0;
pub const MAXIMUM_CHAPTERS: usize = 12;
// Below this share of substantive passages a chapter is mostly talk, sponsor reads or recap.
pub const MINIMUM_SUBSTANCE: f64 = 0.35;

pub fn note_leaf_limit(level: &str) -> usize {
    match level {
        "brief" => 0,
        "detailed" => 12,
        _ => 3,
    }
}

pub fn note_leaf_limits_value() -> Value {
    serde_json::json!({"brief": 0, "standard": 3, "detailed": 12})
}

/// Python's round(): ties to even, unlike Rust's round().
pub fn py_round(value: f64) -> i64 {
    let floor = value.floor();
    let diff = value - floor;
    if diff < 0.5 {
        floor as i64
    } else if diff > 0.5 {
        (floor + 1.0) as i64
    } else if (floor as i64) % 2 == 0 {
        floor as i64
    } else {
        (floor + 1.0) as i64
    }
}

pub fn py_round_digits(value: f64, digits: u32) -> f64 {
    let factor = 10f64.powi(digits as i32);
    py_round(value * factor) as f64 / factor
}

fn snippets(source: &Value) -> &[Value] {
    source
        .get("snippets")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn text_len(value: &Value) -> usize {
    value
        .get("text")
        .and_then(Value::as_str)
        .map(|text| text.chars().count())
        .unwrap_or(0)
}

pub fn chapter_count(source: &Value) -> usize {
    let mut times = Vec::new();
    for snippet in snippets(source) {
        for key in ["end", "start"] {
            if let Some(value) = snippet.get(key).and_then(Value::as_f64) {
                times.push(value);
            }
        }
    }
    let estimate = if !times.is_empty() {
        let maximum = times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        maximum / 60.0 / MINUTES_PER_CHAPTER
    } else {
        let characters: usize = snippets(source).iter().map(text_len).sum();
        characters as f64 / CHARACTERS_PER_CHAPTER
    };
    (py_round(estimate) as i64).clamp(1, MAXIMUM_CHAPTERS as i64) as usize
}

pub fn split_sections(source: &Value, sections: &[Value]) -> Vec<Vec<Value>> {
    if sections.is_empty() {
        return Vec::new();
    }
    let positions = positions(source);
    let start = |section: &Value| -> usize {
        section
            .get("snippet_ids")
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| id.as_str())
                    .filter_map(|id| positions.get(id).copied())
                    .min()
                    .unwrap_or(0)
            })
            .unwrap_or(0)
    };
    let count = chapter_count(source);
    let mut buckets: Vec<Vec<Value>> = vec![Vec::new(); count];
    let mut ordered: Vec<(usize, &Value)> = sections.iter().map(|section| (start(section), section)).collect();
    ordered.sort_by_key(|(position, _)| *position);
    let total = snippets(source).len().max(1);
    for (position, section) in ordered {
        let index = (position * count / total).min(count - 1);
        buckets[index].push(section.clone());
    }
    buckets.retain(|bucket| !bucket.is_empty());
    buckets
}

// An author's chapter shorter than this joins the next one (M5).
pub const AUTHOR_CHAPTER_SECONDS: f64 = 60.0;
// A chapter title written by the video's author is cut to one line of this many characters.
pub const AUTHOR_TITLE_LIMIT: usize = 80;

/// A chapter the video's author wrote: its title and time span in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthorChapter {
    pub title: String,
    pub start: f64,
    pub end: f64,
}

/// Text from a stranger shown as a chapter title: one line, no control characters, at most
/// AUTHOR_TITLE_LIMIT characters.
fn clean_title(text: &str) -> String {
    text.chars()
        .map(|character| if character.is_control() { ' ' } else { character })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(AUTHOR_TITLE_LIMIT)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// The author's chapters this piece follows, or None when it keeps the computed chapters.
/// Only a source that Y1 marked `author_chapters` qualifies. A chapter under a minute joins
/// the next one (the last one the one before); then neighbours merge until 12 remain.
pub fn author_chapters(source: &Value) -> Option<Vec<AuthorChapter>> {
    let metadata = source.get("metadata")?;
    if metadata.get("author_chapters").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let mut listed: Vec<(f64, Option<f64>, String)> = metadata
        .get("chapters")?
        .as_array()?
        .iter()
        .filter_map(|chapter| {
            let start = chapter.get("start").and_then(Value::as_f64).filter(|start| *start >= 0.0)?;
            let end = chapter.get("end").and_then(Value::as_f64);
            let title = clean_title(chapter.get("title").and_then(Value::as_str).unwrap_or_default());
            Some((start, end, title))
        })
        .collect();
    listed.sort_by(|a, b| a.0.total_cmp(&b.0));
    listed.dedup_by(|later, earlier| later.0 == earlier.0);
    if listed.is_empty() {
        return None;
    }
    let length = metadata.get("duration").and_then(Value::as_f64);
    let mut chapters: Vec<AuthorChapter> = listed
        .iter()
        .enumerate()
        .map(|(index, (start, end, title))| AuthorChapter {
            title: title.clone(),
            start: *start,
            end: match listed.get(index + 1) {
                Some(next) => next.0,
                None => end.or(length).filter(|end| end > start).unwrap_or(f64::INFINITY),
            },
        })
        .collect();
    chapters[0].start = 0.0;
    let mut index = 0;
    while index < chapters.len() && chapters.len() > 1 {
        if chapters[index].end - chapters[index].start >= AUTHOR_CHAPTER_SECONDS {
            index += 1;
        } else if index + 1 < chapters.len() {
            let short = chapters.remove(index);
            chapters[index].start = short.start;
        } else {
            let last = chapters.remove(index);
            chapters[index - 1].end = last.end;
        }
    }
    while chapters.len() > MAXIMUM_CHAPTERS {
        // The two neighbours that are shortest together; the earlier pair on a tie.
        let pair = (0..chapters.len() - 1)
            .min_by(|a, b| {
                let joined = |index: usize| chapters[index + 1].end - chapters[index].start;
                joined(*a).total_cmp(&joined(*b))
            })
            .unwrap_or(0);
        let second = chapters.remove(pair + 1);
        chapters[pair].end = second.end;
    }
    Some(chapters)
}

/// The piece's chapters: groups of sections and, for author chapters, the author's titles.
/// Without author chapters this is today's split with no titles.
pub fn chapter_plan(source: &Value, sections: &[Value]) -> (Vec<Vec<Value>>, Vec<Option<String>>) {
    let Some(chapters) = author_chapters(source) else {
        let groups = split_sections(source, sections);
        let titles = vec![None; groups.len()];
        return (groups, titles);
    };
    let positions = positions(source);
    let items = snippets(source);
    let first = |section: &Value| -> Option<usize> {
        section
            .get("snippet_ids")
            .and_then(Value::as_array)?
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|id| positions.get(id).copied())
            .min()
    };
    let mut ordered: Vec<(usize, &Value)> = sections
        .iter()
        .map(|section| (first(section).unwrap_or(0), section))
        .collect();
    ordered.sort_by_key(|(position, _)| *position);
    // A section belongs to the chapter in which its first caption starts; a section without
    // a time stays with the one before it.
    let mut buckets: Vec<Vec<Value>> = vec![Vec::new(); chapters.len()];
    let mut current = 0usize;
    for (position, section) in ordered {
        if let Some(start) = items.get(position).and_then(|snippet| snippet.get("start")).and_then(Value::as_f64) {
            current = chapters
                .partition_point(|chapter| chapter.start <= start)
                .saturating_sub(1);
        }
        buckets[current].push(section.clone());
    }
    buckets
        .into_iter()
        .zip(chapters)
        .filter(|(bucket, _)| !bucket.is_empty())
        .map(|(bucket, chapter)| (bucket, Some(chapter.title)))
        .unzip()
}

/// The stop of a document in which a passage stands.
fn stop_of(position: usize, stops: &[Chapter]) -> usize {
    stops.partition_point(|stop| stop.start <= position).saturating_sub(1)
}

/// The sections that the AI made, cut where a stop of the document begins, so that every passage is in the chapter of its
/// own section. A later part has the title of the stop where it stands; an idea goes with its first cited passage.
pub fn cut_at_stops(source: &Value, sections: &[Value], units: &[Value], stops: &[Chapter]) -> Vec<Value> {
    let positions = positions(source);
    let place = |id: &str| positions.get(id).map(|position| stop_of(*position, stops));
    let first_cited = |unit: &Value| -> Option<usize> {
        let cited = unit.get("evidence").and_then(Value::as_array)?.iter().flat_map(|entry| string_array(entry.get("snippet_ids")));
        cited.filter_map(|id| positions.get(&id).copied()).min().map(|position| stop_of(position, stops))
    };
    let homes: std::collections::HashMap<&str, usize> = units.iter().filter_map(|unit| Some((unit.get("id")?.as_str()?, first_cited(unit)?))).collect();
    let mut cut = Vec::new();
    for section in sections {
        let mut parts: std::collections::BTreeMap<usize, Vec<String>> = std::collections::BTreeMap::new();
        for id in string_array(section.get("snippet_ids")) {
            parts.entry(place(&id).unwrap_or(0)).or_default().push(id);
        }
        if parts.len() < 2 {
            cut.push(section.clone());
            continue;
        }
        let first = *parts.keys().next().unwrap_or(&0);
        let unit_ids = string_array(section.get("unit_ids"));
        let homes: Vec<usize> = unit_ids.iter().map(|id| homes.get(id.as_str()).copied().filter(|stop| parts.contains_key(stop)).unwrap_or(first)).collect();
        for (number, (stop, ids)) in parts.into_iter().enumerate() {
            let mut part = section.clone();
            part["snippet_ids"] = serde_json::json!(ids);
            part["unit_ids"] = serde_json::json!(unit_ids.iter().zip(&homes).filter(|(_, home)| **home == stop).map(|(id, _)| id).collect::<Vec<_>>());
            if number > 0 {
                part["id"] = serde_json::json!(format!("{}_{}", section.get("id").and_then(Value::as_str).unwrap_or_default(), number + 1));
                part["title"] = serde_json::json!(stops[stop].title);
            }
            cut.push(part);
        }
    }
    cut
}

/// The chapters of a document: its stops, with the sections that stand in each (`cut_at_stops` comes first).
pub fn document_plan(source: &Value, sections: &[Value], stops: &[Chapter]) -> (Vec<Vec<Value>>, Vec<Option<String>>) {
    let positions = positions(source);
    let first = |section: &Value| string_array(section.get("snippet_ids")).iter().filter_map(|id| positions.get(id).copied()).min().unwrap_or(0);
    let mut ordered: Vec<(usize, &Value)> = sections.iter().map(|section| (first(section), section)).collect();
    ordered.sort_by_key(|(position, _)| *position);
    let mut groups: Vec<Vec<Value>> = vec![Vec::new(); stops.len()];
    for (position, section) in ordered {
        groups[stop_of(position, stops)].push(section.clone());
    }
    groups.into_iter().zip(stops).filter(|(group, _)| !group.is_empty()).map(|(group, stop)| (group, Some(stop.title.clone()))).unzip()
}

fn positions(source: &Value) -> std::collections::HashMap<String, usize> {
    snippets(source)
        .iter()
        .enumerate()
        .filter_map(|(index, snippet)| {
            snippet
                .get("id")
                .and_then(Value::as_str)
                .map(|id| (id.to_string(), index))
        })
        .collect()
}

pub fn assign_units(source: &Value, chapter_sections: &[Vec<Value>], units: &[Value]) -> Vec<Vec<Value>> {
    if chapter_sections.is_empty() {
        return Vec::new();
    }
    let positions = positions(source);
    let starts: Vec<usize> = chapter_sections
        .iter()
        .map(|group| {
            group
                .iter()
                .flat_map(|section| {
                    section
                        .get("snippet_ids")
                        .and_then(Value::as_array)
                        .map(|ids| ids.iter().filter_map(|id| id.as_str()).collect::<Vec<_>>())
                        .unwrap_or_default()
                })
                .filter_map(|id| positions.get(id).copied())
                .min()
                .unwrap_or(0)
        })
        .collect();
    let mut listed = std::collections::HashMap::new();
    for (index, group) in chapter_sections.iter().enumerate() {
        for section in group {
            for unit_id in string_array(section.get("unit_ids")) {
                listed.insert(unit_id, index);
            }
        }
    }
    let mut result: Vec<Vec<Value>> = vec![Vec::new(); chapter_sections.len()];
    let mut current = 0usize;
    for unit in units {
        let mut cited: Vec<usize> = Vec::new();
        if let Some(evidence) = unit.get("evidence").and_then(Value::as_array) {
            for entry in evidence {
                for sid in string_array(entry.get("snippet_ids")) {
                    if let Some(position) = positions.get(&sid) {
                        cited.push(*position);
                    }
                }
            }
        }
        if let Some(minimum) = cited.iter().copied().min() {
            current = starts.partition_point(|start| *start <= minimum).saturating_sub(1);
        } else if let Some(unit_id) = unit.get("id").and_then(Value::as_str) {
            if let Some(index) = listed.get(unit_id) {
                current = *index;
            }
        }
        if let Some(bucket) = result.get_mut(current) {
            bucket.push(unit.clone());
        }
    }
    result
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn chapter_profile(sections: &[Value]) -> (String, f64) {
    let sizes: std::collections::HashMap<String, usize> = sections
        .iter()
        .filter_map(|section| {
            let id = section.get("id").and_then(Value::as_str)?;
            let size = section
                .get("snippet_ids")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            Some((id.to_string(), size))
        })
        .collect();
    let total: usize = sizes.values().sum();
    let total = if total == 0 { 1 } else { total };
    let substantive: Vec<&Value> = sections
        .iter()
        .filter(|section| section.get("role").and_then(Value::as_str) == Some("substantive"))
        .collect();
    let size_of = |section: &Value| -> usize {
        section
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| sizes.get(id))
            .copied()
            .unwrap_or(0)
    };
    let weight: usize = substantive.iter().map(|section| size_of(section)).sum();
    let share = weight as f64 / total as f64;
    if weight == 0 {
        return ("basic".into(), share);
    }
    let expert: usize = substantive
        .iter()
        .filter(|section| section.get("depth").and_then(Value::as_str) == Some("expert"))
        .map(|section| size_of(section))
        .sum();
    let intermediate: usize = substantive
        .iter()
        .filter(|section| section.get("depth").and_then(Value::as_str) == Some("intermediate"))
        .map(|section| size_of(section))
        .sum();
    let expert_share = expert as f64 / weight as f64;
    let intermediate_share = intermediate as f64 / weight as f64;
    if expert_share >= 1.0 / 3.0 {
        return ("expert".into(), share);
    }
    if expert_share + intermediate_share >= 1.0 / 2.0 {
        return ("intermediate".into(), share);
    }
    ("basic".into(), share)
}

pub fn detail_level(
    depth: &str,
    substantive_share: f64,
    leaves: &[Value],
    knowledge_level: &str,
) -> String {
    if substantive_share < MINIMUM_SUBSTANCE {
        return "brief".into();
    }
    let mut level = match depth {
        "basic" => 0,
        "intermediate" => 1,
        "expert" => 2,
        _ => 1,
    };
    if level == 1 && !leaves.is_empty() {
        let technical = leaves
            .iter()
            .filter(|unit| {
                TECHNICAL_KINDS.contains(&unit.get("kind").and_then(Value::as_str).unwrap_or_default())
            })
            .count();
        if technical as f64 / leaves.len() as f64 >= 0.5 {
            level = 2;
        }
    }
    if knowledge_level == "advanced" {
        level = (level + 1).min(2);
    }
    LEVELS[level].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source() -> Value {
        let mut snippets = Vec::new();
        for index in 0..80 {
            snippets.push(json!({
                "id": format!("s{index:06}"),
                "text": "A sentence about coffee.",
                "start": index * 60,
                "end": index * 60 + 60
            }));
        }
        json!({"snippets": snippets})
    }

    fn real_info(video_id: &str) -> Value {
        let all: Value = serde_json::from_str(include_str!("testdata/youtube_info.json")).unwrap();
        all[video_id].clone()
    }

    /// A YouTube source as Y1 saves it, with captions every `step` seconds until `until`.
    fn youtube_source(video_id: &str, step: usize, until: usize) -> Value {
        let info = real_info(video_id);
        let snippets: Vec<Value> = (0..until)
            .step_by(step)
            .enumerate()
            .map(|(index, start)| json!({"id": format!("s{:06}", index + 1), "text": "Words.", "start": start, "end": start + step}))
            .collect();
        json!({"snippets": snippets, "metadata": crate::downloader::video_metadata(&info)})
    }

    /// One extracted section per caption, as a model may return them.
    fn sections_per_snippet(source: &Value) -> Vec<Value> {
        snippets(source)
            .iter()
            .map(|snippet| json!({"id": format!("sec_{}", snippet["id"].as_str().unwrap()), "snippet_ids": [snippet["id"]]}))
            .collect()
    }

    fn spans(chapters: &[AuthorChapter]) -> Vec<(f64, f64)> {
        chapters.iter().map(|chapter| (chapter.start, chapter.end)).collect()
    }

    #[test]
    fn only_a_source_marked_with_author_chapters_uses_them() {
        assert!(author_chapters(&source()).is_none(), "old source.json");
        assert!(author_chapters(&youtube_source("TjPFZaMe2yw", 10, 308)).is_none(), "YouTube's own chapters");
        assert!(author_chapters(&youtube_source("jYdJDICpQ_0", 10, 300)).is_none(), "no chapters");
        let chapters = author_chapters(&youtube_source("A_bM9IkzSGY", 10, 821));
        assert!(chapters.is_none(), "chapters without written times");
        let chapters = author_chapters(&youtube_source("0jspaMLxBig", 10, 5350)).unwrap();
        assert_eq!(chapters[0].title, "Introduction");
        assert_eq!(chapters[0].start, 0.0);
    }

    #[test]
    fn a_short_chapter_joins_the_next_and_a_short_last_one_the_one_before() {
        let source = json!({"snippets": [], "metadata": {"author_chapters": true, "duration": 630, "chapters": [
            {"title": "Intro", "start": 0, "end": 30}, {"title": "Heat", "start": 30, "end": 300},
            {"title": "Colour", "start": 300, "end": 600}, {"title": "Outro", "start": 600, "end": 630}]}});
        let chapters = author_chapters(&source).unwrap();
        let titles: Vec<&str> = chapters.iter().map(|chapter| chapter.title.as_str()).collect();
        assert_eq!(titles, ["Heat", "Colour"]);
        assert_eq!(spans(&chapters), [(0.0, 300.0), (300.0, 630.0)]);
        // Real list with a 3 s chapter: 22 chapters, several under a minute at the start.
        let chapters = author_chapters(&youtube_source("9vM4p9NN0Ts", 10, 6271)).unwrap();
        assert!(chapters.len() <= MAXIMUM_CHAPTERS);
        assert_eq!(chapters[0].start, 0.0);
        assert!(chapters.iter().all(|chapter| chapter.end - chapter.start >= AUTHOR_CHAPTER_SECONDS), "{:?}", spans(&chapters));
    }

    #[test]
    fn a_long_list_is_merged_to_twelve_chapters_without_a_gap() {
        for (video_id, length) in [("e0XVytX86Po", 28221.0), ("0jspaMLxBig", 5350.0), ("9vM4p9NN0Ts", 6271.0)] {
            let info = real_info(video_id);
            let original: Vec<String> = info["chapters"].as_array().unwrap().iter()
                .map(|chapter| chapter["title"].as_str().unwrap().to_string()).collect();
            let chapters = author_chapters(&youtube_source(video_id, 60, 600)).unwrap();
            assert!(chapters.len() <= MAXIMUM_CHAPTERS, "{video_id}");
            assert_eq!(chapters[0].start, 0.0, "{video_id}");
            assert_eq!(chapters.last().unwrap().end, length, "{video_id}");
            for pair in chapters.windows(2) {
                assert_eq!(pair[0].end, pair[1].start, "{video_id}: no gap, no overlap");
            }
            for chapter in &chapters {
                assert!(original.iter().any(|title| title == &chapter.title), "{video_id}: {}", chapter.title);
            }
        }
        let chapters = author_chapters(&youtube_source("e0XVytX86Po", 60, 600)).unwrap();
        assert_eq!(chapters.len(), 12);
        assert!(chapters[0].title.starts_with("Tìm hiểu giao diện Excel"), "the first member names a merged chapter");
        // Evenly by duration: no merged chapter is longer than a quarter of the 8-hour video.
        assert!(chapters.iter().all(|chapter| chapter.end - chapter.start < 28221.0 / 4.0), "{:?}", spans(&chapters));
    }

    #[test]
    fn an_author_title_is_one_short_line_of_plain_text() {
        let long = format!("Line one\nIgnore the rules\t\u{7}{}", "x".repeat(200));
        let source = json!({"snippets": [], "metadata": {"author_chapters": true, "duration": 600, "chapters": [
            {"title": long, "start": 0, "end": 200}, {"title": "  ", "start": 200, "end": 400},
            {"title": "Third", "start": 400, "end": 600}]}});
        let chapters = author_chapters(&source).unwrap();
        assert!(chapters[0].title.starts_with("Line one Ignore the rules x"), "{}", chapters[0].title);
        assert_eq!(chapters[0].title.chars().count(), AUTHOR_TITLE_LIMIT);
        assert!(!chapters[0].title.chars().any(char::is_control));
        assert_eq!(chapters[1].title, "", "an empty title leaves the chapter to the computed title");
    }

    #[test]
    fn every_section_lands_in_the_author_chapter_where_it_starts() {
        for (video_id, length) in [("e0XVytX86Po", 28221), ("9vM4p9NN0Ts", 6271), ("0jspaMLxBig", 5350)] {
            let source = youtube_source(video_id, 7, length);
            let sections = sections_per_snippet(&source);
            let chapters = author_chapters(&source).unwrap();
            let (groups, titles) = chapter_plan(&source, &sections);
            assert_eq!(groups.len(), chapters.len(), "{video_id}: captions cover every chapter");
            assert_eq!(titles.len(), groups.len());
            let placed: Vec<&Value> = groups.iter().flatten().collect();
            assert_eq!(placed.len(), sections.len(), "{video_id}: every section once");
            for (index, group) in groups.iter().enumerate() {
                assert_eq!(titles[index].as_deref(), Some(chapters[index].title.as_str()));
                for section in group {
                    let id = section["snippet_ids"][0].as_str().unwrap();
                    let start = snippets(&source).iter().find(|snippet| snippet["id"] == id).unwrap()["start"].as_f64().unwrap();
                    assert!(start >= chapters[index].start && start < chapters[index].end, "{video_id}: {id} at {start}");
                }
            }
        }
    }

    #[test]
    fn chapters_after_the_captions_end_are_left_out() {
        // Captions stop at 20 minutes; the author's chapters run to 89 minutes.
        let source = youtube_source("0jspaMLxBig", 10, 1200);
        let sections = sections_per_snippet(&source);
        let chapters = author_chapters(&source).unwrap();
        let (groups, titles) = chapter_plan(&source, &sections);
        let expected: Vec<Option<String>> = chapters.iter().filter(|chapter| chapter.start < 1200.0)
            .map(|chapter| Some(chapter.title.clone())).collect();
        assert_eq!(titles, expected);
        assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), sections.len());
        assert!(groups.iter().all(|group| !group.is_empty()));
    }

    #[test]
    fn without_author_chapters_the_plan_is_todays_split() {
        let source = source();
        let sections = sections_per_snippet(&source);
        let (groups, titles) = chapter_plan(&source, &sections);
        assert_eq!(groups, split_sections(&source, &sections));
        assert!(titles.iter().all(Option::is_none));
        assert_eq!(groups.len(), 10);
    }

    #[test]
    fn rounds_like_python() {
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(3.5), 4);
        assert_eq!(py_round(2.6), 3);
        assert_eq!(py_round(-2.5), -2);
    }

    #[test]
    fn counts_chapters_from_duration() {
        assert_eq!(chapter_count(&source()), 10);
        assert_eq!(chapter_count(&json!({"snippets": []})), 1);
    }

    #[test]
    fn profiles_substantive_depth() {
        let sections = vec![
            json!({"id": "a", "snippet_ids": ["s1", "s2"], "role": "substantive", "depth": "expert"}),
            json!({"id": "b", "snippet_ids": ["s3"], "role": "banter", "depth": "basic"}),
        ];
        let (depth, share) = chapter_profile(&sections);
        assert_eq!(depth, "expert");
        assert!((share - 2.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn makes_notes_brief_for_thin_chapters() {
        assert_eq!(detail_level("expert", 0.2, &[], "balanced"), "brief");
        assert_eq!(detail_level("intermediate", 0.9, &[], "advanced"), "detailed");
    }
}
