//! Notifications: the service that programs speak to, the ones it has kept, and the one on screen.
use crate::bus::V;
use crate::{App, Mode, theme};
use dbus::Message;
use serde_json::{Value, json};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const KEPT: usize = 50;

#[derive(Clone, Default)]
pub struct Note {
    pub id: u32,
    pub key: String,
    pub title: String,
    pub body: String,
    pub app: String,
    entry: String,
    icon: String,
    pub when: u64,
    pub critical: bool,
    quiet: bool,
    resident: bool,
    /// Identifier and label. Gone when its program closes it, or with the session.
    pub actions: Vec<(String, String)>,
    /// What the screen recorder wants opened by a press.
    pub opens: String,
    live: bool,
}

#[derive(Default)]
pub struct Notes {
    pub list: Vec<Note>,
    last: u32,
    read: u64,
    /// The one on the screen, and until when.
    pub up: Option<String>,
    pub until: Option<Instant>,
    chimed: Option<Instant>,
}

pub fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Notes {
    pub fn load(&mut self) {
        self.list = theme::read_json(&theme::state().join("notifications.json"))
            .as_array()
            .into_iter()
            .flatten()
            .map(|n| {
                let text = |k: &str| n[k].as_str().unwrap_or_default().to_string();
                Note {
                    id: 0,
                    key: text("key"),
                    title: text("title"),
                    body: text("message"),
                    app: text("appName"),
                    entry: text("desktopEntry"),
                    icon: text("appIcon"),
                    when: n["timestamp"].as_u64().unwrap_or(0),
                    ..Default::default()
                }
            })
            .collect();
        self.read = millis();
    }

    fn save(&self) {
        let list: Vec<Value> = self.list.iter().map(|n| json!({
            "id": n.id, "key": n.key, "title": n.title, "message": n.body, "timestamp": n.when,
            "desktopEntry": n.entry, "appIcon": n.icon, "appName": n.app, "image": ""
        })).collect();
        let _ = theme::write(
            &theme::state().join("notifications.json"),
            Value::from(list).to_string().as_bytes(),
        );
    }

    pub fn unread(&self) -> usize {
        self.list
            .iter()
            .filter(|n| n.when > self.read && !n.quiet)
            .count()
    }

    pub fn see(&mut self) {
        self.read = millis();
    }

    pub fn get(&self, key: &str) -> Option<&Note> {
        self.list.iter().find(|n| n.key == key)
    }
}

pub fn age(when: u64) -> String {
    let s = millis().saturating_sub(when) / 1000;
    match s {
        0..60 => "now".into(),
        60..3600 => format!("{}m", s / 60),
        3600..86400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86400),
    }
}

/// What it says, without the marks some programs put in it.
fn clean(text: &str) -> String {
    let (mut out, mut inside) = (String::new(), false);
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    // Something that only looked like a mark.
    let out = if inside { text.to_string() } else { out };
    ["&lt;", "&gt;", "&quot;", "&apos;", "&#39;", "&amp;"]
        .iter()
        .zip(["<", ">", "\"", "'", "'", "&"])
        .fold(out, |t, (a, b)| t.replace(a, b))
        .trim()
        .to_string()
}

pub fn answer(app: &mut App, m: &Message, member: &str, args: &[V]) -> Option<Message> {
    Some(match member {
        "GetCapabilities" => m.method_return().append1(vec!["body", "actions", "persistence"]),
        "GetServerInformation" => {
            let reply = m.method_return().append3("Birthday", "Birthday", env!("CARGO_PKG_VERSION"));
            reply.append1("1.2")
        }
        "CloseNotification" => {
            closed(app, args.first()?.num()? as u32, 3);
            m.method_return()
        }
        "Notify" => {
            if args.len() < 8 {
                return None;
            }
            let id = notify(app, args);
            m.method_return().append1(id)
        }
        "Introspect" => m.method_return().append1(
            "<node><interface name='org.freedesktop.Notifications'><method name='Notify'><arg type='s' direction='in'/><arg type='u' direction='in'/>\
             <arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='as' direction='in'/><arg type='a{sv}' direction='in'/>\
             <arg type='i' direction='in'/><arg type='u' direction='out'/></method><method name='CloseNotification'><arg type='u' direction='in'/></method>\
             <method name='GetCapabilities'><arg type='as' direction='out'/></method><method name='GetServerInformation'><arg type='s' direction='out'/>\
             <arg type='s' direction='out'/><arg type='s' direction='out'/><arg type='s' direction='out'/></method>\
             <signal name='NotificationClosed'><arg type='u'/><arg type='u'/></signal><signal name='ActionInvoked'><arg type='u'/><arg type='s'/></signal></interface></node>",
        ),
        _ => return None,
    })
}

fn notify(app: &mut App, args: &[V]) -> u32 {
    let old = args[1].num().unwrap_or(0.0) as u32;
    let (title, body, hints) = (clean(args[3].str()), clean(args[4].str()), &args[6]);
    let id = if old > 0 {
        old
    } else {
        app.notes.last += 1;
        app.notes.last
    };
    app.notes.last = app.notes.last.max(id);
    if title.is_empty() && body.is_empty() {
        return id;
    }
    let from = args[0].str().to_string();
    let actions = args[5]
        .list()
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| (c[0].str().into(), c[1].str().into()))
        .collect();
    let was = app.notes.list.iter().position(|n| n.live && n.id == id);
    let note = Note {
        id,
        key: was.map_or_else(
            || format!("{:x}-{id}", millis()),
            |i| app.notes.list[i].key.clone(),
        ),
        title: if title.is_empty() {
            from.clone()
        } else {
            title
        },
        body,
        app: from,
        entry: hints.at("desktop-entry").str().into(),
        icon: args[2].str().into(),
        when: millis(),
        critical: hints.at("urgency").num() == Some(2.0),
        quiet: hints.at("x-birthday-quiet").yes(),
        resident: hints.at("resident").yes(),
        actions,
        opens: hints.at("x-birthday-open").str().into(),
        live: true,
    };
    if let Some(i) = was {
        app.notes.list.remove(i);
    }
    let (key, critical, quiet) = (note.key.clone(), note.critical, note.quiet);
    app.notes.list.insert(0, note);
    app.notes.list.truncate(KEPT);
    app.notes.save();
    app.redraw_bar();
    if app.is(Mode::Notes) {
        app.notes.see();
        app.reshape();
    }
    let set = &app.settings["notification"];
    let held = app.host.canvas.fullscreen
        && set["suppressOnFullscreen"].as_bool().unwrap_or(false)
        && !critical;
    if quiet || !set["enabled"].as_bool().unwrap_or(true) || held {
        return id;
    }
    let sound = set["sound"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "None" && !s.contains('/'));
    if let Some(sound) = sound
        && app
            .notes
            .chimed
            .is_none_or(|t| t.elapsed() > Duration::from_secs(1))
    {
        app.notes.chimed = Some(Instant::now());
        let file = theme::xdg("XDG_DATA_HOME", ".local/share")
            .join("birthday/sounds")
            .join(sound);
        app.host.play(&file);
    }
    // An open panel is not taken away from the user.
    if app.panel.as_ref().is_none_or(|p| p.mode == Mode::Popup) {
        let ms = set["popupTimeout"].as_u64().unwrap_or(5000);
        app.notes.up = Some(key);
        app.notes.until = (ms > 0).then(|| Instant::now() + Duration::from_millis(ms));
        if app.is(Mode::Popup) {
            app.reshape()
        } else {
            app.open(Mode::Popup)
        }
    }
    id
}

fn tell(app: &App, name: &str, id: u32, then: impl FnOnce(Message) -> Message) {
    if let (Some(bus), true) = (&app.bus, id > 0) {
        bus.send(
            Message::new_signal(
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
                name,
            )
            .ok()
            .map(|m| then(m.append1(id))),
        );
    }
}

/// It stays in the list, but nobody answers for it any more.
fn closed(app: &mut App, id: u32, why: u32) {
    if let Some(n) = app.notes.list.iter_mut().find(|n| n.live && n.id == id) {
        n.live = false;
        n.actions.clear();
        tell(app, "NotificationClosed", id, |m| m.append1(why));
    }
}

pub fn drop(app: &mut App, key: &str) {
    if let Some(id) = app.notes.get(key).map(|n| n.id) {
        closed(app, id, 2);
        app.notes.list.retain(|n| n.key != key);
        app.notes.save();
        app.redraw_bar();
    }
}

pub fn clear(app: &mut App) {
    for key in app
        .notes
        .list
        .iter()
        .map(|n| n.key.clone())
        .collect::<Vec<_>>()
    {
        if let Some(id) = app.notes.get(&key).map(|n| n.id) {
            closed(app, id, 2);
        }
    }
    app.notes.list.clear();
    app.notes.save();
    app.redraw_bar();
}

/// Presses one of its actions, or without a name what a press on it means.
pub fn invoke(app: &mut App, key: &str, action: Option<&str>) {
    let Some(n) = app.notes.get(key).cloned() else {
        return;
    };
    let action = action.map(str::to_string).or(n
        .actions
        .iter()
        .find(|a| a.0 == "default")
        .map(|a| a.0.clone()));
    if !n.opens.is_empty()
        && action
            .as_deref()
            .is_none_or(|a| a == "default" || a == "open")
    {
        app.host.spawn(&format!(
            "exec xdg-open '{}'",
            n.opens.replace('\'', "'\\''")
        ));
    } else if let Some(action) = action {
        tell(app, "ActionInvoked", n.id, |m| m.append1(action));
    }
    if !n.resident {
        drop(app, key);
    }
    app.close();
}
