//! The two voice services (change summary-video, task T8, AC-V35): which one a video uses, and what a yes covers.

use super::super::local_sources::{multipart, Http};
use super::create::{chart_srt, Start};
use super::*;

/// The ids of the services that were asked, one for each request.
fn asked_services(voice: &VoiceStandIn) -> Vec<&'static str> {
    voice.seen().iter().map(|seen| seen.service()).collect()
}

async fn choose_service(library: &Library, id: &str) {
    let (status, value) = put_settings(library, json!({"voice_service": id})).await;
    assert_eq!((status, value["preferences"]["voice_service"].as_str()), (StatusCode::OK, Some(id)), "{value}");
}

/// A request for a spoken video with a yes that names a service.
fn spoken_by(format: &str, service: &str) -> Value {
    json!({"format": format, "voice": true, "paid_usage_approved": true, "voice_service": service})
}

/// The saved clips and their records, as (name, bytes).
fn clip_files(studio: &Studio) -> Vec<(String, Vec<u8>)> {
    records(&studio.video("voice"))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_settings_name_the_service_and_take_two_ids_only() {
    let studio = Studio::new().await;
    assert_eq!(saved_settings(&studio.library).await["voice_service"], "gemini");
    for (id, name) in [("soniox", "Soniox"), ("gemini", "Gemini")] {
        choose_service(&studio.library, id).await;
        let wanted = json!({"ready": true, "service": name, "id": id});
        let (_, value) = body_of(video::routes::available(State(studio.library.state.clone())).await).await;
        assert_eq!(value["voice"], wanted);
        assert_eq!(studio.status().await["voice"], wanted);
    }
    for wrong in [json!("Soniox"), json!("elevenlabs"), json!(""), json!(1), json!(["soniox"])] {
        let (status, value) = put_settings(&studio.library, json!({"voice_service": wrong})).await;
        assert_eq!((status, &value["fields"]), (StatusCode::UNPROCESSABLE_ENTITY, &json!(["body.voice_service"])), "{wrong}");
    }
    assert_eq!(saved_settings(&studio.library).await["voice_service"], "gemini");
}

/// AC-V17: the choice of a service changes nothing in a job that makes a piece, and it is not in the preferences of any job.
#[tokio::test(flavor = "multi_thread")]
async fn the_choice_of_a_service_is_in_no_preferences() {
    let plain = Start::new().await;
    let (_, before) = plain.import(&[]).await;
    let start = Start::new().await;
    choose_service(&start.library, "soniox").await;
    let (_, after) = start.import(&[("preference_json", r#"{"voice_service":"soniox"}"#)]).await;
    assert_eq!(after["job"]["input"], before["job"]["input"], "{after}");
    let (_, value) = start.import(&[("video_json", r#"{"format":"wide","voice":false}"#)]).await;
    assert!(value["job"]["input"]["preferences"].get("voice_service").is_none(), "{value}");
}

/// AC-V35: the clips come from the chosen service only; a second shape asks for nothing; after a change of service the
/// clips are made again, with a yes, and the clips of the other service stay as they are.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_service_makes_the_clips_again_with_a_yes_and_keeps_the_others() {
    let studio = Studio::new().await;
    choose_service(&studio.library, "soniox").await;
    let job = studio.made(spoken("upright")).await;
    assert_eq!((job["state"].as_str(), job["input"]["voice_service"].as_str()), (Some("complete"), Some("soniox")), "{job}");
    let count = studio.voice.seen().len();
    assert!(count > 0);
    assert_eq!(asked_services(&studio.voice), vec!["soniox"; count]);
    let of_soniox = clip_files(&studio);
    for (_, bytes) in of_soniox.iter().filter(|(name, _)| name.ends_with(".json")) {
        let record: Value = serde_json::from_slice(bytes).unwrap();
        assert_eq!((record["service"].as_str(), record["model"].as_str()), (Some("soniox"), Some("tts-rt-v2")), "{record}");
    }
    let job = studio.made(spoken("wide")).await;
    assert_eq!((job["state"].as_str(), studio.voice.seen().len()), (Some("complete"), count), "the second shape was paid for: {job}");

    choose_service(&studio.library, "gemini").await;
    let (status, value) = studio.post(json!({"format": "wide", "voice": true})).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("paid_approval")), "{value}");
    assert!(value["detail"].as_str().unwrap().contains("Gemini"), "{value}");
    let job = studio.made(spoken("wide")).await;
    assert_eq!((job["state"].as_str(), job["input"]["voice_service"].as_str()), (Some("complete"), Some("gemini")), "{job}");
    assert_eq!(asked_services(&studio.voice), [vec!["soniox"; count], vec!["gemini"; count]].concat());
    let both = clip_files(&studio);
    assert_eq!(both.len(), of_soniox.len() * 2);
    assert!(of_soniox.iter().all(|file| both.contains(file)), "a clip of the other service was changed");

    // Back to the first service: its clips are still good, so nothing is asked for.
    let job = studio.made(spoken_by("upright", "soniox")).await;
    assert_eq!((job["state"].as_str(), studio.voice.seen().len()), (Some("complete"), count * 2), "{job}");
}

/// AC-V35: the yes names the service. The job uses that one, whatever the settings say then or later, also when it goes on
/// after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn the_job_keeps_the_service_that_the_yes_named() {
    for (named, other) in [("gemini", "soniox"), ("soniox", "gemini")] {
        // The settings already name the other service when the yes comes.
        let studio = Studio::new().await;
        choose_service(&studio.library, other).await;
        let job = studio.made(spoken_by("upright", named)).await;
        assert_eq!((job["state"].as_str(), job["input"]["voice_service"].as_str()), (Some("complete"), Some(named)), "{job}");
        assert!(asked_services(&studio.voice).iter().all(|service| *service == named), "{named}");
        assert_eq!(studio.status().await["job"]["voice_service"], named);

        // They change while the job waits, and the app ends in the middle of it.
        let studio = Studio::new().await;
        choose_service(&studio.library, named).await;
        let id = studio.queue(spoken("upright")).await;
        choose_service(&studio.library, other).await;
        sqlx::query("UPDATE jobs SET state='rendering', lease_owner='gone', lease_until=1 WHERE id=?").bind(&id).execute(&studio.pool()).await.unwrap();
        assert!(studio.run().await);
        let job = studio.job(&id).await;
        assert_eq!((job["state"].as_str(), job["input"]["voice_service"].as_str()), (Some("complete"), Some(named)), "{job}");
        let services = asked_services(&studio.voice);
        assert!(!services.is_empty() && services.iter().all(|service| *service == named), "{named}: {services:?}");
    }
}

/// AC-V35: a retry that names another service needs its own yes or the standing setting; one that names none keeps the
/// service of the job and its yes.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_with_another_service_needs_its_own_yes() {
    let studio = Studio::new().await;
    studio.voice.answer_next([Answer::Status(503)]);
    let id = studio.made(spoken_by("upright", "gemini")).await["id"].as_str().unwrap().to_string();
    assert_eq!(asked_services(&studio.voice), ["gemini"]);
    let before = studio.job(&id).await;

    for wrong in [json!("Gemini"), json!("other"), json!(7)] {
        let (status, value) = retry(&studio, &id, json!({"voice_service": wrong, "paid_usage_approved": true})).await;
        assert_eq!((status, &value["fields"]), (StatusCode::UNPROCESSABLE_ENTITY, &json!(["body.voice_service"])), "{value}");
    }
    let (status, value) = retry(&studio, &id, json!({"voice_service": "soniox"})).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("paid_approval")), "{value}");
    assert!(value["detail"].as_str().unwrap().contains("Soniox"), "{value}");
    assert_eq!(studio.job(&id).await, before, "a refused retry changed the job");
    assert!(!studio.run().await);

    // No service named: the job's own, although the settings name the other one.
    choose_service(&studio.library, "soniox").await;
    studio.voice.answer_next([Answer::Status(503)]);
    let (status, value) = retry(&studio, &id, json!({})).await;
    assert_eq!((status, value["input"]["voice_service"].as_str()), (StatusCode::OK, Some("gemini")), "{value}");
    assert!(studio.run().await);
    assert_eq!(asked_services(&studio.voice), ["gemini", "gemini"]);

    let (status, value) = retry(&studio, &id, json!({"voice_service": "soniox", "paid_usage_approved": true})).await;
    assert_eq!((status, value["input"]["voice_service"].as_str(), value["input"]["voice_approved"].as_bool()), (StatusCode::OK, Some("soniox"), Some(true)), "{value}");
    assert!(studio.run().await);
    assert_eq!(studio.job(&id).await["state"], "complete");
    assert!(asked_services(&studio.voice)[2..].iter().all(|service| *service == "soniox"));
}

/// The standing setting is a yes for a retry with another service. It is not saved as a yes that a person gave, so the old
/// yes, which named the first service, does not stand for the second one when the setting is off again.
#[tokio::test(flavor = "multi_thread")]
async fn the_standing_setting_lets_a_retry_change_the_service_and_leaves_no_yes_behind() {
    let studio = Studio::new().await;
    studio.voice.answer_next([Answer::Status(503)]);
    let id = studio.made(spoken_by("upright", "gemini")).await["id"].as_str().unwrap().to_string();
    put_settings(&studio.library, json!({"allow_paid_llm": true})).await;
    let (status, value) = retry(&studio, &id, json!({"voice_service": "soniox"})).await;
    assert_eq!((status, value["input"]["voice_service"].as_str(), value["input"]["voice_approved"].as_bool()), (StatusCode::OK, Some("soniox"), Some(false)), "{value}");
    put_settings(&studio.library, json!({"allow_paid_llm": false})).await;
    assert!(studio.run().await);
    assert_eq!(studio.job(&id).await["error"]["code"], "paid_approval");
    assert_eq!(asked_services(&studio.voice), ["gemini"], "the yes for one service paid for the other");
}

/// A job from before this change has no service in its input: it is Gemini, whatever the settings say.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_without_a_service_is_gemini() {
    let studio = Studio::new().await;
    let id = studio.queue(spoken("upright")).await;
    sqlx::query("UPDATE jobs SET input=json_remove(input,'$.voice_service') WHERE id=?").bind(&id).execute(&studio.pool()).await.unwrap();
    choose_service(&studio.library, "soniox").await;
    assert_eq!(studio.status().await["job"]["voice_service"], "gemini");
    studio.voice.answer_next([Answer::Status(503)]);
    assert!(studio.run().await);
    // Its yes does not cover a retry with the other service.
    let (status, value) = retry(&studio, &id, json!({"voice_service": "soniox"})).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("paid_approval")), "{value}");
    assert_eq!(retry(&studio, &id, json!({})).await.0, StatusCode::OK);
    assert!(studio.run().await);
    assert_eq!(studio.job(&id).await["state"], "complete");
    assert!(asked_services(&studio.voice).iter().all(|service| *service == "gemini"));

    // A service that this version does not know pays for nothing.
    let id = studio.queue(json!({"format": "wide", "voice": true, "paid_usage_approved": true, "voice_service": "soniox"})).await;
    sqlx::query("UPDATE jobs SET input=json_set(input,'$.voice_service','later') WHERE id=?").bind(&id).execute(&studio.pool()).await.unwrap();
    let paid = studio.voice.seen().len();
    assert!(studio.run().await);
    assert_eq!((studio.job(&id).await["state"].as_str(), studio.voice.seen().len()), (Some("failed"), paid));
}

/// The route of a finished piece refuses an unknown service, also for a silent video, and queues nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_service_is_refused_for_a_finished_piece() {
    let studio = Studio::new().await;
    for wrong in [json!("other"), json!(""), json!(true)] {
        for voice in [true, false] {
            let (status, value) = studio.post(json!({"format": "wide", "voice": voice, "paid_usage_approved": true, "voice_service": wrong})).await;
            assert_eq!((status, &value["fields"]), (StatusCode::UNPROCESSABLE_ENTITY, &json!(["body.voice_service"])), "{wrong}");
        }
    }
    assert_eq!(job_count(&studio).await, 0);
}

/// Each service has its own key, and the message says where that key is set up.
#[tokio::test(flavor = "multi_thread")]
async fn the_key_of_one_service_does_not_open_the_other() {
    let mut studio = Studio::new().await;
    for (with_key, without, place) in [("gemini", "soniox", "Settings, under Services API Key"), ("soniox", "gemini", "Settings, under Services API Key")] {
        studio.library.state.video = StepSet::of(VideoStandIn::with_key_of(with_key, &studio.voice.address, KEY));
        let (status, value) = studio.post(spoken_by("wide", without)).await;
        assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("voice_not_set_up")), "{value}");
        assert!(value["detail"].as_str().unwrap().contains(place), "{value}");
        choose_service(&studio.library, without).await;
        assert_eq!(studio.status().await["voice"]["ready"], false);
        choose_service(&studio.library, with_key).await;
        assert_eq!(studio.status().await["voice"]["ready"], true);
    }
}

/// AC-V35 at Create: both kinds of start row carry the service that the yes named to the video job. Left out it is the one
/// of the settings at that moment.
#[tokio::test(flavor = "multi_thread")]
async fn the_start_row_carries_the_service_to_the_video_job() {
    for (choice, wanted) in [(r#"{"format":"wide","voice":true,"voice_service":"gemini"}"#, "gemini"), (r#"{"format":"wide","voice":true}"#, "soniox")] {
        let start = Start::new().await;
        choose_service(&start.library, "soniox").await;
        let (status, value) = start.import(&[("video_json", choice), ("paid_usage_approved", "true")]).await;
        assert_eq!((status, value["job"]["input"]["video"]["voice_service"].as_str()), (201, Some(wanted)), "{value}");
        choose_service(&start.library, if wanted == "gemini" { "soniox" } else { "gemini" }).await;
        assert!(start.run().await && start.run().await);
        let video = start.jobs().await.pop().unwrap();
        assert_eq!((video["state"].as_str(), video["input"]["voice_service"].as_str()), (Some("complete"), Some(wanted)), "{video}");
        let services = asked_services(&start.voice);
        assert!(!services.is_empty() && services.iter().all(|service| *service == wanted), "{services:?}");
    }

    let start = Start::new().await;
    let http = Http::start(&start.library);
    let link = |service: Value| json!({"url": "https://www.youtube.com/watch?v=L_Guz73e6fw", "paid_usage_approved": true, "video": {"format": "wide", "voice": true, "voice_service": service}});
    let (status, value) = http.post_json("/api/jobs", link(json!("other"))).await;
    assert_eq!((status, &value["fields"]), (422, &json!(["body.video.voice_service"])), "{value}");
    let (status, value) = start.import(&[("video_json", r#"{"format":"wide","voice":true,"voice_service":"other"}"#), ("paid_usage_approved", "true")]).await;
    assert_eq!((status, &value["fields"]), (422, &json!(["body.video_json.voice_service"])), "{value}");
    assert!(start.jobs().await.is_empty());
    let (status, value) = http.post_json("/api/jobs", link(json!("soniox"))).await;
    assert_eq!((status, &value["job"]["input"]["video"]), (201, &json!({"format": "wide", "voice": true, "voice_service": "soniox", "voice_approved": true})), "{value}");
}

/// A piece that was started before this change has a choice without a service: its video is Gemini.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_choice_of_the_start_row_is_gemini() {
    let start = Start::new().await;
    let (content_type, body) = multipart("quay.srt", chart_srt().as_bytes(), &[("video_json", r#"{"format":"wide","voice":true}"#), ("paid_usage_approved", "true")]);
    let (status, _) = Http::start(&start.library).send("POST", "/api/import", &[("Content-Type", &content_type)], &body).await;
    assert_eq!(status, 201);
    sqlx::query("UPDATE jobs SET input=json_remove(input,'$.video.voice_service')").execute(&start.library.state.pool().unwrap()).await.unwrap();
    choose_service(&start.library, "soniox").await;
    assert!(start.run().await && start.run().await);
    let services = asked_services(&start.voice);
    assert!(!services.is_empty() && services.iter().all(|service| *service == "gemini"), "{services:?}");
}
