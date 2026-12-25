//! What a panel is written with. Everything that can be pressed is a word in the grid; the keyboard
//! walks between the words by where they stand.
use crate::grid::*;
use crate::keys::Key;
use crate::{Mode, flesh};
use serde_json::Value;
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub enum Act {
    #[default]
    None,
    Open(Mode),
    Launch(usize),
    Genre(usize),
    Sound(String),
    Caffeine,
    /// A program in the tray: its own answer to a press, or its menu.
    Tray(String),
    Choose(i32),
    Back,
    Invoke(String, Option<String>),
    ClearNotes,
    Music(&'static str),
    Seek(f32),
    Player(String),
    /// What to do with a row of a list, and which.
    Do(&'static str, String),
    Timer(&'static str, u64),
    Record(&'static str),
    Shot(&'static str),
    /// A request for the display engine.
    Screen(Value),
    Power(&'static str),
    Light(u32),
    Set(&'static str, Value),
    Page(usize),
    Month(i32),
    Day(i32),
    /// Of the lock screen, which has its own hands for it.
    Lock(&'static str),
}

/// A gauge: how full it is, how much a key moves it, and what a new value asks for.
#[derive(Clone)]
pub struct Slide {
    pub value: f32,
    pub step: f32,
    pub to: Rc<dyn Fn(f32) -> Act>,
}

#[derive(Clone)]
pub struct Hit {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub act: Act,
    pub slide: Option<Slide>,
    /// An entry of the list that scrolls.
    pub entry: bool,
}

impl Hit {
    pub fn has(&self, (x, y): (i32, i32)) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
    pub fn press(&self, at: (i32, i32)) -> Act {
        match &self.slide {
            Some(s) => (s.to)(((at.0 - self.x) as f32 / (self.w - 1) as f32).clamp(0.0, 1.0)),
            None => self.act.clone(),
        }
    }
    pub fn nudge(&self, way: f32) -> Option<Act> {
        self.slide
            .as_ref()
            .map(|s| (s.to)((s.value + way * s.step).clamp(0.0, 1.0)))
    }
}

/// A line of a list.
#[derive(Clone, Default, Debug)]
pub struct Row {
    pub key: String,
    pub text: String,
    pub note: String,
    pub more: String,
    pub on: bool,
}

/// A list longer than its place, in lines.
#[derive(Clone, Copy, Default)]
pub struct Scroll {
    pub first: usize,
    pub shown: usize,
    pub total: usize,
}

impl Scroll {
    pub fn page(&self) -> i32 {
        self.shown.max(2) as i32 - 1
    }
    pub fn by(&mut self, lines: i32) {
        self.first = (self.first as i32 + lines)
            .clamp(0, self.total.saturating_sub(self.shown) as i32) as usize;
    }
}

pub struct Ui<'a> {
    pub grid: &'a mut Grid,
    pub hits: Vec<Hit>,
    pub mouse: Option<(i32, i32)>,
    pub at: Option<usize>,
    pub query: &'a str,
    pub scroll: Scroll,
    pub time: f32,
    /// Dark letters on a light ground.
    pub paper: bool,
}

pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    text.chars()
        .take(max.saturating_sub(2))
        .chain("..".chars())
        .collect()
}

/// Text in lines of so many letters. The last one says when there was more.
pub fn wrap(text: &str, wide: usize, most: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for part in text.lines() {
        let mut line = String::new();
        for word in part.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > wide {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line += word;
            while line.chars().count() > wide {
                let rest = line.chars().skip(wide).collect();
                out.push(line.chars().take(wide).collect());
                line = rest;
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    if out.len() > most {
        out.truncate(most);
        if let Some(last) = out.last_mut() {
            *last = cut(&format!("{last} ..."), wide);
        }
    }
    out
}

pub fn clock(seconds: u64) -> String {
    match seconds / 3600 {
        0 => format!("{:02}:{:02}", seconds / 60, seconds % 60),
        h => format!("{h}:{:02}:{:02}", seconds / 60 % 60, seconds % 60),
    }
}

impl Ui<'_> {
    pub fn text(&mut self, x: i32, y: i32, text: &str, ink: u8) -> i32 {
        self.grid.text(x, y, text, ink, GROUND);
        x + 2 * text.chars().count() as i32
    }

    /// Pieces of a line, each in its ink.
    pub fn line(&mut self, x: i32, y: i32, parts: &[(&str, u8)]) -> i32 {
        parts
            .iter()
            .fold(x, |x, (text, ink)| self.text(x, y, text, *ink))
    }

    /// Where typing goes.
    pub fn caret(&mut self, x: i32, y: i32) {
        if (self.time * 1.6) as u32 % 2 == 0 {
            self.text(x, y, "_", BLOOD);
        }
    }

    /// Something to press. Whether it is lit: under the pointer, or where the keyboard is.
    pub fn hit(&mut self, x: i32, y: i32, w: i32, h: i32, act: Act) -> bool {
        let hit = Hit {
            x,
            y,
            w,
            h,
            act,
            slide: None,
            entry: false,
        };
        let lit = self.at == Some(self.hits.len()) || self.mouse.is_some_and(|m| hit.has(m));
        self.hits.push(hit);
        lit
    }

    pub fn button(&mut self, x: i32, y: i32, text: &str, on: bool, act: Act) -> i32 {
        let w = 2 * text.chars().count() as i32;
        let lit = self.hit(x, y, w, 2, act);
        self.grid.text(
            x,
            y,
            text,
            if lit {
                PALE
            } else if on {
                ROSE
            } else {
                FAINT
            },
            if lit { DUSK } else { GROUND },
        );
        x + w
    }

    /// A gut to fill, by hand, with the wheel or with the keys.
    #[allow(clippy::too_many_arguments)] // where it is, what it says, what it does
    pub fn gauge(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        value: f32,
        step: f32,
        kind: u8,
        to: impl Fn(f32) -> Act + 'static,
    ) {
        let slide = Some(Slide {
            value,
            step,
            to: Rc::new(to),
        });
        let hit = Hit {
            x: x + 2,
            y,
            w: w - 4,
            h: 2,
            act: Act::None,
            slide,
            entry: false,
        };
        let lit = self.at == Some(self.hits.len()) || self.mouse.is_some_and(|m| hit.has(m));
        self.hits.push(hit);
        let ink = if lit { PALE } else { FAINT };
        self.text(x, y, "[", ink);
        flesh::gut(self.grid, x + 2, y, w - 4, value, self.time, kind);
        self.text(x + w - 2, y, "]", ink);
    }

    /// The rows that fit, from `y` down. Says which one is lit. What else can be done with that one
    /// stands at its end, where its note was.
    #[allow(clippy::too_many_arguments)] // where they are, what they say, what they do
    pub fn rows(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        shown: usize,
        rows: &[Row],
        act: &'static str,
        extras: &[(&'static str, &'static str)],
    ) -> Option<usize> {
        self.scroll.total = rows.len();
        self.scroll.shown = shown;
        self.scroll.by(0);
        let mut found = None;
        let mut late = vec![];
        for (i, row) in rows.iter().enumerate().skip(self.scroll.first).take(shown) {
            let cy = y + 2 * (i - self.scroll.first) as i32;
            let lit = self.hit(x, cy, w, 2, Act::Do(act, row.key.clone()));
            self.hits.last_mut().unwrap().entry = true;
            let lit = lit && found.is_none();
            let end = if lit && !extras.is_empty() {
                let mut at = x + w;
                for (word, what) in extras.iter().rev() {
                    at -= 2 * word.chars().count() as i32;
                    late.push((at, cy, *word, *what, row.key.clone()));
                    at -= 2;
                }
                at
            } else {
                let note = cut(&row.note, 22);
                let at = x + w - 2 * note.chars().count() as i32;
                self.text(at, cy, &note, FAINT);
                at
            };
            if lit {
                found = Some(i);
            }
            self.text(
                x,
                cy,
                if lit {
                    ">"
                } else if row.on {
                    "*"
                } else {
                    " "
                },
                BLOOD,
            );
            let ink = if lit {
                PALE
            } else if row.on {
                ROSE
            } else {
                PINK
            };
            self.text(
                x + 4,
                cy,
                &cut(&row.text, ((end - x - 6) / 2).max(4) as usize),
                ink,
            );
        }
        // After all the rows, so that which one is lit does not move the places of the others.
        for (x, y, word, what, key) in late {
            self.button(x, y, word, false, Act::Do(what, key));
        }
        found
    }

    /// A picture, told in letters.
    pub fn picture(&mut self, x: i32, y: i32, (w, h): (usize, usize), shades: &[u8]) {
        for (i, v) in shades.iter().enumerate().take(w * h) {
            let mut cell = flesh::told(*v, i as u32);
            // What is black in it has to stay black on a light ground too.
            if self.paper && cell.ground == GROUND {
                cell.ground = UNDER;
            }
            self.grid.put(x + (i % w) as i32, y + (i / w) as i32, cell);
        }
    }
}

/// Goes from one word to the next in the way the key points.
pub fn walk(hits: &[Hit], at: &mut Option<usize>, scroll: &mut Scroll, key: Key) {
    let words: Vec<usize> = (0..hits.len()).collect();
    if words.is_empty() {
        return;
    }
    let Some(from) = at.filter(|i| words.contains(i)) else {
        *at = words
            .iter()
            .copied()
            .find(|i| hits[*i].entry)
            .or(words.first().copied());
        return;
    };
    let place = words.iter().position(|i| *i == from).unwrap();
    let a = &hits[from];
    let nearest = |ok: &dyn Fn(&Hit) -> Option<i32>| {
        words
            .iter()
            .copied()
            .filter_map(|i| Some((ok(&hits[i])?, i)))
            .min()
            .map(|b| b.1)
    };
    let next = match key {
        Key::Tab => Some(words[(place + 1) % words.len()]),
        Key::BackTab => Some(words[(place + words.len() - 1) % words.len()]),
        Key::Down => nearest(&|h| (h.y > a.y).then(|| (h.y - a.y) * 1000 + (h.x - a.x).abs())),
        Key::Up => nearest(&|h| (h.y < a.y).then(|| (a.y - h.y) * 1000 + (h.x - a.x).abs())),
        Key::Right => nearest(&|h| (h.y == a.y && h.x > a.x).then(|| h.x - a.x)),
        _ => nearest(&|h| (h.y == a.y && h.x < a.x).then(|| a.x - h.x)),
    };
    // Past the end of a list that goes on, the list moves and the place stays.
    let leaves = next.is_none_or(|n| !hits[n].entry);
    if a.entry && leaves && key == Key::Down && scroll.first + scroll.shown < scroll.total {
        scroll.by(1);
    } else if a.entry && leaves && key == Key::Up && scroll.first > 0 {
        scroll.by(-1);
    } else if next.is_some() {
        *at = next;
    }
}

/// While a panel opens, its words are still something else.
pub fn decode(grid: &mut Grid, told: f32, time: f32) {
    if told >= 1.0 {
        return;
    }
    let step = (time * 24.0) as usize;
    for y in 0..grid.h {
        for x in 0..grid.w {
            let i = y * grid.w + x;
            let cell = grid.cells[i];
            if cell.part == PICTURE {
                // A real picture has nothing to scramble: it comes in piece by piece.
                if (x * 29 + y * 53) % 97 > (told * 97.0) as usize {
                    grid.cells[i] = Cell {
                        ground: GROUND,
                        ..Cell::default()
                    };
                }
                continue;
            }
            if cell.part == 0 || cell.glyph == 0 {
                continue;
            }
            // The four quarters of a letter have to agree.
            let (lx, ly) = (
                x - usize::from((cell.part - 1) & 1),
                y - usize::from((cell.part - 1) >> 1),
            );
            let when = (lx * 29 + ly * 53) % 97;
            if when as f32 > told * 97.0 {
                let glyph = ((lx * 7 + ly * 13 + step * 31) % 93 + 1) as u8;
                grid.cells[i] = Cell {
                    glyph,
                    ink: if when % 3 == 0 { BLOOD } else { DUSK },
                    ..cell
                };
            }
        }
    }
}
