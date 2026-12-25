//! PDF pages as JPG files, or as a flat PDF where each page is one picture.

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::RasterPdf;

use crate::{Output, compress, size_text};
use cw_print::picture::{encode, is_grey};

const PHOTO_QUALITY: u8 = 92;
const FLAT_QUALITY: u8 = 90;

pub fn export(
    stem: &str,
    data: Vec<u8>,
    flat: bool,
    dpi: u16,
    page_progress: bool,
    job: &JobContext,
) -> Result<Vec<Output>> {
    let source = RasterPdf::open(data)?;
    let total = source.page_count();
    let mut pages = Vec::with_capacity(total);
    for index in 0..total {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let page = source.page_at_dpi(index, f32::from(dpi))?;
        let (quality, grey) = if flat {
            (FLAT_QUALITY, is_grey(&page))
        } else {
            (PHOTO_QUALITY, false)
        };
        pages.push(encode(&page, quality, grey, !flat, None)?);
        if page_progress {
            job.progress(index + 1, total);
        }
    }
    if flat {
        let data = compress::build(&source, pages)?;
        return Ok(vec![Output {
            name: format!("{stem} flat.pdf"),
            note: format!("{total} page(s), {}", size_text(data.len())),
            data,
        }]);
    }
    Ok(pages
        .into_iter()
        .enumerate()
        .map(|(index, data)| Output {
            name: format!("{stem}_page{}.jpg", index + 1),
            note: size_text(data.len()),
            data,
        })
        .collect())
}
