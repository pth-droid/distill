//! The background music: what a video job makes of it, and the person's own file.

use super::super::local_sources::{multipart, Http};
use super::*;

/// A video without voice has the music alone, and one with voice has both; the saved entry says which music.
#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_track_goes_into_the_sound_of_the_video() {
    let studio = Studio::new().await;
    let id = studio.queue(json!({"format": "upright", "voice": false, "music": "carefree"})).await;
    assert_eq!(studio.job(&id).await["input"]["music"], "carefree");
    assert!(studio.run().await);
    let job = studio.job(&id).await;
    assert_eq!(job["state"], "complete", "{job}");
    let seconds = studio.steps.shows()[0]["frames"].as_f64().unwrap() / 30.0;
    assert!(studio.steps.seen().contains(&format!("sound of 0 clips and music, {seconds:.3} s")), "{:?}", studio.steps.seen());
    assert!(!studio.left_in(&id).iter().any(|name| name.contains("music") || name.contains("sound")), "{:?}", studio.left_in(&id));
    let status = studio.status().await;
    let made = &status["videos"]["upright"];
    assert_eq!(made["voice"], false, "{status}");
    assert_eq!((made["music"]["id"].as_str(), made["music"]["name"].as_str()), (Some("carefree"), Some("Carefree")));
    assert!(made["music"]["credit"].as_str().unwrap().starts_with("\"Carefree\" Kevin MacLeod"), "{made}");
    assert_eq!(status["job"]["music"], "carefree");
    // The author is on the end card of the video.
    let show = &studio.steps.shows()[0];
    assert_eq!(show["scenes"].as_array().unwrap().last().unwrap()["music_credit"], "Kevin MacLeod (CC BY 4.0)");
    assert!(studio.voice.seen().is_empty());

    let job = studio.made(json!({"format": "wide", "voice": true, "paid_usage_approved": true, "music": "wallpaper"})).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert!(studio.steps.seen().iter().any(|line| line.contains("clips and music") && !line.starts_with("sound of 0 ")), "{:?}", studio.steps.seen());
    let made = &studio.status().await["videos"]["wide"];
    assert_eq!((made["voice"].as_bool(), made["music"]["id"].as_str()), (Some(true), Some("wallpaper")));
}

/// `auto` takes the track by the mood that the writer of the script named; a script without one gets the calm track.
#[tokio::test(flavor = "multi_thread")]
async fn the_app_picks_the_track_by_the_mood_of_the_script() {
    let studio = Studio::new().await;
    let job = studio.made(json!({"format": "upright", "voice": false, "music": "auto"})).await;
    assert_eq!(job["state"], "complete", "{job}");
    let status = studio.status().await;
    let music = &status["videos"]["upright"]["music"];
    assert_eq!((music["id"].as_str(), music["auto"].as_bool()), (Some("easy-lemon"), Some(true)), "{status}");
    assert_eq!(status["job"]["music"], "auto");
    assert!(music["credit"].as_str().unwrap().starts_with("\"Easy Lemon\" Kevin MacLeod"), "{status}");

    let mut script: Value = serde_json::from_str(&studio.text("script.json")).unwrap();
    script["mood"] = json!("curious");
    std::fs::write(studio.video("script.json"), script.to_string()).unwrap();
    let job = studio.made(json!({"format": "wide", "voice": false, "music": "auto"})).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!(studio.status().await["videos"]["wide"]["music"]["id"], "sneaky-snitch");
}

/// Music that is not there is refused before there is a job. A person's file is kept by a form of its own, which takes more
/// than the usual size of a request.
#[tokio::test(flavor = "multi_thread")]
async fn a_persons_own_file_is_kept_and_used() {
    let studio = Studio::new().await;
    let (status, value) = studio.post(json!({"format": "upright", "voice": false, "music": "../own"})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
    assert_eq!(value["fields"], json!(["body.music"]));
    let (status, value) = studio.post(json!({"format": "upright", "voice": false, "music": "own"})).await;
    assert_eq!((status, value["code"].as_str()), (StatusCode::CONFLICT, Some("music_missing")), "{value}");
    assert_eq!(job_count(&studio).await, 0);

    let http = Http::start(&studio.library);
    let upload = |name: &str, bytes: Vec<u8>| multipart(name, &bytes, &[]);
    // Three megabytes: more than the router takes without being told.
    let mut song = b"ID3".to_vec();
    song.resize(3 * 1024 * 1024, 0);
    let (content_type, body) = upload("Bài của tôi.mp3", song);
    let (status, value) = http.send("POST", "/api/video/music", &[("Content-Type", &content_type)], &body).await;
    assert_eq!((status, &value["own"]), (200, &json!({"name": "Bài của tôi.mp3"})), "{value}");
    let (status, value) = http.send("GET", "/api/video/music", &[], b"").await;
    assert_eq!((status, &value["own"]["name"], &value["tracks"][0]["id"]), (200, &json!("Bài của tôi.mp3"), &json!("carefree")));

    let mut large = b"ID3".to_vec();
    large.resize(20 * 1024 * 1024 + 1, 0);
    let (content_type, body) = upload("long.mp3", large);
    let (status, value) = http.send("POST", "/api/video/music", &[("Content-Type", &content_type)], &body).await;
    assert_eq!((status, value["code"].as_str()), (413, Some("music_too_large")), "{value}");
    let (content_type, body) = upload("page.mp3", b"<html>".to_vec());
    let (status, value) = http.send("POST", "/api/video/music", &[("Content-Type", &content_type)], &body).await;
    assert_eq!((status, value["code"].as_str()), (409, Some("music_bad")), "{value}");

    let job = studio.made(json!({"format": "upright", "voice": false, "music": "own"})).await;
    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!(studio.status().await["videos"]["upright"]["music"], json!({"id": "own", "name": "Bài của tôi.mp3", "credit": null}));
    // Nothing is known of the author of a person's own file, so the end card says nothing about it.
    assert!(studio.steps.shows()[0]["scenes"].as_array().unwrap().last().unwrap().get("music_credit").is_none());
}
