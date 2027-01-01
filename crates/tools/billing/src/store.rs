//! All database access. Nothing here deletes a record, and saved sales cannot be edited.
//! Keeping it in one place lets one PC serve the others later.

use std::path::{Path, PathBuf};

use chrono::Local;
use cw_core::{AppError, Result, files};
use rusqlite::{Connection, OptionalExtension, params};

use crate::rule::Rule;
use crate::sale::Line;
use crate::schema::{SCHEMA, SCHEMA_2, SCHEMA_3, SCHEMA_4, SCHEMA_5, SCHEMA_6, VERSION};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Cash,
    Upi,
    /// Part by UPI (the paise given), the rest in cash.
    Split(i64),
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cash => "Cash",
            Self::Upi => "UPI",
            Self::Split(_) => "Cash + UPI",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// 0 for one not saved yet.
    pub id: i64,
    pub name: String,
    pub category: String,
    /// The shop's own fee.
    pub rule: Rule,
    /// Government fee per piece, added to the shop's fee on the bill.
    pub cost: i64,
    pub shown: bool,
    /// Order among the options of one card; 0 comes after the numbered ones.
    pub priority: u32,
    /// Typed after a quantity to add it; empty for none.
    pub shortcut: String,
    pub unit: String,
}

impl Default for Service {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            category: String::new(),
            rule: Rule::Flat(0),
            cost: 0,
            shown: true,
            priority: 0,
            shortcut: String::new(),
            unit: String::new(),
        }
    }
}

impl Service {
    /// What the customer pays: the shop's fee and the government's.
    pub fn charged(&self) -> Rule {
        self.rule.plus(self.cost)
    }

    /// Card and option; the name holds both as "Card: option".
    pub fn parts(&self) -> (&str, &str) {
        self.name
            .split_once(": ")
            .unwrap_or((self.name.as_str(), ""))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub id: i64,
    pub total: i64,
    pub method: String,
    pub cancelled: bool,
}

pub struct Store {
    pub(crate) db: Connection,
}

pub(crate) fn fail(e: rusqlite::Error) -> AppError {
    AppError::InvalidInput(format!("Billing records: {e}"))
}

pub(crate) fn now() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// All of it or nothing: a failure leaves the records at the old version. No services
/// come with the app; the owner brings them.
fn upgrade_3(db: &Connection) -> Result<()> {
    db.execute_batch(SCHEMA_3).map_err(fail)?;
    db.execute_batch("PRAGMA user_version = 3; COMMIT;")
        .map_err(fail)
}

impl Store {
    /// Creates the file on first use. A damaged or newer file is an error and is left alone.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let db = Connection::open(path).map_err(fail)?;
        db.execute_batch("PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;")
            .map_err(fail)?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(fail)?;
        if version > VERSION {
            return Err(AppError::InvalidInput(
                "These billing records were made by a newer version of the app.".to_owned(),
            ));
        }
        if version > 0 && version < VERSION {
            // A copy beside the records, in case the upgrade goes wrong.
            let copy = path.with_file_name(format!("billing before update {VERSION}.db"));
            if !copy.exists() {
                db.execute("VACUUM INTO ?1", [copy.to_string_lossy()])
                    .map_err(fail)?;
            }
        }
        if version == 0 {
            db.execute_batch(SCHEMA).map_err(fail)?;
        }
        if version < 2 {
            db.execute_batch(SCHEMA_2).map_err(fail)?;
        }
        if version < 3 {
            upgrade_3(&db)?;
        }
        if version < 4 {
            db.execute_batch(SCHEMA_4).map_err(fail)?;
        }
        if version < 5 {
            db.execute_batch(SCHEMA_5).map_err(fail)?;
        }
        if version < 6 {
            db.execute_batch(SCHEMA_6).map_err(fail)?;
        }
        Ok(Self { db })
    }

    pub fn services(&self) -> Result<Vec<Service>> {
        let mut query = self
            .db
            .prepare(
                "SELECT id, name, category, price, rule, cost, shown, priority, shortcut, unit
                 FROM services WHERE removed = 0 ORDER BY id",
            )
            .map_err(fail)?;
        let rows = query
            .query_map([], |r| {
                let price = r.get(3)?;
                let rule: String = r.get(4)?;
                Ok(Service {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    category: r.get(2)?,
                    rule: Rule::parse(&rule).unwrap_or(Rule::Flat(price)),
                    cost: r.get(5)?,
                    shown: r.get(6)?,
                    priority: r.get(7)?,
                    shortcut: r.get(8)?,
                    unit: r.get(9)?,
                })
            })
            .map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    /// Id and name of the deleted ones.
    pub fn removed_services(&self) -> Result<Vec<(i64, String)>> {
        let mut query = self
            .db
            .prepare("SELECT id, name FROM services WHERE removed = 1 ORDER BY name")
            .map_err(fail)?;
        let rows = query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    /// Deletes a service from the lists, or restores it. Past sales keep their lines.
    pub fn set_removed(&self, id: i64, removed: bool) -> Result<()> {
        self.db
            .execute(
                "UPDATE services SET removed = ?1 WHERE id = ?2",
                params![removed, id],
            )
            .map_err(fail)?;
        Ok(())
    }

    /// Names sold most often in the last 90 days.
    pub fn most_used(&self) -> Result<Vec<String>> {
        let mut query = self
            .db
            .prepare(
                "SELECT l.name FROM sales s JOIN sale_lines l ON l.sale_id = s.id
                 WHERE s.cancelled_at IS NULL AND s.at >= date('now', 'localtime', '-90 days')
                   AND l.name NOT IN ('Discount', 'Extra')
                 GROUP BY l.name ORDER BY COUNT(*) DESC LIMIT 18",
            )
            .map_err(fail)?;
        let rows = query.query_map([], |r| r.get(0)).map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    /// The local time and date for the side menu, as ("10:05 AM", "Fri 1 Jan 2027").
    pub fn clock(&self) -> Result<(String, String)> {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let [day, date, month, year, hour, minute] = self
            .db
            .query_row(
                "SELECT strftime('%w %d %m %Y %H %M', 'now', 'localtime')",
                [],
                |r| r.get::<_, String>(0),
            )
            .map_err(fail)?
            .split(' ')
            .map(|n| n.parse().unwrap_or(0))
            .collect::<Vec<usize>>()
            .try_into()
            .unwrap_or_default();
        let half = if hour < 12 { "AM" } else { "PM" };
        let time = format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1);
        let month = MONTHS.get(month.saturating_sub(1)).unwrap_or(&"");
        let date = format!("{} {date} {month} {year}", DAYS.get(day).unwrap_or(&""));
        Ok((time, date))
    }

    /// Names sold last, newest first.
    pub fn recent(&self) -> Result<Vec<String>> {
        let mut query = self
            .db
            .prepare(
                "SELECT l.name FROM sales s JOIN sale_lines l ON l.sale_id = s.id
                 WHERE s.cancelled_at IS NULL AND l.name NOT IN ('Discount', 'Extra')
                 GROUP BY l.name ORDER BY MAX(s.id) DESC LIMIT 18",
            )
            .map_err(fail)?;
        let rows = query.query_map([], |r| r.get(0)).map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    /// Adds a service (`id` 0) or changes one. Old sales keep their own name and price.
    pub fn save_service(&self, service: &Service) -> Result<()> {
        let name = service.name.trim();
        if name.is_empty() {
            return Err(AppError::InvalidInput("Enter a service name.".to_owned()));
        }
        let category = match service.category.trim() {
            "" => "Other",
            category => category,
        };
        let values = params![
            name,
            category,
            service.rule.headline(),
            service.rule.text(),
            service.cost,
            service.shown,
            service.priority,
            service.shortcut.trim(),
            service.unit.trim(),
        ];
        if service.id == 0 {
            self.db.execute(
                "INSERT INTO services
                 (name, category, price, rule, cost, shown, priority, shortcut, unit)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                values,
            )
        } else {
            self.db.execute(
                &format!(
                    "UPDATE services SET name = ?1, category = ?2, price = ?3, rule = ?4,
                     cost = ?5, shown = ?6, priority = ?7, shortcut = ?8, unit = ?9
                     WHERE id = {}",
                    service.id
                ),
                values,
            )
        }
        .map_err(fail)?;
        Ok(())
    }

    pub fn record(&mut self, lines: &[Line], method: Method) -> Result<i64> {
        if lines.is_empty() {
            return Err(AppError::InvalidInput("The sale is empty.".to_owned()));
        }
        let total: i64 = lines.iter().map(Line::total).sum();
        let upi = match method {
            Method::Cash => 0,
            Method::Upi => total,
            Method::Split(upi) if upi > 0 && upi < total => upi,
            Method::Split(_) => {
                return Err(AppError::InvalidInput(
                    "The UPI part must be less than the total.".to_owned(),
                ));
            }
        };
        let tx = self.db.transaction().map_err(fail)?;
        tx.execute(
            "INSERT INTO sales (at, method, total, upi) VALUES (?1, ?2, ?3, ?4)",
            params![now(), method.label(), total, upi],
        )
        .map_err(fail)?;
        let id = tx.last_insert_rowid();
        for line in lines {
            tx.execute(
                "INSERT INTO sale_lines (sale_id, name, price, qty, amount, cost)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    line.name,
                    line.price(),
                    line.qty,
                    line.total(),
                    line.cost
                ],
            )
            .map_err(fail)?;
            if let Some(application) = line.application {
                tx.execute(
                    "UPDATE applications SET paid = 1 WHERE id = ?1",
                    [application],
                )
                .map_err(fail)?;
                tx.execute("INSERT INTO sale_fees VALUES (?1, ?2)", [id, application])
                    .map_err(fail)?;
            }
        }
        tx.commit().map_err(fail)?;
        Ok(id)
    }

    /// Marks a sale cancelled. It stays on record, and any fee in it is unpaid again.
    pub fn cancel(&self, id: i64) -> Result<()> {
        let tx = self.db.unchecked_transaction().map_err(fail)?;
        let changed = tx
            .execute(
                "UPDATE sales SET cancelled_at = ?1 WHERE id = ?2 AND cancelled_at IS NULL",
                params![now(), id],
            )
            .map_err(fail)?;
        if changed == 1 {
            tx.execute(
                "UPDATE applications SET paid = 0 WHERE id IN
                 (SELECT application_id FROM sale_fees WHERE sale_id = ?1)",
                [id],
            )
            .map_err(fail)?;
        }
        tx.commit().map_err(fail)
    }

    pub fn last_sale(&self) -> Result<Option<Saved>> {
        self.db
            .query_row(
                "SELECT id, total, method, cancelled_at IS NOT NULL FROM sales
                 ORDER BY id DESC LIMIT 1",
                [],
                |r| {
                    Ok(Saved {
                        id: r.get(0)?,
                        total: r.get(1)?,
                        method: r.get(2)?,
                        cancelled: r.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(fail)
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        self.db
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(fail)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.db
            .execute(
                "INSERT INTO meta VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
                [key, value],
            )
            .map_err(fail)?;
        Ok(())
    }

    /// A complete copy under a new name in `folder`; earlier backups are never touched.
    pub fn backup(&self, folder: &Path, name: &str) -> Result<PathBuf> {
        if !folder.is_dir() {
            return Err(AppError::InvalidInput(
                "The backup folder was not found.".to_owned(),
            ));
        }
        let path = files::free_path(folder, name);
        self.db
            .execute("VACUUM INTO ?1", [path.to_string_lossy()])
            .map_err(fail)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cw-billing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn line() -> Line {
        Line {
            name: "Xerox".to_owned(),
            rule: Rule::Flat(200),
            qty: 3,
            custom: None,
            pages: 0,
            cost: 0,
            application: None,
        }
    }

    #[test]
    fn sales_survive_reopening_and_cannot_be_changed() {
        let dir = folder("keep");
        let path = dir.join("billing.db");
        let mut store = Store::open(&path).unwrap();
        let id = store.record(&[line()], Method::Upi).unwrap();
        for sql in [
            "DELETE FROM sales",
            "UPDATE sales SET total = 1",
            "DELETE FROM sale_lines",
            "UPDATE sale_lines SET qty = 1",
        ] {
            assert!(store.db.execute(sql, []).is_err(), "{sql}");
        }
        store.cancel(id).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        let saved = store.last_sale().unwrap().unwrap();
        assert_eq!((saved.total, saved.cancelled), (600, true));
        drop(store); // Windows cannot remove an open file.
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn version_one_records_are_copied_and_upgraded() {
        let dir = folder("upgrade");
        let path = dir.join("billing.db");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(SCHEMA).unwrap();
        old.execute(
            "INSERT INTO sales (at, method, total) VALUES ('x', 'Cash', 5)",
            [],
        )
        .unwrap();
        drop(old);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.last_sale().unwrap().unwrap().total, 5);
        assert!(dir.join("billing before update 6.db").exists());
        // Earlier services are cleared; the app brings none of its own.
        assert!(store.services().unwrap().is_empty());
        assert!(store.removed_services().unwrap().is_empty());
        let new = Service {
            name: "Scan".to_owned(),
            rule: Rule::Flat(1000),
            ..Service::default()
        };
        store.save_service(&new).unwrap();
        let services = store.services().unwrap();
        store.set_removed(services[0].id, true).unwrap();
        assert!(store.services().unwrap().is_empty());
        assert_eq!(store.removed_services().unwrap().len(), 1);
        store.set_removed(services[0].id, false).unwrap();
        assert_eq!(store.services().unwrap(), services);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn backups_never_replace_each_other() {
        let dir = folder("backup");
        let mut store = Store::open(&dir.join("billing.db")).unwrap();
        let first = store.backup(&dir, "copy.db").unwrap();
        store.record(&[line()], Method::Cash).unwrap();
        let second = store.backup(&dir, "copy.db").unwrap();
        assert_ne!(first, second);
        assert!(Store::open(&first).unwrap().last_sale().unwrap().is_none());
        assert!(Store::open(&second).unwrap().last_sale().unwrap().is_some());
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_and_newer_files_are_left_alone() {
        let dir = folder("damaged");
        let path = dir.join("billing.db");
        std::fs::write(&path, "not a database, but long enough to be checked").unwrap();
        assert!(Store::open(&path).is_err());
        assert!(std::fs::read_to_string(&path).unwrap().starts_with("not a"));
        let newer = dir.join("newer.db");
        Connection::open(&newer)
            .unwrap()
            .execute_batch("PRAGMA user_version = 9")
            .unwrap();
        assert!(Store::open(&newer).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
