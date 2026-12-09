//! Writes the standalone pages and decks that the figures, layouts and reader-grammars
//! browser specs open (task R3b, decision R-D2 of `docs/changes/remove-python.md`).
//!
//! The retired Python fixtures wrote them into `.feasibility/`; the engine now renders
//! the same files with the Rust renderer from `tests_app/fixtures/spec-pages.json`.
//! Like `test_seed`, this module exists only in builds with the `test-fixtures` feature,
//! and it acts only when `DISTILL_TEST_FIXTURES=1`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::test_seed::part;

/// The engine option: `--write-test-pages <json> <output folder>`.
pub const OPTION: &str = "--write-test-pages";

/// The JSON path and the output folder after the option, if the option is there.
pub fn option_values(mut args: impl Iterator<Item = String>) -> Option<(PathBuf, PathBuf)> {
    args.find(|arg| arg == OPTION)?;
    Some((PathBuf::from(args.next()?), PathBuf::from(args.next()?)))
}

/// Writes the pages and ends the engine. It is a one-shot step before the engine serves:
/// the browser-test server runs it first, then starts the engine as usual.
pub fn run_if_requested() {
    let Some((json, out)) = option_values(std::env::args().skip(1)) else {
        return;
    };
    // A stray flag must never make a normal engine write files.
    if !crate::test_hooks::enabled() {
        eprintln!("{OPTION} ignored: {} is not 1", crate::test_hooks::SWITCH);
        return;
    }
    match write_from_file(&json, &out) {
        Ok(count) => {
            eprintln!("test pages: {count} files written in {}", out.display());
            std::process::exit(0);
        }
        Err(message) => {
            eprintln!("test pages: {message}");
            std::process::exit(2);
        }
    }
}

pub fn write_from_file(json: &Path, out: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(json).map_err(|error| format!("cannot read {}: {error}", json.display()))?;
    let spec: Value =
        serde_json::from_str(&text).map_err(|error| format!("{} is not valid JSON: {error}", json.display()))?;
    write_pages(&spec, out)
}

/// Returns how many files it wrote.
pub fn write_pages(spec: &Value, out: &Path) -> Result<usize, String> {
    let figures = write_figures(part(spec, "figures")?, out).map_err(|error| format!("figures: {error}"))?;
    let decks = write_variants(part(spec, "variants")?, out).map_err(|error| format!("variants: {error}"))?;
    let grammars = write_grammars(part(spec, "grammars")?, out)?;
    let overflow = write_overflow(part(spec, "overflow")?, part(spec, "variants")?, out)
        .map_err(|error| format!("overflow: {error}"))?;
    Ok(figures + decks + grammars + overflow)
}

/// The renderer writes a deck but does not create its folder.
fn folder(out: &Path, name: &str) -> Result<PathBuf, String> {
    let folder = out.join(name);
    std::fs::create_dir_all(&folder).map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    Ok(folder)
}

/// `figure-fixtures/{roast,extraction}.html` and `-deck.html`: one page and one deck for each plan.
fn write_figures(figures: &Value, out: &Path) -> Result<usize, String> {
    let source = part(figures, "source")?;
    let knowledge = part(figures, "knowledge")?;
    let presentation = part(figures, "presentation")?;
    let lecture = part(figures, "lecture")?;
    let folder = folder(out, "figure-fixtures")?;
    let mut written = 0;
    for name in ["roast", "extraction"] {
        let plan = part(part(figures, "plans")?, name).map_err(|error| format!("{name}: {error}"))?;
        crate::renderer::render_page(source, knowledge, presentation, &folder.join(format!("{name}.html")), Some(plan))
            .map_err(|error| format!("{name}: {error}"))?;
        let deck = folder.join(format!("{name}-deck.html"));
        crate::renderer::render_lecture(source, knowledge, lecture, &deck, Some(plan), "forest")
            .map_err(|error| format!("{name} deck: {error}"))?;
        written += 2;
    }
    Ok(written)
}

/// `variant-fixtures/gallery-<first>-<look>.html`: each deck in every look. The decks'
/// titles start the layout rotation at each of the four compositions.
fn write_variants(variants: &Value, out: &Path) -> Result<usize, String> {
    let source = part(variants, "source")?;
    let knowledge = part(variants, "knowledge")?;
    let themes = part(variants, "themes")?.as_array().ok_or("themes is not a list")?;
    let decks = part(variants, "decks")?.as_array().ok_or("decks is not a list")?;
    let folder = folder(out, "variant-fixtures")?;
    let mut written = 0;
    for deck in decks {
        let first = part(deck, "first")?;
        let lecture = part(deck, "lecture")?;
        for theme in themes.iter().filter_map(Value::as_str) {
            let target = folder.join(format!("gallery-{first}-{theme}.html"));
            crate::renderer::render_lecture(source, knowledge, lecture, &target, None, theme)
                .map_err(|error| format!("gallery-{first}-{theme}: {error}"))?;
            written += 1;
        }
    }
    Ok(written)
}

/// `overflow-fixtures/<name>.html` and `<name>-phone.html`: decks with the real length of text that live
/// runs wrote (change slide-overflow), as a deck and as a phone copy, which draws the canvas at every width.
/// Each deck changes some fields of the variants' knowledge model and shares the overflow parts.
fn write_overflow(overflow: &Value, variants: &Value, out: &Path) -> Result<usize, String> {
    let source = part(variants, "source")?;
    let parts = part(overflow, "parts")?;
    let decks = part(overflow, "decks")?.as_array().ok_or("decks is not a list")?;
    let folder = folder(out, "overflow-fixtures")?;
    let mut written = 0;
    for deck in decks {
        let name = part(deck, "name")?.as_str().ok_or("a deck has no name")?;
        let mut knowledge = part(variants, "knowledge")?.clone();
        let changes = part(deck, "knowledge")?.as_object().ok_or_else(|| format!("{name}: knowledge is not an object"))?;
        for (key, value) in changes {
            knowledge[key] = value.clone();
        }
        let mut lecture = part(deck, "lecture")?.clone();
        lecture["parts"] = parts.clone();
        let mut pages = vec![(format!("{name}.html"), false), (format!("{name}-phone.html"), true)];
        // The deck title or seed picks each slide's layout; more seeds draw the same slides in more layouts.
        let seeds = deck.get("rotations").and_then(Value::as_array).cloned().unwrap_or_default();
        for seed in &seeds {
            let seed = seed.as_str().ok_or_else(|| format!("{name}: a rotation is not text"))?;
            pages.push((format!("{name}-{seed}.html"), false));
        }
        for (file, phone) in pages {
            let mut drawn = lecture.clone();
            if let Some(seed) = file.strip_prefix(&format!("{name}-")).and_then(|rest| rest.strip_suffix(".html")) {
                if seed != "phone" {
                    drawn["layout_seed"] = Value::from(seed);
                }
            }
            let page = crate::renderer::lecture_page(source, &knowledge, &drawn, None, "forest", phone, false)
                .map_err(|error| format!("{file}: {error}"))?;
            crate::renderer::write_page(&folder.join(&file), &page).map_err(|error| format!("{file}: {error}"))?;
            written += 1;
        }
    }
    Ok(written)
}

/// `grammar-fixtures/<grammar>.html`: one authored page for each visual grammar.
fn write_grammars(grammars: &Value, out: &Path) -> Result<usize, String> {
    let pages = grammars.as_array().ok_or("grammars is not a list")?;
    let folder = folder(out, "grammar-fixtures")?;
    for page in pages {
        let name = part(page, "name")?.as_str().ok_or("a grammar has no name")?;
        let rendered = || -> Result<PathBuf, String> {
            let target = folder.join(format!("{name}.html"));
            let (source, knowledge) = (part(page, "source")?, part(page, "knowledge")?);
            crate::renderer::render_page(source, knowledge, part(page, "presentation")?, &target, None)
        };
        rendered().map_err(|error| format!("grammar {name}: {error}"))?;
    }
    Ok(pages.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests_app/fixtures/spec-pages.json");
    const LOOKS: [&str; 7] = ["forest", "maroon", "navy", "contrast", "editorial", "slate", "workshop"];
    const GRAMMARS: [&str; 7] = [
        "concept_map",
        "causal_graph",
        "process",
        "argument_map",
        "hierarchy",
        "comparison",
        "timeline",
    ];

    /// A temporary output folder that the test removes itself.
    struct Output(PathBuf);

    impl Output {
        fn new() -> Self {
            Output(std::env::temp_dir().join(format!("distill-pages-{}", crate::random_hex(6))))
        }

        fn read(&self, relative: &str) -> String {
            std::fs::read_to_string(self.0.join(relative)).unwrap_or_else(|error| panic!("{relative}: {error}"))
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn description() -> Value {
        serde_json::from_str(&std::fs::read_to_string(FIXTURE).unwrap()).unwrap()
    }

    #[test]
    fn finds_the_two_option_values() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>().into_iter();
        assert_eq!(
            option_values(args(&["--port", "1", OPTION, "pages.json", "out"])),
            Some((PathBuf::from("pages.json"), PathBuf::from("out")))
        );
        assert_eq!(option_values(args(&["--port", "1"])), None);
        assert_eq!(option_values(args(&[OPTION, "pages.json"])), None);
    }

    #[test]
    fn writes_the_figure_pages_and_decks() {
        let out = Output::new();
        write_from_file(Path::new(FIXTURE), &out.0).unwrap();
        for name in ["roast", "extraction"] {
            let page = out.read(&format!("figure-fixtures/{name}.html"));
            assert!(page.contains("id=\"process-figures\""), "{name} page has no figures");
            let deck = out.read(&format!("figure-fixtures/{name}-deck.html"));
            assert!(deck.contains("slide-frame"), "{name} deck has no slides");
        }
    }

    #[test]
    fn writes_every_look_of_each_rotation_deck() {
        let out = Output::new();
        write_pages(&description(), &out.0).unwrap();
        for look in LOOKS {
            for first in 0..4 {
                let deck = out.read(&format!("variant-fixtures/gallery-{first}-{look}.html"));
                assert!(deck.contains(&format!("data-look=\"{look}\"")), "gallery-{first}-{look}");
                assert!(deck.contains("slide-frame"));
            }
        }
    }

    #[test]
    fn writes_one_page_for_each_grammar() {
        let out = Output::new();
        write_pages(&description(), &out.0).unwrap();
        for grammar in GRAMMARS {
            let page = out.read(&format!("grammar-fixtures/{grammar}.html"));
            // The reader script draws the view from the embedded data, so the page names the grammar there.
            assert!(page.contains(&format!("\"id\": \"test-view\", \"type\": \"{grammar}\"")), "{grammar}");
        }
    }

    #[test]
    fn counts_the_files_it_wrote() {
        let out = Output::new();
        // 2 figure pages + 2 figure decks + 4 decks in 7 looks + 7 grammar pages + 4 overflow decks (runs 3, 5, 6 and
        // the deck that is cut as a last resort), their phone copies and 3 more drawings of one of them.
        assert_eq!(write_pages(&description(), &out.0).unwrap(), 4 + 28 + 7 + 8 + 3);
    }

    #[test]
    fn writes_the_real_length_decks_and_their_phone_copies() {
        let out = Output::new();
        let spec = description();
        write_pages(&spec, &out.0).unwrap();
        for run in ["run3", "run5", "run6"] {
            let deck = out.read(&format!("overflow-fixtures/recap-{run}.html"));
            let phone = out.read(&format!("overflow-fixtures/recap-{run}-phone.html"));
            assert!(deck.contains("kind-recap") && !deck.contains("data-mode=\"phone\""), "recap-{run}");
            assert!(phone.contains("data-mode=\"phone\""), "recap-{run}-phone");
            // The deck carries the conclusion of the real piece, not the variants' one-line conclusion.
            let conclusion = spec["overflow"]["decks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|deck| deck["name"] == format!("recap-{run}"))
                .unwrap()["knowledge"]["main_conclusion"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(conclusion.chars().count() > 400, "{run}: {}", conclusion.chars().count());
            assert!(deck.contains(&crate::renderer::escape(&conclusion)), "{run}");
        }
        // Another seed draws the same slides in other layouts.
        let first = out.read("overflow-fixtures/recap-run6.html");
        for seed in ["r0", "r10", "r14"] {
            let other = out.read(&format!("overflow-fixtures/recap-run6-{seed}.html"));
            assert!(other.contains("kind-recap") && other != first, "{seed}");
        }
    }

    /// AC-S2: the summaries of the real runs are over the size budget and become two slides; the short summaries
    /// of every deck that was there before stay one slide.
    #[test]
    fn real_summaries_split_and_the_short_ones_of_the_other_decks_do_not() {
        let out = Output::new();
        write_pages(&description(), &out.0).unwrap();
        let recaps = |file: &str| out.read(file).matches("kind-recap").count();
        for run in ["run3", "run5", "run6", "cut"] {
            assert_eq!(recaps(&format!("overflow-fixtures/recap-{run}.html")), 2, "{run}");
            assert_eq!(recaps(&format!("overflow-fixtures/recap-{run}-phone.html")), 2, "{run} phone");
        }
        for look in LOOKS {
            for first in 0..4 {
                assert_eq!(recaps(&format!("variant-fixtures/gallery-{first}-{look}.html")), 1, "gallery-{first}-{look}");
            }
        }
        for name in ["roast", "extraction"] {
            assert_eq!(recaps(&format!("figure-fixtures/{name}-deck.html")), 1, "{name}");
        }
    }

    #[test]
    fn names_the_part_that_cannot_be_rendered() {
        let out = Output::new();
        let mut broken = description();
        broken["grammars"][2]["source"] = json!({});
        let error = write_pages(&broken, &out.0).unwrap_err();
        assert!(error.starts_with("grammar process: "), "{error}");
    }

    #[test]
    fn reports_a_missing_part_a_missing_file_and_text_that_is_not_json() {
        let out = Output::new();
        let error = write_pages(&json!({"figures": {}}), &out.0).unwrap_err();
        assert!(error.contains("figures"), "{error}");
        let missing = write_from_file(&out.0.join("nothing.json"), &out.0);
        assert!(missing.unwrap_err().contains("nothing.json"));
        std::fs::create_dir_all(&out.0).unwrap();
        let broken = out.0.join("broken.json");
        std::fs::write(&broken, "{ not json").unwrap();
        assert!(write_from_file(&broken, &out.0).unwrap_err().contains("broken.json"));
    }
}
