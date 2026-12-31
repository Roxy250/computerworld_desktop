//! UPI payment: a QR for the exact amount, confirmed by hand once the money arrives.

use chrono::Local;
use cw_ui::{tokens, widgets};
use egui::{Color32, Id, Modal, RichText, Sense, Ui, pos2, vec2};
use qrcode::{Color, QrCode};

use crate::Billing;
use crate::money::{self, rupees};
use crate::split;
use crate::store::Method;

const QR_SIZE: f32 = 300.0;

/// The payment link UPI apps read.
fn link(id: &str, paise: i64, reference: &str) -> String {
    let amount = format!("{}.{:02}", paise / 100, paise % 100);
    format!("upi://pay?pa={id}&pn=Paytm&am={amount}&cu=INR&tr={reference}&tn=Payment")
}

fn valid(id: &str) -> bool {
    id.contains('@')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@.-_".contains(c))
}

/// Black on white with a quiet border, whatever the theme, so phones can read it.
fn paint_qr(ui: &mut Ui, code: &QrCode) {
    let (rect, _) = ui.allocate_exact_size(vec2(QR_SIZE, QR_SIZE), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
    let width = code.width();
    let cell = QR_SIZE / (width + 8) as f32;
    // Neighbouring squares share edges on whole screen pixels, in one mesh, so no
    // light lines can show between them at any size.
    let pixels = ui.ctx().pixels_per_point();
    let edge = |start: f32, step: usize| ((start + cell * step as f32) * pixels).round() / pixels;
    let mut mesh = egui::Mesh::default();
    for (index, colour) in code.to_colors().into_iter().enumerate() {
        if colour == Color::Dark {
            let (column, row) = (index % width + 4, index / width + 4);
            let square = egui::Rect::from_min_max(
                pos2(edge(rect.left(), column), edge(rect.top(), row)),
                pos2(edge(rect.left(), column + 1), edge(rect.top(), row + 1)),
            );
            mesh.add_colored_rect(square, Color32::BLACK);
        }
    }
    ui.painter().add(mesh);
}

impl Billing {
    pub(crate) fn start_upi(&mut self) {
        self.cards.close();
        self.upi_pick = 0;
        // Unique for each payment request.
        self.upi_ref = Some(format!("CW{}", Local::now().format("%Y%m%d%H%M%S")));
    }

    pub(crate) fn show_upi(&mut self, ctx: &egui::Context) {
        let Some(reference) = &self.upi_ref else {
            return;
        };
        let total = self.sale.due();
        let choices = split::choices(total, money::parse(&self.cash_given));
        let mut pick = self.upi_pick.min(choices.len() - 1);
        let due = choices[pick].upi;
        let code = valid(&self.upi_id)
            .then(|| QrCode::new(link(&self.upi_id, due, reference)).ok())
            .flatten();
        let (mut received, mut back) = (false, false);
        let shown = Modal::new(Id::unique("upi_qr")).show(ctx, |ui| {
            ui.set_width(QR_SIZE);
            ui.vertical_centered(|ui| {
                let amount = RichText::new(rupees(due)).size(tokens::TEXT_TOTAL);
                ui.label(amount.strong());
                if due < total {
                    let cash = rupees(total - due);
                    let mut text = format!("by UPI, {cash} in cash");
                    if choices[pick].back > 0 {
                        text += &format!(", return {}", rupees(choices[pick].back));
                    }
                    ui.label(text);
                }
                if choices.len() > 1 {
                    for (index, choice) in choices.iter().enumerate() {
                        let text = if choice.upi == total {
                            format!("Full {} by UPI", rupees(total))
                        } else if choice.back > 0 {
                            format!("UPI {}, return {}", rupees(choice.upi), rupees(choice.back))
                        } else {
                            format!("Balance {} by UPI", rupees(choice.upi))
                        };
                        let button = egui::Button::new(text)
                            .selected(index == pick)
                            .min_size(vec2(QR_SIZE, tokens::ROW_HEIGHT));
                        if ui.add(button).clicked() {
                            pick = index;
                        }
                    }
                }
                match &code {
                    Some(code) => paint_qr(ui, code),
                    None => {
                        let text = "No QR: the owner can add the UPI ID in Settings.";
                        ui.colored_label(ui.visuals().warn_fg_color, text);
                    }
                }
                ui.label("Check the payment alert before confirming.");
                received = widgets::big_button(ui, "Payment received", QR_SIZE).clicked();
                back = ui.button("Back").clicked();
            });
        });
        // A click beside the window does not close it; Esc does.
        let escaped = shown.is_top_modal && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        // A changed choice redraws the QR before it can be confirmed.
        if pick != self.upi_pick {
            self.upi_pick = pick;
            ctx.request_repaint();
        } else if received {
            self.upi_ref = None;
            self.save(if due < total {
                Method::Split(due)
            } else {
                Method::Upi
            });
        } else if back || escaped {
            self.upi_ref = None;
        }
    }

    /// The UPI ID the QR pays to.
    pub(crate) fn upi_setting(&mut self, ui: &mut Ui) {
        let mut save = false;
        ui.horizontal(|ui| {
            ui.label("UPI ID for the payment QR");
            let field = egui::TextEdit::singleline(&mut self.upi_id).hint_text("name@bank");
            ui.add(field.desired_width(260.0));
            save = ui.button("Save UPI ID").clicked();
        });
        if !save {
            return;
        }
        let id = self.upi_id.trim().to_owned();
        if !id.is_empty() && !valid(&id) {
            self.error = Some("A UPI ID looks like name@bank, without spaces.".to_owned());
            return;
        }
        let Some(store) = &self.store else { return };
        match store.set("upi_id", &id) {
            Ok(()) => {
                self.upi_id = id;
                self.error = None;
            }
            Err(e) => self.report(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_carries_the_exact_amount() {
        assert_eq!(
            link("shop@bank", 25_000, "CW1"),
            "upi://pay?pa=shop@bank&pn=Paytm&am=250.00&cu=INR&tr=CW1&tn=Payment"
        );
        assert!(valid("shop@bank") && !valid("a b@bank") && !valid("x@y&am=1"));
    }
}
