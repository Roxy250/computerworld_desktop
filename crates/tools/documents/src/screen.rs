//! The family tree page: people on the left, the printed page on the right.

use std::path::PathBuf;
use std::sync::Arc;

use chrono::Local;
use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_core::{AppError, Result};
use cw_print::{RgbImage, output};
use cw_printui::{Choice, PrintWindow};
use cw_ui::files::{pick_files, pick_save, waker};
use cw_ui::preview;
use cw_ui::widgets::{Status, primary_button, secondary_button, status_label};
use egui::{TextureHandle, Ui};

use crate::fonts::Fonts;
use crate::model::{MAX_GENERATIONS, Node, Person, Tree};
use crate::render::{Options, PAPERS, THEMES, pdf};
use crate::words::Language;

const PREVIEW_DPI: f32 = 110.0;

struct Built {
    data: Vec<u8>,
    pages: Vec<RgbImage>,
}

enum Change {
    AddChild(Vec<usize>, bool),
    Remove(Vec<usize>),
}

#[derive(Default)]
pub struct TreeScreen {
    tree: Tree,
    options: Options,
    fonts: Option<Fonts>,
    /// Which tree (0 first, 1 mother's side) and the child positions.
    open: (usize, Vec<usize>),
    built_from: Option<(Tree, Options)>,
    building: Option<JobHandle<Built>>,
    data: Option<Arc<Vec<u8>>>,
    textures: Vec<TextureHandle>,
    printing: Option<JobHandle<()>>,
    print_window: Option<PrintWindow>,
    confirm_clear: bool,
    error: Option<String>,
}

fn today() -> chrono::NaiveDate {
    Local::now().date_naive()
}

fn line(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(label);
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(230.0),
    );
    ui.end_row();
}

fn person_fields(ui: &mut Ui, id: &str, person: &mut Person, options: &Options) {
    egui::Grid::new(id).num_columns(2).show(ui, |ui| {
        line(ui, "Name", &mut person.name, "English or ಕನ್ನಡ");
        line(ui, "DOB or age", &mut person.dob, "12/05/1980 or 45");
        ui.label("");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut person.female, false, "Male");
            ui.selectable_value(&mut person.female, true, "Female");
            ui.checkbox(&mut person.deceased, "Deceased");
        });
        ui.end_row();
        if person.deceased && options.ask_death {
            line(
                ui,
                "Death cert. No.",
                &mut person.death_certificate,
                "Not saved",
            );
        }
        if !person.deceased && options.ask_id {
            line(ui, "ID No.", &mut person.id_number, "Not saved");
        }
        line(ui, "Relation", &mut person.relation, "Automatic");
    });
}

impl TreeScreen {
    fn node(
        &mut self,
        ui: &mut Ui,
        side: usize,
        path: &mut Vec<usize>,
        change: &mut Option<Change>,
    ) {
        let two_sided = self.tree.two_sided;
        let options = self.options.clone();
        let open = self.open.0 == side && self.open.1 == *path;
        let root = if side == 0 {
            &mut self.tree.head
        } else {
            &mut self.tree.mother_side
        };
        let Some(node) = root.at_mut(path) else {
            return;
        };
        let name = match node.member.name.trim() {
            "" => "(no name)",
            n => n,
        };
        let mut label = format!("{}{name}", "      ".repeat(path.len()));
        if node.married && !node.spouse.name.trim().is_empty() {
            label = format!("{label}  +  {}", node.spouse.name.trim());
        }
        if ui.selectable_label(open, label).clicked() {
            self.open = (side, path.clone());
        }
        if open {
            ui.group(|ui| {
                // My parent's husband or wife is on the other side.
                let mine = two_sided && node.my_parent;
                ui.horizontal(|ui| {
                    if node.married && !mine && path.len() + 1 < MAX_GENERATIONS {
                        if secondary_button(ui, "+ Son").clicked() {
                            *change = Some(Change::AddChild(path.clone(), false));
                        }
                        if secondary_button(ui, "+ Daughter").clicked() {
                            *change = Some(Change::AddChild(path.clone(), true));
                        }
                    }
                    if !path.is_empty() && secondary_button(ui, "Remove").clicked() {
                        *change = Some(Change::Remove(path.clone()));
                    }
                });
                person_fields(ui, "member", &mut node.member, &options);
                if two_sided
                    && ui
                        .checkbox(&mut node.my_parent, "My father or mother")
                        .changed()
                {
                    ui.ctx().request_repaint();
                }
                if !mine {
                    ui.checkbox(&mut node.married, "Married");
                    if node.married {
                        ui.strong("Husband / wife");
                        person_fields(ui, "spouse", &mut node.spouse, &options);
                    }
                }
            });
        }
        let count = if node.married && !(two_sided && node.my_parent) {
            node.children.len()
        } else {
            0
        };
        for index in 0..count {
            path.push(index);
            self.node(ui, side, path, change);
            path.pop();
        }
    }

    fn people(&mut self, ui: &mut Ui) {
        let sides: &[&str] = if self.tree.two_sided {
            &[
                "Father's side (oldest first)",
                "Mother's side (oldest first)",
            ]
        } else {
            &["Family (head first)"]
        };
        if self.tree.two_sided {
            ui.strong("Me (centre)");
            person_fields(ui, "me", &mut self.tree.me, &self.options.clone());
        }
        for (side, title) in sides.iter().enumerate() {
            ui.separator();
            ui.strong(*title);
            let mut change = None;
            ui.push_id(side, |ui| self.node(ui, side, &mut Vec::new(), &mut change));
            let root = if side == 0 {
                &mut self.tree.head
            } else {
                &mut self.tree.mother_side
            };
            match change {
                Some(Change::AddChild(mut path, female)) => {
                    if let Some(node) = root.at_mut(&path) {
                        node.children.push(Node::child(female));
                        path.push(node.children.len() - 1);
                        self.open = (side, path);
                    }
                }
                Some(Change::Remove(mut path)) => {
                    if let Some(index) = path.pop()
                        && let Some(node) = root.at_mut(&path)
                        && index < node.children.len()
                    {
                        node.children.remove(index);
                        self.open = (side, path);
                    }
                }
                None => {}
            }
        }
    }

    fn choices(&mut self, ui: &mut Ui) {
        let o = &mut self.options;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("tree_paper")
                .selected_text(PAPERS[o.paper].0)
                .show_ui(ui, |ui| {
                    for (i, paper) in PAPERS.iter().enumerate() {
                        ui.selectable_value(&mut o.paper, i, paper.0);
                    }
                });
            egui::ComboBox::from_id_salt("tree_theme")
                .selected_text(THEMES[o.theme].0)
                .show_ui(ui, |ui| {
                    for (i, theme) in THEMES.iter().enumerate() {
                        ui.selectable_value(&mut o.theme, i, theme.0);
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut o.language, Language::English, "English");
            ui.selectable_value(&mut o.language, Language::Kannada, "ಕನ್ನಡ");
            ui.checkbox(&mut self.tree.two_sided, "Two-sided");
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut o.ask_id, "ID numbers");
            ui.checkbox(&mut o.ask_death, "Death cert. numbers");
            if o.ask_id || o.ask_death {
                ui.checkbox(&mut o.hide_digits, "Hide digits");
            }
        });
        egui::CollapsingHeader::new("Title and address").show(ui, |ui| {
            let t = &mut self.tree;
            egui::Grid::new("heading").num_columns(2).show(ui, |ui| {
                line(ui, "Title", &mut t.title, "FAMILY TREE");
                line(ui, "Subtitle", &mut t.subtitle, "Family name");
                line(ui, "House", &mut t.house, "Door no. and house name");
                line(ui, "Village", &mut t.village, "Village and Tq");
                line(ui, "Survey No.", &mut t.survey, "If any");
            });
        });
    }

    fn open_tree(&mut self) {
        let Some(file) = pick_files("Family tree", &["tree"]).into_iter().next() else {
            return;
        };
        let read: Result<Tree> = std::fs::read_to_string(&file)
            .map_err(AppError::Io)
            .and_then(|text| {
                toml::from_str(&text)
                    .map_err(|_| AppError::InvalidInput("This is not a saved family tree".into()))
            });
        match read {
            Ok(tree) => {
                self.tree = tree;
                self.open = (0, Vec::new());
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn save(&mut self, name: &str, label: &str, kind: &str, data: Result<Vec<u8>>) {
        let Some(to): Option<PathBuf> = pick_save(name, label, kind) else {
            return;
        };
        self.error = data
            .and_then(|d| std::fs::write(&to, d).map_err(AppError::Io))
            .err()
            .map(|e| e.to_string());
    }

    /// A saved PDF is a file on this PC, so it carries no ID numbers.
    fn save_pdf(&mut self) {
        let Some(fonts) = &self.fonts else { return };
        let options = Options {
            ask_id: false,
            ask_death: false,
            ..self.options.clone()
        };
        let data = pdf(&self.tree, &options, fonts, today());
        self.save("family_tree.pdf", "PDF", "pdf", data);
    }

    fn actions(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.data.is_some()
                && self.printing.is_none()
                && primary_button(ui, "Print").clicked()
                && let Some(data) = &self.data
            {
                // Not kept for reprinting: it may hold ID numbers.
                self.print_window = Some(PrintWindow::new(data.clone(), None));
            }
            if self.data.is_some() && secondary_button(ui, "Save PDF").clicked() {
                self.save_pdf();
            }
            if secondary_button(ui, "Save tree").clicked() {
                let data = toml::to_string(&self.tree)
                    .map(String::into_bytes)
                    .map_err(|e| AppError::InvalidInput(e.to_string()));
                self.save("family.tree", "Family tree", "tree", data);
            }
            if secondary_button(ui, "Open").clicked() {
                self.open_tree();
            }
            let clear = if self.confirm_clear {
                "Click again to clear"
            } else {
                "New"
            };
            if secondary_button(ui, clear).clicked() {
                if self.confirm_clear {
                    self.tree = Tree::default();
                    self.open = (0, Vec::new());
                }
                self.confirm_clear = !self.confirm_clear;
            }
        });
        if self.options.ask_id || self.options.ask_death {
            ui.weak("ID numbers are printed, but left out of saved files.");
        }
    }

    fn print_step(&mut self, ctx: &egui::Context) {
        while let Some(update) = self.printing.as_ref().and_then(JobHandle::try_next) {
            if let JobUpdate::Finished(result) = update {
                self.printing = None;
                self.error = result.err().map(|e| e.to_string());
            }
        }
        let Some(window) = &mut self.print_window else {
            return;
        };
        let choice = window.show(ctx);
        if matches!(choice, Choice::Open) {
            return;
        }
        let Some(window) = self.print_window.take() else {
            return;
        };
        if let Choice::Print(chosen) = choice {
            let data = window.data.clone();
            self.printing = Some(spawn(
                move |job| output::print(&data, &chosen, "Computer World family tree", job),
                waker(ctx),
            ));
        }
    }

    /// Builds the page in the background whenever something has changed.
    fn build_step(&mut self, ctx: &egui::Context) {
        while let Some(update) = self.building.as_ref().and_then(JobHandle::try_next) {
            if let JobUpdate::Finished(result) = update {
                self.building = None;
                match result {
                    Ok(built) => {
                        self.textures = built
                            .pages
                            .iter()
                            .map(|p| {
                                let size = [p.width() as usize, p.height() as usize];
                                let image = egui::ColorImage::from_rgb(size, p.as_raw());
                                ctx.load_texture("tree", image, egui::TextureOptions::LINEAR)
                            })
                            .collect();
                        self.data = Some(Arc::new(built.data));
                        self.error = None;
                    }
                    Err(e) => {
                        self.textures.clear();
                        self.data = None;
                        self.error = Some(e.to_string());
                    }
                }
            }
        }
        let now = (self.tree.clone(), self.options.clone());
        if self.building.is_some() || self.built_from.as_ref() == Some(&now) {
            return;
        }
        let Some(fonts) = self.fonts.clone() else {
            return;
        };
        let (tree, options) = now.clone();
        self.built_from = Some(now);
        self.building = Some(spawn(
            move |_| {
                let data = pdf(&tree, &options, &fonts, today())?;
                let pages = output::previews(&data, PREVIEW_DPI)?;
                Ok(Built { data, pages })
            },
            waker(ctx),
        ));
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if self.fonts.is_none() {
            match Fonts::load() {
                Ok(fonts) => self.fonts = Some(fonts),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        self.print_step(ui.ctx());
        self.build_step(ui.ctx());
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            self.actions(left);
            self.choices(left);
            self.people(left);
            if let Some(error) = &self.error {
                status_label(right, Status::Error, error);
            }
            if self.fonts.as_ref().is_some_and(|f| !f.has_kannada()) {
                status_label(right, Status::Error, "No Kannada font was found on this PC");
            }
            preview::pages(right, &self.textures);
        });
        // The next frame picks up anything just typed.
        if self.building.is_none()
            && self.built_from.as_ref() != Some(&(self.tree.clone(), self.options.clone()))
        {
            ui.ctx().request_repaint();
        }
    }
}
