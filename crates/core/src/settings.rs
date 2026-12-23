//! Task C implements `load` and `save`. Keep the public names and signatures.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            zoom_percent: 100,
            sidebar_collapsed: false,
            bill_panel_visible: true,
        }
    }
}

impl Settings {
    /// A missing file gives the defaults.
    pub fn load(_path: &Path) -> Result<Self> {
        // TODO(task C)
        Ok(Self::default())
    }

    pub fn save(&self, _path: &Path) -> Result<()> {
        // TODO(task C)
        Ok(())
    }
}

/// `%APPDATA%\ComputerWorld`, or the current folder if APPDATA is not set.
pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("ComputerWorld"))
        .unwrap_or_else(|| PathBuf::from("."))
}
