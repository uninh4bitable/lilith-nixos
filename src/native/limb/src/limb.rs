//! The motion. A rope of masses with weight, held at the edge of a window and, once it has got there,
//! at that of another. It has a tone: it takes in what hangs loose and gives way when it is drawn,
//! and muscles run along it while something excites it. When nothing does it comes to rest, and then
//! it costs nothing. Canvas units and seconds.

pub type Point = [f64; 2];
/// x, y, width, height.
pub type Window = [f64; 4];

pub const KNOTS: usize = 22;
/// How thick it is at rest, from its middle to its skin.
pub const RADIUS: f64 = 21.0;
pub const LINKS_F: f64 = (KNOTS - 1) as f64;
const STEP: f64 = 1.0 / 240.0;
/// More than this in one frame is a pause, not a motion.
const LONGEST: f64 = 0.05;
const WEIGHT: f64 = 950.0;
/// How far the pointer reaches into it.
const HAND: f64 = 85.0;
/// What moves less than this is still, in units a second, and after so long it is at rest.
const STILL: f64 = 2.5;
const REST: f64 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// Out of the first window, groping for what the pointer shows it.
    Reaching,
    /// It holds both.
    Bound,
    /// It lost the other end and draws back into this one (0 or 1).
    Torn(usize),
    /// Both ends are gone: it shrivels where it is.
    Lost,
    Over,
}

/// What is around it in a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Around {
    /// What it hangs on. The second is not looked at while it reaches.
    pub windows: [Window; 2],
    /// How far inside of the edge the flesh of a window begins.
    pub inset: [f64; 2],
    /// What it reaches for.
    pub goal: Point,
    /// The most there may be between its ends before it pulls.
    pub limit: f64,
    pub hand: Option<Hand>,
    /// How far the view was moved since the last frame, in canvas units.
    pub drift: Point,
    /// It moves, but nothing excites it (`animations off`).
    pub calm: bool,
    /// Both windows went into something at `goal`, and what is left of it follows them.
    pub sink: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hand {
    pub at: Point,
    pub speed: Point,
}

/// Something that runs through it, from the end it started at.
#[derive(Clone, Copy, Debug)]
pub struct Lump {
    pub at: f64,
    pub from: usize,
    pub size: f64,
}

/// An end: where it holds on, seen from the middle of its window, and how fast that slides.
#[derive(Clone, Copy, Debug, Default)]
struct Hold {
    off: Point,
    speed: Point,
}

#[derive(Clone, Debug)]
pub struct Limb {
    pub seed: u32,
    pub life: Life,
    pub knots: [Point; KNOTS],
    was: [Point; KNOTS],
    holds: [Hold; 2],
    /// As long as it is now without being drawn.
    pub length: f64,
    /// How excited it is, 0 to 1.
    pub awake: f64,
    /// The clock of its muscles, and that of what creeps in its skin.
    pub time: f64,
    pub creep: f64,
    pub lumps: Vec<Lump>,
    /// How firmly each end holds, 0 (fingers open) to 1.
    pub grip: [f64; 2],
    /// Which way each window is from its end.
    pub inward: [Point; 2],
    before: [Window; 2],
    limit: f64,
    left: f64,
    still: f64,
    age: f64,
}

pub fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn add(a: Point, b: Point, k: f64) -> Point {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}
pub fn norm(a: Point) -> f64 {
    a[0].hypot(a[1])
}
pub fn unit(a: Point, or: Point) -> Point {
    let n = norm(a);
    if n > 1e-9 { [a[0] / n, a[1] / n] } else { or }
}
pub fn middle(w: &Window) -> Point {
    [w[0] + w[2] / 2.0, w[1] + w[3] / 2.0]
}
pub fn ease(from: f64, to: f64, v: f64) -> f64 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where on its edge a window is held from `toward`, and which way is in. Never right in a corner.
pub fn edge(w: &Window, inset: f64, toward: Point) -> (Point, Point) {
    let m = middle(w);
    let d = sub(toward, m);
    let half = [(w[2] / 2.0 - inset).max(1.0), (w[3] / 2.0 - inset).max(1.0)];
    let (x, y) = (d[0].abs() / half[0], d[1].abs() / half[1]);
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    let (side, along) = if x >= y { (0, 1) } else { (1, 0) };
    let reach = d[side].abs().max(1e-6);
    let room = (half[along] - 34.0).max(half[along] * 0.45);
    let mut at = m;
    at[side] += sign(d[side]) * half[side];
    at[along] += (d[along] * half[side] / reach).clamp(-room, room);
    let mut inward = [0.0; 2];
    inward[side] = -sign(d[side]);
    (at, inward)
}

/// Where two windows hold it, and how far that is.
pub fn between(windows: &[Window; 2], inset: [f64; 2]) -> ([Point; 2], f64) {
    let a = edge(&windows[0], inset[0], middle(&windows[1])).0;
    let b = edge(&windows[1], inset[1], middle(&windows[0])).0;
    ([a, b], norm(sub(b, a)))
}

impl Limb {
    /// It breaks out of the edge of a window.
    pub fn new(seed: u32, window: &Window, inset: f64, toward: Point) -> Self {
        let (at, inward) = edge(window, inset, toward);
        let off = sub(at, middle(window));
        Self {
            seed,
            life: Life::Reaching,
            knots: [at; KNOTS],
            was: [at; KNOTS],
            holds: [
                Hold {
                    off,
                    ..Hold::default()
                },
                Hold {
                    off: at,
                    ..Hold::default()
                },
            ],
            length: 4.0,
            awake: 1.0,
            time: f64::from(seed % 997) * 0.37,
            creep: f64::from(seed % 613) * 0.21,
            lumps: Vec::new(),
            grip: [1.0, 0.0],
            inward: [inward, [-inward[0], -inward[1]]],
            before: [*window, *window],
            limit: 0.0,
            left: 0.0,
            still: 0.0,
            age: 0.0,
        }
    }

    /// The tip has got to a window: from now on that is where it is held.
    pub fn bind(&mut self, window: &Window) {
        if self.life == Life::Reaching {
            self.life = Life::Bound;
            self.holds[1].off = sub(self.holds[1].off, middle(window));
            self.before[1] = *window;
            self.rouse(1.0);
            self.lump(0, 0.8);
        }
    }

    /// One end lets go, or is gone.
    pub fn release(&mut self, end: usize) {
        self.life = match self.life {
            Life::Torn(kept) if kept == end => Life::Lost,
            Life::Reaching if end == 0 => Life::Lost,
            Life::Reaching | Life::Bound => Life::Torn(1 - end),
            other => other,
        };
        self.lumps.clear();
        self.age = 0.0;
        self.rouse(1.0);
    }

    pub fn rouse(&mut self, by: f64) {
        self.awake = self.awake.max(by);
        self.still = 0.0;
    }

    /// Something for the other end.
    pub fn lump(&mut self, from: usize, size: f64) {
        if self.lumps.len() < 6 {
            let behind = self
                .lumps
                .iter()
                .filter(|l| l.from == from)
                .map(|l| l.at)
                .fold(0.24, f64::min);
            self.lumps.push(Lump {
                at: behind - 0.24,
                from,
                size,
            });
            self.rouse(0.35);
        }
    }

    pub fn ends(&self) -> [Point; 2] {
        [self.knots[0], self.knots[KNOTS - 1]]
    }

    /// How far it is drawn out: 0 while it hangs, 1 as tight as a string.
    pub fn strain(&self) -> f64 {
        let way: f64 = self.knots.windows(2).map(|k| norm(sub(k[1], k[0]))).sum();
        ease(1.02, 1.30, way / self.length.max(1.0))
    }

    /// How far the pointer is from it.
    pub fn distance(&self, to: Point) -> f64 {
        self.knots
            .windows(2)
            .map(|k| {
                let d = sub(k[1], k[0]);
                let q = sub(to, k[0]);
                let t = (q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9);
                norm(sub(q, [d[0] * t.clamp(0.0, 1.0), d[1] * t.clamp(0.0, 1.0)]))
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Where its two ends want to be, held or free (None).
    fn holds(&mut self, a: &Around, seconds: f64) -> [Option<Point>; 2] {
        let mut out = [None; 2];
        for end in 0..2 {
            let w = &a.windows[end];
            let (goal, home, pace, damping) = match self.life {
                Life::Reaching if end == 1 => {
                    // It does not know where it is going: it feels its way around what it is shown.
                    let far = norm(sub(a.goal, self.knots[0]));
                    let sway = (far * 0.10).min(26.0) * self.awake;
                    let t = self.time;
                    let feel = [
                        sway * ((t * 3.1).sin() + 0.5 * (t * 5.3 + 1.0).sin()),
                        sway * ((t * 2.7 + 2.0).sin() + 0.5 * (t * 4.9).cos()),
                    ];
                    (add(a.goal, feel, 1.0), [0.0; 2], 12.0, 0.72)
                }
                Life::Reaching => {
                    let (at, inward) = edge(w, a.inset[end], a.goal);
                    self.inward[end] = inward;
                    (sub(at, middle(w)), middle(w), 13.0, 1.0)
                }
                Life::Bound => {
                    let (at, inward) = edge(w, a.inset[end], middle(&a.windows[1 - end]));
                    self.inward[end] = inward;
                    (sub(at, middle(w)), middle(w), 17.0, 0.86)
                }
                Life::Torn(kept) if kept == end => (self.holds[end].off, middle(w), 13.0, 1.0),
                _ => continue,
            };
            let h = &mut self.holds[end];
            // Exact for any step, so that a slow frame cannot make it swing.
            let steps = (seconds / STEP).ceil().max(1.0);
            let dt = seconds / steps;
            for _ in 0..steps as usize {
                for k in 0..2 {
                    let pull = (goal[k] - h.off[k]) * pace * pace;
                    h.speed[k] = (h.speed[k] + pull * dt) / (1.0 + 2.0 * damping * pace * dt);
                    h.off[k] += h.speed[k] * dt;
                }
            }
            out[end] = Some(add(home, h.off, 1.0));
        }
        out
    }

    /// One frame. False when nothing of it moves any longer: then it need not be drawn anew until
    /// something around it changes.
    pub fn step(&mut self, seconds: f64, a: &Around) -> bool {
        if self.life == Life::Over {
            return false;
        }
        let seconds = seconds.clamp(0.0, LONGEST);
        for end in 0..2 {
            let held = match self.life {
                Life::Reaching => end == 0,
                Life::Bound => true,
                Life::Torn(kept) => kept == end,
                Life::Lost | Life::Over => false,
            };
            if held && a.windows[end] != self.before[end] {
                let (new, old) = (&a.windows[end], &self.before[end]);
                let by = norm(sub(middle(new), middle(old))) + (new[2] - old[2]).abs();
                self.rouse((0.12 + by / 90.0).min(0.85));
                self.before[end] = *new;
            }
        }
        if a.drift != [0.0; 2] {
            self.rouse((norm(a.drift) / 160.0).min(0.5));
        }
        let hand = a.hand.filter(|h| {
            self.distance(h.at) < HAND && norm(h.speed) > 20.0 && self.life != Life::Reaching
        });
        if let Some(h) = hand {
            self.rouse((norm(h.speed) / 1400.0).clamp(0.10, 0.6));
        }
        if self.life == Life::Reaching {
            self.awake = self.awake.max(0.55);
        }
        if a.calm {
            self.awake = 0.0;
            self.lumps.clear();
        }

        if a.limit != self.limit {
            self.limit = a.limit;
            self.rouse(0.0);
        }
        // At rest it is not worked out at all, so it cannot creep away by rounding.
        if self.still >= REST {
            return false;
        }
        let sinks = a.sink && self.life == Life::Lost;

        self.age += seconds;
        self.time += seconds * (0.35 + 0.65 * self.awake);
        self.creep += seconds;
        self.awake *= (-seconds / 0.9).exp();
        if self.awake < 0.015 {
            self.awake = 0.0;
        }
        for l in &mut self.lumps {
            l.at += seconds * 1.15;
        }
        self.lumps.retain(|l| l.at < 1.12);

        let held = self.holds(a, seconds);
        let ends = [
            held[0].unwrap_or(self.knots[0]),
            held[1].unwrap_or(self.knots[KNOTS - 1]),
        ];
        let far = norm(sub(ends[1], ends[0]));
        // Its tone: a little more than the way it has to go, but no more than it has.
        let (want, quick) = match self.life {
            Life::Lost if sinks => (30.0, 0.35),
            Life::Torn(_) | Life::Lost => (0.0, 0.13),
            Life::Reaching => (far * 1.07 + 22.0, 0.06),
            _ => {
                let loose = far * 1.10 + 26.0;
                (loose.min(a.limit.max(far * 0.80)), 0.09)
            }
        };
        let quick = if want < self.length && matches!(self.life, Life::Bound) {
            0.38
        } else {
            quick
        };
        self.length += (want - self.length) * (1.0 - (-seconds / quick).exp());
        for (end, grip) in self.grip.iter_mut().enumerate() {
            let (to, quick) = match self.life {
                Life::Torn(kept) => (if kept == end { 1.0 } else { 0.0 }, 0.05),
                Life::Lost | Life::Over => (0.0, 0.05),
                Life::Reaching if end == 1 => (0.0, 0.05),
                // The fingers shut when they are there, not on the way.
                _ if end == 1 => {
                    let there = edge(&a.windows[1], a.inset[1], middle(&a.windows[0])).0;
                    let near = norm(sub(ends[1], there));
                    (1.0 - ease(12.0, 90.0, near), 0.07)
                }
                _ => (1.0, 0.05),
            };
            *grip += (to - *grip) * (1.0 - (-seconds / quick).exp());
        }

        // The ends are carried through the frame, so that a fast window drags a curve behind it.
        let from = self.ends();
        self.left += seconds;
        let steps = (self.left / STEP).floor();
        self.left -= steps * STEP;
        for n in 1..=steps as usize {
            let k = n as f64 / steps;
            for (end, knot) in [(0, 0), (1, KNOTS - 1)] {
                if held[end].is_some() {
                    self.knots[knot] = add(from[end], sub(ends[end], from[end]), k);
                    self.was[knot] = self.knots[knot];
                }
            }
            self.swing(a, hand, [held[0].is_some(), held[1].is_some()], n == 1);
        }

        let gone = if sinks {
            self.age > 1.4 || self.knots.iter().all(|k| norm(sub(*k, a.goal)) < 26.0)
        } else {
            self.length < 5.0
        };
        if matches!(self.life, Life::Torn(_) | Life::Lost) && gone {
            self.life = Life::Over;
            return false;
        }
        let fastest = (0..KNOTS)
            .map(|i| norm(sub(self.knots[i], self.was[i])) / STEP)
            .fold(0.0, f64::max);
        let slides = self.holds.iter().map(|h| norm(h.speed)).fold(0.0, f64::max);
        let settled = self.life == Life::Bound
            && self.awake == 0.0
            && self.lumps.is_empty()
            && fastest < STILL
            && slides < STILL
            && (want - self.length).abs() < 0.5;
        self.still = if settled { self.still + seconds } else { 0.0 };
        if self.still < REST {
            return true;
        }
        self.was = self.knots;
        false
    }

    /// One step of the rope.
    fn swing(&mut self, a: &Around, hand: Option<Hand>, held: [bool; 2], first: bool) {
        let rest = self.length / LINKS_F;
        let keep = (-2.6 * STEP).exp();
        let free = usize::from(held[0])..KNOTS - usize::from(held[1]);
        let t = self.time * 5.2;
        for i in free.clone() {
            let u = i as f64 / LINKS_F;
            let p = self.knots[i];
            let mut v = sub(p, self.was[i]);
            if first {
                // The view moves: it is left behind a little, as everything in the flesh is (D77).
                v = add(v, a.drift, 0.045);
            }
            v = [v[0] * keep, v[1] * keep];
            let mut force = [0.0, WEIGHT];
            if a.sink {
                // As a tide does it: what is nearer is drawn harder, and all of it is wound up.
                let d = sub(a.goal, p);
                let n = norm(d).max(24.0);
                let pull = (3.2e6 / n).min(4.2e4);
                force = [
                    d[0] / n * pull - d[1] / n * pull * 0.35,
                    d[1] / n * pull + d[0] / n * pull * 0.35,
                ];
            }
            let (l, r) = (i.saturating_sub(1), (i + 1).min(KNOTS - 1));
            let along = unit(sub(self.knots[r], self.knots[l]), [0.0, 1.0]);
            let across = [-along[1], along[0]];
            // Muscles: two waves that run to the tip, strongest where nothing holds it.
            let loose = if held[1] {
                (u * (1.0 - u)).sqrt() * 2.0
            } else {
                0.35 + u
            };
            let writhe = (u * 9.0 - t).sin() + 0.6 * (u * 15.0 - t * 1.7 + 1.3).sin();
            force = add(force, across, writhe * loose * 2100.0 * self.awake);
            if let Some(h) = hand {
                let d = sub(p, h.at);
                let near = 1.0 - ease(0.0, HAND, norm(d));
                // It is dragged along by what goes through it, and shrinks away from it.
                let slip = [h.speed[0] - v[0] / STEP, h.speed[1] - v[1] / STEP];
                force = add(force, slip, near * 9.0);
                force = add(force, unit(d, across), near * near * 1500.0);
            }
            self.was[i] = p;
            self.knots[i] = add(add(p, v, 1.0), force, STEP * STEP);
        }
        for turn in 0..7 {
            for n in 0..KNOTS - 1 {
                let i = if turn % 2 == 0 { n } else { KNOTS - 2 - n };
                // Flesh is hard to draw out, but it bunches up.
                self.link(i, i + 1, rest, 0.92, 0.45, held);
            }
            for i in 0..KNOTS - 2 {
                // It does not fold flat onto itself.
                self.link(i, i + 2, rest * 1.72, 0.0, 0.16, held);
            }
        }
        let quickest = 5200.0 * STEP;
        for i in free {
            let v = sub(self.knots[i], self.was[i]);
            let n = norm(v);
            if n > quickest {
                self.was[i] = add(self.knots[i], v, -quickest / n);
            }
        }
    }

    /// Puts two knots `rest` apart: as hard as `far` if they are farther, and `near` if nearer.
    fn link(&mut self, i: usize, j: usize, rest: f64, far: f64, near: f64, held: [bool; 2]) {
        let d = sub(self.knots[j], self.knots[i]);
        let n = norm(d).max(1e-6);
        let by = n - rest;
        let hard = if by > 0.0 { far } else { near };
        if hard == 0.0 {
            return;
        }
        let (a, b) = (
            f64::from(u8::from(!(held[0] && i == 0))),
            f64::from(u8::from(!(held[1] && j == KNOTS - 1))),
        );
        if a + b == 0.0 {
            return;
        }
        let k = by * hard / (n * (a + b));
        self.knots[i] = add(self.knots[i], d, k * a);
        self.knots[j] = add(self.knots[j], d, -k * b);
    }

    /// Straight to where it comes to rest: nobody saw how it got there.
    pub fn settle(&mut self, a: &Around) {
        if self.life != Life::Bound {
            return;
        }
        let around = Around {
            calm: true,
            hand: None,
            sink: false,
            drift: [0.0; 2],
            ..*a
        };
        let ends = between(&a.windows, a.inset);
        for end in 0..2 {
            self.holds[end] = Hold {
                off: sub(ends.0[end], middle(&a.windows[end])),
                ..Hold::default()
            };
        }
        self.length = (ends.1 * 1.10 + 26.0).min(a.limit.max(ends.1 * 0.80));
        for i in 0..KNOTS {
            let u = i as f64 / LINKS_F;
            let sag = 4.0
                * u
                * (1.0 - u)
                * (self.length * self.length - ends.1 * ends.1)
                    .max(0.0)
                    .sqrt()
                * 0.42;
            self.knots[i] = add(
                add(ends.0[0], sub(ends.0[1], ends.0[0]), u),
                [0.0, sag],
                1.0,
            );
        }
        self.was = self.knots;
        self.before = a.windows;
        self.grip = [1.0; 2];
        for _ in 0..90 {
            if !self.step(1.0 / 60.0, &around) {
                break;
            }
        }
        self.was = self.knots;
        self.awake = 0.0;
        self.still = REST;
    }
}
