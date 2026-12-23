# S1-A: app shell and navigation (ChatGPT)

**Objective:** replace the placeholder app with the real shell.

**Context:** black and white, compact, 1366x768. See the guide, `tokens.rs` and `page.rs`.

**May edit:** `crates/app/src/` only (suggested: `main.rs`, `shell.rs`, `sidebar.rs`, `bill_panel.rs`, `pages.rs`).
**Must not edit:** anything else.

**Required behaviour**
- Left sidebar from `Page::ALL`, `SIDEBAR_WIDTH`; collapse button switching to `SIDEBAR_COLLAPSED_WIDTH` with two-letter labels. Current page is clearly highlighted.
- Right "Current bill" panel, `BILL_PANEL_WIDTH`, placeholder text only, with a way to hide and show it.
- Tool pages (ID cards, Photos, PDF tools, QR codes, Documents) list their tools from the table below as rows marked "Coming soon". Other pages show "Coming later".
- Settings page: theme (System, Light, Dark), zoom 90 to 150 percent, and `cw_ui::gallery(ui, &mut state)` below, scrollable.
- On a theme change call `cw_ui::theme::apply`. Apply zoom with `set_zoom_factor`; keep the setting in step when the user presses Ctrl with + or -, within the same limits.
- Save with `Settings::save` only when a value changes. Load at startup. A failed load or save is logged and never stops the app.

| Page | Tools |
|---|---|
| ID cards | Aadhaar, Ayushman, E-Shram, EPIC, Senior Citizen |
| Photos | Passport photo, Batch passport, Photo slicer, 2x3 sheet, 30-photo sheet, Polaroid, Stickers |
| PDF tools | PDF compressor, Image compressor, Image converter, Image to PDF, Flatten PDF, PDF to JPG |
| QR codes | Link, WhatsApp, Contact card, Map, Artistic |
| Documents | Family tree, Resume |

**Acceptance:** CI passes; every page opens; collapse, hide, theme and zoom work; nothing is cut off at 1366x768.

**Test:** unit-test any pure logic (for example zoom limits). Run the app and try each item above. Settings persist only after S1-C is merged.
