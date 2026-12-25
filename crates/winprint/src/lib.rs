//! The Windows print dialog, and drawing pictures on the chosen printer at
//! their real size.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use crate::windows::{Document, Printer, choose_printer};

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::{Document, Printer, choose_printer};
