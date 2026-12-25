//! Changing pictures to JPG or PNG.

use std::io::Cursor;

use cw_core::{AppError, Result};
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageEncoder, ImageFormat};

use crate::{Output, size_text};
use cw_print::picture::encode;
use cw_print::picture::{load, on_white};

const QUALITY: u8 = 95;

/// `longest` shrinks bigger pictures so their longer side is that many pixels.
pub fn convert(stem: &str, data: Vec<u8>, png: bool, longest: Option<u32>) -> Result<Output> {
    let loaded = load(&data)?;
    let (name, wanted) = if png {
        (format!("{stem}.png"), ImageFormat::Png)
    } else {
        (format!("{stem}.jpg"), ImageFormat::Jpeg)
    };
    let mut picture = loaded.picture;
    let resize_to = longest.filter(|&side| picture.width().max(picture.height()) > side);
    // A file that is already right is copied, so it loses nothing.
    if loaded.format == wanted && !loaded.turned && resize_to.is_none() {
        return Ok(Output {
            name,
            note: format!("{} - already in this format", size_text(data.len())),
            data,
        });
    }
    if let Some(side) = resize_to {
        picture = picture.resize(side, side, FilterType::Lanczos3);
    }
    let out = if png {
        write_png(&picture, loaded.profile)?
    } else {
        encode(
            &on_white(&picture),
            QUALITY,
            false,
            true,
            loaded.profile.as_deref(),
        )?
    };
    Ok(Output {
        name,
        note: format!(
            "{} x {}, {}",
            picture.width(),
            picture.height(),
            size_text(out.len())
        ),
        data: out,
    })
}

fn write_png(picture: &DynamicImage, profile: Option<Vec<u8>>) -> Result<Vec<u8>> {
    let failed = || AppError::InvalidInput("Could not write the PNG".to_owned());
    let eight_bit = if picture.color().has_alpha() {
        DynamicImage::from(picture.to_rgba8())
    } else {
        DynamicImage::from(picture.to_rgb8())
    };
    let mut out = Cursor::new(Vec::new());
    let mut encoder = PngEncoder::new(&mut out);
    if let Some(profile) = profile {
        // A picture without its colour profile is still usable.
        let _ = encoder.set_icc_profile(profile);
    }
    encoder
        .write_image(
            eight_bit.as_bytes(),
            eight_bit.width(),
            eight_bit.height(),
            eight_bit.color().into(),
        )
        .map_err(|_| failed())?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_and_resizes_and_copies_when_right_already() {
        let picture = image::RgbaImage::from_pixel(40, 20, image::Rgba([0, 0, 0, 0]));
        let mut gif = Cursor::new(Vec::new());
        picture.write_to(&mut gif, ImageFormat::Gif).unwrap();
        let jpg = convert("a", gif.into_inner(), false, Some(10)).unwrap();
        let back = load(&jpg.data).unwrap().picture.to_rgb8();
        assert_eq!(back.dimensions(), (10, 5));
        assert!(back.get_pixel(0, 0).0[0] > 250, "transparent becomes white");
        let again = convert("a", jpg.data.clone(), false, None).unwrap();
        assert_eq!(again.data, jpg.data);
    }
}
