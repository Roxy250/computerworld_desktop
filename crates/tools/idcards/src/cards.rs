//! Ayushman, E-Shram, EPIC and Senior Citizen. Like the Python tools, these
//! cut the cards out of a 300 DPI picture of the page and lay out five a sheet.
//! All sizes are pixels on that sheet.

use std::fs;
use std::path::{Path, PathBuf};

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::canvas::{
    blank, crop, dashed_line, expand, jpeg, jpeg_pages_to_pdf, pad, paste, resize,
};
use cw_print::{RasterPdf, RgbImage};

use crate::batch::{self, FileResult, Folders, Report, file_name};
use crate::detect::{color_blocks, content_bounds};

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
    quality: u8,
    full_color: bool,
}

impl Kind {
    fn layout(self) -> Layout {
        let (fold_gap, row_gap, top, line_below, framed) = match self {
            Self::Ayushman => (5, 2, 150, 1, false),
            Self::Eshram => (5, 10, 59, 5, false),
            Self::Epic => (10, 10, 59, 5, true),
            Self::Senior => (10, 10, 134, 5, true),
        };
        let (quality, full_color) = if self == Self::Epic {
            (100, true)
        } else {
            (75, false)
        };
        Layout {
            fold_gap,
            row_gap,
            top,
            line_below,
            framed,
            quality,
            full_color,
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

fn cut(page: &RgbImage, (left, top, right, bottom): (u32, u32, u32, u32)) -> RgbImage {
    crop(page, left, top, right, bottom)
}

/// Front and back, each card-sized, without borders.
fn extract(kind: Kind, pdf: &RasterPdf, back_page: Option<&Path>) -> Result<(RgbImage, RgbImage)> {
    let (w, h) = CARD;
    let stretch = |picture: RgbImage| resize(&picture, w, h);
    Ok(match kind {
        Kind::Ayushman => {
            let page = pdf.first_page_at_dpi(300.0)?;
            if pdf.page_count() == 1 {
                (
                    stretch(cut(&page, (437, 395, 1712, 1037))),
                    stretch(cut(&page, (1858, 398, 3124, 1035))),
                )
            } else {
                let path = back_page
                    .ok_or_else(|| invalid("Needs the back page image: choose it above"))?;
                let back = image::open(path)
                    .map_err(|_| invalid("The back page image could not be read"))?;
                (
                    stretch(cut(&page, (0, 104, 1274, 749))),
                    stretch(back.to_rgb8()),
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
                stretch(cut(&page, (left + 6, top + 6, right - 6, middle - 6))),
                stretch(cut(&page, (left + 6, middle + 6, right - 6, bottom - 6))),
            )
        }
        Kind::Epic => {
            let page = pdf.first_page_sized(A4.0, A4.1)?;
            (
                pad(&cut(&page, (135, 396, 1155, 1037)), w, h, WHITE),
                pad(&cut(&page, (1363, 396, 2383, 1037)), w, h, WHITE),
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
                pad(&cut(&page, front), w, h, SENIOR_YELLOW),
                pad(&cut(&page, back), w, h, SENIOR_YELLOW),
            )
        }
    })
}

fn sheet(layout: &Layout, cards: &[(RgbImage, RgbImage)]) -> RgbImage {
    let mut page = blank(A4.0, A4.1, WHITE);
    let (width, height) = (CARD.0 + 2, CARD.1 + 2);
    let left = (A4.0 - (width * 2 + layout.fold_gap)) / 2;
    let mut y = layout.top;
    if layout.framed {
        dashed_line(&mut page, y - layout.row_gap / 2, GRAY);
    }
    for (index, (front, back)) in cards.iter().enumerate() {
        paste(&mut page, &expand(front, 1, GRAY), left, y);
        paste(
            &mut page,
            &expand(back, 1, GRAY),
            left + width + layout.fold_gap,
            y,
        );
        if layout.framed || index + 1 < cards.len() {
            dashed_line(&mut page, y + height + layout.line_below, GRAY);
        }
        y += height + layout.row_gap;
    }
    page
}

/// Builds the A4 file. A file that fails is reported and left where it is.
/// Originals move only after the PDF is saved.
pub fn run(
    kind: Kind,
    mut files: Vec<PathBuf>,
    saved_back_page: Option<PathBuf>,
    move_originals: bool,
    job: &JobContext,
) -> Result<Report> {
    kind.sort(&mut files);
    let folders = files
        .first()
        .map(|f| Folders::for_file(f))
        .ok_or_else(|| invalid("Add at least one PDF"))?;
    // The Python tool's own image wins over one chosen in the app.
    let beside = folders.base.join("assets").join(BACK_PAGE_NAME);
    let back_page = Some(beside)
        .filter(|p| p.is_file())
        .or_else(|| saved_back_page.filter(|p| p.is_file()));

    let layout = kind.layout();
    let total = files.len();
    let mut results = Vec::new();
    let mut waiting = Vec::new();
    let mut pages = Vec::new();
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
                waiting.push(card);
                (true, "Added".to_owned())
            }
            Err(e) => (false, e.to_string()),
        };
        results.push(FileResult { path, ok, note });
        // Each full sheet is compressed at once to keep memory low.
        if waiting.len() == PER_PAGE {
            pages.push(jpeg(
                &sheet(&layout, &waiting),
                layout.quality,
                layout.full_color,
            )?);
            waiting.clear();
        }
        job.progress(done + 1, total);
    }
    if !waiting.is_empty() {
        pages.push(jpeg(
            &sheet(&layout, &waiting),
            layout.quality,
            layout.full_color,
        )?);
    }

    if pages.is_empty() {
        return Ok(Report {
            files: results,
            pdf: None,
            pages: 0,
        });
    }

    let count = pages.len();
    // A4 at 300 DPI, as Pillow sizes it.
    let bytes = jpeg_pages_to_pdf(pages, 595.2, 841.92)?;
    fs::create_dir_all(&folders.output)?;
    let pdf = folders.output.join(kind.output_name());
    fs::write(&pdf, bytes)?;
    if move_originals {
        batch::archive(&mut results, &folders.archive);
    }

    Ok(Report {
        files: results,
        pdf: Some(pdf),
        pages: count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheets_match_the_python_positions() {
        let card = || (blank(CARD.0, CARD.1, [0; 3]), blank(CARD.0, CARD.1, [0; 3]));
        let page = sheet(&Kind::Ayushman.layout(), &[card(), card()]);
        // Border at the top-left corner of the first card, then the card.
        assert_eq!(page.get_pixel(224, 150).0, GRAY);
        assert_eq!(page.get_pixel(225, 151).0, [0; 3]);
        assert_eq!(page.get_pixel(223, 151).0, WHITE);
        // Cut line between the two, none after the last.
        assert_eq!(page.get_pixel(0, 791).0, GRAY);
        assert_eq!(page.get_pixel(0, 1433).0, WHITE);

        let framed = sheet(&Kind::Epic.layout(), &[card()]);
        assert_eq!(framed.get_pixel(0, 54).0, GRAY);
        assert_eq!(framed.get_pixel(0, 704).0, GRAY);
    }
}
