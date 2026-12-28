//! Fonts already on the PC: Kedage (or Windows' own Nirmala UI) for Kannada,
//! Segoe UI for English and Georgia for the title. None are shipped.

use std::path::PathBuf;

use cw_core::{AppError, Result};
use cw_print::{Font, Sheet};

fn folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        out.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
    }
    if let Some(windows) = std::env::var_os("WINDIR") {
        out.push(PathBuf::from(windows).join("Fonts"));
    }
    // Linux, for tests only.
    for folder in ["truetype/dejavu", "truetype/lohit-kannada"] {
        out.push(PathBuf::from("/usr/share/fonts").join(folder));
    }
    out
}

/// The first of `names` found, ignoring capital letters.
fn read(names: &[&str]) -> Option<Vec<u8>> {
    let files: Vec<PathBuf> = folders()
        .iter()
        .filter_map(|f| std::fs::read_dir(f).ok())
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    names.iter().find_map(|name| {
        let path = files
            .iter()
            .find(|p| p.file_name().is_some_and(|f| f.eq_ignore_ascii_case(name)))?;
        std::fs::read(path).ok()
    })
}

const KANNADA: [&str; 7] = [
    "Kedage-n.ttf",
    "Kedage.ttf",
    "Kedage-Regular.ttf",
    "Nirmala.ttf",
    "Nirmala.ttc",
    "tunga.ttf",
    "Lohit-Kannada.ttf",
];
const KANNADA_BOLD: [&str; 5] = [
    "Kedage-b.ttf",
    "Kedage-Bold.ttf",
    "Kedagebd.ttf",
    "NirmalaB.ttf",
    "tungab.ttf",
];

/// Lets the input boxes show Kannada.
pub fn install_screen_font(ctx: &egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    let Some(data) = read(&KANNADA) else { return };
    ctx.add_font(FontInsert::new(
        "kannada",
        egui::FontData::from_owned(data),
        vec![InsertFontFamily {
            family: egui::FontFamily::Proportional,
            priority: FontPriority::Lowest,
        }],
    ));
}

#[derive(Clone)]
pub struct Fonts {
    plain: Font,
    bold: Font,
    title: Font,
    kannada: Option<(Font, Font)>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Plain,
    Bold,
    Title,
}

fn is_kannada(c: char) -> bool {
    ('\u{0C80}'..='\u{0CFF}').contains(&c)
}

/// Pieces of `text` that need one font each; spaces and joiners stay put.
fn runs(text: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut current = None;
    for (i, c) in text.char_indices() {
        if c == ' ' || c == '\u{200C}' || c == '\u{200D}' {
            continue;
        }
        let kind = is_kannada(c);
        if let Some(previous) = current
            && previous != kind
        {
            out.push((previous, &text[start..i]));
            start = i;
        }
        current = Some(kind);
    }
    if !text[start..].is_empty() {
        out.push((current.unwrap_or(false), &text[start..]));
    }
    out
}

impl Fonts {
    pub fn load() -> Result<Self> {
        let font = |names: &[&str]| read(names).and_then(Font::new);
        let missing = || AppError::InvalidInput("No usable font was found on this PC".to_owned());
        let plain = font(&["segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"]).ok_or_else(missing)?;
        let bold = font(&["segoeuib.ttf", "arialbd.ttf", "DejaVuSans-Bold.ttf"])
            .unwrap_or_else(|| plain.clone());
        let title = font(&["georgiab.ttf", "timesbd.ttf", "DejaVuSerif-Bold.ttf"])
            .unwrap_or_else(|| bold.clone());
        let kannada = font(&KANNADA).map(|k| {
            let kb = font(&KANNADA_BOLD).unwrap_or_else(|| k.clone());
            (k, kb)
        });
        Ok(Self {
            plain,
            bold,
            title,
            kannada,
        })
    }

    pub fn has_kannada(&self) -> bool {
        self.kannada.is_some()
    }

    fn pick(&self, kannada: bool, style: Style) -> &Font {
        match (&self.kannada, kannada, style) {
            (Some(k), true, Style::Plain) => &k.0,
            (Some(k), true, _) => &k.1,
            (_, _, Style::Plain) => &self.plain,
            (_, _, Style::Bold) => &self.bold,
            (_, _, Style::Title) => &self.title,
        }
    }

    pub fn width(&self, text: &str, style: Style, size: f32) -> f32 {
        runs(text)
            .iter()
            .map(|(k, t)| self.pick(*k, style).width(t, size))
            .sum()
    }

    /// Writes `text` centred on `middle`, baseline at `y`.
    pub fn centred(
        &self,
        sheet: &mut Sheet,
        text: &str,
        (middle, y): (f32, f32),
        style: Style,
        size: f32,
        rgb: [u8; 3],
    ) {
        let mut x = middle - self.width(text, style, size) / 2.0;
        for (kannada, part) in runs(text) {
            let font = self.pick(kannada, style);
            sheet.text_rgb(font, part, (x, y), size, rgb);
            x += font.width(part, size);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn splits_by_script() {
        assert_eq!(
            super::runs("ಜನನ: 1980 ರವಿ"),
            vec![(true, "ಜನನ"), (false, ": 1980 "), (true, "ರವಿ")]
        );
    }
}
