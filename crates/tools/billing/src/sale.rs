//! The bill being made, before it is saved.

use crate::rule::Rule;

pub const MAX_QTY: u32 = 9999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub rule: Rule,
    pub qty: u32,
    /// Amount typed at the counter in place of the price list's.
    pub custom: Option<i64>,
    /// Government fee per piece, kept out of the shop's earning.
    pub cost: i64,
    /// The application whose fee this is; marked paid with the sale.
    pub application: Option<i64>,
}

impl Line {
    pub fn total(&self) -> i64 {
        self.custom.unwrap_or_else(|| self.rule.total(self.qty))
    }

    /// Rate per piece (or per minute) as recorded.
    pub fn price(&self) -> i64 {
        self.total() / i64::from(self.qty.max(1))
    }

    /// A changed quantity goes back to the price list's amount.
    fn set_qty(&mut self, qty: u32) {
        self.qty = qty.clamp(1, MAX_QTY);
        self.custom = None;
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
    fn push(&mut self, line: Line) {
        self.lines.push(line);
        self.active = self.lines.len() - 1;
        self.typing = false;
    }

    /// Adds one; the same item joins its line unless its amount was changed.
    pub fn add(&mut self, name: &str, rule: &Rule, cost: i64) {
        let found = self.lines.iter().position(|l| {
            l.application.is_none() && l.custom.is_none() && l.name == name && &l.rule == rule
        });
        match found {
            Some(i) => self.change(i, 1),
            None => self.push(Line {
                name: name.to_owned(),
                rule: rule.clone(),
                qty: rule.step(),
                custom: None,
                cost,
                application: None,
            }),
        }
    }

    /// Adds `qty` of an item whose quantity was chosen first, such as minutes.
    pub fn add_many(&mut self, name: &str, rule: &Rule, cost: i64, qty: u32) {
        self.add(name, rule, cost);
        let extra = qty.saturating_sub(rule.step());
        if let Some(line) = self.lines.get(self.active) {
            let all = line.qty.saturating_add(extra);
            self.set_qty(self.active, all);
        }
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
        self.push(Line {
            name: name.to_owned(),
            rule: Rule::Flat(price),
            qty: 1,
            custom: None,
            cost: 0,
            application: Some(application),
        });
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
                line.set_qty(qty);
            }
            self.typing = true;
        }
    }

    /// `by` steps of the line: one piece, or one block of minutes.
    pub fn change(&mut self, index: usize, by: i32) {
        if let Some(line) = self.lines.get_mut(index)
            && line.application.is_none()
        {
            let by = by.saturating_mul(line.rule.step() as i32);
            line.set_qty(line.qty.saturating_add_signed(by));
            self.active = index;
            self.typing = false;
        }
    }

    /// Changes the line that typed digits change.
    pub fn bump(&mut self, by: i32) {
        self.change(self.active, by);
    }

    pub fn set_qty(&mut self, index: usize, qty: u32) {
        if let Some(line) = self.lines.get_mut(index)
            && line.application.is_none()
        {
            line.set_qty(qty);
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
    fn quantities_slabs_and_changed_amounts() {
        let mut sale = Sale::default();
        let print = Rule::parse("1=5, 21=4").unwrap();
        sale.add("Print", &print, 0);
        sale.add("Print", &print, 0);
        assert_eq!(sale.total(), 1000);
        sale.type_digit(2);
        sale.type_digit(5);
        assert_eq!((sale.total(), sale.lines[0].price()), (10000, 400));
        sale.lines[0].custom = Some(9000);
        assert_eq!(sale.total(), 9000);
        sale.change(0, -1);
        assert_eq!(sale.total(), 9600);
        let net = Rule::parse("min 15=10, 30=20").unwrap();
        sale.add("Net", &net, 0);
        sale.change(1, 1);
        assert_eq!(sale.lines[1].qty, 30);
        sale.remove(0);
        assert_eq!(sale.total(), 2000);
    }
}
