//! The service cards on the Billing page, and the card that opens over them with
//! all its choices and prices.

use cw_ui::tokens::{self, Palette};
use cw_ui::widgets;
use egui::emath::TSTransform;
use egui::{
    Align, Align2, Area, Id, LayerId, Layout, Order, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, pos2, vec2,
};

use crate::groups::{Group, Kind, Paper, SIZES, paper, rate_text};
use crate::money::rupees;
use crate::rule::Rule;
use crate::store::Service;

/// How long the pointer rests on a card before it opens.
const OPEN_AFTER: f64 = 0.35;
const BIG_HEIGHT: f32 = 222.0;
/// How long a card takes to open or close.
const ANIMATE: f32 = 0.15;
const SMALL_HEIGHT: f32 = 66.0;

#[derive(Default)]
pub struct Cards {
    xerox: Choice,
    print: Choice,
    mobile: bool,
    minutes: u32,
    /// The open card, and whether a click is keeping it open.
    open: Option<(String, bool)>,
    hover: Option<(String, f64)>,
    /// Not reopened until the pointer has left it.
    done: Option<String>,
    /// The card being drawn over the page, which outlives `open` while closing.
    drawn: Option<String>,
    /// 0 is shut, 1 is fully open.
    grown: f32,
}

/// The choice on a Xerox or Print card; starts at A4, one side, black and white.
#[derive(Default, Clone, Copy)]
struct Choice {
    colour: bool,
    size: usize,
    duplex: bool,
}

/// A service to put on the bill, with its quantity if the card chose one.
pub type Picked = (Service, Option<u32>);

impl Cards {
    /// Closes an open card. True if one was open.
    pub fn close(&mut self) -> bool {
        self.hover = None;
        match self.open.take() {
            Some((title, _)) => {
                self.done = Some(title);
                true
            }
            None => false,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, groups: &[Group]) -> Option<Picked> {
        let area = ui.max_rect().expand(tokens::SPACE);
        let mut picked = None;
        let mut opened = None;
        self.animate(ui);
        let big = |g: &Group| matches!(g.kind, Kind::Xerox | Kind::Print | Kind::Internet);
        let columns = 3.0;
        let width = ((ui.available_width() - tokens::SPACE * (columns - 1.0)) / columns).floor();
        egui::ScrollArea::vertical()
            .id_salt("cards")
            .show(ui, |ui| {
                for (is_big, height) in [(true, BIG_HEIGHT), (false, SMALL_HEIGHT)] {
                    ui.horizontal_wrapped(|ui| {
                        for group in groups.iter().filter(|g| big(g) == is_big) {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(width, height), Sense::hover());
                            self.card(ui, group, rect, &mut picked);
                            if self.drawn.as_ref() == Some(&group.title) {
                                opened = Some((group, rect));
                            }
                        }
                    });
                }
            });
        if let Some((group, rect)) = opened {
            self.popup(ui, group, rect, area, &mut picked);
        }
        if picked.is_some() {
            self.close();
        }
        picked
    }

    fn animate(&mut self, ui: &Ui) {
        let step = ui.input(|i| i.stable_dt).min(0.05) / ANIMATE;
        let before = self.grown;
        if let Some((title, _)) = &self.open {
            if self.drawn.as_ref() != Some(title) {
                self.drawn = Some(title.clone());
                self.grown = 0.0;
            }
            self.grown = (self.grown + step).min(1.0);
        } else {
            self.grown = (self.grown - step).max(0.0);
            if self.grown == 0.0 {
                self.drawn = None;
            }
        }
        if self.grown != before || (self.open.is_some() && self.grown < 1.0) {
            ui.ctx().request_repaint();
        }
    }

    fn card(&mut self, ui: &mut Ui, group: &Group, rect: Rect, picked: &mut Option<Picked>) {
        let palette = tokens::palette(ui.visuals().dark_mode);
        let id = Id::unique(("card", &group.title));
        // Made before the contents, so buttons on the card take their own clicks.
        let response = ui.interact(rect, id, Sense::click());
        let over = response.contains_pointer();
        let radius = f32::from(tokens::CARD_RADIUS);
        let line = if over { palette.accent } else { palette.line };
        ui.painter().rect(
            rect,
            radius,
            palette.card,
            Stroke::new(1.0, line),
            StrokeKind::Inside,
        );
        let inside = rect.shrink(tokens::SPACE * 1.5);
        let layout = Layout::top_down(Align::LEFT);
        let builder = UiBuilder::new().max_rect(inside).layout(layout);
        let mut child = ui.new_child(builder.id_salt(id));
        let heading = if group.kind == Kind::Internet {
            "Internet, minutes"
        } else {
            &group.title
        };
        title(&mut child, heading);
        match group.kind {
            Kind::Single => {
                if let Some(service) = group.members.first() {
                    muted(&mut child, service.charged().label(), palette);
                    if response.clicked() {
                        *picked = Some((service.clone(), None));
                    }
                }
                return;
            }
            Kind::List => muted(
                &mut child,
                format!("{} services", group.members.len()),
                palette,
            ),
            _ => self.controls(&mut child, group, picked),
        }
        if response.clicked() {
            self.open = Some((group.title.clone(), true));
        }
        if !over {
            if self.done.as_ref() == Some(&group.title) {
                self.done = None;
            }
            if self.hover.as_ref().is_some_and(|h| h.0 == group.title) {
                self.hover = None;
            }
        } else if self.open.is_none() && self.done.as_ref() != Some(&group.title) {
            let now = ui.input(|i| i.time);
            match &self.hover {
                Some((title, since)) if *title == group.title => {
                    if now - since >= OPEN_AFTER {
                        self.open = Some((group.title.clone(), false));
                    }
                }
                _ => self.hover = Some((group.title.clone(), now)),
            }
            let wait = std::time::Duration::from_secs_f64(OPEN_AFTER);
            ui.ctx().request_repaint_after(wait);
        }
    }

    /// The chips, tick, price and Add button of a Xerox, Print or Internet card.
    fn controls(&mut self, ui: &mut Ui, group: &Group, picked: &mut Option<Picked>) {
        if group.kind == Kind::Internet {
            return self.internet(ui, group, picked);
        }
        let choice = if group.kind == Kind::Xerox {
            &mut self.xerox
        } else {
            &mut self.print
        };
        let exists = |colour, size, duplex| {
            let wanted = Paper {
                colour,
                size,
                duplex,
            };
            group.paper(wanted).is_some()
        };
        if group.kind == Kind::Print {
            ui.horizontal(|ui| {
                for (colour, text) in [(false, "B/W"), (true, "Colour")] {
                    if chip(ui, choice.colour == colour, text) {
                        choice.colour = colour;
                    }
                }
            });
        }
        // A choice with no price is greyed out; move off one if it is selected.
        if !exists(choice.colour, choice.size, false) {
            choice.size = 0;
        }
        choice.duplex &= exists(choice.colour, choice.size, true);
        ui.horizontal(|ui| {
            for (size, text) in SIZES.into_iter().enumerate() {
                ui.add_enabled_ui(exists(choice.colour, size, false), |ui| {
                    if chip(ui, choice.size == size, text) {
                        choice.size = size;
                    }
                });
            }
        });
        let two = exists(choice.colour, choice.size, true);
        ui.add_enabled(
            two,
            egui::Checkbox::new(&mut choice.duplex, "Duplex (both sides)"),
        );
        let service = group.paper(Paper {
            colour: choice.colour,
            size: choice.size,
            duplex: choice.duplex,
        });
        let added = add_row(ui, service.map(|s| s.charged().total(1)));
        if let Some(service) = service {
            ui.weak(rate_text(service.charged().total(1), choice.duplex));
        }
        if added && let Some(service) = service {
            *picked = Some((service.clone(), None));
            *choice = Choice::default();
        }
    }

    fn internet(&mut self, ui: &mut Ui, group: &Group, picked: &mut Option<Picked>) {
        let count = group.members.len();
        let index = usize::from(self.mobile).min(count.saturating_sub(1));
        ui.horizontal(|ui| {
            for (i, service) in group.members.iter().enumerate() {
                let text = group.choice(service);
                let text = if text.starts_with("mobile") {
                    "Mobile"
                } else if text == "desktop" {
                    "Desktop"
                } else {
                    text
                };
                if chip(ui, i == index, text) {
                    self.mobile = i > 0;
                }
            }
        });
        let Some(service) = group.members.get(index) else {
            return;
        };
        let steps: Vec<u32> = match &service.rule {
            Rule::Minutes(s) | Rule::Hourly(s, _) => s.iter().map(|s| s.0).collect(),
            _ => Vec::new(),
        };
        if !steps.contains(&self.minutes) {
            self.minutes = steps.first().copied().unwrap_or(1);
        }
        ui.horizontal(|ui| {
            for minutes in &steps {
                if chip(ui, self.minutes == *minutes, &minutes.to_string()) {
                    self.minutes = *minutes;
                }
            }
        });
        if add_row(ui, Some(service.charged().total(self.minutes))) {
            *picked = Some((service.clone(), Some(self.minutes)));
            self.minutes = 0;
        }
    }

    fn popup(
        &mut self,
        ui: &mut Ui,
        group: &Group,
        card: Rect,
        area: Rect,
        picked: &mut Option<Picked>,
    ) {
        let palette = tokens::palette(ui.visuals().dark_mode);
        let ctx = ui.ctx().clone();
        let pinned = self.open.as_ref().is_some_and(|o| o.1);
        let dim = LayerId::new(Order::Foreground, Id::unique("card_dim"));
        // Eases out: quick at first, settling at the end.
        let t = 1.0 - (1.0 - self.grown) * (1.0 - self.grown);
        let closing = self.open.is_none();
        ctx.layer_painter(dim)
            .rect_filled(area, 0.0, palette.dim.gamma_multiply(t));
        if pinned {
            // Stops a click beside the open card from reaching the cards below.
            Area::new(Id::unique("card_catch"))
                .order(Order::Foreground)
                .fixed_pos(area.min)
                .show(&ctx, |ui| {
                    ui.allocate_exact_size(area.size(), Sense::click())
                });
        }
        let pad = tokens::SPACE * 1.5;
        let width = card.width().max(tokens::POPUP_WIDTH) - pad * 2.0;
        let tallest = ctx.content_rect().height() - tokens::BIG_BUTTON_HEIGHT * 3.0;
        // Kept over the cards, so the bill beside them stays readable.
        let left = card.left().min(area.right() - width - pad * 2.0);
        let shown = Area::new(Id::unique(("card_popup", &group.title)))
            .order(Order::Tooltip)
            .fixed_pos(pos2(left, card.top()))
            .pivot(Align2::LEFT_TOP)
            .constrain(true)
            .interactable(!closing)
            .show(&ctx, |ui| {
                ui.set_opacity(t);
                widgets::card()(ui).show(ui, |ui| {
                    ui.set_width(width);
                    title(ui, &group.title);
                    egui::ScrollArea::vertical()
                        .max_height(tallest)
                        .min_scrolled_height(tallest)
                        .show(ui, |ui| match group.kind {
                            Kind::List => list(ui, group, picked),
                            _ => {
                                self.controls(ui, group, picked);
                                ui.separator();
                                self.prices(ui, group, palette);
                            }
                        });
                });
            });
        // Grows out of the card's corner.
        let size = 0.85 + 0.15 * t;
        let corner = pos2(left, card.top()).to_vec2();
        ctx.set_transform_layer(
            shown.response.layer_id,
            TSTransform::new(corner * (1.0 - size), size),
        );
        if closing {
            return;
        }
        let popup = shown.response.rect;
        let (pointer, clicked) =
            ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_clicked()));
        let inside = pointer.is_some_and(|p| popup.contains(p));
        if pinned {
            if clicked && !inside && !pointer.is_some_and(|p| card.contains(p)) {
                self.close();
            }
        } else if clicked && inside {
            self.open = Some((group.title.clone(), true));
        } else if !inside && !pointer.is_some_and(|p| card.union(popup).contains(p)) {
            self.open = None;
            self.hover = None;
        }
    }

    /// All the prices behind the current choice.
    fn prices(&self, ui: &mut Ui, group: &Group, palette: &Palette) {
        let service = match group.kind {
            Kind::Internet => group.members.get(usize::from(self.mobile)),
            kind => {
                let choice = if kind == Kind::Xerox {
                    self.xerox
                } else {
                    self.print
                };
                group.paper(Paper {
                    colour: choice.colour,
                    size: choice.size,
                    duplex: choice.duplex,
                })
            }
        };
        let Some(service) = service else { return };
        muted(ui, &service.name, palette);
        let duplex = paper(&service.name).map(|p| p.duplex);
        for (left, right) in price_lines(&service.charged(), duplex) {
            ui.horizontal(|ui| {
                ui.label(left);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(right));
            });
        }
    }
}

/// The price list of one service, as two columns.
fn price_lines(rule: &Rule, duplex: Option<bool>) -> Vec<(String, String)> {
    let line = |a: String, b: i64| (a, rupees(b));
    match rule {
        Rule::Flat(p) => vec![line("Price".to_owned(), *p)],
        Rule::Extra { first, each } => vec![
            line("First".to_owned(), *first),
            line("Each extra".to_owned(), *each),
        ],
        Rule::Minutes(steps) | Rule::Hourly(steps, _) => steps
            .iter()
            .map(|&(n, p)| line(format!("Up to {n} minutes"), p))
            .collect(),
        Rule::Quantity(steps) => steps
            .iter()
            .enumerate()
            .map(|(i, &(from, p))| {
                let range = match steps.get(i + 1) {
                    Some(next) => format!("{from} to {}", next.0 - 1),
                    None => format!("{from} or more"),
                };
                let each = || format!("{} each", rupees(p));
                (range, duplex.map_or_else(each, |d| rate_text(p, d)))
            })
            .collect(),
    }
}

fn list(ui: &mut Ui, group: &Group, picked: &mut Option<Picked>) {
    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
        for service in &group.members {
            let button = egui::Button::new(group.choice(service))
                .right_text(service.charged().label())
                .truncate()
                .min_size(vec2(0.0, tokens::BUTTON_HEIGHT));
            if ui.add(button).on_hover_text(&service.name).clicked() {
                *picked = Some((service.clone(), None));
            }
        }
    });
}

fn title(ui: &mut Ui, text: &str) {
    let text = RichText::new(text).size(tokens::TEXT_TITLE).strong();
    ui.add(egui::Label::new(text).truncate().selectable(false));
}

fn muted(ui: &mut Ui, text: impl Into<String>, palette: &Palette) {
    let text = RichText::new(text).small().color(palette.muted);
    ui.add(egui::Label::new(text).truncate().selectable(false));
}

fn chip(ui: &mut Ui, selected: bool, text: &str) -> bool {
    let button = egui::Button::new(text)
        .selected(selected)
        .min_size(vec2(tokens::BUTTON_HEIGHT, tokens::BUTTON_HEIGHT));
    ui.add(button).clicked()
}

/// Price on the left, Add on the right. Add is off when there is no price.
fn add_row(ui: &mut Ui, price: Option<i64>) -> bool {
    let mut add = false;
    ui.horizontal(|ui| {
        let text = price.map_or_else(|| "No price".to_owned(), rupees);
        ui.label(RichText::new(text).size(tokens::TEXT_HEADING).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(price.is_some(), |ui| {
                add = widgets::secondary_button(ui, "Add").clicked();
            });
        });
    });
    add
}
