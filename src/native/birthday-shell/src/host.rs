//! What the shell hears from the rest of the machine: the compositor, the processor and memory, the
//! files it follows and the helpers it runs.
use crate::App;
use crate::body::{Cord, Labour, Stem};
use crate::theme;
use rustix::fs::inotify;
use rustix::process::{Pid, Signal, kill_process_group};
use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    Wayland,
    Ipc,
    Lilith,
    Files,
    Bus,
    Screen,
    Child(u32),
}

/// Which helper a line came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Sound,
    Caffeine,
    Icon,
    Cover,
    /// A list for the panel that asked, a picture of one of its files, and a change that has to be
    /// followed by a new list.
    List,
    Sight,
    Change,
    Probe,
    Power,
    Chime,
    Days,
    Export,
    Light,
}

impl Job {
    /// Speaks a line at a time, for as long as it is wanted.
    fn talks(self) -> bool {
        matches!(self, Job::Sound | Job::Caffeine)
    }
}

pub struct Helper {
    id: u32,
    job: Job,
    /// What it was asked about.
    about: String,
    child: Child,
    heard: Vec<u8>,
}

#[derive(Default)]
pub struct Canvas {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub output: String,
    pub fullscreen: bool,
    pub size: (i64, i64),
    /// Neither the bar nor a panel can be seen.
    pub locked: bool,
}

impl Canvas {
    pub fn covers(&self) -> bool {
        self.fullscreen || self.locked
    }
}

pub struct Host {
    lilith: Option<UnixStream>,
    /// When to call it again, after it has hung up.
    again: Option<Instant>,
    heard: Vec<u8>,
    pub canvas: Canvas,
    files: Option<OwnedFd>,
    helpers: Vec<Helper>,
    ids: u32,
    /// The display engine, while its panel is open.
    screen: Option<UnixStream>,
    said: Vec<u8>,
    pub night: Value,
    game: bool,
    battery: Option<PathBuf>,
    warned: u64,
    charged: Instant,
    pub windows: Vec<(String, bool)>,
    pub wall: String,
    /// Busy and whole jiffies at the last look, the shares they gave, and when to look again.
    cpu: (u64, u64),
    pub usage: (u32, u32),
    sample: Instant,
    minute: Instant,
}

fn nonblocking(fd: impl AsFd) {
    if let Ok(flags) = rustix::fs::fcntl_getfl(&fd) {
        let _ = rustix::fs::fcntl_setfl(&fd, flags | rustix::fs::OFlags::NONBLOCK);
    }
}

/// Takes what is there to read. False once the other end is gone.
fn drain(mut from: impl Read, into: &mut Vec<u8>) -> bool {
    let mut buf = [0u8; 8192];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return false,
            Ok(n) => into.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return e.kind() == ErrorKind::WouldBlock,
        }
    }
}

fn lines(heard: &mut Vec<u8>) -> Vec<String> {
    let Some(end) = heard.iter().rposition(|b| *b == b'\n') else {
        return vec![];
    };
    let whole: Vec<u8> = heard.drain(..=end).collect();
    String::from_utf8_lossy(&whole)
        .lines()
        .map(str::to_string)
        .collect()
}

/// Game Mode, which the compositor's side writes down.
pub fn game() -> bool {
    std::fs::read_to_string(theme::runtime().join("birthday-game-mode"))
        .is_ok_and(|t| t.trim() == "on")
}

impl Host {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            lilith: None,
            again: None,
            heard: vec![],
            canvas: Canvas {
                zoom: 1.0,
                ..Default::default()
            },
            files: None,
            helpers: vec![],
            ids: 0,
            screen: None,
            said: vec![],
            night: Value::Null,
            game: false,
            battery: None,
            warned: 0,
            charged: now,
            windows: vec![],
            wall: String::new(),
            cpu: (0, 0),
            usage: (0, 0),
            sample: now,
            minute: now,
        }
    }

    /// Lilith hangs up on whoever does not read fast enough. The first thing it says is how all is.
    fn join(&mut self) {
        self.heard.clear();
        let Some(path) = std::env::var_os("LILITH_SOCKET") else {
            return;
        };
        self.lilith = UnixStream::connect(path).ok().and_then(|mut s| {
            s.write_all(b"subscribe\n").ok()?;
            s.set_nonblocking(true).ok()?;
            Some(s)
        });
        self.again = self
            .lilith
            .is_none()
            .then(|| Instant::now() + Duration::from_secs(2));
    }

    pub fn connect(&mut self) {
        self.join();
        use inotify::{CreateFlags, WatchFlags as W, add_watch, init};
        if let Ok(fd) = init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK) {
            // The directories: every writer of these replaces the file.
            for dir in [
                theme::config(),
                theme::cache(),
                theme::cache().join("wallp"),
                theme::state(),
            ] {
                let _ = std::fs::create_dir_all(&dir);
                let _ = add_watch(&fd, &dir, W::MOVED_TO);
            }
            let _ = add_watch(&fd, theme::runtime(), W::MOVED_TO | W::DELETE);
            self.files = Some(fd);
        }
        self.game = game();
        // An older shell that was killed may have left word of its own.
        self.publish();
        self.battery = std::fs::read_dir("/sys/class/power_supply")
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("BAT"))
            });
    }

    /// Tells of every write to a file that is never replaced. Asking twice is the same as once.
    pub fn follow(&self, file: &Path) {
        if let Some(fd) = &self.files {
            let _ = inotify::add_watch(fd, file, inotify::WatchFlags::MODIFY);
        }
    }

    pub fn watch<'a>(&'a self, add: &mut dyn FnMut(Task, BorrowedFd<'a>)) {
        if let Some(s) = &self.lilith {
            add(Task::Lilith, s.as_fd());
        }
        if let Some(f) = &self.files {
            add(Task::Files, f.as_fd());
        }
        for h in &self.helpers {
            if let Some(out) = &h.child.stdout {
                add(Task::Child(h.id), out.as_fd());
            }
        }
        if let Some(s) = &self.screen {
            add(Task::Screen, s.as_fd());
        }
    }

    /// The clock and the counters. Neither is looked at while the bar cannot be seen.
    pub fn next(&self) -> Option<Instant> {
        let look = (!self.canvas.covers()).then(|| self.sample.min(self.minute));
        look.into_iter().chain(self.again).min()
    }

    pub fn tick(app: &mut App) {
        let now = Instant::now();
        let host = &mut app.host;
        if host.again.is_some_and(|t| now >= t) {
            host.join();
        }
        if host.canvas.covers() {
            return;
        }
        let mut dirty = false;
        if now >= host.minute {
            let past = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            let every = if app.settings["clock"]["showSeconds"]
                .as_bool()
                .unwrap_or(false)
            {
                1000
            } else {
                60_000
            };
            host.minute = now + Duration::from_millis(every - past.as_millis() as u64 % every + 2);
            // Look at the counters when the clock wakes it anyway.
            dirty = true;
        }
        if now >= host.sample {
            host.sample = now + Duration::from_secs(3);
            let before = host.usage;
            host.look();
            dirty |= before != host.usage;
            if now >= host.charged {
                host.charged = now + Duration::from_secs(30);
                host.charge();
            }
        }
        if dirty && let Some(b) = &mut app.bar {
            b.dirty = true;
        }
        if dirty && !app.motion() && app.is(crate::Mode::Clock) {
            app.touch_quietly();
        }
    }

    /// Says once when the battery passes each of these on its way down.
    fn charge(&mut self) {
        let Some(text) = self
            .battery
            .as_ref()
            .and_then(|b| std::fs::read_to_string(b.join("uevent")).ok())
        else {
            return;
        };
        let of = |k: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
        };
        let left: u64 = of("POWER_SUPPLY_CAPACITY")
            .and_then(|v| v.parse().ok())
            .unwrap_or(100);
        if of("POWER_SUPPLY_STATUS") != Some("Discharging") {
            self.warned = 0;
            return;
        }
        let hit = [5, 10, 20].into_iter().find(|t| left <= *t).unwrap_or(0);
        if hit > 0 && (self.warned == 0 || hit < self.warned) {
            let (level, title) = if hit == 5 {
                ("critical", "Battery critically low")
            } else {
                ("normal", "Battery low")
            };
            let left = format!("{left}% remaining");
            self.fetch(
                Job::Chime,
                String::new(),
                Command::new("notify-send").args(["-a", "birthday", "-u", level, title, &left]),
            );
        }
        self.warned = if left > 20 { 0 } else { hit };
    }

    /// The panel of the screen's colours: the engine tells it everything, for as long as it is open.
    pub fn follow_screen(&mut self, on: bool) {
        self.screen = None;
        self.said.clear();
        if on && let Ok(s) = UnixStream::connect(theme::runtime().join("birthday-display/ipc.sock"))
        {
            let _ = s.set_nonblocking(true);
            self.screen = Some(s);
        }
    }

    pub fn tell_screen(&mut self, request: &Value) {
        if let Some(s) = &mut self.screen {
            let _ = s.write_all(format!("{request}\n").as_bytes());
        }
    }

    fn look(&mut self) {
        let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let times: Vec<u64> = stat
            .lines()
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .skip(1)
            .take(8)
            .filter_map(|n| n.parse().ok())
            .collect();
        if times.len() == 8 {
            let whole: u64 = times.iter().sum();
            let busy = whole - times[3] - times[4];
            let (b, w) = (
                busy.saturating_sub(self.cpu.0),
                whole.saturating_sub(self.cpu.1),
            );
            if self.cpu.1 > 0 && w > 0 {
                self.usage.0 = ((b * 100 + w / 2) / w) as u32;
            }
            self.cpu = (busy, whole);
        }
        let memory = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let of = |name: &str| {
            memory
                .lines()
                .find_map(|l| {
                    l.strip_prefix(name)?
                        .split_whitespace()
                        .next()?
                        .parse::<u64>()
                        .ok()
                })
                .unwrap_or(0)
        };
        let (all, free) = (of("MemTotal:"), of("MemAvailable:"));
        if let Some(used) = ((all - free.min(all)) * 100).checked_div(all) {
            self.usage.1 = used as u32;
        }
    }

    pub fn read(app: &mut App, task: Task) {
        match task {
            Task::Lilith => {
                let host = &mut app.host;
                let Some(s) = &host.lilith else { return };
                if !drain(s, &mut host.heard) {
                    host.lilith = None;
                    host.again = Some(Instant::now() + Duration::from_millis(200));
                }
                for line in lines(&mut host.heard) {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        Self::state(app, &v);
                    }
                }
            }
            Task::Files => {
                let mut buf = [std::mem::MaybeUninit::uninit(); 2048];
                let mut names: Vec<String> = vec![];
                let mut light = false;
                if let Some(fd) = &app.host.files {
                    let mut reader = inotify::Reader::new(fd, &mut buf);
                    while let Ok(event) = reader.next() {
                        match event.file_name() {
                            Some(n) => names.push(n.to_string_lossy().into_owned()),
                            // Only what is followed by itself has no name.
                            None => light = true,
                        }
                    }
                }
                if light {
                    crate::light::changed(app);
                }
                names.sort();
                names.dedup();
                for name in names {
                    match name.as_str() {
                        "settings.json" | "colors.json" | "shell-palette" => app.retheme(),
                        "birthday-game-mode" => {
                            app.host.game = game();
                            app.retheme();
                            app.flash(if app.host.game {
                                "game = 1"
                            } else {
                                "game = 0"
                            });
                        }
                        "birthday-screenrec.json" => crate::capture::changed(app),
                        "current_wallpaper_path.txt" => crate::desk::export(app),
                        "timer.json" => app.timer.load(),
                        _ => {}
                    }
                }
            }
            Task::Bus => crate::bus::read(app),
            Task::Screen => {
                let host = &mut app.host;
                let Some(s) = &host.screen else { return };
                if !drain(s, &mut host.said) {
                    host.screen = None;
                }
                for line in lines(&mut host.said) {
                    if let Ok(v) = serde_json::from_str::<Value>(&line)
                        && v["type"] == "state"
                    {
                        host.night = v;
                    }
                }
                // The custom profile takes more room.
                app.reshape();
            }
            Task::Child(id) => {
                let Some(i) = app.host.helpers.iter().position(|h| h.id == id) else {
                    return;
                };
                let helper = &mut app.host.helpers[i];
                let job = helper.job;
                let open = helper
                    .child
                    .stdout
                    .as_mut()
                    .is_some_and(|out| drain(out, &mut helper.heard));
                if job.talks() {
                    let said = lines(&mut helper.heard);
                    if !open {
                        let _ = app.host.helpers.remove(i).child.wait();
                    }
                    for line in said {
                        if job == Job::Sound {
                            app.sound.hear(&line);
                            app.touch_quietly();
                        }
                    }
                    if job == Job::Caffeine {
                        app.host.publish();
                        app.redraw_bar();
                    }
                } else if !open {
                    let mut helper = app.host.helpers.remove(i);
                    let ok = helper.child.wait().is_ok_and(|s| s.success());
                    app.done(job, &helper.about, helper.heard, ok);
                }
            }
            Task::Wayland | Task::Ipc => {}
        }
    }

    fn state(app: &mut App, v: &Value) {
        let canvas = &mut app.host.canvas;
        let before = (canvas.x.round(), canvas.y.round(), canvas.covers());
        let number = |v: &Value, old: f64| v.as_f64().filter(|n| n.is_finite()).unwrap_or(old);
        match v["event"].as_str() {
            Some("camera") if canvas.output.is_empty() || v["output"] == canvas.output.as_str() => {
                (canvas.x, canvas.y, canvas.zoom) = (
                    number(&v["x"], canvas.x),
                    number(&v["y"], canvas.y),
                    number(&v["zoom"], canvas.zoom),
                );
            }
            Some("window") => {
                let (long, size) = (number(&v["seconds"], 0.0), number(&v["size"], 0.0));
                let side = number(&v["x"], 0.0);
                let output = v["output"].as_str().unwrap_or_default();
                let part = |v: &Value| v.as_f64().filter(|n| n.is_finite());
                let share = |v: &Value| part(v).map(|n| n.clamp(0.0, 1.0) as f32);
                let stem = |v: &Value| {
                    let bites = v[4].as_array();
                    Some(Stem {
                        x: part(&v[0])? as f32,
                        r: part(&v[1])? as f32,
                        from: share(&v[2])?,
                        to: share(&v[3])?,
                        bites: bites
                            .into_iter()
                            .flatten()
                            .take(8)
                            .filter_map(share)
                            .collect(),
                    })
                };
                let cord = if v["caul"] == true {
                    Cord::Caul(number(&v["base"], 340.0) as f32, share(&v["from"]).unwrap_or(0.0))
                } else if let Some(roots) = v["roots"].as_array() {
                    Cord::Roots(roots.iter().take(12).filter_map(stem).collect())
                } else {
                    Cord::Unknown
                };
                // Nobody waits for one that takes longer.
                let labour = Labour {
                    id: v["id"].as_i64(),
                    opens: v["opens"] == true,
                    long: long.clamp(0.0, 5.0) as f32,
                    much: size as f32,
                    side: side as f32,
                    beat: part(&v["beat"]).map(|b| b as f32),
                    cord,
                };
                return app.labour(output, labour);
            }
            Some("launch" | "birth") => return app.expect(v["output"].as_str().unwrap_or_default()),
            Some("state") => {
                canvas.locked = v["locked"] == true;
                let none = vec![];
                let outputs = v["outputs"].as_array().unwrap_or(&none);
                if let Some(o) = outputs
                    .iter()
                    .find(|o| o["focused"] == true)
                    .or(outputs.first())
                {
                    canvas.output = o["name"].as_str().unwrap_or_default().into();
                    (canvas.x, canvas.y, canvas.zoom) = (
                        number(&o["cam_x"], canvas.x),
                        number(&o["cam_y"], canvas.y),
                        number(&o["zoom"], canvas.zoom),
                    );
                    if let (Some(w), Some(h)) = (o["width"].as_i64(), o["height"].as_i64()) {
                        canvas.size = (w, h);
                    }
                    canvas.fullscreen = v["clients"].as_array().unwrap_or(&none).iter().any(|c| {
                        c["fullscreen"] == true
                            && c["fullscreen_presented"] != false
                            && c["output"] == o["name"]
                    });
                }
            }
            _ => return,
        }
        if v["event"] == "state" {
            let none = vec![];
            app.host.windows = v["clients"]
                .as_array()
                .unwrap_or(&none)
                .iter()
                .map(|c| {
                    (
                        c["app_id"].as_str().unwrap_or_default().into(),
                        c["fullscreen"] == true && c["fullscreen_presented"] != false,
                    )
                })
                .collect();
            let w = &v["realwall"];
            app.host.wall = if w.is_null() {
                String::new()
            } else if w["on"] == true {
                format!(
                    "realwall on {} {} {}",
                    w["object"].as_str().unwrap_or("ring"),
                    if w["spin"] == true {
                        "spin"
                    } else {
                        "reactive"
                    },
                    if w["inverted"] == true {
                        "inverted"
                    } else {
                        "normal"
                    }
                )
            } else {
                "realwall off".into()
            };
            crate::desk::background(app);
        }
        let canvas = &app.host.canvas;
        if before != (canvas.x.round(), canvas.y.round(), canvas.covers())
            && let Some(b) = &mut app.bar
        {
            b.dirty = true;
        }
    }

    /// Starts something that outlives the shell: the compositor does it, so it is none of ours.
    pub fn spawn(&mut self, command: &str) {
        if let Some(s) = &mut self.lilith
            && !command.contains('\n')
            && s.write_all(format!("spawn {command}\n").as_bytes()).is_ok()
        {
            return;
        }
        let _ = Command::new("setsid")
            .args(["-f", "sh", "-c", command])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    /// Something this program does by itself, outliving the shell as well.
    pub fn own(&mut self, what: &str) {
        let shell = theme::scripts().join("shell.sh");
        self.spawn(&format!("exec '{}' {what}", shell.display()));
    }

    pub fn order(&mut self, line: &str) {
        if let Some(s) = &mut self.lilith {
            let _ = s.write_all(format!("{line}\n").as_bytes());
        }
    }

    fn begin(&mut self, job: Job, about: String, command: &mut Command) -> bool {
        command.stdout(Stdio::piped()).process_group(0);
        let Ok(child) = command.spawn() else {
            return false;
        };
        if let Some(out) = &child.stdout {
            nonblocking(out);
        }
        self.ids += 1;
        self.helpers.push(Helper {
            id: self.ids,
            job,
            about,
            child,
            heard: vec![],
        });
        true
    }

    /// Runs a helper and listens to it. It dies with the shell.
    pub fn run(&mut self, job: Job, command: &mut Command) -> bool {
        self.has(job) || self.begin(job, String::new(), command.stdin(Stdio::piped()))
    }

    /// Runs something that ends, and gives all it said to `App::done`. An older one for the same job
    /// is forgotten.
    pub fn fetch(&mut self, job: Job, about: String, command: &mut Command) {
        if matches!(job, Job::List | Job::Sight | Job::Cover) {
            self.stop(job);
        }
        self.begin(
            job,
            about,
            command.stdin(Stdio::null()).stderr(Stdio::null()),
        );
    }

    pub fn play(&mut self, file: &Path) {
        self.fetch(Job::Chime, String::new(), Command::new("paplay").arg(file));
    }

    pub fn has(&self, job: Job) -> bool {
        self.helpers.iter().any(|h| h.job == job)
    }

    pub fn tell(&mut self, job: Job, line: &str) {
        if let Some(input) = self
            .helpers
            .iter_mut()
            .find(|h| h.job == job)
            .and_then(|h| h.child.stdin.as_mut())
        {
            let _ = input.write_all(line.as_bytes());
        }
    }

    pub fn stop(&mut self, job: Job) {
        if let Some(i) = self.helpers.iter().position(|h| h.job == job) {
            let mut helper = self.helpers.remove(i);
            // With what it started itself: `begin` made it the leader of a group.
            let _ = kill_process_group(Pid::from_child(&helper.child), Signal::KILL);
            let _ = helper.child.kill();
            let _ = helper.child.wait();
        }
    }

    pub fn caffeine(&self) -> bool {
        self.has(Job::Caffeine)
    }

    pub fn toggle_caffeine(&mut self) {
        if self.caffeine() {
            self.stop(Job::Caffeine);
        } else {
            self.run(
                Job::Caffeine,
                Command::new("birthday-caffeine").arg(std::process::id().to_string()),
            );
        }
        self.publish();
    }

    /// "on|off PID", for Sentinel (docs/SENTINEL.md).
    fn publish(&self) {
        let text = format!(
            "{} {}\n",
            if self.caffeine() { "on" } else { "off" },
            std::process::id()
        );
        let _ = std::fs::write(theme::runtime().join("birthday-caffeine"), text);
    }

    pub fn game(&self) -> bool {
        self.game
    }
}
