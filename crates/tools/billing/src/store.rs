//! All database access. Nothing here deletes a record, and saved sales cannot be edited.
//! Keeping it in one place lets one PC serve the others later.

use std::path::{Path, PathBuf};

use chrono::Local;
use cw_core::{AppError, Result, files};
use rusqlite::{Connection, OptionalExtension, params};

use crate::sale::Line;

const VERSION: i64 = 2;

/// Version 2: customers, applications, and a copy of every record kept before it is changed.
const SCHEMA_2: &str = "
BEGIN;
CREATE TABLE customers (
    id INTEGER PRIMARY KEY, name TEXT NOT NULL, phone TEXT NOT NULL, village TEXT NOT NULL,
    note TEXT NOT NULL, added TEXT NOT NULL);
CREATE TABLE applications (
    id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customers(id),
    title TEXT NOT NULL, number TEXT NOT NULL, status TEXT NOT NULL, due TEXT,
    fee INTEGER NOT NULL, paid INTEGER NOT NULL, added TEXT NOT NULL);
CREATE TABLE changes (at TEXT NOT NULL, kind TEXT NOT NULL, row_id INTEGER NOT NULL, old TEXT NOT NULL);
CREATE INDEX sales_at ON sales(at);
CREATE TABLE sale_fees (sale_id INTEGER NOT NULL REFERENCES sales(id),
    application_id INTEGER NOT NULL REFERENCES applications(id));
CREATE TRIGGER fees_keep BEFORE DELETE ON sale_fees BEGIN SELECT RAISE(ABORT, 'records are kept'); END;
CREATE TRIGGER services_old BEFORE UPDATE ON services BEGIN
    INSERT INTO changes VALUES (datetime('now', 'localtime'), 'service', old.id,
        json_object('name', old.name, 'price', old.price, 'shown', old.shown)); END;
CREATE TRIGGER customers_old BEFORE UPDATE ON customers BEGIN
    INSERT INTO changes VALUES (datetime('now', 'localtime'), 'customer', old.id,
        json_object('name', old.name, 'phone', old.phone, 'village', old.village, 'note', old.note)); END;
CREATE TRIGGER applications_old BEFORE UPDATE ON applications BEGIN
    INSERT INTO changes VALUES (datetime('now', 'localtime'), 'application', old.id,
        json_object('customer', old.customer_id, 'title', old.title, 'number', old.number,
            'status', old.status, 'due', old.due, 'fee', old.fee, 'paid', old.paid)); END;
CREATE TRIGGER services_keep BEFORE DELETE ON services BEGIN SELECT RAISE(ABORT, 'records are kept'); END;
CREATE TRIGGER customers_keep BEFORE DELETE ON customers BEGIN SELECT RAISE(ABORT, 'records are kept'); END;
CREATE TRIGGER applications_keep BEFORE DELETE ON applications
    BEGIN SELECT RAISE(ABORT, 'records are kept'); END;
CREATE TRIGGER changes_keep BEFORE DELETE ON changes BEGIN SELECT RAISE(ABORT, 'records are kept'); END;
PRAGMA user_version = 2;
COMMIT;
";

const SCHEMA: &str = "
BEGIN;
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE services (
    id INTEGER PRIMARY KEY, name TEXT NOT NULL, price INTEGER NOT NULL CHECK (price > 0),
    shown INTEGER NOT NULL DEFAULT 1);
CREATE TABLE sales (
    id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL, method TEXT NOT NULL,
    total INTEGER NOT NULL, cancelled_at TEXT);
CREATE TABLE sale_lines (
    sale_id INTEGER NOT NULL REFERENCES sales(id), name TEXT NOT NULL,
    price INTEGER NOT NULL, qty INTEGER NOT NULL);
CREATE TRIGGER sales_keep BEFORE DELETE ON sales BEGIN SELECT RAISE(ABORT, 'sales are kept'); END;
CREATE TRIGGER sales_fixed BEFORE UPDATE OF id, at, method, total ON sales
    BEGIN SELECT RAISE(ABORT, 'sales cannot be edited'); END;
CREATE TRIGGER lines_keep BEFORE DELETE ON sale_lines BEGIN SELECT RAISE(ABORT, 'sales are kept'); END;
CREATE TRIGGER lines_fixed BEFORE UPDATE ON sale_lines
    BEGIN SELECT RAISE(ABORT, 'sales cannot be edited'); END;
INSERT INTO services (name, price) VALUES
    ('B/W print', 500), ('Colour print', 1000), ('Xerox', 200), ('Lamination', 3000), ('Scan', 1000);
INSERT INTO meta VALUES ('example_prices', '1');
PRAGMA user_version = 1;
COMMIT;
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Cash,
    Upi,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cash => "Cash",
            Self::Upi => "UPI",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub id: i64,
    pub name: String,
    pub price: i64,
    pub shown: bool,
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
        match version {
            0 => {
                db.execute_batch(SCHEMA).map_err(fail)?;
                db.execute_batch(SCHEMA_2).map_err(fail)?;
            }
            1 => {
                // A copy beside the records, in case the upgrade goes wrong.
                let copy = path.with_file_name("billing before update.db");
                if !copy.exists() {
                    db.execute("VACUUM INTO ?1", [copy.to_string_lossy()])
                        .map_err(fail)?;
                }
                db.execute_batch(SCHEMA_2).map_err(fail)?;
            }
            VERSION => {}
            _ => {
                return Err(AppError::InvalidInput(
                    "These billing records were made by a newer version of the app.".to_owned(),
                ));
            }
        }
        Ok(Self { db })
    }

    pub fn services(&self) -> Result<Vec<Service>> {
        let mut query = self
            .db
            .prepare("SELECT id, name, price, shown FROM services ORDER BY id")
            .map_err(fail)?;
        let rows = query
            .query_map([], |r| {
                Ok(Service {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    price: r.get(2)?,
                    shown: r.get(3)?,
                })
            })
            .map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    /// Adds a service (`id` none) or changes one. Old sales keep their own name and price.
    pub fn save_service(&self, id: Option<i64>, name: &str, price: i64, shown: bool) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::InvalidInput("Enter a service name.".to_owned()));
        }
        match id {
            Some(id) => self.db.execute(
                "UPDATE services SET name = ?1, price = ?2, shown = ?3 WHERE id = ?4",
                params![name, price, shown, id],
            ),
            None => self.db.execute(
                "INSERT INTO services (name, price, shown) VALUES (?1, ?2, ?3)",
                params![name, price, shown],
            ),
        }
        .map_err(fail)?;
        self.set("example_prices", "0")
    }

    pub fn record(&mut self, lines: &[Line], method: Method) -> Result<i64> {
        if lines.is_empty() {
            return Err(AppError::InvalidInput("The sale is empty.".to_owned()));
        }
        let total: i64 = lines.iter().map(Line::total).sum();
        let tx = self.db.transaction().map_err(fail)?;
        tx.execute(
            "INSERT INTO sales (at, method, total) VALUES (?1, ?2, ?3)",
            params![now(), method.label(), total],
        )
        .map_err(fail)?;
        let id = tx.last_insert_rowid();
        for line in lines {
            tx.execute(
                "INSERT INTO sale_lines VALUES (?1, ?2, ?3, ?4)",
                params![id, line.name, line.price, line.qty],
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
            price: 200,
            qty: 3,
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
        assert!(dir.join("billing before update.db").exists());
        store.save_service(Some(1), "Print", 700, true).unwrap();
        let kept: i64 = store
            .db
            .query_row("SELECT COUNT(*) FROM changes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kept, 1);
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
