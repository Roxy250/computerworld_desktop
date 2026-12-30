//! Receipts: small A4 slots that are printed one at a time so a sheet is not wasted,
//! and the same bill as a WhatsApp message.

use std::process::Command;

use cw_core::{AppError, Result};
use cw_print::{Area, Font, Sheet};

use crate::money::rupees;

const PAGE: (f32, f32) = (595.0, 842.0);
const MARGIN: f32 = 16.0;
const SIZE: f32 = 9.0;
const LINE: f32 = 12.0;
/// Every character of the receipt font is this wide, as a share of its size.
const ADVANCE: f32 = 0.602;

/// Printed at the top of every receipt.
#[derive(Debug, Clone, Default)]
pub struct Shop {
    pub name: String,
    pub address: String,
    pub phone: String,
}

#[derive(Debug, Clone)]
pub struct Receipt {
    pub number: i64,
    /// "2026-12-27 10:15".
    pub at: String,
    /// Name, quantity and amount.
    pub items: Vec<(String, u32, i64)>,
    pub total: i64,
    pub method: String,
    /// The part of the total paid by UPI.
    pub upi: i64,
}

/// Cells of a page as (column, row), bottom row first: finished rows can be cut off
/// and the rest of the sheet still feeds from its top edge.
fn cell(per_page: usize, position: usize) -> (usize, usize) {
    let rows = per_page / 2;
    (position % 2, rows - 1 - (position / 2) % rows)
}

fn width_in_chars() -> usize {
    ((PAGE.0 / 2.0 - 2.0 * MARGIN) / (SIZE * ADVANCE)) as usize
}

/// `left` cut short if needed, `right` against the edge.
fn row(left: &str, right: &str, width: usize) -> String {
    let room = width.saturating_sub(right.chars().count() + 1);
    let left: String = left.chars().take(room).collect();
    format!("{left:<room$} {right}")
}

fn centred(text: &str, width: usize) -> String {
    let text: String = text.chars().take(width).collect();
    let pad = (width - text.chars().count()) / 2;
    format!("{:pad$}{text}", "")
}

/// The receipt as printed lines, split over as many slots as it needs.
fn slots(shop: &Shop, receipt: &Receipt, per_page: usize) -> Vec<Vec<String>> {
    let width = width_in_chars();
    let height = PAGE.1 / (per_page / 2) as f32;
    let fit = ((height - 2.0 * MARGIN) / LINE) as usize;
    let rule = "-".repeat(width);
    let mut head: Vec<String> = [&shop.name, &shop.address, &shop.phone]
        .into_iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| centred(t.trim(), width))
        .collect();
    head.push(row(&format!("No. {}", receipt.number), &receipt.at, width));
    head.push(rule.clone());

    let mut body: Vec<String> = receipt
        .items
        .iter()
        .map(|(name, qty, amount)| row(&format!("{qty} x {name}"), &rupees(*amount), width))
        .collect();
    body.push(rule);
    body.push(row(
        &format!("TOTAL ({})", receipt.method),
        &rupees(receipt.total),
        width,
    ));
    if receipt.upi > 0 && receipt.upi < receipt.total {
        body.push(row("Cash", &rupees(receipt.total - receipt.upi), width));
        body.push(row("UPI", &rupees(receipt.upi), width));
    }
    body.push(centred("Thank you", width));

    let room = fit.saturating_sub(head.len()).max(1);
    body.chunks(room)
        .map(|part| head.iter().chain(part).cloned().collect())
        .collect()
}

/// The PDF, and how many slots it used. `position` is the first free slot of the
/// sheet in the printer, counted from 0.
pub fn pdf(
    shop: &Shop,
    receipt: &Receipt,
    per_page: usize,
    position: usize,
) -> Result<(Vec<u8>, usize)> {
    let font = egui::FontDefinitions::default()
        .font_data
        .get("Hack")
        .and_then(|data| Font::new((*data.font).as_ref().to_vec()))
        .ok_or_else(|| AppError::InvalidInput("The receipt font is missing.".to_owned()))?;
    let (width, height) = (PAGE.0 / 2.0, PAGE.1 / (per_page / 2) as f32);
    let slots = slots(shop, receipt, per_page);
    let mut sheet = Sheet::new(PAGE.0, PAGE.1);
    sheet.new_page();
    for (index, lines) in slots.iter().enumerate() {
        let place = position % per_page + index;
        if index > 0 && place.is_multiple_of(per_page) {
            sheet.new_page();
        }
        let (column, row) = cell(per_page, place);
        let (left, top) = (column as f32 * width, row as f32 * height);
        // A faint edge to cut along.
        let edge = Area {
            left: left + 2.0,
            top: top + 2.0,
            width: width - 4.0,
            height: height - 4.0,
        };
        sheet.stroke_rect(edge, 0.7, 0.4);
        for (n, line) in lines.iter().enumerate() {
            let baseline = top + MARGIN + LINE * (n as f32 + 1.0);
            sheet.text(&font, line, (left + MARGIN, baseline), SIZE);
        }
    }
    Ok((sheet.finish()?, slots.len()))
}

pub fn message(shop: &Shop, receipt: &Receipt) -> String {
    let mut lines = Vec::new();
    if !shop.name.trim().is_empty() {
        lines.push(format!("*{}*", shop.name.trim()));
    }
    for text in [&shop.address, &shop.phone] {
        if !text.trim().is_empty() {
            lines.push(text.trim().to_owned());
        }
    }
    lines.push(format!("Bill No. {}  {}", receipt.number, receipt.at));
    for (name, qty, amount) in &receipt.items {
        lines.push(format!("{qty} x {name} = {}", rupees(*amount)));
    }
    lines.push(format!(
        "*Total {}* ({})",
        rupees(receipt.total),
        receipt.method
    ));
    if receipt.upi > 0 && receipt.upi < receipt.total {
        let cash = rupees(receipt.total - receipt.upi);
        lines.push(format!("Cash {cash}, UPI {}", rupees(receipt.upi)));
    }
    lines.push("Thank you".to_owned());
    lines.join("\n")
}

/// A WhatsApp link with the message typed in. Without a number WhatsApp asks whom to
/// send it to. `None` if the number is not a phone number.
pub fn whatsapp_link(phone: &str, message: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let number = match digits.len() {
        0 if phone.trim().is_empty() => String::new(),
        10 => format!("91{digits}"),
        11..=15 => digits,
        _ => return None,
    };
    let mut text = String::new();
    for byte in message.bytes() {
        if byte.is_ascii_alphanumeric() {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(format!("https://wa.me/{number}?text={text}"))
}

/// Opens a link in the default browser; nothing is sent until the user presses send.
pub fn open_link(link: &str) -> Result<()> {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    command.arg(link).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt(items: usize) -> Receipt {
        Receipt {
            number: 7,
            at: "2026-12-27 10:15".to_owned(),
            items: vec![("A very long service name ".repeat(4), 2, 1000); items],
            total: 1000,
            method: "Cash".to_owned(),
            upi: 0,
        }
    }

    #[test]
    fn long_bills_run_on_and_lines_fit_the_slot() {
        let shop = Shop {
            name: "Shop".to_owned(),
            ..Shop::default()
        };
        assert_eq!(slots(&shop, &receipt(3), 6).len(), 1);
        let long = slots(&shop, &receipt(40), 6);
        assert!(long.len() > 1);
        assert!(long.iter().flatten().all(|l| l.chars().count() <= 49));
        let (data, used) = pdf(&shop, &receipt(40), 6, 5).unwrap();
        assert!(data.starts_with(b"%PDF") && used == long.len());
        assert_eq!(
            (cell(6, 0), cell(6, 5), cell(4, 0)),
            ((0, 2), (1, 0), (0, 1))
        );
    }

    #[test]
    fn whatsapp_numbers_and_text() {
        let link = whatsapp_link("98765 43210", "Total ₹5").unwrap();
        assert_eq!(link, "https://wa.me/919876543210?text=Total%20%E2%82%B95");
        assert!(whatsapp_link("", "x").is_some());
        assert_eq!(whatsapp_link("123", "x"), None);
    }
}
