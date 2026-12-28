//! Slide layout choices and rotation for lecture decks.
//!
//! Port of `distill/deck_layouts.py`: the model writes content only, this module
//! lists the layout-library forms that fit it, and `arrange` rotates layouts and
//! variants so a deck never repeats the same frame twice in a row.

use std::collections::{HashMap, HashSet};

pub const VARIANTS: [u8; 4] = [1, 2, 3, 4];
pub const ROOM: f64 = 1.25;
const ACCENTS: [&str; 5] = [
    "accent-left",
    "accent-right-fit",
    "accent-top",
    "accent-right",
    "accent-left-fit",
];

/// A place in the saved records that a person may change in the deck editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub field: String,
    pub limit: usize,
    pub start: usize,
    pub whole: bool,
}

/// Slide text, with its place in the saved records when the deck is edited.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub value: String,
    pub edit: Option<Edit>,
}

impl Text {
    pub fn plain(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            edit: None,
        }
    }

    pub fn editable(value: impl Into<String>, field: impl Into<String>, limit: usize) -> Self {
        Self {
            value: value.into(),
            edit: Some(Edit {
                field: field.into(),
                limit,
                start: 0,
                whole: true,
            }),
        }
    }

    /// A piece of this text that keeps its character span in the whole.
    fn cut(&self, start: usize, end: usize) -> Self {
        let chars: Vec<char> = self.value.chars().collect();
        let start = start.min(chars.len());
        let end = end.min(chars.len());
        let value: String = chars[start..end].iter().collect();
        Self {
            value,
            edit: self.edit.as_ref().map(|edit| Edit {
                field: edit.field.clone(),
                limit: edit.limit,
                start: edit.start + start,
                whole: false,
            }),
        }
    }
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        &self.value
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.value)
    }
}

impl From<&str> for Text {
    fn from(value: &str) -> Self {
        Text::plain(value)
    }
}

impl From<String> for Text {
    fn from(value: String) -> Self {
        Text::plain(value)
    }
}

/// Escaped slide text. Editable text is marked with its place, so edit mode can change it.
pub fn slide_text(text: &Text) -> String {
    let escaped = crate::renderer::escape(&text.value);
    let Some(edit) = &text.edit else {
        return escaped;
    };
    if text.value.is_empty() {
        return escaped;
    }
    let place = if edit.whole {
        format!(r#" data-limit="{}""#, edit.limit)
    } else {
        format!(
            r#" data-span="{}:{}""#,
            edit.start,
            edit.start + text.value.chars().count()
        )
    };
    format!(r#"<span data-field="{}"{place}>{escaped}</span>"#, edit.field)
}

pub struct Column {
    pub heading: Text,
    pub points: Vec<Text>,
}

pub struct Entry {
    pub label: Text,
    pub text: Text,
}

pub struct Choice {
    pub layout: String,
    pub variants: Vec<u8>,
    pub content: String,
}

pub struct Slide {
    pub kind: String,
    pub title: String,
    pub eyebrow: String,
    pub marks: String,
    pub content: String,
    pub heading: String,
    pub notes: String,
    pub footer: String,
    pub choices: Option<Vec<Choice>>,
    pub at: String,
    pub hidden: bool,
    /// The presented slide shows no heading: a person removed its title (AC-S1).
    pub untitled: bool,
    pub layout: Option<String>,
    pub variant: Option<u8>,
}

impl Slide {
    pub fn heading(title: &str) -> String {
        format!(r#"<h2 data-part="0">{}</h2>"#, crate::renderer::escape(title))
    }

    pub fn heading_text(title: &Text) -> String {
        format!(r#"<h2 data-part="0">{}</h2>"#, slide_text(title))
    }
}

/// One kind of text block on the summary slide, as the size budget counts it.
pub struct Block {
    /// Characters that one line holds (a line is counted whole: 1 to this many characters is one line).
    pub chars_per_line: f64,
    /// Height of one line, px.
    pub line: f64,
    /// Space the block adds once (margins, padding, rules), px.
    pub extra: f64,
}

/// The size budget that splits a long summary slide ("What to remember") in two (change slide-overflow, spec
/// point 3). The app estimates, without a browser, the height that the whole summary needs and splits it when the
/// estimate is over the area: slide A keeps the conclusion, slide B the takeaways. The caveats of the conclusion are
/// in the presenter notes (change slide-face-notes); only the line that says they are there counts.
///
/// The estimate is set at the middle text level (`dense`) of the summary's usual layout (bullets, variant 1, text
/// 1134 px wide): the deck may still fall back to the smallest level (`denser`, 20 px) when the estimate is short by
/// a line or two, but a summary is never planned to need it, because the smallest text is hard to read in a room
/// (decisions S1 and S3). Measured in Chromium on the real summaries of runs 3, 5 and 6 at `dense` (lines, line
/// heights and spaces read from the drawn slide): conclusion 24.84/31.8 px, 5 to 6 lines for 462 to 529 characters;
/// takeaway rows 23/31.74 px with 11 px padding above and below and a 2 px rule; the line about the caveats 20/27.6
/// px with 14 px above it. The estimate counts a line of 100 to 103 characters as two, so it errs on the high side.
/// B fits at `dense` (463, 408, 408 px in 482 px). The summaries of the short fixture decks are near 250 px and stay
/// one slide.
pub struct RecapBudget {
    /// The content area at `dense`, px.
    pub area: f64,
    pub conclusion: Block,
    pub takeaway: Block,
    /// The one line that says the conclusion has caveats, with the space above it, px.
    pub flag: f64,
    /// The rule under the last takeaway, px.
    pub list_end: f64,
}

pub const RECAP_BUDGET: RecapBudget = RecapBudget {
    area: 482.0,
    conclusion: Block { chars_per_line: 95.0, line: 31.8, extra: 22.0 },
    takeaway: Block { chars_per_line: 96.0, line: 31.74, extra: 24.0 },
    flag: 41.6,
    list_end: 2.0,
};

/// The estimated height, px, of the whole summary at `dense` (see RECAP_BUDGET). `flagged`: the conclusion has caveats.
pub fn recap_height(conclusion: &str, takeaways: &[Text], flagged: bool) -> f64 {
    let budget = &RECAP_BUDGET;
    let block = |kind: &Block, text: &str| {
        let lines = (text.chars().count() as f64 / kind.chars_per_line).ceil().max(1.0);
        lines * kind.line + kind.extra
    };
    let mut height = block(&budget.conclusion, conclusion);
    height += takeaways.iter().map(|value| block(&budget.takeaway, value)).sum::<f64>();
    if !takeaways.is_empty() {
        height += budget.list_end;
    }
    if flagged {
        height += budget.flag;
    }
    height
}

/// Whether the summary is over its size budget and becomes two slides.
pub fn recap_splits(conclusion: &str, takeaways: &[Text], flagged: bool) -> bool {
    recap_height(conclusion, takeaways, flagged) > RECAP_BUDGET.area
}

pub fn fits(values: &[Text], limit: f64) -> bool {
    values
        .iter()
        .all(|value| value.chars().count() as f64 <= limit * ROOM)
}

fn lower(variants: &[u8]) -> Vec<u8> {
    variants.to_vec()
}

fn choice(layout: &str, variants: &[u8], content: String) -> Choice {
    Choice {
        layout: layout.to_string(),
        variants: lower(variants),
        content,
    }
}

fn part(index: usize) -> String {
    let mut out = format!(r#" data-part="{}""#, (index + 1).min(6));
    if index > 0 {
        out.push_str(" data-build");
    }
    out
}

pub fn items(values: &[Text], cls: &str, tag: &str, raw: bool) -> String {
    let mut out = format!(r#"<{tag} class="{cls}">"#);
    for (index, value) in values.iter().enumerate() {
        out.push_str(&format!(
            "<li{}>{}</li>",
            part(index),
            if raw { value.value.clone() } else { slide_text(value) }
        ));
    }
    out.push_str(&format!("</{tag}>"));
    out
}

fn plain(values: &[Text]) -> String {
    if values.len() == 1 {
        return format!("<p>{}</p>", slide_text(&values[0]));
    }
    let mut out = String::from("<ul>");
    for value in values {
        out.push_str(&format!("<li>{}</li>", slide_text(value)));
    }
    out.push_str("</ul>");
    out
}

fn cols(blocks: &[(Option<Text>, String)]) -> String {
    let mut out = String::from(r#"<div class="cols">"#);
    for (index, (head, body)) in blocks.iter().enumerate() {
        out.push_str(&format!("<div class=\"col\"{}>", part(index)));
        if let Some(head) = head {
            out.push_str(&format!("<h3>{}</h3>", slide_text(head)));
        }
        out.push_str(body);
        out.push_str("</div>");
    }
    out.push_str("</div>");
    out
}

fn boxes(rows: &[(Text, Text)]) -> String {
    let mut out = String::from(r#"<ul class="boxes">"#);
    for (index, (head, text)) in rows.iter().enumerate() {
        out.push_str(&format!(
            "<li{}><h3>{}</h3><p>{}</p></li>",
            part(index),
            slide_text(head),
            slide_text(text)
        ));
    }
    out.push_str("</ul>");
    out
}

fn icons(rows: &[(Text, Text)]) -> String {
    let mut out = String::from(r#"<ul class="icons">"#);
    for (index, (head, text)) in rows.iter().enumerate() {
        out.push_str(&format!(
            r#"<li{}><span class="glyph" aria-hidden="true">{:02}</span><h3>{}</h3><p>{}</p></li>"#,
            part(index),
            index + 1,
            slide_text(head),
            slide_text(text)
        ));
    }
    out.push_str("</ul>");
    out
}

pub fn small_icons(values: &[Text]) -> String {
    let mut out = String::from(r#"<ul class="small-icons">"#);
    for (index, value) in values.iter().enumerate() {
        out.push_str(&format!(
            r#"<li{}><span class="glyph" aria-hidden="true">{:02}</span><p>{}</p></li>"#,
            part(index),
            index + 1,
            slide_text(value)
        ));
    }
    out.push_str("</ul>");
    out
}

pub fn timeline(rows: &[(Text, Option<Text>, Option<Text>)]) -> String {
    let mut out = String::from(r#"<ol class="timeline">"#);
    for (index, (when, head, text)) in rows.iter().enumerate() {
        out.push_str(&format!(
            "<li{}><time>{}</time>",
            part(index),
            slide_text(when)
        ));
        if let Some(head) = head {
            out.push_str(&format!("<h3>{}</h3>", slide_text(head)));
        }
        if let Some(text) = text {
            out.push_str(&format!("<p>{}</p>", slide_text(text)));
        }
        out.push_str("</li>");
    }
    out.push_str("</ol>");
    out
}

fn arrows(rows: &[(Text, Option<Text>)]) -> String {
    let mut out = String::from(r#"<ol class="arrows">"#);
    for (index, (head, text)) in rows.iter().enumerate() {
        out.push_str(&format!(
            "<li{}><h3>{}</h3>",
            part(index),
            slide_text(head)
        ));
        if let Some(text) = text {
            out.push_str(&format!("<p>{}</p>", slide_text(text)));
        }
        out.push_str("</li>");
    }
    out.push_str("</ol>");
    out
}

fn accent(label: &str, statement: &Text, rest: &[Text]) -> String {
    let mut body = String::new();
    if !rest.is_empty() {
        body.push_str("<ul>");
        for (index, value) in rest.iter().enumerate() {
            body.push_str(&format!(
                "<li{}>{}</li>",
                part(index + 1),
                slide_text(value)
            ));
        }
        body.push_str("</ul>");
    }
    format!(
        r#"<div class="accent" data-part="1"><p class="accent-label">{}</p><p class="accent-statement">{}</p></div><div class="body">{}</div>"#,
        crate::renderer::escape(label),
        slide_text(statement),
        body
    )
}

fn levels(rows: &[(Text, Text)]) -> String {
    let mut out = String::from(r#"<ol class="levels">"#);
    for (index, (head, text)) in rows.iter().enumerate() {
        out.push_str(&format!(
            r#"<li{}><span class="level-label">{}</span><span class="level-note">{}</span></li>"#,
            part(index),
            slide_text(head),
            slide_text(text)
        ));
    }
    out.push_str("</ol>");
    out
}

/// `text[start..end]` by code points, without surrounding whitespace.
fn trim(text: &Text, start: usize, end: usize) -> Text {
    let chars: Vec<char> = text.chars().collect();
    let end = end.min(chars.len());
    let start = start.min(end);
    let mut left = start;
    let mut right = end;
    while left < right && chars[left].is_whitespace() {
        left += 1;
    }
    while right > left && chars[right - 1].is_whitespace() {
        right -= 1;
    }
    text.cut(left, right)
}

pub(crate) fn labelled(text: &Text, limit: f64) -> Option<(Text, Text)> {
    let chars: Vec<char> = text.chars().collect();
    let colon = chars.iter().position(|character| *character == ':')?;
    let head = trim(text, 0, colon);
    let tail = trim(text, colon + 1, chars.len());
    if head.is_empty() || tail.is_empty() || head.chars().count() as f64 > limit {
        return None;
    }
    let last_digit = head.chars().last().map(|c| c.is_numeric()).unwrap_or(false);
    let first_digit = tail.chars().next().map(|c| c.is_numeric()).unwrap_or(false);
    if last_digit && first_digit {
        return None;
    }
    Some((head, tail))
}

fn pairs_of(values: &[Text], limit: f64) -> Option<Vec<(Text, Text)>> {
    let pairs: Vec<Option<(Text, Text)>> = values
        .iter()
        .map(|value| labelled(value, limit))
        .collect();
    if pairs.iter().all(Option::is_some) {
        Some(pairs.into_iter().flatten().collect())
    } else {
        None
    }
}

fn figure(label: &Text) -> Option<(Text, Text)> {
    let chars: Vec<char> = label.chars().collect();
    let mut index = 0;
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    if index < chars.len() && ['−', '-', '+'].contains(&chars[index]) {
        index += 1;
    }
    if index >= chars.len() || !chars[index].is_ascii_digit() {
        return None;
    }
    let start = index;
    while index < chars.len() && (chars[index].is_ascii_digit() || matches!(chars[index], '.' | ',' | ' ' | '\t')) {
        index += 1;
    }
    if index < chars.len() && (chars[index] == '–' || chars[index] == '-') {
        let mut after = index + 1;
        if after < chars.len() && chars[after].is_whitespace() {
            after += 1;
        }
        if after < chars.len() && chars[after].is_ascii_digit() {
            index = after + 1;
            while index < chars.len() && (chars[index].is_ascii_digit() || matches!(chars[index], '.' | ',')) {
                index += 1;
            }
        }
    }
    let value = trim(label, start, index);
    let unit = trim(label, index, chars.len());
    Some((value, unit))
}

/// A figure with the words before it, such as "gần 2/3" or "hơn 65 triệu tấn": the words, the value and the unit.
fn qualified(label: &Text) -> Option<(Option<Text>, Text, Text)> {
    if let Some((value, unit)) = figure(label) {
        return Some((None, value, unit));
    }
    let chars: Vec<char> = label.chars().collect();
    let digit = chars.iter().position(char::is_ascii_digit)?;
    let words = trim(label, 0, digit);
    if words.chars().count() > 12 || !words.chars().all(|character| character.is_alphabetic() || character == ' ') {
        return None;
    }
    let (value, unit) = figure(&label.cut(digit, chars.len()))?;
    Some((Some(words), value, unit))
}

fn number(value: &str) -> Option<f64> {
    value
        .replace(' ', "")
        .replace(',', ".")
        .replace('−', "-")
        .parse::<f64>()
        .ok()
}

/// Python's `format(value, "g")` for the percentages and counts a stats slide states.
fn format_g(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-4..6).contains(&exponent) {
        let text = format!("{:e}", value);
        return text.replace("e-", "e-0").replace("e5", "e+05");
    }
    let decimals = (5 - exponent).max(0) as usize;
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

fn dedupe(choices: Vec<Choice>) -> Vec<Choice> {
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    for choice in choices {
        if seen.insert(choice.layout.clone()) {
            kept.push(choice);
        }
    }
    kept
}

pub fn point_choices(heading: &Text, points: &[Text], vi: bool) -> Vec<Choice> {
    let n = points.len();
    let mut choices = vec![choice(
        "bullets",
        if fits(points, 64.0) { &VARIANTS } else { &[1, 2, 3] },
        items(points, "bullets", "ul", false),
    )];
    if (2..=4).contains(&n) && fits(points, 56.0) {
        choices.push(choice(
            "big-bullets",
            &[1, 2, 3],
            items(points, "big-list", "ol", false),
        ));
    }
    if n == 2 && fits(points, 200.0) {
        choices.push(choice(
            "two-col",
            &[1, 2, 3],
            cols(
                &points
                    .iter()
                    .map(|value| (None, format!("<p>{}</p>", slide_text(value))))
                    .collect::<Vec<_>>(),
            ),
        ));
    }
    if n == 3 && fits(points, 140.0) {
        choices.push(choice(
            "three-col",
            &[1, 2, 3],
            cols(
                &points
                    .iter()
                    .map(|value| (None, format!("<p>{}</p>", slide_text(value))))
                    .collect::<Vec<_>>(),
            ),
        ));
    }
    if n == 4 && fits(points, 90.0) {
        choices.push(choice(
            "four-col",
            &VARIANTS,
            cols(
                &points
                    .iter()
                    .map(|value| (None, format!("<p>{}</p>", slide_text(value))))
                    .collect::<Vec<_>>(),
            ),
        ));
    }
    if let Some(pairs) = pairs_of(points, 26.0) {
        if (3..=5).contains(&n)
            && fits(&pairs.iter().map(|(head, _)| head.clone()).collect::<Vec<_>>(), 22.0)
            && fits(&pairs.iter().map(|(_, text)| text.clone()).collect::<Vec<_>>(), 64.0)
        {
            choices.push(choice("text-boxes", &VARIANTS, boxes(&pairs)));
        }
        if (3..=4).contains(&n)
            && fits(&pairs.iter().map(|(_, text)| text.clone()).collect::<Vec<_>>(), 90.0)
        {
            choices.push(choice("icons", &VARIANTS, icons(&pairs)));
        }
    }
    if (4..=8).contains(&n) && fits(points, 60.0) {
        choices.push(choice("small-icons", &VARIANTS, small_icons(points)));
    }
    if (2..=4).contains(&n)
        && heading.chars().count() as f64 <= 40.0 * ROOM
        && fits(&points[..1], 56.0)
        && fits(&points[1..], 56.0)
    {
        choices.push(choice(
            "accent",
            &VARIANTS,
            accent(
                if vi { "Ý chính" } else { "Key point" },
                &points[0],
                &points[1..],
            ),
        ));
    }
    dedupe(choices)
}

pub fn step_choices(points: &[Text], vi: bool) -> Vec<Choice> {
    let n = points.len();
    let label = |index: usize| {
        if vi {
            format!("Bước {}", index + 1)
        } else {
            format!("Step {}", index + 1)
        }
    };
    let mut choices = vec![choice(
        "bullets",
        if fits(points, 64.0) { &[1, 3, 4] } else { &[1, 3] },
        items(points, "bullets", "ol", false),
    )];
    let pairs = pairs_of(points, 32.0);
    let rows: Vec<(Text, Text)> = match &pairs {
        Some(pairs) => pairs.clone(),
        None => points
            .iter()
            .enumerate()
            .map(|(index, value)| (Text::plain(label(index)), value.clone()))
            .collect(),
    };
    let heads: Vec<Text> = rows.iter().map(|(head, _)| head.clone()).collect();
    let texts: Vec<Text> = rows.iter().map(|(_, text)| text.clone()).collect();
    if (3..=5).contains(&n) {
        if pairs.is_none() && fits(points, 18.0) {
            choices.push(choice(
                "arrows",
                &VARIANTS,
                arrows(
                    &points
                        .iter()
                        .map(|value| (value.clone(), None))
                        .collect::<Vec<_>>(),
                ),
            ));
        } else if let Some(pairs) = &pairs {
            if fits(&heads, 18.0) && fits(&texts, 60.0) {
                choices.push(choice(
                    "arrows",
                    &VARIANTS,
                    arrows(
                        &pairs
                            .iter()
                            .map(|(head, text)| (head.clone(), Some(text.clone())))
                            .collect::<Vec<_>>(),
                    ),
                ));
            }
        }
        if fits(&heads, 24.0) && fits(&texts, 64.0) {
            let rows: Vec<(Text, Option<Text>, Option<Text>)> = match &pairs {
                Some(pairs) => pairs
                    .iter()
                    .enumerate()
                    .map(|(index, (head, text))| {
                        (Text::plain(label(index)), Some(head.clone()), Some(text.clone()))
                    })
                    .collect(),
                None => points
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        (Text::plain(label(index)), None, Some(value.clone()))
                    })
                    .collect(),
            };
            choices.push(choice("timeline", &[1, 2, 3], timeline(&rows)));
        }
        if fits(&heads, 32.0) && fits(&texts, 50.0) {
            let rows: Vec<(Text, Option<Text>, Option<Text>)> = match &pairs {
                Some(pairs) => pairs
                    .iter()
                    .enumerate()
                    .map(|(index, (head, text))| {
                        (Text::plain(label(index)), Some(head.clone()), Some(text.clone()))
                    })
                    .collect(),
                None => points
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        (Text::plain(label(index)), None, Some(value.clone()))
                    })
                    .collect(),
            };
            choices.push(choice("timeline-v", &[1, 2, 3], timeline(&rows)));
        }
        if let Some(pairs) = &pairs {
            if fits(&heads, 22.0) && fits(&texts, 64.0) {
                choices.push(choice("text-boxes", &VARIANTS, boxes(pairs)));
            }
        }
    }
    if (2..=4).contains(&n) && fits(points, 56.0) {
        choices.push(choice(
            "big-bullets",
            &[1, 2, 3],
            items(points, "big-list", "ol", false),
        ));
    }
    dedupe(choices)
}

fn entry_bullets(entries: &[Entry]) -> String {
    let values: Vec<Text> = entries
        .iter()
        .map(|entry| {
            Text::plain(format!(
                "<span><strong>{}</strong> {}</span>",
                slide_text(&entry.label),
                slide_text(&entry.text)
            ))
        })
        .collect();
    items(&values, "bullets", "ul", true)
}

pub fn timeline_choices(entries: &[Entry], _vi: bool) -> Vec<Choice> {
    let n = entries.len();
    let labels: Vec<Text> = entries.iter().map(|entry| entry.label.clone()).collect();
    let texts: Vec<Text> = entries.iter().map(|entry| entry.text.clone()).collect();
    let mut choices = Vec::new();
    if (3..=5).contains(&n) {
        if fits(&labels, 9.0) {
            let rows: Vec<(Text, Option<Text>, Option<Text>)> = entries
                .iter()
                .map(|entry| {
                    let short = entry.text.chars().count() as f64 <= 24.0 * ROOM;
                    (
                        entry.label.clone(),
                        short.then(|| entry.text.clone()),
                        (!short).then(|| entry.text.clone()),
                    )
                })
                .collect();
            choices.push(choice("timeline", &[1, 2, 3], timeline(&rows)));
        }
        if fits(&labels, 12.0) {
            let rows: Vec<(Text, Option<Text>, Option<Text>)> = entries
                .iter()
                .map(|entry| {
                    let short = entry.text.chars().count() as f64 <= 32.0 * ROOM;
                    (
                        entry.label.clone(),
                        short.then(|| entry.text.clone()),
                        (!short).then(|| entry.text.clone()),
                    )
                })
                .collect();
            choices.push(choice("timeline-v", &[1, 2, 3], timeline(&rows)));
        }
        if fits(&labels, 18.0) && fits(&texts, 60.0) {
            choices.push(choice(
                "arrows",
                &VARIANTS,
                arrows(
                    &entries
                        .iter()
                        .map(|entry| (entry.label.clone(), Some(entry.text.clone())))
                        .collect::<Vec<_>>(),
                ),
            ));
        }
    }
    if n == 2 {
        choices.push(choice(
            "two-col-head",
            &VARIANTS,
            cols(
                &entries
                    .iter()
                    .map(|entry| {
                        (
                            Some(entry.label.clone()),
                            format!("<p>{}</p>", slide_text(&entry.text)),
                        )
                    })
                    .collect::<Vec<_>>(),
            ),
        ));
    }
    if choices.is_empty() {
        choices.push(choice("bullets", &[1, 3], entry_bullets(entries)));
    }
    dedupe(choices)
}

pub fn column_choices(layout: &str, columns: &[Column]) -> Vec<Choice> {
    let n = columns.len();
    let blocks = || -> String {
        cols(
            &columns
                .iter()
                .map(|column| (Some(column.heading.clone()), plain(&column.points)))
                .collect::<Vec<_>>(),
        )
    };
    if layout == "compare" || n == 2 {
        return vec![choice("two-col-head", &VARIANTS, blocks())];
    }
    let mut choices = Vec::new();
    if n == 3 {
        choices.push(choice("three-col-head", &[1, 2, 4], blocks()));
    }
    if n == 4 {
        choices.push(choice("four-col", &VARIANTS, blocks()));
    }
    let single = columns.iter().all(|column| column.points.len() == 1);
    let heads: Vec<Text> = columns.iter().map(|column| column.heading.clone()).collect();
    if single
        && (3..=4).contains(&n)
        && fits(&heads, 22.0)
        && fits(
            &columns
                .iter()
                .map(|column| column.points[0].clone())
                .collect::<Vec<_>>(),
            64.0,
        )
    {
        choices.push(choice(
            "text-boxes",
            &VARIANTS,
            boxes(
                &columns
                    .iter()
                    .map(|column| (column.heading.clone(), column.points[0].clone()))
                    .collect::<Vec<_>>(),
            ),
        ));
    }
    choices
}

pub fn table_choices(columns: &[Column]) -> Vec<Choice> {
    let rows: Vec<Vec<Text>> = (0..columns.first().map(|column| column.points.len()).unwrap_or(0))
        .map(|index| {
            columns
                .iter()
                .map(|column| column.points.get(index).cloned().unwrap_or_default())
                .collect()
        })
        .collect();
    let table = || -> String {
        let head: String = columns
            .iter()
            .map(|column| format!("<th>{}</th>", slide_text(&column.heading)))
            .collect();
        let mut body = String::new();
        for (index, row) in rows.iter().enumerate() {
            body.push_str(&format!(
                r#"<tr{}><th scope="row">{}</th>"#,
                part(index),
                slide_text(&row[0])
            ));
            for cell in &row[1..] {
                body.push_str(&format!("<td>{}</td>", slide_text(cell)));
            }
            body.push_str("</tr>");
        }
        format!(
            r#"<table class="data-table"><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table>"#
        )
    };
    let mut choices = vec![choice("table", &[1, 3, 4], table())];
    if rows.len() == 3 {
        choices.push(choice("table-3row", &[1, 2, 4], table()));
    }
    choices
}

pub fn level_choices(layout: &str, entries: &[Entry]) -> Vec<Choice> {
    let rows: Vec<(Text, Text)> = entries
        .iter()
        .map(|entry| (entry.label.clone(), entry.text.clone()))
        .collect();
    let labels: Vec<Text> = entries.iter().map(|entry| entry.label.clone()).collect();
    let notes: Vec<Text> = entries.iter().map(|entry| entry.text.clone()).collect();
    let mut choices = Vec::new();
    if layout == "funnel" {
        if fits(&labels, 18.0) {
            let mut allowed: Vec<u8> = Vec::new();
            for (variant, limit) in [(1, 60.0), (2, 45.0), (3, 50.0)] {
                if fits(&notes, limit) {
                    allowed.push(variant);
                }
            }
            if !allowed.is_empty() {
                choices.push(choice("funnel", &allowed, levels(&rows)));
            }
        }
    } else {
        if fits(&labels, 20.0) && fits(&notes, 50.0) {
            let mut allowed: Vec<u8> = Vec::new();
            if fits(&notes, 36.0) {
                allowed.push(1);
            }
            allowed.extend([2, 3, 4]);
            choices.push(choice("pyramid", &allowed, levels(&rows)));
        }
        if fits(&labels, 24.0) && fits(&notes, 50.0) {
            choices.push(choice("pyramid-outline", &VARIANTS, levels(&rows)));
        }
        if fits(&labels, 26.0) && fits(&notes, 50.0) {
            let mut allowed: Vec<u8> = Vec::new();
            if fits(&labels, 18.0) {
                allowed.push(1);
            }
            allowed.extend([2, 3, 4]);
            choices.push(choice("pyramid-left", &allowed, levels(&rows)));
        }
    }
    if choices.is_empty() && layout == "funnel" && fits(&labels, 18.0) && fits(&notes, 60.0) {
        choices.push(choice(
            "arrows",
            &VARIANTS,
            arrows(
                &entries
                    .iter()
                    .map(|entry| (entry.label.clone(), Some(entry.text.clone())))
                    .collect::<Vec<_>>(),
            ),
        ));
    }
    if choices.is_empty() {
        choices.push(choice("bullets", &[1, 3], entry_bullets(entries)));
    }
    choices
}

/// `short`: a slide of the short version at the front, where a figure with a long unit (65 triệu tấn) or a word before it
/// (gần 2/3) is still drawn big, with the word.
pub fn stat_choices(entries: &[Entry], short: bool) -> Vec<Choice> {
    let n = entries.len();
    let figures: Vec<Option<(Text, Text)>> =
        entries.iter().map(|entry| figure(&entry.label)).collect();
    let notes: Vec<Text> = entries.iter().map(|entry| entry.text.clone()).collect();
    let all_figures: Option<Vec<(Text, Text)>> = figures.iter().cloned().collect();
    let mut choices = Vec::new();
    let stated: Option<Vec<(Option<Text>, Text, Text)>> = if short {
        entries.iter().map(|entry| qualified(&entry.label)).collect()
    } else {
        all_figures.as_ref().map(|figures| figures.iter().map(|(value, unit)| (None, value.clone(), unit.clone())).collect())
    };
    if let Some(figures) = &stated {
        let value_limit = if n == 4 { 4 } else { 5 };
        let compact = |value: &Text, unit: &Text| {
            value.chars().count() <= value_limit && unit.chars().count() as f64 <= 4.0 * ROOM
        };
        // A long unit or a word has room only in the two variants that give the figure a wide column.
        let wide = |value: &Text, unit: &Text| value.chars().count() <= 4 && unit.chars().count() <= 10;
        let compact_all = figures.iter().all(|(words, value, unit)| words.is_none() && compact(value, unit));
        if compact_all || (short && n <= 3 && figures.iter().all(|(_, value, unit)| compact(value, unit) || wide(value, unit))) {
            let mut allowed: Vec<u8> = Vec::new();
            for (variant, limit) in [(1, 80.0), (2, 60.0), (3, 70.0), (4, 60.0)] {
                if fits(&notes, limit) && (compact_all || variant >= 3) {
                    allowed.push(variant);
                }
            }
            if !allowed.is_empty() {
                let mut kpis = String::from(r#"<ul class="kpis">"#);
                for (index, ((words, value, unit), entry)) in
                    figures.iter().zip(entries.iter()).enumerate()
                {
                    kpis.push_str(&format!(
                        r#"<li class="kpi"{}><p class="kpi-value">{}{}<span class="unit{}">{}</span></p><p class="kpi-note">{}</p></li>"#,
                        part(index),
                        words.as_ref().map(|words| format!(r#"<span class="words">{}</span> "#, slide_text(words))).unwrap_or_default(),
                        slide_text(value),
                        if compact(value, unit) { "" } else { " worded" },
                        slide_text(unit),
                        slide_text(&entry.text)
                    ));
                }
                kpis.push_str("</ul>");
                choices.push(choice("big-numbers", &allowed, kpis));
            }
        }
    }
    let values: Vec<Option<f64>> = all_figures
        .as_ref()
        .map(|figures| figures.iter().map(|(value, _)| number(value)).collect())
        .unwrap_or_default();
    let single = !values.is_empty() && values.iter().all(Option::is_some);
    if single
        && all_figures
            .as_ref()
            .map(|figures| figures.iter().all(|(_, unit)| unit.value == "%"))
            .unwrap_or(false)
        && values.iter().flatten().all(|value| (0.0..=100.0).contains(value))
        && fits(&notes, 50.0)
    {
        let mut rings = String::from(r#"<ul class="rings">"#);
        for (index, (value, entry)) in values.iter().zip(entries.iter()).enumerate() {
            let value = value.unwrap_or_default();
            rings.push_str(&format!(
                r#"<li style="--p:{}"{}><span class="ring-value">{}</span>"#,
                format_g(value),
                part(index),
                slide_text(&entry.label)
            ));
            if entry.text.chars().count() as f64 <= 20.0 * ROOM {
                rings.push_str(&format!(
                    r#"<span class="ring-label">{}</span>"#,
                    slide_text(&entry.text)
                ));
            } else {
                rings.push_str(&format!(
                    r#"<span class="ring-note">{}</span>"#,
                    slide_text(&entry.text)
                ));
            }
            rings.push_str("</li>");
        }
        rings.push_str("</ul>");
        choices.push(choice("circle-stats", &VARIANTS, rings));
    }
    if single
        && n >= 3
        && all_figures
            .as_ref()
            .map(|figures| {
                let units: HashSet<&str> = figures.iter().map(|(_, unit)| unit.value.as_str()).collect();
                units.len() == 1
            })
            .unwrap_or(false)
        && values.iter().flatten().all(|value| *value >= 0.0)
        && fits(&notes, 32.0)
    {
        let figures = all_figures.as_ref().unwrap();
        let top = if figures[0].1.value == "%" {
            100.0
        } else {
            values
                .iter()
                .flatten()
                .cloned()
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let mut bars = format!(r#"<ul class="bars" style="--max:{}">"#, format_g(top));
        for (index, (value, entry)) in values.iter().zip(entries.iter()).enumerate() {
            bars.push_str(&format!(
                r#"<li style="--v:{}"{}><span class="bar-label">{}</span><span class="bar-value">{}</span></li>"#,
                format_g(value.unwrap_or_default()),
                part(index),
                slide_text(&entry.text),
                slide_text(&entry.label)
            ));
        }
        bars.push_str("</ul>");
        choices.push(choice("bar-stats", &[1, 2, 4], bars));
    }
    if choices.is_empty() {
        let labels: Vec<Text> = entries.iter().map(|entry| entry.label.clone()).collect();
        if n >= 3 && fits(&labels, 22.0) && fits(&notes, 64.0) {
            choices.push(choice(
                "text-boxes",
                &VARIANTS,
                boxes(
                    &entries
                        .iter()
                        .map(|entry| (entry.label.clone(), entry.text.clone()))
                        .collect::<Vec<_>>(),
                ),
            ));
        } else if n == 2 {
            choices.push(choice(
                "two-col-head",
                &VARIANTS,
                cols(
                    &entries
                        .iter()
                        .map(|entry| {
                            (
                                Some(entry.label.clone()),
                                format!("<p>{}</p>", slide_text(&entry.text)),
                            )
                        })
                        .collect::<Vec<_>>(),
                ),
            ));
        } else {
            choices.push(choice("bullets", &[1, 3], entry_bullets(entries)));
        }
    }
    choices
}

fn next_variant(allowed: &[u8], after: u8) -> u8 {
    *allowed
        .iter()
        .min_by_key(|variant| (**variant as i32 - after as i32 - 1).rem_euclid(4))
        .unwrap_or(&1)
}

fn heavy(layout: &str, variant: u8) -> bool {
    matches!(
        (layout, variant),
        ("title", 1) | ("section", 1) | ("section", 3) | ("quote", 2)
    )
}

#[cfg(test)]
pub fn arrange(slides: &mut [Slide], start: u32) {
    arrange_pinned(slides, start, &HashMap::new());
}

/// `pinned` names the layout and variant of the slides whose parts a person moved, by the slide's index: an offset is
/// from a place of that layout, so the slide keeps it when the deck changes around it, as long as it can have it.
pub fn arrange_pinned(slides: &mut [Slide], start: u32, pinned: &HashMap<usize, (String, u8)>) {
    let mut turns: HashMap<String, i64> = HashMap::new();
    let mut last: HashMap<String, u8> = HashMap::new();
    let mut history: Vec<(String, u8)> = Vec::new();
    let mut accents = 0usize;
    for (index, slide) in slides.iter_mut().enumerate() {
        let Some(choices) = slide.choices.as_ref() else {
            history.push((slide.kind.clone(), 0));
            continue;
        };
        let turn = turns.entry(slide.kind.clone()).or_insert(-1);
        *turn += 1;
        let turn = *turn;
        let offset = ((start as i64 + turn).rem_euclid(choices.len() as i64)) as usize;
        let mut ordered: Vec<&Choice> = choices[offset..].iter().collect();
        ordered.extend(choices[..offset].iter());
        let previous = history.last().cloned().unwrap_or((String::new(), 0));
        let before = history
            .get(history.len().wrapping_sub(2))
            .cloned()
            .unwrap_or((String::new(), 0));
        let concrete = |choice: &Choice, accents: usize| {
            if choice.layout == "accent" {
                ACCENTS[accents % ACCENTS.len()].to_string()
            } else {
                choice.layout.clone()
            }
        };
        let mut fresh: Vec<&Choice> = ordered
            .iter()
            .filter(|choice| concrete(choice, accents) != previous.0)
            .cloned()
            .collect();
        if fresh.is_empty() && previous.0 == before.0 {
            fresh = if ordered.len() > 1 {
                ordered[1..].to_vec()
            } else {
                ordered.clone()
            };
        }
        let mut chosen = *fresh.first().or_else(|| ordered.first()).unwrap();
        let mut layout = concrete(chosen, accents);
        let pin = pinned.get(&index).and_then(|(name, variant)| {
            let kept = choices.iter().find(|choice| {
                choice.variants.contains(variant)
                    && (choice.layout == *name || (choice.layout == "accent" && ACCENTS.contains(&name.as_str())))
            })?;
            Some((kept, name.clone(), *variant))
        });
        if let Some((kept, name, _)) = &pin {
            chosen = *kept;
            layout = name.clone();
        }
        if chosen.layout == "accent" {
            accents += 1;
        }
        let after = last
            .get(&layout)
            .copied()
            .unwrap_or((start % VARIANTS.len() as u32) as u8);
        let mut variant = next_variant(&chosen.variants, after);
        if (layout.clone(), variant) == previous
            || (heavy(&layout, variant) && heavy(&previous.0, previous.1))
        {
            let others: Vec<u8> = chosen
                .variants
                .iter()
                .copied()
                .filter(|value| {
                    (layout.clone(), *value) != previous && !heavy(&layout, *value)
                })
                .collect();
            if !others.is_empty() {
                variant = next_variant(&others, variant);
            }
        }
        if let Some((_, _, kept)) = pin {
            variant = kept;
        }
        last.insert(layout.clone(), variant);
        history.push((layout.clone(), variant));
        slide.layout = Some(layout);
        slide.variant = Some(variant);
        slide.content = chosen.content.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slide with moved parts keeps the layout they were moved on, whatever comes before it; a layout the slide can no
    /// longer have is not kept.
    #[test]
    fn a_pinned_slide_keeps_its_layout_and_an_unpinned_deck_is_arranged_as_before() {
        let slide = |points: &[&str]| {
            let points: Vec<Text> = points.iter().map(|point| Text::plain(*point)).collect();
            Slide {
                kind: "points".into(), title: "T".into(), eyebrow: String::new(), marks: String::new(), content: String::new(), heading: String::new(),
                notes: String::new(), footer: String::new(), choices: Some(point_choices(&Text::plain("T"), &points, false)), at: String::new(),
                hidden: false, untitled: false, layout: None, variant: None,
            }
        };
        let deck = || vec![slide(&["One", "Two", "Three"]), slide(&["One", "Two"]), slide(&["One", "Two", "Three"]), slide(&["One", "Two", "Three"])];
        let names = |slides: &[Slide]| slides.iter().map(|slide| (slide.layout.clone().unwrap(), slide.variant.unwrap())).collect::<Vec<_>>();
        for seed in 0..12 {
            let mut plain = deck();
            arrange(&mut plain, seed);
            let drawn = names(&plain);
            // Pinned where it is, nothing else changes.
            let mut pinned = deck();
            arrange_pinned(&mut pinned, seed, &HashMap::from([(2, drawn[2].clone())]));
            assert_eq!(names(&pinned), drawn, "seed {seed}");
            // The deck changes before it: the pinned slide does not.
            let mut shorter = deck();
            shorter.remove(0);
            arrange_pinned(&mut shorter, seed, &HashMap::from([(1, drawn[2].clone())]));
            assert_eq!(names(&shorter)[1], drawn[2], "seed {seed}");
            assert_eq!(shorter[1].content, pinned[2].content);
            let mut gone = deck();
            arrange_pinned(&mut gone, seed, &HashMap::from([(2, ("pyramid".to_string(), 1)), (3, ("bullets".to_string(), 9))]));
            assert_eq!(names(&gone), drawn, "seed {seed}");
        }
    }

    /// Change front-summary: on the short version a figure with a long unit is still drawn big, where it has room.
    #[test]
    fn a_long_unit_is_drawn_big_only_on_the_short_version() {
        let entry = |label: &str| Entry { label: Text::plain(label), text: Text::plain("một câu ngắn") };
        let drawn = |labels: &[&str], short| {
            let entries: Vec<Entry> = labels.iter().map(|label| entry(label)).collect();
            stat_choices(&entries, short).into_iter().find(|choice| choice.layout == "big-numbers").map(|choice| choice.variants)
        };
        assert_eq!(drawn(&["65 triệu tấn", "34%", "63%"], true), Some(vec![3, 4]));
        assert_eq!(drawn(&["65 triệu tấn", "34%", "63%"], false), None);
        assert_eq!(drawn(&["42 MPa", "38 MPa", "23 MPa"], true), drawn(&["42 MPa", "38 MPa", "23 MPa"], false));
        assert_eq!(drawn(&["65 triệu tấn", "34%", "63%", "3%"], true), None, "four figures have no room for it");
        assert_eq!(drawn(&["gần 2/3", "chưa tới 1/10", "hơn 84%"], true), Some(vec![3, 4]));
        assert_eq!(drawn(&["gần 2/3", "chưa tới 1/10", "hơn 84%"], false), None);
        assert_eq!(drawn(&["ở bậc 2 trên thang bốn bậc", "84%"], true), None, "words after the figure are too long to be a unit");
        let near = qualified(&Text::editable("gần 2/3", "f", 60)).unwrap();
        assert_eq!((near.0.as_deref(), &*near.1, &*near.2), (Some("gần"), "2", "/3"));
        // Each piece keeps its place in the label, so the editor saves it back whole.
        assert_eq!([near.0.as_ref().unwrap(), &near.1, &near.2].map(|text| text.edit.as_ref().unwrap().start), [0, 4, 5]);
    }

    #[test]
    fn reads_stated_figures() {
        assert_eq!(figure(&Text::plain("18–22%")), Some(("18–22".into(), "%".into())));
        assert_eq!(figure(&Text::plain("9 bar")), Some(("9".into(), "bar".into())));
        assert_eq!(figure(&Text::plain("no number")), None);
    }

    #[test]
    fn formats_python_g_numbers() {
        assert_eq!(format_g(18.0), "18");
        assert_eq!(format_g(18.5), "18.5");
        assert_eq!(format_g(1.15), "1.15");
    }

    fn texts(values: &[String]) -> Vec<Text> {
        values.iter().map(|value| Text::plain(value.as_str())).collect()
    }

    fn chars(count: usize) -> String {
        "a".repeat(count)
    }

    /// The real summaries of runs 3, 5 and 6 (character counts of each block) are over the budget without their
    /// caveats, which are in the presenter notes: the conclusion, the takeaway rows and the one line about the caveats.
    #[test]
    fn the_real_long_summaries_are_over_the_budget() {
        let runs: [(usize, &[usize], f64); 3] = [
            (520, &[166, 118, 126, 109, 60, 48], 718.0),
            (529, &[190, 126, 100, 191, 183], 694.0),
            (462, &[103, 152, 100, 132, 118], 662.0),
        ];
        for (conclusion, takeaways, expected) in runs {
            let takeaways = texts(&takeaways.iter().map(|n| chars(*n)).collect::<Vec<_>>());
            let estimate = recap_height(&chars(conclusion), &takeaways, true);
            assert!((estimate - expected).abs() < 1.0, "{estimate} for {expected}");
            assert!(recap_splits(&chars(conclusion), &takeaways, true));
        }
    }

    /// The summary of the fixture decks before this change: a two-sentence conclusion, three short takeaways.
    #[test]
    fn a_short_summary_stays_one_slide() {
        let takeaways = texts(&[chars(38), chars(34), chars(31)]);
        assert!(!recap_splits(&chars(153), &takeaways, false));
        assert!(!recap_splits(&chars(153), &takeaways, true));
        assert!(recap_height(&chars(153), &takeaways, true) < 340.0);
    }

    /// Long only in the conclusion: two one-line takeaways and no caveats leave room for ten lines of conclusion
    /// (950 characters); one character more makes an eleventh line and the summary splits.
    #[test]
    fn a_long_conclusion_alone_splits_at_its_eleventh_line() {
        let takeaways = texts(&[chars(50), chars(50)]);
        assert!(!recap_splits(&chars(950), &takeaways, false));
        assert!(recap_splits(&chars(951), &takeaways, false));
    }

    /// Long only in the takeaways: under a one-line conclusion, four two-line takeaways fit and five do not; six
    /// one-line takeaways fit.
    #[test]
    fn long_takeaways_alone_split_at_the_fifth_two_line_row() {
        let conclusion = chars(50);
        assert!(!recap_splits(&conclusion, &texts(&vec![chars(192); 4]), false));
        assert!(recap_splits(&conclusion, &texts(&vec![chars(97); 5]), false));
        assert!(!recap_splits(&conclusion, &texts(&vec![chars(96); 6]), false));
    }

    /// Only the one line that says there are caveats counts, whatever their length.
    #[test]
    fn caveats_count_as_one_line_in_the_budget() {
        let takeaways = texts(&[chars(50), chars(50)]);
        let conclusion = chars(950); // ten lines, the most without a caveat
        assert!(!recap_splits(&conclusion, &takeaways, false));
        assert!(recap_splits(&conclusion, &takeaways, true));
        let shorter = chars(855); // nine lines
        assert!(!recap_splits(&shorter, &takeaways, true));
        let one = recap_height(&shorter, &takeaways, true) - recap_height(&shorter, &takeaways, false);
        assert!(one > 27.0 && one < 42.0, "{one}");
    }

    #[test]
    fn arrangement_never_repeats_a_frame() {
        let mk = |kind: &str, layout: &str| Slide {
            kind: kind.into(),
            title: "T".into(),
            eyebrow: String::new(),
            marks: String::new(),
            content: String::new(),
            heading: String::new(),
            notes: String::new(),
            footer: String::new(),
            choices: Some(vec![
                choice(layout, &VARIANTS, "a".into()),
                choice("bullets", &VARIANTS, "b".into()),
            ]),
            at: String::new(),
            hidden: false,
            untitled: false,
            layout: None,
            variant: None,
        };
        let mut slides = vec![mk("points", "big-bullets"), mk("points", "big-bullets")];
        arrange(&mut slides, 0);
        assert_ne!(slides[0].layout, slides[1].layout);
    }
}
