//! The clock and the two PC timers at the top of the side menu. A timer counts up,
//! or down when a time is set; stopping it puts the internet charge on the bill.

use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cw_ui::tokens;
use egui::{Align, Color32, Frame, Key, Layout, Modifiers, RichText, Stroke, TextEdit, Ui};

use crate::Billing;
use crate::money::rupees;
use crate::rule::Rule;
use crate::store::Service;

const PCS: usize = 2;
const SETTINGS: [&str; PCS] = ["pc1", "pc2"];

#[derive(Debug, Default)]
struct Pc {
    /// Seconds since 1970; `None` when the PC is free.
    start: Option<u64>,
    /// Minutes to count down from; 0 counts up.
    limit: u64,
    /// What is typed in the minutes box.
    typed: String,
    alerted: bool,
}

impl Pc {
    fn over(&self, now: u64) -> bool {
        self.start
            .is_some_and(|s| self.limit > 0 && now.saturating_sub(s) >= self.limit * 60)
    }
}

#[derive(Debug, Default)]
pub struct Timers([Pc; PCS]);

impl Timers {
    /// Running timers carry on after the app is closed and opened again.
    pub fn load(&mut self, saved: [String; PCS]) {
        for (pc, text) in self.0.iter_mut().zip(saved) {
            let (start, limit) = parse(&text);
            if pc.start != start {
                pc.alerted = false;
            }
            (pc.start, pc.limit) = (start, limit);
        }
    }
}

/// "start,limit" as saved.
fn parse(text: &str) -> (Option<u64>, u64) {
    text.split_once(',')
        .and_then(|(start, limit)| Some((Some(start.parse().ok()?), limit.parse().ok()?)))
        .unwrap_or((None, 0))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// "4:05", or "1:02:09" past an hour.
fn span(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Minutes that are charged for; a started minute counts.
fn used_minutes(seconds: u64) -> u32 {
    u32::try_from(seconds.div_ceil(60).max(1)).unwrap_or(u32::MAX)
}

/// The price list's timed service for these PCs: "Desktop" if there is one.
fn internet(services: &[Service]) -> Option<&Service> {
    let mut timed = services
        .iter()
        .filter(|s| s.shown && matches!(s.rule, Rule::Minutes(_) | Rule::Hourly(..)));
    let first = timed.next()?;
    let desktop = |s: &&Service| s.name.to_lowercase().contains("desktop");
    Some(if desktop(&first) {
        first
    } else {
        timed.find(desktop).unwrap_or(first)
    })
}

impl Billing {
    /// Sounds the alarm when a countdown ends and keeps the clock moving. Call this
    /// even while the window is hidden.
    pub fn watch_timers(&mut self, ctx: &egui::Context) {
        let now = now();
        let mut running = false;
        for (index, pc) in self.timers.0.iter_mut().enumerate() {
            running |= pc.start.is_some();
            if pc.over(now) && !pc.alerted {
                pc.alerted = true;
                alarm(index + 1);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Critical,
                ));
            }
        }
        ctx.request_repaint_after(Duration::from_secs(if running { 1 } else { 10 }));
    }

    /// Date, time and the timers; `narrow` when the side menu is folded.
    pub fn clock_panel(&mut self, ui: &mut Ui, narrow: bool) {
        let palette = tokens::palette(ui.visuals().dark_mode);
        if let Some((time, date)) = self.store.as_ref().and_then(|s| s.clock().ok()) {
            if narrow {
                let time = time.split(' ').next().unwrap_or_default().to_owned();
                ui.vertical_centered(|ui| ui.strong(time));
            } else {
                boxed(palette.tint, palette.accent).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let time = RichText::new(time).size(tokens::TEXT_HEADING).strong();
                    ui.label(time.color(palette.accent));
                    ui.label(RichText::new(date).color(palette.text));
                });
            }
        }
        let now = now();
        let (mut start, mut stop) = (None, None);
        for (index, pc) in self.timers.0.iter_mut().enumerate() {
            let number = index + 1;
            let used = pc.start.map(|s| now.saturating_sub(s));
            let (text, colour) = match used {
                None => ("free".to_owned(), palette.muted),
                Some(u) if pc.over(now) => (format!("+{}", span(u - pc.limit * 60)), palette.warn),
                Some(u) if pc.limit > 0 => (span(pc.limit * 60 - u), palette.text),
                Some(u) => (span(u), palette.text),
            };
            if narrow {
                ui.vertical_centered(|ui| {
                    let text = if used.is_some() { text } else { "-".into() };
                    ui.label(RichText::new(text).small().color(colour))
                        .on_hover_text(format!("PC {number}. Widen the menu to stop it."));
                });
                continue;
            }
            let edge = if pc.over(now) { colour } else { palette.line };
            boxed(palette.card, edge).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.strong(format!("PC {number}"));
                    let Some(used) = used else {
                        let field = ui.add(
                            TextEdit::singleline(&mut pc.typed)
                                .hint_text("min")
                                .desired_width(30.0),
                        );
                        // Enter here must not reach the Billing page, where it takes cash.
                        let entered = field.lost_focus()
                            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                        if ui.button("Start").clicked() || entered {
                            start = Some(index);
                        }
                        return;
                    };
                    ui.label(RichText::new(text).color(colour));
                    // The charge so far sits on the button while there is room.
                    let price = internet(&self.services).map(|s| {
                        let minutes = used_minutes(used).max(s.rule.step());
                        rupees(s.charged().total(minutes))
                    });
                    let label = match price {
                        Some(price) if used < 3600 => format!("Stop {price}"),
                        _ => "Stop".to_owned(),
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let button = ui.button(label);
                        if button.on_hover_text("Stop and add to the bill").clicked() {
                            stop = Some(index);
                        }
                    });
                });
            });
        }
        ui.separator();
        if let Some(index) = start {
            self.start_timer(index);
        }
        if let Some(index) = stop {
            self.stop_timer(index);
            ui.request_repaint();
        }
    }

    fn start_timer(&mut self, index: usize) {
        let pc = &mut self.timers.0[index];
        let limit = pc.typed.trim().parse().unwrap_or(0).min(24 * 60);
        (pc.start, pc.limit, pc.alerted) = (Some(now()), limit, false);
        pc.typed.clear();
        self.save_timer(index);
    }

    fn stop_timer(&mut self, index: usize) {
        let Some(start) = self.timers.0[index].start else {
            return;
        };
        let Some(service) = internet(&self.services) else {
            self.error = Some(
                "Add an internet service with times, such as \"min 15=10, 30=20\", \
                 to the price list. The timer is still running."
                    .to_owned(),
            );
            self.show_bill = true;
            return;
        };
        let minutes = used_minutes(now().saturating_sub(start));
        self.sale
            .add_session(&service.name, &service.charged(), service.cost, minutes);
        self.show_bill = true;
        let pc = &mut self.timers.0[index];
        (pc.start, pc.limit) = (None, 0);
        self.save_timer(index);
    }

    fn save_timer(&mut self, index: usize) {
        let pc = &self.timers.0[index];
        let value = pc
            .start
            .map_or_else(String::new, |s| format!("{s},{}", pc.limit));
        if let Some(store) = &self.store
            && let Err(e) = store.set(SETTINGS[index], &value)
        {
            self.report(&e);
        }
    }
}

/// The outline around the clock and around each PC.
fn boxed(fill: Color32, edge: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(tokens::RADIUS)
        .inner_margin(egui::Margin::same(6))
        .outer_margin(egui::Margin::symmetric(0, 2))
}

/// A Windows notification with the alarm sound. The script holds nothing typed.
fn alarm(pc: usize) {
    if !cfg!(windows) {
        return;
    }
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;\
         $n = New-Object System.Windows.Forms.NotifyIcon;\
         $n.Icon = [System.Drawing.SystemIcons]::Information; $n.Visible = $true;\
         $n.ShowBalloonTip(10000, 'Computer World', 'PC {pc}: time is over', 'Info');\
         $p = New-Object System.Media.SoundPlayer \"$env:WINDIR\\Media\\Alarm01.wav\";\
         $p.PlaySync(); $p.PlaySync(); Start-Sleep 5; $n.Dispose()"
    );
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        command.creation_flags(0x0800_0000);
    }
    if let Err(e) = command.spawn() {
        cw_core::logging::log(cw_core::logging::Level::Error, &format!("alarm: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_timers_and_charged_minutes() {
        assert_eq!(parse("100,30"), (Some(100), 30));
        assert_eq!(parse(""), (None, 0));
        assert_eq!(
            (used_minutes(0), used_minutes(1200), used_minutes(1201)),
            (1, 20, 21)
        );
        assert_eq!((span(245), span(3729)), ("4:05".into(), "1:02:09".into()));
    }

    #[test]
    fn twenty_minutes_costs_the_half_hour() {
        let service = |name: &str, price: &str| Service {
            name: name.to_owned(),
            rule: Rule::parse(price).unwrap(),
            shown: true,
            ..Service::default()
        };
        let all = [
            service("Internet: Mobile", "min 15=20, 30=40"),
            service("Internet: Desktop", "min 15=10, 30=20"),
        ];
        let desktop = internet(&all).unwrap();
        assert_eq!(desktop.name, "Internet: Desktop");
        let mut sale = crate::sale::Sale::default();
        sale.add_session(&desktop.name, &desktop.rule, 0, 20);
        sale.add_session(&desktop.name, &desktop.rule, 0, 20);
        // Two sessions stay two lines, each at the half-hour price.
        assert_eq!((sale.lines.len(), sale.total()), (2, 4000));
    }
}
