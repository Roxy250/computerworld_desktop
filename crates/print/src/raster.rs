//! Turns a PDF page into a picture, for the tools that cut cards out of one.

use std::sync::Arc;

use cw_core::Result;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::object::dict::keys::{ANNOTS, AP, F, SUBTYPE};
use hayro::hayro_syntax::object::{Array, Dict, Name};
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{PixmapSettings, RenderCache, RenderSettings, render, render_into};
use image::RgbImage;

use crate::Area;
use crate::source::invalid;

/// Largest side of a rendered page, in pixels.
const LIMIT: f32 = 12_000.0;

/// Annotation flags: hidden, and not shown on screen.
const NOT_SHOWN: u32 = (1 << 1) | (1 << 5);

/// A PDF without a password, ready to render.
pub struct RasterPdf {
    pdf: Pdf,
}

impl RasterPdf {
    pub fn open(bytes: Vec<u8>) -> Result<Self> {
        let pdf = Pdf::new(bytes)
            .map_err(|_| invalid("This PDF could not be read; it may be damaged or locked"))?;
        if pdf.pages().is_empty() {
            return Err(invalid("This PDF has no pages"));
        }
        Ok(Self { pdf })
    }

    /// Like `open`, for a file that may be locked. `password` is only used when needed.
    pub(crate) fn unlock(bytes: Arc<Vec<u8>>, password: &str) -> Result<Self> {
        let pdf = match Pdf::new_with_password(bytes.clone(), "") {
            Err(LoadPdfError::Decryption(_)) => Pdf::new_with_password(bytes, password),
            other => other,
        }
        .map_err(|e| match e {
            LoadPdfError::Decryption(_) => invalid("Locked: type its password, then add it again"),
            LoadPdfError::Invalid => invalid("This PDF could not be read; it may be damaged"),
        })?;
        if pdf.pages().is_empty() {
            return Err(invalid("This PDF has no pages"));
        }
        Ok(Self { pdf })
    }

    /// Whether page `index` has filled boxes, stamps or notes drawn over it.
    pub(crate) fn has_marks(&self, index: usize) -> bool {
        let Some(page) = self.pdf.pages().get(index) else {
            return false;
        };
        let Some(marks) = page.raw().get::<Array<'_>>(ANNOTS) else {
            return false;
        };
        marks.iter::<Dict<'_>>().any(|mark| {
            let link = mark
                .get::<Name<'_>>(SUBTYPE)
                .is_some_and(|name| name.as_ref() == b"Link");
            let hidden = mark.get::<u32>(F).unwrap_or(0) & NOT_SHOWN != 0;
            !link && !hidden && mark.contains_key(AP)
        })
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// The first page at `dpi` dots per inch.
    pub fn first_page_at_dpi(&self, dpi: f32) -> Result<RgbImage> {
        self.page_at_dpi(0, dpi)
    }

    /// Page `index` (from 0) at `dpi` dots per inch.
    pub fn page_at_dpi(&self, index: usize, dpi: f32) -> Result<RgbImage> {
        let (width, height) = self.page_points(index)?;
        let scale = dpi / 72.0;
        self.draw(
            index,
            scale,
            scale,
            (width * scale).ceil(),
            (height * scale).ceil(),
        )
    }

    /// The first page stretched to exactly `width` by `height` pixels.
    pub fn first_page_sized(&self, width: u32, height: u32) -> Result<RgbImage> {
        let (w, h) = self.page_points(0)?;
        let (width, height) = (width as f32, height as f32);
        // The renderer rounds down, so aim just above the wanted size.
        self.draw(0, (width + 0.01) / w, (height + 0.01) / h, width, height)
    }

    /// Width and height of page `index` in points.
    pub fn page_points(&self, index: usize) -> Result<(f32, f32)> {
        self.pdf
            .pages()
            .get(index)
            .map(|page| page.render_dimensions())
            .ok_or_else(|| invalid("This PDF has no pages"))
    }

    /// Draws just `area` of the first page, stretched to `width` by `height`
    /// pixels, straight from the PDF.
    pub fn region(&self, area: Area, width: u32, height: u32) -> Result<RgbImage> {
        let size = |v: u32| u16::try_from(v).ok().filter(|&v| v > 0);
        let (Some(w), Some(h)) = (size(width), size(height)) else {
            return Err(invalid("A card size is not valid"));
        };
        if !(area.width > 0.0 && area.height > 0.0) {
            return Err(invalid("The card area is empty"));
        }
        let page = self
            .pdf
            .pages()
            .first()
            .ok_or_else(|| invalid("This PDF has no pages"))?;
        let transform = Affine::scale_non_uniform(
            f64::from(width) / f64::from(area.width),
            f64::from(height) / f64::from(area.height),
        ) * Affine::translate((f64::from(-area.left), f64::from(-area.top)))
            * page.initial_transform(true).to_kurbo();

        let mut context = RenderContext::new(w, h);
        render_into(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &mut context,
            transform,
        );
        context.flush();
        let mut pixmap = Pixmap::new(w, h);
        context.render_with(
            &mut pixmap,
            &mut Resources::default(),
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        Ok(rgb(&pixmap, width, height))
    }

    fn draw(
        &self,
        index: usize,
        x_scale: f32,
        y_scale: f32,
        width: f32,
        height: f32,
    ) -> Result<RgbImage> {
        if !(1.0..=LIMIT).contains(&width) || !(1.0..=LIMIT).contains(&height) {
            return Err(invalid("This page is too large or too small"));
        }
        let page = self
            .pdf
            .pages()
            .get(index)
            .ok_or_else(|| invalid("This PDF has no pages"))?;
        let pixmap = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale,
                y_scale,
                bg_color: WHITE,
            },
        );

        Ok(rgb(&pixmap, width as u32, height as u32))
    }
}

/// Partial last pixels stay white.
fn rgb(pixmap: &Pixmap, width: u32, height: u32) -> RgbImage {
    let mut out = RgbImage::from_pixel(width, height, image::Rgb([255; 3]));
    let row = usize::from(pixmap.width());
    for (y, line) in pixmap.data().chunks(row.max(1)).enumerate() {
        for (x, pixel) in line.iter().enumerate() {
            if (x as u32) < width && (y as u32) < height {
                out.put_pixel(x as u32, y as u32, image::Rgb([pixel.r, pixel.g, pixel.b]));
            }
        }
    }
    out
}
