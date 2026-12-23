// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cw_core::{Page, Settings, data_dir, logging};
use cw_ui::{GalleryState, theme};
use eframe::egui;

fn main() -> eframe::Result {
    let dir = data_dir();
    logging::init(&dir);
    let settings = Settings::load(&dir.join("settings.toml")).unwrap_or_default();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 700.0])
            .with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Computer World",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx, settings.theme);
            Ok(Box::new(App::default()))
        }),
    )
}

/// Task A replaces this with the real shell.
#[derive(Default)]
struct App {
    page: Page,
    gallery: GalleryState,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("sidebar").show(ui, |ui| {
            for page in Page::ALL {
                ui.selectable_value(&mut self.page, page, page.title());
            }
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading(self.page.title());
            if self.page == Page::Settings {
                cw_ui::gallery(ui, &mut self.gallery);
            }
        });
    }
}
