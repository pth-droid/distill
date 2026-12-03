//! Source input primitives, not yet connected to the worker.
pub fn youtube_id(input: &str) -> Result<String, &'static str> {
    fn valid(id: &str) -> bool {
        id.len() == 11
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    }
    let input = input.trim();
    if valid(input) {
        return Ok(input.into());
    }
    let url = url::Url::parse(&if input.contains("://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    })
    .map_err(|_| "invalid URL")?;
    if !["http", "https"].contains(&url.scheme())
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.port(), None | Some(80) | Some(443))
    {
        return Err("invalid URL");
    }
    let candidate = match url.host_str().unwrap_or_default() {
        "youtu.be" => url.path().trim_matches('/').to_owned(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            if url.path() == "/watch" {
                url.query_pairs()
                    .find(|(key, value)| key == "v" && !value.is_empty())
                    .map(|(_, value)| value.into_owned())
                    .unwrap_or_default()
            } else {
                let path = url
                    .path()
                    .strip_prefix('/')
                    .unwrap_or("")
                    .strip_suffix('/')
                    .unwrap_or(url.path().strip_prefix('/').unwrap_or(""));
                match path.split_once('/') {
                    Some(("shorts" | "embed" | "live", id)) => id.to_owned(),
                    _ => String::new(),
                }
            }
        }
        _ => String::new(),
    };
    if valid(&candidate) {
        Ok(candidate)
    } else {
        Err("invalid YouTube link")
    }
}

fn timestamp(text: &str) -> Result<f64, &'static str> {
    let normalized = text.replace(',', ".");
    let parts: Vec<_> = normalized.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return Err("invalid timestamp");
    }
    let seconds: f64 = parts[parts.len() - 1]
        .parse()
        .map_err(|_| "invalid timestamp")?;
    let minutes: i64 = parts[parts.len() - 2]
        .parse()
        .map_err(|_| "invalid timestamp")?;
    let hours: i64 = if parts.len() == 3 {
        parts[0].parse().map_err(|_| "invalid timestamp")?
    } else {
        0
    };
    if !seconds.is_finite()
        || !(0.0..60.0).contains(&seconds)
        || !(0..60).contains(&minutes)
        || hours < 0
    {
        return Err("invalid timestamp");
    }
    Ok(hours as f64 * 3600.0 + minutes as f64 * 60.0 + seconds)
}

pub fn subtitle_snippets(text: &str) -> Result<Vec<serde_json::Value>, &'static str> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<_> = normalized.split('\n').collect();
    let tag = regex::Regex::new(r"<[^>]+>").unwrap();
    let speaker = regex::Regex::new(r"<v\s+([^>]+)>").unwrap();
    let note = regex::Regex::new(r"^(NOTE(?:\s|$)|STYLE$|REGION$)").unwrap();
    let mut index = 0;
    let mut snippets = Vec::new();
    while index < lines.len() {
        let line = lines[index].trim();
        if note.is_match(line) {
            while index < lines.len() && !lines[index].trim().is_empty() {
                index += 1;
            }
            continue;
        }
        let Some((start, end)) = line.split_once("-->") else {
            index += 1;
            continue;
        };
        let start = timestamp(start.trim())?;
        let end = timestamp(end.split_whitespace().next().ok_or("invalid timestamp")?)?;
        index += 1;
        let mut contents = Vec::new();
        while index < lines.len() && !lines[index].trim().is_empty() {
            contents.push(lines[index].trim());
            index += 1;
        }
        let content = contents.join(" ");
        let who = speaker.captures(&content).map(|c| c[1].to_owned());
        let stripped = tag.replace_all(&content, "");
        let content = html_escape::decode_html_entities(&stripped)
            .trim()
            .to_owned();
        if !content.is_empty() {
            snippets.push(serde_json::json!({"id":format!("s{:06}", snippets.len()+1),"text":content,"start":start,"end":end,"duration":end-start,"timing_basis":"caption","speaker":who}));
        }
    }
    Ok(snippets)
}

pub fn plain_text_snippets(text: &str) -> Vec<serde_json::Value> {
    let split = regex::Regex::new(r"\n\s*\n").unwrap();
    split.split(text).map(str::trim).filter(|part| !part.is_empty()).enumerate()
        .map(|(index, part)| serde_json::json!({"id":format!("s{:06}",index+1),"text":part,"timing_basis":"unknown"}))
        .collect()
}

/// Validate the timing invariants used by Python's source model before storing cues.
pub fn validate_subtitle_snippets(snippets: &[serde_json::Value]) -> Result<(), &'static str> {
    if snippets.is_empty() {
        return Err("empty transcript");
    }
    let mut ids = std::collections::HashSet::new();
    for snippet in snippets {
        let id = snippet
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .ok_or("invalid id")?;
        if !ids.insert(id) {
            return Err("duplicate id");
        }
        if snippet
            .get("text")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .is_none()
        {
            return Err("empty text");
        }
        let start = snippet
            .get("start")
            .and_then(|v| v.as_f64())
            .ok_or("invalid start")?;
        let end = snippet
            .get("end")
            .and_then(|v| v.as_f64())
            .ok_or("invalid end")?;
        let duration = snippet
            .get("duration")
            .and_then(|v| v.as_f64())
            .ok_or("invalid duration")?;
        if !start.is_finite()
            || !end.is_finite()
            || !duration.is_finite()
            || start < 0.0
            || end < start
            || duration < 0.0
        {
            return Err("invalid timing");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run via rust/tests/verify_inputs.py"]
    fn matches_python_cases() {
        let file = std::env::var("DISTILL_INPUT_FIXTURE").expect("fixture required");
        let rows: Vec<(String, Option<String>)> =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        for (input, expected) in rows {
            assert_eq!(youtube_id(&input).ok(), expected, "{input}");
        }
    }
    #[test]
    #[ignore = "run via rust/tests/verify_inputs.py"]
    fn matches_python_subtitles() {
        let file = std::env::var("DISTILL_SUBTITLE_FIXTURE").expect("fixture required");
        let rows: Vec<(String, Option<Vec<serde_json::Value>>)> =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        for (input, expected) in rows {
            assert_eq!(subtitle_snippets(&input).ok(), expected, "{input}");
        }
    }
    #[test]
    #[ignore = "run via rust/tests/verify_inputs.py"]
    fn matches_python_subtitle_validation() {
        let file = std::env::var("DISTILL_VALIDATE_FIXTURE").expect("fixture required");
        let rows: Vec<(String, bool)> =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        for (input, expected) in rows {
            let actual = subtitle_snippets(&input)
                .and_then(|snippets| validate_subtitle_snippets(&snippets));
            assert_eq!(actual.is_ok(), expected, "{input}");
        }
    }
    #[test]
    fn plain_text_keeps_paragraphs_and_has_no_guessed_timestamps() {
        let snippets = plain_text_snippets("Đoạn một\nliên tiếp\n\n  Đoạn hai  \n\n");
        assert_eq!(snippets.len(), 2);
        assert_eq!(snippets[0]["text"], "Đoạn một\nliên tiếp");
        assert_eq!(snippets[1]["id"], "s000002");
        assert_eq!(snippets[1]["timing_basis"], "unknown");
        assert!(snippets[1].get("start").is_none());
    }
    #[test]
    fn subtitle_validation_rejects_invalid_and_duplicate_cues() {
        let good = subtitle_snippets("00:01.000 --> 00:02.000\nHello\n").unwrap();
        assert!(validate_subtitle_snippets(&good).is_ok());
        assert!(validate_subtitle_snippets(&[]).is_err());
        assert!(validate_subtitle_snippets(&[good[0].clone(), good[0].clone()]).is_err());
        let reversed = subtitle_snippets("00:02.000 --> 00:01.000\nHello\n").unwrap();
        assert!(validate_subtitle_snippets(&reversed).is_err());
    }
    #[test]
    fn accepts_expected_links_and_rejects_spoofing() {
        for value in [
            "d1X7LgYpRds",
            "https://youtu.be/d1X7LgYpRds?t=2",
            "www.youtube.com/watch?v=d1X7LgYpRds",
            "https://m.youtube.com/shorts/d1X7LgYpRds/",
        ] {
            assert_eq!(youtube_id(value).unwrap(), "d1X7LgYpRds");
        }
        for value in [
            "https://youtube.com.evil.test/watch?v=d1X7LgYpRds",
            "https://youtube.com@evil.test/watch?v=d1X7LgYpRds",
            "https://youtube.com:1234/watch?v=d1X7LgYpRds",
            "https://youtu.be/d1X7LgYpRds/extra",
            "ftp://youtube.com/watch?v=d1X7LgYpRds",
        ] {
            assert!(youtube_id(value).is_err(), "{value}");
        }
    }
}
