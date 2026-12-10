//! The illustration tool (change `ai-illustrations`, task I2).
//!
//! The tool makes one picture of the style "Ảnh minh họa" (an illustration, kept as a checked drawing) for one
//! place of a piece: a cover, a chapter opener or a slide. The service is Claude Code, through the lock-down of
//! `providers::cli_picture` (no tool, no file, no network of its own, a bounded process). Codex stays closed
//! (`not_verified`). The style "Ảnh tả thực" has no service yet, so it is shown as not available and it can never
//! cause a call.
//!
//! This file holds what is not a process: the settings, the colours of a look, the words that go to the model, the
//! gate (what must be asked before a call, as a pure function), and the run of one make (the call, the check, the
//! one automatic second try, the store). There is no HTTP route and no editor screen here: task I3 adds them and
//! can only reach the call through `illustrate`, which is the gate and the make together.
//!
//! What goes to the model is built by code and never by the text of the piece. The system prompt is one fixed
//! text. The text of the slide and the owner's wish are put in the user message as JSON strings, so that neither
//! can end its own place and start a new line of the message. A drawing that fails the allow-list of
//! `picture_check` is refused whole and never repaired.

use serde_json::{json, Map, Value};

use crate::pictures::Style;

/// The setting that holds the style that new pictures are made in.
pub const STYLE_KEY: &str = "illustration_style";
/// The setting that holds the provider that makes illustrations: `off` or the id of a provider.
pub const PROVIDER_KEY: &str = "illustration_provider";
/// The one provider that can make an illustration today.
pub const PROVIDER_ID: &str = "claude_code";
/// Why the style "Ảnh tả thực" cannot be chosen: no image service is set up.
pub const NO_IMAGE_SERVICE: &str = "no_image_service";

/// The colours of a look that the picture is drawn with, as the tokens of the look name them.
pub const LOOK_TOKENS: [&str; 12] = [
    "surface", "paper", "ink", "muted", "accent", "tint", "feature", "data-1", "data-2", "data-3", "data-4", "data-5",
];

/// A token of a look and its colour, as `#rrggbb` or `#rgb`.
pub type Colours = Vec<(String, String)>;

// ---- Settings ----

/// The two illustration settings of the library. A missing or odd value means the safe side: the style
/// "illustration" and no provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub style: Style,
    /// The id of the provider; `None` when the setting is `off` or missing.
    pub provider: Option<String>,
}

pub fn settings(map: &Map<String, Value>) -> Settings {
    Settings {
        style: map.get(STYLE_KEY).and_then(Value::as_str).and_then(Style::parse).unwrap_or(Style::Illustration),
        provider: map
            .get(PROVIDER_KEY)
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && *id != "off")
            .map(str::to_string),
    }
}

/// Whether pictures of this style can be made now. The style "Ảnh tả thực" cannot, until a service exists.
pub fn style_available(style: Style) -> Result<(), &'static str> {
    match style {
        Style::Illustration => Ok(()),
        Style::Realistic => Err(NO_IMAGE_SERVICE),
    }
}

/// The styles that Settings offers, each with whether it can be chosen and, if not, why.
pub fn style_options() -> Vec<Value> {
    [Style::Illustration, Style::Realistic]
        .into_iter()
        .map(|style| {
            let reason = style_available(style).err();
            json!({"id": style.name(), "available": reason.is_none(), "reason": reason})
        })
        .collect()
}

/// Whether the provider can be chosen to make illustrations: Claude Code, and no other. Codex is closed for
/// pictures in this release (`not_verified`) and the other providers have no lock-down that the app can check.
pub fn can_be_chosen(provider_id: &str) -> bool {
    provider_id == PROVIDER_ID
}

/// The providers that Settings offers for illustrations. Claude Code is listed when its tool is found or it is
/// already chosen, so that a choice whose tool went missing still shows as what is saved. Codex is always listed
/// as closed, with its reason.
pub fn provider_options(map: &Map<String, Value>) -> Vec<Value> {
    let chosen = settings(map).provider;
    let value = Value::Object(map.clone());
    let mut options = Vec::new();
    if crate::providers::subscription_tool_ready(PROVIDER_ID) || chosen.as_deref() == Some(PROVIDER_ID) {
        let model = crate::providers::make_provider(&json!({"provider": PROVIDER_ID, "claude_code_model": map.get("claude_code_model")}), None)
            .map(|provider| provider.model)
            .unwrap_or_default();
        options.push(json!({
            "id": PROVIDER_ID,
            "label": crate::provider_config::provider_label(&value, PROVIDER_ID),
            "model": model,
            "can_make": true,
            "reason": Value::Null,
        }));
    }
    options.push(json!({
        "id": "codex",
        "label": crate::provider_config::provider_label(&value, "codex"),
        "model": "",
        "can_make": false,
        "reason": crate::providers::CODEX_PICTURES_REASON,
    }));
    options
}

// ---- The colours of a look ----

fn is_colour(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// The colours of a look for a picture: the light colours that the look is designed with, where the owner's
/// changes of that look (`{"light": {token: colour}}`, as saved in the `looks` table) replace the ones they name.
/// Only a colour of the form `#rgb` or `#rrggbb` is taken, from either place: the colours go into a prompt, and
/// a changed value is the owner's text. `None` when the look is unknown or has no usable colour.
pub fn look_colours(details: &Value, changes: Option<&Value>, look_id: &str) -> Option<Colours> {
    let look = details
        .get("looks")?
        .as_array()?
        .iter()
        .find(|look| look.get("id").and_then(Value::as_str) == Some(look_id))?;
    let designed = look.pointer("/designed/light")?.as_object()?;
    let changed = changes.and_then(|changes| changes.get("light")).and_then(Value::as_object);
    let colours: Colours = LOOK_TOKENS
        .iter()
        .filter_map(|token| {
            let own = changed.and_then(|changed| changed.get(*token)).and_then(Value::as_str).map(str::trim).filter(|text| is_colour(text));
            let value = own.or_else(|| designed.get(*token).and_then(Value::as_str).filter(|text| is_colour(text)))?;
            Some((token.to_string(), value.to_ascii_lowercase()))
        })
        .collect();
    (!colours.is_empty()).then_some(colours)
}

/// The colours of a look as the app draws it now: the designed colours and the owner's changes in the library.
pub async fn colours_of_look(pool: Option<&sqlx::SqlitePool>, look_id: &str) -> Option<Colours> {
    let changes = crate::look_rows(pool).await;
    look_colours(crate::look_assets(), changes.get(look_id), look_id)
}

#[cfg(test)]
mod tests;
