# Architecture

| Crate | Holds | May depend on |
|---|---|---|
| `crates/core` (`cw-core`) | errors, settings, logging, jobs, page list, safe file writing | no UI crates |
| `crates/ui` (`cw-ui`) | tokens, theme, shared widgets, file dialogs | core, egui |
| `crates/app` (`computerworld`) | window, sidebar, screens | core, ui, eframe |

| `crates/print` (`cw-print`) | open (password) PDFs, vector sheets, page rendering, picture sheets, picture load/whiten | core, krilla, hayro, image |
| `crates/printui` (`cw-printui`) | print window with preview, shared by the tools | core, print, ui, winprint, egui |
| `crates/tools/<name>` (`cw-<name>`) | one tool group: logic plus screen | core, ui, print |

`crates/winprint` (`cw-winprint`) is the Windows print dialog and printing at actual size, and the only
crate allowed to use `unsafe`. Tools never depend on each other. `cw-print` takes top-left point coordinates, like PyMuPDF.

## Decisions
- Theme: only the selection is inverted. egui takes "strong" text colour from the pressed state.
- egui/eframe 0.38.1 with the `glow` renderer; no async runtime.
- Long work runs through `cw_core::jobs::spawn`; the UI thread never blocks.
- Money is stored as integer paise.
- Settings: TOML in `%APPDATA%\ComputerWorld`.
- PDF: krilla (write) with its hayro reader; pure Rust, no DLL. lopdf was tried and dropped: it cannot
  open files that store the encryption entry directly in the trailer (PyMuPDF writes these).
- Page rendering: hayro (replaces the Python tools' Poppler). Pictures: image.
- Cards are drawn directly at 600 DPI and placed losslessly; do not add resize or JPEG steps.
- When porting a Python tool, check whether there is a better approach and tell the owner.
- Tools never overwrite a customer's original; several results go into a folder under new names.
- JPEGs are written with `jpeg-encoder` (4:2:0, smaller files than `image` makes).
- Text in generated documents uses fonts already on the PC (none shipped), one per script run.
- Media work is done by `ffmpeg` and `yt-dlp` as child processes, only while a job runs.
- Billing records: SQLite (`rusqlite`, bundled), only inside `cw-billing`'s `store.rs`.
- `cw-print` also holds what every tool shares after building a sheet: previews, printing (centred,
  turned to suit the paper) and kept sheets.
- Frozen contracts: files marked `FROZEN CONTRACT`, all public signatures in stubs, every `Cargo.toml`.
