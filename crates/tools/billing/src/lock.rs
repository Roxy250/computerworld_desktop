//! Owner and staff. Staff can sell and keep customers and applications; price changes,
//! cancelling, day totals and the backup folder need the owner's PIN.
//! This keeps staff out of screens; it does not protect the files on the PC.

use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Key, TextEdit, Ui};

use crate::Billing;

/// The owner is locked out again after this long without a key or mouse.
const IDLE: Duration = Duration::from_secs(300);

/// Making this file in the data folder removes a forgotten PIN at the next start.
pub const RESET_FILE: &str = "reset owner pin.txt";

pub struct Lock {
    /// "salt:hash", or empty when no PIN is set.
    pub stored: String,
    unlocked: bool,
    last_used: Instant,
    entry: String,
    new_pin: String,
}

impl Default for Lock {
    fn default() -> Self {
        Self {
            stored: String::new(),
            unlocked: false,
            last_used: Instant::now(),
            entry: String::new(),
            new_pin: String::new(),
        }
    }
}

/// FNV-1a, repeated. Written out here so it stays the same in every later build.
fn hash(salt: u64, pin: &str) -> u64 {
    let mut value = 0xcbf2_9ce4_8422_2325_u64 ^ salt;
    for _ in 0..10_000 {
        for byte in pin.bytes() {
            value = (value ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    value
}

fn seal(pin: &str) -> String {
    let salt = RandomState::new().hash_one(pin);
    format!("{salt}:{}", hash(salt, pin))
}

fn right(stored: &str, pin: &str) -> bool {
    stored.split_once(':').is_some_and(|(salt, value)| {
        salt.parse()
            .is_ok_and(|salt| value.parse() == Ok(hash(salt, pin)))
    })
}

impl Billing {
    pub(crate) fn is_owner(&self) -> bool {
        self.lock.stored.is_empty() || self.lock.unlocked
    }

    /// Call every frame.
    pub fn tick(&mut self, ctx: &egui::Context) {
        if self.lock.unlocked && self.lock.last_used.elapsed() > IDLE {
            self.lock.unlocked = false;
        }
        if ctx.input(|i| !i.events.is_empty()) {
            self.lock.last_used = Instant::now();
        }
    }

    pub(crate) fn reset_pin_if_asked(&mut self, data_dir: &Path) {
        let file = data_dir.join(RESET_FILE);
        if !file.exists() {
            return;
        }
        let Some(store) = &self.store else { return };
        match store.set("owner_pin", "") {
            Ok(()) => {
                // The request file is the app's own, not a record.
                if let Err(e) = std::fs::remove_file(file) {
                    self.report(&e.into());
                }
            }
            Err(e) => self.report(&e),
        }
    }

    /// True if the owner-only part may be shown; otherwise asks for the PIN.
    pub(crate) fn gate(&mut self, ui: &mut Ui) -> bool {
        if self.is_owner() {
            if self.lock.unlocked && ui.button("Lock (staff use)").clicked() {
                self.lock.unlocked = false;
            }
            return true;
        }
        ui.label("Owner only.");
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.lock.entry)
                    .password(true)
                    .hint_text("PIN")
                    .desired_width(100.0),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("Unlock").clicked() || entered {
                if right(&self.lock.stored, &self.lock.entry) {
                    self.lock.unlocked = true;
                    self.lock.last_used = Instant::now();
                    self.error = None;
                } else {
                    self.error = Some("Wrong PIN.".to_owned());
                }
                self.lock.entry.clear();
            }
        });
        self.show_error(ui);
        false
    }

    /// The owner PIN, for the Settings page.
    pub(crate) fn pin_setting(&mut self, ui: &mut Ui) {
        if self.lock.stored.is_empty() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "No owner PIN. Anyone can change prices and see totals.",
            );
        }
        let mut save = false;
        ui.horizontal(|ui| {
            ui.label("New owner PIN (4 to 8 digits)");
            ui.add(
                TextEdit::singleline(&mut self.lock.new_pin)
                    .password(true)
                    .desired_width(100.0),
            );
            save = ui.button("Set PIN").clicked();
        });
        ui.label(format!(
            "Forgot it? Make a file named \"{RESET_FILE}\" in %APPDATA%\\ComputerWorld and restart."
        ));
        if !save {
            return;
        }
        let pin = &self.lock.new_pin;
        if !(4..=8).contains(&pin.len()) || !pin.chars().all(|c| c.is_ascii_digit()) {
            self.error = Some("The PIN must be 4 to 8 digits.".to_owned());
            return;
        }
        let sealed = seal(pin);
        let Some(store) = &self.store else { return };
        match store.set("owner_pin", &sealed) {
            Ok(()) => {
                self.lock.new_pin.clear();
                self.lock.unlocked = false;
                self.error = None;
                self.reload();
            }
            Err(e) => self.report(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_pin_opens() {
        let stored = seal("4821");
        assert!(right(&stored, "4821"));
        assert!(!right(&stored, "4822"));
        assert!(!right("", ""));
    }
}
