//! Doing the chosen job on each file, away from the window.

use std::fs;
use std::path::PathBuf;

use cw_core::files::{extension, name, stem};
use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};

use crate::topdf::Layout;
use crate::{Output, compress, convert, export, size_text, topdf};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Compress { limit: usize },
    Convert { png: bool, longest: Option<u32> },
    ToPdf { layout: Layout, separate: bool },
    Export { flat: bool, dpi: u16 },
}

#[derive(Default, Debug)]
pub struct Done {
    pub outputs: Vec<Output>,
    /// One plain-English line for each file that failed.
    pub failed: Vec<String>,
}

pub fn run(action: Action, files: &[PathBuf], job: &JobContext) -> Result<Done> {
    let mut done = Done::default();
    let total = files.len();
    if let Action::ToPdf {
        layout,
        separate: false,
    } = action
    {
        let mut data = Vec::with_capacity(total);
        for path in files {
            data.push(fs::read(path)?);
        }
        let pdf = topdf::build(layout, data, job)?;
        let first = files.first().map(|p| stem(p)).unwrap_or_default();
        done.outputs.push(Output {
            name: format!("{first}.pdf"),
            note: format!("{total} picture(s), {}", size_text(pdf.len())),
            data: pdf,
        });
        return Ok(done);
    }
    for (index, path) in files.iter().enumerate() {
        if job.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        match one(action, path, total == 1, job) {
            Ok(outputs) => done.outputs.extend(outputs),
            Err(AppError::Cancelled) => return Err(AppError::Cancelled),
            Err(e) => done.failed.push(format!("{}: {e}", name(path))),
        }
        if total > 1 {
            job.progress(index + 1, total);
        }
    }
    Ok(done)
}

fn one(action: Action, path: &PathBuf, only: bool, job: &JobContext) -> Result<Vec<Output>> {
    let data = fs::read(path)?;
    let (stem, original) = (stem(path), name(path));
    Ok(match action {
        Action::Compress { limit } => vec![if extension(path) == "pdf" {
            compress::pdf(&stem, &original, data, limit, job)?
        } else {
            compress::picture(&stem, &original, data, limit)?
        }],
        Action::Convert { png, longest } => vec![convert::convert(&stem, data, png, longest)?],
        Action::ToPdf { layout, .. } => {
            let pdf = topdf::build(layout, vec![data], job)?;
            vec![Output {
                name: format!("{stem}.pdf"),
                note: size_text(pdf.len()),
                data: pdf,
            }]
        }
        Action::Export { flat, dpi } => export::export(&stem, data, flat, dpi, only, job)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topdf::{Paper, Turn};
    use cw_core::jobs::{JobUpdate, spawn};
    use cw_print::RasterPdf;

    fn wait(action: Action, files: Vec<PathBuf>) -> Done {
        let handle = spawn(move |job| run(action, &files, job), || {});
        loop {
            if let Some(JobUpdate::Finished(result)) = handle.try_next() {
                return result.unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn pictures_to_pdf_to_jpg_to_small_pdf() {
        let dir = std::env::temp_dir().join(format!("cw-converter-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut files = Vec::new();
        for (i, ext) in ["png", "jpg", "png"].into_iter().enumerate() {
            let path = dir.join(format!("p{i}.{ext}"));
            image::RgbImage::from_fn(300, 420, |x, y| image::Rgb([x as u8, y as u8, 90]))
                .save(&path)
                .unwrap();
            files.push(path);
        }
        files.push(dir.join("missing.png"));
        let layout = Layout {
            paper: Paper::A4,
            per_page: 2,
            turn: Turn::Auto,
            fill: true,
        };
        let separate = wait(
            Action::ToPdf {
                layout,
                separate: true,
            },
            files.clone(),
        );
        assert_eq!((separate.outputs.len(), separate.failed.len()), (3, 1));
        files.pop();
        let joined = wait(
            Action::ToPdf {
                layout,
                separate: false,
            },
            files,
        );
        let pdf = dir.join("all.pdf");
        fs::write(&pdf, &joined.outputs[0].data).unwrap();
        assert_eq!(
            RasterPdf::open(joined.outputs[0].data.clone())
                .unwrap()
                .page_count(),
            2
        );
        let jpgs = wait(
            Action::Export {
                flat: false,
                dpi: 100,
            },
            vec![pdf.clone()],
        );
        assert_eq!(jpgs.outputs.len(), 2);
        assert_eq!(jpgs.outputs[1].name, "all_page2.jpg");
        let flat = wait(
            Action::Export {
                flat: true,
                dpi: 200,
            },
            vec![pdf.clone()],
        );
        let limit = flat.outputs[0].data.len() / 2;
        let flat_path = dir.join("flat.pdf");
        fs::write(&flat_path, &flat.outputs[0].data).unwrap();
        let small = wait(Action::Compress { limit }, vec![flat_path]);
        assert!(
            small.outputs[0].data.len() <= limit,
            "{}",
            small.outputs[0].note
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
