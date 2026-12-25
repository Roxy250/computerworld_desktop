//! Task C implements `load` and `save`. Keep the public names and signatures.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::{AppError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    /// Follow the Windows setting.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// 90 to 150. 100 is normal size.
    pub zoom_percent: u16,
    pub sidebar_collapsed: bool,
    pub bill_panel_visible: bool,
    /// Days a printed sheet is kept for reprinting. 0 keeps nothing.
    pub keep_prints_days: u16,
    /// Folder holding ffmpeg and yt-dlp. Empty means look on PATH.
    pub tools_folder: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            zoom_percent: 100,
            sidebar_collapsed: false,
            bill_panel_visible: true,
            keep_prints_days: 1,
            tools_folder: String::new(),
        }
    }
}

impl Settings {
    /// A missing file gives the defaults.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                return Err(AppError::Settings(format!(
                    "Could not read settings: {error}"
                )));
            }
        };

        let mut settings: Settings = toml::from_str(&text)
            .map_err(|error| AppError::Settings(format!("Could not read settings: {error}")))?;
        settings.zoom_percent = settings.zoom_percent.clamp(90, 150);
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut settings = self.clone();
        settings.zoom_percent = settings.zoom_percent.clamp(90, 150);

        let text = toml::to_string(&settings)
            .map_err(|error| AppError::Settings(format!("Could not prepare settings: {error}")))?;

        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }

        let temp_path = temp_path(path);
        fs::write(&temp_path, text)?;
        replace_file(&temp_path, path)
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_path(path: &Path) -> PathBuf {
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("settings");
    path.with_file_name(format!("{file_name}.{pid}.{counter}.tmp"))
}

/// `rename` replaces an existing file, also on Windows. On failure the old file stays.
fn replace_file(temp_path: &Path, path: &Path) -> Result<()> {
    fs::rename(temp_path, path).map_err(|error| {
        let _ = fs::remove_file(temp_path);
        AppError::Io(error)
    })
}

/// `%APPDATA%\ComputerWorld`, or the current folder if APPDATA is not set.
pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("ComputerWorld"))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cw-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = folder("missing");
        assert_eq!(
            Settings::load(&dir.join("none.toml")).unwrap(),
            Settings::default()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_file_is_an_error() {
        let dir = folder("damaged");
        let path = dir.join("s.toml");
        fs::write(&path, "theme = [").unwrap();
        assert!(matches!(Settings::load(&path), Err(AppError::Settings(_))));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn partial_file_uses_defaults_ignores_unknown_keys_and_limits_zoom() {
        let dir = folder("partial");
        let path = dir.join("s.toml");
        for (written, expected) in [(10, 90), (900, 150)] {
            fs::write(&path, format!("zoom_percent = {written}\nfuture = 1\n")).unwrap();
            let loaded = Settings::load(&path).unwrap();
            assert_eq!(loaded.zoom_percent, expected);
            assert!(loaded.bill_panel_visible);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_creates_folders_replaces_the_old_file_and_leaves_no_temp_file() {
        let dir = folder("save");
        let path = dir.join("nested").join("s.toml");
        let mut settings = Settings::default();
        settings.save(&path).unwrap();
        settings.theme = ThemeChoice::Dark;
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), settings);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
