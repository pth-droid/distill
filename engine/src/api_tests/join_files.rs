//! Change `join-files`: files that belong to one group become one page. The files are real jobs in the real worker, on a
//! fresh temporary library; the AI is the fixture.

use super::*;

fn source(label: &str, length: f64) -> Value {
    let snippets: Vec<Value> = (0..6)
        .map(|at| json!({"id": format!("s{:06}", at + 1), "text": format!("{label}: sentence {} says one thing about {label}.", at + 1), "start": at as f64 * length / 6.0, "end": (at as f64 + 1.0) * length / 6.0}))
        .collect();
    let mut source = json!({"source_id": label, "title": label, "language": "en", "snippets": snippets, "metadata": {"duration": length}});
    models::normalize_transcript(&mut source).unwrap();
    source
}

async fn member(library: &Library, group: &str, index: usize, total: usize, name: &str, ready: Option<Value>) -> String {
    let pool = library.state.pool().unwrap();
    let input = json!({"kind": "import", "title": name, "preferences": Value::Object(default_settings()),
        "join": {"group": group, "index": index, "total": total, "part": name, "title": "The course"}});
    let id = create_job_row(&pool, &input, "queued").await.unwrap();
    if let Some(source) = ready {
        sqlx::query("INSERT INTO checkpoints(job_id,name,value,updated_at) VALUES(?,?,?,?)").bind(&id).bind("source").bind(source.to_string()).bind(utcnow()).execute(&pool).await.unwrap();
    }
    id
}

async fn states(library: &Library, ids: &[String]) -> Vec<String> {
    let mut states = Vec::new();
    for id in ids {
        states.push(job_row(&library.state.pool().unwrap(), id).await.unwrap().unwrap()["state"].as_str().unwrap().to_string());
    }
    states
}

async fn run_all(library: &Library) {
    for _ in 0..6 {
        if !worker::run_next_job(library.state.clone()).await {
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn three_files_make_one_page_with_a_chapter_for_each() {
    let library = library().await;
    // Made in another order than they are numbered; the numbers decide the order of the chapters.
    let third = member(&library, "g1", 2, 3, "Session 3", Some(source("Gamma", 600.0))).await;
    let first = member(&library, "g1", 0, 3, "Session 1", Some(source("Alpha", 900.0))).await;
    let second = member(&library, "g1", 1, 3, "Session 2", Some(source("Beta", 300.0))).await;
    run_all(&library).await;
    let ids = [third.clone(), first.clone(), second.clone()];
    let mut seen = states(&library, &ids).await;
    seen.sort();
    assert_eq!(seen, ["complete", "joined", "joined"], "{seen:?}");
    // The page belongs to the first file the worker took, and it knows the three chapters in the order of the numbers.
    let page = job_row(&library.state.pool().unwrap(), &third).await.unwrap().unwrap();
    assert_eq!(page["state"], "complete", "{page}");
    let knowledge: Value = serde_json::from_str(&std::fs::read_to_string(artifact_dir(&library.state.storage(), &third).unwrap().join("knowledge.json")).unwrap()).unwrap();
    let titles: Vec<&str> = knowledge["chapters"].as_array().unwrap().iter().filter_map(|chapter| chapter["title"].as_str()).collect();
    assert_eq!(titles, ["Session 1", "Session 2", "Session 3"], "{knowledge}");
    // The page names the file before a time, so "Session 2, 5:00" can be shown for a passage of the second file.
    let page_html = std::fs::read_to_string(artifact_dir(&library.state.storage(), &third).unwrap().join("page.html")).unwrap();
    if let Ok(copy) = std::env::var("DISTILL_KEEP_JOIN_PAGE") { std::fs::write(copy, &page_html).unwrap(); }
    assert!(page_html.contains(r#""joined": [{"#) && page_html.contains(r#""title": "Session 2""#), "the page does not carry where each file starts");
    if let Ok(copy) = std::env::var("DISTILL_KEEP_JOIN_PAGE") {
        std::fs::write(copy, &page_html).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_waits_until_the_last_one_has_its_text() {
    let library = library().await;
    let first = member(&library, "g2", 0, 2, "Session 1", Some(source("Alpha", 900.0))).await;
    // The second file is not made yet (its recording is still being read): the first one waits.
    run_all(&library).await;
    assert_eq!(states(&library, &[first.clone()]).await, ["joined_wait"]);
    let second = member(&library, "g2", 1, 2, "Session 2", Some(source("Beta", 900.0))).await;
    run_all(&library).await;
    let mut seen = states(&library, &[first, second]).await;
    seen.sort();
    assert_eq!(seen, ["complete", "joined"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_file_stops_the_page_with_a_plain_message() {
    let library = library().await;
    let first = member(&library, "g3", 0, 2, "Session 1", Some(source("Alpha", 900.0))).await;
    let second = member(&library, "g3", 1, 2, "Session 2", Some(source("Beta", 900.0))).await;
    sqlx::query("UPDATE jobs SET state='cancelled' WHERE id=?").bind(&second).execute(&library.state.pool().unwrap()).await.unwrap();
    run_all(&library).await;
    let job = job_row(&library.state.pool().unwrap(), &first).await.unwrap().unwrap();
    assert_eq!(job["state"], "failed", "{job}");
    assert!(job["error"]["message"].as_str().unwrap().contains("was stopped"), "{job}");
}

/// Recordings come in through the import routes, which write the job's input a second time once the audio is known. The
/// group of the file must still be in the job after that, or every recording becomes a page of its own. Both ways in are
/// tried: the upload of an ordinary browser, and the file read in place in the Distill window.
#[tokio::test(flavor = "multi_thread")]
async fn two_recordings_sent_as_one_group_make_one_page() {
    use super::local_sources::{approve, choose, local_library, multipart, Http, Media};
    let media = Media::new();
    for window in [false, true] {
        let library = local_library().await;
        library.state.local_files.set_desktop(window);
        let http = Http::start(&library);
        let pool = library.state.pool().unwrap();
        let mut ids = Vec::new();
        for (index, (name, hertz, seconds)) in [("Session 1.mov", 440, 7), ("Session 2.mkv", 660, 9)].into_iter().enumerate() {
            let path = media.video_of(&format!("{window}-{name}"), hertz, seconds);
            let group = json!({"group": "g4", "index": index, "total": 2, "part": name.split('.').next().unwrap()}).to_string();
            let (status, value) = if window {
                let body = json!({"handle": choose(&library, &path), "recording_type": "meeting"}).to_string();
                http.send("POST", "/api/local-import", &[("Content-Type", "application/json"), ("x-distill-join", &group)], body.as_bytes()).await
            } else {
                let (content_type, body) = multipart(name, &std::fs::read(&path).unwrap(), &[("recording_type", "meeting")]);
                http.send("POST", "/api/audio-import", &[("Content-Type", &content_type), ("x-distill-join", &group)], &body).await
            };
            assert_eq!(status, 201, "window {window}, {name}: {value}");
            let join = &value["job"]["input"]["join"];
            assert_eq!((join["group"].as_str(), join["index"].as_u64()), (Some("g4"), Some(index as u64)), "window {window}, {name}: the job lost its group: {}", value["job"]["input"]);
            ids.push(value["job"]["id"].as_str().unwrap().to_string());
        }
        for id in &ids {
            let (status, value) = approve(&library, id, json!({"approved": true})).await;
            assert_eq!(status, StatusCode::OK, "window {window}: {value}");
        }
        run_all(&library).await;
        let mut pages = Vec::new();
        for id in &ids {
            pages.push(job_row(&pool, id).await.unwrap().unwrap());
        }
        let mut seen: Vec<&str> = pages.iter().filter_map(|job| job["state"].as_str()).collect();
        seen.sort();
        assert_eq!(seen, ["complete", "joined"], "window {window}: {pages:?}");
        let page = pages.iter().find(|job| job["state"] == "complete").and_then(|job| job["id"].as_str()).unwrap();
        let knowledge: Value = serde_json::from_str(&std::fs::read_to_string(artifact_dir(&library.state.storage(), page).unwrap().join("knowledge.json")).unwrap()).unwrap();
        let titles: Vec<&str> = knowledge["chapters"].as_array().unwrap().iter().filter_map(|chapter| chapter["title"].as_str()).collect();
        assert_eq!(titles, ["Session 1", "Session 2"], "window {window}: {knowledge}");
    }
}
