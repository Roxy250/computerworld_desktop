//! The Billing page: search, categories and service cards on the left, the bill on
//! the right. Searching or using the arrows shows a plain list instead.

use egui::{Align, Event, Id, Key, Layout, Modifiers, TextEdit, Ui};

use crate::Billing;
use crate::groups::{self, Kind};
use crate::money;
use crate::store::Method;

const MOST_USED_CARDS: usize = 15;

fn search_id() -> Id {
    Id::unique("bill_search")
}

impl Billing {
    pub fn bill_page(&mut self, ui: &mut Ui) {
        // Esc closes an open card before it does anything else.
        if ui.input(|i| i.key_pressed(Key::Escape)) && self.cards.close() {
            ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        }
        let paying = self.upi_ref.is_some();
        if paying {
            // Keys must not record or change the bill behind the QR.
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        Event::Text(_)
                            | Event::Key {
                                key: Key::Enter,
                                ..
                            }
                    )
                });
            });
        } else {
            self.keys(ui);
        }
        self.typing_at_start = ui.memory(|m| m.focused()).is_some();
        let mut pay = None;
        egui::Panel::right("bill")
            .exact_size(cw_ui::tokens::BILL_PANEL_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .show(ui, |ui| self.bill(ui, &mut pay));
        egui::CentralPanel::default().show(ui, |ui| self.picker(ui, &mut pay));
        let short = money::parse(&self.cash_given).is_some_and(|g| g < self.sale.due());
        match pay {
            // Short cash is never recorded as paid: the balance is asked by UPI.
            Some(Method::Cash) if short => self.start_upi(),
            Some(Method::Upi) if self.sale.due() > 0 => self.start_upi(),
            Some(method) => self.save(method),
            None => {}
        }
        self.show_upi(ui.ctx());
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

    /// Categories as a row of chips above the cards.
    fn categories(&mut self, ui: &mut Ui) {
        let mut names: Vec<&str> = Vec::new();
        for service in self.services.iter().filter(|s| s.shown) {
            if !names.contains(&service.category.as_str()) {
                names.push(&service.category);
            }
        }
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            let all = std::iter::once(("", "Most used"));
            for (key, text) in all.chain(names.iter().map(|n| (*n, *n))) {
                let button = egui::Button::new(text).selected(self.category == key);
                if ui.add(button).clicked() {
                    chosen = Some(key.to_owned());
                }
            }
        });
        if let Some(category) = chosen {
            self.category = category;
            self.search.clear();
            self.picked = 0;
            self.picking = false;
            self.cards.close();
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
        if idle && !self.typing_at_start {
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
                .hint_text("Search services")
                .margin(egui::Margin::same(cw_ui::tokens::SPACE as i8))
                .desired_width(f32::INFINITY),
        );
        if search.changed() {
            self.picked = 0;
        }
        let entered = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        self.categories(ui);
        ui.add_space(cw_ui::tokens::SPACE);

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
            all
        };
        self.picked = self.picked.min(found.len().saturating_sub(1));
        let marking = self.picking || !words.is_empty();

        // Enter adds the marked row; with nothing marked it takes the cash.
        let mut add = None;
        if marking && (entered || enter) {
            add = found.get(self.picked).copied();
        } else if enter && !self.sale.lines.is_empty() {
            *pay = Some(Method::Cash);
        }
        if !marking {
            let mut cards = groups::group(&found);
            if self.category.is_empty() {
                // Xerox, Print and Internet lead, then what sells most.
                cards.sort_by_key(|g| match g.kind {
                    Kind::Xerox => 0,
                    Kind::Print => 1,
                    Kind::Internet => 2,
                    _ => 3,
                });
                cards.truncate(MOST_USED_CARDS);
            }
            if let Some((service, qty)) = self.cards.show(ui, &cards) {
                match qty {
                    Some(qty) => {
                        self.sale
                            .add_many(&service.name, &service.charged(), service.cost, qty)
                    }
                    None => self
                        .sale
                        .add(&service.name, &service.charged(), service.cost),
                }
            }
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("service_list")
            .show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    for (index, service) in found.iter().enumerate() {
                        let marked = marking && index == self.picked;
                        let button = egui::Button::new(&service.name)
                            .right_text(service.charged().label())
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
            self.sale
                .add(&service.name, &service.charged(), service.cost);
            self.search.clear();
            self.picking = false;
            self.picked = 0;
        }
    }
}
