//! The picture operations the Python tools use from Pillow, with the same
//! rounding, and saving finished pictures as PDF pages.

use cw_core::Result;
use image::imageops::{FilterType, replace};
use image::{Rgb, RgbImage};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use krilla::geom::Size;
use krilla::page::PageSettings;

use crate::source::invalid;

pub fn blank(width: u32, height: u32, color: [u8; 3]) -> RgbImage {
    RgbImage::from_pixel(width, height, Rgb(color))
}

pub fn paste(canvas: &mut RgbImage, picture: &RgbImage, x: u32, y: u32) {
    replace(canvas, picture, i64::from(x), i64::from(y));
}

/// The rectangle from (`left`, `top`) up to (`right`, `bottom`). Anything
/// outside the picture is black, as in Pillow.
pub fn crop(picture: &RgbImage, left: u32, top: u32, right: u32, bottom: u32) -> RgbImage {
    let mut out = blank(
        right.saturating_sub(left),
        bottom.saturating_sub(top),
        [0; 3],
    );
    replace(&mut out, picture, -i64::from(left), -i64::from(top));
    out
}

/// Stretches to exactly this size (Lanczos).
pub fn resize(picture: &RgbImage, width: u32, height: u32) -> RgbImage {
    image::imageops::resize(picture, width, height, FilterType::Lanczos3)
}

/// Fits inside the size without stretching and fills the rest with `color`.
pub fn pad(picture: &RgbImage, width: u32, height: u32, color: [u8; 3]) -> RgbImage {
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    let (to_w, to_h) = (f64::from(width), f64::from(height));
    if w <= 0.0 || h <= 0.0 {
        return blank(width, height, color);
    }
    let (mut new_w, mut new_h) = (width, height);
    if w / h > to_w / to_h {
        new_h = (h / w * to_w).round_ties_even() as u32;
    } else if w / h < to_w / to_h {
        new_w = (w / h * to_h).round_ties_even() as u32;
    }
    let small = resize(picture, new_w.max(1), new_h.max(1));
    let mut out = blank(width, height, color);
    let x = (f64::from(width.saturating_sub(small.width())) * 0.5).round_ties_even() as u32;
    let y = (f64::from(height.saturating_sub(small.height())) * 0.5).round_ties_even() as u32;
    paste(&mut out, &small, x, y);
    out
}

/// Adds a border of `size` pixels on every side.
pub fn expand(picture: &RgbImage, size: u32, color: [u8; 3]) -> RgbImage {
    let mut out = blank(
        picture.width() + 2 * size,
        picture.height() + 2 * size,
        color,
    );
    paste(&mut out, picture, size, size);
    out
}

/// A one-pixel dashed line across the picture: 11 pixels drawn every 20.
pub fn dashed_line(canvas: &mut RgbImage, y: u32, color: [u8; 3]) {
    if y >= canvas.height() {
        return;
    }
    for x in 0..canvas.width() {
        if x % 20 <= 10 {
            canvas.put_pixel(x, y, Rgb(color));
        }
    }
}

/// JPEG bytes. `full_color` keeps colour at full resolution (4:4:4).
pub fn jpeg(picture: &RgbImage, quality: u8, full_color: bool) -> Result<Vec<u8>> {
    let failed = || invalid("Could not save the page picture");
    let width = u16::try_from(picture.width()).map_err(|_| failed())?;
    let height = u16::try_from(picture.height()).map_err(|_| failed())?;
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, quality);
    encoder.set_sampling_factor(if full_color {
        SamplingFactor::F_1_1
    } else {
        SamplingFactor::F_2_2
    });
    encoder
        .encode(picture.as_raw(), width, height, ColorType::Rgb)
        .map_err(|_| failed())?;
    Ok(out)
}

/// A PDF with one full-page JPEG on each page. The page size is in points.
pub fn jpeg_pages_to_pdf(pages: Vec<Vec<u8>>, width: f32, height: f32) -> Result<Vec<u8>> {
    let failed = || invalid("Could not build the PDF");
    let settings = PageSettings::from_wh(width, height).ok_or_else(failed)?;
    let size = Size::from_wh(width, height).ok_or_else(failed)?;
    let mut doc = krilla::Document::new();
    for data in pages {
        let image = krilla::image::Image::from_jpeg(data.into(), false).map_err(|_| failed())?;
        let mut page = doc.start_page_with(settings.clone());
        let mut surface = page.surface();
        surface.draw_image(image, size);
        surface.finish();
        page.finish();
    }
    doc.finish().map_err(|_| failed())
}
