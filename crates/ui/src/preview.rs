//! The sheet preview on the right half of a tool.

use egui::{TextureHandle, Ui};

/// Each page as large as the column and the window allow.
pub fn pages(ui: &mut Ui, pages: &[TextureHandle]) {
    let width = ui.available_width();
    let height = ui.ctx().content_rect().height() * 0.8;
    for page in pages {
        let size = page.resolution_vec2();
        let scale = (width / size.x).min(height / size.y);
        ui.image((page.id(), size * scale));
    }
}
