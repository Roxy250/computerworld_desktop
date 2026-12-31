//! How a service is priced, and the short text the owner types for it.

use crate::money;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    /// "20"
    Flat(i64),
    /// "1=5, 21=4": from this quantity on, every piece costs this much.
    Quantity(Vec<(u32, i64)>),
    /// "25 +5": the first one, then each extra.
    Extra { first: i64, each: i64 },
    /// "min 15=10, 30=20": the price for up to that many minutes.
    Minutes(Vec<(u32, i64)>),
    /// "min 15=10, 60=40, then 20": past the last step, this for each started hour.
    Hourly(Vec<(u32, i64)>, i64),
}

/// "1=5, 21=4" with the numbers strictly rising.
fn steps(text: &str) -> Option<Vec<(u32, i64)>> {
    let mut all: Vec<(u32, i64)> = Vec::new();
    for part in text.split(',') {
        let (from, price) = part.split_once('=')?;
        let from = from.trim().parse().ok()?;
        if from == 0 || all.last().is_some_and(|&(last, _)| from <= last) {
            return None;
        }
        all.push((from, money::parse(price)?));
    }
    Some(all)
}

fn list(steps: &[(u32, i64)]) -> String {
    let parts: Vec<String> = steps
        .iter()
        .map(|&(n, p)| format!("{n}={}", money::plain(p)))
        .collect();
    parts.join(", ")
}

impl Rule {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Some(rest) = text.strip_prefix("min ") {
            return match rest.split_once(", then ") {
                Some((first, hour)) => Some(Self::Hourly(steps(first)?, money::parse(hour)?)),
                None => steps(rest).map(Self::Minutes),
            };
        }
        if text.contains('=') {
            // Quantity rates must say what one piece costs.
            return steps(text).filter(|s| s[0].0 == 1).map(Self::Quantity);
        }
        if let Some((first, each)) = text.split_once('+') {
            return Some(Self::Extra {
                first: money::parse(first)?,
                each: money::parse(each)?,
            });
        }
        if text == "0" {
            return Some(Self::Flat(0));
        }
        money::parse(text).map(Self::Flat)
    }

    pub fn text(&self) -> String {
        match self {
            Self::Flat(p) => money::plain(*p),
            Self::Quantity(s) => list(s),
            Self::Extra { first, each } => {
                format!("{} +{}", money::plain(*first), money::plain(*each))
            }
            Self::Minutes(s) => format!("min {}", list(s)),
            Self::Hourly(s, hour) => format!("min {}, then {}", list(s), money::plain(*hour)),
        }
    }

    /// The same rule with `fee` added to every price in it.
    pub fn plus(&self, fee: i64) -> Self {
        let add = |s: &[(u32, i64)]| s.iter().map(|&(n, p)| (n, p + fee)).collect();
        match self {
            Self::Flat(p) => Self::Flat(p + fee),
            Self::Quantity(s) => Self::Quantity(add(s)),
            Self::Extra { first, each } => Self::Extra {
                first: first + fee,
                each: each + fee,
            },
            Self::Minutes(s) => Self::Minutes(add(s)),
            Self::Hourly(s, hour) => Self::Hourly(add(s), *hour),
        }
    }

    /// The price of one, or of the first step.
    pub fn headline(&self) -> i64 {
        match self {
            Self::Flat(p) => *p,
            Self::Extra { first, .. } => *first,
            Self::Quantity(s) | Self::Minutes(s) | Self::Hourly(s, _) => {
                s.first().map_or(0, |s| s.1)
            }
        }
    }

    pub fn total(&self, qty: u32) -> i64 {
        let n = i64::from(qty);
        match self {
            Self::Flat(p) => p * n,
            Self::Quantity(s) => s.iter().rfind(|s| s.0 <= qty).map_or(0, |s| s.1 * n),
            Self::Extra { first, each } => first + each * (n - 1).max(0),
            Self::Hourly(s, hour) => {
                let Some(&(longest, price)) = s.last() else {
                    return 0;
                };
                if qty > longest {
                    price + hour * i64::from((qty - longest).div_ceil(60))
                } else {
                    s.iter().find(|s| qty <= s.0).map_or(0, |s| s.1)
                }
            }
            Self::Minutes(s) => {
                let Some(&(longest, price)) = s.last() else {
                    return 0;
                };
                // Past the last step, whole blocks of it and then the step for the rest.
                let (blocks, rest) = (qty / longest, qty % longest);
                let part = s
                    .iter()
                    .find(|s| rest > 0 && rest <= s.0)
                    .map_or(0, |s| s.1);
                price * i64::from(blocks) + part
            }
        }
    }

    /// Quantity a new bill line starts with, and what - and + change it by.
    pub fn step(&self) -> u32 {
        match self {
            Self::Minutes(s) | Self::Hourly(s, _) => s.first().map_or(1, |s| s.0),
            _ => 1,
        }
    }

    /// Short price for a button.
    pub fn label(&self) -> String {
        let p = money::rupees(self.headline());
        match self {
            Self::Flat(_) => p,
            Self::Quantity(_) => format!("{p}, less for more"),
            Self::Extra { each, .. } => format!("{p}, extra {}", money::rupees(*each)),
            Self::Minutes(_) | Self::Hourly(..) => format!("from {p}, by minutes"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_price_adds_up() {
        let total = |text: &str, qty| Rule::parse(text).map(|r| r.total(qty));
        assert_eq!(total("20", 3), Some(6000));
        assert_eq!(total("1=5, 21=4", 20), Some(10000));
        assert_eq!(total("1=5, 21=4", 21), Some(8400));
        assert_eq!(total("25 +5", 3), Some(3500));
        let net = "min 15=10, 30=20, 45=30, 60=40";
        assert_eq!(total(net, 16), Some(2000));
        assert_eq!(total(net, 60), Some(4000));
        assert_eq!(total(net, 75), Some(5000));
        let hourly = "min 15=10, 60=40, then 20";
        assert_eq!(total(hourly, 60), Some(4000));
        assert_eq!(total(hourly, 75), Some(6000));
        assert_eq!(total(hourly, 180), Some(8000));
        assert_eq!(
            Rule::parse(hourly).map(|r| r.text()).as_deref(),
            Some(hourly)
        );
        for bad in ["", "2=5", "1=5, 1=4", "25 +", "min x"] {
            assert_eq!(Rule::parse(bad), None, "{bad}");
        }
        assert_eq!(Rule::parse(net).map(|r| r.text()).as_deref(), Some(net));
    }
}
