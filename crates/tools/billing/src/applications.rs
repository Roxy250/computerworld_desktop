//! The Applications page: forms filed for customers.

use chrono::{Local, NaiveDate};
use egui::{TextEdit, Ui};

use crate::Billing;
use crate::money::{self, rupees};
use crate::records::{Application, STATUSES};

const SHOWN: usize = 100;

/// The form being filled; dates and fee stay as typed until saved.
#[derive(Default)]
pub struct Form {
    record: Application,
    search: String,
    due: String,
    fee: String,
}

impl Form {
    fn edit(a: &Application) -> Self {
        Self {
            record: a.clone(),
            search: String::new(),
            due: a
                .due
                .map(|d| d.format("%d-%m-%Y").to_string())
                .unwrap_or_default(),
            fee: if a.fee > 0 {
                money::plain(a.fee)
            } else {
                String::new()
            },
        }
    }

    /// After a sale or cancel, so saving an open form does not undo the payment.
    pub(crate) fn refresh_paid(&mut self, all: &[Application]) {
        if let Some(a) = all.iter().find(|a| a.id == self.record.id) {
            self.record.paid = a.paid;
        }
    }

    fn read(&self) -> Result<Application, &'static str> {
        let mut a = self.record.clone();
        a.due = match self.due.trim() {
            "" => None,
            text => Some(parse_date(text).ok_or("Enter the date as 31-01-2027.")?),
        };
        a.fee = match self.fee.trim() {
            "" | "0" => 0,
            text => money::parse(text).ok_or("Enter the fee as an amount.")?,
        };
        if a.status.is_empty() {
            a.status = STATUSES[0].to_owned();
        }
        Ok(a)
    }
}

/// Day, month, four-digit year, with `-`, `/` or `.` between.
fn parse_date(text: &str) -> Option<NaiveDate> {
    let mut parts = text.split(['-', '/', '.']);
    let day = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let year = parts.next().filter(|y| y.len() == 4)?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    NaiveDate::from_ymd_opt(year, month, day)
}

impl Billing {
    pub fn applications_page(&mut self, ui: &mut Ui) {
        self.show_error(ui);
        self.application_form(ui);
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.application_search)
                    .hint_text("Search name, phone, number"),
            );
            ui.checkbox(&mut self.delivered_too, "Show delivered");
        });
        self.application_list(ui);
    }

    fn application_form(&mut self, ui: &mut Ui) {
        let form = &mut self.application_form;
        ui.strong(if form.record.id == 0 {
            "New application"
        } else {
            "Change application"
        });
        if let Some(c) = self
            .customers
            .iter()
            .find(|c| c.id == form.record.customer_id)
        {
            ui.horizontal(|ui| {
                ui.label(format!("{}  {}  {}", c.name, c.phone, c.village));
                if ui.button("Change customer").clicked() {
                    form.record.customer_id = 0;
                }
            });
        } else {
            ui.add(TextEdit::singleline(&mut form.search).hint_text("Find customer"));
            if !form.search.trim().is_empty() {
                let mut found = self
                    .customers
                    .iter()
                    .filter(|c| c.matches(&form.search))
                    .take(5)
                    .peekable();
                if found.peek().is_none() {
                    ui.label("Not found. Add them on the Customers page.");
                }
                for c in found {
                    if ui
                        .button(format!("{}  {}  {}", c.name, c.phone, c.village))
                        .clicked()
                    {
                        form.record.customer_id = c.id;
                    }
                }
            }
        }
        let mut save = false;
        let mut clear = false;
        ui.horizontal_wrapped(|ui| {
            for (text, hint, width) in [
                (&mut form.record.title, "Application for", 180.0),
                (&mut form.record.number, "Application number", 150.0),
                (&mut form.due, "Due dd-mm-yyyy", 140.0),
                (&mut form.fee, "Fee ₹", 70.0),
            ] {
                ui.add(
                    TextEdit::singleline(text)
                        .hint_text(hint)
                        .desired_width(width),
                );
            }
            if form.record.status.is_empty() {
                form.record.status = STATUSES[0].to_owned();
            }
            egui::ComboBox::from_id_salt("application_status")
                .selected_text(form.record.status.clone())
                .show_ui(ui, |ui| {
                    for status in STATUSES {
                        ui.selectable_value(&mut form.record.status, status.to_owned(), status);
                    }
                });
            ui.checkbox(&mut form.record.paid, "Fee paid");
            save = ui.button("Save").clicked();
            clear = ui.button("Clear").clicked();
        });
        if clear {
            self.application_form = Form::default();
        }
        if !save {
            return;
        }
        let record = match self.application_form.read() {
            Ok(record) => record,
            Err(message) => {
                self.error = Some(message.to_owned());
                return;
            }
        };
        let Some(store) = &self.store else { return };
        match store.save_application(&record) {
            Ok(()) => {
                self.application_form = Form::default();
                self.error = None;
                self.reload();
            }
            Err(e) => self.report(&e),
        }
    }

    fn application_list(&mut self, ui: &mut Ui) {
        let today = Local::now().date_naive();
        let search = self.application_search.trim().to_lowercase();
        let mut edit = None;
        let mut charge = None;
        egui::Grid::new("applications")
            .striped(true)
            .show(ui, |ui| {
                let found = self.applications.iter().filter_map(|a| {
                    let customer = self.customers.iter().find(|c| c.id == a.customer_id)?;
                    let wanted = (self.delivered_too || a.open())
                        && (search.is_empty()
                            || customer.matches(&search)
                            || a.number.to_lowercase().contains(&search));
                    wanted.then_some((a, customer))
                });
                for (a, customer) in found.take(SHOWN) {
                    ui.label(&customer.name).on_hover_text(&customer.phone);
                    ui.label(&a.title);
                    ui.label(&a.number);
                    ui.label(&a.status);
                    let due = a
                        .due
                        .map(|d| d.format("%d-%m-%Y").to_string())
                        .unwrap_or_default();
                    if a.overdue(today) {
                        ui.colored_label(ui.visuals().warn_fg_color, format!("{due} late"));
                    } else {
                        ui.label(due);
                    }
                    let state = if a.paid { "paid" } else { "due" };
                    ui.label(if a.fee > 0 {
                        format!("{} {state}", rupees(a.fee))
                    } else {
                        String::new()
                    });
                    if ui.button("Edit").clicked() {
                        edit = Some(Form::edit(a));
                    }
                    if a.fee > 0 && !a.paid && ui.button("Add to sale").clicked() {
                        charge = Some(a.clone());
                    }
                    ui.end_row();
                }
            });
        if let Some(form) = edit {
            self.application_form = form;
        }
        if let Some(a) = charge {
            // Marked paid only when the sale is saved.
            self.sale.add_fee(&a.title, a.fee, a.id);
            self.show_bill = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dates_day_first() {
        assert_eq!(parse_date("3/2/2027"), NaiveDate::from_ymd_opt(2027, 2, 3));
        for bad in ["31-02-2027", "1-1-27", "2027", "1-1-2027-1"] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
    }
}
