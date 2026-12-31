//! The right side of the Billing page: the bill, change to return, held bills and
//! the last sale's receipt.

use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::output;
use cw_printui::{Choice, PrintWindow};
use cw_ui::{tokens, widgets};
use egui::{Align, DragValue, Key, Layout, TextEdit, Ui};

use crate::Billing;
use crate::money::{self, rupees};
use crate::quick;
use crate::receipt;
use crate::rule::Rule;
use crate::sale::Sale;
use crate::store::Method;

/// Receipt printing in progress.
#[derive(Default)]
pub struct Printing {
    window: Option<PrintWindow>,
    job: Option<JobHandle<()>>,
    /// Slots the sheet being printed will use up.
    slots: usize,
}

impl Billing {
    pub(crate) fn bill(&mut self, ui: &mut Ui, pay: &mut Option<Method>) {
        widgets::card()(ui).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::Panel::bottom("bill_total")
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.bill_foot(ui, pay));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let title = egui::RichText::new("Bill").size(tokens::TEXT_TITLE);
                    ui.label(title.strong());
                    egui::ScrollArea::vertical()
                        .id_salt("bill_lines")
                        .show(ui, |ui| {
                            self.lines(ui);
                            self.other_line(ui);
                        });
                });
        });
    }

    fn bill_foot(&mut self, ui: &mut Ui, pay: &mut Option<Method>) {
        ui.add_space(tokens::SPACE);
        self.show_error(ui);
        self.total_line(ui);
        self.round_off(ui);
        self.change_line(ui, pay);
        if !self.sale.lines.is_empty() {
            self.returned = None;
        } else if let Some(back) = self.returned {
            let text = egui::RichText::new(format!("Return {}", rupees(back)));
            ui.label(text.size(tokens::TEXT_TOTAL).strong());
        }
        let ready = !self.sale.lines.is_empty() && self.store.is_some();
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal(|ui| {
                let width = ui.available_width() * 0.65;
                if widgets::big_button(ui, "Cash (Enter)", width).clicked() {
                    *pay = Some(Method::Cash);
                }
                let upi = egui::Button::new("UPI")
                    .min_size(egui::vec2(ui.available_width(), tokens::BIG_BUTTON_HEIGHT));
                if ui.add(upi).clicked() {
                    *pay = Some(Method::Upi);
                }
            });
            if ui.link("Hold this bill").clicked() {
                self.held.push(std::mem::take(&mut self.sale));
                self.cash_given.clear();
            }
        });
        self.held_bills(ui);
        self.last_sale(ui);
    }

    /// The total, which can be clicked and typed over.
    fn total_line(&mut self, ui: &mut Ui) {
        let mut value = self.sale.due() as f64 / 100.0;
        ui.horizontal(|ui| {
            let big = egui::FontId::proportional(tokens::TEXT_TOTAL);
            ui.label(egui::RichText::new("Total").font(big.clone()));
            ui.scope(|ui| {
                ui.style_mut().override_font_id = Some(big);
                let field = DragValue::new(&mut value)
                    .speed(0.0)
                    .range(0.0..=money::MAX_PAISE as f64 / 100.0)
                    .custom_formatter(|v, _| money::plain((v * 100.0).round() as i64))
                    .prefix("₹");
                let hint = "Click to change what the customer pays";
                if ui.add(field).on_hover_text(hint).changed() {
                    self.sale.set_due((value * 100.0).round() as i64);
                }
            });
        });
        let difference = self.sale.due() - self.sale.total();
        if difference != 0 {
            let (word, by) = if difference < 0 {
                ("discount", -difference)
            } else {
                ("extra", difference)
            };
            let items = rupees(self.sale.total());
            ui.weak(format!("Items {items}, {word} {}", rupees(by)));
        }
    }

    /// Takes a large total down to the last ₹5.
    fn round_off(&mut self, ui: &mut Ui) {
        let due = self.sale.due();
        let round = due - due % 500;
        if due >= 10_000
            && round != due
            && ui.link(format!("Round off to {}", rupees(round))).clicked()
        {
            self.sale.set_due(round);
        }
    }

    /// Type what the customer gave to see what to return.
    fn change_line(&mut self, ui: &mut Ui, pay: &mut Option<Method>) {
        ui.horizontal(|ui| {
            ui.label("Cash given");
            let field = ui.add(
                TextEdit::singleline(&mut self.cash_given)
                    .hint_text("₹")
                    .desired_width(80.0),
            );
            let total = self.sale.due();
            if let Some(given) = money::parse(&self.cash_given) {
                if given >= total {
                    ui.strong(format!("Return {}", rupees(given - total)));
                } else {
                    let text = format!("Short {}", rupees(total - given));
                    ui.colored_label(ui.visuals().warn_fg_color, text);
                }
            }
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if entered && !self.sale.lines.is_empty() {
                *pay = Some(Method::Cash);
            }
        });
    }

    /// One row per item: name, quantity, amount, remove.
    fn lines(&mut self, ui: &mut Ui) {
        let (mut change, mut set, mut amount, mut remove) = (None, None, None, None);
        let mut swap = None;
        for (index, line) in self.sale.lines.iter().enumerate() {
            ui.add(egui::Label::new(&line.name).truncate());
            let service = self.services.iter().find(|s| s.name == line.name);
            if let Some(unit) = service.map(|s| s.unit.as_str())
                && !unit.is_empty()
                && unit != "minute"
            {
                let pieces = i64::from(line.qty.max(1));
                let each = (line.total() + pieces / 2) / pieces;
                let mut text = format!("{} × {} a {unit}", line.qty, rupees(each));
                if line.pages > line.qty {
                    text = format!("{text} ({} pages together)", line.pages);
                }
                ui.weak(text);
            }
            let choices = quick::variants(&line.name, &self.services);
            if !choices.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for choice in choices {
                        let button = egui::Button::new(choice.text).selected(choice.selected);
                        let can = choice.service.is_some();
                        if ui.add_enabled(can, button).clicked()
                            && let Some(service) = choice.service
                        {
                            swap = Some((index, service.clone()));
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("×").on_hover_text("Remove").clicked() {
                        remove = Some(index);
                    }
                    let mut value = line.total() as f64 / 100.0;
                    let field = DragValue::new(&mut value)
                        .speed(0.0)
                        .range(0.0..=money::MAX_PAISE as f64 / 100.0)
                        .custom_formatter(|v, _| money::plain((v * 100.0).round() as i64))
                        .prefix("₹");
                    let response = ui.add_sized([72.0, tokens::ROW_HEIGHT], field);
                    if response.on_hover_text("Click to change").changed() {
                        amount = Some((index, (value * 100.0).round() as i64));
                    }
                    if ui.button("+").clicked() {
                        change = Some((index, 1));
                    }
                    let mut qty = line.qty;
                    let minutes = if line.rule.step() > 1 { "m" } else { "" };
                    let field = DragValue::new(&mut qty).speed(0.0).suffix(minutes);
                    if ui.add(field).changed() {
                        set = Some((index, qty));
                    }
                    if ui.button("-").clicked() {
                        change = Some((index, -1));
                    }
                });
            });
            ui.separator();
        }
        if let Some((index, by)) = change {
            self.sale.change(index, by);
        }
        if let Some((index, service)) = swap {
            self.sale
                .swap(index, &service.name, &service.charged(), service.cost);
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
        if !self.other_open {
            self.other_open = ui.link("+ Other item").clicked();
            return;
        }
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
                    self.sale.add(name, &Rule::Flat(price), 0);
                    self.other_name.clear();
                    self.other_amount.clear();
                    self.error = None;
                } else {
                    self.error = Some("Enter an amount, such as 20 or 7.50.".to_owned());
                }
            }
        });
    }

    /// Bills parked while another customer is served. Lost if the app is closed.
    fn held_bills(&mut self, ui: &mut Ui) {
        let mut resume = None;
        if !self.held.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Held (lost on closing):");
                for (index, held) in self.held.iter().enumerate() {
                    let first = held.lines.first().map_or("", |l| l.name.as_str());
                    let text = format!("{} {}", index + 1, rupees(held.due()));
                    if ui.button(text).on_hover_text(first).clicked() {
                        resume = Some(index);
                    }
                }
            });
        }
        if let Some(index) = resume {
            let held = self.held.remove(index);
            let current = std::mem::replace(&mut self.sale, held);
            if !current.lines.is_empty() {
                self.held.push(current);
            }
            self.cash_given.clear();
        }
    }

    /// The newest sale: receipt, WhatsApp, and cancel for a wrong one.
    fn last_sale(&mut self, ui: &mut Ui) {
        let Some(last) = &self.last else { return };
        let state = if last.cancelled { ", cancelled" } else { "" };
        let (id, live) = (last.id, !last.cancelled);
        let text = format!("Last: {} {}{state}", rupees(last.total), last.method);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(text);
            if live && self.is_owner() && ui.button("Cancel it").clicked() {
                self.cancel_sale(id);
            }
        });
        if !live {
            return;
        }
        ui.horizontal(|ui| {
            if ui.button("Print receipt").clicked() {
                self.open_receipt(id);
            }
            let mut position = self.receipt_used % self.per_sheet() + 1;
            let field = DragValue::new(&mut position)
                .speed(0.0)
                .range(1..=self.per_sheet())
                .prefix("slot ")
                .suffix(format!("/{}", self.per_sheet()));
            let hint = "Where the next receipt prints on the A4 sheet";
            if ui.add(field).on_hover_text(hint).changed() {
                self.set_receipt_used(position - 1);
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.whatsapp_phone)
                    .hint_text("Phone (optional)")
                    .desired_width(150.0),
            );
            if ui.button("WhatsApp").clicked() {
                self.send_whatsapp(id);
            }
        });
    }

    fn set_receipt_used(&mut self, used: usize) {
        let Some(store) = &self.store else { return };
        match store.set("receipt_used", &(used % self.per_sheet()).to_string()) {
            Ok(()) => self.receipt_used = used % self.per_sheet(),
            Err(e) => self.report(&e),
        }
    }

    fn open_receipt(&mut self, id: i64) {
        if self.printing.job.is_some() {
            self.error = Some("Wait for the last receipt to finish printing.".to_owned());
            return;
        }
        let Some(store) = &self.store else { return };
        let built = store.receipt(id).and_then(|sale| {
            receipt::pdf(
                &self.shop,
                &sale,
                self.per_page,
                self.receipt_used,
                self.strips,
            )
        });
        match built {
            Ok((data, slots)) => {
                self.printing.slots = slots;
                self.printing.window = Some(PrintWindow::new(data.into(), None));
            }
            Err(e) => self.report(&e),
        }
    }

    fn send_whatsapp(&mut self, id: i64) {
        let Some(store) = &self.store else { return };
        let sent = store.receipt(id).and_then(|sale| {
            let message = receipt::message(&self.shop, &sale);
            let link = receipt::whatsapp_link(&self.whatsapp_phone, &message).ok_or_else(|| {
                cw_core::AppError::InvalidInput("Enter a 10-digit phone number.".to_owned())
            })?;
            receipt::open_link(&link)
        });
        match sent {
            Ok(()) => {
                self.whatsapp_phone.clear();
                self.error = None;
            }
            Err(e) => self.report(&e),
        }
    }

    /// The print window and the printing itself.
    pub(crate) fn show_printing(&mut self, ctx: &egui::Context) {
        if let Some(window) = &mut self.printing.window {
            let choice = window.show(ctx);
            if !matches!(choice, Choice::Open)
                && let Some(window) = self.printing.window.take()
                && let Choice::Print(chosen) = choice
            {
                let data = window.data.clone();
                self.printing.job = Some(spawn(
                    move |job| output::print(&data, &chosen, "Computer World receipt", job),
                    {
                        let ctx = ctx.clone();
                        move || ctx.request_repaint()
                    },
                ));
            }
        }
        while let Some(update) = self.printing.job.as_ref().and_then(JobHandle::try_next) {
            if let JobUpdate::Finished(result) = update {
                self.printing.job = None;
                // The position moves only if the receipt really went to the printer.
                match result {
                    Ok(()) => self.set_receipt_used(self.receipt_used + self.printing.slots),
                    Err(e) => self.report(&e),
                }
            }
        }
    }

    /// The bill is cleared only once it is safely saved.
    pub(crate) fn save(&mut self, method: Method) {
        let Some(store) = &mut self.store else { return };
        match store.record(&self.sale.recorded(), method) {
            Ok(_) => {
                let total = self.sale.due();
                let upi = match method {
                    Method::Cash => 0,
                    Method::Upi => total,
                    Method::Split(upi) => upi,
                };
                let given = money::parse(&self.cash_given).filter(|_| upi < total);
                self.returned = given.map(|g| g - (total - upi)).filter(|back| *back > 0);
                self.sale = Sale::default();
                self.cash_given.clear();
                self.error = None;
                self.reload();
                self.application_form.refresh_paid(&self.applications);
            }
            Err(e) => self.report(&e),
        }
    }
}
