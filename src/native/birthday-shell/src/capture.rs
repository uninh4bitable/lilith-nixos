//! The screen recorder. The work is done by scripts/screen-recorder.py in a unit of its own, which
//! outlives the shell; here it is started, told to stop, and shown.
use crate::grid::*;
use crate::host::Job;
use crate::notes::millis;
use crate::panel::{SIDE, TOP};
use crate::ui::{Act, Ui, clock, cut};
use crate::{App, Mode, Result, theme};
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

const UNIT: &str = "birthday-screenrec.service";

#[derive(Default)]
pub struct Capture {
    pub state: String,
    active: u64,
    written: u64,
    pub path: String,
    error: String,
    probe: Value,
    /// Start as soon as the probe has said where to.
    wanted: bool,
}

impl Capture {
    pub fn live(&self) -> bool {
        matches!(
            self.state.as_str(),
            "starting" | "recording" | "paused" | "finalizing"
        )
    }
    pub fn seconds(&self) -> u64 {
        let gone = if self.state == "recording" {
            millis().saturating_sub(self.written)
        } else {
            0
        };
        (self.active + gone) / 1000
    }
}

fn file() -> PathBuf {
    theme::runtime().join("birthday-screenrec.json")
}
fn helper() -> PathBuf {
    theme::scripts().join("screen-recorder.py")
}

pub fn changed(app: &mut App) {
    let v = theme::read_json(&file());
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let c = &mut app.capture;
    let was = std::mem::take(&mut c.state);
    (c.state, c.path, c.error) = (text("state"), text("path"), text("error"));
    (c.active, c.written) = (
        v["activeMs"].as_u64().unwrap_or(0),
        v["writtenAt"].as_u64().unwrap_or(0),
    );
    // What went wrong stands in the panel, but a key has none.
    if c.state == "error" && !was.is_empty() && was != "error" {
        app.flash("rec: EIO");
    }
    app.redraw_bar();
    app.touch_quietly();
}

fn probe(app: &mut App) {
    app.host.fetch(
        Job::Probe,
        String::new(),
        Command::new("/usr/bin/python3")
            .arg("-I")
            .arg(helper())
            .arg("probe"),
    );
}

pub fn probed(app: &mut App, bytes: &[u8]) {
    app.capture.probe = serde_json::from_slice(bytes).unwrap_or(Value::Null);
    let v = &app.capture.probe;
    if v["partials"].as_array().is_some_and(|p| !p.is_empty()) && v["unitActive"] != true {
        app.host.fetch(
            Job::Export,
            String::new(),
            Command::new("/usr/bin/python3")
                .arg("-I")
                .arg(helper())
                .arg("rescue"),
        );
    }
    if std::mem::take(&mut app.capture.wanted) {
        if app.capture.probe["videosDir"].is_string() {
            start(app);
        } else {
            // It would only be asked the same again.
            app.capture.error = "EIO: screen-recorder.py".into();
            app.flash("rec: EIO");
        }
    }
    app.touch_quietly();
}

pub fn open(app: &mut App) {
    changed(app);
    probe(app);
}

fn start(app: &mut App) {
    let Some(dir) = app.capture.probe["videosDir"].as_str().map(str::to_string) else {
        app.capture.wanted = true;
        return probe(app);
    };
    if let Some(missing) = app.capture.probe["missing"]
        .as_array()
        .filter(|m| !m.is_empty())
    {
        app.capture.error = format!(
            "ENOENT: {}",
            missing
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        );
        app.flash("rec: ENOENT");
        return;
    }
    let (helper, state) = (
        helper().to_string_lossy().into_owned(),
        file().to_string_lossy().into_owned(),
    );
    let set = &app.settings["screenRecorder"];
    let flag = |k: &str| if set[k] == true { "1" } else { "0" };
    let canvas = &app.host.canvas;
    let mut c = Command::new("systemd-run");
    c.args([
        "--user",
        &format!("--unit={UNIT}"),
        "--collect",
        "--quiet",
        "--description=Birthday screen recording",
    ]);
    for p in [
        "KillMode=mixed",
        "KillSignal=SIGINT",
        "TimeoutStopSec=300",
        "PartOf=graphical-session.target",
        "After=graphical-session.target",
    ] {
        c.args(["-p", p]);
    }
    c.args([
        "-p",
        &format!("ExecStopPost=/usr/bin/python3 -I \"{helper}\" reap --state \"{state}\""),
        "--",
        "/usr/bin/python3",
        "-I",
        &helper,
        "run",
        "--state",
        &state,
    ]);
    c.args([
        "--monitor",
        &canvas.output,
        "--width",
        &canvas.size.0.to_string(),
        "--height",
        &canvas.size.1.to_string(),
        "--fps",
        "60",
    ]);
    c.args([
        "--audio",
        flag("systemAudio"),
        "--mic",
        flag("microphone"),
        "--dir",
        &dir,
    ]);
    app.host.fetch(Job::Power, "rec".into(), &mut c);
    // Not in the picture.
    app.close();
}

pub fn act(app: &mut App, what: &str) {
    let live = app.capture.live();
    let signal = match (what, live) {
        ("start", false) => return start(app),
        ("stop", true) => "SIGINT",
        ("pause", true) if app.capture.state == "paused" => "SIGUSR2",
        ("pause", true) => "SIGUSR1",
        _ => return,
    };
    app.host.fetch(
        Job::Export,
        String::new(),
        Command::new("systemctl").args([
            "--user",
            "kill",
            "--kill-whom=main",
            &format!("--signal={signal}"),
            UNIT,
        ]),
    );
}

/// The room that its panel needs, in characters.
pub fn size(app: &App) -> (i32, i32) {
    let c = &app.capture;
    if c.live() {
        (68, 8)
    } else if c.state == "error" && !c.error.is_empty() {
        (68, 10)
    } else {
        (50, 7)
    }
}

pub fn draw(app: &App, ui: &mut Ui) {
    let (x, y, c) = (SIDE, TOP, &app.capture);
    if c.live() {
        ui.line(
            x,
            y,
            &[
                ("rec.", FAINT),
                (&c.state, ROSE),
                (" = ", FAINT),
                (&clock(c.seconds()), PALE),
                (";", FAINT),
            ],
        );
        ui.button(x, y + 3, "stop()", true, Act::Record("stop"));
        ui.button(
            x + 18,
            y + 3,
            if c.state == "paused" {
                "resume()"
            } else {
                "pause()"
            },
            false,
            Act::Record("pause"),
        );
        // Its name is what tells it from the others.
        let name = c.path.rsplit('/').next().unwrap_or_default();
        ui.text(x, y + 6, &cut(&format!("// {name}"), 34), FAINT);
        return;
    }
    ui.button(x, y, "record()", true, Act::Record("start"));
    ui.button(
        x + 24,
        y,
        "ls recordings",
        false,
        Act::Open(Mode::Recordings),
    );
    let mut line = y + 3;
    for (name, key) in [("audio", "systemAudio"), ("mic", "microphone")] {
        let on = app.settings["screenRecorder"][key] == true;
        let end = ui.text(x, line, &format!("{name:<5} = "), FAINT);
        let path = if key == "systemAudio" {
            "screenRecorder.systemAudio"
        } else {
            "screenRecorder.microphone"
        };
        ui.button(
            end,
            line,
            if on { "1;" } else { "0;" },
            on,
            Act::Set(path, Value::from(!on)),
        );
        line += 2;
    }
    if c.state == "error" && !c.error.is_empty() {
        ui.text(x, line + 1, &cut(&format!("// {}", c.error), 34), URGENT);
    }
}

/// Region, window or screen; the panel has to be off the screen before it is taken.
pub fn shot(app: &mut App, what: &str) {
    app.vanish();
    app.host.own(&format!("shot {what}"));
}

/// The folder of pictures of the user, as xdg-user-dirs has it.
fn pictures() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let all =
        std::fs::read_to_string(theme::xdg("XDG_CONFIG_HOME", ".config").join("user-dirs.dirs"));
    named(&all.unwrap_or_default(), &home).unwrap_or_else(|| home.join("Pictures"))
}

fn named(all: &str, home: &std::path::Path) -> Option<PathBuf> {
    let line = all
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("XDG_PICTURES_DIR="))?;
    let dir = line.trim_matches('"');
    match dir.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_matches('/'))),
        None => Some(PathBuf::from(dir)).filter(|d| d.is_absolute()),
    }
}

pub fn shots() -> PathBuf {
    pictures().join("birthday-screenshots")
}

/// `birthday-shell shot …`: into the folder and the clipboard.
pub fn take(what: &str) -> Result<()> {
    let said = |c: &mut Command| -> Result<String> {
        let o = c.stderr(Stdio::inherit()).output()?;
        if o.status.success() {
            Ok(String::from_utf8(o.stdout)?.trim().into())
        } else {
            Err("nothing was taken".into())
        }
    };
    let mut grim = Command::new("grim");
    if what == "region" {
        let area = said(&mut Command::new("slurp"))?;
        grim.args(["-g", &area]);
    } else {
        // What was open is still on its way out.
        std::thread::sleep(Duration::from_millis(350));
    }
    if what == "window" {
        let w = said(Command::new("lilithctl").arg("activewindow"))?;
        let w: Value = serde_json::from_str(&w)?;
        let n = |k: &str| w[k].as_f64().map(f64::round).ok_or("no window is active");
        let area = format!("{},{} {}x{}", n("x")?, n("y")?, n("width")?, n("height")?);
        grim.args(["-g", &area]);
    }
    let dir = shots();
    std::fs::create_dir_all(&dir)?;
    let name = crate::bar::stamp(c"%Y-%m-%d_%H-%M-%S");
    // Two in one second are two pictures.
    let path = (1..)
        .map(|i| match i {
            1 => dir.join(format!("{name}.png")),
            _ => dir.join(format!("{name}_{i}.png")),
        })
        .find(|p| !p.exists())
        .unwrap_or_default();
    said(grim.arg(&path))?;
    Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(std::fs::File::open(&path)?)
        .status()?;
    println!("{}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder() {
        let home = std::path::Path::new("/h");
        let of = |t: &str| named(t, home);
        assert_eq!(
            of("XDG_PICTURES_DIR=\"$HOME/Fotos\"\n"),
            Some("/h/Fotos".into())
        );
        assert_eq!(
            of("#x\nXDG_PICTURES_DIR=\"/mnt/a b\""),
            Some("/mnt/a b".into())
        );
        assert_eq!(of("XDG_PICTURES_DIR=\"relative\""), None);
        assert_eq!(of("XDG_MUSIC_DIR=\"/m\""), None);
    }
}
