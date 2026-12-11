//! A lecture deck that holds pictures, for tests and for the browser-test pages (task I1 of change
//! `ai-illustrations`). The pictures are the three drawings of the probe (our own model output, in
//! `testdata/pictures`) and JPEGs drawn by code (`test_pictures`); nothing is cut from another source.
//!
//! The deck is made the way the app makes one: the pictures are stored in a folder by `pictures::store` (so they
//! pass the real checks), the slides name them by id, and the pictures are attached for the drawing by
//! `pictures::attach`. No model is called.
//!
//! This module exists only in test builds and in builds with the `test-fixtures` feature.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::pictures::{self, Meta, Style, PICTURES_KEY};
use crate::test_pictures::{slide_jpeg, Row};

pub const SPEC: &str = include_str!("../../tests_app/fixtures/spec-pages.json");
pub const COVER: &str = include_str!("testdata/pictures/forest-cover.svg");
pub const IDEA: &str = include_str!("testdata/pictures/forest-idea.svg");
pub const CHAPTER: &str = include_str!("testdata/pictures/navy-chapter.svg");
/// A drawing that tries to run a script; the checks refuse it, so a test plants it by writing the file by hand.
pub const HOSTILE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><script>window.__pwned=1</script><rect width="9" height="9" fill="red"/></svg>"##;

pub struct PictureDeck {
    pub source: Value,
    pub knowledge: Value,
    pub lecture: Value,
    /// The folder of the piece; the pictures are in its `pictures` folder. A folder that the deck made in the
    /// temporary folder goes with the deck; the folder of a piece in a library stays.
    pub folder: PathBuf,
    owned: bool,
}

impl Drop for PictureDeck {
    fn drop(&mut self) {
        if self.owned {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }
}

fn meta() -> Meta {
    Meta {
        provider: "test".into(),
        model: "drawn by code".into(),
        instruction: "a drawing for the display tests".into(),
        made_at: "2026-12-10T00:00:00Z".into(),
        cost: None,
    }
}

/// A realistic picture: a JPEG drawn by code, different for each `seed`.
pub fn realistic(seed: u64) -> Vec<u8> {
    slide_jpeg(640, 360, seed + 1, &[Row { figure: "42", struck_out: false }, Row { figure: "7:30", struck_out: false }], b"")
}

impl PictureDeck {
    /// The deck of the variants of `spec-pages.json`, in `language`, whose slides at `places` (part, slide) hold
    /// pictures of `styles` in turn (the illustrations alternate between the drawings of the probe).
    pub fn variants(language: &str, places: &[(usize, usize)], styles: &[Style]) -> Result<PictureDeck, String> {
        let spec: Value = serde_json::from_str(SPEC).map_err(|error| error.to_string())?;
        let variants = &spec["variants"];
        Self::build(&variants["source"], &variants["knowledge"], &variants["decks"][0]["lecture"], language, places, styles)
    }

    /// A deck of any records. Slides at `places` that hold up to four points become picture slides.
    pub fn build(
        source: &Value,
        knowledge: &Value,
        lecture: &Value,
        language: &str,
        places: &[(usize, usize)],
        styles: &[Style],
    ) -> Result<PictureDeck, String> {
        let folder = std::env::temp_dir().join(format!("distill-picture-deck-{}", crate::random_hex(8)));
        Self::build_in(folder, true, source, knowledge, lecture, language, places, styles)
    }

    /// The same, in `folder` (made if it is not there). `owned` says whether the folder goes with the deck.
    #[allow(clippy::too_many_arguments)]
    pub fn build_in(
        folder: PathBuf,
        owned: bool,
        source: &Value,
        knowledge: &Value,
        lecture: &Value,
        language: &str,
        places: &[(usize, usize)],
        styles: &[Style],
    ) -> Result<PictureDeck, String> {
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let mut deck = PictureDeck { source: source.clone(), knowledge: knowledge.clone(), lecture: lecture.clone(), folder, owned };
        deck.knowledge["language"] = json!(language);
        for (index, (part, slide)) in places.iter().enumerate() {
            let style = styles[index % styles.len()];
            let id = match style {
                Style::Illustration => {
                    let drawing = [COVER, IDEA, CHAPTER][index % 3];
                    pictures::store(&deck.folder, style, drawing.as_bytes(), &meta())
                }
                Style::Realistic => pictures::store(&deck.folder, style, &realistic(index as u64), &meta()),
            }
            .map_err(|error| format!("a picture was not stored: {error:?}"))?;
            let target = deck.lecture["parts"]
                .get_mut(*part)
                .and_then(|part| part["slides"].get_mut(*slide))
                .ok_or("a place is not in the deck")?;
            let held = target["points"].as_array().map_or(0, Vec::len);
            if held == 0 || held > crate::models::PICTURE_POINTS {
                return Err(format!("the slide {part}.{slide} holds {held} points, so it cannot take a picture"));
            }
            target["layout"] = json!(crate::models::PICTURE_LAYOUT);
            target["picture"] = json!(id);
        }
        crate::models::normalize_lecture_plan(&mut deck.lecture)?;
        deck.reattach();
        Ok(deck)
    }

    /// Takes the pictures that the slides name from the folder again, as a drawing of the saved piece does. A test
    /// that changes a file after the deck was made calls it to see what the drawing does then.
    pub fn reattach(&mut self) {
        if let Some(map) = self.source.as_object_mut() {
            map.shift_remove(PICTURES_KEY);
        }
        pictures::attach(&mut self.source, &self.folder, &self.lecture);
    }

    /// The deck page, drawn the way the app draws it.
    pub fn page(&self, theme: &str, phone: bool, editable: bool) -> Result<String, String> {
        crate::renderer::lecture_page(&self.source, &self.knowledge, &self.lecture, None, theme, phone, editable)
    }

    /// The path of the file of a picture (`pic-1`, `svg`).
    pub fn file(&self, id: &str, extension: &str) -> PathBuf {
        self.folder.join(pictures::DIR).join(format!("{id}.{extension}"))
    }
}

/// The places and styles of the deck of the library piece: two illustrations and one realistic picture.
pub const PIECE_PLACES: [(usize, usize); 3] = [(0, 0), (1, 0), (2, 0)];
pub const PIECE_STYLES: [Style; 3] = [Style::Illustration, Style::Illustration, Style::Realistic];

#[cfg(feature = "test-fixtures")]
/// A finished lecture piece in the library (the browser-test route `POST /api/_test/picture-piece`): a job, its saved
/// records, its pictures in its folder, its deck page and its generation. The deck is drawn from the saved records
/// the way the app draws it, so the reader and the editor show what a real piece with pictures would show.
pub async fn publish_piece(pool: &sqlx::SqlitePool, storage: &std::path::Path, language: &str) -> Result<(String, String), String> {
    let spec: Value = serde_json::from_str(SPEC).map_err(|error| error.to_string())?;
    let video_id = spec["figures"]["source"]["video_id"].as_str().unwrap_or("L_Guz73e6fw").to_string();
    let title = format!("Picture slides fixture ({language})");
    let input = json!({
        "kind": "youtube", "video_id": video_id, "url": format!("https://www.youtube.com/watch?v={video_id}"),
        "title": title, "preferences": crate::load_settings(Some(pool)).await,
    });
    let job_id = crate::create_job_row(pool, &input, "queued").await.map_err(|error| error.to_string())?;
    let folder = crate::artifact_dir(storage, &job_id).ok_or("the job id is not valid")?;
    let variants = &spec["variants"];
    let deck = PictureDeck::build_in(
        folder.clone(), false, &variants["source"], &variants["knowledge"], &variants["decks"][0]["lecture"], language,
        &PIECE_PLACES, &PIECE_STYLES,
    )?;
    for (name, value) in [("source.json", &deck.source), ("knowledge.json", &deck.knowledge), ("lecture.json", &deck.lecture)] {
        // The source is saved without the carrier of the pictures: it is only in memory.
        let mut saved = value.clone();
        if let Some(map) = saved.as_object_mut() {
            map.shift_remove(PICTURES_KEY);
        }
        crate::pipeline::write_json(&folder.join(name), &saved).map_err(|error| error.to_string())?;
    }
    let (source, knowledge, lecture, figures) = crate::share::deck_records(&folder)?;
    let page = crate::renderer::lecture_page(&source, &knowledge, &lecture, figures.as_ref(), "forest", false, false)?;
    crate::renderer::write_page(&folder.join("lecture.html"), &page)?;
    let summary = "Invented text and pictures drawn by code, for the display tests.";
    let metadata = json!({"source_id": "picture-slides-fixture", "title": title, "summary": summary, "output_format": "lecture", "slide_theme": "forest", "provider_name": "Test fixture"});
    let generation_id = crate::random_hex(16);
    let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO generations VALUES(?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&generation_id).bind(&job_id).bind("picture-slides-fixture").bind(&title).bind(summary)
        .bind(language).bind("codex").bind("").bind(std::path::Path::new("jobs").join(&job_id).join("lecture.html").to_string_lossy().to_string())
        .bind(crate::pyjson::dumps_compact(&metadata)).bind(crate::utcnow())
        .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    sqlx::query("UPDATE jobs SET state='complete',generation_id=?,progress=?,error=NULL,lease_owner=NULL,lease_until=NULL,updated_at=? WHERE id=?")
        .bind(&generation_id).bind(crate::pyjson::dumps_compact(&json!({"stage": "complete", "message": "Your slides are ready."}))).bind(crate::utcnow()).bind(&job_id)
        .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    transaction.commit().await.map_err(|error| error.to_string())?;
    Ok((job_id, generation_id))
}