//! Loading photos and cutting out the chosen part.

use std::path::Path;

use cw_core::{AppError, Result};
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage};

/// Enough for a 35x45 mm photo at 600 DPI with room to zoom, and light on RAM.
const LONGEST_SIDE: u32 = 2400;

/// The chosen part of a photo. `zoom` 1.0 is the largest frame that fits;
/// `x` and `y` are the frame's centre as fractions of the photo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            x: 0.5,
            y: 0.5,
        }
    }
}

/// The frame as fractions of the photo: left, top, width, height.
/// `shape` is width divided by height.
pub fn frame(size: (u32, u32), shape: f32, crop: Crop) -> [f32; 4] {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let (mut width, mut height) = if w / h > shape {
        (h * shape / w, 1.0)
    } else {
        (1.0, w / shape / h)
    };
    let zoom = crop.zoom.max(1.0);
    width /= zoom;
    height /= zoom;
    let left = (crop.x - width / 2.0).clamp(0.0, 1.0 - width);
    let top = (crop.y - height / 2.0).clamp(0.0, 1.0 - height);
    [left, top, width, height]
}

/// Cuts the frame for a print of `mm` size, between 300 and 600 DPI depending
/// on how much detail the photo has. A narrower print (stamp) is trimmed from
/// the middle of the passport frame, so one choice of crop serves both.
pub fn cut(photo: &RgbImage, crop: Crop, mm: (f32, f32)) -> RgbImage {
    let size = photo.dimensions();
    let [left, top, width, height] = frame(size, 35.0 / 45.0, crop);
    let (mut x, mut y) = (left * size.0 as f32, top * size.1 as f32);
    let (mut w, mut h) = (width * size.0 as f32, height * size.1 as f32);
    let shape = mm.0 / mm.1;
    if w / h > shape {
        x += (w - h * shape) / 2.0;
        w = h * shape;
    } else {
        y += (h - w / shape) / 2.0;
        h = w / shape;
    }
    let part = image::imageops::crop_imm(
        photo,
        x.round() as u32,
        y.round() as u32,
        (w.round() as u32).max(1),
        (h.round() as u32).max(1),
    )
    .to_image();
    let dpi = (w / (mm.0 / 25.4)).clamp(300.0, 600.0);
    image::imageops::resize(
        &part,
        (mm.0 / 25.4 * dpi).round() as u32,
        (mm.1 / 25.4 * dpi).round() as u32,
        FilterType::Lanczos3,
    )
}

/// Opens a photo upright (as the camera saw it), with transparency on white.
pub fn load(path: &Path) -> Result<RgbImage> {
    let bad = |e: image::ImageError| AppError::InvalidInput(format!("Not a usable photo: {e}"));
    let mut decoder = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|e| AppError::InvalidInput(format!("Could not open: {e}")))?
        .into_decoder()
        .map_err(bad)?;
    let orientation = decoder.orientation().map_err(bad)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(bad)?;
    picture.apply_orientation(orientation);
    if picture.width().max(picture.height()) > LONGEST_SIDE {
        picture = picture.resize(LONGEST_SIDE, LONGEST_SIDE, FilterType::CatmullRom);
    }
    Ok(on_white(&picture))
}

fn on_white(picture: &DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let rgba = picture.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let mix = |c: u8| ((u32::from(c) * u32::from(a) + 255 * u32::from(255 - a)) / 255) as u8;
        image::Rgb([mix(r), mix(g), mix(b)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_centred_and_never_leaves_the_photo() {
        let [left, top, width, height] = frame((1000, 900), 35.0 / 45.0, Crop::default());
        assert!((width - 0.7).abs() < 0.001 && (height - 1.0).abs() < 0.001);
        assert!((left - 0.15).abs() < 0.001 && top.abs() < 0.001);
        let corner = Crop {
            zoom: 2.0,
            x: 5.0,
            y: -5.0,
        };
        let [left, top, width, _] = frame((1000, 900), 35.0 / 45.0, corner);
        assert!((left + width - 1.0).abs() < 0.001 && top == 0.0);
    }

    #[test]
    fn cut_has_the_print_shape() {
        let photo = RgbImage::new(600, 600);
        assert_eq!(
            cut(&photo, Crop::default(), (35.0, 45.0)).dimensions(),
            (467, 600)
        );
        let stamp = cut(&photo, Crop::default(), (20.0, 25.0));
        assert!((stamp.width() as f32 / stamp.height() as f32 - 0.8).abs() < 0.01);
    }
}
