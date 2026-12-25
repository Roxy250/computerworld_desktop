//! Printing and saving a finished sheet.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::{RasterPdf, RgbImage};
use cw_winprint::Printer;

/// Card pictures are stored at this resolution, so they print pixel for pixel;
/// the printer driver does any scaling.
const DPI: f32 = 600.0;

/// Small pictures of the first pages.
pub fn previews(data: &[u8]) -> Result<Vec<RgbImage>> {
    let pdf = RasterPdf::open(data.to_vec())?;
    (0..pdf.page_count().min(3))
        .map(|index| pdf.page_at_dpi(index, 50.0))
        .collect()
}

/// Sends every page to the printer at actual size.
pub fn print(data: &Arc<Vec<u8>>, printer: Printer, job: &JobContext) -> Result<()> {
    let pdf = RasterPdf::open(data.as_ref().clone())?;
    let pages = pdf.page_count();
    let mut document = printer
        .start("Computer World ID cards")
        .map_err(AppError::InvalidInput)?;
    for index in 0..pages {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let (width, height) = pdf.page_points(index)?;
        let picture = pdf.page_at_dpi(index, DPI)?;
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

#[cfg(windows)]
pub fn pick_save(name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(name)
        .save_file()
}

#[cfg(not(windows))]
pub fn pick_save(_name: &str) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
pub fn pick_pdfs() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .pick_files()
        .unwrap_or_default()
}

#[cfg(not(windows))]
pub fn pick_pdfs() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(windows)]
pub fn pick_image() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Image", &["png", "jpg", "jpeg"])
        .pick_file()
}

#[cfg(not(windows))]
pub fn pick_image() -> Option<PathBuf> {
    None
}

/// Keeps a PNG copy of the Ayushman back page, so the choice is remembered.
pub fn keep_back_page(from: &Path, to: &Path) -> std::result::Result<(), String> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    image::open(from)
        .and_then(|picture| picture.save(to))
        .map_err(|e| e.to_string())
}
