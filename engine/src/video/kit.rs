//! The kit as the engine carries it: the templates, the stage and their styles, compiled in.
//!
//! `build.rs` makes the list of templates from the map and the folder `assets/video/templates`, and stops the build
//! when they do not match (AC-V21). The drawing page holds one `<template data-kind="KIND">` for each entry of
//! `templates()` and gets the rest by name from `files()`.

/// One file of the stage, by the name that the page asks for. `stage.css` names the font by its file name, so all
/// of them are served from one folder.
#[derive(Clone, Copy, Debug)]
pub struct KitFile {
    pub name: &'static str,
    pub media_type: &'static str,
    pub bytes: &'static [u8],
}

/// In the order in which the page names them: the tokens of the looks before the styles that use them.
static FILES: [KitFile; 4] = [
    KitFile {
        name: "looks.css",
        media_type: "text/css; charset=utf-8",
        bytes: include_bytes!("../../assets/reader/slide-looks.css"),
    },
    KitFile {
        name: "stage.js",
        media_type: "text/javascript; charset=utf-8",
        bytes: include_bytes!("../../assets/video/stage.js"),
    },
    KitFile {
        name: "stage.css",
        media_type: "text/css; charset=utf-8",
        bytes: include_bytes!("../../assets/video/stage.css"),
    },
    KitFile {
        name: "bricolage-grotesque.woff2",
        media_type: "font/woff2",
        bytes: include_bytes!("../../../ui/fonts/bricolage-grotesque.woff2"),
    },
];

/// Each kind of the map with the text of its template, in the order of the map.
pub fn templates() -> &'static [(&'static str, &'static str)] {
    include!(concat!(env!("OUT_DIR"), "/video_templates.rs"))
}

/// The files of the stage: `looks.css`, `stage.css`, `stage.js` and the font of the maroon look.
pub fn files() -> &'static [KitFile] {
    &FILES
}

#[cfg(test)]
#[path = "kit_check.rs"]
mod kit_check;

#[cfg(test)]
mod tests {
    use super::kit_check::pair;
    use super::{files, templates, KitFile};
    use crate::video::map;
    use serde_json::json;

    fn file(name: &str) -> Option<&'static KitFile> {
        files().iter().find(|file| file.name == name)
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_kind_and_its_file_are_paired_in_the_order_of_the_map() {
        let map = json!({"kinds": {"hook": {"template": "hook.html"}, "end": {"template": "end.html"}}});
        let pairs = pair(&map, &names(&["end.html", "hook.html"])).unwrap();
        assert_eq!(pairs, [("hook".into(), "hook.html".into()), ("end".to_string(), "end.html".to_string())]);
    }

    #[test]
    fn a_kind_without_a_file_and_a_file_without_a_kind_are_both_named() {
        let map = json!({"kinds": {"hook": {"template": "hook.html"}, "idea": {"template": "idea.html"}}});
        let fault = pair(&map, &names(&["hook.html", "stray.html"])).unwrap_err();
        assert!(fault.contains("idea") && fault.contains("stray.html") && !fault.contains("hook"), "{fault}");
    }

    #[test]
    fn a_kind_that_names_no_file_or_the_file_of_another_kind_is_a_fault() {
        let map = json!({"kinds": {"hook": {"template": "hook.html"}, "idea": {"template": "hook.html"}, "end": {}}});
        let fault = pair(&map, &names(&["hook.html"])).unwrap_err();
        assert!(fault.contains("idea") && fault.contains("end"), "{fault}");
    }

    #[test]
    fn the_engine_carries_one_template_for_each_kind_with_the_slots_of_the_map() {
        let map = map::catalogue();
        assert_eq!(templates().iter().map(|(kind, _)| *kind).collect::<Vec<_>>(), map::kinds(map).keys().collect::<Vec<_>>());
        for (kind, text) in templates() {
            for slot in map["kinds"][kind]["slots"].as_object().unwrap().keys() {
                assert_eq!(text.matches(&format!("data-slot=\"{slot}\"")).count(), 1, "{kind} {slot}");
            }
        }
    }

    #[test]
    fn the_files_of_the_stage_are_found_by_name() {
        let css = std::str::from_utf8(file("stage.css").unwrap().bytes).unwrap();
        assert!(css.contains("url(\"bricolage-grotesque.woff2\")"));
        assert_eq!(&file("bricolage-grotesque.woff2").unwrap().bytes[..4], b"wOF2");
        assert!(std::str::from_utf8(file("looks.css").unwrap().bytes).unwrap().contains("[data-look=forest]"));
        assert!(std::str::from_utf8(file("stage.js").unwrap().bytes).unwrap().contains("VideoStage"));
        assert!(file("templates/hook.html").is_none());
    }
}
