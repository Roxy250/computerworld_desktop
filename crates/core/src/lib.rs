//! Shared logic with no UI code.

mod error;
pub mod files;
pub mod jobs;
pub mod logging;
mod page;
mod settings;

pub use error::{AppError, Result};
pub use page::Page;
pub use settings::{Settings, ThemeChoice, data_dir};
