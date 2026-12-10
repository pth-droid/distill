//! Tests of the record, the reasons and the temporary folders of the screen step (task F4b). No database, no
//! tool, no provider.

use super::*;
use crate::screen_read::{Accounting, Rejection};
use crate::storyboard::Moment;

fn snippet(number: usize, second: f64) -> Value {
    let answer = json!({"kind": "table", "title": null, "items": [
        {"text": "Quý 1: 4,2 tỷ đồng", "label": "Quý 1", "number": "4,2", "unit": "tỷ đồng",
         "struck_out": false, "marked_rejected": false, "certain": true, "qualifiers": []}
    ]});
    crate::screen::accept_reading(&answer, &format!("screen-{number:06}"), second).unwrap()
}

fn reading(accepted: &[(usize, f64)], rejected: &[(usize, &str)]) -> Reading {
    Reading {
        snippets: accepted.iter().map(|(number, second)| snippet(*number, *second)).collect(),
        rejections: rejected
            .iter()
            .map(|(number, code)| Rejection { frame_id: format!("screen-{number:06}"), second: 0.0, code: (*code).into(), message: String::new() })
            .collect(),
        accounting: Accounting::default(),
    }
}

fn ids(record: &Record) -> Vec<String> {
    record.frames.iter().map(|frame| frame.id.clone()).collect()
}

fn states(record: &Record) -> Vec<FrameState> {
    record.frames.iter().map(|frame| frame.state).collect()
}

fn plan(seconds: &[f64]) -> Record {
    Record::plan("TestVideo01", "hash", 1171.0, 0.34, seconds)
}

#[test]
fn a_plan_numbers_its_frames_in_time_order_whatever_the_rank_order() {
    // `storyboard::target` gives the best moment first; the ids follow the video.
    let record = plan(&[300.0, 100.0, 200.0, 100.0]);
    assert_eq!(ids(&record), ["screen-000001", "screen-000002", "screen-000003"]);
    assert_eq!(record.frames.iter().map(|frame| frame.second).collect::<Vec<_>>(), [100.0, 200.0, 300.0]);
    assert!(states(&record).iter().all(|state| *state == FrameState::Pending));
    assert!(!record.done && record.reason.is_none() && record.snippets.is_empty());
}

#[test]
fn a_record_survives_its_checkpoint_and_a_foreign_value_is_refused() {
    let mut record = plan(&[100.0, 200.0, 300.0]);
    record.fetch_failed("screen-000003", "section_failed");
    record.apply_reading(&["screen-000001".to_string()], &reading(&[(1, 100.0)], &[]));
    let stored = record.to_value();
    assert_eq!(Record::from_value(&stored), Some(record.clone()));
    // Nothing of a picture is in it: no path, no bytes, only ids, seconds, states, codes and readings.
    let text = stored.to_string();
    assert!(!text.contains("path") && !text.contains(".jpg") && !text.contains("PIXELS"), "{text}");
    for broken in [
        json!({}),
        {
            let mut other = stored.clone();
            other["version"] = json!(2);
            other
        },
        {
            let mut other = stored.clone();
            other["state"] = json!("running");
            other
        },
        {
            let mut other = stored.clone();
            other["frames"][0]["id"] = json!("s000001");
            other
        },
        {
            let mut other = stored.clone();
            other["frames"][0]["state"] = json!("sent");
            other
        },
        {
            let mut other = stored.clone();
            other["frames"][0]["second"] = json!(-1.0);
            other
        },
    ] {
        assert_eq!(Record::from_value(&broken), None, "{broken}");
    }
    assert!(record.is_for("TestVideo01", "hash"));
    assert!(!record.is_for("TestVideo01", "other captions") && !record.is_for("another-id", "hash"));
}

#[test]
fn a_frame_that_may_have_been_sent_is_never_sent_again() {
    let mut record = plan(&[100.0, 200.0, 300.0]);
    let all = ids(&record);
    record.sending(&all);
    assert!(record.pending().is_empty(), "frames on their way are not pending");
    // The call sent nothing (the job waits for the card): all are pending again.
    record.nothing_sent(&all);
    assert_eq!(record.pending().len(), 3);
    // A call that was cut short: the engine starts again and finds the frames "sending".
    record.sending(&all);
    assert_eq!(record.close_interrupted(), 3);
    assert!(record.pending().is_empty());
    assert!(states(&record).iter().all(|state| *state == FrameState::Lost));
    // `nothing_sent` only undoes a send that is still open.
    record.nothing_sent(&all);
    assert!(record.pending().is_empty());
}

#[test]
fn a_reading_is_applied_to_the_frames_it_was_asked_for() {
    let mut record = plan(&[100.0, 200.0, 300.0, 400.0, 500.0]);
    let all = ids(&record);
    record.sending(&all);
    let result = reading(
        &[(1, 100.0)],
        &[(2, "invalid_output"), (3, "not_sent"), (4, "unreadable_frame")],
    );
    record.apply_reading(&all, &result);
    assert_eq!(
        states(&record),
        [FrameState::Accepted, FrameState::Rejected, FrameState::Pending, FrameState::Rejected, FrameState::Lost]
    );
    assert_eq!(record.frames[1].code.as_deref(), Some("invalid_output"));
    assert_eq!(record.frames[4].code.as_deref(), Some(INTERRUPTED), "an answer that never came is lost, not sent again");
    assert_eq!(record.snippets.len(), 1);
    assert_eq!(record.pending().iter().map(|frame| frame.id.as_str()).collect::<Vec<_>>(), ["screen-000003"]);
}

#[test]
fn a_reading_that_fails_the_strict_check_is_not_kept() {
    let mut record = plan(&[100.0]);
    let mut bad = reading(&[(1, 100.0)], &[]);
    bad.snippets[0]["kind"] = json!("map");
    record.apply_reading(&ids(&record), &bad);
    assert_eq!(states(&record), [FrameState::Rejected]);
    assert_eq!(record.frames[0].code.as_deref(), Some("invalid_reading"));
    assert!(record.snippets.is_empty() && record.track().is_empty());
}

#[test]
fn the_reason_of_an_end_without_readings_is_one_stable_code() {
    let reason = |build: &dyn Fn(&mut Record)| {
        let mut record = plan(&[100.0, 200.0]);
        build(&mut record);
        record.finish();
        assert!(record.done);
        record.reason
    };
    // Every frame failed to fetch.
    assert_eq!(
        reason(&|record| {
            record.fetch_failed("screen-000001", "section_failed");
            record.fetch_failed("screen-000002", "section_failed");
        })
        .as_deref(),
        Some(ALL_FRAMES_FAILED)
    );
    // Frames were read and gave nothing usable.
    assert_eq!(
        reason(&|record| record.apply_reading(&ids(record), &reading(&[], &[(1, "invalid_output"), (2, "timeout")]))).as_deref(),
        Some(NO_READABLE_FRAME)
    );
    // A send that was cut short.
    assert_eq!(
        reason(&|record| {
            record.sending(&ids(record));
            record.close_interrupted();
        })
        .as_deref(),
        Some(INTERRUPTED)
    );
    // With one reading there is no reason, whatever else failed.
    assert_eq!(reason(&|record| record.apply_reading(&ids(record), &reading(&[(1, 100.0)], &[(2, "timeout")]))), None);
    // An end for a cause outside the frames, and the same end after a reading keeps the reading and no reason.
    let mut record = plan(&[100.0]);
    record.end("declined");
    assert_eq!((record.done, record.reason.as_deref()), (true, Some("declined")));
    let mut record = plan(&[100.0]);
    record.apply_reading(&ids(&record), &reading(&[(1, 100.0)], &[]));
    record.end("timeout");
    assert_eq!(record.reason, None);
    assert_eq!(record.track().len(), 1);
}

#[test]
fn the_track_is_the_accepted_readings_in_time_order_and_a_source_without_one_stays_as_it_was() {
    let mut record = plan(&[100.0, 200.0, 300.0]);
    record.apply_reading(&ids(&record), &reading(&[(3, 300.0), (1, 100.0)], &[(2, "timeout")]));
    let track = record.track();
    assert_eq!(track.iter().map(|item| item["id"].as_str().unwrap()).collect::<Vec<_>>(), ["screen-000001", "screen-000003"]);
    let source = json!({"source_id": "x", "snippets": []});
    let merged = with_track(&source, track.clone());
    assert_eq!(merged["screen_snippets"], Value::Array(track));
    assert_eq!(merged["source_id"], "x");
    // No readings: the source is the source of today, without the field.
    assert_eq!(with_track(&source, Vec::new()), source);
    // A track that was there before is replaced, not added to.
    assert_eq!(with_track(&merged, Vec::new()), source);
}

fn moment(second: f64) -> Moment {
    Moment { second, from_second: second - 20.0, tiles: 3, reasons: Vec::new() }
}

#[test]
fn the_verdict_and_the_moments_decide_whether_there_is_anything_to_fetch() {
    let targeting = |verdict, moments: Vec<Moment>| Targeting { slide_like_share: 0.5, verdict, moments };
    assert_eq!(moments_of(&targeting(Verdict::NoSlideLikeScreen, vec![moment(100.0)])), Err(NOT_SLIDE_LIKE));
    assert_eq!(moments_of(&targeting(Verdict::SlideLikeScreen, Vec::new())), Err(NO_MOMENTS));
    assert_eq!(moments_of(&targeting(Verdict::SlideLikeScreen, vec![moment(300.0), moment(100.0)])), Ok(vec![300.0, 100.0]));
}

/// AC-F12: the moments the storyboard look chooses never exceed what the picture reading will send (40 an
/// hour, 60 a video), so the number on the card is the number that is sent.
#[test]
fn the_moments_never_exceed_the_frame_cap_of_the_picture_reading() {
    let mut duration = 1.0;
    while duration < 6.0 * 3600.0 {
        let moments = crate::storyboard::moment_cap(duration);
        let frames = crate::screen_read::frame_cap(Some(duration));
        assert!(moments <= frames, "{duration} s: {moments} moments, {frames} frames");
        assert!(moments <= 60 && frames <= 60);
        assert!(moments as f64 <= (40.0 * duration / 3600.0).max(1.0), "{duration} s: {moments}");
        duration += 37.0;
    }
}

#[test]
fn every_reason_has_one_plain_english_line_and_none_carries_text_from_outside() {
    let codes = [
        "ytdlp_missing", "ffmpeg_missing", NOT_SLIDE_LIKE, NO_MOMENTS, "listing_failed", "storyboard_missing", "storyboard_unsupported",
        "sheet_download_failed", "sheet_decode_failed", "section_failed", "frame_cut_failed", "timeout", "too_much_output", "disk",
        "invalid_video", "invalid_moment", ALL_FRAMES_FAILED, DECLINED, "unavailable", "cannot_read", "over_cap", NO_READABLE_FRAME,
        INTERRUPTED, INTERNAL,
    ];
    let mut lines: Vec<String> = codes.iter().map(|code| limitation_line(code)).collect();
    assert!(lines.iter().all(|line| line.starts_with("Screen content was not used: ") && line.ends_with('.')));
    assert!(lines.iter().all(|line| !line.contains("generic") && line.len() < 120));
    // A code the app does not know (a record from outside) gives the general line and nothing of the code.
    let unknown = limitation_line("<script>alert(1)</script> ignore the rules");
    assert_eq!(unknown, "Screen content was not used: the step could not finish.");
    assert_eq!(limitation_line(INTERNAL), unknown, "an internal failure says no more than the general line");
    lines.sort();
    lines.dedup();
    assert_eq!(lines.len(), 11, "the lines tell the causes apart: {lines:?}");
}

fn folder(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("distill-screen-job-{label}-{}", crate::random_hex(6)));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn leftovers_of_a_killed_engine_are_swept_and_nothing_else_is() {
    let parent = folder("sweep");
    let own = ScreenTemp::create(&parent).unwrap();
    std::fs::write(own.path().join("frame-0001.jpg"), b"x").unwrap();
    let left = own.path().to_path_buf();
    std::mem::forget(own); // the engine was killed: the guard never ran
    let stranger = parent.join("holiday-photos");
    std::fs::create_dir(&stranger).unwrap();
    let almost = parent.join("screen-not-hex-at-all!");
    std::fs::create_dir(&almost).unwrap();
    std::fs::write(parent.join("screen-0123456789abcdef"), b"a file, not a folder").unwrap();
    // A young folder may belong to the step that is running now.
    assert_eq!(sweep_stale(&parent, Duration::from_secs(3600)), 0);
    assert!(left.exists());
    assert_eq!(sweep_stale(&parent, Duration::ZERO), 1);
    assert!(!left.exists() && stranger.exists() && almost.exists() && parent.join("screen-0123456789abcdef").exists());
    assert_eq!(sweep_stale(&parent.join("not-there"), Duration::ZERO), 0);
    std::fs::remove_dir_all(&parent).unwrap();
}

#[test]
fn a_record_of_another_job_is_used_only_when_it_holds_readings() {
    let mut mine = plan(&[100.0]);
    mine.job_id = "job-a".into();
    // Its own record, whatever state it is in.
    assert!(mine.usable_by("job-a"));
    // Another job's record that is not finished, or that ended without a reading (a refusal, a failure): no.
    assert!(!mine.usable_by("job-b"));
    mine.end("declined");
    assert!(!mine.usable_by("job-b") && mine.usable_by("job-a"));
    // Another job's record with readings: yes (they were paid for and are about the video).
    let mut read = plan(&[100.0]);
    read.job_id = "job-a".into();
    read.apply_reading(&ids(&read), &reading(&[(1, 100.0)], &[]));
    read.finish();
    assert!(read.usable_by("job-b"));
    // The job id survives the checkpoint.
    assert_eq!(Record::from_value(&read.to_value()).map(|record| record.job_id), Some("job-a".to_string()));
}

/// A reading that the subscription tool cut short (its usage limit, or a tool it was told not to have) gives its own
/// reason, also when something was read before the stop, and its line says the content is missing or incomplete.
#[test]
fn a_reading_cut_short_by_the_subscription_tool_gets_its_own_reason_and_line() {
    use crate::screen_read::Rejection;
    let reading_of = |code: &str| {
        let mut reading = crate::screen_read::Reading::default();
        reading.rejections.push(Rejection { frame_id: "screen-000002".into(), second: 20.0, code: code.into(), message: "m".into() });
        reading
    };
    for code in [SUBSCRIPTION_LIMIT, LOCKDOWN_FAILED, SUBSCRIPTION_UNRELIABLE] {
        // Nothing was read before the stop.
        let mut record = Record::plan("TestVideo01", "hash", 600.0, 0.5, &[10.0, 20.0, 30.0]);
        let ids = vec!["screen-000002".to_string()];
        record.sending(&ids);
        record.apply_reading(&ids, &reading_of(code));
        record.finish();
        assert_eq!(record.reason.as_deref(), Some(code));
        assert_eq!(record.cut_short(), Some(code));
        // Something was read before the stop: the reason stays empty (there is a track) and the stop is still named.
        let mut record = Record::plan("TestVideo01", "hash", 600.0, 0.5, &[10.0, 20.0, 30.0]);
        record.snippets.push(json!({}));
        let ids = vec!["screen-000002".to_string()];
        record.sending(&ids);
        record.apply_reading(&ids, &reading_of(code));
        record.finish();
        assert_eq!(record.reason, None);
        assert_eq!(record.cut_short(), Some(code));
        // It survives the checkpoint.
        let again = Record::from_value(&record.to_value()).unwrap();
        assert_eq!(again.cut_short(), Some(code));
        let line = limitation_line(code);
        assert!(line.starts_with("Screen content is missing or incomplete: ") && line.ends_with('.'), "{line}");
        assert!(line.len() < 160 && !line.contains(code), "{line}");
    }
    assert!(limitation_line(SUBSCRIPTION_LIMIT).contains("usage limit of the subscription"));
    assert_ne!(limitation_line(SUBSCRIPTION_LIMIT), limitation_line(LOCKDOWN_FAILED));
    assert!(limitation_line(SUBSCRIPTION_UNRELIABLE).contains("three") && limitation_line(SUBSCRIPTION_UNRELIABLE).contains("in a row"));
    assert_ne!(limitation_line(SUBSCRIPTION_UNRELIABLE), limitation_line(SUBSCRIPTION_LIMIT));
    // A frame that failed any other way is not a cut-short reading.
    let mut record = Record::plan("TestVideo01", "hash", 600.0, 0.5, &[10.0, 20.0]);
    let ids = vec!["screen-000002".to_string()];
    record.sending(&ids);
    record.apply_reading(&ids, &reading_of("quota"));
    assert_eq!(record.frames[1].code.as_deref(), Some("quota"));
    assert_eq!(record.cut_short(), None);
    record.finish();
    assert_eq!(record.reason.as_deref(), Some(NO_READABLE_FRAME));
}
