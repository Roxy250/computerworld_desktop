# S1-B: theme and shared widgets (Gemini)

**Objective:** implement the approved look and the shared widgets.

**Context:** simple black and white, compact but readable. Colour is only for status.

**May edit:** `crates/ui/src/theme.rs`, `widgets.rs`, `gallery.rs`.
**Must not edit:** anything else, including `tokens.rs`. Keep every public name and signature.

**Required behaviour**
- `theme::apply`: style Light and Dark from `tokens::palette`: backgrounds, text, lines, hover and selected states (selected is filled with `text` colour, label in `background` colour), text sizes, `BUTTON_HEIGHT`, `SPACE`, `RADIUS`. Then select the requested theme. Calling it repeatedly is safe.
- `primary_button` filled with `text` colour; `secondary_button` outlined.
- `status_label`: `ok`, `warn` or `error` colour plus a symbol that renders in egui's default fonts.
- `file_row`: `ROW_HEIGHT`, name left (shortened if long), status right, thin line below.
- `drop_zone`: full width, dashed border, centred text, clickable, visible hover.
- `progress_row`: bar, "done of total", Cancel. A total of 0 must not divide by zero.
- `gallery`: every widget, all three statuses, a text field, checkbox, combo box, and a progress value you can change.

**Acceptance:** CI passes; all widgets are readable in both themes; no colour or size written outside `tokens.rs` (layout arithmetic is fine).

**Test:** run the app, open Settings, check the gallery in both themes. Unit-test pure helpers such as the progress fraction.
