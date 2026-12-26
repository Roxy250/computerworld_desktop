//! Billing: the price list and the sale panel.

mod money;
mod panel;
mod prices;
mod sale;
mod store;

use std::path::{Path, PathBuf};

use chrono::Local;
use cw_core::{Result, logging};
use store::{Saved, Service, Store};

pub struct Billing {
    /// `None` if the records could not be opened; `error` then says why.
    store: Option<Store>,
    services: Vec<Service>,
    sale: sale::Sale,
    last: Option<Saved>,
    examples: bool,
    backup_folder: PathBuf,
    error: Option<String>,
    other_name: String,
    other_amount: String,
    prices: prices::Drafts,
}

impl Billing {
    pub fn open(data_dir: &Path) -> Self {
        let mut billing = Self {
            store: None,
            services: Vec::new(),
            sale: sale::Sale::default(),
            last: None,
            examples: false,
            backup_folder: PathBuf::new(),
            error: None,
            other_name: String::new(),
            other_amount: String::new(),
            prices: prices::Drafts::default(),
        };
        match Store::open(&data_dir.join("billing.db")) {
            Ok(store) => billing.store = Some(store),
            Err(e) => billing.report(&e),
        }
        billing.reload();
        billing.daily_backup();
        billing
    }

    fn report(&mut self, error: &cw_core::AppError) {
        logging::log(logging::Level::Error, &error.to_string());
        self.error = Some(error.to_string());
    }

    /// Reads again what the screens show.
    fn reload(&mut self) {
        let Some(store) = &self.store else { return };
        let read = || -> Result<_> {
            Ok((
                store.services()?,
                store.last_sale()?,
                store.get("example_prices")?.as_deref() == Some("1"),
                store.get("backup_folder")?.unwrap_or_default(),
            ))
        };
        match read() {
            Ok((services, last, examples, folder)) => {
                self.services = services;
                self.last = last;
                self.examples = examples;
                self.backup_folder = folder.into();
            }
            Err(e) => self.report(&e),
        }
    }

    fn backup(&mut self, name: &str) {
        let Some(store) = &self.store else { return };
        if self.backup_folder.as_os_str().is_empty() {
            return;
        }
        if let Err(e) = store.backup(&self.backup_folder, name) {
            self.report(&e);
        }
    }

    /// One copy the first time the app is opened each day.
    fn daily_backup(&mut self) {
        let name = format!("billing {}.db", Local::now().format("%Y-%m-%d"));
        if !self.backup_folder.join(&name).exists() {
            self.backup(&name);
        }
    }

    /// Call when the app closes, so the day's sales are copied too.
    pub fn closing_backup(&mut self) {
        let name = format!("billing {}.db", Local::now().format("%Y-%m-%d %H%M%S"));
        self.backup(&name);
    }

    /// The backup folder chooser for the Settings page.
    pub fn backup_setting(&mut self, ui: &mut egui::Ui) {
        ui.heading("Billing backup");
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.label("Folder for daily copies (for example in Google Drive)");
            if ui.button("Choose").clicked() {
                chosen = cw_ui::files::pick_folder();
            }
        });
        if let Some(folder) = chosen
            && let Some(store) = &self.store
        {
            match store.set("backup_folder", &folder.to_string_lossy()) {
                Ok(()) => {
                    self.error = None;
                    self.reload();
                    self.daily_backup();
                }
                Err(e) => self.report(&e),
            }
        }
        if self.backup_folder.as_os_str().is_empty() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "No backup folder chosen. Records are only on this PC.",
            );
        } else {
            ui.label(self.backup_folder.to_string_lossy());
        }
        self.show_error(ui);
    }

    fn show_error(&self, ui: &mut egui::Ui) {
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
}
