//! Billing: the bill page, price list, day summary, customers, applications and the owner PIN.

mod applications;
mod customers;
mod lock;
mod money;
mod panel;
mod prices;
mod records;
mod rule;
mod sale;
mod schema;
mod store;
mod summary;

use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use cw_core::{Result, logging};
use records::{Application, Customer, Day};
use store::{Saved, Service, Store};

pub struct Billing {
    /// `None` if the records could not be opened; `error` then says why.
    store: Option<Store>,
    services: Vec<Service>,
    removed: Vec<(i64, String)>,
    sale: sale::Sale,
    last: Option<Saved>,
    most_used: Vec<String>,
    /// Category shown on the bill page; empty is "Most used".
    category: String,
    search: String,
    /// Set when something was added to the bill from another page.
    show_bill: bool,
    backup_folder: PathBuf,
    error: Option<String>,
    other_name: String,
    other_amount: String,
    prices: prices::Editor,
    lock: lock::Lock,
    /// Day shown in the summary; `None` is today.
    date: Option<NaiveDate>,
    day: Day,
    /// The date `day` was read for.
    day_date: NaiveDate,
    customers: Vec<Customer>,
    customer_form: Customer,
    customer_search: String,
    applications: Vec<Application>,
    application_form: applications::Form,
    application_search: String,
    delivered_too: bool,
}

impl Billing {
    pub fn open(data_dir: &Path) -> Self {
        let mut billing = Self {
            store: None,
            services: Vec::new(),
            removed: Vec::new(),
            sale: sale::Sale::default(),
            last: None,
            most_used: Vec::new(),
            category: String::new(),
            search: String::new(),
            show_bill: false,
            backup_folder: PathBuf::new(),
            error: None,
            other_name: String::new(),
            other_amount: String::new(),
            prices: prices::Editor::default(),
            lock: lock::Lock::default(),
            date: None,
            day: Day::default(),
            day_date: Local::now().date_naive(),
            customers: Vec::new(),
            customer_form: Customer::default(),
            customer_search: String::new(),
            applications: Vec::new(),
            application_form: applications::Form::default(),
            application_search: String::new(),
            delivered_too: false,
        };
        match Store::open(&data_dir.join("billing.db")) {
            Ok(store) => billing.store = Some(store),
            Err(e) => billing.report(&e),
        }
        billing.reset_pin_if_asked(data_dir);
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
                store.most_used()?,
                store.removed_services()?,
                store.get("backup_folder")?.unwrap_or_default(),
                store.get("owner_pin")?.unwrap_or_default(),
                store.customers()?,
                store.applications()?,
                store.day(self.date.unwrap_or_else(|| Local::now().date_naive()))?,
            ))
        };
        match read() {
            Ok((services, last, most_used, removed, folder, pin, customers, applications, day)) => {
                self.lock.stored = pin;
                self.customers = customers;
                self.applications = applications;
                self.day = day;
                self.day_date = self.date.unwrap_or_else(|| Local::now().date_naive());
                self.services = services;
                self.last = last;
                self.most_used = most_used;
                self.removed = removed;
                self.backup_folder = folder.into();
            }
            Err(e) => self.report(&e),
        }
    }

    /// True once after another page asked for the bill to be shown.
    pub fn take_show_bill(&mut self) -> bool {
        std::mem::take(&mut self.show_bill)
    }

    fn load_day(&mut self, date: NaiveDate) {
        self.day_date = date;
        let Some(store) = &self.store else { return };
        match store.day(date) {
            Ok(day) => self.day = day,
            Err(e) => self.report(&e),
        }
    }

    fn cancel_sale(&mut self, id: i64) {
        let Some(store) = &self.store else { return };
        match store.cancel(id) {
            Ok(()) => {
                self.reload();
                self.application_form.refresh_paid(&self.applications);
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

    /// Owner PIN and backup folder, for the Settings page.
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Billing");
        if !self.gate(ui) {
            return;
        }
        self.pin_setting(ui);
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
