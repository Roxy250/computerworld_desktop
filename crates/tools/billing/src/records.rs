//! Customers, applications and one day's sales in the database. Nothing is deleted.

use chrono::NaiveDate;
use cw_core::{AppError, Result};
use rusqlite::params;

use crate::receipt::Receipt;
use crate::store::{Store, fail, now};

pub const STATUSES: [&str; 4] = ["Pending", "Submitted", "Done", "Delivered"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Customer {
    /// 0 for one not saved yet.
    pub id: i64,
    pub name: String,
    pub phone: String,
    pub village: String,
    pub note: String,
}

impl Customer {
    /// Every word typed must be somewhere in the name, phone or village.
    pub fn matches(&self, search: &str) -> bool {
        let all = format!("{} {} {}", self.name, self.phone, self.village).to_lowercase();
        search
            .to_lowercase()
            .split_whitespace()
            .all(|word| all.contains(word))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Application {
    /// 0 for one not saved yet.
    pub id: i64,
    pub customer_id: i64,
    pub title: String,
    pub number: String,
    pub status: String,
    pub due: Option<NaiveDate>,
    pub fee: i64,
    pub paid: bool,
}

impl Application {
    pub fn open(&self) -> bool {
        self.status != "Delivered"
    }

    pub fn overdue(&self, today: NaiveDate) -> bool {
        matches!(self.status.as_str(), "Pending" | "Submitted")
            && self.due.is_some_and(|d| d < today)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaySale {
    pub id: i64,
    pub time: String,
    pub items: String,
    pub method: String,
    pub total: i64,
    /// The part of the total paid by UPI.
    pub upi: i64,
    pub cancelled: bool,
}

/// One day; cancelled sales are listed but not counted.
#[derive(Debug, Default)]
pub struct Day {
    pub sales: Vec<DaySale>,
    pub cash: i64,
    pub upi: i64,
    /// Name, quantity and amount.
    pub services: Vec<(String, i64, i64)>,
    /// Government fees inside the totals.
    pub fees: i64,
}

impl Store {
    pub fn customers(&self) -> Result<Vec<Customer>> {
        let mut query = self
            .db
            .prepare(
                "SELECT id, name, phone, village, note FROM customers ORDER BY name COLLATE NOCASE",
            )
            .map_err(fail)?;
        let rows = query
            .query_map([], |r| {
                Ok(Customer {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    phone: r.get(2)?,
                    village: r.get(3)?,
                    note: r.get(4)?,
                })
            })
            .map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    pub fn save_customer(&self, c: &Customer) -> Result<i64> {
        let name = c.name.trim();
        if name.is_empty() {
            return Err(AppError::InvalidInput(
                "Enter the customer's name.".to_owned(),
            ));
        }
        let (phone, village, note) = (c.phone.trim(), c.village.trim(), c.note.trim());
        if c.id == 0 {
            self.db
                .execute(
                    "INSERT INTO customers (name, phone, village, note, added)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![name, phone, village, note, now()],
                )
                .map_err(fail)?;
            return Ok(self.db.last_insert_rowid());
        }
        self.db
            .execute(
                "UPDATE customers SET name = ?1, phone = ?2, village = ?3, note = ?4 WHERE id = ?5",
                params![name, phone, village, note, c.id],
            )
            .map_err(fail)?;
        Ok(c.id)
    }

    /// Nearest due date first, those without one last.
    pub fn applications(&self) -> Result<Vec<Application>> {
        let mut query = self
            .db
            .prepare(
                "SELECT id, customer_id, title, number, status, due, fee, paid FROM applications
                 ORDER BY due IS NULL, due, id DESC",
            )
            .map_err(fail)?;
        let rows = query
            .query_map([], |r| {
                let due: Option<String> = r.get(5)?;
                Ok(Application {
                    id: r.get(0)?,
                    customer_id: r.get(1)?,
                    title: r.get(2)?,
                    number: r.get(3)?,
                    status: r.get(4)?,
                    due: due.and_then(|d| d.parse().ok()),
                    fee: r.get(6)?,
                    paid: r.get(7)?,
                })
            })
            .map_err(fail)?;
        rows.collect::<rusqlite::Result<_>>().map_err(fail)
    }

    pub fn save_application(&self, a: &Application) -> Result<()> {
        if a.customer_id == 0 {
            return Err(AppError::InvalidInput("Choose the customer.".to_owned()));
        }
        if a.title.trim().is_empty() {
            return Err(AppError::InvalidInput(
                "Enter what the application is for.".to_owned(),
            ));
        }
        let due = a.due.map(|d| d.to_string());
        let values = params![
            a.customer_id,
            a.title.trim(),
            a.number.trim(),
            a.status,
            due,
            a.fee,
            a.paid
        ];
        if a.id == 0 {
            self.db.execute(
                &format!(
                    "INSERT INTO applications
                     (customer_id, title, number, status, due, fee, paid, added)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '{}')",
                    now()
                ),
                values,
            )
        } else {
            self.db.execute(
                &format!(
                    "UPDATE applications SET customer_id = ?1, title = ?2, number = ?3,
                     status = ?4, due = ?5, fee = ?6, paid = ?7 WHERE id = {}",
                    a.id
                ),
                values,
            )
        }
        .map_err(fail)?;
        Ok(())
    }

    /// A saved sale as it goes on a receipt.
    pub fn receipt(&self, id: i64) -> Result<Receipt> {
        let mut receipt = self
            .db
            .query_row(
                "SELECT substr(at, 1, 16), method, total,
                        COALESCE(upi, CASE method WHEN 'Cash' THEN 0 ELSE total END) FROM sales WHERE id = ?1",
                [id],
                |r| {
                    Ok(Receipt {
                        number: id,
                        at: r.get(0)?,
                        method: r.get(1)?,
                        total: r.get(2)?,
                        upi: r.get(3)?,
                        items: Vec::new(),
                    })
                },
            )
            .map_err(fail)?;
        let mut query = self
            .db
            .prepare(
                "SELECT name, qty, COALESCE(amount, qty * price) FROM sale_lines
                 WHERE sale_id = ?1 ORDER BY rowid",
            )
            .map_err(fail)?;
        let rows = query
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(fail)?;
        receipt.items = rows.collect::<rusqlite::Result<_>>().map_err(fail)?;
        Ok(receipt)
    }

    pub fn day(&self, date: NaiveDate) -> Result<Day> {
        let like = format!("{date}%");
        let mut day = Day::default();
        let mut query = self
            .db
            .prepare(
                "SELECT s.id, substr(s.at, 12, 5), s.method, s.total, s.cancelled_at IS NOT NULL,
                        group_concat(l.name || ' × ' || l.qty, ', '),
                        COALESCE(s.upi, CASE s.method WHEN 'Cash' THEN 0 ELSE s.total END)
                 FROM sales s JOIN sale_lines l ON l.sale_id = s.id
                 WHERE s.at LIKE ?1 GROUP BY s.id ORDER BY s.id DESC",
            )
            .map_err(fail)?;
        let rows = query
            .query_map([&like], |r| {
                Ok(DaySale {
                    id: r.get(0)?,
                    time: r.get(1)?,
                    method: r.get(2)?,
                    total: r.get(3)?,
                    cancelled: r.get(4)?,
                    items: r.get(5)?,
                    upi: r.get(6)?,
                })
            })
            .map_err(fail)?;
        for sale in rows {
            let sale = sale.map_err(fail)?;
            if !sale.cancelled {
                day.cash += sale.total - sale.upi;
                day.upi += sale.upi;
            }
            day.sales.push(sale);
        }
        let mut query = self
            .db
            .prepare(
                "SELECT l.name, SUM(l.qty), SUM(COALESCE(l.amount, l.qty * l.price)) FROM sales s
                 JOIN sale_lines l ON l.sale_id = s.id
                 WHERE s.at LIKE ?1 AND s.cancelled_at IS NULL GROUP BY l.name ORDER BY 3 DESC",
            )
            .map_err(fail)?;
        let rows = query
            .query_map([&like], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(fail)?;
        day.services = rows.collect::<rusqlite::Result<_>>().map_err(fail)?;
        day.fees = self
            .db
            .query_row(
                "SELECT COALESCE(SUM(l.cost * l.qty), 0) FROM sales s
                 JOIN sale_lines l ON l.sale_id = s.id
                 WHERE s.at LIKE ?1 AND s.cancelled_at IS NULL",
                [&like],
                |r| r.get(0),
            )
            .map_err(fail)?;
        Ok(day)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use chrono::Local;

    use super::*;
    use crate::sale::Line;
    use crate::store::Method;

    #[test]
    fn day_totals_leave_out_cancelled_sales() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let line = [Line {
            name: "Scan".to_owned(),
            rule: crate::rule::Rule::Flat(1000),
            qty: 2,
            custom: Some(1500),
            pages: 0,
            cost: 300,
            application: None,
        }];
        let first = store.record(&line, Method::Cash).unwrap();
        let receipt = store.receipt(first).unwrap();
        assert_eq!(receipt.items, vec![("Scan".to_owned(), 2, 1500)]);
        let wrong = store.record(&line, Method::Upi).unwrap();
        store.cancel(wrong).unwrap();
        let day = store.day(Local::now().date_naive()).unwrap();
        assert_eq!((day.cash, day.fees, day.sales.len()), (1500, 600, 2));
        assert_eq!(day.services, vec![("Scan".to_owned(), 2, 1500)]);
    }

    #[test]
    fn customers_and_applications_are_saved_and_changed() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let mut customer = Customer {
            name: "Test Person".to_owned(),
            village: "Somewhere".to_owned(),
            ..Customer::default()
        };
        customer.id = store.save_customer(&customer).unwrap();
        assert!(customer.matches("some test"));
        let mut application = Application {
            customer_id: customer.id,
            title: "Certificate".to_owned(),
            status: STATUSES[0].to_owned(),
            due: NaiveDate::from_ymd_opt(2020, 1, 1),
            ..Application::default()
        };
        store.save_application(&application).unwrap();
        application = store.applications().unwrap().remove(0);
        assert!(application.overdue(Local::now().date_naive()));
        application.status = STATUSES[3].to_owned();
        store.save_application(&application).unwrap();
        assert!(!store.applications().unwrap()[0].open());
        let mut store = store;
        let mut sale = crate::sale::Sale::default();
        sale.add_fee("Certificate", 5000, application.id);
        let id = store.record(&sale.lines, Method::Cash).unwrap();
        assert!(store.applications().unwrap()[0].paid);
        store.cancel(id).unwrap();
        assert!(!store.applications().unwrap()[0].paid);
        assert!(store.db.execute("DELETE FROM customers", []).is_err());
    }

    #[test]
    fn a_part_payment_counts_in_both_and_old_sales_keep_their_way() {
        let store = &mut Store::open(Path::new(":memory:")).unwrap();
        let mut sale = crate::sale::Sale::default();
        sale.add("Scan", &crate::rule::Rule::Flat(10300), 0);
        store.record(&sale.lines, Method::Split(300)).unwrap();
        assert!(store.record(&sale.lines, Method::Split(10300)).is_err());
        store
            .db
            .execute_batch(
                "INSERT INTO sales (at, method, total) SELECT at, 'UPI', 500 FROM sales;
                 INSERT INTO sale_lines (sale_id, name, price, qty) VALUES (2, 'Old', 500, 1);",
            )
            .unwrap();
        let day = store.day(chrono::Local::now().date_naive()).unwrap();
        assert_eq!((day.cash, day.upi), (10000, 800));
        assert_eq!(store.receipt(1).unwrap().upi, 300);
    }
}
