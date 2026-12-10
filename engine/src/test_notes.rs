//! A piece with review notes that name internal ids, for tests only (change `small-fixes`, item A).
//!
//! The piece is the authored coffee piece of the browser specs (`tests_app/fixtures/spec-pages.json`, invented
//! content), with its ideas, relationships and passages renamed to the ids the app really writes
//! (`extraction_0000_u1`, `s000008`) and with review notes written the way the reviewing model writes them, in
//! Vietnamese, naming those ids. Some ids belong to nothing in the piece, on purpose.
//!
//! This module exists only in test builds and in builds with the `test-fixtures` feature.

use std::collections::HashMap;

use serde_json::{json, Value};

pub struct Bundle {
    pub source: Value,
    pub knowledge: Value,
    pub presentation: Value,
    pub lecture: Value,
}

/// The saved notes, as the app stored them. The first is on the idea `extraction_0000_u1` ("Ba đường truyền nhiệt",
/// which the first slide of the deck cites), the second on the relationship `extraction_0000_r1`, the third in the
/// overview's caveats, the last in the limitations. `s000099` and `extraction_0000_u9` name nothing in the piece.
pub const UNIT_NOTE: &str = "Source review: Câu về extraction_0000_u3 không có trong s000008 (xem s000003, s000099).";
pub const RELATIONSHIP_NOTE: &str = "Source review: extraction_0000_r1 chỉ là suy luận từ s000008.";
pub const CONCLUSION_NOTES: [&str; 2] = [
    "Kết luận bỏ phạm vi so sánh: nguồn (s000014) chỉ nói về một đợt rang.",
    "Ngoài ra extraction_0000_u4, s000003 chưa đủ.",
];
pub const LIMITATIONS: [&str; 5] = [
    "extraction_0000_u1: nguồn không nêu số liệu đo (s000008).",
    "extraction_0000_r2: nguồn không nói rõ chiều nhân quả.",
    "Mọi con số là số liệu minh họa để kiểm thử.",
    "extraction_0000_u9: một ý không còn trong bài.",
    "Trong s00g0000_p1, nhận định này chỉ là lời người nói.",
];

/// The same notes as a learner should read them (only the unit tests read them).
#[cfg(test)]
pub const UNIT_NOTE_SHOWN: &str = "Kiểm tra nguồn: Câu về “Truyền nhiệt đối lưu” không có trong 3:30 (xem 1:00).";
#[cfg(test)]
pub const RELATIONSHIP_NOTE_SHOWN: &str = "Kiểm tra nguồn: “Lưu lượng gió → tăng truyền nhiệt đối lưu → Truyền nhiệt đối lưu” chỉ là suy luận từ 3:30.";
#[cfg(test)]
pub const CONCLUSION_NOTES_SHOWN: [&str; 2] = [
    "Kết luận bỏ phạm vi so sánh: nguồn (6:30) chỉ nói về một đợt rang.",
    "Ngoài ra “Tốc độ tăng nhiệt (RoR)”, 1:00 chưa đủ.",
];
#[cfg(test)]
pub const LIMITATIONS_SHOWN: [&str; 5] = [
    "“Ba đường truyền nhiệt”: nguồn không nêu số liệu đo (3:30).",
    "“Truyền nhiệt đối lưu → làm RoR tăng → Tốc độ tăng nhiệt (RoR)”: nguồn không nói rõ chiều nhân quả.",
    "Mọi con số là số liệu minh họa để kiểm thử.",
    "một ý không còn trong bài.",
    "Trong nhận định này chỉ là lời người nói.",
];

/// Every string value that is exactly a key becomes its value (keys of objects are never changed).
fn rename(value: &mut Value, names: &HashMap<String, String>) {
    match value {
        Value::String(text) => {
            if let Some(new) = names.get(text.as_str()) {
                *text = new.clone();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| rename(item, names)),
        Value::Object(map) => map.values_mut().for_each(|item| rename(item, names)),
        _ => {}
    }
}

/// The piece of `spec["figures"]` with the app's own ids and the notes above. The notes of the piece are the
/// saved ones, so the page and the deck are drawn from them as an old piece would be.
pub fn piece(spec: &Value) -> Result<Bundle, String> {
    let figures = spec.get("figures").ok_or("the fixture has no figures piece")?;
    let part = |name: &str| figures.get(name).cloned().ok_or_else(|| format!("the figures piece has no {name}"));
    let mut bundle = Bundle { source: part("source")?, knowledge: part("knowledge")?, presentation: part("presentation")?, lecture: part("lecture")? };
    let mut names: HashMap<String, String> = HashMap::new();
    for number in 1..=16 {
        names.insert(format!("s{number}"), format!("s{number:06}"));
    }
    for (old, new) in [
        ("heat", "extraction_0000_u1"),
        ("airflow", "extraction_0000_u2"),
        ("convection", "extraction_0000_u3"),
        ("ror", "extraction_0000_u4"),
        ("gas", "extraction_0000_u5"),
        ("air_convection", "extraction_0000_r1"),
        ("convection_ror", "extraction_0000_r2"),
    ] {
        names.insert(old.into(), new.into());
    }
    for part in [&mut bundle.source, &mut bundle.knowledge, &mut bundle.presentation, &mut bundle.lecture] {
        rename(part, &names);
    }
    // The saved source carries a hash of its passages (ids included), which the renaming changed.
    let hash = crate::models::content_hash(bundle.source["snippets"].as_array().ok_or("the source has no snippets")?);
    bundle.source["content_hash"] = json!(hash);
    let knowledge = &mut bundle.knowledge;
    let found = knowledge["units"].as_array_mut().and_then(|units| units.iter_mut().find(|item| item["id"] == "extraction_0000_u1"));
    found.ok_or("a renamed idea is missing")?["caveats"] = json!([UNIT_NOTE]);
    let found = knowledge["relationships"].as_array_mut().and_then(|items| items.iter_mut().find(|item| item["id"] == "extraction_0000_r1"));
    found.ok_or("a renamed relationship is missing")?["caveats"] = json!([RELATIONSHIP_NOTE]);
    knowledge["main_conclusion_status"] = json!("uncertain");
    knowledge["main_conclusion_caveats"] = json!(CONCLUSION_NOTES);
    let mut limitations: Vec<Value> = LIMITATIONS.iter().map(|note| json!(note)).collect();
    limitations.extend(knowledge["limitations"].as_array().cloned().unwrap_or_default());
    knowledge["limitations"] = Value::Array(limitations);
    Ok(bundle)
}

/// A title that is markup, for a label to carry: shown only as text, whatever draws it.
#[cfg(feature = "test-fixtures")]
pub const HOSTILE_TITLE: &str = "<img src=x onerror=\"window.__noteXss=1\"> & \"q\"";

/// The idea `extraction_0000_u3` (named by the notes) gets the hostile title (the browser-spec pages use it).
#[cfg(feature = "test-fixtures")]
pub fn with_hostile_title(bundle: &mut Bundle) {
    let units = bundle.knowledge["units"].as_array_mut().into_iter().flatten();
    for unit in units.filter(|unit| unit["id"] == "extraction_0000_u3") {
        unit["title"] = json!(HOSTILE_TITLE);
    }
}

/// Ids of the app's own shapes still in a text, found without the code under test: a plain scan.
#[cfg(test)]
pub fn leftover_ids(text: &str) -> Vec<String> {
    let characters: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    for at in 0..characters.len() {
        if at > 0 && (characters[at - 1].is_alphanumeric() || characters[at - 1] == '_') {
            continue;
        }
        let rest: String = characters[at..].iter().take(24).collect();
        let digits_after = |start: usize, count: usize| rest.chars().skip(start).take(count).all(|c| c.is_ascii_digit()) && rest.chars().count() >= start + count;
        let hit = (rest.starts_with("extraction_") && digits_after(11, 4))
            || (rest.starts_with("screen-") && digits_after(7, 6))
            || (rest.starts_with('s') && digits_after(1, 6))
            || (rest.starts_with('s') && digits_after(1, 2) && rest[3..].starts_with('g') && digits_after(4, 4));
        if hit {
            found.push(rest.split(|c: char| c.is_whitespace() || ",;:().".contains(c)).next().unwrap_or_default().to_string());
        }
    }
    found
}

/// The text a reader sees in a page: no script, no style, no tag, with the five escapes undone.
#[cfg(test)]
pub fn visible_text(html: &str) -> String {
    let mut text = html.to_string();
    for (open, close) in [("<script", "</script>"), ("<style", "</style>")] {
        while let Some(start) = text.find(open) {
            let end = text[start..].find(close).map_or(text.len(), |at| start + at + close.len());
            text.replace_range(start..end, " ");
        }
    }
    let mut plain = String::new();
    let mut inside = false;
    for character in text.chars() {
        match character {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                plain.push(' ');
            }
            _ if !inside => plain.push(character),
            _ => {}
        }
    }
    plain
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The independent scan finds every shape, and only those.
    #[test]
    fn the_leftover_scan_finds_the_shapes_of_the_app_and_nothing_else() {
        assert_eq!(leftover_ids("a extraction_0000_u1, b s000304 (s000008) screen-000002 s00g0000_p1."), [
            "extraction_0000_u1", "s000304", "s000008", "screen-000002", "s00g0000_p1"
        ]);
        assert!(leftover_ids("s12345 và as000001 và 4,2 tỷ và extraction_000_u1 và screen-12").is_empty());
        assert!(leftover_ids(&format!("{UNIT_NOTE_SHOWN} {RELATIONSHIP_NOTE_SHOWN} {}", LIMITATIONS_SHOWN.join(" "))).is_empty());
        assert_eq!((leftover_ids(UNIT_NOTE).len(), leftover_ids(&LIMITATIONS.join(" ")).len()), (4, 5));
    }

    #[test]
    fn the_visible_text_leaves_out_code_and_markup() {
        let html = "<p class=\"a s000001\">Một &amp; hai <b>ba</b></p><script>var s000001 = 1;</script><style>.s000001{}</style><p>bốn</p>";
        assert_eq!(visible_text(html).split_whitespace().collect::<Vec<_>>().join(" "), "Một & hai ba bốn");
    }

    #[test]
    fn the_piece_is_valid_and_carries_the_saved_notes() {
        let spec: Value = serde_json::from_str(include_str!("../../tests_app/fixtures/spec-pages.json")).unwrap();
        let bundle = piece(&spec).unwrap();
        crate::models::validate_bundle(&bundle.source, &bundle.knowledge, &bundle.presentation).unwrap();
        crate::models::validate_lecture(&bundle.knowledge, &bundle.lecture).unwrap();
        let unit = bundle.knowledge["units"].as_array().unwrap().iter().find(|unit| unit["id"] == "extraction_0000_u1").unwrap();
        assert_eq!(unit["caveats"], json!([UNIT_NOTE]));
    }
}
