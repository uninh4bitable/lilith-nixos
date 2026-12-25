//! The lock screen: a process of its own, that guard.rs starts and watches. The
//! compositor keeps the session locked whatever happens to it; it only draws, listens to the keys
//! and asks PAM (pam.rs). The one way out is `leave`, which only a verdict of PAM calls.
use crate::flesh::Flesh;
use crate::grid::*;
use crate::keys::{Key, Keys};
use crate::pam::{Asked, Secret, Word};
use crate::sheet::Sheet;
use crate::ui::{Act, Hit, Ui, cut, decode, wrap};
use crate::{PACE, RUSH, Result, bar, days, ipc, theme};
use rustix::event::{PollFd, Timespec, poll};
use serde_json::Value;
use std::io::Read;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::WlCompositor,
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_pointer::{self, WlPointer},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_surface::{self, WlSurface},
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};

const GROWING: f32 = 0.9;
const ROTTING: f32 = 0.4;
/// A question to PAM that takes longer than this does not hold up the lock.
const PATIENCE: Duration = Duration::from_secs(3);
/// How long one has to press on what ends the session.
const HOLD: Duration = Duration::from_millis(700);
/// Nobody has been at it for this long: from here on it only breathes.
const DROWSY: Duration = Duration::from_secs(20);
const BREATH: Duration = Duration::from_millis(280);
/// The room for the words, in cells.
const WORDS: (i32, i32) = (160, 64);

struct View {
    sheet: Sheet<ExtSessionLockSurfaceV1>,
    flesh: Flesh,
    born: Instant,
    words: bool,
    hits: Vec<Hit>,
}

struct Screen {
    number: u32,
    name: String,
    size: (i32, i32),
    output: WlOutput,
    view: Option<View>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    /// Queues the sleep; ends when logind has taken it.
    Sleep,
    /// Whether the machine is still on its way to sleep.
    Awake,
    Days,
    Music,
    Other,
}

struct Errand {
    what: What,
    child: Child,
    from: ChildStdout,
    said: Vec<u8>,
    until: Instant,
}

struct Lock {
    qh: QueueHandle<Lock>,
    compositor: WlCompositor,
    shm: WlShm,
    manager: ExtSessionLockManagerV1,
    shapes: Option<WpCursorShapeManagerV1>,
    pointer: Option<WlPointer>,
    shape: Option<WpCursorShapeDeviceV1>,
    keyboard: Option<WlKeyboard>,
    keys: Keys,
    held: Option<(u32, Instant)>,
    repeat: (Duration, Duration),
    under: Option<WlSurface>,
    mouse: (f64, f64),
    /// What is being held down, and since when.
    hold: Option<(&'static str, Instant)>,
    screens: Vec<Screen>,

    settings: Value,
    inks: Palette,
    /// How fast the clock of what moves runs. At 0 nothing moves.
    tempo: f32,
    /// It has to be there at once: the machine is about to sleep.
    instant: bool,
    start: Instant,
    stepped: Instant,
    touched: Instant,
    minute: String,
    today: i32,
    events: Vec<(String, String)>,
    tune: String,
    tuned: Instant,

    lock: Option<ExtSessionLockV1>,
    /// The compositor has said that nothing else is on the screens.
    secure: bool,
    refused: bool,

    services: Vec<(PathBuf, String)>,
    service: usize,
    asked: Option<Asked>,
    asked_at: Instant,
    again: Option<Instant>,
    /// PAM has asked for the password, and has not been answered.
    armed: bool,
    checking: bool,
    prompted: bool,
    broken: bool,
    notice: String,
    heard: String,
    /// The notice came with the question, so asking again is free: nothing waits for a finger.
    fresh: bool,
    secret: Secret,
    wrong: Option<Instant>,

    /// logind has to say that the machine is awake before anything goes to PAM.
    doubt: bool,
    /// The answer to that is of no use any more: it was sent to sleep again meanwhile.
    stale: bool,
    mute: bool,
    errands: Vec<Errand>,
    leaving: Option<Instant>,
}

/// There while the session is locked; the idle service looks at it as well.
pub fn ready_file() -> PathBuf {
    theme::runtime().join("birthday/lock.secure")
}

fn on(var: &str) -> bool {
    std::env::var(var).is_ok_and(|v| v == "1")
}

impl Lock {
    // The answers of PAM.

    fn ask(&mut self) {
        (self.armed, self.checking, self.prompted) = (false, false, false);
        self.heard.clear();
        self.again = None;
        self.asked_at = Instant::now();
        let (dir, service) = &self.services[self.service];
        match Asked::new(dir, service) {
            Ok(asked) => self.asked = Some(asked),
            Err(e) => {
                eprintln!("lock: cannot ask PAM: {e}");
                self.next_service();
            }
        }
    }

    fn next_service(&mut self) {
        self.asked = None;
        if self.service + 1 < self.services.len() {
            self.service += 1;
            return self.ask();
        }
        self.service = 0;
        if self.lock.is_some() {
            // Saying so elsewhere would only be seen after the unlock that it is about.
            eprintln!("lock: no usable PAM service, asking again");
            self.broken = true;
            self.again = Some(Instant::now() + Duration::from_secs(2));
            return;
        }
        eprintln!(
            "lock: no usable PAM service among {:?}: not locking",
            self.services
        );
        self.refused = true;
        let text = "Lock screen has no usable PAM service; the session was not locked.";
        let _ = Command::new("notify-send")
            .args(["-u", "critical", "birthday", text])
            .spawn()
            .and_then(|mut c| c.wait());
    }

    fn hear(&mut self) {
        for word in self.asked.as_mut().map(Asked::hear).unwrap_or_default() {
            self.wake();
            match word {
                Word::Said(text) => {
                    if !self.heard.is_empty() {
                        self.heard.push(' ');
                    }
                    self.heard += &text;
                }
                Word::Prompt => {
                    if !self.prompted {
                        self.fresh = self.asked_at.elapsed() < Duration::from_secs(1);
                    }
                    self.notice.clone_from(&self.heard);
                    (self.prompted, self.broken, self.checking, self.armed) =
                        (true, false, false, true);
                    self.engage();
                }
                verdict => return self.judge(verdict),
            }
        }
    }

    fn judge(&mut self, verdict: Word) {
        (self.asked, self.armed, self.checking) = (None, false, false);
        self.secret.clear();
        match verdict {
            Word::Passed if !self.doubt && !self.runs(What::Sleep) => return self.leave(),
            Word::Unusable => return self.next_service(),
            Word::Broken(why) => {
                eprintln!("lock: PAM: {why}");
                self.broken = true;
                self.again = Some(Instant::now() + Duration::from_secs(2));
                return;
            }
            _ => {}
        }
        if self.prompted {
            self.wrong = Some(Instant::now());
            self.hurt(1.0);
        }
        // One that has no tries left, or never asked, lets nobody in: the other may.
        if verdict == Word::Spent || !self.prompted {
            self.next_service()
        } else {
            self.ask()
        }
    }

    fn leave(&mut self) {
        self.leaving = Some(Instant::now());
        (self.hold, self.held) = (None, None);
    }

    // What the user does.

    fn wake(&mut self) {
        self.touched = Instant::now();
        self.stir();
    }

    fn stir(&mut self) {
        for v in self.screens.iter_mut().filter_map(|s| s.view.as_mut()) {
            v.sheet.dirty = true;
        }
    }

    fn hurt(&mut self, pain: f32) {
        if self.tempo > 0.0 {
            for v in self.screens.iter_mut().filter_map(|s| s.view.as_mut()) {
                v.flesh.pain = v.flesh.pain.max(pain);
            }
        }
        self.wake();
    }

    fn press(&mut self, code: u32) {
        let Some(key) = self.keys.read(code) else {
            return;
        };
        let ctrl = self.keys.mods().ctrl;
        self.wake();
        if self.leaving.is_some() || self.checking {
            return;
        }
        match key {
            Key::Enter => self.submit(),
            Key::Escape => self.secret.clear(),
            Key::Backspace if ctrl => self.secret.clear(),
            Key::Backspace => self.secret.pop(),
            Key::Char('u' | 'w') if ctrl => self.secret.clear(),
            Key::Char(c) if !ctrl && self.armed && !self.runs(What::Awake) => {
                self.secret.push(c);
                (self.mute, self.wrong) = (false, None);
                self.hurt(0.22);
            }
            _ => {}
        }
    }

    fn submit(&mut self) {
        if self.runs(What::Sleep)
            || self.leaving.is_some()
            || self.checking
            || !self.armed
            || self.secret.count() == 0
        {
            return;
        }
        if self.doubt {
            if !self.runs(What::Awake) {
                self.stale = false;
                let mut ask = Command::new("busctl");
                ask.args([
                    "--system",
                    "--timeout=2s",
                    "get-property",
                    "org.freedesktop.login1",
                    "/org/freedesktop/login1",
                ]);
                self.send(
                    What::Awake,
                    ask.args(["org.freedesktop.login1.Manager", "PreparingForSleep"]),
                );
            }
            return;
        }
        (self.armed, self.checking) = (false, true);
        if let Some(asked) = &mut self.asked {
            asked.answer(&mut self.secret);
        }
    }

    /// Asks for the sleep from in here, so that no password is on its way while it comes.
    fn sleep(&mut self) -> bool {
        let busy = self.leaving.is_some() || self.checking || self.secret.count() > 0;
        if !self.secure || busy || self.runs(What::Sleep) || self.runs(What::Awake) {
            return false;
        }
        self.doubt = true;
        self.send(What::Sleep, Command::new("systemctl").arg("suspend"));
        true
    }

    /// What the scripts ask over the socket.
    fn told(&mut self, args: &[&str]) -> String {
        match args {
            ["lock", "suspend"] if self.sleep() => "ok",
            ["lock", "suspend"] => "busy",
            ["lock", "beforeSleep"] if self.leaving.is_some() => "exiting",
            ["lock", "beforeSleep"] if !self.secure => "busy",
            ["lock", "beforeSleep"] => {
                self.secret.clear();
                (self.stale, self.doubt) = (true, true);
                "ok"
            }
            _ => "error: unknown request",
        }
        .into()
    }

    fn run(&mut self, what: &str) {
        if !self.secure || self.leaving.is_some() {
            return;
        }
        match what {
            "sleep" => {
                self.sleep();
            }
            "poweroff" | "reboot" => self.send(What::Other, Command::new("systemctl").arg(what)),
            // The idle service can start this without the number of the session.
            "logout" => self.send(What::Other, Command::new("bash").args([
                "-c",
                "sid=${XDG_SESSION_ID:-$(loginctl show-user \"$USER\" --value -p Display)}; [ -n \"$sid\" ] && exec loginctl terminate-session \"$sid\"",
            ])),
            action => {
                self.send(What::Other, Command::new("/proc/self/exe").args(["call", "music", action]));
                self.tuned = Instant::now() - Duration::from_millis(4600);
            }
        }
    }

    // The errands: other programs, whose answers come over a pipe.

    fn runs(&self, what: What) -> bool {
        self.errands.iter().any(|e| e.what == what)
    }

    fn send(&mut self, what: What, command: &mut Command) {
        match command.stdin(Stdio::null()).stdout(Stdio::piped()).spawn() {
            Ok(mut child) => {
                let from = child.stdout.take().unwrap();
                let long = if matches!(what, What::Sleep | What::Other) {
                    60
                } else {
                    15
                };
                self.errands.push(Errand {
                    what,
                    child,
                    from,
                    said: vec![],
                    until: Instant::now() + Duration::from_secs(long),
                });
            }
            Err(e) => {
                eprintln!("lock: {command:?}: {e}");
                self.back(what, "");
            }
        }
    }

    fn collect(&mut self, i: usize) {
        let mut new = [0; 4096];
        match self.errands[i].from.read(&mut new) {
            Ok(n) if n > 0 => self.errands[i].said.extend(&new[..n]),
            _ => {
                let mut e = self.errands.remove(i);
                let _ = e.child.wait();
                self.back(e.what, &String::from_utf8_lossy(&e.said));
            }
        }
    }

    fn back(&mut self, what: What, said: &str) {
        self.stir();
        match what {
            What::Awake if self.stale => {}
            What::Awake if said.trim() == "b false" => {
                self.doubt = false;
                self.submit();
            }
            What::Awake => {
                self.mute = true;
                self.secret.clear();
            }
            What::Days => {
                let v: Value = serde_json::from_str(said).unwrap_or(Value::Null);
                let text = |e: &Value, k: &str| e[k].as_str().unwrap_or_default().to_string();
                self.events = v["events"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|e| (text(e, "time"), text(e, "title")))
                    .collect();
            }
            What::Music => self.tune = said.trim().into(),
            What::Sleep | What::Other => {}
        }
    }

    // The screens.

    fn engage(&mut self) {
        if self.lock.is_none() && !self.refused {
            self.lock = Some(self.manager.lock(&self.qh, ()));
            for i in 0..self.screens.len() {
                self.cover(i);
            }
        }
    }

    fn cover(&mut self, i: usize) {
        let Some(lock) = &self.lock else { return };
        let surface = self.compositor.create_surface(&self.qh, ());
        let role = lock.get_lock_surface(&surface, &self.screens[i].output, &self.qh, ());
        let mut sheet = Sheet::new(surface, role, 0, 0);
        sheet.solid = true;
        self.screens[i].view = Some(View {
            sheet,
            flesh: Flesh::world(0, 0, [0; 4], 1),
            born: Instant::now(),
            words: false,
            hits: vec![],
        });
    }

    /// Which screen has the words: the one of the bar, or else the largest.
    fn main(&self) -> Option<u32> {
        let want = self.settings["display"]["monitor"].as_str().unwrap_or("");
        let there = || {
            self.screens
                .iter()
                .filter(|s| s.view.as_ref().is_some_and(|v| v.sheet.configured))
        };
        there()
            .find(|s| !want.is_empty() && s.name == want)
            .or_else(|| there().max_by_key(|s| i64::from(s.size.0) * i64::from(s.size.1)))
            .map(|s| s.number)
    }

    fn draw(&mut self, i: usize, words: bool, dt: f32) {
        let Some(mut v) = self.screens[i].view.take() else {
            return;
        };
        let (w, h) = (v.sheet.grid.w as i32, v.sheet.grid.h as i32);
        let (ww, wh) = (WORDS.0.min(w - 4), WORDS.1.min(h - 4));
        let area = [
            (w - ww) / 2,
            (h - wh) * 2 / 5,
            (w + ww) / 2,
            (h - wh) * 2 / 5 + wh,
        ];
        if !v.flesh.fits(w as usize, h as usize) || v.words != words {
            v.flesh = Flesh::world(
                w as usize,
                h as usize,
                if words { area } else { [0; 4] },
                self.screens[i].number.wrapping_mul(977) + 77,
            );
            v.words = words;
        }
        let tempo = self.tempo;
        let since = |t: Instant| t.elapsed().as_secs_f32() * tempo;
        let grown = if self.tempo > 0.0 && !self.instant {
            (since(v.born) / GROWING).min(1.0)
        } else {
            1.0
        };
        let rotted = self.leaving.map_or(0.0, |t| {
            if self.tempo > 0.0 {
                (since(t) / ROTTING).min(1.0)
            } else {
                1.0
            }
        });
        let time = if self.tempo > 0.0 {
            since(self.start)
        } else {
            3.0
        };
        v.flesh.step(dt);
        v.flesh
            .light(&mut v.sheet.grid, time, 1.0 - (1.0 - grown).powi(2), rotted);
        v.hits.clear();
        if words && rotted == 0.0 {
            let mouse = (self.under.as_ref() == Some(&v.sheet.surface)).then(|| self.cell());
            let mut ui = Ui {
                grid: &mut v.sheet.grid,
                hits: std::mem::take(&mut v.hits),
                mouse,
                at: None,
                query: "",
                scroll: Default::default(),
                time,
                paper: crate::theme::bright(&self.inks),
            };
            self.write(&mut ui, area);
            v.hits = ui.hits;
            let settled = self
                .wrong
                .filter(|_| self.tempo > 0.0)
                .map_or(1.0, |t| since(t) / 0.45);
            decode(&mut v.sheet.grid, settled.min(grown), time);
        }
        v.sheet.show(&self.shm, &self.qh, &self.inks, false);
        self.screens[i].view = Some(v);
    }

    fn cell(&self) -> (i32, i32) {
        (
            (self.mouse.0 / CW as f64) as i32,
            (self.mouse.1 / CH as f64) as i32,
        )
    }

    fn write(&self, ui: &mut Ui, [left, top, right, foot]: [i32; 4]) {
        let wide = self.minute.len() as i32 * 18 - 3;
        let x = ((left + right - wide) / 2).max(left + 2);
        let room = ((right - x) / 2 - 2).max(8) as usize;
        let mut y = top + 4;
        if wide < right - left {
            days::digits(&self.minute, x, y, ui);
            y += 19;
        } else {
            ui.text(x, y, &self.minute, PALE);
            y += 3;
        }
        ui.text(x, y, &format!("// {}", Self::date()), FAINT);
        for (when, what) in self.events.iter().take(3) {
            y += 2;
            ui.line(
                x,
                y,
                &[
                    (&format!("{when:<6}"), DUSK),
                    (&cut(what, room.saturating_sub(6)), PINK),
                ],
            );
        }
        y += 5;
        let mut at = ui.line(x, y, &[("key", ROSE), (" = \"", FAINT)]);
        // How many there are and nothing else: what stands for them is made up, over and over.
        let step = (ui.time * 4.0) as i32;
        for n in 0..(self.secret.count() as i32).min(room as i32 / 2) {
            let c =
                (b'!' + ((n * 37 + (step + n) / 3 * 53 + 11) % 93).unsigned_abs() as u8) as char;
            at = ui.text(
                at,
                y,
                c.encode_utf8(&mut [0; 4]),
                if n % 3 == 0 { PALE } else { BLOOD },
            );
        }
        if self.armed {
            ui.caret(at, y);
        }
        at = ui.text(at + 2, y, "\";", FAINT);
        let (note, ink) = if self.checking || self.runs(What::Awake) {
            (" // ...", FAINT)
        } else if self.broken {
            (" // PAM == NULL", URGENT)
        } else if self.mute {
            (" // asleep", URGENT)
        } else if self.wrong.is_some() {
            (" // wrong", URGENT)
        } else if self.keys.mods().caps {
            (" // CAPS", ROSE)
        } else {
            ("", FAINT)
        };
        ui.text(at, y, note, ink);
        if !self.notice.is_empty() {
            for line in wrap(&self.notice, room - 3, 3) {
                y += 2;
                ui.text(x, y, &format!("// {line}"), URGENT);
            }
        }
        y = foot - 7;
        if let Some((state, tune)) = self.tune.split_once(' ') {
            let mut at = x;
            for (text, act) in [("<<", "previous"), (state, "toggle"), (">>", "next")] {
                at = ui.button(at, y, text, false, Act::Lock(act)) + 2;
            }
            ui.text(at + 2, y, &cut(tune, room.saturating_sub(11)), DUSK);
        }
        let mut at = x;
        for name in ["sleep", "logout", "reboot", "poweroff"] {
            let text = format!("{name}()");
            let end = ui.button(at, y + 3, &text, false, Act::Lock(name));
            if let Some((_, since)) = self.hold.filter(|h| h.0 == name) {
                let part = since.elapsed().as_secs_f32() / HOLD.as_secs_f32();
                ui.text(
                    at,
                    y + 3,
                    &text[..((text.len() as f32 * part) as usize).min(text.len())],
                    URGENT,
                );
            }
            at = end + 4;
        }
    }

    fn date() -> String {
        bar::stamp(c"%a %d %b %Y").to_lowercase()
    }

    // Time.

    /// What is due. `false` when all is done and the session can be given back.
    fn tick(&mut self) -> bool {
        let now = Instant::now();
        let past = |t: Option<Instant>| t.is_some_and(|t| now >= t);
        if self.leaving.is_some_and(|t| {
            self.tempo == 0.0 || now >= t + Duration::from_secs_f32(ROTTING / self.tempo)
        }) {
            return false;
        }
        if past(self.again) {
            self.ask();
        }
        if self.lock.is_none() && !self.refused && now >= self.start + PATIENCE {
            eprintln!("lock: PAM did not ask within {PATIENCE:?}: locking anyway");
            self.engage();
        }
        if past(self.renewal()) {
            self.ask();
        }
        if let Some((code, _)) = self.held.filter(|h| now >= h.1) {
            self.held = Some((code, now + self.repeat.1));
            self.press(code);
        }
        if let Some((what, _)) = self.hold.filter(|h| now >= h.1 + HOLD) {
            self.hold = None;
            self.run(what);
        }
        for e in self.errands.iter_mut().filter(|e| now >= e.until) {
            // Its pipe closes with it, and that is where it is collected.
            let _ = e.child.kill();
            e.until = now + Duration::from_secs(3600);
        }
        let text = bar::time(&self.settings);
        if text != self.minute {
            self.minute = text;
            self.stir();
            let tm = bar::now();
            if tm.tm_yday != self.today
                && self.settings["lockScreen"]["showEvents"] != false
                && !self.runs(What::Days)
            {
                self.today = tm.tm_yday;
                self.events.clear();
                let day = format!(
                    "{:04}-{:02}-{:02}",
                    tm.tm_year + 1900,
                    tm.tm_mon + 1,
                    tm.tm_mday
                );
                self.send(
                    What::Days,
                    Command::new("birthdayctl").args([
                        "calendar",
                        "list-range",
                        "--start",
                        &day,
                        "--end",
                        &day,
                    ]),
                );
            }
        }
        // What is playing is only asked for while somebody looks.
        if self.secure
            && now >= self.tuned + Duration::from_secs(5)
            && now < self.touched + DROWSY
            && !self.runs(What::Music)
        {
            self.tuned = now;
            self.send(
                What::Music,
                Command::new("/proc/self/exe")
                    .args(["call", "music", "line"])
                    .stderr(Stdio::null()),
            );
        }
        let step = self.moving() && now >= self.stepped + self.pace();
        let main = self.main();
        let due: Vec<usize> = (0..self.screens.len())
            .filter(|i| {
                self.screens[*i]
                    .view
                    .as_ref()
                    .is_some_and(|v| v.sheet.configured && v.sheet.ready && (v.sheet.dirty || step))
            })
            .collect();
        if !due.is_empty() {
            let dt = now.duration_since(self.stepped).as_secs_f32().min(0.3);
            self.stepped = now;
            for i in due {
                self.draw(i, main == Some(self.screens[i].number), dt);
            }
        }
        true
    }

    fn moving(&self) -> bool {
        self.tempo > 0.0 || self.hold.is_some()
    }

    fn pace(&self) -> Duration {
        let quick = self.leaving.is_some()
            || self.hold.is_some()
            || self.wrong.is_some_and(|t| t.elapsed().as_millis() < 450);
        let new = !self.instant
            && self
                .screens
                .iter()
                .filter_map(|s| s.view.as_ref())
                .any(|v| v.born.elapsed().as_secs_f32() < GROWING);
        if quick || new {
            RUSH
        } else if self.touched.elapsed() < DROWSY {
            PACE
        } else {
            BREATH
        }
    }

    /// When to ask PAM again for the sake of its notice: it says how long one is shut out only once
    /// in a conversation.
    fn renewal(&self) -> Option<Instant> {
        let idle = self.armed && self.leaving.is_none() && self.secret.count() == 0;
        (idle && self.fresh && !self.notice.is_empty())
            .then(|| self.asked_at + Duration::from_secs(10))
    }

    fn next(&self) -> Instant {
        // SAFETY: only writes to the value given.
        let into = unsafe {
            let mut t: libc::timespec = std::mem::zeroed();
            libc::clock_gettime(libc::CLOCK_REALTIME, &mut t);
            (t.tv_sec % 60) as u64 * 1000 + t.tv_nsec as u64 / 1_000_000
        };
        let long = if self.settings["clock"]["showSeconds"] == true {
            1000
        } else {
            60000
        };
        let mut at = Instant::now() + Duration::from_millis(long - into % long + 5);
        if self.moving()
            && self
                .screens
                .iter()
                .filter_map(|s| s.view.as_ref())
                .any(|v| v.sheet.configured && v.sheet.ready)
        {
            at = at.min(self.stepped + self.pace());
        }
        let waits = [
            self.again,
            self.renewal(),
            self.held.map(|h| h.1),
            self.hold.map(|h| h.1 + HOLD),
            self.leaving.map(|t| t + Duration::from_secs_f32(ROTTING)),
            (self.lock.is_none() && !self.refused).then(|| self.start + PATIENCE),
            (self.secure && self.touched.elapsed() < DROWSY && !self.runs(What::Music))
                .then(|| self.tuned + Duration::from_secs(5)),
        ];
        waits
            .into_iter()
            .flatten()
            .chain(self.errands.iter().map(|e| e.until))
            .fold(at, Instant::min)
    }
}

pub fn run() -> Result<()> {
    // SAFETY: a plain request; without it a crash would write the password to the disk.
    unsafe {
        libc::setrlimit(
            libc::RLIMIT_CORE,
            &libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            },
        )
    };
    std::fs::create_dir_all(theme::runtime().join("birthday"))?;
    // Without it the lock still locks: only a sleep is refused.
    let listener = ipc::listen(ipc::LOCK)
        .inspect_err(|e| eprintln!("lock: {e}"))
        .ok();
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Lock>(&conn)?;
    let qh = queue.handle();
    let _seat: WlSeat = globals.bind(&qh, 5..=7, ())?;
    let settings = theme::settings();
    let services = match std::env::var("BIRTHDAY_LOCK_PAM_SERVICE") {
        Ok(name) if !name.is_empty() => vec![("/etc/pam.d".into(), name)],
        // Ours comes with the shell, so an older one brings back the file that fits it.
        _ => vec![
            (theme::scripts().join("../pam"), "unlock".into()),
            ("/etc/pam.d".into(), "swaylock".into()),
        ],
    };
    let now = Instant::now();
    let mut lock = Lock {
        compositor: globals.bind(&qh, 4..=6, ())?,
        shm: globals.bind(&qh, 1..=1, ())?,
        manager: globals.bind(&qh, 1..=1, ())?,
        shapes: globals.bind(&qh, 1..=1, ()).ok(),
        pointer: None,
        shape: None,
        keyboard: None,
        keys: Keys::new(),
        held: None,
        repeat: (Duration::from_millis(400), Duration::from_millis(40)),
        under: None,
        mouse: (0.0, 0.0),
        hold: None,
        screens: vec![],
        inks: theme::palette(&settings),
        tempo: theme::tempo(&settings) * f32::from(u8::from(!crate::host::game())),
        settings,
        instant: on("BIRTHDAY_LOCK_INSTANT"),
        start: now,
        stepped: now,
        touched: now,
        minute: String::new(),
        today: -1,
        events: vec![],
        tune: String::new(),
        tuned: now - Duration::from_secs(5),
        lock: None,
        secure: false,
        refused: false,
        services,
        service: 0,
        asked: None,
        asked_at: now,
        again: None,
        armed: false,
        checking: false,
        prompted: false,
        broken: false,
        notice: String::new(),
        heard: String::new(),
        fresh: false,
        secret: Secret::new(),
        wrong: None,
        doubt: on("BIRTHDAY_BEFORE_SLEEP"),
        stale: false,
        mute: false,
        errands: vec![],
        leaving: None,
        qh,
    };
    for global in globals.contents().clone_list() {
        lock.met(
            globals.registry(),
            global.name,
            &global.interface,
            global.version,
        );
    }
    queue.roundtrip(&mut lock)?;
    lock.ask();

    while lock.tick() {
        if lock.refused {
            return Err("not locked".into());
        }
        let sent = crate::soon(conn.flush())?;
        let Some(guard) = queue.prepare_read() else {
            queue.dispatch_pending(&mut lock)?;
            continue;
        };
        let wait = lock.next().saturating_duration_since(Instant::now());
        let wait = Timespec {
            tv_sec: wait.as_secs() as i64,
            tv_nsec: i64::from(wait.subsec_nanos()),
        };
        let ready: Vec<bool> = {
            let mut fds: Vec<BorrowedFd> = vec![guard.connection_fd()];
            fds.extend(lock.asked.as_ref().map(Asked::fd));
            fds.extend(listener.as_ref().map(|l| l.as_fd()));
            fds.extend(lock.errands.iter().map(|e| e.from.as_fd()));
            let mut fds: Vec<_> = fds
                .into_iter()
                .enumerate()
                .map(|(i, fd)| PollFd::from_borrowed_fd(fd, crate::awaited(sent || i > 0)))
                .collect();
            match poll(&mut fds, Some(&wait)) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
            fds.iter().map(|f| !f.revents().is_empty()).collect()
        };
        let mut ready = ready.into_iter();
        if ready.next() == Some(true) {
            crate::soon(guard.read())?;
        } else {
            drop(guard);
        }
        // In the order they were given in, and before anything can start or end one of them.
        let pam = lock.asked.is_some() && ready.next() == Some(true);
        let called = listener.is_some() && ready.next() == Some(true);
        let back: Vec<bool> = ready.collect();
        for i in (0..back.len()).rev().filter(|i| back[*i]) {
            lock.collect(i);
        }
        if let Some(l) = listener.as_ref().filter(|_| called) {
            ipc::answer(l, |args| lock.told(args));
        }
        if pam {
            lock.hear();
        }
        queue.dispatch_pending(&mut lock)?;
    }

    // The only place that gives the session back.
    if let Some(l) = lock.lock.take() {
        l.unlock_and_destroy();
        lock.screens.clear();
        queue.roundtrip(&mut lock)?;
    }
    // After it, or the one that watches would take a crash in between for an unlock.
    let _ = std::fs::remove_file(ready_file());
    Ok(())
}

delegate_noop!(Lock: ignore WlCompositor);
delegate_noop!(Lock: ignore WlShm);
delegate_noop!(Lock: ignore WlShmPool);
delegate_noop!(Lock: ignore ExtSessionLockManagerV1);
delegate_noop!(Lock: ignore WpCursorShapeManagerV1);
delegate_noop!(Lock: ignore WpCursorShapeDeviceV1);

impl Lock {
    fn met(&mut self, registry: &WlRegistry, number: u32, interface: &str, version: u32) {
        if interface == "wl_output" && !self.screens.iter().any(|s| s.number == number) {
            let output = registry.bind(number, version.min(4), &self.qh, ());
            self.screens.push(Screen {
                number,
                name: String::new(),
                size: (0, 0),
                output,
                view: None,
            });
            // One that is plugged in now is locked too.
            self.cover(self.screens.len() - 1);
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Lock {
    fn event(
        lock: &mut Self,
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
            } => lock.met(registry, name, &interface, version),
            wl_registry::Event::GlobalRemove { name } => {
                lock.screens.retain(|s| s.number != name);
                // The words may have to move.
                lock.stir();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for Lock {
    fn event(
        lock: &mut Self,
        _: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => {
                lock.secure = true;
                if let Err(e) = std::fs::write(ready_file(), "") {
                    eprintln!("lock: {}: {e}", ready_file().display());
                }
            }
            ext_session_lock_v1::Event::Finished => {
                eprintln!("lock: the compositor refused the session lock");
                lock.refused = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, ()> for Lock {
    fn event(
        lock: &mut Self,
        role: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            role.ack_configure(serial);
            if let Some(v) = lock
                .screens
                .iter_mut()
                .filter_map(|s| s.view.as_mut())
                .find(|v| v.sheet.layer == *role)
            {
                v.sheet.fit(width as usize, height as usize);
                if !v.sheet.configured {
                    (v.sheet.configured, v.born) = (true, Instant::now());
                }
            }
        }
    }
}

impl Dispatch<WlSurface, ()> for Lock {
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

impl Dispatch<WlOutput, ()> for Lock {
    fn event(
        lock: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(s) = lock.screens.iter_mut().find(|s| s.output == *output) {
            match event {
                wl_output::Event::Mode { width, height, .. } => s.size = (width, height),
                wl_output::Event::Name { name } => s.name = name,
                _ => {}
            }
        }
    }
}

impl Dispatch<WlBuffer, ()> for Lock {
    fn event(
        lock: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            for v in lock.screens.iter_mut().filter_map(|s| s.view.as_mut()) {
                v.sheet.released(buffer);
            }
        }
    }
}

impl Dispatch<WlCallback, WlSurface> for Lock {
    fn event(
        lock: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        surface: &WlSurface,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event
            && let Some(v) = lock
                .screens
                .iter_mut()
                .filter_map(|s| s.view.as_mut())
                .find(|v| v.sheet.surface == *surface)
        {
            v.sheet.ready = true;
        }
    }
}

impl Dispatch<WlSeat, ()> for Lock {
    fn event(
        lock: &mut Self,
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
                lock.shape
                    .take()
                    .iter()
                    .for_each(WpCursorShapeDeviceV1::destroy);
                lock.pointer.take().iter().for_each(WlPointer::release);
            } else if lock.pointer.is_none() {
                let pointer = seat.get_pointer(qh, ());
                lock.shape = lock
                    .shapes
                    .as_ref()
                    .map(|s| s.get_pointer(&pointer, qh, ()));
                lock.pointer = Some(pointer);
            }
            if !has.contains(wl_seat::Capability::Keyboard) {
                lock.keyboard.take().iter().for_each(WlKeyboard::release);
                lock.held = None;
            } else if lock.keyboard.is_none() {
                lock.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Lock {
    fn event(
        lock: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                (lock.under, lock.mouse) = (Some(surface), (surface_x, surface_y));
                if let Some(shape) = &lock.shape {
                    shape.set_shape(serial, Shape::Default);
                }
                lock.stir();
            }
            wl_pointer::Event::Leave { .. } => (lock.under, lock.hold) = (None, None),
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                let old = lock.cell();
                lock.mouse = (surface_x, surface_y);
                if old != lock.cell() {
                    lock.wake();
                }
            }
            wl_pointer::Event::Button { state, .. } => {
                lock.wake();
                lock.hold = None;
                if state == WEnum::Value(wl_pointer::ButtonState::Pressed) && lock.leaving.is_none()
                {
                    let at = lock.cell();
                    let view = lock
                        .screens
                        .iter()
                        .filter_map(|s| s.view.as_ref())
                        .find(|v| lock.under.as_ref() == Some(&v.sheet.surface));
                    match view
                        .and_then(|v| v.hits.iter().find(|h| h.has(at)))
                        .map(|h| h.act.clone())
                    {
                        Some(Act::Lock(what @ ("previous" | "toggle" | "next"))) => lock.run(what),
                        Some(Act::Lock(what)) => lock.hold = Some((what, Instant::now())),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Lock {
    fn event(
        lock: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { fd, size, .. } => lock.keys.load(fd, size as usize),
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                lock.keys
                    .mask(mods_depressed, mods_latched, mods_locked, group);
                lock.stir();
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                // At 0 no key repeats: not for as long as anybody holds one.
                let delay = if rate == 0 { i32::MAX } else { delay.max(1) };
                lock.repeat = (
                    Duration::from_millis(delay as u64),
                    Duration::from_millis(1000 / rate.clamp(1, 200) as u64),
                );
            }
            wl_keyboard::Event::Key { key, state, .. } => {
                if state == WEnum::Value(wl_keyboard::KeyState::Pressed) {
                    lock.held = lock
                        .keys
                        .repeats(key)
                        .then(|| (key, Instant::now() + lock.repeat.0));
                    lock.press(key);
                } else if lock.held.is_some_and(|h| h.0 == key) {
                    lock.held = None;
                }
            }
            wl_keyboard::Event::Leave { .. } => lock.held = None,
            _ => {}
        }
    }
}
