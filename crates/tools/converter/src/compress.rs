//! Making a picture or PDF fit under a size limit.

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::{Area, Picture, RasterPdf, RgbImage, Sheet};
use image::imageops::{FilterType, resize};

use crate::{Output, size_text};
use cw_print::picture::{encode, is_grey};
use cw_print::picture::{load, on_white};

/// Below this a picture looks blocky, so shrink it instead.
const GOOD_QUALITY: u8 = 45;
const BEST_QUALITY: u8 = 92;
const LAST_RESORT: u8 = 20;
const SMALLEST_SIDE: u32 = 200;

/// The best quality at this size that fits `limit`, if any does.
fn best_fit(picture: &RgbImage, grey: bool, low: u8, limit: usize) -> Result<Option<Vec<u8>>> {
    let (mut low, mut high) = (low, BEST_QUALITY);
    let mut best = None;
    while low <= high {
        let middle = (low + high) / 2;
        let data = encode(picture, middle, grey, false, None)?;
        if data.len() <= limit {
            best = Some(data);
            low = middle + 1;
        } else {
            high = middle - 1;
        }
    }
    Ok(best)
}

/// The original is kept when it already fits or cannot be made smaller.
fn keep(name: &str, data: Vec<u8>, note: &str) -> Output {
    Output {
        name: name.to_owned(),
        note: format!("{} - {note}", size_text(data.len())),
        data,
    }
}

fn result(name: String, data: Vec<u8>, before: usize, limit: usize) -> Output {
    let missed = if data.len() > limit {
        " - could not reach the limit"
    } else {
        ""
    };
    Output {
        name,
        note: format!("{} to {}{missed}", size_text(before), size_text(data.len())),
        data,
    }
}

pub fn picture(stem: &str, original: &str, data: Vec<u8>, limit: usize) -> Result<Output> {
    if data.len() <= limit {
        return Ok(keep(original, data, "already small enough, unchanged"));
    }
    let loaded = load(&data)?;
    let full = on_white(&loaded.picture);
    let grey = is_grey(&full);
    let mut scale = 1.0_f32;
    let mut current = full.clone();
    let smaller = loop {
        if let Some(found) = best_fit(&current, grey, GOOD_QUALITY, limit)? {
            break found;
        }
        scale *= 0.85;
        let width = (full.width() as f32 * scale).round() as u32;
        let height = (full.height() as f32 * scale).round() as u32;
        if width.max(height) < SMALLEST_SIDE || width.min(height) == 0 {
            break match best_fit(&current, grey, LAST_RESORT, limit)? {
                Some(found) => found,
                None => encode(&current, LAST_RESORT, grey, false, None)?,
            };
        }
        current = resize(&full, width, height, FilterType::Lanczos3);
    };
    if smaller.len() >= data.len() {
        return Ok(keep(original, data, "could not be made smaller, unchanged"));
    }
    Ok(result(
        format!("{stem} small.jpg"),
        smaller,
        data.len(),
        limit,
    ))
}

/// Page resolutions to try, best first, each with its JPEG qualities.
const STEPS: [(f32, &[u8]); 4] = [
    (150.0, &[80, 65, 50]),
    (120.0, &[65, 50]),
    (100.0, &[55, 40]),
    (72.0, &[50, 30]),
];
/// Room for the PDF's own structure, per page.
const PAGE_OVERHEAD: usize = 700;

/// Pages become pictures, as in the old script, but only when needed.
pub fn pdf(
    stem: &str,
    original: &str,
    data: Vec<u8>,
    limit: usize,
    job: &JobContext,
) -> Result<Output> {
    if data.len() <= limit {
        return Ok(keep(original, data, "already small enough, unchanged"));
    }
    let source = RasterPdf::open(data.clone())?;
    let pages = source.page_count();
    let mut chosen: Vec<Vec<u8>> = Vec::new();
    for (dpi, qualities) in STEPS {
        // One set of page pictures per quality at this resolution.
        let mut sets = vec![Vec::with_capacity(pages); qualities.len()];
        for index in 0..pages {
            if job.is_cancelled() {
                return Err(AppError::Cancelled);
            }
            let page = source.page_at_dpi(index, dpi)?;
            let grey = is_grey(&page);
            for (set, &quality) in sets.iter_mut().zip(qualities) {
                set.push(encode(&page, quality, grey, false, None)?);
            }
        }
        let size = |set: &Vec<Vec<u8>>| set.iter().map(|p| p.len() + PAGE_OVERHEAD).sum::<usize>();
        let fits = sets.iter().position(|set| size(set) <= limit);
        let found = fits.is_some();
        chosen = sets.swap_remove(fits.unwrap_or(qualities.len() - 1));
        if found {
            break;
        }
    }
    let smaller = build(&source, chosen)?;
    if smaller.len() >= data.len() {
        return Ok(keep(original, data, "could not be made smaller, unchanged"));
    }
    Ok(result(
        format!("{stem} small.pdf"),
        smaller,
        data.len(),
        limit,
    ))
}

/// A PDF with one JPEG filling each page, at the source page sizes.
pub fn build(source: &RasterPdf, pages: Vec<Vec<u8>>) -> Result<Vec<u8>> {
    let mut sheet = Sheet::new(595.0, 842.0);
    for (index, jpeg) in pages.into_iter().enumerate() {
        let (width, height) = source.page_points(index)?;
        sheet.new_page_sized(width, height);
        sheet.place_picture(
            &Picture::jpeg(jpeg)?,
            Area {
                left: 0.0,
                top: 0.0,
                width,
                height,
            },
        );
    }
    sheet.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A noisy picture, hard to compress, as a PNG file.
    fn noisy() -> Vec<u8> {
        let picture = RgbImage::from_fn(600, 400, |x, y| {
            let v = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)) as u8;
            image::Rgb([v, v.wrapping_add(x as u8), v / 2])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn picture_fits_the_limit_and_small_ones_are_untouched() {
        let data = noisy();
        let out = picture("a", "a.png", data.clone(), 40 * 1024).unwrap();
        assert!(out.data.len() <= 40 * 1024, "{}", out.note);
        assert_eq!(out.name, "a small.jpg");
        let same = picture("a", "a.png", data.clone(), data.len()).unwrap();
        assert_eq!((same.name.as_str(), same.data), ("a.png", data));
    }
}
