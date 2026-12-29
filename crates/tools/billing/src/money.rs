//! Money is whole paise; this is the only place it is read or written as text.

/// Largest amount accepted for one price or line: ten lakh rupees.
pub const MAX_PAISE: i64 = 1_000_000 * 100;

/// "5", "5.5" or "₹5.50" to paise. `None` if it is not an amount above zero.
pub fn parse(text: &str) -> Option<i64> {
    let text = text.trim().trim_start_matches('₹').trim();
    let (rupees, paise) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (rupees.is_empty() && paise.is_empty()) || paise.len() > 2 {
        return None;
    }
    if !digits(rupees) || !digits(paise) {
        return None;
    }
    let rupees: i64 = if rupees.is_empty() {
        0
    } else {
        rupees.parse().ok()?
    };
    let paise: i64 = format!("{paise:0<2}").parse().ok()?;
    let total = rupees.checked_mul(100)?.checked_add(paise)?;
    (total > 0 && total <= MAX_PAISE).then_some(total)
}

/// Paise as text without the sign: "5" or "5.50".
pub fn plain(paise: i64) -> String {
    let sign = if paise < 0 { "-" } else { "" };
    let paise = paise.unsigned_abs();
    match paise % 100 {
        0 => format!("{sign}{}", paise / 100),
        rest => format!("{sign}{}.{rest:02}", paise / 100),
    }
}

pub fn rupees(paise: i64) -> String {
    format!("₹{}", plain(paise))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_amounts() {
        assert_eq!(parse("5"), Some(500));
        assert_eq!(parse(" ₹5.5 "), Some(550));
        assert_eq!(parse(".75"), Some(75));
        for bad in [
            "",
            ".",
            "0",
            "-2",
            "1.234",
            "1,000",
            "abc",
            "99999999999999999999",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(rupees(550), "₹5.50");
        assert_eq!(rupees(500), "₹5");
    }
}
