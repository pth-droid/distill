//! A finished page of a paper with its digest for the browser specs (change `paper-profile`, T8).
//!
//! The invented mango paper of `testdata/digest`, with what the page needs beside it: ideas under ideas, conditions, a figure
//! at a stop, a line of the card that the document does not state and one that the checks refused.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::document_digest::{self, FIELD};

/// `POST /api/_test/digest-piece {"digest": "whole" | "provider" | "checks" | "none"}`. The two in the middle are a digest that
/// failed for that reason; `none` is a piece without the field.
pub async fn create(State(state): State<crate::AppState>, Json(body): Json<Value>) -> Response {
    if !crate::test_hooks::enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(pool) = state.pool() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match publish(&pool, &state.storage(), body["digest"].as_str().unwrap_or("whole")).await {
        Ok(id) => Json(json!({"generation_id": id})).into_response(),
        Err(message) => (StatusCode::INTERNAL_SERVER_ERROR, message).into_response(),
    }
}

async fn publish(pool: &sqlx::SqlitePool, storage: &std::path::Path, digest: &str) -> Result<String, String> {
    let (source, knowledge, presentation, figures) = records(digest)?;
    let input = json!({"kind": "import", "title": source["title"], "preferences": crate::load_settings(Some(pool)).await});
    let job = crate::create_job_row(pool, &input, "queued").await.map_err(|error| error.to_string())?;
    let folder = crate::artifact_dir(storage, &job).ok_or("the job id is not valid")?;
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    for (name, value) in [("source.json", &source), ("knowledge.json", &knowledge), ("presentation.json", &presentation), ("figures.json", &figures)] {
        crate::pipeline::write_json(&folder.join(name), value).map_err(|error| error.to_string())?;
    }
    crate::renderer::render_page(&source, &knowledge, &presentation, &folder.join("page.html"), Some(&figures))?;
    crate::test_seed::publish_generation(pool, &job, &input, &json!({"source_id": source["source_id"], "title": source["title"], "summary": "An invented paper with its digest."})).await?;
    use sqlx::Row;
    let row = sqlx::query("SELECT id FROM generations WHERE job_id=?").bind(&job).fetch_one(pool).await.map_err(|error| error.to_string())?;
    Ok(row.get("id"))
}

type Records = (Value, Value, Value, Value);

fn records(digest: &str) -> Result<Records, String> {
    let piece: Value = serde_json::from_str(include_str!("testdata/digest/piece.json")).map_err(|error| error.to_string())?;
    let (mut source, mut knowledge, presentation) = (piece["source"].clone(), piece["knowledge"].clone(), piece["presentation"].clone());
    crate::models::normalize_transcript(&mut source)?;
    let idea = |id: &str, title: &str, summary: &str, explanation: &str, passage: &str, quote: &str, caveats: Value| {
        json!({"id": id, "title": title, "summary": summary, "explanation": explanation, "kind": "evidence", "status": "source",
            "evidence": [{"snippet_ids": [passage], "quote": quote}], "caveats": caveats, "technical_terms": [], "child_ids": [], "needs_visual": false})
    };
    for unit in knowledge["units"].as_array_mut().into_iter().flatten() {
        match unit["id"].as_str() {
            Some("u_method") => unit["child_ids"] = json!(["u_meter", "u_slice"]),
            Some("u_apple") => unit["child_ids"] = json!(["u_sold"]),
            Some("u_colour") => unit["explanation"] = json!("Hai mức nhiệt được so trên cùng một giống xoài. Số đo Tg không đổi thứ tự này."),
            _ => {}
        }
    }
    let units = knowledge["units"].as_array_mut().ok_or("no ideas")?;
    units.push(idea("u_meter", "Màu được đọc bằng máy", "Máy đo màu đọc màu của lát.", "Máy cho một số đo, mắt người thì không.", "s000009", "Colour was read with a colour meter.", json!(["Chỉ đo màu vàng."])));
    units.push(idea("u_slice", "Lát dày 5 mm", "Mỗi lát xoài dày 5 mm.", "", "s000009", "Ripe mangoes of one variety were cut into slices of 5 mm.", json!([])));
    units.push(idea("u_sold", "Xoài sấy có bán ở nhiều nước", "Xoài khô được bán ở nhiều nước.", "", "s000007", "Mango is sold dried in many countries [1].", json!([])));
    match digest {
        "whole" => {
            let record = &mut knowledge[FIELD];
            for (id, owner, citations) in [("u_meter", "this_study", json!([])), ("u_slice", "this_study", json!([])), ("u_sold", "other_study", json!(["[1]"]))] {
                record["claims"][id] = json!({"owner": owner, "citations": citations});
            }
            for line in record["card"].as_array_mut().into_iter().flatten() {
                let state = match line["field"].as_str() {
                    Some("limits") => document_digest::NOT_STATED,
                    Some("how") => document_digest::LEFT_OUT,
                    _ => continue,
                };
                (line["state"], line["text"], line["evidence"]) = (json!(state), Value::Null, json!([]));
            }
        }
        "none" => {
            knowledge.as_object_mut().map(|map| map.shift_remove(FIELD));
        }
        reason => {
            let stops = knowledge[FIELD]["stops"].as_array().into_iter().flatten().map(|stop| json!({"chapter_id": stop["chapter_id"], "question": "", "result": null, "answer": "", "evidence": [], "idea_ids": stop["idea_ids"]})).collect();
            knowledge[FIELD] = document_digest::empty("research", stops, Some(reason));
        }
    }
    let region = |label: &str, from: f64, to: f64, emphasis: bool| json!({"label": label, "x_min": from, "x_max": to, "y_min": 0.0, "y_max": 20.0, "note": "", "emphasis": emphasis, "unit_ids": ["u_meter"]});
    let figures = json!({"schema_version": "1.1", "figures": [{
        "id": "drying", "type": "region_map", "title": "Vùng nhiệt độ sấy", "reader_question": "Sấy ở vùng nào?", "caption": "", "unit_ids": ["u_method", "u_meter"],
        "process": null, "apparatus": null, "what_if": null, "scale_ladder": null,
        "region_map": {"x_label": "Nhiệt độ", "x_unit": "°C", "y_label": "Thời gian", "y_unit": "h", "x_min": 40.0, "x_max": 70.0, "y_min": 0.0, "y_max": 20.0, "provenance": "background",
            "regions": [region("Sấy chậm", 40.0, 50.0, true), region("Sấy nhanh", 60.0, 70.0, false)], "points": []},
    }]});
    crate::models::validate_bundle(&source, &knowledge, &presentation)?;
    Ok((source, knowledge, presentation, figures))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_the_piece_is_whole_and_can_be_drawn() {
        for digest in ["whole", "provider", "checks", "none"] {
            let (source, knowledge, presentation, figures) = records(digest).unwrap();
            let page = crate::renderer::study_page(&source, &knowledge, &presentation, Some(&figures)).unwrap();
            assert!(page.contains("Vùng nhiệt độ sấy"), "{digest}");
        }
    }
}
