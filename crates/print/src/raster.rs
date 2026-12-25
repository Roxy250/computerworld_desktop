//! Turns a PDF page into a picture, for the tools that cut cards out of one.

use cw_core::Result;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, hayro_syntax::Pdf, render};
use image::RgbImage;

use crate::source::invalid;

/// Largest side of a rendered page, in pixels.
const LIMIT: f32 = 12_000.0;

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

        // Partial last pixels stay white.
        let mut out = RgbImage::from_pixel(width as u32, height as u32, image::Rgb([255; 3]));
        let row = usize::from(pixmap.width());
        for (y, line) in pixmap.data().chunks(row.max(1)).enumerate() {
            for (x, pixel) in line.iter().enumerate() {
                if (x as u32) < out.width() && (y as u32) < out.height() {
                    out.put_pixel(x as u32, y as u32, image::Rgb([pixel.r, pixel.g, pixel.b]));
                }
            }
        }
        Ok(out)
    }
}
