//! The PDF tools page: add files, choose, run, then save or print.

use std::path::PathBuf;
use std::sync::Arc;

use cw_core::files::{check_not_original, extension, name, natural_order, write_new};
use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::output;
use cw_print::picture::{load, on_white};
use cw_printui::{Choice, PrintWindow};
use cw_ui::files::{dropped, pick_files, pick_folder, pick_save, waker};
use cw_ui::widgets::{
    Status, drop_zone, primary_button, progress_row, secondary_button, status_label,
};
use egui::{TextureHandle, Ui};
use image::RgbImage;

use crate::options::{Kind, Options};
use crate::pages::PagesTool;
use crate::run::{Action, Done, run};
use crate::{Output, size_text};

/// The files and results of one tool; each tab keeps its own.
#[derive(Default)]
struct Tool {
    files: Vec<PathBuf>,
    /// The action that made `outputs`, so changed choices discard them.
    made: Option<Action>,
    outputs: Vec<Output>,
    job: Option<JobHandle<Done>>,
    printing: Option<JobHandle<()>>,
    print_window: Option<PrintWindow>,
    progress: (usize, usize),
    messages: Vec<(Status, String)>,
    /// The result is being drawn for the right half.
    drawing: Option<JobHandle<Vec<RgbImage>>>,
    previews: Vec<TextureHandle>,
    /// Already run for this list, so a failure is not retried without end.
    tried: Option<Action>,
}

impl Tool {
    fn busy(&self) -> bool {
        self.job.is_some() || self.printing.is_some()
    }

    fn changed(&mut self) {
        self.outputs.clear();
        self.messages.clear();
        self.made = None;
        self.drawing = None;
        self.previews.clear();
        self.tried = None;
    }

    fn add(&mut self, kind: Kind, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let (mut good, bad): (Vec<_>, Vec<_>) =
            paths.into_iter().partition(|p| kind.accepts(&extension(p)));
        good.sort_by(|a, b| natural_order(&name(a), &name(b)));
        good.retain(|p| !self.files.contains(p));
        self.changed();
        self.files.extend(good);
        if !bad.is_empty() {
            self.messages.push((
                Status::Warn,
                format!("{} file(s) not added: wrong type for this tool", bad.len()),
            ));
        }
    }

    fn draw(&mut self, ctx: &egui::Context) {
        let Some(first) = self.outputs.first() else {
            return;
        };
        let (data, pdf) = (first.data.clone(), first.name.ends_with(".pdf"));
        self.drawing = Some(spawn(
            move |_| {
                if pdf {
                    output::previews(&data, 70.0)
                } else {
                    Ok(vec![on_white(&load(&data)?.picture)])
                }
            },
            waker(ctx),
        ));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Some(update) = self.drawing.as_ref().and_then(JobHandle::try_next) {
            if let JobUpdate::Finished(result) = update {
                self.drawing = None;
                // A result that cannot be drawn can still be saved.
                self.previews = result
                    .unwrap_or_default()
                    .iter()
                    .map(|p| {
                        let size = [p.width() as usize, p.height() as usize];
                        let image = egui::ColorImage::from_rgb(size, p.as_raw());
                        ctx.load_texture("result", image, egui::TextureOptions::LINEAR)
                    })
                    .collect();
            }
        }
        let mut finished = false;
        while let Some(update) = self.job.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.job = None;
                    match result {
                        Ok(done) => {
                            self.outputs = done.outputs;
                            finished = true;
                            self.messages
                                .extend(done.failed.into_iter().map(|f| (Status::Error, f)));
                        }
                        Err(e) => {
                            self.made = None;
                            self.messages.push((Status::Error, e.to_string()));
                        }
                    }
                }
            }
        }
        while let Some(update) = self.printing.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.printing = None;
                    self.messages.push(match result {
                        Ok(()) => (Status::Ok, "Sent to the printer".to_owned()),
                        Err(e) => (Status::Error, e.to_string()),
                    });
                }
            }
        }
        if finished {
            self.draw(ctx);
        }
    }

    fn start(&mut self, action: Action, ctx: &egui::Context) {
        self.changed();
        self.made = Some(action);
        self.tried = Some(action);
        self.progress = (0, self.files.len());
        let files = self.files.clone();
        self.job = Some(spawn(move |job| run(action, &files, job), waker(ctx)));
    }

    /// One result is saved by name; several go into a chosen folder.
    fn save(&mut self) {
        let saved = match self.outputs.as_slice() {
            [] => return,
            [only] => {
                let ext = only.name.rsplit('.').next().unwrap_or_default();
                let Some(to) = pick_save(&only.name, &ext.to_uppercase(), ext) else {
                    return;
                };
                check_not_original(&to, &self.files).and_then(|()| {
                    std::fs::write(&to, &only.data)?;
                    Ok(format!("Saved {}", to.display()))
                })
            }
            many => {
                let Some(folder) = pick_folder() else {
                    return;
                };
                many.iter()
                    .try_for_each(|o| write_new(&folder, &o.name, &o.data).map(drop))
                    .map(|()| format!("Saved {} files in {}", many.len(), folder.display()))
            }
        };
        self.messages.push(match saved {
            Ok(text) => (Status::Ok, text),
            Err(e) => (Status::Error, format!("Could not save: {e}")),
        });
    }

    fn print(&mut self, data: Arc<Vec<u8>>) {
        self.print_window = Some(PrintWindow::new(data, None));
    }

    fn show_print_window(&mut self, ctx: &egui::Context) {
        let Some(window) = &mut self.print_window else {
            return;
        };
        let choice = window.show(ctx);
        if matches!(choice, Choice::Open) {
            return;
        }
        let Some(window) = self.print_window.take() else {
            return;
        };
        let Choice::Print(chosen) = choice else {
            return;
        };
        let data = window.data.clone();
        self.progress = (0, 1);
        self.printing = Some(spawn(
            move |job| output::print(&data, &chosen, "Computer World", job),
            waker(ctx),
        ));
    }

    fn show_files(&mut self, ui: &mut Ui, ordered: bool) {
        let (mut remove, mut swap) = (None, None);
        egui::ScrollArea::vertical()
            .id_salt("converter_files")
            .max_height(220.0)
            .show(ui, |ui| {
                for (index, path) in self.files.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if secondary_button(ui, "Remove").clicked() {
                            remove = Some(index);
                        }
                        if ordered {
                            if ui.button("Up").clicked() && index > 0 {
                                swap = Some((index - 1, index));
                            }
                            if ui.button("Down").clicked() && index + 1 < self.files.len() {
                                swap = Some((index, index + 1));
                            }
                        }
                        ui.label(name(path));
                        if let Ok(meta) = path.metadata() {
                            ui.weak(size_text(meta.len() as usize));
                        }
                    });
                }
            });
        if let Some(index) = remove {
            self.files.remove(index);
            self.changed();
        }
        if let Some((a, b)) = swap {
            self.files.swap(a, b);
            self.changed();
        }
    }

    fn show_results(&mut self, ui: &mut Ui) {
        if self.outputs.is_empty() {
            return;
        }
        ui.separator();
        let printable = match self.outputs.as_slice() {
            [only] if only.name.ends_with(".pdf") => Some(only.data.clone()),
            _ => None,
        };
        let (mut save, mut print) = (false, false);
        ui.horizontal(|ui| {
            save = primary_button(ui, "Save").clicked();
            if printable.is_some() {
                print = secondary_button(ui, "Print").clicked();
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("converter_results")
            .max_height(220.0)
            .show(ui, |ui| {
                for output in &self.outputs {
                    ui.horizontal(|ui| {
                        ui.label(&output.name);
                        ui.weak(&output.note);
                    });
                }
            });
        if save {
            self.save();
        }
        if print && let Some(data) = printable {
            self.print(Arc::new(data));
        }
    }
}

#[derive(Default)]
pub struct ConverterScreen {
    selected: usize,
    options: Options,
    tools: [Tool; 4],
    pages: PagesTool,
}

impl ConverterScreen {
    pub fn show(&mut self, ui: &mut Ui) {
        for tool in &mut self.tools {
            tool.poll(ui.ctx());
            tool.show_print_window(ui.ctx());
        }
        ui.horizontal(|ui| {
            for (index, kind) in Kind::ALL.into_iter().enumerate() {
                ui.selectable_value(&mut self.selected, index, kind.name());
            }
            ui.selectable_value(&mut self.selected, Kind::ALL.len(), "Merge and split");
        });
        ui.separator();
        if self.selected == Kind::ALL.len() {
            self.pages.show(ui);
            return;
        }
        let kind = Kind::ALL[self.selected.min(Kind::ALL.len() - 1)];
        let Some(tool) = self.tools.get_mut(self.selected) else {
            return;
        };
        let options = &mut self.options;
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            tool.show(left, options, kind);
            cw_ui::preview::pages(right, &tool.previews);
        });
    }
}

impl Tool {
    fn show(&mut self, ui: &mut Ui, options: &mut Options, kind: Kind) {
        let tool = self;
        let busy = tool.busy();
        ui.add_enabled_ui(!busy, |ui| options.show(ui, kind));
        let action = options.action(kind);
        if !busy && tool.made.is_some_and(|made| made != action) {
            tool.changed();
        }

        if !busy {
            tool.add(kind, dropped(ui));
            if drop_zone(ui, "Drop files here, or click to choose").clicked() {
                tool.add(kind, pick_files(kind.name(), &kind.extensions()));
            }
        }
        ui.add_enabled_ui(!busy, |ui| tool.show_files(ui, kind == Kind::ToPdf));
        if kind == Kind::ToPdf && !busy && tool.tried != Some(action) && !tool.files.is_empty() {
            tool.start(action, ui.ctx());
        }

        if busy {
            if progress_row(ui, tool.progress.0, tool.progress.1) {
                if let Some(job) = &tool.job {
                    job.cancel();
                }
                if let Some(job) = &tool.printing {
                    job.cancel();
                }
            }
        } else if !tool.files.is_empty() {
            ui.horizontal(|ui| {
                // Only one filled button at a time: Save once there are results.
                let clicked = if tool.outputs.is_empty() {
                    primary_button(ui, kind.verb()).clicked()
                } else {
                    secondary_button(ui, kind.verb()).clicked()
                };
                if clicked {
                    tool.start(action, ui.ctx());
                }
                if secondary_button(ui, "Clear list").clicked() {
                    tool.files.clear();
                    tool.changed();
                }
            });
        }
        for (status, text) in &tool.messages {
            status_label(ui, *status, text);
        }
        if !busy {
            tool.show_results(ui);
        }
    }
}
