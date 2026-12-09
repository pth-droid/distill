//! The source card of a YouTube piece (Y4, decision M3 of `docs/changes/youtube-metadata.md`):
//! channel, upload date, length and a link to the video, as text only. No picture.
//!
//! Every value is text that YouTube returned: the renderer escapes it like other source text.
//! The link is always built from the stored video id; no URL from the description or from the
//! stored `url` field is used. A piece without a length and without a date (old pieces,
//! imported files) has no card, so it renders exactly as before.

use serde_json::Value;

use crate::renderer::{clock, escape};

/// What the card shows, read from the stored `source.json`. Empty strings are left out.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceCard {
    pub channel: String,
    pub published: String,
    pub length: String,
    pub video_id: String,
}

/// The longest video length that is shown or used, in seconds (24 hours).
pub const MAX_LENGTH_SECONDS: f64 = 86_400.0;

/// A stored video length that can be true: a finite number of seconds from 1 s to 24 hours
/// (Y6, review L5). Anything else (a string, 0, a negative or a huge number) is no length.
pub fn plausible_length(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|seconds| seconds.is_finite() && (1.0..=MAX_LENGTH_SECONDS).contains(seconds))
}

/// A YouTube video id as the app stores it: 11 letters, digits, `-` or `_`.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The card of a YouTube source, or `None` for imported files, sources without a valid video id
/// and sources stored before the video details were kept (no length and no date).
pub fn of(source: &Value, vi: bool) -> Option<SourceCard> {
    if source.get("origin").and_then(Value::as_str) == Some("import") {
        return None;
    }
    let video_id = source.get("video_id").and_then(Value::as_str).filter(|id| is_video_id(id))?;
    let metadata = source.get("metadata")?;
    let length = metadata.get("duration").and_then(plausible_length).map(clock).unwrap_or_default();
    let published = metadata
        .get("upload_date")
        .and_then(Value::as_str)
        .and_then(|date| long_date(date, vi))
        .unwrap_or_default();
    if length.is_empty() && published.is_empty() {
        return None;
    }
    let channel = metadata
        .get("author")
        .and_then(Value::as_str)
        .map(one_line)
        .unwrap_or_default();
    Some(SourceCard {
        channel,
        published,
        length,
        video_id: video_id.to_string(),
    })
}

impl SourceCard {
    pub fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.video_id)
    }

    /// The link to the video, its address as the text so it still reads on paper.
    pub fn link(&self) -> String {
        format!(
            r#"<a href="{}" target="_blank" rel="noopener noreferrer">youtube.com/watch?v={}</a>"#,
            escape(self.url()),
            escape(&self.video_id)
        )
    }

    /// (label, escaped value HTML) in reading order: channel, date, length, video.
    pub fn rows(&self, vi: bool) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        if !self.channel.is_empty() {
            rows.push((if vi { "Kênh" } else { "Channel" }, escape(&self.channel)));
        }
        if !self.published.is_empty() {
            rows.push((if vi { "Ngày đăng" } else { "Published" }, escape(&self.published)));
        }
        if !self.length.is_empty() {
            rows.push((length_label(vi), escape(&self.length)));
        }
        rows.push(("Video", self.link()));
        rows
    }

    /// The card of the reading page.
    pub fn page_html(&self, vi: bool) -> String {
        let rows: String = self
            .rows(vi)
            .into_iter()
            .map(|(label, value)| format!("<div><dt>{label}</dt><dd>{value}</dd></div>"))
            .collect();
        format!(
            r#"<dl class="source-card" aria-label="{}">{rows}</dl>"#,
            if vi { "Video nguồn" } else { "Source video" }
        )
    }
}

pub fn length_label(vi: bool) -> &'static str {
    if vi {
        "Thời lượng"
    } else {
        "Length"
    }
}

/// "2020-02-20" as "20 tháng 2, 2020" (Vietnamese) or "February 20, 2020" (English).
fn long_date(date: &str, vi: bool) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
    ];
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some()
        || year.len() != 4
        || month.len() != 2
        || day.len() != 2
        || ![year, month, day].iter().all(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let (month, day): (usize, u32) = (month.parse().ok()?, day.parse().ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(if vi {
        format!("{day} tháng {month}, {year}")
    } else {
        format!("{} {day}, {year}", MONTHS[month - 1])
    })
}

/// A channel name on one line: no control characters, spaces collapsed, at most 80 characters.
fn one_line(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|character| if character.is_control() { ' ' } else { character })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= 80 {
        joined
    } else {
        format!("{}…", joined.chars().take(79).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source(metadata: Value) -> Value {
        json!({"video_id": "0jspaMLxBig", "origin": "generated_captions", "metadata": metadata})
    }

    #[test]
    fn reads_the_stored_video_details() {
        let card = of(&source(json!({"author": "Lex Fridman", "duration": 5350, "upload_date": "2020-02-20"})), false).unwrap();
        assert_eq!(
            card,
            SourceCard {
                channel: "Lex Fridman".into(),
                published: "February 20, 2020".into(),
                length: "1:29:10".into(),
                video_id: "0jspaMLxBig".into(),
            }
        );
        let card = of(&source(json!({"duration": 308.6, "upload_date": "2026-12-03"})), true).unwrap();
        assert_eq!((card.published.as_str(), card.length.as_str(), card.channel.as_str()), ("3 tháng 12, 2026", "5:08", ""));
        assert_eq!(card.url(), "https://www.youtube.com/watch?v=0jspaMLxBig");
    }

    #[test]
    fn has_no_card_without_a_length_and_a_date_or_without_a_youtube_id() {
        assert_eq!(of(&source(json!({"author": "Channel"})), false), None);
        assert_eq!(of(&source(json!({"duration": null, "upload_date": ""})), false), None);
        assert_eq!(of(&source(json!({"duration": 0, "upload_date": "2020-13-01"})), false), None);
        let mut imported = source(json!({"duration": 60}));
        imported["origin"] = json!("import");
        assert_eq!(of(&imported, false), None);
        for id in [json!(null), json!("short"), json!("0jspaMLxBi\""), json!("0jspaMLxBig0")] {
            let mut other = source(json!({"duration": 60}));
            other["video_id"] = id;
            assert_eq!(of(&other, false), None);
        }
    }

    /// Y6 (review L5): only a finite length from 1 s to 24 hours is shown; any other value
    /// leaves the length out and keeps the rest of the card.
    #[test]
    fn shows_only_a_plausible_length() {
        for duration in [json!(1e300), json!(0), json!(-5), json!(0.5), json!(86_401), json!("480"), json!("NaN"), json!(true)] {
            let card = of(&source(json!({"author": "X", "duration": duration.clone(), "upload_date": "2026-12-03"})), false)
                .unwrap_or_else(|| panic!("{duration}: the card stays"));
            assert_eq!((card.length.as_str(), card.published.as_str(), card.channel.as_str()), ("", "December 3, 2026", "X"), "{duration}");
            assert_eq!(of(&source(json!({"duration": duration.clone()})), false), None, "{duration}: nothing left to show");
        }
        for (duration, shown) in [(json!(1), "0:01"), (json!(86_400), "24:00:00"), (json!(480), "8:00")] {
            assert_eq!(of(&source(json!({"duration": duration})), false).unwrap().length, shown);
        }
    }

    #[test]
    fn keeps_a_channel_name_on_one_line() {
        let card = of(&source(json!({"author": "A\nB\u{7}  C", "duration": 60})), false).unwrap();
        assert_eq!(card.channel, "A B C");
        let long = "x".repeat(100);
        assert_eq!(of(&source(json!({"author": long, "duration": 60})), false).unwrap().channel.chars().count(), 80);
    }
}
