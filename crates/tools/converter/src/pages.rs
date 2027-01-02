//! The "Merge and split" tab: every page of the added PDFs as a small picture,
//! to reorder, turn or remove, then save as one file or one file per page.

use std::path::PathBuf;
use std::sync::Arc;

use cw_core::files::{check_not_original, extension, name, stem, write_new};
use cw_core::jobs::{JobContext, JobHandle, JobUpdate, spawn};
use cw_core::{AppError, Result};
use cw_print::RgbImage;
use cw_print::pages::{PdfFile, Pick, build};
use cw_ui::files::{dropped, pick_files, pick_folder, pick_save, waker};
use cw_ui::tokens;
use cw_ui::widgets::{
    Status, drop_zone, primary_button, progress_row, secondary_button, status_label,
};
use egui::{TextureHandle, Ui, Vec2, vec2};

/// The longer side of a page picture.
const SIDE: f32 = tokens::BUTTON_HEIGHT * 4.0;

struct Card {
    pick: Pick,
    picture: TextureHandle,
}

/// A file read in the background, with a picture of each page.
struct Loaded {
    path: PathBuf,
    file: PdfFile,
    pictures: Vec<RgbImage>,
}

enum Done {
    Read(Vec<Loaded>, Vec<String>),
    /// How many pages had to be saved as pictures.
    Saved(usize),
}

enum Change {
    Earlier(usize),
    Later(usize),
    Turn(usize),
    Remove(usize),
}

#[derive(Default)]
pub struct PagesTool {
    paths: Vec<PathBuf>,
    files: Vec<Arc<PdfFile>>,
    cards: Vec<Card>,
    password: String,
    job: Option<JobHandle<Done>>,
    progress: (usize, usize),
    messages: Vec<(Status, String)>,
}

fn read(paths: &[PathBuf], password: &str, job: &JobContext) -> Result<Done> {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for (done, path) in paths.iter().enumerate() {
        job.progress(done, paths.len());
        let opened = std::fs::read(path)
            .map_err(AppError::from)
            .and_then(|bytes| PdfFile::open(bytes, password));
        let file = match opened {
            Ok(file) => file,
            Err(e) => {
                bad.push(format!("{}: {e}", name(path)));
                continue;
            }
        };
        let mut pictures = Vec::new();
        for page in 0..file.page_count() {
            if job.is_cancelled() {
                return Err(AppError::Cancelled);
            }
            // A page that cannot be drawn still gets a card, left blank.
            let blank = || RgbImage::from_pixel(70, 100, [255; 3].into());
            pictures.push(file.thumbnail(page, SIDE).unwrap_or_else(|_| blank()));
        }
        good.push(Loaded {
            path: path.clone(),
            file,
            pictures,
        });
    }
    Ok(Done::Read(good, bad))
}

/// One new file for each page.
fn split(
    files: &[Arc<PdfFile>],
    paths: &[PathBuf],
    picks: &[Pick],
    folder: &std::path::Path,
    job: &JobContext,
) -> Result<Done> {
    let mut pictures = 0;
    for (done, pick) in picks.iter().enumerate() {
        let (data, marked) = build(files, std::slice::from_ref(pick), job)?;
        let from = paths.get(pick.file).map(|p| stem(p)).unwrap_or_default();
        write_new(folder, &format!("{from} page {}.pdf", pick.page + 1), &data)?;
        pictures += marked;
        job.progress(done + 1, picks.len());
    }
    Ok(Done::Saved(pictures))
}

impl PagesTool {
    fn add(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        if paths.is_empty() {
            return;
        }
        self.messages.clear();
        let (good, bad): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| extension(p) == "pdf");
        if !bad.is_empty() {
            self.messages.push((
                Status::Warn,
                format!("{} file(s) not added: only PDF files", bad.len()),
            ));
        }
        let password = self.password.clone();
        self.progress = (0, good.len());
        self.job = Some(spawn(move |job| read(&good, &password, job), waker(ctx)));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Some(update) = self.job.as_ref().and_then(JobHandle::try_next) {
            let result = match update {
                JobUpdate::Progress { done, total } => {
                    self.progress = (done, total);
                    continue;
                }
                JobUpdate::Finished(result) => result,
            };
            self.job = None;
            match result {
                Ok(Done::Read(loaded, bad)) => {
                    for one in loaded {
                        self.take(one, ctx);
                    }
                    self.messages
                        .extend(bad.into_iter().map(|b| (Status::Error, b)));
                }
                Ok(Done::Saved(0)) => {}
                Ok(Done::Saved(pictures)) => self.messages.push((
                    Status::Warn,
                    format!(
                        "{pictures} page(s) with filled boxes or stamps were saved as pictures, \
                         so their text cannot be selected"
                    ),
                )),
                Err(e) => self.messages.push((Status::Error, e.to_string())),
            }
        }
    }

    fn take(&mut self, loaded: Loaded, ctx: &egui::Context) {
        let file = self.files.len();
        for (page, picture) in loaded.pictures.iter().enumerate() {
            let size = [picture.width() as usize, picture.height() as usize];
            let image = egui::ColorImage::from_rgb(size, picture.as_raw());
            self.cards.push(Card {
                pick: Pick {
                    file,
                    page,
                    turn: 0,
                },
                picture: ctx.load_texture("page", image, egui::TextureOptions::LINEAR),
            });
        }
        self.paths.push(loaded.path);
        self.files.push(Arc::new(loaded.file));
    }

    fn picks(&self) -> Vec<Pick> {
        self.cards.iter().map(|card| card.pick).collect()
    }

    fn save_one(&mut self, ctx: &egui::Context) {
        let Some(to) = pick_save("joined.pdf", "PDF", "pdf") else {
            return;
        };
        self.messages.clear();
        if let Err(e) = check_not_original(&to, &self.paths) {
            self.messages.push((Status::Error, e.to_string()));
            return;
        }
        let (files, picks) = (self.files.clone(), self.picks());
        self.progress = (0, picks.len());
        self.job = Some(spawn(
            move |job| {
                let (data, pictures) = build(&files, &picks, job)?;
                std::fs::write(&to, data)?;
                Ok(Done::Saved(pictures))
            },
            waker(ctx),
        ));
    }

    fn save_each(&mut self, ctx: &egui::Context) {
        let Some(folder) = pick_folder() else {
            return;
        };
        self.messages.clear();
        let (files, paths, picks) = (self.files.clone(), self.paths.clone(), self.picks());
        self.progress = (0, picks.len());
        self.job = Some(spawn(
            move |job| split(&files, &paths, &picks, &folder, job),
            waker(ctx),
        ));
    }

    fn apply(&mut self, change: Change) {
        match change {
            Change::Earlier(at) if at > 0 => self.cards.swap(at - 1, at),
            Change::Later(at) if at + 1 < self.cards.len() => self.cards.swap(at, at + 1),
            Change::Turn(at) => {
                if let Some(card) = self.cards.get_mut(at) {
                    card.pick.turn = (card.pick.turn + 1) % 4;
                }
            }
            Change::Remove(at) if at < self.cards.len() => {
                self.cards.remove(at);
            }
            _ => {}
        }
    }

    fn card(&self, ui: &mut Ui, at: usize, card: &Card) -> Option<Change> {
        let mut change = None;
        ui.group(|ui| {
            ui.vertical(|ui| {
                ui.set_width(SIDE * 1.5);
                let (cell, _) = ui.allocate_exact_size(Vec2::splat(SIDE), egui::Sense::hover());
                let shape = card.picture.resolution_vec2();
                let size = shape * (SIDE / shape.x.max(shape.y).max(1.0));
                let angle = f32::from(card.pick.turn) * std::f32::consts::FRAC_PI_2;
                egui::Image::new(&card.picture)
                    .rotate(angle, vec2(0.5, 0.5))
                    .paint_at(ui, egui::Rect::from_center_size(cell.center(), size));
                let from = self.paths.get(card.pick.file).map(|p| name(p));
                let from = from.unwrap_or_default();
                ui.add(egui::Label::new(format!("{}. {from}", at + 1)).truncate());
                ui.weak(format!("page {}", card.pick.page + 1));
                ui.horizontal(|ui| {
                    if ui.button("<").on_hover_text("Move earlier").clicked() {
                        change = Some(Change::Earlier(at));
                    }
                    if ui.button(">").on_hover_text("Move later").clicked() {
                        change = Some(Change::Later(at));
                    }
                    if ui.button("Turn").clicked() {
                        change = Some(Change::Turn(at));
                    }
                    if ui
                        .button("X")
                        .on_hover_text("Leave out this page")
                        .clicked()
                    {
                        change = Some(Change::Remove(at));
                    }
                });
            });
        });
        change
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());
        let busy = self.job.is_some();
        if !busy {
            ui.horizontal(|ui| {
                ui.label("Password, for locked files only");
                ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
            });
            self.add(dropped(ui), ui.ctx());
            if drop_zone(ui, "Drop PDF files here, or click to choose").clicked() {
                self.add(pick_files("PDF", &["pdf"]), ui.ctx());
            }
        }
        if self.job.is_some() {
            if progress_row(ui, self.progress.0, self.progress.1)
                && let Some(job) = &self.job
            {
                job.cancel();
            }
        } else if !self.files.is_empty() {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.cards.is_empty(), |ui| {
                    if primary_button(ui, "Save as one PDF").clicked() {
                        self.save_one(ui.ctx());
                    }
                    if secondary_button(ui, "Save each page").clicked() {
                        self.save_each(ui.ctx());
                    }
                });
                if secondary_button(ui, "Clear list").clicked() {
                    self.paths.clear();
                    self.files.clear();
                    self.cards.clear();
                    self.messages.clear();
                    self.password.clear();
                }
            });
        }
        for (status, text) in &self.messages {
            status_label(ui, *status, text);
        }
        let mut change = None;
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            // Rows are counted out here: a framed card does not wrap by itself.
            let width = SIDE * 1.5 + tokens::SPACE * 3.0;
            let per_row = ((ui.available_width() / width) as usize).max(1);
            for (row, cards) in self.cards.chunks(per_row).enumerate() {
                ui.horizontal(|ui| {
                    for (i, card) in cards.iter().enumerate() {
                        change = self.card(ui, row * per_row + i, card).or(change.take());
                    }
                });
            }
        });
        if let Some(change) = change {
            self.apply(change);
        }
    }
}
