//! Tests of the picture checks (task I1). Every picture is drawn by code or is one of the three drawings that
//! the model made for the probe of 2026-12-10 (our own output, kept in `testdata/pictures`).

use super::*;
use crate::test_pictures::{encode, slide_jpeg, Gray, Row};

const FOREST_COVER: &str = include_str!("../testdata/pictures/forest-cover.svg");
const FOREST_IDEA: &str = include_str!("../testdata/pictures/forest-idea.svg");
const NAVY_CHAPTER: &str = include_str!("../testdata/pictures/navy-chapter.svg");

/// A good drawing around `inner`.
fn wrap(inner: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">{inner}</svg>"#)
}

fn gradient() -> &'static str {
    r##"<defs><linearGradient id="a"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#000"/></linearGradient></defs>"##
}

/// A drawing that carries one attribute on an element that has it. A value with a double quote is written
/// with single quotes.
fn carrier(attribute: &str, value: &str) -> String {
    let quote = if value.contains('"') { '\'' } else { '"' };
    let at = format!("{attribute}={quote}{value}{quote}");
    wrap(&match attribute {
        "d" => format!("<path {at}/>"),
        "points" => format!("<polyline {at}/>"),
        "stop-color" => format!(r#"<linearGradient id="g"><stop {at}/></linearGradient>"#),
        "gradientUnits" => format!(r#"<linearGradient id="g" {at}/>"#),
        _ => format!("<rect {at}/>"),
    })
}

fn refused(document: &str) -> Fault {
    check_svg(document.as_bytes()).expect_err(&format!("this drawing must be refused: {document:.200}"))
}

fn accepted(document: &str) -> SvgFacts {
    check_svg(document.as_bytes()).unwrap_or_else(|fault| panic!("refused with {}: {document:.300}", fault.code()))
}

// ---------------------------------------------------------------------------------------------------------
// Drawings that are accepted
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_three_drawings_of_the_probe_pass() {
    let cover = accepted(FOREST_COVER);
    assert_eq!(cover.references, 3, "the glow, the bean and the clip");
    assert!(cover.elements > 40);
    let idea = accepted(FOREST_IDEA);
    assert_eq!(idea.references, 0);
    let chapter = accepted(NAVY_CHAPTER);
    assert_eq!(chapter.references, 0);
    assert!(chapter.elements > 90, "the chapter drawing has {} elements", chapter.elements);
}

#[test]
fn a_plain_drawing_passes_in_the_forms_a_model_writes_it() {
    for (name, document) in [
        ("empty", wrap("")),
        ("self closing root", r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"/>"#.to_string()),
        ("rect", wrap(r##"<rect x="10" y="10" width="100" height="50" rx="8" fill="#1f3d2e"/>"##)),
        ("single quotes", wrap("<rect x='10' y='10' width='100' height='50' fill='red'/>")),
        ("white space inside the tag", wrap("<rect\n  x=\"1\"\n  y = \"2\"\n  width=\"3\" height=\"4\"\n/>")),
        ("CRLF", wrap("\r\n<g>\r\n<rect width=\"4\" height=\"4\"/>\r\n</g>\r\n")),
        ("units", wrap(r#"<rect x="10px" y="5%" width="1e2" height="+.5"/>"#)),
        ("colours", wrap(r##"<g fill="rgb(1, 2, 3)" stroke="hsla(120, 50%, 50%, 0.5)"><rect fill="#abc"/><rect fill="#ABCD"/><rect fill="#aabbcc"/><rect fill="#aabbccdd"/><rect fill="none"/><rect fill="currentColor"/><rect fill="darkslategray"/></g>"##)),
        ("shapes", wrap(r#"<circle cx="1" cy="2" r="3"/><ellipse cx="1" cy="2" rx="3" ry="4"/><line x1="0" y1="0" x2="5" y2="5" stroke="red" stroke-width="2" stroke-linecap="round"/><polyline points="0,0 10,10 20,0" fill="none" stroke="red" stroke-linejoin="bevel"/><polygon points="0 0 10 0 5 9" fill-rule="evenodd"/><path d="M0 0 L10 10 Q20 20 30 0 T40 0 C1 2 3 4 5 6 S7 8 9 10 A5 5 0 0 1 20 20 H30 V40 Z m1.5-2e1 l-.5.5z" opacity="0.5" fill-opacity="50%" stroke-opacity="1"/>"#)),
        ("dashes", wrap(r#"<path d="M0 0 L9 9" stroke="red" stroke-dasharray="4 14" stroke-dashoffset="2" stroke-miterlimit="4"/><path d="M0 0 L9 9" stroke-dasharray="none"/>"#)),
        ("transforms", wrap(r#"<g transform="translate(10 20) rotate(25 640 370) scale(2) skewX(5) skewY(-5) matrix(1 0 0 1 4 5)"/>"#)),
        ("gradient reference", wrap(&format!(r##"{}<rect width="9" height="9" fill="url(#a)" stroke="url(#a)"/>"##, gradient()))),
        ("a reference before its definition", wrap(&format!(r##"<rect width="9" height="9" fill="url(#a)"/>{}"##, gradient()))),
        ("radial gradient", wrap(r##"<defs><radialGradient id="r" cx="50%" cy="50%" r="50%" fx="40%" fy="40%" fr="1" gradientUnits="objectBoundingBox" spreadMethod="reflect" gradientTransform="rotate(10)"><stop offset="0%" stop-color="red" stop-opacity="0.5"/></radialGradient></defs><circle r="5" fill="url(#r)"/>"##)),
        ("clip path", wrap(r##"<defs><clipPath id="c" clipPathUnits="userSpaceOnUse"><circle r="5"/><rect width="2" height="2" clip-rule="evenodd"/></clipPath></defs><g clip-path="url(#c)"><rect width="9" height="9"/></g>"##)),
        ("mask", wrap(r##"<defs><mask id="m" maskUnits="userSpaceOnUse" maskContentUnits="userSpaceOnUse" x="0" y="0" width="100" height="100"><rect width="100" height="100" fill="#fff"/></mask></defs><rect width="9" height="9" mask="url(#m)"/>"##)),
        ("none references", wrap(r#"<rect clip-path="none" mask="none"/>"#)),
        ("comments", format!("<!-- made by a model -->\n{}\n<!-- end -->", wrap("<!-- sea waves -->\n<rect/><!-- a: b, c. -->"))),
        ("a comment that names a forbidden word", wrap("<!-- no script, no text, no onload -->")),
        ("both namespaces, version and a size", r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" version="1.1" viewBox="0 0 1280 720" width="1280" height="720"/>"#.to_string()),
        ("view box with commas", r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0,0,1280,720"/>"#.to_string()),
        ("view box with decimals", r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0.0  0 1280.0 720"/>"#.to_string()),
        ("ids", wrap(r#"<g id="a"/><g id="a-1_b"/><g id="Z"/>"#)),
        ("white space around", format!("  \n\t{}\n\n ", wrap(""))),
        ("an id on the root", r#"<svg id="root" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" fill="none"/>"#.to_string()),
    ] {
        let facts = check_svg(document.as_bytes()).unwrap_or_else(|fault| panic!("{name}: refused with {}", fault.code()));
        assert!(facts.elements >= 1, "{name}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// Drawings that are refused: one table, one expected code for each
// ---------------------------------------------------------------------------------------------------------

#[test]
fn every_element_outside_the_list_is_refused() {
    for element in [
        r#"<text x="1" y="1">hi</text>"#, "<text/>", "<tspan>x</tspan>", "<textPath/>",
        "<script>alert(1)</script>", "<script/>", r#"<script href="x.js"/>"#, "<Script>alert(1)</Script>",
        "<style>rect{fill:red}</style>", "<style/>",
        "<foreignObject><div>x</div></foreignObject>", "<foreignobject/>",
        r#"<image href="data:image/png;base64,AAAA"/>"#, r#"<image xlink:href="http://x/a.png"/>"#,
        r##"<use href="#a"/>"##, r##"<use xlink:href="#a"/>"##, r#"<use href="http://x/a.svg#b"/>"#,
        r#"<a href="http://x"><rect/></a>"#, r##"<a href="#a"/>"##,
        r#"<filter id="f"/>"#, "<feGaussianBlur/>", "<feImage/>", "<feTurbulence/>",
        "<animate/>", "<set/>", "<animateTransform/>", "<animateMotion/>", "<mpath/>",
        "<iframe/>", "<video/>", "<audio/>", "<canvas/>", "<object/>", "<embed/>", "<link/>", "<meta/>", "<html/>", "<body/>", "<div/>", "<img/>",
        "<symbol/>", "<marker/>", "<pattern/>", "<title>t</title>", "<desc>d</desc>", "<metadata/>", "<switch/>",
        "<view/>", "<cursor/>", "<font/>", "<font-face/>", "<glyph/>", "<tref/>", "<altGlyph/>", "<color-profile/>",
        "<svg:rect/>", "<xlink:rect/>", "<x:y/>", "<rect:x/>",
        "<Rect/>", "<RECT/>", "<G/>", "<lineargradient/>", "<clippath/>", "<Mask/>", "<DEFS/>", "<Path/>",
        "<svg/>", "<svg><rect/></svg>", r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"/>"#,
    ] {
        assert_eq!(refused(&wrap(element)), Fault::ElementNotAllowed, "{element}");
    }
}

#[test]
fn an_element_is_allowed_only_where_the_list_puts_it() {
    for (document, why) in [
        (wrap("<rect><circle/></rect>"), "a shape holds nothing"),
        (wrap("<path d='M0 0'><rect/></path>"), "a shape holds nothing"),
        (wrap(r#"<linearGradient id="a"><rect/></linearGradient>"#), "a gradient holds only stops"),
        (wrap(r#"<radialGradient id="a"><g/></radialGradient>"#), "a gradient holds only stops"),
        (wrap(r#"<stop offset="0"/>"#), "a stop belongs in a gradient"),
        (wrap(r#"<g><stop offset="0"/></g>"#), "a stop belongs in a gradient"),
        (wrap(r#"<stop offset="0"><stop offset="1"/></stop>"#), "a stop holds nothing"),
        (r#"<g xmlns="http://www.w3.org/2000/svg"/>"#.to_string(), "the root is an svg"),
        (r#"<rect xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"/>"#.to_string(), "the root is an svg"),
        (wrap(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"></svg>"#), "no svg inside an svg"),
        (wrap(r#"<g><svg viewBox="0 0 1280 720"/></g>"#), "no svg inside a group"),
        (wrap(r#"<svg onload="alert(1)"/>"#), "a nested svg with a handler"),
    ] {
        assert_eq!(refused(&document), Fault::ElementNotAllowed, "{why}: {document}");
    }
}

#[test]
fn an_event_handler_or_a_link_or_a_style_is_refused() {
    let handlers = [
        r#"onload="alert(1)""#, r#"onclick="alert(1)""#, r#"onmouseover="x()""#, r#"onerror="x()""#, r#"onbegin="x()""#,
        r#"onfocus="x()""#, r#"onactivate="x()""#, r#"ONLOAD="alert(1)""#, r#"OnClick="alert(1)""#, r#"on="x""#,
        r#"on:load="x""#, r#"onload=''"#,
    ];
    for handler in handlers {
        assert_eq!(refused(&wrap(&format!("<rect {handler}/>"))), Fault::AttributeNotAllowed, "{handler}");
        assert_eq!(refused(&wrap(&format!("<g {handler}/>"))), Fault::AttributeNotAllowed, "{handler}");
        assert_eq!(refused(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" {handler}/>"#)), Fault::AttributeNotAllowed, "{handler} on the root");
    }
    for link in [
        r##"href="#a""##, r#"href="http://x""#, r#"href="javascript:alert(1)""#, r#"href="data:text/html,x""#, r#"href="""#,
        r##"xlink:href="#a""##, r#"xlink:href="http://x""#, r##"XLINK:HREF="#a""##, r##"xlink:HREF="#a""##, r#"Xlink:Href="http://x""#,
        r##"HREF="#a""##, r#"src="http://x""#, r#"xml:base="http://x""#, r#"xml:space="preserve""#, r#"xmlns:foo="http://www.w3.org/1999/xlink""#,
        r#"formaction="x""#, r#"action="x""#, r#"target="_blank""#, r#"rel="x""#,
    ] {
        assert_eq!(refused(&wrap(&format!("<rect {link}/>"))), Fault::AttributeNotAllowed, "{link}");
    }
    for style in [
        r#"style="fill:red""#, r#"style="fill:url(http://x/a.svg#b)""#, r#"style="@import url(x)""#,
        r#"style="background:expression(alert(1))""#, r#"style="""#, r#"STYLE="fill:red""#, r#"class="a""#,
        r#"data-x="1""#, r#"filter="url(#f)""#, r#"marker-end="url(#m)""#, r#"font-family="x""#, r#"font-size="9""#,
        r#"visibility="hidden""#, r#"display="none""#, r#"requiredExtensions="x""#, r#"systemLanguage="vi""#,
        r#"cursor="url(x)""#, r#"tabindex="0""#, r#"role="img""#, r#"aria-label="x""#, r#"lang="vi""#,
        r#"preserveAspectRatio="none""#, r#"mix-blend-mode="multiply""#, r#"paint-order="stroke""#,
    ] {
        assert_eq!(refused(&wrap(&format!("<rect {style}/>"))), Fault::AttributeNotAllowed, "{style}");
    }
}

#[test]
fn an_attribute_is_allowed_only_on_the_elements_that_have_it() {
    for document in [
        wrap(r#"<rect d="M0 0"/>"#),
        wrap(r#"<circle width="5"/>"#),
        wrap(r#"<g x="1"/>"#),
        wrap(r#"<path cx="1"/>"#),
        wrap(r#"<defs fill="red"/>"#),
        wrap(r#"<linearGradient id="a" fill="red"/>"#),
        wrap(r#"<linearGradient id="a"><stop offset="0" fill="red"/></linearGradient>"#),
        wrap(r#"<linearGradient id="a" r="5"/>"#),
        wrap(r#"<radialGradient id="a" x1="5"/>"#),
        wrap(r#"<clipPath id="a" fill="red"/>"#),
        wrap(r#"<mask id="a" fill="red"/>"#),
        wrap(r#"<polyline d="M0 0"/>"#),
        wrap(r#"<line points="0 0"/>"#),
        wrap(r#"<ellipse r="5"/>"#),
        wrap(r#"<circle rx="5"/>"#),
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" x="1"/>"#.to_string(),
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" d="M0 0"/>"#.to_string(),
    ] {
        assert_eq!(refused(&document), Fault::AttributeNotAllowed, "{document}");
    }
}

#[test]
fn a_value_of_the_wrong_form_is_refused() {
    for (attribute, value) in [
        ("x", "abc"), ("x", "1 2"), ("x", ""), ("x", "1e"), ("x", "--1"), ("x", "1em"), ("x", "auto"), ("x", "NaN"),
        ("fill-opacity", "high"), ("opacity", "1px"),
        ("fill", "javascript:alert(1)"), ("fill", "#ab"), ("fill", "#abcde"), ("fill", "#ggg"), ("fill", "re d"),
        ("fill", "rgb(1,2,3;"), ("fill", "rgb(a,b,c)"), ("fill", "expression(1)"), ("fill", "red;stroke:blue"),
        ("fill", ""), ("fill", "đỏ"), ("fill", "\u{2028}red"), ("fill", "re\u{0301}d"),
        ("stroke-linecap", "Round"), ("stroke-linecap", "flat"), ("stroke-linejoin", "ROUND"), ("fill-rule", "EvenOdd"),
        ("gradientUnits", "userspaceonuse"),
        ("d", "M0 0 alert(1)"), ("d", ""), ("d", "M0 0 k"), ("d", "M0 0 L10 10 &amp;"), ("points", "0 0 a"), ("points", "")  ,
        ("transform", "foo(1)"), ("transform", "rotate(45"), ("transform", "rotate 45"), ("transform", "translate(1)x"), ("transform", ""),
        ("stroke-dasharray", "4 x"), ("stroke-dasharray", ""),
        ("id", "1a"), ("id", "a b"), ("id", ""), ("id", "a.b"), ("id", "a:b"), ("id", "é"),
        ("fill", "&#117;rl(#a)"), ("fill", "red&amp;"), ("fill", "&xxe;"), ("x", "&#49;"),
        ("fill", "\\75rl(#a)"), ("x", "1\\"), ("fill", "re\\64"),
        ("fill", "'red'"), ("fill", "re\"d"),
    ] {
        assert_eq!(refused(&carrier(attribute, value)), Fault::ValueNotAllowed, "{attribute}={value:?}");
    }
    assert_eq!(refused(&carrier("id", &"a".repeat(65))), Fault::ValueNotAllowed, "an id has at most 64 characters");
    accepted(&carrier("id", &"a".repeat(64)));
}

#[test]
fn a_reference_is_only_a_local_url_in_the_places_that_take_one() {
    for (attribute, value) in [
        ("fill", "url(http://evil.example/a.svg#x)"), ("fill", "url(https://x/y)"), ("fill", "url(//evil.example/x)"),
        ("fill", "url(data:image/svg+xml;base64,AAAA)"), ("fill", "url(x.svg#a)"), ("fill", "url(x)"), ("fill", "url(#)"),
        ("fill", "url(#a) red"), ("fill", "red url(#a)"), ("fill", "url(#a)url(#a)"), ("fill", "URL(#a)"), ("fill", "Url(#a)"),
        ("fill", "url (#a)"), ("fill", "url(  #a)"), ("fill", "url(#1a)"), ("fill", "url(#a b)"), ("fill", "url(#a))"),
        ("fill", "u rl(#a)x url(x"), ("stroke", "url(http://x)"), ("stroke", "url()"),
        ("stop-color", "url(#a)"), ("opacity", "url(#a)"), ("transform", "url(#a)"), ("d", "url(#a)"), ("points", "url(#a)"),
        ("id", "url(#a)"), ("stroke-width", "url(#a)"), ("stroke-linecap", "url(#a)"), ("stroke-dasharray", "url(#a)"),
        ("clip-path", "url(http://x#c)"), ("clip-path", "url(#)"), ("clip-path", "url(#c) url(#c)"), ("mask", "url(https://x/m.svg#m)"),
        ("clip-path", "url(data:text/html,x)"),
    ] {
        assert_eq!(refused(&carrier(attribute, value)), Fault::ReferenceNotAllowed, "{attribute}={value}");
    }
    // A quote makes it another value, and it is refused as one.
    assert_eq!(refused(&wrap(r##"<rect fill="url('#a')"/>"##)), Fault::ValueNotAllowed);
    assert_eq!(refused(&wrap(r##"<rect fill='url("#a")'/>"##)), Fault::ValueNotAllowed);
}

#[test]
fn a_local_reference_must_name_an_element_of_the_right_kind() {
    for document in [
        wrap(r##"<rect fill="url(#nowhere)"/>"##),
        wrap(r##"<rect stroke="url(#nowhere)"/>"##),
        wrap(r##"<rect clip-path="url(#nowhere)"/>"##),
        wrap(r##"<rect mask="url(#nowhere)"/>"##),
        wrap(r##"<g id="a"/><rect fill="url(#a)"/>"##),
        wrap(r##"<rect id="a"/><rect fill="url(#a)"/>"##),
        wrap(r##"<defs><clipPath id="c"/></defs><rect fill="url(#c)"/>"##),
        wrap(r##"<defs><clipPath id="c"/></defs><rect mask="url(#c)"/>"##),
        wrap(r##"<defs><mask id="m"/></defs><rect clip-path="url(#m)"/>"##),
        wrap(&format!(r##"{}<rect clip-path="url(#a)"/>"##, gradient())),
        wrap(&format!(r##"{}<rect mask="url(#a)"/>"##, gradient())),
        wrap(r##"<rect fill="url(#A)"/><g id="a"/>"##),
    ] {
        assert_eq!(refused(&document), Fault::ReferenceMissing, "{document}");
    }
    assert_eq!(refused(&wrap(r#"<g id="a"/><g id="a"/>"#)), Fault::DuplicateId);
    assert_eq!(refused(&wrap(&format!(r#"{}<g id="a"/>"#, gradient()))), Fault::DuplicateId);
    assert_eq!(refused(&wrap(r#"<g id="A"/><g id="a"/><g id="a"/>"#)), Fault::DuplicateId);
}

#[test]
fn the_root_declares_the_namespace_and_the_one_view_box() {
    let root = |attributes: &str| format!("<svg {attributes}/>");
    for (document, fault) in [
        (root(r#"viewBox="0 0 1280 720""#), Fault::Namespace),
        (root(r#"xmlns="http://www.w3.org/1999/xhtml" viewBox="0 0 1280 720""#), Fault::Namespace),
        (root(r#"xmlns="" viewBox="0 0 1280 720""#), Fault::Namespace),
        (root(r#"xmlns="http://www.w3.org/2000/svg/" viewBox="0 0 1280 720""#), Fault::Namespace),
        (root(r#"xmlns="HTTP://www.w3.org/2000/svg" viewBox="0 0 1280 720""#), Fault::Namespace),
        (root(r#"xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://evil.example/ns" viewBox="0 0 1280 720""#), Fault::Namespace),
        (root(r#"xmlns="http://www.w3.org/2000/svg""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 1000""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 721""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="1 0 1280 720""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720 5""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="a b c d""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 inf inf""#), Fault::ViewBox),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewbox="0 0 1280 720""#), Fault::AttributeNotAllowed),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="100%""#), Fault::ValueNotAllowed),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280px""#), Fault::ValueNotAllowed),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" height="1280""#), Fault::ValueNotAllowed),
        (root(r#"xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" version="2.0""#), Fault::ValueNotAllowed),
        (r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><g xmlns="http://www.w3.org/2000/svg"/></svg>"#.to_string(), Fault::AttributeNotAllowed),
        (r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><g viewBox="0 0 1280 720"/></svg>"#.to_string(), Fault::AttributeNotAllowed),
        (r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><g width="1280"/></svg>"#.to_string(), Fault::AttributeNotAllowed),
    ] {
        assert_eq!(refused(&document), fault, "{document}");
    }
}

#[test]
fn markup_that_is_not_an_element_is_refused() {
    let svg = wrap("");
    for (document, fault) in [
        (format!(r#"<?xml version="1.0" encoding="UTF-8"?>{svg}"#), Fault::MarkupNotAllowed),
        (format!(r#"<?xml-stylesheet href="x.css"?>{svg}"#), Fault::MarkupNotAllowed),
        (wrap(r#"<?php echo 1 ?>"#), Fault::MarkupNotAllowed),
        (format!(r#"<!DOCTYPE svg>{svg}"#), Fault::MarkupNotAllowed),
        (format!(r#"<!doctype svg>{svg}"#), Fault::MarkupNotAllowed),
        (format!(r#"<!DOCTYPE svg [<!ENTITY a "b">]>{svg}"#), Fault::MarkupNotAllowed),
        (format!(r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">{svg}"#), Fault::MarkupNotAllowed),
        (format!(r#"<!DOCTYPE svg SYSTEM "file:///etc/passwd">{svg}"#), Fault::MarkupNotAllowed),
        (wrap(r#"<!ENTITY a "b">"#), Fault::MarkupNotAllowed),
        (wrap(r#"<!ELEMENT a ANY>"#), Fault::MarkupNotAllowed),
        (wrap("<![CDATA[x]]>"), Fault::MarkupNotAllowed),
        (wrap("<g><![CDATA[<script>alert(1)</script>]]></g>"), Fault::MarkupNotAllowed),
        (wrap("<!-- <script>alert(1)</script> -->"), Fault::MarkupNotAllowed),
        (wrap("<!-- a -- b -->"), Fault::MarkupNotAllowed),
        (wrap("<!-- a --->"), Fault::MarkupNotAllowed),
        (wrap("<!---->x"), Fault::TextNotAllowed),
        (wrap("<!-- a & b -->"), Fault::MarkupNotAllowed),
        (wrap("<!-- a > b -->"), Fault::MarkupNotAllowed),
        (wrap(&format!("<!-- {} -->", "x".repeat(MAX_COMMENT))), Fault::MarkupNotAllowed),
        (wrap("<!-- never closed"), Fault::NotWellFormed),
        (wrap("<!-- a --><!-- b"), Fault::NotWellFormed),
    ] {
        assert_eq!(refused(&document), fault, "{document}");
    }
    // A comment at its limit passes; one more character does not.
    accepted(&wrap(&format!("<!--{}-->", "x".repeat(MAX_COMMENT))));
    assert_eq!(refused(&wrap(&format!("<!--{}-->", "x".repeat(MAX_COMMENT + 1)))), Fault::MarkupNotAllowed);
}

#[test]
fn text_is_never_part_of_a_drawing() {
    for (document, fault) in [
        (wrap("<g>hello</g>"), Fault::TextNotAllowed),
        (wrap("hello"), Fault::TextNotAllowed),
        (wrap("<g>&lt;script&gt;</g>"), Fault::TextNotAllowed),
        (wrap("<g>&xxe;</g>"), Fault::TextNotAllowed),
        (wrap("<g>&#60;</g>"), Fault::TextNotAllowed),
        (wrap("<g>]]></g>"), Fault::TextNotAllowed),
        (wrap("<rect/>1"), Fault::TextNotAllowed),
        (wrap("<g> x </g>"), Fault::TextNotAllowed),
        (wrap("<g>\u{00a0}</g>"), Fault::TextNotAllowed),
        (wrap("<g>\u{200b}</g>"), Fault::TextNotAllowed),
        (format!("hello{}", wrap("")), Fault::NotWellFormed),
        (format!("{}hello", wrap("")), Fault::NotWellFormed),
        (format!("{}<rect/>", wrap("")), Fault::NotWellFormed),
        (format!("{}{}", wrap(""), wrap("")), Fault::NotWellFormed),
        (format!("{}</svg>", wrap("")), Fault::NotWellFormed),
        (wrap("<g/>>"), Fault::TextNotAllowed),
    ] {
        assert_eq!(refused(&document), fault, "{document:?}");
    }
}

#[test]
fn what_is_not_well_formed_is_refused() {
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720""#;
    for document in [
        String::new(), "   ".into(), "\n".into(), "<".into(), "<svg".into(), "</svg>".into(), "svg".into(), "<>".into(), "< svg>".into(),
        format!("{head}>"), format!("{head}><g></svg>"), format!("{head}><g></g>"), format!("{head}></g></svg>"),
        format!("{head}><g></ g></svg>"), format!("{head}><g></g ></svg>x"), format!("{head}></svg"), format!("{head}></svg >>"),
        format!("{head}><rect x=1/></svg>"), format!("{head}><rect x/></svg>"), format!("{head}><rect x=/></svg>"),
        format!("{head}><rect x=\"1/></svg>"), format!("{head}><rect x=\"1\"y=\"2\"/></svg>"), format!("{head}><rect/ ></svg>"),
        format!("{head}><rect / ></svg>"), format!("{head}/ onload=1>"), format!("{head}><rect x=\"1\" x=\"2\"/></svg>"),
        format!("{head}><rect x=\"<\"/></svg>"), format!("{head}><rect <!-- c --> /></svg>"), format!("{head}><rect \"x\"=\"1\"/></svg>"),
        format!("{head}><rect 1x=\"1\"/></svg>"), format!("{head}><é/></svg>"), format!("{head}><rect é=\"1\"/></svg>"),
        format!("\u{feff}{}", wrap("")), format!("{}\u{0}", wrap("")), wrap("<g\u{0}/>"), wrap("<g>\u{1b}</g>"), wrap("<rect\u{7f}/>"),
        format!("{head}><rect/><rect></svg>"), format!("{head}><g></svg></g>"), format!("{head}><g><rect></g></rect></svg>"),
    ] {
        assert_eq!(refused(&document), Fault::NotWellFormed, "{document:?}");
    }
    // Not UTF-8.
    let mut bad = wrap("<rect/>").into_bytes();
    bad[10] = 0xFF;
    assert_eq!(check_svg(&bad), Err(Fault::NotWellFormed));
    assert_eq!(check_svg(&[0xFF, 0xFE, b'<', 0]), Err(Fault::NotWellFormed));
    // A UTF-16 file is not UTF-8.
    let utf16: Vec<u8> = wrap("").encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
    assert!(check_svg(&utf16).is_err());
}

#[test]
fn the_caps_hold_at_their_edge() {
    // Size: exactly the cap passes, one byte more does not.
    let base = wrap("");
    let at_cap = format!("{base}{}", " ".repeat(MAX_SVG_BYTES - base.len()));
    assert_eq!(at_cap.len(), MAX_SVG_BYTES);
    accepted(&at_cap);
    assert_eq!(refused(&format!("{at_cap} ")), Fault::TooBig);
    assert_eq!(check_svg(&vec![b'a'; MAX_SVG_BYTES * 4]), Err(Fault::TooBig));
    // A drawing that is big because of one huge comment or value is refused by size first.
    assert_eq!(refused(&wrap(&format!("<!--{}-->", "x".repeat(MAX_SVG_BYTES)))), Fault::TooBig);
    // Elements.
    let rects = |count: usize| wrap(&"<rect/>".repeat(count));
    assert_eq!(accepted(&rects(MAX_ELEMENTS - 1)).elements, MAX_ELEMENTS);
    assert_eq!(refused(&rects(MAX_ELEMENTS)), Fault::TooMany);
    // Depth: the root counts as the first level.
    let nested = |levels: usize| wrap(&format!("{}{}", "<g>".repeat(levels), "</g>".repeat(levels)));
    accepted(&nested(MAX_DEPTH - 1));
    assert_eq!(refused(&nested(MAX_DEPTH)), Fault::TooDeep);
    assert_eq!(refused(&nested(5000)), Fault::TooDeep, "a deep drawing does not exhaust the stack");
    // References.
    let uses = |count: usize| wrap(&format!(r##"{}{}"##, gradient(), r##"<rect fill="url(#a)"/>"##.repeat(count)));
    assert_eq!(accepted(&uses(MAX_REFERENCES)).references, MAX_REFERENCES);
    assert_eq!(refused(&uses(MAX_REFERENCES + 1)), Fault::TooMany);
}

#[test]
fn the_codes_are_distinct_and_never_carry_text_of_the_picture() {
    let all = [
        Fault::TooBig, Fault::NotJpeg, Fault::TooLarge, Fault::NotWellFormed, Fault::MarkupNotAllowed,
        Fault::TextNotAllowed, Fault::ElementNotAllowed, Fault::AttributeNotAllowed, Fault::ValueNotAllowed,
        Fault::ReferenceNotAllowed, Fault::ReferenceMissing, Fault::DuplicateId, Fault::Namespace, Fault::ViewBox,
        Fault::TooMany, Fault::TooDeep,
    ];
    let codes: std::collections::BTreeSet<&str> = all.iter().map(|fault| fault.code()).collect();
    assert_eq!(codes.len(), all.len());
    assert!(codes.iter().all(|code| code.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_')));
}

#[test]
fn a_hostile_drawing_with_several_faults_is_refused_and_a_prefix_of_a_good_one_never_passes() {
    let hostile = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" onload="alert(1)"><script>alert(1)</script><image href="http://x/y.png"/><use href="#a"/><foreignObject/><text>x</text></svg>"##;
    assert!(check_svg(hostile.as_bytes()).is_err());
    for document in [FOREST_COVER, FOREST_IDEA, NAVY_CHAPTER] {
        let end = document.rfind("</svg>").unwrap() + "</svg>".len();
        accepted(&document[..end]);
        for length in 0..end {
            if !document.is_char_boundary(length) {
                continue;
            }
            assert!(check_svg(document[..length].as_bytes()).is_err(), "a prefix of {length} bytes passed");
        }
    }
}

/// A drawing that a changed byte makes into something else is either refused or still clean: whatever passes holds
/// none of the things that the list exists to keep out. A fixed generator, so a failure repeats.
#[test]
fn a_changed_byte_never_lets_a_forbidden_thing_through() {
    let forbidden = [
        "<script", "onload", "onclick", "href", "<text", "<tspan", "foreignobject", "<image", "<use", "<style", "<a ", "<a>",
        "javascript", "@import", "expression", "<!doctype", "<!entity", "cdata", "<?", "http://", "https://", "data:", "<filter",
        "<animate", "<iframe", "&", "style=",
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize
    };
    let mut passed = 0;
    for document in [FOREST_COVER, FOREST_IDEA, NAVY_CHAPTER] {
        for _ in 0..4000 {
            let mut bytes = document.as_bytes().to_vec();
            for _ in 0..1 + next() % 3 {
                let at = next() % bytes.len();
                bytes[at] = match next() % 4 {
                    0 => b'<',
                    1 => b'&',
                    2 => b'"',
                    _ => (next() % 256) as u8,
                };
            }
            if check_svg(&bytes).is_ok() {
                passed += 1;
                let text = String::from_utf8(bytes).unwrap().to_ascii_lowercase();
                // The part of the drawing that is not the namespace declaration (which holds "http://").
                let text = text.replace("http://www.w3.org/2000/svg", "").replace("http://www.w3.org/1999/xlink", "");
                for word in forbidden {
                    assert!(!text.contains(word), "a changed drawing passed with {word:?}");
                }
            }
        }
    }
    assert!(passed > 0, "the generator never made a drawing that still passes, so it proves nothing");
}

// ---------------------------------------------------------------------------------------------------------
// JPEG
// ---------------------------------------------------------------------------------------------------------

#[test]
fn a_realistic_picture_has_the_limits_of_a_screen_frame() {
    let rows = [Row { figure: "42", struck_out: false }];
    assert_eq!(check_jpeg(&slide_jpeg(320, 184, 1, &rows, b"")), Ok((320, 184)));
    assert_eq!(check_jpeg(&encode(&Gray::new(1280, 720, 200), b"")), Ok((1280, 720)));
    assert_eq!(check_jpeg(&encode(&Gray::new(1296, 80, 200), b"")), Err(Fault::TooLarge));
    assert_eq!(check_jpeg(&encode(&Gray::new(80, 728, 200), b"")), Err(Fault::TooLarge));
    let good = slide_jpeg(320, 184, 1, &rows, b"");
    assert_eq!(check_jpeg(b""), Err(Fault::NotJpeg));
    assert_eq!(check_jpeg(&good[..good.len() - 2]), Err(Fault::NotJpeg));
    assert_eq!(check_jpeg(wrap("").as_bytes()), Err(Fault::NotJpeg), "a drawing is not a realistic picture");
    assert_eq!(check_jpeg(b"\x89PNG\r\n\x1a\n"), Err(Fault::NotJpeg));
    let mut big = good.clone();
    big.splice(big.len() - 2..big.len() - 2, std::iter::repeat(0u8).take(MAX_KEPT_FRAME_BYTES));
    assert_eq!(check_jpeg(&big), Err(Fault::TooBig));
    assert_eq!(jpeg_dimensions(&good, good.len() - 1, 1280, 720), Err(Fault::TooBig));
    assert_eq!(jpeg_dimensions(&good, good.len(), 319, 720), Err(Fault::TooLarge));
    assert_eq!(jpeg_dimensions(&good, good.len(), 320, 184), Ok((320, 184)));
}

#[test]
fn the_screen_frame_check_is_the_same_reader() {
    // The screen feature keeps its own refusals; both are made by one reader.
    let rows = [Row { figure: "7", struck_out: false }];
    for bytes in [slide_jpeg(320, 184, 3, &rows, b""), encode(&Gray::new(1296, 80, 200), b""), b"x".to_vec(), Vec::new()] {
        let shared = check_jpeg(&bytes);
        let screen = crate::screen_frames::jpeg_size(&bytes);
        assert_eq!(shared.is_ok(), screen.is_ok());
        if let (Ok(a), Ok(b)) = (shared, screen) {
            assert_eq!(a, b);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The picture that a service makes (part B of change `local-sources-r2`): a real PNG or JPEG, not empty, at most
// 10 MB, and at least 256 pixels on each side.
// ---------------------------------------------------------------------------------------------------------

use crate::test_pictures::{png, png_chunk};

fn jpeg_of(width: usize, height: usize) -> Vec<u8> {
    slide_jpeg(width, height, 3, &[Row { figure: "1", struck_out: false }], b"")
}

#[test]
fn a_real_png_or_jpeg_of_enough_pixels_passes_with_its_format_and_size() {
    assert_eq!(check_service_picture(&png(256, 256, 1)), Ok(ServicePicture { format: PictureFormat::Png, width: 256, height: 256 }));
    assert_eq!(check_service_picture(&png(640, 360, 2)), Ok(ServicePicture { format: PictureFormat::Png, width: 640, height: 360 }));
    assert_eq!(check_service_picture(&jpeg_of(320, 256)), Ok(ServicePicture { format: PictureFormat::Jpeg, width: 320, height: 256 }));
    // A photograph is larger than a screen frame: the limits of a screen frame (1280 x 720) do not hold here.
    assert_eq!(check_service_picture(&jpeg_of(1536, 1024)).map(|picture| (picture.width, picture.height)), Ok((1536, 1024)));
}

#[test]
fn what_is_not_a_picture_or_is_too_small_or_too_big_is_refused_with_its_fault() {
    // Not a picture at all: nothing, text, a drawing, another picture format, a cut file.
    assert_eq!(check_service_picture(&[]), Err(Fault::NotPicture));
    assert_eq!(check_service_picture(b"just some words"), Err(Fault::NotPicture));
    assert_eq!(check_service_picture(FOREST_COVER.as_bytes()), Err(Fault::NotPicture));
    assert_eq!(check_service_picture(b"GIF89a\x01\x00\x01\x00\x00\x00\x00;"), Err(Fault::NotPicture));
    let whole = png(256, 256, 4);
    assert_eq!(check_service_picture(&whole[..whole.len() / 2]), Err(Fault::NotPicture), "a PNG that stops half way");
    assert_eq!(check_service_picture(&whole[..whole.len() - 12]), Err(Fault::NotPicture), "a PNG with no end chunk");
    let jpeg = jpeg_of(300, 300);
    assert_eq!(check_service_picture(&jpeg[..jpeg.len() / 2]), Err(Fault::NotPicture), "a JPEG that stops half way");
    // A PNG whose chunk was changed (the CRC no longer fits), one with no header chunk first, one with no data chunk.
    let mut damaged = whole.clone();
    damaged[40] ^= 0x55;
    assert_eq!(check_service_picture(&damaged), Err(Fault::NotPicture));
    let mut odd = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    odd.extend(png_chunk(b"IDAT", &[1, 2, 3]));
    odd.extend(png_chunk(b"IEND", &[]));
    assert_eq!(check_service_picture(&odd), Err(Fault::NotPicture));
    let mut no_data = whole[..33].to_vec();
    no_data.extend(png_chunk(b"IEND", &[]));
    assert_eq!(check_service_picture(&no_data), Err(Fault::NotPicture));
    // Too small: either side under 256.
    for (width, height) in [(255, 400), (400, 255), (16, 16), (1, 1)] {
        assert_eq!(check_service_picture(&png(width, height, 5)), Err(Fault::TooSmall), "png {width}x{height}");
    }
    assert_eq!(check_service_picture(&jpeg_of(200, 400)), Err(Fault::TooSmall));
    // Too big: more than 10 MB, whatever it starts with.
    let mut big = png(256, 256, 6);
    big.resize(MAX_SERVICE_PICTURE_BYTES + 1, 0);
    assert_eq!(check_service_picture(&big), Err(Fault::TooBig));
    assert_eq!(check_service_picture(&vec![0u8; MAX_SERVICE_PICTURE_BYTES + 1]), Err(Fault::TooBig));
    assert_eq!(MAX_SERVICE_PICTURE_BYTES, 10 * 1024 * 1024);
    assert_eq!(MIN_SERVICE_PICTURE_SIDE, 256);
    // A picture of absurd pixel size is refused too: no decoder is asked to open it.
    let huge = png(70, 70, 7);
    let mut header = huge[..8].to_vec();
    let mut ihdr = 40_000u32.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&40_000u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    header.extend(png_chunk(b"IHDR", &ihdr));
    header.extend(png_chunk(b"IDAT", &[0x78, 0x01]));
    header.extend(png_chunk(b"IEND", &[]));
    assert_eq!(check_service_picture(&header), Err(Fault::TooLarge));
}

#[test]
fn the_new_faults_have_their_codes() {
    assert_eq!(Fault::NotPicture.code(), "not_a_picture");
    assert_eq!(Fault::TooSmall.code(), "too_small");
}
