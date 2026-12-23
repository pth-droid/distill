//! The page that the headless browser opens, and the kit it is made from.

use serde_json::Value;

/// A file that the page asks for by its name.
#[derive(Clone, Debug)]
pub(crate) struct KitFile {
    pub name: &'static str,
    pub media_type: &'static str,
    pub bytes: &'static [u8],
}

/// What the page is made of: the template of each kind of scene, and the files of the stage. Every style sheet and script
/// among the files is on the page, in this order; one script defines `VideoStage` (plan, section 3.4).
#[derive(Clone, Debug, Default)]
pub(crate) struct Kit {
    pub templates: Vec<(&'static str, &'static str)>,
    pub files: Vec<KitFile>,
}

const PAGE: &str = include_str!("../../../assets/video/draw.html");
const DRAW: KitFile =
    KitFile { name: "draw.js", media_type: "text/javascript; charset=utf-8", bytes: include_bytes!("../../../assets/video/draw.js") };

impl Kit {
    pub(super) fn file(&self, name: &str) -> Option<&KitFile> {
        self.files.iter().chain([&DRAW]).find(|file| file.name == name)
    }

    /// `base` is the address of the drawing, which holds its key. `order` is what the page is told beside the show.
    pub(super) fn page(&self, base: &str, show: &Value, order: &Value) -> String {
        let named = |media: &str, line: &dyn Fn(&str) -> String| -> String {
            let files = self.files.iter().chain([&DRAW]).filter(|file| file.media_type.starts_with(media));
            files.map(|file| line(file.name)).collect::<Vec<_>>().join("\n")
        };
        let templates: Vec<String> =
            self.templates.iter().map(|(kind, text)| format!("<template data-kind=\"{kind}\">{text}</template>")).collect();
        let parts = [
            ("{{STYLES}}", named("text/css", &|name| format!("<link rel=\"stylesheet\" href=\"{base}/kit/{name}\">"))),
            ("{{TEMPLATES}}", templates.join("\n")),
            ("{{ORDER}}", data(order)),
            ("{{SHOW}}", data(show)),
            ("{{SCRIPTS}}", named("text/javascript", &|name| format!("<script src=\"{base}/kit/{name}\"></script>"))),
        ];
        // Each mark is looked for behind the text that was put in before it, so a text that holds a mark stays a text.
        let (mut page, mut rest) = (String::new(), PAGE);
        for (mark, text) in parts {
            let (before, after) = rest.split_once(mark).expect("the page has every mark");
            page.push_str(before);
            page.push_str(&text);
            rest = after;
        }
        page + rest
    }
}

/// JSON that no text in it can end: without `<` there is no `</script>` and no `<!--`.
fn data(value: &Value) -> String {
    value.to_string().replace('<', "\\u003c")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn kit() -> Kit {
        Kit {
            templates: vec![("hook", "<b data-slot=\"line\"></b>")],
            files: vec![
                KitFile { name: "stage.js", media_type: "text/javascript; charset=utf-8", bytes: b"x" },
                KitFile { name: "stage.css", media_type: "text/css; charset=utf-8", bytes: b"y" },
                KitFile { name: "font.woff2", media_type: "font/woff2", bytes: b"z" },
            ],
        }
    }

    // A text of a source can hold anything: it stays inside its block of data and comes out as it was.
    #[test]
    fn no_text_can_leave_the_data_of_the_page() {
        let bad = "</script><script>alert(1)</script> <!-- <script> {{SCRIPTS}} {{SHOW}} \u{2028} \"'\\ Tiếng Việt";
        let show = json!({"scenes": [{"texts": {"line": bad}}]});
        let page = kit().page("/video-draw/ab", &show, &json!({"bitrate": 5}));
        assert_eq!(page.matches("<script").count(), 4, "{page}");
        assert_eq!(page.matches("</script>").count(), 4);
        assert!(!page.contains("<!--"));
        let block = page.split_once("id=\"show\">").unwrap().1.split_once("</script>").unwrap().0;
        assert_eq!(serde_json::from_str::<Value>(block).unwrap(), show);
        let block = page.split_once("id=\"order\">").unwrap().1.split_once("</script>").unwrap().0;
        assert_eq!(serde_json::from_str::<Value>(block).unwrap(), json!({"bitrate": 5}));
    }

    #[test]
    fn the_page_names_the_files_of_the_kit_and_runs_the_drawing_last() {
        let page = kit().page("/video-draw/ab", &json!({}), &json!({}));
        assert!(page.contains("<template data-kind=\"hook\"><b data-slot=\"line\"></b></template>"));
        assert!(page.contains("<link rel=\"stylesheet\" href=\"/video-draw/ab/kit/stage.css\">"));
        let at = |text: &str| page.find(text).unwrap_or_else(|| panic!("{text} is not in {page}"));
        assert!(at("/video-draw/ab/kit/stage.js\"></script>") < at("/video-draw/ab/kit/draw.js\"></script>"));
        assert!(!page.contains("font.woff2") && !page.contains("{{"));
        assert_eq!(kit().file("font.woff2").unwrap().bytes, b"z");
        assert!(kit().file("draw.js").is_some() && kit().file("../stage.js").is_none());
    }
}
