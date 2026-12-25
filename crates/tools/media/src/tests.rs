//! Runs the real programs on tiny generated files. Skipped where they are not
//! installed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use cw_core::jobs::{JobContext, JobUpdate, spawn};
use cw_core::{AppError, Result};

use crate::probe::{Info, probe};
use crate::{audio, programs, video};

fn wait<T: Send + 'static>(work: impl FnOnce(&JobContext) -> Result<T> + Send + 'static) -> T {
    let job = spawn(work, || {});
    loop {
        if let Some(JobUpdate::Finished(result)) = job.try_next() {
            return result.unwrap();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn info(file: &Path) -> Info {
    let file = file.to_path_buf();
    wait(move |job| probe(&programs::need("ffprobe", "")?, &file, job))
}

fn make(args: &str, to: &Path) {
    let ffmpeg = programs::find("ffmpeg", "").unwrap();
    let status = Command::new(ffmpeg)
        .args(["-loglevel", "error", "-y"])
        .args(args.split_whitespace())
        .arg(to)
        .status()
        .unwrap();
    assert!(status.success());
}

fn near(seconds: f64, wanted: f64) {
    assert!((seconds - wanted).abs() < 0.3, "{seconds} not {wanted}");
}

#[test]
fn sound_and_video_jobs() {
    if programs::find("ffmpeg", "").is_none() || programs::find("ffprobe", "").is_none() {
        return;
    }
    // A space and an apostrophe, as in real names.
    let dir = std::env::temp_dir().join(format!("cw media's {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let at = |name: &str| dir.join(name);

    let song = at("a song.mp3");
    make("-f lavfi -i sine=d=4", &song);
    let (from, to) = (song.clone(), at("cut.mp3"));
    wait(move |job| audio::cut("", &from, "0:01", "0:03", &to, job));
    near(info(&at("cut.mp3")).seconds, 2.0);

    let files: Vec<PathBuf> = vec![song.clone(), at("cut.mp3")];
    for (gap, fade, name, wanted) in [(0, false, "copied.mp3", 6.0), (2, true, "gap.mp3", 8.0)] {
        let (files, to) = (files.clone(), at(name));
        wait(move |job| audio::join("", &files, gap, fade, &to, job));
        near(info(&at(name)).seconds, wanted);
    }

    let clip = at("clip.mp4");
    make(
        "-f lavfi -i testsrc=d=4:s=160x120:r=10 -f lavfi -i sine=d=4 -shortest \
         -c:v libx264 -g 10 -c:a aac",
        &clip,
    );
    for exact in [false, true] {
        let into = at(if exact { "exact" } else { "fast" });
        std::fs::create_dir_all(&into).unwrap();
        let (from, folder) = (clip.clone(), into.clone());
        wait(move |job| video::split("", &from, 2, exact, &folder, job));
        near(info(&into.join("clip_part001.mp4")).seconds, 2.0);
        near(info(&into.join("clip_part002.mp4")).seconds, 2.0);
    }

    // Same kind: copied. Different size and no sound: converted.
    let other = at("other.mp4");
    make(
        "-f lavfi -i testsrc=d=2:s=96x128:r=15 -c:v libx264 -pix_fmt yuv420p",
        &other,
    );
    for (second, name, converted, wanted) in [
        (clip.clone(), "same.mp4", false, 8.0),
        (other, "mixed.mp4", true, 6.0),
    ] {
        let (files, to) = (vec![clip.clone(), second], at(name));
        assert_eq!(
            wait(move |job| video::join("", &files, &to, job)),
            converted
        );
        near(info(&at(name)).seconds, wanted);
    }

    // Cancel leaves neither the result nor a part file.
    let (from, to) = (vec![clip.clone(), at("mixed.mp4")], at("no.mp4"));
    let job = spawn(move |job| video::join("", &from, &to, job), || {});
    job.cancel();
    loop {
        if let Some(JobUpdate::Finished(result)) = job.try_next() {
            assert!(matches!(result, Err(AppError::Cancelled)));
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!at("no.mp4").exists());
    let parts = std::fs::read_dir(&dir).unwrap().filter(|e| {
        e.as_ref()
            .is_ok_and(|e| e.file_name().to_string_lossy().starts_with("part-"))
    });
    assert_eq!(parts.count(), 0);
    std::fs::remove_dir_all(dir).unwrap();
}
