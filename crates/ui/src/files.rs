//! File dialogs and dropped files, shared by the tool screens. The dialogs
//! exist only on Windows; elsewhere they behave as if cancelled.

use std::path::PathBuf;

#[cfg(windows)]
pub fn pick_files(label: &str, extensions: &[&str]) -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(label, extensions)
        .pick_files()
        .unwrap_or_default()
}

#[cfg(windows)]
pub fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

/// Windows asks before an existing file is replaced.
#[cfg(windows)]
pub fn pick_save(name: &str, label: &str, extension: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(label, &[extension])
        .set_file_name(name)
        .save_file()
}

#[cfg(not(windows))]
pub fn pick_files(_label: &str, _extensions: &[&str]) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn pick_folder() -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
pub fn pick_save(_name: &str, _label: &str, _extension: &str) -> Option<PathBuf> {
    None
}

/// Files dropped on the window this frame.
pub fn dropped(ui: &egui::Ui) -> Vec<PathBuf> {
    ui.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect()
    })
}

/// Repaints the window when a background job has news.
pub fn waker(ctx: &egui::Context) -> impl Fn() + Send + Sync + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}
