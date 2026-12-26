//! The Customers page.

use egui::{TextEdit, Ui};

use crate::Billing;
use crate::records::Customer;

/// Rows drawn at once; the search finds the rest.
const SHOWN: usize = 100;

impl Billing {
    pub fn customers_page(&mut self, ui: &mut Ui) {
        self.show_error(ui);
        let form = &mut self.customer_form;
        let mut save = false;
        let mut clear = false;
        ui.strong(if form.id == 0 {
            "New customer"
        } else {
            "Change customer"
        });
        ui.horizontal_wrapped(|ui| {
            for (text, hint, width) in [
                (&mut form.name, "Name", 180.0),
                (&mut form.phone, "Phone", 110.0),
                (&mut form.village, "Village or address", 180.0),
                (&mut form.note, "Note (no ID numbers)", 180.0),
            ] {
                ui.add(
                    TextEdit::singleline(text)
                        .hint_text(hint)
                        .desired_width(width),
                );
            }
            save = ui.button("Save").clicked();
            clear = ui.button("Clear").clicked();
        });
        ui.separator();
        ui.add(
            TextEdit::singleline(&mut self.customer_search)
                .hint_text("Search name, phone, village"),
        );
        let mut edit = None;
        egui::Grid::new("customers").striped(true).show(ui, |ui| {
            let found = self
                .customers
                .iter()
                .filter(|c| c.matches(&self.customer_search));
            for customer in found.take(SHOWN) {
                ui.label(&customer.name);
                ui.label(&customer.phone);
                ui.label(&customer.village);
                ui.add(egui::Label::new(&customer.note).truncate());
                if ui.button("Edit").clicked() {
                    edit = Some(customer.clone());
                }
                ui.end_row();
            }
        });
        if let Some(customer) = edit {
            self.customer_form = customer;
        }
        if clear {
            self.customer_form = Customer::default();
        }
        if save && let Some(store) = &self.store {
            match store.save_customer(&self.customer_form) {
                Ok(_) => {
                    self.customer_form = Customer::default();
                    self.error = None;
                    self.reload();
                }
                Err(e) => self.report(&e),
            }
        }
    }
}
