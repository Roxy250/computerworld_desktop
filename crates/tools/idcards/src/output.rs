//! File pickers and the remembered back page.

use std::path::{Path, PathBuf};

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
