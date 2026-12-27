//! The Billing page: categories, a list of services, and the bill.

use egui::{Align, Event, Id, Key, Layout, Modifiers, TextEdit, Ui};

use crate::Billing;
use crate::store::Method;

const BILL_WIDTH: f32 = 420.0;
const CATEGORY_WIDTH: f32 = 140.0;
const MOST_USED: usize = 18;

fn search_id() -> Id {
    Id::unique("bill_search")
}

impl Billing {
    pub fn bill_page(&mut self, ui: &mut Ui) {
        self.keys(ui);
        let mut pay = None;
        egui::Panel::right("bill")
            .exact_size(BILL_WIDTH)
            .resizable(false)
            .show(ui, |ui| self.bill(ui, &mut pay));
        egui::Panel::left("categories")
            .exact_size(CATEGORY_WIDTH)
            .resizable(false)
            .show(ui, |ui| self.categories(ui));
        egui::CentralPanel::default().show(ui, |ui| self.picker(ui, &mut pay));
        if let Some(method) = pay {
            self.save(method);
        }
        self.show_printing(ui.ctx());
    }

    /// With no box in use: digits set the quantity, + and - change it, letters search.
    fn keys(&mut self, ui: &mut Ui) {
        if ui.memory(|m| m.focused()).is_some() {
            return;
        }
        let typed: String = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect()
        });
        if typed.chars().any(char::is_alphabetic) {
            // The search box takes this frame's letters.
            ui.memory_mut(|m| m.request_focus(search_id()));
            return;
        }
        for c in typed.chars() {
            match c {
                '+' => self.sale.bump(1),
                '-' => self.sale.bump(-1),
                _ => {
                    if let Some(digit) = c.to_digit(10) {
                        self.sale.type_digit(digit);
                    }
                }
            }
        }
    }

    fn categories(&mut self, ui: &mut Ui) {
        let mut names: Vec<&str> = Vec::new();
        for service in self.services.iter().filter(|s| s.shown) {
            if !names.contains(&service.category.as_str()) {
                names.push(&service.category);
            }
        }
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("category_scroll")
            .show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    let all = std::iter::once(("", "Most used"));
                    for (key, text) in all.chain(names.iter().map(|n| (*n, *n))) {
                        if ui.selectable_label(self.category == key, text).clicked() {
                            chosen = Some(key.to_owned());
                        }
                    }
                });
            });
        if let Some(category) = chosen {
            self.category = category;
            self.search.clear();
            self.picked = 0;
            self.picking = false;
        }
    }

    /// The search box and the matching services, one per row.
    fn picker(&mut self, ui: &mut Ui, pay: &mut Option<Method>) {
        let focus = ui.memory(|m| m.focused());
        let idle = focus.is_none();
        let (mut enter, mut moved) = (false, false);
        if idle || focus == Some(search_id()) {
            ui.input_mut(|input| {
                if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    self.picked += 1;
                    moved = true;
                }
                if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    self.picked = self.picked.saturating_sub(1);
                    moved = true;
                }
                if input.consume_key(Modifiers::NONE, Key::Escape) {
                    self.search.clear();
                    self.picking = false;
                    self.picked = 0;
                }
            });
            self.picking |= moved;
        }
        if idle {
            ui.input_mut(|input| {
                // A held key must not record a second sale.
                enter = input.events.iter().any(|e| {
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
            });
        }
        let search = ui.add(
            TextEdit::singleline(&mut self.search)
                .id(search_id())
                .hint_text("Type to search. Arrows choose, Enter adds")
                .desired_width(f32::INFINITY),
        );
        if search.changed() {
            self.picked = 0;
        }
        let entered = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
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
            all.truncate(MOST_USED);
            all
        };
        self.picked = self.picked.min(found.len().saturating_sub(1));
        let marking = self.picking || !words.is_empty();

        // Enter adds the marked row; with nothing marked it takes the cash.
        let mut add = None;
        if entered || (enter && marking) {
            add = found.get(self.picked).copied();
        } else if enter && !self.sale.lines.is_empty() {
            *pay = Some(Method::Cash);
        }
        egui::ScrollArea::vertical()
            .id_salt("service_list")
            .show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    for (index, service) in found.iter().enumerate() {
                        let marked = marking && index == self.picked;
                        let button = egui::Button::new(&service.name)
                            .right_text(service.rule.label())
                            .selected(marked)
                            .truncate()
                            .min_size(egui::vec2(0.0, cw_ui::tokens::BUTTON_HEIGHT));
                        let response = ui.add(button);
                        if marked && moved {
                            response.scroll_to_me(None);
                        }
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
            self.picking = false;
            self.picked = 0;
        }
    }
}
