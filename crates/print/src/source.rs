use std::sync::Arc;

use cw_core::{AppError, Result};
use hayro_syntax::{LoadPdfError, Pdf};
use krilla::pdf::PdfDocument;

use crate::Area;

/// The first page of an opened, decrypted PDF.
#[derive(Clone)]
pub struct Source {
    pub(crate) pdf: PdfDocument,
    /// Visible page size in points, after any rotation.
    pub(crate) size: (f32, f32),
}

pub(crate) fn invalid(message: &str) -> AppError {
    AppError::InvalidInput(message.to_owned())
}

impl Source {
    /// `password` is only used when the file needs one.
    pub fn open(bytes: Vec<u8>, password: &str) -> Result<Self> {
        let data = Arc::new(bytes);
        let pdf = match Pdf::new_with_password(data.clone(), "") {
            Err(LoadPdfError::Decryption(_)) => Pdf::new_with_password(data, password),
            other => other,
        }
        .map_err(|e| match e {
            LoadPdfError::Decryption(_) => invalid("Wrong password"),
            LoadPdfError::Invalid => invalid("This PDF could not be read; it may be damaged"),
        })?;

        let size = pdf
            .pages()
            .first()
            .map(|page| page.render_dimensions())
            .ok_or_else(|| invalid("This PDF has no pages"))?;

        Ok(Self {
            pdf: PdfDocument::new(Arc::new(pdf)),
            size,
        })
    }

    /// Whether `area` lies fully on the page.
    pub fn contains(&self, area: Area) -> bool {
        area.left >= 0.0
            && area.top >= 0.0
            && area.left + area.width <= self.size.0 + 0.01
            && area.top + area.height <= self.size.1 + 0.01
    }
}
