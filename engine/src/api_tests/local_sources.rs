//! Change `local-sources` (R1): local media files. Test media are made by FFmpeg at test time (tones, a test
//! picture, two tracks of different tones, a video with no audio); no recording of a person is used. Speech
//! recognition is the tone reader of test builds (`audio::use_fixture_asr`), so a transcript names the pitch of
//! the track that was really prepared.

use super::*;
use std::time::Duration;


pub(super) struct Media {
    pub folder: PathBuf,
}

impl Media {
    pub fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("distill-media-test-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder }
    }

    /// Runs FFmpeg with the given input and output options and returns the made file. A random comment inside makes
    /// its bytes different from those of every other made file (see `upload_copies_of`).
    pub fn make(&self, name: &str, args: &[&str]) -> PathBuf {
        let ffmpeg = crate::ffmpeg::find("ffmpeg").expect("FFmpeg is needed to make the test media");
        let path = self.folder.join(name);
        let output = std::process::Command::new(ffmpeg)
            .args(["-nostdin", "-v", "error", "-y"])
            .args(args)
            .args(["-metadata", &format!("comment={}", random_hex(8))])
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success(), "FFmpeg could not make {name}: {}", String::from_utf8_lossy(&output.stderr));
        path
    }

    /// A short video (6 s) with a test picture and one tone.
    pub fn video(&self, name: &str, hertz: u32) -> PathBuf {
        self.video_of(name, hertz, 6)
    }

    /// The same with its own length, so its size differs from the files that parallel tests upload.
    pub fn video_of(&self, name: &str, hertz: u32, seconds: u32) -> PathBuf {
        let tone = format!("sine=frequency={hertz}:sample_rate=16000");
        let length = seconds.to_string();
        self.make(
            name,
            &["-f", "lavfi", "-i", "testsrc=size=160x120:rate=5", "-f", "lavfi", "-i", &tone, "-t", &length, "-c:v", "mpeg4", "-c:a", "aac"],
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

/// The upload copies of a made file that are still in the temporary folder. All programs on the computer share that
/// folder, also a second run of these tests with files of the same sizes, so the bytes are compared.
pub(super) fn upload_copies_of(bytes: &[u8]) -> usize {
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("distill-upload-"))
        .filter(|entry| entry.metadata().map(|meta| meta.len() == bytes.len() as u64).unwrap_or(false))
        .filter(|entry| std::fs::read(entry.path()).map(|copy| copy == bytes).unwrap_or(false))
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
    assert_eq!(upload_copies_of(&bytes), 0, "the temporary copy is deleted");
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
    assert_eq!(upload_copies_of(&bytes), 0, "the temporary copy is deleted");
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

/// The place a path leads to, also when the file is deleted by now: its nearest folder that still exists, resolved,
/// and the rest of the path.
fn place(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|part| Some(part.canonicalize().ok()?.join(path.strip_prefix(part).ok()?)))
        .unwrap_or_else(|| path.to_path_buf())
}

/// The FFmpeg commands (not FFprobe) recorded in this test process that read the given file. One file can have two
/// paths (a link, or a folder that Windows redirects for a packaged app), and the engine gives FFmpeg the resolved
/// one, so the places that the paths lead to are compared and not their text.
pub(super) fn conversions_reading(path: &Path) -> Vec<Vec<String>> {
    let wanted = place(path);
    let same = |arg: &str| Path::new(arg).file_name() == path.file_name() && place(Path::new(arg)) == wanted;
    crate::audio::recorded_commands()
        .into_iter()
        .filter(|command| command.first().map_or(false, |program| Path::new(program).file_stem().map_or(false, |stem| stem.eq_ignore_ascii_case("ffmpeg"))))
        .filter(|command| command.iter().any(|arg| same(arg)))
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

/// Keeps a handle for a file as the shell's pipe or the picker would, and returns its id.
pub(super) fn choose(library: &Library, path: &Path) -> String {
    let id = crate::local_files::new_id();
    assert!(library.state.local_files.keep(&id, crate::local_files::Chosen::of(path.to_path_buf()).unwrap()));
    id
}

fn percent(text: &str) -> String {
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

/// AC-L12: the page gets a handle (name, size, kind), never a path; the engine refuses a path sent by the page
/// on every route that takes a file, and a handle that is unknown, used or older than one hour. The routes answer
/// only in the Distill window and only with the page secret.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_gets_a_handle_never_a_path_and_bad_handles_and_page_paths_are_refused() {
    let media = Media::new();
    let library = local_library().await;
    let http = Http::start(&library);
    let path = media.video("talk.mkv", 440);
    let folder = media.folder.to_string_lossy().to_string();
    let id = choose(&library, &path);

    let (status, value) = http.post_json(&format!("/api/local-files/{id}"), json!({})).await;
    assert_eq!((status, value["detail"].as_str()), (409, Some(crate::local_files::DESKTOP_ONLY)), "not in the Distill window");
    library.state.local_files.set_desktop(true);

    let (status, value) = http.post_json(&format!("/api/local-files/{id}"), json!({})).await;
    assert_eq!(status, 200, "{value}");
    assert_eq!((value["name"].as_str(), value["kind"].as_str(), value["size"].as_u64()), (Some("talk.mkv"), Some("video"), Some(std::fs::metadata(&path).unwrap().len())));
    assert!(!value.to_string().contains(&folder.replace('\\', "\\\\")) && value.get("path").is_none(), "no path reaches the page: {value}");
    let (status, _) = http.send("POST", &format!("/api/local-files/{id}"), &[("X-Distill", "wrong"), ("Content-Type", "application/json")], b"{}").await;
    assert_eq!(status, 403, "the page secret is needed");
    let (status, _) = http.send("POST", &format!("/api/local-files/{id}"), &[("Host", "192.168.1.5:50000"), ("Content-Type", "application/json")], b"{}").await;
    assert_eq!(status, 403, "a request from the network (phone sharing) is refused");

    for unknown in [crate::local_files::new_id(), percent(&path.to_string_lossy())] {
        let (status, value) = http.post_json(&format!("/api/local-files/{unknown}"), json!({})).await;
        assert_eq!((status, value["detail"].as_str()), (404, Some(crate::local_files::ENDED)), "{unknown}");
    }
    let (status, value) = http.post_json("/api/local-import", json!({"handle": path.to_string_lossy(), "recording_type": "meeting"})).await;
    assert_eq!((status, value["detail"].as_str()), (404, Some(crate::local_files::ENDED)), "a path in place of a handle");
    for key in ["path", "local_path", "file"] {
        let (status, value) = http.post_json("/api/local-import", json!({"handle": id, key: path.to_string_lossy()})).await;
        assert_eq!(status, 422, "{key}: {value}");
        assert!(value["fields"].as_array().map_or(false, |fields| fields.contains(&json!(format!("body.{key}")))), "{key}: {value}");
    }
    let (content_type, body) = multipart("talk.mkv", b"", &[("path", &path.to_string_lossy()), ("recording_type", "meeting")]);
    let (status, value) = http.send("POST", "/api/audio-import", &[("Content-Type", &content_type)], &body).await;
    assert_eq!((status, value["detail"].as_str()), (422, Some("This audio file is empty.")), "the upload route reads the sent bytes, never a named path");
    let pool = library.state.pool().unwrap();
    let inputs: Vec<String> = sqlx::query("SELECT input FROM jobs").fetch_all(&pool).await.unwrap().iter().map(|row| row.get(0)).collect();
    assert!(inputs.iter().all(|input| !input.contains("talk.mkv\\") && !input.contains(&folder.replace('\\', "\\\\"))), "{inputs:?}");

    library.state.local_files.age(&id, crate::local_files::LIFETIME + Duration::from_secs(1));
    let (status, value) = http.post_json(&format!("/api/local-files/{id}"), json!({})).await;
    assert_eq!((status, value["detail"].as_str()), (404, Some(crate::local_files::ENDED)), "older than one hour");
}

pub(super) fn sha256_of(path: &Path) -> String {
    use sha2::Digest as _;
    format!("{:x}", sha2::Sha256::digest(std::fs::read(path).unwrap()))
}

/// Every file under a folder, with its size.
pub(super) fn files_under(folder: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(&next).into_iter().flatten().flatten() {
            let path = entry.path();
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => stack.push(path),
                Ok(meta) => found.push((path, meta.len())),
                Err(_) => {}
            }
        }
    }
    found
}

/// AC-L4 (test scale; the run with a file over 1 GB is recorded in the evidence folder): a video chosen in the
/// Distill window is read where it is. No copy of it appears in the temporary folder or the library; only the
/// extracted audio is written. The original keeps its bytes and its time of last change, also when it is marked
/// read-only. The handle is used by the job.
#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_video_is_read_in_place_and_left_as_it_was() {
    let media = Media::new();
    for read_only in [false, true] {
        let library = local_library().await;
        library.state.local_files.set_desktop(true);
        let http = Http::start(&library);
        let pool = library.state.pool().unwrap();
        let path = media.video_of(&format!("in-place-{read_only}.mkv"), 660, 7);
        let size = std::fs::metadata(&path).unwrap().len();
        if read_only {
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(&path, permissions).unwrap();
        }
        let (hash, modified) = (sha256_of(&path), std::fs::metadata(&path).unwrap().modified().unwrap());
        let id = choose(&library, &path);
        let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "recording_type": "meeting"})).await;
        assert_eq!(status, 201, "{value}");
        let job = &value["job"];
        let job_id = job["id"].as_str().unwrap().to_string();
        assert_eq!(job["input"]["local_source"]["name"], path.file_name().unwrap().to_string_lossy().as_ref());
        assert!(job["input"].get("audio_path").is_none(), "no copy is made: {job}");
        assert!(!job.to_string().contains("distill-media-test"), "the path stays in the engine: {job}");
        assert_eq!(job["input"]["audio_tracks"].as_array().map(Vec::len), Some(1));
        let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "recording_type": "meeting"})).await;
        assert_eq!((status, value["detail"].as_str()), (404, Some(crate::local_files::ENDED)), "a used handle");

        let (status, value) = approve(&library, &job_id, json!({"approved": true})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert!(worker::run_next_job(library.state.clone()).await);
        let source = load_checkpoint_value(&pool, &job_id, "source").await.unwrap_or_else(|| panic!("no transcript: {:?}", futures_job(&pool, &job_id)));
        assert_eq!(source["snippets"][0]["text"], "A steady tone at about 660 hertz.");
        let reading = conversions_reading(&path);
        assert_eq!(reading.len(), 1, "the original is converted once: {reading:?}");
        assert_eq!(map_of(&reading[0]).as_deref(), Some("0:a:0"));
        let copies: Vec<_> = files_under(&library.root).into_iter().chain(files_under(&std::env::temp_dir().join("distill-upload-none"))).filter(|(_, length)| *length == size).collect();
        assert!(copies.is_empty(), "a file of the original's size in the library: {copies:?}");
        assert_eq!(upload_copies_of(&std::fs::read(&path).unwrap()), 0, "a copy in the temporary folder");
        assert_eq!(sha256_of(&path), hash, "the original's bytes changed");
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), modified, "the original's time of last change changed");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().readonly(), read_only);
        if read_only {
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            std::fs::set_permissions(&path, permissions).unwrap();
        }
    }
}

/// AC-L5: a file changed or moved between the choice and the approval gives "The file was changed or moved.
/// Choose it again."; no job runs on it. The same check stands between the choice and the import.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_changed_or_moved_after_the_choice_runs_no_job() {
    let media = Media::new();
    let library = local_library().await;
    library.state.local_files.set_desktop(true);
    let http = Http::start(&library);
    let pool = library.state.pool().unwrap();
    for (name, change) in [("changed.mkv", "append"), ("moved.mkv", "move")] {
        let path = media.video(name, 440);
        let id = choose(&library, &path);
        let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "recording_type": "meeting"})).await;
        assert_eq!(status, 201, "{value}");
        let job_id = value["job"]["id"].as_str().unwrap().to_string();
        if change == "append" {
            let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
            std::io::Write::write_all(&mut file, b"more").unwrap();
        } else {
            std::fs::rename(&path, path.with_file_name("elsewhere.mkv")).unwrap();
        }
        let (status, value) = approve(&library, &job_id, json!({"approved": true})).await;
        assert_eq!((status, value["detail"].as_str()), (StatusCode::CONFLICT, Some(crate::local_files::CHANGED)), "{name}");
        let job = job_row(&pool, &job_id).await.unwrap().unwrap();
        assert_eq!((job["state"].as_str(), job["error"]["message"].as_str()), (Some("failed"), Some(crate::local_files::CHANGED)), "{name}");
        assert!(!worker::run_next_job(library.state.clone()).await, "{name}: no job runs");
        assert!(load_checkpoint_value(&pool, &job_id, "source").await.is_none());
    }
    let path = media.video("before-import.mkv", 440);
    let id = choose(&library, &path);
    let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    std::io::Write::write_all(&mut file, b"more").unwrap();
    drop(file);
    let before = job_count(&library).await;
    let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "recording_type": "meeting"})).await;
    assert_eq!((status, value["detail"].as_str()), (409, Some(crate::local_files::CHANGED)));
    assert_eq!(job_count(&library).await, before, "no job is made");
}

/// The engine's picker (its answer is given by the test in place of the Windows dialog): one picker at a time, a
/// cancelled picker gives no handle, and a transcript file chosen in the window becomes a transcript job.
#[tokio::test(flavor = "multi_thread")]
async fn the_engine_picker_gives_a_handle_and_a_chosen_transcript_becomes_a_job() {
    let media = Media::new();
    let library = local_library().await;
    library.state.local_files.set_desktop(true);
    let http = Http::start(&library);
    let srt = media.folder.join("notes.srt");
    std::fs::write(&srt, "1\n00:00:10,000 --> 00:00:15,000\nHeating affects reaction speed.\n\n2\n00:00:20,000 --> 00:00:25,000\nCooling slows it.\n").unwrap();

    assert!(library.state.local_files.start_picking());
    let (status, value) = http.post_json("/api/local-files/pick", json!({})).await;
    assert_eq!((status, value["detail"].as_str()), (409, Some("A file picker is already open.")));
    library.state.local_files.end_picking();

    crate::local_files::set_test_pick(None);
    let (status, value) = http.post_json("/api/local-files/pick", json!({})).await;
    assert_eq!((status, value), (200, json!({"cancelled": true})));

    crate::local_files::set_test_pick(Some(srt.clone()));
    let (status, value) = http.post_json("/api/local-files/pick", json!({})).await;
    assert_eq!(status, 200, "{value}");
    assert_eq!((value["name"].as_str(), value["kind"].as_str(), value["route"].as_str()), (Some("notes.srt"), Some("transcript"), Some("transcript")));
    assert!(value.get("path").is_none());
    let id = value["id"].as_str().unwrap().to_string();
    let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "title": "Heat notes", "language": "en"})).await;
    assert_eq!(status, 201, "{value}");
    assert_eq!((value["job"]["input"]["kind"].as_str(), value["job"]["input"]["title"].as_str()), (Some("import"), Some("Heat notes")));
    let pool = library.state.pool().unwrap();
    let source = load_checkpoint_value(&pool, value["job"]["id"].as_str().unwrap(), "source").await.unwrap();
    assert_eq!(source["snippets"][0]["text"], "Heating affects reaction speed.");
}

/// AC-L13 (characterization of today's upload, kept for an ordinary browser): the audio upload still has its 1 GB
/// limit, checked on the request length before any byte is read, and the handle routes stay closed there.
#[tokio::test(flavor = "multi_thread")]
async fn outside_the_window_the_upload_keeps_its_one_gigabyte_limit() {
    let library = local_library().await;
    assert!(!library.state.local_files.desktop());
    let request = |length: u64| {
        axum::http::Request::builder()
            .method("POST")
            .uri("/api/audio-import")
            .header(header::HOST, "127.0.0.1:50000")
            .header("x-distill", library.state.token.as_str())
            .header(header::CONTENT_LENGTH, length.to_string())
            .body(axum::body::Body::empty())
            .unwrap()
    };
    let limit = AUDIO_LIMIT + IMPORT_LIMIT as u64;
    assert!(local_check(&library.state, &request(limit)).is_ok());
    let refused = local_check(&library.state, &request(limit + 1)).unwrap_err();
    assert_eq!(body_of(refused).await, (StatusCode::PAYLOAD_TOO_LARGE, json!({"detail": "This file is too large."})));
    let (status, value) = Http::start(&library).post_json("/api/local-files/pick", json!({})).await;
    assert_eq!((status, value["detail"].as_str()), (409, Some(crate::local_files::DESKTOP_ONLY)));
}

/// AC-L14: after an approved transcription the job goes on to the analysis with the transcript it made; there is
/// no second approval card. For an uploaded file and for a file read in place.
#[tokio::test(flavor = "multi_thread")]
async fn one_approval_takes_an_audio_import_to_the_finished_page() {
    let media = Media::new();
    let library = local_library().await;
    library.state.local_files.set_desktop(true);
    let http = Http::start(&library);
    let pool = library.state.pool().unwrap();
    let uploaded = media.video("uploaded.mkv", 440);
    let (status, value) = upload_audio(&library, "uploaded.mkv", &std::fs::read(&uploaded).unwrap(), &[("recording_type", "meeting")]).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    let upload_job = value["job"]["id"].as_str().unwrap().to_string();
    let in_place = media.video("in-place.mkv", 660);
    let id = choose(&library, &in_place);
    let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "recording_type": "meeting"})).await;
    assert_eq!(status, 201, "{value}");
    let place_job = value["job"]["id"].as_str().unwrap().to_string();
    for job_id in [&upload_job, &place_job] {
        assert_eq!(approve(&library, job_id, json!({"approved": true})).await.0, StatusCode::OK);
        assert!(worker::run_next_job(library.state.clone()).await);
        let job = job_row(&pool, job_id).await.unwrap().unwrap();
        assert_eq!(job["state"], "complete", "one approval is enough: {job}");
        assert!(load_checkpoint_value(&pool, job_id, "source").await.is_some());
    }
}

/// AC-L14: a retry of a job whose transcript is saved does not ask for approval again and does not read the
/// original again (it was moved away meanwhile).
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_after_a_saved_transcript_does_not_ask_again() {
    let media = Media::new();
    let library = local_library().await;
    library.state.local_files.set_desktop(true);
    let http = Http::start(&library);
    let pool = library.state.pool().unwrap();
    let path = media.video("read-once.mkv", 440);
    let id = choose(&library, &path);
    let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "recording_type": "meeting"})).await;
    assert_eq!(status, 201, "{value}");
    let job_id = value["job"]["id"].as_str().unwrap().to_string();
    assert_eq!(approve(&library, &job_id, json!({"approved": true})).await.0, StatusCode::OK);
    assert!(worker::run_next_job(library.state.clone()).await);
    assert!(load_checkpoint_value(&pool, &job_id, "source").await.is_some());
    // The analysis failed after the transcript: only the transcript is kept (no page, no later checkpoint); the
    // original is then moved away.
    sqlx::query("DELETE FROM generations WHERE job_id=?").bind(&job_id).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM checkpoints WHERE job_id=? AND name<>'source'").bind(&job_id).execute(&pool).await.unwrap();
    sqlx::query("UPDATE jobs SET state='failed', generation_id=NULL WHERE id=?").bind(&job_id).execute(&pool).await.unwrap();
    std::fs::rename(&path, path.with_file_name("moved-after.mkv")).unwrap();
    let (status, value) = body_of(retry_job(State(library.state.clone()), RoutePath(job_id.clone()), Json(json!({}))).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(worker::run_next_job(library.state.clone()).await);
    let job = job_row(&pool, &job_id).await.unwrap().unwrap();
    assert_eq!(job["state"], "complete", "the retry does not ask again: {job}");
}

/// AC-L14: a YouTube video transcribed from its audio goes on to the analysis; its captions are not fetched a
/// second time. Unit tests never reach the network: the caption step fails at once and is counted. The audio the
/// download would give is put in the job folder by the test (`source-audio.wav`, a tone made by FFmpeg).
#[tokio::test(flavor = "multi_thread")]
async fn a_youtube_video_transcribed_from_its_audio_is_not_sent_back_to_captions() {
    let media = Media::new();
    let library = local_library().await;
    let pool = library.state.pool().unwrap();
    let (status, value) = body_of(new_job(State(library.state.clone()), Json(json!({"url": "https://www.youtube.com/watch?v=abcdefghijk"}))).await).await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    let job_id = value["job"]["id"].as_str().unwrap().to_string();
    assert!(worker::run_next_job(library.state.clone()).await);
    assert_eq!(worker::caption_fetches(&job_id), 1);
    let job = job_row(&pool, &job_id).await.unwrap().unwrap();
    assert_eq!(job["state"], "awaiting_approval", "not approved yet: it waits as today: {job}");
    let tone = media.make("tone.wav", &["-f", "lavfi", "-i", "sine=frequency=330:sample_rate=16000", "-t", "6"]);
    let folder = library.root.join("jobs").join(&job_id);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(&tone, folder.join("source-audio.wav")).unwrap();
    let (status, value) = approve(&library, &job_id, json!({"approved": true})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(worker::run_next_job(library.state.clone()).await);
    let source = load_checkpoint_value(&pool, &job_id, "source").await.unwrap_or_else(|| panic!("no transcript: {:?}", futures_job(&pool, &job_id)));
    assert_eq!(source["snippets"][0]["text"], "A steady tone at about 330 hertz.");
    assert_eq!(worker::caption_fetches(&job_id), 1, "no second caption fetch");
    let job = job_row(&pool, &job_id).await.unwrap().unwrap();
    assert_eq!(job["state"], "complete", "no second approval card: {job}");
}

/// "Delete temporary audio" removes the extracted audio of the job folder and never touches an original read in
/// place.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_temporary_audio_removes_the_extracted_audio_and_keeps_the_original() {
    let media = Media::new();
    let library = local_library().await;
    library.state.local_files.set_desktop(true);
    let http = Http::start(&library);
    let path = media.video("keep-me.mkv", 440);
    let hash = sha256_of(&path);
    let id = choose(&library, &path);
    let (status, value) = http.post_json("/api/local-import", json!({"handle": id, "recording_type": "meeting"})).await;
    assert_eq!(status, 201, "{value}");
    let job_id = value["job"]["id"].as_str().unwrap().to_string();
    let folder = library.root.join("jobs").join(&job_id);
    std::fs::write(folder.join(crate::audio::extracted_name(0)), b"extracted audio").unwrap();
    let (status, value) = body_of(delete_job_audio(State(library.state.clone()), RoutePath(job_id.clone())).await).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(!folder.join(crate::audio::extracted_name(0)).exists(), "the extracted audio is temporary audio");
    assert_eq!(sha256_of(&path), hash, "the original is kept as it was");
    assert!(folder.join(crate::local_files::RECORD_FILE).exists());
}
