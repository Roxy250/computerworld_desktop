//! Puts similar services together on one card, worked out from their names, so the
//! price list needs no extra field: "Name: choice" shares a card called "Name".

use crate::money::rupees;
use crate::store::Service;

pub const SIZES: [&str; 3] = ["A4", "FS", "A3"];

/// What a printing or copying service is, read from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paper {
    pub colour: bool,
    /// Index into `SIZES`.
    pub size: usize,
    pub duplex: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Xerox,
    Print,
    Internet,
    /// Several services picked from a list.
    List,
    Single,
}

pub struct Group {
    pub title: String,
    pub kind: Kind,
    pub members: Vec<Service>,
}

impl Group {
    pub fn paper(&self, wanted: Paper) -> Option<&Service> {
        self.members.iter().find(|s| paper(&s.name) == Some(wanted))
    }

    /// The text for one choice on a list card.
    pub fn choice<'a>(&self, service: &'a Service) -> &'a str {
        service
            .name
            .split_once(": ")
            .filter(|(first, _)| *first == self.title)
            .map_or(service.name.as_str(), |(_, rest)| rest)
    }
}

/// "Xerox A4 2 side", "Print colour 1 side", "Print FS colour". No size means A4.
pub fn paper(name: &str) -> Option<Paper> {
    let mut words = name.split_whitespace();
    let first = words.next()?;
    let has = |w: &str| name.split_whitespace().any(|x| x == w);
    let printing = first == "Print" && (has("B/W") || has("colour"));
    if name.contains(':') || !(first == "Xerox" || printing) {
        return None;
    }
    Some(Paper {
        colour: has("colour"),
        size: SIZES.iter().position(|s| has(s)).unwrap_or(0),
        duplex: name.contains("2 side"),
    })
}

/// The rate for one sheet, and for one page when both sides are used.
pub fn rate_text(sheet: i64, duplex: bool) -> String {
    if duplex {
        format!(
            "{} a sheet ({} a page)",
            rupees(sheet),
            rupees((sheet + 1) / 2)
        )
    } else {
        format!("{} a page", rupees(sheet))
    }
}

fn title_of(name: &str, prefixes: &[&str]) -> (String, Kind) {
    if paper(name).is_some() {
        return if name.starts_with("Xerox") {
            ("Xerox".to_owned(), Kind::Xerox)
        } else {
            ("Print".to_owned(), Kind::Print)
        };
    }
    if let Some((first, _)) = name.split_once(": ") {
        let kind = if first == "Internet" {
            Kind::Internet
        } else {
            Kind::List
        };
        return (first.to_owned(), kind);
    }
    // "Aadhaar Card Print" belongs with "Aadhaar: ..." and "PAN Card: ..." alike.
    let shared = prefixes.iter().find(|p| {
        let base = p.strip_suffix(" Card").unwrap_or(p);
        name == **p || name.strip_prefix(base).is_some_and(|r| r.starts_with(' '))
    });
    let title = match shared {
        Some(p) => (*p).to_owned(),
        None if name.ends_with("Copy PP") => "Passport photos".to_owned(),
        None if name.contains("photo print") => "Photo print".to_owned(),
        None => name.to_owned(),
    };
    (title, Kind::List)
}

/// Cards in the order their first service appears.
pub fn group(services: &[&Service]) -> Vec<Group> {
    let prefixes: Vec<&str> = services
        .iter()
        .filter_map(|s| s.name.split_once(": ").map(|p| p.0))
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    for &service in services {
        let (title, kind) = title_of(&service.name, &prefixes);
        match groups.iter_mut().find(|g| g.title == title) {
            Some(g) => g.members.push(service.clone()),
            None => groups.push(Group {
                title,
                kind,
                members: vec![service.clone()],
            }),
        }
    }
    for g in &mut groups {
        if g.kind == Kind::List && g.members.len() == 1 {
            g.kind = Kind::Single;
            g.title = g.members[0].name.clone();
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::Rule;

    #[test]
    fn rates_show_the_page_price_for_two_sides() {
        assert_eq!(rate_text(400, true), "₹4 a sheet (₹2 a page)");
        assert_eq!(rate_text(250, false), "₹2.50 a page");
    }

    #[test]
    fn similar_services_share_a_card() {
        let names = [
            "Xerox A4 1 side",
            "Xerox A3 2 side",
            "Print B/W 1 side",
            "Print FS colour",
            "Aadhaar Card Print",
            "Aadhaar: PVC Card Print",
            "PAN Card: PVC Card Print",
            "PAN Card: E-PAN",
            "UDID Card",
        ];
        let services: Vec<Service> = names
            .iter()
            .map(|n| Service {
                id: 0,
                name: (*n).to_owned(),
                category: String::new(),
                rule: Rule::Flat(100),
                cost: 0,
                shown: true,
            })
            .collect();
        let groups = group(&services.iter().collect::<Vec<_>>());
        let found: Vec<_> = groups
            .iter()
            .map(|g| (g.title.as_str(), g.members.len()))
            .collect();
        assert_eq!(
            found,
            [
                ("Xerox", 2),
                ("Print", 2),
                ("Aadhaar", 2),
                ("PAN Card", 2),
                ("UDID Card", 1)
            ]
        );
        let fs = Paper {
            colour: true,
            size: 1,
            duplex: false,
        };
        assert_eq!(
            groups[1].paper(fs).map(|s| s.name.as_str()),
            Some("Print FS colour")
        );
    }
}
