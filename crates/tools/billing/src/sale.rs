//! The bill being made, before it is saved.

use crate::quick;
use crate::rule::Rule;
use crate::store::Service;

pub const MAX_QTY: u32 = 9999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub rule: Rule,
    pub qty: u32,
    /// Amount typed at the counter in place of the price list's.
    pub custom: Option<i64>,
    /// Pages in the whole job that pick this line's slab; 0 for its own quantity.
    pub pages: u32,
    /// Government fee per piece, kept out of the shop's earning.
    pub cost: i64,
    /// The application whose fee this is; marked paid with the sale.
    pub application: Option<i64>,
}

impl Line {
    pub fn total(&self) -> i64 {
        self.custom
            .unwrap_or_else(|| self.rule.total_at(self.qty, self.pages.max(self.qty)))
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
    /// A total typed at the counter, with the items' total it was typed against.
    agreed: Option<(i64, i64)>,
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
                pages: 0,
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
            pages: 0,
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

    /// A timed PC session, always on a line of its own and never shorter than the
    /// first price step.
    pub fn add_session(&mut self, name: &str, rule: &Rule, cost: i64, minutes: u32) {
        self.push(Line {
            name: name.to_owned(),
            rule: rule.clone(),
            qty: minutes.max(rule.step()),
            custom: None,
            pages: 0,
            cost,
            application: None,
        });
    }

    /// Changes a line to another choice of the same service, keeping the quantity.
    pub fn swap(&mut self, index: usize, name: &str, rule: &Rule, cost: i64) {
        if let Some(line) = self.lines.get_mut(index) {
            name.clone_into(&mut line.name);
            line.rule = rule.clone();
            line.cost = cost;
            line.set_qty(line.qty);
            self.active = index;
            self.typing = false;
        }
    }

    /// Takes one away from the newest line of this item; the last one removes it.
    pub fn take(&mut self, name: &str) {
        let Some(index) = self.lines.iter().rposition(|l| l.name == name) else {
            return;
        };
        let line = &self.lines[index];
        if line.qty <= line.rule.step() {
            self.remove(index);
        } else {
            self.change(index, -1);
        }
    }

    /// Pages on the bill that count towards one of the two slabs.
    pub fn pages(&self, colour: bool, services: &[Service]) -> u32 {
        self.lines
            .iter()
            .filter(|l| {
                services
                    .iter()
                    .any(|s| s.name == l.name && quick::pool(s) == Some(colour))
            })
            .map(|l| l.qty)
            .sum()
    }

    /// Xerox and black and white printing pick their slab from all their pages
    /// together, and colour from all colour pages.
    pub fn reprice(&mut self, services: &[Service]) {
        let both = [self.pages(false, services), self.pages(true, services)];
        for line in &mut self.lines {
            let pool = services
                .iter()
                .find(|s| s.name == line.name)
                .and_then(quick::pool);
            line.pages = pool.map_or(0, |colour| both[usize::from(colour)]);
        }
    }

    /// What the customer pays. A typed total is dropped once the items change.
    pub fn due(&self) -> i64 {
        match self.agreed {
            Some((items, due)) if items == self.total() => due,
            _ => self.total(),
        }
    }

    pub fn set_due(&mut self, due: i64) {
        self.agreed = Some((self.total(), due.max(0)));
    }

    /// The lines to record: a changed total adds the difference as its own line,
    /// so the day summary counts what was really paid.
    pub fn recorded(&self) -> Vec<Line> {
        let mut lines = self.lines.clone();
        let difference = self.due() - self.total();
        if difference != 0 {
            let name = if difference < 0 { "Discount" } else { "Extra" };
            lines.push(Line {
                name: name.to_owned(),
                rule: Rule::Flat(difference),
                qty: 1,
                custom: Some(difference),
                pages: 0,
                cost: 0,
                application: None,
            });
        }
        lines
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

    #[test]
    fn a_changed_total_is_recorded_as_a_discount_until_items_change() {
        let mut sale = Sale::default();
        sale.add("Scan", &Rule::Flat(1000), 0);
        sale.set_due(800);
        let lines = sale.recorded();
        assert_eq!((sale.due(), lines.len(), lines[1].total()), (800, 2, -200));
        sale.add("Scan", &Rule::Flat(1000), 0);
        assert_eq!((sale.due(), sale.recorded().len()), (2000, 1));
    }

    #[test]
    fn all_pages_pick_the_slab_and_colour_counts_alone() {
        let page = |name: &str, price: &str| Service {
            name: name.to_owned(),
            rule: Rule::parse(price).unwrap(),
            unit: "page".to_owned(),
            ..Service::default()
        };
        let services = [
            page("Xerox: A4", "1=3, 51=2"),
            page("Print: A4 B/W", "1=5, 51=3"),
            page("Print: A4 colour", "1=20, 21=12, 51=10"),
        ];
        let mut sale = Sale::default();
        for (service, qty) in services.iter().zip([30, 22, 22]) {
            sale.add_many(&service.name, &service.rule, 0, qty);
        }
        sale.reprice(&services);
        // 52 black and white pages at the 51 rate; 22 colour pages on their own.
        assert_eq!(sale.total(), 30 * 200 + 22 * 300 + 22 * 1200);
        sale.remove(1);
        sale.reprice(&services);
        assert_eq!(sale.total(), 30 * 300 + 22 * 1200);
    }
}
