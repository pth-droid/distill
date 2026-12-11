//! Change `local-sources` (R1): local media files. Test media are made by FFmpeg at test time (tones, a test
//! picture, two tracks of different tones, a video with no audio); no recording of a person is used. Speech
//! recognition is the tone reader of test builds (`audio::use_fixture_asr`), so a transcript names the pitch of
//! the track that was really prepared.

use super::*;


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

struct MemoryListener(tokio::sync::mpsc::UnboundedReceiver<tokio::io::DuplexStream>);

impl axum::serve::Listener for MemoryListener {
    type Io = tokio::io::DuplexStream;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.0.recv().await {
            Some(stream) => (stream, "127.0.0.1:50000".parse().unwrap()),
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok("127.0.0.1:50000".parse().unwrap())
    }
}

/// The real router of the engine (local guard, body limits, every route), reached over HTTP/1.1 bytes in memory.
pub(super) struct Http {
    connections: tokio::sync::mpsc::UnboundedSender<tokio::io::DuplexStream>,
    pub token: String,
}

impl Http {
    pub fn start(library: &Library) -> Self {
        let ui = library.root.join("test-ui");
        std::fs::create_dir_all(&ui).unwrap();
        std::fs::write(ui.join("index.html"), "<meta name=\"distill-token\" content=\"__CSRF_TOKEN__\">").unwrap();
        let (connections, incoming) = tokio::sync::mpsc::unbounded_channel();
        let app = build_router(library.state.clone(), &ui);
        tokio::spawn(async move { axum::serve(MemoryListener(incoming), app).await });
        Self { connections, token: library.state.token.clone() }
    }

    /// Sends one request; the page secret and a local Host are added unless `headers` names them.
    pub async fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> (u16, Value) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut client, server) = tokio::io::duplex(1 << 20);
        self.connections.send(server).unwrap();
        let mut head = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
        let named = |name: &str| headers.iter().any(|(key, _)| key.eq_ignore_ascii_case(name));
        if !named("host") {
            head.push_str("Host: 127.0.0.1:50000\r\n");
        }
        if !named("x-distill") {
            head.push_str(&format!("X-Distill: {}\r\n", self.token));
        }
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
        let body = body.to_vec();
        let writer = tokio::spawn(async move {
            client.write_all(head.as_bytes()).await.unwrap();
            client.write_all(&body).await.unwrap();
            let mut bytes = Vec::new();
            client.read_to_end(&mut bytes).await.unwrap();
            bytes
        });
        let bytes = writer.await.unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head.lines().next().and_then(|line| line.split(' ').nth(1)).and_then(|code| code.parse().ok()).unwrap_or(0);
        (status, serde_json::from_str(body).unwrap_or_else(|_| json!(body)))
    }

    pub async fn post_json(&self, path: &str, body: Value) -> (u16, Value) {
        self.send("POST", path, &[("Content-Type", "application/json")], body.to_string().as_bytes()).await
    }
}

/// The upload of today (an ordinary browser): `POST /api/audio-import`, through the real router.
pub(super) async fn upload_audio(library: &Library, filename: &str, bytes: &[u8], fields: &[(&str, &str)]) -> (StatusCode, Value) {
    let (content_type, body) = multipart(filename, bytes, fields);
    let (status, value) = Http::start(library).send("POST", "/api/audio-import", &[("Content-Type", &content_type)], &body).await;
    (StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), value)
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

pub(super) async fn job_count(library: &Library) -> i64 {
    let pool = library.state.pool().unwrap();
    sqlx::query("SELECT count(*) FROM jobs").fetch_one(&pool).await.unwrap().get(0)
}

/// The upload copies that are still in the temporary folder and have the given size.
pub(super) fn upload_copies_of_size(size: u64) -> usize {
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("distill-upload-"))
        .filter(|entry| entry.metadata().map(|meta| meta.len() == size).unwrap_or(false))
        .count()
}

/// AC-L6: a video with no audio track is refused at import with the message; no job and no temporary file remain.
#[tokio::test(flavor = "multi_thread")]
async fn a_video_with_no_audio_track_is_refused_at_import_and_leaves_nothing() {
    let media = Media::new();
    let library = local_library().await;
    let path = media.make("silent.mp4", &["-f", "lavfi", "-i", "testsrc=size=160x120:rate=5", "-t", "3", "-c:v", "mpeg4"]);
    let bytes = std::fs::read(&path).unwrap();
    let (status, value) = upload_audio(&library, "silent.mp4", &bytes, &[("recording_type", "meeting")]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
    assert_eq!(value["detail"], "This file has no audio track. Choose another file or import a transcript.");
    assert_eq!(job_count(&library).await, 0, "no job is made");
    assert_eq!(upload_copies_of_size(bytes.len() as u64), 0, "the temporary copy is deleted");
}

/// AC-L9: a file over 6 hours is refused at import. The file is 6 h 1 min 40 s of quiet sound at 1000 samples a
/// second (21 MB), made by FFmpeg.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_over_six_hours_is_refused_at_import() {
    let media = Media::new();
    let library = local_library().await;
    let path = media.make("long.wav", &["-f", "lavfi", "-i", "anullsrc=r=1000:cl=mono", "-t", "21700", "-c:a", "pcm_u8"]);
    let bytes = std::fs::read(&path).unwrap();
    let (status, value) = upload_audio(&library, "long.wav", &bytes, &[("recording_type", "meeting")]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}");
    assert_eq!(value["detail"], "Audio is limited to six hours per source. Import shorter sections or a transcript.");
    assert_eq!(job_count(&library).await, 0, "no job is made");
    assert_eq!(upload_copies_of_size(bytes.len() as u64), 0, "the temporary copy is deleted");
}

impl Media {
    /// A video with two audio tracks: track 1 is a 440 Hz tone (Vietnamese, mono, marked default), track 2 an
    /// 880 Hz tone (English, stereo).
    pub fn two_tracks(&self, name: &str) -> PathBuf {
        self.make(
            name,
            &[
                "-f", "lavfi", "-i", "testsrc=size=160x120:rate=5",
                "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=16000",
                "-f", "lavfi", "-i", "sine=frequency=880:sample_rate=16000",
                "-t", "6", "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "mpeg4", "-c:a", "aac", "-ac:a:1", "2",
                "-metadata:s:a:0", "language=vie", "-metadata:s:a:1", "language=eng",
                "-disposition:a:0", "default", "-disposition:a:1", "0",
            ],
        )
    }
}

/// The FFmpeg commands (not FFprobe) recorded in this test process that read the given file (compared without
/// the long-path prefix and in one kind of slash).
pub(super) fn conversions_reading(path: &Path) -> Vec<Vec<String>> {
    let plain = |text: &str| text.trim_start_matches(r"\\?\").replace('/', "\\").to_lowercase();
    let wanted = plain(&path.to_string_lossy());
    crate::audio::recorded_commands()
        .into_iter()
        .filter(|command| command.first().map_or(false, |program| program.to_lowercase().contains("ffmpeg")))
        .filter(|command| command.iter().any(|arg| plain(arg) == wanted))
        .collect()
}

fn map_of(command: &[String]) -> Option<String> {
    command.iter().position(|arg| arg == "-map").and_then(|at| command.get(at + 1).cloned())
}

/// AC-L7 (engine): two audio tracks are listed with the default one chosen first; choosing the second track makes
/// every conversion command use it, and the transcript is the one of the second track. AC-L8 (engine): one track
/// is listed alone.
#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_audio_track_is_the_one_every_conversion_uses() {
    let media = Media::new();
    let library = local_library().await;
    let pool = library.state.pool().unwrap();
    let path = media.two_tracks("two.mkv");
    let (status, value) = upload_audio(&library, "two.mkv", &std::fs::read(&path).unwrap(), &[("recording_type", "meeting")]).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    let job = &value["job"];
    let id = job["id"].as_str().unwrap().to_string();
    let tracks = job["input"]["audio_tracks"].as_array().cloned().unwrap_or_default();
    assert_eq!(tracks.len(), 2, "{job}");
    assert_eq!((tracks[0]["language"].as_str(), tracks[0]["default"].as_bool(), tracks[0]["channels"].as_u64()), (Some("vie"), Some(true), Some(1)));
    assert_eq!((tracks[1]["language"].as_str(), tracks[1]["default"].as_bool(), tracks[1]["channels"].as_u64()), (Some("eng"), Some(false), Some(2)));
    assert_eq!(job["input"]["audio_track"], 0, "the default track is chosen first");
    let duration = job["approval"]["duration"].as_f64().unwrap_or_default();
    assert!((5.5..7.0).contains(&duration), "the card knows the duration: {duration}");

    let (status, value) = approve(&library, &id, json!({"approved": true, "audio_track": 5})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "a track the file does not have: {value}");
    let (status, value) = approve(&library, &id, json!({"approved": true, "audio_track": 1})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["input"]["audio_track"], 1);
    assert!(worker::run_next_job(library.state.clone()).await);
    let source = load_checkpoint_value(&pool, &id, "source").await.unwrap_or_else(|| panic!("no transcript: {:?}", futures_job(&pool, &id)));
    assert_eq!(source["snippets"][0]["text"], "A steady tone at about 880 hertz.");
    let copy = library.root.join(value["input"]["audio_path"].as_str().unwrap());
    let reading = conversions_reading(&copy);
    assert_eq!(reading.len(), 1, "the file is converted once: {reading:?}");
    for command in &reading {
        assert_eq!(map_of(command).as_deref(), Some("0:a:1"), "{command:?}");
    }

    let one = media.video("one.mp4", 440);
    let (status, value) = upload_audio(&library, "one.mp4", &std::fs::read(&one).unwrap(), &[("recording_type", "meeting")]).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    assert_eq!(value["job"]["input"]["audio_tracks"].as_array().map(Vec::len), Some(1));
    assert_eq!(value["job"]["input"]["audio_track"], 0);
}
