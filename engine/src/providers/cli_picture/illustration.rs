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
//! Only Claude Code makes illustrations. Codex stays closed for pictures (`not_verified`) and this call never
//! starts it, however it is called.

use super::*;

/// The one user message of an illustration call: one text block. It holds no image and no path.
pub(crate) fn claude_text_message(text: &str) -> String {
    let message = json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": text}]}});
    let mut line = serde_json::to_string(&message).unwrap_or_default();
    line.push('\n');
    line
}

impl Provider {
    /// Whether this provider can make a picture: Claude Code with a model name that may go on a command line (it draws),
    /// and a saved connection of the Gemini or the OpenAI-compatible protocol (it makes a picture through its API,
    /// `image_call`). Codex is closed until its call is built, and every other provider has no lock-down that the app
    /// can check.
    pub(crate) fn illustration_capability(&self) -> PictureCapability {
        match &self.kind {
            Kind::ClaudeCode if cli_model_is_valid(&self.model) => PictureCapability::Yes,
            Kind::ClaudeCode => PictureCapability::No("model_not_valid"),
            Kind::Codex => PictureCapability::No(CODEX_PICTURES_REASON),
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
