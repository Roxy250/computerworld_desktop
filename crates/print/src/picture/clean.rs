//! Turning the paper pure white without losing the ink.
//!
//! The paper's brightness is estimated all over the picture and divided out,
//! so shadows and yellow paper go white while pen strokes and ridges stay.

use image::imageops::{FilterType, resize};
use image::{Rgb, RgbImage};

/// The paper colour all over the picture. Blocks are the longer side divided by
/// `parts`: they must be much wider than the marks on the paper.
pub fn paper(picture: &RgbImage, parts: u32) -> RgbImage {
    let (width, height) = picture.dimensions();
    let block = (width.max(height) / parts.max(1)).max(8);
    let (columns, rows) = (width.div_ceil(block), height.div_ceil(block));
    let bright = RgbImage::from_fn(columns, rows, |column, row| {
        let mut counts = [[0_u32; 256]; 3];
        let mut total = 0;
        for y in row * block..((row + 1) * block).min(height) {
            for x in column * block..((column + 1) * block).min(width) {
                for (count, &value) in counts.iter_mut().zip(&picture.get_pixel(x, y).0) {
                    count[usize::from(value)] += 1;
                }
                total += 1;
            }
        }
        // The level only the brightest tenth exceed: paper, not ink or glare.
        Rgb(counts.map(|count| {
            let mut above = 0;
            let level = (0..256).rev().find(|&level| {
                above += count[level];
                above * 10 >= total
            });
            level.unwrap_or(255) as u8
        }))
    });
    // A block filled with ink borrows the paper colour next to it.
    let spread = RgbImage::from_fn(columns, rows, |column, row| {
        let mut best = [0_u8; 3];
        for y in row.saturating_sub(1)..(row + 2).min(rows) {
            for x in column.saturating_sub(1)..(column + 2).min(columns) {
                for (best, &value) in best.iter_mut().zip(&bright.get_pixel(x, y).0) {
                    *best = (*best).max(value);
                }
            }
        }
        Rgb(best)
    });
    resize(&spread, width, height, FilterType::Triangle)
}

/// `strength` from 0 to 1: higher removes more of the faint marks. `grey`
/// drops colour, for thumb prints.
pub fn whiten(picture: &RgbImage, strength: f32, grey: bool) -> RgbImage {
    let paper = paper(picture, 16);
    // Anything at least this close to the paper colour becomes pure white.
    let white = 0.93 - 0.3 * strength.clamp(0.0, 1.0);
    let black = 0.25;
    let level = |ratio: f32| (((ratio - black) / (white - black)).clamp(0.0, 1.0) * 255.0) as u8;
    let mut out = RgbImage::new(picture.width(), picture.height());
    for ((to, from), paper) in out.pixels_mut().zip(picture.pixels()).zip(paper.pixels()) {
        let mut ratio = [0.0; 3];
        for ((ratio, &value), &paper) in ratio.iter_mut().zip(&from.0).zip(&paper.0) {
            *ratio = f32::from(value) / f32::from(paper.max(1));
        }
        let [r, g, b] = ratio;
        let light = 0.3 * r + 0.59 * g + 0.11 * b;
        *to = if light >= white {
            Rgb([255; 3])
        } else if grey {
            Rgb([level(light); 3])
        } else {
            Rgb(ratio.map(level))
        };
    }
    out
}

fn is_ink(pixel: &Rgb<u8>) -> bool {
    let [r, g, b] = pixel.0;
    u32::from(r) * 30 + u32::from(g) * 59 + u32::from(b) * 11 < 200 * 100
}

/// Cuts the white border away, ignoring stray specks. Unchanged when there is
/// no ink to be found.
pub fn trim(picture: &RgbImage) -> RgbImage {
    let (width, height) = picture.dimensions();
    let mut columns = vec![0_u32; width as usize];
    let mut rows = vec![0_u32; height as usize];
    for (x, y, pixel) in picture.enumerate_pixels() {
        if is_ink(pixel)
            && let (Some(column), Some(row)) =
                (columns.get_mut(x as usize), rows.get_mut(y as usize))
        {
            *column += 1;
            *row += 1;
        }
    }
    let span = |counts: &[u32]| {
        let first = counts.iter().position(|&c| c >= 3)?;
        let last = counts.iter().rposition(|&c| c >= 3)?;
        Some((first as u32, last as u32))
    };
    let (Some((left, right)), Some((top, bottom))) = (span(&columns), span(&rows)) else {
        return picture.clone();
    };
    let margin = ((right - left).max(bottom - top) / 25).max(2);
    let (left, top) = (left.saturating_sub(margin), top.saturating_sub(margin));
    let right = (right + margin + 1).min(width);
    let bottom = (bottom + margin + 1).min(height);
    image::imageops::crop_imm(picture, left, top, right - left, bottom - top).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yellowish paper in uneven light, with a faint-blue pen line.
    fn signature() -> RgbImage {
        RgbImage::from_fn(400, 200, |x, y| {
            let light = 1.0 - x as f32 / 900.0;
            let ink = (95..105).contains(&y) && (100..300).contains(&x);
            let colour = if ink {
                [40.0, 50.0, 150.0]
            } else {
                [235.0, 225.0, 190.0]
            };
            Rgb(colour.map(|c: f32| (c * light) as u8))
        })
    }

    #[test]
    fn shaded_paper_turns_pure_white_and_ink_stays_blue() {
        let out = whiten(&signature(), 0.4, false);
        for (x, y) in [(0, 0), (399, 0), (0, 199), (399, 199), (200, 60)] {
            assert_eq!(out.get_pixel(x, y).0, [255; 3], "at {x},{y}");
        }
        let [r, _, b] = out.get_pixel(200, 100).0;
        assert!(r < 60 && b > r + 60, "{r} {b}");
        let cut = trim(&out);
        assert!(
            cut.width() < 230 && cut.height() < 40,
            "{:?}",
            cut.dimensions()
        );
    }

    #[test]
    fn grey_output_has_no_colour() {
        let out = whiten(&signature(), 0.4, true);
        assert!(out.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]));
    }
}
