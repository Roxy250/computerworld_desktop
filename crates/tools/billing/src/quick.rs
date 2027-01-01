//! What the billing screen works out from the price list: shortcuts typed in the
//! search box, price search, the cards, and a bill line's other choices.

use crate::money;
use crate::rule::Rule;
use crate::store::Service;

const SIZES: [&str; 3] = ["A4", "FS", "A3"];

/// What the search box holds.
#[derive(Debug, PartialEq, Eq)]
pub enum Typed<'a> {
    Nothing,
    /// "25x2": add this service; no number means one.
    Add(&'a Service, Option<u32>),
    /// A number alone: services costing this much.
    Price(i64),
    Words(Vec<String>),
}

pub fn typed<'a>(text: &str, services: &'a [Service]) -> Typed<'a> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return Typed::Nothing;
    }
    if let Some(paise) = money::parse(&text) {
        return Typed::Price(paise);
    }
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, short) = text.split_at(digits);
    let found = services
        .iter()
        .find(|s| s.shown && !s.shortcut.is_empty() && s.shortcut.to_lowercase() == short.trim());
    let qty = number.parse::<u32>().ok().filter(|q| *q > 0);
    match found {
        Some(service) if number.is_empty() || qty.is_some() => Typed::Add(service, qty),
        _ => Typed::Words(text.split_whitespace().map(str::to_owned).collect()),
    }
}

/// Shortcuts that begin the way the box does, the shortest first so that an exact
/// one leads.
#[derive(Debug)]
pub struct Suggestions<'a> {
    pub qty: Option<u32>,
    /// The letters typed so far, which each shortcut starts with.
    pub part: String,
    pub services: Vec<&'a Service>,
}

pub fn suggest<'a>(text: &str, services: &'a [Service]) -> Suggestions<'a> {
    let text = text.trim().to_lowercase();
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, part) = text.split_at(digits);
    let qty = number.parse::<u32>().ok().filter(|q| *q > 0);
    let part = part.trim().to_owned();
    let mut found: Vec<&Service> = Vec::new();
    if !part.is_empty() && (number.is_empty() || qty.is_some()) {
        found = services
            .iter()
            .filter(|s| s.shown && s.shortcut.to_lowercase().starts_with(&part))
            .collect();
        found.sort_by_key(|s| s.shortcut.len());
        found.truncate(6);
    }
    Suggestions {
        qty,
        part,
        services: found,
    }
}

/// True if the customer pays exactly `paise` for one, or for one of the time steps.
pub fn costs(service: &Service, paise: i64) -> bool {
    match service.charged() {
        Rule::Minutes(steps) | Rule::Hourly(steps, _) => steps.iter().any(|s| s.1 == paise),
        rule => rule.total(1) == paise,
    }
}

/// The time that costs `paise`, so a price search adds that and not the first step.
pub fn minutes_for(service: &Service, paise: i64) -> Option<u32> {
    match service.charged() {
        Rule::Minutes(steps) | Rule::Hourly(steps, _) => {
            steps.iter().find(|s| s.1 == paise).map(|s| s.0)
        }
        _ => None,
    }
}

/// Which page count picks this service's slab: `Some(true)` is the colour one,
/// `Some(false)` Xerox and black and white printing. Flat prices are in neither.
pub fn pool(service: &Service) -> Option<bool> {
    let unit = service.unit.trim().to_lowercase();
    if !matches!(service.rule, Rule::Quantity(_)) || !(unit == "page" || unit == "duplex page") {
        return None;
    }
    let name = service.name.to_lowercase();
    Some(name.contains("colour") || name.contains("color"))
}

/// The services of one card, the first by priority first.
pub struct Card<'a> {
    pub category: &'a str,
    pub title: &'a str,
    pub members: Vec<&'a Service>,
}

/// Cards in the order their first service appears in the price list.
pub fn cards(services: &[Service]) -> Vec<Card<'_>> {
    let mut cards: Vec<Card> = Vec::new();
    for service in services.iter().filter(|s| s.shown) {
        let title = service.parts().0;
        let category = service.category.as_str();
        match cards
            .iter_mut()
            .find(|c| c.category == category && c.title == title)
        {
            Some(card) => card.members.push(service),
            None => cards.push(Card {
                category,
                title,
                members: vec![service],
            }),
        }
    }
    for card in &mut cards {
        // Numbered ones first; the sort keeps file order for the rest.
        card.members.sort_by_key(|s| {
            if s.priority == 0 {
                u32::MAX
            } else {
                s.priority
            }
        });
    }
    cards
}

/// A printing or copying choice such as "A4 colour duplex".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paper {
    /// Index into `SIZES`; A4 when only the colour is named.
    pub size: usize,
    pub colour: bool,
    pub duplex: bool,
}

pub fn paper(option: &str) -> Option<Paper> {
    let has = |w: &str| option.split_whitespace().any(|x| x.eq_ignore_ascii_case(w));
    let size = SIZES.iter().position(|s| has(s));
    if size.is_none() && !has("colour") && !has("B/W") {
        return None;
    }
    Some(Paper {
        size: size.unwrap_or(0),
        colour: has("colour"),
        duplex: has("duplex"),
    })
}

/// A button on a bill line that changes it to another choice of the same card.
pub struct Variant<'a> {
    pub text: &'a str,
    pub selected: bool,
    /// `None` when the price list has no such combination.
    pub service: Option<&'a Service>,
}

pub fn variants<'a>(name: &str, services: &'a [Service]) -> Vec<Variant<'a>> {
    let Some(current) = services.iter().find(|s| s.name == name) else {
        return Vec::new();
    };
    let all: Vec<&Service> = services
        .iter()
        .filter(|s| s.shown && s.category == current.category && s.parts().0 == current.parts().0)
        .collect();
    if all.len() < 2 {
        return Vec::new();
    }
    let Some(now) = paper(current.parts().1) else {
        // Plain choices, such as New, PVC and Correction.
        return all
            .into_iter()
            .map(|s| Variant {
                text: s.parts().1,
                selected: s.name == name,
                service: Some(s),
            })
            .collect();
    };
    let papers: Vec<(Paper, &Service)> = all
        .iter()
        .filter_map(|s| paper(s.parts().1).map(|p| (p, *s)))
        .collect();
    let find = |wanted: Paper| papers.iter().find(|p| p.0 == wanted).map(|p| p.1);
    let mut buttons = Vec::new();
    let mut button = |text, wanted: Paper| {
        buttons.push(Variant {
            text,
            selected: wanted == now,
            service: find(wanted),
        });
    };
    if papers.iter().any(|p| p.0.size != now.size) {
        for (size, text) in SIZES.into_iter().enumerate() {
            if papers.iter().any(|p| p.0.size == size) {
                button(text, Paper { size, ..now });
            }
        }
    }
    if papers.iter().any(|p| p.0.colour != now.colour) {
        button(
            "B/W",
            Paper {
                colour: false,
                ..now
            },
        );
        button(
            "Colour",
            Paper {
                colour: true,
                ..now
            },
        );
    }
    if papers.iter().any(|p| p.0.duplex) {
        let other = Paper {
            duplex: !now.duplex,
            ..now
        };
        buttons.push(Variant {
            text: "Duplex",
            selected: now.duplex,
            service: find(other),
        });
    }
    // Choices that are not paper, such as Glossy on the Print card.
    for s in all.iter().filter(|s| paper(s.parts().1).is_none()) {
        buttons.push(Variant {
            text: s.parts().1,
            selected: false,
            service: Some(s),
        });
    }
    buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(name: &str, shortcut: &str, price: &str, priority: u32) -> Service {
        Service {
            name: name.to_owned(),
            shortcut: shortcut.to_owned(),
            rule: Rule::parse(price).unwrap(),
            priority,
            ..Service::default()
        }
    }

    fn list() -> Vec<Service> {
        vec![
            service("Xerox: A4 duplex", "x2", "4", 2),
            service("Xerox: A4", "x", "3", 1),
            service("Xerox: FS", "xfs", "4", 0),
            service("Internet: Desktop", "d", "min 15=10, 30=20", 0),
        ]
    }

    #[test]
    fn a_number_and_shortcut_add_that_many() {
        let all = list();
        assert_eq!(typed("25x2", &all), Typed::Add(&all[0], Some(25)));
        assert_eq!(typed("x", &all), Typed::Add(&all[1], None));
        assert_eq!(typed("30d", &all), Typed::Add(&all[3], Some(30)));
        assert_eq!(typed("20", &all), Typed::Price(2000));
        assert!(matches!(typed("xer", &all), Typed::Words(_)));
        assert!(matches!(typed("0x", &all), Typed::Words(_)));
        assert!(costs(&all[3], 2000) && costs(&all[1], 300));
        assert_eq!(minutes_for(&all[3], 2000), Some(30));
    }

    #[test]
    fn a_part_of_a_shortcut_suggests_the_rest() {
        let all = list();
        let found = suggest("25x", &all);
        let shortcuts: Vec<&str> = found.services.iter().map(|s| s.shortcut.as_str()).collect();
        assert_eq!((found.qty, shortcuts), (Some(25), vec!["x", "x2", "xfs"]));
        assert_eq!(suggest("25xf", &all).services[0].shortcut, "xfs");
        assert!(suggest("25", &all).services.is_empty());
    }

    #[test]
    fn options_share_a_card_in_priority_order() {
        let all = list();
        let cards = cards(&all);
        assert_eq!(cards.len(), 2);
        let names: Vec<&str> = cards[0].members.iter().map(|s| s.parts().1).collect();
        assert_eq!(names, ["A4", "A4 duplex", "FS"]);
    }

    #[test]
    fn a_line_can_change_size_and_sides() {
        let all = list();
        let buttons = variants("Xerox: A4", &all);
        let texts: Vec<&str> = buttons.iter().map(|b| b.text).collect();
        assert_eq!(texts, ["A4", "FS", "Duplex"]);
        assert_eq!(buttons[2].service.unwrap().name, "Xerox: A4 duplex");
    }
}
