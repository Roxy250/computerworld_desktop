//! FROZEN CONTRACT: approved colours and sizes. No other colours anywhere.

use egui::Color32;

pub const TEXT_BODY: f32 = 15.0;
pub const TEXT_SMALL: f32 = 13.0;
/// Card titles.
pub const TEXT_TITLE: f32 = 17.0;
pub const TEXT_HEADING: f32 = 20.0;
/// The bill total.
pub const TEXT_TOTAL: f32 = 28.0;
pub const ROW_HEIGHT: f32 = 30.0;
pub const BUTTON_HEIGHT: f32 = 32.0;
pub const BIG_BUTTON_HEIGHT: f32 = 42.0;
pub const SPACE: f32 = 8.0;
pub const RADIUS: u8 = 8;
pub const CARD_RADIUS: u8 = 12;
pub const SIDEBAR_WIDTH: f32 = 190.0;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 52.0;
pub const BILL_PANEL_WIDTH: f32 = 380.0;
pub const ICON_SIZE: f32 = 18.0;
/// The smallest width of a card that opens over the page.
pub const POPUP_WIDTH: f32 = 340.0;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Off-white, white cards and one accent. `ok`, `warn` and `error` are for status only.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    /// Hover and quiet fills.
    pub side: Color32,
    pub card: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    /// Pale accent behind what is selected.
    pub tint: Color32,
    pub on_accent: Color32,
    /// Side menu icons of the documents and print group.
    pub section_print: Color32,
    /// Darkens the page behind an open card.
    pub dim: Color32,
    /// Ready or paid.
    pub ok: Color32,
    /// Credit or needs attention.
    pub warn: Color32,
    /// Errors and deletion.
    pub error: Color32,
}

pub const LIGHT: Palette = Palette {
    background: rgb(0xf5, 0xf5, 0xf2),
    side: rgb(0xee, 0xee, 0xea),
    card: rgb(0xff, 0xff, 0xff),
    text: rgb(0x1f, 0x23, 0x28),
    muted: rgb(0x62, 0x68, 0x70),
    line: rgb(0xe0, 0xe0, 0xda),
    accent: rgb(0x25, 0x63, 0xeb),
    accent_hover: rgb(0x1d, 0x4f, 0xd0),
    tint: rgb(0xe8, 0xef, 0xfd),
    on_accent: rgb(0xff, 0xff, 0xff),
    section_print: rgb(0x7c, 0x3a, 0xed),
    dim: Color32::from_black_alpha(110),
    ok: rgb(0x1a, 0x7f, 0x4b),
    warn: rgb(0x8f, 0x5f, 0x00),
    error: rgb(0xb3, 0x26, 0x1e),
};

pub const DARK: Palette = Palette {
    background: rgb(0x14, 0x15, 0x18),
    side: rgb(0x27, 0x29, 0x2e),
    card: rgb(0x1d, 0x1f, 0x23),
    text: rgb(0xec, 0xec, 0xee),
    muted: rgb(0x9c, 0xa0, 0xa6),
    line: rgb(0x33, 0x36, 0x3c),
    accent: rgb(0x6c, 0x99, 0xf8),
    accent_hover: rgb(0x8b, 0xaf, 0xfa),
    tint: rgb(0x1e, 0x2a, 0x45),
    on_accent: rgb(0x0f, 0x11, 0x15),
    section_print: rgb(0xa7, 0x8b, 0xfa),
    dim: Color32::from_black_alpha(150),
    ok: rgb(0x5f, 0xd3, 0x9a),
    warn: rgb(0xf0, 0xb8, 0x4d),
    error: rgb(0xf2, 0x8b, 0x82),
};

pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}
