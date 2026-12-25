//! Birthday: the bar and the panels of the desktop. One thread, one poll, no toolkit and no GPU:
//! everything is a grid of characters (grid.rs) in shared memory, and it sleeps until something
//! that it shows changes.
//!
//!     birthday-shell                          the shell
//!     birthday-shell call TARGET FUNCTION …   asks the one that runs, and prints its answer
//!     birthday-shell secure [--instant|…]     locks, and comes back once it is so (guard.rs)
//!     birthday-shell guard, lock              what it starts: who watches the lock screen, and that
//!     birthday-shell unlock DIR SERVICE       asks PAM, for the lock screen
//!     birthday-shell wall [FILE]              shows a wallpaper, or again the one of the settings
//!     birthday-shell shot region|window|screen, volume up|down      what the keys of these do
mod apps;
mod bar;
mod body;
mod bus;
mod capture;
mod days;
mod desk;
mod flesh;
mod grid;
mod guard;
mod host;
mod ipc;
mod keys;
mod letters;
mod light;
mod lists;
mod lock;
mod music;
mod notes;
mod pam;
mod panel;
mod set;
mod sheet;
mod sound;
mod swarm;
mod theme;
mod timer;
mod tray;
mod ui;
mod wall;

use body::{Body, Manner};
use grid::{Cell, GROUND, Grid, Palette};
use host::{Host, Job, Task};
use keys::{Key, Keys};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde_json::Value;
use sheet::Sheet;
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, Instant};
use ui::{Act, Hit, Ui};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::WlCompositor,
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_pointer::{self, WlPointer},
    wl_region::WlRegion,
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_surface::{self, WlSurface},
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Between two frames: at least; while the pointer moves on it; and while it only crawls, which is as
/// often as the eye on the wall takes a step. To the compositor a frame costs the same however little
/// is new in it, so what counts is how many there are.
const RUSH: Duration = Duration::from_millis(4);
/// A monitor whose frames are shorter than this is a fast one.
const FAST: Duration = Duration::from_millis(10);
const NEAR: Duration = Duration::from_millis(42);
const PACE: Duration = Duration::from_millis(66);
/// How long the pointer has to lie still for that.
const STILL: Duration = Duration::from_millis(700);
/// The keyboard may still be on its way to a panel that is younger.
const OPENING: Duration = Duration::from_millis(420);
/// How long a bar that hides stays once nobody is at it.
const LINGER: Duration = Duration::from_millis(900);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Launcher,
    Volume,
    Menu,
    Popup,
    Notes,
    Music,
    Clipboard,
    Wifi,
    Bluetooth,
    Shots,
    Recordings,
    Wallpaper,
    Timer,
    Recorder,
    Shot,
    Brightness,
    Display,
    Power,
    Settings,
    Calendar,
    Clock,
}

/// What the keys and the scripts call them.
const MODES: [(&str, Mode); 21] = [
    ("launcher", Mode::Launcher),
    ("volume", Mode::Volume),
    ("tray-menu", Mode::Menu),
    ("notification-popup", Mode::Popup),
    ("notification", Mode::Notes),
    ("music", Mode::Music),
    ("clipboard", Mode::Clipboard),
    ("wifi", Mode::Wifi),
    ("bluetooth", Mode::Bluetooth),
    ("screenshot-gallery", Mode::Shots),
    ("recordings", Mode::Recordings),
    ("wallpaper", Mode::Wallpaper),
    ("timer", Mode::Timer),
    ("screen-recorder", Mode::Recorder),
    ("screenshot-menu", Mode::Shot),
    ("brightness", Mode::Brightness),
    ("display", Mode::Display),
    ("power-profile", Mode::Power),
    ("settings", Mode::Settings),
    ("calendar", Mode::Calendar),
    ("clock", Mode::Clock),
];

impl Mode {
    pub fn named(name: &str) -> Option<Self> {
        // These two only come up by themselves.
        MODES
            .iter()
            .find(|m| m.0 == name && !matches!(m.1, Mode::Menu | Mode::Popup))
            .map(|m| m.1)
    }
    pub fn name(self) -> &'static str {
        MODES.iter().find(|m| m.1 == self).map_or("", |m| m.0)
    }
    /// Those that are left open to be read or written in: nothing but the user closes them.
    fn stays(self) -> bool {
        matches!(self, Mode::Settings | Mode::Calendar | Mode::Clock)
    }
    fn typed(self) -> bool {
        !matches!(self, Mode::Popup | Mode::Clock)
    }
    /// How the body turns into it: a player of music is not told like a page of settings.
    fn manner(self) -> Manner {
        match self {
            Mode::Launcher
            | Mode::Settings
            | Mode::Calendar
            | Mode::Display
            | Mode::Shots
            | Mode::Recordings
            | Mode::Wallpaper => Manner::Unfold,
            Mode::Clipboard | Mode::Wifi | Mode::Bluetooth | Mode::Notes => Manner::Climb,
            Mode::Popup | Mode::Menu => Manner::Boil,
            _ => Manner::Clench,
        }
    }
}

/// What the body says in the place of the bar.
pub struct Panel {
    pub mode: Mode,
    pub grid: Grid,
    /// It has to be written again, and when it last was.
    stale: bool,
    written: Instant,
    pub born: Instant,
    pub hits: Vec<Hit>,
    pub at: Option<usize>,
    pub query: String,
    pub scroll: ui::Scroll,
    pub touched: Instant,
}

/// What the pointer is on, and where on that, in characters.
pub enum Spot {
    Line((i32, i32)),
    Panel((i32, i32)),
}

pub struct Monitor {
    /// In the registry.
    number: u32,
    pub name: String,
    output: WlOutput,
    size: (i32, i32),
    /// How long it shows a frame.
    period: Duration,
}

pub struct App {
    qh: QueueHandle<App>,
    compositor: WlCompositor,
    shm: WlShm,
    layers: ZwlrLayerShellV1,
    shapes: Option<WpCursorShapeManagerV1>,
    /// The monitors, and the one that the bar is on, whose size and period count.
    pub outputs: Vec<Monitor>,
    home: Option<WlOutput>,
    pub screen: (i32, i32),
    keys: Keys,
    pointer: Option<WlPointer>,
    shape: Option<WpCursorShapeDeviceV1>,
    keyboard: Option<WlKeyboard>,
    /// Which surface the pointer is on, where, and the serial it came with.
    under: Option<WlSurface>,
    pub mouse: (f64, f64),
    wheel: f64,
    /// The gauge that the button went down on, until it comes up.
    drag: Option<Hit>,
    /// The key that is down, and when it repeats.
    held: Option<(u32, Instant)>,
    repeat: (Duration, Duration),

    pub inks: Palette,
    repaint: bool,
    pub settings: Value,
    /// The one surface there is, and the one body on it.
    pub bar: Option<Sheet>,
    pub bar_hits: Vec<Hit>,
    body: Option<Body>,
    /// The words of the bar, and where the body has its words just now: these, or those of the panel.
    line: Grid,
    /// How far that was to be read in the last frame, and whether anybody has told it anything since.
    told: f32,
    heard: bool,
    words_at: (usize, usize),
    /// What the compositor was last told: where the pointer counts, and whether it is a panel.
    mouth: Option<[i32; 4]>,
    raised: Option<bool>,
    typed: bool,
    /// Said in the bar for a moment, in the place of the coordinates.
    pub note: Option<(String, Instant)>,
    /// When the bar goes under the edge, if it is one that hides, and whether it is there.
    tuck: Option<Instant>,
    tucked: bool,
    pub panel: Option<Panel>,
    /// The clock of everything that moves, in seconds, and how fast it runs. At 0 nothing moves.
    clock: f32,
    tempo: f32,
    stepped: Instant,
    /// When the last frame was to be drawn, and how long the monitor shows one.
    slot: Instant,
    period: Duration,
    /// When the pointer last went from one character to another.
    moved: Instant,
    /// The next second of a recording, and when to tell the programs of the new colours.
    second: Instant,
    export: Option<Instant>,

    pub host: Host,
    pub apps: apps::Apps,
    pub sound: sound::Sound,
    pub bus: Option<bus::Bus>,
    pub tray: tray::Tray,
    pub notes: notes::Notes,
    pub music: music::Music,
    pub lists: lists::Lists,
    pub timer: timer::Timer,
    pub capture: capture::Capture,
    pub light: light::Light,
    pub days: days::Days,
    /// The page of the settings, and the keys to list.
    pub page: usize,
    pub binds: Vec<(String, String)>,
    /// What the rest of the desktop was last told (desk.rs).
    pub exported: String,
    pub cursor: [String; 2],
    pub asked_wall: String,
    pub asked_pace: String,
    pub held_video: bool,
}

/// How far from the edge the pointer calls a hidden bar, and how much of the screen the bar has for
/// its own. It bulges a little beyond that.
const EDGE: i32 = 6;
const BAR: i32 = (body::BAR * grid::CH) as i32 - 4;

impl App {
    pub fn motion(&self) -> bool {
        self.tempo > 0.0
    }

    fn sheet(&self, name: &str, (w, h): (usize, usize)) -> Sheet {
        let surface = self.compositor.create_surface(&self.qh, ());
        let layer = self.layers.get_layer_surface(
            &surface,
            self.home.as_ref(),
            Layer::Top,
            name.into(),
            &self.qh,
            (),
        );
        layer.set_size((w * grid::CW) as u32, (h * grid::CH) as u32);
        layer.set_anchor(Anchor::Bottom);
        Sheet::new(surface, layer, w, h)
    }

    fn hides(&self) -> bool {
        self.settings["bar"]["autoHide"] == true
    }

    /// The surface has gone, or goes, with all that was on it. The next one starts with nothing told.
    fn unseat(&mut self) {
        if self.panel.is_some() {
            self.leave();
        }
        (self.bar, self.panel, self.body, self.home) = (None, None, None, None);
        (self.mouth, self.raised, self.typed, self.drag) = (None, None, false, None);
    }

    /// The bar, on the monitor that the settings name or else on the first.
    fn raise(&mut self) {
        let want = self.settings["display"]["monitor"].as_str().unwrap_or("");
        let home = self
            .outputs
            .iter()
            .find(|o| !want.is_empty() && o.name == want)
            .or(self.outputs.first());
        let Some(home) =
            home.filter(|h| self.bar.is_none() || Some(&h.output) != self.home.as_ref())
        else {
            return;
        };
        let (home, screen, period) = (home.output.clone(), home.size, home.period);
        self.unseat();
        (self.home, self.screen, self.period) = (Some(home), screen, period);
        let bar = self.sheet("birthday-bar", (100, body::BAR));
        bar.layer
            .set_exclusive_zone(if self.hides() { 0 } else { BAR });
        bar.surface.commit();
        self.bar = Some(bar);
        self.tucked = false;
        self.tuck = self.hides().then(|| Instant::now() + LINGER);
    }

    /// Sends the bar under the edge, or calls it back.
    fn hide(&mut self, under: bool) {
        let hides = self.hides();
        if let Some(b) = &self.bar {
            b.layer.set_exclusive_zone(if hides { 0 } else { BAR });
        }
        if let Some(b) = self.body.as_mut().filter(|_| self.tucked != under) {
            b.hide(under);
        }
        self.tucked = under;
        self.tuck = (hides && !under).then(|| Instant::now() + LINGER);
        self.redraw_bar();
    }

    /// Has the bar up for something that goes on in its flesh, for so many seconds, even if it was
    /// hidden. None if nobody would see it there.
    fn summon(&mut self, output: &str, long: f32) -> Option<&mut Body> {
        let here = |o: &Monitor| Some(&o.output) == self.home.as_ref() && o.name == output;
        if !self.motion()
            || self.panel.is_some()
            || self.host.canvas.covers()
            || !self.outputs.iter().any(here)
        {
            return None;
        }
        if self.tucked {
            self.hide(false);
        }
        if self.hides() {
            let end = Instant::now() + Duration::from_secs_f32(long);
            self.tuck = Some(self.tuck.map_or(end, |t| t.max(end)));
        }
        self.redraw_bar();
        self.body.as_mut()
    }

    /// A window comes out of the bar, or goes into it. The bar is there for no longer than that takes.
    pub fn labour(&mut self, output: &str, opens: bool, long: f32, size: f32, side: f32) {
        if opens && self.body.as_ref().is_some_and(Body::carries) {
            // What it was up for is there.
            self.tuck = None;
        }
        if let Some(b) = self.summon(output, long) {
            b.labour(opens, long, size, side);
        }
    }

    /// A program was started. Until its window is there, the bar carries it: so one sees that it was
    /// heard, however long that takes.
    pub fn expect(&mut self, output: &str) {
        if let Some(b) = self.summon(output, body::TERM) {
            b.expect();
        }
    }

    pub fn is(&self, mode: Mode) -> bool {
        self.panel.as_ref().is_some_and(|p| p.mode == mode)
    }

    pub fn redraw_bar(&mut self) {
        if let Some(b) = &mut self.bar {
            b.dirty = true;
        }
    }

    /// Says something in the bar, for as long as it takes to read.
    pub fn flash(&mut self, text: &str) {
        self.note = Some((text.into(), Instant::now() + Duration::from_millis(1400)));
        if self.tucked {
            self.hide(false);
        }
        self.redraw_bar();
    }

    /// What the pointer is on. The flesh around the words counts as well.
    pub fn spot(&self) -> Option<Spot> {
        let b = self.bar.as_ref()?;
        if self.under.as_ref() != Some(&b.surface) {
            return None;
        }
        let at = (
            (self.mouse.0 / grid::CW as f64) as i32 - self.words_at.0 as i32,
            (self.mouse.1 / grid::CH as f64) as i32 - self.words_at.1 as i32,
        );
        Some(if self.panel.is_some() {
            Spot::Panel(at)
        } else {
            Spot::Line(at)
        })
    }

    fn on_panel(&self) -> bool {
        matches!(self.spot(), Some(Spot::Panel(_)))
    }

    /// Gives the body the shape that its words need now. `said` is what it swallows for them; without
    /// it they are the same words, and there have only become more of them.
    fn mould(&mut self, said: Option<Grid>) {
        let long = bar::Line::new(self).width();
        let still = !self.motion();
        let Some(b) = &mut self.body else { return };
        match &self.panel {
            Some(p) => b.open(p.grid.w, p.grid.h, p.mode.manner(), said),
            None => b.close(long, said),
        }
        if still {
            b.settle();
        }
        self.redraw_bar();
    }

    /// Takes the words that stand there: those of the panel, that is closed with it, or the bar's.
    fn swallow(&mut self) -> Grid {
        match self.panel.take() {
            Some(p) => p.grid,
            None => std::mem::replace(&mut self.line, Grid::new(0, 0)),
        }
    }

    /// The open panel has something else to say, and may need another size for it.
    pub fn reshape(&mut self) {
        let Some(mode) = self.panel.as_ref().map(|p| p.mode) else {
            return;
        };
        let (w, h) = room(self, mode);
        let Some(p) = &mut self.panel else { return };
        p.stale = true;
        if (w, h) != (p.grid.w, p.grid.h) {
            p.grid = Grid::new(w, h);
            (p.at, p.scroll) = (None, Default::default());
            self.mould(None);
        }
        self.redraw_bar();
    }

    /// What a helper had to say, once it was through.
    pub fn done(&mut self, job: Job, about: &str, bytes: Vec<u8>, ok: bool) {
        match job {
            Job::Icon => tray::drawn(self, about, &bytes),
            Job::Cover => music::covered(self, about, bytes),
            Job::List => lists::heard(self, about, &bytes),
            Job::Sight => lists::seen(self, about, bytes),
            Job::Change => lists::changed(self, about, &bytes, ok),
            Job::Probe => capture::probed(self, &bytes),
            Job::Power => light::powered(self, about, &bytes, ok),
            Job::Days => days::told(self, about, &bytes),
            Job::Light => light::send(self),
            _ => {}
        }
    }

    /// The panel has gone, or is going: nothing is kept or followed for it.
    fn leave(&mut self) {
        if self.host.has(Job::Cover) {
            // It did not get here, and is wanted again the next time.
            self.music.covered.clear();
        }
        for job in [Job::Sound, Job::List, Job::Sight, Job::Cover] {
            self.host.stop(job);
        }
        self.host.follow_screen(false);
        self.lists = Default::default();
        if self.panel.as_ref().is_some_and(|p| p.mode == Mode::Popup) {
            (self.notes.up, self.notes.until) = (None, None);
        }
        if self.is(Mode::Menu) {
            tray::closed(self);
        }
    }

    pub fn toggle(&mut self, mode: Mode) {
        match &self.panel {
            Some(p) if p.mode == mode => self.close(),
            _ => self.open(mode),
        }
    }

    pub fn open(&mut self, mode: Mode) {
        if let Some(p) = &mut self.panel
            && p.mode == mode
        {
            p.touched = Instant::now();
            return;
        }
        // No picture shows while the wall is drawn: what there is to choose is on this page.
        let mode = if mode == Mode::Wallpaper && desk::real(self) {
            self.page = set::PAGES.iter().position(|p| *p == "wall").unwrap_or(0);
            Mode::Settings
        } else {
            mode
        };
        // A popup says which note it is for before it opens.
        let up = (self.notes.up.take(), self.notes.until.take());
        self.leave();
        let said = self.swallow();
        match mode {
            Mode::Launcher => self.apps.refresh(),
            Mode::Volume => self.sound.listen(&mut self.host),
            Mode::Popup => (self.notes.up, self.notes.until) = up,
            Mode::Notes => self.notes.see(),
            Mode::Music => {
                music::cover(self);
                music::ask_position(self);
            }
            Mode::Recorder => capture::open(self),
            Mode::Brightness => light::open(self),
            Mode::Display => self.host.follow_screen(true),
            Mode::Power => light::power(self, ""),
            Mode::Settings => self.binds = set::binds(),
            Mode::Calendar => days::open(self),
            Mode::Menu | Mode::Timer | Mode::Shot | Mode::Clock => {}
            _ => lists::open(self, mode),
        }
        if self.tucked {
            self.hide(false);
        }
        let (w, h) = room(self, mode);
        let now = Instant::now();
        self.panel = Some(Panel {
            mode,
            grid: Grid::new(w, h),
            stale: true,
            written: now,
            born: now,
            hits: vec![],
            at: None,
            query: String::new(),
            scroll: Default::default(),
            touched: now,
        });
        self.mould(Some(said));
    }

    pub fn close(&mut self) {
        if self.panel.is_none() {
            return;
        }
        self.leave();
        let said = self.swallow();
        self.mould(Some(said));
        self.tuck = self.hides().then(|| Instant::now() + LINGER);
    }

    /// Closes it at once, for what cannot wait for it.
    pub fn vanish(&mut self) {
        self.close();
        if let Some(b) = &mut self.body {
            b.settle();
        }
        self.draw();
    }

    /// Something it shows changed, but the user did nothing.
    pub fn touch_quietly(&mut self) {
        if let Some(p) = &mut self.panel {
            p.stale = true;
            self.redraw_bar();
        }
    }

    pub fn touch(&mut self) {
        if let Some(p) = &mut self.panel {
            p.touched = Instant::now();
        }
        self.touch_quietly();
    }

    /// Writes what the panel says. Which picture it needs for that, if there is one.
    fn write(&mut self, told: f32) -> Option<String> {
        let mouse = match self.spot() {
            Some(Spot::Panel(at)) => Some(at),
            _ => None,
        };
        let mut p = self.panel.take()?;
        let time = self.clock;
        p.grid.wipe(Cell {
            ground: GROUND,
            ..Cell::default()
        });
        let mut hits = std::mem::take(&mut p.hits);
        hits.clear();
        let mut ui = Ui {
            grid: &mut p.grid,
            hits,
            mouse,
            at: p.at,
            query: &p.query,
            scroll: p.scroll,
            time,
            paper: theme::bright(&self.inks),
        };
        let wants = panel::draw(self, p.mode, &mut ui);
        (p.hits, p.scroll) = (ui.hits, ui.scroll);
        ui::decode(&mut p.grid, told, time);
        if p.at.is_some_and(|i| i >= p.hits.len()) {
            p.at = None;
        }
        (p.stale, p.written) = (false, Instant::now());
        self.panel = Some(p);
        wants
    }

    fn draw(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.stepped).as_secs_f32().min(0.1) * self.tempo;
        self.stepped = now;
        let slot = self.slot + self.period * 2;
        self.slot = if now >= slot && now < slot + self.period {
            slot
        } else {
            now
        };
        self.clock += dt;
        let time = self.clock;
        let mut wants = None;
        if let Some(p) = &self.panel
            && (p.stale || self.motion() && now >= p.written + self.pace())
        {
            wants = self.write(self.body.as_ref().map_or(1.0, Body::told));
        }
        // What the bar says is written again when something of it changed, or is still being scrambled.
        // The rest of the time only what it lies in moves.
        let told = self.body.as_ref().map_or(0.0, Body::told);
        let stale = self.body.as_ref().is_none_or(Body::bar)
            && (told.min(self.told) < 1.0
                || self.line.w == 0
                || self.repaint
                || self.heard
                || self.bar.as_ref().is_some_and(|b| b.dirty));
        let line = stale.then(|| bar::Line::new(self));
        let long = line.as_ref().map_or(self.line.w, bar::Line::width);
        let body = match &mut self.body {
            Some(b) => {
                if b.bar() {
                    // It has more to say, or less.
                    b.close(long, None);
                }
                b
            }
            none => none.insert(Body::new(
                long,
                now.elapsed().as_nanos() as u32 ^ std::process::id(),
            )),
        };
        let (cpu, ram) = self.host.usage;
        body.senses(cpu as f32 / 100.0, ram as f32 / 100.0);
        if self.tempo > 0.0 {
            body.step(dt, time);
        } else {
            body.settle();
        }
        let (bar, told) = (body.bar(), body.told());
        (self.told, self.heard) = (told, false);
        if let (true, Some(line)) = (bar, line) {
            let mouse = match self.spot() {
                Some(Spot::Line(at)) => Some(at),
                _ => None,
            };
            if long != self.line.w {
                self.line = Grid::new(long, bar::HIGH);
            }
            self.line.wipe(Cell::default());
            self.bar_hits = line.draw(&mut self.line, mouse);
            ui::decode(&mut self.line, told, time);
        }
        let (Some(mut sheet), Some(body)) = (self.bar.take(), &mut self.body) else {
            return;
        };
        // The surface gets its new size together with what is on it: nothing jumps.
        let (w, h) = body.room();
        if (w, h) != (sheet.grid.w, sheet.grid.h) {
            sheet.resize(w, h);
            sheet
                .layer
                .set_size((w * grid::CW) as u32, (h * grid::CH) as u32);
        }
        self.words_at = body.words(w, h);
        body.paper = theme::bright(&self.inks);
        body.near = (self.tempo > 0.0 && self.under.as_ref() == Some(&sheet.surface)).then(|| {
            (
                self.mouse.0 as f32 - (w * grid::CW) as f32 / 2.0,
                (h * grid::CH) as f32 - self.mouse.1 as f32,
            )
        });
        let words = self.panel.as_ref().map_or(&self.line, |p| &p.grid);
        body.draw(&mut sheet.grid, words, time);
        if let Some(cover) = &self.music.cover {
            sheet.picture = cover.clone();
        }
        self.tell(&sheet);
        sheet.calm = self.motion() && self.body.as_ref().is_some_and(|b| !b.moving());
        if sheet.show(&self.shm, &self.qh, &self.inks, self.repaint) {
            self.repaint = false;
        }
        self.bar = Some(sheet);
        if let Some(file) = wants {
            lists::look(self, &file);
        }
    }

    /// Whether it has to lie over everything: a panel, or what is left of one.
    fn over(&self) -> bool {
        self.panel.is_some()
            || self.raised == Some(true) && self.body.as_ref().is_some_and(Body::moving)
    }

    /// Tells the compositor what the surface is just now. It goes out with the frame.
    fn tell(&mut self, sheet: &Sheet) {
        let over = self.over();
        if self.raised != Some(over) {
            self.raised = Some(over);
            sheet
                .layer
                .set_layer(if over { Layer::Overlay } else { Layer::Top });
        }
        let typed = self.panel.as_ref().is_some_and(|p| p.mode.typed());
        if self.typed != typed {
            self.typed = typed;
            sheet.layer.set_keyboard_interactivity(if typed {
                KeyboardInteractivity::OnDemand
            } else {
                KeyboardInteractivity::None
            });
        }
        // What only reaches out is not in anybody's way, and of a hidden bar there is only the edge.
        let (cw, ch) = (grid::CW as i32, grid::CH as i32);
        let (w, h) = (sheet.grid.w as i32 * cw, sheet.grid.h as i32 * ch);
        let (bw, bh) = self.body.as_ref().map_or((0, 0), Body::size);
        let (bw, bh) = (bw as i32 * cw, bh as i32 * ch);
        let high = if self.tucked { EDGE } else { bh };
        let mouth = [(w - bw) / 2, h - high, bw, high];
        if self.mouth != Some(mouth) {
            self.mouth = Some(mouth);
            let region = self.compositor.create_region(&self.qh, ());
            region.add(mouth[0], mouth[1], mouth[2], mouth[3]);
            sheet.surface.set_input_region(Some(&region));
            region.destroy();
        }
    }

    /// How long the body waits for its next frame while it crawls.
    fn pace(&self) -> Duration {
        let fresh = self.body.as_ref().is_some_and(Body::fresh);
        if fresh || self.under.is_some() && self.moved.elapsed() < STILL {
            NEAR
        } else {
            PACE
        }
    }

    /// When the body has to be drawn again. It never rests, unless nobody can see it.
    fn due(&self) -> Option<Instant> {
        let body = self.body.as_ref().filter(|_| self.motion())?;
        let hidden = self.panel.is_none() && (self.tucked || self.host.canvas.covers());
        if body.moving() {
            // As often as the monitor says that it has shown the last one. A fast one gets every
            // second frame, a character is wider than what moves in between; by slots of two
            // of its frames, since anything else would drift against it, and that shows.
            Some(if self.period < FAST {
                self.slot + self.period * 2
            } else {
                self.stepped + RUSH
            })
        } else {
            (!hidden).then(|| self.stepped + self.pace())
        }
    }

    /// When it has to be awake next, if nothing happens before.
    fn next(&self) -> Option<Instant> {
        let mut at = self.host.next();
        let mut sooner = |t: Instant| at = Some(at.map_or(t, |a: Instant| a.min(t)));
        if let (Some(b), Some(due)) = (&self.bar, self.due())
            && b.configured
            && b.ready
            // `tick` draws nothing then: what is due would stay due, and the loop would never sleep.
            && !self.host.canvas.locked
        {
            sooner(due);
        }
        if let (Some(p), Some(limit)) = (&self.panel, self.patience()) {
            sooner(p.touched + limit);
        }
        if let Some((_, t)) = self.held {
            sooner(t);
        }
        for t in [
            self.note.as_ref().map(|n| n.1),
            self.timer.next(),
            self.notes.until,
            self.tuck,
            self.export,
        ]
        .into_iter()
        .flatten()
        {
            sooner(t);
        }
        if self.capture.state == "recording" && !self.host.canvas.covers() {
            sooner(self.second);
        }
        at
    }

    /// How long an untouched panel stays, unless the pointer is on it.
    fn patience(&self) -> Option<Duration> {
        let mode = self.panel.as_ref()?.mode;
        if mode.stays() || mode == Mode::Popup || self.timer.alert || self.on_panel() {
            return None;
        }
        let ms = self.settings["autoCloseTimer"]["interval"]
            .as_u64()
            .unwrap_or(5000);
        (ms > 0).then(|| Duration::from_millis(ms))
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if let (Some(p), Some(limit)) = (&self.panel, self.patience())
            && now >= p.touched + limit
        {
            self.close();
        }
        if let Some((code, at)) = self.held
            && now >= at
        {
            self.held = Some((code, now + self.repeat.1));
            self.press(code);
        }
        Host::tick(self);
        timer::tick(self);
        if self.capture.state == "recording" && now >= self.second {
            self.second = now + Duration::from_secs(1);
            self.redraw_bar();
            if self.is(Mode::Recorder) {
                self.touch_quietly();
            }
        }
        if self.note.as_ref().is_some_and(|n| now >= n.1) {
            self.note = None;
            self.redraw_bar();
        }
        if self.notes.until.is_some_and(|t| now >= t) {
            // Not while it is being read.
            if self.is(Mode::Popup) && self.on_panel() {
                self.notes.until = Some(now + Duration::from_secs(1));
            } else {
                self.notes.until = None;
                if self.is(Mode::Popup) {
                    self.close();
                }
            }
        }
        if self.tuck.is_some_and(|t| now >= t) {
            let used = self.panel.is_some()
                || self.note.is_some()
                || self
                    .bar
                    .as_ref()
                    .is_some_and(|b| self.under.as_ref() == Some(&b.surface));
            if used {
                self.tuck = Some(now + LINGER);
            } else {
                self.hide(true);
            }
        }
        if self.host.canvas.locked && self.panel.is_some() {
            self.vanish();
        }
        if self.export.is_some_and(|t| now >= t) {
            self.export = None;
            desk::export(self);
        }
        if self.bar.is_none() {
            self.raise();
        }
        if let Some(b) = &self.bar
            && b.configured
            && !self.host.canvas.locked
        {
            let at = self.due();
            let due = b.ready && at.is_some_and(|t| now >= t);
            // What has changed can wait for the frame that is on its way, except that a surface that
            // nobody sees gets no frames: it has to come up first.
            let news = b.dirty && (b.ready && (at.is_none() || self.panel.is_some()));
            let up = b.dirty && self.raised != Some(self.over());
            if due || news || up || self.repaint {
                self.draw();
            }
        }
    }

    fn press(&mut self, code: u32) {
        let (Some(key), mods) = (self.keys.read(code), self.keys.mods()) else {
            return;
        };
        let Some(p) = &mut self.panel else { return };
        p.touched = Instant::now();
        p.stale = true;
        if key == Key::Escape {
            return self.close();
        }
        self.redraw_bar();
        let Some(p) = &mut self.panel else { return };
        if let (Key::Left | Key::Right, Some(hit)) = (key, p.at.and_then(|i| p.hits.get(i)))
            && let Some(act) = hit.nudge(if key == Key::Left { -1.0 } else { 1.0 })
        {
            return self.act(act);
        }
        if panel::key(self, key, mods) {
            return;
        }
        let Some(p) = &mut self.panel else { return };
        match key {
            Key::Enter => {
                if let Some(act) = p.at.and_then(|i| p.hits.get(i)).map(|h| h.act.clone()) {
                    self.act(act);
                }
            }
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Tab | Key::BackTab => {
                ui::walk(&p.hits, &mut p.at, &mut p.scroll, key)
            }
            Key::PageUp => p.scroll.by(-p.scroll.page()),
            Key::PageDown => p.scroll.by(p.scroll.page()),
            _ => {}
        }
    }

    pub fn act(&mut self, act: Act) {
        self.touch();
        self.redraw_bar();
        match act {
            Act::Open(mode) => self.toggle(mode),
            Act::Launch(i) => {
                self.apps.launch(i, &mut self.host);
                self.close();
                let output = self.host.canvas.output.clone();
                self.expect(&output);
            }
            Act::Genre(i) => {
                self.apps.genre = i;
                if let Some(p) = &mut self.panel {
                    p.at = None;
                    p.scroll = Default::default();
                }
            }
            Act::Sound(request) => {
                self.sound.ask(&request);
                self.sound.send(&mut self.host);
            }
            Act::Caffeine => self.host.toggle_caffeine(),
            Act::Tray(id) if id.is_empty() => self.tray.open = !self.tray.open,
            Act::Tray(id) => tray::press(self, &id, false),
            Act::Choose(entry) => tray::choose(self, entry),
            Act::Back => {
                if self.tray.way.pop().is_some() {
                    self.reshape();
                }
            }
            Act::Invoke(key, action) => notes::invoke(self, &key, action.as_deref()),
            Act::ClearNotes => {
                notes::clear(self);
                self.reshape();
            }
            Act::Music(what) => music::control(self, what),
            Act::Seek(to) => music::seek(self, to),
            Act::Player(name) => {
                self.music.chosen = name;
                music::cover(self);
                music::ask_position(self);
            }
            Act::Do(what, key) => match self.panel.as_ref().map(|p| p.mode) {
                Some(Mode::Notes) if what == "rm" => {
                    notes::drop(self, &key);
                    self.reshape();
                }
                Some(Mode::Notes) => notes::invoke(self, &key, None),
                Some(Mode::Calendar) => days::act(self, what, &key),
                _ => lists::act(self, what, &key),
            },
            Act::Timer(what, seconds) => {
                timer::act(self, what, seconds);
                if what == "dismiss" {
                    self.close();
                }
            }
            Act::Record(what) => capture::act(self, what),
            Act::Shot(what) => capture::shot(self, what),
            Act::Screen(request) => self.host.tell_screen(&request),
            Act::Power(name) => light::power(self, name),
            Act::Light(to) => light::set(self, to),
            Act::Set(path, value) => set::put(self, path, value),
            Act::Page(i) => {
                self.page = i;
                self.reshape();
            }
            Act::Month(by) => days::step(self, by),
            Act::Day(day) => days::pick(self, day),
            Act::None | Act::Lock(_) => {}
        }
        self.redraw_bar();
    }

    fn click(&mut self, button: u32, down: bool) {
        if !down {
            self.drag = None;
            return;
        }
        let second = button == 0x111;
        if button != 0x110 && !second {
            return;
        }
        let on = |hits: &[Hit], at| hits.iter().rposition(|h| h.has(at));
        match self.spot() {
            None => {}
            Some(Spot::Line(at)) => {
                let act = on(&self.bar_hits, at).map(|i| self.bar_hits[i].act.clone());
                match act {
                    Some(Act::Tray(id)) if second && !id.is_empty() => tray::press(self, &id, true),
                    Some(act) if !second => self.act(act),
                    _ => {}
                }
            }
            Some(Spot::Panel(at)) => self.click_panel(at, second),
        }
    }

    fn click_panel(&mut self, at: (i32, i32), second: bool) {
        if let Some(p) = &mut self.panel {
            if second || p.mode == Mode::Clock {
                if let (Mode::Popup, Some(key)) = (p.mode, self.notes.up.clone()) {
                    notes::drop(self, &key);
                }
                return self.close();
            }
            if let Some(i) = p.hits.iter().rposition(|h| h.has(at)) {
                p.at = Some(i);
                self.drag = p.hits[i].slide.is_some().then(|| p.hits[i].clone());
                let act = p.hits[i].press(at);
                self.act(act);
            }
        }
    }

    pub fn retheme(&mut self) {
        self.settings = theme::settings();
        self.inks = theme::palette(&self.settings);
        self.tempo = theme::tempo(&self.settings) * f32::from(u8::from(!self.host.game()));
        self.repaint = true;
        self.redraw_bar();
        if self.bar.is_some() {
            self.raise();
            self.hide(false);
            self.reshape();
        }
        desk::pace(self);
        desk::background(self);
        desk::colours(self);
        // The programs follow, once a row of changes is over.
        self.export = Some(Instant::now() + Duration::from_millis(700));
    }
}

/// A compositor that is busy takes nothing, or has sent half of something. Neither is an error, only
/// too early.
pub fn soon<T>(done: std::result::Result<T, WaylandError>) -> Result<bool> {
    match done {
        Ok(_) => Ok(true),
        Err(WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// What to wait for on its socket: also for room, if not all could be sent.
pub fn awaited(sent: bool) -> PollFlags {
    if sent {
        PollFlags::IN
    } else {
        PollFlags::IN | PollFlags::OUT
    }
}

/// The words of a panel and the air around them, in characters.
fn room(app: &App, mode: Mode) -> (usize, usize) {
    let (cols, rows) = panel::size(app, mode);
    (
        // Even, as the bar is: it lies around the same middle.
        (cols + cols % 2 + 2 * panel::SIDE) as usize,
        (rows + panel::TOP + panel::FOOT) as usize,
    )
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["call", ..] => return ipc::call(&args[1..]),
        ["lock"] => return lock::run(),
        ["guard"] => return guard::guard(),
        ["secure"] => return guard::secure(None),
        ["secure", how @ ("--instant" | "--suspend")] => return guard::secure(Some(how)),
        ["wall"] => return wall::run(None),
        ["wall", file] => return wall::run(Some(file)),
        ["shot", what @ ("region" | "window" | "screen")] => return capture::take(what),
        ["volume", way @ ("up" | "down")] => return sound::step(way == "up"),
        ["unlock", dir, service] => pam::serve(dir, service),
        [] => {}
        _ => return Err("usage: birthday-shell [call TARGET FUNCTION … | secure | wall [FILE] | shot WHAT | volume WAY]".into()),
    }
    let listener = ipc::listen(ipc::SHELL)?;
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<App>(&conn)?;
    let qh = queue.handle();
    let _seat: WlSeat = globals.bind(&qh, 5..=7, ())?;
    let mut app = App {
        compositor: globals.bind(&qh, 4..=6, ())?,
        shm: globals.bind(&qh, 1..=1, ())?,
        layers: globals.bind(&qh, 4..=4, ())?,
        shapes: globals.bind(&qh, 1..=1, ()).ok(),
        outputs: vec![],
        home: None,
        screen: (1920, 1080),
        keys: Keys::new(),
        pointer: None,
        shape: None,
        keyboard: None,
        under: None,
        mouse: (0.0, 0.0),
        wheel: 0.0,
        drag: None,
        held: None,
        repeat: (Duration::from_millis(400), Duration::from_millis(40)),
        inks: [0; grid::INKS],
        repaint: true,
        settings: Value::Null,
        bar: None,
        bar_hits: vec![],
        body: None,
        line: Grid::new(0, 0),
        told: 0.0,
        heard: true,
        words_at: (0, 0),
        mouth: None,
        raised: None,
        typed: false,
        note: None,
        tuck: None,
        tucked: false,
        panel: None,
        clock: 3.0,
        tempo: 1.0,
        stepped: Instant::now(),
        slot: Instant::now(),
        period: Duration::from_nanos(16_666_667),
        moved: Instant::now(),
        second: Instant::now(),
        export: None,
        host: Host::new(),
        apps: Default::default(),
        sound: Default::default(),
        bus: None,
        tray: Default::default(),
        notes: Default::default(),
        music: Default::default(),
        lists: Default::default(),
        timer: Default::default(),
        capture: Default::default(),
        light: Default::default(),
        days: Default::default(),
        page: 0,
        binds: vec![],
        exported: String::new(),
        cursor: Default::default(),
        asked_wall: String::new(),
        asked_pace: String::new(),
        held_video: false,
        qh,
    };
    app.host.connect();
    app.retheme();
    app.notes.load();
    app.timer.load();
    capture::changed(&mut app);
    app.bus = bus::Bus::open(dbus::channel::BusType::Session);
    if let Some(bus) = &mut app.bus {
        bus.start();
    }
    for global in globals.contents().clone_list() {
        app.met(
            globals.registry(),
            global.name,
            &global.interface,
            global.version,
        );
    }
    // The names of the monitors.
    queue.roundtrip(&mut app)?;

    loop {
        app.tick();
        let sent = soon(conn.flush())?;
        let Some(guard) = queue.prepare_read() else {
            queue.dispatch_pending(&mut app)?;
            continue;
        };
        let wait = app.next().map(|t| {
            let d = t.saturating_duration_since(Instant::now());
            Timespec {
                tv_sec: d.as_secs() as i64,
                tv_nsec: i64::from(d.subsec_nanos()),
            }
        });
        let (tags, ready) = {
            let (mut tags, mut fds) = (vec![], vec![]);
            let mut add = |tag, fd: BorrowedFd<'_>| {
                tags.push(tag);
                // SAFETY: every one of them is owned by `app`, `listener` or `conn`, and none is
                // closed before this poll returns.
                fds.push(PollFd::from_borrowed_fd(
                    unsafe { BorrowedFd::borrow_raw(std::os::fd::AsRawFd::as_raw_fd(&fd)) },
                    if tags.len() == 1 {
                        awaited(sent)
                    } else {
                        PollFlags::IN
                    },
                ));
            };
            add(Task::Wayland, guard.connection_fd());
            add(Task::Ipc, listener.as_fd());
            app.host.watch(&mut add);
            if let Some(bus) = &app.bus {
                add(Task::Bus, bus.fd());
            }
            match poll(&mut fds, wait.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
            let ready: Vec<bool> = fds.iter().map(|f| !f.revents().is_empty()).collect();
            (tags, ready)
        };
        if ready[0] {
            soon(guard.read())?;
        } else {
            drop(guard);
        }
        queue.dispatch_pending(&mut app)?;
        for (tag, _) in tags.into_iter().zip(ready).skip(1).filter(|t| t.1) {
            app.heard = true;
            match tag {
                Task::Wayland => {}
                Task::Ipc => ipc::answer(&listener, |args| ipc::ask(&mut app, args)),
                other => Host::read(&mut app, other),
            }
        }
    }
}

delegate_noop!(App: ignore WlCompositor);
delegate_noop!(App: ignore WlRegion);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: ignore WlShmPool);
delegate_noop!(App: ignore ZwlrLayerShellV1);
delegate_noop!(App: ignore WpCursorShapeManagerV1);
delegate_noop!(App: ignore WpCursorShapeDeviceV1);

impl App {
    /// Something the compositor has: only the monitors come and go.
    fn met(&mut self, registry: &WlRegistry, number: u32, interface: &str, version: u32) {
        if interface == "wl_output" && !self.outputs.iter().any(|o| o.number == number) {
            self.outputs.push(Monitor {
                number,
                name: String::new(),
                output: registry.bind(number, version.min(4), &self.qh, ()),
                size: (1920, 1080),
                period: Duration::from_nanos(16_666_667),
            });
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        app: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => app.met(registry, name, &interface, version),
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(i) = app.outputs.iter().position(|o| o.number == name) {
                    let gone = app.outputs.remove(i).output;
                    if app.home.as_ref() == Some(&gone) {
                        app.unseat();
                    }
                    if gone.version() >= 3 {
                        gone.release();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for App {
    fn event(
        _: &mut Self,
        _: &WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlOutput, ()> for App {
    fn event(
        app: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(monitor) = app.outputs.iter_mut().find(|o| o.output == *output) else {
            return;
        };
        match event {
            wl_output::Event::Mode {
                width,
                height,
                refresh,
                ..
            } => {
                monitor.size = (width, height);
                monitor.period = Duration::from_nanos(1_000_000_000_000 / refresh.max(1000) as u64);
                if app.home.as_ref() == Some(output) {
                    (app.screen, app.period) = (monitor.size, monitor.period);
                }
            }
            wl_output::Event::Name { name } => monitor.name = name,
            // All is known of it: it may be the one that the settings ask for.
            wl_output::Event::Done if app.bar.is_some() => app.raise(),
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, ()> for App {
    fn event(
        app: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            if let Some(b) = &mut app.bar {
                b.released(buffer);
            }
        }
    }
}

impl Dispatch<WlCallback, WlSurface> for App {
    fn event(
        app: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        surface: &WlSurface,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event
            && let Some(b) = &mut app.bar
            && b.surface == *surface
        {
            b.ready = true;
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for App {
    fn event(
        app: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                if let Some(b) = &mut app.bar
                    && b.layer == *layer
                    && !b.configured
                {
                    (b.configured, b.dirty) = (true, true);
                }
            }
            // Its monitor went away. `tick` makes another where there is one.
            zwlr_layer_surface_v1::Event::Closed
                if app.bar.as_ref().is_some_and(|b| b.layer == *layer) =>
            {
                app.unseat();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for App {
    fn event(
        app: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            // What was got from a seat that has lost its last one stays silent: it is asked for again.
            if !has.contains(wl_seat::Capability::Pointer) {
                app.shape
                    .take()
                    .iter()
                    .for_each(WpCursorShapeDeviceV1::destroy);
                app.pointer.take().iter().for_each(WlPointer::release);
            } else if app.pointer.is_none() {
                let pointer = seat.get_pointer(qh, ());
                app.shape = app.shapes.as_ref().map(|s| s.get_pointer(&pointer, qh, ()));
                app.pointer = Some(pointer);
            }
            if !has.contains(wl_seat::Capability::Keyboard) {
                app.keyboard.take().iter().for_each(WlKeyboard::release);
                app.held = None;
            } else if app.keyboard.is_none() {
                app.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mark = |app: &mut App| {
            if app.on_panel() {
                app.touch();
            } else {
                // What was lit in the panel may have to go out.
                app.touch_quietly();
                app.redraw_bar();
            }
        };
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                app.under = Some(surface);
                app.mouse = (surface_x, surface_y);
                if app.tucked {
                    app.hide(false);
                }
                if let Some(shape) = &app.shape {
                    shape.set_shape(serial, Shape::Default);
                }
                mark(app);
            }
            wl_pointer::Event::Leave { .. } => {
                mark(app);
                app.under = None;
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                let cell = |m: (f64, f64)| {
                    (
                        (m.0 / grid::CW as f64) as i32,
                        (m.1 / grid::CH as f64) as i32,
                    )
                };
                let moved = cell(app.mouse) != cell((surface_x, surface_y));
                app.mouse = (surface_x, surface_y);
                if moved {
                    app.moved = Instant::now();
                    mark(app);
                    if let Some(gauge) = app.drag.clone() {
                        if let Some(Spot::Panel(at)) = app.spot() {
                            let act = gauge.press(at);
                            app.act(act);
                        }
                    }
                }
            }
            wl_pointer::Event::Button { button, state, .. } => app.click(
                button,
                state == WEnum::Value(wl_pointer::ButtonState::Pressed),
            ),
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => {
                app.wheel += value;
                let steps = (app.wheel / 12.0).trunc();
                app.wheel -= steps * 12.0;
                if steps == 0.0 {
                    return;
                }
                if let Some(Spot::Line(at)) = app.spot() {
                    if let Some(Act::Tray(id)) = app
                        .bar_hits
                        .iter()
                        .find(|h| h.has(at))
                        .map(|h| h.act.clone())
                    {
                        tray::scroll(app, &id, steps as i32);
                    }
                } else {
                    panel::wheel(app, steps as i32);
                    app.touch();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { fd, size, .. } => app.keys.load(fd, size as usize),
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                app.keys
                    .mask(mods_depressed, mods_latched, mods_locked, group);
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                // At 0 no key repeats: not for as long as anybody holds one.
                let delay = if rate == 0 { i32::MAX } else { delay.max(1) };
                app.repeat = (
                    Duration::from_millis(delay as u64),
                    Duration::from_millis(1000 / rate.clamp(1, 200) as u64),
                );
            }
            wl_keyboard::Event::Key { key, state, .. } => {
                if state == WEnum::Value(wl_keyboard::KeyState::Pressed) {
                    app.held = app
                        .keys
                        .repeats(key)
                        .then(|| (key, Instant::now() + app.repeat.0));
                    app.press(key);
                } else if app.held.is_some_and(|h| h.0 == key) {
                    app.held = None;
                }
            }
            wl_keyboard::Event::Leave { .. } => {
                app.held = None;
                // The user went on to something else.
                if app
                    .panel
                    .as_ref()
                    .is_some_and(|p| !p.mode.stays() && p.born.elapsed() > OPENING)
                {
                    app.close();
                }
            }
            _ => {}
        }
    }
}
