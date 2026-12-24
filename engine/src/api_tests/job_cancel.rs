//! Change `cancel-stays-cancelled`: a person cancels a job at the exact moment when the worker writes its next
//! state. The order is fixed with `worker::at_moment`; nothing here depends on time. The cancel is the real route and
//! the job runs in the real worker, on a fresh temporary library.

use super::*;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

async fn cancel(state: AppState, id: String) -> (StatusCode, Value) {
    body_of(cancel_job(State(state), RoutePath(id)).await).await
}

async fn saved(library: &Library, id: &str) -> Value {
    job_row(&library.state.pool().unwrap(), id).await.unwrap().unwrap()
}

async fn youtube(library: &Library, video: &str) -> String {
    let (status, value) = body_of(new_job(State(library.state.clone()), Json(json!({"url": format!("https://www.youtube.com/watch?v={video}")}))).await).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    value["job"]["id"].as_str().unwrap().to_string()
}

async fn queued(library: &Library, kind: &str) -> String {
    let input = json!({"kind": kind, "title": "Fixture", "preferences": Value::Object(default_settings())});
    create_job_row(&library.state.pool().unwrap(), &input, "queued").await.unwrap()
}

/// The person cancels when the worker is about to write `state`; then the worker writes, and its run ends.
async fn cancelled_at(library: &Library, id: &str, state: &str, app_closes: bool) -> Value {
    let (app, job, answered) = (library.state.clone(), id.to_string(), Arc::new(AtomicBool::new(false)));
    let seen = answered.clone();
    worker::at_moment(id, &format!("write:{state}"), async move {
        let (status, value) = cancel(app, job).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        seen.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let stop = Arc::new(AtomicBool::new(app_closes));
    assert!(worker::run_next_job_stoppable(library.state.clone(), worker::screen_step::ScreenSeams::app(), stop).await);
    assert!(answered.load(std::sync::atomic::Ordering::SeqCst), "the worker never came to write {state}");
    saved(library, id).await
}

/// Whatever the worker is about to write, the job that was cancelled ends as cancelled.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_cancelled_just_before_the_worker_writes_ends_cancelled() {
    let library = library().await;
    let mut wrong = Vec::new();
    for (case, state) in [
        ("a video without captions", "awaiting_approval"),
        ("an audio file", "awaiting_approval"),
        ("a caption service that says wait", "waiting_for_quota"),
        ("a job that cannot go on", "failed"),
        ("an app that closes", "queued"),
    ] {
        let id = match case {
            "a video without captions" => youtube(&library, "abcdefghijk").await,
            "a caption service that says wait" => youtube(&library, worker::RATE_LIMITED_VIDEO).await,
            "an audio file" => queued(&library, "audio_import").await,
            // Its record of pages is missing, so the worker stops it with an error.
            "a job that cannot go on" => queued(&library, "pdf_pages").await,
            _ => youtube(&library, "bcdefghijkl").await,
        };
        let job = cancelled_at(&library, &id, state, case == "an app that closes").await;
        if (job["state"].as_str(), job["progress"]["stage"].as_str(), job["error"].is_null()) != (Some("cancelled"), Some("cancelled"), true) {
            wrong.push(format!("{case}: state {}, stage {}, error {}", job["state"], job["progress"]["stage"], job["error"]));
        }
        // The next case must find only its own job in the queue.
        sqlx::query("DELETE FROM jobs WHERE id=?").bind(&id).execute(&library.state.pool().unwrap()).await.unwrap();
    }
    assert!(wrong.is_empty(), "cancelled jobs that did not stay cancelled:\n{}", wrong.join("\n"));
}

/// The other order: the cancel has come in, and the worker writes before the route does.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_whose_state_changes_while_the_cancel_runs_ends_cancelled() {
    let library = library().await;
    let pool = library.state.pool().unwrap();
    let mut wrong = Vec::new();
    for state in ["awaiting_approval", "waiting_for_quota", "failed", "queued"] {
        let id = youtube(&library, "abcdefghijk").await;
        sqlx::query("UPDATE jobs SET state='retrieving' WHERE id=?").bind(&id).execute(&pool).await.unwrap();
        let (writer, job) = (pool.clone(), id.clone());
        worker::at_moment(&id, "cancel", async move {
            sqlx::query("UPDATE jobs SET state=? WHERE id=?").bind(state).bind(&job).execute(&writer).await.unwrap();
        });
        let (status, value) = cancel(library.state.clone(), id.clone()).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        if value["state"] != "cancelled" {
            wrong.push(format!("{state}: the job is {}", value["state"]));
        }
    }
    assert!(wrong.is_empty(), "cancelled jobs that did not become cancelled:\n{}", wrong.join("\n"));
}

/// The piece was saved while the cancel ran: it is finished, and the person gets the answer of a finished piece.
#[tokio::test(flavor = "multi_thread")]
async fn a_piece_saved_while_the_cancel_runs_stays_complete_and_says_so() {
    let library = library().await;
    let pool = library.state.pool().unwrap();
    let id = youtube(&library, "abcdefghijk").await;
    sqlx::query("UPDATE jobs SET state='rendering' WHERE id=?").bind(&id).execute(&pool).await.unwrap();
    let job = id.clone();
    worker::at_moment(&id, "cancel", async move {
        sqlx::query("UPDATE jobs SET state='complete' WHERE id=?").bind(&job).execute(&pool).await.unwrap();
    });
    let (status, value) = cancel(library.state.clone(), id.clone()).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("A saved page cannot be cancelled. Delete it from the library instead.")));
    assert_eq!(saved(&library, &id).await["state"], "complete");
}

/// The slides are in the deck already when the cancel comes: the job says "complete", because that is what happened.
#[tokio::test(flavor = "multi_thread")]
async fn slides_that_are_in_the_deck_already_are_not_called_cancelled() {
    let library = library().await;
    let deck_id = deck(&library, None, "lecture").await;
    let folder = deck_folder(&library, &deck_id);
    let version = deck_edits::records_version(&folder).unwrap();
    let (status, value) = ask_for_slides(&library, &deck_id, json!({"version": version, "part": 0, "at": 1, "content": "Rang nhẹ\nGiữ hương gốc"})).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    let job = cancelled_at(&library, value["job"]["id"].as_str().unwrap(), "complete", false).await;
    assert!(saved_plan(&folder).to_string().contains("Rang nhẹ"), "the slides are in the deck");
    assert_eq!((job["state"].as_str(), job["progress"]["stage"].as_str()), (Some("complete"), Some("complete")), "{job}");
}

/// A cancelled job can be tried again, and the new run is not held back by the old cancel.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_cancelled_at_that_moment_can_be_tried_again() {
    let library = library().await;
    let id = youtube(&library, "abcdefghijk").await;
    cancelled_at(&library, &id, "awaiting_approval", false).await;
    let (status, value) = body_of(approve_job(State(library.state.clone()), RoutePath(id.clone()), Json(json!({"approved": true}))).await).await;
    assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some("This job is not waiting for audio approval.")));
    let (status, value) = body_of(retry_job(State(library.state.clone()), RoutePath(id.clone()), Json(json!({}))).await).await;
    assert_eq!((status, value["state"].as_str()), (StatusCode::OK, Some("queued")), "{value}");
    assert!(worker::run_next_job(library.state.clone()).await);
    assert_eq!(saved(&library, &id).await["state"], "awaiting_approval");
}
