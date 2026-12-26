//! The list of printers, their settings, and drawing pictures on the chosen
//! one at their real size.

#[cfg(windows)]
mod setup;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use crate::setup::{Setup, printers};
#[cfg(windows)]
pub use crate::windows::{Document, Printer};

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::{Document, Printer, Setup, printers};
