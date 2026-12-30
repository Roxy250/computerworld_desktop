//! The Price list page: a plain list, and one form for adding or changing.

use egui::{TextEdit, Ui};

use crate::Billing;
use crate::money;
use crate::rule::Rule;
use crate::store::Service;

/// The form, when open; price and fee stay as typed until saved.
#[derive(Default)]
pub struct Editor {
    open: Option<Draft>,
    search: String,
    /// The service whose Delete was pressed once.
    confirm: Option<i64>,
    show_deleted: bool,
}

struct Draft {
    service: Service,
    price: String,
    fee: String,
}

impl Draft {
    fn new(service: Service) -> Self {
        let price = if service.id == 0 {
            String::new()
        } else {
            service.rule.text()
        };
        let fee = if service.cost > 0 {
            money::plain(service.cost)
        } else {
            String::new()
        };
        Self {
            service,
            price,
            fee,
        }
    }

    fn read(&self) -> Result<Service, &'static str> {
        let mut service = self.service.clone();
        service.rule = Rule::parse(&self.price).ok_or("Check the price. See the examples.")?;
        service.cost = match self.fee.trim() {
            "" | "0" => 0,
            text => money::parse(text).ok_or("Enter the government fee as an amount.")?,
        };
        Ok(service)
    }
}

impl Billing {
    pub fn price_list(&mut self, ui: &mut Ui) {
        if !self.gate(ui) {
            return;
        }
        self.show_error(ui);
        if let Some(plan) = self.import.take() {
            self.import_check(ui, plan);
            return;
        }
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.prices.search)
                    .hint_text("Search service or category")
                    .desired_width(300.0),
            );
            if ui.button("New service").clicked() {
                self.prices.open = Some(Draft::new(Service {
                    id: 0,
                    name: String::new(),
                    category: String::new(),
                    rule: Rule::Flat(0),
                    cost: 0,
                    shown: true,
                }));
            }
            self.csv_buttons(ui);
        });
        self.service_form(ui);
        ui.separator();
        if !self.removed.is_empty() {
            let text = format!("Show deleted ({})", self.removed.len());
            ui.checkbox(&mut self.prices.show_deleted, text);
        }
        // (id, delete or restore)
        let mut remove = None;

        let search = self.prices.search.to_lowercase();
        let mut edit = None;
        egui::Grid::new("price_list")
            .striped(true)
            .num_columns(6)
            .show(ui, |ui| {
                // Hidden ones go to the end.
                let mut all: Vec<_> = self.services.iter().collect();
                all.sort_by_key(|s| !s.shown);
                for s in all {
                    let text = format!("{} {}", s.name, s.category).to_lowercase();
                    if !search.split_whitespace().all(|w| text.contains(w)) {
                        continue;
                    }
                    if ui.button("Edit").clicked() {
                        edit = Some(s.clone());
                    }
                    ui.label(&s.name);
                    ui.label(&s.category);
                    ui.label(s.rule.text());
                    ui.label(if s.shown { "" } else { "Hidden" });
                    if self.prices.confirm != Some(s.id) {
                        if ui.button("Delete").clicked() {
                            self.prices.confirm = Some(s.id);
                        }
                    } else {
                        let red = ui.visuals().error_fg_color;
                        let sure = egui::RichText::new("Confirm delete").color(red);
                        if ui.button(sure).clicked() {
                            remove = Some((s.id, true));
                        }
                    }
                    ui.end_row();
                }
                if self.prices.show_deleted {
                    for (id, name) in &self.removed {
                        if ui.button("Restore").clicked() {
                            remove = Some((*id, false));
                        }
                        ui.label(name);
                        ui.label("Deleted");
                        ui.end_row();
                    }
                }
            });
        if let Some(service) = edit {
            self.prices.open = Some(Draft::new(service));
        }
        if let Some((id, removed)) = remove
            && let Some(store) = &self.store
        {
            match store.set_removed(id, removed) {
                Ok(()) => {
                    // A form left open on it would save over a deleted service.
                    let open = self.prices.open.as_ref();
                    if open.is_some_and(|d| d.service.id == id) {
                        self.prices.open = None;
                    }
                    self.prices.confirm = None;
                    self.error = None;
                    self.reload();
                }
                Err(e) => self.report(&e),
            }
        }
    }

    fn service_form(&mut self, ui: &mut Ui) {
        let Some(draft) = &mut self.prices.open else {
            return;
        };
        let (mut save, mut close) = (false, false);
        ui.separator();
        ui.strong(if draft.service.id == 0 {
            "New service"
        } else {
            "Change service"
        });
        ui.horizontal_wrapped(|ui| {
            for (text, hint, width) in [
                (&mut draft.service.name, "Name", 280.0),
                (&mut draft.service.category, "Category", 180.0),
                (&mut draft.price, "Price", 260.0),
                (&mut draft.fee, "Govt fee ₹", 90.0),
            ] {
                ui.add(
                    TextEdit::singleline(text)
                        .hint_text(hint)
                        .desired_width(width),
                );
            }
        });
        ui.label(
            "Price: 20  |  1=5, 21=4 (rate by quantity)  |  25 +5 (first, each extra)  |  \
             min 15=10, 30=20 (by minutes)",
        );
        ui.horizontal(|ui| {
            ui.checkbox(&mut draft.service.shown, "Show on the bill page");
            save = ui.button("Save").clicked();
            close = ui.button("Close").clicked();
        });
        if close {
            self.prices.open = None;
            self.error = None;
            return;
        }
        if !save {
            return;
        }
        let service = match draft.read() {
            Ok(service) => service,
            Err(message) => {
                self.error = Some(message.to_owned());
                return;
            }
        };
        let Some(store) = &self.store else { return };
        match store.save_service(&service) {
            Ok(()) => {
                self.prices.open = None;
                self.error = None;
                self.reload();
            }
            Err(e) => self.report(&e),
        }
    }
}
