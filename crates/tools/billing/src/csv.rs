//! The price list as a CSV file: written for Excel, and read back into a plan of
//! what would be added or changed. Nothing is ever deleted by a file.

use cw_core::{AppError, Result};

use crate::money;
use crate::rule::Rule;
use crate::store::{Service, Store, fail};

/// An example to fill in, offered as a download. Nothing in it is in the app.
pub const SAMPLE: &str = include_str!("sample.csv");

const HEADER: [&str; 10] = [
    "id",
    "category",
    "card",
    "option",
    "priority",
    "shortcut",
    "my fee",
    "government fee",
    "unit",
    "shown",
];

#[derive(Debug, Default)]
pub struct Plan {
    pub add: Vec<Service>,
    /// As it is now, and as the file has it.
    pub change: Vec<(Service, Service)>,
    pub same: usize,
    /// Row number as Excel shows it, and what is wrong.
    pub wrong: Vec<(usize, String)>,
    /// Services the file does not mention. They stay.
    pub missing: Vec<(i64, String)>,
}

fn quoted(field: &str) -> String {
    if field.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// UTF-8 with a mark at the start, which Excel needs to read it as such.
pub fn export(services: &[Service]) -> String {
    let mut text = format!("\u{feff}{}\r\n", HEADER.join(","));
    for s in services {
        let (card, option) = s.parts();
        let row = [
            s.id.to_string(),
            quoted(&s.category),
            quoted(card),
            quoted(option),
            if s.priority > 0 {
                s.priority.to_string()
            } else {
                String::new()
            },
            quoted(&s.shortcut),
            quoted(&s.rule.text()),
            money::plain(s.cost),
            quoted(&s.unit),
            if s.shown { "yes" } else { "no" }.to_owned(),
        ];
        text += &row.join(",");
        text += "\r\n";
    }
    text
}

fn rows(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut in_quotes = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if in_quotes => in_quotes = false,
            '"' if field.is_empty() => in_quotes = true,
            ',' if !in_quotes => row.push(std::mem::take(&mut field)),
            '\n' if !in_quotes => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !in_quotes => {}
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn key(category: &str, name: &str) -> (String, String) {
    (category.to_lowercase(), name.to_lowercase())
}

/// One service from its cells, in `HEADER` order. The table on screen uses it too.
pub fn service(cells: [&str; 10]) -> std::result::Result<Service, String> {
    let [
        id,
        category,
        card,
        option,
        priority,
        shortcut,
        price,
        fee,
        unit,
        shown,
    ] = cells.map(str::trim);
    if card.is_empty() {
        return Err("No card name.".to_owned());
    }
    if card.contains(": ") {
        return Err(format!("{card}: a card name cannot hold \": \"."));
    }
    let name = if option.is_empty() {
        card.to_owned()
    } else {
        format!("{card}: {option}")
    };
    let number = |text: &str, what: &str| match text {
        "" => Ok(0),
        text => text
            .parse::<u32>()
            .map_err(|_| format!("{name}: {what} must be a whole number.")),
    };
    let rule = Rule::parse(price).ok_or_else(|| format!("{name}: fee \"{price}\" is not read."))?;
    let cost = match fee {
        "" | "0" => 0,
        fee => money::parse(fee)
            .ok_or_else(|| format!("{name}: government fee \"{fee}\" is not an amount."))?,
    };
    if shortcut.starts_with(|c: char| c.is_ascii_digit()) || shortcut.contains(char::is_whitespace)
    {
        return Err(format!(
            "{name}: a shortcut has no spaces and does not start with a number."
        ));
    }
    let shown = match shown.to_lowercase().as_str() {
        "" | "yes" | "true" | "1" => true,
        "no" | "false" | "0" => false,
        _ => return Err(format!("{name}: shown must be yes or no.")),
    };
    Ok(Service {
        id: i64::from(number(id, "id")?),
        category: if category.is_empty() {
            "Other".to_owned()
        } else {
            category.to_owned()
        },
        priority: number(priority, "priority")?,
        shortcut: shortcut.to_lowercase(),
        unit: unit.to_owned(),
        name,
        rule,
        cost,
        shown,
    })
}

/// What importing `data` would do. `deleted` holds the id, category and name of
/// deleted services. A row replaces the service with its id; without an id, the one
/// with the same category and name.
pub fn plan(data: &[u8], services: &[Service], deleted: &[(i64, String, String)]) -> Result<Plan> {
    let bad = |text: String| AppError::InvalidInput(text);
    let text = std::str::from_utf8(data)
        .map_err(|_| bad("In Excel, save the file as \"CSV UTF-8\" and try again.".to_owned()))?;
    let rows = rows(text);
    let head: Vec<String> = rows
        .first()
        .map(|r| r.iter().map(|c| c.trim().to_lowercase()).collect())
        .unwrap_or_default();
    let mut at = [0; 10];
    for (slot, wanted) in at.iter_mut().zip(HEADER) {
        *slot = head
            .iter()
            .position(|h| h == wanted)
            .ok_or_else(|| bad(format!("The first row must be: {}.", HEADER.join(", "))))?;
    }
    let mut plan = Plan::default();
    // Every service the file speaks of, and the names, ids and shortcuts it has used.
    let (mut ids, mut names) = (Vec::new(), Vec::new());
    let mut read: Vec<(usize, Service)> = Vec::new();
    for (index, row) in rows.iter().enumerate().skip(1) {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let number = index + 1;
        let mut new = match service(at.map(|i| row.get(i).map_or("", String::as_str))) {
            Ok(new) => new,
            Err(text) => {
                plan.wrong.push((number, text));
                continue;
            }
        };
        let found = key(&new.category, &new.name);
        let old = if new.id > 0 {
            services.iter().find(|s| s.id == new.id)
        } else {
            services.iter().find(|s| key(&s.category, &s.name) == found)
        };
        let gone = deleted
            .iter()
            .any(|(id, c, n)| *id == new.id || (new.id == 0 && key(c, n) == found));
        let wrong = if old.is_none() && gone {
            Some("was deleted. Restore it first.")
        } else if old.is_none() && new.id > 0 {
            Some("no service has this ID. Leave the ID empty to add it.")
        } else {
            new.id = old.map_or(0, |s| s.id);
            (names.contains(&found) || (new.id > 0 && ids.contains(&new.id)))
                .then_some("listed twice in the file.")
        };
        if let Some(wrong) = wrong {
            plan.wrong.push((number, format!("{}: {wrong}", new.name)));
            // Still mentioned, so not reported as missing.
            ids.extend(old.map(|s| s.id));
            continue;
        }
        names.push(found);
        ids.push(new.id);
        read.push((number, new));
    }
    plan.missing = services
        .iter()
        .filter(|s| !ids.contains(&s.id))
        .map(|s| (s.id, s.name.clone()))
        .collect();
    // A shortcut may belong to one service only, after the import.
    let mut taken: Vec<&str> = services
        .iter()
        .filter(|s| !read.iter().any(|r| r.1.id == s.id))
        .map(|s| s.shortcut.as_str())
        .filter(|k| !k.is_empty())
        .collect();
    let mut keep = Vec::new();
    for (number, new) in &read {
        if !new.shortcut.is_empty() && taken.contains(&new.shortcut.as_str()) {
            let text = format!("{}: shortcut \"{}\" is used twice.", new.name, new.shortcut);
            plan.wrong.push((*number, text));
            continue;
        }
        taken.push(&new.shortcut);
        keep.push(new.clone());
    }
    for new in keep {
        match services.iter().find(|s| s.id == new.id) {
            None => plan.add.push(new),
            Some(old) if old == &new => plan.same += 1,
            Some(old) => plan.change.push((old.clone(), new)),
        }
    }
    Ok(plan)
}

impl Store {
    /// Id, category and name of the deleted services.
    pub fn deleted_keys(&self) -> Result<Vec<(i64, String, String)>> {
        let mut query = self
            .db
            .prepare("SELECT id, category, name FROM services WHERE removed = 1")
            .map_err(fail)?;
        let rows = query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    /// All of these or none of them.
    pub fn save_all<'a>(&self, services: impl IntoIterator<Item = &'a Service>) -> Result<()> {
        let tx = self.db.unchecked_transaction().map_err(fail)?;
        for service in services {
            self.save_service(service)?;
        }
        tx.commit().map_err(fail)
    }

    pub fn import(&self, plan: &Plan) -> Result<()> {
        self.save_all(plan.add.iter().chain(plan.change.iter().map(|c| &c.1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_replace_instead_of_adding_twice() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        assert!(store.services().unwrap().is_empty());
        let first = plan(SAMPLE.as_bytes(), &[], &[]).unwrap();
        assert_eq!(
            (first.add.len(), first.wrong.len()),
            (4, 0),
            "{:?}",
            first.wrong
        );
        store.import(&first).unwrap();
        let services = store.services().unwrap();
        let file = export(&services);
        let again = plan(file.as_bytes(), &services, &[]).unwrap();
        assert_eq!((again.same, again.add.len(), again.change.len()), (4, 0, 0));
        // Renamed with its id: the same service. A repeated shortcut and a stray id are wrong.
        let renamed = file.replace("Example card", "PAN card")
            + ",Print,Poster,,,x,5,,,\r\n999,Print,Nothing,,,,5,,,\r\n";
        let found = plan(renamed.as_bytes(), &services, &[]).unwrap();
        assert_eq!(
            (found.change.len(), found.add.len(), found.wrong.len()),
            (1, 0, 2)
        );
        store.import(&found).unwrap();
        assert_eq!(store.services().unwrap().len(), 4);
        let header = HEADER.join(",");
        let none = plan(header.as_bytes(), &services, &[]).unwrap();
        assert_eq!(none.missing.len(), 4);
        assert!(plan(b"name,price\r\n", &services, &[]).is_err());
    }
}
