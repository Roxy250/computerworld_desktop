//! Drawing the code, plain, with a logo in the middle, or over a picture.

use cw_core::{AppError, Result};
use image::imageops::{FilterType, overlay};
use image::{DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};
use qrcode::{Color, EcLevel, QrCode};

/// Pixels for one square of the code.
const SQUARE: u32 = 12;
/// Empty squares needed round the code.
const BORDER: u32 = 4;
const WHITE: Rgb<u8> = Rgb([255; 3]);

#[derive(Default)]
pub struct Art<'a> {
    pub logo: Option<&'a DynamicImage>,
    pub background: Option<&'a DynamicImage>,
}

pub fn draw(text: &str, colour: [u8; 3], art: &Art) -> Result<RgbImage> {
    // A logo or a picture hides some squares, so ask for the most repair data.
    let level = if art.logo.is_some() || art.background.is_some() {
        EcLevel::H
    } else {
        EcLevel::M
    };
    let code = QrCode::with_error_correction_level(text, level)
        .map_err(|_| AppError::InvalidInput("Too much text for one QR code".to_owned()))?;
    let squares = code.width() as u32;
    let side = (squares + 2 * BORDER) * SQUARE;
    let mut out = RgbImage::from_pixel(side, side, WHITE);
    let inner = squares * SQUARE;
    let background = art.background.map(|picture| {
        let mut small = picture
            .resize_to_fill(inner, inner, FilterType::Lanczos3)
            .to_rgb8();
        // Faded so the dots stand out to a camera.
        for pixel in small.pixels_mut() {
            pixel.0 = pixel.0.map(|v| (u16::from(v) / 3 + 170) as u8);
        }
        small
    });
    if let Some(background) = &background {
        let at = i64::from(BORDER * SQUARE);
        overlay(&mut out, background, at, at);
    }
    let dots = code.to_colors();
    for (i, dot) in dots.iter().enumerate() {
        let (x, y) = (i as u32 % squares, i as u32 / squares);
        let paint = if *dot == Color::Dark {
            Rgb(colour)
        } else {
            WHITE
        };
        // Over a picture only the middle of an ordinary square is painted; the
        // corner and alignment marks stay whole so cameras find them.
        let small = background.is_some() && !code.is_functional(x as usize, y as usize);
        let (from, to) = if small {
            (SQUARE / 6, SQUARE * 5 / 6)
        } else {
            (0, SQUARE)
        };
        for dy in from..to {
            for dx in from..to {
                let px = (x + BORDER) * SQUARE + dx;
                let py = (y + BORDER) * SQUARE + dy;
                out.put_pixel(px, py, paint);
            }
        }
    }
    if let Some(logo) = art.logo {
        let size = inner * 22 / 100;
        let logo = logo.resize(size, size, FilterType::Lanczos3).to_rgba8();
        let pad = SQUARE / 2;
        let plate = RgbaImage::from_pixel(
            logo.width() + 2 * pad,
            logo.height() + 2 * pad,
            Rgba([255; 4]),
        );
        let mut all = DynamicImage::from(out).to_rgba8();
        for part in [&plate, &logo] {
            let x = i64::from((side - part.width()) / 2);
            let y = i64::from((side - part.height()) / 2);
            overlay(&mut all, part, x, y);
        }
        out = DynamicImage::from(all).to_rgb8();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_a_white_edge_and_refuses_too_much_text() {
        let code = draw("https://example.com", [0; 3], &Art::default()).unwrap();
        assert_eq!(code.width(), code.height());
        assert_eq!(code.get_pixel(0, 0), &WHITE);
        let corner = BORDER * SQUARE;
        assert_eq!(code.get_pixel(corner, corner), &Rgb([0; 3]));
        assert!(draw(&"x".repeat(5000), [0; 3], &Art::default()).is_err());
    }

    /// Writes sample codes so they can be read back with a QR reader:
    /// `CW_QR_SAMPLES=dir cargo test -p cw-qr samples`.
    #[test]
    fn samples() {
        let Ok(folder) = std::env::var("CW_QR_SAMPLES") else {
            return;
        };
        let busy = DynamicImage::from(RgbImage::from_fn(700, 500, |x, y| {
            Rgb([(x % 256) as u8, (y * 3 % 256) as u8, ((x * y) % 200) as u8])
        }));
        let dark = DynamicImage::from(RgbImage::from_pixel(300, 300, Rgb([20, 30, 40])));
        let text = "https://example.com/a-fairly-long-address?with=some&more=parts";
        for (name, art) in [
            ("plain", Art::default()),
            (
                "logo",
                Art {
                    logo: Some(&dark),
                    background: None,
                },
            ),
            (
                "busy",
                Art {
                    logo: None,
                    background: Some(&busy),
                },
            ),
            (
                "dark",
                Art {
                    logo: None,
                    background: Some(&dark),
                },
            ),
        ] {
            let code = draw(text, [0, 0, 110], &art).unwrap();
            code.save(format!("{folder}/{name}.png")).unwrap();
        }
    }
}
