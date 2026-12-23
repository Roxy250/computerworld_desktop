//! FROZEN CONTRACT: change only with the lead architect's approval.

use std::fmt;

#[derive(Debug)]
pub enum AppError {
    Io(std::io::Error),
    /// The message is shown to the user as it is.
    InvalidInput(String),
    Settings(String),
    Cancelled,
}

pub type Result<T> = std::result::Result<T, AppError>;

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "File error: {e}"),
            Self::InvalidInput(m) => f.write_str(m),
            Self::Settings(m) => write!(f, "Settings error: {m}"),
            Self::Cancelled => f.write_str("Cancelled"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
