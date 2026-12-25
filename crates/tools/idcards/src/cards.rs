//! Ayushman, E-Shram, EPIC and Senior Citizen: each card side is drawn once
//! from the PDF at 600 DPI and placed five a sheet. Layout sizes are in 300
//! DPI pixels, as in the Python tools.

use std::fs;
use std::path::{Path, PathBuf};

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::canvas::{blank, expand, paste, resize};
use cw_print::{Area, RasterPdf, RgbImage, Sheet};

use crate::batch::{FileResult, Report, file_name};
use crate::detect::{Bounds, color_blocks, content_bounds};

const A4: (u32, u32) = (2480, 3508);
const CARD: (u32, u32) = (1011, 638);
const PER_PAGE: usize = 5;
const GRAY: [u8; 3] = [128; 3];
const WHITE: [u8; 3] = [255; 3];
const SENIOR_YELLOW: [u8; 3] = [254, 255, 153];
pub const BACK_PAGE_NAME: &str = "backpage.png";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ayushman,
    Eshram,
    Epic,
    Senior,
}

struct Layout {
    fold_gap: u32,
    row_gap: u32,
    top: u32,
    /// From the bottom of a card to its cut line.
    line_below: u32,
    /// Lines above and below every sheet's cards, not only between them.
    framed: bool,
}

impl Kind {
    fn layout(self) -> Layout {
        let (fold_gap, row_gap, top, line_below, framed) = match self {
            Self::Ayushman => (5, 2, 150, 1, false),
            Self::Eshram => (5, 10, 59, 5, false),
            Self::Epic => (10, 10, 59, 5, true),
            Self::Senior => (10, 10, 134, 5, true),
        };
        Layout {
            fold_gap,
            row_gap,
            top,
            line_below,
            framed,
        }
    }

    fn output_name(self) -> String {
        match self {
            Self::Ayushman => format!(
                "Batch_Print_Ready_{}.pdf",
                chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
            ),
            Self::Eshram => "Batch_UAN_Print_Ready.pdf".to_owned(),
            Self::Epic => "VoterID_Batch_Print_Ready.pdf".to_owned(),
            Self::Senior => "SeniorCitizen_ReadyToPrint.pdf".to_owned(),
        }
    }

    /// Two of the Python tools sort names; the others take Windows' order,
    /// which ignores case.
    fn sort(self, files: &mut [PathBuf]) {
        match self {
            Self::Ayushman | Self::Epic => files.sort_by_key(|p| file_name(p)),
            Self::Eshram | Self::Senior => {
                files.sort_by_key(|p| file_name(p).to_uppercase());
            }
        }
    }
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidInput(message.to_owned())
}

/// Card pictures are drawn at 600 DPI, twice the layout units.
const DRAWN: (u32, u32) = (CARD.0 * 2, CARD.1 * 2);

/// Layout units (300 DPI pixels) to points.
fn pt(v: u32) -> f32 {
    v as f32 * 0.24
}

/// The area between these edges, given in pixels of which there are `x` and
/// `y` points each.
fn area((left, top, right, bottom): Bounds, x: f32, y: f32) -> Area {
    Area {
        left: left as f32 * x,
        top: top as f32 * y,
        width: right.saturating_sub(left) as f32 * x,
        height: bottom.saturating_sub(top) as f32 * y,
    }
}

/// Draws the box without stretching it and fills the rest of the card.
fn fitted(pdf: &RasterPdf, bounds: Bounds, x: f32, y: f32, color: [u8; 3]) -> Result<RgbImage> {
    let (w, h) = DRAWN;
    let ratio = bounds.2.saturating_sub(bounds.0) as f32 / bounds.3.saturating_sub(bounds.1) as f32;
    let (new_w, new_h) = if ratio > w as f32 / h as f32 {
        (w, ((w as f32 / ratio).round() as u32).clamp(1, h))
    } else {
        (((h as f32 * ratio).round() as u32).clamp(1, w), h)
    };
    let mut card = blank(w, h, color);
    let drawn = pdf.region(area(bounds, x, y), new_w, new_h)?;
    paste(&mut card, &drawn, (w - new_w) / 2, (h - new_h) / 2);
    Ok(card)
}

/// Front and back, each card-sized, without borders, drawn straight from the
/// PDF.
fn extract(kind: Kind, pdf: &RasterPdf, back_page: Option<&Path>) -> Result<(RgbImage, RgbImage)> {
    let (w, h) = DRAWN;
    // Crop boxes were measured on 300 DPI pages.
    let stretched = |bounds: Bounds| pdf.region(area(bounds, 0.24, 0.24), w, h);
    Ok(match kind {
        Kind::Ayushman => {
            if pdf.page_count() == 1 {
                (
                    stretched((437, 395, 1712, 1037))?,
                    stretched((1858, 398, 3124, 1035))?,
                )
            } else {
                let path = back_page
                    .ok_or_else(|| invalid("Needs the back page image: choose it above"))?;
                let back = image::open(path)
                    .map_err(|_| invalid("The back page image could not be read"))?;
                (
                    stretched((0, 104, 1274, 749))?,
                    resize(&back.to_rgb8(), w, h),
                )
            }
        }
        Kind::Eshram => {
            let page = pdf.first_page_at_dpi(300.0)?;
            let (left, top, right, bottom) =
                content_bounds(&page).ok_or_else(|| invalid("No card found on the page"))?;
            let middle = top + (bottom - top) / 2;
            // Six pixels shaved off every edge.
            if right - left <= 12 || middle - top <= 12 {
                return Err(invalid("No card found on the page"));
            }
            (
                stretched((left + 6, top + 6, right - 6, middle - 6))?,
                stretched((left + 6, middle + 6, right - 6, bottom - 6))?,
            )
        }
        Kind::Epic => {
            // These boxes were measured with the page stretched to A4.
            let (page_w, page_h) = pdf.page_points(0)?;
            let (x, y) = (page_w / A4.0 as f32, page_h / A4.1 as f32);
            (
                fitted(pdf, (135, 396, 1155, 1037), x, y, WHITE)?,
                fitted(pdf, (1363, 396, 2383, 1037), x, y, WHITE)?,
            )
        }
        Kind::Senior => {
            let page = pdf.first_page_at_dpi(300.0)?;
            let blocks: Vec<_> = color_blocks(&page, SENIOR_YELLOW)
                .into_iter()
                .filter(|b| b.2 - b.0 > 800 && b.3 - b.1 > 400)
                .collect();
            let [front, back, ..] = blocks[..] else {
                return Err(invalid("Could not find both yellow card areas"));
            };
            (
                fitted(pdf, front, 0.24, 0.24, SENIOR_YELLOW)?,
                fitted(pdf, back, 0.24, 0.24, SENIOR_YELLOW)?,
            )
        }
    })
}

fn lay_out(sheet: &mut Sheet, layout: &Layout, cards: &[(RgbImage, RgbImage)]) {
    // Card plus a one-unit border on each side.
    let (width, height) = (CARD.0 + 2, CARD.1 + 2);
    let left = (A4.0 - (width * 2 + layout.fold_gap)) / 2;
    // Dashes of 11 units every 20, on one unit row.
    let line = |sheet: &mut Sheet, y: u32| {
        sheet.cut_line(pt(y) + 0.12, 0.5, 0.24, pt(11), pt(9));
    };

    for chunk in cards.chunks(PER_PAGE) {
        sheet.new_page();
        let mut y = layout.top;
        if layout.framed {
            line(sheet, y - layout.row_gap / 2);
        }
        for (index, (front, back)) in chunk.iter().enumerate() {
            for (picture, x) in [(front, left), (back, left + width + layout.fold_gap)] {
                sheet.picture(
                    &expand(picture, 2, GRAY),
                    Area {
                        left: pt(x),
                        top: pt(y),
                        width: pt(width),
                        height: pt(height),
                    },
                );
            }
            if layout.framed || index + 1 < chunk.len() {
                line(sheet, y + height + layout.line_below);
            }
            y += height + layout.row_gap;
        }
    }
}

/// Builds the A4 file. A file that fails is reported. The source files are only
/// read.
pub fn run(
    kind: Kind,
    mut files: Vec<PathBuf>,
    back_page: Option<PathBuf>,
    job: &JobContext,
) -> Result<Report> {
    kind.sort(&mut files);
    if files.is_empty() {
        return Err(invalid("Add at least one PDF"));
    }
    let back_page = back_page.filter(|p| p.is_file());

    let layout = kind.layout();
    let total = files.len();
    let mut results = Vec::new();
    let mut cards = Vec::new();
    for (done, path) in files.into_iter().enumerate() {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let card = fs::read(&path)
            .map_err(AppError::from)
            .and_then(RasterPdf::open)
            .and_then(|pdf| extract(kind, &pdf, back_page.as_deref()));
        let (ok, note) = match card {
            Ok(card) => {
                cards.push(card);
                (true, "Added".to_owned())
            }
            Err(e) => (false, e.to_string()),
        };
        results.push(FileResult { path, ok, note });
        job.progress(done + 1, total);
    }
    if cards.is_empty() {
        return Ok(Report::empty(results));
    }

    // A4 as 2480 x 3508 units.
    let mut sheet = Sheet::new(595.2, 841.92);
    lay_out(&mut sheet, &layout, &cards);
    let pages = sheet.page_count();
    Ok(Report {
        files: results,
        pdf: Some(sheet.finish()?),
        name: kind.output_name(),
        pages,
        previews: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_sit_where_the_python_tool_puts_them() {
        let card = || {
            (
                blank(DRAWN.0, DRAWN.1, [0; 3]),
                blank(DRAWN.0, DRAWN.1, [0; 3]),
            )
        };
        let mut sheet = Sheet::new(595.2, 841.92);
        lay_out(&mut sheet, &Kind::Ayushman.layout(), &[card(), card()]);
        let pdf = RasterPdf::open(sheet.finish().unwrap()).unwrap();
        let page = pdf.first_page_sized(A4.0, A4.1).unwrap();
        // Border, then the card inside it, then white outside.
        let grey = |x, y| page.get_pixel(x, y).0[0];
        assert!((100..=160).contains(&grey(224, 400)));
        assert!(grey(230, 400) < 20);
        assert!(grey(218, 400) > 240);
        // A cut line between the two cards only.
        assert!(grey(3, 791) < 200);
        assert!(grey(3, 1433) > 240);
    }
}
