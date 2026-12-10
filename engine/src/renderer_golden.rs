//! A deck without a picture is drawn with the same bytes as before the change `ai-illustrations` (task I1).
//!
//! The hashes below were taken from the build of the base commit (`5fdfefe`, the master the change started
//! from), by running this same file there with an empty table. They cover the lecture deck, its phone copy and
//! its edit page, in the seven looks, for the figure deck, the four variant decks, two overflow decks and the
//! screen pieces. When a later change alters the pages on purpose, the owner of that change takes new hashes
//! from a build without it and says so; nothing else may change them.
//!
//! The group `overflow` is pinned to the bytes of `origin/master` `089b57c` and not to those of `5fdfefe`: the
//! change `small-fixes` draws the review notes in words (`note_labels`), and the two overflow decks hold such
//! notes, so master moved their base bytes. The hash was taken by running this same file on a copy of `089b57c`
//! (no picture code in it): `fe82c0ad...62db`, 4 pages. The other three groups are the same on `089b57c` and on
//! `5fdfefe`, so they keep their base hashes. The merged branch gives master's own digest for all four groups.

use serde_json::Value;
use sha2::{Digest, Sha256};

const FIXTURE: &str = include_str!("../../tests_app/fixtures/spec-pages.json");
const LOOKS: [&str; 7] = ["forest", "maroon", "navy", "contrast", "editorial", "slate", "workshop"];

/// (group, SHA-256 of every page of the group, one after the other, each page followed by a zero byte).
const GOLDEN: &[(&str, &str)] = &[
    ("figures", "90cf8dcbafbce9f349975f51144ce8e6ec1afa59ab770f74c1b025c9dbeb0c7c"),
    ("variants", "54e9f8a14b06752ddfd76c70fd58250cad4e8f000646424128a3236d36bf3247"),
    // From `origin/master` `089b57c` (see the header); the base build `5fdfefe` gave e9a1af38...57bb.
    ("overflow", "fe82c0ad416de071a83c945e7c5a0882bce3baa68a34d22e74899c9694a662db"),
    ("screen", "7fd6728631c3d15c487cca9d38217e61ef3da157524762b42e036b23541d8c2b"),
];

fn digest(pages: &[String]) -> String {
    let mut hash = Sha256::new();
    for page in pages {
        hash.update(page.as_bytes());
        hash.update([0u8]);
    }
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn groups() -> Vec<(&'static str, String, usize)> {
    use crate::renderer::lecture_page;
    use crate::test_screen::{Piece, Variant};
    let spec: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut out = Vec::new();

    let figures = &spec["figures"];
    let mut pages = Vec::new();
    for plan in ["roast", "extraction"] {
        for look in LOOKS {
            for (phone, editable) in [(false, false), (true, false), (false, true)] {
                pages.push(
                    lecture_page(&figures["source"], &figures["knowledge"], &figures["lecture"], Some(&figures["plans"][plan]), look, phone, editable)
                        .unwrap(),
                );
            }
        }
    }
    out.push(("figures", digest(&pages), pages.len()));

    let variants = &spec["variants"];
    let mut pages = Vec::new();
    for (index, deck) in variants["decks"].as_array().unwrap().iter().enumerate() {
        for look in LOOKS {
            pages.push(lecture_page(&variants["source"], &variants["knowledge"], &deck["lecture"], None, look, false, false).unwrap());
        }
        if index == 0 {
            for (phone, editable) in [(true, false), (false, true)] {
                pages.push(lecture_page(&variants["source"], &variants["knowledge"], &deck["lecture"], None, "navy", phone, editable).unwrap());
            }
        }
    }
    out.push(("variants", digest(&pages), pages.len()));

    let overflow = &spec["overflow"];
    let mut pages = Vec::new();
    for deck in overflow["decks"].as_array().unwrap().iter().take(2) {
        let mut knowledge = variants["knowledge"].clone();
        for (key, value) in deck["knowledge"].as_object().unwrap() {
            knowledge[key] = value.clone();
        }
        let mut lecture = deck["lecture"].clone();
        lecture["parts"] = overflow["parts"].clone();
        for phone in [false, true] {
            pages.push(lecture_page(&variants["source"], &knowledge, &lecture, None, "forest", phone, false).unwrap());
        }
    }
    out.push(("overflow", digest(&pages), pages.len()));

    let mut pages = Vec::new();
    for (variant, language) in [(Variant::Full, "vi"), (Variant::Full, "en"), (Variant::Plain, "vi"), (Variant::Hostile, "vi")] {
        let piece = Piece::from_spec(&spec, variant, language).unwrap();
        for (phone, editable, look) in [(false, false, "forest"), (true, false, "forest"), (false, true, "forest"), (false, false, "navy")] {
            pages.push(piece.deck(phone, editable, look).unwrap());
        }
    }
    out.push(("screen", digest(&pages), pages.len()));
    out
}

#[test]
fn a_deck_without_a_picture_is_drawn_with_the_same_bytes_as_before() {
    let found = groups();
    for (name, hash, count) in &found {
        println!("GOLDEN {name} {hash} ({count} pages)");
    }
    assert_eq!(GOLDEN.len(), found.len(), "the table of hashes is filled from the base build");
    for ((name, hash, _), (golden_name, golden_hash)) in found.iter().zip(GOLDEN) {
        assert_eq!(name, golden_name);
        assert_eq!(hash, golden_hash, "the pages of the group {name} changed");
    }
}
