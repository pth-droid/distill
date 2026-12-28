//! The step of a file that belongs to a group for one page (change `join-files`). It runs when the file's text is ready.
//! If every file of the group has its text, this job takes the texts of all, joins them (`join::combine`) and goes on to the
//! analysis as the job of the page; the other files end as "joined". Otherwise it waits, and the file that is ready last
//! does the joining. Nothing is read twice and nothing is analysed before the join.

use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

use super::{checkpoint, update_job, Failure, Worker};
use crate::join::{self, Membership, Part};

pub(super) enum JoinStep {
    /// The text of this file waits for the others.
    Wait,
    /// The source to analyse: the joined one.
    Go(Value),
}

impl Worker {
    pub(super) async fn join_step(&self, pool: &SqlitePool, job_id: &str, member: &Membership, source: Value) -> Result<JoinStep, Failure> {
        // A retry of the job that joined: its source is already the joined one.
        if join::is_joined(&source) {
            return Ok(JoinStep::Go(source));
        }
        let rows = sqlx::query("SELECT id, state, input FROM jobs WHERE json_extract(input, '$.join.group') = ? ORDER BY created_at")
            .bind(&member.group)
            .fetch_all(pool)
            .await
            .map_err(|_| Failure::new("storage", "The files of this page could not be looked up."))?;
        let mut parts: Vec<(usize, String, Part)> = Vec::new();
        let mut ready = true;
        for row in &rows {
            let id: String = row.try_get("id").unwrap_or_default();
            let state: String = row.try_get("state").unwrap_or_default();
            let input: Value = row.try_get::<String, _>("input").ok().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or(Value::Null);
            let Some(other) = Membership::of(&input) else { continue };
            if state == "cancelled" || state == "failed" {
                return Err(Failure::new("processing_failed", "One of the files of this page was stopped, so the page cannot be made. Make the page again with all the files."));
            }
            let text = if id == job_id { Some(source.clone()) } else { crate::load_checkpoint_value(pool, &id, "source").await };
            match text {
                Some(text) => {
                    let name = if other.part.is_empty() { join::title_from_name(input.get("title").and_then(Value::as_str).unwrap_or_default()) } else { other.part.clone() };
                    parts.push((other.index, id, Part { name, source: text }));
                }
                None => ready = false,
            }
        }
        if !ready || rows.len() < member.total {
            update_job(
                pool,
                job_id,
                &self.owner,
                &[
                    ("state", json!(join::WAITING)),
                    ("progress", json!({"stage": join::WAITING, "message": "The text of this file is ready. The page is made when every file of the group is ready."})),
                ],
            )
            .await;
            return Ok(JoinStep::Wait);
        }
        parts.sort_by_key(|(index, _, _)| *index);
        let others: Vec<String> = parts.iter().map(|(_, id, _)| id.clone()).filter(|id| id != job_id).collect();
        let parts: Vec<Part> = parts.into_iter().map(|(_, _, part)| part).collect();
        let joined = join::combine(&member.title, &parts).map_err(|message| Failure::new("processing_failed", &message))?;
        checkpoint(pool, job_id, &self.owner, "source", &joined).await.map_err(|_| Failure::cancelled())?;
        crate::write_job_json(&self.state.storage(), job_id, "source.json", &joined);
        let title = joined["title"].as_str().unwrap_or_default().to_string();
        for id in others {
            let _ = sqlx::query("UPDATE jobs SET state = ?, progress = ?, lease_owner = NULL, lease_until = NULL, updated_at = ? WHERE id = ?")
                .bind(join::JOINED)
                .bind(json!({"stage": join::JOINED, "message": format!("Joined into the page “{title}”."), "joined_into": job_id}).to_string())
                .bind(crate::utcnow())
                .bind(&id)
                .execute(pool)
                .await;
        }
        Ok(JoinStep::Go(joined))
    }
}
