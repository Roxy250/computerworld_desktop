//! Stand-in so the workspace builds and tests away from Windows.

const MESSAGE: &str = "Printing needs Windows";

pub enum Printer {}
pub enum Document {}

/// The installed printers and the position of the default one.
pub fn printers() -> Result<(Vec<String>, usize), String> {
    Err(MESSAGE.to_owned())
}

/// One printer and its settings.
#[derive(Clone)]
pub struct Setup {}

impl Setup {
    pub fn open(_name: &str) -> Result<Self, String> {
        Err(MESSAGE.to_owned())
    }

    pub fn properties(&mut self) -> Result<(), String> {
        Err(MESSAGE.to_owned())
    }

    pub fn printer(&self, _grey: bool) -> Result<Printer, String> {
        Err(MESSAGE.to_owned())
    }
}

impl Printer {
    pub fn start(self, _title: &str) -> Result<Document, String> {
        match self {}
    }
}

impl Document {
    pub fn page(
        &mut self,
        _rgb: &[u8],
        _pixels: (u32, u32),
        _points: (f32, f32),
    ) -> Result<(), String> {
        match *self {}
    }

    pub fn finish(self) -> Result<(), String> {
        match self {}
    }
}
