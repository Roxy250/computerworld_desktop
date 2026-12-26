//! The Price list page.

use std::collections::HashMap;

use cw_ui::widgets;
use egui::{TextEdit, Ui};

use crate::Billing;
use crate::money;

const NAME_SIZE: [f32; 2] = [220.0, cw_ui::tokens::ROW_HEIGHT];

/// What is being typed, per service; 0 is the new one.
#[derive(Default)]
pub struct Drafts(HashMap<i64, (String, String)>);

impl Billing {
    pub fn price_list(&mut self, ui: &mut Ui) {
        if !self.gate(ui) {
            return;
        }
        self.show_error(ui);
        // (service, name, price text, shown)
        let mut save = None;
        egui::Grid::new("price_list").striped(true).show(ui, |ui| {
            ui.strong("Service");
            ui.strong("Price ₹");
            ui.strong("On sale panel");
            ui.end_row();
            for service in &self.services {
                let stored = (service.name.clone(), money::plain(service.price));
                let mut draft = self
                    .prices
                    .0
                    .get(&service.id)
                    .cloned()
                    .unwrap_or_else(|| stored.clone());
                ui.add_sized(NAME_SIZE, TextEdit::singleline(&mut draft.0));
                ui.add(TextEdit::singleline(&mut draft.1).desired_width(70.0));
                let mut shown = service.shown;
                if ui.checkbox(&mut shown, "").changed() {
                    save = Some((Some(service.id), stored.0.clone(), stored.1.clone(), shown));
                }
                if draft != stored {
                    if ui.button("Save").clicked() {
                        save = Some((Some(service.id), draft.0.clone(), draft.1.clone(), shown));
                    }
                    self.prices.0.insert(service.id, draft);
                } else {
                    self.prices.0.remove(&service.id);
                }
                ui.end_row();
            }
            let new = self.prices.0.entry(0).or_default();
            ui.add_sized(
                NAME_SIZE,
                TextEdit::singleline(&mut new.0).hint_text("New service"),
            );
            ui.add(TextEdit::singleline(&mut new.1).desired_width(70.0));
            ui.label("");
            if widgets::secondary_button(ui, "Add").clicked() {
                save = Some((None, new.0.clone(), new.1.clone(), true));
            }
            ui.end_row();
        });
        let Some((id, name, price, shown)) = save else {
            return;
        };
        let Some(price) = money::parse(&price) else {
            self.error = Some("Enter a price, such as 5 or 7.50.".to_owned());
            return;
        };
        let Some(store) = &self.store else { return };
        match store.save_service(id, &name, price, shown) {
            Ok(()) => {
                // Ticking the box keeps what is still being typed.
                let typed = id.and_then(|id| self.prices.0.get(&id));
                if typed.is_none_or(|t| money::parse(&t.1) == Some(price) && t.0 == name) {
                    self.prices.0.remove(&id.unwrap_or(0));
                }
                self.error = None;
                self.reload();
            }
            Err(e) => self.report(&e),
        }
    }
}
