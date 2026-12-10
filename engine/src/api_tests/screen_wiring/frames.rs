//! Task F5 of change `video-analysis`: the frames behind the screen additions, through the real worker on a
//! fresh temporary library. The pictures are drawn by code (`test_pictures`); no frame comes from a video, no
//! tool and no provider is real.
//!
//! The life of a frame: cut by the step, held while the pipeline runs, saved into the piece for each KEPT
//! addition and deleted for every other, cut again (never sent again) when a job holds none, deleted with the
//! piece, and deleted on any ending but a finished piece.

use super::*;
use crate::screen_frames::{self, DIR};

/// The answer of the AI for the screen pass: a reading within 30 s of the span of an idea is a detail of that
/// idea; another reading within 30 s of the section is a new idea after the first idea (its first item).
/// The checks of F4 then decide what is kept.
fn a_detail_or_a_new_idea_for_every_reading(title: &str, body: &Value) -> Option<Value> {
    if title != "ScreenAdditions" {
        return None;
    }
    let near = |second: f64, thing: &Value| {
        thing["from_s"].as_f64().is_some_and(|from| from - 30.0 <= second) && thing["to_s"].as_f64().is_some_and(|to| second <= to + 30.0)
    };
    let mut additions = Vec::new();
    for section in body["sections"].as_array().into_iter().flatten() {
        for screen in section["screen"].as_array().into_iter().flatten() {
            let second = screen["second"].as_f64().unwrap_or(-1.0);
            let ideas = section["ideas"].as_array().cloned().unwrap_or_default();
            if let Some(idea) = ideas.iter().find(|idea| near(second, idea)) {
                additions.push(json!({"kind": "detail", "idea_id": idea["id"], "screen_id": screen["id"], "item_indexes": [0]}));
            } else if near(second, section) {
                additions.push(json!({"kind": "new_idea", "idea_id": ideas[0]["id"], "screen_id": screen["id"], "item_indexes": [0]}));
            }
        }
    }
    Some(json!({"additions": additions}))
}

impl Rig {
    fn offer_details(&self) {
        *self.ai_hook.lock().unwrap() = Some(Arc::new(a_detail_or_a_new_idea_for_every_reading));
    }

    fn piece_folder(&self, id: &str) -> PathBuf {
        artifact_dir(&self.library.state.storage(), id).unwrap()
    }

    /// The screen ids of the frame files in the piece, in order.
    fn kept_frames(&self, id: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.piece_folder(id).join(DIR))
            .map(|entries| entries.flatten().filter_map(|entry| entry.file_name().to_string_lossy().strip_suffix(".jpg").map(str::to_string)).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    /// The screen ids that the stored additions cite.
    fn cited_frames(&self, id: &str) -> Vec<String> {
        let mut ids = screen_frames::cited(&self.json_file(id, "knowledge.json"));
        ids.sort();
        ids
    }

    fn temp_is_empty(&self) -> bool {
        std::fs::read_dir(&self.temp).map_or(true, |mut entries| entries.next().is_none())
    }

    /// Every picture file of the library is a frame file of a piece (`jobs/<job>/screen/<screen id>.jpg`).
    fn assert_pictures_are_only_kept_frames(&self, when: &str) -> usize {
        let mut count = 0;
        for file in self.files_of_library() {
            let name = file.to_string_lossy().to_lowercase();
            if [".jpg", ".jpeg", ".png", ".webp"].iter().any(|ending| name.ends_with(ending)) {
                let folder = file.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().to_string());
                assert_eq!(folder.as_deref(), Some(DIR), "{when}: a picture outside the frames folder: {file:?}");
                let id = file.file_stem().unwrap().to_string_lossy().to_string();
                assert!(crate::screen::is_screen_id(&id), "{when}: {file:?}");
                count += 1;
            }
        }
        count
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_frame_of_each_kept_addition_is_saved_in_the_piece_and_every_other_frame_is_deleted() {
    let rig = Rig::chosen(false).await;
    rig.offer_details();
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let record = rig.record(&id).await;
    let cited = rig.cited_frames(&id);
    assert!(!cited.is_empty(), "the fixture keeps at least one addition");
    assert!(cited.len() < record.frames.len(), "some frames were read but cited by no kept addition: {cited:?} of {}", record.frames.len());
    // Exactly the cited frames are in the piece, as the tools cut them (the step is not run twice).
    assert_eq!(rig.kept_frames(&id), cited);
    let track = rig.json_file(&id, "source.json")["screen_snippets"].clone();
    for screen_id in &cited {
        let second = track.as_array().unwrap().iter().find(|snippet| &snippet["id"] == screen_id).unwrap()["second"].as_f64().unwrap();
        let kept = std::fs::read(rig.piece_folder(&id).join(DIR).join(format!("{screen_id}.jpg"))).unwrap();
        assert_eq!(kept, crate::screen_job::fake::drawn_bytes(second), "{screen_id}: the file is the frame that was cut");
        assert!(crate::screen_frames::jpeg_size(&kept).is_ok());
    }
    // One look, one cut, one send for each frame; no frame was cut or sent again to keep these.
    let calls = &rig.tools.calls;
    assert_eq!((calls.looks.load(Ordering::SeqCst), calls.fetches.load(Ordering::SeqCst)), (1, 1));
    assert_eq!(rig.probe.sent(), record.frames.len());
    rig.probe.assert_no_frame_sent_twice("kept frames");
    // Nothing else of a picture is left: the temporary folder is empty and the only pictures of the library
    // are the frames of the kept additions.
    assert!(rig.temp_is_empty(), "every other frame is deleted");
    assert_eq!(rig.assert_pictures_are_only_kept_frames("success"), cited.len());
    rig.assert_no_outside_text("success");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_with_no_kept_addition_keeps_no_frame() {
    let rig = Rig::chosen(false).await;
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert!(rig.cited_frames(&id).is_empty());
    assert!(!rig.piece_folder(&id).join(DIR).exists());
    assert!(rig.temp_is_empty());
    rig.assert_no_picture_left("zero additions");

    // Every addition dropped by the checks (the AI cites an idea that does not exist): the same.
    let rig = Rig::chosen(false).await;
    *rig.ai_hook.lock().unwrap() = Some(Arc::new(|title, body| {
        (title == "ScreenAdditions").then(|| {
            let screen = &body["sections"][0]["screen"][0];
            json!({"additions": [{"kind": "detail", "idea_id": "no-such-idea", "screen_id": screen["id"], "item_indexes": [0]}]})
        })
    }));
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.json_file(&id, "generation.json")["screen_pass"]["counts"]["kept_total"], 0);
    assert!(!rig.piece_folder(&id).join(DIR).exists());
    rig.assert_no_picture_left("every addition dropped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declined_card_and_a_failed_screen_pass_keep_no_frame() {
    // The owner declines the card: nothing is fetched at all.
    let rig = Rig::chosen(true).await;
    rig.offer_details();
    let id = rig.queue().await;
    assert!(rig.run().await);
    rig.answer_card(&id, false).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.tools.calls.fetches.load(Ordering::SeqCst), 0);
    assert!(!rig.piece_folder(&id).join(DIR).exists());
    rig.assert_no_picture_left("declined");

    // The screen pass fails (its answers are broken three times): frames were read, no addition exists.
    let rig = Rig::chosen(false).await;
    *rig.fail_on.lock().unwrap() = Some("ScreenAdditions");
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    assert_eq!(rig.json_file(&id, "generation.json")["screen_pass"]["status"], "failed");
    assert!(!rig.piece_folder(&id).join(DIR).exists());
    assert!(rig.temp_is_empty(), "the held frames went when the pass failed");
    rig.assert_no_picture_left("failed pass");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_after_the_screen_pass_leaves_no_frame_and_the_retry_cuts_only_the_kept_seconds_again() {
    let rig = Rig::chosen(false).await;
    rig.offer_details();
    *rig.fail_on.lock().unwrap() = Some("PresentationPlan");
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_ne!(rig.state(&id).await, "complete", "the pipeline was made to fail after the screen pass");
    // The frames were saved when the additions were built; the failure deleted them with the rest.
    assert!(!rig.piece_folder(&id).join(DIR).exists(), "a failed job keeps no frame");
    assert!(rig.temp_is_empty());
    rig.assert_no_picture_left("failure");
    let sent = rig.probe.sent();
    let first_cut = rig.tools.calls.fetched_seconds.lock().unwrap().clone();
    assert_eq!(first_cut.len(), 1);

    *rig.fail_on.lock().unwrap() = None;
    rig.requeue(&id).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "complete");
    let cited = rig.cited_frames(&id);
    assert!(!cited.is_empty());
    assert_eq!(rig.kept_frames(&id), cited, "the retry ended with the frames of the kept additions");
    // The retry cut again only the seconds of the kept additions: one cut, fewer seconds than the plan.
    let cuts = rig.tools.calls.fetched_seconds.lock().unwrap().clone();
    assert_eq!(cuts.len(), 2, "one more cut");
    assert_eq!(cuts[1].len(), cited.len());
    assert!(cuts[1].len() < cuts[0].len());
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 1, "no storyboard look again");
    assert_eq!(rig.probe.sent(), sent, "no frame went to the provider again");
    rig.probe.assert_no_frame_sent_twice("retry");
    assert!(rig.temp_is_empty());
    assert_eq!(rig.assert_pictures_are_only_kept_frames("retry"), cited.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_after_the_screen_pass_leaves_no_frame() {
    let rig = Rig::chosen(false).await;
    rig.offer_details();
    let pool = rig.library.state.pool().unwrap();
    *rig.ai_hook.lock().unwrap() = Some(Arc::new(move |title, body| match title {
        "ScreenAdditions" => a_detail_or_a_new_idea_for_every_reading(title, body),
        // The owner presses cancel while the presentation is planned, after the frames were saved.
        "PresentationPlan" => {
            press_cancel(&pool);
            None
        }
        _ => None,
    }));
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&id).await, "cancelled");
    assert!(!rig.piece_folder(&id).join(DIR).exists(), "a cancelled job keeps no frame");
    assert!(rig.temp_is_empty());
    rig.assert_no_picture_left("cancel");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_job_that_reuses_paid_readings_cuts_only_the_kept_seconds_and_sends_nothing() {
    let rig = Rig::chosen(false).await;
    rig.offer_details();
    let first = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&first).await, "complete");
    let sent = rig.probe.sent();
    let first_frames = rig.cited_frames(&first);
    assert!(!first_frames.is_empty());

    let second = regenerate(&rig).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&second).await, "complete");
    assert_eq!(rig.probe.sent(), sent, "no frame went to the provider for the new job");
    assert_eq!(rig.tools.calls.looks.load(Ordering::SeqCst), 1, "no storyboard look for the new job");
    let cuts = rig.tools.calls.fetched_seconds.lock().unwrap().clone();
    assert_eq!(cuts.len(), 2, "one cut again, for the new job");
    let cited = rig.cited_frames(&second);
    assert_eq!(cited, first_frames, "the same readings give the same additions");
    assert_eq!(cuts[1].len(), cited.len(), "only the seconds of the kept additions");
    assert_eq!(rig.kept_frames(&second), cited);
    // Each job keeps its own frames: the first piece still has its own.
    assert_eq!(rig.kept_frames(&first), first_frames);
    assert!(rig.temp_is_empty());
    assert_eq!(rig.assert_pictures_are_only_kept_frames("reuse"), cited.len() * 2);
}

/// Cancel is heard while the frames of a piece are cut again (not only in the screen step): the tool is told to
/// stop, the job ends as cancelled, and no frame and no temporary folder is left.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_while_the_frames_are_cut_again_stops_the_cut() {
    let mut rig = Rig::chosen(false).await;
    rig.offer_details();
    let first = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&first).await, "complete");

    // The new job cuts its frames again; the owner presses cancel while the tool works.
    let pool = rig.library.state.pool().unwrap();
    let told_to_stop = Arc::new(AtomicBool::new(false));
    let noted = told_to_stop.clone();
    rig.tools = rig.tools.clone().in_frames(move |flag| {
        press_cancel(&pool);
        wait_for(flag);
        noted.store(flag.load(Ordering::SeqCst), Ordering::SeqCst);
    });
    let second = regenerate(&rig).await;
    assert!(rig.run().await);
    assert!(told_to_stop.load(Ordering::SeqCst), "the cut was told to stop when the owner cancelled");
    assert_eq!(rig.state(&second).await, "cancelled");
    assert!(rig.kept_frames(&second).is_empty(), "no frame is left in a cancelled piece");
    assert!(rig.temp_is_empty());
}
#[tokio::test(flavor = "multi_thread")]
async fn when_the_frames_cannot_be_cut_again_the_piece_still_comes_out_with_its_additions() {
    let mut rig = Rig::chosen(false).await;
    rig.offer_details();
    let first = rig.queue().await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&first).await, "complete");
    let kept = rig.cited_frames(&first);
    assert!(!kept.is_empty());

    // The tools are gone (yt-dlp missing) when the new job needs its frames.
    rig.tools_error = Some(FetchError::YtdlpMissing);
    let second = regenerate(&rig).await;
    assert!(rig.run().await);
    assert_eq!(rig.state(&second).await, "complete");
    assert_eq!(rig.cited_frames(&second), kept, "the additions are the same");
    assert!(rig.kept_frames(&second).is_empty(), "no frame could be cut");
    assert!(rig.temp_is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_piece_deletes_its_frames() {
    let rig = Rig::chosen(false).await;
    rig.offer_details();
    let id = rig.queue().await;
    assert!(rig.run().await);
    assert!(!rig.kept_frames(&id).is_empty());
    let pool = rig.library.state.pool().unwrap();
    let generation: String = sqlx::query("SELECT id FROM generations WHERE job_id=?").bind(&id).fetch_one(&pool).await.unwrap().get("id");
    let response = delete_generation(State(rig.library.state.clone()), RoutePath(generation)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!rig.piece_folder(&id).exists(), "the folder of the piece is gone");
    assert_eq!(rig.assert_pictures_are_only_kept_frames("after the delete"), 0);
}
