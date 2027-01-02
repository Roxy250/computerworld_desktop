//! Reads source PDFs (with passwords) and builds print sheets that keep the
//! original vector content. No rasterising.
//!
//! All coordinates here are in points with the origin at the top left, as in
//! PyMuPDF, so layouts carry over from the Python tools unchanged.

pub mod canvas;
pub mod output;
pub mod pages;
pub mod picture;
mod raster;
mod sheet;
mod source;
pub mod store;

pub use image::RgbImage;
pub use raster::RasterPdf;
pub use sheet::{Font, Picture, Sheet};
pub use source::Source;

/// A rectangle from its top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}
