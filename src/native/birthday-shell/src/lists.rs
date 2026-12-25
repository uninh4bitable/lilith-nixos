//! The panels that are a list of what some command knows: the clipboard, the networks, Bluetooth
//! and the files that the shell makes.
use crate::grid::*;
use crate::host::Job;
use crate::keys::{Key, Mods};
use crate::panel::{LIST, SIDE, TOP};
use crate::ui::{Act, Row, Ui, cut};
use crate::{App, Mode, theme};
use std::path::Path;
use std::process::Command;

/// Of the picture beside a list, in characters.
pub const SIGHT: (usize, usize) = (60, 23);
const WIDE: i32 = LIST + 8;

#[derive(Default)]
pub struct Lists {
    of: Option<Mode>,
    pub rows: Vec<Row>,
    /// The radio of the two that have one.
    power: bool,
    busy: bool,
    error: String,
    /// The network that a password is being typed for.
    asks: Option<Row>,
    /// Which file the picture is of.
    seen: String,
    shades: Vec<u8>,
}

fn sh(script: &str) -> Command {
    let mut c = Command::new("sh");
    c.env("LC_ALL", "C").args(["-c", script, "sh"]);
    c
}

const WIFI: &str = r#"nmcli radio wifi
nmcli -t -f UUID,TYPE connection show | while IFS=: read -r u t; do case $t in *wireless) printf 'S:%s:%s\n' "$u" "$(nmcli -e no -g 802-11-wireless.ssid connection show uuid "$u")";; esac; done
nmcli -e no -t -f IN-USE,SIGNAL,SECURITY,SSID dev wifi list --rescan "$1" | sed 's/^/N:/'"#;
const BLUE: &str = r#"bluetoothctl show | grep -q 'Powered: yes' && echo enabled || echo disabled
for k in Paired Connected ''; do bluetoothctl devices $k | sed "s/^Device/D$k/"; done"#;
// The key is not an argument of any program: those are for everyone to read.
const JOIN: &str = r#"t=$(mktemp) || exit 1; trap 'rm -f "$t"' EXIT
printf '802-11-wireless-security.psk:%s\n' "$BIRTHDAY_WIFI_PSK" > "$t"
if [ -n "$2" ]; then nmcli connection up uuid "$2" passwd-file "$t" 2>&1; exit; fi
nmcli connection show "$1" >/dev/null 2>&1 || nmcli connection add type wifi con-name "$1" ssid "$1" -- wifi-sec.key-mgmt wpa-psk >/dev/null 2>&1
nmcli connection up "$1" passwd-file "$t" 2>&1"#;
const PAIR: &str = r#"before=off; bluetoothctl show | grep -q 'Pairable: yes' && before=on
trap 'bluetoothctl pairable "$before" >/dev/null 2>&1' EXIT
bluetoothctl pairable on >/dev/null; timeout 60 bluetoothctl pair "$1" 2>&1 && bluetoothctl trust "$1" >/dev/null && bluetoothctl connect "$1" 2>&1"#;
const FILES: &str =
    r#"find -L "$1" -maxdepth "$2" -type f ! -name '.*' -printf '%T@\t%s\t%p\n' 2>/dev/null"#;

fn files(dir: &str, deep: &str) -> Command {
    let mut c = sh(FILES);
    c.args([dir, deep]);
    c
}

pub fn open(app: &mut App, mode: Mode) {
    app.lists = Lists {
        of: Some(mode),
        power: true,
        ..Default::default()
    };
    fetch(app, "no");
}

fn fetch(app: &mut App, scan: &str) {
    let scripts = theme::scripts().to_string_lossy().into_owned();
    let mut command = match app.lists.of {
        Some(Mode::Clipboard) => sh("cliphist list"),
        Some(Mode::Wifi) => {
            let mut c = sh(WIFI);
            c.arg(scan);
            c
        }
        Some(Mode::Bluetooth) => sh(BLUE),
        Some(Mode::Shots) => files(&crate::capture::shots().to_string_lossy(), "1"),
        Some(Mode::Recordings) => {
            let mut c = sh(&format!(
                "set -- \"$(python3 -I \"$1/screen-recorder.py\" probe | jq -r .videosDir)\" 1; {FILES}"
            ));
            c.arg(scripts);
            c
        }
        Some(Mode::Wallpaper) => files(
            &theme::xdg("XDG_DATA_HOME", ".local/share")
                .join("birthday/wallpapers")
                .to_string_lossy(),
            "2",
        ),
        _ => return,
    };
    app.lists.busy = true;
    app.host.fetch(Job::List, scan.into(), &mut command);
}

fn size(bytes: u64) -> String {
    if bytes < 1 << 20 {
        format!("{}K", bytes.div_ceil(1 << 10))
    } else {
        format!("{}M", bytes >> 20)
    }
}

const VIDEO: [&str; 5] = ["mp4", "mkv", "webm", "mov", "gif"];
const STILL: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];

fn ends(path: &str, kinds: &[&str]) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, e)| kinds.contains(&e.to_lowercase().as_str()))
}

pub fn heard(app: &mut App, scan: &str, bytes: &[u8]) {
    let (text, lists) = (String::from_utf8_lossy(bytes), &mut app.lists);
    lists.busy = false;
    match lists.of {
        Some(Mode::Clipboard) => {
            lists.rows = text
                .lines()
                .take(400)
                .filter_map(|l| {
                    let (id, what) = l.split_once('\t')?;
                    let picture = what
                        .strip_prefix("[[ binary data ")
                        .and_then(|w| w.strip_suffix(" ]]"))
                        .map(str::to_string);
                    Some(Row {
                        key: id.into(),
                        more: if picture.is_some() {
                            "picture".into()
                        } else {
                            String::new()
                        },
                        note: if picture.is_some() {
                            "(char *)".into()
                        } else {
                            String::new()
                        },
                        text: picture.unwrap_or_else(|| {
                            what.split_whitespace().collect::<Vec<_>>().join(" ")
                        }),
                        on: false,
                    })
                })
                .collect();
        }
        Some(Mode::Wifi) => {
            lists.power = text.lines().next() == Some("enabled");
            let saved: Vec<(&str, &str)> = text
                .lines()
                .filter_map(|l| l.strip_prefix("S:")?.split_once(':'))
                .collect();
            let mut rows: Vec<Row> = vec![];
            for l in text.lines().filter_map(|l| l.strip_prefix("N:")) {
                let p: Vec<&str> = l.splitn(4, ':').collect();
                let [used, signal, security, name] = p[..] else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let uuid = saved.iter().find(|s| s.1 == name).map_or("", |s| s.0);
                let locked = !security.is_empty() && security != "--";
                let row = Row {
                    key: name.into(),
                    text: name.into(),
                    note: format!(
                        "{}{signal:>3}",
                        if !uuid.is_empty() {
                            "saved "
                        } else if locked {
                            "psk "
                        } else {
                            ""
                        }
                    ),
                    more: format!("{uuid}:{}", i32::from(locked)),
                    on: used == "*",
                };
                match rows.iter_mut().find(|r| r.key == name) {
                    // The strongest comes first, but the one in use is the one that counts.
                    Some(old) if row.on => *old = row,
                    Some(_) => {}
                    None => rows.push(row),
                }
            }
            rows.sort_by_key(|r| !r.on);
            lists.rows = rows;
            if scan == "no" && lists.power {
                fetch(app, "yes");
            }
        }
        Some(Mode::Bluetooth) => {
            lists.power = text.lines().next() == Some("enabled");
            let of = |kind: &str| -> Vec<(String, String)> {
                text.lines()
                    .filter_map(|l| l.strip_prefix(kind)?.strip_prefix(' ')?.split_once(' '))
                    .map(|(a, n)| (a.into(), n.into()))
                    .collect()
            };
            let (paired, connected) = (of("DPaired"), of("DConnected"));
            let mut rows: Vec<Row> = of("D")
                .into_iter()
                .filter(|(a, n)| *n != a.replace(':', "-") || paired.iter().any(|p| p.0 == *a))
                .map(|(key, name)| {
                    let (known, on) = (
                        paired.iter().any(|p| p.0 == key),
                        connected.iter().any(|p| p.0 == key),
                    );
                    Row {
                        text: name,
                        note: if on {
                            "connected"
                        } else if known {
                            "paired"
                        } else {
                            ""
                        }
                        .into(),
                        more: if known {
                            "paired".into()
                        } else {
                            String::new()
                        },
                        on,
                        key,
                    }
                })
                .collect();
            rows.sort_by_key(|r| (!r.on, r.more.is_empty()));
            lists.rows = rows;
        }
        Some(mode @ (Mode::Shots | Mode::Recordings | Mode::Wallpaper)) => {
            let mut found: Vec<(f64, u64, String)> = text
                .lines()
                .filter_map(|l| {
                    let mut p = l.splitn(3, '\t');
                    Some((
                        p.next()?.parse().ok()?,
                        p.next()?.parse().ok()?,
                        p.next()?.to_string(),
                    ))
                })
                .filter(|f| match mode {
                    Mode::Shots => ends(&f.2, &STILL),
                    Mode::Recordings => ends(&f.2, &VIDEO[..4]),
                    _ => ends(&f.2, &STILL) || ends(&f.2, &VIDEO),
                })
                .collect();
            if mode == Mode::Wallpaper {
                found.sort_by(|a, b| a.2.cmp(&b.2))
            } else {
                found.sort_by(|a, b| b.0.total_cmp(&a.0))
            }
            let now =
                std::fs::read_to_string(theme::cache().join("wallp/current_wallpaper_path.txt"))
                    .unwrap_or_default();
            lists.rows = found
                .into_iter()
                .map(|(_, bytes, path)| Row {
                    text: Path::new(&path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                    note: size(bytes),
                    on: mode == Mode::Wallpaper && now.trim() == path,
                    more: "picture".into(),
                    key: path,
                })
                .collect();
        }
        _ => {}
    }
    app.reshape();
}

/// How many of the rows are shown at once: as many as there are, up to what the screen takes.
pub fn shown(app: &App, mode: Mode) -> usize {
    let (least, most) = match mode {
        Mode::Clipboard => (3, 13),
        Mode::Wifi | Mode::Bluetooth => (3, 10),
        // The picture beside them.
        _ => (12, 12),
    };
    let least = if app.lists.rows.iter().any(|r| r.more == "picture") {
        12
    } else {
        least
    };
    app.lists.rows.len().clamp(least, most)
}

/// The rows that what is being typed leaves.
fn left(app: &App, query: &str) -> Vec<Row> {
    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    app.lists
        .rows
        .iter()
        .filter(|r| {
            let t = r.text.to_lowercase();
            words.iter().all(|w| t.contains(w))
        })
        .cloned()
        .collect()
}

pub fn draw(app: &App, mode: Mode, ui: &mut Ui) -> Option<String> {
    let (x, y, l) = (SIDE, TOP, &app.lists);
    let typed = matches!(mode, Mode::Clipboard | Mode::Wallpaper);
    let rows = if typed {
        left(app, ui.query)
    } else {
        l.rows.clone()
    };
    let mut at = x;
    let shown = shown(app, mode);
    let (extras, wide): (&[_], i32) = match mode {
        Mode::Clipboard => (&[("rm", "rm")], WIDE),
        Mode::Wifi | Mode::Bluetooth => (&[("rm", "rm")], LIST),
        Mode::Shots | Mode::Recordings => (&[("cp", "cp"), ("rm", "rm")], 78),
        _ => (&[], 78),
    };
    match mode {
        Mode::Clipboard | Mode::Wallpaper => {
            at = ui.line(
                at,
                y,
                &[
                    (
                        if mode == Mode::Clipboard {
                            "paste | grep \""
                        } else {
                            "ls wall | grep \""
                        },
                        FAINT,
                    ),
                    (ui.query, PALE),
                ],
            );
            ui.caret(at, y);
            ui.text(at + 2, y, "\"", FAINT);
        }
        Mode::Wifi | Mode::Bluetooth => {
            at = ui.text(
                at,
                y,
                if mode == Mode::Wifi {
                    "wlan.up = "
                } else {
                    "hci.up = "
                },
                FAINT,
            );
            at = ui.button(
                at,
                y,
                if l.power { "1" } else { "0" },
                true,
                Act::Do("power", String::new()),
            );
            at = ui.text(at, y, ";", FAINT) + 6;
            if l.power {
                ui.button(
                    at,
                    y,
                    if l.busy { "scan..." } else { "scan()" },
                    l.busy,
                    Act::Do("scan", String::new()),
                );
            }
        }
        Mode::Shots => at = ui.text(at, y, "ls -t screenshots/", FAINT),
        _ => at = ui.text(at, y, "ls -t recordings/", FAINT),
    }
    let _ = at;
    let count = format!("/* {} */", rows.len());
    ui.text(x + wide - 2 * count.len() as i32, y, &count, FAINT);
    let body = y + 3;
    let lit = ui.rows(x, body, wide, shown, &rows, "take", extras);
    let end = body + 2 * shown as i32 + 1;
    if rows.is_empty() {
        let said = if l.busy {
            "..."
        } else if !l.power {
            "ENETDOWN"
        } else {
            "NULL"
        };
        ui.text(x + 4, body, said, PINK);
    }
    if let Some(row) = &l.asks {
        let hidden = "*".repeat(ui.query.chars().count());
        let e = ui.line(
            x,
            end,
            &[
                ("psk(\"", FAINT),
                (&cut(&row.text, 18), ROSE),
                ("\") = \"", FAINT),
                (&cut(&hidden, 22), PALE),
            ],
        );
        ui.caret(e, end);
        ui.text(e + 2, end, "\"", FAINT);
    } else if !l.error.is_empty() {
        ui.text(
            x,
            end,
            &cut(&format!("// {}", l.error), wide as usize / 2),
            URGENT,
        );
    }
    // The picture of the one that is lit, or else of the first.
    let sight = matches!(
        mode,
        Mode::Shots | Mode::Recordings | Mode::Wallpaper | Mode::Clipboard
    );
    let of = lit
        .or((!rows.is_empty() && mode != Mode::Clipboard).then_some(0))
        .map(|i| &rows[i])
        .filter(|r| sight && !r.more.is_empty())?;
    if of.key == l.seen && l.shades.len() == SIGHT.0 * SIGHT.1 {
        let px = if mode == Mode::Clipboard {
            x + WIDE - SIGHT.0 as i32
        } else {
            x + wide + 4
        };
        let py = if mode == Mode::Clipboard {
            end - SIGHT.1 as i32 - 1
        } else {
            body
        };
        ui.picture(px, py, SIGHT, &l.shades);
    }
    Some(of.key.clone())
}

/// Asks for a picture of it, unless it is the one there is.
pub fn look(app: &mut App, key: &str) {
    if app.lists.seen == key {
        return;
    }
    app.lists.seen = key.into();
    let from = match app.lists.of {
        Some(Mode::Clipboard) => "cliphist decode \"$1\" | magick -",
        _ if ends(key, &VIDEO) => {
            "ffmpeg -v error -ss 1 -i \"$1\" -frames:v 1 -f image2pipe -c:v pgm - | magick pgm:-"
        }
        _ => "magick \"$1[0]\"",
    };
    // A character is six by nine: the picture keeps its shape, and what is left stays black.
    let (w, h) = SIGHT;
    let mut c = sh(&format!(
        "{from} -background black -alpha remove -colorspace Gray -resize {}x{} -gravity center -extent {}x{} -normalize -resize {w}x{h}! -depth 8 GRAY:-",
        w * 6,
        h * 9,
        w * 6,
        h * 9
    ));
    c.arg(key);
    app.host.fetch(Job::Sight, key.into(), &mut c);
}

pub fn seen(app: &mut App, key: &str, bytes: Vec<u8>) {
    if app.lists.seen == key {
        app.lists.shades = bytes;
        app.touch_quietly();
    }
}

fn change(app: &mut App, what: &str, command: &mut Command) {
    app.lists.busy = true;
    app.lists.error.clear();
    app.host.fetch(Job::Change, what.into(), command);
}

pub fn changed(app: &mut App, what: &str, said: &[u8], ok: bool) {
    let said = String::from_utf8_lossy(said);
    app.lists.busy = false;
    if !ok {
        let low = said.to_lowercase();
        app.lists.error =
            if low.contains("secret") || low.contains("password") || low.contains("psk") {
                "EACCES: wrong password".into()
            } else {
                let last = said
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("failed");
                format!("{what}: {}", last.trim().trim_start_matches("Error: "))
            };
    }
    if app
        .panel
        .as_ref()
        .is_some_and(|p| Some(p.mode) == app.lists.of)
    {
        fetch(
            app,
            if what == "scan" && app.lists.of == Some(Mode::Wifi) {
                "yes"
            } else {
                "again"
            },
        );
        app.touch();
    }
}

pub fn act(app: &mut App, what: &str, key: &str) {
    let Some(mode) = app.lists.of else { return };
    let row = app
        .lists
        .rows
        .iter()
        .find(|r| r.key == key)
        .cloned()
        .unwrap_or_default();
    let quoted = format!("'{}'", key.replace('\'', "'\\''"));
    match (mode, what) {
        (Mode::Clipboard, "take") => {
            // The compositor's child: the copy has to outlive this.
            app.host
                .spawn(&format!("cliphist decode {quoted} | wl-copy"));
            app.close();
        }
        (Mode::Clipboard, "rm") => {
            app.lists.rows.retain(|r| r.key != key);
            change(
                app,
                "rm",
                sh("cliphist list | grep -m1 -P \"^$1\\t\" | cliphist delete 2>&1").arg(key),
            );
        }
        (Mode::Wifi, "power") => {
            let to = if app.lists.power { "off" } else { "on" };
            change(app, "radio", sh("nmcli radio wifi \"$1\" 2>&1").arg(to));
        }
        (Mode::Wifi, "scan") => fetch(app, "yes"),
        (Mode::Wifi, "take") => {
            let (uuid, locked) = row.more.split_once(':').unwrap_or(("", "0"));
            if row.on {
                change(
                    app,
                    "down",
                    sh("nmcli connection down uuid \"$1\" 2>&1").arg(uuid),
                );
            } else if !uuid.is_empty() {
                change(
                    app,
                    "up",
                    sh("nmcli connection up uuid \"$1\" 2>&1").arg(uuid),
                );
            } else if locked == "1" {
                ask(app, row);
            } else {
                change(app, "up", sh("nmcli dev wifi connect \"$1\" 2>&1").arg(key));
            }
        }
        (Mode::Wifi, "rm") => {
            let uuid = row.more.split(':').next().unwrap_or("");
            if !uuid.is_empty() {
                change(
                    app,
                    "rm",
                    sh("nmcli connection delete uuid \"$1\" 2>&1").arg(uuid),
                );
            }
        }
        (Mode::Bluetooth, "power") => {
            let script = if app.lists.power {
                "bluetoothctl power off 2>&1"
            } else {
                "rfkill unblock bluetooth; bluetoothctl power on 2>&1"
            };
            change(app, "power", &mut sh(script));
        }
        (Mode::Bluetooth, "scan") => change(
            app,
            "scan",
            &mut sh("bluetoothctl --timeout 8 scan on 2>&1"),
        ),
        (Mode::Bluetooth, "take") => {
            let script = if row.on {
                "bluetoothctl disconnect \"$1\" 2>&1"
            } else if !row.more.is_empty() {
                "bluetoothctl connect \"$1\" 2>&1"
            } else {
                PAIR
            };
            change(
                app,
                if row.on { "disconnect" } else { "connect" },
                sh(script).arg(key),
            );
        }
        (Mode::Bluetooth, "rm") => {
            change(app, "rm", sh("bluetoothctl remove \"$1\" 2>&1").arg(key))
        }
        (Mode::Shots, "take") => {
            app.host.spawn(&format!("exec imv {quoted}"));
            app.close();
        }
        (Mode::Shots, "cp") => {
            app.host.spawn(&format!("exec wl-copy < {quoted}"));
            app.flash("cp");
        }
        (Mode::Recordings, "take") => {
            app.host.spawn(&format!("exec xdg-open {quoted}"));
            app.close();
        }
        (Mode::Recordings, "cp") => {
            let url = key.bytes().fold("file://".to_string(), |s, b| {
                if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
                    s + &(b as char).to_string()
                } else {
                    s + &format!("%{b:02X}")
                }
            });
            app.host.spawn(&format!(
                "printf '%s\\r\\n' '{url}' | wl-copy --type text/uri-list"
            ));
            app.flash("cp");
        }
        // The bin, not the void: a slip of the finger can be undone.
        (Mode::Shots | Mode::Recordings, "rm") => {
            change(app, "rm", sh("gio trash -- \"$1\" 2>&1").arg(key))
        }
        (Mode::Wallpaper, "take") => {
            app.host.own(&format!("wall {quoted}"));
            app.close();
        }
        _ => {}
    }
}

fn ask(app: &mut App, row: Row) {
    app.lists.asks = Some(row);
    app.lists.error.clear();
    if let Some(p) = &mut app.panel {
        p.query.clear();
    }
}

pub fn key(app: &mut App, key: Key, mods: Mods) -> bool {
    let Some(p) = &mut app.panel else {
        return false;
    };
    let row = p.at.and_then(|i| p.hits.get(i)).and_then(|h| {
        if let Act::Do(_, k) = &h.act {
            Some(k.clone())
        } else {
            None
        }
    });
    if let Some(network) = app.lists.asks.clone() {
        match key {
            Key::Char(c) if !mods.ctrl => p.query.push(c),
            Key::Char('u') => p.query.clear(),
            Key::Backspace => {
                p.query.pop();
            }
            Key::Enter if !p.query.is_empty() => {
                let psk = std::mem::take(&mut p.query);
                app.lists.asks = None;
                let uuid = network.more.split(':').next().unwrap_or("").to_string();
                change(
                    app,
                    "up",
                    sh(JOIN)
                        .env("BIRTHDAY_WIFI_PSK", psk)
                        .args([network.key, uuid]),
                );
            }
            Key::Up | Key::Down => {
                p.query.clear();
                app.lists.asks = None;
                return false;
            }
            _ => {}
        }
        return true;
    }
    let mode = p.mode;
    let typed = matches!(mode, Mode::Clipboard | Mode::Wallpaper);
    match (key, row) {
        (Key::Delete, Some(row)) => act(app, "rm", &row),
        (Key::Char('c'), Some(row)) if mods.ctrl || !typed => act(app, "cp", &row),
        (Key::Char('u'), _) if mods.ctrl && typed => p.query.clear(),
        (Key::Char(c), _) if typed && !mods.ctrl => {
            p.query.push(c);
            (p.at, p.scroll) = (None, Default::default());
        }
        (Key::Backspace, _) if typed => {
            p.query.pop();
            (p.at, p.scroll) = (None, Default::default());
        }
        (Key::Enter, None) if typed => {
            let query = p.query.clone();
            if let Some(first) = left(app, &query).first().map(|r| r.key.clone()) {
                act(app, "take", &first);
            }
        }
        _ => return false,
    }
    true
}
