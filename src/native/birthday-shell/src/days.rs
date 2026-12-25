//! The month and what is written down in it (`birthdayctl calendar`), and a clock to leave open.
use crate::grid::*;
use crate::host::Job;
use crate::keys::{Key, Mods};
use crate::letters::DOTS;
use crate::panel::{SIDE, TOP};
use crate::ui::{Act, Row, Ui, cut};
use crate::{App, bar, flesh};
use serde_json::Value;
use std::process::Command;

#[derive(Default)]
pub struct Days {
    /// Months since the year nought.
    month: i32,
    day: i32,
    events: Vec<(String, Row)>,
    said: String,
}

fn long(month: i32) -> i32 {
    let (y, m) = (month.div_euclid(12), month.rem_euclid(12));
    match m {
        1 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        1 => 28,
        3 | 5 | 8 | 10 => 30,
        _ => 31,
    }
}

/// Of the first of the month, 0 for a Sunday.
fn first(month: i32) -> i32 {
    let (y, m) = (month.div_euclid(12), month.rem_euclid(12) + 1);
    let (y, m) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
    // Zeller's, which counts from Saturday.
    ((1 + 13 * (m + 1) / 5 + y + y / 4 - y / 100 + y / 400) % 7 + 6) % 7
}

fn date(month: i32, day: i32) -> String {
    format!(
        "{:04}-{:02}-{day:02}",
        month.div_euclid(12),
        month.rem_euclid(12) + 1
    )
}

pub fn open(app: &mut App) {
    let now = bar::now();
    app.days = Days {
        month: (now.tm_year + 1900) * 12 + now.tm_mon,
        day: now.tm_mday,
        ..Default::default()
    };
    load(app);
}

fn load(app: &mut App) {
    let m = app.days.month;
    app.host.fetch(
        Job::Days,
        date(m, 1),
        Command::new("birthdayctl").args([
            "calendar",
            "list-range",
            "--start",
            &date(m, 1),
            "--end",
            &date(m, long(m)),
        ]),
    );
}

pub fn told(app: &mut App, about: &str, bytes: &[u8]) {
    let v: Value = serde_json::from_slice(bytes).unwrap_or(Value::Null);
    if about == "change" {
        app.days.said = v["error"]
            .as_str()
            .and_then(|e| e.lines().next())
            .unwrap_or("")
            .into();
        return load(app);
    }
    if about == date(app.days.month, 1) {
        app.days.events = v["events"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                let text = |k: &str| e[k].as_str().unwrap_or_default().to_string();
                (
                    text("date"),
                    Row {
                        key: text("id"),
                        text: text("title"),
                        note: text("time"),
                        ..Default::default()
                    },
                )
            })
            .collect();
        app.touch_quietly();
    }
}

pub fn step(app: &mut App, months: i32) {
    app.days.month += months;
    app.days.day = app.days.day.min(long(app.days.month));
    app.days.events.clear();
    load(app);
}

pub fn pick(app: &mut App, day: i32) {
    app.days.day = day.clamp(1, long(app.days.month));
}

pub fn act(app: &mut App, what: &str, id: &str) {
    if what == "rm" {
        app.host.fetch(
            Job::Days,
            "change".into(),
            Command::new("birthdayctl").args(["calendar", "delete", "--id", id]),
        );
    }
}

/// A time in front of what is typed is its time.
fn parse(text: &str) -> (String, &str) {
    let text = text.trim();
    let is_time = |t: &str| {
        t.split_once(':').is_some_and(|(h, m)| {
            h.parse::<u8>().is_ok_and(|h| h < 24)
                && m.len() == 2
                && m.parse::<u8>().is_ok_and(|m| m < 60)
        })
    };
    match text.split_once(' ') {
        Some((t, rest)) if is_time(t) => (format!("{t:0>5}"), rest.trim()),
        _ => (String::new(), text),
    }
}

pub fn key(app: &mut App, key: Key, mods: Mods) -> bool {
    let Some(p) = &mut app.panel else {
        return false;
    };
    let day = app.days.day;
    let mut to = day;
    match key {
        Key::Char(c) if !mods.ctrl => p.query.push(c),
        Key::Backspace => {
            p.query.pop();
        }
        Key::Enter if !p.query.trim().is_empty() => {
            let text = std::mem::take(&mut p.query);
            let (time, title) = parse(&text);
            app.host.fetch(
                Job::Days,
                "change".into(),
                Command::new("birthdayctl").args([
                    "calendar",
                    "add",
                    "--date",
                    &date(app.days.month, day),
                    "--title",
                    title,
                    "--time",
                    &time,
                ]),
            );
        }
        Key::PageUp => step(app, -1),
        Key::PageDown => step(app, 1),
        Key::Left => to -= 1,
        Key::Right => to += 1,
        Key::Up => to -= 7,
        Key::Down => to += 7,
        _ => return false,
    }
    let size = long(app.days.month);
    if to < 1 {
        step(app, -1);
        app.days.day = (to + long(app.days.month)).max(1);
    } else if to > size {
        step(app, 1);
        app.days.day = to - size;
    } else if to != day {
        app.days.day = to;
    }
    true
}

pub fn draw(app: &App, ui: &mut Ui) {
    let (x, y, d) = (SIDE, TOP, &app.days);
    let now = bar::now();
    let today = date((now.tm_year + 1900) * 12 + now.tm_mon, now.tm_mday);
    let start = app.settings["calendar"]["weekStart"].as_i64().unwrap_or(0) as i32;
    let at = ui.line(x, y, &[("cal ", FAINT), (&date(d.month, 1)[..7], PALE)]);
    ui.button(at + 4, y, "--", false, Act::Month(-1));
    ui.button(at + 10, y, "++", false, Act::Month(1));
    for i in 0..7 {
        ui.text(
            x + i * 8,
            y + 4,
            ["su", "mo", "tu", "we", "th", "fr", "sa"][((i + start) % 7) as usize],
            FAINT,
        );
    }
    let lead = (first(d.month) - start).rem_euclid(7);
    for day in 1..=long(d.month) {
        let place = lead + day - 1;
        let (cx, cy) = (x + place % 7 * 8, y + 7 + place / 7 * 3);
        let key = date(d.month, day);
        let busy = d.events.iter().any(|e| e.0 == key);
        let lit = ui.hit(cx, cy, 6, 2, Act::Day(day));
        let ground = if day == d.day { DUSK } else { GROUND };
        ui.grid.text(
            cx,
            cy,
            &format!("{day:>2}"),
            if lit || key == today {
                PALE
            } else if busy || day == d.day {
                ROSE
            } else {
                PINK
            },
            ground,
        );
        if busy {
            ui.text(cx + 4, cy, "*", BLOOD);
        }
    }
    let (rx, chosen) = (x + 64, date(d.month, d.day));
    ui.text(
        rx,
        y,
        &format!("// {chosen}{}", if chosen == today { " today" } else { "" }),
        FAINT,
    );
    let rows: Vec<Row> = d
        .events
        .iter()
        .filter(|e| e.0 == chosen)
        .map(|e| e.1.clone())
        .collect();
    ui.rows(rx - 2, y + 4, 54, 8, &rows, "", &[("rm", "rm")]);
    if rows.is_empty() {
        ui.text(rx + 2, y + 4, "NULL", FAINT);
    }
    let end = ui.line(rx, y + 22, &[("+ ", FAINT), (&cut(ui.query, 22), PALE)]);
    ui.caret(end, y + 22);
    if !d.said.is_empty() {
        ui.text(rx, y + 24, &cut(&format!("// {}", d.said), 26), URGENT);
    }
}

pub fn draw_clock(app: &App, ui: &mut Ui) {
    digits(&bar::time(&app.settings), SIDE, TOP, ui);
}

/// Digits of meat: every dot of a letter is a lump of it.
pub fn digits(text: &str, x0: i32, y0: i32, ui: &mut Ui) {
    for (i, c) in text.chars().enumerate() {
        for (row, bits) in DOTS[glyph(c) as usize].iter().enumerate().take(8) {
            for col in (0..6i32).filter(|col| bits >> (5 - col) & 1 == 1) {
                let (x, y) = (x0 + i as i32 * 18 + col * 3, y0 + row as i32 * 2);
                for part in 0..6i32 {
                    let (px, py) = (x + part % 3, y + part / 3);
                    let wave = (px as f32 * 0.35 + py as f32 * 0.6 - ui.time * 1.7).sin();
                    ui.grid.put(
                        px,
                        py,
                        flesh::told((150.0 + 80.0 * wave) as u8, (px * 7 + py * 131) as u32),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months() {
        // The 1st of December 2026 is a Tuesday, of March 2024 a Friday.
        assert_eq!((first(2026 * 12 + 11), first(2024 * 12 + 2)), (2, 5));
        assert_eq!(
            (
                long(2024 * 12 + 1),
                long(2100 * 12 + 1),
                long(2026 * 12 + 11)
            ),
            (29, 28, 31)
        );
        assert_eq!(date(2026 * 12 + 11, 3), "2026-12-03");
    }

    #[test]
    fn times() {
        assert_eq!(parse("9:30 dentist"), ("09:30".into(), "dentist"));
        assert_eq!(parse("buy 2:1 lenses"), (String::new(), "buy 2:1 lenses"));
    }
}
