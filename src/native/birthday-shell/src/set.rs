//! The settings: the file they are kept in, read as what it is.
use crate::grid::*;
use crate::keys::Key;
use crate::panel::{SIDE, TOP};
use crate::ui::{Act, Ui, cut};
use crate::{App, desk, theme};
use serde_json::{Value, json};
use std::path::PathBuf;

enum Kind {
    Flag,
    Pick(&'static [&'static str]),
    Count(f64, f64, f64),
    /// Files of this directory of the data of the shell.
    Sound(&'static str),
    Screen,
}
use Kind::*;

pub const PAGES: [&str; 6] = ["look", "wall", "sound", "idle", "misc", "keys"];

/// Page, where it is in the file, what it means, and what it can be.
type Item = (usize, &'static str, &'static str, Kind);
const ITEMS: &[Item] = &[
    (0, "appearance.theme", "", Pick(&theme::THEMES)),
    (
        0,
        "animations.speed",
        "",
        Pick(&["slow", "normal", "fast", "instant"]),
    ),
    (0, "animations.reduceMotion", "", Flag),
    (0, "bar.autoHide", "", Flag),
    (
        0,
        "autoCloseTimer.interval",
        "ms, 0 never",
        Count(0.0, 30000.0, 500.0),
    ),
    (0, "clock.show24Hour", "", Flag),
    (0, "clock.showSeconds", "", Flag),
    (
        0,
        "calendar.weekStart",
        "0 sun, 1 mon",
        Count(0.0, 1.0, 1.0),
    ),
    (1, "realWall.enabled", "drawn, not a picture", Flag),
    (1, "realWall.object", "", Pick(&["ring", "planet", "eye"])),
    (1, "realWall.spin", "", Flag),
    (1, "realWall.inverted", "", Flag),
    (1, "wallpaper.ascii", "", Flag),
    (1, "wallpaper.tint", "", Flag),
    (
        1,
        "wallpaper.fit",
        "video",
        Pick(&["fill", "fit", "stretch"]),
    ),
    (1, "wallpaper.speed", "video", Count(0.25, 2.0, 0.25)),
    (1, "wallpaper.sound", "video", Flag),
    (1, "wallpaper.volume", "video", Count(0.0, 100.0, 5.0)),
    (
        1,
        "wallpaper.pauseWhen",
        "video",
        Pick(&["fullscreen", "never"]),
    ),
    (2, "volume.step", "%", Count(1.0, 10.0, 1.0)),
    (2, "volume.max", "%", Count(100.0, 150.0, 5.0)),
    (2, "notification.enabled", "", Flag),
    (2, "notification.suppressOnFullscreen", "", Flag),
    (
        2,
        "notification.popupTimeout",
        "ms, 0 stays",
        Count(0.0, 30000.0, 1000.0),
    ),
    (2, "notification.sound", "", Sound("sounds")),
    (2, "timer.sound", "", Sound("timer-sounds")),
    (3, "lockTimer.minutes", "", Count(1.0, 30.0, 1.0)),
    (3, "idle.dpmsMinutes", "0 never", Count(0.0, 60.0, 1.0)),
    (3, "idle.suspendMinutes", "0 never", Count(0.0, 120.0, 5.0)),
    (3, "lockScreen.showEvents", "", Flag),
    (4, "display.monitor", "", Screen),
    (4, "screenRecorder.systemAudio", "", Flag),
    (4, "screenRecorder.microphone", "", Flag),
];

/// Those of the open page that do something as things are: a wall that is drawn has no picture to
/// tint, a picture has no speed, and one monitor is no choice.
fn shown(app: &App) -> impl Iterator<Item = &'static Item> {
    let (drawn, video) = (desk::real(app), desk::playing());
    let (page, monitors) = (app.page, app.outputs.len());
    ITEMS.iter().filter(move |i| {
        i.0 == page
            && match i.1.split_once('.') {
                Some(("realWall", "enabled")) => true,
                Some(("realWall", _)) => drawn,
                Some(("wallpaper", "ascii" | "tint")) => !drawn && !video,
                Some(("wallpaper", _)) => !drawn && video,
                Some(("display", _)) => monitors > 1,
                _ => true,
            }
    })
}

pub fn at<'a>(settings: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(settings, |v, k| &v[k])
}

pub fn put(app: &mut App, path: &str, value: Value) {
    let file = theme::config().join("settings.json");
    let mut own = theme::read_json(&file);
    if !own.is_object() {
        // Never over something that could not be read.
        if file.exists() {
            return app.flash("settings.json: EINVAL");
        }
        own = json!({});
    }
    // Nor over a plain value that stands where a group of settings belongs.
    let mut place = &mut own;
    for key in path.split('.') {
        if !place.is_object() && !place.is_null() {
            return app.flash("settings.json: EINVAL");
        }
        place = &mut place[key];
    }
    *place = value;
    if let Ok(text) = serde_json::to_string_pretty(&own) {
        let _ = theme::write(&file, text.as_bytes());
    }
    app.retheme();
    if path.starts_with("wallpaper.") {
        desk::video(app);
    }
}

fn choices(app: &App, kind: &Kind) -> Vec<String> {
    match kind {
        Pick(all) => all.iter().map(|s| s.to_string()).collect(),
        Screen => std::iter::once(String::new())
            .chain(app.outputs.iter().map(|o| o.name.clone()))
            .collect(),
        Sound(dir) => {
            let dir: PathBuf = theme::xdg("XDG_DATA_HOME", ".local/share")
                .join("birthday")
                .join(dir);
            let mut all: Vec<String> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect();
            all.sort();
            all.insert(0, "None".into());
            all
        }
        _ => vec![],
    }
}

/// The value after this one, or before it.
fn turned(app: &App, item: &Item, way: i32) -> Value {
    let now = at(&app.settings, item.1);
    match &item.3 {
        Flag => (now != &json!(true)).into(),
        Count(low, high, step) => {
            // Past its end it begins again, or a click there would do nothing.
            let v = match now.as_f64().unwrap_or(*low) + step * f64::from(way) {
                v if v > *high => *low,
                v if v < *low => *high,
                v => v,
            };
            if step.fract() == 0.0 {
                json!(v.round() as i64)
            } else {
                json!(v)
            }
        }
        kind => {
            let all = choices(app, kind);
            let i = all
                .iter()
                .position(|c| now == c.as_str())
                .map_or(0, |i| (i as i32 + way).rem_euclid(all.len() as i32));
            all[i as usize].clone().into()
        }
    }
}

pub fn lines(app: &App) -> usize {
    if PAGES[app.page] == "keys" {
        13
    } else {
        shown(app).count()
    }
}

pub fn draw(app: &App, ui: &mut Ui) {
    let (x, y, w) = (SIDE, TOP, 116);
    let mut to = ui.text(x, y, "vim ", FAINT);
    for (i, name) in PAGES.iter().enumerate() {
        to = ui.button(to, y, &format!("{name}.c"), app.page == i, Act::Page(i)) + 4;
    }
    let top = y + 4;
    if PAGES[app.page] == "keys" {
        let (shown, keys) = (13usize, &app.binds);
        ui.scroll.total = keys.len();
        ui.scroll.shown = shown;
        ui.scroll.by(0);
        for (i, (key, what)) in keys.iter().skip(ui.scroll.first).take(shown).enumerate() {
            let cy = top + 2 * i as i32;
            ui.text(x, cy, &cut(key, 26), ROSE);
            ui.text(x + 54, cy, &cut(what, 31), FAINT);
        }
        return;
    }
    ui.scroll = Default::default();
    let mut late = vec![];
    for (row, item) in shown(app).enumerate() {
        let cy = top + 2 * row as i32;
        let value = at(&app.settings, item.1);
        // There is nothing to choose from until the user has put it there.
        let none = matches!(item.3, Sound(_)) && choices(app, &item.3).len() < 2;
        let act = Act::Set(item.1, turned(app, item, 1));
        let lit = ui.hit(x, cy, w, 2, act) && late.is_empty();
        let after = ui.line(
            x,
            cy,
            &[(item.1, if lit { PALE } else { PINK }), (" = ", FAINT)],
        );
        let said = match value {
            Value::Bool(b) => i32::from(*b).to_string(),
            Value::String(s) => format!("\"{}\"", cut(s, 22)),
            v => v.to_string(),
        };
        let after = ui.line(after, cy, &[(&said, ROSE), (";", FAINT)]);
        if lit && !none && !matches!(item.3, Flag) {
            late.push((
                x + w - 10,
                cy,
                "--",
                Act::Set(item.1, turned(app, item, -1)),
            ));
            late.push((x + w - 4, cy, "++", Act::Set(item.1, turned(app, item, 1))));
        } else if !item.2.is_empty() || none {
            let note = match item.3 {
                Sound(dir) => format!("// {dir}/ is empty"),
                _ => format!("// {}", item.2),
            };
            ui.text(
                (x + w - 2 * note.len() as i32).max(after + 2),
                cy,
                &note,
                FAINT,
            );
        }
    }
    for (x, y, word, act) in late {
        ui.button(x, y, word, false, act);
    }
}

pub fn key(app: &mut App, key: Key) -> bool {
    let Some(p) = &app.panel else {
        return false;
    };
    let path = p.at.and_then(|i| p.hits.get(i)).and_then(|h| {
        if let Act::Set(path, _) = &h.act {
            Some(*path)
        } else {
            None
        }
    });
    match (
        key,
        path.and_then(|path| ITEMS.iter().find(|i| i.1 == path)),
    ) {
        (Key::Left | Key::Right, Some(item)) => {
            let to = turned(app, item, if key == Key::Left { -1 } else { 1 });
            put(app, item.1, to);
        }
        (Key::Char(c @ '1'..='6'), _) => app.act(Act::Page(c as usize - '1' as usize)),
        _ => return false,
    }
    true
}

/// The keys of the compositor, as the repository exports them.
pub fn binds() -> Vec<(String, String)> {
    let file = theme::scripts().join("../assets/keybinds/lilith.json");
    theme::read_json(&file)
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            (
                b["keys"].as_str().unwrap_or("").into(),
                b["desc"].as_str().unwrap_or("").into(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every one of them has a value when the file does not say.
    #[test]
    fn all_have_a_default() {
        let all: Value = serde_json::from_str(include_str!(
            "../../../config/birthday/shell/settings.default.json"
        ))
        .unwrap();
        for item in ITEMS {
            assert!(!at(&all, item.1).is_null(), "{}", item.1);
        }
    }
}
