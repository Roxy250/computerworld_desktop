//! Cutting a box out of a scan and saving it under a size limit.

use cw_core::{AppError, Result};
use cw_print::picture::encode;
use image::RgbImage;
use image::imageops::{FilterType, crop_imm, resize};

use crate::detect::Area;

/// Lower the quality, then the size, until under `limit` bytes.
pub fn under(mut picture: RgbImage, limit: usize) -> Result<Vec<u8>> {
    loop {
        for quality in (10..=95).rev().step_by(5) {
            let data = encode(&picture, quality, false, false, None)?;
            if data.len() <= limit {
                return Ok(data);
            }
        }
        let (w, h) = picture.dimensions();
        if w.min(h) < 40 {
            return Err(AppError::InvalidInput(
                "The KB limit is too small".to_owned(),
            ));
        }
        picture = resize(&picture, w * 9 / 10, h * 9 / 10, FilterType::Lanczos3);
    }
}

/// The part of the full scan inside a box.
pub fn cut(picture: &RgbImage, [x, y, w, h]: Area) -> RgbImage {
    let (pw, ph) = (picture.width() as f32, picture.height() as f32);
    let left = ((x * pw) as u32).min(picture.width().saturating_sub(1));
    let top = ((y * ph) as u32).min(picture.height().saturating_sub(1));
    let width = ((w * pw) as u32).clamp(1, picture.width() - left);
    let height = ((h * ph) as u32).clamp(1, picture.height() - top);
    crop_imm(picture, left, top, width, height).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_stays_inside_and_under_the_limit() {
        let picture = RgbImage::from_fn(600, 400, |x, y| {
            image::Rgb([
                (x * 7 % 255) as u8,
                (y * 13 % 255) as u8,
                ((x + y) % 255) as u8,
            ])
        });
        let part = cut(&picture, [0.5, 0.5, 0.9, 0.9]);
        assert_eq!(part.dimensions(), (300, 200));
        assert!(under(part, 8 * 1024).unwrap().len() <= 8 * 1024);
    }
}
