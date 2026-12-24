# Architecture

| Crate | Holds | May depend on |
|---|---|---|
| `crates/core` (`cw-core`) | errors, settings, logging, jobs, page list | no UI crates |
| `crates/ui` (`cw-ui`) | tokens, theme, shared widgets | core, egui |
| `crates/app` (`computerworld`) | window, sidebar, screens | core, ui, eframe |

Planned: `crates/print` (page sizes, A4 layout, PDF output) and `crates/tools/<name>` (logic plus screen).
Tools never depend on each other.

## Decisions
- Theme: only the selection is inverted. egui takes "strong" text colour from the pressed state.
- egui/eframe 0.38.1 with the `glow` renderer; no async runtime.
- Long work runs through `cw_core::jobs::spawn`; the UI thread never blocks.
- Money is stored as integer paise.
- Settings: TOML in `%APPDATA%\ComputerWorld`.
- Later: pdfium-render (read), krilla (write), image/imageproc, rusqlite.
- Frozen contracts: files marked `FROZEN CONTRACT`, all public signatures in stubs, every `Cargo.toml`.
