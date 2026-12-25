//! The session bus. Nothing here waits: a call is sent, and its answer is dealt with when it comes.
use crate::{App, music, notes, tray};
use dbus::Message;
use dbus::arg::{ArgType, Iter};
use dbus::channel::{BusType, Channel};
use dbus::message::MessageType;
use std::collections::{BTreeMap, HashMap};
use std::os::fd::BorrowedFd;
use std::time::Duration;

/// Any value of the bus.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum V {
    #[default]
    None,
    S(String),
    N(f64),
    B(bool),
    L(Vec<V>),
    D(BTreeMap<String, V>),
    Raw(Vec<u8>),
}

static NONE: V = V::None;

impl V {
    pub fn at(&self, key: &str) -> &V {
        if let V::D(d) = self {
            d.get(key).unwrap_or(&NONE)
        } else {
            &NONE
        }
    }
    pub fn nth(&self, i: usize) -> &V {
        self.list().get(i).unwrap_or(&NONE)
    }
    pub fn str(&self) -> &str {
        if let V::S(s) = self { s } else { "" }
    }
    pub fn list(&self) -> &[V] {
        if let V::L(l) = self { l } else { &[] }
    }
    pub fn num(&self) -> Option<f64> {
        if let V::N(n) = self { Some(*n) } else { None }
    }
    pub fn yes(&self) -> bool {
        *self == V::B(true)
    }
}

fn take(i: &mut Iter) -> V {
    match i.arg_type() {
        ArgType::String => i.get::<&str>().map_or(V::None, |s| V::S(s.into())),
        ArgType::ObjectPath => i
            .get::<dbus::Path>()
            .map_or(V::None, |s| V::S(s.to_string())),
        ArgType::Boolean => i.get().map_or(V::None, V::B),
        ArgType::Byte => i.get::<u8>().map_or(V::None, |n| V::N(n.into())),
        ArgType::Int16 => i.get::<i16>().map_or(V::None, |n| V::N(n.into())),
        ArgType::UInt16 => i.get::<u16>().map_or(V::None, |n| V::N(n.into())),
        ArgType::Int32 => i.get::<i32>().map_or(V::None, |n| V::N(n.into())),
        ArgType::UInt32 => i.get::<u32>().map_or(V::None, |n| V::N(n.into())),
        ArgType::Int64 => i.get::<i64>().map_or(V::None, |n| V::N(n as f64)),
        ArgType::UInt64 => i.get::<u64>().map_or(V::None, |n| V::N(n as f64)),
        ArgType::Double => i.get().map_or(V::None, V::N),
        ArgType::Variant => i
            .recurse(ArgType::Variant)
            .map_or(V::None, |mut r| take(&mut r)),
        ArgType::Struct => i
            .recurse(ArgType::Struct)
            .map_or(V::None, |mut r| V::L(rest(&mut r))),
        ArgType::Array => {
            if let Some(bytes) = i.get::<&[u8]>() {
                return V::Raw(bytes.into());
            }
            let Some(mut r) = i.recurse(ArgType::Array) else {
                return V::None;
            };
            if r.arg_type() != ArgType::DictEntry {
                return V::L(rest(&mut r));
            }
            let mut d = BTreeMap::new();
            while let Some(mut e) = r.recurse(ArgType::DictEntry) {
                let key = match take(&mut e) {
                    V::S(s) => s,
                    V::N(n) => n.to_string(),
                    _ => String::new(),
                };
                e.next();
                d.insert(key, take(&mut e));
                if !r.next() {
                    break;
                }
            }
            V::D(d)
        }
        _ => V::None,
    }
}

fn rest(i: &mut Iter) -> Vec<V> {
    let mut all = vec![];
    while i.arg_type() != ArgType::Invalid {
        all.push(take(i));
        if !i.next() {
            break;
        }
    }
    all
}

/// What an answer is about.
pub enum Ask {
    Names,
    Player(String),
    Position(String),
    Item(String),
    Layout(String),
    Profile,
}

pub struct Bus {
    pub link: Channel,
    asked: HashMap<u32, Ask>,
}

pub const DBUS: &str = "org.freedesktop.DBus";
pub const PROPS: &str = "org.freedesktop.DBus.Properties";

pub fn method(to: &str, path: &str, iface: &str, name: &str) -> Option<Message> {
    Message::new_method_call(to, path, iface, name).ok()
}

impl Bus {
    pub fn open(kind: BusType) -> Option<Self> {
        let mut link = Channel::get_private(kind).ok()?;
        link.set_watch_enabled(true);
        Some(Self {
            link,
            asked: HashMap::new(),
        })
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        // SAFETY: the channel owns this socket and outlives the borrow.
        unsafe { BorrowedFd::borrow_raw(self.link.watch().fd) }
    }

    pub fn send(&self, message: Option<Message>) {
        if let Some(m) = message {
            let _ = self.link.send(m);
            self.link.flush();
        }
    }

    pub fn ask(&mut self, about: Ask, message: Option<Message>) {
        if let Some(serial) = message.and_then(|m| self.link.send(m).ok()) {
            self.asked.insert(serial, about);
            self.link.flush();
        }
    }

    pub fn all(&mut self, about: Ask, to: &str, path: &str, iface: &str) {
        self.ask(
            about,
            method(to, path, PROPS, "GetAll").map(|m| m.append1(iface)),
        );
    }

    pub fn follow(&self, rule: &str) {
        self.send(method(DBUS, "/org/freedesktop/DBus", DBUS, "AddMatch").map(|m| m.append1(rule)));
    }

    pub fn unfollow(&self, rule: &str) {
        self.send(
            method(DBUS, "/org/freedesktop/DBus", DBUS, "RemoveMatch").map(|m| m.append1(rule)),
        );
    }

    pub fn own(&self, name: &str) {
        // Queued: whoever has it now hands it over when it leaves.
        self.send(
            method(DBUS, "/org/freedesktop/DBus", DBUS, "RequestName")
                .map(|m| m.append2(name, 0u32)),
        );
    }

    pub fn start(&mut self) {
        for name in [
            "org.freedesktop.Notifications",
            "org.kde.StatusNotifierWatcher",
        ] {
            self.own(name);
        }
        self.follow("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'");
        self.follow("type='signal',interface='org.freedesktop.DBus.Properties',path='/org/mpris/MediaPlayer2'");
        self.follow("type='signal',interface='org.mpris.MediaPlayer2.Player',member='Seeked'");
        self.follow("type='signal',interface='org.kde.StatusNotifierItem'");
        self.ask(
            Ask::Names,
            method(DBUS, "/org/freedesktop/DBus", DBUS, "ListNames"),
        );
    }
}

/// Everything that has arrived.
pub fn read(app: &mut App) {
    if let Some(bus) = &app.bus {
        if bus.link.read_write(Some(Duration::ZERO)).is_err() {
            // The session is ending.
            app.bus = None;
            return;
        }
    }
    // To answer one can bring others in, which the socket then does not tell of any more.
    while let Some(m) = app.bus.as_ref().and_then(|b| b.link.pop_message()) {
        hear(app, &m);
    }
}

fn hear(app: &mut App, m: &Message) {
    let args = rest(&mut m.iter_init());
    let sender = m.sender().map(|s| s.to_string()).unwrap_or_default();
    let (path, member) = (
        m.path().map(|p| p.to_string()).unwrap_or_default(),
        m.member().map(|s| s.to_string()).unwrap_or_default(),
    );
    match m.msg_type() {
        MessageType::MethodReturn | MessageType::Error => {
            let Some(about) = m
                .get_reply_serial()
                .and_then(|s| app.bus.as_mut()?.asked.remove(&s))
            else {
                return;
            };
            if m.msg_type() == MessageType::Error {
                if let Ask::Item(id) = about {
                    tray::gone(app, &id);
                }
                return;
            }
            let first = args.into_iter().next().unwrap_or_default();
            match about {
                Ask::Names => {
                    for name in first.list() {
                        if name.str().starts_with(music::PREFIX) {
                            music::came(app, name.str());
                        }
                    }
                }
                Ask::Player(name) => music::told(app, &name, &first),
                Ask::Position(name) => music::position(app, &name, first.num().unwrap_or(0.0)),
                Ask::Item(id) => tray::told(app, &id, &first),
                Ask::Layout(id) => {
                    let second = rest(&mut m.iter_init())
                        .into_iter()
                        .nth(1)
                        .unwrap_or_default();
                    tray::layout(app, &id, &second);
                }
                Ask::Profile => {}
            }
        }
        MessageType::Signal => match member.as_str() {
            "NameOwnerChanged" => {
                let (name, new) = (
                    // Anybody can send a signal of this name, also an empty one.
                    args.first().map_or("", V::str).to_string(),
                    args.get(2).map_or("", V::str).to_string(),
                );
                if name.starts_with(music::PREFIX) {
                    if new.is_empty() {
                        music::left(app, &name)
                    } else {
                        music::came(app, &name)
                    }
                } else if new.is_empty() {
                    tray::gone(app, &name);
                }
            }
            "PropertiesChanged" => music::changed(app, &sender),
            "Seeked" => music::sought(app, &sender),
            "NewIcon" | "NewStatus" | "NewTitle" | "NewAttentionIcon" | "NewOverlayIcon"
            | "NewIconThemePath" => tray::changed(app, &sender, &path),
            "LayoutUpdated" | "ItemsPropertiesUpdated" => tray::reshaped(app),
            _ => {}
        },
        MessageType::MethodCall => {
            let iface = m.interface().map(|i| i.to_string()).unwrap_or_default();
            let reply = match (path.as_str(), iface.as_str()) {
                ("/org/freedesktop/Notifications", _) => notes::answer(app, m, &member, &args),
                ("/StatusNotifierWatcher", _) => {
                    tray::answer(app, m, &iface, &member, &args, &sender)
                }
                _ => None,
            };
            let reply = reply.unwrap_or_else(|| {
                m.error(
                    &"org.freedesktop.DBus.Error.UnknownMethod".into(),
                    c"no such thing here",
                )
            });
            if !m.get_no_reply()
                && let Some(bus) = &app.bus
            {
                bus.send(Some(reply));
            }
        }
    }
}
