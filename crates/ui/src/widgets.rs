//! Shared UI widgets styled strictly from `crate::tokens`.

use egui::{
    Color32, CornerRadius, FontId, Response, RichText, Sense, Stroke, TextStyle, Ui, Vec2, pos2,
};

use crate::tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Error,
}

fn current_palette(ui: &Ui) -> &'static tokens::Palette {
    tokens::palette(ui.visuals().dark_mode)
}

fn status_color(palette: &tokens::Palette, status: Status) -> Color32 {
    match status {
        Status::Ok => palette.ok,
        Status::Warn => palette.warn,
        Status::Error => palette.error,
    }
}

fn status_symbol(status: Status) -> &'static str {
    // ASCII/basic punctuation symbols guaranteed to render in egui's default fonts.
    match status {
        Status::Ok => "[OK]",
        Status::Warn => "[!]",
        Status::Error => "[x]",
    }
}

pub(crate) fn progress_fraction(done: usize, total: usize) -> f32 {
    if total == 0 {
        0.0
    } else {
        (done.min(total) as f32) / (total as f32)
    }
}

fn truncate_middle(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let keep = max_chars - 3;
    let head = keep / 2 + keep % 2;
    let tail = keep / 2;
    let prefix: String = text.chars().take(head).collect();
    let suffix: String = text
        .chars()
        .rev()
        .take(tail)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}...{suffix}")
}

/// Filled button. At most one per screen.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let palette = current_palette(ui);
    let radius = CornerRadius::same(tokens::RADIUS);
    let font_id = ui
        .style()
        .text_styles
        .get(&TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| FontId::proportional(tokens::TEXT_BODY));

    let text_galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_id, palette.on_accent);
    let desired_size = Vec2::new(
        (text_galley.size().x + tokens::SPACE * 3.0).max(tokens::BUTTON_HEIGHT * 2.0),
        tokens::BUTTON_HEIGHT,
    );

    let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() || response.is_pointer_button_down_on() {
            palette.accent_hover
        } else {
            palette.accent
        };
        ui.painter().rect_filled(rect, radius, fill);
        let text_pos = pos2(
            rect.center().x - text_galley.size().x * 0.5,
            rect.center().y - text_galley.size().y * 0.5,
        );
        ui.painter()
            .galley(text_pos, text_galley, palette.on_accent);
    }
    response
}

/// Outlined button.
pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    let palette = current_palette(ui);
    let radius = CornerRadius::same(tokens::RADIUS);
    let font_id = ui
        .style()
        .text_styles
        .get(&TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| FontId::proportional(tokens::TEXT_BODY));

    let text_galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_id.clone(), palette.text);
    let desired_size = Vec2::new(
        (text_galley.size().x + tokens::SPACE * 3.0).max(tokens::BUTTON_HEIGHT * 2.0),
        tokens::BUTTON_HEIGHT,
    );

    let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
    if ui.is_rect_visible(rect) {
        let (bg, border_color, fg) = if response.is_pointer_button_down_on() || response.hovered() {
            (palette.tint, palette.accent, palette.accent)
        } else {
            (palette.card, palette.line, palette.text)
        };
        ui.painter().rect_filled(rect, radius, bg);
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, border_color),
            egui::StrokeKind::Inside,
        );

        let galley = ui.painter().layout_no_wrap(text.to_owned(), font_id, fg);
        let text_pos = pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
    response
}

/// Warnings and errors as coloured text with a symbol, so status does not depend on colour alone.
pub fn status_label(ui: &mut Ui, status: Status, text: &str) -> Response {
    // Only problems are shown; success needs no message.
    if status == Status::Ok {
        return ui.allocate_response(Vec2::ZERO, Sense::hover());
    }
    let palette = current_palette(ui);
    let color = status_color(palette, status);
    let symbol = status_symbol(status);
    let label = if text.is_empty() {
        symbol.to_owned()
    } else {
        format!("{symbol} {text}")
    };
    ui.label(RichText::new(label).color(color))
}

/// One file in a list: name on the left, status on the right.
pub fn file_row(ui: &mut Ui, name: &str, status: Status, note: &str) {
    row(ui, name, status, note, None);
}

/// `file_row` with a dustbin at the end. Returns true when it is clicked.
pub fn removable_file_row(ui: &mut Ui, name: &str, status: Status, note: &str) -> bool {
    let mut removed = false;
    row(ui, name, status, note, Some(&mut removed));
    removed
}

/// A small button with a drawn dustbin.
fn dustbin_button(ui: &mut Ui) -> Response {
    let palette = current_palette(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(tokens::ROW_HEIGHT), Sense::click());
    let color = if response.hovered() {
        palette.error
    } else {
        palette.muted
    };
    let stroke = Stroke::new(1.3, color);
    let at = |x: f32, y: f32| rect.center() + egui::vec2(x, y);
    let painter = ui.painter();
    // Lid and handle, then the body with two ribs.
    painter.line_segment([at(-7.0, -5.0), at(7.0, -5.0)], stroke);
    painter.line_segment([at(-2.5, -7.5), at(2.5, -7.5)], stroke);
    for (from, to) in [
        (at(-5.0, -5.0), at(-4.0, 7.0)),
        (at(-4.0, 7.0), at(4.0, 7.0)),
        (at(4.0, 7.0), at(5.0, -5.0)),
        (at(-1.5, -2.0), at(-1.5, 4.0)),
        (at(1.5, -2.0), at(1.5, 4.0)),
    ] {
        painter.line_segment([from, to], stroke);
    }
    response.on_hover_text("Remove")
}

fn row(ui: &mut Ui, name: &str, status: Status, note: &str, removed: Option<&mut bool>) {
    let palette = current_palette(ui);
    let (row_rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), tokens::ROW_HEIGHT),
        Sense::hover(),
    );

    if ui.is_rect_visible(row_rect) {
        let mut child_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child_ui.spacing_mut().item_spacing.x = tokens::SPACE;

        let max_name_chars = ((row_rect.width() * 0.55) / tokens::TEXT_SMALL).max(8.0) as usize;
        let display_name = truncate_middle(name, max_name_chars);
        child_ui.label(RichText::new(display_name).color(palette.text));

        child_ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |right_ui| {
                if let Some(removed) = removed {
                    *removed = dustbin_button(right_ui).clicked();
                }
                status_label(right_ui, status, note);
            },
        );

        let line_y = row_rect.bottom() - 0.5;
        ui.painter().line_segment(
            [
                pos2(row_rect.left(), line_y),
                pos2(row_rect.right(), line_y),
            ],
            Stroke::new(1.0, palette.line),
        );
    }
}

fn draw_dashed_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let _ = radius;
    let step = (dash_len + gap_len).max(2.0);
    let edges = [
        (
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), rect.top()),
        ),
        (
            pos2(rect.right(), rect.top()),
            pos2(rect.right(), rect.bottom()),
        ),
        (
            pos2(rect.right(), rect.bottom()),
            pos2(rect.left(), rect.bottom()),
        ),
        (
            pos2(rect.left(), rect.bottom()),
            pos2(rect.left(), rect.top()),
        ),
    ];

    for (start, end) in edges {
        let delta = end - start;
        let length = delta.length();
        if length <= 0.0 {
            continue;
        }
        let dir = delta / length;
        let mut dist = 0.0;
        while dist < length {
            let seg_end = (dist + dash_len).min(length);
            painter.line_segment([start + dir * dist, start + dir * seg_end], stroke);
            dist += step;
        }
    }
}

/// Dashed "drop files here or click to browse" area. The caller opens the
/// file dialog when the response is clicked.
pub fn drop_zone(ui: &mut Ui, text: &str) -> Response {
    let palette = current_palette(ui);
    let radius = CornerRadius::same(tokens::RADIUS);
    let height = tokens::BUTTON_HEIGHT * 2.0;
    let width = ui.available_width().max(tokens::BUTTON_HEIGHT * 3.0);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let (fill, border_color, fg) = if response.hovered() || response.is_pointer_button_down_on()
        {
            (palette.side, palette.text, palette.text)
        } else {
            (palette.background, palette.muted, palette.text)
        };

        ui.painter().rect_filled(rect, radius, fill);
        draw_dashed_rect(
            ui.painter(),
            rect.shrink(0.5),
            tokens::RADIUS,
            Stroke::new(1.0, border_color),
            tokens::SPACE,
            tokens::SPACE * 0.75,
        );

        let font_id = ui
            .style()
            .text_styles
            .get(&TextStyle::Body)
            .cloned()
            .unwrap_or_else(|| FontId::proportional(tokens::TEXT_BODY));
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font_id, fg);
        let text_pos = pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
    response
}

/// Progress bar with "done of total". Returns true when Cancel is clicked.
pub fn progress_row(ui: &mut Ui, done: usize, total: usize) -> bool {
    let palette = current_palette(ui);
    let radius = CornerRadius::same(tokens::RADIUS);
    let fraction = progress_fraction(done, total);
    let mut cancelled = false;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = tokens::SPACE;

        let bar_height = tokens::ROW_HEIGHT * 0.6;
        let cancel_width = tokens::BUTTON_HEIGHT * 2.5;
        let label_text = format!("{done} of {total}");
        let label_width = (label_text.chars().count() as f32 * tokens::TEXT_SMALL * 0.7)
            .max(tokens::TEXT_BODY * 4.5);
        let bar_width = (ui.available_width() - cancel_width - label_width - tokens::SPACE * 2.0)
            .max(tokens::BUTTON_HEIGHT * 2.0);

        let (bar_rect, _) =
            ui.allocate_exact_size(Vec2::new(bar_width, bar_height), Sense::hover());
        if ui.is_rect_visible(bar_rect) {
            ui.painter().rect_filled(bar_rect, radius, palette.side);
            ui.painter().rect_stroke(
                bar_rect,
                radius,
                Stroke::new(1.0, palette.line),
                egui::StrokeKind::Inside,
            );
            let fill_width = bar_rect.width() * fraction;
            if fill_width > 0.0 {
                let fill_rect =
                    egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_width, bar_height));
                ui.painter().rect_filled(fill_rect, radius, palette.text);
            }
        }

        ui.label(RichText::new(label_text).color(palette.text));

        if secondary_button(ui, "Cancel").clicked() {
            cancelled = true;
        }
    });

    cancelled
}

/// A white rounded box that groups things on the off-white page.
pub fn card() -> impl Fn(&Ui) -> egui::Frame {
    |ui: &Ui| {
        let palette = current_palette(ui);
        egui::Frame::new()
            .fill(palette.card)
            .stroke(Stroke::new(1.0, palette.line))
            .corner_radius(CornerRadius::same(tokens::CARD_RADIUS))
            .inner_margin(egui::Margin::same((tokens::SPACE * 1.5) as i8))
    }
}

/// The one main action of a screen, when it should be large.
pub fn big_button(ui: &mut Ui, text: &str, width: f32) -> Response {
    let palette = current_palette(ui);
    let label = RichText::new(text)
        .color(palette.on_accent)
        .size(tokens::TEXT_TITLE);
    ui.add(
        egui::Button::new(label)
            .fill(palette.accent)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(width, tokens::BIG_BUTTON_HEIGHT)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_fraction_handles_zero_total() {
        assert_eq!(progress_fraction(0, 0), 0.0);
        assert_eq!(progress_fraction(3, 0), 0.0);
    }

    #[test]
    fn progress_fraction_computes_ratio_and_clamps() {
        assert!((progress_fraction(0, 10) - 0.0).abs() < f32::EPSILON);
        assert!((progress_fraction(5, 10) - 0.5).abs() < f32::EPSILON);
        assert!((progress_fraction(10, 10) - 1.0).abs() < f32::EPSILON);
        assert!((progress_fraction(15, 10) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn truncate_middle_shortens_long_names() {
        assert_eq!(truncate_middle("short.pdf", 20), "short.pdf");
        let shortened = truncate_middle("very_long_document_name_for_testing.pdf", 14);
        assert!(shortened.contains("..."));
        assert!(shortened.chars().count() <= 14);
    }
}
