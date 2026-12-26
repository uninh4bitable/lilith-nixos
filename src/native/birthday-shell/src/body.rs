//! The one body. It is a heap of guts that crawl along an outline, and it never stops. Closed, the
//! outline lies tight around the words of the bar. To say something else the same guts swallow those
//! words, the outline goes where the new ones need it, and they part.
//!
//! The outline is a ring of points on springs. A gut is a stretch of that ring with folds of its own:
//! whatever the outline does, the guts are drawn out, bunched up and carried along by it. They are
//! laid as round tubes, the higher ones over the lower ones, and only what is seen is lit. When the
//! bar hides, the same outline drags itself away, guts and all (swarm.rs).
use crate::flesh::{Dice, hash, letter, relief};
use crate::grid::*;
use crate::swarm::{READ, Swarm, cells, mix, smooth};
use std::f32::consts::{PI, TAU};

/// Rows of the words of the bar, and of the bar with the guts above and below them.
pub const LINE: usize = 2;
pub const BAR: usize = 7;
/// Characters kept free around it at rest, for what feels about, and while it throws itself around.
const FREE: usize = 4;
const WILD: usize = 9;

const NODES: usize = 64;
/// Places of the outline that are worked out for a frame.
const RING: usize = 256;
/// It swallows the words of the bar in this time, and those of a panel, which are more, in that.
const GULP: (f32, f32) = (0.10, 0.15);
/// How far the skin wobbles, in girths, and how fast that runs along it, in places a second.
const WOBBLE: f32 = 0.55;
const RUNS: f32 = 70.0;

/// How it goes about it. Small things are not told like large ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Manner {
    /// Five lobes heave themselves up, and the heap parts up and down.
    Unfold,
    /// From one end to the other, and it draws back the same way.
    Climb,
    /// One blister in the middle, that bursts.
    Boil,
    /// A cramp: it pulls itself together into a lump.
    Clench,
    /// Back to the bar: it closes over the words and drops, with all its weight.
    Sink,
}

impl Manner {
    /// When it begins to part, and when nothing lies over the words any more.
    fn parts(self) -> (f32, f32) {
        match self {
            Manner::Unfold => (0.19, 0.50),
            Manner::Climb => (0.17, 0.47),
            Manner::Boil => (0.15, 0.36),
            Manner::Clench => (0.15, 0.38),
            Manner::Sink => (0.23, 0.46),
        }
    }
    /// When it throws bits of itself about: as it tears, or as it hits the ground.
    fn bursts(self) -> f32 {
        match self {
            Manner::Unfold => 0.27,
            Manner::Sink => 0.31,
            _ => self.parts().0 + 0.02,
        }
    }
    /// How fast the outline answers, and how soon it stops swinging.
    fn springs(self) -> (f32, f32) {
        match self {
            Manner::Unfold => (15.0, 0.50),
            Manner::Climb => (15.5, 0.56),
            Manner::Boil => (18.0, 0.42),
            Manner::Clench => (17.0, 0.55),
            Manner::Sink => (15.0, 0.50),
        }
    }
}

/// The room for some words, in characters, and what lies around it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Shape {
    cols: usize,
    rows: usize,
    bar: bool,
}

impl Shape {
    fn wide(&self) -> f32 {
        (self.cols * CW) as f32
    }
    fn high(&self) -> f32 {
        (self.rows * CH) as f32
    }
    /// How thick the guts are around it.
    fn girth(&self) -> f32 {
        if self.bar {
            18.0
        } else {
            (6.0 + (self.wide() + self.high()) * 0.0155).clamp(12.5, 24.0)
        }
    }
    /// And all of them together.
    fn band(&self) -> f32 {
        if self.bar { 18.0 } else { 2.6 * self.girth() }
    }
    /// Rows of flesh under the words, and columns beside them.
    fn foot(&self) -> usize {
        (self.band() / CH as f32).ceil() as usize
    }
    fn side(&self) -> usize {
        ((self.band() + self.ends()) / CW as f32).ceil() as usize + 1
    }
    /// And over them. It grows upwards.
    fn head(&self) -> usize {
        self.foot() + usize::from(self.bar)
    }
    /// How far its folds go to either side of the outline.
    fn reach(&self) -> f32 {
        if self.bar { 19.0 } else { self.girth() }
    }
    /// The bar is thicker at its ends.
    fn ends(&self) -> f32 {
        if self.bar { 13.0 } else { 0.0 }
    }

    /// The outline at rest: from the middle of the lower edge to the right, and around. Places are
    /// pixels from the middle of the lower edge of the sheet, upwards.
    fn rest(&self, s: f32) -> (f32, f32) {
        // Around a panel it lies beside the words. In the bar it is what the words are written on.
        let m = if self.bar { 1.0 } else { self.band() / 2.0 };
        let wide = self.wide() / 2.0 + m + self.ends();
        let foot = (self.foot() * CH) as f32;
        let up = if self.bar { CH as f32 * 0.7 } else { m };
        let (low, high) = (foot - m, foot + self.high() + up);
        let c = (self.girth() * 2.6).min((high - low) / 2.0).min(wide);
        let (flat, turn, side) = (wide - c, c * PI / 2.0, high - low - 2.0 * c);
        let mut d = s.rem_euclid(1.0) * (4.0 * flat + 4.0 * turn + 2.0 * side);
        let half = 2.0 * (flat + turn) + side;
        // The left half is the right one, back again.
        let mirror = if d > half {
            d = 2.0 * half - d;
            -1.0
        } else {
            1.0
        };
        let (x, y) = if d < flat {
            (d, low)
        } else if d < flat + turn {
            let a = (d - flat) / c;
            (flat + c * a.sin(), low + c - c * a.cos())
        } else if d < flat + turn + side {
            (wide, low + c + d - flat - turn)
        } else if d < flat + 2.0 * turn + side {
            let a = (d - flat - turn - side) / c;
            (flat + c * a.cos(), high - c + c * a.sin())
        } else {
            (half - d, high)
        };
        (x * mirror, y)
    }
}

/// A place of the outline: where it is, where it wants to be, and since when it may.
#[derive(Clone, Copy, Default)]
struct Node {
    at: (f32, f32),
    v: (f32, f32),
    goal: (f32, f32),
    next: (f32, f32),
    out: (f32, f32),
    wait: f32,
}

struct Gut {
    kind: u8,
    /// Where on the outline it begins, how much of it it covers, and how fast it crawls.
    s: f32,
    span: f32,
    crawl: f32,
    /// How often it folds, and how far, in halves of the band.
    folds: f32,
    sway: f32,
    /// In girths.
    r: f32,
    depth: f32,
    phase: f32,
}

/// Grows until it bursts, and comes again somewhere else.
#[derive(Default)]
struct Cyst {
    s: f32,
    off: f32,
    r: f32,
    age: f32,
    life: f32,
    kind: u8,
}

/// What lies over the words while they change.
struct Coil {
    v: f32,
    folds: f32,
    phase: f32,
    kind: u8,
    late: f32,
}

#[derive(Default)]
struct Feeler {
    s: f32,
    age: f32,
    life: f32,
    long: f32,
    phase: f32,
}

/// Slime between the edges of the wound, until it is pulled too far.
struct Strand {
    x: f32,
    /// How far its lower end is to the side of the upper one, and how thick it is.
    lean: f32,
    r: f32,
    phase: f32,
    tears: f32,
}

/// A window comes out of it, or goes into it (compositor/lilith, window_ascii.h): its guts are there
/// already, and this is what that does to the rest of it.
struct Throe {
    /// Which window, if somebody said.
    id: Option<i64>,
    opens: bool,
    age: f32,
    long: f32,
    /// How large the window is: a large one is hard on it.
    much: f32,
    /// Where it is: from -1 at the left edge of the screen to 1 at the right one.
    side: f32,
    /// Which of its cramps is next.
    next: usize,
    /// It is told when something goes through its guts, and does not have to guess.
    told: bool,
    /// When the heart of the guts beat, counted from the beginning.
    beat: Option<f32>,
}

/// When it cramps, in parts of the whole, and how hard. What it eats arrives in lumps, the largest
/// last; what it bears it throws up piece by piece, its heart sets in, and when the window can do
/// without it, it lets go and draws its guts in again.
const BIRTH: [(f32, f32); 8] = [
    (0.02, 0.9),
    (0.14, 1.0),
    (0.21, 0.8),
    (0.29, 0.9),
    (0.37, 0.6),
    (0.50, 0.5),
    (0.74, 0.6),
    (0.92, 0.7),
];
const FEAST: [(f32, f32); 7] = [
    (0.03, 0.9),
    (0.30, 0.3),
    (0.46, 0.5),
    (0.58, 0.6),
    (0.70, 0.8),
    (0.82, 0.9),
    (0.94, 1.2),
];

/// What the compositor says of a window that comes or goes.
#[derive(Default)]
pub struct Labour {
    /// The same one again is the same window, laid out anew.
    pub id: Option<i64>,
    pub opens: bool,
    pub long: f32,
    pub much: f32,
    pub side: f32,
    /// Seconds since the heart of the guts last beat.
    pub beat: Option<f32>,
    pub cord: Cord,
}

/// What a window hangs on it by while it comes or goes.
#[derive(Default)]
pub enum Cord {
    /// Nobody said. It is torn up in its middle.
    #[default]
    Unknown,
    Roots(Vec<Stem>),
    /// Its own skin, which the compositor draws from its edge upwards, so far to either side.
    /// The second: how much of the way is behind it, as it was turned round.
    Caul(f32, f32),
}

/// A gut: where, from the middle of the bar, how thick, from when to when it is out, and when something
/// in it passes the bar. In parts of the whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Stem {
    pub x: f32,
    pub r: f32,
    pub from: f32,
    pub to: f32,
    pub bites: Vec<f32>,
}

/// Where a gut has grown out of it. The flesh there is drawn up around that, and goes over into it.
struct Root {
    id: Option<i64>,
    opens: bool,
    x: f32,
    r: f32,
    /// In seconds, as all of it.
    from: f32,
    to: f32,
    bites: Vec<f32>,
    age: f32,
    /// How far it is up, from 0 to 1 and a little more, and how fast.
    up: (f32, f32),
    phase: f32,
}

impl Root {
    fn out(&self) -> bool {
        self.age >= self.from && self.age < self.to
    }
    /// How high the flesh stands around it, and how far to the side it is still felt.
    fn high(&self) -> f32 {
        (10.0 + 0.72 * self.r).min(MOUND)
    }
    fn wide(&self) -> f32 {
        12.0 + 1.45 * self.r
    }
    /// How much of it is there at that place, from 0 to 1.
    fn near(&self, x: f32, wide: f32) -> f32 {
        self.up.0.clamp(0.0, 1.0) * bump((self.x - x) / (self.wide() * wide))
    }
}

/// The skin of it, drawn up and over a window.
struct Caul {
    id: Option<i64>,
    opens: bool,
    age: f32,
    long: f32,
    base: f32,
    phase: f32,
    gulped: bool,
}

impl Caul {
    /// How high the edge of the bar is drawn up at that place.
    fn lift(&self, x: f32) -> f32 {
        let (u, side) = (self.age / self.long, (x / self.base).abs().min(1.0));
        let edge = smooth(self.base + 8.0, self.base - 62.0, x.abs());
        let heavy = |wide: f32| bump(x / wide);
        if self.opens {
            // It fills. Then the skin goes, and what it hangs on is drawn after it; what is left falls in
            // from the ends to the middle.
            let fills =
                smooth(0.0, 0.16, u) * smooth(0.40, 0.14, u) * 15.0 * heavy(self.base * 0.75);
            let falls = smooth(0.0, 0.17, u - 0.64 - 0.17 * (1.0 - side));
            fills
                + LIP
                    * smooth(0.09, 0.40, u)
                    * (1.0 - falls)
                    * edge
                    * (0.86 + 0.14 * wave(x * 0.021 + self.phase))
        } else {
            let shut = 0.13 * smooth(0.28, 0.35, u) * smooth(0.46, 0.40, u);
            // The lump that comes down: first the ends are let go of, and at last it is in.
            let sinks = smooth(0.0, 0.22, u - 0.44 - 0.14 * (1.0 - side));
            let lump = smooth(0.46, 0.68, u) * smooth(0.93, 0.80, u);
            LIP * smooth(0.0, 0.26, u)
                * (1.0 - sinks - shut)
                * edge
                * (0.86 + 0.14 * wave(x * 0.021 + self.phase))
                + 1.05 * LIP * lump * heavy(mix(110.0, 170.0, smooth(0.5, 0.85, u)))
        }
    }
    /// How far its rim is there, from 0 to 1.
    fn rim(&self, x: f32) -> f32 {
        let edge = smooth(self.base + 4.0, self.base - 30.0, x.abs());
        edge * (self.lift(x) / LIP).clamp(0.0, 1.0)
    }
}

/// How high the flesh stands around a gut at most, and how high its edge goes with its skin.
const MOUND: f32 = 46.0;
const LIP: f32 = 40.0;
/// More of them than one window has: they may still be on their way in when the next one comes.
const ROOTS: usize = 36;
/// So many beats a second the guts have, and where in a turn of its own heart it beats (`draw`).
const PULSE: f32 = 2.2;
const BEATS: f32 = 0.12 / 1.25;

/// Something goes through it lengthwise: away from a place, or to it.
struct Gulp {
    x: f32,
    hard: f32,
    age: f32,
    /// How long it has been there: one that is to arrive at a moment may begin on its way.
    seen: f32,
    comes: bool,
}

/// How long that takes, and how far it gets.
const PASSES: f32 = 0.62;
const WAY: f32 = 330.0;

/// A program is on its way that has no window yet. It carries that: a belly in its middle that grows,
/// and that is kicked from within.
struct Unborn {
    age: f32,
    kick: f32,
}

/// How long it carries at most. Not everything that is started ever gets a window.
pub const TERM: f32 = 6.0;

/// Flung off where it bursts.
struct Fleck {
    at: (f32, f32),
    v: (f32, f32),
    r: f32,
    kind: u8,
}

struct Drip {
    x: f32,
    fall: f32,
    v: f32,
    long: f32,
}

const COILS: u8 = 100;
/// How far apart it still is when it is one again, when it starts to grow into a panel, and when that
/// can open.
const KNOT: f32 = 0.16;
const GROWS: f32 = 0.58;
const UP: f32 = 0.34;

pub struct Body {
    shape: Shape,
    past: Shape,
    /// What it still says from before, until that is swallowed.
    said: Grid,
    manner: Manner,
    age: f32,
    nodes: [Node; NODES],
    girth: f32,
    band: f32,
    reach: f32,
    /// How much it moves.
    stir: f32,
    /// Where its lumps are. They wander from one shape to the next.
    phase: f32,
    guts: Vec<Gut>,
    cysts: Vec<Cyst>,
    coils: Vec<Coil>,
    feelers: [Feeler; 3],
    strands: Vec<Strand>,
    drips: Vec<Drip>,
    flecks: Vec<Fleck>,
    throes: Vec<Throe>,
    unborn: Option<Unborn>,
    roots: Vec<Root>,
    caul: Option<Caul>,
    gulps: Vec<Gulp>,
    /// How hard the machine works and how full it is, from 0 to 1: that is its pulse, and its bloat.
    works: (f32, f32),
    /// The same, as far as it has come to feel it.
    feels: (f32, f32),
    /// Where its heart is between two beats, and how much faster it goes than by itself.
    heart: f32,
    haste: f32,
    /// The skin is not as fast as what it hangs on: how far out it is at each place, and its speed.
    skin: [(f32, f32); NODES],
    dice: Dice,
    swarm: Swarm,
    /// The pointer: it leans towards it.
    pub near: Option<(f32, f32)>,
    /// Dark letters on a light ground.
    pub paper: bool,
    ring: Vec<[f32; 5]>,
    /// The outline over each column of the sheet: its lowest and its highest place there.
    sides: Vec<(f32, f32)>,
    /// The outline is on the ground up to here.
    floor: f32,
    heap: Stamper,
    path: Vec<[f32; 4]>,
    worded: Vec<bool>,
}

impl Body {
    /// Around the words of the bar.
    pub fn new(cols: usize, seed: u32) -> Self {
        let shape = Shape {
            cols,
            rows: LINE,
            bar: true,
        };
        let mut dice = Dice(seed.rotate_left(9) | 1);
        let d = &mut dice;
        let mut guts = vec![];
        // What everything lies on. It crawls as one, or sooner or later a part of the outline is bare.
        for n in 0..3 {
            guts.push(Gut {
                kind: [3, 0, 3][n],
                s: n as f32 / 3.0,
                span: 0.42,
                crawl: 0.006,
                folds: d.between(2.5, 3.5),
                sway: 0.16,
                r: 1.02,
                depth: 0.0,
                phase: d.between(0.0, TAU),
            });
        }
        // The gut itself, over and under each other.
        for n in 0..7 {
            guts.push(Gut {
                kind: [0, 1, 0, 2, 0, 1, 0][n],
                s: n as f32 / 7.0 + d.between(-0.04, 0.04),
                span: d.between(0.20, 0.30),
                crawl: d.between(0.008, 0.015) * if n % 2 == 0 { 1.0 } else { -1.0 },
                folds: d.between(3.6, 5.6),
                sway: d.between(0.45, 0.75),
                r: d.between(0.72, 0.98),
                depth: d.between(0.8, 1.8),
                phase: d.between(0.0, TAU),
            });
        }
        // And what winds around that.
        for n in 0..4 {
            guts.push(Gut {
                kind: [1, 3, 1, 2][n],
                s: n as f32 / 4.0 + d.between(-0.08, 0.08),
                span: d.between(0.12, 0.22),
                crawl: d.between(0.012, 0.024) * if n % 2 == 0 { -1.0 } else { 1.0 },
                folds: d.between(2.5, 4.5),
                sway: d.between(0.65, 0.95),
                r: d.between(0.30, 0.40),
                depth: 2.3,
                phase: d.between(0.0, TAU),
            });
        }
        let cysts = (0..10)
            .map(|_| {
                let mut c = cyst(d);
                c.age = d.between(0.0, c.life);
                c
            })
            .collect();
        let feelers = std::array::from_fn(|i| Feeler {
            life: 1.0 + i as f32 * 1.3,
            ..Feeler::default()
        });
        let mut body = Self {
            past: shape,
            said: Grid::new(0, 0),
            manner: Manner::Clench,
            age: 10.0,
            nodes: [Node::default(); NODES],
            girth: shape.girth(),
            band: shape.band(),
            reach: shape.reach(),
            stir: 0.0,
            phase: seed as f32 % 6.0,
            guts,
            cysts,
            coils: vec![],
            feelers,
            strands: vec![],
            drips: vec![],
            flecks: vec![],
            throes: vec![],
            unborn: None,
            roots: vec![],
            caul: None,
            gulps: vec![],
            works: (0.0, 0.0),
            feels: (0.0, 0.0),
            heart: 0.0,
            haste: 0.0,
            skin: [(0.0, 0.0); NODES],
            dice,
            swarm: Swarm::new(),
            near: None,
            paper: false,
            ring: vec![],
            sides: vec![],
            floor: 0.0,
            heap: Stamper::default(),
            path: vec![],
            worded: vec![],
            shape,
        };
        body.aim();
        body.settle();
        body
    }

    /// Whether it lies around the words of the bar, or is on its way there.
    pub fn bar(&self) -> bool {
        self.shape.bar
    }

    /// Goes around the words of the bar again, `cols` of them. `said` is what it said until now;
    /// without it the same words have only become more or fewer.
    pub fn close(&mut self, cols: usize, said: Option<Grid>) {
        let shape = Shape {
            cols,
            rows: LINE,
            bar: true,
        };
        self.pour(shape, Manner::Sink, said);
    }

    /// Turns into a panel of that size.
    pub fn open(&mut self, cols: usize, rows: usize, manner: Manner, said: Option<Grid>) {
        let shape = Shape {
            cols,
            rows,
            bar: false,
        };
        self.pour(shape, manner, said);
    }

    fn pour(&mut self, shape: Shape, manner: Manner, said: Option<Grid>) {
        if shape == self.shape && said.is_none() {
            return;
        }
        self.past = self.shape;
        self.shape = shape;
        if !shape.bar && self.gone() {
            self.swarm.well(&[], &mut self.dice);
        }
        if said.is_some() {
            self.phase = self.dice.between(0.0, TAU);
        }
        self.aim();
        let Some(said) = said else {
            // It only has to be there as well.
            for n in &mut self.nodes {
                n.wait = 0.0;
            }
            self.stir = self.stir.max(0.05);
            return;
        };
        (self.said, self.manner, self.age) = (said, manner, 0.0);
        let d = &mut self.dice;
        let wide = self.shape.wide().max(self.past.wide()) / 2.0 + 40.0;
        let shift = d.between(-0.08, 0.08);
        for (i, n) in self.nodes.iter_mut().enumerate() {
            // How far to the side, how far from the top.
            let (x, y) = (n.next.0 / wide, i as f32 / NODES as f32);
            let down = (y - 0.5).abs() * 2.0;
            n.wait = 0.02
                + match manner {
                    Manner::Unfold => {
                        let lobe = [-0.94f32, -0.45, 0.04, 0.5, 0.94]
                            .iter()
                            .map(|l| (x - l - shift).abs())
                            .fold(1.0, f32::min);
                        0.42 * lobe * (1.0 - down * 0.5) + 0.02 * down
                    }
                    Manner::Climb => 0.075 * (x + 1.0) + 0.03 * down,
                    Manner::Boil => 0.13 * x.abs().powf(1.4) + 0.02 * down,
                    // The ends come in before the middle goes up.
                    Manner::Clench => 0.065 * (1.0 - x.abs()).max(0.0),
                    // First it shuts. Then the sides give, and what is left without them falls.
                    Manner::Sink => 0.05 + 0.07 * (1.0 - x.abs()).max(0.0),
                };
        }
        let many = ((self.shape.high() / 44.0).round() as usize).clamp(2, 7);
        self.coils = (0..many)
            .map(|n| Coil {
                v: (n as f32 + 0.5) / many as f32,
                folds: d.between(0.8, 1.25),
                phase: d.between(0.0, TAU),
                kind: [0, 1, 0, 3, 1, 0, 2][(n + 1) % 7],
                late: d.between(0.0, 0.3),
            })
            .collect();
        self.strands.clear();
        if !shape.bar && self.shape.rows > 14 {
            let many = (shape.cols / 20).clamp(2, 6);
            self.strands = (0..many)
                .map(|n| Strand {
                    x: (n as f32 + d.between(0.15, 0.85)) / many as f32 * 1.9 - 0.95,
                    lean: d.between(-90.0, 90.0),
                    r: d.between(5.0, 13.0),
                    phase: d.between(0.0, TAU),
                    tears: d.between(0.05, 0.28),
                })
                .collect();
        }
        self.drips.clear();
    }

    /// Drags itself apart and under the edge, or comes back from there.
    pub fn hide(&mut self, hides: bool) {
        self.swarm.hide(hides, &mut self.dice);
    }

    /// What it feels of the machine it lives on.
    pub fn senses(&mut self, works: f32, full: f32) {
        // A machine that has nothing to do is not felt, nor is one that is half empty.
        self.works = (smooth(0.08, 0.95, works), smooth(0.30, 0.95, full));
    }

    /// There is no time to crawl in from the sides.
    fn rise(&mut self, first: &[f32]) {
        if !self.swarm.hides && self.gone() {
            self.swarm.well(first, &mut self.dice);
        }
    }

    /// A program was started, and its window is still to come.
    pub fn expect(&mut self) {
        self.rise(&[]);
        if self.throes.is_empty() && self.unborn.is_none() {
            self.unborn = Some(Unborn {
                age: 0.0,
                kick: 0.25,
            });
        }
    }

    /// A window is on its way out of it, or into it.
    pub fn labour(&mut self, l: Labour) {
        if l.opens {
            self.unborn = None;
        }
        let mut long = l.long.max(0.1);
        let mut begun = 0.0;
        if let Cord::Caul(_, from) = l.cord {
            long /= 1.0 - from.clamp(0.0, 0.95);
            begun = long * from.clamp(0.0, 0.95);
        }
        // Said again, it goes on. But one that turns back begins anew.
        let same = |t: &Throe| l.id.is_some() && t.id == l.id;
        let old = self
            .throes
            .iter()
            .position(same)
            .map(|i| self.throes.remove(i));
        let old = old.filter(|t| t.opens == l.opens);
        let age = old.as_ref().map_or(begun, |t| t.age);
        let mut told = false;
        match l.cord {
            Cord::Unknown => self.rise(&[]),
            Cord::Roots(stems) => {
                self.rise(&stems.iter().map(|s| s.x).collect::<Vec<_>>());
                told = stems.iter().any(|s| !s.bites.is_empty());
                self.root(l.id, l.opens, stems, long, age);
            }
            Cord::Caul(base, _) => {
                self.rise(&[]);
                let most = self.shape.wide() / 2.0;
                let phase = match &self.caul {
                    Some(c) if c.id == l.id => c.phase,
                    _ => self.dice.between(0.0, TAU),
                };
                self.caul = Some(Caul {
                    id: l.id,
                    opens: l.opens,
                    age,
                    long,
                    base: base.clamp(80.0, most.max(80.0)),
                    phase,
                    gulped: age / long >= 0.84,
                });
            }
        }
        if self.throes.len() >= 8 {
            self.throes.remove(0);
        }
        self.throes.push(Throe {
            id: l.id,
            opens: l.opens,
            age,
            long,
            much: 0.65 + 0.5 * l.much.clamp(0.0, 1.0).sqrt(),
            side: l.side.clamp(-1.0, 1.0),
            next: old.as_ref().map_or(0, |t| t.next),
            told,
            // Of the moment that this is said, not of the beginning.
            beat: l.beat.map(|b| b - age),
        });
    }

    /// Guts come out of it there. One that was there already goes on from where it is.
    fn root(&mut self, id: Option<i64>, opens: bool, stems: Vec<Stem>, long: f32, age: f32) {
        let half = self.shape.wide() / 2.0;
        let mut old: Vec<Root> = vec![];
        if id.is_some() {
            (old, self.roots) = std::mem::take(&mut self.roots)
                .into_iter()
                .partition(|r| r.id == id);
        }
        for s in stems {
            let (x, r) = (s.x.clamp(-half, half), s.r.clamp(4.0, 80.0));
            let far = |o: &Root| (o.x - x).abs();
            let near = (0..old.len())
                .filter(|&i| far(&old[i]) < same_place(old[i].r, r))
                .min_by(|&a, &b| far(&old[a]).total_cmp(&far(&old[b])));
            let was = near.map(|i| old.swap_remove(i));
            let mut bites: Vec<f32> = s.bites.iter().map(|b| b * long).collect();
            bites.retain(|b| *b > age);
            bites.sort_by(f32::total_cmp);
            if self.roots.len() < ROOTS {
                self.roots.push(Root {
                    id,
                    opens,
                    x,
                    r,
                    from: s.from * long,
                    to: s.to.max(s.from) * long,
                    bites,
                    age,
                    up: was.as_ref().map_or((0.0, 0.0), |w| w.up),
                    phase: was.map_or_else(|| self.dice.between(0.0, TAU), |w| w.phase),
                });
            }
        }
        // Those that it does without from now on go in.
        for mut r in old {
            r.to = r.to.min(r.age);
            r.bites.clear();
            self.roots.push(r);
        }
    }

    /// The flesh around them comes and goes with them, and never as fast.
    fn hold(&mut self, dt: f32) {
        let mut gulps: Vec<Gulp> = vec![];
        for r in &mut self.roots {
            r.age += dt;
            let out = r.out();
            // It is thrown up, and it is heavy when it goes: it drops, and swings after that.
            let (pace, calm) = if out { (17.0, 0.42) } else { (13.0, 0.34) };
            let was = r.up.0;
            r.up.1 += ((f32::from(u8::from(out)) - r.up.0) * pace * pace
                - 2.0 * calm * pace * r.up.1)
                * dt;
            r.up.0 = (r.up.0 + r.up.1 * dt).clamp(-0.5, 1.5);
            let gulp = |hard: f32, age: f32, comes: bool| Gulp {
                x: r.x,
                hard,
                age,
                seen: 0.0,
                comes,
            };
            // How much of the bar feels one as thick as that.
            let much = (r.r / 34.0).clamp(0.35, 1.15);
            if !out && r.age >= r.to && was >= 0.30 && r.up.0 < 0.30 {
                gulps.push(gulp(0.95 * much, 0.0, false));
            }
            // What is to be born gathers under it and is there in time; what is eaten goes on from there.
            let ahead = if r.opens { PASSES * 0.75 } else { 0.0 };
            while r.bites.first().is_some_and(|b| r.age >= b - ahead) {
                let left = (r.bites.remove(0) - r.age).max(0.0);
                gulps.push(gulp(
                    0.85 * much,
                    if r.opens { PASSES - left } else { 0.0 },
                    r.opens,
                ));
            }
        }
        self.gulps.retain_mut(|g| {
            let before = g.age;
            g.age += dt;
            g.seen += dt;
            let lands = if g.comes { PASSES } else { 0.02 };
            if before < lands && g.age >= lands {
                // It squeezes through: the flesh there gives, and closes again.
                for r in self.roots.iter_mut().filter(|r| r.x == g.x) {
                    r.up.1 += 3.6 * g.hard;
                }
                self.stir = self.stir.max(0.22 * g.hard);
                for (n, s) in self.nodes.iter().zip(&mut self.skin) {
                    let more = 190.0 * g.hard * bump((n.at.0 - g.x) / 60.0);
                    s.1 = s.1.max((s.1 + more).min(260.0));
                }
            }
            g.age < PASSES
        });
        self.gulps.extend(gulps);
        self.roots
            .retain(|r| r.age < r.to || r.up.0.abs() > 0.02 || r.up.1.abs() > 0.3);
        let Some(c) = &mut self.caul else { return };
        c.age += dt;
        let u = c.age / c.long;
        let now = !c.opens && u >= 0.84 && !c.gulped;
        c.gulped |= now;
        if u >= 1.0 {
            self.caul = None;
        }
        if now {
            self.gulp_at(0.0, 1.7, false);
        }
    }

    fn gulp_at(&mut self, x: f32, hard: f32, comes: bool) {
        self.gulps.push(Gulp {
            x,
            hard,
            age: 0.0,
            seen: 0.0,
            comes,
        });
    }

    /// Whether anything of a window hangs on it.
    fn bound(&self) -> bool {
        !self.roots.is_empty() || self.caul.is_some()
    }

    /// How far it is drawn up at a place, and how far to the side.
    fn drawn(&self, x: f32) -> (f32, f32) {
        let (mut up, mut dent, mut aside) = (0.0f32, 0.0f32, 0.0);
        for r in &self.roots {
            let far = (r.x - x) / r.wide();
            // Two that are close stand in one heap, and not one on the other.
            up += (r.high() * bump(far) * r.up.0.max(0.0)).powi(3);
            // What has just gone in leaves a hollow.
            dent = dent.max((0.35 * r.r + 14.0) * bump(far * 1.3) * -r.up.0);
            aside += (r.x - x) * 0.20 * bump(far * 0.7) * r.up.0;
        }
        // And however many there are, that has an end.
        let mut up = up.cbrt();
        up -= (up - MOUND).max(0.0) * 0.8;
        if let Some(c) = &self.caul {
            up = up.max(c.lift(x));
        }
        (up - dent, aside.clamp(-22.0, 22.0))
    }

    /// What goes through it just now, at a place: how far that bulges.
    fn passing(&self, x: f32) -> f32 {
        let all: f32 = self
            .gulps
            .iter()
            .map(|g| {
                let t = g.age / PASSES;
                let way = WAY * if g.comes { 1.0 - t } else { t };
                // What arrives is largest there; what goes away gets lost.
                let there =
                    smooth(0.0, 0.11, g.seen) * if g.comes { 1.0 } else { smooth(1.0, 0.55, t) };
                let there = there * if g.comes { smooth(1.0, 0.90, t) } else { 1.0 };
                11.0 * g.hard * there * bump(((x - g.x).abs() - way) / 44.0)
            })
            .sum();
        // Many at the same place are a crowd, not a tower.
        20.0 * (all / 20.0).tanh()
    }

    /// Whether it waits for a window.
    pub fn carries(&self) -> bool {
        self.unborn.is_some()
    }

    /// How large its belly is.
    fn belly(&self) -> f32 {
        self.unborn.as_ref().map_or(0.0, |u| {
            smooth(0.05, 1.3, u.age) * smooth(TERM, TERM - 0.7, u.age)
        })
    }

    /// What is in there wants out, and does not know where that is.
    fn carry(&mut self, dt: f32) {
        let Some(u) = &mut self.unborn else { return };
        u.age += dt;
        if u.age >= TERM {
            self.unborn = None;
            return;
        }
        if u.age < u.kick || u.age > TERM - 0.8 {
            return;
        }
        let d = &mut self.dice;
        u.kick = u.age + d.between(0.22, 0.80);
        let (at, hard) = (d.between(-0.26, 0.26), d.between(0.5, 1.0));
        let half = self.shape.wide() / 2.0;
        for (n, s) in self.nodes.iter_mut().zip(&mut self.skin) {
            let hit = bump((n.at.0 / half - at) * 7.0);
            if n.out.1 > 0.0 {
                n.v.1 += 950.0 * hard * hit * n.out.1;
            }
            s.1 += 380.0 * hard * hit;
        }
    }

    /// Lives through that.
    fn suffer(&mut self, dt: f32, time: f32) {
        self.carry(dt);
        let mut throes = std::mem::take(&mut self.throes);
        throes.retain_mut(|t| {
            t.age += dt;
            let part = t.age / t.long;
            let cramps: &[(f32, f32)] = if t.opens { &BIRTH } else { &FEAST };
            if !t.told
                && let Some(&(_, hard)) = cramps.get(t.next).filter(|c| part >= c.0)
            {
                t.next += 1;
                let last = t.next == cramps.len();
                self.cramp(hard * t.much, t.opens, t.side, last, time);
            }
            part < 1.0
        });
        self.throes = throes;
    }

    fn cramp(&mut self, hard: f32, opens: bool, side: f32, last: bool, time: f32) {
        let half = self.shape.wide() / 2.0;
        let base = self.caul.as_ref().map(|c| c.base);
        for (n, s) in self.nodes.iter_mut().zip(&mut self.skin) {
            // Its guts come out in the middle: there it is torn up, and the ends are drawn in for it.
            let x = n.at.0 / half;
            let middle = match base {
                Some(base) => 0.45 * smooth(base, base * 0.6, n.at.0.abs()),
                None => bump(x * 2.6 - 0.8 * side),
            };
            if n.out.1 > 0.0 {
                n.v.1 += 620.0 * hard * middle * n.out.1;
            }
            // And what they have got hold of pulls all of it over to where that is.
            n.v.0 += hard * (260.0 * side - 330.0 * x * (1.0 - middle));
            s.1 += hard * (260.0 * middle + 210.0 * wave(x * 9.0 + time * 7.0));
        }
        self.stir = self.stir.max(0.45 * hard);
        if hard > 0.8 && (last || opens) && !self.gone() {
            self.fling(5, 0.35, 360.0);
        }
    }

    /// Nothing of it is left to be seen.
    pub fn gone(&self) -> bool {
        self.swarm.gone >= 1.0
    }

    /// Tells every place of the outline where it belongs now.
    fn aim(&mut self) {
        for i in 0..NODES {
            let s = i as f32 / NODES as f32;
            let (a, b) = (self.shape.rest(s - 0.004), self.shape.rest(s + 0.004));
            let long = (b.0 - a.0).hypot(b.1 - a.1).max(0.01);
            let out = ((b.1 - a.1) / long, (a.0 - b.0) / long);
            // Lumps: it hangs together, but nobody has drawn it with a ruler.
            let k = s * TAU + self.phase;
            let lump = self.shape.girth()
                * if self.shape.bar { 0.18 } else { 0.42 }
                * (0.40 + 0.8 * (5.0 * k).sin() * (2.0 * k).cos() + 0.45 * (11.0 * k).sin());
            let (x, y) = self.shape.rest(s);
            let n = &mut self.nodes[i];
            // Outwards: inwards are the words.
            let lump = lump.max(-0.12 * self.shape.girth());
            n.next = (x + out.0 * lump, y + out.1 * lump);
            if out.1 < -0.7 {
                // It rests on the edge of the screen: no daylight under it.
                n.next.1 = n.next.1.min(y);
            }
            n.out = out;
        }
    }

    /// As it will be once it is there, for those who do not want to see it move.
    pub fn settle(&mut self) {
        for n in &mut self.nodes {
            (n.at, n.goal, n.v) = (n.next, n.next, (0.0, 0.0));
        }
        (self.age, self.stir) = (10.0, 0.0);
        (self.girth, self.band) = (self.shape.girth(), self.shape.band());
        self.reach = self.shape.reach();
        self.past = self.shape;
        self.said = Grid::new(0, 0);
        self.coils.clear();
        self.strands.clear();
        self.flecks.clear();
        (self.unborn, self.caul) = (None, None);
        self.throes.clear();
        self.roots.clear();
        self.gulps.clear();
        self.skin = [(0.0, 0.0); NODES];
        self.swarm.settle();
    }

    /// How far the words are to be read, from 0 to 1.
    pub fn told(&self) -> f32 {
        let (from, to) = self.manner.parts();
        smooth(from + 0.02, to, self.age) * (1.0 - self.swarm.gone / READ).max(0.0)
    }

    /// Whether it is on its way, and not just crawling about.
    pub fn moving(&self) -> bool {
        self.age < 0.75
            || self.stir > 0.08
            || !self.throes.is_empty()
            || self.unborn.is_some()
            || self.bound()
            || !self.gulps.is_empty()
            || self.swarm.moves()
    }

    /// It has arrived, but not come to rest: a last wobble, slime that is drawn in.
    pub fn fresh(&self) -> bool {
        self.age < 1.5
    }

    /// How long it takes to swallow what it said.
    fn gulp(&self) -> f32 {
        if self.past.bar { GULP.0 } else { GULP.1 }
    }

    fn whole(shape: Shape) -> (usize, usize) {
        (
            shape.cols + 2 * shape.side(),
            shape.rows + shape.foot() + shape.head(),
        )
    }

    /// What it covers, in characters: around the middle of the lower edge.
    pub fn size(&self) -> (usize, usize) {
        Self::whole(self.shape)
    }

    /// The sheet that it needs just now. As even as the words are, so that the middle stays there.
    pub fn room(&self) -> (usize, usize) {
        let (mut w, mut h) = Self::whole(self.shape);
        if self.gone() && !self.moving() {
            // Only what the pointer finds it by.
            return (w + w % 2, 1);
        }
        let mut free = FREE;
        // What flies needs its room until it is down.
        if self.moving() || !self.flecks.is_empty() {
            let before = Self::whole(self.past);
            (w, h) = (w.max(before.0), h.max(before.1));
            free = WILD;
        }
        // And what is drawn up more.
        let up = if self.bound() { MOUND + 44.0 } else { 0.0 };
        h += (up / CH as f32).ceil() as usize;
        if self.swarm.gone > 0.0 {
            w = w.max(cells(self.swarm.reach()));
        }
        (w + 2 * free + w % 2, h + free)
    }

    /// Where the words begin on a sheet of `w` by `h`.
    pub fn words(&self, w: usize, h: usize) -> (usize, usize) {
        Self::place(self.shape, w, h)
    }

    fn place(shape: Shape, w: usize, h: usize) -> (usize, usize) {
        (
            w.saturating_sub(shape.cols) / 2,
            // The marks in the bar stand out over the words, a row above and one below.
            h.saturating_sub(shape.foot() + shape.rows + usize::from(shape.bar)),
        )
    }

    pub fn step(&mut self, dt: f32, time: f32) {
        // Small steps while it throws itself around; what only breathes is as round in large ones.
        let moves = self.moving();
        let most = if moves { 0.007 } else { 0.017 };
        self.suffer(dt, time);
        let slow = 1.0 - (-dt * 0.9).exp();
        self.feels.0 += (self.works.0 - self.feels.0) * slow;
        self.feels.1 += (self.works.1 - self.feels.1) * slow;
        // From 48 beats a minute to 150. While guts of it are out it is one heart: it falls in with theirs, and
        // finds its own pace again afterwards.
        let own = mix(0.8, 2.5, self.feels.0);
        let theirs = self
            .throes
            .last()
            .and_then(|t| t.beat.map(|b| (b + t.age) * PULSE + BEATS));
        let more = theirs.map_or(0.0, |at| {
            let off = part(at - self.heart + 0.5) - 0.5;
            (PULSE + 7.0 * off).max(0.4) - own
        });
        let soon = if theirs.is_some() { 14.0 } else { 2.0 };
        self.haste += (more - self.haste) * (dt * soon).min(1.0);
        self.heart = part(self.heart + dt * (own + self.haste));
        let (mut left, before) = (dt.min(0.1), self.age);
        while left > 0.0 {
            let d = left.min(most);
            if self.bound() || !self.gulps.is_empty() {
                self.hold(d);
            }
            self.push(d, time);
            if moves {
                self.wobble(d);
            }
            left -= d;
        }
        if !moves {
            self.skin = [(0.0, 0.0); NODES];
        }
        let now = self.manner.bursts();
        if before < now && self.age >= now {
            self.burst();
        }
        self.fly(dt);
        let gone = self.swarm.gone;
        self.swarm
            .step(dt, !self.shape.bar || !self.throes.is_empty());
        if !self.swarm.hides && gone > KNOT && self.swarm.gone <= KNOT {
            // It runs into itself, and that goes through all of it.
            self.stir = self.stir.max(0.35);
            for (i, s) in self.skin.iter_mut().enumerate() {
                s.1 += 190.0 * wave(i as f32 * 0.9 + time);
            }
        }
        for g in &mut self.guts {
            let haste = 1.0 + 5.0 * self.stir + 3.0 * self.feels.0;
            g.s = (g.s + g.crawl * dt * haste).rem_euclid(1.0);
        }
        let mut burst = 0;
        for c in &mut self.cysts {
            c.age += dt;
            if c.age > c.life {
                burst += 1;
                *c = cyst(&mut self.dice);
            }
        }
        let calm = self.age > 1.0;
        for f in &mut self.feelers {
            f.age += dt;
            if f.age > f.life {
                let rest = f.long > 0.0 || !calm;
                f.age = 0.0;
                f.life = self.dice.between(1.4, 3.8);
                f.long = if rest {
                    0.0
                } else {
                    self.dice.between(1.9, 3.6)
                };
                f.s = self.dice.between(0.27, 0.73);
                f.phase = self.dice.between(0.0, TAU);
            }
        }
        for d in &mut self.drips {
            // Thick: it hangs, lets go, and falls faster and faster.
            d.v += dt * if d.fall > d.long { 260.0 } else { 7.0 };
            d.fall += d.v * dt;
        }
        let high = self.shape.high();
        self.drips.retain(|d| d.fall - d.long < high);
        if burst > 0 && calm && !self.shape.bar && self.drips.len() < 5 {
            let x = self.dice.between(-0.49, 0.49) * self.shape.wide();
            let long = self.dice.between(16.0, 50.0);
            self.drips.push(Drip {
                x,
                fall: 0.0,
                v: 3.0,
                long,
            });
        }
    }

    fn push(&mut self, dt: f32, time: f32) {
        self.age += dt;
        if !self.shape.bar && self.swarm.gone > UP {
            // First it wells up, no more of it than the bar is. A panel grows out of that, and cannot
            // open before it is there.
            let ready = smooth(GROWS, UP, self.swarm.gone);
            self.age = self.age.min(self.manner.parts().0 * 0.8 * ready);
        }
        let (pace, calm) = self.manner.springs();
        let grow = 1.0 - (-dt * 9.0).exp();
        self.girth += (self.shape.girth() - self.girth) * grow;
        self.band += (self.shape.band() - self.band) * grow;
        self.reach += (self.shape.reach() - self.reach) * grow;
        // Before it throws itself anywhere it draws itself in.
        let squat = smooth(0.0, 0.03, self.age) * smooth(0.09, 0.04, self.age) * 5.0;
        let before: [(f32, f32); NODES] = std::array::from_fn(|i| self.nodes[i].v);
        let mut speed = 0.0f32;
        let all = 0.09 * wave(time * 2.4);
        let (near, belly) = (self.near, self.belly());
        let half = self.shape.wide() / 2.0;
        let drawn: Option<[(f32, f32); NODES]> = (self.shape.bar && self.bound())
            .then(|| std::array::from_fn(|i| self.drawn(self.nodes[i].goal.0)));
        for (i, n) in self.nodes.iter_mut().enumerate() {
            if self.age >= n.wait {
                n.goal = n.next;
            }
            let k = i as f32 / NODES as f32 * TAU;
            // It breathes, in waves that run around it, both ways and never in step.
            let mut out = self.girth
                * (0.15 * wave(3.0 * k - time * 1.9) + 0.12 * wave(7.0 * k + time * 1.3) + all)
                - squat;
            if let Some((x, y)) = near {
                let far = far(n.at.0 - x, n.at.1 - y);
                out += self.girth * 0.75 * (1.0 - far / 90.0).max(0.0).powi(2);
            }
            if belly > 0.0 && n.out.1 > 0.0 {
                out += self.girth * 3.4 * belly * bump(n.goal.0 / half * 3.0);
            }
            let mut to = (n.goal.0 + n.out.0 * out, n.goal.1 + n.out.1 * out);
            if let Some(d) = &drawn
                && n.out.1 > 0.0
            {
                to.0 += d[i].1 * n.out.1;
                to.1 += d[i].0 * n.out.1;
            }
            // No two places of it are as strong.
            let pace = pace * (1.0 + 0.13 * wave(i as f32 * 2.4));
            let (a, b) = (before[(i + NODES - 1) % NODES], before[(i + 1) % NODES]);
            // What moves drags what is next to it along.
            let drag = 11.0;
            n.v.0 += ((to.0 - n.at.0) * pace * pace - 2.0 * calm * pace * n.v.0
                + drag * ((a.0 + b.0) / 2.0 - n.v.0))
                * dt;
            n.v.1 += ((to.1 - n.at.1) * pace * pace - 2.0 * calm * pace * n.v.1
                + drag * ((a.1 + b.1) / 2.0 - n.v.1))
                * dt;
            n.at.0 += n.v.0 * dt;
            n.at.1 += n.v.1 * dt;
            // It falls on what lies there, and not through it.
            let floor = n.goal.1 - self.girth * 0.35;
            if self.shape.bar && n.out.1 > 0.5 && n.at.1 < floor && n.goal == n.next {
                (n.at.1, n.v.1) = (floor, n.v.1.abs() * 0.22);
            }
            // What stops or starts leaves its skin behind.
            let (dx, dy) = (n.v.0 - before[i].0, n.v.1 - before[i].1);
            self.skin[i].1 -= 0.30 * (dx * n.out.0 + dy * n.out.1);
            speed = speed.max(n.v.0.abs().max(n.v.1.abs()));
        }
        let stir = ((speed - 25.0) / 700.0).clamp(0.0, 1.0);
        self.stir += (stir - self.stir) * (dt * if stir > self.stir { 40.0 } else { 7.0 }).min(1.0);
    }

    /// What the skin does with that: it is drawn back, swings, and hands it on to what is next to it.
    fn wobble(&mut self, dt: f32) {
        let far: [f32; NODES] = std::array::from_fn(|i| self.skin[i].0);
        let most = WOBBLE * self.girth;
        for (i, s) in self.skin.iter_mut().enumerate() {
            let next = far[(i + NODES - 1) % NODES] + far[(i + 1) % NODES] - 2.0 * s.0;
            s.1 += (RUNS * RUNS * next - 760.0 * s.0 - 9.0 * s.1) * dt;
            s.0 += s.1 * dt;
            if s.0.abs() > most {
                (s.0, s.1) = (most.copysign(s.0), s.1 * 0.5);
            }
        }
    }

    /// Where it bursts, bits of it fly.
    fn burst(&mut self) {
        let d = &mut self.dice;
        let (many, wide, up) = match self.manner {
            Manner::Boil => (10, 0.30, 430.0),
            Manner::Unfold => (9, 0.70, 400.0),
            Manner::Climb | Manner::Clench => (6, 0.5, 330.0),
            Manner::Sink => {
                // What was above goes to the sides.
                for (n, s) in self.nodes.iter().zip(&mut self.skin) {
                    let side = (n.goal.0 / self.shape.wide() * 2.0).abs().min(1.0);
                    s.1 += 620.0 * side.powi(3) + d.between(-120.0, 120.0);
                }
                (5, 0.9, 300.0)
            }
        };
        self.fling(many, wide, up);
    }

    /// So many bits of it, from so much of its width, so fast.
    fn fling(&mut self, many: usize, wide: f32, up: f32) {
        let d = &mut self.dice;
        for _ in 0..many {
            let side = d.between(-1.0, 1.0);
            let x = side * wide * self.shape.wide() / 2.0;
            let near = |n: &&Node| (n.at.0 - x).abs();
            let Some(top) = self
                .nodes
                .iter()
                .filter(|n| n.out.1 > 0.3)
                .min_by(|a, b| near(a).total_cmp(&near(b)))
            else {
                return;
            };
            self.flecks.push(Fleck {
                at: (x, top.at.1 + self.girth * 0.5),
                v: (
                    side * 190.0 + d.between(-70.0, 70.0),
                    up * d.between(0.45, 1.0),
                ),
                r: d.between(4.5, 9.5),
                kind: [0, 1, 0, 2, 1][(d.roll() * 5.0) as usize % 5],
            });
        }
    }

    fn fly(&mut self, dt: f32) {
        for f in &mut self.flecks {
            f.v.1 -= 1250.0 * dt;
            f.at.0 += f.v.0 * dt;
            f.at.1 += f.v.1 * dt;
        }
        // It takes back what falls on it.
        let (sides, sink) = (&self.sides, self.band * 0.4);
        self.flecks.retain(|f| {
            let col = f.at.0 / CW as f32 + sides.len() as f32 / 2.0;
            let top = sides.get(col.max(0.0) as usize).map_or(f32::MIN, |s| s.1);
            f.at.1 > -f.r && (f.v.1 > 0.0 || f.at.1 > top - sink)
        });
    }

    /// The outline of this frame, `RING` places, which way is out at each, and how full it is there.
    fn trace(&mut self, cols: usize, time: f32) {
        self.ring.clear();
        let step = RING / NODES;
        let at: [(f32, f32); NODES] = std::array::from_fn(|i| {
            let n = &self.nodes[i];
            let mut s = self.skin[i].0;
            if n.out.1 > 0.0 && !self.gulps.is_empty() {
                s += self.passing(n.at.0) * n.out.1;
            }
            (n.at.0 + n.out.0 * s, n.at.1 + n.out.1 * s)
        });
        let full = self.full(&at);
        for i in 0..NODES {
            let p = |k: usize| at[(i + NODES + k - 1) % NODES];
            let (a, b, c, d) = (p(0), p(1), p(2), p(3));
            for k in 0..step {
                let t = k as f32 / step as f32;
                let curve = |a: f32, b: f32, c: f32, d: f32| {
                    let (m, n) = ((c - a) / 2.0, (d - b) / 2.0);
                    let (e, f) = (2.0 * b - 2.0 * c + m + n, 3.0 * c - 3.0 * b - 2.0 * m - n);
                    (
                        ((e * t + f) * t + m) * t + b,
                        (3.0 * e * t + 2.0 * f) * t + m,
                    )
                };
                let ((x, dx), (y, dy)) = (curve(a.0, b.0, c.0, d.0), curve(a.1, b.1, c.1, d.1));
                let long = far(dx, dy).max(0.01);
                let full = mix(full[i], full[(i + 1) % NODES], t);
                self.ring.push([x, y, dy / long, -dx / long, full]);
            }
        }
        if self.swarm.gone > 0.0 {
            self.drag(time);
        }
        self.floor = self.shape.rest(0.0).1 + self.band;
        self.sides.clear();
        self.sides.resize(cols, (f32::MAX, f32::MIN));
        let half = cols as f32 / 2.0;
        for i in 0..RING {
            let (a, b) = (self.ring[i], self.ring[(i + 1) % RING]);
            let (a, b) = if a[0] < b[0] { (a, b) } else { (b, a) };
            let (from, to) = (a[0] / CW as f32 + half, b[0] / CW as f32 + half);
            let first = (from.max(0.0) as usize).min(cols - 1);
            let last = (to.max(0.0) as usize).min(cols - 1);
            for (n, s) in self.sides[first..=last].iter_mut().enumerate() {
                let t = ((first + n) as f32 + 0.5 - from) / (to - from).max(0.01);
                let y = mix(a[1], b[1], t.clamp(0.0, 1.0));
                *s = (s.0.min(y), s.1.max(y));
            }
        }
    }

    /// Carries the outline to where it has crawled. What hangs on it does not notice.
    fn drag(&mut self, time: f32) {
        let far = |i: usize| self.ring.iter().map(|p| p[i]).fold(1.0, f32::max);
        self.swarm.crawl(far(0), far(1), time);
        for p in &mut self.ring {
            let (x, y, full) = self.swarm.at(p[0], p[1]);
            // Where a window hangs on it, it wells up first, and is not gone before that lets go.
            let held = self
                .roots
                .iter()
                .map(|r| r.near(p[0], 1.25))
                .fold(0.0, f32::max);
            let held = self
                .caul
                .as_ref()
                .map_or(held, |c| held.max(smooth(0.0, 0.5, c.lift(p[0]) / LIP)));
            (p[0], p[1], p[4]) = (
                mix(x, p[0], held),
                mix(y, p[1], held),
                p[4] * mix(full, 1.0, held),
            );
        }
        for i in 0..RING {
            let (a, b) = (self.ring[(i + RING - 1) % RING], self.ring[(i + 1) % RING]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let long = self::far(dx, dy).max(0.01);
            (self.ring[i][2], self.ring[i][3]) = (dy / long, -dx / long);
        }
    }

    /// None of it gets lost: it is thin where it is drawn out and thick where it is squeezed.
    fn full(&self, at: &[(f32, f32); NODES]) -> [f32; NODES] {
        let much = (self.stir * 4.0).min(1.0);
        if much < 0.01 {
            return [1.0; NODES];
        }
        let next = |i: usize| at[(i + 1) % NODES];
        let long: [f32; NODES] =
            std::array::from_fn(|i| far(next(i).0 - at[i].0, next(i).1 - at[i].1));
        let even = 2.0 * long.iter().sum::<f32>() / NODES as f32;
        std::array::from_fn(|i| {
            let drawn = (long[i] + long[(i + NODES - 1) % NODES]) / even;
            let full = drawn.max(0.1).sqrt().recip().clamp(0.70, 1.45);
            mix(1.0, full, much) * (1.0 + 0.35 * self.skin[i].0 / self.girth)
        })
    }

    /// A place of the outline, which way is out, and how full it is.
    fn on(ring: &[[f32; 5]], s: f32) -> [f32; 5] {
        let at = part(s) * RING as f32;
        let i = at as usize % RING;
        let (a, b, t) = (ring[i], ring[(i + 1) % RING], at.fract());
        std::array::from_fn(|k| mix(a[k], b[k], t))
    }

    pub fn draw(&mut self, out: &mut Grid, words: &Grid, time: f32) {
        let (cols, rows) = (out.w, out.h);
        if self.gone() {
            return out.wipe(Cell::default());
        }
        self.trace(cols, time);
        let beat = self.heart * 1.25;
        let beat = bump((beat - 0.12) / 0.07) + 0.6 * bump((beat - 0.36) / 0.08);
        let (pulse, bloat) = self.feels;
        let beat = beat * (1.0 + 0.9 * pulse);
        let (from, to) = self.manner.parts();
        let gulp = smooth(0.0, self.gulp(), self.age);
        // How much lies over the words.
        let cover = if self.age < from {
            gulp
        } else {
            smooth(to, from, self.age)
        };
        let swell = 1.0 + 0.10 * beat + 0.30 * cover + 0.25 * self.stir + 0.16 * bloat;
        let mut stamp = std::mem::take(&mut self.heap);
        stamp.wipe(cols, rows);
        let mut path = std::mem::take(&mut self.path);
        let round: f32 = (0..RING)
            .map(|i| {
                let (a, b) = (self.ring[i], self.ring[(i + 1) % RING]);
                far(a[0] - b[0], a[1] - b[1])
            })
            .sum();
        let (g, half) = (self.girth, self.reach);
        // The upper ones first: what they cover is not worked out again.
        for (id, gut) in self.guts.iter().enumerate().rev() {
            let r = gut.r * g * swell;
            let long = gut.span * round;
            let steps = (long * (1.0 + gut.sway) / (1.3 * r).max(13.0)).clamp(8.0, 220.0) as usize;
            let fold = long / gut.folds;
            // Something goes through it now and then.
            let bolus = (part(time * 0.13 + gut.phase) * 1.5 - 0.25) * long;
            path.clear();
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let [x, y, nx, ny, thick] = Self::on(&self.ring, gut.s + gut.span * t);
                let a = t * gut.folds * TAU + gut.phase + time * 1.5 * gut.crawl.signum();
                // Leaning back on itself at every turn is what makes it a gut and not a wave.
                let half = half * thick.min(1.0);
                let (off, back) = (
                    half * (gut.sway * wave(a) + 0.16 * wave(a * 0.37 - time * 0.9)),
                    wave(2.0 * a) * (fold * 0.16).min(half),
                );
                let end = (t.min(1.0 - t) * long / (2.0 * r)).min(1.0).sqrt();
                let full = 1.0 + 0.45 * bump((t * long - bolus) / (r * 1.7));
                path.push([
                    x + nx * off - ny * back,
                    y + ny * off + nx * back,
                    g * (gut.depth + 0.55 * wave(a * 0.5 + gut.phase * 3.0 + PI / 2.0)) + 1.0,
                    r * (0.25 + 0.75 * end) * full * thick,
                ]);
            }
            stamp.tube(&path, id as u8, gut.kind, false);
        }
        for (n, c) in self.cysts.iter().enumerate() {
            let grown = smooth(0.0, 0.75, c.age / c.life);
            let pop = smooth(c.life - 0.12, c.life, c.age);
            let r = c.r * g * grown * (1.0 + 0.5 * pop) * (1.0 - pop) * swell * (1.0 + 0.5 * bloat);
            if r > 2.5 {
                let [x, y, nx, ny, thick] = Self::on(&self.ring, c.s);
                let half = half * thick.min(1.0);
                let at = [
                    x + nx * c.off * half,
                    y + ny * c.off * half,
                    g * 2.0,
                    r * thick.min(1.3) * (1.0 + 0.06 * (time * 5.0 + n as f32).sin()),
                ];
                stamp.tube(&[at, at], 40 + n as u8, c.kind, false);
            }
        }
        if cover > 0.02 {
            self.coil(&mut stamp, &mut path, time);
        }
        if self.bound() {
            self.stretch(&mut stamp, &mut path, time);
            self.collar(&mut stamp, &mut path, time);
        }
        self.feel(&mut stamp, &mut path, time);
        self.slime(&mut stamp, &mut path, time);
        for (n, f) in self.flecks.iter().enumerate() {
            // Drawn out by its own speed.
            let tail = (f.at.0 - f.v.0 * 0.028, f.at.1 - f.v.1 * 0.028);
            let ends = [
                [f.at.0, f.at.1, g * 2.6, f.r],
                [tail.0, tail.1, g * 2.6, f.r * 0.35],
            ];
            stamp.tube(&ends, 70 + n as u8, f.kind, false);
        }
        self.heap = stamp;
        self.path = path;
        self.ink(out, words, time, beat);
        self.drop(out);
    }

    /// The heap over the words, on its way in or out.
    fn coil(&self, stamp: &mut Stamper, path: &mut Vec<[f32; 4]>, time: f32) {
        let (from, to) = self.manner.parts();
        let gulp = smooth(0.0, self.gulp() * 0.9, self.age);
        let half = stamp.cols as f32 / 2.0;
        let edge = |col: usize| self.sides[col.min(self.sides.len() - 1)];
        let left = self.sides.iter().position(|s| s.0 < s.1).unwrap_or(0);
        let right = self.sides.iter().rposition(|s| s.0 < s.1).unwrap_or(0);
        if right <= left + 2 {
            return;
        }
        let many = self.coils.len() as f32;
        let mid = edge((left + right) / 2);
        let apart = ((mid.1 - mid.0) / many).max(6.0);
        // They end in the rim, not beyond it.
        let inset = (self.girth * 0.8 / CW as f32) as usize + 1;
        let (left, right) = (
            left + inset,
            right.saturating_sub(inset).max(left + inset + 3),
        );
        let wide = ((right - left) * CW) as f32;
        for (n, c) in self.coils.iter().enumerate() {
            // Each lets go at its own time.
            let late = c.late * (to - from) * 0.5;
            let gone = smooth(from + late, to - (to - from) * 0.15 + late * 0.5, self.age);
            if gone >= 1.0 {
                continue;
            }
            let shrink = if self.manner == Manner::Boil {
                1.0
            } else {
                1.0 - 0.75 * gone
            };
            let r = (apart * 0.78).clamp(self.girth * 0.8, 34.0) * mix(0.4, 1.0, gulp) * shrink;
            if r < 2.5 {
                continue;
            }
            let folds = (wide / (apart.max(20.0) * 3.4) * c.folds).clamp(2.0, 11.0);
            let to_v = if c.v > 0.5 || many < 2.5 && n == 1 {
                1.0
            } else {
                0.0
            };
            let (t0, t1) = if self.manner == Manner::Climb {
                (gone, 1.0)
            } else {
                (0.0, 1.0)
            };
            let steps = (wide * (t1 - t0) * 1.5 / (r * 1.1)).clamp(6.0, 120.0) as usize;
            path.clear();
            for i in 0..=steps {
                let t = mix(t0, t1, i as f32 / steps as f32);
                let col = left as f32 + 1.0 + t * (right - left - 2) as f32;
                let (low, high) = edge(col as usize);
                // It comes from the rim, over the words, and goes back there.
                let v = if self.manner == Manner::Climb {
                    mix(to_v, c.v, gulp)
                } else {
                    mix(c.v, to_v, gone.max(1.0 - gulp))
                };
                let a =
                    t * folds * TAU + c.phase + time * 4.0 * if n % 2 == 0 { 1.0 } else { -1.0 };
                let r = r * (0.35 + 0.65 * (t.min(1.0 - t) * 9.0).min(1.0));
                let mut r = r * (1.0 + 0.16 * (t * folds * 9.0 - time * 9.0).sin());
                if self.manner == Manner::Boil {
                    let side = (2.0 * t - 1.0).abs();
                    r *= smooth(gone * 1.5 - 0.45, gone * 1.5, side);
                }
                path.push([
                    (col - half) * CW as f32
                        + (2.0 * a).sin() * apart * 0.3 * (t.min(1.0 - t) * 6.0).min(1.0),
                    mix(low, high, v) + a.sin() * apart * 0.55 * (1.0 - gone) * gulp,
                    self.girth * (4.0 + 0.8 * (a * 0.5 + n as f32 * 2.0).cos()),
                    r.max(0.5),
                ]);
            }
            stamp.tube(path, COILS + n as u8, c.kind, true);
        }
    }

    /// How high the outline is there.
    fn top(&self, x: f32) -> f32 {
        let at = x / CW as f32 + self.sides.len() as f32 / 2.0 - 0.5;
        let last = self.sides.len() as f32 - 1.001;
        let at = at.clamp(0.0, last.max(0.0));
        let (a, b) = (
            self.sides[at as usize].1,
            self.sides[(at as usize + 1).min(self.sides.len() - 1)].1,
        );
        if a < 0.0 || b < 0.0 {
            a.max(b).max(0.0)
        } else {
            mix(a, b, at.fract())
        }
    }

    /// Where it is drawn up it is not hollow: under the guts of its edge there is flesh, in cords that are
    /// drawn out with it.
    fn stretch(&self, stamp: &mut Stamper, path: &mut Vec<[f32; 4]>, time: f32) {
        const APART: f32 = 17.0;
        let flat = self.shape.rest(0.5).1;
        let many = (self.shape.wide() / 2.0 / APART) as i32;
        for k in -many..=many {
            let own = k as f32 * 2.4;
            let x = k as f32 * APART + 5.0 * wave(own);
            // None goes straight up: they cross.
            let slant = 15.0 * wave(own * 1.9 + 0.6);
            let high = self.top(x);
            let more = high - flat;
            if more < 7.0 {
                continue;
            }
            let (low, thin) = (flat - 9.0, (1.0 + more / 60.0).recip());
            // They run together to where it is pulled.
            let lean = self.drawn(x).1;
            let grown = smooth(7.0, 20.0, more);
            path.clear();
            for i in 0..=6 {
                let t = i as f32 / 6.0;
                path.push([
                    x + lean * t + slant * (t - 0.5) + 5.0 * wave(t * 3.6 + own * 1.7 + time * 0.9),
                    mix(low, high - 5.0, t),
                    self.girth * (1.15 + 0.55 * wave(t * 2.9 + own * 3.1)),
                    // Thinnest half way, as whatever is drawn out.
                    (14.0 + 3.0 * wave(own * 1.3))
                        * grown
                        * (1.0 - (1.0 - thin) * 0.8 * bump(t * 2.0 - 1.0))
                        * (1.0 + 0.10 * wave(t * 8.0 - time * 3.4 + own)),
                ]);
            }
            let kind = [0, 1, 0, 3, 0, 1, 2][k.rem_euclid(7) as usize];
            stamp.tube(path, 16 + k.rem_euclid(24) as u8, kind, false);
        }
    }

    /// What goes over from the bar into what grows out of it: a rim that lies around it in front, and
    /// sinews that run up on it and end there.
    fn collar(&self, stamp: &mut Stamper, path: &mut Vec<[f32; 4]>, time: f32) {
        let g = self.girth;
        for (n, r) in self.roots.iter().enumerate() {
            let up = r.up.0.clamp(0.0, 1.25);
            if up < 0.08 {
                continue;
            }
            // Once that has gone there is nothing left for them to hold on to.
            let holds = if r.out() { up } else { up.powi(4) };
            let id = 120 + (n as u8 % 16) * 8;
            let (wide, thick) = (r.r * 1.18 + 5.0, (r.r * 0.27).clamp(5.0, 11.0));
            // It works: what goes through there is squeezed.
            let squeeze = 1.0 + 0.05 * wave(time * 6.0 + r.phase);
            path.clear();
            for i in 0..=12 {
                let t = i as f32 / 6.0 - 1.0;
                let x = r.x + t * wide * squeeze;
                let y = self.top(x) - r.r * 0.30 * (1.0 - t * t) * up
                    + 1.6 * wave(t * 5.0 + r.phase + time * 1.7);
                path.push([
                    x,
                    y,
                    g * (2.1 - 0.9 * t * t),
                    thick
                        * up.min(1.0)
                        * (1.0 - 0.45 * t * t)
                        * (1.0 + 0.10 * wave(t * 7.0 - time * 3.0 + r.phase)),
                ]);
            }
            stamp.tube(path, id, 1, false);
            let many = if r.r < 15.0 { 3 } else { 5 };
            for k in 0..many {
                let side = (k as f32 + 0.5) / many as f32 * 2.0 - 1.0
                    + 0.16 * wave(r.phase * 3.0 + k as f32 * 2.1);
                let from = r.x + side * (r.r * 1.75 + 8.0);
                let to = r.x + side * r.r * 0.86;
                let long = (15.0 + 0.62 * r.r.min(46.0))
                    * (1.0 + 0.34 * wave(k as f32 * 2.7 + r.phase))
                    * holds;
                let own = k as f32 * 1.9 + r.phase;
                self.sinew(
                    stamp,
                    path,
                    id + 1 + k,
                    [from, to],
                    long,
                    (r.r * 0.24).clamp(4.0, 9.0) * up.min(1.0),
                    own,
                    time,
                );
            }
        }
        let Some(c) = &self.caul else { return };
        // The lip of it, all along, and the skin above it in folds.
        path.clear();
        let steps = 40;
        for i in 0..=steps {
            let x = (i as f32 / steps as f32 * 2.0 - 1.0) * (c.base + 6.0);
            let rim = c.rim(x);
            path.push([
                x,
                self.top(x) - 5.0 * rim + 2.2 * wave(x * 0.045 + c.phase + time * 1.4),
                g * 2.0,
                (9.5 * rim * (1.0 + 0.16 * wave(x * 0.07 - time * 2.6 + c.phase))).max(0.5),
            ]);
        }
        stamp.tube(path, 120, 1, false);
        let many = (c.base / 24.0) as usize;
        for k in 0..many {
            let side = (k as f32 + 0.5) / many as f32 * 2.0 - 1.0;
            let own = k as f32 * 2.3 + c.phase;
            let x = (side + 0.035 * wave(own * 1.7)) * (c.base - 14.0);
            let rim = c.rim(x);
            if rim < 0.15 {
                continue;
            }
            let long = (17.0 + 9.0 * wave(own)) * rim;
            self.sinew(
                stamp,
                path,
                121 + k as u8 % 60,
                [x + 5.0 * wave(own), x * 0.985],
                long,
                (5.6 + 1.4 * wave(own * 3.0)) * rim,
                own,
                time,
            );
        }
    }

    /// One of those: up from the bar at one place, and thinner and thinner on to the other.
    #[allow(clippy::too_many_arguments)]
    fn sinew(
        &self,
        stamp: &mut Stamper,
        path: &mut Vec<[f32; 4]>,
        id: u8,
        x: [f32; 2],
        long: f32,
        r: f32,
        own: f32,
        time: f32,
    ) {
        let (low, high) = (self.top(x[0]) - 11.0, self.top(x[1]) + long);
        path.clear();
        for i in 0..=8 {
            let t = i as f32 / 8.0;
            // Out of the bar it is flat, then it turns up.
            let across = smooth(0.0, 1.0, t.sqrt());
            path.push([
                mix(x[0], x[1], across) + 2.0 * wave(t * 4.0 + own - time * 1.8) * t,
                mix(low, high, t * t * 0.55 + t * 0.45),
                self.girth * mix(1.7, 0.5, t),
                r * mix(1.0, 0.30, t) * (1.0 + 0.14 * wave(t * 9.0 - time * 4.0 + own)),
            ]);
        }
        stamp.tube(path, id, if own.fract() > 0.72 { 3 } else { 0 }, false);
    }

    /// Small ones that feel about while there is nothing to do.
    fn feel(&self, stamp: &mut Stamper, path: &mut Vec<[f32; 4]>, time: f32) {
        // It has no legs: they are drawn in before it goes.
        let here = 1.0 - smooth(0.0, 0.08, self.swarm.gone);
        for (n, f) in self.feelers.iter().enumerate() {
            let out = (f.age / f.life * PI).sin().max(0.0).sqrt() * here;
            if f.long == 0.0 || out < 0.15 {
                continue;
            }
            let [x, y, nx, ny, _] = Self::on(&self.ring, f.s);
            let long = f.long * self.girth * out + self.band * 0.4;
            path.clear();
            for i in 0..=9 {
                let t = i as f32 / 9.0;
                let bend = ((time * 2.3 + f.phase - t * 2.4).sin() * 0.75
                    + (time * 3.9 + f.phase * 2.0).sin() * 0.25)
                    * t
                    * t;
                path.push([
                    x + (nx * t - ny * bend * 0.7) * long,
                    y + (ny * t + nx * bend * 0.7) * long,
                    self.girth * 1.2,
                    self.girth * mix(0.55, 0.17, t),
                ]);
            }
            stamp.tube(path, 80 + n as u8, 1, false);
        }
    }

    /// Turns what is known of each character into the character.
    fn ink(&mut self, out: &mut Grid, words: &Grid, time: f32, beat: f32) {
        let (cols, rows) = (out.w, out.h);
        // Until it is swallowed, what it said before.
        let old = self.age < self.gulp() && !self.said.cells.is_empty();
        let (told, shape) = if old {
            (&self.said, self.past)
        } else {
            (words, self.shape)
        };
        let (x0, y0) = Self::place(shape, cols, rows);
        self.worded.clear();
        self.worded.resize(cols * rows, false);
        for y in 0..told.h.min(rows - y0) {
            for x in 0..told.w.min(cols - x0) {
                let c = told.cells[y * told.w + x];
                if c.glyph | c.part != 0 || c.ground > GROUND {
                    let at = (y0 + y) * cols + x0 + x;
                    // And a hair's breadth on either side of it.
                    self.worded[at] = true;
                    self.worded[at - 1] = true;
                    self.worded[(at + 1).min(cols * rows - 1)] = true;
                }
            }
        }
        let (from, to) = self.manner.parts();
        // What it swallows is under it.
        let eaten = old && !self.past.bar && self.age > 0.03;
        let whole = self.swarm.gone < READ;
        let still = whole && (old || self.age >= if shape.bar { from } else { to });
        let torn = if self.age < from {
            1.0 - smooth(0.0, self.gulp(), self.age)
        } else {
            smooth(from, to, self.age)
        };
        // The bar has no holes: what is between its guts is skin.
        let bar = shape.bar || self.past.bar && self.age < from;
        let bare = Cell {
            ground: GROUND,
            ..Cell::default()
        };
        let top = self.girth * 3.0;
        for row in 0..rows {
            let y = ((rows - row) as f32 - 0.5) * CH as f32;
            for col in 0..cols {
                let i = row * cols + col;
                let high = self.heap.height(col, row);
                let x = (col as f32 + 0.5 - cols as f32 / 2.0) * CW as f32;
                let (tx, ty) = (col.wrapping_sub(x0), row.wrapping_sub(y0));
                let said = if whole && tx < told.w && ty < told.h {
                    told.cells[ty * told.w + tx]
                } else {
                    Cell::default()
                };
                let mut over = false;
                let flesh = if high > 0.0 {
                    let p = self.heap.top(col, row);
                    over = p.over;
                    // What is nearer to the light throws a shadow on it.
                    let edge = high + self.girth * 0.7;
                    let (left, above) = (col.max(1) - 1, row.max(1) - 1);
                    let shade = self.heap.height(left, above) > edge
                        || self.heap.height(col, above) > edge
                        || self.heap.height(left, row) > edge;
                    let deep = 0.50 + 0.50 * smooth(0.0, top, high);
                    let dim = deep * if shade { 0.55 } else { 1.0 };
                    let at = p.at(x, y);
                    let mut cell = skin(p, &at, time, dim, beat);
                    // Its edge is no wall: the last of it is letters with nothing under them.
                    if at.face.0 * at.face.0 + at.face.1 * at.face.1 > 0.62 && self.rim(col, row) {
                        cell.ground = if self.paper {
                            // On a light ground that would be a dotted line. There it is its own dark.
                            dimmed(cell, 3).0
                        } else {
                            CLEAR
                        };
                    }
                    Some(cell)
                } else if self.inside(col, y) {
                    // Under it there is nothing to be read either.
                    let (torn, dim) = if bar || y < self.sides[col].0 {
                        (0.0, 0.6)
                    } else {
                        (torn, 1.0)
                    };
                    let film = self.film(x, y, torn, time);
                    Some(film.map_or(
                        if said.ground == CLEAR { bare } else { said },
                        |(kind, light, place)| letter(kind, light * dim, place),
                    ))
                } else {
                    None
                };
                out.cells[i] = match flesh {
                    None => Cell::default(),
                    Some(flesh) if !still || over || flesh.ground < UNDER => flesh,
                    Some(flesh) if shape.bar => cut(said, flesh, self.paper),
                    Some(flesh) if self.worded[i] && high > 0.0 && !eaten => {
                        // The words of a panel lie on it, and are read whatever goes on underneath.
                        let (ground, _) = dimmed(flesh, 3);
                        Cell {
                            ground: said.ground.max(ground),
                            ink: on_meat(said.ink, self.paper),
                            ..said
                        }
                    }
                    Some(flesh) => flesh,
                };
            }
        }
    }

    /// The skin under the heap: fibres drawn tight, that part along their length until it is gone.
    fn film(&self, x: f32, y: f32, torn: f32, time: f32) -> Option<(u8, f32, u32)> {
        if torn >= 1.0 {
            return None;
        }
        let tight = 0.75 + 0.45 * torn;
        let slow = wave(y * 0.011 + x * 0.006);
        let n = wave(x * 0.034 * tight + 1.9 * slow)
            + 0.8 * wave(y * 0.021 + 1.8 * wave(x * 0.017) - time * 1.5)
            + 0.6 * wave(x * 0.083 + y * 0.019);
        // Ragged: a hole with a smooth edge would look back.
        let n = n
            + 0.75 * wave(x * 0.21 + 2.2 * wave(y * 0.10))
            + 0.55 * wave(y * 0.17 + 2.6 * wave(x * 0.14));
        // Where it gives first.
        let wide = self.shape.wide() / 2.0 + 1.0;
        let first = match self.manner {
            Manner::Climb => x / wide * 0.6,
            Manner::Boil => (x / wide).abs() * 1.1 - 0.5,
            _ => 0.0,
        };
        let left = n / 3.5 + first * (1.0 - (2.0 * torn - 1.0).abs()) - (torn * 2.25 - 1.12);
        if left <= 0.0 {
            return None;
        }
        let a = x * 0.088 * tight + 2.6 * slow;
        let across = wave(a) * 0.68 + 0.26 * wave(x * 0.31 + 3.0 * slow);
        let along = 0.34 * wave(y * 0.062 + 1.4 * wave(x * 0.03) + time * 3.0);
        let up = (1.0 - across * across - along * along).max(0.04).sqrt();
        // Its lips curl up, wet.
        let lip = (1.0 - left * 7.0).max(0.0) * (0.55 + 0.45 * wave(x * 0.4 + y * 0.3));
        let light = relief(across, along - 0.5 * lip, up) * (0.62 + 0.6 * lip);
        let kind = if wave(a * 0.31 + slow) > 0.86 {
            3
        } else {
            u8::from(lip > 0.3)
        };
        let place = hash(under(a * 1.6) as u32, under(y * 0.11 - time * 9.0) as u32);
        Some((kind, light, place))
    }

    /// Whether it is behind the outline. It lies on the edge of the screen: no daylight under it.
    fn inside(&self, col: usize, y: f32) -> bool {
        let (low, high) = self.sides[col];
        y < high && (low < y || low < self.floor)
    }

    /// Whether the wall can be seen right beside it, or above.
    fn rim(&self, col: usize, row: usize) -> bool {
        let y = ((self.heap.rows - row) as f32 - 0.5) * CH as f32;
        let out = |col: usize, y: f32, row: usize| {
            self.heap.height(col, row) == 0.0 && !self.inside(col, y)
        };
        col == 0
            || row == 0
            || col + 1 >= self.heap.cols
            || out(col - 1, y, row)
            || out(col + 1, y, row)
            || out(col, y + CH as f32, row - 1)
    }

    /// Whether a word stands at a place of the sheet, or the flesh.
    fn free(&self, cols: usize, col: i32, row: usize) -> bool {
        let i = row * cols + col.max(0) as usize;
        (0..cols as i32).contains(&col)
            && row < self.heap.rows
            && self.heap.height(col as usize, row) == 0.0
            && !self.worded[i]
    }

    /// Between the edges of the wound: necks that get thin, tear, and are drawn in with a drop at the tip.
    fn slime(&self, stamp: &mut Stamper, path: &mut Vec<[f32; 4]>, time: f32) {
        let since = self.age - self.manner.parts().0;
        if !(0.0..1.2).contains(&since) {
            return;
        }
        let (half, wide) = (self.sides.len() as f32 / 2.0, self.shape.wide() / 2.0);
        for (n, s) in self.strands.iter().enumerate() {
            let x = s.x * wide;
            let ends = [x, (x + s.lean).clamp(-wide, wide)];
            let at = |x: f32| self.sides.get((x / CW as f32 + half) as usize);
            let (Some(up), Some(down)) = (at(ends[0]), at(ends[1])) else {
                continue;
            };
            let (high, low) = (up.1 - self.band * 0.3, down.0 + self.band * 0.3);
            let span = high - low;
            let torn = (since - s.tears).max(0.0);
            // The upper end hangs, the lower one falls together.
            for (x, over, from, way, back) in [
                (ends[0], ends[1], high, -1.0, 4.6),
                (ends[1], ends[0], low, 1.0, 8.0),
            ] {
                let long = span / 2.0 * (-torn * back).exp();
                if span < 40.0 || long < self.band * 0.3 {
                    continue;
                }
                let thin = mix(1.0, 0.45, (since / 0.3).min(1.0));
                path.clear();
                for i in 0..=7 {
                    let t = i as f32 / 7.0;
                    let neck = (1.0 - t) * (1.0 - t);
                    let tip = if torn > 0.0 {
                        3.6 * bump((t - 1.0) * 5.0)
                    } else {
                        0.0
                    };
                    // Held at both ends it swings in the middle, torn at the tip.
                    let swing = wave(time * 11.0 + s.phase - t) * t * (2.0 + 7.0 * self.stir);
                    // Slack in the middle, and once it is torn it hangs straight.
                    let aside = (over - x) / 2.0 * t * (0.6 + 0.4 * t) * (-torn * 9.0).exp();
                    path.push([
                        x + aside + swing,
                        from + way * long * t,
                        self.girth * 1.6,
                        mix(2.0, s.r * thin, neck) + tip,
                    ]);
                }
                stamp.tube(path, 60 + n as u8, 1, false);
            }
        }
    }

    fn drop(&self, out: &mut Grid) {
        let (cols, rows) = (out.w, out.h);
        for d in &self.drips {
            let col = (cols as f32 / 2.0 + d.x / CW as f32) as i32;
            let Some(&(_, high)) = self.sides.get(col.max(0) as usize) else {
                continue;
            };
            let top = high - self.band / 2.0;
            let from = (d.fall - d.long).max(0.0);
            let row = |fall: f32| (rows as f32 - (top - fall) / CH as f32).max(0.0) as usize;
            let (a, b) = (row(from), row(d.fall));
            for r in a..=b.min(rows - 1) {
                if self.free(cols, col, r) && out.cells[r * cols + col as usize].ground == GROUND {
                    let c = if r == b {
                        'o'
                    } else if r == a {
                        '\''
                    } else {
                        '|'
                    };
                    let shade = if r == b { 8 } else { 5 };
                    out.put(col, r as i32, wet(c, shade, self.paper));
                }
            }
        }
    }
}

/// What drips. On a light ground it is the blood of the muscle: what is wet would not be seen.
fn wet(c: char, shade: u8, paper: bool) -> Cell {
    Cell {
        glyph: glyph(c),
        ink: FLESH + if paper { shade / 2 } else { SHADES + shade },
        ground: GROUND,
        ..Cell::default()
    }
}

/// The ground of a character of flesh that is no lighter than `most`, and its ink.
fn dimmed(flesh: Cell, most: u8) -> (u8, u8) {
    let (kind, shade) = (
        (flesh.ground - UNDER) / SHADES,
        (flesh.ground - UNDER) % SHADES,
    );
    let at = kind * SHADES + shade.min(most);
    (UNDER + at, FLESH + at)
}

/// The ink of a word that lies on flesh. On a light ground words are dark, and there they would vanish: they are
/// written in what is wet, and what is urgent in what has gone off.
fn on_meat(ink: u8, paper: bool) -> u8 {
    let wet = |kind: u8, less: u8| FLESH + kind * SHADES + SHADES - 1 - less;
    match ink {
        _ if !paper => ink,
        PALE => wet(1, 0),
        ROSE | PINK => wet(1, 1),
        URGENT => wet(2, 0),
        BLOOD | FAINT | DUSK => wet(1, 2),
        _ => ink,
    }
}

/// Cuts what the bar says into its flesh: swollen out of it, full of what runs in its veins.
fn cut(said: Cell, flesh: Cell, paper: bool) -> Cell {
    if said.glyph == 0 {
        // Around a mark it only sinks in.
        return if said.part == 0 && said.ground == GROUND {
            let (ground, tint) = dimmed(flesh, 1);
            Cell {
                ground,
                ink: tint,
                ..flesh
            }
        } else {
            flesh
        };
    }
    if said.part == 0 {
        return said;
    }
    let (ground, tint) = dimmed(flesh, 4);
    Cell {
        ground,
        ink: on_meat(said.ink, paper),
        skin: flesh.glyph + 1,
        tint,
        ..said
    }
}

fn cyst(d: &mut Dice) -> Cyst {
    Cyst {
        s: d.roll(),
        off: d.between(-0.5, 0.8),
        r: d.between(0.35, 0.85),
        age: 0.0,
        life: d.between(3.0, 11.0),
        kind: if d.roll() < 0.45 { 2 } else { 1 },
    }
}

/// As `relief`, but what is wet about it is as broad as the thing is thin: a glint smaller than a
/// character would jump from one to the next.
fn shine(x: f32, y: f32, z: f32, coarse: f32) -> f32 {
    let lit = (-0.38 * x - 0.70 * y + 0.60 * z).max(0.0);
    let wet = (-0.22 * x - 0.44 * y + 0.87 * z).max(0.0);
    let glint = mix(0.26 * wet.powi(8), 0.50 * wet.powi(30), coarse);
    mix(0.13, 0.10, coarse) + 0.62 * lit + glint
}

/// Lights one character of a gut.
fn skin(p: &Piece, s: &Spot, time: f32, dim: f32, beat: f32) -> Cell {
    let id = u32::from(p.id);
    let flow = time * (9.0 + 3.0 * (id % 4) as f32) * if id % 2 == 0 { 1.0 } else { -1.0 };
    let along = s.along - flow;
    // Every bulge is round, and a crease parts it from the next.
    // On a thin one that is less than a character shows, so there it is only hinted at.
    let coarse = smooth(6.0, 26.0, s.r);
    let bulge = part(along / (s.r * 1.5 + 10.0)) * 2.0 - 1.0;
    let lean = bulge.powi(3) * mix(0.55, 0.95, coarse);
    let flat = (1.0 - s.face.0 * s.face.0 - s.face.1 * s.face.1)
        .max(0.0)
        .sqrt();
    let (x, y) = (s.face.0 + p.way.0 * lean, s.face.1 + p.way.1 * lean);
    let size = (x * x + y * y + flat * flat).sqrt().max(0.05).recip();
    let light = shine(x * size, -y * size, flat * size, coarse) * dim + 0.05 * beat;
    let side = s.face.0 * -p.way.1 + s.face.1 * p.way.0;
    // Veins wind along it and fork, and here and there it is fat, or has gone off.
    let own = p.id as f32 * 1.7;
    let (vein, slow) = (
        0.55 * wave(along * 0.043 + own),
        wave(along * 0.019 + own * 2.3),
    );
    let near = (side - vein)
        .abs()
        .min((side - vein - 0.8 * slow.max(0.0)).abs());
    let patch = slow + (vein + 0.4) * side;
    let (kind, light) = if near < 0.16 * coarse {
        (3, light * 0.92)
    } else if patch > 1.02 {
        ([1, 0, 1, 2][p.kind as usize], light * 1.08)
    } else {
        (p.kind, light)
    };
    letter(
        kind,
        light,
        hash(
            id * 64 + (under(along / 7.0) as u32 & 63),
            (side * 3.4 + 4.0) as u32,
        ),
    )
}

/// A stretch of a tube, as it is laid.
#[derive(Clone, Copy)]
struct Piece {
    /// Its beginning, and how much deeper and thicker it is at its end.
    a: [f32; 4],
    more: (f32, f32),
    way: (f32, f32),
    len: f32,
    /// How far along its gut it begins.
    run: f32,
    id: u8,
    kind: u8,
    /// It lies over the words.
    over: bool,
}

/// What a piece shows at a character: which way it faces, how far along its gut it is.
struct Spot {
    face: (f32, f32),
    along: f32,
    r: f32,
}

/// A hair is thinner than a character: it counts where it passes at all.
const HAIR: f32 = 3.2;
/// So many characters are laid at once.
const LANES: usize = 8;

impl Piece {
    fn at(&self, x: f32, y: f32) -> Spot {
        let (x, y) = (x - self.a[0], y - self.a[1]);
        let t = (x * self.way.0 + y * self.way.1).clamp(0.0, self.len);
        let r = (self.a[3] + self.more.1 * t).max(HAIR);
        Spot {
            face: ((x - self.way.0 * t) / r, (y - self.way.1 * t) / r),
            along: self.run + t,
            r,
        }
    }
}

/// The heap as it is seen from the front: how high it is at each character, and what lies on top there.
/// The rest is only worked out for that.
#[derive(Default)]
struct Stamper {
    high: Vec<f32>,
    top: Vec<u32>,
    pieces: Vec<Piece>,
    cols: usize,
    rows: usize,
    /// From one row to the next: there is room for whole lanes.
    stride: usize,
}

impl Stamper {
    fn wipe(&mut self, cols: usize, rows: usize) {
        (self.cols, self.rows) = (cols, rows);
        self.stride = cols.next_multiple_of(LANES) + LANES;
        self.pieces.clear();
        self.high.clear();
        self.high.resize(self.stride * rows, 0.0);
        // Whatever stands here is not looked at where nothing is high.
        self.top.resize(self.stride * rows, 0);
    }

    /// How high it is there: 0 where there is nothing.
    fn height(&self, col: usize, row: usize) -> f32 {
        self.high[row * self.stride + col]
    }

    fn top(&self, col: usize, row: usize) -> &Piece {
        &self.pieces[self.top[row * self.stride + col] as usize]
    }

    /// A gut through places of the sheet, each with its height and how thick it is there.
    fn tube(&mut self, path: &[[f32; 4]], id: u8, kind: u8, over: bool) {
        // Measured from its middle, so that being drawn out moves its skin the least.
        let long = |p: &[[f32; 4]]| far(p[1][0] - p[0][0], p[1][1] - p[0][1]);
        let mut run = 600.0 - path.windows(2).map(long).sum::<f32>() / 2.0;
        for p in path.windows(2) {
            let len = long(p);
            let way = if len > 0.01 {
                ((p[1][0] - p[0][0]) / len, (p[1][1] - p[0][1]) / len)
            } else {
                (1.0, 0.0)
            };
            let grow = len.max(0.01).recip();
            self.piece(
                Piece {
                    a: p[0],
                    more: ((p[1][2] - p[0][2]) * grow, (p[1][3] - p[0][3]) * grow),
                    way,
                    len,
                    run,
                    id,
                    kind,
                    over,
                },
                p[1],
            );
            run += len;
        }
    }

    fn piece(&mut self, p: Piece, b: [f32; 4]) {
        let (cw, ch) = (CW as f32, CH as f32);
        let (half, foot, a) = (self.cols as f32 / 2.0, self.rows as f32, p.a);
        let most = a[3].max(b[3]);
        if most < 1.0 {
            // A neck that has torn.
            return;
        }
        let most = most.max(HAIR);
        // Rounded towards zero, which is where the sheet begins.
        let from = ((a[0].min(b[0]) - most) / cw + half) as usize;
        let to = (((a[0].max(b[0]) + most) / cw + half + 1.0) as usize).min(self.cols);
        let top = (foot - (a[1].max(b[1]) + most) / ch) as usize;
        let low = ((foot - (a[1].min(b[1]) - most) / ch + 1.0) as usize).min(self.rows);
        // All of it may lie beside the sheet.
        if from >= to || top >= low {
            return;
        }
        let n = self.pieces.len() as u32;
        self.pieces.push(p);
        let lanes = (to - from).next_multiple_of(LANES);
        let left = (from as f32 + 0.5 - half) * cw - a[0];
        for row in top..low {
            let y = (foot - row as f32 - 0.5) * ch - a[1];
            let at = row * self.stride + from;
            let highs = self.high[at..at + lanes].chunks_exact_mut(LANES);
            let tops = self.top[at..at + lanes].chunks_exact_mut(LANES);
            let mut x: [f32; LANES] = std::array::from_fn(|i| left + (i * CW) as f32);
            for (high, top) in highs.zip(tops) {
                // Of a known size, or it is done one by one.
                let (Some(high), Some(top)) = (high.first_chunk_mut(), top.first_chunk_mut())
                else {
                    break;
                };
                let (high, top): (&mut [f32; LANES], &mut [u32; LANES]) = (high, top);
                let t = x.map(|x| x * p.way.0 + y * p.way.1);
                let t = t.map(|t| if t > 0.0 { t } else { 0.0 });
                let t = t.map(|t| if t < p.len { t } else { p.len });
                let r = t.map(|t| a[3] + p.more.1 * t);
                let r = r.map(|r| if r > HAIR { r } else { HAIR });
                // Beside it there is no root, and nothing is higher than that.
                let z: [f32; LANES] = std::array::from_fn(|i| {
                    let (sx, sy) = (x[i] - p.way.0 * t[i], y - p.way.1 * t[i]);
                    a[2] + p.more.0 * t[i] + (r[i] * r[i] - sx * sx - sy * sy).sqrt()
                });
                let seen: [u32; LANES] =
                    std::array::from_fn(|i| u32::from(z[i] > high[i]).wrapping_neg());
                *top = std::array::from_fn(|i| top[i] & !seen[i] | n & seen[i]);
                *high = std::array::from_fn(|i| {
                    f32::from_bits(high[i].to_bits() & !seen[i] | z[i].to_bits() & seen[i])
                });
                x = x.map(|x| x + (LANES * CW) as f32);
            }
        }
    }
}

fn far(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// A sine, to a thousandth: nobody sees more of it in characters, and there are thousands to a frame.
fn wave(x: f32) -> f32 {
    let t = x * (1.0 / TAU);
    let t = t - (t + if t < 0.0 { -0.5 } else { 0.5 }) as i32 as f32;
    let y = 8.0 * t * (1.0 - 2.0 * t.abs());
    y * (0.775 + 0.225 * y.abs())
}

/// The last whole one below it. `floor` is a call where the processor may be an old one.
fn under(x: f32) -> i32 {
    let whole = x as i32;
    whole - i32::from(whole as f32 > x)
}

/// What is left of it after that.
fn part(x: f32) -> f32 {
    x - under(x) as f32
}

/// How far off a gut may be to be the same one as before.
fn same_place(a: f32, b: f32) -> f32 {
    (a.min(b) * 1.5).max(24.0)
}

/// One swelling around 0.
fn bump(x: f32) -> f32 {
    if x.abs() < 3.0 { (-x * x).exp() } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str, w: usize, h: usize) -> Grid {
        let mut g = Grid::new(w, h);
        g.wipe(Cell {
            ground: GROUND,
            ..Cell::default()
        });
        for row in 0..(h as i32 / 2).max(1) {
            g.text(2, row * 2, text, PINK, GROUND);
        }
        g
    }

    /// How many of the characters of `words` can be read on the sheet.
    fn read(body: &Body, out: &Grid, words: &Grid) -> (usize, usize) {
        let (x0, y0) = body.words(out.w, out.h);
        let letters = words.cells.iter().enumerate().filter(|c| c.1.glyph != 0);
        letters.fold((0, 0), |(seen, all), (i, c)| {
            let at = (y0 + i / words.w) * out.w + x0 + i % words.w;
            let at = out.cells.get(at).copied().unwrap_or_default();
            // In the bar they have the ink of the flesh.
            let ink = body.bar() || at.ink == c.ink;
            let same = ink && (at.glyph, at.part) == (c.glyph, c.part);
            (seen + usize::from(same), all + 1)
        })
    }

    /// What crawls off the sheet, on any side, is just not there.
    #[test]
    fn off_the_sheet() {
        for (x, y) in [
            (-900.0, 20.0),
            (900.0, 20.0),
            (0.0, -300.0),
            (0.0, 900.0),
            (118.0, 0.0),
        ] {
            let mut stamp = Stamper::default();
            stamp.wipe(40, 11);
            stamp.tube(
                &[[x, y, 9.0, 12.0], [x + 30.0, y + 9.0, 9.0, 8.0]],
                1,
                0,
                false,
            );
            let seen = (0..40 * 11).any(|i| stamp.height(i % 40, i / 40) > 0.0);
            assert_eq!(x == 118.0, seen);
        }
    }

    /// However long the guts have crawled, there is flesh all along the outline.
    #[test]
    fn covered() {
        let words = said("exec()", 90, 24);
        for seed in 1..13 {
            let mut body = Body::new(80, seed);
            body.open(90, 24, Manner::Unfold, Some(said("0x43", 80, 4)));
            let mut time = 5.0;
            for minute in 0..40 {
                for _ in 0..if minute == 0 { 150 } else { 3 } {
                    time += 0.016;
                    body.step(0.016, time);
                }
                for g in &mut body.guts {
                    g.s = (g.s + g.crawl * 60.0).rem_euclid(1.0);
                }
                let (w, h) = body.room();
                let mut out = Grid::new(w, h);
                body.draw(&mut out, &words, time);
                let bare = |p: &[f32; 5]| {
                    let col = (p[0] / CW as f32 + w as f32 / 2.0) as usize;
                    let row = h - 1 - ((p[1] / CH as f32).max(0.0) as usize).min(h - 1);
                    let rows = row.max(1) - 1..=(row + 1).min(h - 1);
                    !rows.into_iter().any(|r| {
                        (col.max(1) - 1..=(col + 1).min(w - 1))
                            .any(|c| body.heap.height(c, r) > 0.0)
                    })
                };
                let bare = body.ring.iter().filter(|p| bare(p)).count();
                assert!(bare < 3, "seed {seed}, minute {minute}: {bare} of {RING}");
            }
        }
    }

    /// Whatever comes out of it or goes into it, it holds together, stays on its sheet, even called
    /// up from under the edge for it, and lies still afterwards.
    #[test]
    fn throes() {
        let words = said("0x43 12% 0x52 15%", 80, 4);
        for seed in 1..4 {
            for (opens, hid) in [(true, false), (false, false), (true, true), (false, true)] {
                let mut body = Body::new(80, seed);
                let mut time = 5.0;
                if hid {
                    body.hide(true);
                    body.swarm.settle();
                    body.hide(false);
                }
                body.labour(Labour {
                    opens,
                    long: if opens { 1.25 } else { 1.3 },
                    much: 1.0,
                    side: seed as f32 - 2.0,
                    ..Labour::default()
                });
                let (mut out, mut most) = (Grid::new(0, 0), 0.0f32);
                for frame in 0..300 {
                    time += 0.016;
                    body.step(0.016, time);
                    let (w, h) = body.room();
                    out = Grid::new(w, h);
                    body.draw(&mut out, &words, time);
                    let high = body.ring.iter().map(|p| p[1]).fold(0.0, f32::max);
                    most = most.max(high);
                    assert!(
                        body.ring.iter().flatten().all(|v| v.is_finite()) && high < (h * CH) as f32,
                        "seed {seed}, opens {opens}, hid {hid}, frame {frame}: {high} of {}",
                        h * CH
                    );
                }
                assert!(
                    most > body.shape.high() + 8.0,
                    "seed {seed}: it did not feel it"
                );
                assert!(!body.moving() && body.throes.is_empty() && body.flecks.is_empty());
                let (seen, all) = read(&body, &out, &words);
                assert_eq!(seen, all);
            }
        }
    }

    /// It carries what is still to come, on its sheet, and is either delivered of it or gives up: and
    /// then it lies as still as before. A machine at its limit does not tear it either.
    #[test]
    fn carries() {
        let words = said("0x43 99% 0x52 97%", 80, 4);
        for (seed, born) in [(1, Some(40)), (2, None), (3, Some(200))] {
            let mut body = Body::new(80, seed);
            body.senses(1.0, 1.0);
            let (mut time, mut out) = (5.0, Grid::new(0, 0));
            let mut high = [0.0f32; 2];
            for frame in 0..900 {
                time += 0.016;
                if frame == 60 {
                    body.expect();
                }
                if Some(frame) == born.map(|b| b + 60) {
                    assert!(body.unborn.is_some());
                    body.labour(Labour {
                        opens: true,
                        long: 1.25,
                        much: 0.3,
                        side: 0.4,
                        ..Labour::default()
                    });
                    assert!(body.unborn.is_none());
                }
                body.step(0.016, time);
                let (w, h) = body.room();
                out = Grid::new(w, h);
                body.draw(&mut out, &words, time);
                let top = body.ring.iter().map(|p| p[1]).fold(0.0, f32::max);
                assert!(
                    body.ring.iter().flatten().all(|v| v.is_finite()) && top < (h * CH) as f32,
                    "seed {seed}, frame {frame}: {top} of {}",
                    h * CH
                );
                let n = usize::from(frame >= 60);
                high[n] = high[n].max(top);
            }
            assert!(high[1] > high[0] + 6.0, "seed {seed}: {high:?}");
            assert!(!body.moving() && body.unborn.is_none());
            let (seen, all) = read(&body, &out, &words);
            assert_eq!(seen, all);
        }
    }

    /// At rest every word is read, whatever crawls underneath. In between there is no bar.
    #[test]
    fn words() {
        let (bar, panel) = (said("0x43 12% 0x52 15%", 80, 4), said("exec()", 60, 12));
        let mut body = Body::new(80, 5);
        let mut time = 5.0;
        let mut run = |body: &mut Body, words: &Grid, long: f32| {
            let mut out = Grid::new(0, 0);
            for _ in 0..(long * 100.0) as usize {
                time += 0.01;
                body.step(0.01, time);
                let (w, h) = body.room();
                out = Grid::new(w, h);
                body.draw(&mut out, words, time);
            }
            read(body, &out, words)
        };
        let whole = |(seen, all): (usize, usize)| assert_eq!(seen, all);
        whole(run(&mut body, &bar, 0.5));
        for manner in [Manner::Unfold, Manner::Climb, Manner::Boil, Manner::Clench] {
            let copy = |g: &Grid| Grid {
                w: g.w,
                h: g.h,
                cells: g.cells.clone(),
            };
            body.open(60, 12, manner, Some(copy(&bar)));
            assert_eq!(run(&mut body, &panel, 0.12).0, 0, "{manner:?}");
            whole(run(&mut body, &panel, 0.9));
            body.close(80, Some(copy(&panel)));
            assert_eq!(run(&mut body, &bar, 0.12).0, 0);
            whole(run(&mut body, &bar, 0.9));
            assert!(!body.moving());
        }
        // It hides whole, and comes back whole, also when a panel calls it.
        body.hide(true);
        assert_eq!(run(&mut body, &bar, 0.4).0, 0);
        run(&mut body, &bar, 1.2);
        assert!(body.gone() && !body.moving() && body.room().1 == 1);
        body.hide(false);
        whole(run(&mut body, &bar, 1.8));
        body.hide(true);
        run(&mut body, &bar, 1.6);
        body.hide(false);
        body.open(60, 12, Manner::Unfold, Some(Grid::new(0, 0)));
        whole(run(&mut body, &panel, 1.2));
    }

    fn bar() -> Grid {
        said("[-1286 1303]  0x43  1%  01:04:30", 104, 4)
    }

    fn stems(all: &[(f32, f32)]) -> Vec<Stem> {
        let stem = |(n, &(x, r)): (usize, &(f32, f32))| Stem {
            x,
            r,
            from: 0.02 * n as f32,
            to: 0.75 - 0.03 * n as f32,
            bites: vec![0.3, 0.55],
        };
        all.iter().enumerate().map(stem).collect()
    }

    /// Whatever hangs on it: it is drawn up there, all of it is on the sheet, the words can be read, and
    /// afterwards it is as it was and costs nothing.
    #[test]
    fn hangs() {
        let line = bar();
        let five = [
            (-190.0, 40.0),
            (-90.0, 46.0),
            (10.0, 42.0),
            (100.0, 38.0),
            (195.0, 34.0),
        ];
        let most: Vec<_> = (0..12).map(|n| (n as f32 * 9.0 - 50.0, 80.0)).collect();
        for case in 0..5 {
            for opens in [true, false] {
                for seed in 1..3 {
                    let mut body = Body::new(line.w, seed);
                    let rest = body.room();
                    let long = 1.3;
                    body.labour(Labour {
                        id: Some(4),
                        opens,
                        long,
                        much: 1.0,
                        beat: Some(0.2),
                        cord: match case {
                            0 => Cord::Roots(stems(&five[..3])),
                            1 => Cord::Roots(stems(&five)),
                            2 => Cord::Roots(stems(&most)),
                            3 => Cord::Roots(vec![]),
                            _ => Cord::Caul(300.0, 0.0),
                        },
                        ..Labour::default()
                    });
                    let mut highest = 0.0f32;
                    for n in 0..360 {
                        let time = 3.0 + n as f32 / 60.0;
                        body.step(1.0 / 60.0, time);
                        let (w, h) = body.room();
                        let mut grid = Grid::new(w, h);
                        body.draw(&mut grid, &line, time);
                        assert!(body.ring.iter().flatten().all(|v| v.is_finite()));
                        let up = body.sides.iter().fold(0.0f32, |a, s| a.max(s.1));
                        highest = highest.max(up);
                        assert!(up < (h * CH) as f32, "{case} {opens} {n}: {up}");
                        // Its flesh has an end above, and is not cut off there. (At rest a feeler may be.)
                        assert!(
                            !body.bound() || (0..w).all(|x| body.heap.height(x, 0) == 0.0),
                            "{case} {opens} {n}"
                        );
                        let (seen, all) = read(&body, &grid, &line);
                        assert_eq!(seen, all, "{case} {opens} {n}");
                    }
                    assert!(case == 3 || highest > 60.0, "{case} {opens}: {highest}");
                    assert!(!body.moving() && !body.bound() && body.gulps.is_empty());
                    assert_eq!(body.room(), rest);
                }
            }
        }
    }

    /// Two at once are both lived through, and one that is said again goes on from where it is.
    #[test]
    fn twice() {
        let labour = |id, x| Labour {
            id: Some(id),
            opens: true,
            long: 1.25,
            cord: Cord::Roots(stems(&[(x, 30.0)])),
            ..Labour::default()
        };
        let mut body = Body::new(bar().w, 5);
        let run = |body: &mut Body, frames: usize| {
            (0..frames).for_each(|n| body.step(1.0 / 60.0, 3.0 + n as f32 / 60.0));
        };
        body.labour(labour(1, -120.0));
        run(&mut body, 30);
        body.labour(labour(2, 120.0));
        assert_eq!((body.throes.len(), body.roots.len()), (2, 2));
        let (age, up) = (body.throes[0].age, body.roots[0].up);
        body.labour(labour(1, -110.0));
        assert_eq!((body.throes.len(), body.roots.len()), (2, 2));
        let same = body.roots.iter().find(|r| r.id == Some(1)).unwrap();
        assert_eq!((same.age, same.up, same.x), (age, up, -110.0));
        // What has passed already does not pass again.
        assert_eq!(same.bites.len(), 1);
        run(&mut body, 30);
        assert_eq!(body.throes.len(), 2);
        run(&mut body, 240);
        assert!(!body.moving() && body.roots.is_empty());
    }

    /// Its heart falls in with that of the guts, and never jumps.
    #[test]
    fn one_heart() {
        let mut body = Body::new(bar().w, 5);
        body.labour(Labour {
            long: 3.0,
            beat: Some(0.3),
            ..Labour::default()
        });
        let mut was = body.heart;
        for n in 1..=400 {
            body.step(1.0 / 60.0, 3.0 + n as f32 / 60.0);
            let went = part(body.heart - was);
            assert!(went < 0.13, "{n}: {went}");
            was = body.heart;
            if (90..175).contains(&n) {
                let theirs = part((0.3 + n as f32 / 60.0) * PULSE + BEATS);
                let off = part(body.heart - theirs + 0.5) - 0.5;
                assert!(off.abs() < 0.06, "{n}: {off}");
            }
        }
        assert!(body.haste.abs() < 0.2, "{}", body.haste);
    }

    /// A hidden one has flesh under every gut before that can be seen, and the rest takes its time.
    #[test]
    fn wells_up_there() {
        let line = bar();
        let mut body = Body::new(line.w, 9);
        body.hide(true);
        for n in 0..200 {
            body.step(1.0 / 60.0, n as f32 / 60.0);
        }
        body.hide(false);
        let at = [-150.0, 130.0];
        body.labour(Labour {
            opens: true,
            long: 1.25,
            cord: Cord::Roots(stems(&at.map(|x| (x, 26.0)))),
            ..Labour::default()
        });
        for n in 1..=14 {
            let time = 4.0 + n as f32 / 60.0;
            body.step(1.0 / 60.0, time);
            let (w, h) = body.room();
            body.draw(&mut Grid::new(w, h), &line, time);
        }
        for x in at {
            assert!(body.top(x) > 30.0, "{x}: {}", body.top(x));
        }
        assert!(body.swarm.gone > 0.3);
    }

    /// About what the compositor has behind the bar at that part of a transition: only for a look at the seam.
    fn grown(
        (u, opens, roots, base): (f32, bool, &[Stem], f32),
        w: usize,
        h: usize,
        time: f32,
    ) -> Grid {
        let (mut out, mut heap, mut path) = (Grid::new(w, h), Stamper::default(), vec![]);
        heap.wipe(w, h);
        for (n, &Stem { x, r, from, to, .. }) in roots.iter().enumerate() {
            let up = smooth(from, from + 0.19, u) * smooth(to, to - 0.16, u);
            let long = (300.0 + 40.0 * wave(n as f32 * 2.0)) * up;
            if long < r {
                continue;
            }
            path.clear();
            for i in 0..=20 {
                let y = i as f32 / 20.0 * (long + r * 1.2);
                let flare = 1.0 + 0.8 * (-y / (r * 2.6)).exp();
                let bend = 0.10 * y * wave(y / 210.0 + n as f32 * 1.7 + time);
                path.push([x + bend, y - r * 1.2, 20.0 + n as f32 * 9.0, r * flare]);
            }
            heap.tube(&path, n as u8, (n % 2) as u8, false);
        }
        for (i, cell) in out.cells.iter_mut().enumerate() {
            let (col, row) = (i % w, i / w);
            let x = (col as f32 + 0.5 - w as f32 / 2.0) * CW as f32;
            let y = ((h - row) as f32 - 0.5) * CH as f32;
            if heap.height(col, row) > 0.0 {
                let p = heap.top(col, row);
                *cell = skin(p, &p.at(x, y), time, 1.0, 0.0);
            } else if base > 0.0 {
                let up = if opens {
                    smooth(0.10, 0.5, u) * smooth(0.9, 0.62, u)
                } else {
                    smooth(0.0, 0.3, u) * smooth(0.85, 0.45, u)
                };
                let wide = base * (1.0 - 0.22 * smooth(0.0, 300.0, y));
                if x.abs() < wide && y < 330.0 * up * (1.0 - (x / wide).powi(4) * 0.5) {
                    let a = wave(x * 0.07 + 1.4 * wave(y * 0.02 + time));
                    let light = 0.30 + 0.22 * a + 0.25 * (x / wide).abs().powi(3);
                    *cell = letter(
                        if a > 0.93 { 3 } else { 0 },
                        light,
                        hash(under(x * 0.1) as u32, under(y * 0.12) as u32),
                    );
                }
            }
        }
        out
    }

    /// `FILM=OUT.rgb SCRIPT="0.3 96x10 clench;1.6 close;3 hide" cargo test film`: how it moves, as raw frames
    /// of 1200 by 600 at 60 a second, and what a frame costs. `FILM=none` only looks at that.
    #[test]
    fn film() {
        use std::io::Write;
        let Ok(path) = std::env::var("FILM") else {
            return;
        };
        let script = std::env::var("SCRIPT").unwrap_or_default();
        let mut steps: Vec<(f32, String)> = script
            .split(';')
            .filter_map(|s| s.trim().split_once(' '))
            .map(|(t, w)| (t.parse().unwrap(), w.into()))
            .collect();
        let long: f32 = std::env::var("LONG").map_or(2.8, |l| l.parse().unwrap());
        let inks = crate::theme::palette(
            &serde_json::json!({"appearance": {"theme": std::env::var("THEME").unwrap_or("rofacale".into())}}),
        );
        let parts = [
            ("[-1286 1303]", PINK),
            ("0x43  1% 0x52 15%", PINK),
            (":", DUSK),
            ("<<", PINK),
            ("01:04:30", ROSE),
        ];
        let width = parts.iter().map(|p| 2 * p.0.len() + 4).sum::<usize>();
        let (mut line, mut x) = (Grid::new(width, 4), 2);
        for (text, ink) in parts {
            line.text(x, 1, text, ink, GROUND);
            x += 2 * text.len() as i32 + 4;
        }
        let to = if path == "none" { "/dev/null" } else { &path };
        let mut file = std::io::BufWriter::new(std::fs::File::create(to).unwrap());
        // What stands behind it: BACK=e8e8e8.
        let back =
            std::env::var("BACK").map_or(0x10_1014, |b| u32::from_str_radix(&b, 16).unwrap());
        let wide = std::env::var("WIDE").map_or(1200usize, |l| l.parse().unwrap());
        let high = 600usize;
        let (mut body, mut words): (Body, Option<Grid>) = (Body::new(width, 77), None);
        body.paper = crate::theme::bright(&inks);
        let (mut spent, mut worst, mut frames) = ([0.0; 2], 0.0f32, [0; 2]);
        // What the compositor draws behind it: guts as thick as these, or a skin.
        let mut behind: Option<(f32, bool, f32, Vec<Stem>, f32)> = None;
        for n in 0..(long * 60.0) as usize {
            let time = 5.0 + n as f32 / 60.0;
            while steps.first().is_some_and(|s| s.0 <= time - 5.0) {
                let (_, what) = steps.remove(0);
                let copy = |g: &Grid| Grid {
                    w: g.w,
                    h: g.h,
                    cells: g.cells.clone(),
                };
                let said = copy(words.as_ref().unwrap_or(&line));
                // "opens 1.25 roots -90,30,0.02,0.8 60,34,0,0.7", "closes 1.3 caul 330", "opens 1.25"
                if let Some(how) = what.strip_prefix("opens").or(what.strip_prefix("closes")) {
                    let opens = what.starts_with("opens");
                    let how: Vec<&str> = how.split_whitespace().collect();
                    let long: f32 = how[0].parse().unwrap();
                    let (mut roots, mut base) = (vec![], 0.0);
                    match how.get(1) {
                        Some(&"roots") => {
                            for r in &how[2..] {
                                let v: Vec<f32> =
                                    r.split(',').map(|v| v.parse().unwrap()).collect();
                                roots.push(Stem {
                                    x: v[0],
                                    r: v[1],
                                    from: v[2],
                                    to: v[3],
                                    bites: v[4..].to_vec(),
                                });
                            }
                        }
                        Some(_) => base = how[2].parse().unwrap(),
                        None => {}
                    }
                    let cord = match how.get(1) {
                        Some(&"roots") => Cord::Roots(roots.clone()),
                        Some(_) => Cord::Caul(base, 0.0),
                        None => Cord::Unknown,
                    };
                    body.labour(Labour {
                        id: Some(1),
                        opens,
                        long,
                        much: 0.4,
                        side: 0.1,
                        beat: how.get(1).map(|_| 0.1),
                        cord,
                    });
                    behind = Some((time, opens, long, roots, base));
                    continue;
                }
                if what == "hide" || what == "show" {
                    body.hide(what == "hide");
                    continue;
                }
                if what == "close" {
                    words = None;
                    body.close(width, Some(said));
                    continue;
                }
                let (size, manner) = what.split_once(' ').unwrap();
                let (w, h) = size.split_once('x').unwrap();
                let (w, h): (usize, usize) = (w.parse().unwrap(), h.parse().unwrap());
                let mut new = Grid::new(w, h);
                new.wipe(Cell {
                    ground: GROUND,
                    ..Cell::default()
                });
                for i in 0..(h as i32 - 2) / 2 {
                    new.text(
                        3,
                        1 + i * 2,
                        &format!("> entry({i}) /* what it says */"),
                        if i == 1 { PALE } else { PINK },
                        GROUND,
                    );
                }
                words = Some(new);
                let manner = match manner {
                    "climb" => Manner::Climb,
                    "boil" => Manner::Boil,
                    "clench" => Manner::Clench,
                    _ => Manner::Unfold,
                };
                body.open(w, h, manner, Some(said));
            }
            let start = std::time::Instant::now();
            body.step(1.0 / 60.0, time);
            let (w, h) = body.room();
            let mut grid = Grid::new(w, h);
            body.draw(&mut grid, words.as_ref().unwrap_or(&line), time);
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            let k = usize::from(body.moving() || !body.bar());
            (spent[k], worst, frames[k]) = (spent[k] + ms, worst.max(ms), frames[k] + 1);
            if path == "none" {
                continue;
            }
            let mut picture = vec![back; wide * high];
            if let Some((since, opens, long, roots, base)) = &behind {
                let sheet = grown(
                    ((time - since) / long, *opens, roots, *base),
                    wide / CW,
                    high / CH,
                    time,
                );
                let at = (wide - sheet.w * CW) / 2;
                let mut pixels = vec![0u32; sheet.w * CW * sheet.h * CH];
                for (i, cell) in sheet.cells.iter().enumerate() {
                    let place = (i % sheet.w, i / sheet.w);
                    paint(
                        &mut pixels,
                        sheet.w * CW,
                        place,
                        *cell,
                        &inks,
                        &Picture::default(),
                    );
                }
                for (i, p) in pixels.iter().enumerate().filter(|p| *p.1 != 0) {
                    let (x, y) = (i % (sheet.w * CW), i / (sheet.w * CW));
                    picture[(high - sheet.h * CH + y) * wide + at + x] = *p;
                }
            }
            let (gw, gh) = (grid.w * CW, grid.h * CH);
            let mut pixels = vec![0u32; gw * gh];
            for (i, cell) in grid.cells.iter().enumerate() {
                paint(
                    &mut pixels,
                    gw,
                    (i % grid.w, i / grid.w),
                    *cell,
                    &inks,
                    &Picture::default(),
                );
            }
            for y in 0..gh.min(high) {
                for x in 0..gw.min(wide) {
                    let p = pixels[(gh - 1 - y) * gw + x + (gw - gw.min(wide)) / 2];
                    if p != 0 {
                        picture[(high - 1 - y) * wide + (wide - gw.min(wide)) / 2 + x] = p;
                    }
                }
            }
            let bytes: Vec<u8> = picture
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                .collect();
            file.write_all(&bytes).unwrap();
        }
        println!(
            "bar {:.3} ms a frame, open or moving {:.2}, {worst:.2} at most",
            spent[0] / frames[0].max(1) as f32,
            spent[1] / frames[1].max(1) as f32
        );
    }
}
