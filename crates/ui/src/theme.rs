//! Task B implements `apply`. Keep the signature.

use cw_core::ThemeChoice;

/// Applies colours, text sizes and spacing from `tokens` to both themes and
/// selects the one asked for. Called at startup and when the choice changes.
pub fn apply(ctx: &egui::Context, choice: ThemeChoice) {
    // TODO(task B): style both themes from `crate::tokens`.
    ctx.set_theme(match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
    });
}
