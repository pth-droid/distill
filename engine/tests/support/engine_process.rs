//! Starts the real engine binary on scratch folders and talks to it over HTTP, as the browser does (change
//! `local-sources-r2`). Shared by the integration tests that need the whole path (route, child process, job).
#![allow(dead_code)]

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let folder = std::env::temp_dir().join(format!("distill-it-{name}-{}-{nanos}", std::process::id()));
        for sub in ["localappdata", "ui", "library", "config", "files"] {
            std::fs::create_dir_all(folder.join(sub)).unwrap();
        }
        std::fs::write(folder.join("ui").join("index.html"), "<meta name=\"distill-token\" content=\"__CSRF_TOKEN__\">").unwrap();
        Scratch(folder)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Writes a file into the scratch `files` folder.
    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join("files").join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for _ in 0..30 {
            // A file made read-only by a test has to be released first.
            if let Ok(entries) = std::fs::read_dir(self.0.join("files")) {
                for entry in entries.flatten() {
                    if let Ok(meta) = entry.metadata() {
                        let mut permissions = meta.permissions();
                        #[allow(clippy::permissions_set_readonly_false)]
                        permissions.set_readonly(false);
                        let _ = std::fs::set_permissions(entry.path(), permissions);
                    }
                }
            }
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

pub struct Engine {
    child: Child,
    pub port: u16,
    pub token: String,
    pub stdin: Option<ChildStdin>,
    pub library: PathBuf,
    client: reqwest::Client,
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Engine {
    /// `desktop`: started as the desktop shell starts it (a private input, `--exit-on-stdin-close`).
    /// `pdfium`: what `DISTILL_PDFIUM` says (`None`: the variable is not set).
    pub async fn start(scratch: &Scratch, desktop: bool, pdfium: Option<&Path>) -> Engine {
        Self::start_with(scratch, desktop, pdfium, false).await
    }

    /// The same; `worker` turns the job worker on (a test build, with its fixtures: no network, no real model).
    pub async fn start_with(scratch: &Scratch, desktop: bool, pdfium: Option<&Path>, worker: bool) -> Engine {
        let mut command = Command::new(env!("CARGO_BIN_EXE_distill-engine"));
        command
            .args(["--port", "0", "--ui"])
            .arg(scratch.path("ui"))
            .env("LOCALAPPDATA", scratch.path("localappdata"))
            .env("DISTILL_TEST_FIXTURES", "1")
            .env("DISTILL_DATA_DIR", scratch.path("library"))
            .env("DISTILL_CONFIG_DIR", scratch.path("config"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if worker {
            command.env("DISTILL_WORKER", "1");
        } else {
            command.env_remove("DISTILL_WORKER");
        }
        if desktop {
            command.arg("--exit-on-stdin-close").stdin(Stdio::piped());
        } else {
            command.stdin(Stdio::null());
        }
        match pdfium {
            Some(path) => command.env("DISTILL_PDFIUM", path),
            None => command.env_remove("DISTILL_PDFIUM"),
        };
        let mut child = command.spawn().expect("the engine starts");
        let stdout = child.stdout.take().unwrap();
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(port) = line.strip_prefix("READY ") {
                    let _ = send.send(port.trim().parse::<u16>().unwrap());
                    break;
                }
            }
        });
        let port = receive.recv_timeout(Duration::from_secs(60)).expect("READY <port>");
        let stdin = child.stdin.take();
        let client = reqwest::Client::new();
        let page = client.get(format!("http://127.0.0.1:{port}/")).send().await.unwrap().text().await.unwrap();
        let token = page.split("content=\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_string();
        Engine { child, port, token, stdin, library: scratch.path("library"), client }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    async fn answer(response: reqwest::Response) -> (u16, Value) {
        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        (status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    pub async fn get(&self, path: &str) -> (u16, Value) {
        Self::answer(self.client.get(self.url(path)).header("x-distill", &self.token).send().await.unwrap()).await
    }

    pub async fn put_json(&self, path: &str, body: Value) -> (u16, Value) {
        let request = self.client.put(self.url(path)).header("x-distill", &self.token).json(&body);
        Self::answer(request.send().await.unwrap()).await
    }

    pub async fn post_json(&self, path: &str, body: Value) -> (u16, Value) {
        let request = self.client.post(self.url(path)).header("x-distill", &self.token).json(&body);
        Self::answer(request.send().await.unwrap()).await
    }

    /// The upload of an ordinary browser: `POST /api/import` with the file and these fields.
    pub async fn upload(&self, name: &str, bytes: Vec<u8>, fields: &[(&str, &str)]) -> (u16, Value) {
        let mut form = reqwest::multipart::Form::new();
        for (key, value) in fields {
            form = form.text(key.to_string(), value.to_string());
        }
        form = form.part("file", reqwest::multipart::Part::bytes(bytes).file_name(name.to_string()));
        let request = self.client.post(self.url("/api/import")).header("x-distill", &self.token).multipart(form);
        Self::answer(request.send().await.unwrap()).await
    }

    /// What the shell does for a file dropped on the window: one line on the private input.
    pub fn drop_file(&mut self, id: &str, path: &Path) {
        let stdin = self.stdin.as_mut().expect("a desktop engine");
        writeln!(stdin, "LOCAL-FILE {id} {}", path.display()).unwrap();
        stdin.flush().unwrap();
    }

    /// The handle of a dropped file, as the page asks for it (it retries for a short time).
    pub async fn handle(&self, id: &str) -> (u16, Value) {
        for _ in 0..100 {
            let answer = self.post_json(&format!("/api/local-files/{id}"), serde_json::json!({})).await;
            if answer.0 != 404 {
                return answer;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        (404, Value::Null)
    }

    /// The source that a job holds (`jobs/<id>/source.json` in the library).
    pub fn source_of(&self, job: &Value) -> Value {
        let id = job["job"]["id"].as_str().expect("a job id");
        let text = std::fs::read_to_string(self.library.join("jobs").join(id).join("source.json")).expect("the source of the job");
        serde_json::from_str(&text).unwrap()
    }

    pub async fn job_count(&self) -> usize {
        let (status, jobs) = self.get("/api/jobs").await;
        assert_eq!(status, 200, "{jobs}");
        jobs.as_array().or_else(|| jobs["jobs"].as_array()).map_or(0, Vec::len)
    }
}
