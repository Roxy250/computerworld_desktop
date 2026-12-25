//! The PDF tools page: compress, convert images, images to PDF, and PDF to
//! JPG or flat PDF. Originals are only ever read.

mod compress;
mod convert;
mod export;
mod jpeg;
mod load;
mod options;
mod run;
mod screen;
mod topdf;

pub use screen::ConverterScreen;

/// A finished file, not yet saved.
#[derive(Debug)]
struct Output {
    name: String,
    data: Vec<u8>,
    /// Shown next to the name.
    note: String,
}

/// Extensions of the pictures the tools can read.
const PICTURES: [&str; 9] = [
    "jpg", "jpeg", "jfif", "png", "webp", "bmp", "tif", "tiff", "gif",
];

fn size_text(bytes: usize) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb < 1000.0 {
        format!("{kb:.0} KB")
    } else {
        format!("{:.1} MB", kb / 1024.0)
    }
}
