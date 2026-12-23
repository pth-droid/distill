//! The selection map of the summary video: which kinds of scene exist, when to use each, their slots and limits.
//! One file feeds the AI input, the answer schema, the check, the times and the templates (AC-V04), so every
//! function that reads the map takes it as an argument and a test can give a changed copy.

use std::sync::OnceLock;

use serde_json::{Map, Value};

/// The keys of a kind that the AI needs to choose it and to fill it. The rest is for the drawing.
const FOR_THE_AI: [&str; 8] = ["place", "count", "units", "use_when", "avoid_when", "use_instead", "slots", "say"];

pub fn catalogue() -> &'static Value {
    static MAP: OnceLock<Value> = OnceLock::new();
    MAP.get_or_init(|| serde_json::from_str(include_str!("video_map.json")).expect("valid video map"))
}

pub fn kinds(map: &Value) -> &Map<String, Value> {
    map["kinds"].as_object().expect("video kinds")
}

/// The kinds that the AI may write. The app writes the others itself (the end card).
pub fn ai_kinds(map: &Value) -> impl Iterator<Item = (&String, &Value)> {
    kinds(map).iter().filter(|(_, kind)| kind["written_by"] != "app")
}

/// The map as the AI gets it (part B of the kit): the limits of the script, and each kind that it may write
/// without the keys of the drawing.
pub fn for_the_ai(map: &Value) -> Value {
    let kinds: Map<String, Value> = ai_kinds(map)
        .map(|(name, kind)| {
            let shown: Map<String, Value> = FOR_THE_AI
                .iter()
                .filter_map(|key| kind.get(*key).map(|value| (key.to_string(), value.clone())))
                .filter(|(_, value)| value.as_str() != Some("") && value.as_array().map_or(true, |list| !list.is_empty()))
                .collect();
            (name.clone(), Value::Object(shown))
        })
        .collect();
    serde_json::json!({"script": map["script"], "kinds": kinds})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_names_its_slots_sizes_and_template() {
        let map = catalogue();
        // The map alone lists the kinds, so a new one needs no change here. The app itself writes the end card.
        assert_eq!(kinds(map)["source"]["written_by"], "app");
        for (name, kind) in kinds(map) {
            assert!(!kind["use_when"].as_str().unwrap().is_empty(), "{name}");
            assert!(kind["template"].as_str().unwrap().ends_with(".html"), "{name}");
            let slots: Vec<_> = kind["slots"].as_object().unwrap().keys().collect();
            for format in map["formats"].as_object().unwrap().keys() {
                let sizes = kind["sizes"][format].as_object().unwrap_or_else(|| panic!("{name} has no sizes for {format}"));
                assert_eq!(sizes.keys().collect::<Vec<_>>(), slots, "{name} {format}");
                for (slot, size) in sizes {
                    assert!(size[0].as_u64() >= size[1].as_u64() && size[1].as_u64() >= Some(28), "{name} {format} {slot}");
                }
            }
        }
    }

    #[test]
    fn the_ai_sees_the_limits_and_nothing_of_the_drawing() {
        let shown = for_the_ai(catalogue());
        assert!(shown["kinds"].get("source").is_none());
        assert_eq!(shown["kinds"]["steps"]["slots"]["step"]["items"], serde_json::json!([2, 4]));
        let text = shown.to_string();
        for word in ["template", "motion", "sizes", "safe", "html"] {
            assert!(!text.contains(word), "{word} is in {text}");
        }
        assert!(text.len() < 3500, "{} bytes", text.len());
    }
}
