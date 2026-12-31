//! The service cards on the Billing page. Every card is the same size and nothing
//! opens over the page: a card with more than three choices shows them as cards in
//! its own place.

use cw_ui::tokens::{self, Palette};
use egui::{Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::money::rupees;
use crate::quick::{self, Card};
use crate::sale::Sale;
use crate::store::Service;

const HEIGHT: f32 = 100.0;
/// Cards are never narrower than this, which gives four at 1366 wide.
const NARROWEST: f32 = 180.0;
/// Price buttons on one card.
const BUTTONS: usize = 3;
/// "Most used" and "Recent" each get one row, up to this many.
const FIRST: usize = 5;

/// A click to add (left) or take away (right) one service.
pub struct Tap {
    pub id: i64,
    pub remove: bool,
}

#[derive(Default)]
pub struct Cards {
    /// Category and card whose choices fill the page.
    open: Option<(String, String)>,
}

/// What to fill the page with.
pub enum View<'a> {
    Home {
        most_used: &'a [String],
        recent: &'a [String],
    },
    Category(&'a str),
    /// Search results, with the row that Enter adds.
    Found {
        services: Vec<&'a Service>,
        marked: usize,
        scroll: bool,
        /// The amount searched for, if it was a number.
        price: Option<i64>,
    },
}

impl Cards {
    /// Leaves the choices of a card. True if they were showing.
    pub fn close(&mut self) -> bool {
        self.open.take().is_some()
    }

    pub fn columns(width: f32) -> usize {
        (((width + tokens::SPACE) / (NARROWEST + tokens::SPACE)) as usize).max(1)
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        services: &[Service],
        sale: &Sale,
        view: View,
    ) -> Option<Tap> {
        let mut tap = None;
        egui::ScrollArea::vertical()
            .id_salt("cards")
            .auto_shrink(false)
            .show(ui, |ui| {
                let columns = Self::columns(ui.available_width());
                let gaps = tokens::SPACE * (columns - 1) as f32;
                // Room is left for the scroll bar.
                let width = ((ui.available_width() - gaps - 12.0) / columns as f32).floor();
                let page = Page {
                    size: vec2(width, HEIGHT),
                    services,
                    sale,
                };
                let cards = quick::cards(services);
                if let View::Found {
                    services: found,
                    marked,
                    scroll,
                    price,
                } = view
                {
                    ui.horizontal_wrapped(|ui| {
                        for (index, service) in found.into_iter().enumerate() {
                            let marked = index == marked;
                            let response = page.item(ui, service, marked, price, &mut tap);
                            if marked && scroll {
                                response.scroll_to_me(None);
                            }
                        }
                    });
                    return;
                }
                if let Some((category, title)) = &self.open {
                    let open = cards
                        .iter()
                        .find(|c| c.category == category && c.title == title);
                    if let Some(card) = open {
                        let back = ui.horizontal(|ui| {
                            let back = ui.button("‹ Back").clicked();
                            ui.strong(card.title);
                            back
                        });
                        ui.horizontal_wrapped(|ui| {
                            for service in &card.members {
                                page.item(ui, service, false, None, &mut tap);
                            }
                        });
                        if back.inner || tap.as_ref().is_some_and(|t| !t.remove) {
                            self.open = None;
                        }
                        return;
                    }
                }
                let mut open = None;
                match view {
                    View::Home { most_used, recent } => {
                        let named =
                            |name: &String| services.iter().find(|s| s.shown && &s.name == name);
                        let most: Vec<_> = most_used
                            .iter()
                            .filter_map(named)
                            .take(FIRST.min(columns))
                            .collect();
                        let recent: Vec<_> = recent
                            .iter()
                            .filter_map(named)
                            .filter(|s| !most.iter().any(|m| m.id == s.id))
                            .take(FIRST.min(columns))
                            .collect();
                        for (heading, items) in [("Most used", most), ("Recent", recent)] {
                            if items.is_empty() {
                                continue;
                            }
                            ui.strong(heading);
                            ui.horizontal_wrapped(|ui| {
                                for service in items {
                                    page.item(ui, service, false, None, &mut tap);
                                }
                            });
                        }
                        ui.strong("All services");
                        page.grid(ui, cards.iter(), &mut tap, &mut open);
                    }
                    View::Category(name) => {
                        let cards = cards.iter().filter(|c| c.category == name);
                        page.grid(ui, cards, &mut tap, &mut open);
                    }
                    View::Found { .. } => {}
                }
                if open.is_some() {
                    self.open = open;
                }
            });
        tap
    }
}

struct Page<'a> {
    size: egui::Vec2,
    services: &'a [Service],
    sale: &'a Sale,
}

impl Page<'_> {
    fn grid<'c>(
        &self,
        ui: &mut Ui,
        cards: impl Iterator<Item = &'c Card<'c>>,
        tap: &mut Option<Tap>,
        open: &mut Option<(String, String)>,
    ) {
        ui.horizontal_wrapped(|ui| {
            for card in cards {
                match card.members.as_slice() {
                    [only] => {
                        self.item(ui, only, false, None, tap);
                    }
                    _ => self.group(ui, card, tap, open),
                }
            }
        });
    }

    /// One service on a card of its own.
    fn item(
        &self,
        ui: &mut Ui,
        service: &Service,
        marked: bool,
        searched: Option<i64>,
        tap: &mut Option<Tap>,
    ) -> egui::Response {
        let (card, option) = service.parts();
        let title = format!("{card} {option}");
        let response = self.frame(ui, &service.category, &title, marked);
        let palette = tokens::palette(ui.visuals().dark_mode);
        let rect = response.rect;
        let mut price = short_price(service);
        if !service.unit.is_empty() && service.unit != "minute" {
            price = format!("{price} a {}", service.unit);
        }
        if let Some(paise) = searched
            && let Some(minutes) = quick::minutes_for(service, paise)
        {
            price = format!("{} for {minutes} min", rupees(paise));
        }
        text(ui, rect.shrink(10.0), 36.0, &price, palette.muted);
        self.badge(ui, rect, &[service], false);
        click(&response, service.id, tap);
        response
    }

    /// A card with choices: up to three price buttons, and "›" if there are more.
    fn group(
        &self,
        ui: &mut Ui,
        card: &Card,
        tap: &mut Option<Tap>,
        open: &mut Option<(String, String)>,
    ) {
        let response = self.frame(ui, card.category, card.title, false);
        let palette = tokens::palette(ui.visuals().dark_mode);
        let rect = response.rect;
        let more = card.members.len() > BUTTONS;
        let shown = &card.members[..card.members.len().min(BUTTONS)];
        let inside = rect.shrink2(vec2(8.0, 6.0));
        let gap = 4.0;
        let width = (inside.width() - gap * (BUTTONS - 1) as f32) / BUTTONS as f32;
        let mut on_button = false;
        for (index, service) in shown.iter().enumerate() {
            let left = inside.left() + (width + gap) * index as f32;
            let button = Rect::from_min_max(
                pos2(left, inside.top() + 28.0),
                pos2(left + width, inside.bottom()),
            );
            let inner = ui.interact(button, response.id.with(service.id), Sense::click());
            let fill = if inner.hovered() {
                palette.tint
            } else {
                palette.side
            };
            ui.painter()
                .rect_filled(button, f32::from(tokens::RADIUS), fill);
            let painter = ui.painter_at(button);
            let small = FontId::proportional(tokens::TEXT_SMALL);
            let option = service.parts().1.to_owned();
            let name = painter.layout(option, small.clone(), palette.muted, width - 4.0);
            let price = short_price(service);
            let price = painter.layout_no_wrap(price, small, palette.text);
            let centre = |w: f32| button.center().x - w / 2.0;
            let height = name.size().y.min(button.height() - price.size().y);
            let top = button.center().y - (height + price.size().y) / 2.0;
            let name_box =
                Rect::from_min_size(pos2(button.left(), top), vec2(button.width(), height));
            ui.painter_at(name_box)
                .galley(pos2(centre(name.size().x), top), name, palette.muted);
            let at = pos2(centre(price.size().x), top + height);
            painter.galley(at, price, palette.text);
            on_button |= inner.hovered();
            click(&inner, service.id, tap);
            inner.on_hover_text(&service.name);
        }
        if more {
            let at = pos2(rect.right() - 12.0, rect.top() + 16.0);
            ui.painter().text(
                at,
                egui::Align2::CENTER_CENTER,
                "›",
                FontId::proportional(tokens::TEXT_HEADING),
                palette.accent,
            );
        }
        self.badge(ui, rect, &card.members, more);
        if on_button {
            return;
        }
        if more {
            if response.clicked() {
                *open = Some((card.category.to_owned(), card.title.to_owned()));
            }
            if response.secondary_clicked() {
                // Takes away whichever of its choices was added last.
                let last = self
                    .sale
                    .lines
                    .iter()
                    .rev()
                    .find_map(|l| card.members.iter().find(|s| s.name == l.name));
                *tap = last.map(|s| Tap {
                    id: s.id,
                    remove: true,
                });
            }
        } else if let Some(first) = card.members.first() {
            click(&response, first.id, tap);
        }
    }

    /// The card itself: the category's colour strip and the title.
    fn frame(&self, ui: &mut Ui, category: &str, title: &str, marked: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(self.size, Sense::click());
        let palette = tokens::palette(ui.visuals().dark_mode);
        let line = if marked || response.contains_pointer() {
            palette.accent
        } else {
            palette.line
        };
        let radius = f32::from(tokens::CARD_RADIUS);
        let width = if marked { 2.0 } else { 1.0 };
        ui.painter().rect(
            rect,
            radius,
            palette.card,
            Stroke::new(width, line),
            StrokeKind::Inside,
        );
        let strip = Rect::from_min_size(
            pos2(rect.left() + 1.0, rect.top() + 10.0),
            vec2(4.0, rect.height() - 20.0),
        );
        ui.painter()
            .rect_filled(strip, 2.0, self.colour(category, palette));
        let area = Rect::from_min_max(
            pos2(rect.left() + 12.0, rect.top() + 6.0),
            pos2(rect.right() - 44.0, rect.bottom()),
        );
        let layout = egui::Layout::top_down(egui::Align::LEFT);
        let builder = egui::UiBuilder::new().max_rect(area).layout(layout);
        let mut child = ui.new_child(builder);
        let title = RichText::new(title).size(tokens::TEXT_TITLE).strong();
        child.add(egui::Label::new(title).truncate().selectable(false));
        response
    }

    fn colour(&self, category: &str, palette: &Palette) -> Color32 {
        let mut seen: Vec<&str> = Vec::new();
        for service in self.services {
            if !seen.contains(&service.category.as_str()) {
                seen.push(&service.category);
            }
        }
        let index = seen.iter().position(|c| *c == category).unwrap_or(0);
        let colours = [
            palette.accent,
            palette.section_print,
            palette.ok,
            palette.warn,
        ];
        colours[index % colours.len()]
    }

    /// How many of these are on the bill.
    fn badge(&self, ui: &Ui, rect: Rect, members: &[&Service], beside_arrow: bool) {
        let count: u32 = self
            .sale
            .lines
            .iter()
            .filter(|l| members.iter().any(|s| s.name == l.name))
            .map(|l| l.qty)
            .sum();
        if count == 0 {
            return;
        }
        let palette = tokens::palette(ui.visuals().dark_mode);
        let font = FontId::proportional(tokens::TEXT_SMALL);
        let galley = ui
            .painter()
            .layout_no_wrap(count.to_string(), font, palette.on_accent);
        let size = vec2((galley.size().x + 10.0).max(20.0), 20.0);
        let right = rect.right() - if beside_arrow { 24.0 } else { 8.0 };
        let pill = Rect::from_min_size(pos2(right - size.x, rect.top() + 6.0), size);
        ui.painter().rect_filled(pill, 10.0, palette.accent);
        let at = pill.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, palette.on_accent);
    }
}

/// The price of one, or of the first time step, without the slabs.
fn short_price(service: &Service) -> String {
    let rule = service.charged();
    rupees(rule.total(rule.step()))
}

/// A line of small text inside a card.
fn text(ui: &Ui, inside: Rect, down: f32, what: &str, colour: Color32) {
    let font = FontId::proportional(tokens::TEXT_BODY);
    let at = pos2(inside.left() + 2.0, inside.top() + down);
    ui.painter_at(inside)
        .text(at, egui::Align2::LEFT_TOP, what, font, colour);
}

fn click(response: &egui::Response, id: i64, tap: &mut Option<Tap>) {
    if response.clicked() {
        *tap = Some(Tap { id, remove: false });
    } else if response.secondary_clicked() {
        *tap = Some(Tap { id, remove: true });
    }
}

/// "25 × = ₹87.50" under the search box.
pub fn preview(service: &Service, qty: Option<u32>, sale: &Sale, services: &[Service]) -> String {
    let rule = service.charged();
    let qty = qty.unwrap_or_else(|| rule.step());
    let (card, option) = service.parts();
    let unit = if service.unit == "minute" { " min" } else { "" };
    // At the rate the whole job will have once this is added.
    let pages = quick::pool(service).map_or(qty, |colour| sale.pages(colour, services) + qty);
    let total = rupees(rule.total_at(qty, pages));
    format!("{card} {option} × {qty}{unit} = {total}")
}
