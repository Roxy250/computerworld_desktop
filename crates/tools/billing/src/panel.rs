//! The Billing page: search, categories and service cards on the left, the bill on
//! the right. Searching or using the arrows shows a plain list instead.

use egui::{Event, Id, Key, Modifiers, TextEdit, Ui};

use crate::Billing;
use crate::cards::{self, Cards, Tap, View};
use crate::money;
use crate::quick::{self, Typed};
use crate::store::{Method, Service};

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
        self.sale.reprice(&self.services);
        egui::Panel::right("bill")
            .exact_size(cw_ui::tokens::BILL_PANEL_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .show(ui, |ui| self.bill(ui, &mut pay));
        egui::CentralPanel::default().show(ui, |ui| self.picker(ui, &mut pay));
        // Anything just added or changed counts before money is taken.
        self.sale.reprice(&self.services);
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

    /// With no box in use: typing goes to the search box, + and - change the last
    /// line. With quantity-first off, digits change that line too.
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
        let searching = typed.chars().any(char::is_alphabetic)
            || self.quantity_first && typed.chars().any(|c| c.is_ascii_digit());
        if searching {
            // The search box takes this frame's text.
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
            let home = std::iter::once(("", "Home"));
            for (key, text) in home.chain(names.iter().map(|n| (*n, *n))) {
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
            self.cards.close();
        }
    }

    /// Puts a service on the bill; `qty` is pieces, or minutes for timed ones.
    fn add(&mut self, service: &Service, qty: Option<u32>) {
        let rule = service.charged();
        match qty {
            Some(qty) => self.sale.add_many(&service.name, &rule, service.cost, qty),
            None => self.sale.add(&service.name, &rule, service.cost),
        }
    }

    /// The search box and the cards.
    fn picker(&mut self, ui: &mut Ui, pay: &mut Option<Method>) {
        let focus = ui.memory(|m| m.focused());
        let idle = focus.is_none();
        let columns = Cards::columns(ui.available_width());
        let (mut enter, mut moved) = (false, false);
        if idle || focus == Some(search_id()) {
            ui.input_mut(|input| {
                if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    self.picked += columns;
                    moved = true;
                }
                if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    self.picked = self.picked.saturating_sub(columns);
                    moved = true;
                }
                if input.consume_key(Modifiers::NONE, Key::Tab) && !self.search.is_empty() {
                    self.picked += 1;
                    moved = true;
                }
                if input.consume_key(Modifiers::NONE, Key::Escape) {
                    self.search.clear();
                    self.picked = 0;
                }
            });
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
                .hint_text("Name, price, or quantity and shortcut (25x)")
                .margin(egui::Margin::same(cw_ui::tokens::SPACE as i8))
                .desired_width(f32::INFINITY),
        );
        if search.changed() {
            self.picked = 0;
            self.cards.close();
        }
        let entered = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

        // A copy, so the bill can change while the cards are drawn.
        let services = self.services.clone();
        let typed = quick::typed(&self.search, &services);
        let shown = services.iter().filter(|s| s.shown);
        let found: Vec<&Service> = match &typed {
            Typed::Words(words) => shown
                .filter(|s| {
                    let text = format!("{} {}", s.name, s.category).to_lowercase();
                    words.iter().all(|w| text.contains(w.as_str()))
                })
                .collect(),
            Typed::Price(paise) => shown.filter(|s| quick::costs(s, *paise)).collect(),
            Typed::Nothing | Typed::Add(..) => Vec::new(),
        };
        self.picked = self.picked.min(found.len().saturating_sub(1));
        if let Typed::Add(service, qty) = &typed {
            let text = cards::preview(service, *qty, &self.sale, &services);
            ui.strong(format!("Enter adds {text}"));
        }

        // Enter adds what the box says; with an empty box it takes the cash.
        let mut add = None;
        if entered || enter {
            match &typed {
                Typed::Add(service, qty) => add = Some((*service, *qty)),
                Typed::Words(_) => add = found.get(self.picked).map(|s| (*s, None)),
                Typed::Price(paise) => {
                    let marked = found.get(self.picked);
                    add = marked.map(|s| (*s, quick::minutes_for(s, *paise)));
                }
                Typed::Nothing if enter && !self.sale.lines.is_empty() => {
                    *pay = Some(Method::Cash);
                }
                Typed::Nothing => {}
            }
        }

        self.categories(ui);
        ui.add_space(cw_ui::tokens::SPACE);
        let view = match &typed {
            Typed::Words(_) | Typed::Price(_) => View::Found {
                services: found.clone(),
                marked: self.picked,
                scroll: moved,
                price: match typed {
                    Typed::Price(paise) => Some(paise),
                    _ => None,
                },
            },
            _ if self.category.is_empty() => View::Home {
                most_used: &self.most_used,
                recent: &self.recent,
            },
            _ => View::Category(&self.category),
        };
        if let Some(Tap { id, remove }) = self.cards.show(ui, &services, &self.sale, view)
            && let Some(service) = services.iter().find(|s| s.id == id)
        {
            if remove {
                self.sale.take(&service.name);
            } else {
                // "25x" then a tap on another card gives that one the 25.
                let qty = match &typed {
                    Typed::Add(_, qty) => *qty,
                    Typed::Price(paise) => quick::minutes_for(service, *paise),
                    _ => None,
                };
                add = Some((service, qty));
            }
        }
        if let Some((service, qty)) = add {
            self.add(service, qty);
            self.search.clear();
            self.picked = 0;
        }
    }
}
