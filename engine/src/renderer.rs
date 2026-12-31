//! Controlled, offline page renderer for validated contracts.
//!
//! The interactive learning page and the lecture deck are ported here. Process
//! figures are still deferred, so `figures` is always empty.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::deck;
use crate::models;
use crate::picture_slides;
use crate::pyjson;

const READER_CSS: &str = include_str!("../assets/reader/reader.css");
const READER_JS: &str = include_str!("../assets/reader/reader.js");
/// Edit mode of the study page (change `editor-finishing`, M2): these are added to the page in edit mode only.
const READER_EDIT_CSS: &str = include_str!("../assets/reader/reader-edit.css");
const READER_EDIT_JS: &str = include_str!("../assets/reader/reader-edit.js");
/// Ask AI on the selection (change `editor-finishing`, M3): the box both editors share, in edit mode only.
const ASK_CSS: &str = include_str!("../assets/reader/ask-ai.css");
const ASK_JS: &str = include_str!("../assets/reader/ask-ai.js");
/// Added to the script of a page whose transcript or quotes a person hid.
const READER_CUT_JS: &str = include_str!("../assets/reader/reader-cut.js");
/// The page of a piece made from a document: its full text by section (change `paper-profile`, T3).
const READER_DOCUMENT_JS: &str = include_str!("../assets/reader/reader-document.js");
const READER_DOCUMENT_CSS: &str = include_str!("../assets/reader/reader-document.css");
const READER_ROUTE_JS: &str = include_str!("../assets/reader/reader-route.js");
const READER_ROUTE_CSS: &str = include_str!("../assets/reader/reader-route.css");
/// The digest of a document (change `paper-profile`, T8), only on the page of a piece that has one; and its texts in the editor.
pub(crate) const READER_DIGEST_JS: &str = include_str!("../assets/reader/reader-digest.js");
const READER_DIGEST_EDIT_JS: &str = include_str!("../assets/reader/reader-digest-edit.js");
const READER_DIGEST_CSS: &str = include_str!("../assets/reader/reader-digest.css");
/// Tells the app where the person is reading, and goes back there. Never in a saved or exported page.
const READER_KEYS_JS: &str = include_str!("../assets/reader/reader-keys.js");
const READER_KEYS_CSS: &str = include_str!("../assets/reader/reader-keys.css");
const READER_PLACE_JS: &str = include_str!("../assets/reader/reader-place.js");
const SAVED_FILE_JS: &str = include_str!("../assets/reader/saved-file.js");
const SAVED_FILE_CSS: &str = include_str!("../assets/reader/saved-file.css");
const READER_ORIGINAL_JS: &str = include_str!("../assets/reader/reader-original.js");
const READER_ORIGINAL_CSS: &str = include_str!("../assets/reader/reader-original.css");
const READER_APP_JS: &str = include_str!("../assets/reader/reader-app.js");
const READER_APP_CSS: &str = include_str!("../assets/reader/reader-app.css");
const READER_TIMELINE_JS: &str = include_str!("../assets/reader/reader-timeline.js");
const READER_TIMELINE_CSS: &str = include_str!("../assets/reader/reader-timeline.css");
const READER_FOCUS_JS: &str = include_str!("../assets/reader/reader-focus.js");
const READER_FOCUS_CSS: &str = include_str!("../assets/reader/reader-focus.css");
/// The line of reader.js that draws the page. The code of a changed page goes in before it, inside the same function.
pub(crate) const READER_BOOT: &str = "showLimitations();renderViews();placeFigures();chapterNotes();emptyDetail();renderSource();";
const THEME_JS: &str = include_str!("../../ui/theme.js");
/// The sign beside the wordmark is larger than the word; without its own line height the word stands in line with the
/// deck's title.
pub(crate) const WORDMARK_LINE: &str = "\n.wordmark span{line-height:0}";
const LECTURE_CSS: &str = include_str!("../assets/reader/lecture.css");
const LECTURE_LAYOUTS_CSS: &str = include_str!("../assets/reader/lecture-layouts.css");
const LECTURE_JS: &str = include_str!("../assets/reader/lecture.js");
const SLIDE_LAYOUTS_CSS: &str = include_str!("../assets/reader/slide-layouts.css");
const SLIDE_DATA_CSS: &str = include_str!("../assets/reader/slide-data.css");
const SLIDE_LOOKS_CSS: &str = include_str!("../assets/reader/slide-looks.css");
const FIGURES_CSS: &str = include_str!("../assets/reader/figures.css");
const FIGURES_JS: &str = include_str!("../assets/reader/figures.js");
const CHART_LIBRARY: &str = include_str!("../assets/reader/echarts.charts.min.js");
const CHARTS_CSS: &str = include_str!("../assets/reader/charts.css");
const CHARTS_JS: &str = include_str!("../assets/reader/charts.js");
const LECTURE_EDIT_CSS: &str = include_str!("../assets/reader/lecture-edit.css");
const LECTURE_EDIT_JS: &str = include_str!("../assets/reader/lecture-edit.js");
const LECTURE_MOVE_CSS: &str = include_str!("../assets/reader/lecture-move.css");
const LECTURE_BLOCKS_CSS: &str = include_str!("../assets/reader/lecture-blocks.css");
const LECTURE_BLOCKS_JS: &str = include_str!("../assets/reader/lecture-blocks.js");
const SOURCE_CARD_CSS: &str = include_str!("../assets/reader/source-card.css");
const SOURCE_CARD_JS: &str = include_str!("../assets/reader/source-card.js");
const LECTURE_SOURCE_CSS: &str = include_str!("../assets/reader/lecture-source.css");
const REPLAYED_CSS: &str = include_str!("../assets/reader/replayed.css");
const REPLAYED_JS: &str = include_str!("../assets/reader/replayed.js");
const SCREEN_CSS: &str = include_str!("../assets/reader/screen.css");
const SCREEN_JS: &str = include_str!("../assets/reader/screen.js");
const SCREEN_SLIDE_CSS: &str = include_str!("../assets/reader/screen-slide.css");
const PICTURE_SLIDE_CSS: &str = include_str!("../assets/reader/picture-slide.css");
const LOOK_DETAILS: &str = include_str!("look_details.json");
const BRICOLAGE: &[u8] = include_bytes!("../../ui/fonts/bricolage-grotesque.woff2");

/// Python `html.escape` with its default quote=True.
pub(crate) fn escape(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            character => out.push(character),
        }
    }
    out
}

/// Python `json.dumps(data, ensure_ascii=False)` then the reader's escapes.
fn learning_data_json(
    source: &Value,
    knowledge: &Value,
    presentation: &Value,
    replayed_sections: &[String],
    left_out: Option<&Value>,
    document: Option<&Value>,
) -> String {
    let source_whole = source;
    let mut source = source.clone();
    let mut frames = Value::Null;
    if let Some(map) = source.as_object_mut() {
        // A page joined from several files keeps where each file starts, so a time can be shown with its file.
        let joined = if crate::join::is_joined(&source_whole) { source_whole.pointer("/metadata/chapters").cloned() } else { None };
        map.shift_remove("metadata");
        if let Some(chapters) = joined {
            map.insert("joined".into(), chapters);
        }
        // The screen track is read by the app only; the page does not carry it. The frames of the screen
        // additions (task F5) travel in the `screen` part of the page data, once each, and not in the source.
        map.shift_remove(crate::screen::SCREEN_TRACK);
        frames = map.shift_remove(crate::screen_frames::FRAMES_KEY).unwrap_or(Value::Null);
        // The pictures of the slides of a deck belong to the deck, which shows them as the source of an `img`.
        map.shift_remove(crate::pictures::PICTURES_KEY);
    }
    let mut knowledge = knowledge.clone();
    let mut additions = Value::Null;
    if let Some(map) = knowledge.as_object_mut() {
        additions = map.shift_remove(crate::screen_additions::ADDITIONS_FIELD).unwrap_or(Value::Null);
        // The page gets what it shows of the digest with the data of the document (`digest_page`).
        map.shift_remove(crate::document_digest::FIELD);
    }
    let mut data = Map::new();
    data.insert("source".into(), source);
    data.insert("knowledge".into(), knowledge);
    data.insert("presentation".into(), presentation.clone());
    let mut reader = json!({"note_leaf_limits": crate::chapters::note_leaf_limits_value()});
    // Only a page that marks a section carries the list, so other pages keep their bytes.
    if !replayed_sections.is_empty() {
        reader["replayed_sections"] = json!(replayed_sections);
    }
    if let Some(left_out) = left_out {
        reader["left_out"] = left_out.clone();
    }
    data.insert("reader".into(), reader);
    // Only a page whose piece has screen additions carries them (task F5), so every other page keeps its bytes.
    if additions.as_array().is_some_and(|list| !list.is_empty()) {
        let frames = if frames.is_object() { frames } else { json!({}) };
        data.insert("screen".into(), json!({"additions": additions, "frames": frames}));
    }
    if let Some(document) = document {
        data.insert("document".into(), document.clone());
    }
    pyjson::dumps(&Value::Object(data))
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

fn has_chart(plan: Option<&Value>) -> bool {
    plan.and_then(|plan| plan["figures"].as_array()).is_some_and(|figures| {
        figures.iter().any(|figure| figure["type"] == "chart")
    })
}

fn append_chart_assets(css: &mut String, scripts: &mut String) {
    css.push_str(CHARTS_CSS);
    let styles = crate::chart_map::drawing_styles().to_string().replace('<', "\\u003c");
    scripts.push_str(&format!(r#"<script type="application/json" id="distill-chart-styles">{styles}</script>"#));
    scripts.push_str(&format!(r#"<script id="distill-chart-library">{CHART_LIBRARY}</script>"#));
    scripts.push_str(&format!("<script>{CHARTS_JS}</script>"));
}

/// The screen additions as plain text, for a reader without scripts (inside `<noscript>`). Every stored
/// string is escaped as text. The frames are not drawn here: they need the page's script to be enlarged.
fn screen_fallback(additions: &[Value], vi: bool) -> String {
    let heading = if vi { "Từ màn hình" } else { "From the screen" };
    let mut out = String::new();
    for addition in additions {
        out.push_str(&format!(
            "<details class=\"screen-fallback\"><summary>{heading}, {}</summary><ul>",
            clock(addition.get("second").and_then(Value::as_f64).unwrap_or(0.0))
        ));
        for item in array(addition, "items") {
            let mut line = String::new();
            if let Some(label) = item.get("label").and_then(Value::as_str) {
                line.push_str(&format!("{}: ", escape(label)));
            }
            line.push_str(&escape(text(&item, "text")));
            out.push_str(&format!("<li>{line}</li>"));
        }
        out.push_str("</ul></details>");
    }
    out
}

/// The full text of a document by section, for a reader without scripts.
fn document_fallback(source: &Value, vi: bool, not_read: &str) -> String {
    let texts = map_by_id(source, "snippets");
    let mut out = String::new();
    for group in crate::sections::full_text(source, vi) {
        let note: Vec<&str> = group.pages.as_deref().into_iter().chain(group.aside.then_some(not_read)).collect();
        let note = if note.is_empty() { String::new() } else { format!(" ({})", note.join(" · ")) };
        out.push_str(&format!("<h3>{}</h3>", escape(format!("{}{note}", group.title))));
        for passage in group.ids.iter().filter_map(|id| texts.get(id)) {
            out.push_str(&format!("<p>{}</p>", escape(text(passage, "text"))));
        }
    }
    out
}

pub fn render_page(
    source: &Value,
    knowledge: &Value,
    presentation: &Value,
    output: &Path,
    figures: Option<&Value>,
) -> Result<std::path::PathBuf, String> {
    let page = study_page(source, knowledge, presentation, figures)?;
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    write_page(output, &page)
}

/// The study page as one string (what `render_page` writes). Review notes that name internal ids are drawn in words
/// (`note_labels`); the records are checked as they were saved.
pub fn study_page(
    source: &Value,
    knowledge: &Value,
    presentation: &Value,
    figures: Option<&Value>,
) -> Result<String, String> {
    draw_study_page(source, knowledge, presentation, figures, None, false)
}

/// The study page as a release copy: without its review notes (`release_copy`).
pub fn study_page_for_release(
    source: &Value,
    knowledge: &Value,
    presentation: &Value,
    figures: Option<&Value>,
) -> Result<String, String> {
    draw_study_page(source, knowledge, presentation, figures, None, true)
}

/// The study page in edit mode, in the app only. `marks` is what the editing script needs to know (`page_edits`).
pub fn study_page_for_edit(
    source: &Value,
    knowledge: &Value,
    presentation: &Value,
    figures: Option<&Value>,
    marks: &Value,
) -> Result<String, String> {
    draw_study_page(source, knowledge, presentation, figures, Some(marks), false)
}

/// The widths at which a deck presents, and the same with a phone held sideways, which is narrower than a desktop.
const PRESENTING: [(&str, &str); 3] = [
    (
        "@media screen and (min-width:761px){",
        "@media screen and (min-width:761px),screen and (orientation:landscape) and (pointer:coarse) and (min-width:560px){",
    ),
    (
        "@media (min-width:761px){",
        "@media (min-width:761px),(orientation:landscape) and (pointer:coarse) and (min-width:560px){",
    ),
    (
        "matchMedia('screen and (min-width: 761px)')",
        "matchMedia('screen and (min-width: 761px), screen and (orientation: landscape) and (pointer: coarse) and (min-width: 560px)')",
    ),
];

/// A saved page or deck as the file of an export (change export-html-fixes): with what such a file needs when it is read
/// on its own. The saved page in the library stays as it is, so a piece made before this has it too.
pub fn for_export(page: &str) -> String {
    let deck = page.contains(r#"<main id="deck""#);
    let page = if deck {
        PRESENTING.iter().fold(page.to_string(), |page, (usual, saved)| page.replace(usual, saved))
    } else {
        with_reading_focus(page)
    };
    match (page.find("</head>"), page.rfind("</body>")) {
        (Some(head), Some(body)) if head < body => format!(
            "{}<style>{SAVED_FILE_CSS}</style>{}<script>{SAVED_FILE_JS}</script>{}",
            &page[..head],
            &page[head..body],
            &page[body..]
        ),
        _ => page,
    }
}

/// A page on its way to the app's reader: with the script that keeps the reading place.
pub fn with_reading_place(page: &str) -> String {
    match page.rfind("</body>") {
        Some(at) => format!("{}<script>{READER_PLACE_JS}</script>{}", &page[..at], &page[at..]),
        None => page.to_string(),
    }
}

/// The reading shortcuts and the history of places for a reading page. They are added when the page is shown, so the saved
/// file stays as it is and a piece made before has them too. They take the keys before a page's own shortcuts do.
fn with_reading_keys(page: &str) -> String {
    match page.rfind("</body>") {
        Some(at) if page.contains(r#"id="source-browser""#) => format!("{}<style>{READER_KEYS_CSS}</style><script>{READER_KEYS_JS}</script>{}", &page[..at], &page[at..]),
        _ => page.to_string(),
    }
}

/// One layout for every reading page (change `one-layout`): a piece that is not made from a document gets the route of its
/// chapters. Its data says which it is; inside a text a quote is escaped, so only the record of a document reads like this.
fn with_reading_timeline(page: &str) -> String {
    match page.rfind("</body>") {
        Some(at) if page.contains(r#"id="source-browser""#) && !page.contains(r#""document": {"#) => {
            let script = READER_TIMELINE_JS.replacen("//@route", READER_ROUTE_JS, 1);
            format!("{}<style>{READER_ROUTE_CSS}{READER_TIMELINE_CSS}</style><script>{script}</script>{}", &page[..at], &page[at..])
        }
        _ => page.to_string(),
    }
}

/// Reading without distraction (change `reading-focus`): the notes of a text wait in the margin, the original's words look
/// unlike Distill's, and a claim of the study carries no label. For the app's view and the exported file.
fn with_reading_focus(page: &str) -> String {
    // The route comes first: what follows finds its column and puts the original's words at the right of it.
    let page = &with_reading_timeline(page);
    match page.rfind("</body>") {
        Some(at) if page.contains(r#"id="source-browser""#) => {
            format!("{}<style>{READER_FOCUS_CSS}</style><script>{READER_FOCUS_JS}</script>{}", &page[..at], &page[at..])
        }
        _ => page.to_string(),
    }
}

/// What only the app's reader adds: a short top, a search that needs no accents and keeps its hits, and a drawing whose
/// lines end on their boxes (change `reader-design-fixes`). Added when the page is shown, so the saved and exported file
/// stay as they are and a page made before has it too.
fn with_app_reading(page: &str) -> String {
    match page.rfind("</body>") {
        Some(at) if page.contains(r#"id="source-browser""#) => {
            format!("{}<style>{READER_APP_CSS}</style><script>{READER_APP_JS}</script>{}", &page[..at], &page[at..])
        }
        _ => page.to_string(),
    }
}

/// The page as the app's reader shows it. A piece made from a PDF also gets the script of "Open the original" (change
/// `paper-profile`, T5); every other page is the same as before. In its data a quote inside a text is escaped, so only the
/// record of the document itself reads like this.
pub fn for_reading(page: &str) -> String {
    let page = with_reading_place(&with_app_reading(&with_reading_focus(&with_reading_keys(page))));
    match page.rfind("</body>") {
        Some(at) if page.contains(r#""document": {"kind": "PDF""#) => {
            format!("{}<style>{READER_ORIGINAL_CSS}</style><script>{READER_ORIGINAL_JS}</script>{}", &page[..at], &page[at..])
        }
        _ => page,
    }
}

fn draw_study_page(
    source: &Value,
    knowledge: &Value,
    presentation: &Value,
    figures: Option<&Value>,
    edit: Option<&Value>,
    release: bool,
) -> Result<String, String> {
    models::validate_bundle(source, knowledge, presentation)?;
    let checked_figures = crate::figures::figure_plan_for_render(knowledge, source, figures)?;
    let figures = checked_figures.as_deref();
    let (whole_source, whole_knowledge) = (source, knowledge);
    // What a person set on the page. A page nobody edited has none of it and is drawn exactly as before.
    let shown = crate::page_edits::shown(source, knowledge, presentation, figures, edit.is_some());
    let (source, knowledge, presentation, figures) = match &shown {
        Some(shown) => (&shown.source, &shown.knowledge, &shown.presentation, shown.figures.as_ref()),
        None => (source, knowledge, presentation, figures),
    };
    let left_out = shown.as_ref().map(|shown| &shown.left_out).filter(|left| left.as_object().is_some_and(|left| !left.is_empty()));
    let no_transcript = left_out.is_some_and(|left| left["transcript"] == true);
    // The review notes are known by the text the app stored, so they go before the notes are put in words.
    let released = release.then(|| crate::release_copy::without_review_notes(knowledge));
    let knowledge = released.as_ref().unwrap_or(knowledge);
    // In edit mode every note keeps its place in its list, because an edit names it by that place.
    let in_words = match edit {
        Some(_) => crate::note_labels::labelled_in_place(source, knowledge),
        None => crate::note_labels::labelled(source, knowledge),
    };
    let knowledge = in_words.as_ref().unwrap_or(knowledge);
    let reader_js = if release { crate::release_copy::page_script(READER_JS) } else { READER_JS.to_string() };
    // The page shows section times in its timeline view: a section whose passages meet a part that
    // viewers replayed most is marked there (Y4b), by a script added only to such a page.
    let replayed = crate::most_replayed::counted_parts(source);
    let page_snippets = map_by_id(source, "snippets");
    let replayed_sections: Vec<String> = array(knowledge, "sections")
        .iter()
        .filter(|section| {
            passage_span(&strings(section, "snippet_ids"), &page_snippets)
                .is_some_and(|(start, end)| crate::most_replayed::overlaps(&replayed, start, end))
        })
        .filter_map(|section| section.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    let vi = knowledge.get("language").and_then(Value::as_str) == Some("vi");
    // A document has its own words and its full text by section; every other page is drawn as before.
    let needs: Vec<Vec<String>> = figures.map(|plan| array(plan, "figures")).unwrap_or_default().iter().map(|figure| crate::page_hidden::figure_needs(figure, whole_knowledge)).collect();
    let mut document = crate::sections::page_data(source, whole_source, whole_knowledge, &needs, vi);
    // A page whose full text a person hid carries no headings of it either.
    if let Some(document) = document.as_mut().filter(|_| no_transcript) {
        document["groups"] = json!([]);
    }
    let digest = document.as_ref().and_then(|_| crate::digest_page::page_data(knowledge));
    if let (Some(document), Some(digest)) = (document.as_mut(), &digest) {
        document["digest"] = digest.clone();
    }
    let document_words = document.is_some().then(|| crate::document_words::page(vi));
    let reader_js = match document {
        Some(_) => {
            let digest_js = if digest.is_some() { format!("{READER_DIGEST_JS}\n") } else { String::new() };
            crate::document_words::script(&reader_js).replacen(READER_BOOT, &format!("{READER_DOCUMENT_JS}\n{READER_ROUTE_JS}\n{digest_js}{READER_BOOT}"), 1)
        }
        None => reader_js,
    };
    let boot = if document.is_some() { format!("{}{READER_BOOT}", crate::document_words::JOIN) } else { READER_BOOT.to_string() };
    let encoded = learning_data_json(source, knowledge, presentation, &replayed_sections, left_out, document.as_ref());

    let mut fallback = digest.as_ref().map(|digest| crate::digest_page::fallback(digest, vi)).unwrap_or_default();
    for unit in array(knowledge, "units") {
        fallback.push_str(&format!(
            "<details><summary>{}</summary><p>{}</p><p>{}</p>",
            escape(text(&unit, "title")),
            escape(text(&unit, "summary")),
            escape(text(&unit, "explanation"))
        ));
        for caveat in array(&unit, "caveats").iter().filter_map(Value::as_str) {
            fallback.push_str(&format!("<p class=\"caveat\">{}</p>", escape(caveat)));
        }
        for evidence in array(&unit, "evidence") {
            fallback.push_str(&format!(
                "<blockquote>{}</blockquote>",
                escape(text(&evidence, "quote"))
            ));
        }
        fallback.push_str("</details>");
    }
    let mut source_fallback = String::new();
    for snippet in array(source, "snippets") {
        // The mark in front of a passage is its time, not its internal id; a passage with no time has no mark.
        let mark = match snippet.get("start").and_then(Value::as_f64) {
            Some(start) if start.is_finite() && start >= 0.0 => format!("<b>{}</b> ", clock(start)),
            _ => String::new(),
        };
        source_fallback.push_str(&format!("<p>{mark}{}</p>", escape(text(&snippet, "text"))));
    }
    if let Some(words) = &document_words {
        source_fallback = document_fallback(source, vi, words.not_read);
    }

    let source_fallback = if no_transcript {
        String::new()
    } else {
        format!("<details><summary>{}</summary>{source_fallback}</details>", if vi { "Toàn bộ nguồn" } else { "Complete source" })
    };

    let figure_sections = crate::figures::figure_sections(knowledge, figures);
    let mut css = READER_CSS.to_string();
    let mut scripts = match edit {
        Some(marks) => {
            css.push('\n');
            css.push_str(READER_EDIT_CSS);
            css.push('\n');
            css.push_str(ASK_CSS);
            let edit_js = if document.is_some() { crate::document_words::script(READER_EDIT_JS) } else { READER_EDIT_JS.to_string() };
            let edit_js = if digest.is_some() { format!("{}\n{READER_DIGEST_EDIT_JS}", crate::digest_page::edit_script(&edit_js)) } else { edit_js };
            let marks = pyjson::dumps(marks).replace('<', "\\u003c");
            let reader = reader_js.replacen(READER_BOOT, &format!("{edit_js}\n{boot}\nstartEditing();"), 1);
            format!(r#"<script type="application/json" id="distill-page-edit">{marks}</script><script>{ASK_JS}</script><script>{reader}</script>"#)
        }
        None if left_out.is_some() => format!("<script>{}</script>", reader_js.replacen(READER_BOOT, &format!("{READER_CUT_JS}\n{boot}"), 1)),
        None => format!("<script>{}</script>", reader_js.replacen(READER_BOOT, &boot, 1)),
    };
    if document.is_some() {
        css.push('\n');
        css.push_str(READER_DOCUMENT_CSS);
        css.push('\n');
        css.push_str(READER_ROUTE_CSS);
    }
    if digest.is_some() {
        css.push('\n');
        css.push_str(READER_DIGEST_CSS);
    }
    if figures.is_some_and(|plan| !array(plan, "figures").is_empty()) {
        css.push('\n');
        css.push_str(FIGURES_CSS);
        scripts.push_str(&format!("<script>{FIGURES_JS}</script>"));
    }
    if has_chart(figures) {
        append_chart_assets(&mut css, &mut scripts);
    }
    // A YouTube piece with stored video details shows its source card; other pages keep their bytes.
    let card = crate::source_card::of(source, vi);
    if card.is_some() {
        css.push('\n');
        css.push_str(SOURCE_CARD_CSS);
    }
    // Y3r (F1): a card that shows the length replaces the page's own "Source span" item.
    if card.as_ref().is_some_and(|card| !card.length.is_empty()) {
        scripts.push_str(&format!("<script>{SOURCE_CARD_JS}</script>"));
    }
    let card = card.map(|card| card.page_html(vi)).unwrap_or_default();
    if !replayed_sections.is_empty() {
        css.push('\n');
        css.push_str(REPLAYED_CSS);
        scripts.push_str(&format!("<script>{REPLAYED_JS}</script>"));
    }
    // A piece with screen additions shows them under their ideas (task F5); no other page gets this code.
    let screen_additions = array(knowledge, crate::screen_additions::ADDITIONS_FIELD);
    if !screen_additions.is_empty() {
        css.push('\n');
        css.push_str(SCREEN_CSS);
        let screen_js = if release { crate::release_copy::page_script(SCREEN_JS) } else { SCREEN_JS.to_string() };
        scripts.push_str(&format!("<script>{screen_js}</script>"));
        fallback.push_str(&screen_fallback(&screen_additions, vi));
    }
    let page = format!(
        r##"<!doctype html>
<html lang="{language}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="dark light"><meta name="referrer" content="no-referrer"><script>{theme_script}</script>
<title>{title} · Distill</title><style>{css}</style></head>
<body><a class="skip-link" href="#overview">{skip}</a>
<header class="reader-header"><a class="wordmark" href="#overview"><span aria-hidden="true">◈</span> Distill</a>
<span class="offline-label">{offline}</span>
<button id="theme-toggle" type="button">{light_mode}</button>
<button id="print-button" type="button">{print}</button></header>
<main id="reader"><section id="overview" class="orientation"><p class="eyebrow">{big_picture}</p>
<h1>{title}</h1><p class="main-question">{main_question}</p><p class="conclusion">{main_conclusion}</p>
<div id="source-meta" class="source-meta"></div>{card}<div id="global-limitations"></div></section>
<nav id="view-nav" class="view-nav" aria-label="{learning_views}"></nav>
<div class="learning-layout"><div id="visuals">{figure_sections}</div>
<aside id="detail-panel" class="detail-panel" aria-label="{idea_detail}"><div id="detail-content"></div></aside></div>
<details id="source-browser" class="source-browser"{browser}><summary class="transcript-heading">{original_transcript}</summary><div class="section-heading"><p>{preserve_source}</p></div>
<label class="search-label" for="source-search">{search_transcript}</label><input id="source-search" type="search" autocomplete="off">
<p id="source-result-count" class="subtle" aria-live="polite"></p><div id="transcript-list"></div><button id="load-source" type="button"></button></details>
<noscript><section><h2>{ideas_and_evidence}</h2>{fallback}{source_fallback}</section></noscript>
</main><p id="reader-status" class="sr-only" role="status" aria-live="polite"></p>
<footer>{footer}</footer>
<script type="application/json" id="learning-data">{encoded}</script>{scripts}</body></html>"##,
        language = escape(text(knowledge, "language")),
        theme_script = THEME_JS,
        title = escape(text(source, "title")),
        css = css,
        figure_sections = figure_sections,
        card = card,
        skip = if vi { "Đến nội dung" } else { "Skip to content" },
        offline = if vi {
            "Trang đã lưu · đọc ngoại tuyến"
        } else {
            "Saved page · offline reading"
        },
        light_mode = if vi { "Chế độ sáng" } else { "Light mode" },
        print = if vi { "In / PDF" } else { "Print / PDF" },
        big_picture = if vi { "BỨC TRANH TOÀN CẢNH" } else { "THE BIG PICTURE" },
        main_question = escape(text(knowledge, "main_question")),
        main_conclusion = escape(text(knowledge, "main_conclusion")),
        learning_views = if vi { "Các góc nhìn" } else { "Learning views" },
        idea_detail = if vi {
            "Chi tiết ý tưởng"
        } else {
            "Idea detail"
        },
        original_transcript = if let Some(words) = &document_words { words.full_text } else if vi { "Bản chép lời gốc" } else { "Original transcript" },
        preserve_source = if let Some(words) = &document_words {
            words.about_full_text
        } else if vi {
            "Giữ nguyên ngôn ngữ và mốc thời gian của nguồn."
        } else {
            "Original language and source times are preserved."
        },
        search_transcript = if let Some(words) = &document_words {
            words.search
        } else if vi {
            "Tìm trong bản chép lời"
        } else {
            "Search transcript"
        },
        ideas_and_evidence = if vi {
            "Các ý tưởng và bằng chứng"
        } else {
            "Ideas and evidence"
        },
        browser = if no_transcript { " hidden" } else { "" },
        footer = if let Some(words) = &document_words {
            words.footer
        } else if vi {
            "Một mô hình để khám phá nguồn. Liên kết video cần kết nối Internet."
        } else {
            "A mental model for exploring the source. Video links need an internet connection."
        },
        fallback = fallback,
        source_fallback = source_fallback,
        encoded = encoded,
        scripts = scripts,
    );
    Ok(page)
}

pub const SLIDE_THEMES: [&str; 7] = [
    "forest",
    "maroon",
    "navy",
    "contrast",
    "editorial",
    "slate",
    "workshop",
];

const DATA_LAYOUTS: [&str; 9] = [
    "pyramid",
    "pyramid-outline",
    "pyramid-left",
    "funnel",
    "big-numbers",
    "circle-stats",
    "bar-stats",
    "table",
    "table-3row",
];
// Slides that frame the talk arrive whole; the others reveal their items one advance at a time.
const STILL: [&str; 6] = ["title", "objectives", "question", "agenda", "divider", "limits"];

/// Python `time.strftime`-free clock: hours only when present.
pub(crate) fn clock(seconds: f64) -> String {
    let total = seconds as i64;
    let hours = total / 3600;
    let minutes = total % 3600 / 60;
    let rest = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

/// Shorten a verbatim quote at a word boundary, like Python's `excerpt`.
fn excerpt(text: &str, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let characters: Vec<char> = text.chars().collect();
    if characters.len() <= limit {
        return text;
    }
    let head: String = characters[..limit].iter().collect();
    let head = match head.rfind(' ') {
        Some(index) => head[..index].to_string(),
        None => head,
    };
    format!(
        "{} …",
        head.trim_end_matches(|character| matches!(character, ',' | ';' | ':'))
    )
}

pub(crate) fn time_link(video_id: Option<&str>, seconds: f64) -> String {
    match video_id {
        Some(video) => format!(
            r#"<a class="time" href="https://www.youtube.com/watch?v={video}&amp;t={}s" target="_blank" rel="noopener noreferrer">▶ {}</a>"#,
            seconds as i64,
            clock(seconds)
        ),
        None => format!(r#"<span class="time">{}</span>"#, clock(seconds)),
    }
}

/// The field of a passage, in memory only, that names its place in a document ("section 3.4, page 8").
const PLACE: &str = "place";

fn map_by_id(value: &Value, key: &str) -> HashMap<String, Value> {
    array(value, key)
        .into_iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_str)?.to_string();
            Some((id, item))
        })
        .collect()
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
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

fn cited(ids: &[String], units: &HashMap<String, Value>) -> Vec<Value> {
    let mut found = Vec::new();
    for id in ids {
        if let Some(unit) = units.get(id) {
            found.extend(array(unit, "evidence").into_iter().take(1));
        }
    }
    found
}

fn attribution(
    evidence: &Value,
    snippets: &HashMap<String, Value>,
    video_id: Option<&str>,
) -> String {
    let first_id = evidence
        .get("snippet_ids")
        .and_then(Value::as_array)
        .and_then(|ids| ids.first())
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(snippet) = snippets.get(first_id) else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(place) = snippet.get(PLACE).and_then(Value::as_str) {
        parts.push(escape(place));
    }
    if let Some(speaker) = snippet.get("speaker").and_then(Value::as_str) {
        if !speaker.is_empty() {
            parts.push(escape(speaker));
        }
    }
    if let Some(start) = snippet.get("start").and_then(Value::as_f64) {
        parts.push(time_link(video_id, start));
    }
    parts.join(" · ")
}

fn source_times(
    ids: &[String],
    units: &HashMap<String, Value>,
    snippets: &HashMap<String, Value>,
    video_id: Option<&str>,
) -> String {
    let mut starts: Vec<f64> = Vec::new();
    let mut places: Vec<String> = Vec::new();
    for evidence in cited(ids, units) {
        let snippet_id = evidence
            .get("snippet_ids")
            .and_then(Value::as_array)
            .and_then(|values| values.first())
            .and_then(Value::as_str)
            .unwrap_or_default();
        if let Some(place) = snippets.get(snippet_id).and_then(|snippet| snippet.get(PLACE)).and_then(Value::as_str) {
            if !places.iter().any(|known| known == place) {
                places.push(place.to_string());
            }
        }
        if let Some(start) = snippets
            .get(snippet_id)
            .and_then(|snippet| snippet.get("start"))
            .and_then(Value::as_f64)
        {
            if !starts.iter().any(|value| *value == start) {
                starts.push(start);
            }
        }
    }
    if !places.is_empty() {
        // The foot line is short: the first place, and more while they fit.
        let mut line = places[0].clone();
        for place in places[1..].iter().take(2).take_while(|place| place.chars().count() < 30) {
            line.push_str(&format!(" · {place}"));
        }
        return format!(r#"<span class="time">{}</span>"#, escape(line));
    }
    starts.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    starts
        .iter()
        .take(3)
        .map(|start| time_link(video_id, *start))
        .collect::<Vec<_>>()
        .join(" ")
}

/// First start to last end of the given snippets, in seconds; a missing or zero end counts as the
/// start. `None` when no snippet has a time.
fn passage_span(snippet_ids: &[String], snippets: &HashMap<String, Value>) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for snippet in snippet_ids.iter().filter_map(|id| snippets.get(id)) {
        let Some(start) = snippet.get("start").and_then(Value::as_f64) else {
            continue;
        };
        let end = snippet
            .get("end")
            .and_then(Value::as_f64)
            .filter(|end| *end != 0.0)
            .unwrap_or(start)
            .max(start);
        span = Some(match span {
            None => (start, end),
            Some((first, last)) => (first.min(start), last.max(end)),
        });
    }
    span
}

/// The "often replayed" label of a slide's foot line (Y4b, AC-M7), or nothing.
///
/// The slide's range comes from the passages its ideas cite: the first evidence of each idea (the
/// passages whose times the foot line shows), from the first start to the last end. The slide shows
/// the label when that range overlaps a counted part. A slide with no timed passage (an added
/// slide, an untimed source) has no range and no label; app-written slides (title, objectives,
/// question, agenda, dividers, recap, limits) cite no ideas here and never show it.
fn replayed_label(
    ids: &[String],
    units: &HashMap<String, Value>,
    snippets: &HashMap<String, Value>,
    parts: &[crate::most_replayed::Part],
    vi: bool,
) -> String {
    if parts.is_empty() {
        return String::new();
    }
    let cited_ids: Vec<String> = cited(ids, units)
        .iter()
        .flat_map(|evidence| strings(evidence, "snippet_ids"))
        .collect();
    let Some((start, end)) = passage_span(&cited_ids, snippets) else {
        return String::new();
    };
    if !crate::most_replayed::overlaps(parts, start, end) {
        return String::new();
    }
    let (label, meaning) = if vi {
        (
            "Được xem lại nhiều",
            "Người xem đã xem lại đoạn này của video nhiều hơn các đoạn khác. Đây là hành vi của người xem, không phải mức độ quan trọng.",
        )
    } else {
        (
            "Often replayed",
            "Viewers replayed this part of the video more than the rest. This shows viewer behaviour, not importance.",
        )
    };
    format!(
        r#"<span class="replayed" title="{meaning}">{label}<span class="sr-only"> ({meaning})</span></span>"#,
        meaning = escape(meaning),
    )
}

fn badges(statuses: &HashSet<String>, vi: bool) -> String {
    let labels = [
        ("uncertain", if vi { "Chưa chắc chắn" } else { "Uncertain" }),
        ("inference", if vi { "Suy luận" } else { "Inference" }),
        (
            "background",
            if vi {
                "Kiến thức bổ sung"
            } else {
                "Added background"
            },
        ),
    ];
    labels
        .iter()
        .filter(|(name, _)| statuses.contains(*name))
        .map(|(name, label)| format!(r#"<span class="status {name}">{label}</span>"#))
        .collect()
}

fn statuses_of(ids: &[String], units: &HashMap<String, Value>) -> HashSet<String> {
    ids.iter()
        .filter_map(|id| {
            units
                .get(id)
                .and_then(|unit| unit.get("status"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

fn quotes(
    evidence: &[Value],
    snippets: &HashMap<String, Value>,
    video_id: Option<&str>,
) -> String {
    evidence
        .iter()
        .map(|item| {
            format!(
                "<blockquote>{}<cite>{}</cite></blockquote>",
                escape(item.get("quote").and_then(Value::as_str).unwrap_or_default()),
                attribution(item, snippets, video_id)
            )
        })
        .collect()
}

fn notes_for(
    text: &str,
    ids: &[String],
    units: &HashMap<String, Value>,
    snippets: &HashMap<String, Value>,
    video_id: Option<&str>,
    vi: bool,
    edit: Option<(&str, usize)>,
) -> String {
    let mut body = String::new();
    for paragraph in text.split('\n') {
        if paragraph.trim().is_empty() {
            continue;
        }
        body.push_str(&format!("<p>{}</p>", escape(paragraph)));
    }
    if let Some((field, limit)) = edit {
        let placeholder = if vi {
            "Nhập lời bạn sẽ nói ở slide này."
        } else {
            "Type what you will say on this slide."
        };
        body = format!(
            r#"<div class="notes-text" data-field="{field}" data-limit="{limit}" data-lines data-placeholder="{placeholder}">{body}</div>"#
        );
    }
    let mut caveats: Vec<deck::Text> = Vec::new();
    for id in ids {
        if let Some(unit) = units.get(id) {
            caveats.extend(
                array(unit, "caveats")
                    .iter()
                    .filter_map(Value::as_str)
                    .map(deck::Text::plain),
            );
        }
    }
    caveats.truncate(3);
    if !caveats.is_empty() {
        let label = if vi { "Lưu ý" } else { "Caveats" };
        body.push_str(&format!(r#"<p class="notes-label">{label}</p>"#));
        body.push_str(&deck::items(&caveats, "caveats", "ul", false));
    }
    let from_source = cited(ids, units);
    if !from_source.is_empty() {
        let label = if vi {
            "Trích nguồn"
        } else {
            "From the source"
        };
        body.push_str(&format!(r#"<p class="notes-label">{label}</p>"#));
        body.push_str(&quotes(
            &from_source[..from_source.len().min(3)],
            snippets,
            video_id,
        ));
    }
    body
}

/// A list in the presenter notes under its label, or nothing. Plain items: a note is never a build step of the slide.
fn notes_list(label: &str, class: &str, values: &[String]) -> String {
    if values.is_empty() {
        return String::new();
    }
    let items: String = values.iter().map(|value| format!("<li>{}</li>", escape(value))).collect();
    format!(r#"<p class="notes-label">{label}</p><ul class="{class}">{items}</ul>"#)
}

fn chapter_start(
    chapter: &Value,
    sections: &HashMap<String, Value>,
    snippets: &HashMap<String, Value>,
) -> String {
    let mut starts: Vec<f64> = Vec::new();
    for section_id in strings(chapter, "section_ids") {
        if let Some(section) = sections.get(&section_id) {
            for snippet_id in strings(section, "snippet_ids") {
                if let Some(start) = snippets
                    .get(&snippet_id)
                    .and_then(|snippet| snippet.get("start"))
                    .and_then(Value::as_f64)
                {
                    starts.push(start);
                }
            }
        }
    }
    if starts.is_empty() {
        String::new()
    } else {
        clock(starts.iter().cloned().fold(f64::INFINITY, f64::min))
    }
}

fn chapter_ideas(
    chapter_id: &str,
    chapters: &HashMap<String, Value>,
    sections: &HashMap<String, Value>,
    units: &HashMap<String, Value>,
    overview_ids: &[String],
) -> HashSet<String> {
    let mut roots: Vec<String> = Vec::new();
    if let Some(chapter) = chapters.get(chapter_id) {
        roots.extend(strings(chapter, "unit_ids"));
        for section_id in strings(chapter, "section_ids") {
            if let Some(section) = sections.get(&section_id) {
                roots.extend(strings(section, "unit_ids"));
            }
        }
    } else {
        roots.extend(overview_ids.iter().cloned());
    }
    let mut found = HashSet::new();
    let mut stack = roots;
    while let Some(uid) = stack.pop() {
        if found.contains(&uid) {
            continue;
        }
        if let Some(unit) = units.get(&uid) {
            found.insert(uid);
            stack.extend(strings(unit, "child_ids"));
        }
    }
    found
}

fn chapter_times(
    chapter: &Value,
    sections: &HashMap<String, Value>,
    snippets: &HashMap<String, Value>,
) -> String {
    let mut timed: Vec<(f64, f64)> = Vec::new();
    for section_id in strings(chapter, "section_ids") {
        if let Some(section) = sections.get(&section_id) {
            for snippet_id in strings(section, "snippet_ids") {
                let Some(snippet) = snippets.get(&snippet_id) else {
                    continue;
                };
                let Some(start) = snippet.get("start").and_then(Value::as_f64) else {
                    continue;
                };
                let end = snippet.get("end").and_then(Value::as_f64).unwrap_or(start);
                // Python's `s.end or s.start` treats a zero end as absent.
                let end = if end == 0.0 { start } else { end };
                timed.push((start, end));
            }
        }
    }
    if timed.is_empty() {
        return String::new();
    }
    let start = timed.iter().map(|(start, _)| *start).fold(f64::INFINITY, f64::min);
    let end = timed
        .iter()
        .map(|(_, end)| *end)
        .fold(f64::NEG_INFINITY, f64::max);
    format!("{} – {}", clock(start), clock(end))
}

fn slide(
    kind: &str,
    title: &str,
    content: &str,
    eyebrow: &str,
    heading: Option<String>,
    notes: &str,
    footer: &str,
    marks: &str,
    choices: Vec<deck::Choice>,
    at: &str,
    hidden: bool,
) -> deck::Slide {
    deck::Slide {
        kind: kind.to_string(),
        title: title.to_string(),
        eyebrow: eyebrow.to_string(),
        marks: marks.to_string(),
        content: content.to_string(),
        heading: heading.unwrap_or_else(|| deck::Slide::heading(title)),
        notes: notes.to_string(),
        footer: footer.to_string(),
        choices: Some(choices),
        at: at.to_string(),
        hidden,
        untitled: false,
        layout: None,
        variant: None,
    }
}

fn choice(layout: &str, variants: &[u8], content: String) -> deck::Choice {
    deck::Choice {
        layout: layout.to_string(),
        variants: variants.to_vec(),
        content,
    }
}

fn columns_of(slide: &Value, at: Option<&str>) -> Vec<deck::Column> {
    array(slide, "columns")
        .iter()
        .enumerate()
        .map(|(index, column)| deck::Column {
            heading: match at {
                Some(at) => deck::Text::editable(
                    column
                        .get("heading")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    format!("{at}.columns.{index}.heading"),
                    120,
                ),
                None => deck::Text::plain(
                    column
                        .get("heading")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
            },
            points: strings(column, "points")
                .into_iter()
                .enumerate()
                .map(|(point, value)| match at {
                    Some(at) => deck::Text::editable(
                        value,
                        format!("{at}.columns.{index}.points.{point}"),
                        260,
                    ),
                    None => deck::Text::plain(value),
                })
                .collect(),
        })
        .collect()
}

fn entries_of(slide: &Value, at: Option<&str>) -> Vec<deck::Entry> {
    array(slide, "entries")
        .iter()
        .enumerate()
        .map(|(index, entry)| deck::Entry {
            label: match at {
                Some(at) => deck::Text::editable(
                    entry
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    format!("{at}.entries.{index}.label"),
                    40,
                ),
                None => deck::Text::plain(
                    entry
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
            },
            text: match at {
                Some(at) => deck::Text::editable(
                    entry
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    format!("{at}.entries.{index}.text"),
                    260,
                ),
                None => deck::Text::plain(
                    entry
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
            },
        })
        .collect()
}

/// Strip `@page { ... }` as Python's `re.sub(r"@page\s*\{[^}]*\}", "")` does.
fn strip_page_rules(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(index) = rest.find("@page") {
        out.push_str(&rest[..index]);
        let after = &rest[index + 5..];
        let mut removed = false;
        if let Some(brace) = after.find('{') {
            if after[..brace].chars().all(char::is_whitespace) {
                if let Some(end) = after[brace..].find('}') {
                    rest = &after[brace + end + 1..];
                    removed = true;
                }
            }
        }
        if !removed {
            out.push_str(&rest[index..index + 5]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// A slide-design library file, applied to the fixed 1280x720 canvas only.
fn library_css(css: &str) -> String {
    format!("@media (min-width:761px){{\n{}\n}}", strip_page_rules(css))
}

fn lecture_css(layouts: &HashSet<String>, figures: bool) -> String {
    let mut css = LECTURE_CSS.to_string();
    if !layouts.is_empty() {
        css.push('\n');
        css.push_str(&library_css(SLIDE_LAYOUTS_CSS));
        if layouts
            .iter()
            .any(|layout| DATA_LAYOUTS.contains(&layout.as_str()))
        {
            css.push('\n');
            css.push_str(&library_css(SLIDE_DATA_CSS));
        }
        css.push('\n');
        css.push_str(LECTURE_LAYOUTS_CSS);
    }
    if figures {
        css.push('\n');
        css.push_str(FIGURES_CSS);
    }
    css
}

/// The name of a slide in the records: "P.S" for a slide of a part, else its kind, counted from the second on. A screen
/// slide has none: its frame stands where the talk showed it.
fn frame_names(slides: &[deck::Slide]) -> Vec<String> {
    let mut seen: std::collections::HashMap<&str, usize> = Default::default();
    slides
        .iter()
        .map(|slide| {
            if slide.kind == "screen" {
                return String::new();
            }
            if !slide.at.is_empty() {
                return if slide.at.contains('.') { slide.at.clone() } else { format!("part-{}", slide.at) };
            }
            let count = seen.entry(slide.kind.as_str()).or_default();
            *count += 1;
            if *count == 1 { slide.kind.clone() } else { format!("{}-{count}", slide.kind) }
        })
        .collect()
}

/// The layout and variant a slide is drawn in, as an offset names it; empty for a figure.
fn drawn_name(slide: &deck::Slide) -> String {
    match (&slide.layout, slide.variant) {
        (Some(layout), Some(variant)) => format!("{layout}-{variant}"),
        _ => String::new(),
    }
}

/// The class and the style that move a slide's parts off their layout places. Nothing for a slide nobody moved, and
/// nothing when the slide is no longer drawn in the layout the parts were moved on.
fn moved_marks(offsets: Option<&Value>, drawn: &str) -> (String, String) {
    let (mut class, mut style) = (String::new(), Vec::new());
    if let Some(offsets) = offsets.filter(|offsets| offsets.get("on").and_then(Value::as_str) == Some(drawn)) {
        for part in crate::models::MOVED_PARTS {
            let by = |axis: usize| offsets.get(part).and_then(|by| by.get(axis)).and_then(Value::as_i64);
            if let (Some(x), Some(y)) = (by(0), by(1)) {
                class.push_str(&format!(" moved-{part}"));
                style.push(format!("--{part}-x:{x}px;--{part}-y:{y}px"));
            }
        }
    }
    if style.is_empty() { Default::default() } else { (class, format!(r#" style="{}""#, style.join(";"))) }
}

pub(crate) fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let bytes = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        out.push(TABLE[(bytes[0] >> 2) as usize] as char);
        out.push(TABLE[(((bytes[0] & 3) << 4) | (bytes[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((bytes[1] & 15) << 2) | (bytes[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(bytes[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn type_stacks(theme: &str) -> (String, String) {
    let details: Value = serde_json::from_str(LOOK_DETAILS).unwrap_or(Value::Null);
    let designed = details
        .get("looks")
        .and_then(Value::as_array)
        .and_then(|looks| {
            looks
                .iter()
                .find(|look| look.get("id").and_then(Value::as_str) == Some(theme))
        })
        .and_then(|look| look.get("designed"));
    (
        designed
            .and_then(|designed| designed.get("display"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        designed
            .and_then(|designed| designed.get("sans"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    )
}

fn font_faces(display: &str, sans: &str) -> String {
    let stacks = [display, sans];
    let families = [("Bricolage Grotesque", BRICOLAGE)];
    let mut out = String::new();
    for (family, bytes) in families {
        if stacks
            .iter()
            .any(|stack| stack.contains(&format!("\"{family}\"")))
        {
            out.push_str(&format!(
                "@font-face{{font-family:\"{family}\";src:url(data:font/woff2;base64,{}) format(\"woff2\");font-weight:200 800;font-style:normal;font-display:block}}",
                base64(bytes)
            ));
        }
    }
    out
}

pub fn render_lecture(
    source: &Value,
    knowledge: &Value,
    lecture: &Value,
    output: &Path,
    figures: Option<&Value>,
    theme: &str,
) -> Result<PathBuf, String> {
    let page = lecture_page(source, knowledge, lecture, figures, theme, false)?;
    write_page(output, &page)
}

/// One portable slide deck; editable decks mark the text a person may change.
pub fn lecture_page(
    source: &Value,
    knowledge: &Value,
    lecture: &Value,
    figures: Option<&Value>,
    theme: &str,
    editable: bool,
) -> Result<String, String> {
    draw_lecture(source, knowledge, lecture, figures, theme, editable, false)
}

/// The deck as a release copy: without the foot marks of added slides and without review notes (`release_copy`).
pub fn lecture_page_for_release(
    source: &Value,
    knowledge: &Value,
    lecture: &Value,
    figures: Option<&Value>,
    theme: &str,
) -> Result<String, String> {
    draw_lecture(source, knowledge, lecture, figures, theme, false, true)
}

fn draw_lecture(
    source: &Value,
    knowledge: &Value,
    lecture: &Value,
    figures: Option<&Value>,
    theme: &str,
    editable: bool,
    release: bool,
) -> Result<String, String> {
    models::validate_lecture(knowledge, lecture)?;
    let checked_figures = crate::figures::figure_plan_for_render(knowledge, source, figures)?;
    let figures = checked_figures.as_deref();
    // The review notes are known by the text the app stored, so they go before the notes are put in words.
    // The notes of a slide come from the ideas; the caveats of the conclusion, in the notes of the summary slide, stay.
    let released = release.then(|| crate::release_copy::without_idea_notes(knowledge));
    let knowledge = released.as_ref().unwrap_or(knowledge);
    // Review notes that name internal ids are drawn in words: the speaker notes, the summary slide and the limits
    // slide below all read the notes from here (`note_labels`).
    let in_words = crate::note_labels::labelled(source, knowledge);
    let knowledge = in_words.as_ref().unwrap_or(knowledge);
    let vi = knowledge.get("language").and_then(Value::as_str) == Some("vi");
    let video_id = source.get("video_id").and_then(Value::as_str);
    let units = map_by_id(knowledge, "units");
    let mut snippets = map_by_id(source, "snippets");
    if let Some(places) = crate::sections::Places::new(source, vi) {
        for (id, snippet) in &mut snippets {
            snippet[PLACE] = json!(places.of([id.as_str()]));
        }
    }
    let snippets = snippets;
    let sections = map_by_id(knowledge, "sections");
    let chapters = map_by_id(knowledge, "chapters");
    let source_title = source.get("title").and_then(Value::as_str).unwrap_or_default();
    // Decided at render time from the stored curve, so the label follows edits and re-renders.
    let replayed = crate::most_replayed::counted_parts(source);

    let mut slides: Vec<deck::Slide> = Vec::new();
    let mut added_any = false;
    let lecture_title = lecture
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let lecture_title_text = if editable {
        deck::Text::editable(lecture_title, "title", 160)
    } else {
        deck::Text::plain(lecture_title)
    };
    let objectives: Vec<deck::Text> = strings(lecture, "objectives")
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            if editable {
                deck::Text::editable(value, format!("objectives.{index}"), 240)
            } else {
                deck::Text::plain(value)
            }
        })
        .collect();
    let takeaways: Vec<deck::Text> = strings(lecture, "takeaways")
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            if editable {
                deck::Text::editable(value, format!("takeaways.{index}"), 260)
            } else {
                deck::Text::plain(value)
            }
        })
        .collect();
    let parts = array(lecture, "parts");
    // A deck with a front summary opens with its short version, as its first part. That part has no section slide and
    // no number: the parts the audience hears of are the chapters after it.
    let front = usize::from(models::has_summary(lecture));
    let main_question = knowledge
        .get("main_question")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let main_conclusion = knowledge
        .get("main_conclusion")
        .and_then(Value::as_str)
        .unwrap_or_default();

    // Cover: the source's own title, a short lead, and the deck's shape.
    let timed: Vec<Value> = array(source, "snippets")
        .into_iter()
        .filter(|snippet| snippet.get("start").and_then(Value::as_f64).is_some())
        .collect();
    let speakers: HashSet<String> = array(source, "snippets")
        .iter()
        .filter_map(|snippet| snippet.get("speaker").and_then(Value::as_str))
        .filter(|speaker| !speaker.is_empty())
        .map(str::to_string)
        .collect();
    let mut meta: Vec<(String, String)> = Vec::new();
    if !timed.is_empty() {
        let longest = timed
            .iter()
            .map(|snippet| {
                let start = snippet.get("start").and_then(Value::as_f64).unwrap_or(0.0);
                let end = snippet.get("end").and_then(Value::as_f64).unwrap_or(start);
                if end == 0.0 {
                    start
                } else {
                    end
                }
            })
            .fold(f64::NEG_INFINITY, f64::max);
        let minutes = crate::chapters::py_round(longest / 60.0).max(1);
        meta.push((
            if vi { "Thời lượng" } else { "Length" }.to_string(),
            if vi {
                format!("{minutes} phút")
            } else {
                format!("{minutes} min")
            },
        ));
    }
    if speakers.len() > 1 {
        meta.push((
            if vi { "Người nói" } else { "Speakers" }.to_string(),
            speakers.len().to_string(),
        ));
    }
    meta.push((
        if vi { "Số phần" } else { "Parts" }.to_string(),
        (parts.len() - front).to_string(),
    ));
    let card = crate::source_card::of(source, vi);
    let cover = match &card {
        None => format!(
            r#"<p class="lead" data-part="1">{}</p><dl class="meta" data-part="2">{}</dl>"#,
            escape(excerpt(source_title, 120)),
            meta.iter()
                .map(|(name, value)| format!(
                    "<div><dt>{}</dt><dd>{}</dd></div>",
                    escape(name),
                    escape(value)
                ))
                .collect::<String>()
        ),
        // The source card joins the cover's details: channel and date first, the video's exact
        // length in place of the transcript's rounded one, the link last. It is not editable.
        Some(card) => {
            let length = crate::source_card::length_label(vi);
            let rows = card.rows(vi);
            let (video, details) = rows.split_last().expect("a card always has its link");
            let exact = details.iter().find(|(label, _)| *label == length);
            let mut items: Vec<(String, String)> = details
                .iter()
                .filter(|(label, _)| *label != length)
                .chain(exact)
                .map(|(label, value)| (label.to_string(), value.clone()))
                .collect();
            for (name, value) in &meta {
                if !(exact.is_some() && name == length) {
                    items.push((escape(name), escape(value)));
                }
            }
            items.push((video.0.to_string(), video.1.clone()));
            format!(
                r#"<p class="lead" data-part="1">{}</p><dl class="meta source-card" data-part="2">{}</dl>"#,
                escape(excerpt(source_title, 120)),
                items
                    .iter()
                    .map(|(name, value)| format!("<div><dt>{name}</dt><dd>{value}</dd></div>"))
                    .collect::<String>()
            )
        }
    };
    let mut title_variants = vec![1, 2, 3, 4];
    if lecture_title.chars().count() as f64 > 48.0 * deck::ROOM {
        title_variants = vec![1, 2, 4];
    }
    slides.push(slide(
        "title",
        lecture_title,
        "",
        if vi { "BÀI GIẢNG" } else { "LECTURE" },
        Some(format!(
            r#"<h1 data-part="0">{}</h1>"#,
            deck::slide_text(&lecture_title_text)
        )),
        "",
        "",
        "",
        vec![choice("title", &title_variants, cover)],
        "",
        false,
    ));
    // A deck that opens with its short version goes from the title to the question at once.
    if front == 0 {
        let mut objective_choices = deck::point_choices(&deck::Text::default(), &objectives, vi);
        objective_choices.retain(|choice| choice.layout != "accent");
        slides.push(slide(
            "objectives",
            if vi {
                "Sau bài này, bạn có thể"
            } else {
                "After this lecture you can"
            },
            "",
            if vi {
                "MỤC TIÊU BÀI HỌC"
            } else {
                "LEARNING OBJECTIVES"
            },
            None,
            "",
            "",
            "",
            objective_choices,
            "",
            false,
        ));
    }
    let question = format!(
        r#"<figure class="quote" data-part="1"><blockquote><p>{}</p></blockquote></figure>"#,
        escape(main_question)
    );
    let mut question_slide = slide(
        "question",
        main_question,
        "",
        if vi {
            "CÂU HỎI TRUNG TÂM"
        } else {
            "THE CENTRAL QUESTION"
        },
        // Before a front summary the question stands alone: the next slide answers it.
        Some(if front == 1 {
            String::new()
        } else {
            format!(
                r#"<h2 data-part="0">{}</h2>"#,
                if vi {
                    "Bài giảng trả lời"
                } else {
                    "This talk answers"
                }
            )
        }),
        "",
        "",
        "",
        vec![choice("quote", &[2, 4], question)],
        "",
        false,
    );
    question_slide.untitled = front == 1;
    slides.push(question_slide);

    // Part titles are the chapter titles of the knowledge model; edit mode changes them there.
    let mut part_titles: HashMap<String, deck::Text> = HashMap::new();
    for (index, chapter) in array(knowledge, "chapters").iter().enumerate() {
        if let Some(id) = chapter.get("id").and_then(Value::as_str) {
            let title = chapter
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default();
            part_titles.insert(
                id.to_string(),
                if editable {
                    deck::Text::editable(title, format!("chapters.{index}.title"), 250)
                } else {
                    deck::Text::plain(title)
                },
            );
        }
    }
    let title_texts: Vec<deck::Text> = parts
        .iter()
        .skip(front)
        .map(|part| {
            let chapter_id = part.get("chapter_id").and_then(Value::as_str).unwrap_or_default();
            part_titles
                .get(chapter_id)
                .cloned()
                .unwrap_or_else(|| deck::Text::plain(main_question))
        })
        .collect();
    let titles: Vec<String> = title_texts
        .iter()
        .map(|title| title.value.clone())
        .collect();
    let starts: Vec<String> = parts
        .iter()
        .skip(front)
        .map(|part| {
            let chapter_id = part.get("chapter_id").and_then(Value::as_str).unwrap_or_default();
            chapters
                .get(chapter_id)
                .map(|chapter| chapter_start(chapter, &sections, &snippets))
                .unwrap_or_default()
        })
        .collect();

    // The screen slides of the additions (task F5) follow the slide of their idea; a deck whose piece has none of
    // them draws exactly as before.
    let mut screen_after: HashMap<(usize, usize), Vec<deck::Slide>> = HashMap::new();
    for planned in crate::screen_slides::plan(source, knowledge, lecture, release) {
        screen_after.entry(planned.after).or_default().push(planned.slide);
    }
    // A figure follows the part whose chapter holds most of the ideas it cites;
    // the rest come before the summary. None goes into the short version at the front.
    let mut placed: HashMap<Option<usize>, Vec<deck::Slide>> = HashMap::new();
    if let Some(plan) = figures {
        let overview_ids = strings(knowledge, "overview_ids");
        let part_ideas: Vec<HashSet<String>> = parts
            .iter()
            .skip(front)
            .map(|part| {
                chapter_ideas(
                    part.get("chapter_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    &chapters,
                    &sections,
                    &units,
                    &overview_ids,
                )
            })
            .collect();
        for (index, figure) in array(plan, "figures").iter().enumerate() {
            let number = index + 1;
            let cited_ideas = models::figure_unit_ids(figure);
            let mut best: Option<(usize, usize)> = None;
            for (part_index, ideas) in part_ideas.iter().enumerate() {
                let overlap = cited_ideas.intersection(ideas).count();
                if best.is_none_or(|(best_overlap, best_index)| {
                    overlap > best_overlap
                        || (overlap == best_overlap && part_index < best_index)
                }) {
                    best = Some((overlap, part_index));
                }
            }
            let key = best
                .filter(|(overlap, _)| *overlap > 0)
                .map(|(_, part_index)| part_index);
            let eyebrow = match key {
                Some(part_index) => escape(&titles[part_index]),
                None => if vi { "HÌNH" } else { "FIGURE" }.to_string(),
            };
            let ids = crate::figures::figure_ideas(figure);
            let mut lines = vec![text(figure, "reader_question"), text(figure, "caption")];
            if let Some(process) = figure.get("process").filter(|value| !value.is_null()) {
                for phase in array(process, "phases") {
                    let note = text(&phase, "note");
                    if !note.is_empty() {
                        lines.push(format!("{}: {note}", text(&phase, "label")));
                    }
                }
            }
            let note_text = lines.join("\n");
            for figure_slide in crate::figures::figure_slides(knowledge, figure, number) {
                let title = figure_slide
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let note_ids = &ids[..ids.len().min(6)];
                let chart_note = text(&figure_slide, "note");
                let notes_text = if chart_note.is_empty() {
                    note_text.clone()
                } else {
                    format!("{note_text}\n{chart_note}")
                };
                let mut notes = notes_for(&notes_text, note_ids, &units, &snippets, video_id, vi, None);
                notes.push_str(figure_slide["notes_table"].as_str().unwrap_or_default());
                placed.entry(key).or_default().push(deck::Slide {
                    kind: "figure".to_string(),
                    title: title.clone(),
                    eyebrow: eyebrow.clone(),
                    marks: badges(&statuses_of(&ids, &units), vi),
                    content: figure_slide
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    heading: deck::Slide::heading(&title),
                    notes,
                    footer: format!(
                        "{}{}",
                        replayed_label(&ids, &units, &snippets, &replayed, vi),
                        source_times(&ids, &units, &snippets, video_id)
                    ),
                    choices: None,
                    at: String::new(),
                    hidden: false,
                    untitled: false,
                    layout: None,
                    variant: None,
                });
            }
        }
    }

    // The slides of the short version, then the agenda of the chapters, which is where a short talk may stop.
    let mut agenda_slide = None;
    if titles.len() > 1 || front == 1 {
        let mut agenda = deck::point_choices(&deck::Text::default(), &title_texts, vi);
        agenda.retain(|choice| choice.layout == "bullets" || choice.layout == "big-bullets");
        if (4..=8).contains(&titles.len()) && deck::fits(&title_texts, 60.0) {
            agenda.push(choice("small-icons", &[1, 2, 3, 4], deck::small_icons(&title_texts)));
        }
        if (3..=5).contains(&titles.len())
            && starts.iter().all(|start| !start.is_empty())
            && deck::fits(&title_texts, 32.0)
        {
            let rows: Vec<(deck::Text, Option<deck::Text>, Option<deck::Text>)> = starts
                .iter()
                .zip(title_texts.iter())
                .map(|(when, title)| (deck::Text::plain(when.clone()), Some(title.clone()), None))
                .collect();
            agenda.push(choice("timeline-v", &[1, 2, 3], deck::timeline(&rows)));
        }
        let stop = format!(
            "<p>{}</p>",
            if vi {
                "Nếu chỉ có ít phút, bạn có thể dừng ở đây. Các slide sau đi từng phần, theo thứ tự trong nguồn."
            } else {
                "With only a few minutes, you can stop here. The slides after this go part by part, in the order of the source."
            }
        );
        agenda_slide = Some(slide(
            "agenda",
            match (front == 1, vi) {
                (true, true) => "Phần chi tiết",
                (true, false) => "The details",
                (false, true) => "Nội dung",
                (false, false) => "Agenda",
            },
            "",
            if vi { "LỘ TRÌNH" } else { "ROADMAP" },
            None,
            if front == 1 { &stop } else { "" },
            "",
            "",
            agenda,
            "",
            false,
        ));
    }
    if front == 0 {
        slides.extend(agenda_slide.take());
    }

    let indexed = (3..=6).contains(&titles.len()) && deck::fits(&title_texts, 28.0);
    let summary_title = deck::Text::plain(if vi { "TÓM TẮT" } else { "SUMMARY" });
    for (index, part) in parts.iter().enumerate() {
        // `index` is the part's place in the plan, which edits name; `number` is the one the audience sees.
        let summary = index < front;
        let title_text = if summary { &summary_title } else { &title_texts[index - front] };
        let title = &title_text.value;
        let number = index + 1 - front;
        if titles.len() > 1 && !summary {
            let span = part
                .get("chapter_id")
                .and_then(Value::as_str)
                .and_then(|chapter_id| chapters.get(chapter_id))
                .map(|chapter| chapter_times(chapter, &sections, &snippets))
                .unwrap_or_default();
            let mut section = format!(
                r#"<p class="part-num" data-part="1">{number:02}</p>"#
            );
            if !span.is_empty() {
                section.push_str(&format!(r#"<p class="lead" data-part="2">{}</p>"#, escape(&span)));
            }
            if indexed {
                section.push_str(r#"<ol class="parts" data-part="3">"#);
                for (place, name) in titles.iter().enumerate() {
                    let current = if place + 1 == number {
                        r#" aria-current="true""#
                    } else {
                        ""
                    };
                    section.push_str(&format!("<li{current}>{}</li>", escape(name)));
                }
                section.push_str("</ol>");
            }
            let mut variants = vec![1, 2, 3, 4];
            if !indexed {
                variants = vec![1, 2, 3];
            }
            slides.push(slide(
                "divider",
                title,
                "",
                &if vi {
                    format!("PHẦN {number}")
                } else {
                    format!("PART {number}")
                },
                Some(deck::Slide::heading_text(title_text)),
                "",
                "",
                "",
                vec![choice("section", &variants, section)],
                &index.to_string(),
                false,
            ));
        }
        for (position, part_slide) in array(part, "slides").iter().enumerate() {
            let mut layout = part_slide
                .get("layout")
                .and_then(Value::as_str)
                .unwrap_or("points")
                .to_string();
            // A picture slide with no usable picture (the file is gone or fails its check) is a points slide.
            let picture = if layout == crate::models::PICTURE_LAYOUT {
                part_slide
                    .get("picture")
                    .and_then(Value::as_str)
                    .and_then(|id| picture_slides::uri(source, id))
            } else {
                None
            };
            if layout == crate::models::PICTURE_LAYOUT && picture.is_none() {
                layout = "points".to_string();
            }
            let at = format!("parts.{index}.slides.{position}");
            let slide_title = part_slide
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let slide_title = if editable {
                deck::Text::editable(slide_title, format!("{at}.title"), 140)
            } else {
                deck::Text::plain(slide_title)
            };
            let slide_points: Vec<deck::Text> = strings(part_slide, "points")
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    if editable {
                        deck::Text::editable(value, format!("{at}.points.{index}"), 260)
                    } else {
                        deck::Text::plain(value)
                    }
                })
                .collect();
            let slide_columns = columns_of(part_slide, editable.then_some(at.as_str()));
            let slide_entries = entries_of(part_slide, editable.then_some(at.as_str()));
            let unit_ids = strings(part_slide, "unit_ids");
            let choices = match layout.as_str() {
                "points" => deck::point_choices(&slide_title, &slide_points, vi),
                "steps" => deck::step_choices(&slide_points, vi),
                "timeline" => deck::timeline_choices(&slide_entries, vi),
                "compare" | "columns" => {
                    deck::column_choices(&layout, &slide_columns)
                }
                "table" => deck::table_choices(&slide_columns),
                "pyramid" | "funnel" => deck::level_choices(&layout, &slide_entries),
                "stats" => deck::stat_choices(&slide_entries, summary),
                "picture" => vec![choice(
                    "picture",
                    &[1, 2],
                    picture_slides::markup(&slide_points, picture.unwrap_or_default(), vi),
                )],
                _ => {
                    // quote: the original passage, its speaker and time, then why it matters
                    let evidence = cited(&unit_ids, &units);
                    let evidence = evidence[..evidence.len().min(3)]
                        .iter()
                        .min_by_key(|item| {
                            item.get("quote")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .chars()
                                .count()
                        })
                        .cloned()
                        .unwrap_or(Value::Null);
                    let who = attribution(&evidence, &snippets, video_id);
                    let passage = format!(
                        r#"<figure class="quote" data-part="1"><blockquote><p>{}</p></blockquote><figcaption><span class="who">{}</span><span class="role">{}</span></figcaption></figure>{}"#,
                        escape(excerpt(
                            evidence.get("quote").and_then(Value::as_str).unwrap_or_default(),
                            200
                        )),
                        if who.is_empty() { escape(source_title) } else { who },
                        escape(excerpt(source_title, 50)),
                        deck::items(&slide_points, "quote-points", "ul", false)
                    );
                    vec![choice("quote", &[1, 2, 3, 4], passage)]
                }
            };
            let notes_field = format!("{at}.notes");
            let notes_edit = editable.then_some((notes_field.as_str(), 1600usize));
            // A slide whose title was removed shows without its heading, and its body takes the room; the
            // title still names it in the outline and to screen readers. Edit mode keeps the heading, marked,
            // so the title can be brought back.
            let title_hidden = part_slide
                .get("title_hidden")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let heading = if !title_hidden {
                deck::Slide::heading_text(&slide_title)
            } else if editable {
                format!(
                    r#"<h2 data-part="0" class="title-hidden">{}</h2>"#,
                    deck::slide_text(&slide_title)
                )
            } else {
                String::new()
            };
            // A slide the presenter added teaches their content, not the source: its foot line says so.
            // The label leads the times, so a narrow foot line shortens the times, not the label.
            let mut footer = format!(
                "{}{}",
                replayed_label(&unit_ids, &units, &snippets, &replayed, vi),
                source_times(&unit_ids, &units, &snippets, video_id)
            );
            let hidden = part_slide.get("hidden").and_then(Value::as_bool).unwrap_or(false);
            if part_slide.get("added").and_then(Value::as_bool) == Some(true) {
                // The sentence on the limits slide speaks of slides that are shown. A release copy keeps it (H1).
                added_any |= !hidden;
                if !release {
                    footer.push_str(&format!(
                        r#"<span class="added-mark">{}</span>"#,
                        if vi { "Người trình bày bổ sung" } else { "Added by the presenter" }
                    ));
                }
            }
            let mut content_slide = slide(
                &layout,
                &slide_title,
                "",
                &escape(title),
                Some(heading),
                &notes_for(
                    part_slide
                        .get("notes")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    &unit_ids,
                    &units,
                    &snippets,
                    video_id,
                    vi,
                    notes_edit,
                ),
                &footer,
                &badges(&statuses_of(&unit_ids, &units), vi),
                choices,
                &format!("{index}.{position}"),
                hidden,
            );
            content_slide.untitled = title_hidden && !editable;
            slides.push(content_slide);
            if let Some(screen_slides) = screen_after.remove(&(index, position)) {
                slides.extend(screen_slides);
            }
        }
        if summary {
            slides.extend(agenda_slide.take());
        } else if let Some(figure_slides) = placed.remove(&Some(number - 1)) {
            slides.extend(figure_slides);
        }
    }
    if let Some(figure_slides) = placed.remove(&None) {
        slides.extend(figure_slides);
    }

    let conclusion = format!(
        r#"<p class="lede conclusion" data-part="1">{}</p>"#,
        escape(main_conclusion)
    );
    // The caveats of the conclusion are long review text: they are read in the presenter notes, and the slide says
    // in one line that they are there (change slide-face-notes). The words that point at the notes are marked, so
    // print, PDF and pictures, which have no notes, leave them out.
    let caveat_values = strings(knowledge, "main_conclusion_caveats");
    let flag = if caveat_values.is_empty() {
        String::new()
    } else {
        let (says, look) = if vi {
            (if front == 1 { "Kết luận của bài có điểm cần lưu ý" } else { "Kết luận này có điểm cần lưu ý" }, ", xem ghi chú người trình bày")
        } else {
            (if front == 1 { "The conclusion has caveats" } else { "This conclusion has caveats" }, "; see the presenter notes")
        };
        format!(r#"<p class="recap-flag">{says}<span class="to-notes">{look}</span>.</p>"#)
    };
    // The line stands with the conclusion it speaks of, as one block, also where a layout sets the blocks in columns.
    let lead = if flag.is_empty() {
        conclusion
    } else {
        format!(r#"<div class="recap-lead">{conclusion}{flag}</div>"#)
    };
    // A summary over its size budget becomes two slides (change slide-overflow): A keeps the conclusion, its status
    // and the line about its caveats; B the takeaways. Both are fixed frames drawn from the same saved fields as one
    // slide was.
    // After a front summary the audience has heard the conclusion, so the last slide holds only what to remember.
    let split = front == 0 && deck::recap_splits(main_conclusion, &takeaways, !caveat_values.is_empty());
    let short_takeaways = (2..=4).contains(&takeaways.len()) && deck::fits(&takeaways, 56.0);
    let mut recap = Vec::new();
    let mut more = Vec::new();
    if front == 1 {
        recap.push(if short_takeaways {
            choice("big-bullets", &[1, 3], format!("{}{flag}", deck::items(&takeaways, "big-list", "ol", false)))
        } else {
            choice("bullets", &[1], format!("{}{flag}", deck::items(&takeaways, "bullets", "ul", false)))
        });
    } else if split {
        recap.push(choice("bullets", &[1], lead.clone()));
        more.push(choice(
            "bullets",
            &[1, 3],
            deck::items(&takeaways, "bullets", "ul", false),
        ));
        if short_takeaways {
            more.push(choice(
                "big-bullets",
                &[1, 2, 3, 4],
                deck::items(&takeaways, "big-list", "ol", false),
            ));
        }
    } else {
        let summary_length = main_conclusion.chars().count()
            + takeaways.iter().map(|value| value.chars().count()).sum::<usize>();
        recap.push(choice(
            "bullets",
            if summary_length <= 600 { &[3] } else { &[1] },
            format!("{lead}{}", deck::items(&takeaways, "bullets", "ul", false)),
        ));
        if short_takeaways {
            recap.push(choice(
                "big-bullets",
                &[1, 2, 3, 4],
                format!("{lead}{}", deck::items(&takeaways, "big-list", "ol", false)),
            ));
        }
    }
    let conclusion_evidence = array(knowledge, "main_conclusion_evidence");
    let mut recap_notes = if front == 1 {
        format!(
            r#"<p class="notes-label">{}</p><p>{}</p>"#,
            if vi { "Kết luận" } else { "Conclusion" },
            escape(main_conclusion)
        )
    } else {
        String::new()
    };
    recap_notes.push_str(&notes_list(if vi { "Lưu ý" } else { "Caveats" }, "caveats", &caveat_values));
    if !conclusion_evidence.is_empty() {
        recap_notes.push_str(&format!(
            r#"<p class="notes-label">{}</p>{}"#,
            if vi { "Trích nguồn" } else { "From the source" },
            quotes(
                &conclusion_evidence[..conclusion_evidence.len().min(3)],
                &snippets,
                video_id
            )
        ));
    }
    let conclusion_status = knowledge
        .get("main_conclusion_status")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut conclusion_statuses = HashSet::new();
    conclusion_statuses.insert(conclusion_status.to_string());
    slides.push(slide(
        "recap",
        if vi {
            "Điều cần nhớ"
        } else {
            "What to remember"
        },
        "",
        match (front == 1, vi) {
            (true, true) => "KẾT THÚC",
            (true, false) => "TO CLOSE",
            (false, true) => "TÓM TẮT",
            (false, false) => "SUMMARY",
        },
        None,
        &recap_notes,
        "",
        &badges(&conclusion_statuses, vi),
        recap,
        "",
        false,
    ));
    if split {
        slides.push(slide(
            "recap",
            if vi {
                "Điều cần nhớ (tiếp)"
            } else {
                "What to remember (continued)"
            },
            "",
            if vi { "TÓM TẮT" } else { "SUMMARY" },
            None,
            "",
            "",
            "",
            more,
            "",
            false,
        ));
    }

    // The limitations are read in the presenter notes, all of them. The slide says only that there are some: a real
    // run holds more than a hundred, and their number would alarm the room and help nobody.
    let limitations = strings(knowledge, "limitations");
    let mut limits = if limitations.is_empty() {
        format!(
            "<p>{}</p>",
            if vi {
                "Không có giới hạn nào được ghi nhận cho nguồn này."
            } else {
                "No limitations were recorded for this source."
            }
        )
    } else {
        let (says, look) = if vi {
            ("Nội dung này có điểm cần lưu ý khi dùng lại", ", xem ghi chú người trình bày")
        } else {
            ("This content has points to keep in mind when reused", "; see the presenter notes")
        };
        format!(r#"<p class="limits-line" data-part="1">{says}<span class="to-notes">{look}</span>.</p>"#)
    };
    let limits_notes = notes_list(if vi { "Giới hạn" } else { "Limitations" }, "limitations", &limitations);
    let link = match video_id {
        Some(video) => format!(
            r#"<a href="https://www.youtube.com/watch?v={video}" target="_blank" rel="noopener noreferrer">{}</a>"#,
            escape(source_title)
        ),
        None => escape(source_title),
    };
    limits.push_str(&format!(
        r#"<p class="source-line">{}: {link}</p><p class="source-line">{}</p>"#,
        if vi { "Nguồn" } else { "Source" },
        if vi {
            "Slide được viết từ mô hình kiến thức đã đối chiếu với trích dẫn gốc. Phần giải thích của AI vẫn có thể sai."
        } else {
            "Slides teach a knowledge model checked against original quotations. AI explanations can still be wrong."
        }
    ));
    if added_any {
        limits.push_str(&format!(
            r#"<p class="source-line">{}</p>"#,
            if release {
                crate::release_copy::added_sentence(vi)
            } else if vi {
                "Slide ghi “Người trình bày bổ sung” được viết từ nội dung của người trình bày, không đối chiếu với nguồn."
            } else {
                "Slides marked as added were written from the presenter's own content, which was not checked against the source."
            }
        ));
    }
    slides.push(slide(
        "limits",
        if vi {
            "Giới hạn và nguồn"
        } else {
            "Limits and source"
        },
        "",
        if vi {
            "TRƯỚC KHI DÙNG LẠI"
        } else {
            "BEFORE YOU REUSE THIS"
        },
        None,
        &limits_notes,
        "",
        "",
        vec![choice("small-icons", &[3], limits)],
        "",
        false,
    ));

    // The deck title sets where each rotation starts, so re-rendering is stable.
    let layout_seed = lecture
        .get("layout_seed")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or(lecture_title);
    let digest = Sha256::digest(layout_seed.as_bytes());
    let seed = u32::from_str_radix(
        &digest
            .iter()
            .take(4)
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
        16,
    )
    .unwrap_or(0);
    // The parts a person moved, by slide. Such a slide keeps the layout they were moved on.
    let mut names = frame_names(&slides);
    let mut offsets: Vec<Option<&Value>> = names
        .iter()
        .map(|name| match name.split_once('.') {
            Some((part, place)) => {
                let index = |text: &str| text.parse::<usize>().ok();
                lecture.get("parts")?.get(index(part)?)?.get("slides")?.get(index(place)?)?.get("offsets")
            }
            None => lecture.get("offsets")?.get(name),
        })
        .collect();
    let pinned = offsets
        .iter()
        .enumerate()
        .filter_map(|(index, offsets)| {
            let (layout, variant) = offsets.as_ref()?.get("on")?.as_str()?.rsplit_once('-')?;
            Some((index, (layout.to_string(), variant.parse().ok()?)))
        })
        .collect();
    deck::arrange_pinned(&mut slides, seed, &pinned);
    if !editable {
        let mut shown = slides.iter().map(|slide| !slide.hidden).collect::<Vec<_>>().into_iter();
        offsets.retain(|_| shown.next().unwrap_or(true));
        slides.retain(|slide| !slide.hidden);
        names.clear();
    }
    let mut any_moved = false;
    // The number of the last slide of the short version, for the app: Export can take the slides up to it.
    let short = if front == 1 { slides.iter().rposition(|slide| slide.at.starts_with("0.")).map_or(0, |last| last + 1) } else { 0 };
    let short = if short > 0 { format!(r#" data-summary="{short}""#) } else { String::new() };

    let total = slides.len();
    let no_notes = format!(
        r#"<p class="muted">{}</p>"#,
        if vi {
            "Slide này không có ghi chú."
        } else {
            "No presenter notes for this slide."
        }
    );
    let mut frames = String::new();
    let mut outline = String::new();
    let mut layouts: HashSet<String> = HashSet::new();
    for (index, slide) in slides.iter().enumerate() {
        let index = index + 1;
        if let Some(layout) = &slide.layout {
            layouts.insert(layout.clone());
        }
        let mut layout = match (&slide.layout, slide.variant) {
            (Some(layout), Some(variant)) => format!(" layout-{layout} variant-{variant}"),
            _ => String::new(),
        };
        if slide.untitled {
            layout.push_str(" untitled");
        }
        let (moved, style) = moved_marks(offsets[index - 1], &drawn_name(slide));
        layout.push_str(&moved);
        any_moved |= !moved.is_empty();
        let mut content = slide.content.clone();
        if STILL.contains(&slide.kind.as_str()) {
            content = content.replace(" data-build", "");
        }
        let head = format!(
            r#"<header class="slide-head"><p class="eyebrow">{}</p>{}<span class="count">{index:02} / {total:02}</span></header>"#,
            slide.eyebrow, slide.marks
        );
        let place = if slide.at.is_empty() {
            match names.get(index - 1).filter(|name| !name.is_empty()) {
                Some(name) => format!(r#" data-frame="{name}""#),
                None => String::new(),
            }
        } else {
            let kind = if slide.at.contains('.') { "slide" } else { "divider" };
            format!(r#" data-{kind}="{}""#, slide.at)
        };
        let hidden = if slide.hidden {
            r#" data-hidden="true""#
        } else {
            ""
        };
        frames.push_str(&format!(
            r#"<article class="slide-frame" id="slide-{index}"{place}{hidden} role="group" aria-roledescription="slide" aria-label="{index} / {total}: {}"><div class="slide-box"><section class="slide kind-{}{layout}"{style}>{head}{}<div class="slide-content">{content}</div><footer class="slide-foot"><span class="sources">{}</span><span class="deck-name">{}</span></footer></section></div><aside class="notes" aria-label="{}">{}</aside></article>"#,
            escape(&slide.title),
            slide.kind,
            slide.heading,
            slide.footer,
            escape(lecture_title),
            if vi { "Ghi chú người trình bày" } else { "Presenter notes" },
            if slide.notes.is_empty() { no_notes.clone() } else { slide.notes.clone() }
        ));
        outline.push_str(&format!(
            r#"<li><button type="button" data-go="{index}">{}</button></li>"#,
            escape(&slide.title)
        ));
    }

    let theme = if SLIDE_THEMES.contains(&theme) {
        theme
    } else {
        "forest"
    };
    let (display, sans) = type_stacks(theme);
    let has_figures = figures.is_some_and(|plan| !array(plan, "figures").is_empty());
    let mut css = format!(
        "{}{}\n{}",
        font_faces(&display, &sans),
        SLIDE_LOOKS_CSS,
        lecture_css(&layouts, has_figures)
    );
    if card.is_some() || slides.iter().any(|slide| slide.footer.contains(r#"<span class="replayed""#)) {
        css.push('\n');
        css.push_str(LECTURE_SOURCE_CSS);
    }
    if slides.iter().any(|slide| slide.kind == "screen") {
        css.push('\n');
        css.push_str(SCREEN_SLIDE_CSS);
    }
    if slides.iter().any(|slide| slide.kind == crate::models::PICTURE_LAYOUT) {
        css.push('\n');
        css.push_str(PICTURE_SLIDE_CSS);
    }
    if any_moved || editable {
        css.push('\n');
        css.push_str(LECTURE_MOVE_CSS);
    }
    let mut scripts = format!("<script>{LECTURE_JS}</script>");
    if has_figures {
        scripts.push_str(&format!("<script>{FIGURES_JS}</script>"));
    }
    if has_chart(figures) {
        append_chart_assets(&mut css, &mut scripts);
    }
    css.push_str(WORDMARK_LINE);
    if editable {
        css.push('\n');
        css.push_str(LECTURE_EDIT_CSS);
        css.push('\n');
        css.push_str(LECTURE_BLOCKS_CSS);
        css.push('\n');
        css.push_str(ASK_CSS);
        scripts.push_str(&format!("<script>{LECTURE_EDIT_JS}</script><script>{ASK_JS}</script><script>{LECTURE_BLOCKS_JS}</script>"));
    }
    let page = format!(
        r##"<!doctype html>
<html lang="{language}" data-look="{theme}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="dark light"><meta name="referrer" content="no-referrer"><script>{theme_script}</script>
<script>document.documentElement.classList.add('js-deck')</script>
<title>{title} · Distill</title><style>{css}</style><noscript><style>.deck-bar button{{display:none}}</style></noscript></head>
<body><header class="deck-bar"><span class="wordmark"><span aria-hidden="true">◈</span> Distill</span>
<span class="deck-title">{title}</span>
<button id="outline-button" type="button" aria-haspopup="dialog">{slides_label}</button>
<button id="notes-toggle" type="button" aria-pressed="false" title="N">{notes_label}</button>
<button id="theme-toggle" type="button">{light_mode}</button>
<button id="print-button" type="button">{print}</button>
<button id="fullscreen-button" type="button" title="F" hidden>{full_screen}</button></header>
<main id="deck" class="deck"{short} aria-label="{deck_label}">{frames}</main>
<nav class="deck-nav" aria-label="{nav_label}"><button id="prev" type="button" aria-label="{previous}">‹</button>
<span id="counter">1 / {total}</span><button id="next" type="button" aria-label="{next}">›</button>
<span class="progress" aria-hidden="true"><span id="progress-bar"></span></span>
<span class="keys">{keys}</span></nav>
<dialog id="outline" aria-labelledby="outline-title"><form method="dialog"><h2 id="outline-title">{slides_label}</h2><ol class="outline">{outline}</ol><button value="close">{close}</button></form></dialog>
<p id="deck-status" class="sr-only" role="status" aria-live="polite"></p>
{scripts}</body></html>"##,
        language = escape(text(knowledge, "language")),
        theme = theme,
        theme_script = THEME_JS,
        title = escape(lecture_title),
        css = css,
        slides_label = if vi { "Danh sách slide" } else { "Slides" },
        notes_label = if vi { "Ghi chú" } else { "Presenter notes" },
        light_mode = if vi { "Chế độ sáng" } else { "Light mode" },
        print = if vi { "In / PDF" } else { "Print / PDF" },
        full_screen = if vi { "Toàn màn hình" } else { "Full screen" },
        deck_label = if vi { "Slide bài giảng" } else { "Lecture slides" },
        nav_label = if vi { "Chuyển slide" } else { "Slide navigation" },
        previous = if vi { "Slide trước" } else { "Previous slide" },
        next = if vi { "Slide sau" } else { "Next slide" },
        keys = if vi {
            "Bấm, cuộn hoặc ← → để tiếp · N ghi chú · F toàn màn hình"
        } else {
            "Click, scroll or ← → to go on · N notes · F full screen"
        },
        frames = frames,
        outline = outline,
        close = if vi { "Đóng" } else { "Close" },
        scripts = scripts,
    );
    Ok(page)
}

pub(crate) fn write_page(output: &Path, page: &str) -> Result<std::path::PathBuf, String> {
    let name = output
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("page.html");
    let temporary = output.with_file_name(format!("{name}.tmp"));
    std::fs::write(&temporary, page).map_err(|error| error.to_string())?;
    if output.exists() {
        std::fs::remove_file(output).map_err(|error| error.to_string())?;
    }
    std::fs::rename(&temporary, output).map_err(|error| error.to_string())?;
    Ok(output.to_path_buf())
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn array(value: &Value, key: &str) -> Vec<Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_piece_that_is_not_made_from_a_document_gets_the_route_of_its_chapters() {
        let recording = r#"<html><body><details id="source-browser"></details></body></html>"#;
        for shown in [for_reading(recording), for_export(recording)] {
            assert!(shown.contains(READER_TIMELINE_CSS) && !shown.contains("//@route"));
            // The column is there before the words of the original are put at its right.
            assert!(shown.find("main.classList.add('of-chapters')").unwrap() < shown.find(READER_FOCUS_JS).unwrap());
        }
        let document = r#"<html><body><details id="source-browser"></details><script>{"document": {"kind": "PDF"}}</script></body></html>"#;
        assert!(!for_reading(document).contains(READER_TIMELINE_CSS));
    }

    #[test]
    fn the_app_gives_every_reading_page_the_same_shortcuts() {
        let old = r#"<html><body><details id="source-browser"></details></body></html>"#;
        let shown = for_reading(old);
        assert!(shown.ends_with("</body></html>"));
        // The keys listen before the reading place says that the page is ready, which is when the app tells them the keys.
        assert!(shown.find(READER_KEYS_JS).unwrap() < shown.find(READER_PLACE_JS).unwrap());
        let own = format!(r#"<html><body><details id="source-browser"></details><script>{READER_ROUTE_JS}</script></body></html>"#);
        assert!(for_reading(&own).contains(READER_KEYS_JS));
        assert!(!for_reading("<html><body></body></html>").contains(READER_KEYS_JS));
    }

    /// The export looks for these texts in a deck: a rename of one would leave a phone held sideways with a list of cards.
    #[test]
    fn an_exported_deck_gets_its_additions_once_and_presents_sideways() {
        let spec: Value = serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).unwrap();
        let figures = &spec["figures"];
        let deck = lecture_page(&figures["source"], &figures["knowledge"], &figures["lecture"], None, "forest", false).unwrap();
        let exported = for_export(&deck);
        for (usual, saved) in PRESENTING {
            assert!(deck.contains(usual), "the deck no longer says: {usual}");
            assert!(!exported.contains(usual) && exported.contains(saved), "{usual}");
        }
        assert_eq!(exported.matches(SAVED_FILE_JS).count(), 1);
        assert_eq!(exported.matches(SAVED_FILE_CSS).count(), 1);
        assert_eq!(for_export("no page"), "no page");
    }

    #[test]
    fn escapes_like_python_html() {
        assert_eq!(
            escape("a & b < c > d \" e ' f"),
            "a &amp; b &lt; c &gt; d &quot; e &#x27; f"
        );
    }

    #[test]
    fn escapes_script_breakouts_in_page_data() {
        let source = json!({"title": "</script><x>", "snippets": []});
        let data = learning_data_json(&source, &json!({}), &json!({}), &[], None, None);
        assert!(data.contains("\\u003c/script>"));
        assert!(!data.contains("</script>"));
    }

    /// A small deck: one part with one points slide, its title removed in edit mode.
    pub(crate) fn untitled_deck() -> (Value, Value, Value) {
        let source = json!({"title": "Roasting talk", "snippets": []});
        let knowledge = json!({
            "language": "en", "main_question": "Why roast?", "main_conclusion": "Heat makes flavour.",
            "units": [{"id": "u1", "title": "Heat", "summary": "Heat starts it.", "explanation": "Heat starts it.", "evidence": [], "status": "supported"}],
            "chapters": [{"id": "c1", "title": "Heat", "unit_ids": ["u1"]}], "sections": [],
        });
        let lecture = json!({
            "title": "Roasting", "objectives": ["a", "b"], "takeaways": ["c", "d"],
            "parts": [{"chapter_id": "c1", "slides": [{
                "layout": "points", "title": "Heat comes first", "points": ["One", "Two"], "columns": [], "entries": [],
                "unit_ids": ["u1"], "notes": "", "hidden": false, "title_hidden": true,
            }]}],
        });
        (source, knowledge, lecture)
    }

    fn frame<'a>(page: &'a str, at: &str) -> &'a str {
        let start = page.find(&format!("data-slide=\"{at}\"")).expect("the slide is drawn");
        let start = page[..start].rfind("<article").unwrap();
        let end = start + page[start..].find("</article>").unwrap();
        &page[start..end]
    }

    /// AC-S1: a removed title leaves the presented slide without its heading, and the body takes its
    /// place; the title still names the slide to screen readers and in the outline. Edit mode keeps
    /// the heading, marked, so it can be brought back.
    #[test]
    fn a_removed_title_leaves_the_heading_out_but_still_names_the_slide() {
        let (source, knowledge, lecture) = untitled_deck();
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        let slide = frame(&page, "0.0");
        assert!(!slide.contains("<h2"), "{slide}");
        assert!(slide.contains(": Heat comes first\""), "{slide}");
        assert!(slide.contains(" untitled\""), "{slide}");
        assert!(page.contains(">Heat comes first</button></li>"));

        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", true).unwrap();
        let slide = frame(&page, "0.0");
        assert!(slide.contains(r#"<h2 data-part="0" class="title-hidden"><span data-field="parts.0.slides.0.title""#), "{slide}");
        assert!(!slide.contains(" untitled\""), "{slide}");
    }

    /// AC-S6: a slide the presenter added says so in its foot line, in the deck's language, and the
    /// limits slide says its content was not checked against the source. A deck with none says neither.
    #[test]
    fn an_added_slide_is_marked_and_the_limits_slide_says_it_was_not_checked() {
        let (source, knowledge, mut lecture) = untitled_deck();
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        assert!(!page.contains(r#"class="added-mark""#) && !page.contains("not checked against the source"));
        lecture["parts"][0]["slides"][0]["added"] = json!(true);
        lecture["parts"][0]["slides"][0]["unit_ids"] = json!([]);
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        assert!(frame(&page, "0.0").contains(r#"<span class="added-mark">Added by the presenter</span>"#));
        assert!(page.contains("which was not checked against the source."));
        let mut vietnamese = knowledge.clone();
        vietnamese["language"] = json!("vi");
        let page = lecture_page(&source, &vietnamese, &lecture, None, "forest", false).unwrap();
        assert!(frame(&page, "0.0").contains("Người trình bày bổ sung"));
        assert!(page.contains("không đối chiếu với nguồn"));
    }

    /// The authored coffee piece of the browser specs, made a YouTube piece with stored video details.
    pub(crate) fn youtube_bundle(metadata: Value) -> (Value, Value, Value, Value) {
        let spec: Value =
            serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).unwrap();
        let figures = &spec["figures"];
        let mut source = figures["source"].clone();
        source["origin"] = json!("generated_captions");
        source["metadata"] = metadata;
        (source, figures["knowledge"].clone(), figures["presentation"].clone(), figures["lecture"].clone())
    }

    fn video_details() -> Value {
        json!({
            "author": "Lex <Fridman> & \"Co\"", "duration": 5350, "upload_date": "2020-02-20",
            "description": "Watch at https://evil.example/watch?v=L_Guz73e6fw", "heatmap": [],
            "chapters": [], "author_chapters": false,
        })
    }

    /// Y3r (F1): a reading page whose card shows a length shows no second length: the card's
    /// script takes out the "Source span" item. A card without a length leaves the item, and
    /// a page without a card gets no script (its bytes stay as they were).
    #[test]
    fn a_page_with_the_card_shows_one_length() {
        let (source, knowledge, presentation, _) = youtube_bundle(video_details());
        let page = page_of(&source, &knowledge, &presentation);
        assert!(page.contains(SOURCE_CARD_JS), "the card's page carries the script");
        assert!(SOURCE_CARD_JS.contains("Source span: ") && SOURCE_CARD_JS.contains("Thời lượng nguồn: "));
        let mut dated = source.clone();
        dated["metadata"]["duration"] = Value::Null;
        let page = page_of(&dated, &knowledge, &presentation);
        assert!(page.contains(r#"<dl class="source-card""#) && !page.contains(SOURCE_CARD_JS), "a card without a length");
        let mut plain = source.clone();
        plain["metadata"] = json!({});
        let page = page_of(&plain, &knowledge, &presentation);
        assert!(!page.contains("source-card") && !page.contains(SOURCE_CARD_JS), "a page without a card");
    }

    /// Y6 (review L5): a length that is not a finite number of seconds from 1 s to 24 hours
    /// shows no length in the card, on the page and on the first slide: both read as for a
    /// source without a length, and the rest of the card stays.
    #[test]
    fn an_absurd_length_shows_no_length_and_keeps_the_card() {
        let deck_of = |source: &Value, knowledge: &Value, lecture: &Value| {
            lecture_page(source, knowledge, lecture, None, "forest", false).unwrap()
        };
        let mut unknown = video_details();
        unknown["duration"] = Value::Null;
        let (source, knowledge, presentation, lecture) = youtube_bundle(unknown);
        let (page, deck) = (page_of(&source, &knowledge, &presentation), deck_of(&source, &knowledge, &lecture));
        assert!(page.contains(r#"<dl class="source-card""#) && deck.contains("meta source-card"));
        for duration in [json!(1e300), json!(0), json!(-5), json!(0.5), json!(86_401), json!("480"), json!("NaN")] {
            let mut details = video_details();
            details["duration"] = duration.clone();
            let (source, knowledge, presentation, lecture) = youtube_bundle(details);
            assert!(page_of(&source, &knowledge, &presentation) == page, "{duration}: page");
            assert!(deck_of(&source, &knowledge, &lecture) == deck, "{duration}: first slide");
        }
    }

    fn page_of(source: &Value, knowledge: &Value, presentation: &Value) -> String {
        let folder = std::env::temp_dir().join(format!("distill-card-{}", crate::random_hex(8)));
        let target = render_page(source, knowledge, presentation, &folder.join("page.html"), None).unwrap();
        let page = std::fs::read_to_string(&target).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        page
    }

    fn card_of(page: &str) -> &str {
        let start = page.find(r#"<dl class="source-card""#).expect("the page shows the card");
        &page[start..start + page[start..].find("</dl>").unwrap()]
    }

    /// AC-M5 (Y4): a YouTube piece shows channel, date, length and the video link on the page and
    /// on the first slide, escaped; the link is built from the stored video id, never from the
    /// description or the stored URL.
    #[test]
    fn a_youtube_source_shows_its_card_on_the_page_and_the_first_slide() {
        let (mut source, mut knowledge, presentation, lecture) = youtube_bundle(video_details());
        source["url"] = json!("https://evil.example/elsewhere");
        let page = page_of(&source, &knowledge, &presentation);
        let card = card_of(&page);
        for expected in [
            "<dt>Kênh</dt><dd>Lex &lt;Fridman&gt; &amp; &quot;Co&quot;</dd>",
            "<dt>Ngày đăng</dt><dd>20 tháng 2, 2020</dd>",
            "<dt>Thời lượng</dt><dd>1:29:10</dd>",
            r#"<a href="https://www.youtube.com/watch?v=L_Guz73e6fw" target="_blank" rel="noopener noreferrer">youtube.com/watch?v=L_Guz73e6fw</a>"#,
        ] {
            assert!(card.contains(expected), "{expected} in {card}");
        }
        assert!(!card.contains("evil.example"), "{card}");
        assert!(!page.contains("Lex <Fridman>"), "the channel is escaped everywhere");

        let deck = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        let first = &deck[deck.find(r#"id="slide-1""#).unwrap()..deck.find(r#"id="slide-2""#).unwrap()];
        for expected in [
            "<dt>Kênh</dt><dd>Lex &lt;Fridman&gt; &amp; &quot;Co&quot;</dd>",
            "<dt>Ngày đăng</dt><dd>20 tháng 2, 2020</dd>",
            "<dt>Thời lượng</dt><dd>1:29:10</dd>",
            r#"href="https://www.youtube.com/watch?v=L_Guz73e6fw""#,
        ] {
            assert!(first.contains(expected), "{expected} in {first}");
        }
        assert!(first.contains(r#"class="meta source-card""#), "{first}");
        assert!(!first.contains("<dd>8 phút</dd>"), "the exact length replaces the rounded one: {first}");
        assert_eq!(deck.matches(r#"class="meta source-card""#).count(), 1);
        assert!(!deck.contains("evil.example"));

        // The card is written by the app: the slide editor does not offer it for editing.
        let editor = lecture_page(&source, &knowledge, &lecture, None, "forest", true).unwrap();
        let start = editor.find(r#"class="meta source-card""#).unwrap();
        let card = &editor[start..start + editor[start..].find("</dl>").unwrap()];
        assert!(!card.contains("data-field"), "{card}");

        knowledge["language"] = json!("en");
        let page = page_of(&source, &knowledge, &presentation);
        let card = card_of(&page);
        for expected in ["<dt>Channel</dt>", "<dt>Published</dt><dd>February 20, 2020</dd>", "<dt>Length</dt><dd>1:29:10</dd>", "<dt>Video</dt>"] {
            assert!(card.contains(expected), "{expected} in {card}");
        }
    }

    /// AC-M5, AC-M6 (Y4): a piece without video details (old pieces, imported files, a stored id
    /// that is not a YouTube id) renders byte for byte as before, with no card.
    #[test]
    fn a_piece_without_video_details_renders_as_before() {
        let old = json!({"author": "Channel", "thumbnail_url": "https://i.ytimg.com/vi/x/hq720.jpg", "original_language": "en"});
        let empty = json!({"duration": null, "upload_date": "", "author": "Channel", "heatmap": []});
        let cases: Vec<(&str, Value, Box<dyn Fn(&mut Value)>)> = vec![
            ("old piece", old, Box::new(|_| {})),
            ("no length and no date", empty, Box::new(|_| {})),
            ("imported file", video_details(), Box::new(|source| source["origin"] = json!("import"))),
            ("no video id", video_details(), Box::new(|source| source["video_id"] = Value::Null)),
            ("not a YouTube id", video_details(), Box::new(|source| source["video_id"] = json!("x\" onclick=\"y"))),
            ("imported file with a curve", replayed_details(480.0, 31.0, 50.0), Box::new(|source| source["origin"] = json!("import"))),
            ("no video id with a curve", replayed_details(480.0, 31.0, 50.0), Box::new(|source| source["video_id"] = Value::Null)),
        ];
        for (name, metadata, change) in cases {
            let (mut source, knowledge, presentation, lecture) = youtube_bundle(metadata);
            change(&mut source);
            let mut bare = source.clone();
            bare["metadata"] = json!({});
            let page = page_of(&source, &knowledge, &presentation);
            assert_eq!(page, page_of(&bare, &knowledge, &presentation), "{name}: page");
            assert!(!page.contains("source-card"), "{name}");
            assert!(!page.contains("replayed"), "{name}");
            for editable in [false, true] {
                let deck = lecture_page(&source, &knowledge, &lecture, None, "forest", editable).unwrap();
                let before = lecture_page(&bare, &knowledge, &lecture, None, "forest", editable).unwrap();
                assert!(deck == before, "{name}: deck editable={editable}");
                assert!(!deck.contains("source-card"), "{name}");
                assert!(!deck.contains("replayed"), "{name}");
            }
        }
    }

    /// A bundle whose source has a screen track and whose knowledge has one evidence addition on the idea `charge`.
    fn screened_bundle() -> (Value, Value, Value, Value, Value, Value) {
        let (source, knowledge, presentation, lecture) = youtube_bundle(json!({}));
        let reading = json!({"kind": "text", "items": [
            {"text": "Nạp hạt ở khoảng 200°C", "struck_out": false, "marked_rejected": false, "certain": true}]});
        let mut tracked = source.clone();
        tracked["screen_snippets"] = json!([crate::screen::accept_reading(&reading, "screen-000001", 10.0).unwrap()]);
        let answer = json!({"additions": [{"kind": "evidence", "idea_id": "charge", "screen_id": "screen-000001",
            "item_indexes": [0]}]});
        let outcome = crate::screen_additions::build(&tracked, &knowledge, &[answer]);
        assert_eq!(outcome.additions.len(), 1, "{:?}", outcome.counts);
        let stored = crate::screen_additions::with_additions(&knowledge, &outcome.additions).unwrap();
        assert!(stored.get("screen_additions").is_some());
        (source, knowledge, presentation, lecture, tracked, stored)
    }

    /// video-analysis F4 (scope point 6), kept by F5 (point 6 of the display task): a piece with a screen track and
    /// no screen addition renders the same bytes as the piece without them, on the page and on the deck.
    #[test]
    fn a_screen_track_without_additions_leaves_page_and_deck_bytes_as_before() {
        let (source, knowledge, presentation, lecture, tracked, _) = screened_bundle();
        let page = page_of(&source, &knowledge, &presentation);
        let with = page_of(&tracked, &knowledge, &presentation);
        assert!(with == page, "page bytes");
        assert!(!with.contains("screen-000001") && !with.contains("screen_additions") && !with.contains("screen_snippets"));
        assert!(!with.contains("screen-add") && !with.contains("\"screen\": {"), "no screen code on a page without additions");
        for editable in [false, true] {
            let before = lecture_page(&source, &knowledge, &lecture, None, "forest", editable).unwrap();
            let after = lecture_page(&tracked, &knowledge, &lecture, None, "forest", editable).unwrap();
            assert!(after == before, "deck editable={editable}");
        }
    }

    /// An evidence addition is shown on the page (data, code and style are added to it) and does not change the deck.
    #[test]
    fn an_evidence_addition_is_on_the_page_and_leaves_the_deck_as_before() {
        let (source, knowledge, presentation, lecture, tracked, stored) = screened_bundle();
        let page = page_of(&source, &knowledge, &presentation);
        let with = page_of(&tracked, &stored, &presentation);
        assert!(with != page);
        assert!(with.contains("\"screen\": {\"additions\": [{\"id\": \"screen_add_0001\""), "the page data carries the addition");
        assert!(with.contains(".screen-add{") && with.contains("From the screen, "), "the page carries the code and the style");
        assert!(!with.contains("screen_snippets"), "the track itself is not on the page");
        for editable in [false, true] {
            let before = lecture_page(&source, &knowledge, &lecture, None, "forest", editable).unwrap();
            let after = lecture_page(&tracked, &stored, &lecture, None, "forest", editable).unwrap();
            assert!(after == before, "deck editable={editable}");
        }
    }

    /// Video details with a replay curve of 100 points over `duration` seconds: a quiet baseline and
    /// one clear peak from `from` to `to` (seconds).
    fn replayed_details(duration: f64, from: f64, to: f64) -> Value {
        let step = duration / 100.0;
        let heatmap: Vec<Value> = (0..100)
            .map(|index| {
                let start = index as f64 * step;
                let value = if start >= from && start < to { 1.0 } else { 0.1 };
                json!({"start": start, "end": start + step, "value": value})
            })
            .collect();
        let mut details = video_details();
        details["duration"] = json!(duration);
        details["heatmap"] = Value::Array(heatmap);
        details
    }

    const REPLAYED_VI: &str = r#"<span class="replayed" title="Người xem đã xem lại đoạn này của video nhiều hơn các đoạn khác. Đây là hành vi của người xem, không phải mức độ quan trọng.">Được xem lại nhiều<span class="sr-only"> (Người xem đã xem lại đoạn này của video nhiều hơn các đoạn khác. Đây là hành vi của người xem, không phải mức độ quan trọng.)</span></span>"#;

    fn footers(deck: &str) -> Vec<(String, String)> {
        deck.split(r#"<article class="slide-frame""#)
            .skip(1)
            .map(|frame| {
                let kind = frame[frame.find("class=\"slide kind-").unwrap() + 18..].split([' ', '"']).next().unwrap().to_string();
                let start = frame.find(r#"<span class="sources">"#).unwrap() + 22;
                let end = start + frame[start..].find(r#"<span class="deck-name">"#).unwrap();
                (kind, frame[start..end].to_string())
            })
            .collect()
    }

    /// AC-M7 (Y4b): the slide whose cited passages meet a counted part shows the label beside its
    /// time, in the deck and the editor; no other slide does, and app-written slides
    /// never do. The first slide cites 0:30-0:55; the second cites 5:00-5:25 and 6:00-6:25.
    #[test]
    fn the_footer_says_often_replayed_where_a_slide_meets_a_counted_part() {
        for (from, to, labelled) in [(31.0, 50.0, "0.0"), (360.0, 380.0, "1.0"), (335.0, 352.0, "1.0"), (130.0, 160.0, "")] {
            let (source, knowledge, _, lecture) = youtube_bundle(replayed_details(480.0, from, to));
            for editable in [false, true] {
                let deck = lecture_page(&source, &knowledge, &lecture, None, "forest", editable).unwrap();
                for at in ["0.0", "1.0"] {
                    let foot = frame(&deck, at);
                    let foot = &foot[foot.find(r#"<span class="sources">"#).unwrap()..];
                    assert_eq!(foot.contains(REPLAYED_VI), at == labelled, "peak {from}-{to}, slide {at}, editable={editable}: {foot}");
                }
                for (kind, foot) in footers(&deck) {
                    if ["title", "objectives", "question", "agenda", "divider", "recap", "limits"].contains(&kind.as_str()) {
                        assert!(!foot.contains("replayed"), "{kind}: {foot}");
                    }
                }
                assert_eq!(deck.matches(r#"<span class="replayed""#).count(), usize::from(!labelled.is_empty()), "peak {from}-{to}");
            }
        }
        let (source, mut knowledge, _, lecture) = youtube_bundle(replayed_details(480.0, 31.0, 50.0));
        knowledge["language"] = json!("en");
        let deck = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        assert!(frame(&deck, "0.0").contains(r#"<span class="replayed" title="Viewers replayed this part of the video more than the rest. This shows viewer behaviour, not importance.">Often replayed<span class="sr-only">"#));
    }

    /// AC-M7 (Y4b): the reading page shows section times in its timeline view, so it marks the
    /// sections that meet a counted part, through its page data; a page without one is unchanged.
    #[test]
    fn the_page_names_the_sections_that_meet_a_counted_part() {
        let (source, knowledge, presentation, _) = youtube_bundle(replayed_details(480.0, 360.0, 380.0));
        let page = page_of(&source, &knowledge, &presentation);
        assert!(page.contains(r#""replayed_sections": ["extraction"]"#), "the section 5:00-7:55");
        assert!(page.contains("Được xem lại nhiều") && page.contains("data.reader.replayed_sections"));
        let (source, knowledge, presentation, _) = youtube_bundle(replayed_details(600.0, 540.0, 580.0));
        let page = page_of(&source, &knowledge, &presentation);
        assert!(!page.contains("replayed"), "a peak after the last passage marks nothing");
    }

    /// The small deck with a summary of real length (the sizes of run 3): a 520-character conclusion that is an
    /// inference, two long caveats and five long takeaways.
    fn long_summary_deck() -> (Value, Value, Value) {
        let (source, mut knowledge, mut lecture) = untitled_deck();
        let words = |count: usize, word: &str| -> String {
            let mut text = String::new();
            while text.chars().count() < count {
                text.push_str(word);
                text.push(' ');
            }
            text.trim_end().to_string()
        };
        knowledge["main_conclusion"] = json!(words(520, "conclusion"));
        knowledge["main_conclusion_status"] = json!("inference");
        knowledge["main_conclusion_caveats"] = json!([words(346, "caveat"), words(287, "caveat")]);
        lecture["takeaways"] = json!((0..5).map(|index| words(150, &format!("takeaway{index}"))).collect::<Vec<_>>());
        (source, knowledge, lecture)
    }

    /// The frames of a deck, in order.
    fn frames(page: &str) -> Vec<&str> {
        page.split(r#"<article class="slide-frame""#).skip(1).map(|rest| &rest[..rest.find("</article>").unwrap()]).collect()
    }

    /// The slide of a frame (what the audience sees) and its presenter notes.
    fn face_and_notes(frame: &str) -> (&str, &str) {
        frame.split_once(r#"<aside class="notes""#).unwrap()
    }

    fn of_kind<'a>(page: &'a str, kind: &str) -> Vec<&'a str> {
        frames(page).into_iter().filter(|frame| frame.contains(&format!("kind-{kind}"))).collect()
    }

    /// Change slide-face-notes, the summary slide: the caveats of the conclusion are not on the slide; all of them are
    /// in its presenter notes under the label of caveats, before the source quotations. The slide keeps the conclusion,
    /// the takeaways and the status, and one line that says there is something to read. The part of that line that
    /// points at the notes is marked, so print and pictures, which have no notes, leave it out.
    #[test]
    fn the_caveats_of_the_conclusion_are_in_the_notes_and_the_slide_has_one_line() {
        let (source, mut knowledge, lecture) = untitled_deck();
        knowledge["main_conclusion_status"] = json!("uncertain");
        knowledge["main_conclusion_caveats"] = json!(["ZONE <b>", "ZTWO", "ZTHREE", "ZFOUR"]);
        knowledge["main_conclusion_evidence"] = json!([{"snippet_ids": [], "quote": "ZQUOTE"}]);
        for (language, label, line, flag) in [
            ("en", "Caveats", "This conclusion has caveats", r#"<span class="to-notes">; see the presenter notes</span>."#),
            ("vi", "Lưu ý", "Kết luận này có điểm cần lưu ý", r#"<span class="to-notes">, xem ghi chú người trình bày</span>."#),
        ] {
            knowledge["language"] = json!(language);
            for editable in [false, true] {
                let page = lecture_page(&source, &knowledge, &lecture, None, "forest", editable).unwrap();
                let recap = of_kind(&page, "recap");
                assert_eq!(recap.len(), 1);
                let (face, notes) = face_and_notes(recap[0]);
                assert!(["ZONE", "ZTWO", "ZTHREE", "ZFOUR"].iter().all(|word| !face.contains(word)), "{face}");
                assert!(face.contains(&format!("{line}{flag}")), "{face}");
                assert_eq!(face.matches(r#"class="recap-flag""#).count(), 1, "{face}");
                // The line stands under the conclusion it speaks of, in one block with it.
                assert!(face.contains(r#"<div class="recap-lead"><p class="lede conclusion" data-part="1">Heat makes flavour.</p><p class="recap-flag">"#), "{face}");
                assert!(face.contains("Heat makes flavour.") && face.contains(">c</") && face.contains(r#"class="status uncertain""#), "{face}");
                let list = r#"<ul class="caveats"><li>ZONE &lt;b&gt;</li><li>ZTWO</li><li>ZTHREE</li><li>ZFOUR</li></ul>"#;
                assert!(notes.contains(&format!(r#"<p class="notes-label">{label}</p>{list}"#)), "{notes}");
                assert!(notes.find(list).unwrap() < notes.find("ZQUOTE").unwrap(), "{notes}");
                // A note is never a build step: the presenter would click on with nothing to see.
                assert!(!notes.contains("data-build") && !notes.contains("data-part"), "{notes}");
            }
        }
        knowledge["main_conclusion_caveats"] = json!([]);
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        assert!(!page.contains(r#"class="recap-flag""#));
    }

    /// Change slide-face-notes, the limits slide: the list is not on the slide; the slide says in one line that there are points,
    /// without their number (a real run holds more than a hundred),
    /// and keeps the source and the honesty line; every limitation is in its notes, not only the first five.
    #[test]
    fn the_limitations_are_all_in_the_notes_and_the_slide_gives_no_number() {
        let (source, mut knowledge, lecture) = untitled_deck();
        let many: Vec<String> = (1..=7).map(|number| format!("ZLIMIT{number}")).collect();
        for (count, language, label, line) in [
            (7, "en", "Limitations", r#"This content has points to keep in mind when reused<span class="to-notes">; see the presenter notes</span>."#),
            (1, "en", "Limitations", r#"This content has points to keep in mind when reused<span class="to-notes">; see the presenter notes</span>."#),
            (7, "vi", "Giới hạn", r#"Nội dung này có điểm cần lưu ý khi dùng lại<span class="to-notes">, xem ghi chú người trình bày</span>."#),
        ] {
            knowledge["language"] = json!(language);
            knowledge["limitations"] = json!(many[..count]);
            for editable in [false, true] {
                let page = lecture_page(&source, &knowledge, &lecture, None, "forest", editable).unwrap();
                let (face, notes) = face_and_notes(of_kind(&page, "limits")[0]);
                assert!(!face.contains("ZLIMIT") && !face.contains("<li"), "{face}");
                assert!(face.contains(line), "{face}");
                assert!(face.contains(r#"<p class="source-line">"#) && face.contains("Roasting talk"), "{face}");
                let list: String = many[..count].iter().map(|text| format!("<li>{text}</li>")).collect();
                assert!(notes.contains(&format!(r#"<p class="notes-label">{label}</p><ul class="limitations">{list}</ul>"#)), "{notes}");
            }
        }
        knowledge["language"] = json!("en");
        knowledge["limitations"] = json!([]);
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        let (face, notes) = face_and_notes(of_kind(&page, "limits")[0]);
        assert!(face.contains("No limitations were recorded for this source.") && !face.contains("to-notes"), "{face}");
        assert!(notes.contains("No presenter notes for this slide."), "{notes}");
    }

    /// Print, PDF and pictures have no presenter notes, so the words that point at them are left out there.
    #[test]
    fn print_and_pictures_do_not_point_at_notes() {
        assert!(LECTURE_CSS.contains(".to-notes,dialog,.sr-only{display:none!important}"));
        let (source, mut knowledge, lecture) = untitled_deck();
        knowledge["main_conclusion_caveats"] = json!(["ZONE"]);
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        let export = crate::slide_export::export_page(&page, "light", crate::slide_export::Pages::All);
        let style = &export[export.find(r#"<style id="export">"#).unwrap()..];
        assert!(style[..style.find("</style>").unwrap()].contains(".to-notes"));
    }

    /// AC-S2: a summary over its size budget is drawn as two slides of kind recap: A with the conclusion, its status
    /// mark, its caveats and the source notes, under today's title; B with the takeaways, under a title that says it
    /// goes on. The slide count, the head of every slide, the outline and the notes agree with it.
    #[test]
    fn a_summary_over_its_budget_becomes_two_slides_and_every_count_agrees() {
        let (source, knowledge, lecture) = long_summary_deck();
        let (_, short_knowledge, short) = untitled_deck();
        let before = frames(&lecture_page(&source, &short_knowledge, &short, None, "forest", false).unwrap()).len();
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        let all = frames(&page);
        let total = all.len();
        assert_eq!(total, before + 1);
        assert_eq!(crate::slide_export::slide_count(&page), total);
        assert!(page.contains(&format!(r#"<span id="counter">1 / {total}</span>"#)));
        assert_eq!(page.matches("data-go=\"").count(), total);
        assert_eq!(page.matches(r#"<aside class="notes""#).count(), total);
        for (index, frame) in all.iter().enumerate() {
            let number = index + 1;
            assert!(frame.starts_with(&format!(r#" id="slide-{number}""#)), "{frame}");
            assert!(frame.contains(&format!(r#"aria-label="{number} / {total}: "#)), "{frame}");
            assert!(frame.contains(&format!("{number:02} / {total:02}</span>")), "{frame}");
        }
        let recaps: Vec<&&str> = all.iter().filter(|frame| frame.contains("kind-recap")).collect();
        assert_eq!(recaps.len(), 2);
        let (a, b) = (recaps[0], recaps[1]);
        assert!(all[total - 3] == *a && all[total - 2] == *b && all[total - 1].contains("kind-limits"));
        assert!(a.contains(": What to remember\"") && a.contains("<h2 data-part=\"0\">What to remember</h2>"));
        let (face, notes) = face_and_notes(a);
        assert!(face.contains("conclusion conclusion") && face.contains(r#"class="recap-flag""#) && !face.contains("caveat caveat") && !a.contains("takeaway0"));
        assert!(!face.contains(r#"class="caveats""#) && notes.contains(r#"class="caveats""#) && notes.matches("<li>caveat caveat").count() == 2);
        assert!(a.contains(r#"<span class="status inference">Inference</span>"#));
        assert!(b.contains(": What to remember (continued)\"") && b.contains(">What to remember (continued)</h2>"));
        assert!(b.contains(r#"class="bullets""#) || b.contains(r#"class="big-list""#));
        assert!((0..5).all(|index| b.contains(&format!("takeaway{index}"))), "{b}");
        assert!(!b.contains("conclusion conclusion") && !b.contains("caveat") && !b.contains("recap-flag") && !b.contains("class=\"status"));
        assert!(b.contains("No presenter notes for this slide."));
        assert!(page.contains(">What to remember</button></li><li><button type=\"button\" data-go=\""));
        assert!(page.contains(">What to remember (continued)</button></li>"));
        let mut vietnamese = knowledge.clone();
        vietnamese["language"] = json!("vi");
        let page = lecture_page(&source, &vietnamese, &lecture, None, "forest", false).unwrap();
        assert!(page.contains(">Điều cần nhớ</h2>") && page.contains(">Điều cần nhớ (tiếp)</h2>"));
        assert!(page.contains("Slide này không có ghi chú."));
    }

    /// AC-S2: a summary under the budget is one slide, drawn as before the change.
    #[test]
    fn a_summary_under_its_budget_stays_one_slide() {
        let (source, knowledge, lecture) = untitled_deck();
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", false).unwrap();
        assert_eq!(page.matches("kind-recap").count(), 1);
        assert!(!page.contains("What to remember (continued)"));
    }

    /// AC-S6: in edit mode the two summary slides are fixed frames like the one before them: no slide place, so no
    /// insert bars and no slide tools. A takeaway on slide B saves to `takeaways.N` as before, and the summary still
    /// keeps at least two takeaways.
    #[test]
    fn the_editor_changes_takeaways_on_the_second_summary_slide_and_keeps_the_frames_fixed() {
        let (source, knowledge, lecture) = long_summary_deck();
        let page = lecture_page(&source, &knowledge, &lecture, None, "forest", true).unwrap();
        let all = frames(&page);
        let recaps: Vec<usize> = (0..all.len()).filter(|index| all[*index].contains("kind-recap")).collect();
        assert_eq!(recaps.len(), 2);
        let (a, b) = (all[recaps[0]], all[recaps[1]]);
        for index in 0..5 {
            assert!(b.contains(&format!(r#"<span data-field="takeaways.{index}" data-limit="260">"#)), "{b}");
        }
        assert!(!a.contains("data-field=\"takeaways."));
        for frame in [a, b] {
            assert!(!frame.contains("data-slide=") && !frame.contains("data-divider="));
        }
        let points = crate::deck_edits::insert_points(&page, &lecture);
        for index in &recaps {
            assert!(!points.contains_key(&(index + 1).to_string()), "{points:?}");
        }
        let mut records = json!({"lecture": lecture.clone(), "knowledge": knowledge.clone()});
        crate::deck_edits::apply(&mut records, &[json!({"field": "takeaways.4", "text": "Changed on slide B."})]).unwrap();
        assert_eq!(records["lecture"]["takeaways"][4], "Changed on slide B.");
        let error = crate::deck_edits::remove(&mut records, &["takeaways.0", "takeaways.1", "takeaways.2", "takeaways.3"].map(String::from))
            .unwrap_err();
        assert_eq!(error.message, "The summary needs at least two takeaways.");
    }

    /// Change front-summary: the deck opens with its short version. It has no section slide and no number, the agenda of
    /// the chapters follows it with the note that one may stop there, and every slide keeps its place in the plan.
    #[cfg(feature = "test-fixtures")]
    #[test]
    fn a_deck_with_a_front_summary_opens_with_the_answer_and_then_its_chapters() {
        let spec: Value = serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).unwrap();
        let piece = &spec["figures"];
        let lecture = crate::test_pages::front_summary(&spec).unwrap();
        let draw = |lecture: &Value| lecture_page(&piece["source"], &piece["knowledge"], lecture, None, "forest", false).unwrap();
        let kinds = |page: &str| -> Vec<String> {
            page.split("<section class=\"slide kind-").skip(1).map(|rest| rest.split([' ', '"']).next().unwrap().to_string()).collect()
        };
        let page = draw(&lecture);
        assert_eq!(kinds(&page), ["title", "question", "points", "stats", "columns", "stats", "agenda", "divider", "points", "divider", "points", "recap", "limits"]);
        assert!(page.contains(r#"<main id="deck" class="deck" data-summary="6" "#));
        assert!(page.contains("<dt>Số phần</dt><dd>2</dd>"));
        assert!(frame(&page, "0.0").contains(r#"<p class="eyebrow">TÓM TẮT</p>"#));
        assert!(page.contains(r#"data-divider="1""#) && page.contains(r#"<p class="eyebrow">PHẦN 1</p>"#));
        assert!(!page.contains(r#"data-divider="0""#) && !page.contains("PHẦN 3"));
        assert!(frame(&page, "1.0").contains("Rang cà phê"));
        assert!(page.contains("bạn có thể dừng ở đây"));
        // The closing slide holds what to remember; the conclusion is in its notes, not on its face.
        let closing = &page[page.find("kind-recap").unwrap()..];
        let (face, notes) = closing[..closing.find("</article>").unwrap()].split_once("<aside").unwrap();
        assert!(!face.contains("lede conclusion") && notes.contains(&escape(piece["knowledge"]["main_conclusion"].as_str().unwrap())));

        // A hidden last slide of the short version leaves the count the app exports by.
        let mut hidden = lecture.clone();
        hidden["parts"][0]["slides"][3]["hidden"] = json!(true);
        assert!(draw(&hidden).contains(r#" data-summary="5" "#));
        // One chapter still gets the slide where a short talk stops, and no section slide.
        let mut one = lecture.clone();
        one["parts"].as_array_mut().unwrap().truncate(2);
        assert_eq!(kinds(&draw(&one)), ["title", "question", "points", "stats", "columns", "stats", "agenda", "points", "recap", "limits"]);
        // Only the first part can be the short version, and a deck without one says nothing of it.
        let mut late = lecture.clone();
        late["parts"].as_array_mut().unwrap().swap(0, 1);
        assert!(lecture_page(&piece["source"], &piece["knowledge"], &late, None, "forest", false).unwrap_err().contains("unknown chapter summary"));
        assert!(!draw(&piece["lecture"]).contains("data-summary"));
    }

    /// Change front-summary: a figure goes with the chapter of its ideas, never into the short version that names them too.
    #[cfg(feature = "test-fixtures")]
    #[test]
    fn figures_stay_out_of_the_front_summary() {
        let spec: Value = serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).unwrap();
        let piece = &spec["figures"];
        let lecture = crate::test_pages::front_summary(&spec).unwrap();
        for plan in piece["plans"].as_object().unwrap().values() {
            let page = lecture_page(&piece["source"], &piece["knowledge"], &lecture, Some(plan), "forest", false).unwrap();
            let agenda = page.find("kind-agenda").unwrap();
            assert!(page.find("<section class=\"slide kind-figure").is_none_or(|figure| figure > agenda));
        }
    }

    #[test]
    #[ignore]
    fn lecture_page_fixture_live() {
        let dir = PathBuf::from(std::env::var("DISTILL_PAGE_IN").unwrap());
        let mode = std::env::var("DISTILL_PAGE_MODE").unwrap_or_else(|_| "normal".to_string());
        let read = |name: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
        };
        let source = read("source.json");
        let knowledge = read("knowledge.json");
        let lecture = read("lecture.json");
        let figures = dir
            .join("figures.json")
            .exists()
            .then(|| read("figures.json"));
        let page = lecture_page(
            &source,
            &knowledge,
            &lecture,
            figures.as_ref(),
            "forest",
            mode == "edit",
        )
        .unwrap();
        std::fs::write(std::env::var("DISTILL_PAGE_OUT").unwrap(), page).unwrap();
    }
}
