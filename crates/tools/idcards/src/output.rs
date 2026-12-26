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
/// The kind of picture is read from the file itself, not from its name.
pub fn keep_back_page(from: &Path, to: &Path) -> std::result::Result<(), String> {
    let data = std::fs::read(from).map_err(|e| format!("The picture could not be opened: {e}"))?;
    let loaded = cw_print::picture::load(&data).map_err(|e| e.to_string())?;
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    cw_print::picture::on_white(&loaded.picture)
        .save_with_format(to, image::ImageFormat::Png)
        .map_err(|e| format!("The back page could not be saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_page_is_read_by_content_not_name() {
        let dir = std::env::temp_dir().join(format!("cw-back-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A JPEG that someone named .png.
        let from = dir.join("backpage.png");
        image::RgbImage::new(8, 8)
            .save_with_format(&from, image::ImageFormat::Jpeg)
            .unwrap();
        let to = dir.join("assets").join("kept.png");
        keep_back_page(&from, &to).unwrap();
        assert_eq!(image::open(&to).unwrap().width(), 8);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
