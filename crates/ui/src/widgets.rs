//! Task B implements these properly. Keep names and signatures.

use egui::{Response, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Error,
}

/// Filled button. At most one per screen.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.button(text)
}

/// Outlined button.
pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    ui.button(text)
}

/// Coloured text with a symbol, so status does not depend on colour alone.
pub fn status_label(ui: &mut Ui, _status: Status, text: &str) -> Response {
    ui.label(text)
}

/// One file in a list: name on the left, status on the right.
pub fn file_row(ui: &mut Ui, name: &str, status: Status, note: &str) {
    ui.horizontal(|ui| {
        ui.label(name);
        status_label(ui, status, note);
    });
}

/// Dashed "drop files here or click to browse" area. The caller opens the
/// file dialog when the response is clicked.
pub fn drop_zone(ui: &mut Ui, text: &str) -> Response {
    ui.button(text)
}

/// Progress bar with "done of total". Returns true when Cancel is clicked.
pub fn progress_row(ui: &mut Ui, done: usize, total: usize) -> bool {
    ui.label(format!("{done} of {total}"));
    ui.button("Cancel").clicked()
}
