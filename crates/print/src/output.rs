//! Previewing and printing a finished sheet.

use std::sync::Arc;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_winprint::Setup;

use crate::{RasterPdf, RgbImage};

/// Pictures are stored in sheets at this resolution, so they print pixel for
/// pixel; the printer driver does any scaling.
const PRINT_DPI: f32 = 600.0;

/// Small pictures of the first pages.
pub fn previews(data: &[u8], dpi: f32) -> Result<Vec<RgbImage>> {
    let pdf = RasterPdf::open(data.to_vec())?;
    (0..pdf.page_count().min(3))
        .map(|index| pdf.page_at_dpi(index, dpi))
        .collect()
}

/// What the print window decided.
#[derive(Clone)]
pub struct Job {
    pub setup: Setup,
    pub grey: bool,
    pub copies: u16,
    /// First and last page to print, counting from 1.
    pub pages: (usize, usize),
}

/// Sends the chosen pages to the printer at actual size, one whole set after
/// another.
pub fn print(data: &Arc<Vec<u8>>, chosen: &Job, title: &str, job: &JobContext) -> Result<()> {
    let pdf = RasterPdf::open(data.as_ref().clone())?;
    let last = chosen.pages.1.clamp(1, pdf.page_count());
    let first = chosen.pages.0.clamp(1, last);
    let copies = usize::from(chosen.copies.max(1));
    let total = copies * (last - first + 1);
    let printer = chosen
        .setup
        .printer(chosen.grey)
        .map_err(AppError::InvalidInput)?;
    let mut document = printer.start(title).map_err(AppError::InvalidInput)?;
    let mut done = 0;
    for _ in 0..copies {
        for index in first - 1..last {
            if job.is_cancelled() {
                return Err(AppError::Cancelled);
            }
            let (width, height) = pdf.page_points(index)?;
            let mut picture = pdf.page_at_dpi(index, PRINT_DPI)?;
            if chosen.grey {
                grey(&mut picture);
            }
            document
                .page(
                    picture.as_raw(),
                    (picture.width(), picture.height()),
                    (width, height),
                )
                .map_err(AppError::InvalidInput)?;
            done += 1;
            job.progress(done, total);
        }
    }
    document.finish().map_err(AppError::InvalidInput)
}

/// Black and white, for the preview and for drivers that ignore the setting.
pub fn grey(picture: &mut RgbImage) {
    for pixel in picture.pixels_mut() {
        let [r, g, b] = pixel.0.map(u32::from);
        let level = ((r * 30 + g * 59 + b * 11) / 100) as u8;
        pixel.0 = [level; 3];
    }
}
