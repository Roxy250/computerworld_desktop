//! The print window: a preview of every page beside the printer choices.

use std::cell::RefCell;
use std::sync::Arc;

use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::{RasterPdf, RgbImage, output};
use cw_ui::files::waker;
use cw_ui::widgets::{Status, primary_button, secondary_button, status_label};
use cw_winprint::{Setup, printers};
use egui::{TextureHandle, Ui, Vec2};

/// Sharp enough to check a page, quick to draw.
const PREVIEW_DPI: f32 = 70.0;
const PREVIEW: Vec2 = Vec2::new(360.0, 430.0);

thread_local! {
    /// The printer used last, chosen again next time.
    static LAST: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub enum Choice {
    Open,
    Cancel,
    Print(output::Job),
}

struct Page {
    picture: RgbImage,
    total: usize,
}

pub struct PrintWindow {
    pub data: Arc<Vec<u8>>,
    /// Name to keep a copy under once it is printed, if the caller keeps one.
    pub keep: Option<String>,
    names: Vec<String>,
    selected: usize,
    setup: Option<Setup>,
    copies: u16,
    grey: bool,
    from: usize,
    to: usize,
    total: usize,
    page: usize,
    loading: Option<JobHandle<Page>>,
    picture: Option<RgbImage>,
    texture: Option<TextureHandle>,
    error: Option<String>,
}

impl PrintWindow {
    pub fn new(data: Arc<Vec<u8>>, keep: Option<String>) -> Self {
        let (names, mut selected, error) = match printers() {
            Ok((names, default)) => (names, default, None),
            Err(e) => (Vec::new(), 0, Some(e)),
        };
        if let Some(last) = LAST.with(|l| l.borrow().clone())
            && let Some(index) = names.iter().position(|n| *n == last)
        {
            selected = index;
        }
        let mut window = Self {
            data,
            keep,
            names,
            selected,
            setup: None,
            copies: 1,
            grey: false,
            from: 1,
            to: 1,
            total: 0,
            page: 0,
            loading: None,
            picture: None,
            texture: None,
            error,
        };
        window.open_printer();
        window
    }

    fn open_printer(&mut self) {
        let Some(name) = self.names.get(self.selected) else {
            return;
        };
        match Setup::open(name) {
            Ok(setup) => {
                self.setup = Some(setup);
                self.error = None;
            }
            Err(e) => {
                self.setup = None;
                self.error = Some(e);
            }
        }
    }

    fn load(&mut self, ctx: &egui::Context) {
        let (data, index) = (self.data.clone(), self.page);
        self.loading = Some(spawn(
            move |_| {
                let pdf = RasterPdf::open(data.as_ref().clone())?;
                Ok(Page {
                    picture: pdf.page_at_dpi(index, PREVIEW_DPI)?,
                    total: pdf.page_count(),
                })
            },
            waker(ctx),
        ));
    }

    fn poll(&mut self) {
        while let Some(update) = self.loading.as_ref().and_then(JobHandle::try_next) {
            if let JobUpdate::Finished(result) = update {
                self.loading = None;
                match result {
                    Ok(page) => {
                        if self.total == 0 {
                            self.to = page.total;
                        }
                        self.total = page.total;
                        self.picture = Some(page.picture);
                        self.texture = None;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        }
    }

    fn show_choices(&mut self, ui: &mut Ui) {
        ui.label("Printer");
        let before = self.selected;
        egui::ComboBox::from_id_salt("printer")
            .width(250.0)
            .selected_text(self.names.get(self.selected).map_or("None", String::as_str))
            .show_ui(ui, |ui| {
                for (index, name) in self.names.iter().enumerate() {
                    ui.selectable_value(&mut self.selected, index, name);
                }
            });
        if self.selected != before {
            self.open_printer();
        }
        if secondary_button(ui, "Printer settings").clicked()
            && let Some(setup) = &mut self.setup
            && let Err(e) = setup.properties()
        {
            self.error = Some(e);
        }
        ui.weak("Paper, tray and quality are set there.");
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Copies");
            ui.add(egui::DragValue::new(&mut self.copies).range(1..=99));
        });
        ui.horizontal(|ui| {
            let before = self.grey;
            ui.selectable_value(&mut self.grey, false, "Colour");
            ui.selectable_value(&mut self.grey, true, "Black and white");
            if self.grey != before {
                self.texture = None;
            }
        });
        if self.total > 1 {
            ui.horizontal(|ui| {
                ui.label("Pages");
                ui.add(egui::DragValue::new(&mut self.from).range(1..=self.to));
                ui.label("to");
                ui.add(egui::DragValue::new(&mut self.to).range(self.from..=self.total));
            });
        }
        ui.weak("Printed at actual size.");
    }

    fn show_preview(&mut self, ui: &mut Ui) {
        if self.texture.is_none()
            && let Some(picture) = &self.picture
        {
            let mut shown = picture.clone();
            if self.grey {
                output::grey(&mut shown);
            }
            let size = [shown.width() as usize, shown.height() as usize];
            let image = egui::ColorImage::from_rgb(size, shown.as_raw());
            self.texture = Some(ui.ctx().load_texture(
                "print_page",
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        ui.allocate_ui(PREVIEW, |ui| {
            ui.set_min_size(PREVIEW);
            match &self.texture {
                Some(texture) if self.loading.is_none() => {
                    let size = texture.resolution_vec2();
                    let scale = (PREVIEW.x / size.x).min(PREVIEW.y / size.y);
                    ui.image((texture.id(), size * scale));
                }
                _ => {
                    ui.spinner();
                }
            }
        });
        if self.total > 1 {
            ui.horizontal(|ui| {
                let before = self.page;
                if secondary_button(ui, "<").clicked() {
                    self.page = self.page.saturating_sub(1);
                }
                ui.label(format!("Page {} of {}", self.page + 1, self.total));
                if secondary_button(ui, ">").clicked() {
                    self.page = (self.page + 1).min(self.total - 1);
                }
                if self.page != before {
                    self.load(ui.ctx());
                }
            });
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Choice {
        if self.picture.is_none() && self.loading.is_none() && self.error.is_none() {
            self.load(ctx);
        }
        self.poll();
        let mut choice = Choice::Open;
        let modal = egui::Modal::new(egui::Id::unique("print_window")).show(ctx, |ui| {
            ui.heading("Print");
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(270.0);
                    self.show_choices(ui);
                    if let Some(error) = &self.error {
                        status_label(ui, Status::Error, error);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Print").clicked()
                            && let Some(setup) = &self.setup
                        {
                            LAST.with(|l| *l.borrow_mut() = self.names.get(self.selected).cloned());
                            choice = Choice::Print(output::Job {
                                setup: setup.clone(),
                                grey: self.grey,
                                copies: self.copies,
                                pages: (
                                    self.from,
                                    if self.total == 0 { usize::MAX } else { self.to },
                                ),
                            });
                        }
                        if secondary_button(ui, "Cancel").clicked() {
                            choice = Choice::Cancel;
                        }
                    });
                });
                ui.vertical(|ui| self.show_preview(ui));
            });
        });
        // Escape closes it too.
        if modal.should_close() {
            choice = Choice::Cancel;
        }
        choice
    }
}
