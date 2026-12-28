//! A deck without a picture is drawn with the same bytes as before the change `ai-illustrations` (task I1).
//!
//! The hashes below were taken from the build of the base commit (`5fdfefe`, the master the change started
//! from), by running this same file there with an empty table. They cover the lecture deck and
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
///
/// Task I3 re-pinned `figures`, `variants` and `screen`, because the editing script and style (`lecture-edit.js`,
/// `lecture-edit.css`) gained the picture commands and each of these three groups holds edit pages. The old values,
/// from the build of `78a55c1` (the last commit before the editing script changed), were `90cf8dca...0c7c`,
/// `54e9f8a1...3247` and `7fd67286...8c2b`. `overflow` holds no edit page and kept its hash, so no page that is not an
/// edit page changed.
///
/// Tasks T1 to T3 of `editor-finishing` re-pinned the same three groups for the same reason (the edit pages gained
/// `lecture-blocks.js`, `lecture-blocks.css`, `lecture-move.css` and the names of their slides) and T1 added the group `presented`: every page of the other groups that is
/// not an edit page. Its hash is from the build of `dbb925c`, the commit before that task, by running this file there.
/// The review of that change re-pinned the three once more (`lecture-blocks.js` only); `presented` kept its hash.
/// M3 of `editor-finishing` re-pinned the three again: the edit pages gained Ask AI (`ask-ai.js`, `ask-ai.css` and its
/// controls in the editors). `overflow` and `presented` kept their hashes.
/// The review of M3 re-pinned the three once more (`ask-ai.js`, `lecture-blocks.js`, `lecture-blocks.css`, `lecture-edit.css`); the other two
/// kept theirs.
/// M4 re-pinned the three once more (`lecture-blocks.js` only: the place of the mark "AI edit"); the other two kept theirs.
///
/// The removal of Share to phone (M4) took the pages of the phone copy out of every group, so all five have new
/// hashes. They were taken on `d89b710`, the commit before the removal, by running this file there with those pages left
/// out: the deck and the edit page have the bytes of before the removal.
///
/// Change `slide-face-notes` re-pinned all five: the summary and limits slides keep their long notes in the presenter
/// notes, and `lecture.css` and `lecture-layouts.css`, which every deck carries, style the lines that stand there now.
///
/// Merging `timing-faults` into `editor-finishing` re-pinned the three edit-page groups, because that change opens a slide
/// in another way (`jump` in `lecture-edit.js`). With the `lecture-edit.js` of `8c370a7` in the merged tree this test gave
/// the hashes of before the merge, so no other asset of the pages changed. `overflow` and `presented` kept theirs.
const GOLDEN: &[(&str, &str)] = &[
    ("figures", "a4c71a00062dff0086d30cbda0b37eb05d5efdaf3a189b52b43bbb8c6adc727c"),
    ("variants", "6f2de62655d1a9a2dc310442efe7c1cc89d5d63acb50c168c0ed2a1bcee2840e"),
    ("overflow", "369921ea4e8a5fad0e88b44dde4a5a36be353a5dd86dcdfffacd0ff7bcb6c426"),
    ("screen", "ede848e4b75906e30735ed8b2771cad91d673b27940d1c3067f2b041cc244d7e"),
    ("presented", "61471151b5dd97a5e0e2b15e9f1eb7f55a772683322e67bb1516f87d5780c29b"),
];

fn digest(pages: &[String]) -> String {
    let mut hash = Sha256::new();
    for page in pages {
        // M4 of `editor-finishing` added this one line to the style of every deck, so the pages are
        // compared without it and the hashes of the older builds stay.
        hash.update(page.replacen(crate::renderer::WORDMARK_LINE, "", 1).as_bytes());
        hash.update([0u8]);
    }
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn groups() -> Vec<(&'static str, String, usize)> {
    use crate::renderer::lecture_page;
    use crate::test_screen::{Piece, Variant};
    let spec: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut out = Vec::new();
    let mut presented = Vec::new();

    let figures = &spec["figures"];
    let mut pages = Vec::new();
    for plan in ["roast", "extraction"] {
        for look in LOOKS {
            for editable in [false, true] {
                pages.push(
                    lecture_page(&figures["source"], &figures["knowledge"], &figures["lecture"], Some(&figures["plans"][plan]), look, editable)
                        .unwrap(),
                );
                if !editable {
                    presented.push(pages.last().cloned().unwrap());
                }
            }
        }
    }
    out.push(("figures", digest(&pages), pages.len()));

    let variants = &spec["variants"];
    let mut pages = Vec::new();
    for (index, deck) in variants["decks"].as_array().unwrap().iter().enumerate() {
        for look in LOOKS {
            pages.push(lecture_page(&variants["source"], &variants["knowledge"], &deck["lecture"], None, look, false).unwrap());
            presented.push(pages.last().cloned().unwrap());
        }
        if index == 0 {
            pages.push(lecture_page(&variants["source"], &variants["knowledge"], &deck["lecture"], None, "navy", true).unwrap());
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
        pages.push(lecture_page(&variants["source"], &knowledge, &lecture, None, "forest", false).unwrap());
    }
    out.push(("overflow", digest(&pages), pages.len()));

    let mut pages = Vec::new();
    for (variant, language) in [(Variant::Full, "vi"), (Variant::Full, "en"), (Variant::Plain, "vi"), (Variant::Hostile, "vi")] {
        let piece = Piece::from_spec(&spec, variant, language).unwrap();
        for (editable, look) in [(false, "forest"), (true, "forest"), (false, "navy")] {
            pages.push(piece.deck(editable, look).unwrap());
            if !editable {
                presented.push(pages.last().cloned().unwrap());
            }
        }
    }
    out.push(("screen", digest(&pages), pages.len()));
    out.push(("presented", digest(&presented), presented.len()));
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
