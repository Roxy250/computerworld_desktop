use std::ptr;

use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HALFTONE, HDC,
    LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH,
    SRCCOPY, SetBrushOrgEx, SetStretchBltMode, StretchDIBits,
};
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC,
    PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW, PrintDlgW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

/// The printer picked in the dialog.
pub struct Printer {
    dc: HDC,
}

// SAFETY: a printer device context may be used from another thread as long as
// only one thread uses it, which ownership of `Printer` guarantees.
unsafe impl Send for Printer {}

impl Drop for Printer {
    fn drop(&mut self) {
        // SAFETY: `dc` came from PrintDlgW and is deleted only here.
        unsafe { DeleteDC(self.dc) };
    }
}

/// Shows the system print dialog. `None` when the user cancels. Call from the
/// window's own thread.
pub fn choose_printer() -> Result<Option<Printer>, String> {
    // SAFETY: PRINTDLGW is a plain C struct for which all zeroes is valid.
    let mut dialog: PRINTDLGW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = size_of::<PRINTDLGW>() as u32;
    // SAFETY: returns this thread's active window, or null.
    dialog.hwndOwner = unsafe { GetActiveWindow() };
    // The driver handles the number of copies.
    dialog.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE;
    // SAFETY: `dialog` is initialised and lives for the whole call.
    let accepted = unsafe { PrintDlgW(&mut dialog) } != 0;
    // SAFETY: the dialog allocates these and the caller frees them; the device
    // context does not depend on them.
    unsafe {
        if !dialog.hDevMode.is_null() {
            GlobalFree(dialog.hDevMode);
        }
        if !dialog.hDevNames.is_null() {
            GlobalFree(dialog.hDevNames);
        }
    }
    if !accepted {
        // SAFETY: reads the error of the dialog call above; 0 means cancelled.
        let code = unsafe { CommDlgExtendedError() };
        return if code == 0 {
            Ok(None)
        } else {
            Err(format!("Could not open the print dialog (error {code})"))
        };
    }
    if dialog.hDC.is_null() {
        return Err("The printer could not be opened".to_owned());
    }
    Ok(Some(Printer { dc: dialog.hDC }))
}

impl Printer {
    fn caps(&self, index: u32) -> i32 {
        // SAFETY: `dc` is a live device context.
        unsafe { GetDeviceCaps(self.dc, index as i32) }
    }

    pub fn start(self, title: &str) -> Result<Document, String> {
        let name: Vec<u16> = title.encode_utf16().chain([0]).collect();
        // SAFETY: all zeroes is a valid DOCINFOW.
        let mut info: DOCINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<DOCINFOW>() as i32;
        info.lpszDocName = name.as_ptr();
        // SAFETY: `info` and `name` live for the whole call.
        if unsafe { StartDocW(self.dc, &info) } <= 0 {
            return Err("The printer did not accept the job".to_owned());
        }
        Ok(Document {
            printer: self,
            finished: false,
        })
    }
}

/// A print job. Dropping it unfinished cancels it.
pub struct Document {
    printer: Printer,
    finished: bool,
}

impl Document {
    /// Prints one page. `rgb` holds `pixels` rows of red, green, blue, and
    /// `points` is the real size of the page. It is centred on the paper
    /// without scaling to fit, and turned if the paper is the other way round.
    pub fn page(
        &mut self,
        rgb: &[u8],
        pixels: (u32, u32),
        points: (f32, f32),
    ) -> Result<(), String> {
        let failed = || "The page could not be printed".to_owned();
        let (width, height) = (pixels.0 as usize, pixels.1 as usize);
        if width == 0 || height == 0 || rgb.len() != width * height * 3 {
            return Err(failed());
        }
        let paper_width = self.printer.caps(PHYSICALWIDTH);
        let paper_height = self.printer.caps(PHYSICALHEIGHT);
        let turn = width != height && (width > height) != (paper_width > paper_height);
        let (width, height, points) = if turn {
            (height, width, (points.1, points.0))
        } else {
            (width, height, points)
        };
        // Windows wants blue first and rows padded to four bytes.
        let stride = (width * 3).div_ceil(4) * 4;
        let mut bgr = vec![0u8; stride * height];
        for (row, to) in bgr.chunks_exact_mut(stride).enumerate() {
            for (column, out) in to.chunks_exact_mut(3).take(width).enumerate() {
                // Turned a quarter: the old right column becomes the top row.
                let at = if turn {
                    (column * height + (height - 1 - row)) * 3
                } else {
                    (row * width + column) * 3
                };
                out.copy_from_slice(&[rgb[at + 2], rgb[at + 1], rgb[at]]);
            }
        }

        // SAFETY: all zeroes is a valid BITMAPINFO.
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width as i32;
        // Negative: the first row is the top one.
        info.bmiHeader.biHeight = -(height as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 24;
        info.bmiHeader.biCompression = BI_RGB;

        let printer = &self.printer;
        let dpi_x = printer.caps(LOGPIXELSX) as f32;
        let dpi_y = printer.caps(LOGPIXELSY) as f32;
        let out_width = (points.0 / 72.0 * dpi_x).round() as i32;
        let out_height = (points.1 / 72.0 * dpi_y).round() as i32;
        // The device's zero is the printable corner, not the paper's.
        let x = (paper_width - out_width) / 2 - printer.caps(PHYSICALOFFSETX);
        let y = (paper_height - out_height) / 2 - printer.caps(PHYSICALOFFSETY);

        // SAFETY: `dc` is live; `bgr` matches the size described by `info` and
        // both outlive the calls.
        unsafe {
            if StartPage(printer.dc) <= 0 {
                return Err(failed());
            }
            SetStretchBltMode(printer.dc, HALFTONE);
            SetBrushOrgEx(printer.dc, 0, 0, ptr::null_mut());
            let lines = StretchDIBits(
                printer.dc,
                x,
                y,
                out_width,
                out_height,
                0,
                0,
                width as i32,
                height as i32,
                bgr.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            if lines <= 0 || EndPage(printer.dc) <= 0 {
                return Err(failed());
            }
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), String> {
        // SAFETY: a document is open on `dc`.
        if unsafe { EndDoc(self.printer.dc) } <= 0 {
            return Err("The printer did not finish the job".to_owned());
        }
        self.finished = true;
        Ok(())
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        if !self.finished {
            // SAFETY: a document is open on `dc`.
            unsafe { AbortDoc(self.printer.dc) };
        }
    }
}
