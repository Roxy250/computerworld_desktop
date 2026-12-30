//! The Day summary page (owner only).

use chrono::{Days, Local, NaiveDate};
use egui::Ui;

use crate::Billing;
use crate::money::rupees;

impl Billing {
    pub fn day_summary(&mut self, ui: &mut Ui) {
        if !self.gate(ui) {
            return;
        }
        self.show_error(ui);
        let today = Local::now().date_naive();
        let mut date: NaiveDate = self.date.unwrap_or(today);
        ui.horizontal(|ui| {
            if ui.button("< Previous").clicked() {
                date = date.checked_sub_days(Days::new(1)).unwrap_or(date);
            }
            ui.strong(date.format("%d-%m-%Y").to_string());
            if ui
                .add_enabled(date < today, egui::Button::new("Next >"))
                .clicked()
            {
                date = date.checked_add_days(Days::new(1)).unwrap_or(date);
            }
            if date != today && ui.button("Today").clicked() {
                date = today;
            }
        });
        // `None` follows today, also past midnight.
        let chosen = (date != today).then_some(date);
        if chosen != self.date || self.day_date != date {
            self.date = chosen;
            self.load_day(date);
        }
        let day = &self.day;
        ui.heading(format!("Total {}", rupees(day.cash + day.upi)));
        ui.label(format!(
            "Cash {}    UPI {}",
            rupees(day.cash),
            rupees(day.upi)
        ));
        if day.fees > 0 {
            ui.label(format!(
                "Government fees {}    Your earning {}",
                rupees(day.fees),
                rupees(day.cash + day.upi - day.fees)
            ));
        }
        ui.separator();
        egui::Grid::new("day_services")
            .striped(true)
            .show(ui, |ui| {
                for (name, qty, amount) in &day.services {
                    ui.label(name);
                    ui.label(format!("× {qty}"));
                    ui.label(rupees(*amount));
                    ui.end_row();
                }
            });
        ui.separator();
        let mut cancel = None;
        egui::Grid::new("day_sales").striped(true).show(ui, |ui| {
            for sale in &day.sales {
                ui.label(&sale.time);
                ui.add(egui::Label::new(&sale.items).truncate());
                if sale.upi > 0 && sale.upi < sale.total {
                    let cash = rupees(sale.total - sale.upi);
                    ui.label(format!("Cash {cash} + UPI {}", rupees(sale.upi)));
                } else {
                    ui.label(&sale.method);
                }
                ui.label(rupees(sale.total));
                if sale.cancelled {
                    ui.label("Cancelled");
                } else if ui.button("Cancel").clicked() {
                    cancel = Some(sale.id);
                }
                ui.end_row();
            }
        });
        if let Some(id) = cancel {
            self.cancel_sale(id);
        }
    }
}
