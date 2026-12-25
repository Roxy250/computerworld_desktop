//! Where everything goes on the page. Lengths are millimetres from the top left.

/// A rectangle: left, top, width, height.
pub type Rect = [f32; 4];

pub const A4: (f32, f32) = (210.0, 297.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// Which picture goes here.
    pub photo: usize,
    pub area: Rect,
    /// The picture is turned a quarter to fit.
    pub turned: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Page {
    pub size: (f32, f32),
    pub slots: Vec<Slot>,
}

/// `total` photos of one size in a centred grid, going round the pictures
/// again when there are fewer.
pub fn grid(pictures: usize, total: usize, photo: (f32, f32)) -> Vec<Page> {
    const MARGIN: f32 = 10.0;
    const GAP: f32 = 0.26;
    let fit = |page: f32, size: f32| ((page - 2.0 * MARGIN + GAP) / (size + GAP)).floor() as usize;
    let (columns, rows) = (fit(A4.0, photo.0), fit(A4.1, photo.1));
    let block = |count: usize, size: f32| count as f32 * (size + GAP) - GAP;
    let left = (A4.0 - block(columns, photo.0)) / 2.0;
    let top = (A4.1 - block(rows, photo.1)) / 2.0;
    pages(A4, columns * rows, pictures, total, |place| {
        let (column, row) = (place % columns, place / columns);
        [
            left + column as f32 * (photo.0 + GAP),
            top + row as f32 * (photo.1 + GAP),
            photo.0,
            photo.1,
        ]
    })
}

/// Six on a landscape page, each centred in its cell.
pub fn six(order: &[usize], photo: (f32, f32)) -> Vec<Page> {
    let size = (A4.1, A4.0);
    let cell = ((size.0 - 40.0) / 3.0, (size.1 - 30.0) / 2.0);
    in_order(size, 6, order, |place| {
        let (column, row) = ((place % 3) as f32, (place / 3) as f32);
        [
            10.0 + column * (cell.0 + 10.0) + (cell.0 - photo.0) / 2.0,
            10.0 + row * (cell.1 + 10.0) + (cell.1 - photo.1) / 2.0,
            photo.0,
            photo.1,
        ]
    })
}

/// Instax-mini cards (54 x 86) grown to fill the page, touching, 3 by 3.
pub fn card_scale() -> f32 {
    ((A4.0 - 10.0) / 162.0).min((A4.1 - 10.0) / 258.0)
}

pub fn card(place: usize) -> Rect {
    let scale = card_scale();
    let (width, height) = (54.0 * scale, 86.0 * scale);
    let left = (A4.0 - 3.0 * width) / 2.0;
    let top = (A4.1 - 3.0 * height) / 2.0;
    [
        left + (place % 3) as f32 * width,
        top + (place / 3) as f32 * height,
        width,
        height,
    ]
}

/// The photo window inside each card.
pub fn polaroid(order: &[usize]) -> Vec<Page> {
    let scale = card_scale();
    in_order(A4, 9, order, |place| {
        let [left, top, width, _] = card(place);
        let window = (46.0 * scale, 62.0 * scale);
        [
            left + (width - window.0) / 2.0,
            top + 4.5 * scale,
            window.0,
            window.1,
        ]
    })
}

fn pages(
    size: (f32, f32),
    per_page: usize,
    pictures: usize,
    total: usize,
    area: impl Fn(usize) -> Rect,
) -> Vec<Page> {
    if per_page == 0 || pictures == 0 {
        return Vec::new();
    }
    let order: Vec<usize> = (0..total).map(|i| i % pictures).collect();
    in_order(size, per_page, &order, area)
}

fn in_order(
    size: (f32, f32),
    per_page: usize,
    order: &[usize],
    area: impl Fn(usize) -> Rect,
) -> Vec<Page> {
    order
        .chunks(per_page)
        .map(|chunk| Page {
            size,
            slots: chunk
                .iter()
                .enumerate()
                .map(|(place, &photo)| Slot {
                    photo,
                    area: area(place),
                    turned: false,
                })
                .collect(),
        })
        .collect()
}

const EDGE: f32 = 5.0;

struct Shelf {
    page: usize,
    top: f32,
    height: f32,
    used: f32,
}

/// Fills rows, tallest first. `None` if something is bigger than the page.
fn shelves(
    items: &[(usize, (f32, f32))],
    size: (f32, f32),
    gap: f32,
    turned: bool,
) -> Option<Vec<Page>> {
    let room = (size.0 - 2.0 * EDGE, size.1 - 2.0 * EDGE);
    let mut items: Vec<_> = items
        .iter()
        .map(|&(photo, (w, h))| (photo, if turned { (h, w) } else { (w, h) }))
        .collect();
    items.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    let mut rows: Vec<Shelf> = Vec::new();
    let mut filled: Vec<f32> = Vec::new();
    let mut pages: Vec<Page> = Vec::new();
    for (photo, (w, h)) in items {
        if w > room.0 || h > room.1 {
            return None;
        }
        let found = rows
            .iter()
            .position(|row| row.used + w <= room.0 && h <= row.height);
        let index = match found {
            Some(index) => index,
            None => {
                let page = match filled.iter().position(|&y| y + h <= room.1) {
                    Some(page) => page,
                    None => {
                        filled.push(0.0);
                        pages.push(Page {
                            size,
                            slots: Vec::new(),
                        });
                        pages.len() - 1
                    }
                };
                let top = *filled.get(page)?;
                *filled.get_mut(page)? = top + h + gap;
                rows.push(Shelf {
                    page,
                    top,
                    height: h,
                    used: 0.0,
                });
                rows.len() - 1
            }
        };
        let row = rows.get_mut(index)?;
        pages.get_mut(row.page)?.slots.push(Slot {
            photo,
            area: [EDGE + row.used, EDGE + row.top, w, h],
            turned,
        });
        row.used += w + gap;
    }
    Some(pages)
}

/// Stickers of one width, using as few sheets as possible. `items` are a
/// picture number and its size.
pub fn stickers(items: &[(usize, (f32, f32))], gap: f32) -> Vec<Page> {
    [
        (A4, false),
        ((A4.1, A4.0), false),
        (A4, true),
        ((A4.1, A4.0), true),
    ]
    .into_iter()
    .filter_map(|(size, turned)| shelves(items, size, gap, turned))
    .min_by_key(Vec::len)
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(pages: &[Page]) {
        for page in pages {
            for (i, a) in page.slots.iter().enumerate() {
                let [x, y, w, h] = a.area;
                assert!(x >= 0.0 && y >= 0.0 && x + w <= page.size.0 && y + h <= page.size.1);
                for b in &page.slots[i + 1..] {
                    let [p, q, r, s] = b.area;
                    let apart = x + w <= p + 0.01
                        || p + r <= x + 0.01
                        || y + h <= q + 0.01
                        || q + s <= y + 0.01;
                    assert!(apart, "{a:?} overlaps {b:?}");
                }
            }
        }
    }

    #[test]
    fn old_grid_gives_twelve_a_page() {
        let out = grid(2, 36, (60.0, 60.0 * 200.0 / 190.0));
        assert_eq!((out.len(), out[0].slots.len()), (3, 12));
        assert_eq!(out[0].slots[3].photo, 1);
        inside(&out);
    }

    #[test]
    fn fixed_layouts_and_stickers_stay_on_the_page() {
        let order: Vec<usize> = (0..10).collect();
        for out in [six(&order, (60.0, 90.0)), polaroid(&order)] {
            assert_eq!(out.len(), 2);
            inside(&out);
        }
        let items: Vec<_> = (0..30)
            .map(|i| (i, (50.0, 30.0 + (i % 5) as f32 * 12.0)))
            .collect();
        let out = stickers(&items, 3.0);
        assert_eq!(out.iter().map(|p| p.slots.len()).sum::<usize>(), 30);
        inside(&out);
        assert!(stickers(&[(0, (400.0, 400.0))], 3.0).is_empty());
    }
}
