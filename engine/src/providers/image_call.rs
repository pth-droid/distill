//! The picture call of the services that make a picture through an API (part B of change `local-sources-r2`): a
//! saved Gemini connection and a saved OpenAI-compatible connection. One call makes one picture.
//!
//! What it guarantees.
//! - The prompt is the whole message. It is built by the caller (`illustration::raster_prompt`) from a fixed instruction and
//!   the data lines; this file puts it in the request as it is and adds nothing of the library.
//! - The key goes in a header, never in the address and never in a log or an error. A key that is not saved, when the
//!   connection needs one, ends the call before anything is sent. A connection of another protocol is refused.
//! - The address is the one that the connection names. A redirect is not followed (the picture client never follows one),
//!   and a link in a reply is never fetched: the reply must hold the picture itself.
//! - One request for one picture. A failed request is never repeated here, and the caller never repeats it: a paid call
//!   is not tried again by the app.
//! - The time of the call is limited, and the size of the reply (a picture of at most 10 MB, in base64, and its envelope).
//! - A message of an error is written by the app. No word of what the service answered is in it.
//!
//! The reply is only a picture that is not checked: `picture_check::check_service_picture` judges it before it is kept.

use super::*;
use std::sync::atomic::AtomicBool;

/// The most bytes of a reply: a picture of at most 10 MB, as base64, with its envelope.
pub(crate) const MAX_IMAGE_REPLY_BYTES: usize = 16 * 1024 * 1024;

/// What a picture call brought: the bytes of the picture (not checked yet), the model that made it, and the usage
/// numbers that the service reported.
pub(crate) struct ImageReply {
    pub bytes: Vec<u8>,
    pub model: String,
    pub usage: Value,
}

/// The key of a saved connection. A test never reads the credential store: it places a key for its own thread
/// (`tool_seam::place_key`), and a test that places none has none.
#[cfg(not(test))]
fn api_key(name: &str) -> Option<String> {
    crate::credential_value(name)
}

#[cfg(test)]
fn api_key(name: &str) -> Option<String> {
    tool_seam::key(name)
}

fn cannot_make() -> ProviderError {
    ProviderError::new("cannot_make_illustrations", "This provider cannot make illustrations.")
}

impl Provider {
    /// One picture from a saved Gemini or OpenAI-compatible connection. `sent` says whether the request was handed to
    /// the network (a request that was sent and then failed may still have been billed).
    pub(crate) async fn image_call(&self, prompt: &str, limits: &PictureLimits, sent: &AtomicBool) -> Result<ImageReply, ProviderError> {
        self.check_cancelled()?;
        let connection = match &self.kind {
            Kind::Api { connection, .. } => connection,
            // Codex makes the picture with its own image tool, in a folder of the call (its own process; `cli_picture`).
            Kind::Codex => return self.codex_image_call(prompt, limits, sent).await,
            _ => return Err(cannot_make()),
        };
        let key = api_key(&self.name);
        match tokio::time::timeout(limits.timeout, self.api_image_call(connection, key, prompt, sent)).await {
            Ok(result) => result,
            Err(_) => Err(ProviderError::new("timeout", "The picture request took too long. It may have been billed.")
                .with_diagnostics(json!({"provider": self.name, "model": self.model}))),
        }
    }

    async fn api_image_call(&self, connection: &Value, key: Option<String>, prompt: &str, sent: &AtomicBool) -> Result<ImageReply, ProviderError> {
        let protocol = connection.get("protocol").and_then(Value::as_str).unwrap_or("openai");
        if !matches!(protocol, "gemini" | "openai") {
            return Err(cannot_make());
        }
        let endpoint = validate_endpoint(connection.get("endpoint").and_then(Value::as_str).unwrap_or_default())
            .map_err(|error| ProviderError::new("configuration", error))?;
        if endpoint.is_empty() || self.model.is_empty() {
            return Err(ProviderError::new("configuration", "Set the address and the model of this connection in Settings."));
        }
        let requires_key = connection.get("requires_key").and_then(Value::as_bool).unwrap_or(true);
        if key.is_none() && requires_key {
            return Err(ProviderError::new("authentication", "Save an API key for this connection in Settings."));
        }
        let (request, payload) = if protocol == "gemini" {
            // The key goes in a header: a key in the address would end up in logs and error reports.
            let mut request = picture_client().post(gemini_url(&endpoint, &self.model)?);
            if let Some(key) = &key {
                request = request.header("x-goog-api-key", key);
            }
            let mut payload = json!({"contents": [{"role": "user", "parts": [{"text": prompt}]}], "generationConfig": {"responseModalities": ["TEXT", "IMAGE"]}, "store": false});
            // Written by the illustration feature for a model that lets a request choose how long it thinks.
            if let Some(level) = connection.get("picture_thinking").and_then(Value::as_str) {
                payload["generationConfig"]["thinkingConfig"] = json!({"thinkingLevel": level});
            }
            (request, payload)
        } else {
            let base = endpoint.trim_end_matches("/chat/completions").trim_end_matches("/images/generations");
            let mut request = picture_client().post(format!("{base}/images/generations"));
            if let Some(key) = &key {
                request = request.header("Authorization", format!("Bearer {key}"));
            }
            let mut payload = json!({"model": self.model, "prompt": prompt, "n": 1});
            // The models that are documented to take it are asked for the picture itself, not for a link. The newer
            // models always send the picture itself and refuse the field.
            if self.model.starts_with("dall-e") {
                payload["response_format"] = json!("b64_json");
            }
            (request, payload)
        };
        let body = self.picture_envelope_capped(request, &payload, MAX_IMAGE_REPLY_BYTES, sent).await?;
        if protocol == "gemini" {
            self.gemini_image_reply(&body)
        } else {
            self.openai_image_reply(&body)
        }
    }

    fn gemini_image_reply(&self, body: &Value) -> Result<ImageReply, ProviderError> {
        let model = body.get("modelVersion").and_then(Value::as_str).filter(|name| !name.is_empty()).unwrap_or(&self.model).to_string();
        let candidate = body.get("candidates").and_then(Value::as_array).and_then(|candidates| candidates.first());
        let diagnostics = json!({"provider": self.name, "model": self.model});
        let Some(candidate) = candidate else {
            return Err(match body.get("promptFeedback").and_then(|feedback| feedback.get("blockReason")).and_then(Value::as_str) {
                Some(reason) => ProviderError::new("provider_failed", format!("Google Gemini blocked this request ({reason}). Try another wish or another model.")),
                None => no_picture(),
            }
            .with_diagnostics(diagnostics));
        };
        let parts = candidate.get("content").and_then(|content| content.get("parts")).and_then(Value::as_array).cloned().unwrap_or_default();
        // A thinking model can send its draft pictures first, marked as thought: only an unmarked one is the result.
        let found = parts.iter().filter(|part| part.get("thought").and_then(Value::as_bool) != Some(true)).find_map(|part| {
            let data = part.get("inlineData").or_else(|| part.get("inline_data"))?;
            let mime = data.get("mimeType").or_else(|| data.get("mime_type")).and_then(Value::as_str)?;
            mime.starts_with("image/").then(|| data.get("data").and_then(Value::as_str)).flatten()
        });
        let Some(text) = found else {
            let finish = candidate.get("finishReason").and_then(Value::as_str).unwrap_or_default();
            return Err(if matches!(finish, "" | "STOP" | "MAX_TOKENS") {
                no_picture()
            } else {
                ProviderError::new("provider_failed", format!("Google Gemini stopped the picture ({finish}). Try another wish or another model."))
            }
            .with_diagnostics(diagnostics));
        };
        let bytes = base64_decode(text).ok_or_else(not_valid)?;
        Ok(ImageReply { bytes, model, usage: gemini_usage(body) })
    }

    fn openai_image_reply(&self, body: &Value) -> Result<ImageReply, ProviderError> {
        let first = body.get("data").and_then(Value::as_array).and_then(|items| items.first());
        let usage = safe_usage(body.get("usage").unwrap_or(&Value::Null), &["input_tokens", "output_tokens", "prompt_tokens", "completion_tokens", "total_tokens"]);
        let diagnostics = json!({"provider": self.name, "model": self.model});
        if let Some(text) = first.and_then(|item| item.get("b64_json")).and_then(Value::as_str) {
            let bytes = base64_decode(text).ok_or_else(|| not_valid().with_diagnostics(diagnostics))?;
            return Ok(ImageReply { bytes, model: self.model.clone(), usage });
        }
        if first.and_then(|item| item.get("url")).is_some() {
            // A link is never followed: it would be a request to an address that nobody chose.
            return Err(ProviderError::new(
                "invalid_output",
                "The service sent a link instead of the picture. Use a model that sends the picture itself.",
            )
            .with_diagnostics(diagnostics));
        }
        Err(no_picture().with_diagnostics(diagnostics))
    }
}

fn no_picture() -> ProviderError {
    ProviderError::new("no_picture", "The service did not send a picture. Try again, or change your wish.")
}

fn not_valid() -> ProviderError {
    ProviderError::new("invalid_output", "The service sent data that is not a valid picture.")
}

/// The bytes of standard base64 text, as the services write it: with or without the closing `=`, with line breaks
/// between the lines. Anything else, a symbol that is not in the alphabet or a length that no text can have, is `None`.
pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut symbols: Vec<u8> = text.bytes().filter(|byte| !byte.is_ascii_whitespace()).collect();
    let mut padding = 0;
    while padding < 2 && symbols.last() == Some(&b'=') {
        symbols.pop();
        padding += 1;
    }
    if symbols.len() % 4 == 1 || (padding > 0 && (symbols.len() + padding) % 4 != 0) {
        return None;
    }
    let mut bytes = Vec::with_capacity(symbols.len() * 3 / 4);
    let (mut bits, mut held) = (0u32, 0u32);
    for symbol in symbols {
        let value = match symbol {
            b'A'..=b'Z' => symbol - b'A',
            b'a'..=b'z' => symbol - b'a' + 26,
            b'0'..=b'9' => symbol - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests;
