//! The event loop. One thread, one poll(2): it sleeps until the compositor, a client, a timer or
//! the system clock has something to say, and never polls on a period.

use std::io::{ErrorKind, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::inotify;
use rustix::io::Errno;
use rustix::time::{
    Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
    timerfd_settime,
};
use serde_json::{Value, json};

use crate::color::{self, HwParams};
use crate::config::{self, Loaded, ProfileId, Settings};
use crate::engine::{self, Inputs, Plan};
use crate::schedule;
use crate::wayland::{CtmStatus, Wayland};

/// A discrete change (mode, profile, toggle) eases over this long.
const FADE: Duration = Duration::from_millis(1100);
/// From identity to the restored state when the daemon starts.
const STARTUP_FADE: Duration = Duration::from_millis(900);
const FRAME: Duration = Duration::from_millis(16);
/// Settings hit the disk this long after the last change, so a slider drag is one write.
const SAVE_DELAY: Duration = Duration::from_millis(1500);
const MAX_CLIENT_BUFFER: usize = 256 * 1024;

pub struct Paths {
    pub runtime: PathBuf,
    pub socket: PathBuf,
    pub lock: PathBuf,
    pub game_flag: PathBuf,
    pub xdg_runtime: PathBuf,
}

impl Paths {
    pub fn from_env() -> Result<Self, String> {
        let xdg = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
        let xdg = xdg.ok_or("XDG_RUNTIME_DIR is not set")?;
        let runtime = xdg.join("birthday-display");
        Ok(Self {
            socket: runtime.join("ipc.sock"),
            lock: runtime.join("lock"),
            game_flag: xdg.join("birthday-game-mode"),
            runtime,
            xdg_runtime: xdg,
        })
    }
}

struct Fade {
    from: HwParams,
    start: Instant,
    duration: Duration,
}

struct Client {
    stream: UnixStream,
    rbuf: Vec<u8>,
    wbuf: Vec<u8>,
}

pub struct Daemon {
    paths: Paths,
    settings_path: PathBuf,
    settings: Settings,
    save_at: Option<Instant>,
    game_mode: bool,

    wl: Wayland,

    plan: Plan,
    shown: HwParams,
    fade: Option<Fade>,
    committed: Option<[f64; 9]>,
    last_commit: Option<Instant>,
    commit_at: Option<Instant>,
    commits: u64,

    retry_at: Option<Instant>,
    retry_delay: Duration,
    sleep_offset: i64,

    rt_timer: OwnedFd,
    mono_timer: OwnedFd,
    notify: OwnedFd,
    wd_etc: Option<i32>,
    wd_runtime: Option<i32>,
    signals: OwnedFd,
    listener: UnixListener,
    clients: Vec<Client>,
    last_state: String,
    stop: bool,
    _lock: std::fs::File,
}

fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Milliseconds spent suspended since boot: BOOTTIME keeps counting through suspend,
/// MONOTONIC does not.
fn suspended_ms() -> i64 {
    let ms = |t: Timespec| t.tv_sec * 1000 + t.tv_nsec / 1_000_000;
    ms(rustix::time::clock_gettime(rustix::time::ClockId::Boottime))
        - ms(rustix::time::clock_gettime(
            rustix::time::ClockId::Monotonic,
        ))
}

fn smootherstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn signalfd() -> Result<OwnedFd, String> {
    // SAFETY: plain libc calls on a local sigset; the fd is owned immediately.
    unsafe {
        let mut mask: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut mask);
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut mask, sig);
        }
        if libc::sigprocmask(libc::SIG_BLOCK, &mask, std::ptr::null_mut()) != 0 {
            return Err("sigprocmask failed".into());
        }
        let fd = libc::signalfd(-1, &mask, libc::SFD_NONBLOCK | libc::SFD_CLOEXEC);
        if fd < 0 {
            return Err("signalfd failed".into());
        }
        Ok(OwnedFd::from_raw_fd(fd))
    }
}

fn lock_instance(path: &Path) -> Result<std::fs::File, String> {
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    // SAFETY: flock on an fd we own.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("another birthday-display is already running".into());
    }
    Ok(f)
}

fn connect_wayland() -> Result<Wayland, String> {
    // The unit can start a moment before the compositor accepts clients.
    let mut last = String::new();
    for attempt in 0..20 {
        match Wayland::connect() {
            Ok(w) => return Ok(w),
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_millis(250 + 50 * attempt));
    }
    Err(last)
}

impl Daemon {
    pub fn new(paths: Paths) -> Result<Self, String> {
        std::fs::create_dir_all(&paths.runtime)
            .map_err(|e| format!("{}: {e}", paths.runtime.display()))?;
        std::fs::set_permissions(&paths.runtime, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let lock = lock_instance(&paths.lock)?;

        schedule::init_timezone();
        let settings_path = config::settings_path().ok_or("cannot locate the config directory")?;
        let (settings, fresh) = match config::load(&settings_path) {
            Loaded::Existing(s) => (s, false),
            Loaded::Fresh(s) => (s, true),
        };
        if fresh {
            if let Some(from) = &settings.migrated_from {
                eprintln!(
                    "birthday-display: imported the {from} schedule {}–{}",
                    settings.night_light.start, settings.night_light.end
                );
            }
            config::save(&settings_path, &settings)
                .map_err(|e| format!("{}: {e}", settings_path.display()))?;
        }

        let wl = connect_wayland()?;

        let rt_timer = timerfd_create(
            TimerfdClockId::Realtime,
            TimerfdFlags::NONBLOCK | TimerfdFlags::CLOEXEC,
        )
        .map_err(|e| e.to_string())?;
        let mono_timer = timerfd_create(
            TimerfdClockId::Monotonic,
            TimerfdFlags::NONBLOCK | TimerfdFlags::CLOEXEC,
        )
        .map_err(|e| e.to_string())?;
        let notify = inotify::init(inotify::CreateFlags::NONBLOCK | inotify::CreateFlags::CLOEXEC)
            .map_err(|e| e.to_string())?;
        let changes = inotify::WatchFlags::CREATE
            | inotify::WatchFlags::MOVED_TO
            | inotify::WatchFlags::DELETE
            | inotify::WatchFlags::CLOSE_WRITE;
        let wd_etc = inotify::add_watch(&notify, "/etc", changes).ok();
        let wd_runtime = inotify::add_watch(&notify, &paths.xdg_runtime, changes).ok();
        let signals = signalfd()?;

        let _ = std::fs::remove_file(&paths.socket);
        let listener = UnixListener::bind(&paths.socket)
            .map_err(|e| format!("{}: {e}", paths.socket.display()))?;
        std::fs::set_permissions(&paths.socket, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;

        let game_mode = read_game_flag(&paths.game_flag);
        let inputs = Inputs {
            now: now_epoch(),
            game_mode,
        };
        let plan = engine::plan(&settings, &inputs);

        let mut d = Self {
            paths,
            settings_path,
            settings,
            save_at: None,
            game_mode,
            wl,
            plan,
            shown: HwParams::neutral(),
            fade: None,
            committed: None,
            last_commit: None,
            commit_at: None,
            commits: 0,
            retry_at: None,
            retry_delay: Duration::from_secs(5),
            sleep_offset: suspended_ms(),
            rt_timer,
            mono_timer,
            notify,
            wd_etc,
            wd_runtime,
            signals,
            listener,
            clients: Vec::new(),
            last_state: String::new(),
            stop: false,
            _lock: lock,
        };
        d.fade = Some(Fade {
            from: HwParams::neutral(),
            start: Instant::now(),
            duration: STARTUP_FADE,
        });
        Ok(d)
    }

    pub fn run(&mut self) -> Result<(), String> {
        self.update(true);
        let result = self.event_loop();
        self.shutdown();
        result
    }

    fn event_loop(&mut self) -> Result<(), String> {
        while !self.stop {
            self.wl.dispatch_pending()?;
            self.after_wayland();
            self.wl.flush()?;

            let mut fds: Vec<PollFd<'_>> = Vec::with_capacity(8 + self.clients.len());
            fds.push(PollFd::new(&self.signals, PollFlags::IN));
            fds.push(PollFd::from_borrowed_fd(self.wl.fd(), PollFlags::IN));
            fds.push(PollFd::new(&self.rt_timer, PollFlags::IN));
            fds.push(PollFd::new(&self.mono_timer, PollFlags::IN));
            fds.push(PollFd::new(&self.notify, PollFlags::IN));
            fds.push(PollFd::new(&self.listener, PollFlags::IN));
            let clients_at = fds.len();
            for c in &self.clients {
                let mut flags = PollFlags::IN;
                if !c.wbuf.is_empty() {
                    flags |= PollFlags::OUT;
                }
                fds.push(PollFd::new(&c.stream, flags));
            }
            match poll(&mut fds, None) {
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(e) => return Err(format!("poll: {e}")),
            }
            let ready: Vec<PollFlags> = fds.iter().map(|f| f.revents()).collect();
            drop(fds);
            let hit = |i: usize| ready.get(i).is_some_and(|r| !r.is_empty());

            if hit(0) {
                self.read_signals();
            }
            if hit(1) {
                if ready[1].intersects(PollFlags::HUP | PollFlags::ERR)
                    && !ready[1].contains(PollFlags::IN)
                {
                    return Err("compositor connection closed".into());
                }
                self.wl.read_and_dispatch()?;
                self.after_wayland();
            }
            if hit(2) {
                // Expired, or ECANCELED: the wall clock was set (or we resumed). update() re-plans.
                drain(&self.rt_timer);
            }
            if hit(3) {
                drain(&self.mono_timer);
            }
            if hit(4) {
                self.read_inotify();
            }
            if hit(5) {
                self.accept_clients();
            }
            let client_flags: Vec<PollFlags> = ready[clients_at..].to_vec();
            self.service_clients(&client_flags);

            let slept = suspended_ms();
            if slept - self.sleep_offset > 1500 {
                // Back from suspend: the display pipeline may have been rebuilt.
                self.committed = None;
            }
            self.sleep_offset = slept;
            self.update(false);
        }
        Ok(())
    }

    fn after_wayland(&mut self) {
        let st = &mut self.wl.state;
        if st.status == CtmStatus::Blocked && self.retry_at.is_none() {
            self.retry_at = Some(Instant::now() + self.retry_delay);
            self.retry_delay = (self.retry_delay * 2).min(Duration::from_secs(300));
        }
        if st.status == CtmStatus::Active {
            self.retry_delay = Duration::from_secs(5);
        }
        if st.dirty {
            // New output or regained ownership: the compositor holds identity there now.
            self.committed = None;
        }
        st.changed = false;
    }

    fn read_signals(&mut self) {
        let mut buf = [0u8; 128];
        while let Ok(n) = rustix::io::read(&self.signals, &mut buf) {
            if n == 0 {
                break;
            }
            self.stop = true;
        }
    }

    fn read_inotify(&mut self) {
        let mut buf = [MaybeUninit::<u8>::uninit(); 4096];
        let mut reader = inotify::Reader::new(&self.notify, &mut buf);
        let (mut tz, mut game) = (false, false);
        while let Ok(ev) = reader.next() {
            let name = ev.file_name().map(|n| n.to_bytes()).unwrap_or_default();
            if Some(ev.wd()) == self.wd_etc && name == b"localtime" {
                tz = true;
            } else if Some(ev.wd()) == self.wd_runtime && name == b"birthday-game-mode" {
                game = true;
            }
        }
        if tz {
            schedule::reload_timezone();
        }
        if game {
            self.game_mode = read_game_flag(&self.paths.game_flag);
        }
    }

    fn accept_clients(&mut self) {
        while let Ok((stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            let mut c = Client {
                stream,
                rbuf: Vec::new(),
                wbuf: Vec::new(),
            };
            let state = self.state_json();
            c.wbuf.extend_from_slice(state.as_bytes());
            c.wbuf.push(b'\n');
            self.clients.push(c);
        }
    }

    fn service_clients(&mut self, flags: &[PollFlags]) {
        let mut requests: Vec<(usize, Value)> = Vec::new();
        let mut drop_ids: Vec<usize> = Vec::new();
        for (i, c) in self.clients.iter_mut().enumerate() {
            let f = flags.get(i).copied().unwrap_or(PollFlags::empty());
            if f.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
                let mut chunk = [0u8; 4096];
                loop {
                    match c.stream.read(&mut chunk) {
                        Ok(0) => {
                            drop_ids.push(i);
                            break;
                        }
                        Ok(n) => c.rbuf.extend_from_slice(&chunk[..n]),
                        Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => {
                            drop_ids.push(i);
                            break;
                        }
                    }
                }
                while let Some(pos) = c.rbuf.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = c.rbuf.drain(..=pos).collect();
                    if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                        requests.push((i, v));
                    } else if !line.iter().all(u8::is_ascii_whitespace) {
                        c.wbuf.extend_from_slice(
                            b"{\"type\":\"error\",\"message\":\"invalid JSON\"}\n",
                        );
                    }
                }
                if c.rbuf.len() > MAX_CLIENT_BUFFER {
                    drop_ids.push(i);
                }
            }
            if !c.wbuf.is_empty() && flush_client(c).is_err() {
                drop_ids.push(i);
            }
        }
        for (i, req) in requests {
            if let Err(msg) = self.handle(&req) {
                if let Some(c) = self.clients.get_mut(i) {
                    let reply = json!({"type": "error", "message": msg}).to_string();
                    c.wbuf.extend_from_slice(reply.as_bytes());
                    c.wbuf.push(b'\n');
                }
            } else if req.get("cmd").and_then(Value::as_str) == Some("get") {
                let state = self.state_json();
                if let Some(c) = self.clients.get_mut(i) {
                    c.wbuf.extend_from_slice(state.as_bytes());
                    c.wbuf.push(b'\n');
                }
            }
        }
        drop_ids.sort_unstable();
        drop_ids.dedup();
        for i in drop_ids.into_iter().rev() {
            self.clients.remove(i);
        }
    }

    fn handle(&mut self, req: &Value) -> Result<(), String> {
        let now = now_epoch();
        let cmd = req
            .get("cmd")
            .and_then(Value::as_str)
            .ok_or("missing cmd")?;
        let before = self.settings.clone();
        match cmd {
            "get" => return Ok(()),
            "set" => {
                let patch = req.get("patch").ok_or("missing patch")?;
                self.settings.apply_patch(patch)?;
                // A moving slider follows the hand at once; a discrete change eases.
                if !req.get("preview").and_then(Value::as_bool).unwrap_or(false) {
                    self.begin_fade(FADE);
                }
            }
            "toggle" => {
                engine::toggle(&mut self.settings, now);
                self.begin_fade(FADE);
            }
            "hold" => {
                let state = match req.get("state").and_then(Value::as_str) {
                    Some("on") => Some(true),
                    Some("off") => Some(false),
                    Some("release") => {
                        self.settings.night_light.override_kind = config::Override::None;
                        self.settings.night_light.override_until = 0;
                        self.begin_fade(FADE);
                        self.settings_changed(&before);
                        return Ok(());
                    }
                    _ => return Err("hold: state must be on, off or release".into()),
                };
                engine::hold(&mut self.settings, now, state);
                self.begin_fade(FADE);
            }
            "reset" => {
                // Emergency: neutral at once, no fade.
                self.settings.night_light.mode = config::NightMode::Off;
                self.settings.night_light.override_kind = config::Override::None;
                self.settings.night_light.override_until = 0;
                self.settings.profile = ProfileId::Natural;
                self.fade = None;
            }
            "defaults" => {
                let migrated = self.settings.migrated_from.take();
                self.settings = Settings {
                    migrated_from: migrated,
                    ..Settings::default()
                };
                self.begin_fade(FADE);
            }
            "retry" => {
                self.retry_at = None;
                self.wl.retry();
            }
            other => return Err(format!("unknown cmd: {other}")),
        }
        self.settings_changed(&before);
        Ok(())
    }

    fn settings_changed(&mut self, before: &Settings) {
        if *before != self.settings {
            self.save_at = Some(Instant::now() + SAVE_DELAY);
        }
    }

    fn begin_fade(&mut self, duration: Duration) {
        self.fade = Some(Fade {
            from: self.shown,
            start: Instant::now(),
            duration,
        });
    }

    /// Re-plans and pushes whatever changed to the screen, the clients and the timers.
    fn update(&mut self, startup: bool) {
        let now = now_epoch();
        let before = self.settings.clone();
        if engine::expire_override(&mut self.settings, now) {
            self.begin_fade(FADE);
            self.settings_changed(&before);
        }
        let inputs = Inputs {
            now,
            game_mode: self.game_mode,
        };
        self.plan = engine::plan(&self.settings, &inputs);
        let mono = Instant::now();

        // ---- gamma ramps
        self.shown = match &self.fade {
            Some(f) => {
                let t = mono.saturating_duration_since(f.start).as_secs_f64()
                    / f.duration.as_secs_f64();
                if t >= 1.0 {
                    self.fade = None;
                    self.plan.hw
                } else {
                    f.from.lerp(self.plan.hw, smootherstep(t))
                }
            }
            None => self.plan.hw,
        };
        let matrix = color::quantize(&color::ctm(self.shown));
        let ctm_ok = self.wl.state.status == CtmStatus::Active;
        if ctm_ok && self.committed != Some(matrix) {
            let due = self.last_commit.map_or(mono, |t| t + FRAME);
            if due <= mono || startup {
                if self.wl.commit(&matrix) {
                    self.committed = Some(matrix);
                    self.commits += 1;
                    self.last_commit = Some(mono);
                }
                self.commit_at = None;
            } else {
                self.commit_at = Some(due);
            }
        }

        // ---- persistence
        if let Some(at) = self.save_at
            && at <= mono
        {
            self.save_at = None;
            if let Err(e) = config::save(&self.settings_path, &self.settings) {
                eprintln!(
                    "birthday-display: saving {}: {e}",
                    self.settings_path.display()
                );
            }
        }

        // ---- gamma retry after a block
        if let Some(at) = self.retry_at
            && at <= mono
        {
            self.retry_at = None;
            self.wl.retry();
        }

        self.broadcast();
        self.arm_timers(now, mono);
    }

    fn arm_timers(&mut self, now: i64, mono: Instant) {
        // Wall clock: the next schedule breakpoint, or while ramping the next visible step.
        // Always armed (a day out at most) so a clock change or resume still wakes us.
        let mut wake = self
            .plan
            .next_wake
            .unwrap_or(now + 86_400)
            .min(now + 86_400);
        if self.plan.ramping {
            let inputs = Inputs {
                now,
                game_mode: self.game_mode,
            };
            wake = wake.min(engine::next_visible_change(&self.settings, &inputs, wake));
        }
        let spec = Itimerspec {
            it_interval: Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            },
            it_value: Timespec {
                tv_sec: wake.max(now + 1),
                tv_nsec: 0,
            },
        };
        let _ = timerfd_settime(
            &self.rt_timer,
            TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET,
            &spec,
        );

        // Monotonic: animation frames, coalesced commits, debounced writes, retries.
        let mut next: Option<Instant> = None;
        let mut want = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n: Instant| n.min(t)));
            }
        };
        if self.fade.is_some() {
            want(Some(
                self.last_commit
                    .map_or(mono, |t| t + FRAME)
                    .max(mono + Duration::from_millis(1)),
            ));
        }
        want(self.commit_at);
        want(self.save_at);
        want(self.retry_at);
        let value = match next {
            Some(t) => {
                let d = t
                    .saturating_duration_since(mono)
                    .max(Duration::from_millis(1));
                Timespec {
                    tv_sec: d.as_secs() as i64,
                    tv_nsec: i64::from(d.subsec_nanos()),
                }
            }
            None => Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            },
        };
        let spec = Itimerspec {
            it_interval: Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            },
            it_value: value,
        };
        let _ = timerfd_settime(&self.mono_timer, TimerfdTimerFlags::empty(), &spec);
    }

    fn broadcast(&mut self) {
        if self.clients.is_empty() {
            return;
        }
        let state = self.state_json();
        if state == self.last_state {
            return;
        }
        for c in &mut self.clients {
            if c.wbuf.len() < MAX_CLIENT_BUFFER {
                c.wbuf.extend_from_slice(state.as_bytes());
                c.wbuf.push(b'\n');
                let _ = flush_client(c);
            }
        }
        self.last_state = state;
    }

    fn state_json(&self) -> String {
        let p = &self.plan;
        let s = &self.settings;
        let round_k = |m: f64| (color::kelvin(m) / 10.0).round() * 10.0;
        let presets: serde_json::Map<String, Value> = ProfileId::ALL
            .iter()
            .map(|id| {
                let params = config::preset(*id, &s.custom);
                let mut hw = params.hardware();
                // Previews show Adaptive at its evening white point, which is what sets it apart.
                if *id == ProfileId::Adaptive {
                    hw.mired = color::mired(engine::ADAPTIVE_EVENING_K);
                }
                let mut v = serde_json::to_value(params).unwrap_or(Value::Null);
                if let Value::Object(m) = &mut v {
                    m.insert("matrix".into(), json!(color::quantize(&color::ctm(hw))));
                }
                (id.as_str().to_owned(), v)
            })
            .collect();
        let outputs: Vec<Value> = self
            .wl
            .state
            .outputs
            .iter()
            .map(|o| json!({"name": o.name, "description": o.description}))
            .collect();
        let shown_params = config::preset(p.profile, &s.custom);
        json!({
            "type": "state",
            "settings": s,
            "night": {
                "phase": p.night.phase.as_str(),
                "active": p.night.level > 0.0,
                "level": (p.night.level * 1000.0).round() / 1000.0,
                "kelvin": round_k(p.night.mired),
                "fullKelvin": round_k(p.night.full_mired),
                "nextChange": p.night.next_change.map_or(0, |c| c.0),
                "nextChangeOn": p.night.next_change.is_some_and(|c| c.1),
            },
            "profile": {
                "shown": p.profile.as_str(),
                "kelvin": round_k(p.profile_mired),
                "params": shown_params,
                "shader": p.shader.is_some(),
                "shaderPaused": p.shader_paused,
            },
            "effective": {
                "kelvin": round_k(p.hw.mired),
                "saturation": (shown_params.saturation * 100.0).round() / 100.0,
                "matrix": color::quantize(&color::ctm(p.hw)),
            },
            "backend": {
                "ctm": self.wl.state.status.as_str(),
                "backend": self.wl.state.backend.as_str(),
                "protocolVersion": self.wl.state.version,
                "outputs": outputs,
                // Effects beyond warmth and brightness need a screen shader, which Lilith has not.
                "shader": if p.shader.is_some() {
                    "unavailable"
                } else if p.shader_paused {
                    "paused"
                } else {
                    "none"
                },
                "commits": self.commits,
            },
            "gameMode": self.game_mode,
            "presets": presets,
        })
        .to_string()
    }

    fn shutdown(&mut self) {
        // Destroying the gamma controls hands every output back to identity.
        self.wl.release();
        if self.save_at.is_some() {
            let _ = config::save(&self.settings_path, &self.settings);
        }
        let _ = std::fs::remove_file(&self.paths.socket);
    }
}

fn read_game_flag(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .map(|s| s.trim() == "on")
        .unwrap_or(false)
}

fn drain(fd: &impl AsFd) {
    let mut buf = [0u8; 8];
    let _ = rustix::io::read(fd, &mut buf);
}

fn flush_client(c: &mut Client) -> std::io::Result<()> {
    while !c.wbuf.is_empty() {
        match c.stream.write(&c.wbuf) {
            Ok(0) => return Err(std::io::Error::from(ErrorKind::WriteZero)),
            Ok(n) => {
                c.wbuf.drain(..n);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    if c.wbuf.len() > MAX_CLIENT_BUFFER {
        return Err(std::io::Error::other("client too slow"));
    }
    Ok(())
}
