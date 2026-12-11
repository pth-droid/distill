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
//! Codex makes a picture in another way (part B of change `local-sources-r2`, decision B-D3 = A of the owner): it may use
//! only its own image tool and leave a file in a new empty folder, made for the call and removed after it; nothing else
//! (`codex_image_call`). Codex stays closed for READING pictures (`CODEX_PICTURES_REASON`); that is not part of this.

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

/// The file that Codex leaves its picture in, in the folder of the call. Only these names are looked at.
const CODEX_PICTURE_FILES: [&str; 2] = ["picture.png", "picture.jpg"];

impl Provider {
    /// The command line of the Codex call that makes a picture: the flags of every `codex exec` call (`codex_exec_args`), with
    /// the three differences that the owner's decision needs, and nothing else changed:
    /// - the sandbox may write, in the folder of the call only (`workspace-write`; the folders of temporary files and the
    ///   network are shut), because the picture is a file that must be left there;
    /// - the tool has a shell, which it needs to copy the picture that its image tool made into that folder;
    /// - its image tool is on.
    /// There is no output schema: the answer is the file. The prompt comes on standard input (the last argument, `-`).
    pub(crate) fn codex_image_args(&self, prefix: &[String], call_dir: &Path, output_path: &Path) -> Vec<String> {
        let mut args: Vec<String> = prefix.to_vec();
        let mut skip_value = false;
        for flag in codex_exec_args(call_dir, Path::new("schema.json"), output_path) {
            if std::mem::take(&mut skip_value) {
                continue;
            }
            match flag.as_str() {
                "--output-schema" => skip_value = true,
                "read-only" => args.push("workspace-write".into()),
                "features.shell_tool=false" => args.push("features.shell_tool=true".into()),
                _ => args.push(flag),
            }
        }
        for setting in [
            "features.image_generation=true",
            "sandbox_workspace_write.network_access=false",
            "sandbox_workspace_write.exclude_tmpdir_env_var=true",
            "sandbox_workspace_write.exclude_slash_tmp=true",
        ] {
            args.push("-c".into());
            args.push(setting.into());
        }
        if self.model != CLI_DEFAULT_MODEL {
            args.push("--model".into());
            args.push(self.model.clone());
        }
        args.push("-c".into());
        args.push(format!("model_reasoning_effort=\"{}\"", self.reasoning_effort));
        args.push("-".into());
        args
    }

    /// One picture from Codex. The call runs on a thread of its own and ends there, with its process stopped and its
    /// folder removed, before this function returns. `sent` is set once the process has started: from then on the text
    /// of the slide has left this computer.
    pub(crate) async fn codex_image_call(&self, prompt: &str, limits: &PictureLimits, sent: &AtomicBool) -> Result<ImageReply, ProviderError> {
        self.check_cancelled()?;
        if self.illustration_capability() != PictureCapability::Yes {
            // The name is not echoed: it is a setting that a person typed, and it never goes on a command line.
            return Err(ProviderError::new("configuration", "The model name chosen for this tool is not a valid model name."));
        }
        let program = codex_command()?;
        if runs_through_cmd(&program.0) {
            return Err(ProviderError::new(
                "missing_dependency",
                "The launcher of this tool is a command script, which the picture call does not run. Install the tool so that it starts as a program.",
            ));
        }
        let started = Arc::new(AtomicBool::new(false));
        let (provider, prompt, limits, flag) = (self.clone(), prompt.to_string(), limits.clone(), started.clone());
        let result = tokio::task::spawn_blocking(move || provider.codex_image_blocking(&program, &prompt, &limits, &flag))
            .await
            .map_err(|_| ProviderError::new("provider_failed", "The AI connector stopped."))?;
        if started.load(Ordering::SeqCst) {
            sent.store(true, Ordering::SeqCst);
        }
        result
    }

    fn codex_image_blocking(&self, program: &(PathBuf, Vec<String>), prompt: &str, limits: &PictureLimits, started: &AtomicBool) -> Result<ImageReply, ProviderError> {
        self.check_cancelled()?;
        let temp = TempCall::create()?;
        // The folder the tool works in is new and empty, and it is the only one it may write in. The file of its last
        // message is in another folder of the same call; all of it goes when the call ends.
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
        let mut stream = CodexStream { image: true, ..CodexStream::default() };
        let ended = run_tool(&mut command, "Codex", prompt.to_string(), limits, self.cancelled.as_ref(), started, &mut |line| stream.line(line, self))?;
        let picture = stream.image_answer(self, &ended, &call_dir);
        drop(temp);
        picture
    }
}

impl CodexStream {
    /// The picture of a finished call: the file that Codex left in the folder of the call, and the usage it reported. A
    /// failure of the tool is read as the text call reads it (a spent limit, a missing sign-in). Only a plain file with one
    /// of the two names is taken, never a folder or a link, and never more than a picture may hold.
    fn image_answer(self, provider: &Provider, ended: &Ended, folder: &Path) -> Result<ImageReply, ProviderError> {
        if ended.exit_code == 0 {
            if let Some(bytes) = picture_file(folder)? {
                return Ok(ImageReply { bytes, model: provider.model.clone(), usage: self.usage });
            }
        }
        Err(self.failure(provider, ended).unwrap_or_else(|| {
            if ended.exit_code == 0 {
                ProviderError::new("no_picture", "Codex did not leave a picture. Try again, or change your wish.")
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

/// The bytes of the picture that is in the folder, or `None` when there is none: a plain file (not a folder, not a link)
/// named `picture.png` or `picture.jpg`. A file larger than a picture may be is not read.
fn picture_file(folder: &Path) -> Result<Option<Vec<u8>>, ProviderError> {
    for name in CODEX_PICTURE_FILES {
        let path = folder.join(name);
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if !meta.file_type().is_file() {
            continue;
        }
        if meta.len() > MAX_SERVICE_PICTURE_BYTES as u64 {
            return Err(too_large());
        }
        let mut bytes = Vec::new();
        let read = std::fs::File::open(&path).and_then(|file| file.take(MAX_SERVICE_PICTURE_BYTES as u64 + 1).read_to_end(&mut bytes));
        return match read {
            Ok(_) if bytes.len() <= MAX_SERVICE_PICTURE_BYTES => Ok(Some(bytes)),
            Ok(_) => Err(too_large()),
            Err(_) => Err(ProviderError::new("provider_failed", "The picture that Codex left could not be read.")),
        };
    }
    Ok(None)
}
