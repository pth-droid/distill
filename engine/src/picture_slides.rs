//! The slide of a picture beside text (change `ai-illustrations`, task I1): layout `picture`.
//!
//! A saved slide with the layout `picture` names a picture by id (`pictures`). The drawing of the deck gets the
//! pictures it needs on the source record, in memory, under `pictures::PICTURES_KEY` (`pictures::attach`); this
//! file turns one into the slide's markup.
//!
//! Rules of the markup.
//! - The picture is the `src` of an `img`, as a `data:` URI, and nothing else: never markup in the page, never an
//!   `object`, `embed`, `iframe` or `use`. The reader's policy allows `img-src data:` only, and an image shown
//!   through `img` runs no script and loads nothing.
//! - The URI is checked once more here: the kind of picture must match its format (a drawing is SVG; a picture of a service
//!   is PNG or JPEG, and the entry names which) and the body must be the base64
//!   alphabet, so no quote or tag can leave the attribute whatever the source record holds.
//! - Every picture carries its label, a visible line under it, in the language of the deck: "Minh họa do AI tạo"
//!   or "AI-made illustration". It is part of the slide, so a page, a PDF, a PNG and a phone copy all show it.
//! - A slide whose picture is not there or is not usable is drawn by the caller as a plain `points` slide.

use serde_json::Value;

use crate::deck;
use crate::pictures::PICTURES_KEY;

/// The picture of an id as the page carries it, when the source holds a usable one.
pub fn uri<'a>(source: &'a Value, id: &str) -> Option<&'a str> {
    let entry = source.get(PICTURES_KEY)?.get(id)?;
    let uri = entry.get("uri")?.as_str()?;
    // The format of the picture decides what its URI may be: a drawing is SVG, a picture of a service is PNG or JPEG. An
    // entry with no format is a picture of the first kind, and its style decides.
    let style = entry.get("style")?.as_str()?;
    let prefix = match (style, entry.get("format").map(Value::as_str)) {
        ("illustration", None | Some(Some("svg"))) => "data:image/svg+xml;base64,",
        ("realistic", None) => "data:image/jpeg;base64,",
        ("illustration" | "realistic", Some(Some("png"))) => "data:image/png;base64,",
        ("illustration" | "realistic", Some(Some("jpg"))) => "data:image/jpeg;base64,",
        _ => return None,
    };
    let body = uri.strip_prefix(prefix)?;
    (!body.is_empty() && body.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')))
        .then_some(uri)
}

/// The label of every picture the AI made, in the language of the deck.
pub fn label(vi: bool) -> &'static str {
    if vi {
        "Minh họa do AI tạo"
    } else {
        "AI-made illustration"
    }
}

/// The content of the slide: the points on one side, the picture with its label on the other. The side changes
/// with the variant of the layout (1: picture right, 2: picture left).
pub fn markup(points: &[deck::Text], uri: &str, vi: bool) -> String {
    format!(
        r#"<div class="picture-slide"><div class="picture-slide-text">{}</div><figure class="picture-slide-frame"><img src="{uri}" alt=""><figcaption class="picture-label">{}</figcaption></figure></div>"#,
        deck::items(points, "picture-points", "ul", false),
        label(vi)
    )
}

#[cfg(test)]
mod tests;
