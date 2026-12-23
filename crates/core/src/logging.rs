//! Task C implements both functions. Keep the signatures.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// Call once at startup. Logging must never crash the app.
pub fn init(_dir: &Path) {
    // TODO(task C)
}

/// Never pass customer names, ID numbers or passwords.
pub fn log(_level: Level, _message: &str) {
    // TODO(task C)
}
