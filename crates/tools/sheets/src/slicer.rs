//! The slicer screen: check the boxes on each scanned sheet, then save them all.

use std::path::PathBuf;
use std::sync::Arc;

use cw_core::AppError;
use cw_core::files::{extension, name, stem, write_new};
use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::picture::{load, on_white, whiten};
use cw_ui::files::{dropped, pick_files, pick_folder, waker};
use cw_ui::widgets::{
    Status, drop_zone, primary_button, progress_row, secondary_button, status_label,
};
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use image::RgbImage;

use crate::PICTURES;
use crate::crop::{cut, under};
use crate::detect::{Area, Found, detect};

const VIEW: (f32, f32) = (760.0, 420.0);

struct Scan {
    path: PathBuf,
    full: Arc<RgbImage>,
    found: Vec<Found>,
}

struct Shown {
    index: usize,
    texture: TextureHandle,
}

type Loaded = Vec<(PathBuf, std::result::Result<(RgbImage, Vec<Found>), String>)>;

pub struct SlicerScreen {
    scans: Vec<Scan>,
    selected: usize,
    shown: Option<Shown>,
    /// Dragging draws a signature box, not a photo box.
    draw_signature: bool,
    drag_from: Option<egui::Pos2>,
    photo_kb: usize,
    signature_kb: usize,
    white: bool,
    loading: Option<JobHandle<Loaded>>,
    saving: Option<JobHandle<String>>,
    progress: (usize, usize),
    message: Option<(Status, String)>,
}

impl Default for SlicerScreen {
    fn default() -> Self {
        Self {
            scans: Vec::new(),
            selected: 0,
            shown: None,
            draw_signature: false,
            drag_from: None,
            photo_kb: 80,
            signature_kb: 50,
            white: true,
            loading: None,
            saving: None,
            progress: (0, 1),
            message: None,
        }
    }
}

impl SlicerScreen {
    fn add(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        let paths: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| PICTURES.contains(&extension(p).as_str()))
            .filter(|p| !self.scans.iter().any(|s| &s.path == p))
            .collect();
        if paths.is_empty() {
            return;
        }
        self.message = None;
        self.progress = (0, paths.len());
        self.loading = Some(spawn(
            move |job| {
                let total = paths.len();
                let mut loaded = Vec::new();
                for (index, path) in paths.into_iter().enumerate() {
                    if job.is_cancelled() {
                        break;
                    }
                    let scan = std::fs::read(&path)
                        .map_err(AppError::from)
                        .and_then(|data| load(&data))
                        .map(|l| {
                            let picture = on_white(&l.picture);
                            let found = detect(&picture);
                            (picture, found)
                        })
                        .map_err(|e| e.to_string());
                    loaded.push((path, scan));
                    job.progress(index + 1, total);
                }
                Ok(loaded)
            },
            waker(ctx),
        ));
    }

    fn poll(&mut self) {
        while let Some(update) = self.loading.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.loading = None;
                    for (path, scan) in result.unwrap_or_default() {
                        match scan {
                            Ok((full, found)) => {
                                self.selected = self.scans.len();
                                self.scans.push(Scan {
                                    path,
                                    full: Arc::new(full),
                                    found,
                                });
                            }
                            Err(e) => {
                                self.message =
                                    Some((Status::Error, format!("{}: {e}", name(&path))));
                            }
                        }
                    }
                }
            }
        }
        while let Some(update) = self.saving.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.saving = None;
                    self.message = Some(match result {
                        Ok(text) => (Status::Ok, text),
                        Err(e) => (Status::Error, e.to_string()),
                    });
                }
            }
        }
    }

    fn save(&mut self, ctx: &egui::Context) {
        let Some(folder) = pick_folder() else { return };
        let scans: Vec<_> = self
            .scans
            .iter()
            .map(|s| (stem(&s.path), s.full.clone(), s.found.clone()))
            .collect();
        let limits = (self.photo_kb * 1024, self.signature_kb * 1024);
        let white = self.white;
        self.progress = (0, scans.len());
        self.message = None;
        self.saving = Some(spawn(
            move |job| {
                let total = scans.len();
                let mut saved = 0;
                for (index, (stem, full, found)) in scans.into_iter().enumerate() {
                    let (mut photos, mut signatures) = (0, 0);
                    for item in found {
                        if job.is_cancelled() {
                            return Err(AppError::Cancelled);
                        }
                        let mut picture = cut(&full, item.area);
                        let (label, number, limit) = if item.signature {
                            signatures += 1;
                            if white {
                                picture = whiten(&picture, 0.4, false);
                            }
                            ("sign", signatures, limits.1)
                        } else {
                            photos += 1;
                            ("photo", photos, limits.0)
                        };
                        let data = under(picture, limit)?;
                        write_new(&folder, &format!("{stem}_{label}_{number}.jpg"), &data)?;
                        saved += 1;
                    }
                    job.progress(index + 1, total);
                }
                Ok(format!("Saved {saved} files in {}", folder.display()))
            },
            waker(ctx),
        ));
    }

    fn show_sheet(&mut self, ui: &mut Ui) {
        let selected = self.selected;
        let Some(scan) = self.scans.get_mut(selected) else {
            return;
        };
        if self.shown.as_ref().is_none_or(|s| s.index != selected) {
            let small = image::DynamicImage::from(scan.full.as_ref().clone())
                .thumbnail(1600, 1600)
                .to_rgb8();
            let size = [small.width() as usize, small.height() as usize];
            let image = egui::ColorImage::from_rgb(size, small.as_raw());
            self.shown = Some(Shown {
                index: selected,
                texture: ui
                    .ctx()
                    .load_texture("scan", image, egui::TextureOptions::LINEAR),
            });
        }
        let Some(shown) = &self.shown else { return };
        let full = vec2(scan.full.width() as f32, scan.full.height() as f32);
        let width = ui.available_width().min(VIEW.0);
        let size = full * (width / full.x).min(VIEW.1 / full.y);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        egui::Image::new((shown.texture.id(), size)).paint_at(ui, rect);
        let on_screen = |a: Area| {
            Rect::from_min_size(
                rect.min + vec2(a[0] * size.x, a[1] * size.y),
                vec2(a[2] * size.x, a[3] * size.y),
            )
        };
        let at = |p: egui::Pos2| {
            pos2(
                ((p.x - rect.left()) / size.x).clamp(0.0, 1.0),
                ((p.y - rect.top()) / size.y).clamp(0.0, 1.0),
            )
        };
        if response.drag_started() {
            self.drag_from = ui.input(|i| i.pointer.press_origin()).map(at);
        }
        let dragged = match (self.drag_from, response.interact_pointer_pos()) {
            (Some(from), Some(to)) => Some(Rect::from_two_pos(from, at(to))),
            _ => None,
        };
        if response.drag_stopped() {
            self.drag_from = None;
            if let Some(a) = dragged
                && a.width() > 0.02
                && a.height() > 0.01
            {
                scan.found.push(Found {
                    area: [a.left(), a.top(), a.width(), a.height()],
                    signature: self.draw_signature,
                });
            }
        } else if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
            && let Some(index) = scan
                .found
                .iter()
                .rposition(|f| on_screen(f.area).contains(p))
        {
            scan.found.remove(index);
        }
        let mut boxes: Vec<(Rect, bool)> = scan
            .found
            .iter()
            .map(|f| (on_screen(f.area), f.signature))
            .collect();
        if let (Some(_), Some(a)) = (self.drag_from, dragged) {
            let area = [a.left(), a.top(), a.width(), a.height()];
            boxes.push((on_screen(area), self.draw_signature));
        }
        // Photos solid, signatures thin, each on black so it shows anywhere.
        for (used, signature) in boxes {
            let inner = if signature { 1.0 } else { 3.0 };
            for (colour, width) in [(Color32::BLACK, inner + 2.0), (Color32::WHITE, inner)] {
                let stroke = Stroke::new(width, colour);
                ui.painter()
                    .rect_stroke(used, 0.0, stroke, StrokeKind::Middle);
            }
        }
    }

    fn show_controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for index in 0..self.scans.len() {
                let label = name(&self.scans[index].path);
                ui.selectable_value(&mut self.selected, index, label);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Drag to add a");
            ui.selectable_value(&mut self.draw_signature, false, "photo");
            ui.selectable_value(&mut self.draw_signature, true, "signature");
            ui.weak("Click a box to remove it.");
        });
        ui.horizontal(|ui| {
            ui.label("Photo under");
            ui.add(
                egui::DragValue::new(&mut self.photo_kb)
                    .range(10..=2000)
                    .suffix(" KB"),
            );
            ui.label("Signature under");
            ui.add(
                egui::DragValue::new(&mut self.signature_kb)
                    .range(5..=2000)
                    .suffix(" KB"),
            );
            ui.checkbox(&mut self.white, "White signature background");
        });
    }

    fn show_actions(&mut self, ui: &mut Ui) {
        let count: usize = self.scans.iter().map(|s| s.found.len()).sum();
        ui.horizontal(|ui| {
            if count > 0 && primary_button(ui, &format!("Save {count} files")).clicked() {
                self.save(ui.ctx());
            }
            if secondary_button(ui, "Remove this sheet").clicked()
                && self.selected < self.scans.len()
            {
                self.scans.remove(self.selected);
                self.selected = self.selected.saturating_sub(1);
                self.shown = None;
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        let busy = self.loading.is_some() || self.saving.is_some();
        if !busy {
            let mut files = dropped(ui);
            if drop_zone(ui, "Drop scanned sheets here, or click to choose").clicked() {
                files.extend(pick_files("Pictures", &PICTURES));
            }
            self.add(files, ui.ctx());
        }
        if busy && progress_row(ui, self.progress.0, self.progress.1) {
            if let Some(job) = &self.loading {
                job.cancel();
            }
            if let Some(job) = &self.saving {
                job.cancel();
            }
        }
        if !self.scans.is_empty() {
            ui.add_enabled_ui(!busy, |ui| {
                self.show_controls(ui);
                self.show_actions(ui);
                self.show_sheet(ui);
            });
        }
        if let Some((status, text)) = &self.message {
            status_label(ui, *status, text);
        }
    }
}
