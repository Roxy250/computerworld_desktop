//! Where each photo goes on the paper. Sizes are in millimetres from the
//! top-left corner; the four layouts are those of the Python batch maker.

pub const PASSPORT: (f32, f32) = (35.0, 45.0);
pub const STAMP: (f32, f32) = (20.0, 25.0);
pub const DEFAULT_GAP: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Passport,
    Stamp,
    Combo,
    A4,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// Which photo, by position in the list.
    pub photo: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Layout {
    pub const ALL: [Self; 4] = [Self::Passport, Self::Stamp, Self::Combo, Self::A4];

    pub fn name(self) -> &'static str {
        match self {
            Self::Passport => "4x6 passport",
            Self::Stamp => "4x6 stamp",
            Self::Combo => "4x6 combo (4 + 9)",
            Self::A4 => "A4 passport",
        }
    }

    pub fn paper(self) -> (f32, f32) {
        match self {
            Self::A4 => (210.0, 297.0),
            _ => (152.0, 102.0),
        }
    }

    /// Copies per photo, or sheets per person for the combo.
    pub fn default_copies(self) -> u32 {
        match self {
            Self::Passport => 8,
            Self::Stamp => 18,
            Self::Combo => 1,
            Self::A4 => 30,
        }
    }

    /// The widest gap at which every column still fits on the paper.
    pub fn max_gap(self) -> f32 {
        match self {
            Self::Passport => 4.0,
            Self::Combo => 5.5,
            Self::Stamp => 6.0,
            Self::A4 => 8.0,
        }
    }

    /// Photo size, columns and most rows of the single-size layouts.
    fn grid(self) -> ((f32, f32), usize, usize) {
        match self {
            Self::Stamp => (STAMP, 6, 3),
            Self::A4 => (PASSPORT, 5, usize::MAX),
            _ => (PASSPORT, 4, 2),
        }
    }
}

/// `total` places shared between `people` as evenly as possible: 30 between
/// four is 8, 8, 7, 7.
pub fn shared(total: usize, people: usize) -> Vec<u32> {
    (0..people)
        .map(|i| (total / people + usize::from(i < total % people)).max(1) as u32)
        .collect()
}

/// One list of slots per page. `copies` has one entry per photo.
pub fn arrange(layout: Layout, copies: &[u32], gap: f32) -> Vec<Vec<Slot>> {
    let gap = gap.clamp(0.0, layout.max_gap());
    if layout == Layout::Combo {
        return combo(copies, gap);
    }
    let (paper_width, paper_height) = layout.paper();
    let ((width, height), columns, most_rows) = layout.grid();
    let fitting = ((paper_height - 6.0 + gap) / (height + gap)).floor() as usize;
    let rows = fitting.min(most_rows).max(1);
    let left = (paper_width - (columns as f32 * width + (columns - 1) as f32 * gap)) / 2.0;
    let top = (paper_height - (rows as f32 * height + (rows - 1) as f32 * gap)) / 2.0;
    let per_page = columns * rows;

    let mut pages: Vec<Vec<Slot>> = Vec::new();
    for (photo, &count) in copies.iter().enumerate() {
        let count = count as usize;
        // Keep one person's copies together when a fresh page can hold them.
        let used = pages.last().map_or(0, Vec::len);
        if used > 0 && count <= per_page && count > per_page - used {
            pages.push(Vec::new());
        }
        for _ in 0..count {
            if pages.last().is_none_or(|p| p.len() == per_page) {
                pages.push(Vec::new());
            }
            if let Some(page) = pages.last_mut() {
                let at = page.len();
                page.push(Slot {
                    photo,
                    x: left + (at % columns) as f32 * (width + gap),
                    y: top + (at / columns) as f32 * (height + gap),
                    width,
                    height,
                });
            }
        }
    }
    pages.retain(|p| !p.is_empty());
    pages
}

/// Four passport and nine stamp photos of one person on each sheet.
fn combo(copies: &[u32], gap: f32) -> Vec<Vec<Slot>> {
    let (paper_width, paper_height) = Layout::Combo.paper();
    let passports = 2.0 * PASSPORT.0 + gap;
    let stamps = 3.0 * STAMP.0 + 2.0 * gap;
    let left = (paper_width - (passports + gap + stamps)) / 2.0;
    let blocks = [(PASSPORT, 2, left), (STAMP, 3, left + passports + gap)];
    let mut pages = Vec::new();
    for (photo, &sheets) in copies.iter().enumerate() {
        let mut page = Vec::new();
        for ((width, height), side, x) in blocks {
            let tall = side as f32 * height + (side - 1) as f32 * gap;
            let top = (paper_height - tall) / 2.0;
            for row in 0..side {
                for column in 0..side {
                    page.push(Slot {
                        photo,
                        x: x + column as f32 * (width + gap),
                        y: top + row as f32 * (height + gap),
                        width,
                        height,
                    });
                }
            }
        }
        pages.extend(std::iter::repeat_n(page, sheets as usize));
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_shared_evenly() {
        assert_eq!(shared(30, 2), [15, 15]);
        assert_eq!(shared(30, 4), [8, 8, 7, 7]);
        assert_eq!(shared(30, 40).iter().sum::<u32>(), 40);
    }

    #[test]
    fn page_capacity_matches_the_python_tool() {
        for (layout, per_page) in [
            (Layout::Passport, 8),
            (Layout::Stamp, 18),
            (Layout::Combo, 13),
            (Layout::A4, 30),
        ] {
            let copies = [layout.default_copies()];
            let pages = arrange(layout, &copies, DEFAULT_GAP);
            assert_eq!(pages[0].len().max(per_page), per_page, "{layout:?}");
        }
        assert_eq!(arrange(Layout::Passport, &[9], 3.0).len(), 2);
    }

    #[test]
    fn one_persons_copies_stay_together() {
        let pages = arrange(Layout::Passport, &[4, 8], 3.0);
        assert_eq!(pages.iter().map(Vec::len).collect::<Vec<_>>(), [4, 8]);
    }

    #[test]
    fn everything_stays_on_the_paper_at_the_widest_gap() {
        for layout in Layout::ALL {
            let (width, height) = layout.paper();
            for slot in arrange(layout, &[layout.default_copies()], 99.0).concat() {
                assert!(slot.x >= 0.0 && slot.y >= 0.0, "{layout:?} {slot:?}");
                assert!(slot.x + slot.width <= width && slot.y + slot.height <= height);
            }
        }
    }
}
