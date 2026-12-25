//! What each panel says, and how much room it takes for that: no more than it needs. What it lies
//! in is body.rs.
use crate::grid::*;
use crate::keys::{Key, Mods};
use crate::ui::{Act, Row, Ui, clock, cut, wrap};
use crate::{App, Mode, Spot, apps, capture, days, light, lists, music, notes, set, timer};

/// Air between the words and the flesh, in cells.
pub const SIDE: i32 = 4;
pub const TOP: i32 = 2;
pub const FOOT: i32 = 2;
/// Of the panels that are one list.
pub const LIST: i32 = 84;
const VOLUME: i32 = 78;
const PLAYER: i32 = 92;

/// The room for the words, in cells.
pub fn size(app: &App, mode: Mode) -> (i32, i32) {
    match mode {
        Mode::Launcher => (116, 33),
        Mode::Volume => {
            let s = &app.sound;
            let high = |at: Option<usize>, n: usize| 3 + at.map_or(0, |_| 1 + 2 * n as i32);
            (
                VOLUME,
                high(s.out, s.outs.len()) + high(s.mic, s.ins.len()) - 1,
            )
        }
        Mode::Menu => {
            let page = app.tray.page();
            let wide = page
                .iter()
                .map(|e| e.label.chars().count())
                .max()
                .unwrap_or(0)
                .clamp(16, 44) as i32;
            (
                2 * wide + 16,
                3 + 2 * page.len().min(20) as i32 + if app.tray.way.is_empty() { 0 } else { 2 },
            )
        }
        Mode::Popup => popup(app).map_or((40, 2), |n| {
            let (body, answers) = (wrap(&n.body, 40, 3), shown_actions(n));
            let long = |text: &str| 2 * text.chars().count() as i32;
            let wide = body
                .iter()
                .map(|l| long(l) + 4)
                .chain([
                    long(&cut(&n.app, 14)) + 4 + long(&n.title),
                    answers
                        .iter()
                        .map(|a| long(&cut(&a.1, 14)) + 8)
                        .sum::<i32>(),
                ])
                .max()
                .unwrap_or(0);
            let below = 2 * (body.len() + usize::from(!answers.is_empty())) as i32;
            (wide.clamp(36, 84), 2 + below + i32::from(below > 0))
        }),
        Mode::Notes => (
            LIST,
            if app.notes.list.is_empty() { 5 } else { 11 } + 2 * lines(app) as i32,
        ),
        Mode::Music if app.music.now().is_none() => (46, 2),
        Mode::Music => (PLAYER, music::ART.1 as i32),
        Mode::Clipboard => (LIST + 8, 6 + 2 * lists::shown(app, mode) as i32),
        Mode::Wifi | Mode::Bluetooth => (LIST, 6 + 2 * lists::shown(app, mode) as i32),
        Mode::Shots | Mode::Recordings | Mode::Wallpaper => {
            (142, 4 + 2 * lists::shown(app, mode) as i32)
        }
        Mode::Timer => (timer::WIDE, 7),
        Mode::Recorder => capture::size(app),
        Mode::Shot => (64, 2),
        Mode::Brightness => (58, 2),
        Mode::Display => (
            light::WIDE,
            if app.host.night["settings"].is_null() {
                2
            } else if app.host.night["settings"]["profile"] == "custom" {
                22
            } else {
                11
            },
        ),
        Mode::Power => (84, 2),
        Mode::Settings => (116, 4 + 2 * set::lines(app) as i32),
        Mode::Calendar => (118, 26),
        Mode::Clock => (18 * crate::bar::time(&app.settings).len() as i32 - 3, 15),
    }
}

/// Draws it, and says which file it wants a picture of.
pub fn draw(app: &App, mode: Mode, ui: &mut Ui) -> Option<String> {
    match mode {
        Mode::Launcher => launcher(app, ui),
        Mode::Volume => volume(app, ui),
        Mode::Menu => menu(app, ui),
        Mode::Popup => pop(app, ui),
        Mode::Notes => noted(app, ui),
        Mode::Music => playing(app, ui),
        Mode::Timer => timer::draw(app, ui),
        Mode::Recorder => capture::draw(app, ui),
        Mode::Shot => {
            let mut x = ui.text(SIDE, TOP, "grim ", FAINT);
            for what in ["region", "window", "screen"] {
                x = ui.button(x, TOP, what, false, Act::Shot(what)) + 4;
            }
        }
        Mode::Brightness => light::draw_level(app, ui),
        Mode::Display => light::draw_colours(app, ui),
        Mode::Power => light::draw_power(app, ui),
        Mode::Settings => set::draw(app, ui),
        Mode::Calendar => days::draw(app, ui),
        Mode::Clock => days::draw_clock(app, ui),
        _ => return lists::draw(app, mode, ui),
    }
    None
}

/// Whether the panel had a use for the key.
pub fn key(app: &mut App, key: Key, mods: Mods) -> bool {
    let Some(p) = &mut app.panel else {
        return false;
    };
    match p.mode {
        Mode::Launcher => {
            match key {
                Key::Char('f') if mods.ctrl => {
                    if let Some(Act::Launch(i)) =
                        p.at.and_then(|i| p.hits.get(i)).map(|h| h.act.clone())
                    {
                        app.apps.flip_favourite(i);
                    }
                    return true;
                }
                Key::Char('u') if mods.ctrl => p.query.clear(),
                Key::Char(c) if !mods.ctrl => p.query.push(c),
                Key::Backspace => {
                    p.query.pop();
                }
                Key::Enter if p.at.is_none() => {
                    if let Some(i) = app.apps.find(&p.query).first() {
                        app.act(Act::Launch(*i));
                    }
                    return true;
                }
                _ => return false,
            }
            p.at = None;
            p.scroll = Default::default();
            true
        }
        Mode::Volume => {
            let step = app.settings["volume"]["step"]
                .as_i64()
                .unwrap_or(2)
                .clamp(1, 10) as i32;
            match key {
                Key::Left => louder(app, -step),
                Key::Right => louder(app, step),
                Key::Char('m') => app.act(Act::Sound("\"toggle_mute\"".into())),
                _ => return false,
            }
            true
        }
        Mode::Timer => {
            match key {
                Key::Char(c) if c.is_ascii_digit() || c == ':' => p.query.push(c),
                Key::Backspace => {
                    p.query.pop();
                }
                Key::Enter if !p.query.is_empty() => {
                    let long = timer::seconds(&std::mem::take(&mut p.query));
                    app.act(Act::Timer("start", long));
                }
                Key::Char(' ') => app.act(Act::Timer(
                    if app.timer.paused { "resume" } else { "pause" },
                    0,
                )),
                _ => return false,
            }
            true
        }
        Mode::Music => {
            let what = match key {
                Key::Char(' ') => "PlayPause",
                Key::Char('n') => "Next",
                Key::Char('p') => "Previous",
                _ => return false,
            };
            app.act(Act::Music(what));
            true
        }
        Mode::Notes => {
            if let (Key::Delete, Some(Act::Do(_, note))) =
                (key, p.at.and_then(|i| p.hits.get(i)).map(|h| h.act.clone()))
            {
                app.act(Act::Do("rm", note));
                return true;
            }
            false
        }
        Mode::Menu if key == Key::Left => {
            app.act(Act::Back);
            true
        }
        Mode::Settings => set::key(app, key),
        Mode::Calendar => days::key(app, key, mods),
        Mode::Clipboard
        | Mode::Wifi
        | Mode::Bluetooth
        | Mode::Shots
        | Mode::Recordings
        | Mode::Wallpaper => lists::key(app, key, mods),
        _ => false,
    }
}

fn louder(app: &mut App, by: i32) {
    let limit = app.settings["volume"]["max"]
        .as_i64()
        .unwrap_or(100)
        .clamp(100, 150) as i32;
    if let Some(d) = app.sound.out.map(|i| &app.sound.outs[i]) {
        let to = (d.level as i32 + by).clamp(0, limit.max(d.level as i32));
        app.act(Act::Sound(format!("{{\"volume\":{to}}}")));
    }
}

pub fn wheel(app: &mut App, steps: i32) {
    let spot = app.spot();
    let Some(p) = &mut app.panel else { return };
    let Some(Spot::Panel(at)) = spot else { return };
    if let Some(act) = p
        .hits
        .iter()
        .find(|h| h.slide.is_some() && h.has(at))
        .and_then(|h| h.nudge(-steps.signum() as f32))
    {
        return app.act(act);
    }
    match p.mode {
        Mode::Volume => louder(app, -steps * 2),
        Mode::Calendar => days::step(app, steps.signum()),
        _ => p.scroll.by(steps),
    }
}

/// Of notes at once.
fn lines(app: &App) -> usize {
    app.notes.list.len().clamp(1, 9)
}

fn popup(app: &App) -> Option<&notes::Note> {
    app.notes.get(app.notes.up.as_deref()?)
}

/// The ones with a name: "default" is a press on the note itself.
fn shown_actions(n: &notes::Note) -> Vec<&(String, String)> {
    n.actions
        .iter()
        .filter(|a| a.0 != "default" && !a.1.is_empty())
        .take(3)
        .collect()
}

fn answers(n: &notes::Note, ui: &mut Ui, mut x: i32, y: i32) {
    for (id, label) in shown_actions(n) {
        x = ui.button(
            x,
            y,
            &format!("{}()", cut(label, 14)),
            false,
            Act::Invoke(n.key.clone(), Some(id.clone())),
        ) + 4;
    }
}

fn pop(app: &App, ui: &mut Ui) {
    let Some(n) = popup(app) else { return };
    let wide = size(app, Mode::Popup).0;
    ui.hit(SIDE, TOP, wide, 3, Act::Invoke(n.key.clone(), None));
    let from = cut(&n.app.to_lowercase(), 14);
    let at = ui.line(
        SIDE,
        TOP,
        &[
            (&from, FAINT),
            (if from.is_empty() { "" } else { ": " }, FAINT),
        ],
    );
    ui.text(
        at,
        TOP,
        &cut(&n.title, ((SIDE + wide - at) / 2) as usize),
        if n.critical { URGENT } else { PALE },
    );
    let mut y = TOP + 3;
    for line in wrap(&n.body, 40, 3) {
        ui.text(SIDE + 4, y, &line, PINK);
        y += 2;
    }
    answers(n, ui, SIDE + 4, y);
}

fn noted(app: &App, ui: &mut Ui) {
    let (x, y, list) = (SIDE, TOP, &app.notes.list);
    ui.text(x, y, &format!("dmesg /* {} */", list.len()), FAINT);
    let on = app.settings["notification"]["enabled"] != false;
    ui.button(
        x + 46,
        y,
        if on { "mute = 0" } else { "mute = 1" },
        !on,
        Act::Set("notification.enabled", (!on).into()),
    );
    if !list.is_empty() {
        ui.button(x + LIST - 16, y, "clear -c", false, Act::ClearNotes);
    }
    let rows: Vec<Row> = list
        .iter()
        .map(|n| Row {
            key: n.key.clone(),
            text: if n.app.is_empty() || n.app == n.title {
                n.title.clone()
            } else {
                format!("{}: {}", n.app.to_lowercase(), n.title)
            },
            note: notes::age(n.when),
            on: n.critical,
            ..Default::default()
        })
        .collect();
    let lit = ui.rows(x, y + 3, LIST, lines(app), &rows, "note", &[("rm", "rm")]);
    if rows.is_empty() {
        ui.text(x + 4, y + 3, "EOF", FAINT);
    }
    let foot = y + 4 + 2 * lines(app) as i32;
    if let Some(n) = lit.or((!list.is_empty()).then_some(0)).map(|i| &list[i]) {
        let lines = wrap(
            &n.body,
            LIST as usize / 2,
            if shown_actions(n).is_empty() { 3 } else { 2 },
        );
        for (i, line) in lines.iter().enumerate() {
            ui.text(x, foot + 2 * i as i32, line, FAINT);
        }
        answers(n, ui, x, foot + 4);
    }
}

fn menu(app: &App, ui: &mut Ui) {
    let (page, mut y) = (app.tray.page(), TOP);
    let wide = size(app, Mode::Menu).0;
    let title = app
        .tray
        .items
        .iter()
        .find(|i| i.id == app.tray.owner)
        .map_or("", |i| i.title.as_str());
    ui.text(SIDE, y, &cut(title, (wide / 2) as usize), FAINT);
    y += 3;
    if !app.tray.way.is_empty() {
        ui.button(SIDE, y, "../", false, Act::Back);
        y += 2;
    }
    ui.scroll.total = page.len();
    ui.scroll.shown = 20;
    ui.scroll.by(0);
    for e in page.iter().skip(ui.scroll.first).take(20) {
        if e.line {
            ui.text(SIDE, y, &"-".repeat((wide / 2) as usize), DUSK);
        } else {
            let lit = e.enabled && ui.hit(SIDE, y, wide, 2, Act::Choose(e.id));
            let mark = match e.mark {
                _ if !e.below.is_empty() => "/",
                Some(true) => "*",
                _ => " ",
            };
            ui.text(SIDE, y, if lit { ">" } else { mark }, BLOOD);
            ui.text(
                SIDE + 4,
                y,
                &cut(&e.label, 44),
                if lit {
                    PALE
                } else if e.enabled {
                    PINK
                } else {
                    DUSK
                },
            );
        }
        y += 2;
    }
}

/// A player, and no more than that: what plays, how far it is, and four words to press.
fn playing(app: &App, ui: &mut Ui) {
    let (x, y, right) = (SIDE + music::ART.0 as i32 + 3, TOP, SIDE + PLAYER);
    let Some(p) = app.music.now() else {
        ui.text(SIDE, y, "NULL /* nothing plays */", FAINT);
        return;
    };
    match &app.music.cover {
        Some(_) => {
            for i in 0..music::ART.0 * music::ART.1 {
                let (cx, cy) = (i % music::ART.0, i / music::ART.0);
                ui.grid.put(
                    SIDE + cx as i32,
                    y + cy as i32,
                    Cell {
                        glyph: cx as u8,
                        part: PICTURE,
                        ink: cy as u8,
                        ground: GROUND,
                        // Another cover is another cell, or nobody would paint it.
                        skin: app.music.turn,
                        ..Cell::default()
                    },
                );
            }
        }
        // What there is instead of a cover: the sound itself, as a slab of meat.
        None => {
            let shades: Vec<u8> = (0..music::ART.0 * music::ART.1)
                .map(|i| {
                    let (cx, cy) = ((i % music::ART.0) as f32, (i / music::ART.0) as f32);
                    let t = ui.time * if p.playing { 1.7 } else { 0.0 };
                    (110.0
                        + 60.0
                            * ((cx * 0.62 + t).sin()
                                + (cy * 0.9 - t * 0.7 + (cx * 0.4).sin() * 2.0).cos()))
                    .clamp(0.0, 235.0) as u8
                })
                .collect();
            ui.picture(SIDE, y, music::ART, &shades);
        }
    }
    let at = p.position();
    let long = if p.long > 0.0 {
        clock(p.long as u64)
    } else {
        "inf".into()
    };
    let gone = format!("{}/{long}", clock(at as u64));
    let clock_at = right - 2 * gone.len() as i32;
    ui.text(clock_at, y + 8, &gone, FAINT);
    ui.text(x, y, &cut(&p.title, ((right - x) / 2) as usize), PALE);
    // Who else plays is one press away.
    let from = format!("// {}", cut(p.short(), 10));
    let from_at = right - 2 * from.len() as i32;
    let players = &app.music.players;
    match players.iter().position(|o| o.name == p.name) {
        Some(i) if players.len() > 1 => {
            let next = players[(i + 1) % players.len()].name.clone();
            ui.button(from_at, y + 2, &from, false, Act::Player(next));
        }
        _ => {
            ui.text(from_at, y + 2, &from, FAINT);
        }
    }
    ui.text(
        x,
        y + 2,
        &cut(&p.artist, ((from_at - x) / 2 - 1) as usize),
        ROSE,
    );
    ui.gauge(
        x,
        y + 5,
        right - x,
        if p.long > 0.0 {
            (at / p.long) as f32
        } else {
            0.0
        },
        0.03,
        0,
        Act::Seek,
    );
    let mut to = ui.button(x, y + 8, "prev()", false, Act::Music("Previous")) + 2;
    to = ui.button(
        to,
        y + 8,
        if p.playing { "pause()" } else { "play()" },
        true,
        Act::Music("PlayPause"),
    ) + 2;
    ui.button(to, y + 8, "next()", false, Act::Music("Next"));
}

fn launcher(app: &App, ui: &mut Ui) {
    let (x, y) = (SIDE, TOP);
    let found = app.apps.find(ui.query);
    let after = ui.line(x, y, &[("exec(\"", FAINT), (ui.query, PALE)]);
    ui.caret(after, y);
    ui.text(after + 2, y, "\")", FAINT);
    let count = format!("/* {} */", found.len());
    ui.text(x + 116 - 2 * count.len() as i32, y, &count, FAINT);
    let mut at = x;
    for (i, (name, _)) in apps::GENRES.iter().enumerate() {
        at = ui.button(at, y + 3, name, app.apps.genre == i, Act::Genre(i)) + 4;
    }
    // Two columns, read down the page as `ls` does it.
    let (top, rows, wide) = (y + 6, 13usize, 58);
    ui.scroll.total = found.len().div_ceil(2);
    ui.scroll.shown = rows;
    ui.scroll.by(0);
    for (n, i) in found
        .iter()
        .enumerate()
        .skip(ui.scroll.first * 2)
        .take(rows * 2)
    {
        let (col, row) = ((n % 2) as i32, (n / 2 - ui.scroll.first) as i32);
        let (cx, cy) = (x + col * wide, top + row * 2);
        let lit = ui.hit(cx, cy, wide - 2, 2, Act::Launch(*i));
        ui.hits.last_mut().unwrap().entry = true;
        // Enter takes the first one until the keyboard has gone anywhere.
        let first = n == 0 && ui.at.is_none() && !ui.query.is_empty();
        let ink = if lit || first {
            PALE
        } else if app.apps.favourite(*i) {
            ROSE
        } else {
            PINK
        };
        ui.text(
            cx,
            cy,
            if lit || first {
                ">"
            } else if app.apps.favourite(*i) {
                "*"
            } else {
                " "
            },
            BLOOD,
        );
        ui.text(cx + 4, cy, &cut(&app.apps.list[*i].name, 25), ink);
    }
    if found.is_empty() {
        ui.text(x + 4, top, "ENOENT: nothing answers to that", PINK);
    }
    if ui.scroll.total > rows {
        let more = format!(
            "// {}-{} of {}",
            ui.scroll.first * 2 + 1,
            (ui.scroll.first * 2 + rows * 2).min(found.len()),
            found.len()
        );
        ui.text(x, top + rows as i32 * 2, &more, FAINT);
    }
}

fn volume(app: &App, ui: &mut Ui) {
    let (x, mut y) = (SIDE, TOP);
    let limit = app.settings["volume"]["max"]
        .as_f64()
        .unwrap_or(100.0)
        .clamp(100.0, 150.0) as f32;
    let step = app.settings["volume"]["step"].as_f64().unwrap_or(2.0) as f32 / 100.0;
    for (name, list, at, mute, what) in [
        (
            "out",
            &app.sound.outs,
            app.sound.out,
            "\"toggle_mute\"",
            "volume",
        ),
        (
            "in",
            &app.sound.ins,
            app.sound.mic,
            "\"toggle_mic_mute\"",
            "mic_volume",
        ),
    ] {
        let Some(device) = at.map(|i| &list[i]) else {
            ui.line(
                x,
                y,
                &[(name, PINK), (" = ", FAINT), ("NULL", PINK), (";", FAINT)],
            );
            y += 3;
            continue;
        };
        ui.line(
            x,
            y,
            &[
                (name, PINK),
                (".level = ", FAINT),
                (&format!("{:>3}", device.level), PALE),
                (";", FAINT),
            ],
        );
        let top = if what == "volume" { limit } else { 100.0 };
        let full = if device.mute {
            0.0
        } else {
            device.level as f32 / top
        };
        ui.gauge(
            x + 32,
            y,
            26,
            full,
            step,
            u8::from(name == "in"),
            move |v| Act::Sound(format!("{{\"{what}\":{}}}", (v * top).round())),
        );
        ui.button(
            x + VOLUME - 16,
            y,
            if device.mute { "mute = 1" } else { "mute = 0" },
            device.mute,
            Act::Sound(mute.into()),
        );
        y += 3;
        for (i, d) in list.iter().enumerate() {
            let chosen = Some(i) == at;
            let key = if name == "out" { "sink" } else { "source" };
            let lit = ui.hit(
                x,
                y,
                VOLUME,
                2,
                Act::Sound(format!(
                    "{{\"{key}\":{}}}",
                    serde_json::Value::from(d.name.as_str())
                )),
            );
            ui.text(x, y, if chosen { "->" } else { "  " }, BLOOD);
            ui.text(
                x + 6,
                y,
                &cut(&d.said, VOLUME as usize / 2 - 3),
                if lit {
                    PALE
                } else if chosen {
                    ROSE
                } else {
                    FAINT
                },
            );
            y += 2;
        }
        y += 1;
    }
}
