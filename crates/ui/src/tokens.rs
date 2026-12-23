//! FROZEN CONTRACT: approved colours and sizes. No other colours anywhere.

use egui::Color32;

pub const TEXT_BODY: f32 = 14.0;
pub const TEXT_SMALL: f32 = 12.0;
pub const TEXT_HEADING: f32 = 17.0;
pub const ROW_HEIGHT: f32 = 28.0;
pub const BUTTON_HEIGHT: f32 = 30.0;
pub const SPACE: f32 = 8.0;
pub const RADIUS: u8 = 6;
pub const SIDEBAR_WIDTH: f32 = 150.0;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 48.0;
pub const BILL_PANEL_WIDTH: f32 = 250.0;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Black, white and grey. `ok`, `warn` and `error` are for status only.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub side: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub line: Color32,
    /// Ready or paid.
    pub ok: Color32,
    /// Credit or needs attention.
    pub warn: Color32,
    /// Errors and deletion.
    pub error: Color32,
}

pub const LIGHT: Palette = Palette {
    background: rgb(0xff, 0xff, 0xff),
    side: rgb(0xf6, 0xf6, 0xf6),
    text: rgb(0x11, 0x11, 0x11),
    muted: rgb(0x66, 0x66, 0x66),
    line: rgb(0xe4, 0xe4, 0xe4),
    ok: rgb(0x1a, 0x7f, 0x4b),
    warn: rgb(0x8f, 0x5f, 0x00),
    error: rgb(0xb3, 0x26, 0x1e),
};

pub const DARK: Palette = Palette {
    background: rgb(0x11, 0x11, 0x11),
    side: rgb(0x19, 0x19, 0x19),
    text: rgb(0xf2, 0xf2, 0xf2),
    muted: rgb(0xa3, 0xa3, 0xa3),
    line: rgb(0x2e, 0x2e, 0x2e),
    ok: rgb(0x5f, 0xd3, 0x9a),
    warn: rgb(0xf0, 0xb8, 0x4d),
    error: rgb(0xf2, 0x8b, 0x82),
};

pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}
