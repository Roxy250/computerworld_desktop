//! Cutting the chosen part and saving it at the form's size.

use cw_core::{AppError, Result};
use cw_print::picture::encode;
use image::imageops::{FilterType, crop_imm, overlay, resize};
use image::{Rgb, RgbImage};

use crate::clean::{trim, whiten};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Photo,
    Signature,
    Thumb,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Photo, Kind::Signature, Kind::Thumb];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Photo => "Photo",
            Kind::Signature => "Signature",
            Kind::Thumb => "Thumb print",
        }
    }
}

/// What the form asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    pub width: u32,
    pub height: u32,
    /// 0 when the form has no lower limit.
    pub min_kb: u32,
    pub max_kb: u32,
}

/// Left, top, width and height as fractions of the picture.
pub type Selection = [f32; 4];

/// The pixels that will be used. A photo keeps the form's shape, so it grows
/// around the selection; signatures and thumb prints use exactly what was
/// selected.
pub fn region(kind: Kind, selection: Option<Selection>, size: (u32, u32), spec: Spec) -> [u32; 4] {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let [left, top, width, height] = selection.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let (mut x, mut y, mut rw, mut rh) = (left * w, top * h, width * w, height * h);
    if kind == Kind::Photo {
        let shape = spec.width.max(1) as f32 / spec.height.max(1) as f32;
        let (cx, cy) = (x + rw / 2.0, y + rh / 2.0);
        // With nothing selected, the largest centred frame.
        let wanted = if selection.is_some() {
            rw.max(rh * shape)
        } else {
            f32::MAX
        };
        rw = wanted.min(w).min(h * shape);
        rh = rw / shape;
        x = (cx - rw / 2.0).clamp(0.0, (w - rw).max(0.0));
        y = (cy - rh / 2.0).clamp(0.0, (h - rh).max(0.0));
    }
    let x = (x.round().max(0.0) as u32).min(size.0.saturating_sub(1));
    let y = (y.round().max(0.0) as u32).min(size.1.saturating_sub(1));
    [
        x,
        y,
        (rw.round() as u32).clamp(1, size.0 - x),
        (rh.round() as u32).clamp(1, size.1 - y),
    ]
}

/// The finished picture at exactly the form's pixel size.
pub fn render(
    picture: &RgbImage,
    kind: Kind,
    selection: Option<Selection>,
    strength: f32,
    spec: Spec,
) -> RgbImage {
    let [x, y, w, h] = region(kind, selection, picture.dimensions(), spec);
    let part = crop_imm(picture, x, y, w, h).to_image();
    let (width, height) = (spec.width.max(1), spec.height.max(1));
    if kind == Kind::Photo {
        return resize(&part, width, height, FilterType::Lanczos3);
    }
    let ink = trim(&whiten(&part, strength, kind == Kind::Thumb));
    // Fit inside the form's shape; the rest stays white.
    let scale = (width as f32 / ink.width() as f32).min(height as f32 / ink.height() as f32);
    let fit_w = ((ink.width() as f32 * scale).round() as u32).clamp(1, width);
    let fit_h = ((ink.height() as f32 * scale).round() as u32).clamp(1, height);
    let ink = resize(&ink, fit_w, fit_h, FilterType::Lanczos3);
    let mut out = RgbImage::from_pixel(width, height, Rgb([255; 3]));
    overlay(
        &mut out,
        &ink,
        i64::from((width - fit_w) / 2),
        i64::from((height - fit_h) / 2),
    );
    out
}

/// Grows a JPEG to at least `size` bytes with comment blocks, which do not
/// change the picture. Some forms refuse files that are too small.
fn pad(data: &mut Vec<u8>, size: usize) {
    while data.len() < size {
        let text = (size - data.len()).saturating_sub(4).clamp(1, 65_533);
        let mut block = vec![0xFF, 0xFE];
        block.extend_from_slice(&((text + 2) as u16).to_be_bytes());
        block.resize(block.len() + text, b' ');
        // Just after the JFIF header, which must stay first.
        let at = match data.get(2..6) {
            Some(&[0xFF, 0xE0, high, low]) => 4 + usize::from(u16::from_be_bytes([high, low])),
            _ => 2,
        };
        data.splice(at.min(data.len())..at.min(data.len()), block);
    }
}

/// The best JPEG within the form's size limits.
pub fn jpeg(picture: &RgbImage, grey: bool, spec: Spec) -> Result<Vec<u8>> {
    let max = spec.max_kb as usize * 1024;
    let min = spec.min_kb as usize * 1024;
    if min > max {
        return Err(AppError::InvalidInput(
            "The smallest size is more than the largest".to_owned(),
        ));
    }
    for quality in (30..=95).rev().step_by(5) {
        let mut data = encode(picture, quality, grey, false, None)?;
        if data.len() <= max {
            pad(&mut data, min);
            return Ok(data);
        }
    }
    Err(AppError::InvalidInput(
        "Too big for that limit. Use fewer pixels or allow more KB.".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: Spec = Spec {
        width: 140,
        height: 60,
        min_kb: 10,
        max_kb: 20,
    };

    #[test]
    fn exact_pixels_and_size_between_the_limits() {
        let picture = RgbImage::from_pixel(600, 400, Rgb([200; 3]));
        for kind in Kind::ALL {
            let out = render(&picture, kind, Some([0.1, 0.1, 0.5, 0.5]), 0.4, SPEC);
            assert_eq!(out.dimensions(), (140, 60));
            let data = jpeg(&out, kind == Kind::Thumb, SPEC).unwrap();
            assert!(
                (10 * 1024..=20 * 1024).contains(&data.len()),
                "{}",
                data.len()
            );
            assert_eq!(cw_print::picture::load(&data).unwrap().picture.width(), 140);
        }
    }

    #[test]
    fn photo_keeps_the_form_shape_inside_the_picture() {
        let [x, y, w, h] = region(Kind::Photo, Some([0.9, 0.9, 0.1, 0.1]), (600, 400), SPEC);
        assert!(x + w <= 600 && y + h <= 400);
        assert!((w as f32 / h as f32 - 140.0 / 60.0).abs() < 0.05);
    }
}
