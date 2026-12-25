//! Reading pictures: turned the right way up, with what is needed to save them.

use std::io::Cursor;

use cw_core::{AppError, Result};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};

pub struct Loaded {
    pub picture: DynamicImage,
    pub format: ImageFormat,
    /// The camera saved it sideways and it has been turned.
    pub turned: bool,
    /// Colour profile, kept only when it describes RGB colours.
    pub profile: Option<Vec<u8>>,
}

fn unreadable() -> AppError {
    AppError::InvalidInput("Not a picture this tool can read, or the file is damaged".to_owned())
}

pub fn load(data: &[u8]) -> Result<Loaded> {
    let reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| unreadable())?;
    let format = reader.format().ok_or_else(unreadable)?;
    let mut decoder = reader.into_decoder().map_err(|_| unreadable())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let profile = decoder
        .icc_profile()
        .ok()
        .flatten()
        .filter(|p| p.get(16..20) == Some(b"RGB ".as_slice()));
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| unreadable())?;
    picture.apply_orientation(orientation);
    Ok(Loaded {
        picture,
        format,
        turned: orientation != Orientation::NoTransforms,
        profile,
    })
}

/// Width divided by height as it will be shown, without decoding the picture.
pub fn shape(data: &[u8]) -> Result<f32> {
    let mut decoder = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| unreadable())?
        .into_decoder()
        .map_err(|_| unreadable())?;
    let (mut width, mut height) = decoder.dimensions();
    if matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH)
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    Ok(width as f32 / height as f32)
}

/// Transparent parts become white, as on paper.
pub fn on_white(picture: &DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let rgba = picture.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let mix = |c: u8| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        image::Rgb([mix(r), mix(g), mix(b)])
    })
}
