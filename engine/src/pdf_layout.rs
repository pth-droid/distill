//! The reading of a PDF by the place, the size and the font of its letters (change `paper-profile`, task T1).
//!
//! Two halves. The child process (`pdf_text::pages_of`) turns the letters of a page into printed lines (`page_of`,
//! `lines_of`) and sends the lines, not the letters, so its answer stays small. The engine then reads the lines of the
//! whole document (`read`): it takes out the running header and footer, text at an angle and a second text layer, and
//! joins the lines into paragraphs, also over the end of a column or of a page.
//!
//! Nothing is fixed for one journal: a line is compared with the other lines of the same document. Nothing is lost
//! without a trace: what is taken out stands in a list, and `read` compares the letters and digits of every page
//! with the text that PDFium gives for it. A page that does not match is left to the rule of `pdf_text` (lines by their
//! length).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{json, Value};

#[path = "pdf_layout/drawn_sign.rs"]
mod drawn_sign;

/// The mark that a line ends with a hyphen that may only divide a word. It never reaches the text of a passage.
const DIVIDED: char = '\u{2}';
/// The most fonts of a document that are told apart.
const MAX_FONTS: usize = 4000;
/// A page with more letters than this is left to the old rule (a full page of a paper has about 6,000).
const MAX_LETTERS: usize = 100_000;
/// How often the document is read again without the pages that failed the check.
const MAX_ROUNDS: usize = 5;
/// A page is drawn (to see which letters can be seen) while there is more time left than this.
const PICTURE_TIME: std::time::Duration = std::time::Duration::from_secs(20);
/// Colours that differ by no more than this (of 255) look the same.
const FAINT: u8 = 12;
/// Between the cells of a table row, as for a Word table.
const CELL: &str = " | ";
/// What PDFium gives for a sign that the file cannot name. A reader of the page sees the sign ("≥4 cups" without it says "4
/// cups"), so it stays in the text as this one.
const UNNAMED: char = '\u{FFFD}';
/// The signs that get their name from their shape.
const NAMED: [char; 2] = ['≥', '≤'];
/// More signs without a name after each other are text in a font that cannot be read: one of them stands for all.
const UNNAMED_RUN: usize = 3;
/// How many signs of one page are looked at for a name: each one is drawn.
const NAMES: usize = 100;

// ---------------------------------------------------------------------------------------------------------------
// The child's half: letters become lines
// ---------------------------------------------------------------------------------------------------------------

/// One letter of a page, as PDFium gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub ch: char,
    /// The left and the right side of its box, and its baseline, in points from the bottom left.
    pub left: f32,
    pub right: f32,
    pub base: f32,
    pub size: f32,
    pub font: usize,
    /// In quarter turns (0 to 3), or `None` for another angle.
    pub turn: Option<u8>,
    /// A space or a line end that PDFium added.
    pub added: bool,
    /// A reader of the page cannot see it.
    pub hidden: bool,
}

/// One printed line, or one row of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// One cell for an ordinary line.
    pub cells: Vec<String>,
    pub left: f32,
    pub right: f32,
    pub base: f32,
    pub size: f32,
    /// The font of most of its letters, and whether nearly all of them have it.
    pub font: usize,
    pub pure: bool,
    /// All fonts of its letters and digits.
    pub fonts: Vec<usize>,
    /// The width of its first word: whether it would have fitted on the line before.
    pub first_word: f32,
    /// Letters that were written as a sign: a raised `o` that is a degree sign.
    pub as_sign: String,
}

impl Line {
    pub fn text(&self) -> String {
        self.cells.join(CELL)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub lines: Vec<Line>,
    /// Text at another angle than the page (a stamp in the margin, the label of an axis).
    pub turned: Vec<String>,
    /// Text that a reader of the page cannot see.
    pub hidden: Vec<String>,
    /// The text of the page without the hidden part, when there is one: what the old rule reads.
    pub visible: Option<String>,
    /// How the lines stand on the page, in quarter turns as PDFium gives them. Width, height and lines are those of the
    /// page held so that the lines stand upright.
    pub turn: u8,
    /// Text at another quarter turn that is more than a label (a table printed sideways): a page of its own lines.
    pub sides: Vec<Page>,
    /// What became of each sign of the page that the file cannot name, in the order of the file: the sign itself, or a space
    /// when it was taken out.
    pub signs: String,
    /// Where the part of the sheet that the page shows begins: from the left and from the foot of the sheet. The places of the
    /// lines count from there.
    pub start: [f32; 2],
}

/// A font of the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    pub name: String,
    pub bold: bool,
}

/// An entry of the outline of the file, as it is written there (it can point to a wrong place).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub level: usize,
    pub page: Option<usize>,
}

/// The lines of a document. A page is `None` when the child gave no lines for it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub fonts: Vec<Font>,
    pub pages: Vec<Option<Page>>,
    pub outline: Vec<Entry>,
}

/// The names of the fonts of a document, each once.
#[derive(Debug, Default)]
pub struct Fonts {
    pub list: Vec<Font>,
    places: HashMap<String, usize>,
}

impl Fonts {
    /// The parts that a file cuts a font into (`ABCDEF+Times-Bold`, `AdvOTdd63dae3+fb`) are one font.
    fn place(&mut self, name: String) -> usize {
        let name = match name.split_once('+') {
            Some((tag, rest)) if tag.len() == 6 && tag.chars().all(|ch| ch.is_ascii_uppercase()) => rest.split('+').next().unwrap_or(rest).to_string(),
            Some((first, _)) if !first.is_empty() => first.to_string(),
            _ => name,
        };
        let name: String = name.chars().take(100).collect();
        if let Some(place) = self.places.get(&name) {
            return *place;
        }
        // No honest file has so many fonts; the list of names must not grow with every letter.
        if self.list.len() >= MAX_FONTS {
            return 0;
        }
        let lower = name.to_lowercase();
        let bold = ["bold", "black", "heavy"].iter().any(|word| lower.contains(word)) || name.ends_with(".B");
        self.list.push(Font { name: name.clone(), bold });
        self.places.insert(name, self.list.len() - 1);
        self.list.len() - 1
    }

    /// `[[name, bold], ...]`, as `Layout::from_answer` reads it.
    pub fn to_value(&self) -> Value {
        self.list.iter().map(|font| json!([font.name, font.bold])).collect()
    }
}

/// The part of the sheet that the page shows, as places on the sheet. It can begin anywhere, and it does not turn with the
/// page (`page_size` of PDFium begins at zero and turns).
pub fn shown_part(page: &pdfium_render::prelude::PdfPage) -> pdfium_render::prelude::PdfRect {
    page.boundaries().bounding().map(|part| part.bounds).unwrap_or_else(|_| page.page_size())
}

/// The page as it is drawn, without drawing it: where a place on the sheet comes to stand. This way knows nothing of
/// `shown_part`, so the check of the letters sees when one of the two is wrong.
struct Drawing {
    map: [[f32; 3]; 2],
    size: [f32; 2],
}

impl Drawing {
    fn of(page: &pdfium_render::prelude::PdfPage) -> Option<Drawing> {
        use pdfium_render::prelude::{PdfPoints, PdfRenderConfig};
        let size = [page.width().value, page.height().value];
        // PDFium answers in whole points of the picture: a picture a hundred times as large, and places far apart.
        const LARGE: f32 = 100.0;
        const FAR: f32 = 1000.0;
        let config = PdfRenderConfig::new().set_target_width((size[0] * LARGE) as i32);
        let at = |x: f32, y: f32| page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &config).ok().map(|(x, y)| [x as f32 / LARGE, y as f32 / LARGE]);
        let (zero, right, up) = (at(0.0, 0.0)?, at(FAR, 0.0)?, at(0.0, FAR)?);
        Some(Drawing { map: [0, 1].map(|axis| [zero[axis], (right[axis] - zero[axis]) / FAR, (up[axis] - zero[axis]) / FAR]), size })
    }

    /// Whether a part of the box is on the drawn page.
    fn shows(&self, bounds: &pdfium_render::prelude::PdfRect) -> bool {
        (0..2).all(|axis| {
            let at = |x: f32, y: f32| self.map[axis][0] + self.map[axis][1] * x + self.map[axis][2] * y;
            let (one, other) = (at(bounds.left().value, bounds.bottom().value), at(bounds.right().value, bounds.top().value));
            one.min(other) < self.size[axis] && one.max(other) > 0.0
        })
    }
}

/// The lines of one page. `None` when the time is over.
pub fn page_of(page: &pdfium_render::prelude::PdfPage, fonts: &mut Fonts, until: std::time::Instant) -> Option<Page> {
    let text = page.text().ok()?;
    let picture = Picture::of(page, page.width().value, page.height().value, until);
    let (part, drawing) = (shown_part(page), Drawing::of(page)?);
    let start = [part.left().value, part.bottom().value];
    let (width, height) = (part.width().value, part.height().value);
    let mut glyphs = Vec::new();
    // For each letter that is not a space: whether the drawn page shows anything at its place, when that is known.
    let mut inks: Vec<Ink> = Vec::new();
    let mut run = (0, None);
    // The signs without a name that the drawn page shows: where each one stands.
    let mut marks: HashMap<usize, (pdfium_render::prelude::PdfRect, Option<u8>)> = HashMap::new();
    for (index, letter) in text.chars().iter().enumerate() {
        if index > MAX_LETTERS || (index % 256 == 0 && std::time::Instant::now() > until) {
            return None;
        }
        let ch = match letter.unicode_value() {
            // The signs that PDFium puts in the place of a hyphen at the end of a line.
            0x2 | 0xAD | 0xFFFE | 0xFFFF => DIVIDED,
            code => char::from_u32(code).unwrap_or('\0'),
        };
        let added = letter.is_generated().unwrap_or(false);
        // From here on places count from the start of the part that the page shows.
        let (left, right) = letter.loose_bounds().map(|bounds| (bounds.left().value - start[0], bounds.right().value - start[0])).unwrap_or((0.0, 0.0));
        // Letters outside of the page are not seen by a reader, and the plain text of PDFium does not have them.
        if !added && !letter.loose_bounds().is_ok_and(|bounds| drawing.shows(&bounds)) {
            continue;
        }
        let angle = letter.angle_degrees().unwrap_or(0.0).rem_euclid(360.0);
        let turn = (0..=4u8).find(|turn| (angle - f32::from(*turn) * 90.0).abs() < 3.0).map(|turn| turn % 4);
        let (x, y) = letter.origin().map(|(x, y)| (x.value - start[0], y.value - start[1])).unwrap_or((0.0, 0.0));
        let (low, high) = letter.loose_bounds().map(|bounds| (bounds.bottom().value - start[1], bounds.top().value - start[1])).unwrap_or((0.0, 0.0));
        // The box and the baseline as they are when the page is held so that the letter stands upright. PDFium gives 270
        // degrees for a line that runs up the page and 90 degrees for one that runs down.
        let (left, right, base) = match turn {
            Some(1) => (height - high, height - low, x),
            Some(2) => (width - right, width - left, height - y),
            Some(3) => (low, high, width - x),
            _ => (left, right, y),
        };
        let size = match turn {
            Some(1 | 3) => letter.unscaled_font_size().value * letter.matrix().map(|matrix| matrix.c().hypot(matrix.d())).unwrap_or(1.0),
            _ => letter.scaled_font_size().value.abs(),
        };
        if !added && !ch.is_whitespace() {
            let ink = picture.as_ref().filter(|_| ch.is_alphanumeric()).and_then(|picture| letter.tight_bounds().ok().and_then(|bounds| picture.has_ink(&bounds)));
            if let (UNNAMED, Some(picture), Ok(bounds)) = (ch, &picture, letter.tight_bounds()) {
                if picture.has_ink(&bounds) == Some(true) {
                    marks.insert(glyphs.len(), (bounds, turn));
                }
            }
            let unseen = letter.render_mode().is_ok_and(|mode| mode == pdfium_render::prelude::PdfPageTextRenderMode::Invisible);
            let look = Some((fonts.place(letter.font_name()), base.round() as i32, turn, letter.fill_color().ok().map(|color| (color.red(), color.green(), color.blue(), color.alpha()))));
            if run.1 != look {
                run = (run.0 + 1, look);
            }
            inks.push(Ink { letter: glyphs.len(), ink, unseen, run: run.0 });
        }
        glyphs.push(Glyph { ch, left, right, base, size, font: if added { 0 } else { fonts.place(letter.font_name()) }, turn, added, hidden: false });
    }
    for index in hidden_letters(&inks) {
        glyphs[index].hidden = true;
    }
    let signs = signs_of(&mut glyphs, &marks, |(bounds, turn)| drawn_sign::name_of(page, bounds, *turn, until));
    // A page without letters (a scan) has no lines to send.
    glyphs.iter().any(|glyph| !glyph.ch.is_whitespace()).then(|| {
        let mut page = lines_of(&glyphs, width, height);
        if page.visible.is_none() && !signs.trim().is_empty() {
            page.visible = Some(glyphs.iter().map(|glyph| glyph.ch).collect());
        }
        page.sides.iter_mut().for_each(|side| side.start = start);
        Page { signs, start, ..page }
    })
}

/// Takes out the signs without a name that the page does not show (`shown` has the others, by the index of the letter), and all
/// but the first of a long run. The others get the name that `name` finds, for the first `NAMES` of them. Gives what became of
/// each one.
fn signs_of<T>(glyphs: &mut Vec<Glyph>, shown: &HashMap<usize, T>, name: impl Fn(&T) -> Option<char>) -> String {
    let without: Vec<bool> = glyphs.iter().map(|glyph| glyph.ch == UNNAMED).collect();
    let mut kept: Vec<bool> = glyphs.iter().enumerate().map(|(index, glyph)| !without[index] || glyph.hidden || shown.contains_key(&index)).collect();
    let mut single: Vec<usize> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    for index in 0..=glyphs.len() {
        match glyphs.get(index) {
            Some(glyph) if glyph.added || glyph.ch.is_whitespace() || !kept[index] => {}
            Some(glyph) if glyph.ch == UNNAMED && !glyph.hidden => run.push(index),
            _ => {
                if run.len() > UNNAMED_RUN {
                    run.iter().skip(1).for_each(|index| kept[*index] = false);
                    // The one that stands for all is as wide as all of them on the line, so that they leave no gap.
                    let line = |index: &&usize| glyphs[**index].turn == glyphs[run[0]].turn && (glyphs[**index].base - glyphs[run[0]].base).abs() < 0.1;
                    let right = run.iter().take_while(line).map(|index| glyphs[*index].right).fold(f32::MIN, f32::max);
                    glyphs[run[0]].right = right;
                } else {
                    single.extend(&run);
                }
                run.clear();
            }
        }
    }
    for index in single.into_iter().take(NAMES) {
        glyphs[index].ch = shown.get(&index).and_then(&name).unwrap_or(UNNAMED);
    }
    let signs = (0..glyphs.len()).filter(|index| without[*index]).map(|index| if kept[index] { glyphs[index].ch } else { ' ' }).collect();
    let mut kept = kept.iter();
    glyphs.retain(|_| *kept.next().unwrap_or(&true));
    signs
}

/// The page as it is drawn, small: to see whether a letter can be seen.
struct Picture {
    width: usize,
    height: usize,
    /// Four bytes for each point.
    points: Vec<u8>,
    /// From a place on the page to a point of the picture: `x = m[0] + m[1] * px + m[2] * py`, and the same for y.
    map: [[f32; 3]; 2],
}

impl Picture {
    /// `None` when there is too little time left or the page cannot be drawn.
    fn of(page: &pdfium_render::prelude::PdfPage, width: f32, height: f32, until: std::time::Instant) -> Option<Picture> {
        use pdfium_render::prelude::{PdfPoints, PdfRenderConfig};
        if until.saturating_duration_since(std::time::Instant::now()) < PICTURE_TIME || width < 1.0 || height < 1.0 {
            return None;
        }
        let config = PdfRenderConfig::new().set_target_width((width * 1.5).clamp(200.0, 1600.0) as i32).set_maximum_height(2400);
        let at = |x: f32, y: f32| page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &config).ok().map(|(x, y)| (x as f32, y as f32));
        let (zero, right, up) = (at(0.0, 0.0)?, at(width, 0.0)?, at(0.0, height)?);
        let map = [[zero.0, (right.0 - zero.0) / width, (up.0 - zero.0) / height], [zero.1, (right.1 - zero.1) / width, (up.1 - zero.1) / height]];
        let bitmap = page.render_with_config(&config).ok()?;
        let (width, height) = (bitmap.width() as usize, bitmap.height() as usize);
        let points = bitmap.as_rgba_bytes();
        (points.len() >= width * height * 4).then_some(Picture { width, height, points, map })
    }

    /// Whether something with the form of a letter stands in the box: the points change along a row and along a column. (A thin
    /// rule or the edge of a dark box changes in one direction only.) `None` for a box without a size or outside the picture.
    fn has_ink(&self, bounds: &pdfium_render::prelude::PdfRect) -> Option<bool> {
        let point = |x: f32, y: f32| [0, 1].map(|axis| self.map[axis][0] + self.map[axis][1] * x + self.map[axis][2] * y);
        let (one, other) = (point(bounds.left().value, bounds.bottom().value), point(bounds.right().value, bounds.top().value));
        if !one.iter().chain(&other).all(|value| value.is_finite()) || (one[0] - other[0]).abs() < 0.3 || (one[1] - other[1]).abs() < 0.3 {
            return None;
        }
        let span = |axis: usize, size: usize| (one[axis].min(other[axis]).floor().max(1.0) as usize - 1, ((one[axis].max(other[axis]).ceil() as usize).saturating_add(2)).min(size));
        let ((left, right), (top, bottom)) = (span(0, self.width), span(1, self.height));
        if left >= right || top >= bottom {
            return None;
        }
        let along = (top..bottom).any(|y| self.changes((left..right).map(|x| y * self.width + x)));
        Some(along && (left..right).any(|x| self.changes((top..bottom).map(|y| y * self.width + x))))
    }

    fn changes(&self, mut points: impl Iterator<Item = usize>) -> bool {
        let (mut low, mut high) = ([u8::MAX; 3], [0u8; 3]);
        points.any(|at| {
            (0..3).any(|color| {
                low[color] = low[color].min(self.points[at * 4 + color]);
                high[color] = high[color].max(self.points[at * 4 + color]);
                high[color] - low[color] > FAINT
            })
        })
    }
}

/// What is known about whether a letter can be seen.
#[derive(Debug, Clone, Copy)]
struct Ink {
    /// Its index among the letters of the page.
    letter: usize,
    /// Whether the drawn page shows anything at its place, when that is known.
    ink: Option<bool>,
    /// The file says not to draw it.
    unseen: bool,
    /// The number of its run: letters after each other on one line, in one font and one colour.
    run: usize,
}

/// The letters that a reader cannot see: those that the file says not to draw, and runs of letters where most places on the
/// drawn page are empty (white on white, transparent, covered, cut off, in a layer that is off).
///
/// Two things are kept. The text layer of a scan: most letters of the page are not drawn, and most of them stand over ink, the
/// words of the picture. And, when in doubt, a page whose drawn letters mostly seem to have no ink: a font that could not be
/// drawn here.
fn hidden_letters(inks: &[Ink]) -> Vec<usize> {
    const RUN: usize = 4;
    let (unseen, drawn): (Vec<Ink>, Vec<Ink>) = inks.iter().partition(|one| one.unseen);
    let over_ink = unseen.iter().filter(|one| one.ink != Some(false)).count();
    let scan = unseen.len() * 2 > inks.len() && over_ink * 2 > unseen.len();
    let mut found: Vec<usize> = if scan { Vec::new() } else { unseen.iter().map(|one| one.letter).collect() };
    // For each run: its letters, and how many of them stand on an empty place and over ink.
    let runs: Vec<(&[Ink], usize, usize)> = drawn
        .chunk_by(|one, other| one.run == other.run)
        .map(|run| (run, run.iter().filter(|one| one.ink == Some(false)).count(), run.iter().filter(|one| one.ink == Some(true)).count()))
        .collect();
    let mut hidden: Vec<bool> = runs.iter().map(|(_, empty, inked)| *empty >= RUN && empty > inked).collect();
    // A few empty letters are no proof alone, but they are beside a hidden run ("2021" in another font). Then a comma goes
    // with the runs on both sides of it.
    for signs in [false, true] {
        for at in (0..runs.len()).chain((0..runs.len()).rev()) {
            // Beside: the next run, or the one behind a comma.
            let near = |step: isize| {
                let mut other = at as isize + step;
                while !signs && other.abs_diff(at as isize) < 4 && usize::try_from(other).ok().and_then(|other| runs.get(other)).is_some_and(|(_, empty, inked)| empty + inked == 0) {
                    other += step;
                }
                usize::try_from(other).ok().and_then(|other| hidden.get(other)).copied().unwrap_or(false)
            };
            let (before, after) = (near(-1), near(1));
            let (_, empty, inked) = runs[at];
            if !hidden[at] && inked == 0 && if signs { before && after } else { empty > 0 && (before || after) } {
                hidden[at] = true;
            }
        }
    }
    let empty: Vec<usize> = runs.iter().zip(&hidden).filter(|(_, hidden)| **hidden).flat_map(|(run, _)| run.0.iter().map(|one| one.letter)).collect();
    if empty.len() * 2 <= drawn.len() {
        found.extend(empty);
    }
    found
}

/// A digit or a sign as a raised character; anything else (letters too) stays as it is.
fn raised(ch: char) -> char {
    match ch {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4'..='9' => char::from_u32('⁴' as u32 + (ch as u32 - '4' as u32)).unwrap_or(ch),
        '+' => '⁺',
        '-' | '−' | '–' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        ch => ch,
    }
}

/// A raised digit as the plain digit, so that the letters and digits can be counted.
fn lowered(ch: char) -> char {
    match ch {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴'..='⁹' => char::from_u32('4' as u32 + (ch as u32 - '⁴' as u32)).unwrap_or(ch),
        ch => ch,
    }
}

/// A line while its letters come in.
struct Open {
    /// Its place in the order of the file.
    order: usize,
    letters: Vec<(Glyph, bool)>,
    base: f32,
    size: f32,
    right: f32,
}

impl Open {
    fn new(glyph: &Glyph, order: usize) -> Self {
        Self { order, letters: vec![(glyph.clone(), false)], base: glyph.base, size: glyph.size, right: glyph.right }
    }

    /// Whether the letter stands on this printed line: on its baseline and further to the right, or raised or lowered
    /// a little and smaller, next to the last letter.
    fn takes(&self, glyph: &Glyph) -> bool {
        let big = self.size.max(glyph.size);
        let rise = (glyph.base - self.base).abs();
        let gap = glyph.left - self.right;
        let same_size = glyph.size > 0.88 * self.size && glyph.size * 0.88 < self.size;
        if rise <= 0.12 * big {
            // Two letters drawn as one sign (`fi`, `Th`) share a box, and an accent stands back over its letter.
            return gap > -1.6 * big;
        }
        rise < 0.62 * big && gap > -0.8 * big && if same_size { rise < 0.45 * big && gap < 0.35 * big } else { gap < 1.2 * big }
    }

    /// Whether the letter goes on right behind the last one, on the same baseline.
    fn goes_on_with(&self, glyph: &Glyph) -> bool {
        let gap = glyph.left - self.right;
        (glyph.base - self.base).abs() <= 0.12 * self.size.max(glyph.size) && gap > -0.35 * self.size && gap < 1.0 * self.size
    }

    /// Whether the letter is drawn over the letters that the line has, in another font.
    fn is_drawn_over_by(&self, glyph: &Glyph) -> bool {
        glyph.ch.is_alphanumeric() && glyph.left - self.right < -0.35 * self.size && self.letters.last().is_some_and(|(last, _)| last.font != glyph.font)
    }

    fn add(&mut self, glyph: &Glyph, space: bool) {
        // The line began with a raised mark ("¹ Department of ..."): the first letter of full size sets the line.
        if glyph.size * 0.88 >= self.size {
            (self.base, self.size) = (glyph.base, glyph.size);
        }
        self.right = self.right.max(glyph.right);
        self.letters.push((glyph.clone(), space));
    }
}

/// A part of a line between two wide gaps.
#[derive(Debug, Clone)]
struct Piece {
    letters: Vec<(Glyph, bool)>,
    left: f32,
    right: f32,
}

impl Piece {
    fn letters_count(&self) -> usize {
        self.letters.len()
    }
}

/// A line cut at its wide gaps.
#[derive(Debug, Clone)]
struct Row {
    pieces: Vec<Piece>,
    base: f32,
    size: f32,
}

/// Cuts a finished line at every gap wider than 0.8 of its size.
fn row_of(open: Open) -> Row {
    let mut pieces: Vec<Piece> = Vec::new();
    for (glyph, space) in open.letters {
        match pieces.last_mut() {
            Some(piece) if glyph.left - piece.right <= 0.8 * open.size => {
                piece.right = piece.right.max(glyph.right);
                piece.left = piece.left.min(glyph.left);
                piece.letters.push((glyph, space));
            }
            _ => pieces.push(Piece { left: glyph.left, right: glyph.right, letters: vec![(glyph, false)] }),
        }
    }
    Row { pieces, base: open.base, size: open.size }
}

/// The lines of a page from its letters, in the order of the file. The angle that most letters have is the page's own. Text at
/// another quarter turn is kept as lines of its own when it is a table or prose, and apart when it is a label or a stamp.
/// Hidden letters are kept apart, too.
pub fn lines_of(glyphs: &[Glyph], width: f32, height: f32) -> Page {
    let mut turns: BTreeMap<Option<u8>, usize> = BTreeMap::new();
    for glyph in glyphs.iter().filter(|glyph| !glyph.added && !glyph.hidden && glyph.ch.is_alphanumeric()) {
        *turns.entry(glyph.turn).or_default() += 1;
    }
    let own = turns.iter().filter(|(turn, _)| turn.is_some()).max_by_key(|(turn, count)| (**count, **turn == Some(0))).map_or(0, |(turn, _)| turn.unwrap_or(0));
    // A space belongs to the letter before it.
    let mut parts: BTreeMap<Option<u8>, Vec<&Glyph>> = BTreeMap::new();
    let mut hidden: Vec<String> = Vec::new();
    let mut place = Some(own);
    let mut last_hidden = false;
    for glyph in glyphs {
        let empty = glyph.added || glyph.ch.is_whitespace() || glyph.ch == '\u{200b}';
        if glyph.hidden || last_hidden && empty {
            if !last_hidden {
                hidden.push(String::new());
            }
            if let Some(text) = hidden.last_mut() {
                text.push(if glyph.ch == DIVIDED { '-' } else if glyph.ch.is_whitespace() { ' ' } else { glyph.ch });
            }
            last_hidden = true;
            continue;
        }
        last_hidden = false;
        if !empty {
            place = glyph.turn;
        }
        parts.entry(place).or_default().push(glyph);
    }
    let size = |turn: u8| if turn % 2 == 1 { (height, width) } else { (width, height) };
    let mut turned: Vec<String> = Vec::new();
    let mut sides = Vec::new();
    for (turn, letters) in parts.iter().filter(|(turn, _)| **turn != Some(own)) {
        let Some(turn) = turn else {
            let text: String = letters.iter().map(|glyph| if glyph.ch == DIVIDED { '-' } else if glyph.ch.is_control() { ' ' } else { glyph.ch }).collect();
            turned.push(text.trim().to_string());
            continue;
        };
        let (width, height) = size(*turn);
        let (lines, labels) = tables_and_labels(upright(letters, width, &[]), height);
        turned.extend(labels.iter().map(|line| format!("{}{}", line.text().replace(DIVIDED, "-"), line.as_sign)));
        if !lines.is_empty() {
            sides.push(Page { width, height, lines, turn: *turn, ..Page::default() });
        }
    }
    let under: Vec<f32> = glyphs.iter().filter(|glyph| glyph.hidden && glyph.turn == Some(own)).map(|glyph| glyph.base).collect::<Vec<_>>().chunk_by(|one, other| (one - other).abs() < 0.5).map(|same| same[0]).collect();
    let visible = (!hidden.is_empty()).then(|| glyphs.iter().filter(|glyph| !glyph.hidden).map(|glyph| glyph.ch).collect());
    let lines = parts.get(&Some(own)).map(|letters| upright(letters, size(own).0, &under)).unwrap_or_default();
    let (width, height) = size(own);
    Page { width, height, lines, turned, hidden, visible, turn: own, sides, signs: String::new(), start: [0.0; 2] }
}

/// Lines at another quarter turn than the page: those of a table or of prose, and the labels. At least three lines under
/// each other (each at most four sizes below the one before), two of them with cells or with 40 characters, that do not all
/// stand in the outer tenth of the page, are a table or prose. In the four papers of the change every label is one line
/// alone, of at most 23 characters; the stamp of a publisher is one to three lines in the margin.
fn tables_and_labels(lines: Vec<Line>, height: f32) -> (Vec<Line>, Vec<Line>) {
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|one, other| lines[*other].base.total_cmp(&lines[*one].base));
    let near = |pair: &usize, next: &usize| lines[*pair].base - lines[*next].base <= 4.0 * lines[*pair].size.max(lines[*next].size);
    let mut table: HashSet<usize> = HashSet::new();
    for block in order.chunk_by(near) {
        let mut bases: Vec<f32> = block.iter().map(|index| lines[*index].base).collect();
        bases.dedup_by(|one, other| (*one - *other).abs() < 2.0);
        let rich = block.iter().filter(|index| lines[**index].cells.len() > 1 || lines[**index].text().chars().count() >= 40).count();
        let margin = block.iter().all(|index| lines[*index].base < 0.1 * height) || block.iter().all(|index| lines[*index].base > 0.9 * height);
        if bases.len() >= 3 && rich >= 2 && !margin {
            table.extend(block);
        }
    }
    let (mut rows, mut labels) = (Vec::new(), Vec::new());
    for (index, line) in lines.into_iter().enumerate() {
        if table.contains(&index) { rows.push(line) } else { labels.push(line) }
    }
    (rows, labels)
}

/// The lines from letters that all stand upright. Two columns whose lines come in turns are put one after the other.
///
/// `under` are the baselines with hidden text over them: there PDFium leaves out spaces, so a smaller gap parts two words.
fn upright(glyphs: &[&Glyph], width: f32, under: &[f32]) -> Vec<Line> {
    let mut done: Vec<Open> = Vec::new();
    // The line that the letters go to, and the one before it: a note printed over a line comes in turns with it.
    let mut open: Option<Open> = None;
    let mut before: Option<Open> = None;
    let mut order = 0;
    let mut space = false;
    for glyph in glyphs {
        if glyph.added || glyph.ch.is_whitespace() || glyph.ch == '\u{200b}' {
            // A space that PDFium added, or a space of the file. A line end is not one: the place of the letters tells.
            if glyph.ch.is_whitespace() && !matches!(glyph.ch, '\r' | '\n') {
                space = true;
            }
            continue;
        }
        if glyph.ch.is_control() && glyph.ch != DIVIDED {
            continue;
        }
        let mut turned_back = false;
        if let (Some(line), Some(other)) = (&open, &before) {
            let last = |line: &Open| line.letters.last().map(|(last, _)| last.font);
            if other.goes_on_with(glyph) && (!line.goes_on_with(glyph) || last(line) != Some(glyph.font) && last(other) == Some(glyph.font)) && (line.base - other.base).abs() < 0.12 * line.size {
                std::mem::swap(&mut open, &mut before);
                turned_back = true;
            }
        }
        match &mut open {
            Some(line) if line.takes(glyph) && !line.is_drawn_over_by(glyph) => {
                let gap = glyph.left - line.right;
                // PDFium adds a space at a change of font or height where nothing is printed; and none at some gaps.
                let apart = if space { gap > 0.04 * line.size } else { gap > if turned_back || under.iter().any(|base| (base - line.base).abs() < 0.3 * line.size) { 0.12 } else { 0.25 } * line.size };
                line.add(glyph, apart);
            }
            _ => {
                done.extend(std::mem::replace(&mut before, open.take()));
                open = Some(Open::new(glyph, order));
                order += 1;
            }
        }
        space = false;
    }
    done.extend(before);
    done.extend(open);
    done.sort_by_key(|line| line.order);
    let rows: Vec<Row> = done.into_iter().map(row_of).collect();
    columns(rows, width).into_iter().filter_map(line_of).collect()
}

/// Two columns of prose whose lines come in turns (left, right, left, right) are put one after the other. A table also
/// has gaps that stand under each other: it is told apart by its short cells.
fn columns(rows: Vec<Row>, width: f32) -> Vec<Row> {
    let mut out = Vec::new();
    let mut from = 0;
    while from < rows.len() {
        // The longest run of rows from here that a vertical band without a letter divides.
        let mut best: Option<(usize, f32)> = None;
        if rows[from].pieces.len() > 1 {
            for pair in rows[from].pieces.windows(2) {
                let (mut low, mut high) = (pair[0].right, pair[1].left);
                let (mut end, mut both) = (from, 0);
                for (index, row) in rows.iter().enumerate().skip(from) {
                    if index > from && row.base > rows[index - 1].base + 0.5 * row.size {
                        break;
                    }
                    let left = row.pieces.iter().filter(|piece| piece.left < (low + high) / 2.0).map(|piece| piece.right).fold(f32::MIN, f32::max);
                    let right = row.pieces.iter().filter(|piece| piece.left >= (low + high) / 2.0).map(|piece| piece.left).fold(f32::MAX, f32::min);
                    if right.min(high) - left.max(low) < 0.5 * row.size {
                        break;
                    }
                    (low, high) = (low.max(left), high.min(right));
                    both += usize::from(left > f32::MIN && right < f32::MAX);
                    end = index + 1;
                }
                let middle = (low + high) / 2.0;
                if both >= 3 && is_prose_on_both_sides(&rows[from..end], middle, width) && best.is_none_or(|(longest, _)| end > longest) {
                    best = Some((end, middle));
                }
            }
        }
        match best {
            Some((end, middle)) => {
                let side = |wanted: bool| {
                    rows[from..end].iter().filter_map(move |row| {
                        let pieces: Vec<Piece> = row.pieces.iter().filter(|piece| (piece.left < middle) == wanted).cloned().collect();
                        (!pieces.is_empty()).then_some(Row { pieces, base: row.base, size: row.size })
                    })
                };
                out.extend(side(true));
                out.extend(side(false));
                from = end;
            }
            None => {
                out.push(rows[from].clone());
                from += 1;
            }
        }
    }
    out
}

/// Whether the two sides of these rows read as columns of prose: each side is wide, has lines of many letters and few
/// digits, and no gap that repeats inside it.
fn is_prose_on_both_sides(rows: &[Row], middle: f32, width: f32) -> bool {
    [true, false].iter().all(|wanted| {
        let sides: Vec<Vec<&Piece>> = rows
            .iter()
            .map(|row| row.pieces.iter().filter(|piece| (piece.left < middle) == *wanted).collect::<Vec<_>>())
            .filter(|side| !side.is_empty())
            .collect();
        let count = sides.len().max(1);
        let letters: usize = sides.iter().flatten().map(|piece| piece.letters_count()).sum();
        let digits = sides.iter().flatten().flat_map(|piece| &piece.letters).filter(|(glyph, _)| glyph.ch.is_ascii_digit()).count();
        let whole = sides.iter().filter(|side| side.len() == 1).count();
        let widest = sides.iter().map(|side| side[side.len() - 1].right - side[0].left).fold(0.0, f32::max);
        let full = sides.iter().filter(|side| side[side.len() - 1].right - side[0].left > 0.75 * widest).count();
        letters / count >= 20 && digits * 5 < letters && whole * 10 >= count * 7 && widest > 0.22 * width && full * 2 >= count
    })
}

/// A bullet or the number of a list entry or of a heading, which stands before a wide gap that is not a table's.
fn is_marker(text: &str) -> bool {
    let text = text.trim();
    let count = text.chars().count();
    if count == 0 || count > 8 {
        return false;
    }
    if text.chars().all(|ch| "•·●○▪■□–—-*◦‣✓➢†‡§".contains(ch)) {
        return true;
    }
    let bare = text.trim_matches(|ch| "()[].:".contains(ch));
    bare.len() < text.len() && !bare.is_empty() && text.ends_with([')', ']', '.', ':']) && (bare.chars().all(|ch| ch.is_ascii_digit() || ch == '.') && bare.split('.').all(|part| part.len() <= 3) || bare.chars().count() == 1 || bare.chars().all(|ch| "ivxIVX".contains(ch)))
        || (bare.contains('.') && bare.split('.').all(|part| !part.is_empty() && part.len() <= 2 && part.chars().all(|ch| ch.is_ascii_digit())) && bare.matches('.').count() >= 2)
}

/// The text of a row: raised signs, the degree sign, the cells.
fn line_of(row: Row) -> Option<Line> {
    let Row { pieces, base, size } = row;
    // Which gaps part cells: a wide one. A line that is stretched to the edge has gaps that are all alike.
    let mut gaps: Vec<f32> = pieces.iter().flat_map(|piece| piece.letters.windows(2)).filter(|pair| pair[1].1).map(|pair| pair[1].0.left - pair[0].0.right).collect();
    gaps.extend(pieces.windows(2).map(|pair| pair[1].left - pair[0].right));
    gaps.sort_by(f32::total_cmp);
    let usual = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    // A row that is surely a table's: every gap wider than a space parts two cells.
    let table = gaps.iter().filter(|gap| **gap > 1.5 * size).count() >= 3 || gaps.iter().any(|gap| *gap > 4.0 * size);
    let (left, right) = (pieces.first()?.left, pieces.iter().map(|piece| piece.right).fold(f32::MIN, f32::max));
    let mut cells: Vec<String> = Vec::new();
    let mut as_sign = String::new();
    let mut fonts: BTreeMap<usize, usize> = BTreeMap::new();
    let mut words: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    let mut before: Option<f32> = None;
    let mut first_word: Option<f32> = None;
    for piece in &pieces {
        let gap = before.map(|right| piece.left - right);
        let mut text = String::new();
        for (index, (glyph, space)) in piece.letters.iter().enumerate() {
            if *space {
                text.push(' ');
                first_word.get_or_insert(piece.letters[index - 1].0.right - left);
            }
            let up = glyph.base - base > 0.15 * size && (glyph.size < 0.88 * size || glyph.base - base > 0.25 * size);
            let after = piece.letters.get(index + 1).map(|(glyph, _)| glyph.ch);
            let previous = text.trim_end().chars().last();
            text.push(match glyph.ch {
                '◦' | '˚' if up || after.is_some_and(|ch| "CFK".contains(ch)) || previous.is_some_and(|ch| ch.is_ascii_digit()) => '°',
                ch @ ('o' | 'O' | 'º') if (up || ch == 'º') && previous.is_some_and(|ch| ch.is_ascii_digit() || ch == '(') && after.is_none_or(|ch| "CFK,.;:)".contains(ch) || ch != 'º' && !ch.is_alphanumeric()) => {
                    as_sign.push(ch);
                    '°'
                }
                ch if up => raised(ch),
                ch => ch,
            });
            if !glyph.ch.is_whitespace() {
                *fonts.entry(glyph.font).or_default() += 1;
            }
            if glyph.ch.is_alphanumeric() {
                words.insert(glyph.font);
            }
        }
        before = Some(before.unwrap_or(f32::MIN).max(piece.right));
        first_word.get_or_insert(piece.right - left);
        let wide = gap.is_some_and(|gap| table || gap > 1.5 * size && !(gaps.len() > 3 && gap < 2.5 * size && gap < 2.2 * usual));
        match cells.last_mut() {
            Some(cell) if !wide => {
                cell.push(' ');
                cell.push_str(&text);
            }
            _ => cells.push(text),
        }
    }
    for cell in &mut cells {
        *cell = cell.split_whitespace().collect::<Vec<_>>().join(" ").replace("° C", "°C");
        // A divided word is divided at the end of its line only.
        // PDFium marks it when more text follows; at the end of a page or a column it leaves the hyphen.
        let hyphen = cell.strip_suffix('-').is_some_and(|word| word.ends_with(char::is_alphabetic));
        let ends = hyphen || cell.ends_with(DIVIDED);
        *cell = cell.strip_suffix('-').filter(|_| hyphen).unwrap_or(cell).trim_end_matches(DIVIDED).replace(DIVIDED, "-");
        if ends {
            cell.push(DIVIDED);
        }
    }
    cells.retain(|cell| !cell.is_empty());
    // A sign without a name before a wide gap is a bullet as a rule.
    if cells.len() == 2 && (is_marker(&cells[0]) || cells[0].chars().eq([UNNAMED])) {
        cells = vec![cells.join(" ")];
    }
    if cells.len() > 1 {
        for cell in &mut cells {
            *cell = cell.replace(DIVIDED, "-");
        }
    }
    let letters: usize = fonts.values().sum();
    let (font, most) = fonts.into_iter().max_by_key(|(_, count)| *count)?;
    (!cells.is_empty()).then_some(Line { cells, left, right, base, size, font, pure: most * 20 >= letters * 19, fonts: words.into_iter().collect(), first_word: first_word.unwrap_or(0.0), as_sign })
}

// ---------------------------------------------------------------------------------------------------------------
// The lines between the two processes
// ---------------------------------------------------------------------------------------------------------------

fn short(value: f32) -> Value {
    json!((f64::from(value) * 10.0).round() / 10.0)
}

pub fn page_to_value(page: &Page) -> Value {
    json!({
        "w": short(page.width),
        "h": short(page.height),
        "lines": page.lines.iter().map(|line| json!([
            line.cells, short(line.left), short(line.right), short(line.base), short(line.size), line.font, line.pure, short(line.first_word), line.as_sign, line.fonts,
        ])).collect::<Vec<_>>(),
        "turned": page.turned,
        "hidden": page.hidden,
        "visible": page.visible,
        "turn": page.turn,
        "sides": page.sides.iter().map(page_to_value).collect::<Vec<_>>(),
        "signs": page.signs,
        "start": page.start.map(short),
    })
}

pub fn page_from_value(value: &Value) -> Option<Page> {
    let number = |value: &Value| value.as_f64().map(|value| value as f32);
    let strings = |value: &Value| value.as_array()?.iter().map(|item| item.as_str().map(str::to_string)).collect::<Option<Vec<_>>>();
    let lines = value["lines"]
        .as_array()?
        .iter()
        .map(|line| {
            Some(Line {
                cells: strings(&line[0])?,
                left: number(&line[1])?,
                right: number(&line[2])?,
                base: number(&line[3])?,
                size: number(&line[4])?,
                font: line[5].as_u64()? as usize,
                pure: line[6].as_bool()?,
                first_word: number(&line[7])?,
                as_sign: line[8].as_str()?.to_string(),
                fonts: line[9].as_array()?.iter().map(|font| font.as_u64().map(|font| font as usize)).collect::<Option<_>>()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Page {
        width: number(&value["w"])?,
        height: number(&value["h"])?,
        lines,
        turned: strings(&value["turned"])?,
        hidden: strings(&value["hidden"])?,
        visible: value["visible"].as_str().map(str::to_string),
        turn: value["turn"].as_u64().filter(|turn| *turn < 4)? as u8,
        sides: value["sides"].as_array()?.iter().map(page_from_value).collect::<Option<_>>()?,
        signs: value["signs"].as_str().unwrap_or_default().to_string(),
        start: [0, 1].map(|axis| value["start"][axis].as_f64().unwrap_or(0.0) as f32),
    })
}

impl Layout {
    /// The part of the child's answer beside the plain text: `layout` (one entry for each page), `fonts`, `outline`.
    /// An answer without lines for `pages` pages gives `None`.
    pub fn from_answer(answer: &Value, pages: usize) -> Option<Layout> {
        let list = answer["layout"].as_array().filter(|list| list.len() == pages)?;
        let fonts: Vec<Font> = answer["fonts"]
            .as_array()?
            .iter()
            .map(|font| Some(Font { name: font[0].as_str()?.to_string(), bold: font[1].as_bool()? }))
            .collect::<Option<_>>()?;
        let outline = answer["outline"]
            .as_array()
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| Some(Entry { title: entry[0].as_str()?.to_string(), level: entry[1].as_u64()? as usize, page: entry[2].as_u64().map(|page| page as usize) }))
                    .collect()
            })
            .unwrap_or_default();
        let pages = list.iter().map(page_from_value).map(|page| page.filter(|page| page.lines.iter().chain(page.sides.iter().flat_map(|side| &side.lines)).all(|line| line.font < fonts.len()))).collect();
        Some(Layout { fonts, pages, outline })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The engine's half: lines become paragraphs
// ---------------------------------------------------------------------------------------------------------------

/// The place of a part of a passage on a page, in points from the bottom left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub page: usize,
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
}

/// One paragraph, one heading or one row of a table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Passage {
    /// The page where it begins (from 0).
    pub page: usize,
    pub text: String,
    /// Where the text of each page begins in `text`: more than one when it goes on over a page break.
    pub parts: Vec<(usize, usize)>,
    /// Its boxes: at least one for each part, one for each column or for each side of a figure between its lines. Empty for a
    /// page that was read by the old rule.
    pub places: Vec<Place>,
    /// Its size as a share of the size of the body text of this document (1.0 is the body), and its font.
    pub relative_size: f32,
    pub font: String,
    pub bold: bool,
    /// Whether nearly all its letters have that font.
    pub pure: bool,
}

/// Why a line is not in a passage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    HeaderOrFooter,
    SecondLayer,
    Turned,
    /// A reader of the page cannot see it.
    Hidden,
    /// An accent that stands alone, away from its letter: it would cut a paragraph in two.
    LooseAccent,
    /// A letter that was written as a sign (a raised `o` as a degree sign).
    AsSign,
    /// A sign that the file cannot name: it shows nothing, stands alone on its line, or is one of many.
    Unnamed,
}

/// A line that was taken out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    pub page: usize,
    pub text: String,
    pub why: Why,
}

/// What the reading by geometry gives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reading {
    /// In reading order.
    pub passages: Vec<Passage>,
    pub removed: Vec<Removed>,
    /// The pages that are left to the old rule (no lines, or the check of the letters failed).
    pub old: Vec<usize>,
}

/// Reads the document. `texts` is the text that PDFium gives for each page; only the pages in `wanted` are read. The
/// pages in `old` of the answer have no passage: the caller reads them by the old rule.
pub fn read(layout: &Layout, texts: &[String], wanted: &[usize]) -> Reading {
    read_with(layout, texts, wanted, &|_| {})
}

/// `read`, with a step between the reading and the check (a test takes a passage out there).
fn read_with(layout: &Layout, texts: &[String], wanted: &[usize], between: &dyn Fn(&mut Vec<Passage>)) -> Reading {
    let mut old: Vec<usize> = wanted.iter().copied().filter(|page| layout.pages.get(*page).is_none_or(Option::is_none)).collect();
    for _ in 0..MAX_ROUNDS {
        let pages: Vec<usize> = wanted.iter().copied().filter(|page| !old.contains(page)).collect();
        let reader = Reader::new(layout, &pages);
        let body = (reader.body_size, reader.body_font);
        let mut reading = reader.read();
        for page in &pages {
            for side in layout.pages[*page].iter().flat_map(|page| &page.sides) {
                let sheet = Layout { fonts: layout.fonts.clone(), pages: vec![Some(side.clone())], outline: Vec::new() };
                let mut reader = Reader::new(&sheet, &[0]);
                (reader.body_size, reader.body_font) = body;
                let aside = reader.read();
                reading.removed.extend(aside.removed.into_iter().map(|line| Removed { page: *page, ..line }));
                reading.passages.extend(aside.passages.into_iter().map(|mut passage| {
                    passage.page = *page;
                    passage.parts.iter_mut().for_each(|part| part.0 = *page);
                    passage.places.iter_mut().for_each(|place| place.page = *page);
                    passage
                }));
            }
        }
        // After the upright text of its page.
        reading.passages.sort_by_key(|passage| passage.page);
        between(&mut reading.passages);
        let lost = pages_that_differ(&reading, layout, texts, &pages);
        if lost.is_empty() {
            old.sort_unstable();
            reading.old = old;
            return reading;
        }
        // A paragraph can go on over a page break, so the other pages are read again without these.
        old.extend(lost);
    }
    Reading { old: wanted.to_vec(), ..Reading::default() }
}

type Count = HashMap<char, i64>;

fn count(into: &mut Count, text: &str, step: i64) {
    for ch in text.chars().map(lowered).filter(|ch| ch.is_alphanumeric() || *ch == UNNAMED || NAMED.contains(ch)) {
        *into.entry(ch).or_default() += step;
    }
}

/// The pages whose letters, digits and signs without a name are not all, and only once, in a passage or in the list of removed
/// lines.
fn pages_that_differ(reading: &Reading, layout: &Layout, texts: &[String], pages: &[usize]) -> Vec<usize> {
    let mut counts: HashMap<usize, Count> = pages.iter().map(|page| (*page, Count::new())).collect();
    for page in pages {
        let own = counts.entry(*page).or_default();
        count(own, &texts[*page], 1);
        // A sign that has its name from its shape stands in the text as that name.
        for name in layout.pages[*page].iter().flat_map(|page| page.signs.chars()).filter(|sign| NAMED.contains(sign)) {
            *own.entry(UNNAMED).or_default() -= 1;
            *own.entry(name).or_default() += 1;
        }
    }
    for removed in &reading.removed {
        count(counts.entry(removed.page).or_default(), &removed.text, -1);
    }
    for passage in &reading.passages {
        for (index, (page, from)) in passage.parts.iter().enumerate() {
            let to = passage.parts.get(index + 1).map_or(passage.text.len(), |(_, next)| *next);
            count(counts.entry(*page).or_default(), &passage.text[*from..to], -1);
        }
    }
    pages.iter().copied().filter(|page| counts[page].values().any(|left| *left != 0)).collect()
}

/// The letters and digits of a text, small, with every run of digits as one sign.
fn key(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars().map(lowered) {
        if ch.is_ascii_digit() {
            if !out.ends_with('#') {
                out.push('#');
            }
        } else if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim().to_string()
}

/// The letters and digits only, small: to find the same words in another layer.
fn bare(text: &str) -> Vec<char> {
    text.chars().map(lowered).filter(|ch| ch.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The family of a font: `URWPalladioL-Bold` and `URWPalladioL-Roma` are one.
fn family(name: &str) -> &str {
    name.split(['-', ',', '.']).next().unwrap_or(name)
}

/// Whether the text ends a sentence (or leads to a list or a formula).
pub fn ends_a_sentence(text: &str) -> bool {
    let text = text.trim_end_matches(|ch: char| ch.is_whitespace() || "\"'”’»)]}*†‡⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺".contains(ch));
    let short = ["et al.", "e.g.", "i.e.", " vs.", " cf.", " Fig.", " Figs.", " Eq.", " No.", " Ref.", " approx."];
    text.ends_with(['.', '!', '?', ':', '…']) && !short.iter().any(|word| text.ends_with(word))
}

fn starts_small(text: &str) -> bool {
    text.chars().find(|ch| !"([“‘\"'".contains(*ch)).is_some_and(char::is_lowercase)
}

/// "2.", "[14]", "•", "(a)" at the start of a line: an entry of a list, or a numbered heading.
fn starts_an_entry(text: &str) -> bool {
    let first = text.split(' ').next().unwrap_or_default();
    first != text && is_marker(first)
}

/// A line of the document with its page and its index there.
#[derive(Clone, Copy)]
struct Seen<'a> {
    page: usize,
    line: &'a Line,
}

/// A paragraph while its lines come in.
struct Block<'a> {
    lines: Vec<Seen<'a>>,
    /// Its first line starts to the right of the lines of its column.
    indented: bool,
}

struct Reader<'a> {
    layout: &'a Layout,
    pages: &'a [usize],
    body_size: f32,
    body_font: usize,
    /// The usual distance between two lines, for each size of letters (in tenths of a point).
    leading: HashMap<i32, f32>,
    /// The words that stand inside the lines, and the words with a hyphen inside, all small.
    words: HashSet<String>,
}

fn tenth(size: f32) -> i32 {
    (size * 2.0).round() as i32
}

impl<'a> Reader<'a> {
    fn new(layout: &'a Layout, pages: &'a [usize]) -> Self {
        let mut sizes: BTreeMap<i32, (usize, f32)> = BTreeMap::new();
        let mut words = HashSet::new();
        for line in pages.iter().filter_map(|page| layout.pages[*page].as_ref()).flat_map(|page| &page.lines) {
            let letters: usize = line.cells.iter().map(|cell| cell.chars().count()).sum();
            let entry = sizes.entry(tenth(line.size)).or_insert((0, line.size));
            entry.0 += if line.cells.len() == 1 { letters } else { 0 };
            for cell in &line.cells {
                // A word at the start of a line can be the second half of one; a hyphen inside it shows that it is whole.
                for (index, word) in cell.split(' ').enumerate().filter(|(_, word)| !word.ends_with(DIVIDED)) {
                    let word = word.trim_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase();
                    if index > 0 || word.contains('-') {
                        words.insert(word);
                    }
                }
            }
        }
        let body_size = sizes.values().max_by_key(|(count, _)| *count).map_or(10.0, |(_, size)| *size);
        let mut fonts: BTreeMap<usize, usize> = BTreeMap::new();
        for line in pages.iter().filter_map(|page| layout.pages[*page].as_ref()).flat_map(|page| &page.lines).filter(|line| tenth(line.size) == tenth(body_size)) {
            *fonts.entry(line.font).or_default() += line.text().len();
        }
        let body_font = fonts.into_iter().max_by_key(|(_, count)| *count).map_or(0, |(font, _)| font);
        Self { layout, pages, body_size, body_font, leading: HashMap::new(), words }
    }

    fn page(&self, page: usize) -> &'a Page {
        self.layout.pages[page].as_ref().expect("only pages with lines are read")
    }

    fn font(&self, line: &Line) -> &'a Font {
        &self.layout.fonts[line.font]
    }

    fn read(mut self) -> Reading {
        let mut removed = Vec::new();
        for page in self.pages {
            let page_lines = self.page(*page);
            removed.extend(page_lines.turned.iter().map(|text| Removed { page: *page, text: text.clone(), why: Why::Turned }));
            let unnamed = page_lines.signs.matches(' ').count();
            if unnamed > 0 {
                removed.push(Removed { page: *page, text: UNNAMED.to_string().repeat(unnamed), why: Why::Unnamed });
            }
            removed.extend(page_lines.hidden.iter().map(|text| Removed { page: *page, text: text.clone(), why: Why::Hidden }));
            removed.extend(page_lines.lines.iter().filter(|line| !line.as_sign.is_empty()).map(|line| Removed { page: *page, text: line.as_sign.clone(), why: Why::AsSign }));
        }
        let mut out: HashMap<(usize, usize), Why> = self.headers_and_footers().into_iter().map(|place| (place, Why::HeaderOrFooter)).collect();
        for place in self.second_layer(&out) {
            out.insert(place, Why::SecondLayer);
        }
        let mut kept: Vec<(usize, Vec<&'a Line>)> = Vec::new();
        for page in self.pages {
            let mut lines = Vec::new();
            for (index, line) in self.page(*page).lines.iter().enumerate() {
                match out.get(&(*page, index)) {
                    Some(why) => removed.push(Removed { page: *page, text: line.text().replace(DIVIDED, "-"), why: *why }),
                    None if line.cells.iter().flat_map(|cell| cell.chars()).all(|ch| ch == UNNAMED || ch.is_whitespace()) => removed.push(Removed { page: *page, text: line.text(), why: Why::Unnamed }),
                    None if is_loose_accent(line) => removed.push(Removed { page: *page, text: line.text(), why: Why::LooseAccent }),
                    None => lines.push(line),
                }
            }
            kept.push((*page, lines));
        }
        self.leading = usual_leading(&kept);
        let mut blocks: Vec<Block> = Vec::new();
        for (page, lines) in &kept {
            blocks.extend(self.blocks_of(*page, lines));
        }
        let blocks = self.go_on(blocks);
        Reading { passages: blocks.iter().map(|block| self.passage(block)).collect(), removed, old: Vec::new() }
    }

    /// The lines of the running header and footer: in the top or the bottom band of the page with nothing but such lines
    /// outside of them, and the same words (each run of digits is one sign) at the same height on most pages, or on
    /// at least three pages that stand close together (the header of a chapter, of the left pages). A number in such a line
    /// stays the same or grows with the page; the rows of a long table have the same signs at the same height too, but
    /// their numbers do not.
    fn headers_and_footers(&self) -> HashSet<(usize, usize)> {
        const CLOSE: usize = 6;
        struct Candidate {
            page: usize,
            index: usize,
            height: f32,
            order: usize,
            numbers: Vec<String>,
        }
        let mut groups: BTreeMap<(bool, String), Vec<Candidate>> = BTreeMap::new();
        for (order, page) in self.pages.iter().enumerate() {
            let lines = self.page(*page);
            let mut here: HashMap<(bool, String), Vec<Candidate>> = HashMap::new();
            for (index, line) in lines.lines.iter().enumerate() {
                let height = line.base / lines.height.max(1.0);
                if height > 0.88 || height < 0.12 {
                    let text = line.text();
                    let words = key(&text);
                    if !words.is_empty() {
                        let numbers = text.split(|ch: char| !ch.is_ascii_digit()).filter(|run| !run.is_empty()).map(str::to_string).collect();
                        here.entry((height > 0.5, words)).or_default().push(Candidate { page: *page, index, height, order, numbers });
                    }
                }
            }
            // The same line many times on one page is no header.
            for (words, list) in here.into_iter().filter(|(_, list)| list.len() <= 4) {
                groups.entry(words).or_default().extend(list);
            }
        }
        let mut repeated: HashSet<(usize, usize)> = HashSet::new();
        for ((_, words), list) in &groups {
            // Lines with the same words can stand a little higher or lower.
            let apart = if words.chars().any(char::is_alphabetic) { 0.03 } else { 0.012 };
            let same = |one: &Candidate, other: &Candidate| {
                (one.height - other.height).abs() < apart
                    && one.numbers.len() == other.numbers.len()
                    && one.numbers.iter().zip(&other.numbers).all(|(one_number, other_number)| {
                        one_number == other_number
                            || matches!((one_number.parse::<i64>(), other_number.parse::<i64>()), (Ok(a), Ok(b)) if a.checked_sub(b) == Some(one.page as i64 - other.page as i64))
                    })
            };
            let mut start = 0;
            for one in list {
                while list[start].order + CLOSE < one.order {
                    start += 1;
                }
                let mut orders: Vec<usize> = list[start..].iter().take_while(|other| other.order <= one.order + CLOSE).filter(|other| same(one, other)).map(|other| other.order).collect();
                orders.dedup();
                let most = orders.len() >= 2 && orders.len() * 2 > self.pages.len();
                let close = orders.windows(3).any(|three| three[2] - three[0] <= CLOSE && three.contains(&one.order));
                if most || close {
                    repeated.insert((one.page, one.index));
                }
            }
        }
        // A line printed over another one is a leftover of an older print.
        let over = |one: &Line, other: &Line| (one.base - other.base).abs() < 0.9 * one.size && one.left < other.right && other.left < one.right;
        // Outermost: no line of the text stands further out.
        let mut found = HashSet::new();
        for page in self.pages {
            let lines = &self.page(*page).lines;
            let middle = self.page(*page).height / 2.0;
            for (index, line) in lines.iter().enumerate().filter(|(index, _)| repeated.contains(&(*page, *index))) {
                let top = line.base > middle;
                let outside = lines.iter().enumerate().any(|(other, text)| {
                    let further = if top { text.base > line.base + 0.5 * line.size } else { text.base < line.base - 0.5 * line.size };
                    further && !repeated.contains(&(*page, other)) && !over(text, line)
                });
                if !outside {
                    found.insert((*page, index));
                }
            }
            let more: Vec<usize> = (0..lines.len()).filter(|index| !found.contains(&(*page, *index)) && lines.iter().enumerate().any(|(other, line)| found.contains(&(*page, other)) && over(&lines[*index], line))).collect();
            found.extend(more.into_iter().map(|index| (*page, index)));
        }
        found
    }

    /// The lines of a second text layer: set in a font family that is rarer in the document, on a page where nearly all
    /// lines of that family (one of them long) already stand, word for word, in the other lines of that page or of the page
    /// beside it. A line drawn twice at the same place counts too.
    fn second_layer(&self, out: &HashMap<(usize, usize), Why>) -> HashSet<(usize, usize)> {
        const RUN: usize = 12;
        let mut shares: HashMap<&str, usize> = HashMap::new();
        let mut lines: Vec<Vec<(usize, &str, Vec<char>)>> = Vec::new();
        for page in self.pages {
            let list: Vec<_> = self.page(*page).lines.iter().enumerate().filter(|(index, _)| !out.contains_key(&(*page, *index))).map(|(index, line)| (index, family(&self.font(line).name), bare(&line.text()))).collect();
            for (_, family, letters) in &list {
                *shares.entry(family).or_default() += letters.len();
            }
            lines.push(list);
        }
        let mut found = HashSet::new();
        for (order, page) in self.pages.iter().enumerate() {
            let mut families: Vec<&str> = lines[order].iter().filter(|(_, _, letters)| letters.len() >= 40).map(|(_, family, _)| *family).collect();
            families.sort_unstable();
            families.dedup();
            for one in families {
                // The words of the layers that are more common in the document than this one.
                let mut text: Vec<char> = Vec::new();
                for other in order.saturating_sub(1)..=(order + 1).min(self.pages.len() - 1) {
                    if self.pages[other].abs_diff(*page) <= 1 {
                        text.extend(lines[other].iter().filter(|(_, family, _)| *family != one && shares[family] > shares[one]).flat_map(|(_, _, letters)| letters));
                    }
                }
                let runs: HashSet<&[char]> = text.windows(RUN).collect();
                let covered = |letters: &[char]| -> bool {
                    if letters.len() < RUN {
                        return !letters.is_empty() && text.windows(letters.len()).any(|window| window == letters);
                    }
                    let all = letters.len() + 1 - RUN;
                    letters.windows(RUN).filter(|run| runs.contains(run)).count() * 10 >= all * 8
                };
                let layer: Vec<(usize, usize, bool)> = lines[order].iter().filter(|(_, family, _)| *family == one).map(|(index, _, letters)| (*index, letters.len(), covered(letters))).collect();
                let all: usize = layer.iter().map(|(_, letters, _)| letters).sum();
                let twice: usize = layer.iter().filter(|(_, _, covered)| *covered).map(|(_, letters, _)| letters).sum();
                if twice * 10 >= all * 8 && layer.iter().any(|(_, letters, covered)| *covered && *letters >= 40) {
                    found.extend(layer.iter().filter(|(_, _, covered)| *covered).map(|(index, _, _)| (*page, *index)));
                }
            }
            // The same line twice at one place, in one font.
            let page_lines = &self.page(*page).lines;
            for (at, (index, _, letters)) in lines[order].iter().enumerate() {
                let line = &page_lines[*index];
                if letters.len() >= RUN
                    && lines[order][..at].iter().any(|(other, _, words)| {
                        let first = !found.contains(&(*page, *other));
                        let other = &page_lines[*other];
                        first && words == letters && other.font == line.font && (other.base - line.base).abs() < 0.8 * line.size && (other.left - line.left).abs() < 2.0 * line.size
                    })
                    && !found.contains(&(*page, *index))
                {
                    found.insert((*page, *index));
                }
            }
        }
        found
    }

    /// The right edge of the column that a line stands in: where at least two of the lines beside it end. The lines that
    /// start at the same edge close by count first, then lines that start a little further away, then lines of any size.
    fn edge(&self, lines: &[&Line], line: &Line) -> f32 {
        let ends = |shift: f32, reach: f32, same_size: bool| -> Vec<f32> {
            let mut ends: Vec<f32> = lines
                .iter()
                .filter(|other| {
                    other.cells.len() == 1
                        && (other.left - line.left).abs() < shift * line.size
                        && (other.base - line.base).abs() < reach * line.size
                        && (!same_size || (other.size - line.size).abs() < 0.06 * line.size)
                })
                .map(|other| other.right)
                .collect();
            ends.sort_by(|a, b| b.total_cmp(a));
            ends
        };
        let mut list = ends(0.5, 12.0, true);
        for (shift, reach, same_size) in [(3.5, 12.0, true), (3.5, f32::MAX, true), (3.5, f32::MAX, false)] {
            if list.len() < 4 {
                list = ends(shift, reach, same_size);
            }
        }
        let support = 2.max(list.len() / 12);
        list.iter()
            .copied()
            .find(|end| list.iter().filter(|other| (*other - end).abs() < line.size).count() >= support)
            .or(list.first().copied())
            .unwrap_or(line.right)
    }

    /// Whether the line reaches the right edge of its column: the first word of the next line would not have fitted.
    fn is_full(&self, edge: f32, line: &Line, next: &Line) -> bool {
        line.text().ends_with(DIVIDED) || line.right + 0.25 * line.size + next.first_word > edge - 0.2 * line.size
    }

    /// Whether two lines have the same kind of letters: size, and font. Lines with words in more than one font have one of
    /// them in common.
    fn same_style(&self, one: &Line, other: &Line) -> bool {
        let sizes = (one.size - other.size).abs() <= 0.06 * one.size.max(other.size);
        let fonts = if one.pure && other.pure { one.font == other.font } else { one.font == other.font || one.fonts.iter().any(|font| other.fonts.contains(font)) };
        sizes && fonts
    }

    fn is_body(&self, line: &Line) -> bool {
        (line.size - self.body_size).abs() <= 0.06 * self.body_size && (!line.pure || line.font == self.body_font)
    }

    /// The paragraphs of one page.
    fn blocks_of(&self, page: usize, lines: &[&'a Line]) -> Vec<Block<'a>> {
        let mut blocks: Vec<Block> = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let seen = Seen { page, line };
            let goes_on = blocks.last().is_some_and(|block| self.continues(lines, &blocks, block, line));
            match blocks.last_mut() {
                Some(block) if goes_on => block.lines.push(seen),
                _ => {
                    let edge = lines.get(index + 1).filter(|next| self.same_style(line, next) && next.base < line.base).map(|next| next.left);
                    blocks.push(Block { lines: vec![seen], indented: edge.is_some_and(|edge| line.left - edge > 0.8 * line.size && line.left - edge < 5.0 * line.size) });
                }
            }
        }
        blocks
    }

    /// Whether `next` is the next line of the paragraph.
    fn continues(&self, lines: &[&'a Line], blocks: &[Block], block: &Block, next: &Line) -> bool {
        let last = block.lines[block.lines.len() - 1].line;
        if last.cells.len() > 1 || next.cells.len() > 1 {
            return false;
        }
        let distance = last.base - next.base;
        let leading = self.leading.get(&tenth(last.size)).copied().unwrap_or(1.3 * last.size);
        if distance < 0.5 * last.size || distance > 1.28 * leading.max(last.size) {
            return false;
        }
        let (text, words) = (last.text(), next.text());
        let open = !ends_a_sentence(&text);
        if !self.same_style(last, next) && !(text.ends_with(DIVIDED) && starts_small(&words)) {
            return false;
        }
        // An entry of a list begins, unless the sentence is not over ("... as in / [56]. Fry ...", "... & / A. (2005)").
        let mark = starts_an_entry(&words) && !text.ends_with([',', '&']) && !starts_small(words.split_once(' ').map_or("", |(_, rest)| rest));
        if starts_an_entry(&words) && !open || mark && (starts_an_entry(&block.lines[0].line.text()) || !self.is_body(last)) {
            return false;
        }
        // Short lines under each other (labels of a figure, a list of names) fill no column.
        let title = last.size > 1.12 * self.body_size;
        if !text.ends_with(DIVIDED) && text.chars().count() < if title { 10 } else { 25 } {
            return false;
        }
        let step = 0.8 * last.size;
        // A line of prose that stops in the middle of a sentence goes on, also when it ends a little early (a line that is
        // not stretched, before words that are kept together).
        let edge = self.edge(lines, last);
        let reach = (last.right - last.left) / (edge - last.left).max(1.0);
        let early = open && reach > 0.7 && (self.is_body(last) || text.chars().count() >= 40);
        // The entry of a list: its other lines hang under its text.
        let hangs = starts_an_entry(&block.lines[0].line.text()) && next.left - block.lines[0].line.left > step && reach > 0.6 && self.is_body(last) == self.is_body(next);
        if !(self.is_full(edge, last, next) || early || hangs) {
            return false;
        }
        if block.lines.len() > 1 {
            // After the first line all lines start at one edge; a line further left begins a new entry of a list.
            let edge = block.lines[1].line.left;
            return (next.left - edge).abs() <= step || (open && starts_small(&words));
        }
        let shift = next.left - last.left;
        if shift <= step {
            return shift > -5.0 * last.size;
        }
        // The second line starts further right: the entry of a list whose other lines hang under it, or the first line of a new
        // paragraph. The end of a sentence tells, or an entry before it on the page.
        let known = |other: &Block| other.lines.len() > 1 && (other.lines[0].line.left - last.left).abs() <= 0.3 * step && (other.lines[1].line.left - next.left).abs() <= 0.3 * step;
        starts_an_entry(&text) || open || blocks.iter().any(known)
    }

    /// Joins a paragraph that stops in the middle of a sentence at the end of a column or a page with its other half,
    /// which can stand behind a figure, a table or a footnote.
    fn go_on(&self, blocks: Vec<Block<'a>>) -> Vec<Block<'a>> {
        let indents = blocks.iter().filter(|block| block.lines.len() > 2 && self.is_body(block.lines[0].line)).map(|block| usize::from(block.indented)).collect::<Vec<_>>();
        let uses_indent = indents.iter().sum::<usize>() * 2 > indents.len();
        let mut slots: Vec<Option<Block<'a>>> = blocks.into_iter().map(Some).collect();
        for at in 0..slots.len() {
            let Some(mut block) = slots[at].take() else { continue };
            while let Some(found) = self.other_half(&slots, at, &block, uses_indent) {
                let other = slots[found].take().expect("the other half is there");
                block.lines.extend(other.lines);
            }
            slots[at] = Some(block);
        }
        slots.into_iter().flatten().collect()
    }

    fn other_half(&self, slots: &[Option<Block<'a>>], at: usize, block: &Block, uses_indent: bool) -> Option<usize> {
        let last = block.lines[block.lines.len() - 1];
        let text = last.line.text();
        if last.line.cells.len() > 1 || block.lines.len() == 1 && (text.chars().count() < 25 || last.line.pure && !self.is_body(last.line)) && !text.ends_with(DIVIDED) {
            return None;
        }
        let open = !ends_a_sentence(&text);
        let edge = self.edge(&self.page(last.page).lines.iter().collect::<Vec<_>>(), last.line);
        for (index, slot) in slots.iter().enumerate().skip(at + 1) {
            let Some(next) = slot else { continue };
            let first = next.lines[0];
            if first.page > last.page + 1 {
                return None;
            }
            let words = first.line.text();
            let same = self.same_style(last.line, first.line);
            // On the page itself the other half stands in the next column; below the last line of the block there is
            // something else.
            if !same || first.line.cells.len() > 1 {
                continue;
            }
            let full = self.is_full(edge, last.line, first.line);
            let small = starts_small(&words) && !starts_an_entry(&words);
            let moved = first.page != last.page || first.line.base > last.line.base;
            let long = next.lines.len() > 1 || words.chars().count() >= 25;
            let fits = self.stands_where_text_does(slots, index, block, next, moved);
            if open && small && (full || moved) && fits {
                return Some(index);
            }
            if !long && (self.is_body(last.line) || !fits) {
                continue;
            }
            let flush = !next.indented && !starts_an_entry(&words);
            return (moved && full && flush && fits && self.is_body(last.line) && (open || uses_indent && index == at + 1 && next.lines.len() > 1)).then_some(index);
        }
        None
    }

    /// Whether `next` begins where the text of its page does, and not somewhere in a figure: at the left edge of the text (of
    /// its long lines, or of the paragraph `block` itself), and, at the head of a column or page (`moved`), with no long
    /// line of the text over it in its column.
    fn stands_where_text_does(&self, slots: &[Option<Block<'a>>], index: usize, block: &Block, next: &Block, moved: bool) -> bool {
        let first = next.lines[0];
        // The slots are in the order of the pages; a paragraph can come from the page before.
        let edge = |left: f32, sizes: f32| (left - first.line.left).abs() <= sizes * first.line.size;
        let long = |line: &Line| line.cells.len() == 1 && line.cells[0].chars().nth(24).is_some();
        let near = |slot: &&Option<Block<'a>>| slot.as_ref().is_none_or(|other| other.lines[0].page + 1 >= first.page && other.lines[0].page <= first.page);
        let before = slots[..index].iter().rev().take_while(near);
        let text: Vec<&Line> = before
            .chain(slots[index..].iter().take_while(near))
            .flatten()
            .flat_map(|other| &other.lines)
            .chain(&block.lines)
            .filter(|seen| seen.page == first.page && edge(seen.line.left, 3.0) && long(seen.line) && self.same_style(seen.line, first.line))
            .map(|seen| seen.line)
            .collect();
        let at_the_edge = text.iter().any(|line| edge(line.left, 0.8)) || block.lines.iter().any(|seen| edge(seen.line.left, 0.8));
        at_the_edge && !(moved && text.iter().any(|line| line.base > first.line.base + 0.5 * line.size))
    }

    fn passage(&self, block: &Block) -> Passage {
        let mut text = String::new();
        let mut parts: Vec<(usize, usize)> = Vec::new();
        let mut places: Vec<Place> = Vec::new();
        let mut fonts: BTreeMap<usize, usize> = BTreeMap::new();
        for seen in &block.lines {
            let line = seen.line;
            let words = line.text();
            if text.ends_with(DIVIDED) {
                text.pop();
                if self.keeps_hyphen(&text, &words) {
                    text.push('-');
                }
            } else if !text.is_empty() && !is_cut_address(&text, &words) && !(text.ends_with('-') && !text.ends_with(" -")) {
                text.push(' ');
            }
            if parts.last().is_none_or(|(page, _)| *page != seen.page) {
                parts.push((seen.page, text.len()));
            }
            let here = Place { page: seen.page, left: line.left, bottom: line.base - 0.25 * line.size, right: line.right, top: line.base + 0.75 * line.size };
            match places.last_mut() {
                Some(place) if goes_on_below(place, &here, line.size) => {
                    place.left = place.left.min(here.left);
                    place.right = place.right.max(here.right);
                    place.bottom = place.bottom.min(here.bottom);
                    place.top = place.top.max(here.top);
                }
                _ => places.push(here),
            }
            text.push_str(&words);
            *fonts.entry(line.font).or_default() += words.len();
        }
        if text.ends_with(DIVIDED) {
            text.pop();
            text.push('-');
        }
        for place in &mut places {
            *place = on_the_page(*place, self.page(place.page));
        }
        let first = block.lines[0];
        let font = &self.layout.fonts[fonts.iter().max_by_key(|(_, count)| **count).map_or(first.line.font, |(font, _)| *font)];
        Passage {
            page: first.page,
            text,
            parts,
            places,
            relative_size: (first.line.size / self.body_size * 100.0).round() / 100.0,
            font: font.name.clone(),
            bold: font.bold,
            pure: fonts.len() == 1 && block.lines.iter().all(|seen| seen.line.pure),
        }
    }

    /// Whether the hyphen at the end of a line belongs to the word ("low-" + "dose"): the document tells when it has the
    /// word elsewhere; else a hyphen before a digit or a capital letter, or after a digit, stays.
    fn keeps_hyphen(&self, text: &str, next: &str) -> bool {
        let head = text.rsplit([' ', '(', '/']).next().unwrap_or_default().trim_start_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase();
        let tail: String = next.split([' ', '/']).next().unwrap_or_default().trim_end_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase();
        if self.words.contains(&format!("{head}{tail}")) {
            return false;
        }
        if self.words.contains(&format!("{head}-{tail}")) {
            return true;
        }
        // Two whole words of the document ("disability-" + "adjusted") are not one divided word.
        if head.chars().count() >= 5 && tail.chars().count() >= 5 && self.words.contains(&head) && self.words.contains(&tail) {
            return true;
        }
        !head.chars().last().is_some_and(char::is_alphabetic) || !next.chars().next().is_some_and(char::is_lowercase)
    }
}

/// Whether a line stands under the box of the lines before it. It does not at the head of the next column or page, and not
/// past a figure: one box over both would also mark what stands between them (T5).
fn goes_on_below(before: &Place, line: &Place, size: f32) -> bool {
    line.page == before.page && line.left < before.right && line.right > before.left && line.top <= before.bottom + 1.5 * size && line.top > before.bottom - 3.0 * size
}

/// A place among upright lines as a place on the sheet itself, which holds them turned and can begin before the page.
fn on_the_page(place: Place, page: &Page) -> Place {
    let Place { left, bottom, right, top, .. } = place;
    let (left, bottom, right, top) = match page.turn {
        1 => (bottom, page.width - right, top, page.width - left),
        2 => (page.width - right, page.height - top, page.width - left, page.height - bottom),
        3 => (page.height - top, left, page.height - bottom, right),
        _ => (left, bottom, right, top),
    };
    let [x, y] = page.start;
    Place { left: left + x, bottom: bottom + y, right: right + x, top: top + y, ..place }
}

fn is_loose_accent(line: &Line) -> bool {
    line.cells.len() == 1 && line.cells[0].chars().all(|ch| "˙´`˛ˇ¨˘˝¸˜^¯˚".contains(ch))
}

/// An address of the web that goes on in the next line: "https://doi.org/" + "10.3390/...", "https://doi.org/10." + "1016/...".
fn is_cut_address(text: &str, next: &str) -> bool {
    let word = text.rsplit(' ').next().unwrap_or_default();
    (word.contains("://") || word.contains("www."))
        && (word.ends_with('/') || word.ends_with('.') && next.chars().next().is_some_and(|ch| ch.is_ascii_digit() || ch.is_lowercase()) && next.split(' ').next().is_some_and(|first| first.contains(['/', '.'])))
}

/// The usual distance between two lines that follow each other, for each size of letters: the most common one.
fn usual_leading(pages: &[(usize, Vec<&Line>)]) -> HashMap<i32, f32> {
    let mut seen: HashMap<i32, BTreeMap<i32, usize>> = HashMap::new();
    for (_, lines) in pages {
        for pair in lines.windows(2) {
            let distance = pair[0].base - pair[1].base;
            let size = pair[0].size;
            if tenth(size) == tenth(pair[1].size) && distance > 0.8 * size && distance < 3.0 * size && (pair[0].left - pair[1].left).abs() < 3.0 * size && pair[0].text().chars().count() >= 25 {
                *seen.entry(tenth(size)).or_default().entry((distance * 2.0).round() as i32).or_default() += 1;
            }
        }
    }
    seen.into_iter().filter_map(|(size, list)| list.into_iter().max_by_key(|(distance, count)| (*count, -distance)).map(|(distance, _)| (size, distance as f32 / 2.0))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 600.0;
    const HEIGHT: f32 = 800.0;

    fn line(left: f32, base: f32, text: &str) -> Line {
        let wide = |text: &str| text.chars().count() as f32 * 5.0;
        let first_word = wide(text.split(' ').next().unwrap());
        Line { cells: text.split(CELL).map(str::to_string).collect(), left, right: left + wide(text), base, size: 10.0, font: 0, pure: true, fonts: vec![0], first_word, as_sign: String::new() }
    }

    fn page(lines: Vec<Line>) -> Option<Page> {
        Some(Page { width: WIDTH, height: HEIGHT, lines, ..Page::default() })
    }

    fn layout(pages: Vec<Option<Page>>) -> Layout {
        Layout { fonts: vec![Font { name: "Body".into(), bold: false }], pages, outline: Vec::new() }
    }

    /// The text of each page as PDFium gives it: the lines, one under the other.
    fn texts(layout: &Layout) -> Vec<String> {
        layout.pages.iter().map(|page| page.iter().flat_map(|page| &page.lines).map(|line| line.text().replace(CELL, " ")).collect::<Vec<_>>().join("\n")).collect()
    }

    fn passages(reading: &Reading) -> Vec<&str> {
        reading.passages.iter().map(|passage| passage.text.as_str()).collect()
    }

    /// Two lines that are one sentence, 12 points apart.
    fn sentence(top: f32, word: &str) -> Vec<Line> {
        vec![line(50.0, top, &format!("The {word} sample was dried for two days in a dark room and it was then")), line(50.0, top - 12.0, "put into a glass vessel.")]
    }

    fn whole(word: &str) -> String {
        format!("The {word} sample was dried for two days in a dark room and it was then put into a glass vessel.")
    }

    /// AC-P3: every letter and digit is in a passage or in the list of removed lines. With one passage taken out on purpose,
    /// or one that stands twice, the check fails for its page, and only that page is left to the old rule.
    #[test]
    fn a_page_that_lost_a_passage_is_left_to_the_old_rule() {
        let layout = layout(vec![page(sentence(600.0, "amber")), page(sentence(600.0, "brown")), page(sentence(600.0, "coral"))]);
        let texts = texts(&layout);
        let reading = read(&layout, &texts, &[0, 1, 2]);
        assert_eq!(passages(&reading), [whole("amber"), whole("brown"), whole("coral")]);
        assert_eq!(reading.old, Vec::<usize>::new());
        let lost = read_with(&layout, &texts, &[0, 1, 2], &|passages| passages.retain(|passage| !passage.text.contains("brown")));
        assert_eq!(passages(&lost), [whole("amber"), whole("coral")]);
        assert_eq!(lost.old, [1]);
        let twice = read_with(&layout, &texts, &[0, 1, 2], &|passages| {
            let again = passages.iter().filter(|passage| passage.text.contains("coral")).cloned().collect::<Vec<_>>();
            passages.extend(again);
        });
        assert_eq!(twice.old, [2]);
        // One digit is enough, and so is one sign that the file cannot name.
        for sign in ['7', UNNAMED] {
            let mut other = texts.clone();
            other[0].push(sign);
            assert_eq!(read(&layout, &other, &[0, 1, 2]).old, [0], "{sign}");
        }
    }

    /// A page without lines is left to the old rule, and a paragraph does not go on across it. When the check never holds,
    /// the whole document is left to the old rule, in a few rounds.
    #[test]
    fn a_page_without_lines_and_a_check_that_never_holds_are_left_to_the_old_rule() {
        let two = layout(vec![page(sentence(600.0, "amber")), None]);
        let reading = read(&two, &["".to_string(), "Some text.".to_string()], &[0, 1]);
        assert_eq!((reading.passages.len(), reading.old), (0, vec![0, 1]));
        let many = layout((0..20).map(|_| page(sentence(600.0, "amber"))).collect());
        let wanted: Vec<usize> = (0..20).collect();
        let rounds = std::cell::Cell::new(0);
        let reading = read_with(&many, &texts(&many), &wanted, &|passages| {
            rounds.set(rounds.get() + 1);
            passages.truncate(passages.len().saturating_sub(1));
        });
        assert_eq!((reading.passages.len(), reading.old, rounds.get()), (0, wanted, MAX_ROUNDS));
    }

    /// The rows of a table that goes on over the pages have numbers at the same height on every page; they are not a header.
    /// The page number, which grows with the page, is one.
    #[test]
    fn the_rows_of_a_long_table_are_not_a_header() {
        let layout = layout(
            (0..6)
                .map(|at| {
                    let mut lines = vec![line(50.0, 780.0, "Report 2021"), line(500.0, 780.0, &(at + 8).to_string())];
                    lines.extend((0..5).map(|row| line(50.0, 760.0 - 12.0 * row as f32, &format!("{} | {}", at * 37 + row * row + 3, (at + 2) * 13 + row))));
                    page(lines)
                })
                .collect(),
        );
        let reading = read(&layout, &texts(&layout), &(0..6).collect::<Vec<_>>());
        assert_eq!(reading.old, Vec::<usize>::new());
        assert_eq!(reading.removed.len(), 12, "{:?}", reading.removed);
        assert_eq!(reading.passages.len(), 30, "{:?}", passages(&reading));
    }

    /// A word that is cut at the end of a line is joined; the hyphen of a word that has one stays.
    #[test]
    fn a_cut_word_is_joined_and_a_hyphen_of_the_word_stays() {
        for (first, second, joined) in [
            ("the water changed its tem\u{2}", "perature.", "its temperature."),
            ("the water had a low\u{2}", "dose effect.", "a low-dose effect."),
            ("the samples of the COVID\u{2}", "19 study.", "the COVID-19 study."),
            ("the samples of the non\u{2}", "European part.", "the non-European part."),
        ] {
            let lines = vec![
                line(50.0, 600.0, "This text shows that the low-dose effect stands somewhere else in it, too."),
                line(50.0, 570.0, &format!("After two days in the dark room of the laboratory {first}")),
                line(50.0, 558.0, second),
            ];
            let layout = layout(vec![page(lines)]);
            let reading = read(&layout, &texts(&layout), &[0]);
            assert!(passages(&reading)[1].ends_with(joined), "{:?}", passages(&reading));
        }
    }

    /// The child's answer becomes the same lines again; a line whose font is not in the list, or a page that is not as it
    /// should be, gives no lines for that page only, and an answer for another number of pages gives none at all.
    #[test]
    fn the_lines_survive_the_way_between_the_processes() {
        let mut first = page(sentence(600.0, "amber")).unwrap();
        first.lines.push(Line { as_sign: "o".into(), font: 1, pure: false, ..line(50.5, 500.1, "Green | 1.2") });
        first.turned.push("Stamp".into());
        first.hidden.push("Note".into());
        first.visible = Some("The amber sample".into());
        first.sides.push(Page { turn: 3, ..page(sentence(300.0, "brown")).unwrap() });
        let answer = json!({"layout": [page_to_value(&first), null, {"lines": "none"}], "fonts": [["Body", false], ["Head", true]], "outline": [["Results", 1, 4], ["Lost", 0, null]]});
        let read = Layout::from_answer(&answer, 3).unwrap();
        assert_eq!(read.pages, [Some(first.clone()), None, None]);
        assert_eq!(read.fonts[1], Font { name: "Head".into(), bold: true });
        assert_eq!(read.outline, [Entry { title: "Results".into(), level: 1, page: Some(4) }, Entry { title: "Lost".into(), level: 0, page: None }]);
        assert!(Layout::from_answer(&answer, 2).is_none());
        let short = json!({"layout": [page_to_value(&first)], "fonts": [["Body", false]]});
        assert_eq!(Layout::from_answer(&short, 1).unwrap().pages, [None]);
        assert!(Layout::from_answer(&json!({"pages": ["a"]}), 1).is_none());
    }
}
