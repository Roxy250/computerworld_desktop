//! The QR page: type the details, see the code, save or print it.

use std::path::PathBuf;
use std::sync::Arc;

use cw_core::files::name;
use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_core::{AppError, Result};
use cw_print::picture::load;
use cw_print::{Area, Picture, Sheet, output};
use cw_printui::{Choice, PrintWindow};
use cw_ui::files::{pick_files, pick_save, waker};
use cw_ui::widgets::{Status, primary_button, secondary_button, status_label};
use egui::{TextureHandle, Ui};
use image::{DynamicImage, ImageFormat, RgbImage};

use crate::data::{Fields, Kind, payload};
use crate::draw::{Art, draw};

const COLOURS: [(&str, [u8; 3]); 4] = [
    ("Black", [0, 0, 0]),
    ("Blue", [10, 30, 110]),
    ("Green", [10, 80, 40]),
    ("Red", [130, 10, 20]),
];
const PICTURES: [&str; 5] = ["jpg", "jpeg", "png", "webp", "bmp"];
const POINTS: f32 = 72.0 / 25.4;

#[derive(Default, Clone, PartialEq)]
struct Chosen {
    colour: usize,
    logo: Option<PathBuf>,
    background: Option<PathBuf>,
}

struct Code {
    picture: RgbImage,
    texture: TextureHandle,
}

pub struct QrScreen {
    kind: Kind,
    fields: Fields,
    chosen: Chosen,
    logo: Option<DynamicImage>,
    background: Option<DynamicImage>,
    code: Option<Code>,
    /// Why there is no code yet.
    missing: String,
    stale: bool,
    size_mm: f32,
    copies: usize,
    printing: Option<JobHandle<()>>,
    print_window: Option<PrintWindow>,
    message: Option<(Status, String)>,
}

impl Default for QrScreen {
    fn default() -> Self {
        Self {
            kind: Kind::Link,
            fields: Fields::default(),
            chosen: Chosen::default(),
            logo: None,
            background: None,
            code: None,
            missing: String::new(),
            stale: true,
            size_mm: 80.0,
            copies: 1,
            printing: None,
            print_window: None,
            message: None,
        }
    }
}

fn open(path: &PathBuf) -> Result<DynamicImage> {
    Ok(load(&std::fs::read(path)?)?.picture)
}

/// A4 with `copies` of the code, `size` millimetres wide, in centred rows.
fn page(code: &RgbImage, size: f32, copies: usize) -> Result<Vec<u8>> {
    let mut png = std::io::Cursor::new(Vec::new());
    code.write_to(&mut png, ImageFormat::Png)
        .map_err(|_| AppError::InvalidInput("The code could not be prepared".to_owned()))?;
    let picture = Picture::png(png.into_inner())?;
    let columns = ((200.0 / size) as usize).clamp(1, copies.max(1));
    let rows = ((287.0 / size) as usize).max(1);
    let shown = copies.clamp(1, columns * rows);
    let left = (210.0 - columns as f32 * size) / 2.0;
    let top = (297.0 - shown.div_ceil(columns) as f32 * size) / 2.0;
    let mut sheet = Sheet::new(210.0 * POINTS, 297.0 * POINTS);
    sheet.new_page();
    for place in 0..shown {
        sheet.place_picture(
            &picture,
            Area {
                left: (left + (place % columns) as f32 * size) * POINTS,
                top: (top + (place / columns) as f32 * size) * POINTS,
                width: size * POINTS,
                height: size * POINTS,
            },
        );
    }
    sheet.finish()
}

impl QrScreen {
    fn show_fields(&mut self, ui: &mut Ui) {
        let f = &mut self.fields;
        let line = |ui: &mut Ui, label: &str, value: &mut String, hint: &str| {
            ui.label(label);
            ui.add(egui::TextEdit::singleline(value).hint_text(hint));
            ui.end_row();
        };
        egui::Grid::new("qr_fields")
            .num_columns(2)
            .show(ui, |ui| match self.kind {
                Kind::Link => line(ui, "Link", &mut f.link, "Website or Google Maps link"),
                Kind::WhatsApp => {
                    line(ui, "Phone", &mut f.phone, "10 digits, or with country code");
                    line(ui, "First message", &mut f.message, "Optional");
                }
                Kind::Upi => {
                    line(ui, "UPI ID", &mut f.upi_id, "name@bank");
                    line(ui, "Name", &mut f.payee, "Shown when paying");
                    line(ui, "Amount", &mut f.amount, "Empty: payer types it");
                    line(ui, "Note", &mut f.note, "Optional");
                }
                Kind::Contact => {
                    line(ui, "Name", &mut f.name, "");
                    line(ui, "Phone", &mut f.phone, "Optional");
                    line(ui, "Email", &mut f.email, "Optional");
                    line(ui, "Address", &mut f.address, "Optional");
                    line(ui, "Note", &mut f.note, "Optional, e.g. opening hours");
                }
                Kind::Text => {
                    ui.label("Text");
                    ui.add(egui::TextEdit::multiline(&mut f.text).desired_rows(5));
                    ui.end_row();
                }
            });
    }

    fn picture_row(
        ui: &mut Ui,
        label: &str,
        path: &mut Option<PathBuf>,
        loaded: &mut Option<DynamicImage>,
        message: &mut Option<(Status, String)>,
    ) {
        ui.horizontal(|ui| {
            if secondary_button(ui, label).clicked()
                && let Some(file) = pick_files("Pictures", &PICTURES).into_iter().next()
            {
                match open(&file) {
                    Ok(picture) => {
                        *loaded = Some(picture);
                        *path = Some(file);
                    }
                    Err(e) => *message = Some((Status::Error, e.to_string())),
                }
            }
            if let Some(file) = path.clone() {
                ui.label(name(&file));
                if secondary_button(ui, "Remove").clicked() {
                    *path = None;
                    *loaded = None;
                }
            }
        });
    }

    fn rebuild(&mut self, ctx: &egui::Context) {
        self.stale = false;
        let art = Art {
            logo: self.logo.as_ref(),
            background: self.background.as_ref(),
        };
        let colour = COLOURS.get(self.chosen.colour).map_or([0; 3], |c| c.1);
        match payload(self.kind, &self.fields).and_then(|text| draw(&text, colour, &art)) {
            Ok(picture) => {
                let size = [picture.width() as usize, picture.height() as usize];
                let image = egui::ColorImage::from_rgb(size, picture.as_raw());
                let texture = ctx.load_texture("qr", image, egui::TextureOptions::LINEAR);
                self.code = Some(Code { picture, texture });
            }
            Err(e) => {
                self.code = None;
                self.missing = e.to_string();
            }
        }
    }

    fn save(&mut self) {
        let Some(code) = &self.code else { return };
        let Some(to) = pick_save("qr_code.png", "Picture", "png") else {
            return;
        };
        let used = [self.chosen.logo.clone(), self.chosen.background.clone()];
        let used: Vec<PathBuf> = used.into_iter().flatten().collect();
        let saved = cw_core::files::check_not_original(&to, &used).and_then(|()| {
            code.picture
                .save_with_format(&to, ImageFormat::Png)
                .map_err(|e| AppError::InvalidInput(e.to_string()))
        });
        self.message = Some(match saved {
            Ok(()) => (Status::Ok, format!("Saved {}", to.display())),
            Err(e) => (Status::Error, format!("Could not save: {e}")),
        });
    }

    fn print(&mut self) {
        let Some(code) = &self.code else { return };
        match page(&code.picture, self.size_mm, self.copies) {
            Ok(data) => self.print_window = Some(PrintWindow::new(Arc::new(data), None)),
            Err(e) => self.message = Some((Status::Error, e.to_string())),
        }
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
        self.message = None;
        self.printing = Some(spawn(
            move |job| output::print(&data, &chosen, "Computer World QR", job),
            waker(ctx),
        ));
    }

    fn poll(&mut self) {
        while let Some(update) = self.printing.as_ref().and_then(JobHandle::try_next) {
            if let JobUpdate::Finished(result) = update {
                self.printing = None;
                self.message = Some(match result {
                    Ok(()) => (Status::Ok, "Sent to the printer".to_owned()),
                    Err(e) => (Status::Error, e.to_string()),
                });
            }
        }
    }

    fn show_result(&mut self, ui: &mut Ui) {
        if self.code.is_none() {
            ui.weak(&self.missing);
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Print size");
            let size = egui::DragValue::new(&mut self.size_mm).range(20.0..=190.0);
            ui.add(size.suffix(" mm"));
            ui.label("Copies");
            ui.add(egui::DragValue::new(&mut self.copies).range(1..=80));
        });
        ui.horizontal(|ui| {
            if self.printing.is_none() && primary_button(ui, "Print").clicked() {
                self.print();
            }
            if secondary_button(ui, "Save PNG").clicked() {
                self.save();
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        self.show_print_window(ui.ctx());
        let before = (self.kind, self.fields.clone(), self.chosen.clone());
        ui.horizontal(|ui| {
            for kind in Kind::ALL {
                ui.selectable_value(&mut self.kind, kind, kind.name());
            }
        });
        ui.separator();
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            self.show_fields(left);
            left.horizontal(|ui| {
                ui.label("Colour");
                for (index, (label, _)) in COLOURS.iter().enumerate() {
                    ui.selectable_value(&mut self.chosen.colour, index, *label);
                }
            });
            Self::picture_row(
                left,
                "Logo in the middle",
                &mut self.chosen.logo,
                &mut self.logo,
                &mut self.message,
            );
            Self::picture_row(
                left,
                "Picture behind",
                &mut self.chosen.background,
                &mut self.background,
                &mut self.message,
            );
            left.weak("Scan it with a phone before printing many.");
            self.show_result(left);
            if let Some(code) = &self.code {
                cw_ui::preview::pages(right, std::slice::from_ref(&code.texture));
            }
        });
        if before != (self.kind, self.fields.clone(), self.chosen.clone()) {
            self.message = None;
            self.stale = true;
        }
        if self.stale {
            self.rebuild(ui.ctx());
            ui.ctx().request_repaint();
        }
        if let Some((status, text)) = &self.message {
            status_label(ui, *status, text);
        }
    }
}
