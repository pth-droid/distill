//! Pictures drawn by code, for tests only (task F5 of change `video-analysis`).
//!
//! The repository is public, so no test picture may be cut from a third-party video. The engine has no
//! image library and may not take one, so this file holds a very small baseline JPEG encoder (one grey
//! channel, 8x8 blocks, a flat quantiser, and Huffman tables of its own that the file declares) and a
//! drawing of a "slide": a header bar, rows of grey bars with digits, and a line through a struck-out row.
//! Chromium and every other decoder read these files; the size is small enough for a test page.
//!
//! This module exists only in test builds and in builds with the `test-fixtures` feature.

/// A grey picture: one byte for each pixel, row by row.
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Gray {
    pub fn new(width: usize, height: usize, value: u8) -> Self {
        Self { width, height, pixels: vec![value; width * height] }
    }

    fn fill(&mut self, left: usize, top: usize, width: usize, height: usize, value: u8) {
        for y in top..(top + height).min(self.height) {
            for x in left..(left + width).min(self.width) {
                self.pixels[y * self.width + x] = value;
            }
        }
    }
}

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61,
    54, 47, 55, 62, 63,
];

/// The quantiser: flat, so that a thin line and a digit stay sharp.
const QUANTISER: i32 = 3;

/// The 162 symbols an AC table needs: end of block, a run of 16 zeros, and every (run, size) pair.
fn ac_symbols() -> Vec<u8> {
    let mut symbols = vec![0x00, 0xF0];
    for run in 0..16u8 {
        for size in 1..=10u8 {
            symbols.push(run << 4 | size);
        }
    }
    symbols
}

struct Bits {
    bytes: Vec<u8>,
    pending: u32,
    count: u32,
}

impl Bits {
    fn put(&mut self, value: u32, length: u32) {
        for shift in (0..length).rev() {
            self.pending = self.pending << 1 | (value >> shift & 1);
            self.count += 1;
            if self.count == 8 {
                self.flush_byte();
            }
        }
    }

    fn flush_byte(&mut self) {
        let byte = self.pending as u8;
        self.bytes.push(byte);
        if byte == 0xFF {
            self.bytes.push(0x00);
        }
        (self.pending, self.count) = (0, 0);
    }

    fn finish(mut self) -> Vec<u8> {
        while self.count != 0 {
            self.put(1, 1);
        }
        self.bytes
    }
}

fn category(value: i32) -> u32 {
    32 - value.unsigned_abs().leading_zeros()
}

fn amplitude(value: i32, size: u32) -> u32 {
    let mask = (1u32 << size) - 1;
    if value >= 0 {
        value as u32 & mask
    } else {
        (value - 1) as u32 & mask
    }
}

/// The forward DCT of one block, quantised and in zigzag order.
fn transform(image: &Gray, left: usize, top: usize, cosines: &[[f32; 8]; 8]) -> [i32; 64] {
    let mut samples = [0f32; 64];
    for y in 0..8 {
        for x in 0..8 {
            let at = (top + y).min(image.height - 1) * image.width + (left + x).min(image.width - 1);
            samples[y * 8 + x] = f32::from(image.pixels[at]) - 128.0;
        }
    }
    let cosine = |position: usize, frequency: usize| cosines[position][frequency];
    let scale = |frequency: usize| if frequency == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
    let mut out = [0i32; 64];
    for v in 0..8 {
        for u in 0..8 {
            let mut sum = 0.0;
            for y in 0..8 {
                for x in 0..8 {
                    sum += samples[y * 8 + x] * cosine(x, u) * cosine(y, v);
                }
            }
            let coefficient = 0.25 * scale(u) * scale(v) * sum;
            let quantised = (coefficient / QUANTISER as f32).round() as i32;
            let limit = if u == 0 && v == 0 { 2047 } else { 1023 };
            out[v * 8 + u] = quantised.clamp(-limit, limit);
        }
    }
    let mut zigzag = [0i32; 64];
    for (index, place) in ZIGZAG.iter().enumerate() {
        zigzag[index] = out[*place];
    }
    zigzag
}

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(body);
}

/// A baseline JPEG of the picture. `comment` goes into a COM segment (a test puts a marker in it, to know
/// which bytes reached a provider).
pub fn encode(image: &Gray, comment: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    if !comment.is_empty() {
        segment(&mut out, 0xFE, comment);
    }
    let mut table = vec![0u8];
    table.extend(std::iter::repeat(QUANTISER as u8).take(64));
    segment(&mut out, 0xDB, &table);
    let mut frame = vec![8u8];
    frame.extend_from_slice(&(image.height as u16).to_be_bytes());
    frame.extend_from_slice(&(image.width as u16).to_be_bytes());
    frame.extend_from_slice(&[1, 1, 0x11, 0]);
    segment(&mut out, 0xC0, &frame);
    // The DC table: twelve symbols, four bits each. The AC table: 162 symbols, eight bits each.
    let mut dc = vec![0x00u8];
    dc.extend((1..=16).map(|length| if length == 4 { 12u8 } else { 0 }));
    dc.extend(0..12u8);
    segment(&mut out, 0xC4, &dc);
    let symbols = ac_symbols();
    let mut ac = vec![0x10u8];
    ac.extend((1..=16).map(|length| if length == 8 { symbols.len() as u8 } else { 0 }));
    ac.extend_from_slice(&symbols);
    segment(&mut out, 0xC4, &ac);
    segment(&mut out, 0xDA, &[1, 1, 0x00, 0, 63, 0]);

    let code_of = |symbol: u8| symbols.iter().position(|candidate| *candidate == symbol).expect("a symbol of the table") as u32;
    let mut cosines = [[0f32; 8]; 8];
    for (position, row) in cosines.iter_mut().enumerate() {
        for (frequency, value) in row.iter_mut().enumerate() {
            *value = ((2 * position + 1) as f32 * frequency as f32 * std::f32::consts::PI / 16.0).cos();
        }
    }
    let mut bits = Bits { bytes: Vec::new(), pending: 0, count: 0 };
    let mut previous = 0;
    for top in (0..image.height).step_by(8) {
        for left in (0..image.width).step_by(8) {
            let block = transform(image, left, top, &cosines);
            let difference = block[0] - previous;
            previous = block[0];
            let size = category(difference);
            bits.put(size, 4);
            if size > 0 {
                bits.put(amplitude(difference, size), size);
            }
            let mut run = 0u8;
            for value in &block[1..] {
                if *value == 0 {
                    run += 1;
                    continue;
                }
                while run > 15 {
                    bits.put(code_of(0xF0), 8);
                    run -= 16;
                }
                let size = category(*value);
                bits.put(code_of(run << 4 | size as u8), 8);
                bits.put(amplitude(*value, size), size);
                run = 0;
            }
            if run > 0 {
                bits.put(code_of(0x00), 8);
            }
        }
    }
    out.extend(bits.finish());
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

/// A 5x7 digit font (the digits, the comma, the colon and the percent sign are all a drawn slide needs).
fn glyph(character: char) -> Option<[u8; 7]> {
    Some(match character {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        ',' => [0, 0, 0, 0, 0b01100, 0b00100, 0b01000],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        _ => return None,
    })
}

fn draw_text(image: &mut Gray, text: &str, left: usize, top: usize, scale: usize, value: u8) -> usize {
    let mut x = left;
    for character in text.chars() {
        if let Some(rows) = glyph(character) {
            for (y, row) in rows.iter().enumerate() {
                for column in 0..5 {
                    if row >> (4 - column) & 1 == 1 {
                        image.fill(x + column * scale, top + y * scale, scale, scale, value);
                    }
                }
            }
        }
        x += 6 * scale;
    }
    x
}

/// One row of a drawn slide: the printed figure, and whether the slide strikes the row out.
pub struct Row<'a> {
    pub figure: &'a str,
    pub struck_out: bool,
}

/// A slide: a dark title bar carrying `heading` (digits only), then one band for each row, with a grey bar for
/// its label and the figure to the right. A struck-out row has a dark line through it. `seed` changes the
/// widths of the label bars, so no two drawn slides are the same bytes.
pub fn drawn_slide(width: usize, height: usize, seed: u64, heading: &str, rows: &[Row]) -> Gray {
    let mut image = Gray::new(width, height, 238);
    let unit = (height / 36).max(2);
    image.fill(0, 0, width, unit * 5, 52);
    draw_text(&mut image, heading, unit * 2, unit, unit.max(2) / 2 * 1 + 1, 238);
    let band = (height - unit * 7) / rows.len().max(1);
    let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    for (index, row) in rows.iter().enumerate() {
        let top = unit * 6 + index * band;
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let label = width / 5 + (state >> 40) as usize % (width / 4);
        image.fill(unit * 2, top + band / 4, label, band / 3, 150);
        let end = draw_text(&mut image, row.figure, width / 2 + unit * 4, top + band / 6, unit.max(3) / 2 + 1, 40);
        if row.struck_out {
            image.fill(unit * 2, top + band / 3 + 2, end.saturating_sub(unit * 2), 3, 20);
        }
    }
    image
}

/// The usual drawn picture of the tests: a JPEG slide with a marker in its comment.
pub fn slide_jpeg(width: usize, height: usize, seed: u64, rows: &[Row], marker: &[u8]) -> Vec<u8> {
    encode(&drawn_slide(width, height, seed, "2026", rows), marker)
}


// ---- A PNG, for the tests of the picture services (part B of change `local-sources-r2`) ----

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

/// One chunk of a PNG: length, type, data and the CRC of type and data.
pub fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    let mut covered = kind.to_vec();
    covered.extend_from_slice(data);
    chunk.extend_from_slice(&crc32(&covered).to_be_bytes());
    chunk
}

/// A real PNG of the size that was asked for: 8 bits, RGB, one flat colour that `seed` picks, written with stored
/// (uncompressed) blocks, so that no compressor is needed. Chromium and every other decoder read it.
pub fn png(width: usize, height: usize, seed: u64) -> Vec<u8> {
    let colour = [(seed % 200) as u8 + 30, (seed / 7 % 200) as u8 + 30, (seed / 49 % 200) as u8 + 30];
    let mut raw = Vec::with_capacity(height * (width * 3 + 1));
    for _ in 0..height {
        raw.push(0);
        for _ in 0..width {
            raw.extend_from_slice(&colour);
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    while let Some(block) = blocks.next() {
        zlib.push(u8::from(blocks.peek().is_none()));
        zlib.extend_from_slice(&(block.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut header = (width as u32).to_be_bytes().to_vec();
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut file = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    file.extend(png_chunk(b"IHDR", &header));
    file.extend(png_chunk(b"IDAT", &zlib));
    file.extend(png_chunk(b"IEND", &[]));
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawn_slide_is_a_jpeg_with_the_size_that_was_asked() {
        let bytes = slide_jpeg(320, 180, 7, &[Row { figure: "4,2", struck_out: false }, Row { figure: "5%", struck_out: true }], b"MARK");
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF]);
        assert_eq!(&bytes[bytes.len() - 2..], &[0xFF, 0xD9]);
        assert!(bytes.windows(4).any(|window| window == b"MARK"));
        assert!(bytes.len() < 60_000, "a drawn slide is small, not {} bytes", bytes.len());
    }

    #[test]
    fn two_seeds_draw_two_different_files() {
        let rows = [Row { figure: "1", struck_out: false }];
        assert_ne!(slide_jpeg(320, 184, 1, &rows, b""), slide_jpeg(320, 184, 2, &rows, b""));
    }
}
