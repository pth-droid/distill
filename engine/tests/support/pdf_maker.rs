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

/// A run of text in one of the standard fonts, with its size.
#[derive(Clone)]
pub struct Styled {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// `Helvetica`, `Helvetica-Bold`, `Times-Roman`, ...: one of the 14 fonts that every reader has.
    pub font: &'static str,
    /// The line runs up the page.
    pub up: bool,
    /// Characters of Latin 1 only.
    pub text: String,
    /// How the letters are painted (`Tr`): 0 fills them, 3 does not draw them.
    pub mode: i64,
    /// The colour of the letters, from 0 (black) to 1 (white).
    pub gray: f32,
}

pub fn styled(x: f32, y: f32, size: f32, font: &'static str, text: &str) -> Styled {
    Styled { x, y, size, font, up: false, text: text.to_string(), mode: 0, gray: 0.0 }
}

/// A font of drawn signs that its own `ToUnicode` map calls U+FFFD, as the sign fonts of some publishers do (change
/// `paper-profile`, F6): the letters of a run in this font are the names in `DRAWN`.
pub const SIGNS: &str = "Signs";

/// Each sign: its name, and how it is drawn in a square of 800 (lines 60 wide). A space is a sign that shows nothing.
const DRAWN: [(char, &str); 18] = [
    ('g', "80 680 m 700 420 l 80 160 l S 80 40 m 700 40 l S"),
    ('l', "700 680 m 80 420 l 700 160 l S 80 40 m 700 40 l S"),
    // The bar goes along the lower arm.
    ('G', "80 720 m 700 480 l 80 240 l S 80 60 m 700 300 l S"),
    ('L', "700 720 m 80 480 l 700 240 l S 700 60 m 80 300 l S"),
    ('>', "80 680 m 700 420 l 80 160 l S"),
    ('<', "700 680 m 80 420 l 700 160 l S"),
    ('=', "80 480 m 700 480 l S 80 240 m 700 240 l S"),
    ('+', "80 440 m 700 440 l S 390 720 m 390 160 l S 80 40 m 700 40 l S"),
    // Over a wave; with two bars; struck out; closed; bent; with a dot in it; twice.
    ('~', "80 700 m 700 480 l 80 260 l S 80 60 m 250 200 500 -80 700 80 c S"),
    ('2', "80 720 m 700 500 l 80 280 l S 80 160 m 700 160 l S 80 40 m 700 40 l S"),
    ('/', "80 680 m 700 420 l 80 160 l S 80 40 m 700 40 l S 250 0 m 550 720 l S"),
    ('t', "80 680 m 700 420 l 80 160 l h S 80 40 m 700 40 l S"),
    ('u', "80 680 m 420 680 l 790 680 790 160 420 160 c 80 160 l S 80 40 m 700 40 l S"),
    ('b', "80 680 m 250 555 l 450 525 l 700 420 l 450 315 l 250 285 l 80 160 l S 80 40 m 700 40 l S"),
    ('c', "80 700 m 200 480 400 430 700 420 c 400 410 200 360 80 140 c S 80 40 m 700 40 l S"),
    ('.', "80 680 m 700 420 l 80 160 l S 80 40 m 700 40 l S 150 380 80 80 re f"),
    ('m', "80 680 m 400 420 l 80 160 l S 380 680 m 700 420 l 380 160 l S 80 40 m 700 40 l S"),
    (' ', ""),
];

fn signs_font(doc: &mut Document) -> Object {
    let mut procs = Dictionary::new();
    let (mut differences, mut widths, mut last) = (Vec::new(), Vec::new(), 0);
    let mut cmap = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n/CMapName /Adobe-Identity-UCS def /CMapType 2 def\n1 begincodespacerange <00> <FF> endcodespacerange\n");
    cmap.push_str(&format!("{} beginbfchar\n", DRAWN.len()));
    let mut signs = DRAWN.to_vec();
    signs.sort_unstable();
    for (name, drawing) in signs {
        let code = name as i64;
        while last != 0 && last + 1 < code {
            widths.push(Object::Integer(0));
            last += 1;
        }
        let id = doc.add_object(Stream::new(dictionary! {}, format!("800 0 50 0 730 760 d1 60 w\n{drawing}\n").into_bytes()));
        procs.set(format!("s{code}"), id);
        differences.extend([Object::Integer(code), Object::Name(format!("s{code}").into_bytes())]);
        widths.push(Object::Integer(800));
        cmap.push_str(&format!("<{code:02X}> <FFFD>\n"));
        last = code;
    }
    cmap.push_str("endbfchar\nendcmap CMapName currentdict /CMap defineresource pop end end\n");
    let to_unicode = doc.add_object(Stream::new(dictionary! {}, cmap.into_bytes()));
    Object::Dictionary(dictionary! {
        "Type" => "Font", "Subtype" => "Type3",
        "FontBBox" => vec![0.into(), 0.into(), 800.into(), 800.into()],
        "FontMatrix" => vec![0.001.into(), 0.into(), 0.into(), 0.001.into(), 0.into(), 0.into()],
        "CharProcs" => procs,
        "Encoding" => dictionary! { "Type" => "Encoding", "Differences" => differences },
        "FirstChar" => 32, "LastChar" => last, "Widths" => widths, "ToUnicode" => to_unicode,
    })
}

/// One page: text runs placed on it (`x`, `y` in points from the bottom left), thin rules, and an optional picture
/// that covers the page (a scan).
#[derive(Clone)]
pub struct PageSpec {
    /// Runs with their own size and font, after the plain runs (change `paper-profile`, T1).
    pub styled: Vec<Styled>,
    pub runs: Vec<(f32, f32, String)>,
    pub rules: Vec<(f32, f32, f32, f32)>,
    /// Filled boxes `(x, y, width, height, gray)` under the styled runs, and over them.
    pub under: Vec<(f32, f32, f32, f32, f32)>,
    pub over: Vec<(f32, f32, f32, f32, f32)>,
    pub picture: bool,
    pub map: FontMap,
}

impl Default for PageSpec {
    fn default() -> Self {
        Self { styled: Vec::new(), runs: Vec::new(), rules: Vec::new(), under: Vec::new(), over: Vec::new(), picture: false, map: FontMap::Unicode }
    }
}

impl PageSpec {
    pub fn text(runs: &[(f32, f32, &str)]) -> Self {
        Self { runs: runs.iter().map(|(x, y, text)| (*x, *y, text.to_string())).collect(), ..Self::default() }
    }

    /// A page of runs with their own size and font.
    pub fn styled(runs: Vec<Styled>) -> Self {
        Self { styled: runs, ..Self::default() }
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
    let boxes = |list: &[(f32, f32, f32, f32, f32)], operations: &mut Vec<Operation>| {
        for (x, y, width, height, gray) in list {
            operations.push(Operation::new("g", vec![(*gray).into()]));
            operations.push(Operation::new("re", vec![(*x).into(), (*y).into(), (*width).into(), (*height).into()]));
            operations.push(Operation::new("f", vec![]));
        }
    };
    boxes(&page.under, &mut operations);
    for run in &page.styled {
        let bytes: Vec<u8> = run.text.chars().map(|ch| u8::try_from(ch as u32).expect("a character of Latin 1")).collect();
        let (a, b, c, d) = if run.up { (0, 1, -1, 0) } else { (1, 0, 0, 1) };
        operations.push(Operation::new("BT", vec![]));
        operations.push(Operation::new("Tf", vec![run.font.into(), run.size.into()]));
        operations.push(Operation::new("Tr", vec![run.mode.into()]));
        operations.push(Operation::new("g", vec![run.gray.into()]));
        operations.push(Operation::new("Tm", vec![a.into(), b.into(), c.into(), d.into(), run.x.into(), run.y.into()]));
        operations.push(Operation::new("Tj", vec![Object::String(bytes, StringFormat::Literal)]));
        operations.push(Operation::new("ET", vec![]));
    }
    boxes(&page.over, &mut operations);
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
    let mut standard: BTreeMap<&str, lopdf::ObjectId> = BTreeMap::new();
    for run in pages.iter().flat_map(|page| &page.styled) {
        standard.entry(run.font).or_insert_with(|| {
            if run.font == SIGNS {
                let font = signs_font(&mut doc);
                return doc.add_object(font);
            }
            doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => run.font, "Encoding" => "WinAnsiEncoding" })
        });
    }
    let mut kids = Vec::new();
    for page in pages {
        let which = if page.map == FontMap::Unicode { 0 } else { 1 };
        let content_id = doc.add_object(Stream::new(dictionary! {}, page_content(page, &codes[&which])));
        let mut names = dictionary! { "F1" => fonts[&which] };
        for (name, id) in &standard {
            names.set(*name, *id);
        }
        let mut resources = dictionary! { "Font" => names };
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

/// Sets how a page (from 0) is shown: the part of the sheet (left, bottom, right, top) and the turn in degrees.
pub fn show_as(doc: &mut Document, page: usize, part: [i64; 4], turn: i64) {
    let id = *doc.get_pages().get(&(page as u32 + 1)).expect("the page is there");
    let page = doc.get_object_mut(id).and_then(Object::as_dict_mut).expect("a page is a dictionary");
    page.set("CropBox", part.map(Object::Integer).to_vec());
    page.set("Rotate", turn);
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

/// A PDF with an outline: `(title, level, page)`, both from 0, in reading order.
pub fn with_outline(pages: &[PageSpec], entries: &[(&'static str, usize, usize)]) -> Vec<u8> {
    let mut doc = document(pages);
    let page_ids: Vec<lopdf::ObjectId> = doc.get_pages().into_values().collect();
    let root = doc.new_object_id();
    let ids: Vec<lopdf::ObjectId> = entries.iter().map(|_| doc.new_object_id()).collect();
    let level = |at: usize| entries[at].1;
    // The entries right under one entry (or under the root).
    let children = |parent: Option<usize>| -> Vec<usize> {
        let from = parent.map_or(0, |at| at + 1);
        let depth = parent.map_or(0, |at| level(at) + 1);
        (from..entries.len()).take_while(|at| level(*at) >= depth).filter(|at| level(*at) == depth).collect()
    };
    for parent in std::iter::once(None).chain((0..entries.len()).map(Some)) {
        let list = children(parent);
        for (place, at) in list.iter().enumerate() {
            let mut entry = dictionary! {
                "Title" => Object::string_literal(entries[*at].0),
                "Parent" => parent.map_or(root, |parent| ids[parent]),
                "Dest" => vec![Object::Reference(page_ids[entries[*at].2]), "Fit".into()],
            };
            if let Some(next) = list.get(place + 1) {
                entry.set("Next", ids[*next]);
            }
            let under = children(Some(*at));
            if let (Some(first), Some(last)) = (under.first(), under.last()) {
                entry.set("First", ids[*first]);
                entry.set("Last", ids[*last]);
            }
            doc.objects.insert(ids[*at], Object::Dictionary(entry));
        }
    }
    let top = children(None);
    doc.objects.insert(root, Object::Dictionary(dictionary! { "Type" => "Outlines", "First" => ids[top[0]], "Last" => ids[top[top.len() - 1]] }));
    doc.catalog_mut().expect("a catalog").set("Outlines", root);
    bytes_of(doc)
}

/// A PDF with a title in the data of the file.
pub fn with_title(pages: &[PageSpec], title: &str) -> Vec<u8> {
    let mut doc = document(pages);
    let info = doc.add_object(dictionary! { "Title" => Object::string_literal(title) });
    doc.trailer.set("Info", info);
    bytes_of(doc)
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
