//! The Media page: shared state, the running job and its messages.

use cw_core::Result;
use cw_core::jobs::{JobContext, JobHandle, JobUpdate, spawn};
use cw_ui::files::waker;
use cw_ui::widgets::{Status, progress_row, status_label};
use egui::Ui;

use crate::tabs::{Audio, Download, Video};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Download,
    Audio,
    Video,
}

/// A job ready to start; it returns the message to show when done.
pub type Work = Box<dyn FnOnce(&JobContext) -> Result<String> + Send>;

#[derive(Default)]
pub struct MediaScreen {
    tab: Tab,
    download: Download,
    audio: Audio,
    video: Video,
    job: Option<JobHandle<String>>,
    percent: usize,
    message: Option<(Status, String)>,
}

impl MediaScreen {
    fn poll(&mut self) {
        while let Some(update) = self.job.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, .. } => self.percent = done,
                JobUpdate::Finished(result) => {
                    self.job = None;
                    self.message = Some(match result {
                        Ok(text) => (Status::Ok, text),
                        Err(e) => (Status::Error, e.to_string()),
                    });
                }
            }
        }
    }

    /// `folder` is where Settings says ffmpeg and yt-dlp are; may be empty.
    pub fn show(&mut self, ui: &mut Ui, folder: &str) {
        self.poll();
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Download, "Download audio");
            ui.selectable_value(&mut self.tab, Tab::Audio, "Audio cut and join");
            ui.selectable_value(&mut self.tab, Tab::Video, "Video split and join");
        });
        ui.separator();
        let busy = self.job.is_some();
        let work = ui
            .add_enabled_ui(!busy, |ui| match self.tab {
                Tab::Download => self.download.show(ui, folder),
                Tab::Audio => self.audio.show(ui, folder),
                Tab::Video => self.video.show(ui, folder),
            })
            .inner;
        if let Some(work) = work {
            self.percent = 0;
            self.message = None;
            self.job = Some(spawn(work, waker(ui.ctx())));
        }
        if let Some(job) = &self.job
            && progress_row(ui, self.percent, 100)
        {
            job.cancel();
        }
        if let Some((status, text)) = &self.message {
            status_label(ui, *status, text);
        }
    }
}
