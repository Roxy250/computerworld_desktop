//! The choices shown for each tool.

use egui::Ui;

use crate::run::Action;
use crate::topdf::{Layout, Paper, Turn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Compress,
    Convert,
    ToPdf,
    Export,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Compress, Kind::Convert, Kind::ToPdf, Kind::Export];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Compress => "Compress",
            Kind::Convert => "Convert images",
            Kind::ToPdf => "Images to PDF",
            Kind::Export => "PDF to JPG / Flatten",
        }
    }

    /// The verb on the main button.
    pub fn verb(self) -> &'static str {
        match self {
            Kind::Compress => "Compress",
            Kind::Convert => "Convert",
            Kind::ToPdf => "Make PDF",
            Kind::Export => "Convert",
        }
    }

    pub fn accepts(self, extension: &str) -> bool {
        match self {
            Kind::Compress => extension == "pdf" || crate::PICTURES.contains(&extension),
            Kind::Export => extension == "pdf",
            Kind::Convert | Kind::ToPdf => crate::PICTURES.contains(&extension),
        }
    }

    pub fn extensions(self) -> Vec<&'static str> {
        let mut all = vec!["pdf"];
        all.extend(crate::PICTURES);
        all.retain(|e| self.accepts(e));
        all
    }
}

const PRESETS: [(u32, &str); 4] = [
    (100, "100 KB"),
    (200, "200 KB"),
    (500, "500 KB"),
    (1024, "1 MB"),
];

pub struct Options {
    limit_kb: u32,
    png: bool,
    resize: bool,
    longest: u32,
    layout: Layout,
    separate: bool,
    flat: bool,
    dpi: u16,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            limit_kb: 200,
            png: false,
            resize: false,
            longest: 1920,
            layout: Layout {
                paper: Paper::A4,
                per_page: 1,
                turn: Turn::Auto,
                fill: false,
            },
            separate: false,
            flat: false,
            dpi: 300,
        }
    }
}

impl Options {
    pub fn action(&self, kind: Kind) -> Action {
        match kind {
            Kind::Compress => Action::Compress {
                limit: self.limit_kb as usize * 1024,
            },
            Kind::Convert => Action::Convert {
                png: self.png,
                longest: self.resize.then_some(self.longest),
            },
            Kind::ToPdf => Action::ToPdf {
                layout: self.layout,
                separate: self.separate,
            },
            Kind::Export => Action::Export {
                flat: self.flat,
                dpi: self.dpi,
            },
        }
    }

    pub fn show(&mut self, ui: &mut Ui, kind: Kind) {
        match kind {
            Kind::Compress => self.compress(ui),
            Kind::Convert => self.convert(ui),
            Kind::ToPdf => self.pdf_layout(ui),
            Kind::Export => self.export(ui),
        }
    }

    fn compress(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Each file under");
            for (kb, label) in PRESETS {
                ui.selectable_value(&mut self.limit_kb, kb, label);
            }
            ui.separator();
            ui.label("Other");
            ui.add(
                egui::DragValue::new(&mut self.limit_kb)
                    .range(10..=20_480)
                    .suffix(" KB"),
            );
        });
    }

    fn convert(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.png, false, "To JPG");
            ui.selectable_value(&mut self.png, true, "To PNG");
            ui.separator();
            ui.checkbox(&mut self.resize, "Shrink longer side to");
            ui.add_enabled(
                self.resize,
                egui::DragValue::new(&mut self.longest)
                    .range(16..=20_000)
                    .suffix(" px"),
            );
        });
    }

    fn pdf_layout(&mut self, ui: &mut Ui) {
        let layout = &mut self.layout;
        ui.horizontal_wrapped(|ui| {
            ui.label("Paper");
            for paper in Paper::ALL {
                ui.selectable_value(&mut layout.paper, paper, paper.name());
            }
        });
        ui.add_enabled_ui(layout.paper != Paper::Picture, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Per page");
                for count in [1, 2, 4, 6, 9] {
                    ui.selectable_value(&mut layout.per_page, count, count.to_string());
                }
                ui.separator();
                ui.selectable_value(&mut layout.turn, Turn::Auto, "Auto");
                ui.selectable_value(&mut layout.turn, Turn::Portrait, "Portrait");
                ui.selectable_value(&mut layout.turn, Turn::Landscape, "Landscape");
                ui.separator();
                ui.checkbox(&mut layout.fill, "Crop to fill");
            });
        });
        ui.checkbox(&mut self.separate, "A separate PDF for each picture");
    }

    fn export(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            // Each output has its usual resolution.
            if ui
                .selectable_value(&mut self.flat, false, "JPG pictures")
                .clicked()
            {
                self.dpi = 300;
            }
            if ui
                .selectable_value(&mut self.flat, true, "Flat PDF")
                .clicked()
            {
                self.dpi = 200;
            }
            ui.separator();
            for dpi in [150, 200, 300] {
                ui.selectable_value(&mut self.dpi, dpi, format!("{dpi} DPI"));
            }
        });
    }
}
