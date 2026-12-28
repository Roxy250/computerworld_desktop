// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use cw_billing::Billing;
use cw_converter::ConverterScreen;
use cw_core::{Page, Settings, ThemeChoice, data_dir, logging};
use cw_documents::TreeScreen;
use cw_forms::FormsScreen;
use cw_idcards::IdCardsScreen;
use cw_media::MediaScreen;
use cw_photos::PassportScreen;
use cw_qr::QrScreen;
use cw_sheets::{SheetsScreen, SlicerScreen};
use cw_ui::{GalleryState, theme};
use eframe::egui;

fn main() -> eframe::Result {
    let dir = data_dir();
    logging::init(&dir);

    let settings_path = dir.join("settings.toml");
    let settings = match Settings::load(&settings_path) {
        Ok(settings) => settings,
        Err(e) => {
            logging::log(logging::Level::Error, &format!("{e}; using defaults"));
            Settings::default()
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 700.0])
            .with_min_inner_size([900.0, 560.0])
            .with_maximized(true),
        ..Default::default()
    };

    eframe::run_native(
        "Computer World",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx, settings.theme);
            cw_documents::install_screen_font(&cc.egui_ctx);
            cc.egui_ctx
                .set_zoom_factor(settings.zoom_percent as f32 / 100.0);

            let billing = Billing::open(&dir);
            Ok(Box::new(App::new(settings, settings_path, billing)))
        }),
    )
}

struct App {
    page: Page,
    settings: Settings,
    settings_path: PathBuf,
    gallery: GalleryState,
    id_cards: IdCardsScreen,
    passport: PassportScreen,
    forms: FormsScreen,
    sheets: SheetsScreen,
    slicer: SlicerScreen,
    qr: QrScreen,
    /// Which tool the Photos page shows.
    photo_tab: usize,
    converter: ConverterScreen,
    media: MediaScreen,
    billing: Billing,
    family_tree: TreeScreen,
}

impl App {
    fn new(settings: Settings, settings_path: PathBuf, billing: Billing) -> Self {
        Self {
            page: Page::default(),
            settings,
            settings_path,
            gallery: GalleryState::default(),
            id_cards: IdCardsScreen::default(),
            passport: PassportScreen::default(),
            forms: FormsScreen::default(),
            sheets: SheetsScreen::default(),
            slicer: SlicerScreen::default(),
            qr: QrScreen::default(),
            photo_tab: 0,
            converter: ConverterScreen::default(),
            media: MediaScreen::default(),
            billing,
            family_tree: TreeScreen::default(),
        }
    }

    /// egui handles Ctrl with +, - and 0 itself; keep the setting in step and within limits.
    fn sync_zoom(&mut self, ctx: &egui::Context) {
        let percent = (ctx.zoom_factor() * 100.0).round() as u16;
        let limited = percent.clamp(90, 150);
        if limited != percent {
            ctx.set_zoom_factor(f32::from(limited) / 100.0);
        }
        self.settings.zoom_percent = limited;
    }

    fn persist_if_changed(&self, previous: &Settings) {
        if self.settings != *previous
            && let Err(e) = self.settings.save(&self.settings_path)
        {
            logging::log(logging::Level::Error, &e.to_string());
        }
    }

    fn show_sidebar(&mut self, ui: &mut egui::Ui) {
        let width = if self.settings.sidebar_collapsed {
            cw_ui::tokens::SIDEBAR_COLLAPSED_WIDTH
        } else {
            cw_ui::tokens::SIDEBAR_WIDTH
        };

        egui::Panel::left("sidebar")
            .exact_size(width)
            .resizable(false)
            .show(ui, |ui| {
                if self.settings.sidebar_collapsed {
                    // Narrow sidebar: less padding and no wrapping.
                    ui.spacing_mut().button_padding.x = cw_ui::tokens::SPACE / 4.0;
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                }

                if !self.settings.sidebar_collapsed {
                    ui.strong("Computer World");
                    ui.separator();
                }

                // Justified, so the highlight spans the sidebar.
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for page in Page::ALL {
                        let label = if self.settings.sidebar_collapsed {
                            short_page_label(page)
                        } else {
                            page.title()
                        };

                        if ui.selectable_label(self.page == page, label).clicked() {
                            self.page = page;
                        }
                    }
                });

                ui.separator();
                let (arrow, hint) = if self.settings.sidebar_collapsed {
                    (">>", "Expand sidebar")
                } else {
                    ("<< Collapse", "Collapse sidebar")
                };
                if ui.button(arrow).on_hover_text(hint).clicked() {
                    self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
                }
            });
    }

    fn show_header(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("header").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(self.page.title());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("New bill (F2)").clicked() {
                        self.page = Page::Billing;
                    }
                });
            });
        });
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2)) {
            self.page = Page::Billing;
        }
    }

    fn show_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| match self.page {
            Page::Settings => self.show_settings(ui),
            Page::Pdf => self.converter.show(ui),
            Page::Media => self.media.show(ui, &self.settings.tools_folder),
            Page::IdCards => self.id_cards.show(ui, self.settings.keep_prints_days),
            Page::Photos => {
                ui.horizontal(|ui| {
                    let names = [
                        "Passport photos",
                        "Form photo and signature",
                        "Photo sheets",
                        "Photo slicer",
                    ];
                    for (index, name) in names.into_iter().enumerate() {
                        ui.selectable_value(&mut self.photo_tab, index, name);
                    }
                });
                ui.separator();
                let keep = self.settings.keep_prints_days;
                match self.photo_tab {
                    1 => self.forms.show(ui),
                    2 => self.sheets.show(ui, keep),
                    3 => self.slicer.show(ui),
                    _ => self.passport.show(ui, keep),
                }
            }
            Page::Qr => self.qr.show(ui),
            Page::Documents => {
                self.family_tree.show(ui);
                ui.weak("Resume builder: coming next.");
            }
            Page::PriceList => self.billing.price_list(ui),
            Page::Customers => self.billing.customers_page(ui),
            Page::Applications => self.billing.applications_page(ui),
            Page::Summary => self.billing.day_summary(ui),
            page => {
                if let Some(tools) = tools_for_page(page) {
                    for tool in tools {
                        ui.horizontal(|ui| {
                            ui.label(*tool);
                            ui.label("Coming soon");
                        });
                        ui.separator();
                    }
                } else {
                    ui.label("Coming later");
                }
            }
        });
    }

    fn show_print_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Printing");
        ui.horizontal(|ui| {
            ui.label("Keep printed sheets for reprinting");
            egui::ComboBox::from_id_salt("keep_prints")
                .selected_text(keep_label(self.settings.keep_prints_days))
                .show_ui(ui, |ui| {
                    for days in [0, 1, 7, 30] {
                        ui.selectable_value(
                            &mut self.settings.keep_prints_days,
                            days,
                            keep_label(days),
                        );
                    }
                });
        });
        ui.label("These sheets hold customers' ID details, so shorter is safer.");
    }

    fn show_media_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Media programs");
        ui.horizontal(|ui| {
            ui.label("Folder with ffmpeg and yt-dlp");
            if ui.button("Choose").clicked()
                && let Some(folder) = cw_ui::files::pick_folder()
            {
                self.settings.tools_folder = folder.to_string_lossy().into_owned();
            }
            if !self.settings.tools_folder.is_empty() && ui.button("Clear").clicked() {
                self.settings.tools_folder.clear();
            }
        });
        if self.settings.tools_folder.is_empty() {
            ui.label("Not chosen: the app looks beside itself and on PATH.");
        } else {
            ui.label(&self.settings.tools_folder);
        }
    }

    fn show_settings(&mut self, ui: &mut egui::Ui) {
        self.show_print_settings(ui);
        self.show_media_settings(ui);
        self.billing.settings(ui);
        ui.heading("ID cards");
        self.id_cards.back_page_setting(ui);
        ui.heading("Appearance");

        ui.horizontal(|ui| {
            ui.label("Theme");
            egui::ComboBox::from_id_salt("theme_choice")
                .selected_text(theme_label(self.settings.theme))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.theme, ThemeChoice::System, "System");
                    ui.selectable_value(&mut self.settings.theme, ThemeChoice::Light, "Light");
                    ui.selectable_value(&mut self.settings.theme, ThemeChoice::Dark, "Dark");
                });
        });

        ui.horizontal(|ui| {
            ui.label("Zoom");
            egui::ComboBox::from_id_salt("zoom_choice")
                .selected_text(format!("{}%", self.settings.zoom_percent))
                .show_ui(ui, |ui| {
                    for percent in [90, 100, 110, 125, 150] {
                        ui.selectable_value(
                            &mut self.settings.zoom_percent,
                            percent,
                            format!("{percent}%"),
                        );
                    }
                });
        });

        ui.separator();
        cw_ui::gallery(ui, &mut self.gallery);
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.billing.closing_backup();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let previous = self.settings.clone();
        self.id_cards.tidy(&ctx, self.settings.keep_prints_days);
        self.passport.tidy(self.settings.keep_prints_days);

        self.sync_zoom(&ctx);
        self.billing.tick(&ctx);

        // Side panels first, so they run the full height of the window.
        self.show_sidebar(ui);
        self.show_header(ui);
        egui::CentralPanel::default().show(ui, |ui| {
            // The bill page lays itself out and scrolls its own parts.
            if self.page == Page::Billing {
                self.billing.bill_page(ui);
            } else {
                self.show_page(ui);
            }
        });
        if self.billing.take_show_bill() {
            self.page = Page::Billing;
        }

        if self.settings.theme != previous.theme {
            theme::apply(&ctx, self.settings.theme);
        }

        if self.settings.zoom_percent != previous.zoom_percent {
            ctx.set_zoom_factor(f32::from(self.settings.zoom_percent) / 100.0);
        }

        self.persist_if_changed(&previous);
    }
}

fn short_page_label(page: Page) -> &'static str {
    match page {
        Page::IdCards => "ID",
        Page::Photos => "PH",
        Page::Pdf => "PD",
        Page::Media => "ME",
        Page::Qr => "QR",
        Page::Documents => "DO",
        Page::Billing => "BL",
        Page::PriceList => "PL",
        Page::Customers => "CU",
        Page::Applications => "AP",
        Page::Summary => "DS",
        Page::Settings => "SE",
    }
}

fn keep_label(days: u16) -> String {
    match days {
        0 => "Don't keep".to_owned(),
        1 => "1 day".to_owned(),
        n => format!("{n} days"),
    }
}

fn theme_label(theme: ThemeChoice) -> &'static str {
    match theme {
        ThemeChoice::System => "System",
        ThemeChoice::Light => "Light",
        ThemeChoice::Dark => "Dark",
    }
}

fn tools_for_page(page: Page) -> Option<&'static [&'static str]> {
    match page {
        Page::IdCards => Some(&["Aadhaar", "Ayushman", "E-Shram", "EPIC", "Senior Citizen"]),
        Page::Photos
        | Page::Pdf
        | Page::Media
        | Page::Qr
        | Page::Documents
        | Page::Billing
        | Page::PriceList
        | Page::Customers
        | Page::Applications
        | Page::Summary
        | Page::Settings => None,
    }
}

#[cfg(test)]
mod tests {
    use super::tools_for_page;
    use cw_core::Page;

    #[test]
    fn tool_pages_have_the_expected_number_of_entries() {
        assert_eq!(tools_for_page(Page::IdCards).map_or(0, <[_]>::len), 5);
    }

    #[test]
    fn non_tool_pages_are_marked_for_later() {
        assert!(tools_for_page(Page::PriceList).is_none());
        assert!(tools_for_page(Page::Customers).is_none());
        assert!(tools_for_page(Page::Applications).is_none());
        assert!(tools_for_page(Page::Summary).is_none());
    }
}
