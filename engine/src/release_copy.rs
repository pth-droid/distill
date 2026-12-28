//! The release copy of a piece (change `editor-finishing`, M4): what leaves the app without the marks of the work on it.
//!
//! It is drawn from the saved records at the moment of the export and is not kept. Two things are left out and nothing
//! else (owner decisions H1, H2 and H6): the foot mark "Added by the presenter" of a deck, and the review notes. Review notes
//! are the caveats of the source review ("Source review: ...") on ideas and connections, the line of a screen slide's
//! notes and of a page's screen addition about the software that read its text, and the label "Overview needs source
//! review" of a page. Two texts have other words (H7, H8): the empty cell of a comparison, and the sentence about added
//! slides on the limits slide. The reasons of the overview's review (H5), the status badges, the limitations and every other caveat stay: they tell
//! the reader how far to trust the piece.
//!
//! What makes a caveat a review note is in `note_labels::is_review_note`.

use std::collections::BTreeMap;
use std::path::Path;

use axum::extract::{Path as RoutePath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::note_labels::{is_review_note, page_records};
use crate::{deck_edits, detail_error, generation_export, generation_record, invalid_fields, missing, renderer, reviewed, share, with_custom_look, AppState};

pub const UNREADABLE: &str = "The records of this piece cannot be read again, so a release copy cannot be made.";

/// The reader's line that puts the label over the caveats of an uncertain overview, and the same without the label.
/// With no caveat left there is nothing to show, so there is no empty box.
pub(crate) const LABELLED: &str = "if(knowledge.main_conclusion_status==='uncertain'){const note=el('div','caveat');note.append(el('strong','',t('Overview needs source review','Cần kiểm tra toàn cảnh với nguồn')));";
pub(crate) const UNLABELLED: &str = "if(knowledge.main_conclusion_status==='uncertain'&&(knowledge.main_conclusion_caveats||[]).length){const note=el('div','caveat');";

/// The words of the page's scripts that a release copy says in another way (H6, H7), in both languages. The caption of an
/// original frame keeps its time and loses the line that asks to check the text; the cell of a comparison for an idea
/// without a condition says that and no more.
const REWORDED: [(&str, &str); 4] = [
    ("'. The text was read from this picture by software and can hold mistakes: check it here.'", "'.'"),
    ("'. Phần chữ do phần mềm đọc từ hình này và có thể sai: hãy đối chiếu tại đây.'", "'.'"),
    ("'No condition extracted; inspect source'", "'No condition stated'"),
    ("'Chưa trích xuất điều kiện; cần kiểm tra nguồn'", "'Không nêu điều kiện'"),
];

/// A script of the page (the reader's or that of the screen additions) as a release copy carries it.
pub fn page_script(script: &str) -> String {
    REWORDED.iter().fold(script.replacen(LABELLED, UNLABELLED, 1), |script, (usual, release)| script.replace(usual, release))
}

/// The sentence on the limits slide of a deck with added slides (H1, H8). The usual one speaks of slides marked as added.
pub fn added_sentence(vi: bool) -> &'static str {
    if vi {
        "Một số slide do người trình bày bổ sung và chưa được đối chiếu với nguồn."
    } else {
        "Some slides were added by the presenter and were not checked against the source."
    }
}

fn drop_notes(item: &mut Value, list: &str, status: &str) {
    let status = item.get(status).and_then(Value::as_str).map(str::to_string);
    if let Some(notes) = item.get_mut(list).and_then(Value::as_array_mut) {
        notes.retain(|note| !note.as_str().is_some_and(|note| is_review_note(note, status.as_deref())));
    }
}

/// The knowledge model without the review notes of its ideas and connections: what a deck's notes are drawn from.
pub fn without_idea_notes(knowledge: &Value) -> Value {
    let mut out = knowledge.clone();
    for field in ["units", "relationships"] {
        for item in out.get_mut(field).and_then(Value::as_array_mut).into_iter().flatten() {
            drop_notes(item, "caveats", "status");
        }
    }
    out
}

/// The same for a page, where a review note can also stand with the overview.
pub fn without_review_notes(knowledge: &Value) -> Value {
    let mut out = without_idea_notes(knowledge);
    drop_notes(&mut out, "main_conclusion_caveats", "main_conclusion_status");
    out
}

/// The release copy of a saved piece, in the look it has now. Nothing is written.
pub fn of_piece(root: &Path, generation: &Value) -> Result<String, String> {
    let file = share::deck_path(root, generation)?;
    let folder = file.parent().ok_or("The saved page folder is missing.")?;
    if generation["metadata"]["output_format"] == "lecture" {
        let (source, knowledge, lecture, figures) = share::deck_records(folder)?;
        renderer::lecture_page_for_release(&source, &knowledge, &lecture, figures.as_ref(), &share::deck_look(generation, &file))
    } else {
        let (source, knowledge, presentation, figures) = page_records(folder)?;
        renderer::study_page_for_release(&source, &knowledge, &presentation, figures.as_ref())
    }
}

/// The switch of an export route: `release=true`, `release=false`, or no word of it.
pub fn wanted(params: &BTreeMap<String, String>) -> Result<bool, Response> {
    match params.get("release").map(String::as_str) {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(invalid_fields(&["query.release".into()])),
    }
}

/// The HTML file of a piece. Without the switch this is the export as it always was.
pub async fn export(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Query(params): Query<BTreeMap<String, String>>) -> Response {
    match wanted(&params) {
        Err(response) => return response,
        Ok(false) => return generation_export(State(state), RoutePath(id)).await.into_response(),
        Ok(true) => {}
    }
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let generation = match generation_record(&pool, &id).await {
        Ok(generation) => generation,
        Err(status) => return missing(status),
    };
    let Ok(page) = of_piece(&state.storage(), &generation) else {
        return detail_error(StatusCode::GONE, UNREADABLE);
    };
    let page = renderer::for_export(&with_custom_look(Some(&pool), page).await);
    let prefix = if generation["metadata"]["output_format"] == "lecture" { "lecture-slides" } else { "learning-page" };
    let short: String = id.chars().take(8).collect();
    let name = format!("attachment; filename=\"{prefix}-{short}-release.html\"");
    ([(header::CONTENT_DISPOSITION, name)], Html(page)).into_response()
}

/// The last choice of each piece (H3). It is not a part of the piece, so an export changes no record of it.
const CHOICES: &str = "CREATE TABLE IF NOT EXISTS release_choices(generation_id TEXT PRIMARY KEY REFERENCES generations(id) ON DELETE CASCADE, chosen INTEGER NOT NULL)";

/// What the export dialog says before a release copy is made.
pub async fn state_get(State(state): State<AppState>, RoutePath(id): RoutePath<String>) -> Response {
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    let generation = match generation_record(&pool, &id).await {
        Ok(generation) => generation,
        Err(status) => return missing(status),
    };
    // A library without the table yet has no choice yet.
    let chosen: Option<bool> = sqlx::query_scalar("SELECT chosen FROM release_choices WHERE generation_id=?")
        .bind(&id)
        .fetch_optional(&pool)
        .await
        .ok()
        .flatten();
    Json(json!({
        "release": chosen.unwrap_or(false),
        "reviewed": generation["metadata"].get("reviewed").cloned().unwrap_or(Value::Null),
        "unfilled": unfilled(&state.storage(), &generation).unwrap_or_default(),
    }))
    .into_response()
}

/// `{"release": true | false}`: the choice that the dialog shows the next time.
pub async fn state_put(State(state): State<AppState>, RoutePath(id): RoutePath<String>, Json(body): Json<Value>) -> Response {
    let chosen = match reviewed::switch(&body, "release") {
        Ok(chosen) => chosen,
        Err(response) => return response,
    };
    let Some(pool) = state.pool() else {
        return missing(StatusCode::SERVICE_UNAVAILABLE);
    };
    if let Err(status) = generation_record(&pool, &id).await {
        return missing(status);
    }
    let kept = async {
        sqlx::query(CHOICES).execute(&pool).await?;
        sqlx::query("INSERT INTO release_choices(generation_id,chosen) VALUES(?,?) ON CONFLICT(generation_id) DO UPDATE SET chosen=excluded.chosen")
            .bind(&id)
            .bind(chosen)
            .execute(&pool)
            .await
    };
    match kept.await {
        Ok(_) => Json(json!({"release": chosen})).into_response(),
        Err(_) => missing(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// The texts of blank slides that nobody filled, as a reader of the copy would meet them: the number of the slide, the
/// place on it and the words that stand there. A hidden slide or title is not in the copy, so it is not named.
fn unfilled(root: &Path, generation: &Value) -> Result<Vec<Value>, String> {
    if generation["metadata"]["output_format"] != "lecture" {
        return Ok(Vec::new());
    }
    let file = share::deck_path(root, generation)?;
    let (_, knowledge, lecture, _) = share::deck_records(file.parent().ok_or("The saved page folder is missing.")?)?;
    let fields = deck_edits::placeholder_fields(&lecture);
    if fields.is_empty() {
        return Ok(Vec::new());
    }
    let page = of_piece(root, generation)?;
    let frames: Vec<&str> = page.split(r#"<article class="slide-frame""#).skip(1).collect();
    let records = json!({"knowledge": knowledge, "lecture": lecture});
    let mut found = Vec::new();
    for field in fields {
        let Ok(text) = deck_edits::text_of(&records, &field) else { continue };
        let (mark, place) = match deck_edits::split_slide(&field) {
            Some(((part, slide), place)) => {
                let slide_record = &records["lecture"]["parts"][part]["slides"][slide];
                if place == "title" && slide_record["title_hidden"] == true {
                    continue;
                }
                (format!(r#" data-slide="{part}.{slide}""#), place)
            }
            None if field.starts_with("objectives.") => ("slide kind-objectives".to_string(), field.as_str()),
            None => ("slide kind-recap".to_string(), field.as_str()),
        };
        // A long slide is drawn as more than one; the text stands on the one that shows its words.
        let shown = renderer::escape(&text);
        let mut own = frames.iter().enumerate().filter(|(_, frame)| frame.contains(&mark));
        let first = own.clone().next();
        if let Some((index, _)) = own.find(|(_, frame)| frame.contains(&shown)).or(first) {
            found.push(json!({"slide": index + 1, "what": place_name(place), "text": text}));
        }
    }
    found.sort_by_key(|item| item["slide"].as_u64());
    Ok(found)
}

/// "points.0" is "point 1", "columns.1.points.2" is "column 2, line 3".
fn place_name(place: &str) -> String {
    let keys: Vec<&str> = place.split('.').collect();
    let number = |at: usize| keys.get(at).and_then(|key| key.parse::<usize>().ok()).unwrap_or(0) + 1;
    match (keys[0], keys.get(2).copied()) {
        ("points", _) => format!("point {}", number(1)),
        ("objectives", _) => format!("objective {}", number(1)),
        ("takeaways", _) => format!("takeaway {}", number(1)),
        ("columns", Some("points")) => format!("column {}, line {}", number(1), number(3)),
        ("columns", _) => format!("column {}, heading", number(1)),
        ("entries", Some("label")) => format!("entry {}, label", number(1)),
        ("entries", _) => format!("entry {}, text", number(1)),
        (name, _) => name.replace('_', " "),
    }
}
