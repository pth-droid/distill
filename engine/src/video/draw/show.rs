//! What the stage gets to draw (plan, section 3.4).

use serde_json::{json, Map, Value};

/// The show of a script, its times and a look. Everything in it is data for the stage: words, numbers and colours.
pub fn show(map: &Value, script: &Value, timeline: &Value, format: &str, look: &str, colours: &Value) -> Value {
    let vietnamese = script["language"] == "vi";
    let shape = &map["formats"][format];
    let told = script["scenes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut kinds = Map::new();
    let scenes: Vec<Value> = told
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            let name = scene["kind"].as_str().unwrap_or_default();
            let kind = &map["kinds"][name];
            kinds.entry(name).or_insert_with(|| json!({"motion": kind["motion"], "sizes": kind["sizes"][format]}));
            let times = &timeline["scenes"][index];
            json!({
                "id": scene["id"], "kind": name, "start": times["start"], "frames": times["frames"], "texts": scene["texts"],
                "label": label(&scene["status"], vietnamese),
                "source": music(&scene["music_credit"], vietnamese).or_else(|| place(&scene["second"], vietnamese)),
            })
        })
        .collect();
    json!({
        "format": format, "width": shape["width"], "height": shape["height"], "fps": timeline["fps"], "frames": timeline["frames"],
        "look": look, "colours": tokens(look, colours), "language": script["language"], "safe": shape["safe"], "kinds": kinds,
        "scenes": scenes,
    })
}

/// The same words as on a page (`renderer::badges`).
fn label(status: &Value, vietnamese: bool) -> Option<&'static str> {
    match (status.as_str()?, vietnamese) {
        ("inference", true) => Some("Suy luận"),
        ("inference", false) => Some("Inference"),
        ("uncertain", true) => Some("Chưa chắc chắn"),
        ("uncertain", false) => Some("Uncertain"),
        _ => None,
    }
}

fn place(second: &Value, vietnamese: bool) -> Option<String> {
    let time = crate::renderer::clock(second.as_f64()?);
    Some(if vietnamese { format!("Nguồn {time}") } else { format!("Source {time}") })
}

/// The line of the music on the end card, where a scene has no place in the source.
fn music(credit: &Value, vietnamese: bool) -> Option<String> {
    let credit = credit.as_str()?;
    Some(if vietnamese { format!("Nhạc: {credit}") } else { format!("Music: {credit}") })
}

/// The changed colours as the style names of the stage. The rule is the one of the decks (`render_look`): a name that the
/// look has, and a value `#rrggbb`. A colour that breaks it is left out, and the stage keeps the one of the look.
fn tokens(look: &str, colours: &Value) -> Map<String, Value> {
    let looks = crate::look_assets()["looks"].as_array().map(Vec::as_slice).unwrap_or_default();
    let designed = looks.iter().find(|entry| entry["id"] == look).and_then(|entry| entry["designed"]["light"].as_object());
    let (Some(designed), Some(colours)) = (designed, colours.as_object()) else { return Map::new() };
    colours
        .iter()
        .filter(|(name, _)| designed.contains_key(*name))
        .filter_map(|(name, value)| Some((name, value.as_str()?)))
        .filter(|(_, value)| value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(|(name, value)| (format!("--{name}"), json!(value.to_ascii_lowercase())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map of its own: the sizes of the real one follow the design of the templates.
    fn map() -> Value {
        let kind = |motion: &str, upright: Value, wide: Value| json!({"use_when": "x", "motion": motion, "sizes": {"upright": upright, "wide": wide}});
        json!({
            "formats": {
                "upright": {"width": 1080, "height": 1920, "safe": {"left": 90, "top": 150, "right": 90, "bottom": 484}},
                "wide": {"width": 1920, "height": 1080, "safe": {"left": 140, "top": 90, "right": 140, "bottom": 110}},
            },
            "kinds": {
                "hook": kind("rise", json!({"line": [112, 72]}), json!({"line": [104, 64]})),
                "idea": kind("rise", json!({"headline": [96, 60], "support": [54, 40]}), json!({"headline": [92, 56], "support": [48, 36]})),
                "steps": kind("stagger", json!({}), json!({})),
                "source": kind("fade", json!({"title": [72, 40], "source": [40, 30]}), json!({"title": [68, 38], "source": [36, 28]})),
            },
        })
    }

    fn script(language: &str) -> Value {
        json!({"version": 1, "language": language, "scenes": [
            {"id": "s01", "kind": "hook", "unit_ids": [], "texts": {"line": "Vì sao </script> <!-- & \"rang\"?"}, "say": "SECRET WORDS", "status": null, "second": null},
            {"id": "s02", "kind": "idea", "unit_ids": ["u1"], "texts": {"headline": "A", "support": "B"}, "say": "x", "status": "inference", "second": 754.9},
            {"id": "s03", "kind": "idea", "unit_ids": ["u2"], "texts": {"headline": "C", "support": "D"}, "say": "x", "status": "uncertain", "second": 0.0},
            {"id": "s04", "kind": "source", "unit_ids": [], "texts": {"title": "T", "source": "S"}, "say": "", "status": null, "second": null},
        ]})
    }

    fn timeline() -> Value {
        json!({"fps": 30, "frames": 400, "scenes": [
            {"id": "s01", "start": 0, "frames": 90}, {"id": "s02", "start": 90, "frames": 120},
            {"id": "s03", "start": 210, "frames": 100}, {"id": "s04", "start": 310, "frames": 90},
        ]})
    }

    fn made(language: &str, format: &str, look: &str, colours: Value) -> Value {
        show(&map(), &script(language), &timeline(), format, look, &colours)
    }

    // Plan, section 3.4: the whole form, for one scene of each sort.
    #[test]
    fn a_show_holds_the_format_the_times_and_the_words_of_each_scene() {
        let show = made("vi", "upright", "forest", json!({}));
        let kinds = show["kinds"].clone();
        let mut rest = show.clone();
        rest.as_object_mut().unwrap().shift_remove("kinds");
        assert_eq!(rest, json!({
            "format": "upright", "width": 1080, "height": 1920, "fps": 30, "frames": 400, "look": "forest", "colours": {}, "language": "vi",
            "safe": {"left": 90, "top": 150, "right": 90, "bottom": 484},
            "scenes": [
                {"id": "s01", "kind": "hook", "start": 0, "frames": 90, "texts": {"line": "Vì sao </script> <!-- & \"rang\"?"}, "label": null, "source": null},
                {"id": "s02", "kind": "idea", "start": 90, "frames": 120, "texts": {"headline": "A", "support": "B"}, "label": "Suy luận", "source": "Nguồn 12:34"},
                {"id": "s03", "kind": "idea", "start": 210, "frames": 100, "texts": {"headline": "C", "support": "D"}, "label": "Chưa chắc chắn", "source": "Nguồn 0:00"},
                {"id": "s04", "kind": "source", "start": 310, "frames": 90, "texts": {"title": "T", "source": "S"}, "label": null, "source": null},
            ],
        }));
        assert_eq!(kinds, json!({
            "hook": {"motion": "rise", "sizes": {"line": [112, 72]}},
            "idea": {"motion": "rise", "sizes": {"headline": [96, 60], "support": [54, 40]}},
            "source": {"motion": "fade", "sizes": {"title": [72, 40], "source": [40, 30]}},
        }));
        assert!(!show.to_string().contains("SECRET WORDS"), "the words to say are not a part of the picture");
    }

    // AC-V08 (data): the label and the time are ready words in the language of the video; an hour shows only when there is one.
    #[test]
    fn the_label_and_the_time_are_words_in_the_language_of_the_video() {
        let show = made("en", "wide", "navy", json!({}));
        assert_eq!((show["width"].as_u64(), show["height"].as_u64()), (Some(1920), Some(1080)));
        assert_eq!(show["kinds"]["hook"]["sizes"]["line"], json!([104, 64]));
        let words = |scene: usize, key: &str| show["scenes"][scene][key].clone();
        assert_eq!((words(1, "label"), words(1, "source")), (json!("Inference"), json!("Source 12:34")));
        assert_eq!(words(2, "label"), "Uncertain");
        let mut late = script("en");
        late["scenes"][1]["second"] = json!(3725.0);
        let show = super::show(&map(), &late, &timeline(), "wide", "navy", &json!({}));
        assert_eq!(show["scenes"][1]["source"], "Source 1:02:05");
    }

    /// The author of the music stands on the end card, in the language of the video.
    #[test]
    fn the_credit_of_the_music_is_a_line_of_the_end_card() {
        for (language, words) in [("vi", "Nhạc: Kevin MacLeod (CC BY 4.0)"), ("en", "Music: Kevin MacLeod (CC BY 4.0)")] {
            let mut credited = script(language);
            crate::video::script::credit_music(&mut credited, "Kevin MacLeod (CC BY 4.0)");
            let show = super::show(&map(), &credited, &timeline(), "upright", "forest", &json!({}));
            assert_eq!(show["scenes"][3]["source"], words);
            assert!(show["scenes"][0]["source"].is_null() && show["scenes"][3]["texts"] == json!({"title": "T", "source": "S"}));
        }
    }

    // AC-V09: the changed colours of a look go by the names of its tokens. The rule is the one of the decks (`render_look`):
    // a name that the look has and a value #rrggbb. Anything else could carry words into the style of the page.
    #[test]
    fn only_colours_of_the_look_reach_the_stage() {
        let colours = json!({
            "accent": "#A1b2C3", "feature": "#000000", "nothing": "#111111", "surface": "red", "ink": "#12345", "muted": "#12345g",
            "line": "url(x)", "tint": 3, "--paper": "#222222", "data-1": "#0f0f0f",
        });
        let show = made("en", "wide", "forest", colours);
        assert_eq!(show["colours"], json!({"--accent": "#a1b2c3", "--feature": "#000000", "--data-1": "#0f0f0f"}));
        for none in [Value::Null, json!([]), json!("x")] {
            assert_eq!(made("en", "wide", "forest", none)["colours"], json!({}));
        }
        assert_eq!(made("en", "wide", "unknown", json!({"accent": "#000000"}))["colours"], json!({}));
    }
}
