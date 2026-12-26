//! Photo sheets: add photos, choose a style, print or save.

use std::path::PathBuf;
use std::sync::Arc;

use cw_core::files::{check_not_original, extension, name, natural_order};
use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::{output, store};
use cw_printui::{Choice, PrintWindow};
use cw_ui::files::{dropped, pick_files, pick_save, waker};
use cw_ui::widgets::{
    Status, drop_zone, primary_button, progress_row, secondary_button, status_label,
};
use egui::{TextureHandle, Ui};
use image::RgbImage;

use crate::PICTURES;
use crate::build::{Options, Style, build};

/// The sheet and small pictures of its first pages.
type Built = (Vec<u8>, Vec<RgbImage>);

#[derive(Clone, Copy)]
enum Then {
    Preview,
    Print,
    Save,
}

#[derive(Default)]
pub struct SheetsScreen {
    options: Options,
    photos: Vec<(PathBuf, u32)>,
    building: Option<(JobHandle<Built>, Then)>,
    printing: Option<JobHandle<()>>,
    print_window: Option<PrintWindow>,
    progress: (usize, usize),
    previews: Vec<TextureHandle>,
    message: Option<(Status, String)>,
    /// Something changed, so the preview must be made again.
    stale: bool,
}

impl SheetsScreen {
    fn add(&mut self, paths: Vec<PathBuf>) {
        let mut paths: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| PICTURES.contains(&extension(p).as_str()))
            .filter(|p| !self.photos.iter().any(|(old, _)| old == p))
            .collect();
        if paths.is_empty() {
            return;
        }
        paths.sort_by(|a, b| natural_order(&name(a), &name(b)));
        self.photos.extend(paths.into_iter().map(|p| (p, 1)));
        self.changed();
    }

    fn changed(&mut self) {
        self.message = None;
        // A preview still being made is out of date.
        if matches!(self.building, Some((_, Then::Preview))) {
            self.building = None;
        }
        self.stale = !self.photos.is_empty();
        if self.photos.is_empty() {
            self.previews.clear();
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Some((job, then)) = &self.building {
            let then = *then;
            let Some(update) = job.try_next() else { break };
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.building = None;
                    match result {
                        Ok(built) => self.finish(built, then, ctx),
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

    fn finish(&mut self, built: Built, then: Then, ctx: &egui::Context) {
        let (data, previews) = built;
        self.previews = previews
            .iter()
            .map(|p| {
                let size = [p.width() as usize, p.height() as usize];
                let image = egui::ColorImage::from_rgb(size, p.as_raw());
                ctx.load_texture("sheet", image, egui::TextureOptions::LINEAR)
            })
            .collect();
        match then {
            Then::Preview => {}
            Then::Save => {
                let Some(to) = pick_save("photo_sheet.pdf", "PDF", "pdf") else {
                    return;
                };
                let mut originals: Vec<PathBuf> = self.photos.iter().map(|p| p.0.clone()).collect();
                originals.extend(self.options.background.clone());
                let saved = check_not_original(&to, &originals)
                    .and_then(|()| Ok(std::fs::write(&to, &data)?));
                self.message = Some(match saved {
                    Ok(()) => (Status::Ok, format!("Saved {}", to.display())),
                    Err(e) => (Status::Error, format!("Could not save: {e}")),
                });
            }
            Then::Print => {
                self.print_window = Some(PrintWindow::new(
                    Arc::new(data),
                    Some("Photo sheet.pdf".to_owned()),
                ));
            }
        }
    }

    fn show_print_window(&mut self, ctx: &egui::Context, keep_days: u16) {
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
        // Kept with the passport sheets, so it shows under Recent prints.
        if keep_days > 0
            && let Some(name) = &window.keep
            && let Err(e) = store::keep(&store::folder().join("photos"), name, &data)
        {
            self.message = Some((Status::Warn, format!("No copy kept: {e}")));
        }
        self.progress = (0, 1);
        self.printing = Some(spawn(
            move |job| output::print(&data, &chosen, "Computer World photos", job),
            waker(ctx),
        ));
    }

    fn show_options(&mut self, ui: &mut Ui) {
        let before = self.options.clone();
        let o = &mut self.options;
        ui.horizontal_wrapped(|ui| {
            for style in Style::ALL {
                ui.selectable_value(&mut o.style, style, style.name());
            }
        });
        fn mm(value: &mut f32) -> egui::DragValue<'_> {
            egui::DragValue::new(value)
                .range(10.0..=190.0)
                .speed(0.5)
                .max_decimals(1)
                .suffix(" mm")
        }
        ui.horizontal_wrapped(|ui| match o.style {
            Style::Grid => {
                ui.label("Photo");
                ui.add(mm(&mut o.grid.0));
                ui.label("x");
                ui.add(mm(&mut o.grid.1));
                ui.label("Total");
                ui.add(egui::DragValue::new(&mut o.total).range(1..=600));
                ui.checkbox(&mut o.crop, "Crop to fill");
            }
            Style::Six => {
                ui.selectable_value(&mut o.wide, false, "2:3 (60 x 90 mm)");
                ui.selectable_value(&mut o.wide, true, "Wide (73 x 85 mm)");
                if secondary_button(ui, "Background").clicked()
                    && let Some(file) = pick_files("Pictures", &PICTURES).into_iter().next()
                {
                    o.background = Some(file);
                }
                if let Some(file) = &o.background {
                    ui.label(name(file));
                    if secondary_button(ui, "No background").clicked() {
                        o.background = None;
                    }
                }
            }
            Style::Polaroid => {
                ui.label("9 cards a page, with cut marks. Wide photos are turned.");
            }
            Style::Stickers => {
                ui.label("Width");
                ui.add(mm(&mut o.width));
                ui.label("Gap");
                ui.add(
                    egui::DragValue::new(&mut o.gap)
                        .range(0.0..=20.0)
                        .suffix(" mm"),
                );
            }
        });
        if self.options != before {
            self.changed();
        }
    }

    fn show_list(&mut self, ui: &mut Ui) {
        let copies = self.options.style != Style::Grid;
        let (mut remove, mut edited) = (None, false);
        egui::ScrollArea::vertical()
            .id_salt("sheet_photos")
            .max_height(200.0)
            .show(ui, |ui| {
                for (index, (path, count)) in self.photos.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if secondary_button(ui, "Remove").clicked() {
                            remove = Some(index);
                        }
                        if copies {
                            let drag = egui::DragValue::new(count).range(1..=100).suffix(" copies");
                            edited |= ui.add(drag).changed();
                        }
                        ui.label(name(path));
                    });
                }
            });
        if let Some(index) = remove {
            self.photos.remove(index);
            edited = true;
        }
        if edited {
            self.changed();
        }
    }

    fn show_actions(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        ui.horizontal(|ui| {
            if primary_button(ui, "Print").clicked() {
                chosen = Some(Then::Print);
            }
            if secondary_button(ui, "Save PDF").clicked() {
                chosen = Some(Then::Save);
            }
            if secondary_button(ui, "Clear list").clicked() {
                self.photos.clear();
                self.changed();
            }
        });
        if let Some(then) = chosen
            && !self.photos.is_empty()
        {
            self.start(then, ui.ctx());
        }
    }

    fn start(&mut self, then: Then, ctx: &egui::Context) {
        let (options, photos) = (self.options.clone(), self.photos.clone());
        self.message = None;
        self.progress = (0, 1);
        let job = spawn(
            move |job| {
                let data = build(&options, &photos, job)?;
                let previews = output::previews(&data, 70.0)?;
                Ok((data, previews))
            },
            waker(ctx),
        );
        self.building = Some((job, then));
    }

    pub fn show(&mut self, ui: &mut Ui, keep_days: u16) {
        self.poll(ui.ctx());
        self.show_print_window(ui.ctx(), keep_days);
        // Making the preview does not lock the screen.
        let busy =
            self.printing.is_some() || matches!(self.building, Some((_, Then::Print | Then::Save)));

        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            self.show_controls(left, busy);
            if self.building.is_some() {
                right.spinner();
            }
            cw_ui::preview::pages(right, &self.previews);
        });
        if self.stale && !busy && !ui.input(|i| i.pointer.any_down()) {
            self.stale = false;
            self.start(Then::Preview, ui.ctx());
        }
    }

    fn show_controls(&mut self, ui: &mut Ui, busy: bool) {
        ui.add_enabled_ui(!busy, |ui| self.show_options(ui));
        if !busy {
            self.add(dropped(ui));
            if drop_zone(ui, "Drop photos here, or click to choose").clicked() {
                self.add(pick_files("Pictures", &PICTURES));
            }
        }
        ui.add_enabled_ui(!busy, |ui| self.show_list(ui));
        if busy {
            if progress_row(ui, self.progress.0, self.progress.1) {
                if let Some((job, _)) = &self.building {
                    job.cancel();
                }
                if let Some(job) = &self.printing {
                    job.cancel();
                }
            }
        } else if !self.photos.is_empty() {
            self.show_actions(ui);
        }
        if let Some((status, text)) = &self.message {
            status_label(ui, *status, text);
        }
    }
}
