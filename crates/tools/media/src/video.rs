//! Splitting and joining video.

use std::fs;
use std::path::{Path, PathBuf};

use cw_core::files::{check_not_original, free_path, stem};
use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};

use crate::audio::list_file;
use crate::output::{Progress, make, text};
use crate::probe::{Info, probe};
use crate::programs::need;

/// Settings for video that has to be compressed again.
const ENCODE: [&str; 12] = [
    "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac",
    "-b:a", "192k",
];

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// Equal parts into `into`. Fast copies the video, so each cut moves to the
/// nearest point the video allows; exact compresses again.
pub fn split(
    folder: &str,
    input: &Path,
    parts: u32,
    exact: bool,
    into: &Path,
    job: &JobContext,
) -> Result<u32> {
    let info = probe(&need("ffprobe", folder)?, input, job)?;
    let ffmpeg = need("ffmpeg", folder)?;
    let parts = parts.max(1);
    let length = info.seconds / f64::from(parts);
    let extension = if exact {
        "mp4".to_owned()
    } else {
        cw_core::files::extension(input)
    };
    for part in 0..parts {
        let start = length * f64::from(part);
        let mut args = strings(&[
            "-ss",
            &start.to_string(),
            "-i",
            &text(input),
            "-t",
            &length.to_string(),
            "-map",
            "0:v:0",
            "-map",
            "0:a?",
        ]);
        args.extend(strings(if exact {
            &ENCODE
        } else {
            &["-c", "copy", "-avoid_negative_ts", "make_zero"]
        }));
        let to = free_path(
            into,
            &format!("{}_part{:03}.{extension}", stem(input), part + 1),
        );
        let progress = Progress {
            done_seconds: start,
            total_seconds: info.seconds,
        };
        make(&ffmpeg, args, &to, &progress, job)?;
    }
    Ok(parts)
}

/// Whether the videos can be joined by copying.
fn matching(infos: &[Info]) -> bool {
    infos.first().is_some_and(|first| {
        infos
            .iter()
            .all(|i| i.video == first.video && i.audio == first.audio)
    })
}

/// Fits every video into the first one's size and speed, adding silence where
/// a video has no sound.
fn filter(infos: &[Info]) -> Result<(String, bool)> {
    let first = infos
        .first()
        .and_then(|i| i.video.as_ref())
        .ok_or_else(|| AppError::InvalidInput("No video found".to_owned()))?;
    let (mut width, mut height) = (first.width, first.height);
    if first.turn.abs() % 180 == 90 {
        std::mem::swap(&mut width, &mut height);
    }
    let (width, height) = (width / 2 * 2, height / 2 * 2);
    let rate = &first.rate;
    let sound = infos.iter().any(|i| i.audio.is_some());
    let mut graph = String::new();
    let mut labels = String::new();
    for (i, info) in infos.iter().enumerate() {
        graph.push_str(&format!(
            "[{i}:v:0]scale={width}:{height}:force_original_aspect_ratio=decrease,\
             pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={rate},format=yuv420p[v{i}];"
        ));
        labels.push_str(&format!("[v{i}]"));
        if !sound {
            continue;
        }
        if info.audio.is_some() {
            graph.push_str(&format!(
                "[{i}:a:0]aresample=48000,aformat=channel_layouts=stereo[a{i}];"
            ));
        } else {
            graph.push_str(&format!(
                "anullsrc=r=48000:cl=stereo,atrim=duration={}[a{i}];",
                info.seconds
            ));
        }
        labels.push_str(&format!("[a{i}]"));
    }
    let audio = if sound { "1[v][a]" } else { "0[v]" };
    graph.push_str(&format!("{labels}concat=n={}:v=1:a={audio}", infos.len()));
    Ok((graph, sound))
}

/// Returns true when the videos did not match and were compressed again.
pub fn join(folder: &str, files: &[PathBuf], to: &Path, job: &JobContext) -> Result<bool> {
    if files.len() < 2 {
        return Err(AppError::InvalidInput("Add at least two videos".to_owned()));
    }
    check_not_original(to, files)?;
    let ffprobe = need("ffprobe", folder)?;
    let mut infos = Vec::new();
    for file in files {
        let info = probe(&ffprobe, file, job)?;
        if info.video.is_none() {
            return Err(AppError::InvalidInput(format!(
                "{} has no video",
                cw_core::files::name(file)
            )));
        }
        infos.push(info);
    }
    let progress = Progress {
        done_seconds: 0.0,
        total_seconds: infos.iter().map(|i| i.seconds).sum(),
    };
    let ffmpeg = need("ffmpeg", folder)?;
    if matching(&infos) {
        let list = list_file(files)?;
        let args = strings(&[
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            &text(&list),
            "-map",
            "0:v:0",
            "-map",
            "0:a?",
            "-c",
            "copy",
        ]);
        let result = make(&ffmpeg, args, to, &progress, job);
        let _ = fs::remove_file(list);
        return result.map(|()| false);
    }
    let (graph, sound) = filter(&infos)?;
    let mut args = Vec::new();
    for file in files {
        args.extend(strings(&["-i", &text(file)]));
    }
    args.extend(strings(&["-filter_complex", &graph, "-map", "[v]"]));
    if sound {
        args.extend(strings(&["-map", "[a]"]));
    }
    args.extend(strings(&ENCODE));
    make(&ffmpeg, args, to, &progress, job)?;
    Ok(true)
}
