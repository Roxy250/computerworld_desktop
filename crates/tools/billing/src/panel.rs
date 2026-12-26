//! The sale panel: tap a service, type a quantity, press Enter for cash.

use cw_ui::{tokens, widgets};
use egui::{Event, Key, Modifiers, Ui};

use crate::Billing;
use crate::money::{self, rupees};
use crate::store::Method;

impl Billing {
    pub fn sale_panel(&mut self, ui: &mut Ui) {
        // Keys count only when no text box or button has the keyboard.
        let mut pay = None;
        if ui.memory(|m| m.focused()).is_none() {
            pay = self.keys(ui);
        }
        ui.strong("New sale");
        self.show_error(ui);
        if self.examples {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Example prices. Change them in Price list.",
            );
        }
        egui::ScrollArea::vertical()
            .id_salt("sale_scroll")
            .show(ui, |ui| {
                self.service_buttons(ui);
                self.other_line(ui);
                ui.separator();
                self.lines(ui);
                ui.separator();
                ui.heading(format!("Total {}", rupees(self.sale.total())));
                let ready = !self.sale.lines.is_empty() && self.store.is_some();
                ui.add_enabled_ui(ready, |ui| {
                    ui.horizontal(|ui| {
                        if widgets::primary_button(ui, "Cash (Enter)").clicked() {
                            pay = Some(Method::Cash);
                        }
                        if widgets::secondary_button(ui, "UPI").clicked() {
                            pay = Some(Method::Upi);
                        }
                    });
                });
                self.last_sale(ui);
            });
        if let Some(method) = pay {
            self.save(method);
        }
    }

    fn keys(&mut self, ui: &mut Ui) -> Option<Method> {
        let (digits, enter) = ui.input_mut(|input| {
            let digits: Vec<u32> = input
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Text(text) => Some(text.chars().filter_map(|c| c.to_digit(10))),
                    _ => None,
                })
                .flatten()
                .collect();
            // A held key must not record a second sale.
            let enter = input.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            });
            input.consume_key(Modifiers::NONE, Key::Enter);
            (digits, enter)
        });
        for digit in digits {
            self.sale.type_digit(digit);
        }
        (enter && !self.sale.lines.is_empty()).then_some(Method::Cash)
    }

    fn service_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for service in self.services.iter().filter(|s| s.shown) {
                let text = format!("{}  {}", service.name, rupees(service.price));
                let button =
                    egui::Button::new(text).min_size(egui::vec2(0.0, tokens::BUTTON_HEIGHT));
                let response = ui.add(button);
                if response.clicked() {
                    self.sale.add(&service.name, service.price);
                    response.surrender_focus();
                }
            }
        });
    }

    /// Any typed amount.
    fn other_line(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.other_name)
                    .hint_text("Other item")
                    .desired_width(110.0),
            );
            let amount = ui.add(
                egui::TextEdit::singleline(&mut self.other_amount)
                    .hint_text("₹")
                    .desired_width(50.0),
            );
            let entered = amount.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("Add").clicked() || entered {
                if let Some(price) = money::parse(&self.other_amount) {
                    let name = self.other_name.trim();
                    self.sale
                        .add(if name.is_empty() { "Other" } else { name }, price);
                    self.other_name.clear();
                    self.other_amount.clear();
                    self.error = None;
                } else {
                    self.error = Some("Enter an amount, such as 20 or 7.50.".to_owned());
                }
            }
        });
    }

    fn lines(&mut self, ui: &mut Ui) {
        let mut change = None;
        let mut remove = None;
        for (index, line) in self.sale.lines.iter().enumerate() {
            ui.label(format!("{}  {}", line.name, rupees(line.total())));
            ui.horizontal(|ui| {
                if ui.small_button(" - ").clicked() {
                    change = Some((index, -1));
                }
                ui.label(format!("{} × {}", line.qty, rupees(line.price)));
                if ui.small_button(" + ").clicked() {
                    change = Some((index, 1));
                }
                if ui.small_button("Remove").clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some((index, by)) = change {
            self.sale.change(index, by);
        }
        if let Some(index) = remove {
            self.sale.remove(index);
        }
    }

    /// Shows the newest sale, so a wrong one can be cancelled at once.
    fn last_sale(&mut self, ui: &mut Ui) {
        let Some(last) = &self.last else { return };
        ui.separator();
        let state = if last.cancelled { ", cancelled" } else { "" };
        ui.label(format!(
            "Last: {} {}{state}",
            rupees(last.total),
            last.method
        ));
        let id = last.id;
        if !last.cancelled
            && ui.button("Cancel last sale").clicked()
            && let Some(store) = &self.store
        {
            match store.cancel(id) {
                Ok(()) => self.reload(),
                Err(e) => self.report(&e),
            }
        }
    }

    /// The sale is cleared only once it is safely saved.
    fn save(&mut self, method: Method) {
        let Some(store) = &mut self.store else { return };
        match store.record(&self.sale.lines, method) {
            Ok(_) => {
                self.sale = crate::sale::Sale::default();
                self.error = None;
                self.reload();
            }
            Err(e) => self.report(&e),
        }
    }
}
