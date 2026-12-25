//! The Media page: download audio, cut and join audio, split and join video.
//! The work is done by ffmpeg and yt-dlp, run only while a job is going.

mod audio;
mod download;
mod output;
mod probe;
mod process;
mod programs;
mod screen;
mod tabs;
#[cfg(test)]
mod tests;
mod video;

pub use screen::MediaScreen;
