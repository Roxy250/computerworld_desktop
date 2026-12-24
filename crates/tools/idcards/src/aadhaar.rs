//! Aadhaar batch, matching the Python tool: A4, four cards a page, front and
//! back side by side, password taken from the file name.

use std::fs;
use std::path::{Path, PathBuf};

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};
use cw_print::{Area, Sheet, Source};

pub const OUTPUT_NAME: &str = "Aadhaar_Batch_Ready.pdf";

// Layout values are in "300 DPI pixels", as in the Python tool.
const fn px(v: f32) -> f32 {
    v * 72.0 / 300.0
}

const fn crop(left: f32, top: f32, right: f32, bottom: f32) -> Area {
    Area {
        left: px(left),
        top: px(top),
        width: px(right - left),
        height: px(bottom - top),
    }
}

const FRONT: Area = crop(205.0, 2394.0, 1253.0, 3050.0);
const BACK: Area = crop(1298.0, 2394.0, 2348.0, 3050.0);
const A4_WIDTH: f32 = px(2480.0);
const A4_HEIGHT: f32 = px(3508.0);
const CARDS_PER_PAGE: usize = 4;
const VERTICAL_GAP: f32 = px(40.0);
const FOLD_GAP: f32 = px(10.0);
const BORDER: f32 = px(2.0);
const TOP_MARGIN: f32 = px(100.0);
const GRAY: f32 = 0.5;

/// Where the output and the used originals go.
#[derive(Debug, PartialEq)]
pub struct Folders {
    pub output: PathBuf,
    pub archive: PathBuf,
}

impl Folders {
    /// Next to the PDFs; or beside their folder when it is called `input`,
    /// which is how the Python tool is laid out.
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

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn open_card(path: &Path) -> Result<(Source, &'static str)> {
    let password = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let source = Source::open(fs::read(path)?, &password).map_err(|e| match e {
        AppError::InvalidInput(m) if m == "Wrong password" => {
            AppError::InvalidInput("Wrong password (the file name must be the password)".to_owned())
        }
        other => other,
    })?;
    let note = if source.contains(FRONT) && source.contains(BACK) {
        "Added"
    } else {
        "Added, but the card area runs off the page: check it"
    };
    Ok((source, note))
}

fn lay_out(sheet: &mut Sheet, cards: &[Source]) {
    let row_width = FRONT.width + BACK.width + 4.0 * BORDER + FOLD_GAP;
    let row_height = FRONT.height.max(BACK.height) + 2.0 * BORDER;
    let left = (A4_WIDTH - row_width) / 2.0;

    for chunk in cards.chunks(CARDS_PER_PAGE) {
        sheet.new_page();
        let mut top = TOP_MARGIN;
        for (index, card) in chunk.iter().enumerate() {
            if index == 0 {
                sheet.cut_line(top - VERTICAL_GAP / 2.0, GRAY, px(1.0), px(10.0));
            }
            let mut x = left;
            for side in [FRONT, BACK] {
                let outer = Area {
                    left: x + BORDER / 2.0,
                    top: top + BORDER / 2.0,
                    width: side.width + BORDER,
                    height: side.height + BORDER,
                };
                sheet.stroke_rect(outer, GRAY, BORDER);
                sheet.place(card, side, x + BORDER, top + BORDER);
                x += side.width + 2.0 * BORDER + FOLD_GAP;
            }
            sheet.cut_line(
                top + row_height + VERTICAL_GAP / 2.0,
                GRAY,
                px(1.0),
                px(10.0),
            );
            top += row_height + VERTICAL_GAP;
        }
    }
}

fn move_into(file: &Path, folder: &Path) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    // `rename` replaces an older copy, as the Python tool does.
    fs::rename(file, folder.join(file_name(file)))
}

/// Builds the A4 file from `files`, in file-name order. A file that fails is
/// reported and left where it is. Originals move only after the PDF is saved.
pub fn run(mut files: Vec<PathBuf>, move_originals: bool, job: &JobContext) -> Result<Report> {
    files.sort_by_key(|p| file_name(p));
    let folders = files
        .first()
        .map(|f| Folders::for_file(f))
        .ok_or_else(|| AppError::InvalidInput("Add at least one PDF".to_owned()))?;

    let total = files.len();
    let mut cards = Vec::new();
    let mut results = Vec::new();
    for (done, path) in files.into_iter().enumerate() {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let (ok, note) = match open_card(&path) {
            Ok((card, note)) => {
                cards.push(card);
                (true, note.to_owned())
            }
            Err(e) => (false, e.to_string()),
        };
        results.push(FileResult { path, ok, note });
        job.progress(done + 1, total);
    }

    if cards.is_empty() {
        return Ok(Report {
            files: results,
            pdf: None,
            pages: 0,
        });
    }

    let mut sheet = Sheet::new(A4_WIDTH, A4_HEIGHT);
    lay_out(&mut sheet, &cards);
    let pages = sheet.page_count();
    let bytes = sheet.finish()?;
    fs::create_dir_all(&folders.output)?;
    let pdf = folders.output.join(OUTPUT_NAME);
    fs::write(&pdf, bytes)?;

    if move_originals {
        for result in results.iter_mut().filter(|r| r.ok) {
            if let Err(e) = move_into(&result.path, &folders.archive) {
                result.note = format!("Added, but the original was not moved: {e}");
            }
        }
    }

    Ok(Report {
        files: results,
        pdf: Some(pdf),
        pages,
    })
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

    #[test]
    fn a_bad_file_is_reported_and_not_moved() {
        let dir = std::env::temp_dir().join(format!("cw-aadhaar-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bad.pdf");
        fs::write(&file, b"not a pdf").unwrap();

        let (tx, rx) = std::sync::mpsc::channel();
        let input = file.clone();
        let _handle = cw_core::jobs::spawn(
            move |job| {
                let report = run(vec![input], true, job)?;
                tx.send(report).expect("test ended");
                Ok(())
            },
            || {},
        );
        let report = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert!(report.pdf.is_none());
        assert!(!report.files[0].ok);
        assert!(file.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
