//! Photo sheets (grid, 2x3, Polaroid, stickers) and the scanned-sheet slicer.

mod build;
mod crop;
mod detect;
mod layout;
mod screen;
mod slicer;

pub use screen::SheetsScreen;
pub use slicer::SlicerScreen;

const PICTURES: [&str; 7] = ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"];
