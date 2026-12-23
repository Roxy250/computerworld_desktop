//! Task B: show every widget here so it can be checked in both themes.

use crate::widgets::{self, Status};

#[derive(Debug, Default)]
pub struct GalleryState {
    pub done: usize,
}

pub fn gallery(ui: &mut egui::Ui, state: &mut GalleryState) {
    // TODO(task B)
    widgets::primary_button(ui, "Primary");
    widgets::secondary_button(ui, "Secondary");
    widgets::file_row(ui, "sample_card_1.pdf", Status::Ok, "Ready");
    widgets::file_row(ui, "sample_card_2.pdf", Status::Warn, "Password");
    widgets::drop_zone(ui, "Drop PDFs here or click to browse");
    if widgets::progress_row(ui, state.done, 10) {
        state.done = 0;
    }
}
