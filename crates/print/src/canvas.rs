//! Small picture operations for card pictures.

use image::imageops::{FilterType, replace};
use image::{Rgb, RgbImage};

pub fn blank(width: u32, height: u32, color: [u8; 3]) -> RgbImage {
    RgbImage::from_pixel(width, height, Rgb(color))
}

pub fn paste(canvas: &mut RgbImage, picture: &RgbImage, x: u32, y: u32) {
    replace(canvas, picture, i64::from(x), i64::from(y));
}

/// Stretches to exactly this size (Lanczos).
pub fn resize(picture: &RgbImage, width: u32, height: u32) -> RgbImage {
    image::imageops::resize(picture, width, height, FilterType::Lanczos3)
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
