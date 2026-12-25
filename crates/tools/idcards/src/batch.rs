//! What every card type shares: file results and the finished sheet.

use std::path::{Path, PathBuf};

use cw_print::RgbImage;

#[derive(Debug, Clone, Default)]
pub struct FileResult {
    pub path: PathBuf,
    pub ok: bool,
    pub note: String,
}

#[derive(Debug)]
pub struct Report {
    pub files: Vec<FileResult>,
    /// The finished A4 file, unless no card could be added.
    pub pdf: Option<Vec<u8>>,
    /// Suggested file name.
    pub name: String,
    pub pages: usize,
    /// Small pictures of the pages, for the preview.
    pub previews: Vec<RgbImage>,
}

impl Report {
    pub fn empty(files: Vec<FileResult>) -> Self {
        Self {
            files,
            pdf: None,
            name: String::new(),
            pages: 0,
            previews: Vec::new(),
        }
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
