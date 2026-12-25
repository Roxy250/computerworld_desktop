//! Cutting and joining sound.

use std::fs;
use std::path::{Path, PathBuf};

use cw_core::files::{check_not_original, extension};
use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};

use crate::output::{Progress, make, text};
use crate::probe::probe;
use crate::programs::need;

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// Seconds from `90`, `1:30` or `1:02:03`.
pub fn seconds(time: &str) -> Option<f64> {
    let mut total = 0.0;
    let mut parts = 0;
    for part in time.trim().split(':') {
        let value: f64 = part.parse().ok().filter(|v: &f64| *v >= 0.0)?;
        total = total * 60.0 + value;
        parts += 1;
    }
    (parts <= 3 && total.is_finite()).then_some(total)
}

fn bad_time() -> AppError {
    AppError::InvalidInput("Enter times as MM:SS, with the end after the start".to_owned())
}

/// The sound is copied, not compressed again. `end` may be left empty.
pub fn cut(
    folder: &str,
    input: &Path,
    start: &str,
    end: &str,
    to: &Path,
    job: &JobContext,
) -> Result<()> {
    check_not_original(to, &[input.to_path_buf()])?;
    let info = probe(&need("ffprobe", folder)?, input, job)?;
    let start = if start.trim().is_empty() {
        0.0
    } else {
        seconds(start).ok_or_else(bad_time)?
    };
    let end = if end.trim().is_empty() {
        info.seconds
    } else {
        seconds(end).ok_or_else(bad_time)?.min(info.seconds)
    };
    if end <= start {
        return Err(bad_time());
    }
    // A copied FLAC would still claim the old length, and FLAC loses nothing anyway.
    let codec = if extension(input) == "flac" {
        "flac"
    } else {
        "copy"
    };
    let args = strings(&[
        "-ss",
        &start.to_string(),
        "-i",
        &text(input),
        "-t",
        &(end - start).to_string(),
        "-map",
        "0:a:0",
        "-c:a",
        codec,
    ]);
    let progress = Progress {
        done_seconds: 0.0,
        total_seconds: end - start,
    };
    make(&need("ffmpeg", folder)?, args, to, &progress, job)
}

/// The filter for joining with gaps or fades. Gaps go between songs only.
fn filter(lengths: &[f64], gap: f64, fade: bool) -> String {
    let mut graph = String::new();
    let mut labels = String::new();
    for (i, length) in lengths.iter().enumerate() {
        graph.push_str(&format!(
            "[{i}:a:0]aresample=44100,aformat=sample_fmts=fltp:channel_layouts=stereo"
        ));
        if fade {
            let out = (length - 1.0).max(0.0);
            graph.push_str(&format!(",afade=t=in:d=1,afade=t=out:st={out}:d=1"));
        }
        if gap > 0.0 && i + 1 < lengths.len() {
            graph.push_str(&format!(",apad=pad_dur={gap}"));
        }
        graph.push_str(&format!("[a{i}];"));
        labels.push_str(&format!("[a{i}]"));
    }
    format!("{graph}{labels}concat=n={}:v=0:a=1[out]", lengths.len())
}

/// The list ffmpeg reads when files can be joined without re-encoding.
pub fn list_file(files: &[PathBuf]) -> Result<PathBuf> {
    let list: String = files
        .iter()
        .map(|f| format!("file '{}'\n", text(f).replace('\'', "'\\''")))
        .collect();
    let path = std::env::temp_dir().join(format!("cw-join-{}.txt", std::process::id()));
    fs::write(&path, list)?;
    Ok(path)
}

/// Makes an MP3. Matching MP3s with no gap or fade are copied as they are.
pub fn join(
    folder: &str,
    files: &[PathBuf],
    gap: u32,
    fade: bool,
    to: &Path,
    job: &JobContext,
) -> Result<()> {
    if files.len() < 2 {
        return Err(AppError::InvalidInput("Add at least two files".to_owned()));
    }
    check_not_original(to, files)?;
    let ffprobe = need("ffprobe", folder)?;
    let mut infos = Vec::new();
    for file in files {
        infos.push(probe(&ffprobe, file, job)?);
    }
    let first = infos.first().and_then(|i| i.audio.clone());
    let copy = gap == 0
        && !fade
        && first.as_ref().is_some_and(|a| a.codec == "mp3")
        && infos.iter().all(|i| i.audio == first);
    let lengths: Vec<f64> = infos.iter().map(|i| i.seconds).collect();
    let progress = Progress {
        done_seconds: 0.0,
        total_seconds: lengths.iter().sum::<f64>() + f64::from(gap) * (files.len() - 1) as f64,
    };
    let ffmpeg = need("ffmpeg", folder)?;
    if copy {
        let list = list_file(files)?;
        let args = strings(&[
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            &text(&list),
            "-map",
            "0:a:0",
            "-c:a",
            "copy",
        ]);
        let result = make(&ffmpeg, args, to, &progress, job);
        let _ = fs::remove_file(list);
        return result;
    }
    let mut args = Vec::new();
    for file in files {
        args.extend(strings(&["-i", &text(file)]));
    }
    args.extend(strings(&[
        "-filter_complex",
        &filter(&lengths, f64::from(gap), fade),
        "-map",
        "[out]",
        "-c:a",
        "libmp3lame",
        "-q:a",
        "2",
    ]));
    make(&ffmpeg, args, to, &progress, job)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(seconds("90"), Some(90.0));
        assert_eq!(seconds("1:30"), Some(90.0));
        assert_eq!(seconds("1:02:03"), Some(3723.0));
        assert_eq!(seconds("1:2:3:4"), None);
        assert_eq!(seconds("a"), None);
    }

    #[test]
    fn gap_goes_between_songs_only() {
        let graph = filter(&[10.0, 10.0], 2.0, false);
        assert_eq!(graph.matches("apad").count(), 1);
    }
}
