//! Tests of the picture slide (task I1): what a deck shows for a slide that holds a picture, in every drawing of
//! the deck. Every picture is drawn by code or is one of the three drawings of the probe.

use serde_json::{json, Value};

use super::*;
use crate::pictures::{self, Meta, Style, PICTURES_KEY};
use crate::test_pictures::{slide_jpeg, Row};

const SPEC: &str = include_str!("../../../tests_app/fixtures/spec-pages.json");
const COVER: &str = include_str!("../testdata/pictures/forest-cover.svg");
const IDEA: &str = include_str!("../testdata/pictures/forest-idea.svg");
const LOOKS: [&str; 7] = ["forest", "maroon", "navy", "contrast", "editorial", "slate", "workshop"];

struct Deck {
    source: Value,
    knowledge: Value,
    lecture: Value,
    piece: std::path::PathBuf,
}

impl Drop for Deck {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.piece);
    }
}

fn jpeg(seed: u64) -> Vec<u8> {
    slide_jpeg(640, 360, seed, &[Row { figure: "42", struck_out: false }], b"")
}

fn meta() -> Meta {
    Meta { provider: "test".into(), model: "drawn".into(), instruction: "x".into(), made_at: "2026-12-10T00:00:00Z".into(), cost: None }
}

/// The variants deck of the fixture, in `language`, with the slides at `places` ("P.S") made picture slides that hold
/// the pictures of `styles` (one each, in turn). The piece's folder holds the pictures.
fn deck(language: &str, places: &[(usize, usize)], styles: &[Style]) -> Deck {
    let spec: Value = serde_json::from_str(SPEC).unwrap();
    let variants = &spec["variants"];
    let mut knowledge = variants["knowledge"].clone();
    knowledge["language"] = json!(language);
    let mut lecture = variants["decks"][0]["lecture"].clone();
    let piece = std::env::temp_dir().join(format!("distill-picture-deck-{}", crate::random_hex(8)));
    std::fs::create_dir_all(&piece).unwrap();
    for (index, (part, slide)) in places.iter().enumerate() {
        let style = styles[index % styles.len()];
        let id = match style {
            Style::Illustration => pictures::store(&piece, style, if index % 2 == 0 { COVER } else { IDEA }.as_bytes(), &meta()),
            Style::Realistic => pictures::store(&piece, style, &jpeg(index as u64), &meta()),
        }
        .unwrap();
        let target = &mut lecture["parts"][*part]["slides"][*slide];
        assert!(target["points"].as_array().unwrap().len() <= 4, "the slide has room for a picture");
        target["layout"] = json!("picture");
        target["picture"] = json!(id);
    }
    crate::models::normalize_lecture_plan(&mut lecture).expect("the fixture plan with pictures is a saved plan");
    let mut source = variants["source"].clone();
    pictures::attach(&mut source, &piece, &lecture);
    Deck { source, knowledge, lecture, piece }
}

fn page(deck: &Deck, look: &str, phone: bool, editable: bool) -> String {
    crate::renderer::lecture_page(&deck.source, &deck.knowledge, &deck.lecture, None, look, phone, editable).unwrap()
}

/// The text of the frame that holds the slide at `place` ("P.S").
fn frame<'a>(page: &'a str, place: &str) -> &'a str {
    let start = page.find(&format!(r#"data-slide="{place}""#)).unwrap_or_else(|| panic!("no slide {place}"));
    let end = page[start..].find("</article>").unwrap() + start;
    &page[start..end]
}

#[test]
fn a_picture_is_shown_only_through_an_img_with_its_data_and_carries_its_label() {
    let deck = deck("vi", &[(0, 0), (2, 0)], &[Style::Illustration, Style::Realistic]);
    let page = page(&deck, "forest", false, false);
    let first = frame(&page, "0.0");
    assert!(first.contains(r#"class="slide kind-picture layout-picture variant-"#), "{first:.600}");
    assert!(first.contains(r#"<figure class="picture-slide-frame"><img src="data:image/svg+xml;base64,"#));
    assert!(first.contains(r#"<figcaption class="picture-label">Minh họa do AI tạo</figcaption>"#));
    let second = frame(&page, "2.0");
    assert!(second.contains(r#"<img src="data:image/jpeg;base64,"#));
    assert!(second.contains("Minh họa do AI tạo"));
    // The picture is data of an img and nothing else: no markup of the drawing is in the page.
    for marker in ["beanClip", r#"id="glow""#, r#"id="bean""#, "<script>alert", "forest-cover"] {
        assert!(!page.contains(marker), "{marker}");
    }
    // The only pictures of the page are the two data pictures.
    let body = &page[page.find("<body").unwrap()..];
    let images: Vec<&str> = body.match_indices("<img").map(|(at, _)| &body[at..at + 40]).collect();
    assert_eq!(images.len(), 2, "{images:?}");
    assert!(images.iter().all(|image| image.starts_with("<img src=\"data:image/")));
    for slide in [first, second] {
        let content = &slide[slide.find(r#"<div class="picture-slide">"#).unwrap()..slide.find("</figure>").unwrap()];
        for tag in ["<object", "<embed", "<iframe", "<svg", "<use", "<script", "<style", "<link", "<a "] {
            assert!(!content.contains(tag), "{tag} in a picture slide");
        }
    }
    // The slide has its place in the deck, as every slide of the AI has.
    assert!(page.contains(r#"data-slide="0.0""#));
}

#[test]
fn the_label_follows_the_language_of_the_deck() {
    let english = deck("en", &[(0, 0)], &[Style::Illustration]);
    let page = page(&english, "forest", false, false);
    assert!(page.contains(r#"<figcaption class="picture-label">AI-made illustration</figcaption>"#));
    assert!(!page.contains("Minh họa do AI tạo"));
    let vietnamese = deck("vi", &[(0, 0)], &[Style::Realistic]);
    let page = self::page(&vietnamese, "forest", false, false);
    assert!(page.contains("Minh họa do AI tạo") && !page.contains("AI-made illustration"));
    assert_eq!((label(true), label(false)), ("Minh họa do AI tạo", "AI-made illustration"));
}

#[test]
fn every_drawing_of_the_deck_shows_the_picture_and_its_label() {
    let deck = deck("vi", &[(0, 0), (1, 0)], &[Style::Illustration, Style::Realistic]);
    for look in LOOKS {
        for (phone, editable) in [(false, false), (true, false), (false, true)] {
            let page = page(&deck, look, phone, editable);
            assert!(page.contains(&format!(r#"data-look="{look}""#)));
            assert_eq!(page.matches(r#"<figcaption class="picture-label">Minh họa do AI tạo</figcaption>"#).count(), 2, "{look} phone={phone} edit={editable}");
            assert_eq!(page.matches(r#"<figure class="picture-slide-frame"><img src="data:image/"#).count(), 2);
            assert!(page.contains(".picture-slide{"), "the style of the slide is in the page");
        }
    }
}

#[test]
fn the_points_of_a_picture_slide_are_edited_in_place_like_any_slide() {
    let deck = deck("vi", &[(0, 0)], &[Style::Illustration]);
    let page = page(&deck, "forest", false, true);
    let frame = frame(&page, "0.0");
    assert!(frame.contains(r#"data-field="parts.0.slides.0.title""#));
    assert!(frame.contains(r#"data-field="parts.0.slides.0.points.0""#));
    assert!(frame.contains(r#"data-field="parts.0.slides.0.points.2""#));
    assert!(!frame.contains(r#"data-field="parts.0.slides.0.points.3""#));
    // The picture and its label are not texts to type over.
    let image = &frame[frame.find("<figure").unwrap()..frame.find("</figure>").unwrap()];
    assert!(!image.contains("data-field"), "{image:.200}");
    // A deck that is not being edited has no field in the slide.
    assert!(!self::frame(&self::page(&deck, "forest", false, false), "0.0").contains("data-field"));
}

#[test]
fn a_slide_without_a_usable_picture_is_drawn_as_a_plain_points_slide() {
    let mut deck = deck("vi", &[(0, 0), (2, 0)], &[Style::Illustration]);
    let ids: Vec<String> = deck.source[PICTURES_KEY].as_object().unwrap().keys().cloned().collect();
    assert_eq!(ids.len(), 2);
    // The file is gone: nothing was attached.
    deck.source.as_object_mut().unwrap().shift_remove(PICTURES_KEY);
    let page = page(&deck, "forest", false, false);
    for place in ["0.0", "2.0"] {
        let slide = frame(&page, place);
        assert!(slide.contains("kind-points") && !slide.contains("kind-picture") && !slide.contains("layout-picture"), "{place}");
        assert!(!slide.contains("<img") && !slide.contains("picture-label"), "{place}");
        assert!(slide.contains("<li"), "the points are still there");
    }
    assert!(!page.contains(".picture-slide{"), "no picture slide, no style of one");
    assert!(!page.contains("Minh họa do AI tạo"));
}

#[test]
fn a_picture_that_does_not_look_like_what_the_app_stores_is_not_written_into_the_page() {
    let good = {
        let deck = deck("vi", &[(0, 0)], &[Style::Illustration]);
        deck.source[PICTURES_KEY].as_object().unwrap().values().next().unwrap()["uri"].as_str().unwrap().to_string()
    };
    let (_, body) = good.split_once("base64,").unwrap();
    for (style, uri) in [
        ("illustration", format!("data:image/jpeg;base64,{body}")),
        ("realistic", format!("data:image/svg+xml;base64,{body}")),
        ("illustration", format!("data:text/html;base64,{body}")),
        ("illustration", format!("data:image/svg+xml;base64,{body}\" onerror=\"window.__pwned=1")),
        ("illustration", format!("data:image/svg+xml;base64,{body}><script>window.__pwned=2</script>")),
        ("illustration", format!("data:image/svg+xml;utf8,<svg onload=window.__pwned=3>")),
        ("illustration", "javascript:window.__pwned=4".to_string()),
        ("illustration", "https://example.com/a.svg".to_string()),
        ("illustration", "data:image/svg+xml;base64,".to_string()),
        ("illustration", String::new()),
        ("vector", good.clone()),
        ("", good.clone()),
    ] {
        let mut deck = deck("vi", &[(0, 0)], &[Style::Illustration]);
        let id = deck.source[PICTURES_KEY].as_object().unwrap().keys().next().unwrap().clone();
        deck.source[PICTURES_KEY][&id] = json!({"style": style, "uri": uri});
        let page = page(&deck, "forest", false, false);
        let slide = frame(&page, "0.0");
        assert!(slide.contains("kind-points") && !slide.contains("<img"), "{style} {uri:.60}");
        assert!(!page.contains("__pwned"), "{uri:.60}");
    }
    // The map holds something that is not a map of pictures.
    for odd in [json!("x"), json!([1]), json!({"pic-1": "x"}), json!({"pic-1": {"uri": 5, "style": "illustration"}}), Value::Null] {
        let mut deck = deck("vi", &[(0, 0)], &[Style::Illustration]);
        deck.source[PICTURES_KEY] = odd.clone();
        let page = page(&deck, "forest", false, false);
        assert!(frame(&page, "0.0").contains("kind-points"), "{odd}");
    }
}

#[test]
fn the_ids_a_slide_names_decide_which_picture_it_shows() {
    // Two slides may name one picture (a duplicated slide does).
    let mut deck = deck("vi", &[(0, 0), (1, 0)], &[Style::Illustration]);
    let first = deck.lecture["parts"][0]["slides"][0]["picture"].clone();
    deck.lecture["parts"][1]["slides"][0]["picture"] = first.clone();
    let page = page(&deck, "forest", false, false);
    let uri_of = |place: &str| {
        let slide = frame(&page, place);
        let at = slide.find("<img src=\"").unwrap() + 10;
        slide[at..slide[at..].find('"').unwrap() + at].to_string()
    };
    assert_eq!(uri_of("0.0"), uri_of("1.0"));
    // A picture that no slide names is not drawn.
    let mut deck = self::deck("vi", &[(0, 0), (1, 0)], &[Style::Illustration]);
    deck.lecture["parts"][1]["slides"][0]["layout"] = json!("points");
    deck.lecture["parts"][1]["slides"][0].as_object_mut().unwrap().shift_remove("picture");
    let page = self::page(&deck, "forest", false, false);
    assert_eq!(page.matches("<img src=\"data:").count(), 1);
}

#[test]
fn a_hidden_slide_or_one_without_its_title_keeps_its_picture() {
    let mut deck = deck("vi", &[(0, 0), (1, 0)], &[Style::Illustration]);
    deck.lecture["parts"][0]["slides"][0]["hidden"] = json!(true);
    deck.lecture["parts"][1]["slides"][0]["title_hidden"] = json!(true);
    let shown = page(&deck, "forest", false, false);
    assert!(!shown.contains(r#"data-slide="0.0""#), "a hidden slide is not in the deck");
    assert!(frame(&shown, "1.0").contains("<img") && frame(&shown, "1.0").contains(" untitled"));
    let editor = page(&deck, "forest", false, true);
    assert!(editor.contains(r#"data-slide="0.0" data-hidden="true""#), "the editor lists the hidden slide");
    assert!(frame(&editor, "0.0").contains("<img"));
    assert!(frame(&editor, "1.0").contains(r#"class="title-hidden""#));
}

#[test]
fn a_deck_with_a_picture_slide_is_the_only_one_that_carries_its_style() {
    let with = deck("vi", &[(0, 0)], &[Style::Illustration]);
    assert!(page(&with, "forest", false, false).contains(".picture-slide{"));
    let mut without = deck("vi", &[(0, 0)], &[Style::Illustration]);
    without.lecture["parts"][0]["slides"][0]["layout"] = json!("points");
    without.lecture["parts"][0]["slides"][0].as_object_mut().unwrap().shift_remove("picture");
    without.source.as_object_mut().unwrap().shift_remove(PICTURES_KEY);
    let page = page(&without, "forest", false, false);
    assert!(!page.contains("picture-slide") && !page.contains("picture-label") && !page.contains("layout-picture"));
}

#[test]
fn the_markup_uses_look_tokens_only() {
    // The style of the slide has no colour of its own: every colour is a token of the look, so all seven looks, in
    // light and dark, show the slide in their own colours.
    let css = include_str!("../../assets/reader/picture-slide.css");
    for forbidden in ["#", "rgb(", "rgba(", "hsl(", "oklch(", "url(", "@import", "expression", "!important"] {
        assert!(!css.contains(forbidden), "picture-slide.css has {forbidden:?}");
    }
    assert!(css.contains("var(--line)") && css.contains("var(--surface)"));
}

#[test]
fn the_uri_of_a_picture_is_checked_again_before_it_is_written() {
    let source = json!({PICTURES_KEY: {
        "pic-1": {"style": "illustration", "uri": "data:image/svg+xml;base64,AAAA+/=="},
        "pic-2": {"style": "realistic", "uri": "data:image/jpeg;base64,AAAA"},
        "pic-3": {"style": "realistic", "uri": "data:image/svg+xml;base64,AAAA"},
        "pic-4": {"style": "illustration", "uri": "data:image/svg+xml;base64,AA AA"},
        "pic-5": {"style": "illustration", "uri": "data:image/svg+xml;base64,AA\"AA"},
    }});
    assert_eq!(uri(&source, "pic-1"), Some("data:image/svg+xml;base64,AAAA+/=="));
    assert_eq!(uri(&source, "pic-2"), Some("data:image/jpeg;base64,AAAA"));
    for id in ["pic-3", "pic-4", "pic-5", "pic-6", ""] {
        assert_eq!(uri(&source, id), None, "{id:?}");
    }
    assert_eq!(uri(&json!({}), "pic-1"), None);
}
