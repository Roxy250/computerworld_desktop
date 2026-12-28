//! Applies approved tokens to Light and Dark egui themes and selects the active theme.

use cw_core::ThemeChoice;
use egui::{CornerRadius, FontFamily, FontId, Margin, Stroke, Style, Theme, Visuals};

use crate::tokens::{self, Palette};

fn apply_palette_to_style(style: &mut Style, palette: &Palette, dark_mode: bool) {
    let radius = CornerRadius::same(tokens::RADIUS);

    style.spacing.item_spacing = egui::vec2(tokens::SPACE, tokens::SPACE);
    style.spacing.button_padding = egui::vec2(tokens::SPACE * 1.5, tokens::SPACE * 0.75);
    style.spacing.window_margin = Margin::same(tokens::SPACE as i8);
    style.spacing.menu_margin = Margin::same(tokens::SPACE as i8);
    style.spacing.indent = tokens::SPACE * 2.0;
    style.spacing.interact_size.y = tokens::BUTTON_HEIGHT;

    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(tokens::TEXT_BODY, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(tokens::TEXT_BODY, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(tokens::TEXT_HEADING, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(tokens::TEXT_SMALL, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(tokens::TEXT_BODY, FontFamily::Monospace),
    );

    let mut visuals = if dark_mode {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.dark_mode = dark_mode;
    // No override_text_color: it would paint selected items black on black.
    visuals.panel_fill = palette.background;
    visuals.window_fill = palette.card;
    visuals.extreme_bg_color = palette.card;
    visuals.faint_bg_color = palette.side;

    visuals.window_corner_radius = radius;
    visuals.menu_corner_radius = radius;
    visuals.window_stroke = Stroke::new(1.0, palette.line);

    visuals.widgets.noninteractive.bg_fill = palette.background;
    visuals.widgets.noninteractive.weak_bg_fill = palette.background;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = palette.side;
    visuals.widgets.inactive.weak_bg_fill = palette.card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = palette.side;
    visuals.widgets.hovered.weak_bg_fill = palette.side;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.hovered.corner_radius = radius;

    // egui also takes the colour of "strong" text from `active.fg_stroke`, so
    // these two states must not be inverted. Only the selection is.
    for state in [&mut visuals.widgets.active, &mut visuals.widgets.open] {
        state.bg_fill = palette.line;
        state.weak_bg_fill = palette.line;
        state.bg_stroke = Stroke::new(1.0, palette.accent);
        state.fg_stroke = Stroke::new(1.0, palette.text);
        state.corner_radius = radius;
    }

    visuals.selection.bg_fill = palette.tint;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);

    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warn;
    visuals.error_fg_color = palette.error;

    style.visuals = visuals;
}

/// Applies colours, text sizes and spacing from `tokens` to both themes and
/// selects the one asked for. Called at startup and when the choice changes.
pub fn apply(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.style_mut_of(Theme::Light, |style| {
        apply_palette_to_style(style, &tokens::LIGHT, false);
    });
    ctx.style_mut_of(Theme::Dark, |style| {
        apply_palette_to_style(style, &tokens::DARK, true);
    });

    ctx.set_theme(match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
    });
}

/// Uses Windows' own Segoe UI when the PC has it. Nothing is shipped with the app,
/// and egui's fonts stay behind it for anything it lacks. Call once at start.
pub fn install_fonts(ctx: &egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    let Some(windows) = std::env::var_os("WINDIR") else {
        return;
    };
    let path = std::path::Path::new(&windows)
        .join("Fonts")
        .join("segoeui.ttf");
    let Ok(data) = std::fs::read(path) else {
        return;
    };
    ctx.add_font(FontInsert::new(
        "segoe",
        egui::FontData::from_owned(data),
        vec![InsertFontFamily {
            family: FontFamily::Proportional,
            priority: FontPriority::Highest,
        }],
    ));
}
