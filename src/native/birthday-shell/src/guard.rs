//! `birthday-shell secure [--instant | --suspend]`: comes back once the session is locked, which
//! is what a sleep waits for. The lock screen itself is `birthday-shell lock`; between the two is
//! `birthday-shell guard`, that stays as long as the lock does and starts it again if it dies.
//!
//! Who guards holds a record lock, so there is no number of a process to go stale: the kernel says
//! whether there is one, and lets go of it however it ends. Its first byte is "I am the one", its
//! second "and `lock.secure` is not from an earlier time".
use crate::lock::ready_file;
use crate::{Result, ipc, theme};
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const STEP: Duration = Duration::from_millis(40);
const PATIENCE: Duration = Duration::from_secs(10);
/// After so many deaths the lock screen stays black: the compositor still keeps the session shut.
const LIVES: u32 = 4;

fn file(name: &str) -> PathBuf {
    theme::runtime().join("birthday").join(name)
}

fn open(name: &str) -> Result<File> {
    std::fs::create_dir_all(file(""))?;
    Ok(OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .mode(0o600)
        .open(file(name))?)
}

/// One byte of the file, taken or asked about.
fn record(file: &File, command: libc::c_int, byte: i64) -> Option<libc::flock> {
    // SAFETY: a plain structure of numbers, and a descriptor that is open.
    unsafe {
        let mut r: libc::flock = std::mem::zeroed();
        r.l_type = libc::F_WRLCK as _;
        r.l_whence = libc::SEEK_SET as _;
        (r.l_start, r.l_len) = (byte as _, 1);
        (libc::fcntl(file.as_raw_fd(), command, &mut r) == 0).then_some(r)
    }
}

fn mine(file: &File, byte: i64) -> bool {
    record(file, libc::F_SETLK, byte).is_some()
}

fn taken(file: &File, byte: i64) -> bool {
    record(file, libc::F_GETLK, byte).is_some_and(|r| r.l_type != libc::F_UNLCK as i16)
}

fn locked() -> bool {
    ready_file().exists()
}

fn until(most: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + most;
    while !done() {
        if Instant::now() > end {
            return false;
        }
        sleep(STEP);
    }
    true
}

/// `shell.sh`, as everything else starts it: an update while the session is locked is found too.
fn own(what: &str) -> Command {
    let mut c = Command::new(theme::scripts().join("shell.sh"));
    c.arg(what).stdin(Stdio::null());
    c
}

/// A word to the lock screen; nothing if it does not answer.
fn ask(what: &str) -> String {
    let said = || -> Result<String> {
        use std::io::Write;
        let mut s = UnixStream::connect(ipc::socket(ipc::LOCK)?)?;
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        s.write_all(format!("lock\0{what}").as_bytes())?;
        s.shutdown(std::net::Shutdown::Write)?;
        let mut reply = String::new();
        s.read_to_string(&mut reply)?;
        Ok(reply)
    };
    said().unwrap_or_default()
}

pub fn secure(how: Option<&str>) -> Result<()> {
    let asleep = how == Some("--instant");
    let held = open("guard")?;
    // A second time only for a sleep that came just as the lock was opening.
    for again in [false, true] {
        let word = match shut(&held, how.is_some(), asleep) {
            Err(_) if asleep && !again => continue,
            Err(e) => return Err(e),
            Ok(_) if how == Some("--suspend") => ask("suspend"),
            // One that was there may be half through a password.
            Ok(false) if asleep => ask("beforeSleep"),
            Ok(_) => return Ok(()),
        };
        match word.as_str() {
            "ok" => return Ok(()),
            // Somebody is typing, or the password is being looked at.
            "busy" => return Err("the lock screen is busy".into()),
            _ if !asleep => return Err("the lock screen does not answer".into()),
            _ => {
                if !until(Duration::from_secs(3), || !taken(&held, 0)) {
                    return Err("the lock screen neither stays nor goes".into());
                }
            }
        }
    }
    Err("the session does not stay locked".into())
}

/// Locks if nobody has, and waits until it is so. Whether it had to.
fn shut(held: &File, instant: bool, asleep: bool) -> Result<bool> {
    let mut guard: Option<Child> = None;
    if !taken(held, 0) {
        let log = open("lock.log")?;
        let mut c = own("guard");
        c.stdout(log.try_clone()?).stderr(log);
        if instant {
            // Before a sleep there is no time for the way in.
            c.env("BIRTHDAY_LOCK_INSTANT", "1");
        }
        if asleep {
            c.env("BIRTHDAY_BEFORE_SLEEP", "1");
        }
        guard = Some(c.spawn()?);
    }
    let mut gone = false;
    let safe = until(PATIENCE + Duration::from_secs(1), || {
        // Its end is looked at first, or it could lock and be missed.
        gone = !taken(held, 0)
            && guard
                .as_mut()
                .is_none_or(|g| g.try_wait().is_ok_and(|s| s.is_some()));
        gone || taken(held, 1) && locked()
    });
    if safe && !gone {
        Ok(guard.is_some())
    } else {
        Err(format!("not locked; see {}", file("lock.log").display()).into())
    }
}

pub fn guard() -> Result<()> {
    // Out of the terminal and the group of who asked: it stays, they do not.
    let _ = rustix::process::setsid();
    let held = open("guard")?;
    if !mine(&held, 0) {
        return Ok(());
    }
    let _ = std::fs::remove_file(ready_file());
    if !mine(&held, 1) {
        return Err("somebody else is on the second byte".into());
    }
    let mut instant = false;
    for life in 1..=LIVES {
        let mut c = own("lock");
        if instant {
            c.env("BIRTHDAY_LOCK_INSTANT", "1");
        }
        let mut screen = c.spawn()?;
        let mut ended = false;
        let safe = until(PATIENCE, || {
            ended = screen.try_wait().is_ok_and(|s| s.is_some());
            ended || locked()
        });
        if !safe {
            let _ = (screen.kill(), screen.wait());
            return Err("the lock screen did not lock in time".into());
        }
        let shut = locked();
        screen.wait()?;
        // It takes the mark away when it opens. Still there: it died, and the session is shut.
        if !locked() {
            return if shut {
                Ok(())
            } else {
                Err("the lock screen went before it locked".into())
            };
        }
        eprintln!("lock: died {life} of {LIVES} times");
        if life < LIVES {
            let _ = std::fs::remove_file(ready_file());
        }
        instant = true;
    }
    Err("the lock screen keeps dying; the session stays shut".into())
}
