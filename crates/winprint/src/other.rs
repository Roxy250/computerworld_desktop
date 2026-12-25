//! Stand-in so the workspace builds and tests away from Windows.

const MESSAGE: &str = "Printing needs Windows";

pub enum Printer {}
pub enum Document {}

pub fn choose_printer() -> Result<Option<Printer>, String> {
    Err(MESSAGE.to_owned())
}

impl Printer {
    pub fn dpi(&self) -> u32 {
        match *self {}
    }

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
