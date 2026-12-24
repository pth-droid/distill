//! One page of a PDF as a picture, drawn by the reader process of the engine (its hidden switch `--pdf-page`), with the way
//! from the places on the page to the points of the picture. The limits are those of the reading (`pdf_text`).

use std::ffi::OsString;
use std::path::Path;

use serde_json::{json, Value};

use crate::pdf_text::{self, PdfError, Worker, PICTURE_MAX_HEIGHT, PICTURE_WIDTH};

/// `--pdf-page <file> <page from 1> <picture file>`: the picture file is gone when the child ends.
pub const SWITCH: &str = "--pdf-page";
/// The mark stands this much around the letters, in points of the page.
const MARGIN: f64 = 2.0;

/// A drawn page: the JPEG in base64, its size, the number of pages of the file, and for each axis of the picture the start,
/// the part of the place from the left and the part of the place from the foot of the page.
#[derive(Debug)]
pub struct Drawn {
    pub jpeg: String,
    pub width: f64,
    pub height: f64,
    pub pages: usize,
    map: [[f64; 3]; 2],
}

impl Drawn {
    /// A box on the page (left, bottom, right, top) as shares of the picture; `None` when it is not on it.
    pub fn mark(&self, [left, bottom, right, top]: [f64; 4]) -> Option<Value> {
        let at = |axis: usize, x: f64, y: f64| (self.map[axis][0] + self.map[axis][1] * x + self.map[axis][2] * y) / if axis == 0 { self.width } else { self.height };
        let span = |axis: usize| {
            let (one, other) = (at(axis, left - MARGIN, bottom - MARGIN), at(axis, right + MARGIN, top + MARGIN));
            (one.min(other).clamp(0.0, 1.0), one.max(other).clamp(0.0, 1.0))
        };
        let short = |share: f64| (share * 10_000.0).round() / 10_000.0;
        let ((from, to), (head, foot)) = (span(0), span(1));
        (to > from && foot > head).then(|| json!({"left": short(from), "top": short(head), "width": short(to - from), "height": short(foot - head)}))
    }
}

/// Draws a page (from 1). `None` when the file has no such page. `folder` takes the picture while the child writes it.
pub fn draw(file: &Path, page: usize, folder: &Path) -> Result<Option<Drawn>, PdfError> {
    let picture = folder.join(format!(".writing-page-{}.jpg", crate::random_hex(8)));
    let number = OsString::from(page.to_string());
    let worker = Worker { args: vec![SWITCH.into()], ..Worker::engine() };
    let answer = pdf_text::run_child(&worker, &[file.as_os_str(), &number, picture.as_os_str()], pdf_text::READ_LIMIT);
    // A child that was stopped at the time limit could not take it away.
    let _ = std::fs::remove_file(&picture);
    let answer = answer?;
    let pages = answer["pages"].as_u64().ok_or(PdfError::Unreadable)? as usize;
    if page > pages {
        return Ok(None);
    }
    let number = |value: &Value| value.as_f64().filter(|number| number.is_finite()).ok_or(PdfError::Unreadable);
    let row = |axis: usize| Ok([number(&answer["map"][axis][0])?, number(&answer["map"][axis][1])?, number(&answer["map"][axis][2])?]);
    let (width, height) = (number(&answer["width"])?, number(&answer["height"])?);
    let jpeg = answer["jpeg"].as_str().filter(|_| width >= 1.0 && height >= 1.0).ok_or(PdfError::Unreadable)?.to_string();
    Ok(Some(Drawn { jpeg, width, height, pages, map: [row(0)?, row(1)?] }))
}

/// The work of the child. The answer has no picture when the file has no such page or the page cannot be drawn.
pub fn picture_of(mut args: impl Iterator<Item = OsString>) -> Value {
    let (Some(file), Some(page), Some(picture)) = (args.next(), args.next().and_then(|page| page.to_str()?.parse::<usize>().ok()), args.next()) else {
        return json!({"status": "unreadable"});
    };
    let answer = drawn(Path::new(&file), page, Path::new(&picture));
    let _ = std::fs::remove_file(&picture);
    answer
}

fn drawn(file: &Path, page: usize, picture: &Path) -> Value {
    use pdfium_render::prelude::*;
    let Some(bindings) = pdf_text::pdfium_library().and_then(|library| Pdfium::bind_to_library(&library).ok()) else {
        return json!({"status": "reader_missing"});
    };
    let pdfium = Pdfium::new(bindings);
    // The copy in the library is read whole and closed at once, so that a piece can be deleted while its page is drawn. A
    // larger file is not in the library and is read where it is.
    let small = std::fs::metadata(file).is_ok_and(|meta| meta.len() <= super::LIMIT);
    let opened = match small {
        true => match std::fs::read(file) {
            Ok(bytes) => pdfium.load_pdf_from_byte_vec(bytes, None),
            Err(_) => return json!({"status": "unreadable"}),
        },
        false => pdfium.load_pdf_from_file(file, None),
    };
    let document = match opened {
        Ok(document) => document,
        Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => return json!({"status": "password"}),
        Err(_) => return json!({"status": "unreadable"}),
    };
    let mut answer = json!({"status": "ok", "pages": document.pages().len()});
    let Some(page) = page.checked_sub(1).and_then(|index| u16::try_from(index).ok()).and_then(|index| document.pages().get(index).ok()) else {
        return answer;
    };
    let config = PdfRenderConfig::new().set_target_width(PICTURE_WIDTH as i32).set_maximum_height(PICTURE_MAX_HEIGHT as i32);
    // The points of the picture are whole numbers: two places far apart give the map its precision.
    let far = 10_000.0f32;
    let at = |x: f32, y: f32| page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &config).ok().map(|(x, y)| [x as f64, y as f64]);
    let (Some(zero), Some(right), Some(up)) = (at(0.0, 0.0), at(far, 0.0), at(0.0, far)) else {
        return answer;
    };
    let map = [0, 1].map(|axis| json!([zero[axis], (right[axis] - zero[axis]) / far as f64, (up[axis] - zero[axis]) / far as f64]));
    let Ok(bitmap) = page.render_with_config(&config) else {
        return answer;
    };
    // A JPEG has no transparency: the page is drawn on white and saved as RGB.
    let jpeg = bitmap.as_image().into_rgb8().save(picture).ok().and_then(|()| std::fs::read(picture).ok());
    if let Some(jpeg) = jpeg {
        answer["width"] = json!(bitmap.width());
        answer["height"] = json!(bitmap.height());
        answer["map"] = json!(map);
        answer["jpeg"] = json!(crate::renderer::base64(&jpeg));
    }
    answer
}
