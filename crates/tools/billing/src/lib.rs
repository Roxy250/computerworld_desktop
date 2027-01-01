//! Billing: the bill page, price list, day summary, customers, applications and the owner PIN.

mod applications;
mod bill;
mod cards;
mod csv;
mod customers;
mod import;
mod lock;
mod money;
mod panel;
mod prices;
mod quick;
mod receipt;
mod records;
mod rule;
mod sale;
mod schema;
mod split;
mod store;
mod summary;
mod timers;
mod upi;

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
    recent: Vec<String>,
    /// Typed numbers go to the search box (quantity, then shortcut) instead of the
    /// last bill line.
    quantity_first: bool,
    /// Category shown on the bill page; empty is "Home".
    category: String,
    search: String,
    /// The search result that Enter adds.
    picked: usize,
    cash_given: String,
    held: Vec<sale::Sale>,
    shop: receipt::Shop,
    /// Receipts on one A4 sheet (4 or 6) and how many of this sheet are used.
    per_page: usize,
    receipt_used: usize,
    /// Receipts print as sideways strips in place of small blocks.
    strips: bool,
    timers: timers::Timers,
    whatsapp_phone: String,
    printing: bill::Printing,
    /// Set when something was added to the bill from another page.
    show_bill: bool,
    backup_folder: PathBuf,
    error: Option<String>,
    other_name: String,
    other_amount: String,
    /// The "Other item" boxes are tucked away until asked for.
    other_open: bool,
    cards: cards::Cards,
    /// The shop's UPI ID, set by the owner. Kept in the records, not in the code.
    upi_id: String,
    /// The reference of the payment whose QR is on screen.
    upi_ref: Option<String>,
    /// A CSV file read and waiting for the owner to import it.
    import: Option<csv::Plan>,
    /// What the last import did.
    note: Option<String>,
    /// Which of the offered UPI amounts the QR shows.
    upi_pick: usize,
    /// Change from the last sale, shown until the next item.
    returned: Option<i64>,
    /// A box was in use when this frame began, so Enter belongs to it.
    typing_at_start: bool,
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
            recent: Vec::new(),
            quantity_first: true,
            category: String::new(),
            search: String::new(),
            picked: 0,
            cash_given: String::new(),
            held: Vec::new(),
            shop: receipt::Shop::default(),
            per_page: 6,
            receipt_used: 0,
            strips: false,
            timers: timers::Timers::default(),
            whatsapp_phone: String::new(),
            printing: bill::Printing::default(),
            show_bill: false,
            backup_folder: PathBuf::new(),
            error: None,
            other_name: String::new(),
            other_amount: String::new(),
            other_open: false,
            cards: cards::Cards::default(),
            upi_id: String::new(),
            upi_ref: None,
            import: None,
            note: None,
            upi_pick: 0,
            returned: None,
            typing_at_start: false,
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
                store.recent()?,
                store.removed_services()?,
                store.get("backup_folder")?.unwrap_or_default(),
                store.get("owner_pin")?.unwrap_or_default(),
                store.customers()?,
                store.applications()?,
                store.day(self.date.unwrap_or_else(|| Local::now().date_naive()))?,
            ))
        };
        let text = |key: &str| store.get(key).ok().flatten().unwrap_or_default();
        self.shop = receipt::Shop {
            name: store
                .get("shop_name")
                .ok()
                .flatten()
                .unwrap_or_else(|| "Computer World".to_owned()),
            address: text("shop_address"),
            phone: text("shop_phone"),
        };
        self.upi_id = text("upi_id");
        self.timers.load([text("pc1"), text("pc2")]);
        self.quantity_first = text("quantity_first") != "no";
        self.per_page = if text("receipt_per_page") == "4" {
            4
        } else {
            6
        };
        self.strips = text("receipt_format") == "strips";
        self.receipt_used = text("receipt_used").parse().unwrap_or(0) % self.per_sheet();
        match read() {
            Ok((
                services,
                last,
                most_used,
                recent,
                removed,
                folder,
                pin,
                customers,
                applications,
                day,
            )) => {
                self.lock.stored = pin;
                self.customers = customers;
                self.applications = applications;
                self.day = day;
                self.day_date = self.date.unwrap_or_else(|| Local::now().date_naive());
                self.services = services;
                self.last = last;
                self.most_used = most_used;
                self.recent = recent;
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
        self.receipt_setting(ui);
        self.upi_setting(ui);
        self.counter_setting(ui);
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

    /// How typed numbers work on the Billing page.
    fn counter_setting(&mut self, ui: &mut egui::Ui) {
        let text = "Type the quantity first (25x adds 25 Xerox)";
        if !ui.checkbox(&mut self.quantity_first, text).changed() {
            return;
        }
        let Some(store) = &self.store else { return };
        let value = if self.quantity_first { "yes" } else { "no" };
        match store.set("quantity_first", value) {
            Ok(()) => self.error = None,
            Err(e) => self.report(&e),
        }
    }

    /// Receipts that fit on the sheet in the current format.
    fn per_sheet(&self) -> usize {
        if self.strips { 6 } else { self.per_page }
    }

    /// Heading and size of printed receipts.
    fn receipt_setting(&mut self, ui: &mut egui::Ui) {
        let mut save = false;
        let mut per_page = self.per_page;
        ui.label("Receipt heading (English letters)");
        for (text, hint) in [
            (&mut self.shop.name, "Shop name"),
            (&mut self.shop.address, "Address"),
            (&mut self.shop.phone, "Phone"),
        ] {
            let field = egui::TextEdit::singleline(text).hint_text(hint);
            ui.add(field.desired_width(320.0));
        }
        let mut strips = self.strips;
        ui.horizontal(|ui| {
            ui.label("Receipt format");
            ui.selectable_value(&mut strips, false, "Blocks, with a blank bill beside");
            ui.selectable_value(&mut strips, true, "Long sideways strips, 6 a sheet");
        });
        ui.horizontal(|ui| {
            if !strips {
                ui.label("Blocks on one A4 sheet");
                ui.selectable_value(&mut per_page, 4, "4");
                ui.selectable_value(&mut per_page, 6, "6");
            }
            save = ui.button("Save receipt settings").clicked();
        });
        let resized = per_page != self.per_page || strips != self.strips;
        if resized {
            // The used part of the old layout does not fit the new one.
            self.per_page = per_page;
            self.strips = strips;
            self.receipt_used = 0;
        }
        if !(save || resized) {
            return;
        }
        let Some(store) = &self.store else { return };
        let saved = [
            ("shop_name", self.shop.name.clone()),
            ("shop_address", self.shop.address.clone()),
            ("shop_phone", self.shop.phone.clone()),
            ("receipt_per_page", self.per_page.to_string()),
            ("receipt_used", self.receipt_used.to_string()),
            (
                "receipt_format",
                if self.strips { "strips" } else { "blocks" }.to_owned(),
            ),
        ]
        .iter()
        .try_for_each(|(key, value)| store.set(key, value));
        match saved {
            Ok(()) => self.error = None,
            Err(e) => self.report(&e),
        }
    }

    fn show_error(&self, ui: &mut egui::Ui) {
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
}
