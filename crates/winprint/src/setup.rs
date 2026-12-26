//! The installed printers and each one's settings (paper, tray, quality).

use std::ptr;

use windows_sys::Win32::Graphics::Gdi::{
    CreateDCW, DEVMODEW, DM_COLOR, DM_IN_BUFFER, DM_IN_PROMPT, DM_OUT_BUFFER, DMCOLOR_COLOR,
    DMCOLOR_MONOCHROME,
};
use windows_sys::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW,
    PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE, PRINTER_INFO_4W,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

use crate::windows::Printer;

/// `IDOK`: the settings window was accepted.
const ACCEPTED: i32 = 1;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// # Safety
/// `text` must be null or point to a string ending in zero.
unsafe fn read(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut length = 0;
    // SAFETY: the caller promises a terminating zero.
    unsafe {
        while *text.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    }
}

fn default_printer() -> String {
    let mut name = [0u16; 512];
    let mut length = name.len() as u32;
    // SAFETY: `name` holds `length` characters.
    if unsafe { GetDefaultPrinterW(name.as_mut_ptr(), &mut length) } == 0 {
        return String::new();
    }
    // SAFETY: the call above wrote a terminated string.
    unsafe { read(name.as_ptr()) }
}

/// The installed printers and the position of the default one.
pub fn printers() -> Result<(Vec<String>, usize), String> {
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut needed, mut count) = (0u32, 0u32);
    // SAFETY: with no buffer the call only reports the size needed.
    unsafe {
        EnumPrintersW(
            flags,
            ptr::null(),
            4,
            ptr::null_mut(),
            0,
            &mut needed,
            &mut count,
        );
    }
    // Aligned for the structures Windows puts in it.
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8).max(1)];
    // SAFETY: `buffer` holds at least `needed` bytes.
    let listed = unsafe {
        EnumPrintersW(
            flags,
            ptr::null(),
            4,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
            &mut count,
        )
    };
    if listed == 0 || count == 0 {
        return Err("No printer is installed".to_owned());
    }
    // SAFETY: the call filled `count` structures at the start of `buffer`.
    let found = unsafe {
        std::slice::from_raw_parts(buffer.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize)
    };
    // SAFETY: each name points into `buffer`, which is still alive.
    let names: Vec<String> = found
        .iter()
        .map(|p| unsafe { read(p.pPrinterName) })
        .collect();
    let chosen = default_printer();
    let default = names.iter().position(|n| *n == chosen).unwrap_or(0);
    Ok((names, default))
}

/// One printer and its settings.
#[derive(Clone)]
pub struct Setup {
    name: Vec<u16>,
    /// The driver's DEVMODE, kept aligned.
    mode: Vec<u64>,
}

/// An open printer, closed when dropped.
struct Open(PRINTER_HANDLE);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenPrinterW and is closed only here.
        unsafe { ClosePrinter(self.0) };
    }
}

fn open(name: &[u16]) -> Result<Open, String> {
    let mut handle = PRINTER_HANDLE {
        Value: ptr::null_mut(),
    };
    // SAFETY: `name` is terminated and `handle` receives the result.
    if unsafe { OpenPrinterW(name.as_ptr(), &mut handle, ptr::null()) } == 0 {
        return Err("The printer could not be opened".to_owned());
    }
    Ok(Open(handle))
}

impl Setup {
    /// The printer with its own current settings.
    pub fn open(name: &str) -> Result<Self, String> {
        let name = wide(name);
        let printer = open(&name)?;
        let failed = || "The printer's settings could not be read".to_owned();
        // SAFETY: with mode 0 the call only reports the size needed.
        let size = unsafe {
            DocumentPropertiesW(
                ptr::null_mut(),
                printer.0,
                name.as_ptr(),
                ptr::null_mut(),
                ptr::null(),
                0,
            )
        };
        let size = usize::try_from(size).map_err(|_| failed())?;
        if size < size_of::<DEVMODEW>() {
            return Err(failed());
        }
        let mut mode = vec![0u64; size.div_ceil(8)];
        // SAFETY: `mode` holds the size the driver asked for.
        let result = unsafe {
            DocumentPropertiesW(
                ptr::null_mut(),
                printer.0,
                name.as_ptr(),
                mode.as_mut_ptr().cast(),
                ptr::null(),
                DM_OUT_BUFFER,
            )
        };
        if result < 0 {
            return Err(failed());
        }
        Ok(Self { name, mode })
    }

    /// Shows the driver's own settings window. Call from the window's thread.
    pub fn properties(&mut self) -> Result<(), String> {
        let printer = open(&self.name)?;
        let mut changed = self.mode.clone();
        // SAFETY: both buffers have the size this driver asked for, and the
        // owner is this thread's active window or null.
        let result = unsafe {
            DocumentPropertiesW(
                GetActiveWindow(),
                printer.0,
                self.name.as_ptr(),
                changed.as_mut_ptr().cast(),
                self.mode.as_ptr().cast(),
                DM_IN_BUFFER | DM_OUT_BUFFER | DM_IN_PROMPT,
            )
        };
        if result == ACCEPTED {
            self.mode = changed;
        }
        if result < 0 {
            return Err("The printer's settings window did not open".to_owned());
        }
        Ok(())
    }

    /// A printer ready to draw on, in colour or black only.
    pub fn printer(&self, grey: bool) -> Result<Printer, String> {
        let mut mode = self.mode.clone();
        let settings = mode.as_mut_ptr().cast::<DEVMODEW>();
        // SAFETY: `mode` is at least a DEVMODEW long and aligned for it.
        unsafe {
            (*settings).dmFields |= DM_COLOR;
            (*settings).dmColor = if grey {
                DMCOLOR_MONOCHROME
            } else {
                DMCOLOR_COLOR
            };
        }
        // SAFETY: the name is terminated and `mode` lives for the call.
        let dc = unsafe { CreateDCW(ptr::null(), self.name.as_ptr(), ptr::null(), settings) };
        if dc.is_null() {
            return Err("The printer could not be opened".to_owned());
        }
        Ok(Printer { dc })
    }
}
