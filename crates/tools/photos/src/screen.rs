//! The passport photo screen: pick photos, adjust the frame, print.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use cw_core::jobs::{JobHandle, JobUpdate, spawn};
use cw_print::{output, store};
use cw_printui::{Choice, PrintWindow};
use cw_ui::widgets::{
    Status, drop_zone, primary_button, progress_row, secondary_button, status_label,
};
use egui::emath::Rot2;
use egui::{Color32, Rect, Sense, Stroke, TextureHandle, Ui, pos2, vec2};
use image::RgbImage;

use crate::layout::{DEFAULT_GAP, Layout};
use crate::photo::{Crop, frame, load};
use crate::sheet;

const EDITOR_HEIGHT: f32 = 270.0;
/// Room kept beside a file name for the copies box and Remove.
const LIST_BUTTONS: f32 = 170.0;
const EXTENSIONS: [&str; 7] = ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"];

type Loaded = Vec<(PathBuf, std::result::Result<RgbImage, String>)>;
/// The sheet and small pictures of its pages.
type Finished = (Vec<u8>, Vec<RgbImage>);

#[derive(Clone, Copy)]
enum Then {
    Preview,
    Print,
    Save,
}

struct Photo {
    path: PathBuf,
    full: Arc<RgbImage>,
    texture: TextureHandle,
    crop: Crop,
    copies: u32,
}

struct Built {
    data: Arc<Vec<u8>>,
}

pub struct PassportScreen {
    layout: Layout,
    gap: f32,
    photos: Vec<Photo>,
    selected: usize,
    built: Option<Built>,
    /// Printed or saved, so the next photo starts a new list.
    done: bool,
    loading: Option<JobHandle<Loaded>>,
    building: Option<(JobHandle<Finished>, Then)>,
    printing: Option<JobHandle<()>>,
    print_window: Option<PrintWindow>,
    progress: (usize, usize),
    previews: Vec<TextureHandle>,
    message: Option<(Status, String)>,
    wake: Option<egui::Context>,
    tidied: Option<(Instant, u16)>,
    /// Something changed, so the preview must be made again.
    stale: bool,
    /// The user typed their own A4 copies, so they are not shared out again.
    own_copies: bool,
}

impl Default for PassportScreen {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
            gap: DEFAULT_GAP,
            photos: Vec::new(),
            selected: 0,
            built: None,
            done: false,
            loading: None,
            building: None,
            printing: None,
            print_window: None,
            progress: (0, 1),
            previews: Vec::new(),
            message: None,
            wake: None,
            tidied: None,
            stale: false,
            own_copies: false,
        }
    }
}

fn prints_folder() -> PathBuf {
    store::folder().join("photos")
}

fn is_photo(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn texture(ctx: &egui::Context, picture: &RgbImage) -> TextureHandle {
    let size = [picture.width() as usize, picture.height() as usize];
    let image = egui::ColorImage::from_rgb(size, picture.as_raw());
    ctx.load_texture("photo", image, egui::TextureOptions::LINEAR)
}

fn screen_copy(ctx: &egui::Context, picture: &RgbImage) -> TextureHandle {
    let (width, height) = picture.dimensions();
    let longest = width.max(height);
    if longest <= 1000 {
        return texture(ctx, picture);
    }
    let small =
        image::imageops::thumbnail(picture, width * 1000 / longest, height * 1000 / longest);
    texture(ctx, &small)
}

#[cfg(windows)]
fn pick_photos() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Photos", &EXTENSIONS)
        .pick_files()
        .unwrap_or_default()
}

#[cfg(not(windows))]
fn pick_photos() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(windows)]
fn pick_save() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name("passport_photos.pdf")
        .save_file()
}

#[cfg(not(windows))]
fn pick_save() -> Option<PathBuf> {
    None
}

fn waker(ctx: Option<egui::Context>) -> impl Fn() + Send + Sync + 'static {
    move || {
        if let Some(ctx) = &ctx {
            ctx.request_repaint();
        }
    }
}

/// Draws the framed part of a photo, turned by `angle` degrees about the frame's
/// centre. What falls outside the photo is white, as it prints.
fn paint_turned(
    ui: &Ui,
    texture: egui::TextureId,
    rect: Rect,
    image: egui::Vec2,
    [left, top, width, height]: [f32; 4],
    angle: f32,
) {
    let centre = vec2(left + width / 2.0, top + height / 2.0) * image;
    let scale = rect.width() / (width * image.x);
    let turn = Rot2::from_angle(angle.to_radians());
    let mut mesh = egui::Mesh::with_texture(texture);
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.center() + turn * ((vec2(u, v) * image - centre) * scale),
            uv: pos2(u, v),
            color: Color32::WHITE,
        });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::WHITE);
    painter.add(mesh);
}

impl PassportScreen {
    /// Deletes kept sheets that are too old.
    pub fn tidy(&mut self, keep_days: u16) {
        let due = self.tidied.is_none_or(|(at, days)| {
            days != keep_days || at.elapsed() >= Duration::from_secs(60 * 60)
        });
        if due {
            store::purge(&prints_folder(), keep_days, SystemTime::now());
            self.tidied = Some((Instant::now(), keep_days));
        }
    }

    fn changed(&mut self) {
        self.built = None;
        self.message = None;
        self.done = false;
        // A preview still being made is out of date.
        if matches!(self.building, Some((_, Then::Preview))) {
            self.building = None;
        }
        self.stale = !self.photos.is_empty();
        if self.photos.is_empty() {
            self.previews.clear();
        }
    }

    fn clear(&mut self) {
        self.photos.clear();
        self.selected = 0;
        self.own_copies = false;
        self.changed();
    }

    /// Fills the A4 page, sharing its places between the people.
    fn share_page(&mut self) {
        if self.layout != Layout::A4 || self.own_copies || self.photos.is_empty() {
            return;
        }
        let places = crate::layout::arrange(Layout::A4, &[1000], self.gap)
            .first()
            .map_or(30, Vec::len);
        let shares = crate::layout::shared(places, self.photos.len());
        for (photo, share) in self.photos.iter_mut().zip(shares) {
            photo.copies = share;
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        let paths: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| is_photo(p) && (self.done || !self.photos.iter().any(|x| &x.path == p)))
            .collect();
        if paths.is_empty() {
            return;
        }
        if self.done {
            self.clear();
        }
        self.progress = (0, paths.len());
        self.loading = Some(spawn(
            move |job| {
                let total = paths.len();
                let mut loaded = Vec::new();
                for (index, path) in paths.into_iter().enumerate() {
                    if job.is_cancelled() {
                        break;
                    }
                    let picture = load(&path).map_err(|e| e.to_string());
                    loaded.push((path, picture));
                    job.progress(index + 1, total);
                }
                Ok(loaded)
            },
            waker(self.wake.clone()),
        ));
    }

    fn poll(&mut self) {
        while let Some(update) = self.loading.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.loading = None;
                    match result {
                        Ok(loaded) => self.loaded(loaded),
                        Err(e) => self.message = Some((Status::Error, e.to_string())),
                    }
                }
            }
        }
        while let Some((job, then)) = &self.building {
            let then = *then;
            let Some(update) = job.try_next() else { break };
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.building = None;
                    match result {
                        Ok((data, previews)) => self.sheet_built(data, &previews, then),
                        Err(e) => self.message = Some((Status::Error, e.to_string())),
                    }
                }
            }
        }
        while let Some(update) = self.printing.as_ref().and_then(JobHandle::try_next) {
            match update {
                JobUpdate::Progress { done, total } => self.progress = (done, total),
                JobUpdate::Finished(result) => {
                    self.printing = None;
                    self.message = Some(match result {
                        Ok(()) => (Status::Ok, "Sent to the printer".to_owned()),
                        Err(e) => (Status::Error, e.to_string()),
                    });
                }
            }
        }
    }

    fn loaded(&mut self, loaded: Loaded) {
        let Some(ctx) = self.wake.clone() else { return };
        self.changed();
        for (path, picture) in loaded {
            match picture {
                Ok(picture) => {
                    self.selected = self.photos.len();
                    self.photos.push(Photo {
                        texture: screen_copy(&ctx, &picture),
                        full: Arc::new(picture),
                        crop: Crop::default(),
                        copies: self.layout.default_copies(),
                        path,
                    });
                }
                Err(e) => {
                    self.message = Some((Status::Error, format!("{}: {e}", name_of(&path))));
                }
            }
        }
        self.share_page();
        self.stale = !self.photos.is_empty();
    }

    fn sheet_built(&mut self, data: Vec<u8>, previews: &[RgbImage], then: Then) {
        let Some(ctx) = self.wake.clone() else { return };
        self.previews = previews.iter().map(|p| texture(&ctx, p)).collect();
        self.built = Some(Built {
            data: Arc::new(data),
        });
        self.finish(then);
    }

    fn finish(&mut self, then: Then) {
        let Some(built) = &self.built else { return };
        let data = built.data.clone();
        match then {
            Then::Preview => {}
            Then::Print => self.print(data, Some("Passport.pdf")),
            Then::Save => {
                if let Some(to) = pick_save() {
                    self.message = Some(match std::fs::write(&to, data.as_ref()) {
                        Ok(()) => {
                            self.done = true;
                            (Status::Ok, format!("Saved {}", to.display()))
                        }
                        Err(e) => (Status::Error, format!("Could not save: {e}")),
                    });
                }
            }
        }
    }

    /// Opens the print window. `keep` is the name to keep a copy under.
    fn print(&mut self, data: Arc<Vec<u8>>, keep: Option<&str>) {
        self.print_window = Some(PrintWindow::new(data, keep.map(str::to_owned)));
    }

    fn show_print_window(&mut self, ctx: &egui::Context, keep_days: u16) {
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
        // Printing the same sheet again keeps no second copy.
        if keep_days > 0
            && !self.done
            && let Some(name) = &window.keep
            && let Err(e) = store::keep(&prints_folder(), name, &data)
        {
            self.message = Some((Status::Warn, format!("No copy kept: {e}")));
        }
        self.done = true;
        self.progress = (0, 1);
        self.printing = Some(spawn(
            move |job| output::print(&data, &chosen, "Computer World photos", job),
            waker(self.wake.clone()),
        ));
    }

    fn build(&mut self, then: Then) {
        let photos: Vec<_> = self
            .photos
            .iter()
            .map(|p| (p.full.clone(), p.crop, p.copies))
            .collect();
        let (layout, gap) = (self.layout, self.gap);
        self.progress = (0, 1);
        self.message = None;
        let job = spawn(
            move |job| {
                let data = sheet::build(layout, gap, &photos, job)?;
                let previews = output::previews(&data, 70.0)?;
                Ok((data, previews))
            },
            waker(self.wake.clone()),
        );
        self.building = Some((job, then));
    }

    fn show_options(&mut self, ui: &mut Ui) {
        let before = (self.layout, self.gap);
        ui.horizontal_wrapped(|ui| {
            for layout in Layout::ALL {
                ui.selectable_value(&mut self.layout, layout, layout.name());
            }
        });
        ui.add(
            egui::Slider::new(&mut self.gap, 0.0..=self.layout.max_gap())
                .step_by(0.5)
                .text("Gap mm"),
        );
        if self.layout != before.0 {
            self.own_copies = false;
            self.gap = self.gap.min(self.layout.max_gap());
            for photo in &mut self.photos {
                photo.copies = self.layout.default_copies();
            }
        }
        if (self.layout, self.gap) != before {
            self.share_page();
            self.changed();
        }
    }

    /// The selected photo inside its frame: drag to move, slider to zoom.
    fn show_editor(&mut self, ui: &mut Ui) {
        let Some(ctx) = self.wake.clone() else { return };
        let Some(photo) = self.photos.get_mut(self.selected) else {
            return;
        };
        let before = photo.crop;
        let mut turned = false;
        ui.vertical(|ui| {
            let size = vec2(EDITOR_HEIGHT * 35.0 / 45.0, EDITOR_HEIGHT);
            let (rect, response) = ui.allocate_exact_size(size, Sense::drag());
            let pixels = photo.full.dimensions();
            let image_size = vec2(pixels.0 as f32, pixels.1 as f32);
            let [_, _, width, _] = frame(pixels, 35.0 / 45.0, photo.crop);
            if response.dragged() {
                // The drag is on screen, so turn it back to the photo's own directions.
                let scale = size.x / (width * image_size.x);
                let moved = Rot2::from_angle(-photo.crop.angle.to_radians())
                    * (response.drag_delta() / scale);
                photo.crop.x -= moved.x / image_size.x;
                photo.crop.y -= moved.y / image_size.y;
            }
            if response.hovered() {
                photo.crop.zoom *= ui.input(|i| i.zoom_delta());
            }
            photo.crop.zoom = photo.crop.zoom.clamp(1.0, 4.0);
            let [left, top, width, height] = frame(pixels, 35.0 / 45.0, photo.crop);
            // Keep the centre inside, so dragging back responds at once.
            photo.crop.x = left + width / 2.0;
            photo.crop.y = top + height / 2.0;
            paint_turned(
                ui,
                photo.texture.id(),
                rect,
                image_size,
                [left, top, width, height],
                photo.crop.angle,
            );
            // Head guide: keep the face inside the oval.
            let centre = pos2(rect.center().x, rect.top() + size.y * 0.47);
            let radius = vec2(size.x * 0.28, size.y * 0.36);
            for (color, width) in [(Color32::BLACK, 3.0), (Color32::WHITE, 1.0)] {
                ui.painter().add(egui::epaint::EllipseShape::stroke(
                    centre,
                    radius,
                    Stroke::new(width, color),
                ));
            }
            ui.add(egui::Slider::new(&mut photo.crop.zoom, 1.0..=4.0).text("Zoom"));
            ui.add(
                egui::Slider::new(&mut photo.crop.angle, -180.0..=180.0)
                    .step_by(0.5)
                    .suffix("°")
                    .text("Rotate"),
            );
            ui.horizontal(|ui| {
                if secondary_button(ui, "Turn 90°").clicked() {
                    let rotated = image::imageops::rotate90(photo.full.as_ref());
                    photo.texture = screen_copy(&ctx, &rotated);
                    photo.full = Arc::new(rotated);
                    photo.crop = Crop::default();
                    turned = true;
                }
                if secondary_button(ui, "Centre again").clicked() {
                    photo.crop = Crop::default();
                }
            });
        });
        if turned || photo.crop != before {
            self.changed();
        }
    }

    fn show_list(&mut self, ui: &mut Ui) {
        let label = if self.layout == Layout::Combo {
            "sheets"
        } else {
            "copies"
        };
        let (mut remove, mut edited, mut own) = (None, false, false);
        ui.vertical(|ui| {
            for (index, photo) in self.photos.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    // A long name is cut short so the buttons stay in view.
                    let name = name_of(&photo.path);
                    let width = (ui.available_width() - LIST_BUTTONS).clamp(40.0, 180.0);
                    let button =
                        egui::Button::selectable(self.selected == index, name.as_str()).truncate();
                    let size = vec2(width, ui.spacing().interact_size.y);
                    if ui.add_sized(size, button).on_hover_text(&name).clicked() {
                        self.selected = index;
                    }
                    let drag = egui::DragValue::new(&mut photo.copies)
                        .range(1..=60)
                        .suffix(format!(" {label}"));
                    if ui.add(drag).changed() {
                        edited = true;
                        own = true;
                    }
                    if secondary_button(ui, "Remove").clicked() {
                        remove = Some(index);
                    }
                });
            }
        });
        if let Some(index) = remove {
            self.photos.remove(index);
            self.selected = self.selected.min(self.photos.len().saturating_sub(1));
            edited = true;
        }
        self.own_copies |= own;
        if remove.is_some() {
            self.share_page();
        }
        if self.layout == Layout::A4
            && self.own_copies
            && secondary_button(ui, "Share equally").clicked()
        {
            self.own_copies = false;
            self.share_page();
            edited = true;
        }
        if edited {
            self.changed();
        }
    }

    fn show_actions(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        ui.horizontal(|ui| {
            if primary_button(ui, "Print").clicked() {
                chosen = Some(Then::Print);
            }
            if secondary_button(ui, "Save PDF").clicked() {
                chosen = Some(Then::Save);
            }
            if secondary_button(ui, "Clear list").clicked() {
                self.clear();
            }
        });
        if let Some(then) = chosen
            && !self.photos.is_empty()
        {
            if self.built.is_some() {
                self.finish(then);
            } else {
                self.build(then);
            }
        }
    }

    fn show_recent(&mut self, ui: &mut Ui, busy: bool) {
        let sheets = store::list(&prints_folder());
        if sheets.is_empty() {
            return;
        }
        ui.strong("Recent photo prints");
        for sheet in sheets {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    if secondary_button(ui, "Print again").clicked() {
                        match std::fs::read(&sheet) {
                            Ok(data) => {
                                self.print(Arc::new(data), None);
                            }
                            Err(e) => self.message = Some((Status::Error, e.to_string())),
                        }
                    }
                    if secondary_button(ui, "Delete").clicked()
                        && let Err(e) = std::fs::remove_file(&sheet)
                    {
                        self.message = Some((Status::Error, e.to_string()));
                    }
                });
                ui.label(name_of(&sheet).trim_end_matches(".pdf"));
            });
        }
    }

    pub fn show(&mut self, ui: &mut Ui, keep_days: u16) {
        self.wake = Some(ui.ctx().clone());
        self.poll();
        self.show_print_window(ui.ctx(), keep_days);
        // Making the preview does not lock the screen.
        let busy = self.loading.is_some()
            || self.printing.is_some()
            || matches!(self.building, Some((_, Then::Print | Then::Save)));

        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            self.show_controls(left, busy);
            if self.building.is_some() {
                right.spinner();
            }
            cw_ui::preview::pages(right, &self.previews);
        });
        // Not while a photo is being dragged.
        if self.stale && !busy && !ui.input(|i| i.pointer.any_down()) {
            self.stale = false;
            self.build(Then::Preview);
        }
    }

    fn show_controls(&mut self, ui: &mut Ui, busy: bool) {
        ui.strong("Passport photos");
        ui.add_enabled_ui(!busy, |ui| self.show_options(ui));
        if !busy {
            let dropped: Vec<PathBuf> = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            });
            self.add(dropped);
            if drop_zone(ui, "Drop photos here, or click to choose").clicked() {
                self.add(pick_photos());
            }
        }
        if !self.photos.is_empty() {
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal_top(|ui| {
                    self.show_editor(ui);
                    self.show_list(ui);
                });
            });
        }
        if busy {
            if progress_row(ui, self.progress.0, self.progress.1) {
                if let Some(job) = &self.loading {
                    job.cancel();
                }
                if let Some((job, _)) = &self.building {
                    job.cancel();
                }
                if let Some(job) = &self.printing {
                    job.cancel();
                }
            }
        } else if !self.photos.is_empty() {
            self.show_actions(ui);
        }
        if let Some((status, text)) = &self.message {
            status_label(ui, *status, text);
        }
        self.show_recent(ui, busy);
    }
}
