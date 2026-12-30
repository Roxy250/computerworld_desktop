//! The price list as a CSV file: written for Excel, and read back into a plan of
//! what would be added or changed. Nothing is ever deleted by a file.

use cw_core::{AppError, Result};

use crate::money;
use crate::rule::Rule;
use crate::store::{Service, Store, fail};

const HEADER: [&str; 5] = ["category", "name", "price rule", "government fee", "shown"];

#[derive(Debug, Default)]
pub struct Plan {
    pub add: Vec<Service>,
    /// As it is now, and as the file has it.
    pub change: Vec<(Service, Service)>,
    pub same: usize,
    /// Row number as Excel shows it, and what is wrong.
    pub wrong: Vec<(usize, String)>,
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
        let row = [
            quoted(&s.category),
            quoted(&s.name),
            quoted(&s.rule.text()),
            money::plain(s.cost),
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

/// One row as a service, keeping the id of the one it replaces.
fn service(cells: [&str; 5], old: Option<&Service>) -> std::result::Result<Service, String> {
    let [category, name, price, fee, shown] = cells;
    if name.is_empty() {
        return Err("No name.".to_owned());
    }
    let rule =
        Rule::parse(price).ok_or_else(|| format!("{name}: price \"{price}\" is not read."))?;
    let cost = match fee {
        "" | "0" => 0,
        fee => {
            money::parse(fee).ok_or_else(|| format!("{name}: fee \"{fee}\" is not an amount."))?
        }
    };
    let shown = match shown.to_lowercase().as_str() {
        "" => old.is_none_or(|s| s.shown),
        "yes" | "true" | "1" => true,
        "no" | "false" | "0" => false,
        _ => return Err(format!("{name}: shown must be yes or no.")),
    };
    Ok(Service {
        id: old.map_or(0, |s| s.id),
        name: name.to_owned(),
        category: category.to_owned(),
        rule,
        cost,
        shown,
    })
}

/// What importing `data` would do. `deleted` holds the category and name of deleted services.
pub fn plan(data: &[u8], services: &[Service], deleted: &[(String, String)]) -> Result<Plan> {
    let bad = |text: &str| AppError::InvalidInput(text.to_owned());
    let text = std::str::from_utf8(data)
        .map_err(|_| bad("In Excel, save the file as \"CSV UTF-8\" and try again."))?;
    let rows = rows(text);
    let head: Vec<String> = rows
        .first()
        .map(|r| r.iter().map(|c| c.trim().to_lowercase()).collect())
        .unwrap_or_default();
    let mut at = [0; 5];
    for (slot, wanted) in at.iter_mut().zip(HEADER) {
        *slot = head.iter().position(|h| h == wanted).ok_or_else(|| {
            bad("The first row must be: category, name, price rule, government fee, shown.")
        })?;
    }
    let mut plan = Plan::default();
    let mut seen = Vec::new();
    for (index, row) in rows.iter().enumerate().skip(1) {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let number = index + 1;
        let mut cells = at.map(|i| row.get(i).map_or("", |c| c.trim()));
        if cells[0].is_empty() {
            cells[0] = "Other";
        }
        let found = key(cells[0], cells[1]);
        if seen.contains(&found) {
            let text = format!("{}: listed twice in the file.", cells[1]);
            plan.wrong.push((number, text));
            continue;
        }
        let old = services.iter().find(|s| key(&s.category, &s.name) == found);
        if old.is_none() && deleted.iter().any(|(c, n)| key(c, n) == found) {
            let text = format!("{}: was deleted. Restore it first.", cells[1]);
            plan.wrong.push((number, text));
            continue;
        }
        match (service(cells, old), old) {
            (Err(text), _) => plan.wrong.push((number, text)),
            (Ok(new), None) => plan.add.push(new),
            (Ok(new), Some(old)) if &new == old => plan.same += 1,
            (Ok(new), Some(old)) => plan.change.push((old.clone(), new)),
        }
        seen.push(found);
    }
    Ok(plan)
}

impl Store {
    /// Category and name of the deleted services.
    pub fn deleted_keys(&self) -> Result<Vec<(String, String)>> {
        let mut query = self
            .db
            .prepare("SELECT category, name FROM services WHERE removed = 1")
            .map_err(fail)?;
        let rows = query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    /// All of the plan or none of it.
    pub fn import(&self, plan: &Plan) -> Result<()> {
        let tx = self.db.unchecked_transaction().map_err(fail)?;
        for service in plan.add.iter().chain(plan.change.iter().map(|c| &c.1)) {
            self.save_service(service)?;
        }
        tx.commit().map_err(fail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_exported_reads_back_and_bad_rows_are_named() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let services = store.services().unwrap();
        let mut file = export(&services);
        let same = plan(file.as_bytes(), &services, &[]).unwrap();
        assert_eq!(
            (same.add.len(), same.change.len()),
            (0, 0),
            "{:?}",
            same.wrong
        );

        file +=
            "Print,\"New, \"\"big\"\"\",\"1=5, 21=4\",2,TRUE\r\n,Broken,abc,,\r\nPrint,Old,5,,\r\n";
        let deleted = [("Print".to_owned(), "Old".to_owned())];
        let changed = file.replacen(",yes\r\n", ",no\r\n", 1);
        let found = plan(changed.as_bytes(), &services, &deleted).unwrap();
        assert_eq!(
            (found.add.len(), found.change.len(), found.wrong.len()),
            (1, 1, 2)
        );
        assert_eq!(found.add[0].name, "New, \"big\"");
        store.import(&found).unwrap();
        assert_eq!(store.services().unwrap().len(), services.len() + 1);
        assert!(plan(b"name,price\r\n", &services, &[]).is_err());
    }
}
