//! Widget gallery displaying all shared controls and statuses across themes.

use egui::RichText;

use crate::tokens;
use crate::widgets::{self, Status};

#[derive(Debug)]
pub struct GalleryState {
    pub done: usize,
    pub total: usize,
    pub sample_text: String,
    pub checked: bool,
    pub selected_option: usize,
    pub last_action: String,
}

impl Default for GalleryState {
    fn default() -> Self {
        Self {
            done: 3,
            total: 10,
            sample_text: String::from("Sample input"),
            checked: true,
            selected_option: 0,
            last_action: String::from("None"),
        }
    }
}

const OPTIONS: [&str; 3] = ["A4 Print", "4x6 Photo", "Single Card"];

pub fn gallery(ui: &mut egui::Ui, state: &mut GalleryState) {
    let palette = tokens::palette(ui.visuals().dark_mode);

    ui.heading(RichText::new("Widget Gallery").color(palette.text));
    ui.add_space(tokens::SPACE);

    ui.horizontal(|ui| {
        if widgets::primary_button(ui, "Primary Action").clicked() {
            state.last_action = String::from("Primary clicked");
        }
        if widgets::secondary_button(ui, "Secondary Action").clicked() {
            state.last_action = String::from("Secondary clicked");
        }
    });

    ui.add_space(tokens::SPACE);

    ui.horizontal(|ui| {
        widgets::status_label(ui, Status::Ok, "Ready");
        widgets::status_label(ui, Status::Warn, "Needs Attention");
        widgets::status_label(ui, Status::Error, "Failed");
    });

    ui.add_space(tokens::SPACE);

    widgets::file_row(ui, "document_scan_001.pdf", Status::Ok, "Ready");
    widgets::file_row(
        ui,
        "very_long_archive_filename_with_many_details_2026_final_v2.pdf",
        Status::Warn,
        "Password",
    );
    widgets::file_row(ui, "corrupt_card_scan.png", Status::Error, "Unreadable");

    ui.add_space(tokens::SPACE);

    if widgets::drop_zone(ui, "Drop files here or click to browse").clicked() {
        state.last_action = String::from("Drop zone clicked");
    }

    ui.add_space(tokens::SPACE);

    ui.horizontal(|ui| {
        ui.label(RichText::new("Label:").color(palette.text));
        ui.text_edit_singleline(&mut state.sample_text);

        ui.checkbox(&mut state.checked, RichText::new("Enabled").color(palette.text));

        egui::ComboBox::from_label(RichText::new("Preset").color(palette.text))
            .selected_text(OPTIONS[state.selected_option.min(OPTIONS.len() - 1)])
            .show_ui(ui, |combo_ui| {
                for (idx, option) in OPTIONS.iter().enumerate() {
                    combo_ui.selectable_value(
                        &mut state.selected_option,
                        idx,
                        RichText::new(*option).color(palette.text),
                    );
                }
            });
    });

    ui.add_space(tokens::SPACE);

    ui.horizontal(|ui| {
        ui.label(RichText::new("Progress:").color(palette.text));
        let max_done = state.total.max(1);
        let mut slider_val = state.done.min(max_done);
        if ui
            .add(egui::Slider::new(&mut slider_val, 0..=max_done).text("Done"))
            .changed()
        {
            state.done = slider_val;
        }
        if ui
            .add(egui::Slider::new(&mut state.total, 0..=25).text("Total"))
            .changed()
            && state.done > state.total
        {
            state.done = state.total;
        }
    });

    ui.add_space(tokens::SPACE * 0.5);

    if widgets::progress_row(ui, state.done, state.total) {
        state.done = 0;
        state.last_action = String::from("Progress cancelled");
    }

    ui.add_space(tokens::SPACE);

    ui.label(
        RichText::new(format!("Last action: {}", state.last_action)).color(palette.muted),
    );
}