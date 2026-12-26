//! Pick a picture, drag a box round the part wanted, check the result, save.

use std::path::PathBuf;
use std::sync::Arc;

use cw_core::files::{check_not_original, extension, stem};
use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::picture::{load, on_white};
use cw_ui::files::{dropped, pick_files, pick_save, waker};
use cw_ui::widgets::{Status, drop_zone, primary_button, secondary_button, status_label};
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use image::RgbImage;

use crate::output::{Kind, Selection, Spec, jpeg, region, render};

const KINDS: [&str; 7] = ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"];
/// Far more than any form needs, and quick to work on.
const LONGEST: u32 = 2000;
const VIEW: f32 = 340.0;

/// Starting values only; forms differ, so the user sets what theirs asks.
const DEFAULTS: [Spec; 3] = [
    Spec {
        width: 200,
        height: 230,
        min_kb: 20,
        max_kb: 50,
    },
    Spec {
        width: 140,
        height: 60,
        min_kb: 10,
        max_kb: 20,
    },
    Spec {
        width: 240,
        height: 240,
        min_kb: 20,
        max_kb: 50,
    },
];

/// The saved file and its picture on screen, or why there is none.
type Shown = std::result::Result<(Vec<u8>, TextureHandle), String>;

/// Everything the result depends on.
#[derive(Clone, Copy, PartialEq)]
struct Choice {
    kind: Kind,
    selection: Option<Selection>,
    strength: f32,
    spec: Spec,
}

struct Source {
    path: PathBuf,
    picture: Arc<RgbImage>,
    texture: TextureHandle,
}

struct Finished {
    data: Vec<u8>,
    preview: RgbImage,
}

/// What a tab keeps while another one is open.
#[derive(Default)]
struct Held {
    source: Option<Source>,
    selection: Option<Selection>,
    result: Option<(Choice, Shown)>,
}

pub struct FormsScreen {
    held: [Held; 3],
    kind: usize,
    specs: [Spec; 3],
    strength: f32,
    selection: Option<Selection>,
    drag_from: Option<egui::Pos2>,
    source: Option<Source>,
    loading: Option<JobHandle<(PathBuf, RgbImage)>>,
    working: Option<(JobHandle<Finished>, Choice)>,
    /// The latest result, the choice that made it and its picture on screen.
    result: Option<(Choice, Shown)>,
    message: Option<(Status, String)>,
}

impl Default for FormsScreen {
    fn default() -> Self {
        Self {
            held: Default::default(),
            kind: 1,
            specs: DEFAULTS,
            strength: 0.4,
            selection: None,
            drag_from: None,
            source: None,
            loading: None,
            working: None,
            result: None,
            message: None,
        }
    }
}

fn texture(ctx: &egui::Context, picture: &RgbImage) -> TextureHandle {
    let size = [picture.width() as usize, picture.height() as usize];
    let image = egui::ColorImage::from_rgb(size, picture.as_raw());
    ctx.load_texture("form", image, egui::TextureOptions::LINEAR)
}

impl FormsScreen {
    fn open(&mut self, path: PathBuf, ctx: &egui::Context) {
        if !KINDS.contains(&extension(&path).as_str()) {
            self.message = Some((Status::Warn, "That is not a picture".to_owned()));
            return;
        }
        self.message = None;
        self.loading = Some(spawn(
            move |_| {
                let data = std::fs::read(&path)?;
                let mut picture = load(&data)?.picture;
                if picture.width().max(picture.height()) > LONGEST {
                    picture = picture.thumbnail(LONGEST, LONGEST);
                }
                Ok((path, on_white(&picture)))
            },
            waker(ctx),
        ));
    }

    fn choice(&self) -> Choice {
        let kind = Kind::ALL[self.kind.min(2)];
        Choice {
            kind,
            selection: self.selection,
            strength: self.strength,
            spec: self.specs[self.kind.min(2)],
        }
    }

    fn set_source(&mut self, path: PathBuf, picture: RgbImage, ctx: &egui::Context) {
        self.source = Some(Source {
            path,
            texture: texture(ctx, &picture),
            picture: Arc::new(picture),
        });
        self.selection = None;
        self.result = None;
        self.working = None;
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Some(update) = self.loading.as_ref().and_then(JobHandle::try_next) {
            if let JobUpdate::Finished(result) = update {
                self.loading = None;
                match result {
                    Ok((path, picture)) => self.set_source(path, picture, ctx),
                    Err(e) => self.message = Some((Status::Error, e.to_string())),
                }
            }
        }
        while let Some((job, choice)) = &self.working {
            let choice = *choice;
            let Some(update) = job.try_next() else { break };
            if let JobUpdate::Finished(result) = update {
                self.working = None;
                let result = result
                    .map(|r| (r.data, texture(ctx, &r.preview)))
                    .map_err(|e| e.to_string());
                self.result = Some((choice, result));
            }
        }
    }

    /// Makes the result again whenever a choice has changed.
    fn refresh(&mut self, ctx: &egui::Context) {
        let choice = self.choice();
        let current = self.result.as_ref().is_some_and(|(c, _)| *c == choice);
        let Some(source) = &self.source else { return };
        if current || self.working.is_some() || self.drag_from.is_some() {
            return;
        }
        let picture = source.picture.clone();
        let job = spawn(
            move |_| {
                let out = render(
                    &picture,
                    choice.kind,
                    choice.selection,
                    choice.strength,
                    choice.spec,
                );
                let data = jpeg(&out, choice.kind == Kind::Thumb, choice.spec)?;
                // Show the saved file, so what is seen is what is uploaded.
                let preview = on_white(&load(&data)?.picture);
                Ok(Finished { data, preview })
            },
            waker(ctx),
        );
        self.working = Some((job, choice));
    }

    /// Puts this tab's picture away and takes out the other tab's.
    fn switch(&mut self, to: usize) {
        let from = self.kind.min(2);
        self.held[from] = Held {
            source: self.source.take(),
            selection: self.selection,
            result: self.result.take(),
        };
        let held = std::mem::take(&mut self.held[to.min(2)]);
        self.source = held.source;
        self.selection = held.selection;
        self.result = held.result;
        self.kind = to;
        self.working = None;
        self.drag_from = None;
        self.message = None;
    }

    fn show_options(&mut self, ui: &mut Ui) {
        let mut chosen = self.kind;
        // A picture still loading belongs to the tab that asked for it.
        ui.add_enabled_ui(self.loading.is_none(), |ui| {
            ui.horizontal(|ui| {
                for (index, kind) in Kind::ALL.into_iter().enumerate() {
                    ui.selectable_value(&mut chosen, index, kind.name());
                }
            });
        });
        if chosen != self.kind {
            self.switch(chosen);
        }
        let index = self.kind.min(2);
        let spec = &mut self.specs[index];
        ui.horizontal_wrapped(|ui| {
            ui.label("Width");
            ui.add(
                egui::DragValue::new(&mut spec.width)
                    .range(20..=2000)
                    .suffix(" px"),
            );
            ui.label("Height");
            ui.add(
                egui::DragValue::new(&mut spec.height)
                    .range(20..=2000)
                    .suffix(" px"),
            );
            ui.separator();
            ui.label("Size from");
            ui.add(
                egui::DragValue::new(&mut spec.min_kb)
                    .range(0..=2000)
                    .suffix(" KB"),
            );
            ui.label("to");
            ui.add(
                egui::DragValue::new(&mut spec.max_kb)
                    .range(5..=2000)
                    .suffix(" KB"),
            );
        });
        if Kind::ALL[index] != Kind::Photo {
            ui.add(egui::Slider::new(&mut self.strength, 0.0..=1.0).text("Whiten"));
        }
    }

    /// The original, with the box being used. Drag to draw a new one.
    fn show_original(&mut self, ui: &mut Ui) {
        let choice = self.choice();
        let Some(source) = &self.source else { return };
        let pixels = source.picture.dimensions();
        let (w, h) = (pixels.0 as f32, pixels.1 as f32);
        let size = vec2(w, h) * (VIEW / w.max(h));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        egui::Image::new((source.texture.id(), size)).paint_at(ui, rect);
        let at = |p: egui::Pos2| {
            pos2(
                ((p.x - rect.left()) / size.x).clamp(0.0, 1.0),
                ((p.y - rect.top()) / size.y).clamp(0.0, 1.0),
            )
        };
        if response.drag_started() {
            self.drag_from = ui.input(|i| i.pointer.press_origin()).map(at);
        }
        if let (Some(from), Some(to)) = (self.drag_from, response.interact_pointer_pos()) {
            let area = Rect::from_two_pos(from, at(to));
            if area.width() > 0.02 && area.height() > 0.02 {
                self.selection = Some([area.left(), area.top(), area.width(), area.height()]);
            }
        }
        if response.drag_stopped() {
            self.drag_from = None;
        }
        let [x, y, rw, rh] = region(choice.kind, self.selection, pixels, choice.spec);
        let used = Rect::from_min_size(
            rect.min + vec2(x as f32 / w * size.x, y as f32 / h * size.y),
            vec2(rw as f32 / w * size.x, rh as f32 / h * size.y),
        );
        for (colour, width) in [(Color32::BLACK, 3.0), (Color32::WHITE, 1.0)] {
            let stroke = Stroke::new(width, colour);
            ui.painter()
                .rect_stroke(used, 0.0, stroke, StrokeKind::Middle);
        }
    }

    fn save(&mut self) {
        let (Some(source), Some((choice, Ok((data, _))))) = (&self.source, &self.result) else {
            return;
        };
        let name = format!(
            "{} {}.jpg",
            stem(&source.path),
            choice.kind.name().to_lowercase()
        );
        let Some(to) = pick_save(&name, "JPG", "jpg") else {
            return;
        };
        let saved = check_not_original(&to, std::slice::from_ref(&source.path))
            .and_then(|()| Ok(std::fs::write(&to, data)?));
        match saved {
            // Done with this picture; the other tabs keep theirs.
            Ok(()) => {
                self.source = None;
                self.selection = None;
                self.result = None;
                self.message = None;
            }
            Err(e) => self.message = Some((Status::Error, format!("Could not save: {e}"))),
        }
    }

    fn show_result(&mut self, ui: &mut Ui) {
        let choice = self.choice();
        let mut save = false;
        ui.vertical(|ui| match &self.result {
            Some((made, Ok((data, preview)))) => {
                // Enlarged so it can be checked, but not so far that it blurs.
                let size = preview.resolution_vec2();
                let scale = (ui.available_width() / size.x).min(VIEW / size.y).min(3.0);
                ui.image((preview.id(), size * scale));
                ui.label(format!(
                    "{} x {} px, {:.1} KB",
                    made.spec.width,
                    made.spec.height,
                    data.len() as f32 / 1024.0
                ));
                ui.add_enabled_ui(*made == choice, |ui| {
                    save = primary_button(ui, "Save JPG").clicked();
                });
            }
            Some((_, Err(error))) => {
                status_label(ui, Status::Error, error);
            }
            None => {
                ui.spinner();
            }
        });
        if save {
            self.save();
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            self.show_controls(left, &ctx);
            if self.source.is_some() {
                self.show_result(right);
            }
        });
    }

    fn show_controls(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.show_options(ui);
        let mut files = dropped(ui);
        if self.source.is_none() {
            if drop_zone(ui, "Drop a picture here, or click to choose").clicked() {
                files.extend(pick_files("Pictures", &KINDS));
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, "Another picture").clicked() {
                    files.extend(pick_files("Pictures", &KINDS));
                }
                if secondary_button(ui, "Rotate").clicked()
                    && let Some(source) = self.source.take()
                {
                    let turned = image::imageops::rotate90(source.picture.as_ref());
                    self.set_source(source.path, turned, ctx);
                }
                if secondary_button(ui, "Whole picture").clicked() {
                    self.selection = None;
                }
                ui.weak("Drag a box round the part you want.");
            });
        }
        if let Some(path) = files.into_iter().next() {
            self.open(path, ctx);
        }
        self.refresh(ctx);
        self.show_original(ui);
        if let Some((status, text)) = &self.message {
            status_label(ui, *status, text);
        }
    }
}
