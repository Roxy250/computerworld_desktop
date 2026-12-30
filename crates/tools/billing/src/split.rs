//! Cash and UPI for one bill: which UPI amounts to offer against the cash given.

/// One way to pay, in paise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub upi: i64,
    /// Cash to hand back.
    pub back: i64,
}

fn up_to(amount: i64, step: i64) -> i64 {
    (amount + step - 1) / step * step
}

/// Part payments first, then always the full amount by UPI.
/// Short cash: the shortfall. Extra cash: a small UPI amount that makes the return round.
pub fn choices(total: i64, given: Option<i64>) -> Vec<Choice> {
    let mut list = Vec::new();
    match given {
        Some(given) if given < total => list.push(Choice {
            upi: total - given,
            back: 0,
        }),
        Some(given) if (given - total) % 1000 != 0 => {
            let change = given - total;
            let mut backs = [1000, 5000, 10000].map(|step| up_to(change, step)).to_vec();
            backs.sort_unstable();
            backs.dedup();
            if backs.len() == 1 {
                backs.push(backs[0] + 5000);
            }
            list.extend(
                backs
                    .into_iter()
                    .map(|back| Choice {
                        upi: back - change,
                        back,
                    })
                    .filter(|c| c.upi < total),
            );
        }
        _ => {}
    }
    let back = given.filter(|g| *g >= total).unwrap_or(0);
    list.push(Choice { upi: total, back });
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(total: i64, given: Option<i64>) -> Vec<(i64, i64)> {
        choices(total * 100, given.map(|g| g * 100))
            .iter()
            .map(|c| (c.upi / 100, c.back / 100))
            .collect()
    }

    #[test]
    fn offers_the_shortfall_or_the_odd_amount() {
        assert_eq!(pairs(103, Some(100)), [(3, 0), (103, 0)]);
        assert_eq!(pairs(103, Some(200)), [(3, 100), (53, 150), (103, 200)]);
        assert_eq!(pairs(63, Some(100)), [(3, 40), (13, 50), (63, 100)]);
        assert_eq!(pairs(100, Some(200)), [(100, 200)]);
        assert_eq!(pairs(103, None), [(103, 0)]);
    }
}
