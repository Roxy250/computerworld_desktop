use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::{RgbImage, output, store};
use cw_printui::{Choice, PrintWindow};
use cw_ui::files::waker;
use cw_ui::widgets::{
    Status, drop_zone, file_row, primary_button, progress_row, secondary_button, status_label,
};
use egui::Ui;

use crate::aadhaar;
use crate::batch::{FileResult, Report, file_name};
use crate::cards::{self, BACK_PAGE_NAME, Kind};
use crate::output::{keep_back_page, pick_image, pick_pdfs, pick_save};

/// The tabs; `None` is Aadhaar, which keeps vector quality.
const TABS: [(&str, Option<Kind>); 5] = [
    ("Aadhaar", None),
    ("Ayushman", Some(Kind::Ayushman)),
    ("E-Shram", Some(Kind::Eshram)),
    ("EPIC", Some(Kind::Epic)),
    ("Senior Citizen", Some(Kind::Senior)),
];

const TIDY_EVERY: Duration = Duration::from_secs(60 * 60);

/// What to do with a sheet once it is built.
#[derive(Clone, Copy)]
enum Then {
    Preview,
    Print,
    Save,
}

struct Built {
    data: Arc<Vec<u8>>,
    name: String,
}

#[derive(Default)]
pub struct IdCardsScreen {
    kind: Option<Kind>,
    files: Vec<FileResult>,
    built: Option<Built>,
    /// Printed or saved, so the next file starts a new list.
    done: bool,
    building: Option<(JobHandle<Report>, Then)>,
    printing: Option<JobHandle<()>>,
    print_window: Option<PrintWindow>,
    progress: (usize, usize),
    previews: Vec<egui::TextureHandle>,
    message: Option<(Status, String)>,
    tidied: Option<(Instant, u16)>,
    /// Lets background jobs ask for a repaint.
    wake: Option<egui::Context>,
    /// Small picture of the kept back page.
    back_page: Option<egui::TextureHandle>,
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Where an image chosen in the app is kept.
fn saved_back_page() -> PathBuf {
    cw_core::data_dir().join("assets").join(BACK_PAGE_NAME)
}

fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|known| e.eq_ignore_ascii_case(known))
    })
}

fn texture(ctx: &egui::Context, picture: &RgbImage) -> egui::TextureHandle {
    let size = [picture.width() as usize, picture.height() as usize];
    let image = egui::ColorImage::from_rgb(size, picture.as_raw());
    ctx.load_texture("sheet_preview", image, egui::TextureOptions::LINEAR)
}

impl IdCardsScreen {
    /// Deletes kept sheets that are too old: at start, hourly and when the
    /// setting changes.
    pub fn tidy(&mut self, ctx: &egui::Context, keep_days: u16) {
        let due = self
            .tidied
            .is_none_or(|(at, days)| days != keep_days || at.elapsed() >= TIDY_EVERY);
        if due {
            store::purge(&store::folder(), keep_days, SystemTime::now());
            self.tidied = Some((Instant::now(), keep_days));
            ctx.request_repaint_after(TIDY_EVERY);
        }
    }

    fn clear(&mut self) {
        self.files.clear();
        self.built = None;
        self.previews.clear();
        self.done = false;
        self.message = None;
    }

    fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for path in paths.into_iter().filter(|p| is_pdf(p)) {
            if self.done {
                self.clear();
            }
            if !self.files.iter().any(|f| f.path == path) {
                // The sheet no longer matches the list.
                self.built = None;
                self.previews.clear();
                self.files.push(FileResult {
                    path,
                    ..FileResult::default()
                });
            }
        }
    }

    fn poll(&mut self, keep_days: u16) {
        while let Some((job, then)) = &self.building {
            let then = *then;
            let Some(update) = job.try_next() else { break };
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.building = None;
                    match result {
                        Ok(report) => self.built_report(report, then, keep_days),
                        Err(e) => self.message = Some((Status::Error, e.to_string())),
                    }
                }
            }
        }
        while let Some(update) = self.printing.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.printing = None;
                    self.message = Some(match result {
                        Ok(()) => (Status::Ok, "Sent to the printer".to_owned()),
                        Err(e) => (Status::Error, e.to_string()),
                    });
                }
            }
        }
    }

    fn built_report(&mut self, report: Report, then: Then, keep_days: u16) {
        let good = report.files.iter().filter(|f| f.ok).count();
        let failed = report.files.len() - good;
        self.files = report.files;
        self.previews = match &self.wake {
            Some(ctx) => report.previews.iter().map(|p| texture(ctx, p)).collect(),
            None => Vec::new(),
        };
        let Some(data) = report.pdf else {
            self.message = Some((Status::Error, "No card could be added".to_owned()));
            return;
        };
        self.built = Some(Built {
            data: Arc::new(data),
            // "Aadhaar 3 cards.pdf": says what is inside, with no customer's details.
            name: format!(
                "{} {good} {}.pdf",
                report.name.trim_end_matches(".pdf"),
                if good == 1 { "card" } else { "cards" }
            ),
        });
        if failed > 0 {
            // Never print part of a batch without the user saying so.
            self.message = Some((
                Status::Warn,
                format!("{failed} file(s) failed. Press the button again to use the other {good}."),
            ));
            return;
        }
        self.message = Some((
            Status::Ok,
            format!("{good} card(s) on {} page(s)", report.pages),
        ));
        self.finish(then, keep_days);
    }

    /// Prints or saves the built sheet.
    fn finish(&mut self, then: Then, keep_days: u16) {
        let Some(built) = &self.built else { return };
        let (data, name) = (built.data.clone(), built.name.clone());
        match then {
            Then::Preview => {}
            Then::Print => self.print(data, Some(name), keep_days),
            Then::Save => {
                let today = chrono::Local::now().format("%d-%b-%Y");
                let suggested = format!("{} {today}.pdf", name.trim_end_matches(".pdf"));
                if let Some(to) = pick_save(&suggested) {
                    self.message = Some(match std::fs::write(&to, data.as_ref()) {
                        Ok(()) => {
                            self.done = true;
                            (Status::Ok, format!("Saved {}", to.display()))
                        }
                        Err(e) => (Status::Error, format!("Could not save: {e}")),
                    });
                }
            }
        }
    }

    /// Opens the print window. `keep` is the name to keep a copy under.
    fn print(&mut self, data: Arc<Vec<u8>>, keep: Option<String>, keep_days: u16) {
        let keep = keep.filter(|_| keep_days > 0);
        self.print_window = Some(PrintWindow::new(data, keep));
    }

    fn show_print_window(&mut self, ctx: &egui::Context) {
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
        let Choice::Print(chosen) = choice else {
            return;
        };
        let data = window.data.clone();
        // Printing the same sheet again keeps no second copy.
        if !self.done
            && let Some(name) = &window.keep
            && let Err(e) = store::keep(&store::folder(), name, &data)
        {
            self.message = Some((Status::Warn, format!("Printing, but no copy kept: {e}")));
        }
        self.done = true;
        self.progress = (0, 1);
        self.printing = Some(spawn(
            move |job| output::print(&data, &chosen, "Computer World ID cards", job),
            waker(ctx),
        ));
    }

    fn build(&mut self, then: Then) {
        let files: Vec<PathBuf> = self.files.iter().map(|f| f.path.clone()).collect();
        let kind = self.kind;
        let ctx = self.wake.clone();
        self.progress = (0, files.len());
        self.message = None;
        let job = spawn(
            move |job| {
                let mut report = match kind {
                    None => aadhaar::run(files, job),
                    Some(kind) => cards::run(kind, files, Some(saved_back_page()), job),
                }?;
                if let Some(data) = &report.pdf {
                    report.previews = output::previews(data, 50.0)?;
                }
                Ok(report)
            },
            move || {
                if let Some(ctx) = &ctx {
                    ctx.request_repaint();
                }
            },
        );
        self.building = Some((job, then));
    }

    fn set_back_page(&mut self, file: &Path) {
        match keep_back_page(file, &saved_back_page()) {
            Ok(()) => {
                // A sheet built without it must be built again.
                self.built = None;
                self.previews.clear();
                self.back_page = None;
                self.message = Some((Status::Ok, "Back page saved".to_owned()));
            }
            Err(e) => self.message = Some((Status::Error, e)),
        }
    }

    fn show_back_page(&mut self, ui: &mut Ui) {
        if self.back_page.is_none()
            && let Ok(picture) = image::open(saved_back_page())
        {
            let small = picture.thumbnail(240, 150).to_rgb8();
            self.back_page = Some(texture(ui.ctx(), &small));
        }
        ui.horizontal(|ui| {
            match &self.back_page {
                Some(page) => {
                    ui.label("Back page:");
                    ui.image((page.id(), page.resolution_vec2() * 0.6));
                }
                None => {
                    ui.label("Two-page cards need the back page image (click or drop it).");
                }
            }
            if secondary_button(ui, "Choose back page").clicked()
                && let Some(file) = pick_image()
            {
                self.set_back_page(&file);
            }
        });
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
            Some(Kind::Ayushman) => self.show_back_page(ui),
            Some(_) => {}
        }
    }

    fn show_actions(&mut self, ui: &mut Ui, keep_days: u16) {
        let mut chosen = None;
        ui.horizontal(|ui| {
            if primary_button(ui, "Print").clicked() {
                chosen = Some(Then::Print);
            }
            if secondary_button(ui, "Preview").clicked() {
                chosen = Some(Then::Preview);
            }
            if secondary_button(ui, "Save PDF").clicked() {
                chosen = Some(Then::Save);
            }
            if secondary_button(ui, "Clear list").clicked() {
                self.clear();
            }
        });
        if let Some(then) = chosen {
            if self.built.is_some() {
                self.finish(then, keep_days);
            } else {
                self.build(then);
            }
        }
    }

    fn show_recent(&mut self, ui: &mut Ui, busy: bool) {
        let sheets = store::list(&store::folder());
        if sheets.is_empty() {
            return;
        }
        ui.separator();
        ui.strong("Recent prints");
        for sheet in sheets {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    if secondary_button(ui, "Print again").clicked() {
                        match std::fs::read(&sheet) {
                            Ok(data) => self.print(Arc::new(data), None, 0),
                            Err(e) => self.message = Some((Status::Error, e.to_string())),
                        }
                    }
                    if secondary_button(ui, "Delete").clicked()
                        && let Err(e) = std::fs::remove_file(&sheet)
                    {
                        self.message = Some((Status::Error, e.to_string()));
                    }
                });
                ui.label(file_name(&sheet).trim_end_matches(".pdf"));
            });
        }
    }

    pub fn show(&mut self, ui: &mut Ui, keep_days: u16) {
        self.wake = Some(ui.ctx().clone());
        self.poll(keep_days);
        self.show_print_window(ui.ctx());
        let busy = self.building.is_some() || self.printing.is_some();

        self.show_tabs(ui, busy);
        if !busy {
            let dropped: Vec<PathBuf> = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            });
            if self.kind == Some(Kind::Ayushman)
                && let Some(file) = dropped.iter().find(|p| is_picture(p))
            {
                self.set_back_page(file);
            }
            self.add(dropped);
            if drop_zone(ui, "Drop PDFs here, or click to choose").clicked() {
                self.add(pick_pdfs());
            }
        }

        if busy {
            if progress_row(ui, self.progress.0, self.progress.1) {
                if let Some((job, _)) = &self.building {
                    job.cancel();
                }
                if let Some(job) = &self.printing {
                    job.cancel();
                }
            }
        } else if !self.files.is_empty() {
            self.show_actions(ui, keep_days);
        }

        if let Some((status, text)) = &self.message {
            status_label(ui, *status, text);
        }
        if !self.previews.is_empty() {
            ui.horizontal(|ui| {
                for page in &self.previews {
                    ui.image((page.id(), page.resolution_vec2() * 0.8));
                }
            });
        }
        for file in &self.files {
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
            file_row(ui, &file_name(&file.path), status, note);
        }
        self.show_recent(ui, busy);
    }
}
