//! `birthday-shell call TARGET FUNCTION [ARGUMENT…]`: what the keys and the scripts ask with.
use crate::{App, Mode, Result, light, music, notes, set, timer};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

pub fn socket(name: &str) -> Result<PathBuf> {
    // Only there: a fixed name under a shared /tmp is another user's to claim.
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .ok_or("XDG_RUNTIME_DIR is not set")?;
    Ok(PathBuf::from(dir).join(name))
}

pub const SHELL: &str = "birthday-shell.sock";
pub const LOCK: &str = "birthday/lock.sock";

pub fn listen(name: &str) -> Result<UnixListener> {
    let path = socket(name)?;
    if UnixStream::connect(&path).is_ok() {
        return Err(format!("{name} is already in use").into());
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

pub fn call(args: &[String]) -> Result<()> {
    if args.len() < 2 {
        return Err("usage: birthday-shell call TARGET FUNCTION [ARGUMENT…]".into());
    }
    let mut stream = UnixStream::connect(socket(if args[0] == "lock" { LOCK } else { SHELL })?)
        .map_err(|_| "birthday-shell is not running")?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(args.join("\0").as_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    if !reply.is_empty() {
        println!("{reply}");
    }
    if reply.starts_with("error") {
        Err(reply.into())
    } else {
        Ok(())
    }
}

/// Everybody that asks something, and what `reply` makes of it.
pub fn answer(listener: &UnixListener, mut reply: impl FnMut(&[&str]) -> String) {
    while let Ok((mut stream, _)) = listener.accept() {
        // The other end is our own `call`, which writes everything at once.
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let mut text = String::new();
        if (&mut stream).take(65536).read_to_string(&mut text).is_ok() {
            let args: Vec<&str> = text.split('\0').collect();
            let _ = stream.write_all(reply(&args).as_bytes());
        }
    }
}

pub fn ask(app: &mut App, args: &[&str]) -> String {
    let done = String::new;
    let number = |t: &str| t.trim().parse::<u32>().unwrap_or(0);
    match args {
        // What scripts/birthday-ipc.sh passes on: a panel, or a word about one.
        ["cmd", "close"] | ["panel", "close"] => app.close(),
        ["cmd", "launcher-query", text @ ..] => {
            app.open(Mode::Launcher);
            if let Some(p) = &mut app.panel {
                p.query = text.join(" ");
            }
        }
        // A page of the settings: pressing the key of the one that is open closes it.
        ["panel", ask, "settings", page] => {
            let page = set::PAGES
                .iter()
                .position(|p| {
                    p == page
                        || (*p == "keys" && *page == "keybinds")
                        || (*p == "wall" && *page == "wallpaper")
                })
                .unwrap_or(0);
            let keep = *ask == "open" || app.page != page;
            app.page = page;
            return panel(app, "settings", keep);
        }
        ["cmd" | "panel", "open", name] => return panel(app, name, true),
        ["cmd" | "panel", "toggle", name] | ["cmd", name] => return panel(app, name, false),
        ["panel", "current"] => return current(app),
        ["caffeine", "toggle"] => {
            app.host.toggle_caffeine();
            app.redraw_bar();
            return app.host.caffeine().to_string();
        }
        ["caffeine", "active"] => return app.host.caffeine().to_string(),
        // The keys of the night light and of the recorder open what there is to choose.
        ["night", "toggle"] => return panel(app, "display", false),
        ["recorder", "toggle"] => return panel(app, "screen-recorder", false),
        ["power", "toggle"] => light::power(app, "toggle"),
        ["recorder", "status"] => {
            return format!(
                "{} {}",
                if app.capture.state.is_empty() {
                    "idle"
                } else {
                    &app.capture.state
                },
                app.capture.seconds()
            );
        }
        ["timer", "start", seconds] => timer::act(app, "start", number(seconds).into()),
        ["timer", what @ ("pause" | "resume" | "cancel")] => timer::act(app, what, 0),
        ["timer", "get"] => {
            return format!(
                "{} {}",
                if app.timer.alert {
                    "alert"
                } else if app.timer.paused {
                    "paused"
                } else if app.timer.running {
                    "running"
                } else {
                    "idle"
                },
                app.timer.remaining()
            );
        }
        ["music", "toggle"] => music::control(app, "PlayPause"),
        ["music", "next"] => music::control(app, "Next"),
        ["music", "previous"] => music::control(app, "Previous"),
        // For the lock screen, which has no bus of its own.
        ["music", "line"] => {
            return app.music.now().map_or(done(), |p| {
                format!(
                    "{} {} - {}",
                    if p.playing { "||" } else { "|>" },
                    p.artist,
                    p.title
                )
            });
        }
        ["notification", "clear_all"] => notes::clear(app),
        ["notification", "unread"] => return app.notes.unread().to_string(),
        ["shell", "status"] => return "ready".into(),
        _ => return "error: unknown request".into(),
    }
    done()
}

fn current(app: &App) -> String {
    app.panel
        .as_ref()
        .map_or("normal", |p| p.mode.name())
        .into()
}

fn panel(app: &mut App, name: &str, keep: bool) -> String {
    let Some(mode) = Mode::named(name) else {
        return format!("error: unknown panel {name}");
    };
    if keep {
        app.open(mode)
    } else {
        app.toggle(mode)
    }
    current(app)
}
