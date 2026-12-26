//! The text that goes inside each kind of code.

use cw_core::{AppError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Link,
    WhatsApp,
    Upi,
    Contact,
    Text,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Link,
        Kind::WhatsApp,
        Kind::Upi,
        Kind::Contact,
        Kind::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Link => "Link or map",
            Kind::WhatsApp => "WhatsApp",
            Kind::Upi => "UPI payment",
            Kind::Contact => "Contact card",
            Kind::Text => "Text",
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Fields {
    pub link: String,
    pub phone: String,
    pub message: String,
    pub upi_id: String,
    pub payee: String,
    pub amount: String,
    pub name: String,
    pub email: String,
    pub address: String,
    pub note: String,
    pub text: String,
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidInput(message.to_owned())
}

/// Everything but letters and digits as `%XX`, for use inside a link.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Digits only; a ten digit number gets India's 91 in front.
fn phone(typed: &str) -> Result<String> {
    let mut digits: String = typed.chars().filter(char::is_ascii_digit).collect();
    if digits.len() == 10 {
        digits.insert_str(0, "91");
    }
    if !(11..=15).contains(&digits.len()) {
        return Err(invalid("Type a full phone number"));
    }
    Ok(digits)
}

/// A value inside a contact card.
fn card(text: &str) -> String {
    text.trim()
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\r', "")
        .replace('\n', "\\n")
}

pub fn payload(kind: Kind, f: &Fields) -> Result<String> {
    match kind {
        Kind::Link => {
            let link = f.link.trim();
            if link.is_empty() {
                Err(invalid("Type or paste the link"))
            } else if link.contains("://") {
                Ok(link.to_owned())
            } else {
                Ok(format!("https://{link}"))
            }
        }
        Kind::WhatsApp => {
            let mut out = format!("https://wa.me/{}", phone(&f.phone)?);
            if !f.message.trim().is_empty() {
                out += &format!("?text={}", encoded(f.message.trim()));
            }
            Ok(out)
        }
        Kind::Upi => {
            let id = f.upi_id.trim();
            let simple = |c: char| c.is_ascii_alphanumeric() || ".-_@".contains(c);
            if id.matches('@').count() != 1 || !id.chars().all(simple) {
                return Err(invalid("Type the UPI ID, like name@bank"));
            }
            if f.payee.trim().is_empty() {
                return Err(invalid("Type the name to show when paying"));
            }
            let mut out = format!("upi://pay?pa={id}&pn={}&cu=INR", encoded(f.payee.trim()));
            let amount = f.amount.trim();
            if !amount.is_empty() {
                let value: f64 = amount
                    .parse()
                    .ok()
                    .filter(|v: &f64| v.is_finite() && *v > 0.0)
                    .ok_or_else(|| invalid("The amount must be a number, or empty"))?;
                out += &format!("&am={value:.2}");
            }
            if !f.note.trim().is_empty() {
                out += &format!("&tn={}", encoded(f.note.trim()));
            }
            Ok(out)
        }
        Kind::Contact => {
            if f.name.trim().is_empty() {
                return Err(invalid("Type the name"));
            }
            let mut lines = vec![
                "BEGIN:VCARD".to_owned(),
                "VERSION:3.0".to_owned(),
                format!("FN:{}", card(&f.name)),
                format!("N:{};;;;", card(&f.name)),
            ];
            if !f.phone.trim().is_empty() {
                lines.push(format!("TEL:+{}", phone(&f.phone)?));
            }
            for (label, value) in [
                ("EMAIL:", &f.email),
                ("ADR:;;", &f.address),
                ("NOTE:", &f.note),
            ] {
                if !value.trim().is_empty() {
                    let tail = if label.starts_with("ADR") { ";;;;" } else { "" };
                    lines.push(format!("{label}{}{tail}", card(value)));
                }
            }
            lines.push("END:VCARD".to_owned());
            Ok(lines.join("\n"))
        }
        Kind::Text => {
            if f.text.trim().is_empty() {
                Err(invalid("Type the text"))
            } else {
                Ok(f.text.clone())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_checks_each_kind() {
        let mut f = Fields {
            link: "example.com".into(),
            phone: "98765 43210".into(),
            message: "hi there".into(),
            upi_id: "shop@bank".into(),
            payee: "My Shop".into(),
            amount: "50".into(),
            name: "A; B".into(),
            ..Fields::default()
        };
        assert_eq!(payload(Kind::Link, &f).unwrap(), "https://example.com");
        assert_eq!(
            payload(Kind::WhatsApp, &f).unwrap(),
            "https://wa.me/919876543210?text=hi%20there"
        );
        assert_eq!(
            payload(Kind::Upi, &f).unwrap(),
            "upi://pay?pa=shop@bank&pn=My%20Shop&cu=INR&am=50.00"
        );
        assert!(payload(Kind::Contact, &f).unwrap().contains("FN:A\\; B\n"));
        f.amount = "ten".into();
        f.upi_id = "shop".into();
        assert!(payload(Kind::Upi, &f).is_err());
        assert!(payload(Kind::Text, &f).is_err());
    }
}
