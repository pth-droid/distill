//! Test PDFs, made at test time with `lopdf` (change `local-sources-r2`). No file is stored in the repository and
//! no outside font is needed: the letters are drawn by a Type3 font whose glyphs are plain boxes, and the text that a
//! reader finds is the one the font's `ToUnicode` map gives. A page made with `FontMap::None` has a font without such
//! a map, so a reader gets the raw character codes, as it does for the old Vietnamese fonts of 2007 (signs instead
//! of letters).
//!
//! Shared by the integration tests (`tests/`) and the unit tests (`src/`) with `#[path]`.
#![allow(dead_code)]

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, EncryptionState, EncryptionVersion, Object, Permissions, Stream, StringFormat};
use std::collections::BTreeMap;

/// What a reader can learn about the letters of a font.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FontMap {
    /// `ToUnicode` map: the reader gets the real letters.
    Unicode,
    /// No map and codes that are signs: the reader gets signs, as for a font "without a character map".
    None,
}

/// One page: text runs placed on it (`x`, `y` in points from the bottom left), thin rules, and an optional picture
/// that covers the page (a scan).
#[derive(Clone)]
pub struct PageSpec {
    pub runs: Vec<(f32, f32, String)>,
    pub rules: Vec<(f32, f32, f32, f32)>,
    pub picture: bool,
    pub map: FontMap,
}

impl Default for PageSpec {
    fn default() -> Self {
        Self { runs: Vec::new(), rules: Vec::new(), picture: false, map: FontMap::Unicode }
    }
}

impl PageSpec {
    pub fn text(runs: &[(f32, f32, &str)]) -> Self {
        Self { runs: runs.iter().map(|(x, y, text)| (*x, *y, text.to_string())).collect(), ..Self::default() }
    }

    /// A page whose font has no character map (at most 63 different characters on all such pages together).
    pub fn without_map(runs: &[(f32, f32, &str)]) -> Self {
        Self { map: FontMap::None, ..Self::text(runs) }
    }

    /// A page that is one picture and nothing else: what a scanner makes.
    pub fn scan() -> Self {
        Self { picture: true, ..Self::default() }
    }

    pub fn with_rules(mut self, rules: &[(f32, f32, f32, f32)]) -> Self {
        self.rules = rules.to_vec();
        self
    }

    /// A picture under the text, as a scanner with a watermark makes it.
    pub fn with_picture(mut self) -> Self {
        self.picture = true;
        self
    }
}

fn codes_for(pages: &[PageSpec], map: FontMap) -> BTreeMap<char, u8> {
    let mut chars: Vec<char> = pages.iter().filter(|page| page.map == map).flat_map(|page| page.runs.iter()).flat_map(|(_, _, text)| text.chars()).collect();
    chars.sort_unstable();
    chars.dedup();
    // Codes of a font without a map are signs only (never a letter or a digit), so nothing reads as a word.
    let signs: Vec<u8> = (0x21u8..=0x2f).chain(0x3a..=0x40).chain(0x5b..=0x60).chain(0x7b..=0x7e).chain(0xa1..=0xbf).collect();
    chars
        .iter()
        .enumerate()
        .map(|(index, ch)| {
            let code = match map {
                FontMap::Unicode => index as u8 + 1,
                FontMap::None => *signs.get(index).expect("too many different characters for a font without a map"),
            };
            (*ch, code)
        })
        .collect()
}

fn font_object(doc: &mut Document, codes: &BTreeMap<char, u8>, map: FontMap) -> Object {
    let mut procs = Dictionary::new();
    let mut by_code: Vec<(u8, char)> = codes.iter().map(|(ch, code)| (*code, *ch)).collect();
    by_code.sort_unstable();
    let first = by_code.first().map_or(1, |(code, _)| *code);
    let last = by_code.last().map_or(1, |(code, _)| *code);
    let mut differences = vec![Object::Integer(first as i64)];
    let mut widths = Vec::new();
    let mut cmap = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n/CMapName /Adobe-Identity-UCS def /CMapType 2 def\n1 begincodespacerange <00> <FF> endcodespacerange\n");
    cmap.push_str(&format!("{} beginbfchar\n", by_code.len()));
    let mut next = first as u16;
    for (code, ch) in &by_code {
        // Differences run on from `first`; a gap is filled with a name that has an empty glyph.
        while next < *code as u16 {
            differences.push(Object::Name(b"gap".to_vec()));
            widths.push(Object::Integer(0));
            next += 1;
        }
        let name = format!("g{code}");
        let body = if *ch == ' ' { "500 0 d0\n".to_string() } else { "500 0 0 0 450 700 d1\n50 0 350 700 re f\n".to_string() };
        let id = doc.add_object(Stream::new(dictionary! {}, body.into_bytes()));
        procs.set(name.clone(), id);
        differences.push(Object::Name(name.into_bytes()));
        widths.push(Object::Integer(500));
        let mut units = [0u16; 2];
        let hex: String = ch.encode_utf16(&mut units).iter().map(|unit| format!("{unit:04X}")).collect();
        cmap.push_str(&format!("<{code:02X}> <{hex}>\n"));
        next += 1;
    }
    cmap.push_str("endbfchar\nendcmap CMapName currentdict /CMap defineresource pop end end\n");
    let empty = doc.add_object(Stream::new(dictionary! {}, b"0 0 d0\n".to_vec()));
    procs.set("gap", empty);
    let mut font = dictionary! {
        "Type" => "Font", "Subtype" => "Type3",
        "FontBBox" => vec![0.into(), 0.into(), 500.into(), 700.into()],
        "FontMatrix" => vec![0.001.into(), 0.into(), 0.into(), 0.001.into(), 0.into(), 0.into()],
        "CharProcs" => procs,
        "Encoding" => dictionary! { "Type" => "Encoding", "Differences" => differences },
        "FirstChar" => first as i64, "LastChar" => last as i64, "Widths" => widths,
    };
    if map == FontMap::Unicode {
        let to_unicode = doc.add_object(Stream::new(dictionary! {}, cmap.into_bytes()));
        font.set("ToUnicode", to_unicode);
    }
    Object::Dictionary(font)
}

fn page_content(page: &PageSpec, codes: &BTreeMap<char, u8>) -> Vec<u8> {
    let mut operations = Vec::new();
    if page.picture {
        operations.push(Operation::new("q", vec![]));
        operations.push(Operation::new("cm", vec![595.into(), 0.into(), 0.into(), 842.into(), 0.into(), 0.into()]));
        operations.push(Operation::new("Do", vec!["Im1".into()]));
        operations.push(Operation::new("Q", vec![]));
    }
    for (x, y, w, h) in &page.rules {
        operations.push(Operation::new("re", vec![(*x).into(), (*y).into(), (*w).into(), (*h).into()]));
        operations.push(Operation::new("S", vec![]));
    }
    for (x, y, text) in &page.runs {
        let bytes: Vec<u8> = text.chars().map(|ch| codes[&ch]).collect();
        operations.push(Operation::new("BT", vec![]));
        operations.push(Operation::new("Tf", vec!["F1".into(), 12.into()]));
        operations.push(Operation::new("Td", vec![(*x).into(), (*y).into()]));
        operations.push(Operation::new("Tj", vec![Object::String(bytes, StringFormat::Literal)]));
        operations.push(Operation::new("ET", vec![]));
    }
    Content { operations }.encode().expect("content stream")
}

pub fn document(pages: &[PageSpec]) -> Document {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    // One font for the pages that have a map, one for the pages that have none; a page names its own as `F1`.
    let mut fonts = BTreeMap::new();
    let mut codes = BTreeMap::new();
    for (index, map) in [FontMap::Unicode, FontMap::None].into_iter().enumerate() {
        let table = codes_for(pages, map);
        let font = font_object(&mut doc, &table, map);
        fonts.insert(index, doc.add_object(font));
        codes.insert(index, table);
    }
    let picture_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8,
            "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
        },
        (0..64u8).map(|value| value.wrapping_mul(4)).collect(),
    ));
    let mut kids = Vec::new();
    for page in pages {
        let which = if page.map == FontMap::Unicode { 0 } else { 1 };
        let content_id = doc.add_object(Stream::new(dictionary! {}, page_content(page, &codes[&which])));
        let mut resources = dictionary! { "Font" => dictionary! { "F1" => fonts[&which] } };
        if page.picture {
            resources.set("XObject", dictionary! { "Im1" => picture_id });
        }
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources,
        });
        kids.push(Object::Reference(page_id));
    }
    let count = kids.len() as i64;
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc
}

pub fn bytes_of(mut doc: Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("save the test PDF");
    out
}

/// A PDF with the given pages.
pub fn pdf(pages: &[PageSpec]) -> Vec<u8> {
    bytes_of(document(pages))
}

/// A PDF that needs a password to open (the user password), RC4 128 bit.
pub fn locked(pages: &[PageSpec], password: &str) -> Vec<u8> {
    let mut doc = document(pages);
    let id = Object::String(b"0123456789abcdef".to_vec(), StringFormat::Literal);
    doc.trailer.set("ID", Object::Array(vec![id.clone(), id]));
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner-password",
        user_password: password,
        key_length: 128,
        permissions: Permissions::all(),
    })
    .expect("encryption state");
    doc.encrypt(&state).expect("encrypt the test PDF");
    bytes_of(doc)
}

/// `count` empty pages (for the page limit).
pub fn blank_pages(count: usize) -> Vec<u8> {
    pdf(&vec![PageSpec::default(); count])
}
