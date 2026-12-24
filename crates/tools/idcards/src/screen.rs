use std::path::{Path, PathBuf};

use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_ui::widgets::{Status, drop_zone, file_row, primary_button, progress_row, secondary_button};
use egui::Ui;

use crate::aadhaar;
use crate::batch::{FileResult, Report};
use crate::cards::{self, BACK_PAGE_NAME, Kind};

/// The tabs; `None` is Aadhaar, which keeps vector quality.
const TABS: [(&str, Option<Kind>); 5] = [
    ("Aadhaar", None),
    ("Ayushman", Some(Kind::Ayushman)),
    ("E-Shram", Some(Kind::Eshram)),
    ("EPIC", Some(Kind::Epic)),
    ("Senior Citizen", Some(Kind::Senior)),
];

pub struct IdCardsScreen {
    kind: Option<Kind>,
    files: Vec<FileResult>,
    move_originals: bool,
    job: Option<JobHandle<Report>>,
    progress: (usize, usize),
    saved: Option<PathBuf>,
    message: Option<(Status, String)>,
}

impl Default for IdCardsScreen {
    fn default() -> Self {
        Self {
            kind: None,
            files: Vec::new(),
            move_originals: true,
            job: None,
            progress: (0, 0),
            saved: None,
            message: None,
        }
    }
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Where an image chosen in the app is kept.
fn saved_back_page() -> PathBuf {
    cw_core::data_dir().join("assets").join(BACK_PAGE_NAME)
}

/// Keeps a PNG copy, so the choice is remembered.
fn keep_back_page(from: &Path) -> Result<(), String> {
    let to = saved_back_page();
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    image::open(from)
        .and_then(|picture| picture.save(&to))
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
fn pick_image() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Image", &["png", "jpg", "jpeg"])
        .pick_file()
}

#[cfg(not(windows))]
fn pick_image() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn pick_pdfs() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .pick_files()
        .unwrap_or_default()
}

#[cfg(not(windows))]
fn pick_pdfs() -> Vec<PathBuf> {
    Vec::new()
}

/// Opens a file or folder with the program Windows uses for it.
fn open(path: &Path) {
    if cfg!(windows) {
        // Failure just means nothing opens; the path is shown on screen.
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
}

impl IdCardsScreen {
    fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        // A new batch starts once the last one has finished.
        let mut fresh = self.saved.is_some();
        for path in paths {
            if !is_pdf(&path) {
                continue;
            }
            if fresh {
                self.files.clear();
                self.saved = None;
                self.message = None;
                fresh = false;
            }
            if !self.files.iter().any(|f| f.path == path) {
                self.files.push(FileResult {
                    path,
                    ..FileResult::default()
                });
            }
        }
    }

    fn poll(&mut self) {
        while let Some(update) = self.job.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.job = None;
                    match result {
                        Ok(report) => self.finish(report),
                        Err(e) => self.message = Some((Status::Error, e.to_string())),
                    }
                }
            }
        }
    }

    fn clear(&mut self) {
        self.files.clear();
        self.saved = None;
        self.message = None;
    }

    fn finish(&mut self, report: Report) {
        let good = report.files.iter().filter(|f| f.ok).count();
        let failed = report.files.len() - good;
        self.message = Some(match &report.pdf {
            Some(_) => (
                if failed == 0 {
                    Status::Ok
                } else {
                    Status::Warn
                },
                format!(
                    "{good} card(s) on {} page(s), {failed} failed",
                    report.pages
                ),
            ),
            None => (Status::Error, "No card could be added".to_owned()),
        });
        // Two of the Python tools open the result themselves.
        if matches!(self.kind, Some(Kind::Ayushman | Kind::Epic))
            && let Some(pdf) = &report.pdf
        {
            open(pdf);
        }
        self.saved = report.pdf;
        self.files = report.files;
    }

    fn start(&mut self, ui: &Ui) {
        let files: Vec<PathBuf> = self.files.iter().map(|f| f.path.clone()).collect();
        let move_originals = self.move_originals;
        let ctx = ui.ctx().clone();
        self.progress = (0, files.len());
        self.saved = None;
        self.message = None;
        let kind = self.kind;
        self.job = Some(spawn(
            move |job| match kind {
                None => aadhaar::run(files, move_originals, job),
                Some(kind) => cards::run(kind, files, Some(saved_back_page()), move_originals, job),
            },
            move || ctx.request_repaint(),
        ));
    }

    fn show_tabs(&mut self, ui: &mut Ui, busy: bool) {
        let before = self.kind;
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                for (name, kind) in TABS {
                    ui.selectable_value(&mut self.kind, kind, name);
                }
            });
        });
        // A list made for one card type must not run as another.
        if self.kind != before {
            self.clear();
        }
        match self.kind {
            None => {
                ui.label("Name each PDF as its password, for example GLEN1998.pdf.");
            }
            Some(Kind::Ayushman) => {
                ui.horizontal(|ui| {
                    ui.label(if saved_back_page().is_file() {
                        "Back page image: saved."
                    } else {
                        "Two-page cards need the back page image (assets\\backpage.png)."
                    });
                    if secondary_button(ui, "Choose back page").clicked()
                        && let Some(file) = pick_image()
                        && let Err(e) = keep_back_page(&file)
                    {
                        self.message = Some((Status::Error, e));
                    }
                });
            }
            Some(_) => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        let busy = self.job.is_some();

        self.show_tabs(ui, busy);

        if !busy {
            let dropped: Vec<PathBuf> = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            });
            self.add(dropped);
            if drop_zone(ui, "Drop PDFs here, or click to choose").clicked() {
                self.add(pick_pdfs());
            }
        }

        ui.checkbox(
            &mut self.move_originals,
            "Move used PDFs to processed_cards",
        );

        if busy {
            if progress_row(ui, self.progress.0, self.progress.1)
                && let Some(job) = &self.job
            {
                job.cancel();
            }
        } else if !self.files.is_empty() {
            ui.horizontal(|ui| {
                if self.saved.is_none() && primary_button(ui, "Make A4 PDF").clicked() {
                    self.start(ui);
                }
                if let Some(pdf) = self.saved.clone() {
                    if primary_button(ui, "Open PDF").clicked() {
                        open(&pdf);
                    }
                    if secondary_button(ui, "Open folder").clicked()
                        && let Some(folder) = pdf.parent()
                    {
                        open(folder);
                    }
                }
                if secondary_button(ui, "Clear list").clicked() {
                    self.clear();
                }
            });
        }

        if let Some((status, text)) = &self.message {
            cw_ui::widgets::status_label(ui, *status, text);
        }
        if let Some(pdf) = &self.saved {
            ui.label(pdf.display().to_string());
        }

        for file in &self.files {
            let name = file
                .path
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            let status = if file.note.is_empty() || (file.ok && file.note == "Added") {
                Status::Ok
            } else if file.ok {
                Status::Warn
            } else {
                Status::Error
            };
            let note = if file.note.is_empty() {
                "Ready"
            } else {
                &file.note
            };
            file_row(ui, &name, status, note);
        }
    }
}
