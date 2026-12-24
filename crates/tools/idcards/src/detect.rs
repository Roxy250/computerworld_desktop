//! Finding the cards on a rendered page, as the Python tools do with OpenCV.

use cw_print::RgbImage;

/// Left, top, right, bottom; the last two are one past the end.
pub type Bounds = (u32, u32, u32, u32);

/// Grows or shrinks a mask by a 5x5 square, ignoring pixels off the page.
fn filter(mask: &[bool], width: usize, height: usize, grow: bool) -> Vec<bool> {
    let pass = |from: &[bool], horizontal: bool| {
        let mut out = vec![false; from.len()];
        for y in 0..height {
            for x in 0..width {
                let (at, end) = if horizontal { (x, width) } else { (y, height) };
                let mut near = at.saturating_sub(2)..(at + 3).min(end);
                let set = |i: usize| {
                    from[if horizontal {
                        y * width + i
                    } else {
                        i * width + x
                    }]
                };
                out[y * width + x] = if grow { near.any(set) } else { near.all(set) };
            }
        }
        out
    };
    pass(&pass(mask, true), false)
}

/// The box around everything that is not near-white, ignoring specks.
pub fn content_bounds(page: &RgbImage) -> Option<Bounds> {
    let (width, height) = (page.width() as usize, page.height() as usize);
    let dark: Vec<bool> = page
        .pixels()
        .map(|p| {
            let [r, g, b] = p.0.map(u32::from);
            // OpenCV's grey conversion.
            (r * 4899 + g * 9617 + b * 1868 + 8192) >> 14 <= 240
        })
        .collect();
    let opened = filter(&filter(&dark, width, height, false), width, height, true);

    let mut bounds: Option<Bounds> = None;
    for (i, _) in opened.iter().enumerate().filter(|(_, set)| **set) {
        let (x, y) = ((i % width) as u32, (i / width) as u32);
        let b = bounds.get_or_insert((x, y, x + 1, y + 1));
        *b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
    }
    bounds
}

/// Marks the off-page-connected area outside every shape.
fn outside(mask: &[bool], width: usize, height: usize) -> Vec<bool> {
    let mut seen = vec![false; mask.len()];
    let mut stack = Vec::new();
    for x in 0..width {
        stack.push((x, 0));
        stack.push((x, height - 1));
    }
    for y in 0..height {
        stack.push((0, y));
        stack.push((width - 1, y));
    }
    while let Some((x, y)) = stack.pop() {
        let i = y * width + x;
        if mask[i] || seen[i] {
            continue;
        }
        seen[i] = true;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if x + 1 < width {
            stack.push((x + 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if y + 1 < height {
            stack.push((x, y + 1));
        }
    }
    seen
}

/// Boxes around the outermost shapes of pixels within 20 of `color`, from the
/// top of the page down.
pub fn color_blocks(page: &RgbImage, color: [u8; 3]) -> Vec<Bounds> {
    let (width, height) = (page.width() as usize, page.height() as usize);
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let mask: Vec<bool> = page
        .pixels()
        .map(|p| p.0.iter().zip(color).all(|(&v, c)| v.abs_diff(c) <= 20))
        .collect();
    let outer = outside(&mask, width, height);

    let mut seen = vec![false; mask.len()];
    let mut blocks = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut b = (u32::MAX, u32::MAX, 0, 0);
        let mut external = false;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % width, i / width);
            b = (
                b.0.min(x as u32),
                b.1.min(y as u32),
                b.2.max(x as u32 + 1),
                b.3.max(y as u32 + 1),
            );
            external |= x == 0 || y == 0 || x + 1 == width || y + 1 == height;
            for ny in y.saturating_sub(1)..(y + 2).min(height) {
                for nx in x.saturating_sub(1)..(x + 2).min(width) {
                    let n = ny * width + nx;
                    external |= outer[n];
                    if mask[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        if external {
            blocks.push(b);
        }
    }
    blocks.sort_by_key(|b| b.1);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use cw_print::canvas::{blank, paste};

    #[test]
    fn specks_are_ignored_and_content_is_boxed() {
        let mut page = blank(100, 100, [255; 3]);
        paste(&mut page, &blank(30, 40, [0; 3]), 10, 20);
        paste(&mut page, &blank(2, 2, [0; 3]), 90, 90);
        assert_eq!(content_bounds(&page), Some((10, 20, 40, 60)));
        assert_eq!(content_bounds(&blank(50, 50, [255; 3])), None);
    }

    #[test]
    fn blocks_inside_a_frame_are_not_separate() {
        let yellow = [254, 255, 153];
        let mut page = blank(100, 100, [255; 3]);
        paste(&mut page, &blank(50, 30, yellow), 5, 50);
        paste(&mut page, &blank(50, 30, yellow), 5, 5);
        // A hole with its own patch inside the lower block.
        paste(&mut page, &blank(20, 20, [255; 3]), 10, 55);
        paste(&mut page, &blank(5, 5, yellow), 15, 60);
        assert_eq!(
            color_blocks(&page, yellow),
            vec![(5, 5, 55, 35), (5, 50, 55, 80)]
        );
    }
}
