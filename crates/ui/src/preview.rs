//! The sheet preview: the right side of the window from top to bottom, one page at a
//! time, framed like a photo.

use egui::{
    Color32, CornerRadius, Id, Key, Modifiers, Rect, Shadow, TextureHandle, Ui, pos2, vec2,
};

use crate::tokens;

/// Room around the photo, wide enough for its shadow.
const MARGIN: f32 = 24.0;
/// The white edge of the photo.
const BORDER: f32 = 10.0;
/// Room under the photo for the page arrows.
const ARROWS: f32 = 32.0;

fn edge_id() -> Id {
    Id::unique("preview_edge")
}

/// Where the preview starts, if one was on screen a moment ago. The title bar stays left of it.
pub fn left_edge(ctx: &egui::Context) -> Option<f32> {
    let (frame, left) = ctx.data(|d| d.get_temp::<(u64, f32)>(edge_id()))?;
    (frame + 1 >= ctx.cumulative_frame_nr()).then_some(left)
}

/// Each page as large as the window allows.
pub fn pages(ui: &mut Ui, pages: &[TextureHandle]) {
    framed(ui, pages, f32::INFINITY);
}

/// The same, never enlarged more than `most` times.
pub fn framed(ui: &mut Ui, pages: &[TextureHandle], most: f32) {
    if pages.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let left = ui.max_rect().left();
    let area = Rect::from_min_max(pos2(left, screen.top()), screen.max);
    let frame = ctx.cumulative_frame_nr();
    if left_edge(&ctx) != Some(left) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(edge_id(), (frame, left)));

    // Painted on the page's own layer, so windows and dialogs stay above it.
    let painter = ctx.layer_painter(ui.layer_id());
    painter.rect_filled(area, 0.0, ui.visuals().panel_fill);

    let id = ui.scope_id().with("preview_page");
    let last = pages.len() - 1;
    let mut index = ctx.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(last);
    if last > 0 && ui.rect_contains_pointer(area.intersect(ui.clip_rect())) {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                index = index.saturating_sub(1);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                index = (index + 1).min(last);
            }
        });
    }

    let mut room = area.shrink(MARGIN);
    if last > 0 {
        room.max.y -= ARROWS;
    }
    let size = pages[index].resolution_vec2();
    let fit = room.size() - vec2(2.0 * BORDER, 2.0 * BORDER);
    let scale = (fit.x / size.x).min(fit.y / size.y).min(most).max(0.0);
    let outer = size * scale + vec2(2.0 * BORDER, 2.0 * BORDER);
    let corner = pos2(room.right() - outer.x, room.center().y - outer.y / 2.0);
    let photo = Rect::from_min_size(corner, outer);
    let shadow = Shadow {
        offset: [0, 6],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(80),
    };
    painter.add(shadow.as_shape(photo, CornerRadius::ZERO));
    painter.rect_filled(photo, 0.0, Color32::WHITE);
    painter.image(
        pages[index].id(),
        photo.shrink(BORDER),
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );

    if last > 0 {
        let button = vec2(tokens::ROW_HEIGHT, tokens::ROW_HEIGHT);
        let y = area.bottom() - MARGIN - button.y / 2.0;
        let right = area.right() - MARGIN;
        let next = Rect::from_min_size(pos2(right - button.x, y), button);
        let count = Rect::from_min_size(pos2(next.left() - 72.0, y), vec2(72.0, button.y));
        let back = Rect::from_min_size(pos2(count.left() - button.x, y), button);
        // A child of its own: the arrows must not make the page scroll.
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
        if ui.put(back, egui::Button::new("<")).clicked() {
            index = index.saturating_sub(1);
            ctx.request_repaint();
        }
        ui.put(
            count,
            egui::Label::new(format!("{} / {}", index + 1, last + 1)),
        );
        if ui.put(next, egui::Button::new(">")).clicked() {
            index = (index + 1).min(last);
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, index));
}
