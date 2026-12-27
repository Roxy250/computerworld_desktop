//! FROZEN CONTRACT: the screens reachable from the sidebar.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    IdCards,
    Photos,
    Pdf,
    Media,
    Qr,
    Documents,
    Billing,
    PriceList,
    Customers,
    Applications,
    Summary,
    Settings,
}

impl Page {
    /// Sidebar order.
    pub const ALL: [Page; 12] = [
        Page::IdCards,
        Page::Photos,
        Page::Pdf,
        Page::Media,
        Page::Qr,
        Page::Documents,
        Page::Billing,
        Page::PriceList,
        Page::Customers,
        Page::Applications,
        Page::Summary,
        Page::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::IdCards => "ID cards",
            Page::Photos => "Photos",
            Page::Pdf => "PDF tools",
            Page::Media => "Media",
            Page::Qr => "QR codes",
            Page::Documents => "Documents",
            Page::Billing => "Billing",
            Page::PriceList => "Price list",
            Page::Customers => "Customers",
            Page::Applications => "Applications",
            Page::Summary => "Day summary",
            Page::Settings => "Settings",
        }
    }
}
