//! What each tab asks for. A tab returns the job when its button is pressed.

use std::path::{Path, PathBuf};

use cw_core::files::{extension, name, natural_order, stem};
use cw_ui::files::{dropped, pick_files, pick_folder, pick_save};
use cw_ui::widgets::{Status, drop_zone, primary_button, secondary_button, status_label};
use egui::Ui;

use crate::screen::Work;
use crate::{audio, download, programs, video};

const AUDIO: [&str; 5] = ["mp3", "wav", "flac", "m4a", "ogg"];
const VIDEO: [&str; 5] = ["mp4", "mkv", "avi", "mov", "webm"];

/// Files dropped or chosen this frame, of the wanted kinds.
fn take(ui: &mut Ui, label: &str, kinds: &[&str]) -> Vec<PathBuf> {
    let mut files = dropped(ui);
    if drop_zone(ui, &format!("Drop {label} here, or click to choose")).clicked() {
        files.extend(pick_files(label, kinds));
    }
    files.retain(|f| kinds.contains(&extension(f).as_str()));
    files.sort_by(|a, b| natural_order(&name(a), &name(b)));
    files
}

/// An ordered list with Up, Down and Remove.
fn list(ui: &mut Ui, files: &mut Vec<PathBuf>) {
    let (mut remove, mut swap) = (None, None);
    let count = files.len();
    egui::ScrollArea::vertical()
        .id_salt("media_files")
        .max_height(260.0)
        .show(ui, |ui| {
            for (index, path) in files.iter().enumerate() {
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Remove").clicked() {
                        remove = Some(index);
                    }
                    if ui.button("Up").clicked() && index > 0 {
                        swap = Some((index - 1, index));
                    }
                    if ui.button("Down").clicked() && index + 1 < count {
                        swap = Some((index, index + 1));
                    }
                    ui.label(name(path));
                });
            }
        });
    if let Some(index) = remove {
        files.remove(index);
    }
    if let Some((a, b)) = swap {
        files.swap(a, b);
    }
}

fn saved(to: &Path) -> String {
    format!("Saved {}", to.display())
}

#[derive(Default)]
pub struct Download {
    link: String,
    into: Option<PathBuf>,
}

impl Download {
    pub fn show(&mut self, ui: &mut Ui, folder: &str) -> Option<Work> {
        let mut work: Option<Work> = None;
        ui.horizontal(|ui| {
            ui.label("Link");
            ui.add(egui::TextEdit::singleline(&mut self.link).desired_width(420.0));
        });
        ui.horizontal(|ui| {
            if secondary_button(ui, "Choose folder").clicked()
                && let Some(chosen) = pick_folder()
            {
                self.into = Some(chosen);
            }
            match &self.into {
                Some(into) => ui.label(into.display().to_string()),
                None => ui.weak("No folder chosen"),
            };
        });
        if programs::find("deno", folder).is_none() {
            status_label(
                ui,
                Status::Warn,
                "Deno was not found. Some YouTube downloads may fail without it.",
            );
        }
        ui.horizontal(|ui| {
            let ready = self.into.is_some() && !self.link.trim().is_empty();
            let clicked = ui
                .add_enabled_ui(ready, |ui| primary_button(ui, "Download MP3").clicked())
                .inner;
            if clicked && let Some(into) = self.into.clone() {
                let (folder, link) = (folder.to_owned(), self.link.clone());
                work = Some(Box::new(move |job| {
                    download::audio(&folder, &link, &into, job)?;
                    Ok(format!("Downloaded to {}", into.display()))
                }));
            }
            if secondary_button(ui, "Update yt-dlp").clicked() {
                let folder = folder.to_owned();
                work = Some(Box::new(move |job| download::update(&folder, job)));
            }
        });
        work
    }
}

#[derive(Default)]
pub struct Audio {
    join: bool,
    file: Option<PathBuf>,
    start: String,
    end: String,
    files: Vec<PathBuf>,
    gap: u32,
    fade: bool,
}

impl Audio {
    pub fn show(&mut self, ui: &mut Ui, folder: &str) -> Option<Work> {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.join, false, "Cut one file");
            ui.selectable_value(&mut self.join, true, "Join files");
        });
        if self.join {
            self.join_files(ui, folder)
        } else {
            self.cut(ui, folder)
        }
    }

    fn cut(&mut self, ui: &mut Ui, folder: &str) -> Option<Work> {
        if let Some(file) = take(ui, "a sound file", &AUDIO).into_iter().next() {
            self.file = Some(file);
        }
        let file = self.file.clone()?;
        ui.label(name(&file));
        ui.horizontal(|ui| {
            ui.label("From");
            ui.add(
                egui::TextEdit::singleline(&mut self.start)
                    .hint_text("0:00")
                    .desired_width(70.0),
            );
            ui.label("to");
            ui.add(
                egui::TextEdit::singleline(&mut self.end)
                    .hint_text("end")
                    .desired_width(70.0),
            );
        });
        if !primary_button(ui, "Cut and save").clicked() {
            return None;
        }
        let ext = extension(&file);
        let to = pick_save(&format!("{} cut.{ext}", stem(&file)), "Sound", &ext)?;
        let (folder, start, end) = (folder.to_owned(), self.start.clone(), self.end.clone());
        Some(Box::new(move |job| {
            audio::cut(&folder, &file, &start, &end, &to, job)?;
            Ok(saved(&to))
        }))
    }

    fn join_files(&mut self, ui: &mut Ui, folder: &str) -> Option<Work> {
        self.files.extend(take(ui, "sound files", &AUDIO));
        list(ui, &mut self.files);
        ui.horizontal(|ui| {
            ui.label("Gap");
            ui.add(
                egui::DragValue::new(&mut self.gap)
                    .range(0..=60)
                    .suffix(" s"),
            );
            ui.checkbox(&mut self.fade, "Fade in and out");
        });
        if self.files.len() < 2 || !primary_button(ui, "Join and save").clicked() {
            return None;
        }
        let to = pick_save("joined.mp3", "MP3", "mp3")?;
        let (folder, files) = (folder.to_owned(), self.files.clone());
        let (gap, fade) = (self.gap, self.fade);
        Some(Box::new(move |job| {
            audio::join(&folder, &files, gap, fade, &to, job)?;
            Ok(saved(&to))
        }))
    }
}

pub struct Video {
    join: bool,
    file: Option<PathBuf>,
    parts: u32,
    exact: bool,
    files: Vec<PathBuf>,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            join: false,
            file: None,
            parts: 2,
            exact: false,
            files: Vec::new(),
        }
    }
}

impl Video {
    pub fn show(&mut self, ui: &mut Ui, folder: &str) -> Option<Work> {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.join, false, "Split one video");
            ui.selectable_value(&mut self.join, true, "Join videos");
        });
        if self.join {
            self.join_videos(ui, folder)
        } else {
            self.split(ui, folder)
        }
    }

    fn split(&mut self, ui: &mut Ui, folder: &str) -> Option<Work> {
        if let Some(file) = take(ui, "a video", &VIDEO).into_iter().next() {
            self.file = Some(file);
        }
        let file = self.file.clone()?;
        ui.label(name(&file));
        ui.horizontal(|ui| {
            ui.label("Equal parts");
            ui.add(egui::DragValue::new(&mut self.parts).range(2..=100));
            ui.separator();
            ui.selectable_value(&mut self.exact, false, "Fast");
            ui.selectable_value(&mut self.exact, true, "Exact (slower)");
        });
        if !self.exact {
            ui.weak("Fast copies the video, so part lengths can be a little uneven.");
        }
        if !primary_button(ui, "Split into a folder").clicked() {
            return None;
        }
        let into = pick_folder()?;
        let (folder, parts, exact) = (folder.to_owned(), self.parts, self.exact);
        Some(Box::new(move |job| {
            let made = video::split(&folder, &file, parts, exact, &into, job)?;
            Ok(format!("Saved {made} parts in {}", into.display()))
        }))
    }

    fn join_videos(&mut self, ui: &mut Ui, folder: &str) -> Option<Work> {
        self.files.extend(take(ui, "videos", &VIDEO));
        list(ui, &mut self.files);
        if self.files.len() < 2 || !primary_button(ui, "Join and save").clicked() {
            return None;
        }
        // MKV holds any kind of video when the first is not MP4.
        let ext = match self.files.first().map(|f| extension(f)) {
            Some(e) if e == "mp4" => "mp4",
            _ => "mkv",
        };
        let to = pick_save(&format!("joined.{ext}"), "Video", ext)?;
        let (folder, files) = (folder.to_owned(), self.files.clone());
        Some(Box::new(move |job| {
            let converted = video::join(&folder, &files, &to, job)?;
            let how = if converted {
                " (videos differed, so they were converted)"
            } else {
                ""
            };
            Ok(format!("{}{how}", saved(&to)))
        }))
    }
}
