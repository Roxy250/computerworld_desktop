# Guide for AI contributors

Used only when the lead hands a large task to another AI.

1. Do only your task file. Do not redesign the architecture.
2. Edit only the files it lists. Never edit `Cargo.toml`, `Cargo.lock`, frozen contracts or other crates.
3. Return each changed file **complete**, with its path, not fragments.
4. If something is impossible within these rules, say so instead of working around it.
5. Branch `task/<id>` (for example `task/S1-A`), commit message `S1-A: what changed`.

## egui 0.38.1: older examples are wrong
- The app implements `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame)`, not `update`.
- Panels: `egui::Panel::left("id").exact_size(w).resizable(false).show(ui, |ui| ..)`; also `right`, `top`, `bottom`.
  Do not use `SidePanel` or `TopBottomPanel`. Add `egui::CentralPanel::default().show(ui, ..)` last.
- Per-theme styling: `ctx.style_mut_of(egui::Theme::Light, |style| ..)`.
- Context comes from `ui.ctx()`. Zoom: `ctx.zoom_factor()`, `ctx.set_zoom_factor(f)`.
- Rounding is `corner_radius`.

## Checks before handing over
    cargo fmt --all
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
Without Rust installed, push the branch and read the result on the Actions tab.
