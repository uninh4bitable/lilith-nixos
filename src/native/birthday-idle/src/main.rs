//! Wayland owns idle time. One poll sleeps until a protocol event, settings
//! replacement or child exit. The separate locker owns PAM and session lock.
mod bus;
mod idle;

use bus::{Login, Screensaver};
use idle::{Idle, Timers};
use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::inotify,
    process::{Pid, PidfdFlags, pidfd_open},
};
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;
use wayland_client::backend::WaylandError;
use wayland_client::{Connection, globals::registry_queue_init};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Lock,
    Sleep,
    Off,
    On,
    Prepare,
}

impl Action {
    fn command(self, scripts: &Path) -> Command {
        // Keep the locker, PAM and its crash watcher outside the idle unit.
        // Restarting the timer service must never kill a live unlock UI.
        let mut cmd = if matches!(self, Self::On | Self::Off) {
            Command::new(scripts.join("dpms.sh"))
        } else {
            let mut scope = Command::new("systemd-run");
            scope
                .args(["--user", "--scope", "--quiet", "--collect", "--"])
                .arg(scripts.join("birthday-lock.sh"));
            scope
        };
        match self {
            Self::Prepare => {
                cmd.arg("--instant");
            }
            Self::Sleep => {
                cmd.arg("--suspend");
            }
            Self::Off => {
                cmd.arg("off");
            }
            Self::On => {
                cmd.arg("on");
            }
            Self::Lock => {}
        }
        cmd
    }
}

struct Job {
    child: Child,
    fd: OwnedFd,
    action: Action,
}
#[derive(Default)]
struct Jobs {
    running: Vec<Job>,
    next_dpms: Option<Action>,
}

impl Jobs {
    fn start(&mut self, action: Action, scripts: &Path) -> Result<()> {
        if matches!(action, Action::On | Action::Off) {
            if let Some(current) = self
                .running
                .iter()
                .find(|j| matches!(j.action, Action::On | Action::Off))
            {
                self.next_dpms = (current.action != action).then_some(action);
                return Ok(());
            }
        }
        if self.running.iter().any(|j| j.action == action) {
            return Ok(());
        }
        let child = action.command(scripts).spawn()?;
        let fd = pidfd_open(Pid::from_child(&child), PidfdFlags::empty())?;
        self.running.push(Job { child, fd, action });
        Ok(())
    }

    fn reap(&mut self, scripts: &Path) -> Result<()> {
        for i in (0..self.running.len()).rev() {
            if let Some(status) = self.running[i].child.try_wait()? {
                let job = self.running.swap_remove(i);
                if !status.success() {
                    eprintln!("{:?} returned {status}", job.action);
                }
            }
        }
        if let Some(next) = self.next_dpms.take() {
            self.start(next, scripts)?;
        }
        Ok(())
    }
}

fn changed(notify: &OwnedFd) -> bool {
    let mut buf = [MaybeUninit::<u8>::uninit(); 4096];
    let mut reader = inotify::Reader::new(notify, &mut buf);
    let mut reload = false;
    while let Ok(ev) = reader.next() {
        reload |= ev
            .file_name()
            .is_none_or(|n| n.to_bytes() == b"settings.json");
    }
    reload
}

fn run(minute_ms: u32) -> Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("missing HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let scripts = config.join("birthday/shell/scripts");
    let settings = config.join("birthday/settings.json");
    let notify = inotify::init(inotify::CreateFlags::NONBLOCK | inotify::CreateFlags::CLOEXEC)?;
    inotify::add_watch(
        &notify,
        config.join("birthday"),
        inotify::WatchFlags::CLOSE_WRITE
            | inotify::WatchFlags::MOVED_TO
            | inotify::WatchFlags::DELETE,
    )?;
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Idle>(&conn)?;
    let mut idle = Idle::new(
        &globals,
        queue.handle(),
        Timers::load(&settings).unwrap_or_default(),
        minute_ms,
    )?;
    let mut login = Login::connect()?;
    let mut saver = Screensaver::connect()?;
    let mut jobs = Jobs::default();
    queue.roundtrip(&mut idle)?;
    eprintln!("Listening for Wayland idle and logind sleep events");
    loop {
        let was_inhibited = login.blocked() || saver.blocked();
        login.dispatch(&scripts, &mut jobs)?;
        saver.dispatch()?;
        let blocked = login.blocked() || saver.blocked();
        if was_inhibited != blocked {
            idle.reset();
        }
        queue.dispatch_pending(&mut idle)?;
        for action in idle.actions.drain(..) {
            if !blocked || action == Action::On {
                jobs.start(action, &scripts)?;
            }
        }
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        // A busy compositor takes nothing just now, or has sent half of something: wait, do not end.
        let busy = |e: &WaylandError| matches!(e, WaylandError::Io(e) if e.kind() == std::io::ErrorKind::WouldBlock);
        let room = match conn.flush() {
            Err(e) if busy(&e) => PollFlags::OUT,
            sent => sent.map(|()| PollFlags::empty())?,
        };
        let mut fds = vec![
            PollFd::new(&conn, PollFlags::IN | room),
            PollFd::new(&notify, PollFlags::IN),
            bus::watch(&login.bus),
            bus::watch(&saver.bus),
        ];
        fds.extend(
            jobs.running
                .iter()
                .map(|job| PollFd::new(&job.fd, PollFlags::IN)),
        );
        match poll(&mut fds, None) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(err) => return Err(err.into()),
            Ok(_) => {}
        }
        if fds[..4].iter().any(|fd| {
            fd.revents()
                .intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL)
        }) {
            return Err("desktop connection closed".into());
        }
        if fds[0].revents().contains(PollFlags::IN) {
            match guard.read() {
                Err(e) if !busy(&e) => return Err(e.into()),
                _ => {}
            }
        } else {
            drop(guard);
        }
        if fds[1].revents().contains(PollFlags::IN) && changed(&notify) {
            match Timers::load(&settings) {
                Ok(timers) => idle.update(timers),
                Err(e) => eprintln!("Keeping previous idle timers: {e}"),
            }
        }
        for (fd, bus) in fds[2..4].iter().zip([&login.bus, &saver.bus]) {
            if !fd.revents().is_empty() {
                bus.channel()
                    .read_write(Some(Duration::ZERO))
                    .map_err(|_| "D-Bus disconnected")?;
            }
        }
        if fds[4..].iter().any(|fd| !fd.revents().is_empty()) {
            jobs.reap(&scripts)?;
        }
    }
}

fn main() -> Result<()> {
    run(60_000)
}

#[cfg(test)]
mod fixture;
