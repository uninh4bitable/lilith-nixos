//! The screen: how bright it is, its colours (native/birthday-display), and the power profile.
use crate::grid::*;
use crate::host::Job;
use crate::panel::{SIDE, TOP};
use crate::ui::{Act, Ui};
use crate::{App, Mode};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

#[derive(Default)]
pub struct Light {
    /// The share of the backlight, when there is one at all.
    pub level: Option<u32>,
    /// What it has to become once the change under way is through.
    goal: Option<u32>,
    pub profile: String,
    before: String,
}

fn backlight() -> Option<PathBuf> {
    let mut all = std::fs::read_dir("/sys/class/backlight").ok()?;
    all.find_map(|d| Some(d.ok()?.path()))
}

/// The kernel says from here on when anyone changes it: the keys do so behind the shell's back.
pub fn open(app: &mut App) {
    if let Some(dir) = backlight() {
        app.host.follow(&dir.join("brightness"));
    }
    read(app);
}

pub fn changed(app: &mut App) {
    // While it is being dragged the hand is ahead of the screen.
    if app.light.goal.is_some() || app.host.has(Job::Light) {
        return;
    }
    let before = app.light.level;
    read(app);
    if app.light.level != before
        && app
            .panel
            .as_ref()
            .is_some_and(|p| p.mode == Mode::Brightness)
    {
        app.touch_quietly();
    }
}

pub fn read(app: &mut App) {
    let dir = backlight();
    let n = |f: &str| {
        dir.as_ref().and_then(|d| {
            std::fs::read_to_string(d.join(f))
                .ok()?
                .trim()
                .parse::<f64>()
                .ok()
        })
    };
    app.light.level = n("brightness")
        .zip(n("max_brightness"))
        .filter(|v| v.1 > 0.0)
        .map(|(v, max)| (v / max * 100.0).round() as u32);
}

pub fn set(app: &mut App, to: u32) {
    // It cannot be made to go out.
    let to = to.clamp(1, 100);
    app.light.level = Some(to);
    app.light.goal = Some(to);
    send(app);
}

/// One at a time, and the last one wins: side by side they could end in any order.
pub fn send(app: &mut App) {
    if app.host.has(Job::Light) {
        return;
    }
    let Some(to) = app.light.goal.take() else {
        return changed(app);
    };
    app.host.fetch(
        Job::Light,
        String::new(),
        Command::new("brightnessctl").args([
            "--class",
            "backlight",
            "-q",
            "set",
            &format!("{to}%"),
        ]),
    );
}

/// "" only asks; "toggle" goes to performance and back to what it was.
pub fn power(app: &mut App, what: &str) {
    let light = &mut app.light;
    let to = match what {
        "" => return ask(app, ""),
        "toggle" if light.profile.is_empty() => return ask(app, "toggle"),
        "toggle" if light.profile != "performance" => "performance".to_string(),
        "toggle" if light.before.is_empty() => "balanced".into(),
        "toggle" => light.before.clone(),
        name => name.into(),
    };
    if to != light.profile {
        light.before = std::mem::take(&mut light.profile);
    }
    let mut c = Command::new("busctl");
    c.args([
        "--system",
        "set-property",
        "net.hadess.PowerProfiles",
        "/net/hadess/PowerProfiles",
        "net.hadess.PowerProfiles",
        "ActiveProfile",
        "s",
        &to,
    ]);
    app.host.fetch(Job::Power, format!("set {to}"), &mut c);
}

fn ask(app: &mut App, then: &str) {
    let mut c = Command::new("busctl");
    c.args([
        "--system",
        "get-property",
        "net.hadess.PowerProfiles",
        "/net/hadess/PowerProfiles",
        "net.hadess.PowerProfiles",
        "ActiveProfile",
    ]);
    app.host.fetch(Job::Power, then.into(), &mut c);
}

pub fn powered(app: &mut App, about: &str, bytes: &[u8], ok: bool) {
    if about == "rec" {
        // From here on the recorder speaks for itself (capture.rs).
        if !ok {
            app.flash("rec: ENOEXEC");
        }
        return;
    }
    if let Some(to) = about.strip_prefix("set ") {
        if ok {
            app.light.profile = to.into();
            app.flash(&format!("power = {to}"));
        } else {
            app.flash("power: EACCES");
        }
    } else {
        app.light.profile = String::from_utf8_lossy(bytes)
            .split('"')
            .nth(1)
            .unwrap_or("")
            .into();
        if about == "toggle" && !app.light.profile.is_empty() {
            power(app, "toggle");
        }
    }
    app.touch_quietly();
}

pub fn draw_power(app: &App, ui: &mut Ui) {
    let mut x = ui.text(SIDE, TOP, "power = ", FAINT);
    for name in ["performance", "balanced", "power-saver"] {
        x = ui.button(x, TOP, name, app.light.profile == name, Act::Power(name)) + 4;
    }
}

pub fn draw_level(app: &App, ui: &mut Ui) {
    let at = ui.text(SIDE, TOP, "light = ", FAINT);
    let Some(level) = app.light.level else {
        ui.text(at, TOP, "NULL;", PINK);
        return;
    };
    let end = ui.line(at, TOP, &[(&format!("{level:>3}"), PALE), (";", FAINT)]);
    ui.gauge(end + 4, TOP, 30, level as f32 / 100.0, 0.05, 0, |v| {
        Act::Light((v * 100.0).round() as u32)
    });
}

fn minutes(text: &str) -> i32 {
    text.split_once(':').map_or(0, |(h, m)| {
        h.parse().unwrap_or(0) * 60 + m.parse().unwrap_or(0)
    })
}

/// Of what the panel of the colours says, in characters.
pub const WIDE: i32 = 96;

pub fn draw_colours(app: &App, ui: &mut Ui) {
    let (x, mut y, s) = (SIDE, TOP, &app.host.night["settings"]);
    if s.is_null() {
        ui.text(x, y, "ENOENT: birthday-display", PINK);
        return;
    }
    let patch = |p: Value| Act::Screen(json!({"cmd": "set", "patch": p}));
    let night = &s["nightLight"];
    let mut at = ui.text(x, y, "night = ", FAINT);
    for mode in ["off", "auto", "on"] {
        at = ui.button(
            at,
            y,
            mode,
            night["mode"] == mode,
            patch(json!({"nightLight": {"mode": mode}})),
        ) + 4;
    }
    let kelvin = format!(
        "// {:.0}K",
        app.host.night["night"]["kelvin"].as_f64().unwrap_or(6500.0)
    );
    ui.text(x + WIDE - 2 * kelvin.len() as i32, y, &kelvin, FAINT);
    y += 3;
    let level = night["intensity"].as_f64().unwrap_or(0.5) as f32;
    ui.line(
        x,
        y,
        &[
            ("warmth  ", PINK),
            (&format!(" {:>5.0}", level * 100.0), FAINT),
        ],
    );
    ui.gauge(x + 32, y, WIDE - 32, level, 0.05, 2, |v| Act::Screen(json!({"cmd": "set", "patch": {"nightLight": {"intensity": f64::from((v * 100.0).round()) / 100.0}}})));
    y += 3;
    let mut at = x;
    for (name, key) in [("from", "start"), ("to", "end")] {
        let now = night[key].as_str().unwrap_or("00:00");
        at = ui.line(
            at,
            y,
            &[(name, PINK), (" = ", FAINT), (now, ROSE), ("; ", FAINT)],
        );
        for (word, by) in [("--", -30), ("++", 30)] {
            let t = (minutes(now) + by).rem_euclid(1440);
            at = ui.button(
                at,
                y,
                word,
                false,
                patch(json!({"nightLight": {key: format!("{:02}:{:02}", t / 60, t % 60)}})),
            ) + 2;
        }
        at += 4;
    }
    ui.button(
        x + WIDE - 14,
        y,
        "reset()",
        false,
        Act::Screen(json!({"cmd": "defaults"})),
    );
    y += 3;
    let mut at = x;
    for name in ["natural", "adaptive", "vivid", "cinema", "gaming", "custom"] {
        at = ui.button(
            at,
            y,
            name,
            s["profile"] == name,
            patch(json!({"profile": name})),
        ) + 4;
    }
    y += 3;
    if s["profile"] != "custom" {
        return;
    }
    for (key, name, low, high, unit) in [
        ("temperature", "kelvin  ", 3000.0, 9000.0, 1.0),
        ("saturation", "colour  ", 0.0, 1.5, 100.0),
        ("contrast", "contrast", 0.8, 1.2, 100.0),
        ("gamma", "gamma   ", 0.8, 1.2, 100.0),
        ("brightness", "light   ", 0.5, 1.0, 100.0),
    ] {
        let v = s["custom"][key].as_f64().unwrap_or(1.0);
        ui.line(
            x,
            y,
            &[(name, PINK), (&format!(" {:>5.0}", v * unit), FAINT)],
        );
        ui.gauge(
            x + 32,
            y,
            WIDE - 32,
            ((v - low) / (high - low)) as f32,
            0.05,
            1,
            move |t| {
                let to = low + f64::from(t) * (high - low);
                let to = if unit > 1.0 {
                    (to * 100.0).round() / 100.0
                } else {
                    (to / 50.0).round() * 50.0
                };
                Act::Screen(json!({"cmd": "set", "patch": {"custom": {key: to}}}))
            },
        );
        y += 2;
    }
}
