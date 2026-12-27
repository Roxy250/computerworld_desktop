//! The Billing page: services on the left, the bill on the right.

use cw_ui::widgets;
use egui::{DragValue, Event, Key, Modifiers, TextEdit, Ui};

use crate::Billing;
use crate::money::{self, rupees};
use crate::store::Method;

const BILL_WIDTH: f32 = 390.0;
const TILE_HEIGHT: f32 = 46.0;

impl Billing {
    pub fn bill_page(&mut self, ui: &mut Ui) {
        // Keys count only when no text box or button has the keyboard.
        let mut pay = None;
        if ui.memory(|m| m.focused()).is_none() {
            pay = self.keys(ui);
        }
        egui::Panel::right("bill")
            .exact_size(BILL_WIDTH)
            .resizable(false)
            .show(ui, |ui| self.bill(ui, &mut pay));
        egui::CentralPanel::default().show(ui, |ui| self.picker(ui));
        if let Some(method) = pay {
            self.save(method);
        }
    }

    /// Digits set the quantity, letters start a search, Enter is cash.
    fn keys(&mut self, ui: &mut Ui) -> Option<Method> {
        let (digits, letters, enter) = ui.input_mut(|input| {
            let typed: String = input
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Text(text) => Some(text.as_str()),
                    _ => None,
                })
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
            let digits: Vec<u32> = typed.chars().filter_map(|c| c.to_digit(10)).collect();
            (digits, typed.chars().any(char::is_alphabetic), enter)
        });
        if letters {
            // The search box takes this frame's letters.
            ui.memory_mut(|m| m.request_focus(egui::Id::unique("bill_search")));
        } else {
            for digit in digits {
                self.sale.type_digit(digit);
            }
        }
        (enter && !self.sale.lines.is_empty()).then_some(Method::Cash)
    }

    fn picker(&mut self, ui: &mut Ui) {
        let search = ui.add(
            TextEdit::singleline(&mut self.search)
                .id(egui::Id::unique("bill_search"))
                .hint_text("Type to search, Enter adds the first")
                .desired_width(f32::INFINITY),
        );
        let entered = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.category, String::new(), "Most used");
            let mut seen: Vec<&str> = Vec::new();
            for service in self.services.iter().filter(|s| s.shown) {
                if !seen.contains(&service.category.as_str()) {
                    seen.push(&service.category);
                }
            }
            for category in seen {
                let chosen = self.category == category;
                if ui.selectable_label(chosen, category).clicked() {
                    self.category = category.to_owned();
                    self.search.clear();
                }
            }
        });
        ui.separator();

        let words: Vec<String> = self
            .search
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let shown = self.services.iter().filter(|s| s.shown);
        let found: Vec<_> = if !words.is_empty() {
            shown
                .filter(|s| {
                    let text = format!("{} {}", s.name, s.category).to_lowercase();
                    words.iter().all(|w| text.contains(w.as_str()))
                })
                .collect()
        } else if !self.category.is_empty() {
            shown.filter(|s| s.category == self.category).collect()
        } else {
            // Sold most first, then the top of the list until the screen is useful.
            let mut all: Vec<_> = shown.collect();
            all.sort_by_key(|s| {
                let rank = self.most_used.iter().position(|n| n == &s.name);
                rank.unwrap_or(usize::MAX)
            });
            all.truncate(18);
            all
        };

        let mut add = entered.then(|| found.first().copied()).flatten();
        egui::ScrollArea::vertical()
            .id_salt("tiles")
            .show(ui, |ui| {
                // Two even columns.
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0 - 1.0;
                ui.horizontal_wrapped(|ui| {
                    for service in &found {
                        let text = format!("{}\n{}", service.name, service.rule.label());
                        let button = egui::Button::new(text).wrap_mode(egui::TextWrapMode::Extend);
                        let response = ui.add_sized([width, TILE_HEIGHT], button);
                        if response.clicked() {
                            add = Some(service);
                            response.surrender_focus();
                        }
                    }
                });
            });
        if let Some(service) = add {
            self.sale.add(&service.name, &service.rule, service.cost);
            self.search.clear();
        }
    }

    fn bill(&mut self, ui: &mut Ui, pay: &mut Option<Method>) {
        egui::Panel::bottom("bill_total").show(ui, |ui| {
            self.show_error(ui);
            ui.heading(format!("Total {}", rupees(self.sale.total())));
            let ready = !self.sale.lines.is_empty() && self.store.is_some();
            ui.add_enabled_ui(ready, |ui| {
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, "Cash (Enter)").clicked() {
                        *pay = Some(Method::Cash);
                    }
                    if widgets::secondary_button(ui, "UPI").clicked() {
                        *pay = Some(Method::Upi);
                    }
                });
            });
            self.last_sale(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.strong("Bill");
            egui::ScrollArea::vertical()
                .id_salt("bill_lines")
                .show(ui, |ui| {
                    self.lines(ui);
                    ui.add_space(cw_ui::tokens::SPACE);
                    self.other_line(ui);
                });
        });
    }

    fn lines(&mut self, ui: &mut Ui) {
        let (mut change, mut set, mut amount, mut remove) = (None, None, None, None);
        for (index, line) in self.sale.lines.iter().enumerate() {
            ui.add(egui::Label::new(&line.name).wrap());
            ui.horizontal(|ui| {
                if ui.button(" - ").clicked() {
                    change = Some((index, -1));
                }
                let mut qty = line.qty;
                let minutes = if line.rule.step() > 1 { " min" } else { "" };
                let field = DragValue::new(&mut qty).speed(0.0).suffix(minutes);
                if ui.add(field).changed() {
                    set = Some((index, qty));
                }
                if ui.button(" + ").clicked() {
                    change = Some((index, 1));
                }
                let mut rupees = line.total() as f64 / 100.0;
                let field = DragValue::new(&mut rupees)
                    .speed(0.0)
                    .range(0.0..=money::MAX_PAISE as f64 / 100.0)
                    .custom_formatter(|v, _| money::plain((v * 100.0).round() as i64))
                    .prefix("₹");
                let changed = ui.add(field).on_hover_text("Click to change the amount");
                if changed.changed() {
                    amount = Some((index, (rupees * 100.0).round() as i64));
                }
                if ui.button("×").on_hover_text("Remove").clicked() {
                    remove = Some(index);
                }
            });
            ui.separator();
        }
        if let Some((index, by)) = change {
            self.sale.change(index, by);
        }
        if let Some((index, qty)) = set {
            self.sale.set_qty(index, qty);
        }
        if let Some((index, paise)) = amount
            && let Some(line) = self.sale.lines.get_mut(index)
        {
            line.custom = Some(paise);
        }
        if let Some(index) = remove {
            self.sale.remove(index);
        }
    }

    /// Any typed amount.
    fn other_line(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.other_name)
                    .hint_text("Other item")
                    .desired_width(200.0),
            );
            let amount = ui.add(
                TextEdit::singleline(&mut self.other_amount)
                    .hint_text("₹")
                    .desired_width(70.0),
            );
            let entered = amount.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("Add").clicked() || entered {
                if let Some(price) = money::parse(&self.other_amount) {
                    let name = self.other_name.trim();
                    let name = if name.is_empty() { "Other" } else { name };
                    self.sale.add(name, &crate::rule::Rule::Flat(price), 0);
                    self.other_name.clear();
                    self.other_amount.clear();
                    self.error = None;
                } else {
                    self.error = Some("Enter an amount, such as 20 or 7.50.".to_owned());
                }
            }
        });
    }

    /// Shows the newest sale, so a wrong one can be cancelled at once.
    fn last_sale(&mut self, ui: &mut Ui) {
        let Some(last) = &self.last else { return };
        let state = if last.cancelled { ", cancelled" } else { "" };
        let (id, live) = (last.id, !last.cancelled);
        let text = format!("Last: {} {}{state}", rupees(last.total), last.method);
        ui.horizontal(|ui| {
            ui.label(text);
            if live && self.is_owner() && ui.button("Cancel it").clicked() {
                self.cancel_sale(id);
            }
        });
    }

    /// The bill is cleared only once it is safely saved.
    fn save(&mut self, method: Method) {
        let Some(store) = &mut self.store else { return };
        match store.record(&self.sale.lines, method) {
            Ok(_) => {
                self.sale = crate::sale::Sale::default();
                self.error = None;
                self.reload();
                self.application_form.refresh_paid(&self.applications);
            }
            Err(e) => self.report(&e),
        }
    }
}
