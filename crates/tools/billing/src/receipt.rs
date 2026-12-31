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
///
/// Blocks: `per_page` small bills, two to a row, each receipt with a blank bill to
/// write by hand beside it. Strips: six sideways bills running across the sheet.
pub fn pdf(
    shop: &Shop,
    receipt: &Receipt,
    per_page: usize,
    position: usize,
    strips: bool,
) -> Result<(Vec<u8>, usize)> {
    let font = egui::FontDefinitions::default()
        .font_data
        .get("Hack")
        .and_then(|data| Font::new((*data.font).as_ref().to_vec()))
        .ok_or_else(|| AppError::InvalidInput("The receipt font is missing.".to_owned()))?;
    let mut sheet = Sheet::new(PAGE.0, PAGE.1);
    sheet.new_page();
    let used = if strips {
        draw_strips(&mut sheet, &font, shop, receipt, position)
    } else {
        draw_blocks(&mut sheet, &font, shop, receipt, per_page, position)
    };
    Ok((sheet.finish()?, used))
}

fn draw_blocks(
    sheet: &mut Sheet,
    font: &Font,
    shop: &Shop,
    receipt: &Receipt,
    per_page: usize,
    position: usize,
) -> usize {
    let parts = slots(shop, receipt, per_page);
    // Whole rows are used, so what is left of the sheet is a full-width piece.
    let start = position.next_multiple_of(2);
    let filled = parts.len().next_multiple_of(2);
    let (width, height) = (PAGE.0 / 2.0, PAGE.1 / (per_page / 2) as f32);
    for index in 0..filled {
        let place = start % per_page + index;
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
        let Some(lines) = parts.get(index) else {
            draw_blank(sheet, font, shop, edge);
            continue;
        };
        for (n, line) in lines.iter().enumerate() {
            let baseline = top + MARGIN + LINE * (n as f32 + 1.0);
            sheet.text(font, line, (left + MARGIN, baseline), SIZE);
        }
    }
    start - position + filled
}

/// The letterhead with room to write services, amounts, total, date and signature.
fn draw_blank(sheet: &mut Sheet, font: &Font, shop: &Shop, edge: Area) {
    let width = width_in_chars();
    let left = edge.left - 2.0 + MARGIN;
    let right = edge.left + edge.width + 2.0 - MARGIN;
    let bottom = edge.top + edge.height + 2.0 - MARGIN;
    let mut y = edge.top - 2.0 + MARGIN + LINE;
    for text in [&shop.name, &shop.address, &shop.phone] {
        if !text.trim().is_empty() {
            sheet.text(font, &centred(text.trim(), width), (left, y), SIZE);
            y += LINE;
        }
    }
    y += 6.0;
    sheet.text(font, "Date:", (left, y), SIZE);
    sheet.line((left + 32.0, y + 1.0), (left + 130.0, y + 1.0), 0.4, 0.5);
    y += 2.0 * LINE;
    sheet.text(font, &row("Service", "Amount", width), (left, y), SIZE);
    y += 4.0;
    sheet.line((left, y), (right, y), 0.0, 0.7);
    // The foot is measured from the bottom; writing lines fill what is between.
    let total = bottom - 34.0;
    let column = right - 62.0;
    let first = y;
    while y + 20.0 < total - 14.0 {
        y += 20.0;
        sheet.line((left, y), (right, y), 0.7, 0.4);
    }
    sheet.line((column, first), (column, total + 4.0), 0.7, 0.4);
    sheet.line((left, total - 12.0), (right, total - 12.0), 0.0, 0.7);
    sheet.text(font, "TOTAL", (left, total), SIZE);
    sheet.line((left, total + 4.0), (right, total + 4.0), 0.0, 0.7);
    sheet.text(font, "Signature:", (left, bottom), SIZE);
    sheet.line((left + 58.0, bottom + 1.0), (right, bottom + 1.0), 0.4, 0.5);
}

const STRIPS: usize = 6;
/// Characters across one strip, and along-the-strip spacing.
const STRIP_WIDTH: usize = 25;
const STRIP_SIZE: f32 = 8.0;
const STRIP_LINE: f32 = 11.0;

/// The lines of a sideways bill, split over as many strips as it needs.
fn strips(shop: &Shop, receipt: &Receipt) -> Vec<Vec<String>> {
    let width = STRIP_WIDTH;
    let fit = ((PAGE.0 - 2.0 * MARGIN) / STRIP_LINE) as usize;
    let rule = "-".repeat(width);
    let mut head: Vec<String> = [&shop.name, &shop.address, &shop.phone]
        .into_iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| centred(t.trim(), width))
        .collect();
    head.push(row(&format!("No.{}", receipt.number), &receipt.at, width));
    head.push(rule.clone());

    let mut body = Vec::new();
    for (name, qty, amount) in &receipt.items {
        let name: Vec<char> = name.replace(": ", " ").chars().collect();
        body.extend(name.chunks(width).take(2).map(|c| c.iter().collect()));
        // The rate is shown only when it comes out even.
        let each = amount / i64::from((*qty).max(1));
        let count = if each * i64::from(*qty) == *amount {
            format!(" {qty} x {}", rupees(each))
        } else {
            format!(" {qty} x")
        };
        body.push(row(&count, &rupees(*amount), width));
    }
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

fn draw_strips(
    sheet: &mut Sheet,
    font: &Font,
    shop: &Shop,
    receipt: &Receipt,
    position: usize,
) -> usize {
    let parts = strips(shop, receipt);
    let height = PAGE.1 / STRIPS as f32;
    let pad = (height - STRIP_WIDTH as f32 * STRIP_SIZE * ADVANCE) / 2.0;
    for (index, lines) in parts.iter().enumerate() {
        let place = position % STRIPS + index;
        if index > 0 && place.is_multiple_of(STRIPS) {
            sheet.new_page();
        }
        // Bottom strip first, so the rest of the sheet still feeds from its top.
        let bottom = PAGE.1 - height * (place % STRIPS) as f32;
        sheet.cut_line(bottom - height, 0.6, 0.5, 4.0, 4.0);
        for (n, line) in lines.iter().enumerate() {
            let x = MARGIN + STRIP_LINE * (n as f32 + 1.0);
            sheet.text_up(font, line, (x, bottom - pad), STRIP_SIZE);
        }
    }
    parts.len()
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
        let (data, used) = pdf(&shop, &receipt(40), 6, 4, false).unwrap();
        assert!(data.starts_with(b"%PDF") && used == long.len().next_multiple_of(2));
        assert_eq!(
            (cell(6, 0), cell(6, 5), cell(4, 0)),
            ((0, 2), (1, 0), (0, 1))
        );
    }

    #[test]
    fn a_block_bill_takes_its_whole_row_and_strips_one_each() {
        let shop = Shop::default();
        // Position 3 is half way along a row: that half is skipped.
        assert_eq!(pdf(&shop, &receipt(2), 6, 3, false).unwrap().1, 3);
        assert_eq!(pdf(&shop, &receipt(2), 6, 2, false).unwrap().1, 2);
        assert_eq!(pdf(&shop, &receipt(2), 6, 5, true).unwrap().1, 1);
        assert!(
            strips(&shop, &receipt(2))[0]
                .iter()
                .all(|l| l.chars().count() <= 25)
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
