//! Downloading the sound of a web video as MP3, with yt-dlp.

use std::path::Path;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};

use crate::output::text;
use crate::process;
use crate::programs::{find, need};

/// Only web links, so pasted text can never be read as a yt-dlp option.
pub fn check_link(link: &str) -> Result<&str> {
    let link = link.trim();
    if (link.starts_with("https://") || link.starts_with("http://"))
        && !link.contains(char::is_whitespace)
    {
        Ok(link)
    } else {
        Err(AppError::InvalidInput(
            "Paste a web link starting with http".to_owned(),
        ))
    }
}

fn percent(line: &str) -> Option<usize> {
    let rest = line.strip_prefix("[download]")?;
    let number = rest.split('%').next()?.trim();
    number.parse::<f32>().ok().map(|p| p as usize)
}

pub fn audio(folder: &str, link: &str, into: &Path, job: &JobContext) -> Result<()> {
    let link = check_link(link)?;
    let yt_dlp = need("yt-dlp", folder)?;
    let ffmpeg = need("ffmpeg", folder)?;
    let mut args: Vec<String> = [
        "-x",
        "--audio-format",
        "mp3",
        "--no-playlist",
        "--force-ipv4",
        "--newline",
        "--encoding",
        "utf-8",
        "--windows-filenames",
        "--no-overwrites",
        "-o",
        "%(title)s.%(ext)s",
    ]
    .map(str::to_owned)
    .to_vec();
    args.extend(["-P".to_owned(), text(into)]);
    args.extend(["--ffmpeg-location".to_owned(), text(&ffmpeg)]);
    if let Some(deno) = find("deno", folder) {
        args.extend(["--js-runtimes".to_owned(), format!("deno:{}", text(&deno))]);
    }
    args.extend(["--".to_owned(), link.to_owned()]);
    process::run(&yt_dlp, &args, job, |line| {
        if let Some(percent) = percent(line) {
            job.progress(percent.min(100), 100);
        }
    })
}

/// Updates the standalone yt-dlp.exe and returns what it said.
pub fn update(folder: &str, job: &JobContext) -> Result<String> {
    let mut last = String::new();
    process::run(&need("yt-dlp", folder)?, &["-U".to_owned()], job, |line| {
        if !line.is_empty() {
            last = line.to_owned();
        }
    })?;
    Ok(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_progress() {
        assert!(check_link(" https://example.com/a?b=1 ").is_ok());
        assert!(check_link("--exec=calc").is_err());
        assert!(check_link("https://a.com --exec x").is_err());
        assert_eq!(percent("[download]  42.3% of 3MiB"), Some(42));
        assert_eq!(percent("[download] Destination: a.webm"), None);
    }
}
