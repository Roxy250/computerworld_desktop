//! Database layout, one step per version. A released step is never edited.

pub const VERSION: i64 = 6;

/// Version 2: customers, applications, and a copy of every record kept before it is changed.
pub const SCHEMA_2: &str = "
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

pub const SCHEMA: &str = "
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

/// Version 3: categories, price rules, government fees, and the shop's services.
/// The caller commits.
pub const SCHEMA_3: &str = "
BEGIN;
ALTER TABLE sale_lines ADD COLUMN amount INTEGER;
ALTER TABLE sale_lines ADD COLUMN cost INTEGER NOT NULL DEFAULT 0;
CREATE TABLE services_3 (
    id INTEGER PRIMARY KEY, name TEXT NOT NULL, category TEXT NOT NULL DEFAULT 'Other',
    price INTEGER NOT NULL CHECK (price >= 0), rule TEXT NOT NULL DEFAULT '',
    cost INTEGER NOT NULL DEFAULT 0, shown INTEGER NOT NULL DEFAULT 1);
INSERT INTO services_3 (id, name, price, shown) SELECT id, name, price, shown FROM services;
DROP TABLE services;
ALTER TABLE services_3 RENAME TO services;
UPDATE services SET shown = 0 WHERE (name, price) IN (VALUES
    ('B/W print', 500), ('Colour print', 1000), ('Xerox', 200), ('Lamination', 3000), ('Scan', 1000));
CREATE TRIGGER services_old BEFORE UPDATE ON services BEGIN
    INSERT INTO changes VALUES (datetime('now', 'localtime'), 'service', old.id,
        json_object('name', old.name, 'category', old.category, 'price', old.price,
            'rule', old.rule, 'cost', old.cost, 'shown', old.shown)); END;
CREATE TRIGGER services_keep BEFORE DELETE ON services BEGIN SELECT RAISE(ABORT, 'records are kept'); END;
UPDATE meta SET value = '0' WHERE key = 'example_prices';
";

/// Version 4: a service can be deleted. It is only marked, so it can be restored.
pub const SCHEMA_4: &str = "
BEGIN;
ALTER TABLE services ADD COLUMN removed INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 4;
COMMIT;
";

/// Version 5: the UPI part of a sale paid partly in cash. Earlier sales keep it empty.
pub const SCHEMA_5: &str = "
BEGIN;
ALTER TABLE sales ADD COLUMN upi INTEGER;
CREATE TRIGGER sales_fixed_upi BEFORE UPDATE OF upi ON sales
    BEGIN SELECT RAISE(ABORT, 'sales cannot be edited'); END;
PRAGMA user_version = 5;
COMMIT;
";

/// Version 6: options, priority, shortcut and unit. The services that came with the
/// app are cleared (kept, marked 2), so the owner starts from their own file.
pub const SCHEMA_6: &str = "
BEGIN;
ALTER TABLE services ADD COLUMN priority INTEGER NOT NULL DEFAULT 0;
ALTER TABLE services ADD COLUMN shortcut TEXT NOT NULL DEFAULT '';
ALTER TABLE services ADD COLUMN unit TEXT NOT NULL DEFAULT '';
UPDATE services SET removed = 2;
DROP TRIGGER services_old;
CREATE TRIGGER services_old BEFORE UPDATE ON services BEGIN
    INSERT INTO changes VALUES (datetime('now', 'localtime'), 'service', old.id,
        json_object('name', old.name, 'category', old.category, 'price', old.price,
            'rule', old.rule, 'cost', old.cost, 'shown', old.shown,
            'priority', old.priority, 'shortcut', old.shortcut, 'unit', old.unit)); END;
PRAGMA user_version = 6;
COMMIT;
";
