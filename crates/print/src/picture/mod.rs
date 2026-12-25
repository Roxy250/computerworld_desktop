//! Reading and writing picture files, shared by the tools.

mod clean;
mod jpeg;
mod load;

pub use clean::{paper, trim, whiten};
pub use jpeg::{encode, is_grey};
pub use load::{Loaded, load, on_white, shape};
