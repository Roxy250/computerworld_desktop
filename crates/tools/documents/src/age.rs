//! Reads what was typed as a date of birth or an age.

use chrono::{Datelike, NaiveDate};

#[derive(Debug, PartialEq)]
pub enum Age {
    Empty,
    /// A bare number or "3 months": already an age.
    Years(String),
    /// A full date of birth.
    Born(NaiveDate),
    /// Something else, such as a year alone: printed as typed.
    Other(String),
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

fn month(word: &str) -> Option<u32> {
    let word = word.to_lowercase();
    (word.len() >= 3).then_some(())?;
    (1..)
        .zip(MONTHS)
        .find(|(_, m)| m.starts_with(&word))
        .map(|(i, _)| i)
}

/// Runs of digits and runs of letters; everything else only separates them.
fn parts(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = None;
    let mut digits = false;
    for (i, c) in text.char_indices() {
        let kind = c.is_ascii_digit();
        let word = kind || c.is_alphabetic();
        if let Some(s) = start
            && (!word || kind != digits)
        {
            out.push(&text[s..i]);
            start = None;
        }
        if word && start.is_none() {
            start = Some(i);
            digits = kind;
        }
    }
    if let Some(s) = start {
        out.push(&text[s..]);
    }
    out.retain(|p| !["st", "nd", "rd", "th"].contains(&p.to_lowercase().as_str()));
    out
}

/// A date no later than today and no more than 130 years ago. Two-digit years
/// mean the latest such year that has passed.
fn date(day: u32, month: u32, year: &str, today: NaiveDate) -> Option<NaiveDate> {
    let mut y: i32 = year.parse().ok()?;
    if year.len() == 2 {
        y += 2000;
        if NaiveDate::from_ymd_opt(y, month, day).is_none_or(|d| d > today) {
            y -= 100;
        }
    }
    let born = NaiveDate::from_ymd_opt(y, month, day)?;
    (born <= today && today.year() - born.year() <= 130).then_some(born)
}

pub fn read(text: &str, today: NaiveDate) -> Age {
    let text = text.trim();
    if text.is_empty() {
        return Age::Empty;
    }
    if text.len() <= 3 && text.chars().all(|c| c.is_ascii_digit()) {
        return Age::Years(text.to_owned());
    }
    let p = parts(text);
    let n = |s: &str| s.parse::<u32>().ok();
    let born = match p.as_slice() {
        [count, unit]
            if n(count).is_some()
                && ["year", "yr", "month", "week", "day"]
                    .iter()
                    .any(|u| unit.to_lowercase().starts_with(u)) =>
        {
            return Age::Years(text.to_owned());
        }
        [all] if all.len() == 8 && all.is_ascii() => n(&all[..2])
            .zip(n(&all[2..4]))
            .and_then(|(d, m)| date(d, m, &all[4..], today)),
        [a, b, c] => match (n(a), n(b), n(c)) {
            (Some(_), Some(m), Some(d)) if a.len() == 4 => date(d, m, a, today),
            (Some(d), Some(m), Some(_)) => date(d, m, c, today),
            (Some(d), None, Some(_)) => month(b).and_then(|m| date(d, m, c, today)),
            (None, Some(d), Some(_)) => month(a).and_then(|m| date(d, m, c, today)),
            _ => None,
        },
        _ => None,
    };
    born.map_or_else(|| Age::Other(text.to_owned()), Age::Born)
}

/// Completed years, or months for a baby: (number, is months).
pub fn since(born: NaiveDate, today: NaiveDate) -> (i32, bool) {
    let before = (today.month(), today.day()) < (born.month(), born.day());
    let years = today.year() - born.year() - i32::from(before);
    if years > 0 {
        return (years, false);
    }
    let months = (today.year() - born.year()) * 12 + today.month() as i32
        - born.month() as i32
        - i32::from(today.day() < born.day());
    (months, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap_or_default()
    }

    #[test]
    fn reads_many_formats() {
        let today = day(2026, 12, 28);
        for text in [
            "05/03/1980",
            "5-3-80",
            "5.3.1980",
            "05031980",
            "1980-03-05",
            "5 March 1980",
            "5th mar 80",
            "March 5, 1980",
        ] {
            assert_eq!(read(text, today), Age::Born(day(1980, 3, 5)), "{text}");
        }
        assert_eq!(read("45", today), Age::Years("45".to_owned()));
        assert_eq!(read("3 months", today), Age::Years("3 months".to_owned()));
        assert_eq!(read("1980", today), Age::Other("1980".to_owned()));
        assert_eq!(
            read("31/02/1980", today),
            Age::Other("31/02/1980".to_owned())
        );
        assert_eq!(since(day(1980, 12, 29), today), (45, false));
        assert_eq!(since(day(2026, 9, 1), today), (3, true));
    }
}
