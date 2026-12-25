//! Builds the finished sheet with its cut marks.

use std::collections::HashMap;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::{Area, Picture, Sheet};
use image::RgbImage;

use crate::layout::{Layout, arrange};
use crate::photo::{Crop, cut};

fn points(mm: f32) -> f32 {
    mm * 72.0 / 25.4
}

/// `photos` holds each picture with its crop and copies.
pub fn build(
    layout: Layout,
    gap: f32,
    photos: &[(std::sync::Arc<RgbImage>, Crop, u32)],
    job: &JobContext,
) -> Result<Vec<u8>> {
    let copies: Vec<u32> = photos.iter().map(|p| p.2).collect();
    let (paper_width, paper_height) = layout.paper();
    let mut sheet = Sheet::new(points(paper_width), points(paper_height));
    let gap = gap.clamp(0.0, layout.max_gap());
    let pages = arrange(layout, &copies, gap);
    let total = pages.len();
    // One cut picture per photo and print width.
    let mut ready: HashMap<(usize, u32), Picture> = HashMap::new();
    for (number, page) in pages.iter().enumerate() {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        sheet.new_page();
        for slot in page {
            let Some((photo, crop, _)) = photos.get(slot.photo) else {
                continue;
            };
            let picture = ready
                .entry((slot.photo, slot.width as u32))
                .or_insert_with(|| Picture::new(&cut(photo, *crop, (slot.width, slot.height))));
            let area = Area {
                left: points(slot.x),
                top: points(slot.y),
                width: points(slot.width),
                height: points(slot.height),
            };
            sheet.place_picture(picture, area);
            if gap > 0.0 {
                let arm = points((gap * 0.5).min(1.5)) / 2.0;
                let half = points(gap) / 2.0;
                for x in [area.left - half, area.left + area.width + half] {
                    for y in [area.top - half, area.top + area.height + half] {
                        sheet.line((x - arm, y), (x + arm, y), 0.85, points(0.1));
                        sheet.line((x, y - arm), (x, y + arm), 0.85, points(0.1));
                    }
                }
            }
        }
        job.progress(number + 1, total);
    }
    sheet.finish()
}
