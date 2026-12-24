//! What every card type shares: order, folders, results and the file moves.

use std::fs;
use std::path::{Path, PathBuf};

/// Where the output and the used originals go.
#[derive(Debug, PartialEq)]
pub struct Folders {
    pub base: PathBuf,
    pub output: PathBuf,
    pub archive: PathBuf,
}

impl Folders {
    /// Next to the PDFs; or beside their folder when it is called `input`,
    /// which is how the Python tools are laid out.
    pub fn for_file(file: &Path) -> Self {
        let dir = file.parent().unwrap_or(Path::new("."));
        let in_input = dir
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("input"));
        let base = match dir.parent() {
            Some(parent) if in_input => parent,
            _ => dir,
        };
        Self {
            base: base.to_path_buf(),
            output: base.join("output"),
            archive: base.join("processed_cards"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FileResult {
    pub path: PathBuf,
    pub ok: bool,
    pub note: String,
}

#[derive(Debug)]
pub struct Report {
    pub files: Vec<FileResult>,
    /// Set when the A4 file was written.
    pub pdf: Option<PathBuf>,
    pub pages: usize,
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn move_into(file: &Path, folder: &Path) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    // `rename` replaces an older copy, as the Python tools do.
    fs::rename(file, folder.join(file_name(file)))
}

/// Call only after the PDF is saved.
pub fn archive(results: &mut [FileResult], folder: &Path) {
    for result in results.iter_mut().filter(|r| r.ok) {
        if let Err(e) = move_into(&result.path, folder) {
            result.note = format!("Added, but the original was not moved: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_follow_the_python_layout() {
        let inside = Folders::for_file(Path::new("shop/input/a.pdf"));
        assert_eq!(inside.output, Path::new("shop/output"));
        assert_eq!(inside.archive, Path::new("shop/processed_cards"));
        let loose = Folders::for_file(Path::new("shop/cards/a.pdf"));
        assert_eq!(loose.output, Path::new("shop/cards/output"));
    }
}
