//! The sale being made, before it is saved.

use crate::money::MAX_PAISE;

pub const MAX_QTY: u32 = 9999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub price: i64,
    pub qty: u32,
    /// The application whose fee this is; marked paid with the sale.
    pub application: Option<i64>,
}

impl Line {
    pub fn total(&self) -> i64 {
        self.price * i64::from(self.qty)
    }
}

#[derive(Debug, Default)]
pub struct Sale {
    pub lines: Vec<Line>,
    /// The line that typed digits change.
    active: usize,
    /// True once a digit was typed, so the next one is added to it.
    typing: bool,
}

impl Sale {
    /// Adds one; the same item at the same price joins its line.
    pub fn add(&mut self, name: &str, price: i64) {
        let found = self
            .lines
            .iter()
            .position(|l| l.application.is_none() && l.name == name && l.price == price);
        match found {
            Some(i) => {
                self.lines[i].qty = (self.lines[i].qty + 1).min(MAX_QTY);
                self.active = i;
            }
            None => {
                self.lines.push(Line {
                    name: name.to_owned(),
                    price: price.min(MAX_PAISE),
                    qty: 1,
                    application: None,
                });
                self.active = self.lines.len() - 1;
            }
        }
        self.typing = false;
    }

    /// An application's fee, added once however often it is tapped.
    pub fn add_fee(&mut self, name: &str, price: i64, application: i64) {
        if self
            .lines
            .iter()
            .any(|l| l.application == Some(application))
        {
            return;
        }
        self.lines.push(Line {
            name: name.to_owned(),
            price,
            qty: 1,
            application: Some(application),
        });
        self.active = self.lines.len() - 1;
        self.typing = false;
    }

    /// A typed digit replaces the quantity; further digits extend it.
    pub fn type_digit(&mut self, digit: u32) {
        let typing = self.typing;
        let Some(line) = self.lines.get_mut(self.active) else {
            return;
        };
        let qty = if typing { line.qty * 10 + digit } else { digit };
        if qty > 0 && qty <= MAX_QTY {
            if line.application.is_none() {
                line.qty = qty;
            }
            self.typing = true;
        }
    }

    pub fn change(&mut self, index: usize, by: i32) {
        if let Some(line) = self.lines.get_mut(index)
            && line.application.is_none()
        {
            line.qty = line.qty.saturating_add_signed(by).clamp(1, MAX_QTY);
            self.active = index;
            self.typing = false;
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.lines.len() {
            self.lines.remove(index);
            self.active = self.lines.len().saturating_sub(1);
            self.typing = false;
        }
    }

    pub fn total(&self) -> i64 {
        self.lines.iter().map(Line::total).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tapping_and_typing_set_quantities() {
        let mut sale = Sale::default();
        sale.add("Print", 500);
        sale.add("Print", 500);
        assert_eq!(sale.total(), 1000);
        sale.type_digit(1);
        sale.type_digit(2);
        assert_eq!(sale.total(), 6000);
        sale.add("Scan", 1000);
        sale.type_digit(0);
        assert_eq!(sale.total(), 7000);
        sale.change(1, -5);
        sale.remove(0);
        assert_eq!(sale.total(), 1000);
    }
}
