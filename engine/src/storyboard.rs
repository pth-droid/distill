//! Storyboard look and targeting (change `video-analysis`, task F2): pure rules only.
//!
//! YouTube gives every video low-resolution storyboard sheets: a grid of
//! 320x180 tiles, one tile for each 10 seconds. This module measures each tile,
//! decides whether the tile looks like a slide, gives the verdict for the video
//! (early stop when nearly no tile looks like a slide) and chooses the moments
//! whose full frame is worth fetching.
//!
//! Every number here is the one measurement V0a fixed (`docs/changes/video-analysis.md`,
//! "V0a result"; scripts `features.py`, `rule.py`, `summarise.py`). The measures
//! are ported so that they give V0a's numbers on V0a's sheets: the colour
//! conversion is the one of libwebp (the sheets are WebP pictures, and V0a read
//! them with Pillow), the grey value and the 80x36 reduction are the ones of
//! Pillow. This module makes no network, tool or model call; `screen_fetch`
//! gets the pictures. Nothing in the running pipeline calls it yet.

// Nothing is wired into a job yet (task F2). Remove this line when the pipeline calls the module.
#![allow(dead_code)]

use serde_json::Value;


/// The storyboard level V0a measured: tiles of 320x180.
pub const TILE_WIDTH: usize = 320;
pub const TILE_HEIGHT: usize = 180;
/// Tile k shows the frame at k x 10 s (V0a part D: the time yt-dlp reports is early by 6 to 11 s).
pub const TILE_SECONDS: f64 = 10.0;

/// A grey step between two neighbouring pixels counts as an edge above this value.
pub const EDGE_STEP: i32 = 40;
/// A colour (4 bits per channel) is counted when it covers at least this share of the tile.
pub const COLOUR_SHARE: f64 = 0.002;

/// Frame-kind rule v2: `(edge >= 0.11 and ncol <= 90) or (top3 >= 0.40 and edge >= 0.02)`.
pub const RULE_EDGE: f64 = 0.11;
pub const RULE_COLOURS: usize = 90;
pub const RULE_TOP3: f64 = 0.40;
pub const RULE_TOP3_EDGE: f64 = 0.02;

/// The picture two tiles are compared on: the top 144 rows (the bottom 20%, with the spoken
/// subtitle line and brand bar, is cut off), reduced to 80x36 grey.
pub const SMALL_SOURCE_ROWS: usize = 144;
pub const SMALL_WIDTH: usize = 80;
pub const SMALL_HEIGHT: usize = 36;
/// Two tiles show the same screen when their mean absolute grey difference is below this (V0a: D = 6).
pub const SAME_SCREEN: f64 = 6.0;

/// Below this share of slide-like tiles the video has no slide-like screen: early stop.
/// V0a: 0.012 for the interview against 0.341 to 0.985 for the other six videos.
pub const EARLY_STOP_SHARE: f64 = 0.10;

/// Caps (decision F3): 40 moments per hour of video, 60 per video.
pub const MOMENTS_PER_HOUR: f64 = 40.0;
pub const MOMENTS_PER_VIDEO: usize = 60;
/// No moment lies inside the last seconds of the video (V0b: a section past the end fails).
pub const END_GUARD_SECONDS: f64 = 10.0;

/// The captions "near" a moment start between 25 s before it and 15 s after it (V0a part E).
pub const CAPTION_BEFORE_SECONDS: f64 = 25.0;
pub const CAPTION_AFTER_SECONDS: f64 = 15.0;
/// Spoken phrases that point at the screen (spec, targeting).
pub const SCREEN_PHRASES: [&str; 3] = ["bảng này", "biểu đồ", "như các bạn thấy"];

/// A decoded picture: 3 bytes (red, green, blue) per pixel, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

pub const Y4M_HEADER: &str = "the picture data does not start with a YUV4MPEG2 header";
pub const Y4M_LAYOUT: &str = "the picture data is not one 4:2:0 frame of a usable size";
pub const Y4M_SHORT: &str = "the picture data is shorter than its header says";
/// A sheet is 960x540; nothing near this limit is a storyboard sheet.
pub const MAX_PICTURE_SIDE: usize = 4096;

/// The three measures of rule v2 for one tile. `edge` and `top3` are rounded as V0a stored them
/// (4 and 3 decimals): V0a applied the rule to the stored values.
#[derive(Clone, Debug, PartialEq)]
pub struct Measures {
    /// Share of neighbouring pixel pairs (to the right and below) whose grey step is above 40.
    pub edge: f64,
    /// Number of 4-bit colours that each cover at least 0.2% of the tile.
    pub colours: usize,
    /// Share of the tile covered by its three most common 4-bit colours.
    pub top3: f64,
}

/// One storyboard tile with its measures.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// Position in the video: the tile shows second `index x 10`.
    pub index: usize,
    pub measures: Measures,
    /// Mean absolute grey difference to the tile before, rounded to 2 decimals; none for the first.
    pub change: Option<f64>,
    /// The 80x36 grey picture the change is measured on.
    pub small: Vec<u8>,
}

impl Tile {
    pub fn second(&self) -> f64 {
        self.index as f64 * TILE_SECONDS
    }

    pub fn slide_like(&self) -> bool {
        slide_like(&self.measures)
    }
}

pub const TILE_SIZE: &str = "a storyboard tile is not 320x180";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Early stop: the video shows faces or b-roll nearly all the time.
    NoSlideLikeScreen,
    SlideLikeScreen,
}

/// A stable slide-like stretch and the tile chosen from it.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// Position of the chosen tile in the tile list.
    pub position: usize,
    /// The second to fetch.
    pub second: f64,
    /// The second of the first tile of the stretch.
    pub from_second: f64,
    /// Number of tiles in the stretch.
    pub tiles: usize,
}

/// Why a moment was chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// A slide-like screen that stayed the same from `from_second` to the moment.
    StableSlide { from_second: f64 },
    /// The captions near the moment contain a number.
    CaptionNumber,
    /// The captions near the moment say this phrase.
    CaptionPhrase(&'static str),
    /// A chapter of the video's author starts in the stretch.
    ChapterStart,
    /// The stretch lies in a part that viewers replayed most.
    MostReplayed,
}

impl Reason {
    pub fn text(&self) -> String {
        match self {
            Reason::StableSlide { from_second } => {
                format!("a slide-like screen that stays the same from second {from_second}")
            }
            Reason::CaptionNumber => "the captions near this moment contain a number".into(),
            Reason::CaptionPhrase(phrase) => format!("the captions near this moment say \"{phrase}\""),
            Reason::ChapterStart => "a chapter of the video starts here".into(),
            Reason::MostReplayed => "viewers replayed this part most".into(),
        }
    }
}

/// A chosen moment: the second to fetch and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub second: f64,
    pub from_second: f64,
    pub tiles: usize,
    pub reasons: Vec<Reason>,
}

/// The result of the storyboard look for one video.
#[derive(Clone, Debug, PartialEq)]
pub struct Targeting {
    pub slide_like_share: f64,
    pub verdict: Verdict,
    /// Best first; empty after an early stop.
    pub moments: Vec<Moment>,
}

/// One 4:2:0 frame in the YUV4MPEG2 form FFmpeg writes (`-f yuv4mpegpipe -pix_fmt yuv420p`),
/// turned to RGB the way libwebp does it (limited-range BT.601 in 14-bit fixed point, chroma
/// widened with the 9-3-3-1 filter). For a WebP sheet FFmpeg passes the decoded planes through
/// unchanged, so the result is the picture Pillow gave V0a, pixel for pixel.
pub fn decode_y4m(bytes: &[u8]) -> Result<Picture, &'static str> {
    let line_end = bytes.iter().take(256).position(|byte| *byte == b'\n').ok_or(Y4M_HEADER)?;
    let header = std::str::from_utf8(&bytes[..line_end]).map_err(|_| Y4M_HEADER)?;
    let mut fields = header.split(' ');
    if fields.next() != Some("YUV4MPEG2") {
        return Err(Y4M_HEADER);
    }
    let (mut width, mut height, mut layout) = (None, None, "420jpeg");
    for field in fields {
        match field.split_at_checked(1) {
            Some(("W", value)) => width = value.parse::<usize>().ok(),
            Some(("H", value)) => height = value.parse::<usize>().ok(),
            Some(("C", value)) => layout = value,
            _ => {}
        }
    }
    let (Some(width), Some(height)) = (width, height) else {
        return Err(Y4M_LAYOUT);
    };
    let side = 1..=MAX_PICTURE_SIDE;
    if !side.contains(&width) || !side.contains(&height) || !["420", "420jpeg", "420mpeg2", "420paldv"].contains(&layout) {
        return Err(Y4M_LAYOUT);
    }
    let body = bytes[line_end + 1..].strip_prefix(b"FRAME\n").ok_or(Y4M_SHORT)?;
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    let (luma_size, chroma_size) = (width * height, chroma_width * chroma_height);
    if body.len() < luma_size + 2 * chroma_size {
        return Err(Y4M_SHORT);
    }
    let luma = &body[..luma_size];
    let u = widen_chroma(&body[luma_size..luma_size + chroma_size], chroma_width, width, height);
    let v = widen_chroma(&body[luma_size + chroma_size..luma_size + 2 * chroma_size], chroma_width, width, height);
    let mut rgb = Vec::with_capacity(luma_size * 3);
    let high = |value: i32, factor: i32| (value * factor) >> 8;
    let clip = |value: i32| if value < 0 { 0 } else if value > 16383 { 255 } else { (value >> 6) as u8 };
    for index in 0..luma_size {
        let (y, u, v) = (luma[index] as i32, u[index] as i32, v[index] as i32);
        rgb.push(clip(high(y, 19077) + high(v, 26149) - 14234));
        rgb.push(clip(high(y, 19077) - high(u, 6419) - high(v, 13320) + 8708));
        rgb.push(clip(high(y, 19077) + high(u, 33050) - 17685));
    }
    Ok(Picture { width, height, rgb })
}

/// libwebp's "fancy" chroma upsampling: each output sample mixes the four nearest chroma samples
/// with weights 9, 3, 3 and 1. The first and the last picture row use one chroma row only.
fn widen_chroma(plane: &[u8], chroma_width: usize, width: usize, height: usize) -> Vec<u8> {
    let chroma_height = plane.len() / chroma_width;
    let row = |index: usize| &plane[index * chroma_width..(index + 1) * chroma_width];
    let mut out = vec![0u8; width * height];
    // One call fills the picture row `top` from the chroma rows (near, far) and, when given, the
    // picture row below it from (far, near).
    let mut line = |near: &[u8], far: &[u8], top: usize, bottom: Option<usize>| {
        let at = |samples: &[u8], x: usize| samples[x] as u32;
        let (mut near_left, mut far_left) = (at(near, 0), at(far, 0));
        out[top * width] = ((3 * near_left + far_left + 2) >> 2) as u8;
        if let Some(bottom) = bottom {
            out[bottom * width] = ((3 * far_left + near_left + 2) >> 2) as u8;
        }
        for x in 1..=(width - 1) / 2 {
            let (near_here, far_here) = (at(near, x), at(far, x));
            let sum = near_left + near_here + far_left + far_here + 8;
            let cross = (sum + 2 * (near_here + far_left)) >> 3;
            let straight = (sum + 2 * (near_left + far_here)) >> 3;
            out[top * width + 2 * x - 1] = ((cross + near_left) >> 1) as u8;
            out[top * width + 2 * x] = ((straight + near_here) >> 1) as u8;
            if let Some(bottom) = bottom {
                out[bottom * width + 2 * x - 1] = ((straight + far_left) >> 1) as u8;
                out[bottom * width + 2 * x] = ((cross + far_here) >> 1) as u8;
            }
            (near_left, far_left) = (near_here, far_here);
        }
        if width % 2 == 0 {
            out[top * width + width - 1] = ((3 * near_left + far_left + 2) >> 2) as u8;
            if let Some(bottom) = bottom {
                out[bottom * width + width - 1] = ((3 * far_left + near_left + 2) >> 2) as u8;
            }
        }
    };
    line(row(0), row(0), 0, None);
    let (mut y, mut chroma) = (1, 1);
    while y + 1 < height {
        line(row(chroma - 1), row(chroma), y, Some(y + 1));
        y += 2;
        chroma += 1;
    }
    if height % 2 == 0 {
        line(row(chroma_height - 1), row(chroma_height - 1), height - 1, None);
    }
    out
}

/// Python's `round(value, digits)` for a value that is not negative: the nearest decimal of the
/// exact binary value, a tie to the even digit. (`chapters::py_round_digits` multiplies first,
/// which moves a value that lies next to a tie; V0a's stored measures need the exact rule.)
fn py_round(value: f64, digits: usize) -> f64 {
    // Rust prints the exact decimal expansion of a float; 120 places hold any value used here.
    let exact = format!("{value:.120}");
    let Some(point) = exact.find('.') else {
        return value;
    };
    let (kept, rest) = exact.split_at(point + 1 + digits);
    let step = 10f64.powi(-(digits as i32));
    let down: f64 = kept.parse().unwrap_or(value);
    let last_is_odd = kept.bytes().last().is_some_and(|digit| digit.is_ascii_digit() && (digit - b'0') % 2 == 1);
    let half = format!("5{}", "0".repeat(rest.len() - 1));
    let up = match rest.cmp(half.as_str()) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => last_is_odd,
    };
    if up {
        // Through the text again, so that 0.0731 is the float "0.0731" and not 0.073 + 0.0001.
        format!("{:.digits$}", down + step).parse().unwrap_or(down + step)
    } else {
        down
    }
}

/// Pillow's grey value "L" of each pixel.
fn grey(picture: &Picture) -> Vec<u8> {
    picture
        .rgb
        .chunks_exact(3)
        .map(|pixel| ((pixel[0] as u32 * 19595 + pixel[1] as u32 * 38470 + pixel[2] as u32 * 7471 + 0x8000) >> 16) as u8)
        .collect()
}

/// `edge`, `ncol` and `top3` of V0a's `features.py`.
pub fn measures(picture: &Picture) -> Measures {
    let (width, height) = (picture.width, picture.height);
    let pixels = width * height;
    if pixels == 0 || picture.rgb.len() != pixels * 3 {
        return Measures { edge: 0.0, colours: 0, top3: 0.0 };
    }
    let grey = grey(picture);
    let step = |left: usize, right: usize| (grey[left] as i32 - grey[right] as i32).abs() > EDGE_STEP;
    let mut edges = 0usize;
    for y in 0..height {
        for x in 0..width {
            let here = y * width + x;
            if x + 1 < width && step(here, here + 1) {
                edges += 1;
            }
            if y + 1 < height && step(here, here + width) {
                edges += 1;
            }
        }
    }
    let mut counts = vec![0usize; 4096];
    for pixel in picture.rgb.chunks_exact(3) {
        counts[((pixel[0] as usize >> 4) << 8) | ((pixel[1] as usize >> 4) << 4) | (pixel[2] as usize >> 4)] += 1;
    }
    let colours = counts.iter().filter(|count| **count as f64 >= COLOUR_SHARE * pixels as f64).count();
    counts.sort_unstable_by(|left, right| right.cmp(left));
    let top3: usize = counts[..3].iter().sum();
    Measures {
        edge: py_round(edges as f64 / pixels as f64, 4),
        colours,
        top3: py_round(top3 as f64 / pixels as f64, 3),
    }
}

/// Frame-kind rule v2 of V0a.
pub fn slide_like(measures: &Measures) -> bool {
    (measures.edge >= RULE_EDGE && measures.colours <= RULE_COLOURS)
        || (measures.top3 >= RULE_TOP3 && measures.edge >= RULE_TOP3_EDGE)
}

/// One pass of Pillow's `resize(..., BILINEAR)` for 8-bit pictures: every output sample is the
/// triangle-weighted mean of the input samples within `scale` of its centre, in 22-bit fixed point.
fn reduce_rows(input: &[u8], in_width: usize, out_width: usize) -> Vec<u8> {
    const BITS: u32 = 22;
    let scale = in_width as f64 / out_width as f64;
    let support = scale.max(1.0);
    let windows: Vec<(usize, Vec<i64>)> = (0..out_width)
        .map(|out| {
            let centre = (out as f64 + 0.5) * scale;
            let first = ((centre - support + 0.5) as i64).max(0) as usize;
            let last = (((centre + support + 0.5) as i64).max(0) as usize).min(in_width);
            let weights: Vec<f64> = (first..last)
                .map(|x| (1.0 - ((x as f64 - centre + 0.5) / support).abs()).max(0.0))
                .collect();
            let total: f64 = weights.iter().sum();
            let fixed = weights
                .iter()
                .map(|weight| {
                    let weight = if total != 0.0 { weight / total } else { *weight };
                    (0.5 + weight * (1u32 << BITS) as f64) as i64
                })
                .collect();
            (first, fixed)
        })
        .collect();
    let mut out = Vec::with_capacity(input.len() / in_width * out_width);
    for row in input.chunks_exact(in_width) {
        for (first, weights) in &windows {
            let mut sum = 1i64 << (BITS - 1);
            for (offset, weight) in weights.iter().enumerate() {
                sum += row[first + offset] as i64 * weight;
            }
            out.push((sum >> BITS).clamp(0, 255) as u8);
        }
    }
    out
}

fn transpose(input: &[u8], width: usize) -> Vec<u8> {
    let height = input.len() / width;
    let mut out = Vec::with_capacity(input.len());
    for x in 0..width {
        for y in 0..height {
            out.push(input[y * width + x]);
        }
    }
    out
}

/// The 80x36 grey picture of a 320x180 tile, or none for another size: the grey of the top 144
/// rows, reduced first across and then down, as Pillow does.
pub fn small_picture(tile: &Picture) -> Option<Vec<u8>> {
    if tile.width != TILE_WIDTH || tile.height != TILE_HEIGHT || tile.rgb.len() != TILE_WIDTH * TILE_HEIGHT * 3 {
        return None;
    }
    let grey = grey(tile);
    let across = reduce_rows(&grey[..TILE_WIDTH * SMALL_SOURCE_ROWS], TILE_WIDTH, SMALL_WIDTH);
    let down = reduce_rows(&transpose(&across, SMALL_WIDTH), SMALL_SOURCE_ROWS, SMALL_HEIGHT);
    Some(transpose(&down, SMALL_HEIGHT))
}

/// Mean absolute difference of two small pictures. Pictures that cannot be compared are different.
pub fn difference(left: &[u8], right: &[u8]) -> f64 {
    if left.is_empty() || left.len() != right.len() {
        return f64::INFINITY;
    }
    let sum: u64 = left.iter().zip(right).map(|(a, b)| a.abs_diff(*b) as u64).sum();
    sum as f64 / left.len() as f64
}

/// The change from one tile to the next as V0a stored it: the mean in single precision (numpy's
/// float32), rounded to 2 decimals.
fn stored_change(small: &[u8], before: &[u8]) -> f64 {
    if small.is_empty() || small.len() != before.len() {
        return f64::INFINITY;
    }
    let sum: u32 = small.iter().zip(before).map(|(a, b)| a.abs_diff(*b) as u32).sum();
    py_round((sum as f32 / small.len() as f32) as f64, 2)
}

/// The tiles of a video, made one sheet at a time: each sheet is measured and can be dropped before the next is
/// decoded, so a look never holds the sheets of a whole video (a video of 12 hours has about 170). What it keeps
/// is the tiles: their measures and their 80x36 picture, which the change measure and the repeat check use.
/// `rows` and `columns` are the grid of a full sheet; `tile_count` is the number of tiles the video has. The
/// last sheet can be smaller than the grid. A black tile among the last three is padding and is left out
/// (V0a's `sbfetch.py`).
pub struct TileScan {
    rows: usize,
    columns: usize,
    tile_count: usize,
    /// The position of the next tile of the video, padding included.
    index: usize,
    tiles: Vec<Tile>,
}

impl TileScan {
    pub fn new(rows: usize, columns: usize, tile_count: usize) -> Result<Self, &'static str> {
        if rows == 0 || columns == 0 {
            return Err(TILE_SIZE);
        }
        Ok(Self { rows, columns, tile_count, index: 0, tiles: Vec::new() })
    }

    /// Whether the last tile of the video was read: the sheets after it are not needed.
    pub fn is_full(&self) -> bool {
        self.index >= self.tile_count
    }

    /// Measures the tiles of the next sheet, in order.
    pub fn add_sheet(&mut self, sheet: &Picture) -> Result<(), &'static str> {
        let whole = sheet.width % TILE_WIDTH == 0 && sheet.height % TILE_HEIGHT == 0;
        if !whole || sheet.width == 0 || sheet.height == 0 || sheet.rgb.len() != sheet.width * sheet.height * 3 {
            return Err(TILE_SIZE);
        }
        for row in 0..self.rows.min(sheet.height / TILE_HEIGHT) {
            for column in 0..self.columns.min(sheet.width / TILE_WIDTH) {
                if self.index >= self.tile_count {
                    break;
                }
                let mut rgb = Vec::with_capacity(TILE_WIDTH * TILE_HEIGHT * 3);
                for y in row * TILE_HEIGHT..(row + 1) * TILE_HEIGHT {
                    let start = (y * sheet.width + column * TILE_WIDTH) * 3;
                    rgb.extend_from_slice(&sheet.rgb[start..start + TILE_WIDTH * 3]);
                }
                let padding = self.index > 0 && self.index + 3 >= self.tile_count && rgb.iter().all(|value| *value < 8);
                if !padding {
                    let picture = Picture { width: TILE_WIDTH, height: TILE_HEIGHT, rgb };
                    let small = small_picture(&picture).ok_or(TILE_SIZE)?;
                    let change = self.tiles.last().map(|before| stored_change(&small, &before.small));
                    self.tiles.push(Tile { index: self.index, measures: measures(&picture), change, small });
                }
                self.index += 1;
            }
        }
        Ok(())
    }

    pub fn finish(self) -> Vec<Tile> {
        self.tiles
    }
}

/// The tiles of a video from all its sheets at once, in order (see `TileScan`).
pub fn tiles_of(sheets: &[Picture], rows: usize, columns: usize, tile_count: usize) -> Result<Vec<Tile>, &'static str> {
    let mut scan = TileScan::new(rows, columns, tile_count)?;
    for sheet in sheets {
        scan.add_sheet(sheet)?;
    }
    Ok(scan.finish())
}
pub fn slide_like_share(tiles: &[Tile]) -> f64 {
    if tiles.is_empty() {
        return 0.0;
    }
    tiles.iter().filter(|tile| tile.slide_like()).count() as f64 / tiles.len() as f64
}

pub fn verdict(tiles: &[Tile]) -> Verdict {
    if slide_like_share(tiles) < EARLY_STOP_SHARE {
        Verdict::NoSlideLikeScreen
    } else {
        Verdict::SlideLikeScreen
    }
}

/// Stretches of slide-like tiles that show the same screen, as positions in `tiles` (V0a's
/// `rule.py`): a slide-like tile joins the stretch before it when its change is below 6;
/// otherwise it starts a new stretch.
pub fn stretches(tiles: &[Tile]) -> Vec<Vec<usize>> {
    let mut found: Vec<Vec<usize>> = Vec::new();
    let mut open = false;
    for (position, tile) in tiles.iter().enumerate() {
        if !tile.slide_like() {
            open = false;
        } else if open && tile.change.is_some_and(|change| change < SAME_SCREEN) {
            found.last_mut().expect("an open stretch").push(position);
        } else {
            found.push(vec![position]);
            open = true;
        }
    }
    found
}

/// One candidate for each stretch of two tiles or more, in video order, before the repeat check.
/// The tile taken is the last of the stretch (V0a), or the last one that is not inside the final
/// 10 s of the video; never the first tile of the stretch, which can show a transition.
pub fn stable_candidates(tiles: &[Tile], duration: f64) -> Vec<Candidate> {
    stretches(tiles)
        .iter()
        .filter_map(|stretch| {
            let position = *stretch[1..].iter().rev().find(|position| tiles[**position].second() <= duration - END_GUARD_SECONDS)?;
            Some(Candidate {
                position,
                second: tiles[position].second(),
                from_second: tiles[stretch[0]].second(),
                tiles: stretch.len(),
            })
        })
        .collect()
}

/// The repeat check of V0a's `summarise.py`: a candidate whose small picture differs by less
/// than 6 from the one of any earlier candidate shows a slide that came back, and is left out.
pub fn without_repeats(candidates: Vec<Candidate>, tiles: &[Tile]) -> Vec<Candidate> {
    let mut seen: Vec<&[u8]> = Vec::new();
    let mut kept = Vec::new();
    for candidate in candidates {
        let Some(tile) = tiles.get(candidate.position) else { continue };
        let new = seen.iter().all(|earlier| difference(&tile.small, earlier) >= SAME_SCREEN);
        seen.push(&tile.small);
        if new {
            kept.push(candidate);
        }
    }
    kept
}

/// The number of moments the caps allow for a video of this length: 40 for each hour, rounded
/// down, at most 60, and at least 1 for any video.
pub fn moment_cap(duration: f64) -> usize {
    if !(duration > 0.0) || !duration.is_finite() {
        return 0;
    }
    ((MOMENTS_PER_HOUR * duration / 3600.0).floor() as usize).clamp(1, MOMENTS_PER_VIDEO)
}

fn caption_reasons(source: &Value, second: f64) -> Vec<Reason> {
    let mut number = false;
    let mut phrases = [false; SCREEN_PHRASES.len()];
    let snippets = source.get("snippets").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    for snippet in snippets {
        let (Some(start), Some(text)) = (snippet.get("start").and_then(Value::as_f64), snippet.get("text").and_then(Value::as_str)) else {
            continue;
        };
        if start < second - CAPTION_BEFORE_SECONDS || start > second + CAPTION_AFTER_SECONDS {
            continue;
        }
        number |= text.bytes().any(|byte| byte.is_ascii_digit());
        let text = crate::screen::nfc(text).to_lowercase();
        for (found, phrase) in phrases.iter_mut().zip(SCREEN_PHRASES) {
            *found |= text.contains(phrase);
        }
    }
    let mut reasons = Vec::new();
    if number {
        reasons.push(Reason::CaptionNumber);
    }
    reasons.extend(phrases.iter().zip(SCREEN_PHRASES).filter(|(found, _)| **found).map(|(_, phrase)| Reason::CaptionPhrase(phrase)));
    reasons
}

/// The starts of the chapters the video's author wrote (the same mark Y1 trusts for chapters).
fn author_chapter_starts(source: &Value) -> Vec<f64> {
    let Some(metadata) = source.get("metadata") else {
        return Vec::new();
    };
    if metadata.get("author_chapters").and_then(Value::as_bool) != Some(true) {
        return Vec::new();
    }
    metadata
        .get("chapters")
        .and_then(Value::as_array)
        .map(|chapters| chapters.iter().filter_map(|chapter| chapter.get("start").and_then(Value::as_f64)).collect())
        .unwrap_or_default()
}

/// The candidates as moments with their reasons, best first, cut to the caps. Order: more
/// reasons first; then the longer stretch; then the earlier moment. Every reason counts as one.
pub fn rank(candidates: &[Candidate], source: &Value, duration: f64) -> Vec<Moment> {
    let chapters = author_chapter_starts(source);
    let replayed = crate::most_replayed::counted_parts(source);
    let mut moments: Vec<Moment> = candidates
        .iter()
        .map(|candidate| {
            let mut reasons = vec![Reason::StableSlide { from_second: candidate.from_second }];
            reasons.extend(caption_reasons(source, candidate.second));
            // A tile shows what changed since the tile before it: a chapter that starts up to one
            // tile before the stretch starts with this screen.
            if chapters.iter().any(|start| *start >= candidate.from_second - TILE_SECONDS && *start <= candidate.second) {
                reasons.push(Reason::ChapterStart);
            }
            if crate::most_replayed::overlaps(&replayed, candidate.from_second, candidate.second) {
                reasons.push(Reason::MostReplayed);
            }
            Moment { second: candidate.second, from_second: candidate.from_second, tiles: candidate.tiles, reasons }
        })
        .collect();
    moments.sort_by(|left, right| {
        right
            .reasons
            .len()
            .cmp(&left.reasons.len())
            .then(right.tiles.cmp(&left.tiles))
            .then(left.second.total_cmp(&right.second))
    });
    moments.truncate(moment_cap(duration));
    moments
}

/// The whole storyboard look: verdict and moments. After an early stop there is no moment.
pub fn target(tiles: &[Tile], source: &Value, duration: f64) -> Targeting {
    let slide_like_share = slide_like_share(tiles);
    let verdict = verdict(tiles);
    let moments = match verdict {
        Verdict::NoSlideLikeScreen => Vec::new(),
        Verdict::SlideLikeScreen => rank(&without_repeats(stable_candidates(tiles, duration), tiles), source, duration),
    };
    Targeting { slide_like_share, verdict, moments }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Read;

    /// A file of the drawn samples (`testdata/storyboard/make_synthetic.py` draws every picture;
    /// none comes from a video): `sheet.y4m`, one WebP sheet of 3x3 tiles as FFmpeg decodes it, and
    /// `small.bin`, Pillow's 80x36 picture of each tile.
    pub(crate) fn sample(name: &str) -> Vec<u8> {
        let bytes: &[u8] = include_bytes!("testdata/storyboard/synthetic_samples.zip");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut file = archive.by_name(name).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        data
    }

    /// What Pillow and numpy give for the drawn sheet, with V0a's method.
    pub(crate) fn synthetic() -> Value {
        serde_json::from_str(include_str!("testdata/storyboard/synthetic_expected.json")).unwrap()
    }

    pub(crate) fn synthetic_tiles() -> Vec<Tile> {
        tiles_of(&[decode_y4m(&sample("sheet.y4m")).unwrap()], 3, 3, 9).unwrap()
    }

    pub(crate) fn sha256(data: &[u8]) -> String {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(data))
    }

    /// V0a's numbers (no pictures): the measures of every tile of three videos and V0a's results.
    pub(crate) fn v0a() -> Value {
        serde_json::from_str(include_str!("testdata/storyboard/v0a_measures.json")).unwrap()
    }

    /// The tiles of a V0a video from the stored measures (no pictures).
    pub(crate) fn v0a_tiles(video: &Value) -> Vec<Tile> {
        video["tiles"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(index, row)| Tile {
                index,
                measures: Measures {
                    edge: row[0].as_f64().unwrap(),
                    colours: row[1].as_u64().unwrap() as usize,
                    top3: row[2].as_f64().unwrap(),
                },
                change: row[3].as_f64(),
                small: Vec::new(),
            })
            .collect()
    }

    fn y4m(width: usize, height: usize, y: &[u8], u: &[u8], v: &[u8]) -> Vec<u8> {
        let mut data = format!("YUV4MPEG2 W{width} H{height} F25:1 Ip A0:0 C420jpeg XYSCSS=420JPEG\nFRAME\n").into_bytes();
        data.extend_from_slice(y);
        data.extend_from_slice(u);
        data.extend_from_slice(v);
        data
    }

    fn flat(width: usize, height: usize, colour: [u8; 3]) -> Picture {
        Picture { width, height, rgb: colour.iter().copied().cycle().take(width * height * 3).collect() }
    }

    /// A picture from a function of (x, y).
    fn drawn(width: usize, height: usize, colour: impl Fn(usize, usize) -> [u8; 3]) -> Picture {
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                rgb.extend_from_slice(&colour(x, y));
            }
        }
        Picture { width, height, rgb }
    }

    fn tile(index: usize, slide: bool, change: Option<f64>) -> Tile {
        let measures = if slide {
            Measures { edge: 0.12, colours: 20, top3: 0.5 }
        } else {
            Measures { edge: 0.01, colours: 200, top3: 0.1 }
        };
        Tile { index, measures, change, small: vec![(index % 250) as u8; SMALL_WIDTH * SMALL_HEIGHT] }
    }

    /// Slide-like tiles; `changes[k]` is the change of tile k from the one before.
    fn slides(changes: &[f64]) -> Vec<Tile> {
        changes.iter().enumerate().map(|(index, change)| tile(index, true, (index > 0).then_some(*change))).collect()
    }

    #[test]
    fn y4m_colours_follow_the_webp_conversion() {
        // Limited-range BT.601 as libwebp computes it: white, black and a saturated red.
        let picture = decode_y4m(&y4m(2, 2, &[235, 16, 81, 81], &[128], &[128])).unwrap();
        assert_eq!((picture.width, picture.height), (2, 2));
        assert_eq!(&picture.rgb[..6], &[255, 255, 255, 0, 0, 0]);
        let red = decode_y4m(&y4m(2, 2, &[81; 4], &[90], &[240])).unwrap();
        assert_eq!(&red.rgb[..3], &[254, 0, 0]);
    }

    #[test]
    fn y4m_that_is_not_one_420_frame_is_refused() {
        assert_eq!(decode_y4m(b"RIFF....WEBP"), Err(Y4M_HEADER));
        assert_eq!(decode_y4m(b"YUV4MPEG2 W2 H2 C444\nFRAME\n012345678901"), Err(Y4M_LAYOUT));
        assert_eq!(decode_y4m(b"YUV4MPEG2 W0 H2 C420jpeg\nFRAME\n"), Err(Y4M_LAYOUT));
        assert_eq!(decode_y4m(b"YUV4MPEG2 W99999 H2 C420jpeg\nFRAME\n"), Err(Y4M_LAYOUT));
        assert_eq!(decode_y4m(b"YUV4MPEG2 H2 C420jpeg\nFRAME\n"), Err(Y4M_LAYOUT));
        let mut short = y4m(2, 2, &[81; 4], &[90], &[240]);
        short.pop();
        assert_eq!(decode_y4m(&short), Err(Y4M_SHORT));
        assert_eq!(decode_y4m(b"YUV4MPEG2 W2 H2 C420jpeg\nNOFRAME\n012345"), Err(Y4M_SHORT));
    }

    #[test]
    fn a_flat_picture_has_no_edge_and_one_colour() {
        let measured = measures(&flat(320, 180, [10, 200, 30]));
        assert_eq!(measured, Measures { edge: 0.0, colours: 1, top3: 1.0 });
    }

    #[test]
    fn edges_count_grey_steps_above_40_to_the_right_and_below() {
        // Black and white columns: every pair to the right is an edge, no pair below is.
        let stripes = drawn(320, 180, |x, _| if x % 2 == 0 { [0, 0, 0] } else { [255, 255, 255] });
        let measured = measures(&stripes);
        assert_eq!(measured.edge, 0.9969); // 319 * 180 / (320 * 180), 4 decimals
        assert_eq!(measured.colours, 2);
        assert_eq!(measured.top3, 1.0);
        // A grey step of exactly 40 is not an edge; 41 is.
        let step = |high: u8| measures(&drawn(320, 180, |x, _| if x < 160 { [0, 0, 0] } else { [high; 3] })).edge;
        assert_eq!(step(40), 0.0);
        assert_eq!(step(41), 0.0031); // 180 / 57600
    }

    #[test]
    fn colours_count_only_those_that_cover_a_fifth_of_a_percent() {
        // 57600 pixels: 0.2% is 115.2, so 116 pixels count and 115 do not.
        let picture = drawn(320, 180, |x, y| {
            let n = y * 320 + x;
            if n < 116 {
                [255, 0, 0]
            } else if n < 231 {
                [0, 255, 0]
            } else if n < 30000 {
                [0, 0, 255]
            } else {
                [16, 16, 16]
            }
        });
        let measured = measures(&picture);
        assert_eq!(measured.colours, 3);
        assert_eq!(measured.top3, 0.998); // (57600 - 115) / 57600 = 0.998003
        // Colours are compared on 4 bits per channel: 16 and 31 are one colour, 32 is another.
        let near = measures(&drawn(320, 180, |x, _| if x < 160 { [16, 16, 16] } else { [31, 31, 31] }));
        assert_eq!(near.colours, 1);
    }

    #[test]
    fn measures_are_rounded_as_python_rounds_them() {
        assert_eq!(py_round(0.0731, 4), 0.0731);
        assert_eq!(py_round(0.07314, 4), 0.0731);
        assert_eq!(py_round(0.07316, 4), 0.0732);
        assert_eq!(py_round(0.99996, 4), 1.0);
        assert_eq!(py_round(0.0, 3), 0.0);
        assert_eq!(py_round(22.07, 2), 22.07);
        // An exact tie goes to the even digit: 0.03125 and 0.09375 are exact in binary.
        assert_eq!(py_round(0.03125, 4), 0.0312);
        assert_eq!(py_round(0.09375, 4), 0.0938);
        // 0.00015 is not exact: the float is just below the tie, and Python gives 0.0001.
        assert_eq!(py_round(0.00015, 4), 0.0001);
        // 197 edge pairs of 57600: the float lies just above 0.00342013..., not a tie.
        assert_eq!(py_round(197.0 / 57600.0, 4), 0.0034);
    }

    #[test]
    fn rule_v2_decides_slide_like() {
        let rule = |edge, colours, top3| slide_like(&Measures { edge, colours, top3 });
        assert!(rule(0.11, 90, 0.0));
        assert!(!rule(0.1099, 90, 0.0));
        assert!(!rule(0.11, 91, 0.0));
        assert!(rule(0.02, 500, 0.40));
        assert!(!rule(0.0199, 500, 0.40));
        assert!(!rule(0.02, 500, 0.399));
        assert!(!rule(0.0, 1, 1.0)); // a black tile is not a slide
    }

    #[test]
    fn the_small_picture_is_pillows_bilinear_reduction_of_the_top_144_rows() {
        // Left half black, right half white: the two columns at the border mix 1/8 and 7/8.
        let halves = drawn(320, 180, |x, y| if y >= 144 { [255, 0, 255] } else if x < 160 { [0, 0, 0] } else { [255, 255, 255] });
        let small = small_picture(&halves).unwrap();
        assert_eq!(small.len(), SMALL_WIDTH * SMALL_HEIGHT);
        for row in small.chunks(SMALL_WIDTH) {
            assert!(row[..39].iter().all(|value| *value == 0));
            assert_eq!(&row[39..41], &[32, 223]);
            assert!(row[41..].iter().all(|value| *value == 255));
        }
        // Grey is Pillow's "L": (R*19595 + G*38470 + B*7471 + 0x8000) >> 16.
        assert!(small_picture(&flat(320, 180, [255, 0, 0])).unwrap().iter().all(|value| *value == 76));
        assert_eq!(small_picture(&flat(160, 90, [0, 0, 0])), None);
    }

    #[test]
    fn difference_is_the_mean_absolute_grey_difference() {
        assert_eq!(difference(&[10, 20, 30, 40], &[10, 26, 24, 40]), 3.0);
        assert_eq!(difference(&[1, 2], &[1, 2]), 0.0);
        assert_eq!(difference(&[1, 2], &[1]), f64::INFINITY);
        assert_eq!(difference(&[], &[]), f64::INFINITY);
    }

    #[test]
    fn tiles_are_read_row_by_row_and_stop_at_the_tile_count() {
        // One sheet of 2x2 tiles with a different grey per tile, then a sheet with one row of 2.
        let grey = |value: u8| [value; 3];
        let first = drawn(640, 360, |x, y| grey(((y / 180) * 2 + x / 320) as u8 * 40 + 20));
        let second = drawn(640, 180, |x, _| grey((4 + x / 320) as u8 * 40 + 20));
        let tiles = tiles_of(&[first.clone(), second.clone()], 2, 2, 6).unwrap();
        assert_eq!(tiles.iter().map(|tile| tile.index).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
        assert_eq!(tiles.iter().map(|tile| tile.small[0]).collect::<Vec<_>>(), [20, 60, 100, 140, 180, 220]);
        assert_eq!(tiles[0].change, None);
        assert_eq!(tiles[1].change, Some(40.0));
        assert_eq!(tiles[1].second(), 10.0);
        // The video has 5 tiles: the 6th picture of the grid is padding and is not read.
        assert_eq!(tiles_of(&[first, second], 2, 2, 5).unwrap().len(), 5);
    }

    /// A look takes the sheets one at a time and drops each after its tiles are measured; the tiles are the same
    /// as `tiles_of` gives for the same sheets, whatever the cut (so the verdict and the moments are the same).
    #[test]
    fn a_scan_of_the_sheets_one_at_a_time_gives_the_tiles_of_tiles_of() {
        let grey = |value: u8| [value; 3];
        let first = drawn(640, 360, |x, y| grey(((y / 180) * 2 + x / 320) as u8 * 40 + 20));
        let second = drawn(640, 180, |x, _| grey((4 + x / 320) as u8 * 40 + 20));
        let scanned = |sheets: &[&Picture], count: usize| {
            let mut scan = TileScan::new(2, 2, count).unwrap();
            for sheet in sheets {
                scan.add_sheet(sheet).unwrap();
            }
            scan.finish()
        };
        for count in [6, 5, 4, 1] {
            assert_eq!(scanned(&[&first, &second], count), tiles_of(&[first.clone(), second.clone()], 2, 2, count).unwrap(), "{count} tiles");
        }
        // Padding at the end of the video, and a dark tile in the middle of it.
        let sheet = drawn(960, 180, |x, _| if x < 640 { [90, 90, 90] } else { [3, 3, 3] });
        let mut scan = TileScan::new(1, 3, 3).unwrap();
        scan.add_sheet(&sheet).unwrap();
        assert_eq!(scan.finish(), tiles_of(&[sheet.clone()], 1, 3, 3).unwrap());
        // The drawn sheet of the tests, and the sheet that is no grid of tiles.
        let drawn_sheet = decode_y4m(&sample("sheet.y4m")).unwrap();
        let mut scan = TileScan::new(3, 3, 9).unwrap();
        scan.add_sheet(&drawn_sheet).unwrap();
        assert_eq!(scan.finish(), synthetic_tiles());
        assert_eq!(TileScan::new(0, 1, 1).err(), Some(TILE_SIZE));
        assert_eq!(TileScan::new(1, 1, 1).unwrap().add_sheet(&flat(300, 180, [0; 3])), Err(TILE_SIZE));
    }

    /// The scan says when the video's last tile was read, so that no more sheet is fetched.
    #[test]
    fn a_scan_is_full_when_the_last_tile_of_the_video_was_read() {
        let sheet = drawn(640, 360, |x, y| [((y / 180) * 2 + x / 320) as u8 * 40 + 20; 3]);
        let mut scan = TileScan::new(2, 2, 6).unwrap();
        assert!(!scan.is_full());
        scan.add_sheet(&sheet).unwrap();
        assert!(!scan.is_full(), "4 of 6 tiles");
        scan.add_sheet(&sheet).unwrap();
        assert!(scan.is_full(), "the sheet after the sixth tile is not needed");
        assert_eq!(scan.finish().len(), 6);
        assert!(TileScan::new(2, 2, 0).unwrap().is_full());
    }
    #[test]
    fn a_black_padding_tile_at_the_end_is_skipped() {
        let sheet = drawn(960, 180, |x, _| if x < 640 { [90, 90, 90] } else { [3, 3, 3] });
        let tiles = tiles_of(&[sheet.clone()], 1, 3, 3).unwrap();
        assert_eq!(tiles.iter().map(|tile| tile.index).collect::<Vec<_>>(), [0, 1]);
        // A dark tile in the middle of a video is a tile like any other.
        let dark_first = drawn(960, 180, |x, _| if x < 320 { [3, 3, 3] } else { [90, 90, 90] });
        assert_eq!(tiles_of(&[dark_first, sheet.clone(), sheet], 1, 3, 9).unwrap().len(), 8);
    }

    #[test]
    fn a_sheet_that_is_not_a_grid_of_320x180_tiles_is_refused() {
        assert_eq!(tiles_of(&[flat(300, 180, [0; 3])], 1, 1, 1), Err(TILE_SIZE));
        assert_eq!(tiles_of(&[flat(320, 170, [0; 3])], 1, 1, 1), Err(TILE_SIZE));
        assert_eq!(tiles_of(&[flat(320, 180, [0; 3])], 0, 1, 1), Err(TILE_SIZE));
        let mut broken = flat(320, 180, [0; 3]);
        broken.rgb.pop();
        assert_eq!(tiles_of(&[broken], 1, 1, 1), Err(TILE_SIZE));
    }

    #[test]
    fn the_early_stop_is_below_a_tenth_of_slide_like_tiles() {
        let video = |slides: usize| -> Vec<Tile> { (0..100).map(|index| tile(index, index < slides, Some(1.0))).collect() };
        assert_eq!(slide_like_share(&video(9)), 0.09);
        assert_eq!(verdict(&video(9)), Verdict::NoSlideLikeScreen);
        assert_eq!(verdict(&video(10)), Verdict::SlideLikeScreen);
        assert_eq!(verdict(&[]), Verdict::NoSlideLikeScreen);
    }

    #[test]
    fn a_stretch_is_a_run_of_slide_like_tiles_that_show_the_same_screen() {
        // Tiles 0-2 one slide, tile 3 a new slide (change 30) that stays for 4 and 5.
        let tiles = slides(&[0.0, 2.0, 5.99, 30.0, 1.0, 1.0]);
        assert_eq!(stretches(&tiles), vec![vec![0, 1, 2], vec![3, 4, 5]]);
        // A change of exactly 6 starts a new stretch.
        assert_eq!(stretches(&slides(&[0.0, 6.0])), vec![vec![0], vec![1]]);
        // A tile that is not slide-like ends a stretch and starts none.
        let mut mixed = slides(&[0.0, 1.0, 1.0, 1.0, 1.0]);
        mixed[2] = tile(2, false, Some(1.0));
        assert_eq!(stretches(&mixed), vec![vec![0, 1], vec![3, 4]]);
    }

    #[test]
    fn each_stretch_of_two_tiles_or_more_gives_its_last_tile() {
        let tiles = slides(&[0.0, 2.0, 2.0, 30.0, 30.0, 1.0]);
        let found = stable_candidates(&tiles, 600.0);
        assert_eq!(
            found,
            vec![
                Candidate { position: 2, second: 20.0, from_second: 0.0, tiles: 3 },
                Candidate { position: 5, second: 50.0, from_second: 40.0, tiles: 2 },
            ]
        );
    }

    #[test]
    fn no_moment_lies_in_the_last_ten_seconds() {
        // 6 tiles at 0..50 s. Video of 55 s: second 50 is inside the last 10 s, second 40 is not.
        let tiles = slides(&[0.0, 30.0, 30.0, 30.0, 1.0, 1.0]);
        let found = stable_candidates(&tiles, 55.0);
        assert_eq!(found, vec![Candidate { position: 4, second: 40.0, from_second: 30.0, tiles: 3 }]);
        // Exactly 10 s before the end is allowed.
        assert_eq!(stable_candidates(&tiles, 60.0)[0].second, 50.0);
        // The first tile of a stretch is never taken: it can be the middle of a transition.
        assert_eq!(stable_candidates(&tiles, 45.0), vec![]);
        assert_eq!(stable_candidates(&tiles, 0.0), vec![]);
    }

    #[test]
    fn a_slide_that_comes_back_is_one_moment() {
        let mut tiles = slides(&[0.0, 1.0, 30.0, 1.0, 30.0, 1.0]);
        let picture = |value: u8| vec![value; SMALL_WIDTH * SMALL_HEIGHT];
        tiles[1].small = picture(100);
        tiles[3].small = picture(200);
        tiles[5].small = picture(105); // the first slide again: difference 5
        let all = stable_candidates(&tiles, 600.0);
        assert_eq!(all.len(), 3);
        let kept = without_repeats(all.clone(), &tiles);
        assert_eq!(kept.iter().map(|candidate| candidate.second).collect::<Vec<_>>(), [10.0, 30.0]);
        // A difference of exactly 6 is another slide.
        tiles[5].small = picture(106);
        assert_eq!(without_repeats(all, &tiles).len(), 3);
    }

    #[test]
    fn the_caps_are_40_per_hour_and_60_per_video() {
        assert_eq!(moment_cap(3600.0), 40);
        assert_eq!(moment_cap(1171.0), 13); // 0.325 h
        assert_eq!(moment_cap(5400.0), 60);
        assert_eq!(moment_cap(36000.0), 60);
        assert_eq!(moment_cap(60.0), 1); // a short video is not cut to no moment at all
        assert_eq!(moment_cap(0.0), 0);
        assert_eq!(moment_cap(f64::NAN), 0);
    }

    fn candidate(second: f64, tiles: usize) -> Candidate {
        Candidate { position: (second / 10.0) as usize, second, from_second: second - (tiles as f64 - 1.0) * 10.0, tiles }
    }

    fn source(snippets: Value, metadata: Value) -> Value {
        json!({"video_id": "TestVideo01", "origin": "generated_captions", "snippets": snippets, "metadata": metadata})
    }

    #[test]
    fn every_moment_carries_the_stable_slide_reason() {
        let moments = rank(&[candidate(100.0, 3)], &json!({}), 3600.0);
        assert_eq!(
            moments,
            vec![Moment { second: 100.0, from_second: 80.0, tiles: 3, reasons: vec![Reason::StableSlide { from_second: 80.0 }] }]
        );
        assert!(moments[0].reasons[0].text().contains("from second 80"));
    }

    #[test]
    fn captions_near_the_moment_with_a_number_or_a_screen_phrase_are_reasons() {
        let captions = json!([
            {"start": 74.9, "text": "doanh thu 500 tỷ"},          // 25.1 s before: too early
            {"start": 75.0, "text": "Như các bạn thấy ở đây"},    // phrase, any letter case
            {"start": 115.0, "text": "tăng 12%"},                 // 15 s after: counts
            {"start": 115.1, "text": "biểu đồ"},                  // too late
            {"start": 300.0, "text": "nhìn vào bảng này"},
            {"start": 500.0, "text": "không có gì"},
        ]);
        let moments = rank(&[candidate(100.0, 2), candidate(300.0, 2), candidate(500.0, 2)], &source(captions, json!({})), 3600.0);
        let reasons = |second: f64| moments.iter().find(|moment| moment.second == second).unwrap().reasons[1..].to_vec();
        assert_eq!(reasons(100.0), vec![Reason::CaptionNumber, Reason::CaptionPhrase("như các bạn thấy")]);
        assert_eq!(reasons(300.0), vec![Reason::CaptionPhrase("bảng này")]);
        assert_eq!(reasons(500.0), vec![]);
        // A phrase typed with combining marks is the same phrase.
        let decomposed = json!([{"start": 100.0, "text": "bie\u{0302}\u{0309}u đo\u{0302}\u{0300}"}]);
        let moments = rank(&[candidate(100.0, 2)], &source(decomposed, json!({})), 3600.0);
        assert_eq!(moments[0].reasons[1..], [Reason::CaptionPhrase("biểu đồ")]);
    }

    #[test]
    fn an_author_chapter_start_and_a_most_replayed_part_are_reasons() {
        // The stretch of the moment at 100 s runs from 80 s; a chapter at 75 s is one tile before it.
        let chapters = json!([{"title": "Mở đầu", "start": 0.0, "end": 75.0}, {"title": "Số liệu", "start": 75.0, "end": 400.0}]);
        let heatmap: Vec<Value> = (0..100)
            .map(|point| json!({"start": point as f64 * 10.0, "end": point as f64 * 10.0 + 10.0, "value": if point == 30 { 1.0 } else { 0.1 }}))
            .collect();
        let with = source(json!([]), json!({"author_chapters": true, "chapters": chapters, "heatmap": heatmap}));
        let moments = rank(&[candidate(100.0, 3), candidate(200.0, 2), candidate(310.0, 2)], &with, 3600.0);
        let reasons = |second: f64| moments.iter().find(|moment| moment.second == second).unwrap().reasons[1..].to_vec();
        assert_eq!(reasons(100.0), vec![Reason::ChapterStart]);
        assert_eq!(reasons(200.0), vec![]);
        assert_eq!(reasons(310.0), vec![Reason::MostReplayed]);
        // Chapters that the author did not write are not used.
        let unsure = source(json!([]), json!({"author_chapters": false, "chapters": chapters}));
        assert_eq!(rank(&[candidate(100.0, 3)], &unsure, 3600.0)[0].reasons.len(), 1);
    }

    #[test]
    fn moments_are_ordered_by_reasons_then_length_then_time_and_cut_to_the_cap() {
        let captions = json!([{"start": 400.0, "text": "biểu đồ 5%"}, {"start": 200.0, "text": "7 lần"}]);
        let all = [candidate(100.0, 2), candidate(200.0, 2), candidate(300.0, 4), candidate(400.0, 2), candidate(500.0, 4)];
        let source = source(captions, json!({}));
        let order = |duration: f64| rank(&all, &source, duration).iter().map(|moment| moment.second).collect::<Vec<_>>();
        // 400: two caption reasons; 200: one; then the longer stretches, earlier first; then 100.
        assert_eq!(order(3600.0), [400.0, 200.0, 300.0, 500.0, 100.0]);
        // 270 s of video allow 3 moments.
        assert_eq!(order(270.0), [400.0, 200.0, 300.0]);
        // The same input gives the same list.
        assert_eq!(rank(&all, &source, 3600.0), rank(&all, &source, 3600.0));
    }

    #[test]
    fn the_cap_of_60_per_video_holds_for_a_long_video() {
        let many: Vec<Candidate> = (0..200).map(|index| candidate(index as f64 * 100.0 + 50.0, 2)).collect();
        let moments = rank(&many, &json!({}), 6.0 * 3600.0);
        assert_eq!(moments.len(), MOMENTS_PER_VIDEO);
        assert_eq!(moments[59].second, 5950.0);
    }

    #[test]
    fn a_video_without_slide_like_screens_stops_early_with_no_moment() {
        let mut tiles: Vec<Tile> = (0..100).map(|index| tile(index, false, Some(1.0))).collect();
        // A short stable slide-like stretch does not undo the early stop.
        for index in 10..13 {
            tiles[index] = tile(index, true, Some(1.0));
        }
        let result = target(&tiles, &json!({}), 1000.0);
        assert_eq!(result.verdict, Verdict::NoSlideLikeScreen);
        assert_eq!(result.slide_like_share, 0.03);
        assert_eq!(result.moments, vec![]);
    }

    #[test]
    fn the_whole_look_gives_the_moments_of_a_slide_video() {
        let mut tiles = slides(&[0.0, 1.0, 30.0, 1.0, 30.0, 1.0, 1.0]);
        let picture = |value: u8| vec![value; SMALL_WIDTH * SMALL_HEIGHT];
        tiles[1].small = picture(100);
        tiles[3].small = picture(200);
        tiles[6].small = picture(101); // the first slide again
        let result = target(&tiles, &json!({}), 3600.0);
        assert_eq!(result.verdict, Verdict::SlideLikeScreen);
        assert_eq!(result.slide_like_share, 1.0);
        assert_eq!(result.moments.iter().map(|moment| moment.second).collect::<Vec<_>>(), [10.0, 30.0]);
    }

    // ---- A drawn WebP sheet, against Pillow ----

    #[test]
    fn a_webp_sheet_decodes_to_pillows_picture_pixel_for_pixel() {
        let expected = synthetic();
        let sheet = decode_y4m(&sample("sheet.y4m")).unwrap();
        assert_eq!((sheet.width as u64, sheet.height as u64), (expected["width"].as_u64().unwrap(), expected["height"].as_u64().unwrap()));
        assert_eq!(sheet.rgb.len(), 960 * 540 * 3);
        // The SHA-256 of the RGB bytes Pillow gives for the same WebP file.
        assert_eq!(sha256(&sheet.rgb), expected["rgb_sha256"].as_str().unwrap());
    }

    #[test]
    fn the_tiles_of_a_webp_sheet_give_pillows_measures_and_small_pictures() {
        let expected = synthetic();
        let small = sample("small.bin");
        let tiles = synthetic_tiles();
        assert_eq!(tiles.len(), 9);
        println!("tile  edge(py) edge   ncol(py) ncol  top3(py) top3  diff(py) diff");
        for (index, tile) in tiles.iter().enumerate() {
            let want = &expected["tiles"][index];
            println!(
                "{index:>4}  {:<8} {:<6} {:<8} {:<5} {:<8} {:<5} {:<8} {}",
                want[0],
                tile.measures.edge,
                want[1],
                tile.measures.colours,
                want[2],
                tile.measures.top3,
                want[3],
                tile.change.map(|value| value.to_string()).unwrap_or("-".into()),
            );
            let wanted = Measures { edge: want[0].as_f64().unwrap(), colours: want[1].as_u64().unwrap() as usize, top3: want[2].as_f64().unwrap() };
            assert_eq!(tile.index, index);
            assert_eq!(tile.measures, wanted, "tile {index}");
            assert_eq!(tile.small, small[index * 2880..(index + 1) * 2880], "small picture of tile {index}");
            assert_eq!(tile.change, want[3].as_f64(), "change of tile {index}");
            assert_eq!(tile.slide_like(), expected["slide_like"][index].as_bool().unwrap(), "tile {index}");
        }
    }

    #[test]
    fn a_drawn_slide_that_comes_back_is_found_on_the_pictures() {
        // Tiles: slide A twice, table B twice, a photo-like picture, slide A twice again, slide C twice.
        let expected = synthetic();
        let tiles = synthetic_tiles();
        let positions = |list: &[Candidate]| json!(list.iter().map(|candidate| candidate.position).collect::<Vec<_>>());
        assert_eq!(json!(stretches(&tiles)), expected["stretches"]);
        let found = stable_candidates(&tiles, 3600.0);
        assert_eq!(positions(&found), expected["candidate_tiles"]);
        assert_eq!(positions(&found), json!([1, 3, 6, 8]));
        let kept = without_repeats(found, &tiles);
        assert_eq!(positions(&kept), expected["after_repeat_check"]);
        assert_eq!(positions(&kept), json!([1, 3, 8]));
        let result = target(&tiles, &json!({}), 3600.0);
        assert_eq!(result.verdict, Verdict::SlideLikeScreen);
        assert_eq!(result.moments.iter().map(|moment| moment.second).collect::<Vec<_>>(), [10.0, 30.0, 80.0]);
    }

    // ---- V0a numbers (the tests on V0a's pictures are ignored tests in `screen_fetch`) ----

    #[test]
    fn v0a_videos_give_v0a_shares_stretches_and_candidates() {
        let data = v0a();
        println!("video        tiles  slide-like  share   stretches  stable  candidates  verdict");
        for (id, stop) in [("video-a", false), ("video-b", false), ("video-c", true)] {
            let video = &data["videos"][id];
            let tiles = v0a_tiles(video);
            let slide_like = tiles.iter().filter(|tile| tile.slide_like()).count();
            let share = slide_like_share(&tiles);
            let all = stretches(&tiles);
            let stable: Vec<&Vec<usize>> = all.iter().filter(|stretch| stretch.len() >= 2).collect();
            // V0a applied no end rule: a duration far past the last tile switches it off here.
            let found = stable_candidates(&tiles, 1e9);
            println!(
                "{id:<12} {:<6} {:<11} {:<7.3} {:<10} {:<7} {:<11} {:?}",
                tiles.len(),
                slide_like,
                share,
                all.len(),
                stable.len(),
                found.len(),
                verdict(&tiles)
            );
            assert_eq!(slide_like as u64, video["slide_like_tiles"].as_u64().unwrap(), "{id}");
            assert_eq!(py_round(share, 3), video["slide_like_share"].as_f64().unwrap(), "{id}");
            assert_eq!(all.len() as u64, video["stretches_total"].as_u64().unwrap(), "{id}");
            assert_eq!(stable.len() as u64, video["stable_stretches"].as_u64().unwrap(), "{id}");
            let positions: Vec<u64> = found.iter().map(|candidate| candidate.position as u64).collect();
            assert_eq!(json!(positions), video["candidate_tiles"], "{id}");
            let lengths: Vec<u64> = found.iter().map(|candidate| candidate.tiles as u64).collect();
            assert_eq!(json!(lengths), video["candidate_lengths"], "{id}");
            assert_eq!(verdict(&tiles) == Verdict::NoSlideLikeScreen, stop, "{id}");
            // With the real length of the video the end rule removes none of V0a's candidates.
            assert_eq!(stable_candidates(&tiles, video["duration"].as_f64().unwrap()), found, "{id}");
        }
    }
}
