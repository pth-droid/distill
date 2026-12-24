//! The name of a sign that the file cannot name, from its shape on the page (change `paper-profile`, F6).
//!
//! Only "≥" and "≤" get a name, and only when everything that makes them is seen: two parts and nothing else; below a straight
//! level bar; above it an angle of two straight arms that are apart on the open side, come together evenly and meet in one
//! point. A wrong direction is worse than an unknown sign, so any doubt (a slanted bar, a wave, two bars, a stroke through the
//! sign, a closed or bent angle, something else in its place) gives no name. The name of the font is no proof and is not asked.

use std::time::{Duration, Instant};

use pdfium_render::prelude::{PdfPage, PdfPoints, PdfRect, PdfRenderConfig};

/// A sign is drawn to be looked at while there is more time left than this.
const TIME: Duration = Duration::from_secs(30);
/// The longer side of the drawn sign, in points of the picture.
const SIDE: f32 = 120.0;
/// White around it.
const EDGE: f32 = 3.0;
/// The least difference between the sign and what is behind it (of 255).
const CONTRAST: i32 = 60;

/// Draws the place of the sign large, held so that it stands upright (`turn` as for a letter), and names what is seen.
pub fn name_of(page: &PdfPage, bounds: &PdfRect, turn: Option<u8>, until: Instant) -> Option<char> {
    if until.saturating_duration_since(Instant::now()) < TIME {
        return None;
    }
    shape_name(&drawn(page, bounds, turn?)?)
}

/// The place of the sign as rows of points, true where there is ink.
fn drawn(page: &PdfPage, bounds: &PdfRect, turn: u8) -> Option<Vec<Vec<bool>>> {
    // Where a place on the page stands when the page is drawn with one point for each of its points, from the top left. The
    // answer of PDFium is in whole points, so it is asked for a page a hundred times as large.
    let large = PdfRenderConfig::new().set_target_width((page.width().value * 100.0) as i32);
    let at = |x: f32, y: f32| page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &large).ok().map(|(x, y)| [x as f32 / 100.0, y as f32 / 100.0]);
    let (left, bottom, right, top) = (bounds.left().value, bounds.bottom().value, bounds.right().value, bounds.top().value);
    // The corner at the top left of the upright sign, the one to the right of it, and the one below it.
    let corners = match turn {
        0 => [(left, top), (right, top), (left, bottom)],
        1 => [(right, top), (right, bottom), (left, top)],
        2 => [(right, bottom), (left, bottom), (right, top)],
        _ => [(left, bottom), (left, top), (right, bottom)],
    };
    let [first, along, down] = [at(corners[0].0, corners[0].1)?, at(corners[1].0, corners[1].1)?, at(corners[2].0, corners[2].1)?];
    let (along, down) = ([along[0] - first[0], along[1] - first[1]], [down[0] - first[0], down[1] - first[1]]);
    let (wide, high) = (along[0].hypot(along[1]), down[0].hypot(down[1]));
    if !(wide > 0.5 && high > 0.5 && wide < 200.0 && high < 200.0) {
        return None;
    }
    let scale = SIDE / wide.max(high);
    let start = [0, 1].map(|axis| first[axis] + along[axis].min(0.0) + down[axis].min(0.0) - EDGE / scale);
    let size = [0, 1].map(|axis| ((along[axis].abs() + down[axis].abs()) * scale + 2.0 * EDGE).ceil() as usize);
    let config = PdfRenderConfig::new().set_fixed_size(size[0] as i32, size[1] as i32).translate(PdfPoints::new(-start[0]), PdfPoints::new(-start[1])).ok()?.scale(scale, scale).ok()?;
    let bitmap = page.render_with_config(&config).ok()?;
    let points = bitmap.as_rgba_bytes();
    if (bitmap.width() as usize, bitmap.height() as usize) != (size[0], size[1]) || points.len() < size[0] * size[1] * 4 {
        return None;
    }
    let (columns, rows) = ((wide * scale) as usize, (high * scale) as usize);
    let light = |column: usize, row: usize| -> Option<i32> {
        let share = [(column as f32 + 0.5) / columns as f32, (row as f32 + 0.5) / rows as f32];
        let [x, y] = [0, 1].map(|axis| ((first[axis] + along[axis] * share[0] + down[axis] * share[1] - start[axis]) * scale) as usize);
        let point = points.get((y * size[0] + x) * 4..)?.get(..3)?;
        Some((i32::from(point[0]) * 3 + i32::from(point[1]) * 6 + i32::from(point[2])) / 10)
    };
    let lights: Vec<Vec<i32>> = (0..rows).map(|row| (0..columns).map(|column| light(column, row)).collect::<Option<_>>()).collect::<Option<_>>()?;
    // What is behind the sign is what most of the place shows.
    let mut counts = [0usize; 17];
    lights.iter().flatten().for_each(|light| counts[(*light / 16) as usize] += 1);
    let behind = counts.iter().enumerate().max_by_key(|(_, count)| **count).map(|(step, _)| step as i32 * 16 + 8)?;
    let contrast = lights.iter().flatten().map(|light| (light - behind).abs()).max()?;
    (contrast >= CONTRAST).then(|| lights.iter().map(|row| row.iter().map(|light| (light - behind).abs() * 2 > contrast).collect()).collect())
}

/// The points of one part of the sign that hang together: its box (from, to; the last ones not in it) and its points.
struct Part {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    points: Vec<(usize, usize)>,
}

impl Part {
    fn width(&self) -> usize {
        self.right - self.left
    }

    fn height(&self) -> usize {
        self.bottom - self.top
    }
}

fn parts_of(ink: &[Vec<bool>]) -> Vec<Part> {
    let mut left: Vec<Vec<bool>> = ink.to_vec();
    let mut parts = Vec::new();
    for row in 0..left.len() {
        for column in 0..left[row].len() {
            if !std::mem::take(&mut left[row][column]) {
                continue;
            }
            let mut points = vec![(row, column)];
            let mut next = 0;
            while let Some(&(row, column)) = points.get(next) {
                next += 1;
                for near in row.saturating_sub(1)..(row + 2).min(left.len()) {
                    for beside in column.saturating_sub(1)..(column + 2).min(left[near].len()) {
                        if std::mem::take(&mut left[near][beside]) {
                            points.push((near, beside));
                        }
                    }
                }
            }
            let span = |of: fn(&(usize, usize)) -> usize| (points.iter().map(of).min().unwrap_or(0), points.iter().map(of).max().unwrap_or(0) + 1);
            let ((top, bottom), (left, right)) = (span(|point| point.0), span(|point| point.1));
            parts.push(Part { left, right, top, bottom, points });
        }
    }
    parts
}

/// "≥" or "≤" when the ink is surely one of them.
fn shape_name(ink: &[Vec<bool>]) -> Option<char> {
    let parts = parts_of(ink);
    let [angle, bar] = &parts[..] else { return None };
    let (left, right) = (angle.left.min(bar.left), angle.right.max(bar.right));
    let (wide, high) = ((right - left) as f32, (bar.bottom.max(angle.bottom) - angle.top.min(bar.top)) as f32);
    let share = |part: usize, whole: f32| part as f32 / whole;
    // The bar: below the angle and near it, level, straight, as wide as the angle.
    let below = bar.top >= angle.bottom && share(bar.top - angle.bottom, high) < 0.35;
    let level = share(bar.height(), high) < 0.2 && bar.points.len() as f32 > 0.85 * (bar.width() * bar.height()) as f32;
    let sizes = wide > 20.0 && high > 20.0 && wide < 2.0 * high && high < 2.0 * wide && share(bar.width(), wide) > 0.75 && share(angle.width(), wide) > 0.75 && share(angle.height(), high) > 0.45;
    if !below || !level || !sizes {
        return None;
    }
    let mut seen = vec![vec![false; angle.width()]; angle.height()];
    angle.points.iter().for_each(|(row, column)| seen[row - angle.top][column - angle.left] = true);
    let to_the_right = points_to_the_right(&seen);
    seen.iter_mut().for_each(|row| row.reverse());
    match (to_the_right, points_to_the_right(&seen)) {
        (true, false) => Some('≥'),
        (false, true) => Some('≤'),
        _ => None,
    }
}

/// Whether the ink is an angle like ">": open on the left, its point on the right.
fn points_to_the_right(ink: &[Vec<bool>]) -> bool {
    let (rows, columns) = (ink.len() as f32, ink[0].len());
    // The stretches of ink in a column: the middle and the length of each, as shares of the height.
    let stretches = |column: usize| -> Vec<(f32, f32)> {
        let mut found: Vec<(usize, usize)> = Vec::new();
        for row in (0..ink.len()).filter(|row| ink[*row][column]) {
            match found.last_mut() {
                Some((_, to)) if *to == row => *to = row + 1,
                _ => found.push((row, row + 1)),
            }
        }
        found.iter().map(|(from, to)| ((from + to) as f32 / 2.0 / rows, (to - from) as f32 / rows)).collect()
    };
    let at = |share: f32| ((columns as f32 * share) as usize).min(columns - 1);
    // Two thin arms and nothing between them, from the open edge to where they come near each other.
    let arms: Vec<Vec<(f32, f32)>> = (0..at(0.6)).map(stretches).collect();
    if arms.iter().any(|arms| arms.is_empty() || arms.len() > 2 || arms.iter().any(|(_, long)| *long > 0.35)) || arms.iter().skip(at(0.08)).any(|arms| arms.len() != 2) {
        return false;
    }
    // Both are straight and come together evenly: at each place they stand where the line from the open side to the point has them.
    let (from, to) = (at(0.1), at(0.55));
    let line = |arm: usize, column: usize| arms[from][arm].0 + (arms[to][arm].0 - arms[from][arm].0) * (column - from) as f32 / (to - from) as f32;
    let straight = (from..to).all(|column| (0..2).all(|arm| (arms[column][arm].0 - line(arm, column)).abs() < 0.04));
    let (open, near) = (arms[from][1].0 - arms[from][0].0, arms[to][1].0 - arms[to][0].0);
    let even = ((arms[from][0].0 + arms[from][1].0) / 2.0 - 0.5).abs() < 0.08 && ((arms[to][0].0 + arms[to][1].0) / 2.0 - 0.5).abs() < 0.08;
    if !straight || !even || open < 0.55 || !(0.35..0.7).contains(&(near / open)) {
        return false;
    }
    // One point in the middle of the other side.
    (at(0.95)..columns).map(stretches).all(|arms| matches!(arms[..], [(middle, long)] if (middle - 0.5).abs() < 0.12 && long < 0.45))
}
