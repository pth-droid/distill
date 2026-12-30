//! The illustration call: one text message to Claude Code and one structured answer that holds a drawing (change
//! `ai-illustrations`, task I2).
//!
//! It runs through the same lock-down and the same watch as a picture call. It is a child of `cli_picture` so
//! that it uses that file's process code (`run_tool`, the files of a call, the reading of the stream) and none of
//! it is copied: the flags are the same list (`CLAUDE_LOCKDOWN`), the `init` event must list no tool but the
//! structured-output tool and no MCP server, a tool use or a line that is not JSON ends the call with
//! `lockdown_failed`, and the process (with every process it started) is stopped and its folder removed on every
//! ending. What differs is the message (text only, no image) and the system prompt, which the caller gives.
//!
//! `cli_illustration_call` is the call of Claude Code, which draws. It never starts Codex, however it is called.
//!
//! Codex makes a picture in another way (part B of change `local-sources-r2`; the owner's decision B-D3a = A): it may use only
//! its own image tool. Its shell is off and its sandbox is read-only, as in every call of it, so it cannot write a file. Its image
//! tool saves the picture in its own home folder, `$CODEX_HOME\generated_images`, and the app READS it there: it never writes,
//! moves or deletes anything in that folder (`codex_image_call`). READING pictures with Codex is another call
//! (`cli_picture`, with its own extra switches); that is not part of this.

use super::*;
use crate::picture_check::MAX_SERVICE_PICTURE_BYTES;
use std::io::Read;

/// The one user message of an illustration call: one text block. It holds no image and no path.
pub(crate) fn claude_text_message(text: &str) -> String {
    let message = json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": text}]}});
    let mut line = serde_json::to_string(&message).unwrap_or_default();
    line.push('\n');
    line
}

impl Provider {
    /// Whether this provider can make a picture: Claude Code with a model name that may go on a command line (it draws),
    /// Codex with such a model name (it makes a picture with its image tool, `codex_image_call`), and a saved connection
    /// of the Gemini or the OpenAI-compatible protocol (it makes a picture through its API, `image_call`). Every other
    /// provider has no lock-down that the app can check.
    pub(crate) fn illustration_capability(&self) -> PictureCapability {
        match &self.kind {
            Kind::ClaudeCode if cli_model_is_valid(&self.model) => PictureCapability::Yes,
            Kind::ClaudeCode => PictureCapability::No("model_not_valid"),
            Kind::Codex if cli_model_is_valid(&self.model) => PictureCapability::Yes,
            Kind::Codex => PictureCapability::No("model_not_valid"),
            Kind::Api { connection, .. } if matches!(connection.get("protocol").and_then(Value::as_str).unwrap_or("openai"), "gemini" | "openai") => {
                PictureCapability::Yes
            }
            _ => PictureCapability::No("provider_not_available"),
        }
    }

    /// One illustration through Claude Code. `system_prompt` and `user_text` are built by the caller; the schema
    /// is the one the answer must have. The call runs on a thread of its own and ends there, with its process
    /// stopped and its files removed, before this function returns. The answer is the structured object of the
    /// tool, bounded by `limits.max_answer_bytes`.
    pub(crate) async fn cli_illustration_call(
        &self,
        system_prompt: &str,
        user_text: &str,
        schema: &Value,
        limits: &PictureLimits,
    ) -> Result<ProviderResult, ProviderError> {
        self.check_cancelled()?;
        // This call is the call of the Claude Code tool: the other kinds that can make pictures have calls of their own.
        if !matches!(self.kind, Kind::ClaudeCode) {
            return Err(ProviderError::new("cannot_make_illustrations", "This provider cannot make illustrations.")
                .with_diagnostics(json!({"reason": "provider_not_available", "provider": self.name, "model": self.model})));
        }
        match self.illustration_capability() {
            PictureCapability::Yes => {}
            PictureCapability::No("model_not_valid") => {
                // The name is not echoed: it is a setting that a person typed, and it never goes on a command line.
                return Err(ProviderError::new("configuration", "The model name chosen for this tool is not a valid model name."));
            }
            PictureCapability::No(reason) => {
                return Err(ProviderError::new("cannot_make_illustrations", "This provider cannot make illustrations.")
                    .with_diagnostics(json!({"reason": reason, "provider": self.name, "model": self.model})));
            }
        }
        let program = claude_command()?;
        if runs_through_cmd(&program.0) {
            return Err(ProviderError::new(
                "missing_dependency",
                "The launcher of this tool is a command script, which the illustration call does not run. Install the tool so that it starts as a program.",
            ));
        }
        let started = Arc::new(AtomicBool::new(false));
        let (provider, system_prompt, message, schema, limits) =
            (self.clone(), system_prompt.to_string(), claude_text_message(user_text), schema.clone(), limits.clone());
        tokio::task::spawn_blocking(move || provider.claude_stream_blocking(&program, message, &system_prompt, &schema, &limits, &started))
            .await
            .map_err(|_| ProviderError::new("provider_failed", "The AI connector stopped."))?
    }
}

/// The home folder of Codex, resolved as Codex resolves it: the variable `CODEX_HOME` when it is set and not empty,
/// otherwise `.codex` in the home folder of the person. `env` is the value of the variable, `home` the home folder.
pub(crate) fn resolve_codex_home(env: Option<std::ffi::OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    match env.filter(|value| !value.is_empty()) {
        Some(value) => Some(PathBuf::from(value)),
        None => home.map(|home| home.join(".codex")),
    }
}

/// The home folder of Codex for this call. A test never looks in the home folder of the person: it uses the folder that it
/// placed (`tool_seam::place_codex_home`), or has none.
pub(crate) fn codex_home() -> Option<PathBuf> {
    #[cfg(test)]
    {
        tool_seam::codex_home()
    }
    #[cfg(not(test))]
    {
        resolve_codex_home(std::env::var_os("CODEX_HOME"), crate::home_dir())
    }
}

/// The folder of Codex where its image tool saves its pictures, below its home folder.
const GENERATED_IMAGES: &str = "generated_images";
/// The file types that are taken, by the name of the file.
const PICTURE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];
/// The deepest the app looks below `generated_images` (the tool keeps a folder for each thread: `<thread>/<picture>`).
const LOOK_DEPTH: usize = 4;
/// The most entries that the app looks at for one call. A folder with more is not looked through any further.
const LOOK_ENTRIES: usize = 50_000;

/// Two calls of Codex that make a picture never run at the same time. A call takes the picture that was made after it started,
/// so a second call that ran together with it could take the picture of the first.
static CODEX_IMAGE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

impl Provider {
    /// The command line of the Codex call that makes a picture: the flags of every `codex exec` call (`codex_exec_args`),
    /// unchanged, with one addition: the image tool is on (`features.image_generation=true`). The sandbox stays read-only and
    /// the shell stays off. There is no output schema: the answer is a picture that the tool saves in its own folder. The prompt
    /// comes on standard input (the last argument, `-`).
    pub(crate) fn codex_image_args(&self, prefix: &[String], call_dir: &Path, output_path: &Path) -> Vec<String> {
        let mut args: Vec<String> = prefix.to_vec();
        let mut skip_value = false;
        for flag in codex_exec_args(call_dir, Path::new("schema.json"), output_path) {
            if std::mem::take(&mut skip_value) {
                continue;
            }
            if flag == "--output-schema" {
                skip_value = true;
            } else {
                args.push(flag);
            }
        }
        args.push("-c".into());
        args.push("features.image_generation=true".into());
        if self.model != CLI_DEFAULT_MODEL {
            args.push("--model".into());
            args.push(self.model.clone());
        }
        args.push("-c".into());
        args.push(format!("model_reasoning_effort=\"{}\"", self.picture_effort));
        args.push("-".into());
        args
    }

    /// One picture from Codex. The call runs on a thread of its own and ends there, with its process stopped and its folder
    /// removed, before this function returns. `sent` is set once the process has started: from then on the text of the slide
    /// has left this computer. Only one such call runs at a time in the whole app.
    pub(crate) async fn codex_image_call(&self, prompt: &str, limits: &PictureLimits, sent: &AtomicBool) -> Result<ImageReply, ProviderError> {
        self.check_cancelled()?;
        if self.illustration_capability() != PictureCapability::Yes {
            // The name is not echoed: it is a setting that a person typed, and it never goes on a command line.
            return Err(ProviderError::new("configuration", "The model name chosen for this tool is not a valid model name."));
        }
        let Some(home) = codex_home() else {
            return Err(ProviderError::new("configuration", "The home folder of Codex was not found, so the picture could not be taken from it."));
        };
        let program = codex_command()?;
        if runs_through_cmd(&program.0) {
            return Err(ProviderError::new(
                "missing_dependency",
                "The launcher of this tool is a command script, which the picture call does not run. Install the tool so that it starts as a program.",
            ));
        }
        let _one_at_a_time = CODEX_IMAGE_LOCK.lock().await;
        self.check_cancelled()?;
        let started = Arc::new(AtomicBool::new(false));
        let (provider, prompt, limits, flag) = (self.clone(), prompt.to_string(), limits.clone(), started.clone());
        let result = tokio::task::spawn_blocking(move || provider.codex_image_blocking(&program, &home, &prompt, &limits, &flag))
            .await
            .map_err(|_| ProviderError::new("provider_failed", "The AI connector stopped."))?;
        if started.load(Ordering::SeqCst) {
            sent.store(true, Ordering::SeqCst);
        }
        result
    }

    fn codex_image_blocking(
        &self,
        program: &(PathBuf, Vec<String>),
        home: &Path,
        prompt: &str,
        limits: &PictureLimits,
        started: &AtomicBool,
    ) -> Result<ImageReply, ProviderError> {
        self.check_cancelled()?;
        let temp = TempCall::create()?;
        // The folder the tool works in is new and empty (the sandbox is read-only, so nothing can be written in it). The file of
        // its last message is in another folder of the same call; all of it goes when the call ends.
        let call_dir = temp.folder("call")?;
        let files = temp.folder(FILES_FOLDER)?;
        let output_path = files.join("answer.txt");
        let mut command = Command::new(&program.0);
        command
            .args(self.codex_image_args(&program.1, &call_dir, &output_path))
            .current_dir(&call_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_child(&mut command);
        // The tool finds its home folder as the app does (the variable, or `.codex`); a test gives it the folder it placed.
        #[cfg(test)]
        command.env("CODEX_HOME", home);
        let mut stream = CodexStream { image: true, ..CodexStream::default() };
        let began = std::time::SystemTime::now();
        let ended = run_tool(&mut command, "Codex", prompt.to_string(), limits, self.cancelled.as_ref(), started, &mut |line| stream.line(line, self))?;
        let picture = stream.image_answer(self, &ended, home, began);
        drop(temp);
        picture
    }
}

impl CodexStream {
    /// The picture of a finished call (`picture_of_call`), and the usage that the tool reported. A failure of the tool is read
    /// as the text call reads it (a spent limit, a missing sign-in).
    fn image_answer(self, provider: &Provider, ended: &Ended, home: &Path, began: std::time::SystemTime) -> Result<ImageReply, ProviderError> {
        if ended.exit_code == 0 {
            if let Some(bytes) = picture_of_call(home, began, &self.saved_paths)? {
                return Ok(ImageReply { bytes, model: provider.model.clone(), usage: self.usage });
            }
        }
        Err(self.failure(provider, ended).unwrap_or_else(|| {
            if ended.exit_code == 0 {
                ProviderError::new("no_picture", "Codex did not make a picture. Try again, or change your wish.")
            } else {
                ProviderError::new("provider_failed", "Codex could not complete this picture. Check CLI access and the selected model, then retry.")
            }
            .with_diagnostics(json!({
                "provider": provider.name, "model": provider.model, "exit_code": ended.exit_code,
                "last_event_type": self.last_event_type, "stderr_line_count": ended.stderr.matches('\n').count(),
            }))
        }))
    }
}

fn more_than_one_picture() -> ProviderError {
    ProviderError::new("more_than_one_picture", "Codex left more than one picture, so none was taken. Try again.")
}

/// The one picture that belongs to a call of Codex, read from `$CODEX_HOME\generated_images`: the app only READS there, it never
/// writes, moves or deletes anything in that folder.
/// - The path that an image item of the stream reported, when it is inside `generated_images` once the path is made
///   absolute and every `..` and link is resolved, and it is a plain picture file.
/// - Otherwise the picture files that were made after the process started (their creation time is not before `began`): if
///   there is exactly one, it is the picture; if there is none, there is no picture (`None`); if there are more, the answer is an
///   error, never a guess.
/// A picture file is a plain file (not a folder, not a link) of the type png, jpg or jpeg, of at most 10 MB.
fn picture_of_call(home: &Path, began: std::time::SystemTime, reported: &[String]) -> Result<Option<Vec<u8>>, ProviderError> {
    let Ok(images) = std::fs::canonicalize(home.join(GENERATED_IMAGES)) else { return Ok(None) };
    let mut inside: Vec<PathBuf> = Vec::new();
    for path in reported {
        if let Ok(real) = std::fs::canonicalize(path) {
            if real.starts_with(&images) && !inside.contains(&real) {
                inside.push(real);
            }
        }
    }
    match inside.as_slice() {
        [] => {}
        [path] => {
            if let Some(bytes) = plain_picture(path)? {
                return Ok(Some(bytes));
            }
        }
        _ => return Err(more_than_one_picture()),
    }
    let (mut found, mut looked) = (Vec::new(), 0usize);
    pictures_since(&images, began, 0, &mut looked, &mut found);
    match found.as_slice() {
        [] => Ok(None),
        [path] => plain_picture(path),
        _ => Err(more_than_one_picture()),
    }
}

fn is_picture_name(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| PICTURE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

/// The picture files below `folder` that were made at `since` or later. Links are not followed.
fn pictures_since(folder: &Path, since: std::time::SystemTime, depth: usize, looked: &mut usize, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        *looked += 1;
        if *looked > LOOK_ENTRIES {
            return;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        let kind = meta.file_type();
        if kind.is_dir() {
            if depth < LOOK_DEPTH {
                pictures_since(&path, since, depth + 1, looked, found);
            }
        } else if kind.is_file() && is_picture_name(&path) {
            // The time that the file was made; where the system does not tell it, the time that it was last changed.
            if meta.created().or_else(|_| meta.modified()).is_ok_and(|made| made >= since) {
                found.push(path);
            }
        }
    }
}

/// The bytes of a picture file: a plain file (not a folder, not a link) with the name of a picture, of at most 10 MB. `None`
/// when the path is not such a file.
fn plain_picture(path: &Path) -> Result<Option<Vec<u8>>, ProviderError> {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return Ok(None) };
    if !meta.file_type().is_file() || !is_picture_name(path) {
        return Ok(None);
    }
    if meta.len() > MAX_SERVICE_PICTURE_BYTES as u64 {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(MAX_SERVICE_PICTURE_BYTES as u64 + 1).read_to_end(&mut bytes));
    match read {
        Ok(_) if bytes.len() <= MAX_SERVICE_PICTURE_BYTES => Ok(Some(bytes)),
        Ok(_) => Err(too_large()),
        Err(_) => Err(ProviderError::new("provider_failed", "The picture that Codex made could not be read.")),
    }
}
