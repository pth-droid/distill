//! The sections of a written document, the parts that the AI does not read, and the stops that become its chapters (change
//! `paper-profile`, T2). Code only: the AI never names or moves a section of a document.
//!
//! The sections come from the first of these steps that finds at least two sections of the body: the heading styles of a Word
//! file, a web page or a Markdown file; the outline of a PDF, each entry checked against the text; the type style, compared
//! with the body style of the same document; common words and unbroken numbers; a printed table of contents. A document
//! without any of them is divided by Distill: at the first mention of each figure, else in even parts.
//!
//! The result is kept beside the passages, in the `metadata` of the source (`FIELD`). A source without it (a video, a
//! recording, a transcript, a piece made before this change) is read as before.

#[path = "sections/names.rs"]
mod names;

use crate::pdf_layout::{ends_a_sentence, Entry, Passage, Place};
use names::{figures_in, has_own_name, is_affiliation, is_author_statement, is_caption, is_title_detail, kind_of, numbered, Kind};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The key in the `metadata` of a source.
pub const FIELD: &str = "document_sections";
/// A stop holds at most this share of the text before it is divided.
const LARGE: f64 = 1.0 / 3.0;
/// The own text of a divided section is a stop when it holds more than this share.
const OWN_TEXT: f64 = 0.04;
/// Even parts have about this many characters.
const PART: f64 = 7500.0;
pub const MAXIMUM_STOPS: usize = 12;
/// When less than this share of a document would be left for the AI, nothing is set aside: a wrong heading may not keep most of
/// a document from the AI in silence.
const LEAST_LEFT: f64 = 0.5;
/// A start with fewer characters than this (only a title) is no stop of its own.
const SHORT_START: usize = 200;
/// The most headings that are compared with each other.
const MOST: usize = 1500;

/// A paragraph as the sections see it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paragraph {
    pub text: String,
    /// Its pages, from 0. Empty when the document has no pages.
    pub pages: Vec<usize>,
    pub places: Vec<Place>,
    /// The level that the document itself gives this heading (Word, web page, Markdown).
    pub heading: Option<usize>,
    /// Its size as a share of the size of the body; 0 when it is not known.
    pub size: f32,
    pub font: String,
    pub bold: bool,
    pub pure: bool,
}

impl From<&Passage> for Paragraph {
    fn from(passage: &Passage) -> Self {
        Paragraph {
            text: passage.text.clone(),
            pages: passage.parts.iter().map(|(page, _)| *page).collect(),
            places: passage.places.clone(),
            heading: None,
            size: passage.relative_size,
            font: passage.font.clone(),
            bold: passage.bold,
            pure: passage.pure,
        }
    }
}

/// How the sections were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The heading styles of a Word file, a web page or a Markdown file.
    Headings,
    Outline,
    Style,
    Words,
    Contents,
    /// Distill divided the document itself (this step and the next).
    Figures,
    Parts,
}

impl Step {
    fn code(self) -> &'static str {
        match self {
            Step::Headings => "headings",
            Step::Outline => "outline",
            Step::Style => "style",
            Step::Words => "words",
            Step::Contents => "contents",
            Step::Figures => "figures",
            Step::Parts => "parts",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The heading as the document writes it.
    pub title: String,
    /// 1 is the top.
    pub level: usize,
    /// The paragraph where it begins.
    pub at: usize,
    kind: Kind,
}

/// Why a paragraph is not read by the AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    TitlePage,
    Author,
    References,
}

impl Group {
    fn code(self) -> &'static str {
        match self {
            Group::TitlePage => "title_page",
            Group::Author => "author_statements",
            Group::References => "references",
        }
    }
}

/// Where the name of a stop comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Name {
    /// Everything before the first section of the body.
    Overview,
    /// The text of the body before its first heading: the document gives it no name.
    Opening,
    /// The heading of the document.
    Heading(String),
    /// Neighbours that share a stop: the first and the last heading.
    Joined(String, String),
    /// The part of a section (or of a document without sections) from the first mention of these figures.
    Figures { section: String, figures: Vec<u32> },
    /// An even part, from 1.
    Part(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub name: Name,
    pub at: usize,
    /// The sections that begin in it and that the AI reads (their index in `Structure::sections`).
    pub sections: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Structure {
    pub step: Step,
    pub sections: Vec<Section>,
    pub aside: Vec<Option<Group>>,
    pub stops: Vec<Stop>,
}

/// The sections, the parts that are set aside and the stops of a document.
pub fn structure(paragraphs: &[Paragraph], outline: &[Entry]) -> Structure {
    let document = Document::new(paragraphs);
    let found = [
        (Step::Headings, document.by_headings()),
        (Step::Outline, document.by_outline(outline)),
        (Step::Style, document.by_style()),
        (Step::Words, document.by_words()),
        (Step::Contents, document.by_contents()),
    ]
    .into_iter()
    .map(|(step, sections)| (step, document.tidy(sections)))
    .find(|(_, sections)| sections.iter().filter(|section| section.level == 1 && is_of_the_body(section.kind)).count() >= 2);
    let (step, sections) = found.unwrap_or((Step::Parts, Vec::new()));
    let aside = document.aside(&sections);
    let text = Amounts::new(paragraphs, &aside);
    let (step, stops) = match sections.is_empty() {
        true => document.stops_without_sections(&text),
        false => (step, document.stops(&sections, &text)),
    };
    Structure { step, sections, aside, stops }
}

fn is_of_the_body(kind: Kind) -> bool {
    !matches!(kind, Kind::Front | Kind::Contents | Kind::Author | Kind::References)
}

/// How much text the AI reads up to each paragraph.
struct Amounts(Vec<usize>);

impl Amounts {
    fn new(paragraphs: &[Paragraph], aside: &[Option<Group>]) -> Self {
        let mut sums = vec![0];
        for (paragraph, aside) in paragraphs.iter().zip(aside) {
            sums.push(sums[sums.len() - 1] + if aside.is_none() { paragraph.text.chars().count() } else { 0 });
        }
        Amounts(sums)
    }

    fn all(&self) -> usize {
        self.0[self.0.len() - 1]
    }

    fn between(&self, from: usize, to: usize) -> usize {
        self.0[to].saturating_sub(self.0[from])
    }

    fn share(&self, from: usize, to: usize) -> f64 {
        self.between(from, to) as f64 / self.all().max(1) as f64
    }
}

/// The letters and digits of a heading, for comparing it with the text.
fn key(text: &str) -> String {
    text.chars().filter(|ch| ch.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn length(text: &str) -> usize {
    text.chars().count()
}

/// A line of a printed table of contents: its words and its page.
fn contents_line(text: &str) -> Option<(String, usize)> {
    let end = text.trim_end();
    let digits = end.chars().rev().take_while(char::is_ascii_digit).count();
    let (words, page) = end.split_at(end.len() - digits);
    let title = words.trim_end_matches(|ch: char| ch.is_whitespace() || ".…·_|-".contains(ch));
    let parted = words.len() > title.len();
    (parted && (1..=4).contains(&digits) && length(title) <= 200 && title.chars().any(char::is_alphabetic)).then(|| (title.trim().to_string(), page.parse().unwrap_or(0)))
}

/// The lines of a table of contents that one paragraph holds: a line whose points reach the edge runs on into the next.
fn contents_lines(text: &str) -> Vec<(String, usize)> {
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(points) = ["....", ". . .", "……", "…"].iter().filter_map(|leader| rest.find(leader)).min() {
        let after = rest[points..].trim_start_matches(|ch: char| ch.is_whitespace() || ".…·_|".contains(ch));
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        let title = rest[..points].trim_matches(|ch: char| ch.is_whitespace() || ch == '|');
        if digits == 0 || digits > 4 || title.is_empty() {
            return lines;
        }
        lines.push((title.to_string(), after[..digits].parse().unwrap_or(0)));
        rest = &after[digits..];
    }
    if lines.is_empty() {
        lines.extend(text.split('\n').filter_map(contents_line));
    }
    lines
}

struct Document<'a> {
    paragraphs: &'a [Paragraph],
    /// The paragraphs of a printed table of contents, and its lines.
    contents: std::ops::Range<usize>,
    printed: Vec<(String, usize)>,
    /// The paragraph stands in the reference list.
    in_references: Vec<bool>,
}

impl<'a> Document<'a> {
    fn new(paragraphs: &'a [Paragraph]) -> Self {
        let mut document = Document { paragraphs, contents: 0..0, printed: Vec::new(), in_references: Vec::new() };
        document.find_contents();
        let mut inside = false;
        for (at, paragraph) in paragraphs.iter().enumerate() {
            let kind = if document.contents.contains(&at) { Kind::Other } else { document.kind_alone(at) };
            let chapter = paragraph.heading.is_some() || numbered(&paragraph.text).is_some_and(|numbered| numbered.chapter && length(&paragraph.text) <= 150);
            if kind != Kind::Other || chapter {
                inside = kind == Kind::References;
                document.in_references.push(false);
            } else {
                document.in_references.push(inside);
            }
        }
        document
    }

    /// The kind of a paragraph that is nothing but a common heading.
    fn kind_alone(&self, at: usize) -> Kind {
        let text = &self.paragraphs[at].text;
        if length(text) > 90 || text.contains(" | ") || text.trim_end().ends_with([',', ';']) {
            return Kind::Other;
        }
        kind_of(text)
    }

    /// A table of contents: at least three lines that end in a page number, the pages in order, after its heading; without a
    /// heading, at least four lines with points before the number.
    fn find_contents(&mut self) {
        let limit = self.paragraphs.len() / 2 + 1;
        let mut at = 0;
        while at < limit.min(self.paragraphs.len()) {
            let headed = self.kind_alone(at) == Kind::Contents;
            let mut end = if headed { at + 1 } else { at };
            let mut lines: Vec<(String, usize)> = Vec::new();
            let mut last = end;
            while end < self.paragraphs.len() && end <= last + 1 {
                let text = &self.paragraphs[end].text;
                let mut found = if self.paragraphs[end].heading.is_some() { Vec::new() } else { contents_lines(text) };
                if !headed && !["...", ". .", "…"].iter().any(|leader| text.contains(leader)) {
                    found.clear();
                }
                if !found.is_empty() {
                    lines.extend(found);
                    last = end + 1;
                }
                end += 1;
            }
            let in_order = lines.windows(2).filter(|pair| pair[0].1 <= pair[1].1).count() + 1;
            if lines.len() >= if headed { 3 } else { 4 } && in_order * 10 >= lines.len() * 8 {
                self.contents = at..last;
                self.printed = lines;
                return;
            }
            at += 1;
        }
    }

    /// The place of a heading may be here: not in the table of contents and not an entry of the reference list.
    fn is_open(&self, at: usize) -> bool {
        !self.contents.contains(&at) && !self.in_references[at]
    }

    fn section(&self, at: usize, level: usize) -> Section {
        let text = self.paragraphs[at].text.split_whitespace().collect::<Vec<_>>().join(" ");
        // "CHƯƠNG 1" on a line of its own: the name of the chapter is the next line.
        let next = self.paragraphs.get(at + 1).map(|next| next.text.trim()).filter(|next| length(next) <= 120 && !next.contains('\n') && !ends_a_sentence(next) && numbered(next).is_none());
        let title = match (numbered(&text), next) {
            (Some(numbered), Some(next)) if numbered.chapter && numbered.rest.is_empty() => format!("{text} {next}"),
            _ => text,
        };
        Section { kind: kind_of(&title), title, level, at }
    }

    fn by_headings(&self) -> Vec<Section> {
        self.paragraphs
            .iter()
            .enumerate()
            .filter(|(at, _)| !self.contents.contains(at))
            .filter_map(|(at, paragraph)| {
                let level = paragraph.heading?;
                let title = paragraph.text.trim().trim_matches('#').trim();
                let title = title.lines().next().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
                (!title.is_empty()).then(|| Section { kind: kind_of(&title), title, level, at })
            })
            .collect()
    }

    /// The outline of the file. Most of its entries must be in the text; an entry that is not there is left out.
    fn by_outline(&self, outline: &[Entry]) -> Vec<Section> {
        let entries: Vec<(String, usize, Option<usize>)> = outline.iter().take(MOST).map(|entry| (entry.title.clone(), entry.level, entry.page)).collect();
        let sections = self.matched(&entries);
        if sections.len() * 2 < entries.len() { Vec::new() } else { sections }
    }

    /// The places of listed headings (title, level, page): their words in the text, in the order of the list. The page that the
    /// list gives only decides between equal words.
    fn matched(&self, entries: &[(String, usize, Option<usize>)]) -> Vec<Section> {
        let without_number = |text: &str| numbered(text).map(|numbered| numbered.rest).filter(|rest| !rest.is_empty());
        let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, paragraph) in self.paragraphs.iter().enumerate().filter(|(at, paragraph)| self.is_open(*at) && length(&paragraph.text) <= 300) {
            by_key.entry(key(&paragraph.text)).or_default().push(at);
            if let Some(rest) = without_number(&paragraph.text) {
                by_key.entry(key(&rest)).or_default().push(at);
            }
        }
        // Each place where an entry can be, with its points.
        let mut places: Vec<(usize, usize, i64)> = Vec::new();
        for (index, (title, _, page)) in entries.iter().enumerate() {
            let words = key(title);
            if words.is_empty() {
                continue;
            }
            let mut own: Vec<usize> = by_key.get(&words).cloned().unwrap_or_default();
            if let Some(rest) = without_number(title) {
                own.extend(by_key.get(&key(&rest)).into_iter().flatten());
            }
            own.sort_unstable();
            own.dedup();
            let on_page = |at: usize| page.is_some_and(|page| self.paragraphs[at].pages.first() == Some(&page));
            places.extend(own.iter().take(8).map(|at| (index, *at, if on_page(*at) { 14 } else { 10 })));
            // A heading that runs into its text: only on the page that the list names.
            if own.is_empty() && words.len() >= 6 {
                let glued = (0..self.paragraphs.len()).find(|at| on_page(*at) && self.is_open(*at) && key(&self.paragraphs[*at].text.chars().take(length(title) * 2 + 20).collect::<String>()).starts_with(&words));
                places.extend(glued.map(|at| (index, at, 6)));
            }
        }
        // The best way through the text in the order of the list.
        let mut best: Vec<(i64, Option<usize>)> = Vec::with_capacity(places.len());
        for (index, at, points) in &places {
            let before = (0..best.len()).filter(|other| places[*other].0 < *index && places[*other].1 < *at).max_by_key(|other| (best[*other].0, std::cmp::Reverse(*other)));
            best.push((points + before.map_or(0, |other| best[other].0), before));
        }
        let mut way = Vec::new();
        let mut step = (0..best.len()).max_by_key(|at| (best[*at].0, std::cmp::Reverse(*at)));
        while let Some(at) = step {
            way.push(at);
            step = best[at].1;
        }
        way.reverse();
        way.into_iter()
            .map(|place| {
                let (index, at, points) = places[place];
                let (title, level, _) = &entries[index];
                match points {
                    // The words of the document win over the words of the list.
                    10.. => self.section(at, *level),
                    _ => Section { title: title.trim().to_string(), level: *level, at, kind: kind_of(title) },
                }
            })
            .collect()
    }

    /// The paragraph could be a heading by its look: short, one font, and not in the style of the body.
    fn looks_like_a_heading(&self, at: usize, body: &(String, bool)) -> bool {
        let paragraph = &self.paragraphs[at];
        let other_style = paragraph.size >= 1.08 || paragraph.font != body.0 || paragraph.bold && !body.1;
        paragraph.size > 0.0
            && paragraph.pure
            && other_style
            && (3..=200).contains(&length(&paragraph.text))
            && !paragraph.text.contains(" | ")
            && paragraph.text.chars().filter(|ch| ch.is_alphabetic()).count() >= 3
            && !(paragraph.text.trim_end().ends_with(['.', ':', ',', ';']) && kind_of(&paragraph.text) == Kind::Other)
            && !is_caption(&paragraph.text)
            && !is_title_detail(&paragraph.text)
    }

    /// The font of the body, and whether it is bold.
    fn body_style(&self) -> (String, bool) {
        let mut amounts: BTreeMap<(&str, bool), usize> = BTreeMap::new();
        for paragraph in self.paragraphs.iter().filter(|paragraph| (0.97..=1.03).contains(&paragraph.size)) {
            *amounts.entry((&paragraph.font, paragraph.bold)).or_default() += paragraph.text.len();
        }
        amounts.into_iter().max_by_key(|(_, amount)| *amount).map(|((font, bold), _)| (font.to_string(), bold)).unwrap_or_default()
    }

    /// Headings by their type style. A style is one of headings when a common heading has it, or when at least two short lines
    /// have it and most of them stand over a paragraph.
    fn by_style(&self) -> Vec<Section> {
        type Style = (i32, String, bool);
        let body = self.body_style();
        let style = |at: usize| -> Style {
            let paragraph = &self.paragraphs[at];
            ((paragraph.size * 50.0).round() as i32, paragraph.font.clone(), paragraph.bold)
        };
        let mut groups: BTreeMap<Style, Vec<usize>> = BTreeMap::new();
        // The title of the document and the lines around it are no sections.
        let first = self.paragraphs.first().and_then(|paragraph| paragraph.pages.first().copied());
        let title = first.and_then(|page| self.title(page)).map_or(0, |title| title + 3);
        let is_section = |at: usize| at >= title || kind_of(&self.paragraphs[at].text) != Kind::Other;
        for at in (0..self.paragraphs.len()).filter(|at| self.is_open(*at) && is_section(*at) && self.looks_like_a_heading(*at, &body)) {
            groups.entry(style(at)).or_default().push(at);
        }
        let candidates: HashSet<usize> = groups.values().flatten().copied().collect();
        let over_a_paragraph = |at: usize| {
            let next = (at + 1..self.paragraphs.len().min(at + 4)).find(|next| !candidates.contains(next));
            next.is_some_and(|next| length(&self.paragraphs[next].text) >= 60 && !self.paragraphs[next].text.contains(" | ") && !is_caption(&self.paragraphs[next].text))
        };
        groups.retain(|(size, _, bold), members| {
            let common = members.iter().any(|at| kind_of(&self.paragraphs[*at].text) != Kind::Other);
            // "3.2.1" says by itself that it is a heading.
            let deep = |at: usize| numbered(&self.paragraphs[at].text).is_some_and(|numbered| numbered.number.len() >= 2);
            let over = members.iter().filter(|at| over_a_paragraph(**at) || deep(**at)).count();
            common || (*bold || *size >= 45) && members.len() >= 2 && over * 10 >= members.len() * 7
        });
        // The style of the main headings: the one with the most common headings of the body, else the largest with two members.
        let commons = |members: &[usize]| members.iter().filter(|at| !matches!(kind_of(&self.paragraphs[**at].text), Kind::Other | Kind::Front | Kind::Author | Kind::References | Kind::Contents)).count();
        let main = groups
            .iter()
            .filter(|(_, members)| commons(members) > 0)
            .max_by_key(|((size, ..), members)| (commons(members), *size))
            .or_else(|| groups.iter().rev().find(|(_, members)| members.len() >= 2))
            .map(|(style, _)| style.clone());
        let Some(main) = main else { return Vec::new() };
        let mut below: Vec<&Style> = groups.keys().filter(|style| **style != main && style.0 <= main.0 + 1).collect();
        below.sort_by_key(|style| (-style.0, !style.2));
        let level_of = |style: &Style| if *style == main || style.0 > main.0 + 1 { 1 } else { 2 + below.iter().position(|other| *other == style).unwrap_or(0) };
        let mut sections: Vec<Section> = groups
            .iter()
            .flat_map(|(style, members)| members.iter().map(move |at| (level_of(style), *at)))
            .map(|(level, at)| self.section(at, level))
            .collect();
        for section in &mut sections {
            // The number of a heading says its level better than its style. The names of author statements and lists end a section.
            if let Some(numbered) = numbered(&section.title) {
                section.level = numbered.number.len();
            } else if matches!(section.kind, Kind::Author | Kind::References | Kind::Introduction) {
                section.level = 1;
            }
        }
        sections
    }

    /// Common headings that stand alone, and numbered titles in an unbroken order that has a common heading in it.
    fn by_words(&self) -> Vec<Section> {
        let mut sections: Vec<Section> = Vec::new();
        let is_title = |text: &str| length(text) <= 150 && !text.contains(" | ") && !text.trim_end().ends_with(['.', ';', ':', ',']) && !is_caption(text);
        let steps: Vec<(usize, Vec<u32>, bool)> = (0..self.paragraphs.len())
            .filter(|at| self.is_open(*at) && is_title(&self.paragraphs[*at].text))
            .filter_map(|at| {
                let text = &self.paragraphs[at].text;
                numbered(text).map(|numbered| (at, numbered.number, numbered.chapter || kind_of(text) != Kind::Other))
            })
            .take(MOST)
            .collect();
        let follows = |one: &[u32], two: &[u32]| {
            let deeper = two.len() == one.len() + 1 && two.starts_with(one) && two[one.len()] == 1;
            deeper || (two.len() <= one.len() && two[..two.len() - 1] == one[..two.len() - 1] && two[two.len() - 1] == one[two.len() - 1] + 1)
        };
        // The best chain that ends at each title: its points, its title before, whether a common heading is in it.
        let mut best: Vec<(usize, Option<usize>, bool)> = Vec::with_capacity(steps.len());
        for (index, (_, number, common)) in steps.iter().enumerate() {
            let before = (0..index).filter(|other| best[*other].0 > 0 && follows(&steps[*other].1, number)).max_by_key(|other| best[*other].0);
            let points = if *common { 3 } else { 1 };
            best.push(match before {
                Some(before) => (best[before].0 + points, Some(before), best[before].2 || *common),
                None if number.iter().all(|part| *part == 1) => (points, None, *common),
                None => (0, None, false),
            });
        }
        let mut step = (0..best.len()).filter(|at| best[*at].2).max_by_key(|at| best[*at].0);
        while let Some(at) = step {
            sections.push(self.section(steps[at].0, steps[at].1.len()));
            step = best[at].1;
        }
        // The name of a chapter that stands on the line after "Chương 1" belongs to that heading.
        let taken: HashSet<usize> = sections.iter().flat_map(|section| [section.at, if section.title.len() > self.paragraphs[section.at].text.len() { section.at + 1 } else { section.at }]).collect();
        let numbers: HashSet<usize> = steps.iter().map(|(at, ..)| *at).collect();
        for at in (0..self.paragraphs.len()).filter(|at| self.is_open(*at) && !taken.contains(at) && !numbers.contains(at)) {
            if self.kind_alone(at) != Kind::Other {
                sections.push(self.section(at, 1));
            }
        }
        sections
    }

    /// The lines of a printed table of contents, found again in the text.
    fn by_contents(&self) -> Vec<Section> {
        if self.printed.is_empty() {
            return Vec::new();
        }
        let entries = |shift: Option<i64>| -> Vec<(String, usize, Option<usize>)> {
            self.printed
                .iter()
                .take(MOST)
                .map(|(title, page)| (title.clone(), numbered(title).map_or(1, |numbered| numbered.number.len()), shift.and_then(|shift| usize::try_from(*page as i64 + shift).ok())))
                .collect()
        };
        // The printed number of a page is not its place in the file: the difference that most of the lines show is used.
        let mut shifts: BTreeMap<i64, usize> = BTreeMap::new();
        let mut printed: HashMap<String, Vec<usize>> = HashMap::new();
        for (title, page) in &self.printed {
            printed.entry(key(title)).or_default().push(*page);
        }
        for (_, paragraph) in self.paragraphs.iter().enumerate().filter(|(at, paragraph)| self.is_open(*at) && length(&paragraph.text) <= 300) {
            for page in printed.get(&key(&paragraph.text)).into_iter().flatten() {
                if let Some(place) = paragraph.pages.first() {
                    *shifts.entry(*place as i64 - *page as i64).or_default() += 1;
                }
            }
        }
        let sections = self.matched(&entries(shifts.into_iter().max_by_key(|(_, count)| *count).map(|(shift, _)| shift)));
        if sections.len() * 2 < self.printed.len() { Vec::new() } else { sections }
    }

    /// Sections in the order of the text, their levels from 1. One heading above all others is the title of the document.
    fn tidy(&self, mut sections: Vec<Section>) -> Vec<Section> {
        sections.sort_by_key(|section| section.at);
        sections.dedup_by_key(|section| section.at);
        let top = |sections: &[Section]| sections.iter().map(|section| section.level).min().unwrap_or(1);
        let level = top(&sections);
        if sections.len() > 2 && sections[0].level == level && sections[0].kind == Kind::Other && sections[1..].iter().all(|section| section.level > level) {
            sections.remove(0);
        }
        // Without gaps: the levels 2, 4 and 5 are 1, 2 and 3.
        let mut levels: Vec<usize> = sections.iter().map(|section| section.level).collect();
        levels.sort_unstable();
        levels.dedup();
        for section in &mut sections {
            section.level = levels.iter().position(|level| *level == section.level).unwrap_or(0) + 1;
        }
        sections
    }

    /// The first section of the body: the introduction; without one, the first section that is not a part of the front.
    fn body_start(&self, sections: &[Section]) -> Option<usize> {
        let tops: Vec<&Section> = sections.iter().filter(|section| section.level == 1).collect();
        let introduction = tops.iter().find(|section| section.kind == Kind::Introduction).or_else(|| {
            // "Background" is also a part of an abstract. The second one is the introduction.
            let mut all = tops.iter().filter(|section| section.kind == Kind::Background);
            let first = all.next();
            all.next().or(first)
        });
        let written = |from: usize, to: usize| -> usize { self.paragraphs[from..to].iter().map(|paragraph| length(&paragraph.text)).sum() };
        introduction
            // A document that comes to its "Introduction" late has sections before it.
            .filter(|section| written(0, section.at) * 3 <= written(0, self.paragraphs.len()) || !tops.iter().take_while(|top| top.at < section.at).any(|top| is_of_the_body(top.kind)))
            .or_else(|| tops.iter().find(|section| is_of_the_body(section.kind)))
            .map(|section| section.at)
    }

    /// What the AI does not read: the details of the title page, the statements of the authors, the reference list.
    fn aside(&self, sections: &[Section]) -> Vec<Option<Group>> {
        let count = self.paragraphs.len();
        let mut aside: Vec<Option<Group>> = vec![None; count];
        for (index, section) in sections.iter().enumerate() {
            let group = match section.kind {
                Kind::Author => Group::Author,
                Kind::References => Group::References,
                _ => continue,
            };
            let end = sections[index + 1..].iter().find(|next| next.level <= section.level || is_of_the_body(next.kind) && next.kind != Kind::Other).map_or(count, |next| next.at);
            aside[section.at..end].fill(Some(group));
        }
        if sections.is_empty() {
            for at in 0..count {
                if self.in_references[at] || self.is_open(at) && self.kind_alone(at) == Kind::References {
                    aside[at] = Some(Group::References);
                } else if self.is_open(at) && self.kind_alone(at) == Kind::Author {
                    aside[at..(at + 2).min(count)].fill(Some(Group::Author));
                }
            }
        }
        let body = self.body_start(sections);
        self.title_page(sections, body, &mut aside);
        self.statements(sections, body, &mut aside);
        let text = |wanted: &dyn Fn(usize) -> bool| -> usize { (0..count).filter(|at| wanted(*at)).map(|at| length(&self.paragraphs[at].text)).sum() };
        if (text(&|at| aside[at].is_none()) as f64) < text(&|_| true) as f64 * LEAST_LEFT {
            aside.fill(None);
        }
        aside
    }

    /// The title of the document: the largest text of its first page with at least three words, in a style that no later page
    /// has (else it is a heading like the others).
    fn title(&self, page: usize) -> Option<usize> {
        let on_page = (0..self.paragraphs.len()).take_while(|at| self.paragraphs[*at].pages.first() == Some(&page));
        let largest = on_page.filter(|at| self.paragraphs[*at].size > 1.0 && self.paragraphs[*at].text.split_whitespace().count() >= 3).max_by(|one, two| self.paragraphs[*one].size.total_cmp(&self.paragraphs[*two].size).then(two.cmp(one)))?;
        let own = &self.paragraphs[largest];
        let again = self.paragraphs.iter().any(|other| other.pages.first().is_some_and(|other| *other > page) && other.font == own.font && (other.size - own.size).abs() < 0.02);
        (!again).then_some(largest)
    }

    /// Authors, addresses, dates and licence on the first two pages of a file with pages.
    fn title_page(&self, sections: &[Section], body: Option<usize>, aside: &mut [Option<Group>]) {
        let Some(first) = self.paragraphs.first().and_then(|paragraph| paragraph.pages.first().copied()) else { return };
        let page = |at: usize| self.paragraphs[at].pages.first().map_or(usize::MAX, |page| page - first);
        let end = (0..self.paragraphs.len()).take_while(|at| page(*at) <= 1).count();
        let headings: HashSet<usize> = sections.iter().map(|section| section.at).collect();
        let is_abstract = |text: &str| {
            let word = text.split([':', '.', '—', ' ']).next().unwrap_or_default().to_lowercase();
            word == "abstract" || word == "summary" || text.to_lowercase().starts_with("tóm tắt")
        };
        let title = self.title(first);
        let prose = |at: usize| length(&self.paragraphs[at].text) >= SHORT_START && ends_a_sentence(&self.paragraphs[at].text);
        let abstract_at = (title.unwrap_or(0)..end).find(|at| is_abstract(&self.paragraphs[*at].text));
        // Up to here short lines are details: the body begins, or the first paragraph of a document without sections.
        let front = body.unwrap_or_else(|| (0..end).find(|at| prose(*at) && !is_title_detail(&self.paragraphs[*at].text)).unwrap_or(0));
        for at in (0..end).filter(|at| Some(*at) != title && !headings.contains(at) && !self.contents.contains(at)) {
            let paragraph = &self.paragraphs[at];
            let text = paragraph.text.as_str();
            if aside[at].is_some() || is_author_statement(text) || has_own_name(text) || is_abstract(text) || kind_of(text) != Kind::Other {
                continue;
            }
            let on_first = page(at) == 0;
            let small = paragraph.size > 0.0 && paragraph.size < 0.95;
            let before = at < front;
            let raised = text.chars().filter(|ch| "⁰¹²³⁴⁵⁶⁷⁸⁹".contains(*ch)).count() >= 3;
            let sentence = ends_a_sentence(text);
            let detail = (small || before) && is_title_detail(text)
                || on_first && (small || before && !prose(at)) && is_affiliation(text)
                || on_first && before && paragraph.size > 0.0 && (length(text) < SHORT_START && !sentence || raised && !sentence)
                || on_first && before && title.is_some_and(|title| at > title) && abstract_at.is_some_and(|other| at < other) && !prose(at);
            if detail {
                aside[at] = Some(Group::TitlePage);
            }
        }
        // The lines that go on in the small style of a detail or a statement belong to it.
        for at in 1..end {
            let paragraph = &self.paragraphs[at];
            if aside[at].is_some() || paragraph.size <= 0.0 || paragraph.size >= 0.95 || headings.contains(&at) || length(&paragraph.text) > 600 || has_own_name(&paragraph.text) || is_abstract(&paragraph.text) {
                continue;
            }
            let same = |other: &usize| self.paragraphs[*other].font == paragraph.font && (self.paragraphs[*other].size - paragraph.size).abs() < 0.02;
            if is_author_statement(&paragraph.text) {
                aside[at] = Some(Group::Author);
            } else if let Some(group) = (0..at).rev().find(same).and_then(|other| aside[other]) {
                aside[at] = Some(group);
            }
        }
    }

    /// Statements of the authors that name themselves in front of their text ("Funding: ..."): on the title page and after the
    /// start of the last section of the body.
    fn statements(&self, sections: &[Section], body: Option<usize>, aside: &mut [Option<Group>]) {
        let count = self.paragraphs.len();
        let last = sections.iter().rev().find(|section| section.level == 1 && is_of_the_body(section.kind)).map_or(count / 2, |section| section.at);
        let named: Vec<usize> = (0..count).filter(|at| (*at > last || body.is_some_and(|body| *at < body)) && is_author_statement(&self.paragraphs[*at].text)).collect();
        for at in &named {
            aside[*at].get_or_insert(Group::Author);
        }
        for pair in named.windows(2).filter(|pair| pair[0] > last) {
            let style = |at: usize| (self.paragraphs[at].font.as_str(), (self.paragraphs[at].size * 50.0).round() as i32);
            for at in pair[0] + 1..pair[1] {
                if style(at) == style(pair[0]) && !is_caption(&self.paragraphs[at].text) && !self.paragraphs[at].text.contains(" | ") {
                    aside[at].get_or_insert(Group::Author);
                }
            }
        }
    }

    /// The first mention of each figure in these paragraphs, in the order of the figures. A caption is no mention, unless the
    /// text names no figure at all.
    fn figures(&self, from: usize, to: usize, text: &Amounts) -> Vec<(u32, usize)> {
        let mentions = |captions: bool| {
            let mut found: Vec<(u32, usize)> = Vec::new();
            for at in (from..to).filter(|at| text.between(*at, at + 1) > 0 && !self.contents.contains(at) && (captions || !is_caption(&self.paragraphs[*at].text))) {
                for figure in figures_in(&self.paragraphs[at].text) {
                    if found.last().map_or(from > 0 || figure == 1, |(last, _)| figure == last + 1) {
                        found.push((figure, at));
                    }
                }
            }
            found
        };
        let found = mentions(false);
        if found.is_empty() { mentions(true) } else { found }
    }

    /// One place for each figure; figures that are first named in the same paragraph share it.
    fn by_figures(&self, from: usize, to: usize, text: &Amounts) -> Vec<(Vec<u32>, usize)> {
        let found = self.figures(from, to, text);
        let mut places: Vec<(Vec<u32>, usize)> = Vec::new();
        if (2..=8).contains(&found.len()) {
            for (figure, at) in found {
                match places.last_mut().filter(|(_, last)| *last == at) {
                    Some((figures, _)) => figures.push(figure),
                    None => places.push((vec![figure], at)),
                }
            }
        }
        if places.len() < 2 { Vec::new() } else { places }
    }

    /// The text before the first section of the body, without a heading of its own, after the abstract.
    fn opening(&self, sections: &[Section], body: usize, text: &Amounts) -> Option<usize> {
        if sections.iter().any(|section| section.at == body && matches!(section.kind, Kind::Introduction | Kind::Background)) {
            return None;
        }
        let style = self.body_style();
        let paragraphs: Vec<usize> = (0..body).filter(|at| text.between(*at, at + 1) >= SHORT_START && ends_a_sentence(&self.paragraphs[*at].text)).collect();
        let is_body = |at: &usize| (0.97..=1.03).contains(&self.paragraphs[*at].size) && self.paragraphs[*at].font == style.0;
        let (summary, rest) = paragraphs.split_first()?;
        if self.paragraphs[*summary].size > 0.0 && !is_body(summary) {
            return rest.iter().copied().find(is_body);
        }
        // An abstract in the style of the body: known by its heading, one paragraph, and much text after it.
        let headed = sections.iter().any(|section| section.kind == Kind::Front && section.at < *summary);
        let next = *rest.first()?;
        let own_heading = sections.iter().any(|section| section.at > *summary && section.at <= next);
        (headed && !own_heading && text.between(next, body) > text.between(0, next)).then_some(next)
    }

    fn stops(&self, sections: &[Section], text: &Amounts) -> Vec<Stop> {
        let count = self.paragraphs.len();
        let body = self.body_start(sections).unwrap_or(0);
        let mut stops: Vec<(Name, usize)> = Vec::new();
        let opening = self.opening(sections, body, text);
        if text.between(0, opening.unwrap_or(body)) >= SHORT_START {
            stops.push((Name::Overview, 0));
        }
        stops.extend(opening.map(|at| (Name::Opening, at)));
        let tops: Vec<usize> = (0..sections.len()).filter(|index| sections[*index].level == 1 && sections[*index].at >= body).collect();
        for (index, top) in tops.iter().enumerate() {
            let section = &sections[*top];
            let next = tops.get(index + 1).copied();
            let end = next.map_or(count, |next| sections[next].at);
            if text.between(section.at, end) == 0 {
                continue;
            }
            let below: Vec<&Section> = sections[top + 1..next.unwrap_or(sections.len())].iter().filter(|below| below.level == 2 && text.between(below.at, end) > 0).collect();
            let large = text.share(section.at, end) > LARGE && section.kind != Kind::Methods;
            if large && (2..=6).contains(&below.len()) {
                let own = text.share(section.at, below[0].at) > OWN_TEXT;
                if own {
                    stops.push((Name::Heading(section.title.clone()), section.at));
                }
                for (place, below) in below.iter().enumerate() {
                    stops.push((Name::Heading(below.title.clone()), if place == 0 && !own { section.at } else { below.at }));
                }
                continue;
            }
            let figures = if large && below.is_empty() { self.by_figures(section.at, end, text) } else { Vec::new() };
            if figures.is_empty() {
                stops.push((Name::Heading(section.title.clone()), section.at));
            }
            for (place, (figures, at)) in figures.into_iter().enumerate() {
                stops.push((Name::Figures { section: section.title.clone(), figures }, if place == 0 { section.at } else { at }));
            }
        }
        self.joined(stops, sections, text)
    }

    fn stops_without_sections(&self, text: &Amounts) -> (Step, Vec<Stop>) {
        let count = self.paragraphs.len();
        let figures = self.by_figures(0, count, text);
        if !figures.is_empty() {
            let mut stops = Vec::new();
            if text.between(0, figures[0].1) >= SHORT_START {
                stops.push((Name::Overview, 0));
            }
            stops.extend(figures.into_iter().map(|(figures, at)| (Name::Figures { section: String::new(), figures }, at)));
            return (Step::Figures, self.joined(stops, &[], text));
        }
        let parts = ((text.all() as f64 / PART).round() as usize).clamp(1, MAXIMUM_STOPS);
        let mut stops: Vec<(Name, usize)> = Vec::new();
        for part in 0..parts {
            let wanted = text.all() * part / parts;
            // The start of the paragraph that is nearest to the even place.
            let at = (0..count).filter(|at| text.between(*at, at + 1) > 0).min_by_key(|at| text.between(0, *at).abs_diff(wanted)).unwrap_or(0);
            if stops.last().is_none_or(|(_, last)| at > *last) {
                stops.push((Name::Part(stops.len() + 1), at));
            }
        }
        // One part is no division.
        if stops.len() < 2 {
            stops.clear();
        }
        (Step::Parts, self.joined(stops, &[], text))
    }

    /// The stops with their sections, at most 12: the two neighbours with the least text become one, again and again. The first
    /// stop holds what stands before it.
    fn joined(&self, stops: Vec<(Name, usize)>, sections: &[Section], text: &Amounts) -> Vec<Stop> {
        let count = self.paragraphs.len();
        let mut stops = stops;
        if let Some(first) = stops.first_mut() {
            first.1 = 0;
        }
        while stops.len() > MAXIMUM_STOPS {
            let end = |at: usize| stops.get(at).map_or(count, |(_, start)| *start);
            let pair = (0..stops.len() - 1).min_by_key(|at| text.between(stops[*at].1, end(at + 2))).unwrap_or(0);
            let (second, _) = stops.remove(pair + 1);
            // The stop lists all its sections; its name has the first heading and the last one.
            if let (Name::Heading(first) | Name::Joined(first, _), Name::Heading(last) | Name::Joined(_, last)) = (&stops[pair].0, &second) {
                stops[pair].0 = Name::Joined(first.clone(), last.clone());
            }
        }
        let starts: Vec<usize> = stops.iter().map(|(_, at)| *at).chain([count]).collect();
        stops
            .into_iter()
            .enumerate()
            .map(|(index, (name, at))| Stop { name, at, sections: (0..sections.len()).filter(|section| (starts[index]..starts[index + 1]).contains(&sections[*section].at) && text.between(sections[*section].at, sections[*section].at + 1) > 0).collect() })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Beside the passages: the `metadata` of the source
// ---------------------------------------------------------------------------------------------------------------

/// Puts the sections, the places, the set-aside marks and the stops into the `metadata` of a source, by the ids of its
/// passages. The passages of the source must be these paragraphs, one for one; else the record says only that the source is a
/// document, and nothing is set aside.
pub fn attach(source: &mut Value, paragraphs: &[Paragraph], outline: &[Entry]) {
    let value = matching(source, paragraphs, outline).unwrap_or_else(|| json!({"version": 1, "step": Step::Parts.code(), "sections": [], "stops": [], "aside": {}, "places": {}}));
    if let Some(metadata) = source.get_mut("metadata").and_then(Value::as_object_mut) {
        metadata.insert(FIELD.into(), value);
    }
}

fn matching(source: &Value, paragraphs: &[Paragraph], outline: &[Entry]) -> Option<Value> {
    let ids: Vec<String> = match source.get("snippets").and_then(Value::as_array) {
        Some(snippets) if snippets.len() == paragraphs.len() && snippets.iter().zip(paragraphs).all(|(snippet, paragraph)| snippet["text"].as_str() == Some(paragraph.text.trim())) => {
            snippets.iter().filter_map(|snippet| snippet["id"].as_str().map(str::to_string)).collect()
        }
        _ => return None,
    };
    if ids.is_empty() || ids.len() != paragraphs.len() {
        return None;
    }
    Some(structure(paragraphs, outline).to_value(paragraphs, &ids))
}

impl Structure {
    fn to_value(&self, paragraphs: &[Paragraph], ids: &[String]) -> Value {
        // Pages are counted from 1 here, as a person counts them.
        let page = |at: usize| paragraphs[at].pages.first().map_or(Value::Null, |page| json!(page + 1));
        let sections: Vec<Value> = self.sections.iter().map(|section| json!({"title": section.title, "level": section.level, "page": page(section.at), "from": ids[section.at]})).collect();
        let stops: Vec<Value> = self
            .stops
            .iter()
            .enumerate()
            .map(|(index, stop)| {
                let end = self.stops.get(index + 1).map_or(ids.len(), |next| next.at);
                let read = (stop.at..end).filter(|at| self.aside[*at].is_none());
                let last = read.filter_map(|at| paragraphs[at].pages.last()).max().map_or(Value::Null, |page| json!(page + 1));
                let mut value = json!({"kind": "section", "page": page(stop.at), "last_page": last, "from": ids[stop.at], "sections": stop.sections});
                match &stop.name {
                    Name::Overview => value["kind"] = json!("overview"),
                    Name::Opening => value["kind"] = json!("opening"),
                    Name::Heading(title) => value["title"] = json!(title),
                    Name::Joined(first, last) => value["title"] = json!([first, last]),
                    Name::Figures { section, figures } => {
                        value["kind"] = json!("figures");
                        value["title"] = json!(section);
                        value["figures"] = json!(figures);
                    }
                    Name::Part(number) => {
                        value["kind"] = json!("part");
                        value["number"] = json!(number);
                    }
                }
                value
            })
            .collect();
        let aside: Map<String, Value> = ids.iter().zip(&self.aside).filter_map(|(id, group)| Some((id.clone(), json!((*group)?.code())))).collect();
        // [page, left, bottom, right, top] in points, or [page] when only the page is known.
        let short = |value: f32| json!((f64::from(value) * 10.0).round() / 10.0);
        let places: Map<String, Value> = ids
            .iter()
            .zip(paragraphs)
            .filter(|(_, paragraph)| !paragraph.pages.is_empty())
            .map(|(id, paragraph)| {
                let list: Vec<Value> = match paragraph.places.is_empty() {
                    true => paragraph.pages.iter().map(|page| json!([page + 1])).collect(),
                    false => paragraph.places.iter().map(|place| json!([place.page + 1, short(place.left), short(place.bottom), short(place.right), short(place.top)])).collect(),
                };
                (id.clone(), Value::Array(list))
            })
            .collect();
        json!({"version": 1, "step": self.step.code(), "sections": sections, "stops": stops, "aside": aside, "places": places})
    }
}

fn record(source: &Value) -> Option<&Value> {
    source.pointer("/metadata")?.get(FIELD).filter(|record| record["version"] == 1)
}

/// The id of the passage that a fragment comes from: a long passage is cut into "s000001.p001", "s000001.p002" for the AI.
fn whole_id(id: &str) -> &str {
    match id.rsplit_once(".p") {
        Some((whole, number)) if number.len() >= 3 && number.bytes().all(|byte| byte.is_ascii_digit()) => whole,
        _ => id,
    }
}

fn id_of(snippet: &Value) -> &str {
    snippet.get("id").and_then(Value::as_str).unwrap_or_default()
}

/// Why a passage is set aside, or `None` when the AI reads it (always, for a source without sections).
pub fn set_aside<'a>(source: &'a Value, id: &str) -> Option<&'a str> {
    record(source)?.get("aside")?.get(whole_id(id))?.as_str()
}

/// The headings of a document with their levels. Empty for a document without any, which is divided by its figures or into parts.
pub fn headings(source: &Value) -> Vec<(&str, u64)> {
    let Some(record) = record(source).filter(|record| !matches!(record["step"].as_str(), Some("figures" | "parts"))) else { return Vec::new() };
    record["sections"].as_array().into_iter().flatten().filter_map(|section| Some((section["title"].as_str()?, section["level"].as_u64().unwrap_or(1)))).collect()
}

/// What a common heading names, as one word: "methods", "references". Empty for a heading of its own.
pub fn common_name(title: &str) -> &'static str {
    match kind_of(title) {
        Kind::Front => "front",
        Kind::Introduction => "introduction",
        Kind::Background => "background",
        Kind::Methods => "methods",
        Kind::Body => "body",
        Kind::References => "references",
        Kind::Contents | Kind::Author | Kind::Other => "",
    }
}

/// The figures of a document that it has a caption for, in order.
pub fn drawn_figures(source: &Value) -> Vec<u32> {
    let captions = read_by_ai(source).into_iter().filter_map(|snippet| Some(snippet["text"].as_str()?.to_string())).filter(|text| is_caption(text));
    let mut figures: Vec<u32> = captions.filter_map(|text| figures_in(&text.split_whitespace().take(3).collect::<Vec<_>>().join(" ")).first().copied()).collect();
    figures.sort_unstable();
    figures.dedup();
    figures
}

/// The last page of a passage, counted from 1.
pub fn last_page(source: &Value, id: &str) -> Option<u64> {
    record(source)?.get("places")?.get(whole_id(id))?.as_array()?.iter().filter_map(|place| place.get(0)?.as_u64()).max()
}

/// The passages that go to the AI, in order: all of them, for a source without sections.
pub fn read_by_ai(source: &Value) -> Vec<Value> {
    let snippets = source.get("snippets").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    snippets.iter().filter(|snippet| set_aside(source, id_of(snippet)).is_none()).cloned().collect()
}

/// A stop of a source: its title in the language of the piece, and the place of its first passage among the snippets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    pub start: usize,
}

/// The chapters that the document gives, or `None` for a source without them.
pub fn chapters(source: &Value, vi: bool) -> Option<Vec<Chapter>> {
    // Change join-files: a page joined from several files has one stop for each file.
    if let Some(stops) = crate::join::stops(source) {
        return Some(stops);
    }
    let stops = record(source)?.get("stops")?.as_array().filter(|stops| !stops.is_empty())?;
    let mut positions: HashMap<&str, usize> = HashMap::new();
    for (at, snippet) in source.get("snippets")?.as_array()?.iter().enumerate() {
        positions.entry(whole_id(id_of(snippet))).or_insert(at);
    }
    let chapters: Option<Vec<Chapter>> = stops.iter().map(|stop| Some(Chapter { title: title_of(stop, vi), start: *positions.get(stop.get("from")?.as_str()?)? })).collect();
    chapters.filter(|chapters| chapters.windows(2).all(|pair| pair[0].start < pair[1].start))
}

/// Whether the first stop of a document is its overview: the abstract and what stands before the first section, which say
/// in short what the sections say in full.
pub fn opens_with_overview(source: &Value) -> bool {
    record(source).is_some_and(|record| record["stops"][0]["kind"] == "overview")
}

fn title_of(stop: &Value, vi: bool) -> String {
    let heading = match &stop["title"] {
        Value::Array(ends) => ends.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" – "),
        title => title.as_str().unwrap_or_default().to_string(),
    };
    let text = match stop["kind"].as_str() {
        Some("overview") => if vi { "Tổng quan" } else { "Overview" }.to_string(),
        Some("opening") => if vi { "Phần mở đầu" } else { "Opening" }.to_string(),
        Some("figures") => {
            let figures: Vec<u64> = stop["figures"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
            let numbers = match figures.as_slice() {
                [first, .., last] => format!("{first}–{last}"),
                [one] => one.to_string(),
                [] => String::new(),
            };
            let figure = if vi { format!("Hình {numbers}") } else { format!("Fig. {numbers}") };
            if heading.is_empty() { figure } else { format!("{heading}, {figure}") }
        }
        Some("part") => {
            let part = format!("{} {}", if vi { "Phần" } else { "Part" }, stop["number"]);
            match (stop["page"].as_u64(), stop["last_page"].as_u64()) {
                (Some(first), Some(last)) if first < last => format!("{part}, {} {first}–{last}", if vi { "trang" } else { "pages" }),
                (Some(first), Some(_)) => format!("{part}, {} {first}", if vi { "trang" } else { "page" }),
                _ => part,
            }
        }
        _ => heading,
    };
    // One line, without control characters, not longer than a chapter title may be.
    text.chars().map(|ch| if ch.is_control() { ' ' } else { ch }).take(240).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[path = "sections/places.rs"]
mod places;
#[cfg(test)]
use places::divided_by_distill;
use places::TextGroup;
pub use places::{full_text, is_document, page_data, shown_passages, Places};

#[path = "sections/route.rs"]
mod route;
#[cfg(test)]
use route::label;

#[path = "sections/title.rs"]
mod title;
pub use title::title_of_document;

#[cfg(test)]
#[path = "sections/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "sections/route_tests.rs"]
mod route_tests;
