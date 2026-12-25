//! Turning a layout and the pictures into a PDF.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Cursor;
use std::path::PathBuf;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::picture::{encode, load, on_white};
use cw_print::{Area, Picture, Sheet};
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat};

use crate::layout::{self, Page, Rect};

const POINTS: f32 = 72.0 / 25.4;
/// Pixels per millimetre, about 300 DPI.
const DETAIL: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Grid,
    Six,
    Polaroid,
    Stickers,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Grid, Style::Six, Style::Polaroid, Style::Stickers];

    pub fn name(self) -> &'static str {
        match self {
            Style::Grid => "Photo grid",
            Style::Six => "2x3 sheet",
            Style::Polaroid => "Polaroid",
            Style::Stickers => "Stickers",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub style: Style,
    /// Grid: photo width and height in mm, how many in all, and whether to
    /// crop instead of leaving white.
    pub grid: (f32, f32),
    pub total: usize,
    pub crop: bool,
    /// 2x3: the wider 73 x 85 shape instead of 2:3, and a page background.
    pub wide: bool,
    pub background: Option<PathBuf>,
    /// Stickers: width and gap in mm.
    pub width: f32,
    pub gap: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            style: Style::Grid,
            grid: (60.0, 63.2),
            total: 36,
            crop: false,
            wide: false,
            background: None,
            width: 50.0,
            gap: 3.0,
        }
    }
}

fn area([x, y, w, h]: Rect) -> Area {
    Area {
        left: x * POINTS,
        top: y * POINTS,
        width: w * POINTS,
        height: h * POINTS,
    }
}

fn png(picture: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    picture
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|_| AppError::InvalidInput("A picture could not be prepared".to_owned()))?;
    Ok(out.into_inner())
}

/// A photo cut (or padded) to exactly the shape of its space.
fn photo(data: &[u8], size: (f32, f32), crop: bool, turn_wide: bool) -> Result<Picture> {
    let mut picture = DynamicImage::from(on_white(&load(data)?.picture));
    if turn_wide && picture.width() > picture.height() {
        picture = picture.rotate270();
    }
    let pixels = (
        (size.0 * DETAIL).round().max(1.0) as u32,
        (size.1 * DETAIL).round().max(1.0) as u32,
    );
    let out = if crop {
        picture
            .resize_to_fill(pixels.0, pixels.1, FilterType::Lanczos3)
            .to_rgb8()
    } else {
        let fitted = picture
            .resize(pixels.0, pixels.1, FilterType::Lanczos3)
            .to_rgb8();
        let mut canvas = cw_print::canvas::blank(pixels.0, pixels.1, [255; 3]);
        cw_print::canvas::paste(
            &mut canvas,
            &fitted,
            (pixels.0 - fitted.width().min(pixels.0)) / 2,
            (pixels.1 - fitted.height().min(pixels.1)) / 2,
        );
        canvas
    };
    Picture::jpeg(encode(&out, 95, false, true, None)?)
}

/// A see-through sticker keeps its transparency.
fn sticker(data: &[u8], turned: bool) -> Result<Picture> {
    let loaded = load(data)?;
    let mut picture = loaded.picture;
    if turned {
        picture = picture.rotate90();
    }
    if loaded.format == ImageFormat::Jpeg && !loaded.turned && !turned {
        return Picture::jpeg(data.to_vec());
    }
    Picture::png(png(&picture)?)
}

fn read(path: &PathBuf) -> Result<Vec<u8>> {
    std::fs::read(path)
        .map_err(|e| AppError::InvalidInput(format!("{}: {e}", cw_core::files::name(path))))
}

/// `photos` are each file with its number of copies (not used by the grid).
pub fn arrange(options: &Options, photos: &[(PathBuf, u32)]) -> Result<Vec<Page>> {
    let order: Vec<usize> = photos
        .iter()
        .enumerate()
        .flat_map(|(i, (_, copies))| std::iter::repeat_n(i, *copies as usize))
        .collect();
    let pages = match options.style {
        Style::Grid => layout::grid(photos.len(), options.total, options.grid),
        Style::Six => layout::six(&order, six_size(options.wide)),
        Style::Polaroid => layout::polaroid(&order),
        Style::Stickers => {
            let mut sizes = Vec::new();
            for (path, _) in photos {
                let shape = cw_print::picture::shape(&read(path)?)?;
                sizes.push((options.width, options.width / shape.max(0.01)));
            }
            let items: Vec<_> = order
                .iter()
                .filter_map(|&i| Some((i, *sizes.get(i)?)))
                .collect();
            layout::stickers(&items, options.gap)
        }
    };
    if pages.is_empty() {
        return Err(AppError::InvalidInput(
            "Nothing fits. Make the photos smaller.".to_owned(),
        ));
    }
    Ok(pages)
}

pub fn six_size(wide: bool) -> (f32, f32) {
    if wide { (73.5, 85.0) } else { (60.0, 90.0) }
}

/// Small + marks where the Polaroid cards meet.
fn marks(sheet: &mut Sheet) {
    let [left, top, width, height] = layout::card(0);
    for column in 0..4 {
        for row in 0..4 {
            let x = (left + column as f32 * width) * POINTS;
            let y = (top + row as f32 * height) * POINTS;
            let arm = 3.0 * POINTS;
            sheet.line((x - arm, y), (x + arm, y), 0.79, 0.25);
            sheet.line((x, y - arm), (x, y + arm), 0.79, 0.25);
        }
    }
}

pub fn build(options: &Options, photos: &[(PathBuf, u32)], job: &JobContext) -> Result<Vec<u8>> {
    if photos.is_empty() {
        return Err(AppError::InvalidInput("Add some photos first".to_owned()));
    }
    let pages = arrange(options, photos)?;
    let mut sheet = Sheet::new(layout::A4.0 * POINTS, layout::A4.1 * POINTS);
    // Each picture is prepared and stored once, however often it is used.
    let mut ready: HashMap<(usize, bool), Picture> = HashMap::new();
    let background = match (&options.background, options.style) {
        (Some(path), Style::Six) => Some(photo(&read(path)?, (297.0, 210.0), true, false)?),
        _ => None,
    };
    let shadow = Picture::png(png(&DynamicImage::from(image::RgbaImage::from_pixel(
        1,
        1,
        image::Rgba([0, 0, 0, 70]),
    )))?)?;
    let total = pages.len();
    for (number, page) in pages.iter().enumerate() {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        sheet.new_page_sized(page.size.0 * POINTS, page.size.1 * POINTS);
        if let Some(background) = &background {
            sheet.place_picture(background, area([0.0, 0.0, page.size.0, page.size.1]));
        }
        for slot in &page.slots {
            let Some((path, _)) = photos.get(slot.photo) else {
                continue;
            };
            let [x, y, w, h] = slot.area;
            let key = (slot.photo, slot.turned);
            if let Entry::Vacant(space) = ready.entry(key) {
                let data = read(path)?;
                let picture = match options.style {
                    Style::Stickers => sticker(&data, slot.turned)?,
                    Style::Grid => photo(&data, (w, h), options.crop, false)?,
                    Style::Six => photo(&data, (w, h), true, true)?,
                    Style::Polaroid => photo(&data, (w, h), true, true)?,
                };
                space.insert(picture);
            }
            if options.style == Style::Six {
                sheet.place_picture(&shadow, area([x + 1.0, y + 1.0, w, h]));
            }
            if let Some(picture) = ready.get(&key) {
                sheet.place_picture(picture, area(slot.area));
            }
            match options.style {
                Style::Grid => sheet.stroke_rect(area(slot.area), 0.85, 0.75),
                Style::Polaroid => sheet.stroke_rect(area(slot.area), 0.88, 0.25),
                Style::Six | Style::Stickers => {}
            }
        }
        if options.style == Style::Polaroid {
            marks(&mut sheet);
        }
        job.progress(number + 1, total);
    }
    sheet.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cw_core::jobs::{JobUpdate, spawn};
    use cw_print::RasterPdf;

    #[test]
    fn every_style_builds_a_pdf() {
        let dir = std::env::temp_dir().join(format!("cw-sheets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.png");
        image::RgbaImage::from_pixel(300, 200, image::Rgba([200, 30, 30, 255]))
            .save(&path)
            .unwrap();
        for style in Style::ALL {
            let options = Options {
                style,
                background: Some(path.clone()),
                ..Options::default()
            };
            let photos = vec![(path.clone(), 3)];
            let job = spawn(move |job| build(&options, &photos, job), || {});
            let data = loop {
                if let Some(JobUpdate::Finished(result)) = job.try_next() {
                    break result.unwrap();
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            };
            let pdf = RasterPdf::open(data).unwrap();
            assert!(pdf.page_count() >= 1, "{style:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
