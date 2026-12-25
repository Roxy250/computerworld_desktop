//! Previewing and printing a finished sheet.

use std::sync::Arc;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_winprint::Printer;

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

/// Sends every page to the printer at actual size.
pub fn print(data: &Arc<Vec<u8>>, printer: Printer, title: &str, job: &JobContext) -> Result<()> {
    let pdf = RasterPdf::open(data.as_ref().clone())?;
    let pages = pdf.page_count();
    let mut document = printer.start(title).map_err(AppError::InvalidInput)?;
    for index in 0..pages {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let (width, height) = pdf.page_points(index)?;
        let picture = pdf.page_at_dpi(index, PRINT_DPI)?;
        document
            .page(
                picture.as_raw(),
                (picture.width(), picture.height()),
                (width, height),
            )
            .map_err(AppError::InvalidInput)?;
        job.progress(index + 1, pages);
    }
    document.finish().map_err(AppError::InvalidInput)
}
