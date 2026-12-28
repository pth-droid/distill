//! Writes the standalone pages and decks that the figures, layouts and reader-grammars
//! browser specs open (task R3b, decision R-D2 of `docs/changes/remove-python.md`).
//!
//! The retired Python fixtures wrote them into `.feasibility/`; the engine now renders
//! the same files with the Rust renderer from `tests_app/fixtures/spec-pages.json`.
//! Like `test_seed`, this module exists only in builds with the `test-fixtures` feature,
//! and it acts only when `DISTILL_TEST_FIXTURES=1`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::test_seed::part;

/// The engine option: `--write-test-pages <json> <output folder>`.
pub const OPTION: &str = "--write-test-pages";

/// The JSON path and the output folder after the option, if the option is there.
pub fn option_values(mut args: impl Iterator<Item = String>) -> Option<(PathBuf, PathBuf)> {
    args.find(|arg| arg == OPTION)?;
    Some((PathBuf::from(args.next()?), PathBuf::from(args.next()?)))
}

/// Writes the pages and ends the engine. It is a one-shot step before the engine serves:
/// the browser-test server runs it first, then starts the engine as usual.
pub fn run_if_requested() {
    let Some((json, out)) = option_values(std::env::args().skip(1)) else {
        return;
    };
    // A stray flag must never make a normal engine write files.
    if !crate::test_hooks::enabled() {
        eprintln!("{OPTION} ignored: {} is not 1", crate::test_hooks::SWITCH);
        return;
    }
    match write_from_file(&json, &out) {
        Ok(count) => {
            eprintln!("test pages: {count} files written in {}", out.display());
            std::process::exit(0);
        }
        Err(message) => {
            eprintln!("test pages: {message}");
            std::process::exit(2);
        }
    }
}

pub fn write_from_file(json: &Path, out: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(json).map_err(|error| format!("cannot read {}: {error}", json.display()))?;
    let spec: Value =
        serde_json::from_str(&text).map_err(|error| format!("{} is not valid JSON: {error}", json.display()))?;
    let mut written = write_pages(&spec, out)?;
    if let Some(plan) = spec.get("ranked_chart") {
        let figures = part(&spec, "figures")?;
        let folder = folder(out, "figure-fixtures")?;
        crate::renderer::render_page(
            part(figures, "source")?, part(figures, "knowledge")?, part(figures, "presentation")?,
            &folder.join("ranked-chart.html"), Some(plan),
        ).map_err(|error| format!("ranked chart: {error}"))?;
        crate::renderer::render_lecture(
            part(figures, "source")?, part(figures, "knowledge")?, part(figures, "lecture")?,
            &folder.join("ranked-chart-deck.html"), Some(plan), "forest",
        ).map_err(|error| format!("ranked chart deck: {error}"))?;
        written += 2;
    }
    if spec.get("data_charts").is_some() {
        written += write_data_charts(&spec, out)?;
        written += write_chart_limits(&spec, out)?;
        written += write_live_charts(&spec, out)?;
    }
    written += write_youtube(&spec, out)?;
    written += write_screen_display(&spec, out)?;
    written += write_picture_display(&spec, out)?;
    written += write_review_notes(&spec, out)?;
    written += write_front_summary(&spec, out)?;
    written += write_arrange(&spec, out)?;
    Ok(written)
}


/// Every layout and variant that joins its blocks by arrows, lines or a shared shape (change `editor-finishing`, M1).
const JOINED: [&str; 30] = [
    "arrows-1", "arrows-2", "arrows-3", "arrows-4", "timeline-1", "timeline-2", "timeline-3", "timeline-v-1", "timeline-v-2",
    "timeline-v-3", "funnel-1", "funnel-2", "funnel-3", "pyramid-1", "pyramid-2", "pyramid-3", "pyramid-4", "pyramid-outline-1",
    "pyramid-outline-2", "pyramid-outline-3", "pyramid-outline-4", "pyramid-left-1", "pyramid-left-2", "pyramid-left-3",
    "pyramid-left-4", "icons-4", "small-icons-4", "four-col-4", "bullets-3", "two-col-head-3",
];

/// `arrange-display/`: a deck with one slide in each joined layout as the layout draws it (`joined.html`), with the title
/// and the list moved by an offset (`joined-moved.html`), and with the first block of each list moved
/// last (`joined-reordered.html`); and the four variant decks and a figure deck as edit pages, for the check of a move.
fn write_arrange(spec: &Value, out: &Path) -> Result<usize, String> {
    let Some(variants) = spec.get("variants") else { return Ok(0) };
    let (source, knowledge) = (part(variants, "source")?, part(variants, "knowledge")?);
    let decks = part(variants, "decks")?.as_array().ok_or("decks is not a list")?;
    let output = folder(out, "arrange-display")?;
    let slides: Vec<Value> = JOINED
        .iter()
        .map(|on| {
            // Texts of one length, so a block has the same size in every place.
            let entries = |labels: [&str; 4]| json!(labels.map(|label| json!({"label": label, "text": "Một câu ngắn"})));
            let points = |text: &dyn Fn(&str) -> String| json!(["A", "B", "C", "D"].map(text));
            let mut slide = json!({"layout": "points", "title": on, "points": [], "columns": [], "entries": [], "unit_ids": ["heat"], "notes": "", "hidden": false, "offsets": {"on": on}});
            match on.rsplit_once('-').map_or(*on, |(layout, _)| layout) {
                "arrows" | "timeline-v" => { slide["layout"] = json!("steps"); slide["points"] = points(&|name| format!("Khâu {name}")); }
                "timeline" => { slide["layout"] = json!("timeline"); slide["entries"] = entries(["08:00", "08:20", "08:40", "09:00"]); }
                "funnel" => { slide["layout"] = json!("funnel"); slide["entries"] = entries(["Mức A", "Mức B", "Mức C", "Mức D"]); }
                "pyramid" | "pyramid-outline" | "pyramid-left" => { slide["layout"] = json!("pyramid"); slide["entries"] = entries(["Mức A", "Mức B", "Mức C", "Mức D"]); }
                "two-col-head" => {
                    slide["layout"] = json!("compare");
                    slide["columns"] = json!(["Bên A", "Bên B"].map(|heading| json!({"heading": heading, "points": ["Một câu ngắn", "Hai câu ngắn"]})));
                }
                _ => slide["points"] = points(&|name| format!("Phần {name}: một câu ngắn")),
            }
            slide
        })
        .collect();
    let mut lecture = decks.first().ok_or("no deck")?["lecture"].clone();
    lecture["parts"] = json!(slides.chunks(12).zip(["heat_paths", "inside_bean", "water_flow"]).map(|(slides, chapter)| json!({"chapter_id": chapter, "slides": slides})).collect::<Vec<_>>());
    let (mut moved, mut reordered) = (lecture.clone(), lecture.clone());
    for (index, slide) in slides.iter().enumerate() {
        let (part, place) = (index / 12, index % 12);
        let offsets = &mut moved["parts"][part]["slides"][place]["offsets"];
        (offsets["title"], offsets["list"]) = (json!([24, -8]), json!([-16, 32]));
        let list = ["points", "entries", "columns"].into_iter().find(|key| slide[*key].as_array().is_some_and(|items| !items.is_empty())).unwrap_or("points");
        let last = slide[list].as_array().map_or(0, Vec::len);
        crate::deck_blocks::reorder(&mut reordered, &json!({"type": "reorder", "list": format!("parts.{part}.slides.{place}.{list}"), "from": 0, "gap": last}))
            .map_err(|error| error.message)?;
    }
    let page = |name: &str, lecture: &Value, editable: bool| -> Result<(), String> {
        let page = crate::renderer::lecture_page(source, knowledge, lecture, None, "forest", editable)?;
        crate::renderer::write_page(&output.join(format!("{name}.html")), &page).map(|_| ())
    };
    page("joined", &lecture, false)?;
    page("joined-edit", &lecture, true)?;
    page("joined-moved", &moved, false)?;
    page("joined-reordered", &reordered, false)?;
    for deck in decks {
        page(&format!("edit-{}", part(deck, "first")?), part(deck, "lecture")?, true)?;
    }
    let figures = part(spec, "figures")?;
    let page = crate::renderer::lecture_page(part(figures, "source")?, part(figures, "knowledge")?, part(figures, "lecture")?, Some(&figures["plans"]["roast"]), "forest", true)?;
    crate::renderer::write_page(&output.join("edit-figures.html"), &page)?;
    Ok(5 + decks.len())
}

const PICTURE_LOOKS: [&str; 7] = ["forest", "maroon", "navy", "contrast", "editorial", "slate", "workshop"];

/// `picture-display/`: lecture decks with picture slides (task I1 of change ai-illustrations). The pictures are
/// the drawings of the probe and JPEGs drawn by code, stored and checked by the real store, and every text is
/// invented: the repository is public. Written: the deck of three picture slides (two illustrations, one realistic
/// picture) in each of the seven looks; the same in English, in the editor, and
/// with a hostile and a missing picture file (the slides are plain points slides then); and, in each look, the
/// deck with the real length of text of the overflow fixtures, every slide of points a picture slide.
fn write_picture_display(spec: &Value, out: &Path) -> Result<usize, String> {
    use crate::pictures::Style;
    use crate::test_picture_deck::{PictureDeck, HOSTILE};
    let (Some(variants), Some(overflow)) = (spec.get("variants"), spec.get("overflow")) else {
        return Ok(0);
    };
    let output = folder(out, "picture-display")?;
    let mut written = 0;
    let places = [(0, 0), (1, 0), (2, 0)];
    let styles = [Style::Illustration, Style::Illustration, Style::Realistic];
    let mut write = |name: String, page: Result<String, String>| -> Result<(), String> {
        let page = page.map_err(|error| format!("picture display {name}: {error}"))?;
        crate::renderer::write_page(&output.join(&name), &page).map_err(|error| format!("picture display {name}: {error}"))?;
        written += 1;
        Ok(())
    };
    let deck = PictureDeck::variants("vi", &places, &styles)?;
    for look in PICTURE_LOOKS {
        write(format!("deck-{look}.html"), deck.page(look, false))?;
    }
    write("deck-edit-vi.html".into(), deck.page("forest", true))?;
    let english = PictureDeck::variants("en", &places, &styles)?;
    write("deck-en.html".into(), english.page("forest", false))?;
    write("deck-edit-en.html".into(), english.page("forest", true))?;
    // A picture file that fails its check when it is read, and one that is gone: a plain slide of points.
    let mut hostile = PictureDeck::variants("vi", &places, &styles)?;
    std::fs::write(hostile.file("pic-1", "svg"), HOSTILE).map_err(|error| error.to_string())?;
    hostile.reattach();
    write("deck-hostile.html".into(), hostile.page("forest", false))?;
    let mut missing = PictureDeck::variants("vi", &places, &styles)?;
    std::fs::remove_dir_all(missing.folder.join(crate::pictures::DIR)).map_err(|error| error.to_string())?;
    missing.reattach();
    write("deck-missing.html".into(), missing.page("forest", false))?;
    // The real length of text: every slide of points of the overflow parts is a picture slide. The deck of run 6 is
    // the one whose summary is two slides that fit (the deck "recap-cut" is cut as a last resort, by design).
    let parts = part(overflow, "parts")?;
    let named = part(overflow, "decks")?
        .as_array()
        .and_then(|decks| decks.iter().find(|deck| deck["name"] == "recap-run6"))
        .ok_or("the overflow deck of run 6 is missing")?;
    let mut knowledge = part(variants, "knowledge")?.clone();
    for (key, value) in part(named, "knowledge")?.as_object().ok_or("the overflow knowledge is not an object")? {
        knowledge[key] = value.clone();
    }
    let mut lecture = part(named, "lecture")?.clone();
    lecture["parts"] = parts.clone();
    let mut long = Vec::new();
    for (p, chapter) in parts.as_array().ok_or("the parts are not a list")?.iter().enumerate() {
        for (s, slide) in chapter["slides"].as_array().ok_or("the slides are not a list")?.iter().enumerate() {
            let layout = slide["layout"].as_str().unwrap_or_default();
            let held = slide["points"].as_array().map_or(0, Vec::len);
            if ["points", "steps", "quote"].contains(&layout) && (1..=crate::models::PICTURE_POINTS).contains(&held) {
                long.push((p, s));
            }
        }
    }
    let heavy = PictureDeck::build(part(variants, "source")?, &knowledge, &lecture, "vi", &long, &[Style::Illustration, Style::Realistic])?;
    for look in PICTURE_LOOKS {
        write(format!("overflow-{look}.html"), heavy.page(look, false))?;
    }
    Ok(written)
}


/// The deck of the coffee piece with a front summary, as a run makes one: the answer, then the key ideas with evidence.
pub(crate) fn front_summary(spec: &Value) -> Result<Value, String> {
    let mut lecture = part(part(spec, "figures")?, "lecture")?.clone();
    let slide = |layout: &str, title: &str, ideas: Value| json!({
        "layout": layout, "title": title, "points": [], "columns": [], "entries": [], "unit_ids": ideas,
        "notes": "Nói bằng chứng trong một, hai câu.", "hidden": false, "title_hidden": false,
    });
    let mut answer = slide("points", "Nhiệt quyết định hạt, áp suất quyết định ly", json!(["heat", "airflow", "pressure"]));
    answer["points"] = json!(["Ba đường truyền nhiệt đưa hạt qua từng pha", "Gió đổi tốc độ tăng nhiệt", "Áp suất đẩy nước qua bánh cà phê"]);
    let mut stats = slide("stats", "Hạt mất gần hết ẩm trước khi đổi màu", json!(["drying"]));
    stats["entries"] = json!([{"label": "11%", "text": "độ ẩm lúc vào trống, khoảng"}, {"label": "2%", "text": "độ ẩm sau khi sấy, gần"}]);
    let mut columns = slide("columns", "Ba đường đưa nhiệt vào hạt", json!(["heat"]));
    columns["columns"] = json!([
        {"heading": "Dẫn nhiệt", "points": ["Trống chạm vào hạt"]},
        {"heading": "Đối lưu", "points": ["Khí nóng đi qua hạt"]},
        {"heading": "Bức xạ", "points": ["Thành trống tỏa nhiệt"]},
    ]);
    let mut shot = slide("stats", "Một shot là 36 g trong 28 giây", json!(["shot", "pressure"]));
    shot["entries"] = json!([{"label": "9 bar", "text": "áp suất bơm tạo ra"}, {"label": "36 g", "text": "cà phê trong ly"}, {"label": "28 giây", "text": "thời gian chảy"}]);
    lecture["parts"].as_array_mut().ok_or("the parts are not a list")?.insert(0, json!({
        "chapter_id": crate::models::SUMMARY_PART, "slides": [answer, stats, columns, shot],
    }));
    lecture["takeaways"] = json!(["Nhiệt đi vào hạt theo ba đường", "Gió đổi tốc độ tăng nhiệt", "Áp suất đẩy nước qua bánh cà phê"]);
    Ok(lecture)
}

/// `front-summary/`: that deck, presented, in the editor, in a release copy, with the third slide of the short version
/// hidden, and with takeaways as long as a person may type.
fn write_front_summary(spec: &Value, out: &Path) -> Result<usize, String> {
    let Some(piece) = spec.get("figures") else {
        return Ok(0);
    };
    let output = folder(out, "front-summary")?;
    let (source, knowledge) = (part(piece, "source")?, part(piece, "knowledge")?);
    let lecture = front_summary(spec)?;
    let mut hidden = lecture.clone();
    hidden["parts"][0]["slides"][3]["hidden"] = json!(true);
    let mut long = lecture.clone();
    let line = "Nhiệt đi vào hạt theo ba đường và gió đổi tốc độ tăng nhiệt, nên cùng một mẻ hạt có thể ra ly rất khác nhau khi người rang đổi lượng gió giữa chừng. ";
    long["takeaways"] = json!(vec![line.trim(); 4]);
    let english = {
        let mut knowledge = knowledge.clone();
        knowledge["language"] = json!("en");
        knowledge
    };
    let pages = [
        ("deck.html", crate::renderer::lecture_page(source, knowledge, &lecture, None, "forest", false)),
        ("deck-edit.html", crate::renderer::lecture_page(source, knowledge, &lecture, None, "forest", true)),
        ("deck-hidden.html", crate::renderer::lecture_page(source, knowledge, &hidden, None, "forest", false)),
        ("deck-long.html", crate::renderer::lecture_page(source, knowledge, &long, None, "forest", false)),
        ("deck-en.html", crate::renderer::lecture_page(source, &english, &lecture, None, "forest", false)),
    ];
    let count = pages.len();
    for (name, page) in pages {
        let page = page.map_err(|error| format!("front summary {name}: {error}"))?;
        crate::renderer::write_page(&output.join(name), &page).map_err(|error| format!("front summary {name}: {error}"))?;
    }
    Ok(count)
}

/// `review-notes/`: the coffee piece with review notes that name the app's own ids, as the reviewing model writes
/// them (change small-fixes, item A): the study page, the deck and the editor, and the page and the
/// deck again with a title that is markup. Every text is invented.
fn write_review_notes(spec: &Value, out: &Path) -> Result<usize, String> {
    if spec.get("figures").is_none() {
        return Ok(0);
    }
    let output = folder(out, "review-notes")?;
    let mut written = 0;
    for (suffix, hostile) in [("", false), ("-hostile", true)] {
        let mut piece = crate::test_notes::piece(spec).map_err(|error| format!("review notes: {error}"))?;
        if hostile {
            crate::test_notes::with_hostile_title(&mut piece);
        }
        let page = output.join(format!("page{suffix}.html"));
        crate::renderer::render_page(&piece.source, &piece.knowledge, &piece.presentation, &page, None)
            .map_err(|error| format!("review notes page{suffix}: {error}"))?;
        let deck = output.join(format!("deck{suffix}.html"));
        crate::renderer::render_lecture(&piece.source, &piece.knowledge, &piece.lecture, &deck, None, "forest")
            .map_err(|error| format!("review notes deck{suffix}: {error}"))?;
        written += 2;
        if !hostile {
            let drawn = crate::renderer::lecture_page(&piece.source, &piece.knowledge, &piece.lecture, None, "forest", true)
                .map_err(|error| format!("review notes deck-edit.html: {error}"))?;
            crate::renderer::write_page(&output.join("deck-edit.html"), &drawn).map_err(|error| format!("review notes deck-edit.html: {error}"))?;
            written += 1;
        }
    }
    Ok(written)
}

/// `screen-display/`: the coffee piece with screen additions (task F5 of change video-analysis), drawn frames and
/// invented readings only. The page in Vietnamese and in English, with hostile text, without pictures, and the
/// plain page that has no addition (it must look as before).
fn write_screen_display(spec: &Value, out: &Path) -> Result<usize, String> {
    use crate::test_screen::{Piece, Variant};
    if spec.get("figures").is_none() {
        return Ok(0);
    }
    let output = folder(out, "screen-display")?;
    let mut written = 0;
    for (name, variant, language) in [
        ("page-vi.html", Variant::Full, "vi"),
        ("page-en.html", Variant::Full, "en"),
        ("page-hostile.html", Variant::Hostile, "vi"),
        ("page-no-pictures.html", Variant::NoPictures, "vi"),
        ("page-plain.html", Variant::Plain, "vi"),
    ] {
        let piece = Piece::from_spec(spec, variant, language).map_err(|error| format!("screen display {name}: {error}"))?;
        piece.render_page(&output.join(name)).map_err(|error| format!("screen display {name}: {error}"))?;
        written += 1;
    }
    // The lecture deck of the same pieces: in Vietnamese and in English, with hostile text, the
    // editor, in another look, and the deck of a piece without additions.
    for (name, variant, language, editable, theme) in [
        ("deck-vi.html", Variant::Full, "vi", false, "forest"),
        ("deck-en.html", Variant::Full, "en", false, "forest"),
        ("deck-vi-paper.html", Variant::Full, "vi", false, "paper"),
        ("deck-hostile.html", Variant::Hostile, "vi", false, "forest"),
        ("deck-edit-vi.html", Variant::Full, "vi", true, "forest"),
        ("deck-plain.html", Variant::Plain, "vi", false, "forest"),
    ] {
        let piece = Piece::from_spec(spec, variant, language).map_err(|error| format!("screen display {name}: {error}"))?;
        let deck = piece.deck(editable, theme).map_err(|error| format!("screen display {name}: {error}"))?;
        crate::renderer::write_page(&output.join(name), &deck).map_err(|error| format!("screen display {name}: {error}"))?;
        written += 1;
    }
    Ok(written)
}

/// A replay curve of 100 points, as YouTube gives it: a quiet baseline, a loud opening (which the
/// rule ignores) and two peaks over the given seconds.
pub fn youtube_heatmap(duration: f64, peaks: &[(f64, f64, f64)]) -> Value {
    let step = duration / 100.0;
    (0..100)
        .map(|index| {
            let start = index as f64 * step;
            let mut value = if start < duration * 0.05 { 0.9 } else { 0.1 + (index % 7) as f64 * 0.01 };
            for (from, to, peak) in peaks {
                if start >= *from && start < *to {
                    value = *peak;
                }
            }
            json!({"start": start, "end": start + step, "value": value})
        })
        .collect()
}

/// The stored video details of a YouTube piece (Y1 keys), for the source card and the label.
pub fn youtube_metadata(duration: f64, peaks: &[(f64, f64, f64)]) -> Value {
    json!({
        "author": "Trạm Cà Phê <Lab> & Bạn", "duration": duration, "upload_date": "2026-12-03",
        "author_chapters": false, "chapters": [], "description": "", "heatmap": youtube_heatmap(duration, peaks),
    })
}

/// `youtube-fixtures/`: the coffee pieces as YouTube pieces with stored video details (Y4, Y4b):
/// the Vietnamese page and decks in every look and rotation, the editor, and
/// an English timeline page and deck. The curve peaks over the airflow passage (210-235 s) and
/// the channelling passage (390-415 s).
fn write_youtube(spec: &Value, out: &Path) -> Result<usize, String> {
    let output = folder(out, "youtube-fixtures")?;
    let variants = part(spec, "variants")?;
    let figures = part(spec, "figures")?;
    let metadata = youtube_metadata(480.0, &[(210.0, 235.0, 1.0), (390.0, 412.0, 0.8)]);
    let mut source = part(variants, "source")?.clone();
    source["origin"] = json!("generated_captions");
    source["metadata"] = metadata.clone();
    let knowledge = part(variants, "knowledge")?;
    let mut written = 0;
    let mut page_source = part(figures, "source")?.clone();
    page_source["origin"] = json!("generated_captions");
    page_source["metadata"] = metadata;
    crate::renderer::render_page(&page_source, part(figures, "knowledge")?, part(figures, "presentation")?,
        &output.join("page-vi.html"), None)?;
    written += 1;
    let themes = part(variants, "themes")?.as_array().ok_or("themes is not a list")?;
    let decks = part(variants, "decks")?.as_array().ok_or("decks is not a list")?;
    for deck in decks {
        let first = part(deck, "first")?;
        for theme in themes.iter().filter_map(Value::as_str) {
            crate::renderer::render_lecture(&source, knowledge, part(deck, "lecture")?,
                &output.join(format!("deck-{first}-{theme}.html")), None, theme)?;
            written += 1;
        }
    }
    let lecture = part(&decks[0], "lecture")?;
    let html = crate::renderer::lecture_page(&source, knowledge, lecture, None, "forest", true)?;
    crate::renderer::write_page(&output.join("editor.html"), &html)?;
    written += 1;
    let mut english = knowledge.clone();
    english["language"] = json!("en");
    crate::renderer::render_lecture(&source, &english, lecture, &output.join("deck-en.html"), None, "forest")?;
    let timeline = part(spec, "grammars")?.as_array().ok_or("grammars is not a list")?.iter()
        .find(|page| page["name"] == "timeline").ok_or("no timeline grammar")?;
    let mut timeline_source = part(timeline, "source")?.clone();
    timeline_source["origin"] = json!("generated_captions");
    timeline_source["metadata"] = youtube_metadata(240.0, &[(62.0, 86.0, 1.0)]);
    crate::renderer::render_page(&timeline_source, part(timeline, "knowledge")?, part(timeline, "presentation")?,
        &output.join("page-en.html"), None)?;
    Ok(written + 2)
}

/// The three charts of the fifth live run (2026-12-09) in a Vietnamese piece,
/// plus the branch counts that run dropped: `chart-fixtures/live-vi-<id>.html`
/// and `-deck.html` (C5f; ranked bar highlight on the longest bar, C5g).
fn write_live_charts(spec: &Value, out: &Path) -> Result<usize, String> {
    let quote = "Doanh thu quý: 4,2 tỷ đồng, 4,8 tỷ đồng, 5,9 tỷ đồng, 7,1 tỷ đồng. \
        Thời gian chờ: 6,5 phút, 3,8 phút. \
        Lượt khách: 41.200 lượt khách, 33.500 lượt khách, 18.900 lượt khách.";
    let (source, knowledge) = chart_records(spec, &json!(quote), "vi")?;
    let figures = part(spec, "figures")?;
    let marks = |values: &[(f64, &str)]| -> Value {
        values.iter().map(|(value, text)| json!({
            "value": value, "text": text, "origin": "source", "unit_ids": ["chart-measures"]
        })).collect()
    };
    let charts = [
        ("line", json!({"form": "line", "axis": "time", "unit": "tỷ đồng", "highlight": "Quý 4",
            "finding": "Doanh thu tăng từ 4,2 tỷ đồng lên 7,1 tỷ đồng.",
            "categories": ["Quý 1", "Quý 2", "Quý 3", "Quý 4"],
            "series": [{"label": "Doanh thu", "values": marks(&[(4.2, "4,2 tỷ đồng"), (4.8, "4,8 tỷ đồng"),
                (5.9, "5,9 tỷ đồng"), (7.1, "7,1 tỷ đồng")])}]})),
        ("before_and_after", json!({"form": "before_and_after", "axis": "names", "unit": "phút",
            "finding": "Thời gian chờ giảm từ 6,5 phút xuống 3,8 phút.",
            "categories": ["Thời gian chờ trung bình tại quầy"],
            "series": [
                {"label": "Trước khi đổi máy", "values": marks(&[(6.5, "6,5 phút")])},
                {"label": "Sau khi đổi máy", "values": marks(&[(3.8, "3,8 phút")])}]})),
        // The highlight sits on the longest bar, so its bold value label reaches
        // furthest right (sixth live run, C5g).
        ("ranked_bar", json!({"form": "ranked_bar", "axis": "names", "unit": "lượt khách",
            "highlight": "Bạch Đằng",
            "finding": "Bạch Đằng dẫn đầu với 41.200 lượt khách.",
            "categories": ["Bạch Đằng", "Nguyễn Văn Linh", "Sơn Trà"],
            "series": [{"label": "Lượt khách", "values": marks(&[(41200.0, "41.200 lượt khách"),
                (33500.0, "33.500 lượt khách"), (18900.0, "18.900 lượt khách")])}]})),
    ];
    let output = folder(out, "chart-fixtures")?;
    for (id, chart) in &charts {
        let plan = json!({"figures": [{
            "id": id, "type": "chart", "title": "Kết quả năm", "reader_question": "Số liệu nói gì?",
            "unit_ids": ["chart-measures"], "chart": chart,
        }]});
        crate::renderer::render_page(&source, &knowledge, part(figures, "presentation")?,
            &output.join(format!("live-vi-{id}.html")), Some(&plan))?;
        crate::renderer::render_lecture(&source, &knowledge, part(figures, "lecture")?,
            &output.join(format!("live-vi-{id}-deck.html")), Some(&plan), "forest")?;
    }
    Ok(charts.len() * 2)
}

/// Extend the common fixture with an authored snippet that states the chart values.
pub fn data_chart_records(spec: &Value) -> Result<(Value, Value), String> {
    chart_records(spec, part(part(spec, "data_charts")?, "source_text")?, "en")
}

fn chart_records(spec: &Value, quote: &Value, language: &str) -> Result<(Value, Value), String> {
    let figures = part(spec, "figures")?;
    let mut source = part(figures, "source")?.clone();
    let mut knowledge = part(figures, "knowledge")?.clone();
    source["snippets"].as_array_mut().ok_or("fixture needs snippets")?.push(json!({
        "id": "chart-observations", "text": quote, "start": 480, "end": 510, "timing_basis": "speech"
    }));
    knowledge["language"] = json!(language);
    knowledge["source_coverage"].as_array_mut().ok_or("fixture needs coverage")?.push(json!("chart-observations"));
    knowledge["sections"].as_array_mut().ok_or("fixture needs sections")?.push(json!({
        "id": "chart-section", "title": "Chart observations", "snippet_ids": ["chart-observations"],
        "unit_ids": ["chart-measures"], "role": "substantive", "depth": "introductory"
    }));
    knowledge["units"].as_array_mut().ok_or("fixture needs ideas")?.push(json!({
        "id": "chart-measures", "title": "Authored chart observations", "kind": "fact", "status": "source",
        "summary": "The fixture records its observations.", "explanation": "",
        "evidence": [{"snippet_ids": ["chart-observations"], "quote": quote}]
    }));
    Ok((source, knowledge))
}

fn write_data_charts(spec: &Value, out: &Path) -> Result<usize, String> {
    let (source, knowledge) = data_chart_records(spec)?;
    let figures = part(spec, "figures")?;
    let presentation = part(figures, "presentation")?;
    let lecture = part(figures, "lecture")?;
    let plans = spec["data_charts"]["plans"].as_object().ok_or("fixture needs chart plans")?;
    let out = folder(out, "chart-fixtures")?;
    crate::renderer::render_page(&source, &knowledge, presentation, &out.join("control.html"), None)?;
    for (id, figure) in plans {
        let plan = json!({"figures": [figure]});
        crate::renderer::render_page(&source, &knowledge, presentation, &out.join(format!("{id}.html")), Some(&plan))?;
        crate::renderer::render_lecture(&source, &knowledge, lecture, &out.join(format!("{id}-deck.html")), Some(&plan), "forest")?;
    }
    let grouped = json!({"figures": [&plans["grouped_column"]]});
    let html = crate::renderer::lecture_page(&source, &knowledge, lecture, Some(&grouped), "forest", true)?;
    crate::renderer::write_page(&out.join("chart-editor.html"), &html)?;
    Ok(plans.len() * 2 + 2)
}

fn write_chart_limits(spec: &Value, out: &Path) -> Result<usize, String> {
    let fixture: Value = serde_json::from_str(include_str!("../../tests_app/fixtures/chart-limits.json"))
        .map_err(|error| error.to_string())?;
    let figures = part(spec, "figures")?;
    let forms = fixture["forms"].as_object().ok_or("fixture needs forms")?;
    let output = folder(out, "chart-fixtures")?;
    for (form, limit) in forms {
        let units = limit["units"].as_array().ok_or("fixture needs units")?;
        let measures = limit["values"].as_array().ok_or("fixture needs measures")?;
        let mut evidence = Vec::new();
        let mut series = Vec::new();
        for (index, values) in measures.iter().enumerate() {
            let unit = units.get(index).unwrap_or(&units[0]).as_str().unwrap_or_default();
            let values: Vec<_> = values.as_array().ok_or("fixture needs values")?.iter().map(|value| {
                let display = format!("{value}{}{unit}", if unit == "%" { "" } else { " " });
                evidence.push(display.clone());
                json!({"value": value, "origin": "source", "text": display, "unit_ids": ["chart-measures"]})
            }).collect();
            let mut item = json!({"label": fixture["series"][index], "values": values});
            if form == "scatter" {
                item["unit"] = json!(unit);
            }
            series.push(item);
        }
        let (source, knowledge) = chart_records(spec, &json!(evidence.join(", ") + "."), "vi")?;
        let categories = &fixture["categories"].as_array().ok_or("fixture needs categories")?
            [..measures[0].as_array().ok_or("fixture needs values")?.len()];
        let finding = format!("Bộ số liệu đối chiếu có giá trị {}.", evidence[0]);
        let plan = json!({"figures": [{
            "id": form, "type": "chart", "title": "Bộ số liệu đối chiếu",
            "reader_question": "Các mức được ghi lại thay đổi ra sao?",
            "unit_ids": ["chart-measures"],
            "chart": {"form": form, "axis": limit["axis"], "finding": finding,
                "categories": categories, "unit": units[0], "series": series}
        }]});
        crate::renderer::render_page(&source, &knowledge, part(figures, "presentation")?,
            &output.join(format!("limits-{form}.html")), Some(&plan))?;
        crate::renderer::render_lecture(&source, &knowledge, part(figures, "lecture")?,
            &output.join(format!("limits-{form}-deck.html")), Some(&plan), "forest")?;
    }
    Ok(forms.len() * 2)
}

/// Returns how many files it wrote.
pub fn write_pages(spec: &Value, out: &Path) -> Result<usize, String> {
    let figures = write_figures(part(spec, "figures")?, out).map_err(|error| format!("figures: {error}"))?;
    let decks = write_variants(part(spec, "variants")?, out).map_err(|error| format!("variants: {error}"))?;
    let grammars = write_grammars(part(spec, "grammars")?, out)?;
    let overflow = write_overflow(part(spec, "overflow")?, part(spec, "variants")?, out)
        .map_err(|error| format!("overflow: {error}"))?;
    Ok(figures + decks + grammars + overflow)
}

/// The renderer writes a deck but does not create its folder.
fn folder(out: &Path, name: &str) -> Result<PathBuf, String> {
    let folder = out.join(name);
    std::fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    Ok(folder)
}

/// `figure-fixtures/{roast,extraction}.html` and `-deck.html`: one page and one deck for each plan.
fn write_figures(figures: &Value, out: &Path) -> Result<usize, String> {
    let source = part(figures, "source")?;
    let knowledge = part(figures, "knowledge")?;
    let presentation = part(figures, "presentation")?;
    let lecture = part(figures, "lecture")?;
    let folder = folder(out, "figure-fixtures")?;
    let mut written = 0;
    for name in ["roast", "extraction"] {
        let plan = part(part(figures, "plans")?, name).map_err(|error| format!("{name}: {error}"))?;
        crate::renderer::render_page(source, knowledge, presentation, &folder.join(format!("{name}.html")), Some(plan))
            .map_err(|error| format!("{name}: {error}"))?;
        let deck = folder.join(format!("{name}-deck.html"));
        crate::renderer::render_lecture(source, knowledge, lecture, &deck, Some(plan), "forest")
            .map_err(|error| format!("{name} deck: {error}"))?;
        written += 2;
    }
    Ok(written)
}

/// `variant-fixtures/gallery-<first>-<look>.html`: each deck in every look. The decks'
/// titles start the layout rotation at each of the four compositions.
fn write_variants(variants: &Value, out: &Path) -> Result<usize, String> {
    let source = part(variants, "source")?;
    let knowledge = part(variants, "knowledge")?;
    let themes = part(variants, "themes")?.as_array().ok_or("themes is not a list")?;
    let decks = part(variants, "decks")?.as_array().ok_or("decks is not a list")?;
    let folder = folder(out, "variant-fixtures")?;
    let mut written = 0;
    for deck in decks {
        let first = part(deck, "first")?;
        let lecture = part(deck, "lecture")?;
        for theme in themes.iter().filter_map(Value::as_str) {
            let target = folder.join(format!("gallery-{first}-{theme}.html"));
            crate::renderer::render_lecture(source, knowledge, lecture, &target, None, theme)
                .map_err(|error| format!("gallery-{first}-{theme}: {error}"))?;
            written += 1;
        }
    }
    Ok(written)
}

/// `overflow-fixtures/<name>.html`: decks with the real length of text that live runs wrote (change slide-overflow).
/// Each deck changes some fields of the variants' knowledge model and shares the overflow parts.
fn write_overflow(overflow: &Value, variants: &Value, out: &Path) -> Result<usize, String> {
    let source = part(variants, "source")?;
    let parts = part(overflow, "parts")?;
    let decks = part(overflow, "decks")?.as_array().ok_or("decks is not a list")?;
    let folder = folder(out, "overflow-fixtures")?;
    let mut written = 0;
    for deck in decks {
        let name = part(deck, "name")?.as_str().ok_or("a deck has no name")?;
        let mut knowledge = part(variants, "knowledge")?.clone();
        let changes = part(deck, "knowledge")?.as_object().ok_or_else(|| format!("{name}: knowledge is not an object"))?;
        for (key, value) in changes {
            knowledge[key] = value.clone();
        }
        let mut lecture = part(deck, "lecture")?.clone();
        lecture["parts"] = parts.clone();
        let mut pages = vec![format!("{name}.html")];
        // The deck title or seed picks each slide's layout; more seeds draw the same slides in more layouts.
        let seeds = deck.get("rotations").and_then(Value::as_array).cloned().unwrap_or_default();
        for seed in &seeds {
            let seed = seed.as_str().ok_or_else(|| format!("{name}: a rotation is not text"))?;
            pages.push(format!("{name}-{seed}.html"));
        }
        for file in pages {
            let mut drawn = lecture.clone();
            if let Some(seed) = file.strip_prefix(&format!("{name}-")).and_then(|rest| rest.strip_suffix(".html")) {
                drawn["layout_seed"] = Value::from(seed);
            }
            let page = crate::renderer::lecture_page(source, &knowledge, &drawn, None, "forest", false)
                .map_err(|error| format!("{file}: {error}"))?;
            crate::renderer::write_page(&folder.join(&file), &page).map_err(|error| format!("{file}: {error}"))?;
            written += 1;
        }
    }
    Ok(written)
}

/// `grammar-fixtures/<grammar>.html`: one authored page for each visual grammar.
fn write_grammars(grammars: &Value, out: &Path) -> Result<usize, String> {
    let pages = grammars.as_array().ok_or("grammars is not a list")?;
    let folder = folder(out, "grammar-fixtures")?;
    for page in pages {
        let name = part(page, "name")?.as_str().ok_or("a grammar has no name")?;
        let rendered = || -> Result<PathBuf, String> {
            let target = folder.join(format!("{name}.html"));
            let (source, knowledge) = (part(page, "source")?, part(page, "knowledge")?);
            crate::renderer::render_page(source, knowledge, part(page, "presentation")?, &target, None)
        };
        rendered().map_err(|error| format!("grammar {name}: {error}"))?;
    }
    Ok(pages.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests_app/fixtures/spec-pages.json");
    const LOOKS: [&str; 7] = ["forest", "maroon", "navy", "contrast", "editorial", "slate", "workshop"];
    const GRAMMARS: [&str; 7] = [
        "concept_map",
        "causal_graph",
        "process",
        "argument_map",
        "hierarchy",
        "comparison",
        "timeline",
    ];

    /// A temporary output folder that the test removes itself.
    struct Output(PathBuf);

    impl Output {
        fn new() -> Self {
            Output(std::env::temp_dir().join(format!("distill-pages-{}", crate::random_hex(6))))
        }

        fn read(&self, relative: &str) -> String {
            std::fs::read_to_string(self.0.join(relative)).unwrap_or_else(|error| panic!("{relative}: {error}"))
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn description() -> Value {
        serde_json::from_str(&std::fs::read_to_string(FIXTURE).unwrap()).unwrap()
    }

    #[test]
    fn finds_the_two_option_values() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>().into_iter();
        assert_eq!(
            option_values(args(&["--port", "1", OPTION, "pages.json", "out"])),
            Some((PathBuf::from("pages.json"), PathBuf::from("out")))
        );
        assert_eq!(option_values(args(&["--port", "1"])), None);
        assert_eq!(option_values(args(&[OPTION, "pages.json"])), None);
    }

    #[test]
    fn chart_page_has_a_readable_fallback_and_only_chart_pages_ship_the_library() {
        let out = Output::new();
        write_from_file(Path::new(FIXTURE), &out.0).unwrap();
        let chart = out.read("figure-fixtures/ranked-chart.html");
        assert!(chart.contains("class=\"chart-finding\">Ra l\u{f2}"));
        assert!(chart.contains("<td>196\u{b0}C</td>"));
        assert!(chart.contains("<td>Minh h\u{1ecd}a</td>"));
        assert!(!chart.contains("73.25 \u{b0}C"));
        assert!(chart.contains("id=\"distill-chart-library\""));
        let bundle = include_str!("../assets/reader/echarts.charts.min.js");
        let figures = &description()["figures"];
        crate::renderer::render_page(
            &figures["source"], &figures["knowledge"], &figures["presentation"],
            &out.0.join("control.html"), None,
        ).unwrap();
        let control = out.read("control.html");
        assert!(chart.contains(bundle));
        assert!(!control.contains(bundle));
        assert!(!out.read("figure-fixtures/roast.html").contains(bundle));
        println!("page size: chart {} bytes, control {} bytes, added {} bytes; library {} bytes",
            chart.len(), control.len(), chart.len() - control.len(), bundle.len());
    }

    #[test]
    fn every_chart_form_embeds_the_bundle_and_the_control_omits_it() {
        let out = Output::new();
        write_from_file(Path::new(FIXTURE), &out.0).unwrap();
        let control = out.read("chart-fixtures/control.html");
        let bundle = include_str!("../assets/reader/echarts.charts.min.js");
        assert!(!control.contains(bundle));
        let mut sizes = Vec::new();
        for name in crate::chart_map::forms().keys() {
            let chart = out.read(&format!("chart-fixtures/{name}.html"));
            assert!(chart.contains(bundle), "{name}");
            sizes.push(chart.len() - control.len());
        }
        println!("chart library {} bytes; chart page increase from {} to {} bytes",
            bundle.len(), sizes.iter().min().unwrap(), sizes.iter().max().unwrap());
    }

    #[test]
    fn an_invalid_chart_is_left_out_of_the_learning_page() {
        let out = Output::new();
        let spec = description();
        let figures = &spec["figures"];
        let authored = &spec["ranked_chart"];
        let mut baseline = None;
        for (field, invalid) in [
            ("value", json!(999)),
            ("unit_ids", json!(["crack"])),
            ("origin", json!("background")),
            ("text", json!("90 g")),
        ] {
            let mut plan = authored.clone();
            plan["figures"][0]["chart"]["series"][0]["values"][0][field] = invalid;
            let target = out.0.join("page.html");
            let render = |figures_plan| {
                crate::renderer::render_page(
                    &figures["source"], &figures["knowledge"], &figures["presentation"],
                    &target, figures_plan,
                ).unwrap();
                out.read("page.html")
            };
            let baseline = baseline.get_or_insert_with(|| render(None));
            assert_eq!(&render(Some(&plan)), baseline, "invalid {field} changed the page");
        }
        let mut mixed_knowledge = figures["knowledge"].clone();
        let charge = mixed_knowledge["units"].as_array_mut().unwrap().iter_mut()
            .find(|unit| unit["id"] == "charge").unwrap();
        for key in ["title", "summary", "explanation", "evidence"] {
            charge[key] = json!("The low reading was 90 g.");
        }
        crate::renderer::render_page(
            &figures["source"], &mixed_knowledge, &figures["presentation"],
            &out.0.join("mixed.html"), Some(authored),
        ).unwrap();
        assert!(!out.read("mixed.html").contains("class=\"chart-finding\""));
    }

    #[test]
    fn writes_the_figure_pages_and_decks() {
        let out = Output::new();
        write_from_file(Path::new(FIXTURE), &out.0).unwrap();
        for name in ["roast", "extraction"] {
            let page = out.read(&format!("figure-fixtures/{name}.html"));
            assert!(page.contains("id=\"process-figures\""), "{name} page has no figures");
            let deck = out.read(&format!("figure-fixtures/{name}-deck.html"));
            assert!(deck.contains("slide-frame"), "{name} deck has no slides");
        }
    }

    #[test]
    fn writes_every_look_of_each_rotation_deck() {
        let out = Output::new();
        write_pages(&description(), &out.0).unwrap();
        for look in LOOKS {
            for first in 0..4 {
                let deck = out.read(&format!("variant-fixtures/gallery-{first}-{look}.html"));
                assert!(deck.contains(&format!("data-look=\"{look}\"")), "gallery-{first}-{look}");
                assert!(deck.contains("slide-frame"));
            }
        }
    }

    #[test]
    fn writes_one_page_for_each_grammar() {
        let out = Output::new();
        write_pages(&description(), &out.0).unwrap();
        for grammar in GRAMMARS {
            let page = out.read(&format!("grammar-fixtures/{grammar}.html"));
            // The reader script draws the view from the embedded data, so the page names the grammar there.
            assert!(page.contains(&format!("\"id\": \"test-view\", \"type\": \"{grammar}\"")), "{grammar}");
        }
    }

    /// Y4: the YouTube spec pages carry the source card on the page and on the first slide.
    #[test]
    fn writes_the_youtube_pages_with_their_card() {
        let out = Output::new();
        write_from_file(Path::new(FIXTURE), &out.0).unwrap();
        for page in ["page-vi", "page-en"] {
            assert!(out.read(&format!("youtube-fixtures/{page}.html")).contains(r#"<dl class="source-card""#), "{page}");
        }
        for look in LOOKS {
            for first in 0..4 {
                let deck = out.read(&format!("youtube-fixtures/deck-{first}-{look}.html"));
                assert_eq!(deck.matches(r#"class="meta source-card""#).count(), 1, "deck-{first}-{look}");
                assert!(deck.contains(r#"<span class="replayed""#), "Y4b: deck-{first}-{look} has the label");
            }
        }
        for deck in ["editor", "deck-en"] {
            assert!(out.read(&format!("youtube-fixtures/{deck}.html")).contains(r#"class="meta source-card""#), "{deck}");
        }
    }

    /// Task I1: the picture decks. Three picture slides (two illustrations, one realistic picture) in every look,
    /// each as an `img` with its label; a hostile or missing file gives plain points slides; every slide of the
    /// overflow parts that holds up to four points is a picture slide in the long decks.
    #[test]
    fn writes_the_picture_decks_with_their_labels_and_without_a_picture_that_cannot_be_used() {
        let out = Output::new();
        let count = write_picture_display(&description(), &out.0).unwrap();
        assert_eq!(count, 7 + 5 + 7);
        let svg = r#"<img src="data:image/svg+xml;base64,"#;
        let jpeg = r#"<img src="data:image/jpeg;base64,"#;
        for look in LOOKS {
            let deck = out.read(&format!("picture-display/deck-{look}.html"));
            assert!(deck.contains(&format!("data-look=\"{look}\"")), "{look}");
            assert_eq!((deck.matches(svg).count(), deck.matches(jpeg).count()), (2, 1), "{look}");
            assert_eq!(deck.matches("Minh họa do AI tạo</figcaption>").count(), 3, "{look}");
            let long = out.read(&format!("picture-display/overflow-{look}.html"));
            assert!(long.matches("</figcaption>").count() >= 9, "{look}");
        }
        assert!(out.read("picture-display/deck-en.html").contains("AI-made illustration</figcaption>"));
        assert!(out.read("picture-display/deck-edit-vi.html").contains("data-field=\"parts.0.slides.0.points.0\""));
        for name in ["deck-hostile", "deck-missing"] {
            assert!(!out.read(&format!("picture-display/{name}.html")).contains("__pwned"), "{name}");
        }
        assert!(!out.read("picture-display/deck-missing.html").contains("picture-label"));
        // The hostile file made one slide plain; the other two keep their pictures. The missing folder made all plain.
        let hostile = out.read("picture-display/deck-hostile.html");
        assert_eq!(hostile.matches("<figcaption class=\"picture-label\"").count(), 2);
        assert_eq!(out.read("picture-display/deck-missing.html").matches("<figcaption class=\"picture-label\"").count(), 0);
        assert_eq!(out.read("picture-display/deck-missing.html").matches("kind-picture").count(), 0);
    }

    #[test]
    fn counts_the_files_it_wrote() {
        let out = Output::new();
        // 2 figure pages + 2 figure decks + 4 decks in 7 looks + 7 grammar pages + 4 overflow decks (runs 3, 5, 6 and
        // the deck that is cut as a last resort) and 3 more drawings of one of them.
        assert_eq!(write_pages(&description(), &out.0).unwrap(), 4 + 28 + 7 + 4 + 3);
    }

    #[test]
    fn writes_the_real_length_decks() {
        let out = Output::new();
        let spec = description();
        write_pages(&spec, &out.0).unwrap();
        for run in ["run3", "run5", "run6"] {
            let deck = out.read(&format!("overflow-fixtures/recap-{run}.html"));
            assert!(deck.contains("kind-recap"), "recap-{run}");
            // The deck carries the conclusion of the real piece, not the variants' one-line conclusion.
            let conclusion = spec["overflow"]["decks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|deck| deck["name"] == format!("recap-{run}"))
                .unwrap()["knowledge"]["main_conclusion"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(conclusion.chars().count() > 400, "{run}: {}", conclusion.chars().count());
            assert!(deck.contains(&crate::renderer::escape(&conclusion)), "{run}");
        }
        // Another seed draws the same slides in other layouts.
        let first = out.read("overflow-fixtures/recap-run6.html");
        for seed in ["r0", "r10", "r14"] {
            let other = out.read(&format!("overflow-fixtures/recap-run6-{seed}.html"));
            assert!(other.contains("kind-recap") && other != first, "{seed}");
        }
    }

    /// AC-S2: the summaries of the real runs are over the size budget and become two slides; the short summaries
    /// of every deck that was there before stay one slide.
    #[test]
    fn real_summaries_split_and_the_short_ones_of_the_other_decks_do_not() {
        let out = Output::new();
        write_pages(&description(), &out.0).unwrap();
        let recaps = |file: &str| out.read(file).matches("kind-recap").count();
        for run in ["run3", "run5", "run6", "cut"] {
            assert_eq!(recaps(&format!("overflow-fixtures/recap-{run}.html")), 2, "{run}");
        }
        for look in LOOKS {
            for first in 0..4 {
                assert_eq!(recaps(&format!("variant-fixtures/gallery-{first}-{look}.html")), 1, "gallery-{first}-{look}");
            }
        }
        for name in ["roast", "extraction"] {
            assert_eq!(recaps(&format!("figure-fixtures/{name}-deck.html")), 1, "{name}");
        }
    }

    /// Change small-fixes, item A: no page or deck written for the browser specs shows an internal id of the app in
    /// the text a learner reads. The real-run decks name ids that their piece does not hold, so there the ids go and
    /// the sentences stay; the review-notes pieces hold them, so there the notes carry words.
    #[test]
    fn no_fixture_page_or_deck_shows_an_internal_id_in_its_text() {
        use crate::test_notes::{leftover_ids, visible_text};
        let out = Output::new();
        write_from_file(Path::new(FIXTURE), &out.0).unwrap();
        let mut files = vec!["review-notes/page.html", "review-notes/deck.html", "review-notes/deck-edit.html"];
        let overflow: Vec<String> = ["run3", "run5", "run6", "cut"]
            .iter()
            .map(|run| format!("overflow-fixtures/recap-{run}.html"))
            .collect();
        files.extend(overflow.iter().map(String::as_str));
        for file in files {
            let found = leftover_ids(&visible_text(&out.read(file)));
            assert!(found.is_empty(), "{file}: {found:?}");
        }
        let flat = |file: &str| visible_text(&out.read(file)).split_whitespace().collect::<Vec<_>>().join(" ");
        let deck = flat("overflow-fixtures/recap-run3.html");
        assert!(deck.contains("nguồn chỉ so sánh lượt khách trong quý bốn (18.900 lượt)."), "the note keeps its sentence");
        // The note whose id names nothing loses the preposition that led it with the id and the comma; the same words
        // glued to a number ("04Trong") are not that preposition and stay.
        assert!(deck.contains("Nhận định thời gian chờ giảm kéo theo"), "{deck}");
        assert!(!deck.contains(" Trong nhận định thời gian chờ giảm kéo theo"), "{deck}");
        assert!(deck.contains("04Trong nhận định thời gian chờ giảm kéo theo"), "{deck}");
        let notes = flat("review-notes/deck.html");
        for note in crate::test_notes::LIMITATIONS_SHOWN.iter().chain(crate::test_notes::CONCLUSION_NOTES_SHOWN.iter()) {
            assert!(notes.contains(note), "{note}");
        }
        assert!(notes.contains(crate::test_notes::UNIT_NOTE_SHOWN));
        // The markup of a hostile title is text in the page and in the deck.
        for file in ["review-notes/page-hostile.html", "review-notes/deck-hostile.html"] {
            assert!(!out.read(file).contains("<img src=x onerror"), "{file}");
        }
    }

    #[test]
    fn names_the_part_that_cannot_be_rendered() {
        let out = Output::new();
        let mut broken = description();
        broken["grammars"][2]["source"] = json!({});
        let error = write_pages(&broken, &out.0).unwrap_err();
        assert!(error.starts_with("grammar process: "), "{error}");
    }

    #[test]
    fn reports_a_missing_part_a_missing_file_and_text_that_is_not_json() {
        let out = Output::new();
        let error = write_pages(&json!({"figures": {}}), &out.0).unwrap_err();
        assert!(error.contains("figures"), "{error}");
        let missing = write_from_file(&out.0.join("nothing.json"), &out.0);
        assert!(missing.unwrap_err().contains("nothing.json"));
        std::fs::create_dir_all(&out.0).unwrap();
        let broken = out.0.join("broken.json");
        std::fs::write(&broken, "{ not json").unwrap();
        assert!(write_from_file(&broken, &out.0).unwrap_err().contains("broken.json"));
    }
}
