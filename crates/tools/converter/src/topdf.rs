//! Putting pictures on PDF pages.

use std::io::Cursor;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::{Area, Picture, Sheet};
use image::{DynamicImage, ImageFormat};

use cw_print::picture::encode;
use cw_print::picture::{load, on_white, shape};

const MM: f32 = 72.0 / 25.4;
const MARGIN: f32 = 10.0 * MM;
const GAP: f32 = 5.0 * MM;
/// Page size for "same as picture".
const PICTURE_DPI: f32 = 150.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paper {
    A4,
    A3,
    Letter,
    Legal,
    /// Each page takes the picture's shape, with no border.
    Picture,
}

impl Paper {
    pub const ALL: [Paper; 5] = [
        Paper::A4,
        Paper::A3,
        Paper::Letter,
        Paper::Legal,
        Paper::Picture,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::A3 => "A3",
            Paper::Letter => "Letter",
            Paper::Legal => "Legal",
            Paper::Picture => "Same as picture",
        }
    }

    /// Portrait size in points.
    fn size(self) -> (f32, f32) {
        match self {
            Paper::A4 | Paper::Picture => (210.0 * MM, 297.0 * MM),
            Paper::A3 => (297.0 * MM, 420.0 * MM),
            Paper::Letter => (612.0, 792.0),
            Paper::Legal => (612.0, 1008.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Turn {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub paper: Paper,
    /// 1, 2, 4, 6 or 9.
    pub per_page: usize,
    pub turn: Turn,
    /// Crop pictures to fill their space instead of leaving white.
    pub fill: bool,
}

/// Columns and rows on a portrait page; swapped on a landscape one.
fn grid(per_page: usize, landscape: bool) -> (usize, usize) {
    let (cols, rows) = match per_page {
        2 => (1, 2),
        4 => (2, 2),
        6 => (2, 3),
        9 => (3, 3),
        _ => (1, 1),
    };
    if landscape {
        (rows, cols)
    } else {
        (cols, rows)
    }
}

fn page_and_cell(layout: Layout, landscape: bool) -> ((f32, f32), (f32, f32)) {
    let (short, long) = layout.paper.size();
    let page = if landscape {
        (long, short)
    } else {
        (short, long)
    };
    let (cols, rows) = grid(layout.per_page, landscape);
    let cell = (
        (page.0 - 2.0 * MARGIN - (cols - 1) as f32 * GAP) / cols as f32,
        (page.1 - 2.0 * MARGIN - (rows - 1) as f32 * GAP) / rows as f32,
    );
    (page, cell)
}

/// Landscape when the pictures' shapes fit its spaces better.
fn prefer_landscape(layout: Layout, shapes: &[f32]) -> bool {
    let mismatch = |landscape| {
        let (_, (w, h)) = page_and_cell(layout, landscape);
        shapes.iter().map(|s| (s / (w / h)).ln().abs()).sum::<f32>()
    };
    match layout.turn {
        Turn::Auto => mismatch(true) < mismatch(false),
        Turn::Portrait => false,
        Turn::Landscape => true,
    }
}

struct Ready {
    picture: Picture,
    size: (f32, f32),
}

/// Upright JPEGs and PNGs go in as they are, which also keeps memory low.
fn prepare(data: Vec<u8>, fill_shape: Option<f32>) -> Result<Ready> {
    let loaded = load(&data)?;
    let mut picture = loaded.picture;
    let mut changed = loaded.turned;
    if let Some(shape) = fill_shape {
        let (w, h) = (picture.width(), picture.height());
        let (cw, ch) = if w as f32 / h as f32 > shape {
            (((h as f32 * shape).round() as u32).clamp(1, w), h)
        } else {
            (w, ((w as f32 / shape).round() as u32).clamp(1, h))
        };
        if (cw, ch) != (w, h) {
            picture = picture.crop_imm((w - cw) / 2, (h - ch) / 2, cw, ch);
            changed = true;
        }
    }
    let size = (picture.width() as f32, picture.height() as f32);
    let picture = match (loaded.format, changed) {
        (ImageFormat::Jpeg, false) => Picture::jpeg(data)?,
        (ImageFormat::Jpeg, true) => {
            Picture::jpeg(encode(&on_white(&picture), 92, false, true, None)?)?
        }
        (ImageFormat::Png, false) => Picture::png(data)?,
        _ => Picture::png(png(&picture)?)?,
    };
    Ok(Ready { picture, size })
}

fn png(picture: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::from(on_white(picture))
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|_| AppError::InvalidInput("A picture could not be prepared".to_owned()))?;
    Ok(out.into_inner())
}

/// `files` are whole picture files, in page order.
pub fn build(layout: Layout, files: Vec<Vec<u8>>, job: &JobContext) -> Result<Vec<u8>> {
    if files.is_empty() {
        return Err(AppError::InvalidInput("Add some pictures first".to_owned()));
    }
    let own_page = layout.paper == Paper::Picture;
    // Page direction is chosen from all the pictures, so read their shapes first.
    let mut shapes = Vec::new();
    if !own_page && layout.turn == Turn::Auto {
        for data in &files {
            shapes.push(shape(data)?);
        }
    }
    let landscape = prefer_landscape(layout, &shapes);
    let (page, cell) = page_and_cell(layout, landscape);
    let (cols, _) = grid(layout.per_page, landscape);
    let fill_shape = (layout.fill && !own_page).then(|| cell.0 / cell.1);
    let mut sheet = Sheet::new(page.0, page.1);
    let total = files.len();
    for (index, data) in files.into_iter().enumerate() {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let ready = prepare(data, fill_shape)?;
        let (w, h) = ready.size;
        let area = if own_page {
            let (width, height) = (w * 72.0 / PICTURE_DPI, h * 72.0 / PICTURE_DPI);
            sheet.new_page_sized(width, height);
            Area {
                left: 0.0,
                top: 0.0,
                width,
                height,
            }
        } else {
            let slot = index % layout.per_page.max(1);
            if slot == 0 {
                sheet.new_page();
            }
            let left = MARGIN + (slot % cols) as f32 * (cell.0 + GAP);
            let top = MARGIN + (slot / cols) as f32 * (cell.1 + GAP);
            let scale = (cell.0 / w).min(cell.1 / h);
            let (width, height) = (w * scale, h * scale);
            Area {
                left: left + (cell.0 - width) / 2.0,
                top: top + (cell.1 - height) / 2.0,
                width,
                height,
            }
        };
        sheet.place_picture(&ready.picture, area);
        job.progress(index + 1, total);
    }
    sheet.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_turns_the_page_to_suit_the_pictures() {
        let layout = Layout {
            paper: Paper::A4,
            per_page: 1,
            turn: Turn::Auto,
            fill: false,
        };
        assert!(prefer_landscape(layout, &[1.5]));
        assert!(!prefer_landscape(layout, &[0.7]));
        // Two tall pictures sit side by side on a landscape page.
        let two = Layout {
            per_page: 2,
            ..layout
        };
        assert!(prefer_landscape(two, &[0.7, 0.7]));
    }
}
