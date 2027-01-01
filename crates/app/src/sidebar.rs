//! The side menu: grouped pages with icons.

use cw_core::Page;
use cw_ui::icons::{self, Icon};
use cw_ui::tokens::{self, Palette};
use eframe::egui;

const PRINT: [Page; 6] = [
    Page::IdCards,
    Page::Photos,
    Page::Pdf,
    Page::Media,
    Page::Qr,
    Page::Documents,
];
const BILLING: [Page; 5] = [
    Page::Billing,
    Page::PriceList,
    Page::Customers,
    Page::Applications,
    Page::Summary,
];

fn icon_of(page: Page) -> Icon {
    match page {
        Page::IdCards => Icon::IdCard,
        Page::Photos => Icon::Photo,
        Page::Pdf => Icon::Pdf,
        Page::Media => Icon::Media,
        Page::Qr => Icon::Qr,
        Page::Documents => Icon::Document,
        Page::Billing => Icon::Bill,
        Page::PriceList => Icon::PriceTag,
        Page::Customers => Icon::Customers,
        Page::Applications => Icon::Application,
        Page::Summary => Icon::Summary,
        Page::Settings => Icon::Settings,
    }
}

fn item(
    ui: &mut egui::Ui,
    selected: bool,
    icon: Icon,
    label: &str,
    colour: egui::Color32,
    palette: &Palette,
    collapsed: bool,
) -> bool {
    let size = egui::vec2(ui.available_width(), tokens::BUTTON_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if selected {
        palette.tint
    } else if response.hovered() {
        palette.side
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, f32::from(tokens::RADIUS), fill);
    let x = if collapsed {
        rect.center().x
    } else {
        rect.left() + tokens::SPACE + tokens::ICON_SIZE / 2.0
    };
    icons::paint(ui, egui::pos2(x, rect.center().y), icon, colour);
    if !collapsed {
        let text_colour = if selected {
            palette.accent
        } else {
            palette.text
        };
        ui.painter().text(
            egui::pos2(x + tokens::ICON_SIZE, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::TextStyle::Body.resolve(ui.style()),
            text_colour,
        );
    }
    response.on_hover_text(label).clicked()
}

/// Returns true when the menu is to be widened or narrowed.
pub fn show(
    ui: &mut egui::Ui,
    page: &mut Page,
    collapsed: bool,
    top: impl FnOnce(&mut egui::Ui, bool),
) -> bool {
    let palette = tokens::palette(ui.visuals().dark_mode);
    let width = if collapsed {
        tokens::SIDEBAR_COLLAPSED_WIDTH
    } else {
        tokens::SIDEBAR_WIDTH
    };
    let frame = egui::Frame::new()
        .fill(palette.card)
        .inner_margin(egui::Margin::same(tokens::SPACE as i8));
    let mut toggle = false;
    egui::Panel::left("sidebar")
        .exact_size(width)
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            // The foot keeps its place; what is above it scrolls on a short window.
            egui::Panel::bottom("sidebar_foot")
                .frame(egui::Frame::NONE)
                .show_separator_line(false)
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        let (arrow, hint) = if collapsed {
                            (">>", "Widen menu")
                        } else {
                            ("<<", "Narrow menu")
                        };
                        toggle = ui.small_button(arrow).on_hover_text(hint).clicked();
                        let selected = *page == Page::Settings;
                        let icon = icon_of(Page::Settings);
                        let name = Page::Settings.title();
                        if item(ui, selected, icon, name, palette.muted, palette, collapsed) {
                            *page = Page::Settings;
                        }
                    });
                });
            egui::ScrollArea::vertical().show(ui, |ui| {
                top(ui, collapsed);
                let groups = [
                    ("Documents and print", &PRINT[..], palette.section_print),
                    ("Billing", &BILLING[..], palette.accent),
                ];
                for (title, pages, colour) in groups {
                    if collapsed {
                        ui.separator();
                    } else {
                        ui.add_space(tokens::SPACE);
                        let title = egui::RichText::new(title).small().color(palette.muted);
                        ui.label(title);
                    }
                    for &entry in pages {
                        let icon = icon_of(entry);
                        let selected = *page == entry;
                        if item(
                            ui,
                            selected,
                            icon,
                            entry.title(),
                            colour,
                            palette,
                            collapsed,
                        ) {
                            *page = entry;
                        }
                    }
                }
            });
        });
    toggle
}
