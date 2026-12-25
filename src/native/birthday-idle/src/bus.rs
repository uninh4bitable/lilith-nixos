//! logind owns the deadline. Hold its delay FD across --instant until the
//! compositor acknowledges the lock. A failure leaves logind's deadline intact.
use crate::{Action, Jobs, Result};
use dbus::{
    Message, MessageType,
    arg::PropMap,
    blocking::{
        Connection,
        stdintf::org_freedesktop_dbus::{Properties, RequestNameReply},
    },
    channel::BusType,
    channel::{Channel, Sender, default_reply},
};
use rustix::event::{PollFd, PollFlags};
use std::{
    collections::BTreeMap,
    os::fd::{BorrowedFd, OwnedFd},
    path::Path,
    time::Duration,
};

const LOGIN: &str = "org.freedesktop.login1";
const ROOT: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SAVER: &str = "org.freedesktop.ScreenSaver";
const DBUS: &str = "org.freedesktop.DBus";
const TIMEOUT: Duration = Duration::from_secs(2);

fn connect(kind: BusType) -> Result<Connection> {
    let mut channel = Channel::get_private(kind)?;
    channel.set_watch_enabled(true);
    Ok(Connection::from(channel))
}

pub fn watch(bus: &Connection) -> PollFd<'_> {
    let watch = bus.channel().watch();
    let mut events = PollFlags::IN;
    if watch.write {
        events |= PollFlags::OUT;
    }
    // SAFETY: the private channel owns this socket. Only this thread can
    // dispatch it and the poll borrow ends before the next dispatch.
    PollFd::from_borrowed_fd(unsafe { BorrowedFd::borrow_raw(watch.fd) }, events)
}

fn inhibit(bus: &Connection) -> Result<OwnedFd> {
    let (fd,): (OwnedFd,) = bus.with_proxy(LOGIN, ROOT, TIMEOUT).method_call(
        MANAGER,
        "Inhibit",
        (
            "sleep",
            "Birthday",
            "Wait for Wayland session lock",
            "delay",
        ),
    )?;
    Ok(rustix::io::fcntl_dupfd_cloexec(fd, 3)?)
}

fn idle_blocked(list: &str) -> bool {
    list.split(':').any(|name| name == "idle")
}

pub struct Login {
    pub bus: Connection,
    owner: String,
    session: String,
    delay: Option<OwnedFd>,
    sleeping: bool,
    idle_block: bool,
}

impl Login {
    pub fn connect() -> Result<Self> {
        let bus = connect(BusType::System)?;
        bus.add_match_no_cb("type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.login1'")?;
        let proxy = bus.with_proxy(LOGIN, ROOT, TIMEOUT);
        let (path,): (dbus::Path<'static>,) =
            proxy.method_call(MANAGER, "GetSession", ("auto",))?;
        let (owner,): (String,) = bus
            .with_proxy(DBUS, "/org/freedesktop/DBus", TIMEOUT)
            .method_call(DBUS, "GetNameOwner", (LOGIN,))?;
        for rule in [
            format!("interface='{MANAGER}',path='{ROOT}',member='PrepareForSleep'"),
            format!("interface='org.freedesktop.login1.Session',path='{path}',member='Lock'"),
            format!(
                "interface='org.freedesktop.DBus.Properties',path='{ROOT}',member='PropertiesChanged',arg0='{MANAGER}'"
            ),
        ] {
            bus.add_match_no_cb(&format!("type='signal',sender='{LOGIN}',{rule}"))?;
        }
        let delay = Some(inhibit(&bus)?);
        let blocked: String = proxy.get(MANAGER, "BlockInhibited")?;
        Ok(Self {
            bus,
            owner,
            session: path.to_string(),
            delay,
            sleeping: false,
            idle_block: idle_blocked(&blocked),
        })
    }
    pub fn blocked(&self) -> bool {
        self.idle_block || self.sleeping
    }

    pub fn dispatch(&mut self, scripts: &Path, jobs: &mut Jobs) -> Result<()> {
        while let Some(m) = self.bus.channel().pop_message() {
            if m.msg_type() != MessageType::Signal {
                continue;
            }
            let Some(sender) = m.sender() else { continue };
            let Some(member) = m.member() else { continue };
            if &*sender == DBUS && &*member == "NameOwnerChanged" && m.get1::<&str>() == Some(LOGIN)
            {
                return Err("logind changed owner, reconnecting".into());
            }
            if *sender != self.owner {
                continue;
            }
            let Some(path) = m.path() else { continue };
            match &*member {
                "PrepareForSleep" if &*path == ROOT => {
                    let sleeping = m.read1::<bool>()?;
                    if sleeping == self.sleeping {
                        continue;
                    }
                    self.sleeping = sleeping;
                    if sleeping {
                        // Do not release for an already-running, unconfirmed lock.
                        // --instant joins it, clears stale input and invalidates PAM.
                        match Action::Prepare.command(scripts).status() {
                            Ok(s) if s.success() => {
                                self.delay.take();
                            }
                            result => eprintln!("Lock unconfirmed before sleep: {result:?}"),
                        }
                    } else {
                        if self.delay.is_none() {
                            self.delay = Some(inhibit(&self.bus)?);
                        }
                        jobs.start(Action::On, scripts)?;
                    }
                }
                "PropertiesChanged" if &*path == ROOT => {
                    if let Ok((MANAGER, changed, _)) = m.read3::<&str, PropMap, Vec<String>>() {
                        if let Some(value) =
                            changed.get("BlockInhibited").and_then(|v| v.0.as_str())
                        {
                            self.idle_block = idle_blocked(value);
                        }
                    }
                }
                "Lock" if *path == self.session => jobs.start(Action::Lock, scripts)?,
                _ => {}
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Cookies {
    sequence: u32,
    entries: BTreeMap<u32, String>,
}
impl Cookies {
    fn add(&mut self, owner: &str) -> u32 {
        loop {
            self.sequence = self.sequence.wrapping_add(1).max(1);
            if let std::collections::btree_map::Entry::Vacant(slot) =
                self.entries.entry(self.sequence)
            {
                slot.insert(owner.to_owned());
                return self.sequence;
            }
        }
    }
    fn remove(&mut self, owner: &str, cookie: u32) {
        if self.entries.get(&cookie).is_some_and(|name| name == owner) {
            self.entries.remove(&cookie);
        }
    }
}

pub struct Screensaver {
    pub bus: Connection,
    cookies: Cookies,
}
impl Screensaver {
    pub fn connect() -> Result<Self> {
        let bus = connect(BusType::Session)?;
        if bus.request_name(SAVER, false, false, false)? == RequestNameReply::InQueue {
            eprintln!("Another ScreenSaver provider is active, queued for ownership");
        }
        Ok(Self {
            bus,
            cookies: Cookies::default(),
        })
    }
    pub fn blocked(&self) -> bool {
        !self.cookies.entries.is_empty()
    }
    fn reply(&mut self, m: &Message, sender: &str) -> Option<Message> {
        match m.member().as_deref()? {
            "Inhibit" if m.read2::<&str, &str>().is_ok() => {
                Some(m.return_with_args((self.cookies.add(sender),)))
            }
            "UnInhibit" => {
                self.cookies.remove(sender, m.get1()?);
                Some(m.method_return())
            }
            "GetActive" => {
                let secure = std::env::var_os("XDG_RUNTIME_DIR")
                    .is_some_and(|dir| Path::new(&dir).join("birthday/lock.secure").is_file());
                Some(m.return_with_args((secure,)))
            }
            _ => None,
        }
    }
    pub fn dispatch(&mut self) -> Result<()> {
        const OWNERS: &str = "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg2=''";
        while let Some(m) = self.bus.channel().pop_message() {
            let Some(sender) = m.sender() else { continue };
            let was_blocked = self.blocked();
            if &*sender == DBUS && m.member().is_some_and(|v| &*v == "NameOwnerChanged") {
                if let Ok((name, _, "")) = m.read3::<&str, &str, &str>() {
                    self.cookies.entries.retain(|_, s| s != name);
                }
            } else if m.msg_type() == MessageType::MethodCall {
                let mut response = None;
                if m.interface().is_some_and(|v| &*v == SAVER)
                    && m.path().is_some_and(|p| {
                        matches!(&*p, "/ScreenSaver" | "/org/freedesktop/ScreenSaver")
                    })
                {
                    response = self.reply(&m, &sender);
                }
                if let Some(reply) = response.or_else(|| default_reply(&m)) {
                    self.bus
                        .send(reply)
                        .map_err(|_| "ScreenSaver reply failed")?;
                }
            }
            if !was_blocked && self.blocked() {
                self.bus.add_match_no_cb(OWNERS)?;
                // Close the disconnect-before-subscription race.
                let (alive,): (bool,) = self
                    .bus
                    .with_proxy(DBUS, "/org/freedesktop/DBus", TIMEOUT)
                    .method_call(DBUS, "NameHasOwner", (&*sender,))?;
                if !alive {
                    self.cookies.entries.clear();
                    self.bus.remove_match_no_cb(OWNERS)?;
                }
            } else if was_blocked && !self.blocked() {
                self.bus.remove_match_no_cb(OWNERS)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_idle_blocks_and_only_owner_releases() {
        assert!(idle_blocked("shutdown:idle:sleep"));
        assert!(!idle_blocked("sleep:handle-lid-switch"));
        let mut c = Cookies::default();
        let id = c.add(":1.1");
        c.remove(":1.2", id);
        assert_eq!(c.entries.len(), 1);
        c.remove(":1.1", id);
        assert!(c.entries.is_empty());
    }
}
