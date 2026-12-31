//! Price list: the Export and Import buttons, and the check before importing.

use cw_ui::{files, tokens, widgets};
use egui::Ui;

use crate::Billing;
use crate::csv::{self, Plan};
use crate::money;
use crate::store::Service;

/// One line saying what a service holds.
fn summary(s: &Service) -> String {
    let fee = if s.cost > 0 {
        format!(", fee {}", money::rupees(s.cost))
    } else {
        String::new()
    };
    let hidden = if s.shown { "" } else { ", hidden" };
    let short = if s.shortcut.is_empty() {
        String::new()
    } else {
        format!(", shortcut {}", s.shortcut)
    };
    format!("{}{fee}{short}{hidden}", s.rule.text())
}

impl Billing {
    pub(crate) fn csv_buttons(&mut self, ui: &mut Ui) {
        if ui.button("Export CSV").clicked()
            && let Some(path) = files::pick_save("price list.csv", "CSV", "csv")
        {
            // Excel keeps a file open locked, which is the usual reason this fails.
            match std::fs::write(path, csv::export(&self.services)) {
                Ok(()) => self.error = None,
                Err(e) => self.report(&e.into()),
            }
        }
        if ui.button("Sample CSV").clicked()
            && let Some(path) = files::pick_save("sample price list.csv", "CSV", "csv")
        {
            let text = format!("\u{feff}{}", csv::SAMPLE);
            match std::fs::write(path, text) {
                Ok(()) => self.error = None,
                Err(e) => self.report(&e.into()),
            }
        }
        if ui.button("Import CSV").clicked()
            && let Some(path) = files::pick_files("CSV", &["csv"]).first()
        {
            let Some(store) = &self.store else { return };
            let read = std::fs::read(path)
                .map_err(Into::into)
                .and_then(|data| csv::plan(&data, &self.services, &store.deleted_keys()?));
            match read {
                Ok(plan) => {
                    self.import = Some(plan);
                    self.error = None;
                    self.note = None;
                }
                Err(e) => self.report(&e),
            }
        }
    }

    /// Shown in place of the list until the owner imports or cancels.
    pub(crate) fn import_check(&mut self, ui: &mut Ui, plan: Plan) {
        let count = plan.add.len() + plan.change.len();
        ui.strong(format!(
            "{} to add, {} to change, {} unchanged, {} wrong",
            plan.add.len(),
            plan.change.len(),
            plan.same,
            plan.wrong.len()
        ));
        if !plan.missing.is_empty() {
            let text = format!(
                "{} not in the file. They stay as they are.",
                plan.missing.len()
            );
            ui.label(text);
        }
        let (mut import, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(count > 0, |ui| {
                let text = format!("Import {count}");
                import = widgets::big_button(ui, &text, 160.0).clicked();
            });
            cancel = ui.button("Cancel").clicked();
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            if !plan.wrong.is_empty() {
                ui.add_space(tokens::SPACE);
                ui.strong("Wrong rows (left out)");
                for (row, text) in &plan.wrong {
                    let text = format!("Row {row}: {text}");
                    ui.colored_label(ui.visuals().error_fg_color, text);
                }
            }
            if !plan.change.is_empty() {
                ui.add_space(tokens::SPACE);
                ui.strong("Changes");
                for (old, new) in &plan.change {
                    ui.label(format!(
                        "{} ({}): was {}, becomes {}",
                        new.name,
                        new.category,
                        summary(old),
                        summary(new)
                    ));
                }
            }
            if !plan.missing.is_empty() {
                ui.add_space(tokens::SPACE);
                ui.strong("Not in the file (kept)");
                for (id, name) in &plan.missing {
                    ui.label(format!("ID {id}: {name}"));
                }
            }
            if !plan.add.is_empty() {
                ui.add_space(tokens::SPACE);
                ui.strong("New");
                for s in &plan.add {
                    ui.label(format!("{} ({}): {}", s.name, s.category, summary(s)));
                }
            }
        });
        if import && let Some(store) = &self.store {
            match store.import(&plan) {
                Ok(()) => {
                    self.error = None;
                    self.note = Some(format!(
                        "Imported: {} added, {} updated, {} not in the file.",
                        plan.add.len(),
                        plan.change.len(),
                        plan.missing.len()
                    ));
                    self.prices.edits_clear();
                    self.reload();
                }
                Err(e) => {
                    self.report(&e);
                    self.import = Some(plan);
                }
            }
        } else if !cancel {
            self.import = Some(plan);
        }
    }
}
