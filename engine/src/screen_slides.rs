//! Screen slides of the lecture deck (task F5 of change `video-analysis`).
//!
//! A `detail` or a `new_idea` addition whose items were read from a table, a chart or a big number on the
//! video's screen gets its own slide right after the slide of its idea. The slide shows the label "From the
//! screen, mm:ss", the whole original frame (the proof) and the printed figures as text, as stored.
//!
//! What the slide never does:
//!  - It never draws a chart from read values: the frame is the chart.
//!  - It draws a table only when every cell of the frame's table is among the stored items (the addition cites
//!    them all); otherwise the cited lines are a plain list and the frame is the table (decision F4).
//!  - It never changes for an `evidence` addition, and never shows a struck-out, rejected or uncertain item,
//!    because none is ever stored in an addition.
//!  - It never shows text that did not come from the stored addition, and sets every stored string as escaped text.
//!  - It does not keep text without its picture: an addition whose frame is not kept stays on the page, with its
//!    note, and has no slide.
//!
//! The slide has the size limits of every slide: a title and a count of lines that fit the 1280x720 canvas. An
//! addition that does not fit is left off the deck and stays on the page. A deck holds at most `MAX_SLIDES` of
//! these slides, so that the pictures do not grow the file without a limit.

use std::collections::HashMap;

use serde_json::Value;

use crate::deck;
use crate::renderer::{clock, escape, time_link};
use crate::screen_additions::ADDITIONS_FIELD;
use crate::screen_frames::FRAMES_KEY;

/// The kinds of snippet whose additions get a slide. A text or an "other" snippet is not a slide.
pub const KINDS: [&str; 3] = ["table", "chart", "big_number"];
/// Most screen slides in one deck.
pub const MAX_SLIDES: usize = 12;
/// Most lines of printed text on one slide, as the budget counts them.
pub const MAX_LINES: usize = 12;
/// Characters that one line holds in the printed text column (a cell of a table holds fewer).
const LINE_CHARS: f64 = 30.0;
const TITLE_CHARS: f64 = 60.0;

/// One screen slide and the slide of the lecture that it follows: `(part, position)` in the lecture's plan.
pub struct Planned {
    pub after: (usize, usize),
    pub slide: deck::Slide,
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A picture the app made: a JPEG data URI of the base64 alphabet only. A frame is data from the folder, not from a
/// reading, but the slide still refuses anything else before it writes it into an attribute.
fn picture(uri: &Value) -> Option<&str> {
    let uri = uri.as_str()?;
    let body = uri.strip_prefix("data:image/jpeg;base64,")?;
    (!body.is_empty() && body.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))).then_some(uri)
}

fn lines(characters: usize, per_line: f64) -> usize {
    ((characters as f64 / per_line).ceil() as usize).max(1)
}

fn item_characters(item: &Value) -> usize {
    string(item, "label").chars().count() + string(item, "text").chars().count() + 2
}

/// The screen slides of the deck, in the order of the stored additions. `source` carries the frames (in memory)
/// and the screen track; `lecture` is the plan whose slides they follow. A release copy has no note about how the text
/// was read (`release_copy`).
pub fn plan(source: &Value, knowledge: &Value, lecture: &Value, release: bool) -> Vec<Planned> {
    let additions = list(knowledge, ADDITIONS_FIELD);
    if additions.is_empty() {
        return Vec::new();
    }
    let vi = string(knowledge, "language") == "vi";
    let video_id = source.get("video_id").and_then(Value::as_str);
    let frames = source.get(FRAMES_KEY);
    let snippets: HashMap<&str, &Value> = list(source, crate::screen::SCREEN_TRACK)
        .iter()
        .filter_map(|snippet| Some((snippet.get("id")?.as_str()?, snippet)))
        .collect();
    let titles: HashMap<&str, &str> = list(knowledge, "units")
        .iter()
        .filter_map(|unit| Some((unit.get("id")?.as_str()?, unit.get("title")?.as_str()?)))
        .collect();
    let mut planned = Vec::new();
    for addition in additions {
        if planned.len() >= MAX_SLIDES {
            break;
        }
        let kind = string(addition, "kind");
        if kind != "detail" && kind != "new_idea" {
            continue;
        }
        let Some(snippet) = snippets.get(string(addition, "screen_id")) else { continue };
        if !KINDS.contains(&string(snippet, "kind")) {
            continue;
        }
        let Some(uri) = frames.and_then(|frames| frames.get(string(addition, "screen_id"))).and_then(picture) else { continue };
        let Some((after, hidden)) = anchor(lecture, string(addition, "unit_id")) else { continue };
        let idea = titles.get(string(addition, "unit_id")).copied().unwrap_or_default();
        if let Some(slide) = build(addition, snippet, uri, idea, video_id, vi, hidden, release) {
            planned.push(Planned { after, slide });
        }
    }
    planned
}

/// The last slide of the plan that teaches the idea, and whether the presenter hid it. A slide of the idea is one
/// that cites it. An idea that no slide cites has no screen slide: the addition stays on the page. The short version
/// at the front of the deck is left out: a frame of the video belongs with the chapter that explains it.
fn anchor(lecture: &Value, unit_id: &str) -> Option<((usize, usize), bool)> {
    let mut found = None;
    let front = usize::from(crate::models::has_summary(lecture));
    for (part, item) in list(lecture, "parts").iter().enumerate().skip(front) {
        for (position, slide) in list(item, "slides").iter().enumerate() {
            if list(slide, "unit_ids").iter().any(|id| id.as_str() == Some(unit_id)) {
                found = Some(((part, position), slide.get("hidden").and_then(Value::as_bool).unwrap_or(false)));
            }
        }
    }
    found
}

/// Whether the stored items are every cell of the frame's table: the addition cites all of its items.
fn complete_table(addition: &Value, snippet: &Value) -> bool {
    string(snippet, "kind") == "table" && list(addition, "items").len() == list(snippet, "items").len()
}

#[allow(clippy::too_many_arguments)]
fn build(addition: &Value, snippet: &Value, uri: &str, idea: &str, video_id: Option<&str>, vi: bool, hidden: bool, release: bool) -> Option<deck::Slide> {
    let items = list(addition, "items");
    if items.is_empty() {
        return None;
    }
    let second = addition.get("second").and_then(Value::as_f64).unwrap_or_default();
    let when = clock(second);
    let title = match (string(addition, "kind"), string(addition, "title")) {
        ("new_idea", printed) if !printed.trim().is_empty() => printed,
        _ => idea,
    };
    if title.trim().is_empty() || !deck::fits(&[deck::Text::plain(title)], TITLE_CHARS) {
        return None;
    }
    let big = string(snippet, "kind") == "big_number";
    let table = complete_table(addition, snippet);
    let labelled = items.iter().any(|item| !string(item, "label").is_empty());
    // The size budget: the lines of the printed text, as they wrap. A table cell holds a little less than a line of a list.
    let mut budget = 0;
    let mut text = String::new();
    if big {
        for item in items {
            budget += 2 * lines(item_characters(item), 18.0) + 1;
            text.push_str(&format!(
                r#"<p class="screen-slide-big">{}</p>{}{}"#,
                escape(string(item, "text")),
                match string(item, "label") {
                    "" => String::new(),
                    label => format!(r#"<p class="screen-slide-label">{}</p>"#, escape(label)),
                },
                qualifiers(item)
            ));
        }
    } else if table {
        text.push_str(r#"<table class="screen-slide-table"><tbody>"#);
        for item in items {
            budget += lines(item_characters(item), LINE_CHARS - 6.0) + string_list(item).len();
            text.push_str("<tr>");
            if labelled {
                text.push_str(&format!(r#"<th scope="row">{}</th>"#, escape(string(item, "label"))));
            }
            text.push_str(&format!("<td>{}{}</td></tr>", escape(string(item, "text")), qualifiers(item)));
        }
        text.push_str("</tbody></table>");
    } else {
        text.push_str(r#"<ul class="screen-slide-list">"#);
        for item in items {
            budget += lines(item_characters(item), LINE_CHARS) + string_list(item).len();
            let label = match string(item, "label") {
                "" => String::new(),
                label => format!(r#"<span class="screen-slide-key">{}</span> "#, escape(label)),
            };
            text.push_str(&format!("<li>{label}{}{}</li>", escape(string(item, "text")), qualifiers(item)));
        }
        text.push_str("</ul>");
    }
    // The differences, in neutral words: the first two on the slide, all of them in the presenter's notes.
    let differences: Vec<String> = list(addition, "differences").iter().map(|difference| sentence(items, difference, vi)).collect();
    for note in differences.iter().take(2) {
        budget += lines(note.chars().count(), 44.0);
        text.push_str(&format!(r#"<p class="screen-slide-note">{}</p>"#, escape(note)));
    }
    if budget > MAX_LINES {
        return None;
    }
    let alt = if vi { format!("Khung hình gốc tại {when}") } else { format!("Original frame at {when}") };
    let caption = if vi { format!("Toàn bộ khung hình gốc, {when}") } else { format!("The whole original frame, {when}") };
    let content = format!(
        r#"<div class="screen-slide"><div class="screen-slide-text">{text}</div><figure class="screen-slide-frame"><img src="{uri}" alt="{}"><figcaption>{}</figcaption></figure></div>"#,
        escape(&alt),
        escape(&caption)
    );
    let mut notes = String::new();
    if !release {
        let read = if vi {
            "Chữ trên slide này do phần mềm đọc từ khung hình gốc và có thể sai (ví dụ mất dấu thanh hoặc sai một chữ số). Hãy đối chiếu với khung hình bên cạnh."
        } else {
            "The text on this slide was read from the original frame by software and can hold mistakes (a lost tone mark, a wrong digit). Check it against the frame beside it."
        };
        notes.push_str(&format!("<p>{}</p>", escape(read)));
    }
    for note in &differences {
        notes.push_str(&format!("<p>{}</p>", escape(note)));
    }
    Some(deck::Slide {
        kind: "screen".to_string(),
        title: title.to_string(),
        eyebrow: escape(if vi { format!("Từ màn hình, {when}") } else { format!("From the screen, {when}") }),
        marks: String::new(),
        content,
        heading: deck::Slide::heading(title),
        notes,
        footer: time_link(video_id, second),
        choices: None,
        at: String::new(),
        hidden,
        untitled: false,
        layout: None,
        variant: None,
    })
}

fn string_list(item: &Value) -> Vec<&str> {
    list(item, "qualifiers").iter().filter_map(Value::as_str).collect()
}

fn qualifiers(item: &Value) -> String {
    string_list(item).iter().map(|note| format!(r#"<span class="screen-slide-qualifier">{}</span>"#, escape(note))).collect()
}

/// "The speaker says 36 g at 7:00; the slide prints 37 g at 7:04." and its Vietnamese. Both values, both times;
/// no word says which is right. The label of the item leads, as on the page.
fn sentence(items: &[Value], difference: &Value, vi: bool) -> String {
    let unit = match string(difference, "unit") {
        "" => String::new(),
        unit => format!(" {unit}"),
    };
    let label = items
        .iter()
        .find(|item| item.get("index") == difference.get("item_index"))
        .map(|item| string(item, "label"))
        .filter(|label| !label.is_empty())
        .map(|label| format!("{label}: "))
        .unwrap_or_default();
    let (caption, screen) = (&difference["caption"], &difference["screen"]);
    let time = |value: &Value, key: &str| clock(value.get(key).and_then(Value::as_f64).unwrap_or_default());
    if vi {
        format!(
            "{label}Người nói nêu {}{unit} lúc {}; slide in {}{unit} lúc {}.",
            string(caption, "value"),
            time(caption, "from_s"),
            string(screen, "value"),
            time(screen, "second")
        )
    } else {
        format!(
            "{label}The speaker says {}{unit} at {}; the slide prints {}{unit} at {}.",
            string(caption, "value"),
            time(caption, "from_s"),
            string(screen, "value"),
            time(screen, "second")
        )
    }
}
