//! Change `local-sources` (R1): local media files. Test media are made by FFmpeg at test time (tones, a test
//! picture, two tracks of different tones, a video with no audio); no recording of a person is used. Speech
//! recognition is the tone reader of test builds (`audio::use_fixture_asr`), so a transcript names the pitch of
//! the track that was really prepared.

use super::*;
use axum::extract::FromRequest as _;

pub(super) struct Media {
    pub folder: PathBuf,
}

impl Media {
    pub fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("distill-media-test-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder }
    }

    /// Runs FFmpeg with the given input and output options and returns the made file.
    pub fn make(&self, name: &str, args: &[&str]) -> PathBuf {
        let ffmpeg = crate::ffmpeg::find("ffmpeg").expect("FFmpeg is needed to make the test media");
        let path = self.folder.join(name);
        let output = std::process::Command::new(ffmpeg)
            .args(["-nostdin", "-v", "error", "-y"])
            .args(args)
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success(), "FFmpeg could not make {name}: {}", String::from_utf8_lossy(&output.stderr));
        path
    }

    /// A short video with a test picture and one tone.
    pub fn video(&self, name: &str, hertz: u32) -> PathBuf {
        let tone = format!("sine=frequency={hertz}:sample_rate=16000");
        self.make(
            name,
            &["-f", "lavfi", "-i", "testsrc=size=160x120:rate=5", "-f", "lavfi", "-i", &tone, "-t", "6", "-c:v", "mpeg4", "-c:a", "aac"],
        )
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub(super) fn multipart(filename: &str, bytes: &[u8], fields: &[(&str, &str)]) -> (String, Vec<u8>) {
    let boundary = format!("----distill{}", random_hex(8));
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    }
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// The upload of today (an ordinary browser): `POST /api/audio-import`.
pub(super) async fn upload_audio(library: &Library, filename: &str, bytes: &[u8], fields: &[(&str, &str)]) -> (StatusCode, Value) {
    let (content_type, body) = multipart(filename, bytes, fields);
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/api/audio-import")
        .header(header::CONTENT_TYPE, content_type)
        .body(axum::body::Body::from(body))
        .unwrap();
    let form = match UploadForm::from_request(request, &library.state).await {
        Ok(form) => form,
        Err(response) => return body_of(response).await,
    };
    body_of(audio_import(State(library.state.clone()), form).await).await
}

pub(super) async fn approve(library: &Library, id: &str, body: Value) -> (StatusCode, Value) {
    body_of(approve_job(State(library.state.clone()), RoutePath(id.to_string()), Json(body)).await).await
}

/// A library whose meetings are transcribed on this computer, so no paid service is asked.
pub(super) async fn local_library() -> Library {
    crate::audio::use_fixture_asr();
    let library = library().await;
    let (status, value) = put_settings(&library, json!({"transcription_providers": {"meeting": "local", "lecture": "local", "video": "local"}})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    library
}

/// AC-L3: a `.mov` file and a `.mkv` file each give a job and a transcript.
#[tokio::test(flavor = "multi_thread")]
async fn a_mov_file_and_a_mkv_file_each_give_a_job_and_a_transcript() {
    let media = Media::new();
    for (name, hertz) in [("talk.mov", 440), ("talk.mkv", 660)] {
        let library = local_library().await;
        let path = media.video(name, hertz);
        let (status, value) = upload_audio(&library, name, &std::fs::read(&path).unwrap(), &[("recording_type", "meeting")]).await;
        assert_eq!(status, StatusCode::CREATED, "{name}: {value}");
        let id = value["job"]["id"].as_str().unwrap().to_string();
        assert_eq!(value["job"]["state"], "awaiting_approval", "{name}");
        let (status, value) = approve(&library, &id, json!({"approved": true})).await;
        assert_eq!(status, StatusCode::OK, "{name}: {value}");
        assert!(worker::run_next_job(library.state.clone()).await);
        let pool = library.state.pool().unwrap();
        let source = load_checkpoint_value(&pool, &id, "source").await.unwrap_or_else(|| {
            panic!("{name}: no transcript; job {:?}", futures_job(&pool, &id))
        });
        let text = source["snippets"][0]["text"].as_str().unwrap_or_default().to_string();
        assert_eq!(text, format!("A steady tone at about {hertz} hertz."), "{name}");
    }
}

pub(super) fn futures_job(pool: &SqlitePool, id: &str) -> Option<Value> {
    let pool = pool.clone();
    let id = id.to_string();
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(async move { job_row(&pool, &id).await.ok().flatten() }))
}
