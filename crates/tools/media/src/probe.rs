//! Asking ffprobe what is inside a file.

use std::path::Path;

use cw_core::jobs::JobContext;
use cw_core::{AppError, Result};

use crate::process;

#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    /// As ffmpeg writes it, such as `30000/1001`.
    pub rate: String,
    pub pixels: String,
    /// Degrees the player turns the picture, as phones record it.
    pub turn: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub codec: String,
    pub rate: String,
    pub channels: String,
}

#[derive(Debug, Clone, Default)]
pub struct Info {
    pub seconds: f64,
    pub video: Option<Video>,
    pub audio: Option<Audio>,
}

/// Reads ffprobe's `compact` output: `section|key=value|key=value`.
fn parse(text: &str) -> Info {
    let mut info = Info::default();
    for line in text.lines() {
        let mut parts = line.split('|');
        let section = parts.next().unwrap_or_default();
        let fields: Vec<(&str, &str)> = parts.filter_map(|p| p.split_once('=')).collect();
        let get = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k.ends_with(key))
                .map(|(_, v)| (*v).to_owned())
                .unwrap_or_default()
        };
        match (section, get("codec_type").as_str()) {
            ("format", _) => info.seconds = get("duration").parse().unwrap_or(0.0),
            // Cover art in a song counts as a picture, not a video.
            ("stream", "video") if info.video.is_none() && get("attached_pic") != "1" => {
                info.video = Some(Video {
                    codec: get("codec_name"),
                    width: get("width").parse().unwrap_or(0),
                    height: get("height").parse().unwrap_or(0),
                    rate: get("r_frame_rate"),
                    pixels: get("pix_fmt"),
                    turn: get("rotation").parse().unwrap_or(0),
                });
            }
            ("stream", "audio") if info.audio.is_none() => {
                info.audio = Some(Audio {
                    codec: get("codec_name"),
                    rate: get("sample_rate"),
                    channels: get("channels"),
                });
            }
            _ => {}
        }
    }
    info
}

pub fn probe(ffprobe: &Path, file: &Path, job: &JobContext) -> Result<Info> {
    let mut args: Vec<String> = [
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type,codec_name,width,height,r_frame_rate,pix_fmt,sample_rate,channels\
         :stream_disposition=attached_pic:stream_side_data=rotation:format=duration",
        "-of",
        "compact",
    ]
    .map(str::to_owned)
    .to_vec();
    args.push(file.to_string_lossy().into_owned());
    let mut text = String::new();
    process::run(ffprobe, &args, job, |line| {
        text.push_str(line);
        text.push('\n');
    })?;
    let info = parse(&text);
    if info.seconds <= 0.0 {
        return Err(AppError::InvalidInput(format!(
            "{} is not a sound or video file that can be read",
            cw_core::files::name(file)
        )));
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_art_is_not_a_video() {
        let info = parse(
            "stream|codec_name=mp3|codec_type=audio|sample_rate=44100|channels=2\n\
             stream|codec_name=png|codec_type=video|width=300|height=300|disposition:attached_pic=1\n\
             format|duration=12.5\n",
        );
        assert!(info.video.is_none());
        assert_eq!(info.audio.map(|a| a.codec), Some("mp3".to_owned()));
        assert!((info.seconds - 12.5).abs() < f64::EPSILON);
    }
}
