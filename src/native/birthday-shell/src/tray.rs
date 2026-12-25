//! The programs that keep a mark in the bar, and their menus.
use crate::bus::{Ask, V, method};
use crate::grid::*;
use crate::host::Job;
use crate::letters::DOTS;
use crate::{App, Mode, theme};
use dbus::Message;
use dbus::arg::Variant;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

/// A mark in cells, and in pixels: as high as it is wide.
pub const MARK: (usize, usize) = (6, 4);
const SIDE: usize = MARK.0 * CW;
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
/// The shell has these itself.
const OURS: [&str; 5] = [
    "nm-applet",
    "networkmanager",
    "blueman",
    "bluetooth",
    "fcitx",
];

#[derive(Default)]
pub struct Item {
    /// The name on the bus, and the path.
    pub id: String,
    to: String,
    path: String,
    pub title: String,
    menu: String,
    only_menu: bool,
    quiet: bool,
    ours: bool,
    source: String,
    pub icon: Option<Rc<[Cell]>>,
}

#[derive(Clone, Default, Debug)]
pub struct Entry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub line: bool,
    pub mark: Option<bool>,
    pub below: Vec<Entry>,
}

#[derive(Default)]
pub struct Tray {
    pub items: Vec<Item>,
    pub open: bool,
    /// Whose menu is up, what is in it, and the way down to where it is being read.
    pub owner: String,
    pub menu: Vec<Entry>,
    pub way: Vec<i32>,
    /// What the bus was asked to tell of that menu.
    follows: Option<String>,
}

/// The bus tells when this one leaves.
fn leaving(to: &str) -> String {
    format!("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{to}'")
}

impl Tray {
    pub fn seen(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| !i.ours && !i.quiet)
    }
    pub fn page(&self) -> &[Entry] {
        self.way.iter().fold(&self.menu, |list, id| {
            list.iter().find(|e| e.id == *id).map_or(list, |e| &e.below)
        })
    }
}

pub fn answer(
    app: &mut App,
    m: &Message,
    iface: &str,
    member: &str,
    args: &[V],
    sender: &str,
) -> Option<Message> {
    let names: Vec<String> = app.tray.items.iter().map(|i| i.id.clone()).collect();
    let xml = "<node><interface name='org.kde.StatusNotifierWatcher'><method name='RegisterStatusNotifierItem'><arg type='s' direction='in'/></method>\
        <method name='RegisterStatusNotifierHost'><arg type='s' direction='in'/></method>\
        <property name='RegisteredStatusNotifierItems' type='as' access='read'/><property name='IsStatusNotifierHostRegistered' type='b' access='read'/>\
        <property name='ProtocolVersion' type='i' access='read'/><signal name='StatusNotifierItemRegistered'><arg type='s'/></signal>\
        <signal name='StatusNotifierItemUnregistered'><arg type='s'/></signal><signal name='StatusNotifierHostRegistered'/></interface></node>";
    Some(match (iface, member) {
        (_, "Introspect") => m.method_return().append1(xml),
        (_, "RegisterStatusNotifierItem") => {
            let said = args.first()?.str();
            // Some give a path and mean themselves.
            let (to, path) = if said.starts_with('/') {
                (sender, said)
            } else {
                (said, "/StatusNotifierItem")
            };
            came(app, to, path);
            m.method_return()
        }
        (_, "RegisterStatusNotifierHost") => m.method_return(),
        (_, "Get") => match args.get(1)?.str() {
            "RegisteredStatusNotifierItems" => m.method_return().append1(Variant(names)),
            "IsStatusNotifierHostRegistered" => m.method_return().append1(Variant(true)),
            "ProtocolVersion" => m.method_return().append1(Variant(0i32)),
            _ => return None,
        },
        (_, "GetAll") => {
            let mut all = dbus::arg::PropMap::new();
            all.insert(
                "RegisteredStatusNotifierItems".into(),
                Variant(Box::new(names)),
            );
            all.insert(
                "IsStatusNotifierHostRegistered".into(),
                Variant(Box::new(true)),
            );
            all.insert("ProtocolVersion".into(), Variant(Box::new(0i32)));
            m.method_return().append1(all)
        }
        _ => return None,
    })
}

fn signal(app: &App, name: &str, id: &str) {
    if let Some(bus) = &app.bus {
        bus.send(
            Message::new_signal(
                "/StatusNotifierWatcher",
                "org.kde.StatusNotifierWatcher",
                name,
            )
            .ok()
            .map(|m| m.append1(id)),
        );
    }
}

fn came(app: &mut App, to: &str, path: &str) {
    let id = format!("{to}{path}");
    if !app.tray.items.iter().any(|i| i.id == id) {
        let known = app.tray.items.iter().any(|i| i.to == to);
        app.tray.items.push(Item {
            id: id.clone(),
            to: to.into(),
            path: path.into(),
            quiet: true,
            ..Default::default()
        });
        if let Some(bus) = app.bus.as_ref().filter(|_| !known) {
            bus.follow(&leaving(to));
        }
        signal(app, "StatusNotifierItemRegistered", &id);
    }
    look(app, &id);
}

fn look(app: &mut App, id: &str) {
    if let (Some(i), Some(bus)) = (app.tray.items.iter().find(|i| i.id == id), &mut app.bus) {
        bus.all(Ask::Item(id.into()), &i.to, &i.path, ITEM);
    }
}

pub fn gone(app: &mut App, name: &str) {
    let all: Vec<(String, String)> = app
        .tray
        .items
        .iter()
        .filter(|i| i.to == name || i.id == name)
        .map(|i| (i.id.clone(), i.to.clone()))
        .collect();
    for (id, to) in all {
        app.tray.items.retain(|i| i.id != id);
        if !app.tray.items.iter().any(|i| i.to == to)
            && let Some(bus) = &app.bus
        {
            bus.unfollow(&leaving(&to));
        }
        if app.tray.owner == id && app.is(Mode::Menu) {
            app.close();
        }
        signal(app, "StatusNotifierItemUnregistered", &id);
        app.redraw_bar();
    }
}

/// The sender is the unique name of the connection, which is not always what it registered with.
pub fn changed(app: &mut App, _sender: &str, path: &str) {
    let ids: Vec<String> = app
        .tray
        .items
        .iter()
        .filter(|i| i.path == path)
        .map(|i| i.id.clone())
        .collect();
    for id in ids {
        look(app, &id);
    }
}

pub fn told(app: &mut App, id: &str, v: &V) {
    let Some(at) = app.tray.items.iter().position(|i| i.id == id) else {
        return;
    };
    let item = &mut app.tray.items[at];
    let words = format!("{} {}", v.at("Id").str(), v.at("Title").str()).to_lowercase();
    item.ours = OURS.iter().any(|o| words.contains(o));
    item.title = [v.at("Title").str(), v.at("Id").str()]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or("?")
        .into();
    item.menu = v.at("Menu").str().into();
    item.only_menu = v.at("ItemIsMenu").yes();
    let status = v.at("Status").str();
    item.quiet = status == "Passive";
    let attention = status == "NeedsAttention"
        && !(v.at("AttentionIconName").str().is_empty()
            && v.at("AttentionIconPixmap").list().is_empty());
    let (name, map) = if attention {
        ("AttentionIconName", "AttentionIconPixmap")
    } else {
        ("IconName", "IconPixmap")
    };
    // The smallest that need not be stretched.
    let maps = v.at(map).list().iter().filter_map(|m| {
        let (w, h) = (m.nth(0).num()? as usize, m.nth(1).num()? as usize);
        let V::Raw(bytes) = m.nth(2) else { return None };
        (w > 0 && h > 0 && bytes.len() >= w * h * 4).then_some((w, h, bytes))
    });
    let best = maps.min_by_key(|(w, ..)| if *w >= SIDE { *w } else { 10_000 - w });
    if let Some((w, h, bytes)) = best {
        item.icon = Some(spell(w, h, |i| {
            [
                bytes[i * 4 + 1],
                bytes[i * 4 + 2],
                bytes[i * 4 + 3],
                bytes[i * 4],
            ]
        }));
    } else if let Some(file) = find(v.at(name).str(), v.at("IconThemePath").str()) {
        let source = file.to_string_lossy().into_owned();
        if item.source != source {
            item.source = source.clone();
            let mut read = Command::new("magick");
            read.args(["-background", "none", "-density", "192"])
                .arg(file)
                .args([
                    "-resize",
                    &format!("{SIDE}x{SIDE}"),
                    "-gravity",
                    "center",
                    "-extent",
                    &format!("{SIDE}x{SIDE}"),
                    "-depth",
                    "8",
                    "RGBA:-",
                ]);
            app.host.fetch(Job::Icon, source, &mut read);
        }
    }
    app.redraw_bar();
}

/// An icon file has been read.
pub fn drawn(app: &mut App, source: &str, bytes: &[u8]) {
    if bytes.len() == SIDE * SIDE * 4 {
        let icon = spell(SIDE, SIDE, |i| {
            [
                bytes[i * 4],
                bytes[i * 4 + 1],
                bytes[i * 4 + 2],
                bytes[i * 4 + 3],
            ]
        });
        for item in app.tray.items.iter_mut().filter(|i| i.source == source) {
            item.icon = Some(icon.clone());
        }
        app.redraw_bar();
    }
}

/// Writes a picture (red, green, blue, how much there is of it) in letters: for each cell the one
/// whose dots lie most like what is there.
fn spell(w: usize, h: usize, at: impl Fn(usize) -> [u8; 4]) -> Rc<[Cell]> {
    // How much of it is at each pixel of the mark, and how light that is.
    let seen: Vec<(f32, f32)> = (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            let (x0, y0) = (x * w / SIDE, y * h / SIDE);
            let (x1, y1) = (
                ((x + 1) * w / SIDE).max(x0 + 1),
                ((y + 1) * h / SIDE).max(y0 + 1),
            );
            let (mut there, mut light) = (0.0, 0.0);
            for from in (y0..y1).flat_map(|y| (x0..x1).map(move |x| y * w + x)) {
                let [r, g, b, a] = at(from).map(|v| f32::from(v) / 255.0);
                there += a;
                light += a * (0.30 * r + 0.59 * g + 0.11 * b);
            }
            (
                there / ((x1 - x0) * (y1 - y0)) as f32,
                light / there.max(0.001),
            )
        })
        .collect();
    let solid = seen.iter().filter(|s| s.0 > 0.5).map(|s| s.1);
    let (low, high) = solid.fold((1f32, 0f32), |(a, b), l| (a.min(l), b.max(l)));
    let value = |x: usize, y: usize| {
        let (there, light) = seen[y * SIDE + x];
        // One colour is a shape; of several the dark ones are its hollows.
        there
            * if high - low > 0.15 {
                ((light - low) / (high - low)).clamp(0.0, 1.0).max(0.12)
            } else {
                1.0
            }
    };
    (0..MARK.0 * MARK.1)
        .map(|i| {
            let (col, row) = (i % MARK.0 * CW, i / MARK.0 * CH);
            let v: [[f32; CW]; CH] =
                std::array::from_fn(|y| std::array::from_fn(|x| value(col + x, row + y)));
            let all = v.iter().flatten().sum::<f32>() / (CW * CH) as f32;
            if all < 0.10 {
                return Cell {
                    ground: GROUND,
                    ..Cell::default()
                };
            }
            let like = |g: u8| {
                let (mut sum, mut dots) = (0.0, 0.0);
                for (line, bits) in v.iter().zip(DOTS[g as usize]) {
                    for (x, v) in line.iter().enumerate() {
                        let on = f32::from(bits >> (5 - x) & 1);
                        (sum, dots) = (sum + v * on, dots + on);
                    }
                }
                sum * sum / f32::max(dots, 1.0)
            };
            let glyph = (1..95u8)
                .max_by(|a, b| like(*a).total_cmp(&like(*b)))
                .unwrap_or(0);
            // The tone does what the letter cannot.
            Cell {
                glyph,
                ink: FLESH + (5.0 + all * 8.0).min(11.0) as u8,
                ground: GROUND,
                ..Cell::default()
            }
        })
        .collect()
}

fn find(name: &str, theme_path: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let data = theme::xdg("XDG_DATA_HOME", ".local/share");
    let gtk = std::fs::read_to_string(
        theme::xdg("XDG_CONFIG_HOME", ".config").join("gtk-3.0/settings.ini"),
    )
    .unwrap_or_default();
    let set = gtk.lines().find_map(|l| {
        l.strip_prefix("gtk-icon-theme-name")?
            .split_once('=')
            .map(|v| v.1.trim().to_string())
    });
    let sets: Vec<String> = set
        .into_iter()
        .chain(["hicolor", "Papirus-Dark", "Adwaita", "breeze-dark"].map(String::from))
        .collect();
    let sizes = [
        "22x22", "24x24", "32x32", "48x48", "scalable", "64x64", "128x128", "256x256", "16x16",
        "symbolic",
    ];
    let try_in = |dir: &Path| {
        ["png", "svg"]
            .iter()
            .map(|e| dir.join(format!("{name}.{e}")))
            .find(|p| p.is_file())
    };
    let mut roots = vec![];
    if !theme_path.is_empty() {
        if let Some(found) = try_in(Path::new(theme_path)) {
            return Some(found);
        }
        roots.push(PathBuf::from(theme_path));
    }
    roots.extend([data.join("icons"), "/usr/share/icons".into()]);
    // What only the user installed is in none of these where every profile has a place of its own.
    let shared = std::env::var_os("XDG_DATA_DIRS").unwrap_or_default();
    let shared: Vec<PathBuf> = std::env::split_paths(&shared).collect();
    roots.extend(shared.iter().map(|d| d.join("icons")));
    for root in &roots {
        for set in &sets {
            for size in sizes {
                for kind in ["panel", "status", "apps"] {
                    // Both orders are in use.
                    let found = try_in(&root.join(set).join(size).join(kind)).or_else(|| {
                        try_in(
                            &root
                                .join(set)
                                .join(kind)
                                .join(size.split('x').next().unwrap()),
                        )
                    });
                    if found.is_some() {
                        return found;
                    }
                }
            }
        }
    }
    std::iter::once(PathBuf::from("/usr/share/pixmaps"))
        .chain(shared.iter().map(|d| d.join("pixmaps")))
        .find_map(|d| try_in(&d))
}

/// The menu has gone: what changes in it is nobody's business any more.
pub fn closed(app: &mut App) {
    if let (Some(rule), Some(bus)) = (app.tray.follows.take(), &app.bus) {
        bus.unfollow(&rule);
    }
}

pub fn press(app: &mut App, id: &str, second: bool) {
    let Some(item) = app.tray.items.iter().find(|i| i.id == id) else {
        return;
    };
    if (second || item.only_menu) && !item.menu.is_empty() {
        let (to, menu) = (item.to.clone(), item.menu.clone());
        if app.is(Mode::Menu) && app.tray.owner == id {
            return app.close();
        }
        (app.tray.owner, app.tray.menu, app.tray.way) = (id.into(), vec![], vec![]);
        closed(app);
        if let Some(bus) = &mut app.bus {
            let rule = format!("type='signal',sender='{to}',interface='{MENU}'");
            bus.follow(&rule);
            app.tray.follows = Some(rule);
            bus.send(method(&to, &menu, MENU, "AboutToShow").map(|m| m.append1(0i32)));
        }
        return fetch(app);
    }
    let name = if second { "ContextMenu" } else { "Activate" };
    if let Some(bus) = &app.bus {
        bus.send(
            method(&item.to, &item.path, ITEM, name)
                .map(|m| m.append2(app.screen.0 / 2, app.screen.1)),
        );
    }
}

fn fetch(app: &mut App) {
    let Some(item) = app.tray.items.iter().find(|i| i.id == app.tray.owner) else {
        return;
    };
    if let Some(bus) = &mut app.bus {
        let ask = method(&item.to, &item.menu, MENU, "GetLayout")
            .map(|m| m.append3(0i32, -1i32, Vec::<String>::new()));
        bus.ask(Ask::Layout(item.id.clone()), ask);
    }
}

pub fn reshaped(app: &mut App) {
    if app.is(Mode::Menu) {
        fetch(app);
    }
}

fn entries(node: &V) -> Vec<Entry> {
    node.nth(2)
        .list()
        .iter()
        .map(|n| {
            let p = n.nth(1);
            // One underscore marks a letter; two are one.
            let label = p
                .at("label")
                .str()
                .replace("__", "\u{1}")
                .replace('_', "")
                .replace('\u{1}', "_");
            Entry {
                id: n.nth(0).num().unwrap_or(0.0) as i32,
                label,
                enabled: p.at("enabled") != &V::B(false),
                line: p.at("type").str() == "separator",
                mark: (!p.at("toggle-type").str().is_empty())
                    .then(|| p.at("toggle-state").num() == Some(1.0)),
                below: if p.at("visible") == &V::B(false) {
                    vec![]
                } else {
                    entries(n)
                },
            }
        })
        .zip(node.nth(2).list())
        .filter(|(_, n)| n.nth(1).at("visible") != &V::B(false))
        .map(|e| e.0)
        .collect()
}

pub fn layout(app: &mut App, id: &str, v: &V) {
    if app.tray.owner != id {
        return;
    }
    app.tray.menu = entries(v);
    if app.tray.menu.is_empty() {
        return;
    }
    if app.is(Mode::Menu) {
        app.reshape()
    } else {
        app.open(Mode::Menu)
    }
}

pub fn choose(app: &mut App, entry: i32) {
    let Some(e) = app.tray.page().iter().find(|e| e.id == entry).cloned() else {
        return;
    };
    if !e.enabled || e.line {
        return;
    }
    if !e.below.is_empty() {
        app.tray.way.push(entry);
        return app.reshape();
    }
    if let (Some(item), Some(bus)) = (
        app.tray.items.iter().find(|i| i.id == app.tray.owner),
        &app.bus,
    ) {
        // SAFETY: only reads the clock.
        let now = unsafe { libc::time(std::ptr::null_mut()) } as u32;
        bus.send(
            method(&item.to, &item.menu, MENU, "Event")
                .map(|m| m.append3(entry, "clicked", Variant(0i32)).append1(now)),
        );
    }
    if e.mark.is_none() {
        app.close();
    }
}

pub fn scroll(app: &App, id: &str, steps: i32) {
    if let (Some(item), Some(bus)) = (app.tray.items.iter().find(|i| i.id == id), &app.bus) {
        bus.send(
            method(&item.to, &item.path, ITEM, "Scroll")
                .map(|m| m.append2(steps * 120, "vertical")),
        );
    }
}
