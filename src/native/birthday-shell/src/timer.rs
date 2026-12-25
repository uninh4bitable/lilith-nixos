//! The countdown. Its file is the one the shell has always kept, so one that runs outlives both.
use crate::grid::*;
use crate::notes::millis;
use crate::panel::{SIDE, TOP};
use crate::ui::{Act, Ui, clock};
use crate::{App, Mode, theme};
use serde_json::json;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Timer {
    pub running: bool,
    pub paused: bool,
    pub whole: u64,
    end: u64,
    left: u64,
    pub alert: bool,
    /// Since when it rings, and when it rings again.
    rung: Option<(Instant, Instant)>,
}

impl Timer {
    pub fn load(&mut self) {
        let v = theme::read_json(&theme::state().join("timer.json"));
        let n = |k: &str| v[k].as_f64().unwrap_or(0.0) as u64;
        (self.running, self.paused, self.alert) = (
            v["running"] == true,
            v["paused"] == true,
            v["alerting"] == true,
        );
        (self.whole, self.end, self.left) =
            (n("durationSec"), n("endTime"), n("pausedRemainingSec"));
    }

    fn save(&self) {
        let v = json!({"running": self.running, "paused": self.paused, "durationSec": self.whole, "endTime": self.end, "pausedRemainingSec": self.left, "alerting": self.alert});
        let _ = theme::write(&theme::state().join("timer.json"), v.to_string().as_bytes());
    }

    pub fn remaining(&self) -> u64 {
        match (self.running, self.paused) {
            (false, _) => self.whole,
            (_, true) => self.left,
            _ => self.end.saturating_sub(millis()).div_ceil(1000),
        }
    }

    /// Just after the second that is shown has gone.
    pub fn next(&self) -> Option<Instant> {
        if let Some((_, again)) = self.rung {
            return Some(again);
        }
        let left = self.end.saturating_sub(millis());
        (self.running && !self.paused).then(|| {
            Instant::now()
                + Duration::from_millis(if left == 0 { 0 } else { (left - 1) % 1000 + 5 })
        })
    }
}

/// `start` takes seconds; the rest take nothing.
pub fn act(app: &mut App, what: &str, seconds: u64) {
    let t = &mut app.timer;
    let left = t.remaining();
    match what {
        "start" if seconds > 0 => {
            *t = Timer {
                running: true,
                whole: seconds,
                end: millis() + seconds * 1000,
                ..Default::default()
            }
        }
        "pause" if t.running && !t.paused => (t.paused, t.left) = (true, left),
        "resume" if t.running && t.paused => {
            (t.paused, t.end, t.left) = (false, millis() + t.left * 1000, 0)
        }
        "cancel" | "dismiss" => *t = Timer::default(),
        _ => return,
    }
    t.save();
    app.redraw_bar();
}

pub fn tick(app: &mut App) {
    if app.timer.running && !app.timer.paused {
        if app.timer.end <= millis() {
            let whole = app.timer.whole;
            app.timer = Timer {
                whole,
                alert: true,
                rung: Some((Instant::now(), Instant::now())),
                ..Default::default()
            };
            app.timer.save();
            if app.panel.as_ref().is_none_or(|p| p.mode == Mode::Popup) {
                app.open(Mode::Timer);
            }
        }
        if !app.motion() && app.is(Mode::Timer) {
            // Otherwise a panel is written again anyway.
            app.touch_quietly();
        }
        app.redraw_bar();
    }
    if let Some((since, again)) = app.timer.rung {
        if !app.timer.alert || since.elapsed() > Duration::from_secs(60) {
            app.timer.rung = None;
        } else if again <= Instant::now() {
            app.timer.rung = Some((since, Instant::now() + Duration::from_secs(4)));
            if let Some(sound) = app.settings["timer"]["sound"]
                .as_str()
                .filter(|s| !s.is_empty() && *s != "None" && !s.contains('/'))
            {
                let file = theme::xdg("XDG_DATA_HOME", ".local/share")
                    .join("birthday/timer-sounds")
                    .join(sound);
                app.host.play(&file);
            }
        }
    }
}

/// "5", "5:30" or "1:05:00": minutes, unless it says more.
pub fn seconds(text: &str) -> u64 {
    let parts: Vec<u64> = text.split(':').map(|p| p.parse().unwrap_or(0)).collect();
    match parts[..] {
        [m] => m * 60,
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => 0,
    }
    .min(24 * 3600)
}

/// Of what it says, in characters.
pub const WIDE: i32 = 46;

pub fn draw(app: &App, ui: &mut Ui) {
    let (x, y, t) = (SIDE, TOP, &app.timer);
    if t.running || t.alert {
        let left = t.remaining();
        ui.line(
            x,
            y,
            &[
                ("sleep(", FAINT),
                (&clock(if t.alert { 0 } else { left }), PALE),
                (if t.alert { "); // done" } else { ");" }, FAINT),
            ],
        );
        crate::flesh::gut(
            ui.grid,
            x,
            y + 2,
            WIDE,
            if t.alert {
                1.0
            } else {
                left as f32 / t.whole.max(1) as f32
            },
            ui.time,
            if t.alert { 2 } else { 0 },
        );
        if t.alert {
            ui.button(x, y + 5, "return", true, Act::Timer("dismiss", 0));
            ui.button(
                x + 16,
                y + 5,
                "again()",
                false,
                Act::Timer("start", t.whole),
            );
        } else {
            let (word, what) = if t.paused {
                ("resume()", "resume")
            } else {
                ("pause()", "pause")
            };
            ui.button(x, y + 5, word, true, Act::Timer(what, 0));
            ui.button(x + 20, y + 5, "kill()", false, Act::Timer("cancel", 0));
        }
        return;
    }
    let end = ui.line(x, y, &[("sleep(\"", FAINT), (ui.query, PALE)]);
    ui.caret(end, y);
    let said = if ui.query.is_empty() {
        "\") // min".to_string()
    } else {
        format!("\") // {}", clock(seconds(ui.query)))
    };
    ui.text(end + 2, y, &said, FAINT);
    for (i, m) in [1u64, 3, 5, 10, 15, 25, 45, 60].into_iter().enumerate() {
        let (col, row) = ((i % 4) as i32, (i / 4) as i32);
        ui.button(
            x + col * 12,
            y + 3 + row * 2,
            &format!("{m}m"),
            false,
            Act::Timer("start", m * 60),
        );
    }
}
