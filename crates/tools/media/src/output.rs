//! Running ffmpeg so that a half-made file never takes the real name.

use std::fs;
use std::path::{Path, PathBuf};

use cw_core::Result;
use cw_core::jobs::JobContext;

use crate::process;

/// How far along the whole job is.
pub struct Progress {
    pub done_seconds: f64,
    pub total_seconds: f64,
}

pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Same folder and extension, so ffmpeg knows the format and renaming is quick.
fn part_path(to: &Path) -> PathBuf {
    to.with_file_name(format!(
        "part-{}-{}",
        std::process::id(),
        cw_core::files::name(to)
    ))
}

/// `args` is everything but the output file.
pub fn make(
    ffmpeg: &Path,
    args: Vec<String>,
    to: &Path,
    progress: &Progress,
    job: &JobContext,
) -> Result<()> {
    let part = part_path(to);
    let mut all: Vec<String> = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
        "-y",
    ]
    .map(str::to_owned)
    .to_vec();
    all.extend(args);
    all.push(text(&part));
    let mut shown = 0;
    let result = process::run(ffmpeg, &all, job, |line| {
        let Some(micros) = line.strip_prefix("out_time_us=") else {
            return;
        };
        let seconds = micros.parse::<f64>().unwrap_or(0.0) / 1e6 + progress.done_seconds;
        let percent = (seconds / progress.total_seconds * 100.0).clamp(0.0, 100.0) as usize;
        if percent != shown {
            shown = percent;
            job.progress(percent, 100);
        }
    })
    .and_then(|()| Ok(fs::rename(&part, to)?));
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}
