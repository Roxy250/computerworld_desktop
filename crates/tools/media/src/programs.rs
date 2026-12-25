//! Finding the helper programs.

use std::env::consts::EXE_SUFFIX;
use std::path::{Path, PathBuf};

use cw_core::{AppError, Result};

/// Looks in the folder chosen in Settings, then beside this app, then on PATH.
/// The current folder is not searched.
pub fn find(name: &str, folder: &str) -> Option<PathBuf> {
    let file = format!("{name}{EXE_SUFFIX}");
    let chosen = (!folder.is_empty()).then(|| PathBuf::from(folder));
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let path = std::env::var_os("PATH").unwrap_or_default();
    chosen
        .into_iter()
        .chain(beside)
        .chain(std::env::split_paths(&path).filter(|p| p.is_absolute()))
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

pub fn need(name: &str, folder: &str) -> Result<PathBuf> {
    find(name, folder).ok_or_else(|| {
        AppError::InvalidInput(format!(
            "{name} was not found. Install it, or choose its folder in Settings."
        ))
    })
}
