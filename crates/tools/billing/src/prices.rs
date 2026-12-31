//! The Price list page: a table edited in place.

use egui::{TextEdit, Ui};

use crate::Billing;
use crate::csv;
use crate::money;
use crate::store::Service;

/// Column titles and widths, in the order of the cells below.
const COLUMNS: [(&str, f32); 9] = [
    ("Category", 120.0),
    ("Card", 140.0),
    ("Option", 110.0),
    ("Priority", 40.0),
    ("Shortcut", 56.0),
    ("My fee", 170.0),
    ("Govt fee", 56.0),
    ("Unit", 80.0),
    ("Shown", 44.0),
];

#[derive(Default)]
pub struct Editor {
    /// Rows typed in but not saved: the id (0 for new) and the cells.
    edits: Vec<(i64, Row)>,
    search: String,
    /// The service whose Delete was pressed once.
    confirm: Option<i64>,
    show_deleted: bool,
}

impl Editor {
    /// After an import, typed rows could put old values back.
    pub(crate) fn edits_clear(&mut self) {
        self.edits.clear();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Row {
    cells: [String; 8],
    shown: bool,
}

impl Row {
    fn of(s: &Service) -> Self {
        let (card, option) = s.parts();
        let priority = if s.priority > 0 {
            s.priority.to_string()
        } else {
            String::new()
        };
        let fee = if s.cost > 0 {
            money::plain(s.cost)
        } else {
            String::new()
        };
        Self {
            cells: [
                s.category.clone(),
                card.to_owned(),
                option.to_owned(),
                priority,
                s.shortcut.clone(),
                s.rule.text(),
                fee,
                s.unit.clone(),
            ],
            shown: s.shown,
        }
    }

    fn read(&self, id: i64) -> Result<Service, String> {
        let [category, card, option, priority, shortcut, price, fee, unit] = &self.cells;
        let shown = if self.shown { "yes" } else { "no" };
        let id = if id > 0 {
            id.to_string()
        } else {
            String::new()
        };
        csv::service([
            &id, category, card, option, priority, shortcut, price, fee, unit, shown,
        ])
    }
}

/// One row of boxes; true when something in it was changed.
fn cells(ui: &mut Ui, row: &mut Row) -> bool {
    let mut changed = false;
    for (text, (_, width)) in row.cells.iter_mut().zip(COLUMNS) {
        // A grid squeezes a box to its narrowest unless its size is given.
        let size = [width, ui.spacing().interact_size.y];
        changed |= ui.add_sized(size, TextEdit::singleline(text)).changed();
    }
    changed | ui.checkbox(&mut row.shown, "").changed()
}

impl Billing {
    pub fn price_list(&mut self, ui: &mut Ui) {
        if !self.gate(ui) {
            return;
        }
        self.show_error(ui);
        if let Some(plan) = self.import.take() {
            self.import_check(ui, plan);
            return;
        }
        let mut save = false;
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.prices.search)
                    .hint_text("Search")
                    .desired_width(220.0),
            );
            if ui.button("New row").clicked() {
                let row = Row {
                    shown: true,
                    ..Row::default()
                };
                self.prices.edits.push((0, row));
            }
            let pending = !self.prices.edits.is_empty();
            ui.add_enabled_ui(pending, |ui| {
                save = ui.button("Save changes").clicked();
                if ui.button("Undo").clicked() {
                    self.prices.edits.clear();
                    self.error = None;
                }
            });
            ui.separator();
            self.csv_buttons(ui);
        });
        if let Some(note) = &self.note {
            ui.label(note);
        }
        ui.label(
            "Fee: 20  |  1=5, 21=4 (rate by quantity)  |  25 +5 (first, each extra)  |  \
             min 15=10, 30=20 (by minutes). The bill adds the government fee.",
        );
        if !self.removed.is_empty() {
            let text = format!("Show deleted ({})", self.removed.len());
            ui.checkbox(&mut self.prices.show_deleted, text);
        }
        // (id, delete or restore)
        let mut remove = None;
        egui::ScrollArea::horizontal().show(ui, |ui| self.table(ui, &mut remove));
        if save {
            self.save_edits();
        }
        if let Some((id, removed)) = remove
            && let Some(store) = &self.store
        {
            match store.set_removed(id, removed) {
                Ok(()) => {
                    // An edit left pending would save over a deleted service.
                    self.prices.edits.retain(|e| e.0 != id);
                    self.prices.confirm = None;
                    self.error = None;
                    self.reload();
                }
                Err(e) => self.report(&e),
            }
        }
    }

    fn table(&mut self, ui: &mut Ui, remove: &mut Option<(i64, bool)>) {
        let search = self.prices.search.to_lowercase();
        let prices = &mut self.prices;
        egui::Grid::new("price_table")
            .striped(true)
            .num_columns(11)
            .show(ui, |ui| {
                ui.strong("ID");
                for (title, _) in COLUMNS {
                    ui.strong(title);
                }
                ui.end_row();
                // New rows first, so they are seen.
                for (id, row) in &mut prices.edits {
                    if *id == 0 {
                        ui.label("new");
                        cells(ui, row);
                        ui.end_row();
                    }
                }
                for s in &self.services {
                    let text = format!("{} {} {}", s.id, s.name, s.category).to_lowercase();
                    if !search.split_whitespace().all(|w| text.contains(w)) {
                        continue;
                    }
                    let at = prices.edits.iter().position(|e| e.0 == s.id);
                    let mut row = match at.and_then(|i| prices.edits.get(i)) {
                        Some(edit) => edit.1.clone(),
                        None => Row::of(s),
                    };
                    ui.label(s.id.to_string());
                    let changed = cells(ui, &mut row);
                    if changed {
                        match at.and_then(|i| prices.edits.get_mut(i)) {
                            Some(edit) => edit.1 = row,
                            None => prices.edits.push((s.id, row)),
                        }
                    }
                    if prices.confirm != Some(s.id) {
                        if ui.button("Delete").clicked() {
                            prices.confirm = Some(s.id);
                        }
                    } else {
                        let red = ui.visuals().error_fg_color;
                        let sure = egui::RichText::new("Confirm").color(red);
                        if ui.button(sure).clicked() {
                            *remove = Some((s.id, true));
                        }
                    }
                    ui.end_row();
                }
                if prices.show_deleted {
                    for (id, name) in &self.removed {
                        ui.label(id.to_string());
                        ui.label("Deleted");
                        ui.label(name);
                        if ui.button("Restore").clicked() {
                            *remove = Some((*id, false));
                        }
                        ui.end_row();
                    }
                }
            });
    }

    /// Saves every changed row, or none if one of them is wrong.
    fn save_edits(&mut self) {
        let mut services = Vec::new();
        for (id, row) in &self.prices.edits {
            match row.read(*id) {
                Ok(service) => services.push(service),
                Err(message) => {
                    self.error = Some(message);
                    return;
                }
            }
        }
        // A shortcut may belong to one service only.
        let kept = self
            .services
            .iter()
            .filter(|s| !services.iter().any(|n| n.id == s.id));
        let mut taken: Vec<&str> = kept.map(|s| s.shortcut.as_str()).collect();
        for s in &services {
            if !s.shortcut.is_empty() && taken.contains(&s.shortcut.as_str()) {
                self.error = Some(format!("Shortcut \"{}\" is used twice.", s.shortcut));
                return;
            }
            taken.push(&s.shortcut);
        }
        let Some(store) = &self.store else { return };
        match store.save_all(&services) {
            Ok(()) => {
                self.prices.edits.clear();
                self.error = None;
                self.reload();
            }
            Err(e) => self.report(&e),
        }
    }
}
