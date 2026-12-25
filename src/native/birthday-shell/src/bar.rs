//! The words of the bar. What they lie in is body.rs.
use crate::grid::*;
use crate::tray;
use crate::ui::{Act, Hit, clock};
use crate::{App, Mode};
use serde_json::Value;
use std::rc::Rc;

/// What it says, and the ink: `PINK` for a name, `ROSE` for what it is, `PALE` for what is new. The
/// flesh makes its own of these (body.rs).
enum Part {
    /// Between two things that have nothing to do with each other.
    Gap,
    Word(String, u8, Act),
    /// The mark of a program.
    Mark(Rc<[Cell]>, Act),
}

pub struct Line {
    parts: Vec<Part>,
}
const GAP: usize = 4;
/// The rows of a mark. The words stand in the middle ones.
pub const HIGH: usize = tray::MARK.1;

pub fn now() -> libc::tm {
    // SAFETY: both only write to the values given, which are plain numbers.
    unsafe {
        let (mut tm, t) = (std::mem::zeroed(), libc::time(std::ptr::null_mut()));
        libc::localtime_r(&t, &mut tm);
        tm
    }
}

pub fn stamp(format: &std::ffi::CStr) -> String {
    let (tm, mut text) = (now(), [0u8; 64]);
    // SAFETY: the buffer is as long as it says, and the format ends in a null.
    let n = unsafe { libc::strftime(text.as_mut_ptr().cast(), text.len(), format.as_ptr(), &tm) };
    String::from_utf8_lossy(&text[..n]).into()
}

pub fn time(settings: &Value) -> String {
    let (tm, clock) = (now(), &settings["clock"]);
    let hour = if clock["show24Hour"] != false {
        tm.tm_hour
    } else {
        (tm.tm_hour + 11) % 12 + 1
    };
    let mut time = format!("{hour:02}:{:02}", tm.tm_min);
    if clock["showSeconds"] == true {
        time += &format!(":{:02}", tm.tm_sec);
    }
    time
}

impl Line {
    fn say(&mut self, text: &str, ink: u8, act: Act) {
        self.parts.push(Part::Word(text.into(), ink, act));
    }

    fn gap(&mut self) {
        self.parts.push(Part::Gap);
    }

    pub fn new(app: &App) -> Self {
        let mut line = Self { parts: vec![] };
        let canvas = &app.host.canvas;
        match &app.note {
            Some((note, _)) => line.say(note, PALE, Act::None),
            None => {
                let at = format!("[{} {}]", canvas.x.round() as i64, canvas.y.round() as i64);
                line.say(&at, PINK, Act::None);
            }
        }
        line.gap();
        // C and R, as the machine would write them.
        let (cpu, ram) = app.host.usage;
        for (name, share, much) in [("0x43 ", cpu, 85), (" 0x52 ", ram, 90)] {
            line.say(name, PINK, Act::None);
            let ink = if share > much { URGENT } else { ROSE };
            line.say(&format!("{share:>2}%"), ink, Act::None);
        }
        line.gap();
        if app.capture.live() {
            let paused = app.capture.state == "paused";
            line.say("rec ", PINK, Act::Open(Mode::Recorder));
            line.say(
                &clock(app.capture.seconds()),
                if paused { PINK } else { URGENT },
                Act::Open(Mode::Recorder),
            );
            line.gap();
        }
        if app.timer.running || app.timer.alert {
            let (left, ink) = if app.timer.alert {
                (0, URGENT)
            } else {
                (app.timer.remaining(), ROSE)
            };
            line.say("t-", PINK, Act::Open(Mode::Timer));
            line.say(&clock(left), ink, Act::Open(Mode::Timer));
            line.gap();
        }
        let unread = app.notes.unread();
        if unread > 0 {
            line.say(&format!("!{unread}"), ROSE, Act::Open(Mode::Notes));
            line.gap();
        }
        // Caffeine: a full stop that nobody looks at, and hardly more once it is on.
        let (dot, ink) = if app.host.caffeine() {
            (":", BLOOD)
        } else {
            (".", DUSK)
        };
        line.say(dot, ink, Act::Caffeine);
        line.gap();
        if app.tray.seen().next().is_some() {
            let way = if app.tray.open { ">>" } else { "<<" };
            line.say(way, PINK, Act::Tray(String::new()));
            line.gap();
        }
        for item in app.tray.seen().filter(|_| app.tray.open) {
            let act = Act::Tray(item.id.clone());
            match &item.icon {
                Some(mark) => line.parts.push(Part::Mark(mark.clone(), act)),
                None => {
                    let name: String = item.title.chars().take(2).collect();
                    line.say(&name.to_lowercase(), PINK, act);
                }
            }
            line.gap();
        }
        line.say(&time(&app.settings), ROSE, Act::Open(Mode::Launcher));
        line
    }

    pub fn width(&self) -> usize {
        self.parts.iter().map(Part::wide).sum::<usize>() + 4
    }

    /// Writes it. What can be pressed.
    pub fn draw(self, grid: &mut Grid, mouse: Option<(i32, i32)>) -> Vec<Hit> {
        let mut hits = vec![];
        let mut x = 2;
        for part in self.parts {
            let w = part.wide() as i32;
            let (Part::Word(_, _, act) | Part::Mark(_, act)) = &part else {
                x += w;
                continue;
            };
            let mut lit = false;
            if !matches!(act, Act::None) {
                // The flesh above and below it counts too.
                let hit = Hit {
                    x: x - 2,
                    y: -1,
                    w: w + 4,
                    h: 6,
                    act: act.clone(),
                    slide: None,
                    entry: false,
                };
                lit = mouse.is_some_and(|m| hit.has(m));
                hits.push(hit);
            }
            match &part {
                Part::Word(text, ink, _) => {
                    grid.text(x, 1, text, if lit { PALE } else { *ink }, GROUND)
                }
                Part::Mark(cells, _) => {
                    for (i, c) in cells.iter().enumerate() {
                        let (col, row) = (i % tray::MARK.0, i / tray::MARK.0);
                        grid.put(x + col as i32, row as i32, *c);
                    }
                }
                Part::Gap => {}
            }
            x += w;
        }
        hits
    }
}

impl Part {
    fn wide(&self) -> usize {
        match self {
            Part::Gap => GAP,
            Part::Word(text, ..) => 2 * text.chars().count(),
            Part::Mark(..) => tray::MARK.0,
        }
    }
}
