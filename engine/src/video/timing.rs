//! The times of the scenes, in frames (task T1).

use std::collections::BTreeMap;

use serde_json::{json, Value};

/// When each scene starts and how many frames it lasts: `{"fps", "frames", "scenes": [{"id", "start", "frames"}]}`.
/// A scene stays long enough to read its texts on screen and, with the voice on, at least as long as its clip and
/// a short rest (spec section 5 point 10), in whole frames. A scene without a clip has only its reading time.
pub fn timeline(map: &Value, script: &Value, clips: &BTreeMap<String, f64>) -> Value {
    let rule = |key: &str| map["timing"][key].as_f64().expect("video timing");
    let fps = rule("fps");
    let mut start = 0_u64;
    let scenes: Vec<Value> = script["scenes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|scene| {
            let reading = (letters(&scene["texts"]) as f64 / rule("letters_per_second") + rule("reading_extra_seconds"))
                .max(rule("least_seconds"));
            let clip = scene["id"].as_str().and_then(|id| clips.get(id));
            let seconds = clip.map_or(reading, |clip| reading.max(clip + rule("after_voice_seconds")));
            // The tolerance keeps a floating point tail (25 letters: 95.00000000000001 frames) from adding a frame.
            let frames = (seconds * fps - 1e-6).ceil() as u64;
            let timed = json!({"id": scene["id"], "start": start, "frames": frames});
            start += frames;
            timed
        })
        .collect();
    json!({"fps": map["timing"]["fps"], "frames": start, "scenes": scenes})
}

/// The characters on screen that are not spaces, in every text of a scene.
fn letters(texts: &Value) -> usize {
    match texts {
        Value::String(text) => text.chars().filter(|character| !character.is_whitespace()).count(),
        Value::Array(items) => items.iter().map(letters).sum(),
        Value::Object(slots) => slots.values().map(letters).sum(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::map;

    /// A script with only what the times are made from: the ids and the texts on screen.
    fn script(texts: &[Value]) -> Value {
        let scenes: Vec<Value> =
            texts.iter().enumerate().map(|(index, texts)| json!({"id": format!("s{:02}", index + 1), "texts": texts})).collect();
        json!({ "scenes": scenes })
    }

    fn frames(timeline: &Value) -> Vec<u64> {
        timeline["scenes"].as_array().unwrap().iter().map(|scene| scene["frames"].as_u64().unwrap()).collect()
    }

    // AC-V05, spec section 5 point 10: letters / 15 + 1.5 seconds, at least 3 seconds, at 30 frames per second.
    #[test]
    fn a_scene_stays_long_enough_to_read() {
        let script = script(&[
            json!({"line": "Short line"}), // 9 letters: 2.1 s, so the least time
            json!({"headline": "a".repeat(20), "support": "b".repeat(25)}), // 45 letters: 4.5 s
            // 6 + 21 + 23 + 20 = 70 letters: the title and every step count; a space does not, and a letter with its marks is one
            json!({"title": "Ba bước", "step": ["Rang hạt cà phê thật kỹ nhé", "Để nguội trên khay nhôm mỏng", "c".repeat(20)]}),
            json!({"line": "d".repeat(25)}), // 25 letters: 95 frames exactly, a floating point tail adds none
        ]);
        let timeline = timeline(map::catalogue(), &script, &BTreeMap::new());
        // 70 letters: 70 / 15 + 1.5 = 6.17 s = 185 frames.
        assert_eq!(frames(&timeline), [90, 135, 185, 95]);
        assert_eq!(timeline["fps"], 30);
        assert_eq!(timeline["frames"], 90 + 135 + 185 + 95);
        let starts: Vec<&Value> = timeline["scenes"].as_array().unwrap().iter().map(|scene| &scene["start"]).collect();
        assert_eq!(starts, [&json!(0), &json!(90), &json!(225), &json!(410)]);
        assert_eq!(timeline["scenes"][3]["id"], "s04");
    }

    // AC-V05: with the voice on, a scene also lasts at least as long as its clip plus 0.6 seconds.
    #[test]
    fn a_scene_lasts_at_least_its_clip_and_a_short_rest() {
        let script = script(&[
            json!({"line": "Short line"}), // a 6 s clip: 6.6 s = 198 frames
            json!({"line": "d".repeat(75)}), // reading 6.5 s = 195 frames; a 2 s clip does not shorten it
            json!({"line": "Short line"}), // 4.01 s + 0.6 = 138.3 frames, up to 139
            json!({"title": "No clip", "source": "Kênh"}), // the end card has no clip: its reading time
        ]);
        let clips = BTreeMap::from([("s01".to_string(), 6.0), ("s02".to_string(), 2.0), ("s03".to_string(), 4.01)]);
        let timeline = timeline(map::catalogue(), &script, &clips);
        assert_eq!(frames(&timeline), [198, 195, 139, 90]);
        assert_eq!(timeline["frames"], 198 + 195 + 139 + 90);
    }

    // AC-V05: two runs of one script and its clips give the same frames; the numbers of the rule are the map's.
    #[test]
    fn two_runs_agree_and_the_rule_follows_the_map() {
        let script = script(&[json!({"line": "Short line"}), json!({"line": "d".repeat(75)})]);
        let clips = BTreeMap::from([("s01".to_string(), 6.0)]);
        assert_eq!(timeline(map::catalogue(), &script, &clips), timeline(map::catalogue(), &script, &clips));
        let mut changed = map::catalogue().clone();
        changed["timing"] = json!({
            "fps": 24, "letters_per_second": 25, "reading_extra_seconds": 1.0, "least_seconds": 2.0,
            "after_voice_seconds": 1.0,
        });
        let timed = timeline(&changed, &script, &clips);
        // 6 s + 1 s = 168 frames; 75 / 25 + 1 = 4 s = 96 frames.
        assert_eq!((timed["fps"].as_u64(), frames(&timed)), (Some(24), vec![168, 96]));
    }
}
