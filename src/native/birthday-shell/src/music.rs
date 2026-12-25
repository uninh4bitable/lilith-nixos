//! What is playing, over MPRIS.
use crate::bus::{Ask, PROPS, V, method};
use crate::grid::{CH, CW, Picture};
use crate::host::Job;
use crate::{App, Mode};
use std::process::Command;
use std::rc::Rc;
use std::time::Instant;

pub const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const FIRST: [&str; 12] = [
    "spotify",
    "spotifyd",
    "mpd",
    "strawberry",
    "rhythmbox",
    "clementine",
    "audacious",
    "vlc",
    "mpv",
    "firefox",
    "chromium",
    "chrome",
];

#[derive(Default, Clone)]
pub struct Player {
    pub name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    track: String,
    art: String,
    /// Seconds.
    pub long: f64,
    at: f64,
    since: Option<Instant>,
}

impl Player {
    pub fn position(&self) -> f64 {
        let gone = self
            .since
            .filter(|_| self.playing)
            .map_or(0.0, |t| t.elapsed().as_secs_f64());
        if self.long > 0.0 {
            (self.at + gone).min(self.long)
        } else {
            self.at + gone
        }
    }
    pub fn short(&self) -> &str {
        self.name[PREFIX.len()..].split('.').next().unwrap_or("")
    }
}

#[derive(Default)]
pub struct Music {
    pub players: Vec<Player>,
    pub chosen: String,
    /// The cover, the one thing that is shown as it is: which one, and how many there have been.
    pub cover: Option<Rc<Picture>>,
    pub turn: u8,
    pub covered: String,
}

/// In cells, which makes it square.
pub const ART: (usize, usize) = (15, 10);

impl Music {
    pub fn now(&self) -> Option<&Player> {
        self.players.iter().find(|p| p.name == self.chosen)
    }
}

pub fn came(app: &mut App, name: &str) {
    if name.contains("plasma-browser-integration") || name.contains("kdeconnect") {
        return;
    }
    if !app.music.players.iter().any(|p| p.name == name) {
        app.music.players.push(Player {
            name: name.into(),
            ..Default::default()
        });
    }
    look(app, name);
}

fn look(app: &mut App, name: &str) {
    if let Some(bus) = &mut app.bus {
        bus.all(Ask::Player(name.into()), name, PATH, PLAYER);
    }
}

pub fn left(app: &mut App, name: &str) {
    app.music.players.retain(|p| p.name != name);
    pick(app);
}

fn pick(app: &mut App) {
    if app.music.now().is_none() {
        let names = &app.music.players;
        let best = FIRST
            .iter()
            .find_map(|f| names.iter().find(|p| p.name.contains(f)))
            .or(names.first());
        app.music.chosen = best.map(|p| p.name.clone()).unwrap_or_default();
    }
    app.touch_quietly();
    app.redraw_bar();
}

pub fn told(app: &mut App, name: &str, v: &V) {
    let Some(p) = app.music.players.iter_mut().find(|p| p.name == name) else {
        return;
    };
    let meta = v.at("Metadata");
    let first = |v: &V| {
        if v.str().is_empty() {
            v.nth(0).str().to_string()
        } else {
            v.str().to_string()
        }
    };
    p.title = meta.at("xesam:title").str().trim().into();
    p.artist = first(meta.at("xesam:artist"));
    p.album = meta.at("xesam:album").str().into();
    p.track = meta.at("mpris:trackid").str().into();
    p.long = meta.at("mpris:length").num().unwrap_or(0.0) / 1e6;
    p.playing = v.at("PlaybackStatus").str() == "Playing";
    p.at = v.at("Position").num().unwrap_or(0.0) / 1e6;
    p.since = Some(Instant::now());
    let url = meta.at("xesam:url").str();
    let video = url
        .split_once("youtu")
        .and_then(|(_, u)| {
            ["v=", ".be/", "embed/", "shorts/"]
                .iter()
                .find_map(|k| u.split_once(k))
        })
        .and_then(|(_, id)| id.get(..11));
    p.art = match video {
        Some(id)
            if id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) =>
        {
            format!("https://img.youtube.com/vi/{id}/hqdefault.jpg")
        }
        _ => meta.at("mpris:artUrl").str().into(),
    };
    pick(app);
    if app.is(Mode::Music) {
        cover(app);
    }
}

/// Nothing is asked for while the panel is shut, but for what the bar and the lock need.
pub fn changed(app: &mut App, _sender: &str) {
    for name in app
        .music
        .players
        .iter()
        .map(|p| p.name.clone())
        .collect::<Vec<_>>()
    {
        look(app, &name);
    }
}

pub fn sought(app: &mut App, _sender: &str) {
    ask_position(app);
}

pub fn ask_position(app: &mut App) {
    let name = app.music.chosen.clone();
    if let (Some(bus), true) = (&mut app.bus, !name.is_empty()) {
        bus.ask(
            Ask::Position(name.clone()),
            method(&name, PATH, PROPS, "Get").map(|m| m.append2(PLAYER, "Position")),
        );
    }
}

pub fn position(app: &mut App, name: &str, micros: f64) {
    if let Some(p) = app.music.players.iter_mut().find(|p| p.name == name) {
        (p.at, p.since) = (micros / 1e6, Some(Instant::now()));
    }
    app.touch_quietly();
}

pub fn cover(app: &mut App) {
    let art = app.music.now().map(|p| p.art.clone()).unwrap_or_default();
    if art == app.music.covered {
        return;
    }
    (app.music.covered, app.music.cover) = (art.clone(), None);
    if !["http://", "https://", "file://", "/"]
        .iter()
        .any(|k| art.starts_with(k))
    {
        return;
    }
    let mut read = Command::new("sh");
    read.args(["-c", r#"src=$1; case $src in http*) curl -sfL --max-time 10 --max-filesize 8388608 -- "$src";; *) f=${src#file://}; cat -- "$(printf '%b' "$(printf %s "$f" | sed 's/%/\\x/g')")";; esac | magick - -resize "$2^" -gravity center -extent "$2" -alpha off -colorspace sRGB -depth 8 BGRA:-"#, "sh", &art, &format!("{}x{}", ART.0 * CW, ART.1 * CH)]);
    app.host.fetch(Job::Cover, art, &mut read);
}

pub fn covered(app: &mut App, art: &str, bytes: Vec<u8>) {
    if art == app.music.covered && bytes.len() == ART.0 * CW * ART.1 * CH * 4 {
        let pixel = |b: &[u8]| 0xFF00_0000 | u32::from_le_bytes([b[0], b[1], b[2], 0]);
        app.music.turn = app.music.turn.wrapping_add(1);
        app.music.cover = Some(Rc::new(Picture {
            wide: ART.0,
            pixels: bytes.chunks_exact(4).map(pixel).collect(),
        }));
        app.touch_quietly();
    }
}

pub fn control(app: &mut App, action: &str) {
    if let (Some(bus), Some(p)) = (&app.bus, app.music.now()) {
        bus.send(method(&p.name, PATH, PLAYER, action));
    }
}

pub fn seek(app: &mut App, part: f32) {
    if let (Some(bus), Some(p)) = (&app.bus, app.music.now())
        && p.long > 0.0
    {
        let to = f64::from(part.clamp(0.0, 1.0)) * p.long;
        let message = if p.track.is_empty() {
            method(&p.name, PATH, PLAYER, "Seek")
                .map(|m| m.append1(((to - p.position()) * 1e6) as i64))
        } else {
            method(&p.name, PATH, PLAYER, "SetPosition")
                .map(|m| m.append2(dbus::Path::from(p.track.clone()), (to * 1e6) as i64))
        };
        bus.send(message);
    }
    ask_position(app);
}
