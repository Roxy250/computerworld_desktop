//! Making new PDFs from the pages of others: join, split, reorder and turn.
//! Pages are copied as they are, so text stays sharp and selectable. A page
//! with filled boxes or stamps on it is drawn as a picture instead, because
//! copying the page alone would lose them.

use std::sync::Arc;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use hayro_syntax::{LoadPdfError, Pdf};
use krilla::Document;
use krilla::geom::{Size, Transform};
use krilla::page::PageSettings;
use krilla::pdf::PdfDocument;

use crate::picture::{encode, is_grey};
use crate::source::invalid;
use crate::{Picture, RasterPdf, RgbImage};

/// For pages that have to become pictures.
const PICTURE_DPI: f32 = 200.0;
const PICTURE_QUALITY: u8 = 90;

/// An opened, unlocked PDF whose pages can be used.
pub struct PdfFile {
    copy: PdfDocument,
    raster: RasterPdf,
}

/// One page of the new PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    /// Position in the list of files given to `build`.
    pub file: usize,
    /// Counting from 0.
    pub page: usize,
    /// Quarter turns clockwise.
    pub turn: u8,
}

impl PdfFile {
    /// `password` is only used when the file needs one.
    pub fn open(bytes: Vec<u8>, password: &str) -> Result<Self> {
        let data = Arc::new(bytes);
        // Reading it for drawing first gives the plain messages for a locked
        // or damaged file. Copying needs its own reading of the same bytes.
        let raster = RasterPdf::unlock(data.clone(), password)?;
        let pdf = Pdf::new_with_password(data.clone(), "")
            .or_else(|_| Pdf::new_with_password(data, password))
            .map_err(|_: LoadPdfError| invalid("This PDF could not be read; it may be damaged"))?;
        Ok(Self {
            copy: PdfDocument::new(Arc::new(pdf)),
            raster,
        })
    }

    pub fn page_count(&self) -> usize {
        self.raster.page_count()
    }

    /// A small picture of page `index`, its longer side `side` pixels.
    pub fn thumbnail(&self, index: usize, side: f32) -> Result<RgbImage> {
        let (width, height) = self.raster.page_points(index)?;
        let dpi = 72.0 * side / width.max(height).max(1.0);
        self.raster.page_at_dpi(index, dpi)
    }
}

/// The new PDF, and how many of its pages had to become pictures.
pub fn build(files: &[Arc<PdfFile>], picks: &[Pick], job: &JobContext) -> Result<(Vec<u8>, usize)> {
    if picks.is_empty() {
        return Err(invalid("There are no pages to save"));
    }
    let mut document = Document::new();
    let mut pictures = 0;
    for (done, pick) in picks.iter().enumerate() {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        job.progress(done, picks.len());
        let file = files
            .get(pick.file)
            .ok_or_else(|| invalid("A file is missing from the list"))?;
        let (width, height) = file.raster.page_points(pick.page)?;
        let turn = pick.turn % 4;
        let (new_width, new_height) = if turn % 2 == 0 {
            (width, height)
        } else {
            (height, width)
        };
        let settings = PageSettings::from_wh(new_width, new_height)
            .ok_or_else(|| invalid("A page size is not valid"))?;
        let size =
            Size::from_wh(width, height).ok_or_else(|| invalid("A page size is not valid"))?;
        let picture = if file.raster.has_marks(pick.page) {
            let drawn = file.raster.page_at_dpi(pick.page, PICTURE_DPI)?;
            let data = encode(&drawn, PICTURE_QUALITY, is_grey(&drawn), false, None)?;
            pictures += 1;
            Some(Picture::jpeg(data)?)
        } else {
            None
        };
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        let (a, b, c, d, x, y) = match turn {
            1 => (0.0, 1.0, -1.0, 0.0, height, 0.0),
            2 => (-1.0, 0.0, 0.0, -1.0, width, height),
            3 => (0.0, -1.0, 1.0, 0.0, 0.0, width),
            _ => (1.0, 0.0, 0.0, 1.0, 0.0, 0.0),
        };
        surface.push_transform(&Transform::from_row(a, b, c, d, x, y));
        match picture {
            Some(picture) => surface.draw_image(picture.0, size),
            None => surface.draw_pdf_page(&file.copy, size, pick.page),
        }
        surface.pop();
        surface.finish();
        page.finish();
    }
    let data = document
        .finish()
        .map_err(|_| invalid("Could not build the PDF; one of the files is not usable"))?;
    job.progress(picks.len(), picks.len());
    Ok((data, pictures))
}
