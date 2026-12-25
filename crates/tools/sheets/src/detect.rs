//! Finding passport photos, and the signature under each, on a scanned sheet.

use cw_print::picture::paper;
use image::RgbImage;
use image::imageops::{FilterType, resize};

/// Sheets are looked at this size; crops are cut from the full scan.
const WORK: u32 = 1400;

/// Left, top, width, height as fractions of the sheet.
pub type Area = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub area: Area,
    pub signature: bool,
}

/// Brightness compared with the paper around it: 1.0 is paper.
struct Levels {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Levels {
    fn new(sheet: &RgbImage) -> Self {
        let background = paper(sheet, 6);
        let light =
            |[r, g, b]: [u8; 3]| 0.3 * f32::from(r) + 0.59 * f32::from(g) + 0.11 * f32::from(b);
        let values = sheet
            .pixels()
            .zip(background.pixels())
            .map(|(p, bg)| light(p.0) / light(bg.0).max(1.0))
            .collect();
        Self {
            width: sheet.width() as usize,
            height: sheet.height() as usize,
            values,
        }
    }

    fn below(&self, x: usize, y: usize, level: f32) -> bool {
        self.values
            .get(y * self.width + x)
            .is_some_and(|&v| v < level)
    }
}

/// Grows (`grow`) or shrinks the marked parts by `by` pixels each way.
fn spread(mask: &[bool], width: usize, height: usize, by: usize, grow: bool) -> Vec<bool> {
    let pass = |mask: &[bool], along_row: bool| -> Vec<bool> {
        (0..mask.len())
            .map(|i| {
                let (x, y) = (i % width, i / width);
                let (at, length) = if along_row { (x, width) } else { (y, height) };
                let mut near = (at.saturating_sub(by)..(at + by + 1).min(length)).map(|n| {
                    let index = if along_row {
                        y * width + n
                    } else {
                        n * width + x
                    };
                    mask.get(index).copied().unwrap_or(false)
                });
                if grow {
                    near.any(|v| v)
                } else {
                    near.all(|v| v)
                }
            })
            .collect()
    };
    pass(&pass(mask, true), false)
}

/// Boxes round joined marked pixels: left, top, right, bottom, pixel count.
fn blobs(mut mask: Vec<bool>, width: usize) -> Vec<[usize; 5]> {
    let mut found = Vec::new();
    let mut stack = Vec::new();
    for start in 0..mask.len() {
        if !std::mem::take(&mut mask[start]) {
            continue;
        }
        let mut blob = [
            start % width,
            start / width,
            start % width,
            start / width,
            0,
        ];
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % width, i / width);
            blob = [
                blob[0].min(x),
                blob[1].min(y),
                blob[2].max(x),
                blob[3].max(y),
                blob[4] + 1,
            ];
            let neighbours = [
                (x > 0).then(|| i - 1),
                (x + 1 < width).then(|| i + 1),
                i.checked_sub(width),
                Some(i + width),
            ];
            for n in neighbours.into_iter().flatten() {
                if mask.get_mut(n).is_some_and(std::mem::take) {
                    stack.push(n);
                }
            }
        }
        found.push(blob);
    }
    found
}

/// Passport-sized, upright blocks, as left, top, width, height in pixels.
fn photos(levels: &Levels) -> Vec<[usize; 4]> {
    let (w, h) = (levels.width, levels.height);
    let mask: Vec<bool> = levels.values.iter().map(|&v| v < 0.93).collect();
    // Remove dust, then close small gaps inside a photo.
    let mask = spread(&spread(&mask, w, h, 2, false), w, h, 2, true);
    let mask = spread(&spread(&mask, w, h, 8, true), w, h, 8, false);
    let page = (w * h) as f32;
    blobs(mask, w)
        .into_iter()
        .filter_map(|[left, top, right, bottom, count]| {
            let (mut bw, mut bh) = (right - left + 1, bottom - top + 1);
            let part = (bw * bh) as f32 / page;
            let shape = bw as f32 / bh as f32;
            let solid = count as f32 / (bw * bh) as f32;
            if !(0.004..=0.08).contains(&part) || !(0.4..=1.3).contains(&shape) || solid < 0.55 {
                return None;
            }
            let mut left = left;
            // A pale shirt or backdrop can be missed; passport photos are 0.78.
            if shape > 0.86 {
                bh = (bw as f32 / 0.78) as usize;
            } else if shape < 0.70 {
                let wider = (bh as f32 * 0.78) as usize;
                left = left.saturating_sub((wider - bw) / 2);
                bw = wider;
            }
            Some([left, top, bw.min(w - left), bh.min(h - top)])
        })
        .collect()
}

/// The handwriting under a photo, stopping above the next photo down.
fn signature(levels: &Levels, photo: [usize; 4], others: &[[usize; 4]]) -> Option<[usize; 4]> {
    let [x, y, w, h] = photo;
    let left = x.saturating_sub(w * 15 / 100);
    let right = (x + w * 115 / 100).min(levels.width);
    let top = y + h + 6;
    let next = others
        .iter()
        .filter(|o| o[1] > y + h && o[0] < right && o[0] + o[2] > left)
        .map(|o| o[1].saturating_sub(6))
        .min()
        .unwrap_or(levels.height);
    let bottom = next.min(y + h + h * 6 / 10).min(levels.height);
    let mut ink = [usize::MAX, usize::MAX, 0, 0];
    let mut count = 0;
    for row in top..bottom {
        let dark: Vec<usize> = (left..right)
            .filter(|&c| levels.below(c, row, 0.73))
            .collect();
        // A printed rule or the sheet's edge, not handwriting.
        if dark.len() * 10 > (right - left) * 9 {
            continue;
        }
        for c in &dark {
            ink = [
                ink[0].min(*c),
                ink[1].min(row),
                ink[2].max(*c),
                ink[3].max(row),
            ];
        }
        count += dark.len();
    }
    if count < 60 {
        return None;
    }
    Some([ink[0], ink[1], ink[2] - ink[0] + 1, ink[3] - ink[1] + 1])
}

/// Photos in reading order, each followed by its signature.
pub fn detect(scan: &RgbImage) -> Vec<Found> {
    let scale = (WORK as f32 / scan.width().max(scan.height()) as f32).min(1.0);
    let small = resize(
        scan,
        ((scan.width() as f32 * scale) as u32).max(1),
        ((scan.height() as f32 * scale) as u32).max(1),
        FilterType::Triangle,
    );
    let levels = Levels::new(&small);
    let mut all = photos(&levels);
    all.sort_by_key(|p| p[1]);
    // Rows are photos whose tops are within half a photo of each other.
    let mut rows: Vec<Vec<[usize; 4]>> = Vec::new();
    for photo in &all {
        match rows.last_mut() {
            Some(row) if row.first().is_some_and(|f| photo[1] < f[1] + f[3] / 2) => {
                row.push(*photo);
            }
            _ => rows.push(vec![*photo]),
        }
    }
    let (w, h) = (levels.width as f32, levels.height as f32);
    let area = |[x, y, bw, bh]: [usize; 4], margin: f32| {
        let left = (x as f32 - margin).max(0.0);
        let top = (y as f32 - margin).max(0.0);
        let right = (x as f32 + bw as f32 + margin).min(w);
        let bottom = (y as f32 + bh as f32 + margin).min(h);
        [left / w, top / h, (right - left) / w, (bottom - top) / h]
    };
    let mut found = Vec::new();
    for mut row in rows {
        row.sort_by_key(|p| p[0]);
        for photo in row {
            found.push(Found {
                area: area(photo, w * 0.005),
                signature: false,
            });
            if let Some(sign) = signature(&levels, photo, &all) {
                found.push(Found {
                    area: area(sign, w * 0.007),
                    signature: true,
                });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn finds_eight_photos_and_their_signatures() {
        let mut sheet = RgbImage::from_pixel(2000, 1400, Rgb([250, 250, 248]));
        let mut fill = |x0: u32, y0: u32, w: u32, h: u32, colour: fn(u32, u32) -> u8| {
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    let c = colour(x, y);
                    sheet.put_pixel(x, y, Rgb([c, c, c]));
                }
            }
        };
        for row in 0..2 {
            for column in 0..4 {
                let (x, y) = (150 + column * 460, 100 + row * 650);
                fill(x, y, 280, 360, |x, y| 60 + ((x / 9 + y / 7) % 8) as u8 * 15);
                for stroke in 0..6 {
                    fill(
                        x + 40 + stroke * 30,
                        y + 420 + stroke % 3 * 12,
                        24,
                        6,
                        |_, _| 40,
                    );
                }
            }
        }
        let found = detect(&sheet);
        assert_eq!(found.iter().filter(|f| !f.signature).count(), 8);
        assert_eq!(found.iter().filter(|f| f.signature).count(), 8);
        let first = found[0].area;
        assert!(
            (first[0] - 0.07).abs() < 0.02 && (first[2] - 0.15).abs() < 0.02,
            "{first:?}"
        );
    }
}
