//! Pieces with screen additions, for tests and for the browser-test pages (task F5 of change `video-analysis`).
//!
//! Every text here is invented and every picture is drawn by code (`test_pictures`): the repository is public,
//! so nothing is cut from a third-party video. A piece is the authored coffee fixture of `spec-pages.json`
//! plus a screen track; its additions are made by the real `screen_additions::build` from fixed answers, so
//! they are exactly what a job would store, and a test that fixture drifts finds out at once.
//!
//! This module exists only in test builds and in builds with the `test-fixtures` feature.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::screen_additions as additions;
use crate::test_pictures::{slide_jpeg, Row};

pub const SPEC: &str = include_str!("../../tests_app/fixtures/spec-pages.json");

/// The marker of the drawn frames, so that a test can tell where their bytes went.
pub const MARKER: &[u8] = b"F5-DRAWN-FRAME";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variant {
    /// No screen track and no addition.
    Plain,
    /// A track and the additions of the fixture: details with a difference, a new idea, and evidence.
    Full,
    /// The same, with text that tries to act as markup, script, a link or a layout break.
    Hostile,
    /// The same as `Full`, but the frames are not in the piece.
    NoPictures,
}

pub struct Piece {
    pub source: Value,
    pub knowledge: Value,
    pub presentation: Value,
    pub lecture: Value,
    /// The folder of the piece: the saved records and, for a variant with pictures, `screen/<id>.jpg`.
    pub folder: PathBuf,
    /// A folder made for the piece in the temporary folder goes with the piece; a library folder stays.
    owned: bool,
}

impl Drop for Piece {
    fn drop(&mut self) {
        if self.owned {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }
}

fn item(text: &str, label: Option<&str>, number: Option<&str>, unit: Option<&str>, qualifiers: &[&str]) -> Value {
    let mut item = json!({"text": text, "struck_out": false, "marked_rejected": false, "certain": true, "qualifiers": qualifiers});
    for (key, value) in [("label", label), ("number", number), ("unit", unit)] {
        if let Some(value) = value {
            item[key] = json!(value);
        }
    }
    item
}

fn marked(mut item: Value, flag: &str) -> Value {
    item[flag] = json!(true);
    item
}

fn snippet(number: usize, second: f64, kind: &str, title: Option<&str>, items: Vec<Value>) -> Value {
    let mut reading = json!({"kind": kind, "items": items});
    if let Some(title) = title {
        reading["title"] = json!(title);
    }
    crate::screen::accept_reading(&reading, &format!("screen-{number:06}"), second).expect("a drawn reading is accepted")
}

/// A stored item that was not read with certainty. A reading never stores one, so it is set on the stored snippet.
fn doubtful(mut snippet: Value, index: usize) -> Value {
    snippet["items"][index]["certain"] = json!(false);
    snippet
}

fn add(kind: &str, idea: &str, screen: &str, indexes: &[usize]) -> Value {
    json!({"kind": kind, "idea_id": idea, "screen_id": screen, "item_indexes": indexes})
}

/// The track and the answers of the AI for a variant. The slide of `drying` has a struck-out line ("Bù lỗ") and a
/// doubtful one; the AI may cite neither, and the checks must keep both out of the piece.
fn track(variant: Variant) -> (Vec<Value>, Vec<Value>) {
    match variant {
        Variant::Plain => (Vec::new(), Vec::new()),
        Variant::Full | Variant::NoPictures => (
            vec![
                doubtful(snippet(1, 62.0, "table", Some("Độ ẩm của hạt"), vec![
                    item("11%", Some("Độ ẩm đầu vào"), Some("11"), Some("%"), &[]),
                    item("2%", Some("Độ ẩm sau sấy"), Some("2"), Some("%"), &["theo mẻ thử"]),
                    marked(item("Bù lỗ", None, None, None, &[]), "struck_out"),
                    item("120°C", Some("Nhiệt độ sấy"), Some("120"), Some("°C"), &[]),
                    item("4 phút", Some("Thời gian sấy"), Some("4"), Some("phút"), &[]),
                ]), 3),
                snippet(2, 424.0, "table", Some("Công thức shot"), vec![
                    item("37 g", Some("Lượng nước"), Some("37"), Some("g"), &["khối lượng cốc"]),
                    item("28 giây", Some("Thời gian chiết"), Some("28"), Some("giây"), &[]),
                    item("1:2", Some("Tỉ lệ"), None, None, &["±5%"]),
                ]),
                snippet(3, 98.0, "big_number", None, vec![
                    item("9,5 phút", Some("Nứt lần 1"), Some("9,5"), Some("phút"), &[]),
                ]),
                snippet(4, 10.0, "text", None, vec![
                    item("Điểm chuyển gần 90°C", None, Some("90"), Some("°C"), &[]),
                ]),
                snippet(5, 312.0, "table", Some("Thông số bơm"), vec![
                    item("8 bar", Some("Áp suất bơm"), Some("8"), Some("bar"), &["theo đồng hồ"]),
                    item("93°C", Some("Nhiệt độ nước"), Some("93"), Some("°C"), &[]),
                ]),
                snippet(6, 164.0, "table", Some("Mốc rang"), vec![
                    item("210°C", Some("Nhiệt độ ra lò"), Some("210"), Some("°C"), &[]),
                    item("11 phút", Some("Thời gian ra lò"), Some("11"), Some("phút"), &[]),
                ]),
            ],
            vec![json!({"additions": [
                add("detail", "drying", "screen-000001", &[0, 1, 4]),
                // The struck-out line and the doubtful one: refused, whatever the AI says.
                add("detail", "drying", "screen-000001", &[2]),
                add("detail", "drying", "screen-000001", &[3]),
                add("detail", "shot", "screen-000002", &[0, 1, 2]),
                add("new_idea", "maillard", "screen-000003", &[0]),
                add("evidence", "charge", "screen-000004", &[0]),
                add("detail", "pressure", "screen-000005", &[0, 1]),
                add("detail", "crack", "screen-000006", &[0, 1]),
            ]})],
        ),
        Variant::Hostile => (
            vec![
                snippet(1, 312.0, "table", Some("<h1>Tiêu đề</h1>"), vec![
                    item("<img src=x onerror=\"window.__pwned=1\"> &amp; <b>đậm</b> 11%", Some("<script>window.__pwned=2</script>"), Some("11"), Some("%"), &["\"><svg onload=window.__pwned=3>"]),
                    item("javascript:window.__pwned=4", Some("data:text/html,<script>window.__pwned=5</script>"), None, None, &["onclick=window.__pwned=6"]),
                    item(&format!("Từ{}", "dàiđếnmứcvôlý".repeat(24)), Some("</script><script>window.__pwned=7</script>"), None, None, &[]),
                    item("abc\u{202e}def\u{200b}ghi \u{7}tail 5 phút", Some("{{7*7}} ${8*8}"), Some("5"), Some("phút"), &[]),
                ]),
                snippet(3, 164.0, "big_number", Some("</style><style>body{display:none}</style>"), vec![
                    item("9,5 phút", Some("Nứt lần 1"), Some("9,5"), Some("phút"), &[]),
                ]),
            ],
            vec![json!({"additions": [
                add("detail", "pressure", "screen-000001", &[0, 1, 2, 3]),
                add("new_idea", "crack", "screen-000003", &[0]),
            ]})],
        ),
    }
}

/// The rows of a drawn frame: the figure of each stored item, and the struck-out ones as struck.
fn rows_of(snippet: &Value) -> Vec<(String, bool)> {
    snippet["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            let figure: String = item["text"].as_str().unwrap_or_default().chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | ':' | '%')).collect();
            (if figure.is_empty() { "0".into() } else { figure }, item["struck_out"] == json!(true))
        })
        .collect()
}

impl Piece {
    #[cfg(test)]
    pub fn new(variant: Variant, language: &str) -> Result<Piece, String> {
        let spec: Value = serde_json::from_str(SPEC).map_err(|error| error.to_string())?;
        Self::from_spec(&spec, variant, language)
    }

    pub fn from_spec(spec: &Value, variant: Variant, language: &str) -> Result<Piece, String> {
        let folder = std::env::temp_dir().join(format!("distill-screen-piece-{}", crate::random_hex(8)));
        Self::build(spec, variant, language, folder, true)
    }

    fn build(spec: &Value, variant: Variant, language: &str, folder: PathBuf, owned: bool) -> Result<Piece, String> {
        let figures = spec.get("figures").ok_or("the spec has no figures")?;
        let mut source = figures["source"].clone();
        let mut knowledge = figures["knowledge"].clone();
        knowledge["language"] = json!(language);
        // Two ideas of the chapter notes hold details, as a real piece does, so that the additions of the details
        // (drying, a shot of espresso) show under their own line in the notes and not only in the detail panel.
        for (idea, details) in [("heat", json!(["charge", "drying", "maillard"])), ("pressure", json!(["preinfusion", "shot"]))] {
            let unit = knowledge["units"].as_array_mut().and_then(|units| units.iter_mut().find(|unit| unit["id"] == idea)).ok_or("the fixture lost an idea")?;
            unit["child_ids"] = details;
        }
        let (track, answers) = track(variant);
        let outcome;
        if !track.is_empty() {
            source["screen_snippets"] = Value::Array(track.clone());
            outcome = additions::build(&source, &knowledge, &answers);
            knowledge = additions::with_additions(&knowledge, &outcome.additions)?;
        }
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        // The slides of the deck also cite the details that carry additions (the deck puts a screen slide after the
        // last slide that cites the idea of an addition).
        let mut lecture = figures["lecture"].clone();
        for (part, ideas) in [(0, ["drying", "maillard", "crack"].as_slice()), (1, ["shot"].as_slice())] {
            let cited = lecture["parts"][part]["slides"][0]["unit_ids"].as_array_mut().ok_or("the fixture lecture changed")?;
            cited.extend(ideas.iter().map(|id| json!(id)));
        }
        let piece = Piece {
            source,
            knowledge,
            presentation: figures["presentation"].clone(),
            lecture,
            folder,
            owned,
        };
        if variant != Variant::NoPictures {
            for (index, snippet) in track.iter().enumerate() {
                let id = snippet["id"].as_str().unwrap_or_default();
                let rows = rows_of(snippet);
                let drawn: Vec<Row> = rows.iter().map(|(figure, struck_out)| Row { figure, struck_out: *struck_out }).collect();
                let bytes = slide_jpeg(640, 360, index as u64 + 1, &drawn, MARKER);
                crate::screen_frames::keep_bytes(&piece.folder, id, &bytes).map_err(|refusal| refusal.code().to_string())?;
            }
        }
        Ok(piece)
    }

    /// The records as the pipeline saves them, so that `share::deck_records` reads the piece from its folder.
    pub fn save(&self) -> Result<&Path, String> {
        for (name, value) in [("source.json", &self.source), ("knowledge.json", &self.knowledge), ("presentation.json", &self.presentation), ("lecture.json", &self.lecture)] {
            crate::pipeline::write_json(&self.folder.join(name), value).map_err(|error| error.to_string())?;
        }
        Ok(&self.folder)
    }

    /// The source record as a drawing gets it: with the frames of the additions.
    pub fn source_with_frames(&self) -> Value {
        let mut source = self.source.clone();
        crate::screen_frames::attach(&mut source, &self.folder, &self.knowledge);
        source
    }

    /// The lecture deck, drawn the way the pipeline draws it (the frames are attached, as in every drawing).
    pub fn deck(&self, phone: bool, editable: bool, theme: &str) -> Result<String, String> {
        crate::renderer::lecture_page(&self.source_with_frames(), &self.knowledge, &self.lecture, None, theme, phone, editable)
    }

    /// The study page, drawn the way the pipeline draws it, written to `output`.
    pub fn render_page(&self, output: &Path) -> Result<PathBuf, String> {
        crate::renderer::render_page(&self.source_with_frames(), &self.knowledge, &self.presentation, output, None)
    }
}

#[cfg(feature = "test-fixtures")]
/// A finished piece in the library (the browser-test route `POST /api/_test/screen-piece`): a job, its saved
/// records, the frames of its additions in its folder, its page and its generation. The piece is drawn from its
/// records the way the pipeline draws it, so the app reader shows what a real piece would show.
pub async fn publish_piece(pool: &sqlx::SqlitePool, storage: &Path, variant: Variant, language: &str, deck: bool) -> Result<(String, String), String> {
    let spec: Value = serde_json::from_str(SPEC).map_err(|error| error.to_string())?;
    let video_id = spec["figures"]["source"]["video_id"].as_str().unwrap_or("L_Guz73e6fw").to_string();
    let title = format!("Screen additions fixture ({variant:?}, {language}{})", if deck { ", deck" } else { "" });
    let input = json!({
        "kind": "youtube", "video_id": video_id, "url": format!("https://www.youtube.com/watch?v={video_id}"),
        "title": title, "preferences": crate::load_settings(Some(pool)).await,
    });
    let job_id = crate::create_job_row(pool, &input, "queued").await.map_err(|error| error.to_string())?;
    let folder = crate::artifact_dir(storage, &job_id).ok_or("the job id is not valid")?;
    let piece = Piece::build(&spec, variant, language, folder.clone(), false)?;
    piece.save()?;
    let publish = json!({"source_id": "screen-additions-fixture", "title": title, "summary": "Invented text and drawn frames, for the display tests."});
    if deck {
        // A lecture deck: the saved deck page, and a generation that says so, as the pipeline publishes it.
        let page = piece.deck(false, false, "forest")?;
        crate::renderer::write_page(&folder.join("lecture.html"), &page)?;
        let metadata = json!({"source_id": "screen-additions-fixture", "title": title, "summary": publish["summary"], "output_format": "lecture", "slide_theme": "forest", "provider_name": "Test fixture"});
        let generation_id = crate::random_hex(16);
        let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
            .bind(&generation_id).bind(&job_id).bind("screen-additions-fixture").bind(&title).bind(publish["summary"].as_str().unwrap_or_default())
            .bind(language).bind("codex").bind("").bind(Path::new("jobs").join(&job_id).join("lecture.html").to_string_lossy().to_string())
            .bind(crate::pyjson::dumps_compact(&metadata)).bind(crate::utcnow())
            .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
        sqlx::query("UPDATE jobs SET state='complete',generation_id=?,progress=?,error=NULL,lease_owner=NULL,lease_until=NULL,updated_at=? WHERE id=?")
            .bind(&generation_id).bind(crate::pyjson::dumps_compact(&json!({"stage": "complete", "message": "Your slides are ready."}))).bind(crate::utcnow()).bind(&job_id)
            .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
        transaction.commit().await.map_err(|error| error.to_string())?;
        return Ok((job_id, generation_id));
    }
    piece.render_page(&folder.join("page.html"))?;
    crate::test_seed::publish_generation(pool, &job_id, &input, &publish).await?;
    let row = sqlx::query("SELECT id FROM generations WHERE job_id=?").bind(&job_id).fetch_one(pool).await.map_err(|error| error.to_string())?;
    use sqlx::Row;
    Ok((job_id, row.get("id")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(piece: &Piece) -> String {
        let output = piece.folder.join("page.html");
        piece.render_page(&output).expect("the page is drawn");
        std::fs::read_to_string(output).unwrap()
    }

    fn additions_of(piece: &Piece) -> Vec<Value> {
        piece.knowledge["screen_additions"].as_array().cloned().unwrap_or_default()
    }

    /// The fixture is what the real checks store: a detail with its items, a detail with a difference of
    /// the speech and the slide, a new idea and an evidence entry. The struck-out line and the doubtful line
    /// are cited by the AI in the answers and refused by the checks.
    #[test]
    fn the_fixture_stores_what_the_checks_allow_and_refuses_the_struck_out_and_the_doubtful_line() {
        let piece = Piece::new(Variant::Full, "vi").unwrap();
        let stored = additions_of(&piece);
        let kinds: Vec<(&str, &str, &str)> = stored.iter().map(|a| (a["kind"].as_str().unwrap(), a["unit_id"].as_str().unwrap(), a["screen_id"].as_str().unwrap())).collect();
        assert_eq!(kinds, vec![
            ("detail", "drying", "screen-000001"),
            ("detail", "shot", "screen-000002"),
            ("new_idea", "maillard", "screen-000003"),
            ("evidence", "charge", "screen-000004"),
            ("detail", "pressure", "screen-000005"),
            ("detail", "crack", "screen-000006"),
        ]);
        assert_eq!(stored[0]["item_indexes"], json!([0, 1, 4]));
        assert_eq!(stored[1]["differences"].as_array().unwrap().len(), 1, "37 g against the 36 g of the idea");
        assert_eq!(stored[1]["differences"][0]["caption"]["value"], "36");
        assert_eq!(stored[1]["differences"][0]["screen"]["value"], "37");
        assert_eq!(stored[4]["differences"][0]["caption"]["value"], "9", "9 bar in the speech, 8 bar on the slide");
        assert_eq!(stored[4]["differences"][0]["screen"]["value"], "8");
        assert_eq!(stored[2]["title"], "Nứt lần 1");
        assert_eq!(stored[2]["idea_kind"], "from the screen");
        assert!(crate::models::validate_bundle(&piece.source, &piece.knowledge, &piece.presentation).is_ok());
    }

    /// AC-F5: a line that the slide strikes out (here "Bù lỗ") is never shown as a statement. The AI cites it in
    /// the answers; the checks refuse it; and no page, deck or stored addition holds its text.
    #[test]
    fn a_struck_out_line_is_in_no_output() {
        let piece = Piece::new(Variant::Full, "vi").unwrap();
        let track = piece.source["screen_snippets"][0]["items"].as_array().unwrap();
        assert!(track.iter().any(|item| item["text"] == "Bù lỗ" && item["struck_out"] == json!(true)), "the drawn slide has the struck-out line");
        let saved = serde_json::to_string(&piece.knowledge).unwrap();
        assert!(!saved.contains("Bù lỗ") && !saved.contains("Nhiệt độ sấy"), "no stored addition has them");
        let html = page(&piece);
        assert!(!html.contains("Bù lỗ") && !html.contains("Nhiệt độ sấy"), "the page has neither");
        let source = piece.source_with_frames();
        for (phone, editable) in [(false, false), (true, false), (false, true)] {
            let deck = crate::renderer::lecture_page(&source, &piece.knowledge, &piece.lecture, None, "forest", phone, editable).unwrap();
            assert!(!deck.contains("Bù lỗ") && !deck.contains("Nhiệt độ sấy"), "the deck has neither (phone={phone} editable={editable})");
        }
        // Citing the line is refused by name, not by chance.
        let outcome = additions::build(&piece.source, &Piece::new(Variant::Plain, "vi").unwrap().knowledge, &[json!({"additions": [add("detail", "drying", "screen-000001", &[2])]})]);
        assert!(outcome.additions.is_empty() && outcome.counts.dropped.contains_key(additions::RULE_NOT_CITABLE), "{:?}", outcome.counts);
    }

    #[test]
    fn the_page_carries_each_cited_frame_once_in_its_data_and_nothing_else_of_the_track() {
        let piece = Piece::new(Variant::Full, "en").unwrap();
        let html = page(&piece);
        let cited = crate::screen_frames::cited(&piece.knowledge);
        assert_eq!(cited.len(), 6);
        assert_eq!(html.matches("data:image/jpeg;base64,").count(), cited.len(), "one picture for each cited frame");
        for id in &cited {
            let bytes = std::fs::read(crate::screen_frames::frame_path(&piece.folder, id).unwrap()).unwrap();
            assert_eq!(html.matches(&crate::renderer::base64(&bytes)).count(), 1, "{id} is in the page once");
        }
        assert!(!html.contains("screen_snippets") && !html.contains("screen_frames"), "neither the track nor the carrier key");
        assert!(html.contains("<style>") && html.contains(".screen-add{"), "the code and the style come with the additions");
    }

    #[test]
    fn a_piece_without_additions_is_drawn_exactly_as_before_whatever_is_in_its_folder() {
        let plain = Piece::new(Variant::Plain, "vi").unwrap();
        let before = page(&plain);
        // A stray frame in the folder of a piece that has no addition is not carried.
        crate::screen_frames::keep_bytes(&plain.folder, "screen-000001", &crate::test_pictures::slide_jpeg(64, 64, 1, &[], b"")).unwrap();
        let after = page(&plain);
        assert!(before == after);
        assert!(!after.contains("data:image/jpeg") && !after.contains("screen-add") && !after.contains("\"screen\": {"));
        // And the same records without the code of this task: the scripts of the page are the old ones.
        assert_eq!(after.matches("<script").count(), 3);
    }

    #[test]
    fn an_addition_whose_frame_is_not_kept_is_in_the_page_without_a_picture() {
        let piece = Piece::new(Variant::NoPictures, "vi").unwrap();
        let html = page(&piece);
        assert!(!html.contains("data:image/jpeg"));
        assert!(html.contains("\"frames\": {}"), "the data says that no frame is kept");
        assert_eq!(html.matches("<script").count(), 4, "the page script and the screen script, no more");
    }

    /// Every stored string is data. In the page data it is escaped for a script block; in the fallback it is escaped as
    /// text; no stored text opens a tag, a script, a style or an attribute.
    #[test]
    fn hostile_text_stays_inert_in_the_page_html() {
        let piece = Piece::new(Variant::Hostile, "vi").unwrap();
        let stored = additions_of(&piece);
        assert_eq!(stored.len(), 2, "{:?}", piece.knowledge["screen_additions"]);
        let html = page(&piece);
        let full = page(&Piece::new(Variant::Full, "vi").unwrap());
        assert_eq!(html.matches("<script").count(), full.matches("<script").count(), "no stored text adds a script");
        assert_eq!(html.matches("<style").count(), full.matches("<style").count(), "no stored text adds a style");
        for raw in ["<img src=x", "<svg onload", "<h1>Tiêu đề", "</style><style>", "<script>window.__pwned", "</script><script>window.__pwned"] {
            assert!(!html.contains(raw), "{raw} is in the page as markup");
        }
        // As escaped text in the fallback, and as \u003c in the data.
        assert!(html.contains("&lt;img src=x onerror=&quot;window.__pwned=1&quot;&gt;"));
        // In the data of the page every "<" is \u003c, so no stored text can close the script or open a tag in it.
        assert!(html.contains("\\u003cimg src=x onerror=\\\"window.__pwned=1\\\"> &amp; \\u003cb>"), "escaped in the page data");
        assert!(html.contains("\\u003c/script>\\u003cscript>window.__pwned=7"), "a closing script tag in a text is escaped in the data");
        assert!(html.contains("javascript:window.__pwned=4"), "the text is shown as it is stored");
        assert!(!html.contains("href=\"javascript:"), "no link is made from a stored string");
    }

    // ---- looks: the block uses the tokens of the page, and the pairs it uses keep their contrast ----

    fn rgb(hex: &str) -> [f64; 3] {
        let hex = hex.trim_start_matches('#');
        let hex = if hex.len() == 3 { hex.chars().flat_map(|digit| [digit, digit]).collect() } else { hex.to_string() };
        let channel = |at: usize| i64::from_str_radix(&hex[at..at + 2], 16).unwrap() as f64 / 255.0;
        [channel(0), channel(2), channel(4)]
    }

    fn luminance(colour: [f64; 3]) -> f64 {
        let linear = |value: f64| if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) };
        0.2126 * linear(colour[0]) + 0.7152 * linear(colour[1]) + 0.0722 * linear(colour[2])
    }

    fn contrast(first: &str, second: &str) -> f64 {
        let (a, b) = (luminance(rgb(first)), luminance(rgb(second)));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The `--name:#value` pairs of the declaration block that starts with `selector{`.
    fn tokens(css: &str, selector: &str) -> std::collections::HashMap<String, String> {
        let start = css.find(&format!("{selector}{{")).expect("the selector is in reader.css") + selector.len() + 1;
        css[start..start + css[start..].find('}').unwrap()]
            .split(';')
            .filter_map(|declaration| declaration.split_once(':'))
            .filter(|(name, value)| name.trim().starts_with("--") && value.trim().starts_with('#'))
            .map(|(name, value)| (name.trim().trim_start_matches("--").to_string(), value.trim().to_string()))
            .collect()
    }

    #[test]
    fn the_block_uses_only_the_tokens_of_the_page_and_they_keep_their_contrast_in_both_looks() {
        let reader = include_str!("../assets/reader/reader.css");
        let own = include_str!("../assets/reader/screen.css");
        // No colour of its own, except the dimming behind the enlarged frame.
        let literal = regex_lite_find(own);
        assert!(literal.is_empty(), "screen.css holds a colour that is not a token of the page: {literal:?}");
        let light = tokens(reader, ":root");
        let dark = tokens(reader, ":root[data-theme=dark]");
        for (look, set) in [("light", &light), ("dark", &dark)] {
            let mut least = f64::MAX;
            for text in ["ink", "muted", "accent"] {
                for ground in ["paper", "surface"] {
                    let ratio = contrast(&set[text], &set[ground]);
                    assert!(ratio >= 4.5, "{text} on {ground} in the {look} look is {ratio:.2}");
                    least = least.min(ratio);
                }
            }
            eprintln!("contrast {look}: lowest {least:.2}");
        }
        // The quiet text (evidence, labels, notes, captions) is the muted token; the main text is the ink token.
        for rule in [".screen-add.screen-evidence{", ".screen-label{", ".screen-qualifier{", ".screen-frame figcaption{", ".screen-noframe{"] {
            let body = &own[own.find(rule).unwrap_or_else(|| panic!("{rule} is not in screen.css"))..];
            assert!(body[..body.find('}').unwrap()].contains("var(--muted)"), "{rule} is not muted");
        }
    }

    /// The colour literals (hex or rgb) of a style sheet, except the dimming of the backdrop.
    fn regex_lite_find(css: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (at, _) in css.match_indices('#') {
            let word: String = css[at + 1..].chars().take_while(char::is_ascii_hexdigit).collect();
            if matches!(word.len(), 3 | 4 | 6 | 8) {
                found.push(format!("#{word}"));
            }
        }
        for (at, _) in css.match_indices("rgb") {
            if !css[at..].starts_with("rgb(0 0 0 / .6)") {
                found.push(css[at..(at + 16).min(css.len())].to_string());
            }
        }
        found
    }

    // ---- editing a deck, changing its look, sharing it: the additions and their frames stay (point 8) ----

    /// A saved deck in a temporary library: `root/jobs/<id>/` with the records of the Full piece, its frames and its
    /// deck page. The generation is the record the edit functions take.
    struct SavedDeck {
        root: std::path::PathBuf,
        folder: std::path::PathBuf,
        generation: Value,
        _piece: Piece,
    }

    impl Drop for SavedDeck {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn saved_deck() -> SavedDeck {
        let root = std::env::temp_dir().join(format!("distill-screen-deck-{}", crate::random_hex(8)));
        let id = crate::random_hex(16);
        let folder = root.join("jobs").join(&id);
        let spec: Value = serde_json::from_str(SPEC).unwrap();
        let piece = Piece::build(&spec, Variant::Full, "vi", folder.clone(), false).unwrap();
        piece.save().unwrap();
        let (source, knowledge, lecture, figures) = crate::share::deck_records(&folder).unwrap();
        let deck = folder.join("lecture.html");
        let page = crate::renderer::lecture_page(&source, &knowledge, &lecture, figures.as_ref(), "forest", false, false).unwrap();
        crate::renderer::write_page(&deck, &page).unwrap();
        let generation = json!({"id": "g1", "page_path": format!("jobs/{id}/lecture.html"), "metadata": {"slide_theme": "forest"}});
        SavedDeck { root, folder, generation, _piece: piece }
    }

    fn frame_files(folder: &Path) -> Vec<(String, Vec<u8>)> {
        let mut found: Vec<(String, Vec<u8>)> = std::fs::read_dir(folder.join("screen"))
            .map(|entries| entries.flatten().map(|entry| (entry.file_name().to_string_lossy().to_string(), std::fs::read(entry.path()).unwrap())).collect())
            .unwrap_or_default();
        found.sort();
        found
    }

    fn stored_additions(folder: &Path) -> String {
        let knowledge: Value = serde_json::from_slice(&std::fs::read(folder.join("knowledge.json")).unwrap()).unwrap();
        serde_json::to_string(&knowledge["screen_additions"]).unwrap()
    }

    /// A slide text edit, a chapter title edit, an undo, a look change of the drawing and the phone copy: every one of
    /// them reads the piece from its folder and draws it again, so none of them may drop, reorder or change an
    /// addition, and none of them may lose or touch a frame.
    #[tokio::test]
    async fn editing_a_deck_keeps_the_additions_in_order_and_the_frames_untouched() {
        let deck = saved_deck();
        let before = stored_additions(&deck.folder);
        let frames = frame_files(&deck.folder);
        assert_eq!(frames.len(), 6);
        assert!(before.contains("screen_add_0006"));
        let pending = crate::deck_edits::Pending::default();
        // 1. A text edit of a slide (lecture.json changes; the deck is drawn again).
        let version = crate::deck_edits::records_version(&deck.folder).unwrap();
        let change = json!({"field": "parts.0.slides.0.title", "span": "", "text": "Tiêu đề mới của slide"});
        crate::deck_edits::save_edits(None, &deck.root, &deck.generation, &version, &[change], &pending).await.unwrap();
        assert_eq!(stored_additions(&deck.folder), before, "after a slide edit");
        // 2. A chapter title edit (knowledge.json is written again).
        let version = crate::deck_edits::records_version(&deck.folder).unwrap();
        let change = json!({"field": "chapters.0.title", "span": "", "text": "Tên chương mới"});
        crate::deck_edits::save_edits(None, &deck.root, &deck.generation, &version, &[change], &pending).await.unwrap();
        assert_eq!(stored_additions(&deck.folder), before, "after a chapter title edit (knowledge.json written)");
        assert!(std::fs::read_to_string(deck.folder.join("knowledge.json")).unwrap().contains("Tên chương mới"));
        // 3. A structure edit with undo, which restores titles and writes knowledge.json again.
        let version = crate::deck_edits::records_version(&deck.folder).unwrap();
        crate::deck_structure::structure(None, &deck.root, &deck.generation, &version, &[], &pending, &json!({"type": "undo"})).await.unwrap();
        assert_eq!(stored_additions(&deck.folder), before, "after undo");
        let version = crate::deck_edits::records_version(&deck.folder).unwrap();
        crate::deck_structure::structure(None, &deck.root, &deck.generation, &version, &[], &pending, &json!({"type": "duplicate", "slide": [0, 0]})).await.unwrap();
        assert_eq!(stored_additions(&deck.folder), before, "after a slide is duplicated");
        // 4. The phone copy, drawn from the records.
        let phone = crate::share::render_phone(None, &deck.root, &deck.generation).await.unwrap();
        assert!(phone.is_file());
        assert_eq!(stored_additions(&deck.folder), before, "after the phone copy");
        assert!(frame_files(&deck.folder) == frames, "the frames are the same files, byte for byte");
        // 5. What the editor reads: the records of the piece carry the frames in memory only.
        let (source, knowledge, _, _) = crate::share::deck_records(&deck.folder).unwrap();
        assert_eq!(source[crate::screen_frames::FRAMES_KEY].as_object().unwrap().len(), 6);
        assert_eq!(knowledge["screen_additions"].as_array().unwrap().len(), 6);
        assert!(!std::fs::read_to_string(deck.folder.join("source.json")).unwrap().contains(crate::screen_frames::FRAMES_KEY), "the carrier key is never saved");
    }

    /// The saved page of a piece (what the export serves and what the app reader shows) carries its frames inside
    /// it, so an exported file shows them with no other file; the frames are not read from a path or a link.
    #[test]
    fn an_exported_page_carries_its_frames_inside_and_links_to_no_file() {
        let piece = Piece::new(Variant::Full, "vi").unwrap();
        let html = page(&piece);
        for id in crate::screen_frames::cited(&piece.knowledge) {
            assert!(!html.contains(&format!("{id}.jpg")), "no path to {id}");
        }
        assert!(!html.contains("screen/") && !html.contains("src=\"http") && !html.contains("src=\"file"), "no picture is loaded from a path or a link");
        assert_eq!(html.matches("data:image/jpeg;base64,").count(), 6);
    }

    // ---- the lecture deck: a screen slide after the slide of its idea (task F5, behaviour 5) ----

    fn deck_of(piece: &Piece, phone: bool, editable: bool) -> String {
        crate::renderer::lecture_page(&piece.source_with_frames(), &piece.knowledge, &piece.lecture, None, "forest", phone, editable).unwrap()
    }

    /// The slides of a drawn deck as `(kind, title)`, in order.
    fn slides_of(deck: &str) -> Vec<(String, String)> {
        deck.split(r#"<article class="slide-frame""#)
            .skip(1)
            .map(|frame| {
                let kind = frame[frame.find("class=\"slide kind-").unwrap() + 18..].split([' ', '"']).next().unwrap().to_string();
                let title = frame.split("aria-label=\"").nth(1).unwrap().split_once(": ").map(|(_, rest)| rest.split('"').next().unwrap_or_default().to_string()).unwrap_or_default();
                (kind, title)
            })
            .collect()
    }

    /// The HTML of the nth slide of a kind.
    fn screen_slide(deck: &str, nth: usize) -> String {
        deck.split(r#"<article class="slide-frame""#).skip(1).filter(|frame| frame.contains("class=\"slide kind-screen")).nth(nth).expect("a screen slide").to_string()
    }

    #[test]
    fn a_qualifying_addition_gets_a_slide_right_after_the_slide_of_its_idea_and_evidence_changes_nothing() {
        let full = Piece::new(Variant::Full, "vi").unwrap();
        let plain_deck = slides_of(&deck_of(&Piece::new(Variant::Plain, "vi").unwrap(), false, false));
        let deck = slides_of(&deck_of(&full, false, false));
        let screens: Vec<&(String, String)> = deck.iter().filter(|(kind, _)| kind == "screen").collect();
        // Five of the six additions are details or new ideas from a table or a big number; the sixth is evidence.
        assert_eq!(screens.len(), 5, "{deck:?}");
        let without: Vec<&(String, String)> = deck.iter().filter(|(kind, _)| kind != "screen").collect();
        assert_eq!(without, plain_deck.iter().collect::<Vec<_>>(), "no other slide changed, moved or went");
        // Each follows the last slide that cites its idea, in the order of the stored additions.
        let order: Vec<&str> = deck.iter().map(|(kind, title)| if kind == "screen" { "screen" } else if title == "Nhiệt đến hạt theo ba đường" { "heat" } else if title == "Áp suất và dòng nước" { "pressure" } else { "other" }).collect();
        let at = |name: &str| order.iter().position(|item| *item == name).unwrap();
        assert_eq!(&order[at("heat") + 1..at("heat") + 4], ["screen", "screen", "screen"], "after the heat slide: drying, the new idea, crack");
        assert_eq!(&order[at("pressure") + 1..at("pressure") + 3], ["screen", "screen"], "after the pressure slide: a shot, pressure");
        let titles: Vec<&str> = screens.iter().map(|(_, title)| title.as_str()).collect();
        assert_eq!(titles, ["Giai đoạn sấy", "Nứt lần 1", "Áp suất trong hạt và nứt lần 1", "Một shot 36 g trong 28 giây", "Áp suất 9 bar"]);
    }

    #[test]
    fn the_screen_slide_has_the_label_the_frame_and_the_printed_figures_as_text() {
        let piece = Piece::new(Variant::Full, "en").unwrap();
        let deck = deck_of(&piece, false, false);
        let drying = screen_slide(&deck, 0);
        assert!(drying.contains("From the screen, 1:02"), "the label with its time");
        assert!(drying.contains("data:image/jpeg;base64,"), "the whole frame");
        assert!(drying.contains("alt=\"Original frame at 1:02\""));
        assert!(drying.contains("watch?v=L_Guz73e6fw&amp;t=62s"), "the time links to that second of the video");
        // The cited lines, as stored: label, printed text, qualifiers.
        for printed in ["Độ ẩm đầu vào", "11%", "Độ ẩm sau sấy", "2%", "theo mẻ thử", "Thời gian sấy", "4 phút"] {
            assert!(drying.contains(printed), "{printed}");
        }
        // The slide of the vi piece says it in Vietnamese.
        let vi = deck_of(&Piece::new(Variant::Full, "vi").unwrap(), false, false);
        assert!(screen_slide(&vi, 0).contains("Từ màn hình, 1:02") && screen_slide(&vi, 0).contains("Khung hình gốc tại 1:02"));
        // The presenter is told that the text can hold mistakes, and where to check it.
        assert!(drying.contains("can hold mistakes") && drying.contains("Check it against the frame"));
    }

    /// Decision F4: a table is drawn as a table only when every cell is among the stored items; a chart is never
    /// drawn from read values; a big number is its printed text.
    #[test]
    fn a_table_is_redrawn_only_when_every_cell_is_stored_and_a_chart_never() {
        let deck = deck_of(&Piece::new(Variant::Full, "vi").unwrap(), false, false);
        let drying = screen_slide(&deck, 0);
        assert!(drying.contains("screen-slide-list") && !drying.contains("<table"), "the frame is the table: the cited lines are a list");
        let big = screen_slide(&deck, 1);
        assert!(big.contains("screen-slide-big") && big.contains("9,5 phút") && !big.contains("<table"));
        let shot = screen_slide(&deck, 3);
        assert!(shot.contains("<table class=\"screen-slide-table\">") && shot.contains("37 g") && shot.contains("1:2") && shot.contains("±5%"));
        for slide in (0..5).map(|nth| screen_slide(&deck, nth)) {
            for drawn in ["<svg", "<canvas", "fig-chart", "echarts", "<polyline", "<path"] {
                assert!(!slide.contains(drawn), "a screen slide never draws a chart ({drawn})");
            }
        }
        // A chart snippet is a list beside its frame, never a drawn chart.
        let mut piece = Piece::new(Variant::Full, "vi").unwrap();
        piece.source["screen_snippets"][1]["kind"] = json!("chart");
        let chart = screen_slide(&deck_of(&piece, false, false), 3);
        assert!(chart.contains("screen-slide-list") && !chart.contains("<table") && !chart.contains("<svg"));
    }

    #[test]
    fn a_difference_is_on_the_slide_in_neutral_words_with_both_times() {
        let deck = deck_of(&Piece::new(Variant::Full, "en").unwrap(), false, false);
        let shot = screen_slide(&deck, 3);
        assert!(shot.contains("Lượng nước: The speaker says 36 g at 7:00; the slide prints 37 g at 7:04."), "{shot}");
        let note = shot.split("<p class=\"screen-slide-note\">").nth(1).unwrap().split("</p>").next().unwrap();
        assert!(!note.contains("wrong") && !note.contains("correct") && !note.contains("right") && !note.contains("error"), "no verdict: {note}");
        // The record of the idea is not changed by it.
        assert!(deck.contains("36 g"));
    }

    #[test]
    fn a_snippet_of_another_kind_and_an_addition_without_a_frame_get_no_slide() {
        let mut piece = Piece::new(Variant::Full, "vi").unwrap();
        piece.source["screen_snippets"][4]["kind"] = json!("text");
        assert_eq!(slides_of(&deck_of(&piece, false, false)).iter().filter(|(kind, _)| kind == "screen").count(), 4, "a text snippet is not a slide");
        let no_pictures = Piece::new(Variant::NoPictures, "vi").unwrap();
        assert_eq!(slides_of(&deck_of(&no_pictures, false, false)).iter().filter(|(kind, _)| kind == "screen").count(), 0, "text without its frame stays on the page");
        // The page still shows it, with the note.
        assert_eq!(page(&no_pictures).matches("\"frames\": {}").count(), 1);
    }

    #[test]
    fn what_does_not_fit_is_left_off_the_deck_and_the_deck_holds_a_limited_number() {
        let mut piece = Piece::new(Variant::Full, "vi").unwrap();
        // One addition with a very long printed line: off the deck (the page still has it).
        piece.knowledge["screen_additions"][0]["items"][0]["text"] = json!("rất dài ".repeat(60));
        let deck = deck_of(&piece, false, false);
        assert_eq!(slides_of(&deck).iter().filter(|(kind, _)| kind == "screen").count(), 4);
        assert!(!deck.contains("rất dài rất dài"));
        // Many additions: at most MAX_SLIDES screen slides.
        let mut piece = Piece::new(Variant::Full, "vi").unwrap();
        let one = piece.knowledge["screen_additions"][1].clone();
        let list = piece.knowledge["screen_additions"].as_array_mut().unwrap();
        for _ in 0..20 {
            list.push(one.clone());
        }
        let count = slides_of(&deck_of(&piece, false, false)).iter().filter(|(kind, _)| kind == "screen").count();
        assert_eq!(count, crate::screen_slides::MAX_SLIDES);
    }

    #[test]
    fn hostile_text_stays_inert_on_the_deck() {
        let piece = Piece::new(Variant::Hostile, "vi").unwrap();
        for (phone, editable) in [(false, false), (true, false), (false, true)] {
            let deck = deck_of(&piece, phone, editable);
            let screens = deck.matches("class=\"slide kind-screen").count();
            assert_eq!(screens, 1, "the hostile table is too long for a slide, the big number fits (phone={phone} editable={editable})");
            let plain = deck_of(&Piece::new(Variant::Plain, "vi").unwrap(), phone, editable);
            assert_eq!(deck.matches("<script").count(), plain.matches("<script").count(), "no stored text adds a script");
            for raw in ["<img src=x", "<svg onload", "<h1>", "<b>đậm", "</style><style>body", "<script>window.__pwned", "onerror=\"window"] {
                assert!(!deck.contains(raw), "{raw} is in the deck as markup");
            }
            assert!(!deck.contains("href=\"javascript:") && !deck.contains("href=\"data:"));
            let slide = screen_slide(&deck, 0);
            assert_eq!(slide.matches("<img").count(), 1, "the frame is the only picture");
            assert!(slide.contains("&lt;/style&gt;&lt;style&gt;body{display:none}&lt;/style&gt;"), "the printed heading is escaped text");
        }
    }

    /// The hostile table is too long for a slide and is left off; shortened, it fits, and then every stored text of it
    /// (label, printed text, qualifier, difference) is escaped text on the slide too.
    #[test]
    fn hostile_text_that_fits_a_slide_is_escaped_in_every_cell() {
        let mut piece = Piece::new(Variant::Hostile, "vi").unwrap();
        let items = piece.knowledge["screen_additions"][0]["items"].as_array().unwrap().clone();
        piece.knowledge["screen_additions"][0]["items"] = json!([items[0].clone(), items[2].clone()]);
        piece.knowledge["screen_additions"][0]["items"][1]["text"] = json!("</td></tr></table><img src=y onerror=alert(1)>");
        let deck = deck_of(&piece, false, false);
        assert_eq!(deck.matches("class=\"slide kind-screen").count(), 2);
        let slide = screen_slide(&deck, 1);
        assert!(slide.contains("&lt;/td&gt;&lt;/tr&gt;&lt;/table&gt;&lt;img src=y onerror=alert(1)&gt;"), "{}", &slide[..slide.len().min(3000)]);
        assert!(slide.contains("&lt;script&gt;window.__pwned=2&lt;/script&gt;") && slide.contains("&lt;/script&gt;&lt;script&gt;window.__pwned=7&lt;/script&gt;"));
        assert_eq!(slide.matches("<img").count(), 1);
        assert_eq!(slide.matches("<table").count() + slide.matches("<ul").count(), 1, "one list of the lines, no table opened by a text");
        assert!(!slide.contains("<script") && !slide.contains("onerror=alert(1)>"));
    }

    #[test]
    fn the_editor_and_the_phone_copy_keep_their_places_and_carry_the_frames() {
        let piece = Piece::new(Variant::Full, "vi").unwrap();
        let plain = Piece::new(Variant::Plain, "vi").unwrap();
        let places = |deck: &str| -> Vec<String> { deck.match_indices(" data-slide=\"").map(|(at, found)| deck[at + found.len()..].split('"').next().unwrap().to_string()).collect() };
        for (phone, editable) in [(false, false), (true, false), (false, true)] {
            let (with, without) = (deck_of(&piece, phone, editable), deck_of(&plain, phone, editable));
            assert_eq!(places(&with), places(&without), "every authored slide keeps its place (phone={phone} editable={editable})");
            assert_eq!(with.matches("data:image/jpeg;base64,").count(), 5, "five frames, one on each screen slide");
        }
        // The editor offers its insert points on the same places, and none on a screen slide.
        let edit = deck_of(&piece, false, true);
        let points = crate::deck_edits::insert_points(&edit, &piece.lecture);
        let plain_points = crate::deck_edits::insert_points(&deck_of(&plain, false, true), &plain.lecture);
        let places_of = |points: &serde_json::Map<String, Value>| -> Vec<Value> { points.values().cloned().collect() };
        assert_eq!(places_of(&points), places_of(&plain_points));
        assert!(!screen_slide(&edit, 0).contains(" data-slide="), "a screen slide is not an editable slide");
        assert!(!screen_slide(&edit, 0).contains("data-field"), "none of its text is editable");
    }

    #[test]
    fn a_deck_with_screen_slides_is_still_one_page_with_no_external_request() {
        let deck = deck_of(&Piece::new(Variant::Full, "vi").unwrap(), false, false);
        assert!(!deck.contains("src=\"http") && !deck.contains("url(http") && !deck.contains("@import"));
        assert!(deck.contains(".screen-slide{"), "the style comes with the slides");
        let plain = deck_of(&Piece::new(Variant::Plain, "vi").unwrap(), false, false);
        assert!(!plain.contains("screen-slide") && !plain.contains("kind-screen"), "a deck without them has no trace of them");
        // The PDF and PNG export read the saved page: each screen slide is one more page of it, with its frame.
        assert_eq!(crate::slide_export::slide_count(&deck), crate::slide_export::slide_count(&plain) + 5);
    }
}
