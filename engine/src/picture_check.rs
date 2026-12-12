//! The checks a picture passes before it is stored and again when it is loaded (change `ai-illustrations`, task I1).
//!
//! Two styles of picture can be part of a deck:
//! - an illustration, a drawing kept as SVG that passed the allow-list below;
//! - a realistic picture, a JPEG of at most 1280x720 pixels and 512 KiB (the limits of a kept screen frame).
//!
//! Both checks are pure: bytes in, a verdict out. Neither repairs anything. A picture that fails is refused
//! whole and never stored or shown. The engine has no image library and no XML library and takes none, so the
//! drawing is read by a small strict reader written for this one job. The reader accepts a narrow grammar
//! and refuses everything else, so what it cannot understand is never shown.
//!
//! The illustration allow-list.
//! - Elements: `svg` (the root, once), `g`, `defs`, `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`,
//!   `polygon`, `linearGradient`, `radialGradient`, `stop`, `clipPath`, `mask`. Case counts. Which element may
//!   stand inside which is fixed: shapes and `stop` hold nothing, a gradient holds only `stop`.
//! - Attributes: a fixed list for each element (`own_attributes`, `PAINTING`), each with a typed value: a
//!   number, a paint, a path, a list of points, a transform, an id, a choice from a fixed list, or a reference
//!   of the form `url(#id)` that names an element of the same drawing. No `style`, `class`, `href` or
//!   `xlink:href` attribute exists in the list, so a drawing that has one is refused.
//! - Text is whitespace only. Comments are allowed when they are short and hold no markup. A document type,
//!   an entity, a CDATA section, a processing instruction and an XML declaration are refused.
//! - Caps: 256 KiB, 2000 elements, 16 levels, 200 references (an element has at most 23 attributes, because
//!   the list has no more). The root must declare the SVG namespace and `viewBox="0 0 1280 720"`.
//!
//! `text`, `tspan`, `script`, `style`, `foreignObject`, `image`, `use`, `a`, `filter` and every other name are
//! not in the list, so they are refused as elements. `clipPath` and `mask` stay in the list because they take
//! only the same local reference as a gradient does and bring no other syntax.

use std::collections::HashMap;

use crate::screen_frames::{MAX_HEIGHT, MAX_KEPT_FRAME_BYTES, MAX_WIDTH};

/// The most bytes of one illustration.
pub const MAX_SVG_BYTES: usize = 256 * 1024;
/// The most elements of one illustration. A drawing of the probe (three drawings made by the model) has 40 to 120.
pub const MAX_ELEMENTS: usize = 2000;
/// The deepest nesting of elements.
pub const MAX_DEPTH: usize = 16;
/// The most `url(#id)` references in one illustration.
pub const MAX_REFERENCES: usize = 200;
/// The most characters of one comment.
pub const MAX_COMMENT: usize = 300;
/// The one view box an illustration may declare: the slide's picture is a 16:9 picture.
pub const VIEW_BOX: [f64; 4] = [0.0, 0.0, 1280.0, 720.0];

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

/// Why a picture is refused. The text of an error never says more than this code: a refused picture came
/// from a model and may hold anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// More bytes than the cap of its style.
    TooBig,
    /// A JPEG that the marker check does not accept.
    NotJpeg,
    /// A JPEG with more pixels than 1280x720.
    TooLarge,
    /// The document is not well formed, or not UTF-8, or has a control character.
    NotWellFormed,
    /// A document type, entity, CDATA section, processing instruction, XML declaration or a comment with markup.
    MarkupNotAllowed,
    /// Text that is not white space.
    TextNotAllowed,
    /// An element that is not in the list, or that is not allowed at that place.
    ElementNotAllowed,
    /// An attribute that is not in the list for its element.
    AttributeNotAllowed,
    /// A value of the wrong form for its attribute.
    ValueNotAllowed,
    /// A `url(...)` that is not `url(#id)` where it is allowed.
    ReferenceNotAllowed,
    /// A `url(#id)` that names nothing, or an element of the wrong kind.
    ReferenceMissing,
    /// Two elements with the same id.
    DuplicateId,
    /// The root does not declare the SVG namespace.
    Namespace,
    /// The root has no `viewBox`, or not `0 0 1280 720`.
    ViewBox,
    /// More elements or references than the caps.
    TooMany,
    /// Elements nested deeper than the cap.
    TooDeep,
    /// What a picture service sent is not a PNG or a JPEG that is whole: it is empty, of another kind, cut or damaged.
    NotPicture,
    /// A picture of a service with a side under 256 pixels.
    TooSmall,
}

impl Fault {
    pub fn code(self) -> &'static str {
        match self {
            Fault::TooBig => "too_big",
            Fault::NotJpeg => "not_jpeg",
            Fault::TooLarge => "too_large",
            Fault::NotWellFormed => "not_well_formed",
            Fault::MarkupNotAllowed => "markup_not_allowed",
            Fault::TextNotAllowed => "text_not_allowed",
            Fault::ElementNotAllowed => "element_not_allowed",
            Fault::AttributeNotAllowed => "attribute_not_allowed",
            Fault::ValueNotAllowed => "value_not_allowed",
            Fault::ReferenceNotAllowed => "reference_not_allowed",
            Fault::ReferenceMissing => "reference_missing",
            Fault::DuplicateId => "duplicate_id",
            Fault::Namespace => "namespace",
            Fault::ViewBox => "view_box",
            Fault::TooMany => "too_many",
            Fault::TooDeep => "too_deep",
            Fault::NotPicture => "not_a_picture",
            Fault::TooSmall => "too_small",
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// JPEG
// ---------------------------------------------------------------------------------------------------------

/// The size of a JPEG, read from its markers: the file starts with SOI, ends with EOI, and a frame header
/// (baseline, extended or progressive) comes before the scan. The check does not decode a picture. The caps
/// are arguments, so a screen frame and a realistic picture share this one reader.
pub fn jpeg_dimensions(bytes: &[u8], max_bytes: usize, max_width: u32, max_height: u32) -> Result<(u32, u32), Fault> {
    if bytes.len() > max_bytes {
        return Err(Fault::TooBig);
    }
    if bytes.len() < 4 || bytes[..2] != [0xFF, 0xD8] || bytes[bytes.len() - 2..] != [0xFF, 0xD9] {
        return Err(Fault::NotJpeg);
    }
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            return Err(Fault::NotJpeg);
        }
        let marker = bytes[at + 1];
        match marker {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD7 => at += 2,
            0xD8 | 0xD9 | 0xDA => return Err(Fault::NotJpeg),
            _ => {
                let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
                if length < 2 || at + 2 + length > bytes.len() {
                    return Err(Fault::NotJpeg);
                }
                if matches!(marker, 0xC0..=0xC2) {
                    if length < 8 || bytes[at + 4] != 8 {
                        return Err(Fault::NotJpeg);
                    }
                    let height = u32::from(u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]));
                    let width = u32::from(u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]));
                    return if width == 0 || height == 0 || width > max_width || height > max_height {
                        Err(Fault::TooLarge)
                    } else {
                        Ok((width, height))
                    };
                }
                at += 2 + length;
            }
        }
    }
    Err(Fault::NotJpeg)
}

/// The check of a realistic picture: the limits of a kept screen frame.
pub fn check_jpeg(bytes: &[u8]) -> Result<(u32, u32), Fault> {
    jpeg_dimensions(bytes, MAX_KEPT_FRAME_BYTES, MAX_WIDTH, MAX_HEIGHT)
}

// ---------------------------------------------------------------------------------------------------------
// The picture that a service makes (part B of change `local-sources-r2`)
// ---------------------------------------------------------------------------------------------------------

/// The most bytes of a picture that a service sends.
pub const MAX_SERVICE_PICTURE_BYTES: usize = 10 * 1024 * 1024;
/// The fewest pixels on each side of a picture that a service sends.
pub const MIN_SERVICE_PICTURE_SIDE: u32 = 256;
/// The most pixels on a side: a limit of sanity, so that no decoder is asked to open a picture of absurd size.
pub const MAX_SERVICE_PICTURE_SIDE: u32 = 16384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureFormat {
    Png,
    Jpeg,
}

/// What the check found out about a picture that passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServicePicture {
    pub format: PictureFormat,
    pub width: u32,
    pub height: u32,
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (index, entry) in table.iter_mut().enumerate() {
        let mut value = index as u32;
        for _ in 0..8 {
            value = if value & 1 == 1 { (value >> 1) ^ 0xEDB8_8320 } else { value >> 1 };
        }
        *entry = value;
    }
    !bytes.iter().fold(0xFFFF_FFFFu32, |crc, &byte| table[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8))
}

/// The size of a PNG, read from its chunks. The file starts with the PNG signature; the first chunk is the header
/// (`IHDR`, 13 bytes); every chunk is whole and its CRC fits; at least one data chunk (`IDAT`) comes before the last
/// chunk, which is `IEND` and ends the file. The data is not decoded.
fn png_dimensions(bytes: &[u8]) -> Result<(u32, u32), Fault> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < SIGNATURE.len() || bytes[..8] != SIGNATURE {
        return Err(Fault::NotPicture);
    }
    let (mut at, mut size, mut data_seen) = (8usize, None, false);
    loop {
        let Some(head) = bytes.get(at..at + 8) else { return Err(Fault::NotPicture) };
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        let end = at.checked_add(12).and_then(|value| value.checked_add(length)).ok_or(Fault::NotPicture)?;
        if end > bytes.len() {
            return Err(Fault::NotPicture);
        }
        let covered = &bytes[at + 4..at + 8 + length];
        let stored = u32::from_be_bytes([bytes[end - 4], bytes[end - 3], bytes[end - 2], bytes[end - 1]]);
        if crc32(covered) != stored {
            return Err(Fault::NotPicture);
        }
        match (size, kind) {
            (None, b"IHDR") if length == 13 => {
                let data = &bytes[at + 8..at + 21];
                size = Some((u32::from_be_bytes([data[0], data[1], data[2], data[3]]), u32::from_be_bytes([data[4], data[5], data[6], data[7]])));
            }
            (None, _) => return Err(Fault::NotPicture),
            (Some(_), b"IDAT") => data_seen = true,
            (Some(found), b"IEND") => return if data_seen && length == 0 && end == bytes.len() { Ok(found) } else { Err(Fault::NotPicture) },
            (Some(_), _) => {}
        }
        at = end;
    }
}

/// The check of a picture that a service sent (Codex, Gemini, an OpenAI-compatible service): a real PNG or JPEG, not
/// empty, at most 10 MB, and at least 256 pixels on each side. The check reads the structure of the file and does not
/// decode it. A picture that fails is refused whole and never stored.
pub fn check_service_picture(bytes: &[u8]) -> Result<ServicePicture, Fault> {
    if bytes.len() > MAX_SERVICE_PICTURE_BYTES {
        return Err(Fault::TooBig);
    }
    let (format, (width, height)) = if bytes.starts_with(&[0xFF, 0xD8]) {
        let size = jpeg_dimensions(bytes, MAX_SERVICE_PICTURE_BYTES, MAX_SERVICE_PICTURE_SIDE, MAX_SERVICE_PICTURE_SIDE)
            .map_err(|fault| if fault == Fault::NotJpeg { Fault::NotPicture } else { fault })?;
        (PictureFormat::Jpeg, size)
    } else {
        (PictureFormat::Png, png_dimensions(bytes)?)
    };
    if width > MAX_SERVICE_PICTURE_SIDE || height > MAX_SERVICE_PICTURE_SIDE {
        return Err(Fault::TooLarge);
    }
    if width < MIN_SERVICE_PICTURE_SIDE || height < MIN_SERVICE_PICTURE_SIDE {
        return Err(Fault::TooSmall);
    }
    Ok(ServicePicture { format, width, height })
}

// ---------------------------------------------------------------------------------------------------------
// SVG
// ---------------------------------------------------------------------------------------------------------

const ELEMENTS: [&str; 15] = [
    "svg", "g", "defs", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "linearGradient",
    "radialGradient", "stop", "clipPath", "mask",
];

/// The elements that may stand inside an element.
fn children(element: &str) -> &'static [&'static str] {
    const GRAPHICS: [&str; 13] = [
        "g", "defs", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "linearGradient",
        "radialGradient", "clipPath", "mask",
    ];
    match element {
        "svg" | "g" | "defs" | "clipPath" | "mask" => &GRAPHICS,
        "linearGradient" | "radialGradient" => &["stop"],
        _ => &[],
    }
}

/// The attributes an element has of its own.
fn own_attributes(element: &str) -> &'static [&'static str] {
    match element {
        "svg" => &["id", "xmlns", "xmlns:xlink", "version", "viewBox", "width", "height"],
        "g" | "defs" => &["id"],
        "path" => &["id", "d"],
        "rect" => &["id", "x", "y", "width", "height", "rx", "ry"],
        "circle" => &["id", "cx", "cy", "r"],
        "ellipse" => &["id", "cx", "cy", "rx", "ry"],
        "line" => &["id", "x1", "y1", "x2", "y2"],
        "polyline" | "polygon" => &["id", "points"],
        "linearGradient" => &["id", "x1", "y1", "x2", "y2", "gradientUnits", "gradientTransform", "spreadMethod"],
        "radialGradient" => {
            &["id", "cx", "cy", "r", "fx", "fy", "fr", "gradientUnits", "gradientTransform", "spreadMethod"]
        }
        "stop" => &["id", "offset", "stop-color", "stop-opacity"],
        "clipPath" => &["id", "clipPathUnits", "transform", "clip-path"],
        "mask" => &["id", "maskUnits", "maskContentUnits", "x", "y", "width", "height"],
        _ => &[],
    }
}

/// The painting attributes of the elements that draw (and of the groups that hold them).
const PAINTING: [&str; 16] = [
    "fill", "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-opacity", "stroke-linecap",
    "stroke-linejoin", "stroke-miterlimit", "stroke-dasharray", "stroke-dashoffset", "opacity", "transform",
    "clip-path", "clip-rule", "mask",
];

fn paints(element: &str) -> bool {
    matches!(
        element,
        "svg" | "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
    )
}

/// The form a value of an attribute has.
#[derive(Clone, Copy)]
enum Kind {
    Id,
    Length,
    Number,
    Paint,
    Reference,
    Choice(&'static [&'static str]),
    Path,
    Points,
    Transform,
    Dashes,
}

fn kind(attribute: &str) -> Option<Kind> {
    Some(match attribute {
        "id" => Kind::Id,
        "x" | "y" | "width" | "height" | "rx" | "ry" | "cx" | "cy" | "r" | "x1" | "y1" | "x2" | "y2" | "fx"
        | "fy" | "fr" | "offset" | "stroke-width" | "stroke-miterlimit" | "stroke-dashoffset" => Kind::Length,
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" => Kind::Number,
        "fill" | "stroke" | "stop-color" => Kind::Paint,
        "clip-path" | "mask" => Kind::Reference,
        "stroke-linecap" => Kind::Choice(&["butt", "round", "square"]),
        "stroke-linejoin" => Kind::Choice(&["miter", "round", "bevel", "arcs", "miter-clip"]),
        "fill-rule" | "clip-rule" => Kind::Choice(&["nonzero", "evenodd"]),
        "gradientUnits" | "clipPathUnits" | "maskUnits" | "maskContentUnits" => {
            Kind::Choice(&["userSpaceOnUse", "objectBoundingBox"])
        }
        "spreadMethod" => Kind::Choice(&["pad", "reflect", "repeat"]),
        "d" => Kind::Path,
        "points" => Kind::Points,
        "transform" | "gradientTransform" => Kind::Transform,
        "stroke-dasharray" => Kind::Dashes,
        _ => return None,
    })
}

/// The element a `url(#id)` of an attribute must name.
fn target_of(attribute: &str, element: &str) -> bool {
    match attribute {
        "fill" | "stroke" => matches!(element, "linearGradient" | "radialGradient"),
        "clip-path" => element == "clipPath",
        "mask" => element == "mask",
        _ => false,
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn rest(&self) -> &'a [u8] {
        &self.bytes[self.at..]
    }

    /// Skips white space and says whether there was any.
    fn skip_space(&mut self) -> bool {
        let start = self.at;
        while self.peek().map_or(false, is_space) {
            self.at += 1;
        }
        self.at > start
    }

    /// An ASCII name. Names of elements and attributes are never anything else.
    fn name(&mut self) -> Option<&'a str> {
        let start = self.at;
        if !matches!(self.peek(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_' | b':')) {
            return None;
        }
        while matches!(self.peek(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b':' | b'.' | b'-')) {
            self.at += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.at]).ok()
    }
}

/// What a check found out about a drawing that passed: its size, for the tests and for a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SvgFacts {
    pub elements: usize,
    pub references: usize,
}

/// Checks an illustration. See the module text for the list; the check refuses whole and never repairs.
pub fn check_svg(bytes: &[u8]) -> Result<SvgFacts, Fault> {
    if bytes.len() > MAX_SVG_BYTES {
        return Err(Fault::TooBig);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Fault::NotWellFormed)?;
    if text.chars().any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r')) {
        return Err(Fault::NotWellFormed);
    }
    let mut reader = Reader { bytes, at: 0 };
    let mut open: Vec<&'static str> = Vec::new();
    let mut seen_root = false;
    let mut elements = 0usize;
    let mut ids: HashMap<String, &'static str> = HashMap::new();
    let mut references: Vec<(String, String)> = Vec::new();
    let mut namespace = false;
    let mut view_box = false;
    loop {
        reader.skip_space();
        let Some(byte) = reader.peek() else { break };
        if byte != b'<' {
            // Not markup: text. Nothing of an illustration is text.
            return Err(if open.is_empty() { Fault::NotWellFormed } else { Fault::TextNotAllowed });
        }
        let rest = reader.rest();
        if rest.starts_with(b"<!--") {
            comment(&mut reader)?;
            continue;
        }
        if rest.starts_with(b"<!") || rest.starts_with(b"<?") {
            return Err(Fault::MarkupNotAllowed);
        }
        if rest.starts_with(b"</") {
            reader.at += 2;
            let name = reader.name().ok_or(Fault::NotWellFormed)?;
            reader.skip_space();
            if reader.peek() != Some(b'>') {
                return Err(Fault::NotWellFormed);
            }
            reader.at += 1;
            match open.pop() {
                Some(top) if top == name => continue,
                _ => return Err(Fault::NotWellFormed),
            }
        }
        // A start tag.
        reader.at += 1;
        let name = reader.name().ok_or(Fault::NotWellFormed)?;
        let Some(element) = ELEMENTS.iter().copied().find(|known| *known == name) else {
            return Err(Fault::ElementNotAllowed);
        };
        match open.last() {
            None => {
                if seen_root {
                    return Err(Fault::NotWellFormed);
                }
                if element != "svg" {
                    return Err(Fault::ElementNotAllowed);
                }
                seen_root = true;
            }
            Some(parent) => {
                if !children(parent).contains(&element) {
                    return Err(Fault::ElementNotAllowed);
                }
            }
        }
        elements += 1;
        if elements > MAX_ELEMENTS {
            return Err(Fault::TooMany);
        }
        let is_root = open.is_empty();
        let mut seen: Vec<&str> = Vec::new();
        let empty = loop {
            let spaced = reader.skip_space();
            match reader.peek() {
                Some(b'>') => {
                    reader.at += 1;
                    break false;
                }
                Some(b'/') => {
                    if reader.rest().starts_with(b"/>") {
                        reader.at += 2;
                        break true;
                    }
                    return Err(Fault::NotWellFormed);
                }
                None => return Err(Fault::NotWellFormed),
                _ => {}
            }
            if !spaced {
                return Err(Fault::NotWellFormed);
            }
            let attribute = reader.name().ok_or(Fault::NotWellFormed)?;
            reader.skip_space();
            if reader.peek() != Some(b'=') {
                return Err(Fault::NotWellFormed);
            }
            reader.at += 1;
            reader.skip_space();
            let quote = match reader.peek() {
                Some(quote @ (b'"' | b'\'')) => quote,
                _ => return Err(Fault::NotWellFormed),
            };
            reader.at += 1;
            let start = reader.at;
            let Some(length) = reader.rest().iter().position(|byte| *byte == quote) else {
                return Err(Fault::NotWellFormed);
            };
            let value = std::str::from_utf8(&reader.bytes[start..start + length]).map_err(|_| Fault::NotWellFormed)?;
            reader.at = start + length + 1;
            if value.contains('<') || seen.contains(&attribute) {
                return Err(Fault::NotWellFormed);
            }
            seen.push(attribute);
            if !(own_attributes(element).contains(&attribute) || (paints(element) && PAINTING.contains(&attribute))) {
                return Err(Fault::AttributeNotAllowed);
            }
            match attribute {
                "xmlns" => {
                    if value != SVG_NAMESPACE {
                        return Err(Fault::Namespace);
                    }
                    namespace = true;
                }
                "xmlns:xlink" => {
                    if value != XLINK_NAMESPACE {
                        return Err(Fault::Namespace);
                    }
                }
                "version" => {
                    if !matches!(value, "1.0" | "1.1") {
                        return Err(Fault::ValueNotAllowed);
                    }
                }
                "viewBox" => {
                    if !is_view_box(value) {
                        return Err(Fault::ViewBox);
                    }
                    view_box = true;
                }
                "width" | "height" if is_root => {
                    if value != if attribute == "width" { "1280" } else { "720" } {
                        return Err(Fault::ValueNotAllowed);
                    }
                }
                _ => {
                    let kind = kind(attribute).ok_or(Fault::AttributeNotAllowed)?;
                    if let Some(reference) = check_value(attribute, kind, value)? {
                        references.push((attribute.to_string(), reference));
                    }
                    if attribute == "id" {
                        if ids.insert(value.to_string(), element).is_some() {
                            return Err(Fault::DuplicateId);
                        }
                    }
                }
            }
        };
        if !empty {
            if open.len() >= MAX_DEPTH {
                return Err(Fault::TooDeep);
            }
            open.push(element);
        }
    }
    if !open.is_empty() || !seen_root {
        return Err(Fault::NotWellFormed);
    }
    if !namespace {
        return Err(Fault::Namespace);
    }
    if !view_box {
        return Err(Fault::ViewBox);
    }
    if references.len() > MAX_REFERENCES {
        return Err(Fault::TooMany);
    }
    for (attribute, id) in &references {
        match ids.get(id) {
            Some(element) if target_of(attribute, element) => {}
            _ => return Err(Fault::ReferenceMissing),
        }
    }
    Ok(SvgFacts { elements, references: references.len() })
}

/// A comment: short, no markup, no `--` inside, and it does not end in `-`.
fn comment(reader: &mut Reader) -> Result<(), Fault> {
    let start = reader.at + 4;
    let rest = &reader.bytes[start..];
    let Some(length) = rest.windows(3).position(|window| window == b"-->") else {
        return Err(Fault::NotWellFormed);
    };
    let body = std::str::from_utf8(&rest[..length]).map_err(|_| Fault::NotWellFormed)?;
    if body.chars().count() > MAX_COMMENT
        || body.contains(['<', '>', '&'])
        || body.contains("--")
        || body.ends_with('-')
    {
        return Err(Fault::MarkupNotAllowed);
    }
    reader.at = start + length + 3;
    Ok(())
}

fn is_view_box(value: &str) -> bool {
    let numbers: Vec<f64> = value
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse::<f64>().unwrap_or(f64::NAN))
        .collect();
    numbers == VIEW_BOX
}

/// The text of `url(#id)`: its id, or `None` when the value has another form.
fn local_reference(value: &str) -> Option<&str> {
    let id = value.trim().strip_prefix("url(#")?.strip_suffix(')')?;
    is_id(id).then_some(id)
}

/// The grammar of an id of a drawing.
pub fn is_id(id: &str) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some('A'..='Z' | 'a'..='z'))
        && id.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Says whether the value holds `url` followed by `(` (white space between them does not hide it).
fn mentions_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("url") {
        let after = from + found + 3;
        if lower[after..].trim_start().starts_with('(') {
            return true;
        }
        from = after;
    }
    false
}

/// The length of the number at the start of `text` (sign, digits, a point, an exponent), 0 if there is none.
fn number_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut at = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        at += 1;
    }
    let digits = |from: usize| bytes[from..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    let whole = digits(at);
    at += whole;
    let mut fraction = 0;
    if bytes.get(at) == Some(&b'.') {
        fraction = digits(at + 1);
        at += 1 + fraction;
    }
    if whole + fraction == 0 {
        return 0;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let mut exponent = at + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let count = digits(exponent);
        if count > 0 {
            at = exponent + count;
        }
    }
    at
}

fn is_number(text: &str, units: &[&str]) -> bool {
    let length = number_length(text);
    length > 0 && units.contains(&&text[length..])
}

fn only(value: &str, allowed: impl Fn(char) -> bool) -> bool {
    !value.trim().is_empty() && value.chars().all(allowed)
}

/// Checks the value of an attribute. Gives the id of a `url(#id)` reference when the value is one.
fn check_value(attribute: &str, kind: Kind, value: &str) -> Result<Option<String>, Fault> {
    // One character set for every value of a drawing: printable ASCII and white space, with no quote, no
    // markup, no entity and no backslash (so no CSS escape, which could hide a word).
    if !value
        .bytes()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x21..=0x7E) && !matches!(byte, b'"' | b'\'' | b'<' | b'>' | b'&' | b'\\'))
    {
        return Err(Fault::ValueNotAllowed);
    }
    let reference_allowed = matches!(kind, Kind::Reference) || (matches!(kind, Kind::Paint) && attribute != "stop-color");
    if mentions_url(value) {
        if !reference_allowed {
            return Err(Fault::ReferenceNotAllowed);
        }
        return match local_reference(value) {
            Some(id) => Ok(Some(id.to_string())),
            None => Err(Fault::ReferenceNotAllowed),
        };
    }
    let trimmed = value.trim();
    let good = match kind {
        Kind::Id => is_id(value),
        Kind::Length => is_number(trimmed, &["", "px", "%"]),
        Kind::Number => is_number(trimmed, &["", "%"]),
        Kind::Paint => is_paint(trimmed),
        Kind::Reference => trimmed == "none",
        Kind::Choice(allowed) => allowed.contains(&value),
        Kind::Path => only(value, |c| {
            c.is_ascii_digit() || "MmLlHhVvCcSsQqTtAaZz .,+-eE\t\r\n".contains(c)
        }),
        Kind::Points => only(value, |c| c.is_ascii_digit() || " .,+-eE\t\r\n".contains(c)),
        Kind::Transform => is_transform(value),
        Kind::Dashes => trimmed == "none" || only(value, |c| c.is_ascii_digit() || " .,+-eE%\t\r\n".contains(c)),
    };
    if good {
        Ok(None)
    } else {
        Err(Fault::ValueNotAllowed)
    }
}

fn is_paint(value: &str) -> bool {
    if matches!(value, "none" | "currentColor" | "transparent") {
        return true;
    }
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    for function in ["rgb", "rgba", "hsl", "hsla"] {
        if let Some(inner) = value.strip_prefix(function).and_then(|rest| rest.strip_prefix('(')).and_then(|rest| rest.strip_suffix(')')) {
            return only(inner, |c| c.is_ascii_digit() || " .,%+-/".contains(c));
        }
    }
    // A colour name: letters only.
    (3..=20).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphabetic())
}

/// A transform: calls of the six transform functions with numbers inside, nothing else.
fn is_transform(value: &str) -> bool {
    let mut rest = value.to_string();
    for name in ["translate", "rotate", "scale", "skewX", "skewY", "matrix"] {
        rest = rest.replace(name, "");
    }
    only(&rest, |c| c.is_ascii_digit() || " .,+-eE()\t\r\n".contains(c))
        && value.matches('(').count() == value.matches(')').count()
        && value.matches('(').count() > 0
}

#[cfg(test)]
mod tests;
