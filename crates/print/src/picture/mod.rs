//! Reading and writing picture files, shared by the tools.

mod jpeg;
mod load;

pub use jpeg::{encode, is_grey};
pub use load::{Loaded, load, on_white, shape};
