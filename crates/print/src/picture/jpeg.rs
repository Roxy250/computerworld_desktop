//! Writing JPEGs, and telling grey pictures from colour ones.

use cw_core::{AppError, Result};
use image::RgbImage;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

fn failed() -> AppError {
    AppError::InvalidInput("This picture is too large to save as JPG".to_owned())
}

/// True when the colour differences are no more than scanner noise.
pub fn is_grey(picture: &RgbImage) -> bool {
    let coloured = picture
        .pixels()
        .filter(|p| {
            let [r, g, b] = p.0;
            r.max(g).max(b) - r.min(g).min(b) > 24
        })
        .count();
    // Even a small stamp or signature in colour keeps the page in colour.
    coloured * 5000 < (picture.width() * picture.height()) as usize
}

/// `sharp_colour` keeps colour at full detail, for conversions; otherwise
/// colour is stored at half detail, which is much smaller.
pub fn encode(
    picture: &RgbImage,
    quality: u8,
    grey: bool,
    sharp_colour: bool,
    profile: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let width = u16::try_from(picture.width()).map_err(|_| failed())?;
    let height = u16::try_from(picture.height()).map_err(|_| failed())?;
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, quality);
    encoder.set_sampling_factor(if sharp_colour {
        SamplingFactor::F_1_1
    } else {
        SamplingFactor::F_2_2
    });
    encoder.set_optimized_huffman_tables(true);
    if grey {
        let luma = image::imageops::grayscale(picture);
        encoder
            .encode(luma.as_raw(), width, height, ColorType::Luma)
            .map_err(|_| failed())?;
    } else {
        if let Some(profile) = profile {
            encoder.add_icc_profile(profile).map_err(|_| failed())?;
        }
        encoder
            .encode(picture.as_raw(), width, height, ColorType::Rgb)
            .map_err(|_| failed())?;
    }
    Ok(out)
}
