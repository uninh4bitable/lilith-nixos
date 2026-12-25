//! The life of a hole: the pupil of the eye is one too, and tears in two; the smaller one swings out, works, falls
//! back, circles the pupil and becomes one with it (`pair`).
//!
//! Its way is no recording but goes on from wherever it is, so it can be called back, or out again, at any moment. To
//! choose from what is stored the eye does not let it go: then the pupil is the hole (`own`). Pixels of the output, y
//! down, seconds.

use std::f64::consts::TAU;

use crate::cards::{Cards, EYE};
use crate::geodesic::{CAUGHT, WIDEST};
use crate::kerr;
use crate::pair::{self, Path, Waves};
use crate::tide::{self, Fall, MOMENTS, Well};

/// Seconds that the pupil shakes before it tears, and that it rings after the two have become one.
const BEAR: f64 = 0.30;
const GULP: f64 = 0.46;
/// Seconds that it takes the pupil to become the hole for the cards.
const WAKE: f64 = 0.16;
/// How it comes to rest in its place: the share of the way that is left in a second, and how late it brakes. As a weight on
/// a spring: a little too far, and back. And how late it is when it brakes, as a share of how late it is when it starts.
const ARRIVE: (f64, f64) = (7.4, 0.066);
const BRAKE: f64 = 0.7;
/// How it lets go: the push away from the eye, in radians a second, and the seconds until it falls freely.
const LEAVE: (f64, f64) = (0.45, 0.15);
/// The spring that opens and closes the pupil, or the hole where there is no eye: how fast, and how much of the
/// overshoot is swallowed; and its fall back: the pull, and how much more of that nearer.
const OPEN: (f64, f64) = (5.6, 0.80);
const BACK: (f64, f64) = (6.0, 20.0);
/// The shadow of the pupil as a hole and that of the other one beside it, as shares of the pupil and of that at work.
const GREAT: f64 = 0.98;
const LESS: f64 = 0.84;
/// What the shadow gains by the one that it swallows, and the share of the pupil in which it ends.
const GAIN: f64 = 0.85;
const END: f64 = 0.56;
/// A window feels the hole when that is this near to its place; what comes out is thrown from there on too.
const GRASP: f64 = 0.15;
/// Both go around the middle of their masses: how far the pupil swings for that, as a share of the distance, which is
/// less than is due, as it cannot leave the iris. And the kick that the one gets which is left, in radii of the iris that
/// the gaze is thrown aside: the waves go out more strongly on one side, and carry momentum.
const SWING: f64 = 0.15;
const KICK: f64 = 0.60;
/// Whatever the hole pulls pulls the hole: how far it gives way, in radii of its shadow, and the spring that it hangs on, as
/// `OPEN`. What it throws pushes it back, by this share.
const YIELD: f64 = 0.85;
const HANG: (f64, f64) = (11.0, 0.34);
const RECOIL: f64 = 0.8;
/// How far it floats before the desk, in radii r_s.
const HOVER: f64 = 12.0;
/// From how far away it is seen, in widths of the output. The cards have their own.
const SIGHT: f64 = 0.60;
/// Seconds for a window to go in, to come out, and to come from the circle of cards.
const IN: f64 = 1.42;
const OUT: f64 = 1.15;
const LIFT: f64 = 0.55;
/// The last part of the way in, which is the first one out, is the fastest by far. From this share of the way on one sees it
/// slower, by up to this much: a clock near a hole goes slower for whoever looks from afar.
const LATE: (f64, f64) = (0.70, 0.52);
/// Moments of the falls that are computed in a second: while the hole is on its way, and once they are waited for.
const AHEAD: (f64, f64) = (500.0, 3000.0);
/// The sinew between the pupil and what tears out of it: the share of the way at which it snaps, and that at which it is whole again
/// on the way home; seconds until its ends are back; and the spring that its middle hangs on.
const CORD: (f64, f64) = (0.90, 0.36);
const SNAP: f64 = 0.36;
/// How hard it holds the hole back when it is drawn out most, as `YIELD` has it.
const TAUT: f64 = 0.9;
const WHIP: (f64, f64) = (15.0, 0.30);
/// The radius of its shadow, as a share of the output's short side; and as the pupil, for the cards.
const SHADOW: f64 = 0.080;
const OWN: f64 = 0.112;
/// The radius of the pupil as a share of that of the iris, and how much of it the hole in it takes.
const PUPIL: f64 = 0.356;
const INSIDE: f64 = 0.86;
/// How far a wave moves what it goes through, in radii of the iris.
const SWELL: f64 = 0.045;
/// How many shadows it keeps away from the pointer.
const APART: f64 = 6.0;
/// How far out the disc reaches, in radii r_s: in the pupil, at work, and as the pupil.
const DISC: (f64, f64, f64) = (3.6, 8.0, 7.6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum State {
    Unknown = 0,
    /// On its way.
    Falling = 1,
    /// Whole, and in its place: the window itself can take over.
    Landed = 2,
    /// Gone into the hole.
    Eaten = 3,
}

pub struct Sheet {
    pub key: u64,
    /// Where the window was when its way was computed, and where it is now.
    pub from: [f64; 4],
    pub now: [f64; 4],
    pub fall: Fall,
    /// Which way that is, of all that there have been.
    pub way: u32,
    /// 0 is the whole window, 1 is nothing.
    pub time: f64,
    /// It was a card: from there it goes straight to its place.
    pub card: Option<[f64; 4]>,
    out: bool,
    wait: f64,
}

/// What a list says between two of its moments.
fn between<const N: usize>(time: f64, of: impl Fn(usize) -> [f32; N]) -> [f64; N] {
    let t = time.clamp(0.0, 1.0) * (MOMENTS - 1) as f64;
    let (i, part) = (t as usize, t.fract());
    let (a, b) = (of(i), of((i + 1).min(MOMENTS - 1)));
    std::array::from_fn(|k| f64::from(a[k]) * (1.0 - part) + f64::from(b[k]) * part)
}

impl Sheet {
    /// The share of it that is in the hole.
    fn eaten(&self) -> f64 {
        between(self.time, |i| [self.fall.eaten[i]])[0]
    }

    /// How it pulls at the hole.
    fn tug(&self) -> [f64; 3] {
        between(self.time, |i| self.fall.tug[i])
    }

    pub fn state(&self) -> State {
        match (self.out, self.time) {
            (true, t) if t <= 0.0 => State::Landed,
            (false, t) if t >= self.fall.over => State::Eaten,
            _ => State::Falling,
        }
    }

    /// How fast its clock goes.
    fn haste(&self) -> f64 {
        let part = self.time / self.fall.over;
        1.12 - LATE.1 * smooth(LATE.0, 1.0, part)
    }

    /// Whether the hole has to stay for it.
    fn holds(&self) -> bool {
        match (self.out, self.card) {
            // It does not come out of the hole, which should be small by the time that it stands beside it.
            (true, Some(_)) => false,
            // All of it is out, and the most of it lies there.
            (true, None) => {
                self.eaten() > 0.0 || self.tug().iter().map(|v| v * v).sum::<f64>() > 0.2
            }
            (false, _) => !self.fall.known() || self.time < self.fall.has,
        }
    }

    /// Whether it lies on the desk, below the hole, as good as still: then it is one of those that stand there, and its light is
    /// bent like theirs, so there is nothing to see when the one takes over from the other.
    pub fn flat(&self) -> bool {
        self.card.is_none() && self.time <= self.fall.still
    }

    /// Whether some of it is off the desk and can be seen.
    pub fn lifted(&self) -> bool {
        self.card.is_none() && !self.flat() && self.time < self.fall.over
    }

    /// How much of it still stands where the window is, and moves with it.
    pub fn stands(&self) -> f64 {
        let t = (self.time / (0.7 * self.fall.over)).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }

    /// Its corner and size as they are drawn.
    pub fn place(&self) -> [f64; 4] {
        if let Some(card) = self.card {
            let part = smooth(0.0, 1.0, self.time);
            return [0, 1, 2, 3].map(|k| self.now[k] + (card[k] - self.now[k]) * part);
        }
        let stands = self.stands();
        [0, 1, 2, 3].map(|k| self.from[k] + (self.now[k] - self.from[k]) * stands)
    }

    /// The box of what is drawn of it.
    fn reach(&self, hole: [f64; 2], slip: [f64; 2]) -> [f64; 4] {
        if self.card.is_some() {
            // It rises towards us on its way.
            let [x, y, w, h] = self.place();
            let more = 0.22 * w.max(h);
            return [x - more, y - more, x + w + more, y + h + more];
        }
        let t = self.time.clamp(0.0, 1.0) * (MOMENTS - 1) as f64;
        let (a, b) = (
            &self.fall.reach[t.floor() as usize],
            &self.fall.reach[t.ceil() as usize],
        );
        let place = self.place();
        let moved = [place[0] - self.from[0], place[1] - self.from[1]];
        let grown = [
            (place[2] - self.from[2]).max(0.0),
            (place[3] - self.from[3]).max(0.0),
        ];
        [
            hole[0] + f64::from(a[0].min(b[0])) + moved[0].min(0.0) + slip[0].min(0.0),
            hole[1] + f64::from(a[1].min(b[1])) + moved[1].min(0.0) + slip[1].min(0.0),
            hole[0] + f64::from(a[2].max(b[2])) + moved[0].max(0.0) + grown[0] + slip[0].max(0.0),
            hole[1] + f64::from(a[3].max(b[3])) + moved[1].max(0.0) + grown[1] + slip[1].max(0.0),
        ]
    }
}

/// How the hole looks at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub at: [f64; 2],
    /// Pixels of its radius r_s. The shadow is 2.6 times as large.
    pub size: f64,
    /// 0 to 1: how far it bends light.
    pub depth: f64,
    /// Radii that its disc reaches out, and 0 to 1: how far that is warped.
    pub disc: f64,
    pub torn: f64,
    /// How much falls into the disc and makes it shine; 1 is a quiet one.
    pub glow: f64,
    /// Radii by which the outer parts of the disc stay behind as it moves, right and up.
    pub tow: [f64; 2],
    /// 0 to 1: the jets along its axis, while it gives something back.
    pub jet: f64,
    /// Where the wave of a heartbeat is on its way in, 0 to 1.
    pub beat: f64,
    /// Radii that are drawn around it.
    pub wide: f64,
}

/// One of the holes that bend light, for the painter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub look: Look,
    /// How far it is towards us, in pixels.
    pub deep: f64,
    /// Out of round: the stretch of its shadow along the axes, and along the diagonals. Up is up.
    pub quake: [f64; 2],
    /// The axis of its spin and a direction across it, and the axes of its disc.
    pub axis: [[f64; 3]; 2],
    pub warp: [[f64; 3]; kerr::WARP.2],
    /// Where the other one is, in its radii, and the shadow of that; and how much of it streams over.
    pub mate: [f64; 4],
    pub stream: f64,
}

/// What the eye gets to know.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Felt {
    /// Where the eye points: there first, and the hole follows.
    pub x: f64,
    pub y: f64,
    /// 0 to 1: how far it is born and thrown.
    pub away: f64,
    /// How hard it works: above 0 it swallows, below it gives back.
    pub pull: f64,
    /// 0 to 1: how far it is on its way back into the eye, and how far it is the pupil itself.
    pub back: f64,
    pub own: f64,
}

/// The share of `away` for which it is still in the pupil; as LABOUR of native/real-wall.
pub const LABOUR: f64 = 0.30;

pub struct Hole {
    pub size: [f64; 2],
    pub place: [f64; 2],
    /// The middle and the radius of the iris that brings it forth.
    pub home: Option<[f64; 3]>,
    pub sheets: Vec<Sheet>,
    pub cards: Cards,
    /// Windows that stand on the output, for their light to be bent as they are.
    pub standing: Vec<[f64; 4]>,
    pub clock: f64,
    /// The pupil is the hole, and stays where it is.
    own: bool,
    /// 0 to 1: how far it has welled up in the pupil. Then its way from there to its place, and its speed on that.
    born: f64,
    way: f64,
    rush: f64,
    /// With an eye: the angle that it is away from its place (`pair`; then `rush` is the speed of that), and how often
    /// it goes round.
    left: f64,
    turns: f64,
    /// Which way it goes round, -1 to 1, and which it is to go: out by one side, home by the other.
    bow: [f64; 2],
    pub waves: Waves,
    closing: bool,
    back: f64,
    tow: [f64; 2],
    /// How far it is off its way, in pixels right, down and towards us, and its speed there.
    lean: [f64; 3],
    sway: [f64; 3],
    /// The middle of the sinew that ties it to the pupil, its speed, and 0 to 1: how far that has snapped back.
    knot: Option<[[f64; 2]; 2]>,
    snap: f64,
    beat: f64,
    mass: f64,
    flare: f64,
    pull: f64,
    ways: u32,
}

/// The sinew between two holes: its ends and the point that it bends to, half of its width in the middle, how far it has snapped back, and
/// the radii of the shadows that it comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cord {
    pub from: [f64; 2],
    pub knot: [f64; 2],
    pub to: [f64; 2],
    pub thick: f64,
    pub snap: f64,
    pub ends: [f64; 2],
}

fn smooth(from: f64, to: f64, x: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Hole {
    /// `own`: it stays the pupil of the eye that has it.
    pub fn new(size: [f64; 2], place: [f64; 2], home: Option<[f64; 3]>, own: bool) -> Hole {
        Hole {
            size,
            place,
            home,
            sheets: Vec::new(),
            cards: Cards::default(),
            standing: Vec::new(),
            clock: 0.0,
            own,
            born: 0.0,
            way: 0.0,
            rush: 0.0,
            left: f64::MAX,
            turns: pair::TURNS.0,
            bow: [1.0; 2],
            waves: Waves::default(),
            closing: false,
            back: 0.0,
            tow: [0.0; 2],
            lean: [0.0; 3],
            sway: [0.0; 3],
            knot: None,
            snap: 0.0,
            beat: 0.0,
            mass: 1.0,
            flare: 0.0,
            pull: 0.0,
            ways: 0,
        }
    }

    /// The radius r_s of a hole at work.
    fn radius(&self) -> f64 {
        let part = if self.own { OWN } else { SHADOW };
        part * self.size[0].min(self.size[1]) / CAUGHT
    }

    /// Where a hole opens: across the output from the pointer, or from the middle of the windows where there is
    /// none, and always whole. In front of the iris that looks at it, it would be taken for the pupil: then it goes on
    /// outwards, never to the side of the pointer, and clear of the windows if that can be.
    pub fn choose(
        size: [f64; 2],
        windows: Option<[f64; 4]>,
        pointer: Option<[f64; 2]>,
        home: Option<[f64; 3]>,
    ) -> [f64; 2] {
        let shadow = SHADOW * size[0].min(size[1]);
        let room = 2.4 * shadow;
        let inside = |at: [f64; 2]| [0, 1].map(|k| at[k].clamp(room, (size[k] - room).max(room)));
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let middle = size.map(|v| v / 2.0);
        let Some(windows) = windows else {
            // For the cards, which go around it.
            return middle;
        };
        let [x, y, w, h] = windows;
        let from = pointer.unwrap_or([x + w / 2.0, y + h / 2.0]);
        let across = inside([0, 1].map(|k| size[k] - from[k]));
        // How much is missing until it is clear of the iris, and of the pointer.
        let short = |at: [f64; 2]| {
            let iris = home.map_or(0.0, |home| {
                home[2] + 1.5 * shadow - far(at, Hole::iris(size, home, at))
            });
            iris.max(APART * shadow - far(at, from)).max(0.0)
        };
        if short(across) <= 0.0 {
            return across;
        }
        let covers = |at: [f64; 2]| {
            let deep = |k: usize, from: f64, long: f64| {
                (at[k] - from).min(from + long - at[k]) + 1.6 * shadow
            };
            deep(0, x, w).min(deep(1, y, h)).clamp(0.0, 4.0 * shadow)
        };
        const GRID: [usize; 2] = [64, 36];
        let mut best = (f64::MAX, across);
        for i in 0..GRID[0] * GRID[1] {
            let part = [i % GRID[0], i / GRID[0]];
            let at = [0, 1].map(|k| {
                room + (size[k] - 2.0 * room).max(0.0) * part[k] as f64 / (GRID[k] - 1) as f64
            });
            let beyond: f64 = (0..2)
                .map(|k| (at[k] - middle[k]) * (middle[k] - from[k]))
                .sum();
            if beyond >= 0.0 {
                let price = far(at, across) + 8.0 * short(at) + 1.5 * covers(at);
                if price < best.0 {
                    best = (price, at);
                }
            }
        }
        best.1
    }

    /// Where the middle of the iris goes when the eye looks at a place: as `REACH`, `BALL` and `IRIS` of
    /// native/real-wall have it, and close enough.
    fn iris(size: [f64; 2], home: [f64; 3], at: [f64; 2]) -> [f64; 2] {
        const TURN: [f64; 2] = [0.46, 0.24];
        const BALL: f64 = 2.66;
        [0, 1].map(|k| {
            let look = (2.0 * at[k] / size[k] - 1.0).clamp(-1.0, 1.0);
            size[k] / 2.0 + BALL * home[2] * (TURN[k] * look).sin()
        })
    }

    /// The small round on which the eye leads it, in pixels, `ahead` seconds from now.
    fn led(&self, ahead: f64) -> [f64; 2] {
        if self.own {
            return [0.0; 2];
        }
        let turn = 2.3 * (self.clock + ahead);
        let far = 0.26 * SHADOW * self.size[0].min(self.size[1]) * (0.35 + 0.65 * self.pull.abs());
        [turn.cos() * far, 0.7 * (1.31 * turn).sin() * far]
    }

    /// Where it works: what it takes falls to there, and what it gives comes from there.
    pub fn heart(&self) -> [f64; 2] {
        match (self.own, self.home) {
            (true, Some([x, y, _])) => [x, y],
            _ => self.place,
        }
    }

    /// The iris that has it, if it goes there and back.
    fn eye(&self) -> Option<[f64; 3]> {
        self.home.filter(|_| !self.own)
    }

    /// Its way around the pupil, and the angle that it is away from its place.
    fn path(&self, [x, y, iris]: [f64; 3]) -> (Path, f64) {
        let far = (self.place[0] - x).hypot(self.place[1] - y);
        let path = Path::new(far, iris, self.turns);
        (path, self.left.min(path.end()))
    }

    /// The two directions that span the plane of its orbit, right, up and towards us: that to its place, and that in
    /// which it goes on from there.
    fn plane(&self, eye: [f64; 3], angle: f64) -> [[f64; 3]; 2] {
        let [x, y, _] = eye;
        let to = [self.place[0] - x, self.place[1] - y];
        let far = to[0].hypot(to[1]).max(1.0);
        let [u, v] = to.map(|k| k / far);
        // The nearer it is the more the spin of the pupil turns that plane (Lense and Thirring), until one looks down on it.
        let (path, _) = self.path(eye);
        let near = smooth(path.caught(), path.end(), angle);
        let (up, flat) = (pair::PLANE.0 + (pair::PLANE.1 - pair::PLANE.0) * near).sin_cos();
        let flat = flat * self.bow[0];
        [[u, -v, 0.0], [-v * flat, -u * flat, up]]
    }

    /// From the middle of the pupil to it, right, up and towards us, at that angle.
    fn off(&self, eye: [f64; 3], apart: f64, angle: f64) -> [f64; 3] {
        let ([u, v], (sin, cos)) = (self.plane(eye, angle), angle.sin_cos());
        [0, 1, 2].map(|k| apart * (u[k] * cos + v[k] * sin))
    }

    /// From how far away all this is seen.
    pub fn sight(&self) -> f64 {
        self.size[0] * if self.own { EYE } else { SIGHT }
    }

    /// How far a hole at work floats before the desk.
    pub fn hover(&self) -> f64 {
        HOVER * self.radius()
    }

    /// How much larger things are there.
    pub fn near(&self, deep: f64) -> f64 {
        let eye = self.sight();
        eye / (eye - deep).max(0.2 * eye)
    }

    /// Where it is, and how far towards us.
    fn at(&self) -> ([f64; 2], f64) {
        let heart = self.heart();
        let led = self.led(0.0);
        let lean = self.lean;
        let Some(eye) = self.eye() else {
            let at = [0, 1].map(|k| heart[k] + led[k] + lean[k]);
            return (at, self.hover() * self.way.clamp(0.0, 1.0) + lean[2]);
        };
        let (path, left) = self.path(eye);
        let [x, y, deep] = self.off(eye, path.apart(left), left);
        // In its place it floats before the desk, which it is pulled out of on its way there.
        let deep = deep + self.hover() * smooth(0.0, 1.0, self.way) + lean[2];
        let (near, on) = (self.near(deep), smooth(0.6, 1.0, self.way));
        // Its place is where it is seen, however near it is there.
        let wide = near + (1.0 - near) * smooth(0.0, 1.0, self.way);
        let at = [
            eye[0] + x * wide + led[0] * on + lean[0],
            eye[1] - y * wide + led[1] * on + lean[1],
        ];
        (at, deep)
    }

    /// By how much the axis of its spin is knocked over, as that of a top is when something hits it: sideways, and towards us.
    fn tip(&self) -> [f64; 2] {
        let far = SHADOW * self.size[0].min(self.size[1]);
        [
            self.lean[0] + 0.05 * self.sway[0],
            self.lean[1] + 0.05 * self.sway[1],
        ]
        .map(|v| (0.30 * v / far).clamp(-0.30, 0.30))
    }

    pub fn look(&self) -> Look {
        let way = self.way.max(0.0);
        // It swells with each beat of the heart that it has from the eye.
        let throb = |at: f64| (-((self.beat - at) / 0.09).powi(2)).exp();
        let throb = 0.030 * (throb(0.16) + 0.5 * throb(0.44));
        let full = self.radius() * self.mass * (1.0 + throb);
        let born = 1.0 - (1.0 - self.born).powi(3);
        let (at, deep) = self.at();
        let mut size = (full * born * smooth(0.0, 0.9, way)).max(0.5);
        let mut disc =
            DISC.0 + (if self.own { DISC.2 } else { DISC.1 } - DISC.0) * smooth(0.10, 0.95, way);
        let small = if self.own { 4.2 } else { 5.4 };
        if let Some(eye) = self.eye() {
            // Beside the pupil it is the lesser one, and nearer is larger.
            size = full * (LESS + (1.0 - LESS) * smooth(0.0, 0.9, way)) * born;
            size *= self.near(deep) / self.near(self.hover() * smooth(0.0, 1.0, way));
            size = size.max(0.5);
            // What lies farther out than this falls to the other one (Roche).
            let (path, left) = self.path(eye);
            disc = disc.min((0.34 * path.apart(left) / size).max(1.2));
        } else if let Some([_, _, r]) = self.home {
            // It wells up in the pupil, as large as that.
            let small = INSIDE * PUPIL * r / CAUGHT * born;
            size = (small + (full - small) * smooth(0.0, 0.9, way)).max(0.5);
        } else {
            size *= self.near(deep) / self.near(deep - self.lean[2]);
        }
        Look {
            at,
            size,
            depth: born,
            disc: 2.2 + (disc - 2.2) * born,
            torn: smooth(0.15, 1.0, way),
            glow: 1.0 + 1.2 * self.flare + 0.7 * (1.0 - way.min(1.0)) * born,
            tow: self.tow,
            jet: smooth(0.55, 0.95, way) * (-1.5 * self.pull).clamp(0.0, 1.0),
            beat: self.beat,
            // Nothing outside of the iris is bent while it is in the pupil.
            wide: (small + (if self.own { 11.5 } else { WIDEST } - small) * smooth(0.0, 0.9, way))
                * born.max(0.2),
        }
    }

    /// 0 to 1: how far the pupil itself is a hole. It is one while the other is near.
    fn wake(&self) -> f64 {
        smooth(0.0, 0.55, self.born) * (1.0 - smooth(0.06, 0.72, self.way))
    }

    /// The holes that bend the light, the nearer one first, and 0 to 1: how far their shadows are one.
    pub fn bodies(&self) -> (Vec<Body>, f64) {
        let look = self.look();
        let one = Body {
            look,
            deep: 0.0,
            quake: [0.0; 2],
            axis: kerr::axis(self.clock, self.tip()),
            warp: kerr::warp(self.clock, self.tip(), look.torn),
            mate: [0.0; 4],
            stream: 0.0,
        };
        let wake = self.wake();
        let Some(eye) = self.eye().filter(|_| wake > 0.004) else {
            return (vec![one], 0.0);
        };
        let (path, left) = self.path(eye);
        let (apart, eaten) = (path.apart(left), path.eaten(left));
        let (turned, round) = pair::ring(1.0 - self.born);
        let to = self.off(eye, 1.0, left + turned);
        let swing = self.off(
            eye,
            SWING * apart.min(path.apart(path.caught())) * wake,
            left,
        );
        let deep = self.off(eye, apart, left)[2];
        // The horizon of the one that is left is larger than either was, and the eye takes that in.
        let iris = eye[2];
        let own = smooth(0.0, 0.8, self.born);
        let gain = GAIN * LESS * SHADOW * self.size[0].min(self.size[1]) * eaten;
        let whole = (GREAT * PUPIL * iris + gain) * own + END * PUPIL * iris * (1.0 - own);
        let here = 1.0 - smooth(0.06, 0.72, self.way);
        let size = (whole * here.sqrt() / CAUGHT).max(0.5);
        // They pull each other out of round; and what has just swallowed one rings.
        let long = to[0].hypot(to[1]).max(1e-6);
        let [u, v] = [to[0] / long, to[1] / long];
        let twice = [u * u - v * v, 2.0 * u * v];
        let tide = path.strain(left).powi(2) * (1.0 - eaten);
        let bulge = 0.09 * tide + 0.17 * eaten * round;
        let stream =
            smooth(1.45, 1.0, apart / path.apart(path.caught())) * (1.0 - smooth(0.0, 0.45, eaten));
        let [a, b] = self.plane(eye, left);
        let axis = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let long = axis.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
        let axis = axis.map(|v| -v * self.bow[0].signum() / long);
        let reach = path.joined(left).max(stream);
        let great = Body {
            look: Look {
                at: [eye[0] - swing[0], eye[1] + swing[1]],
                size,
                depth: wake,
                disc: 2.2
                    + ((0.62 * apart / size).min(4.4) * (1.0 - eaten) + 3.5 * eaten - 2.2) * wake,
                torn: 0.0,
                glow: 0.8 + 0.7 * reach + 1.9 * eaten * round,
                tow: [0.0; 2],
                jet: 0.0,
                beat: self.beat,
                wide: 9.0 * wake.max(0.3),
            },
            deep: 0.0,
            quake: twice.map(|v| v * bulge),
            axis: [axis, a],
            warp: [axis; kerr::WARP.2],
            mate: {
                let [x, y, z] = self.off(eye, apart * (1.0 + SWING * wake) / size, left);
                [x, y, z, look.size * CAUGHT / size]
            },
            stream: stream * wake,
        };
        let less = Body {
            deep,
            quake: twice.map(|v| v * 0.16 * tide),
            ..one
        };
        let all = if deep > 0.0 {
            vec![less, great]
        } else {
            vec![great, less]
        };
        (all, path.joined(left) * wake)
    }

    /// The waves that the two make in space: the middle, the pixels between two moments, how far they are seen, and by
    /// how many pixels they move what is there.
    pub fn ripple(&self) -> Option<[f64; 5]> {
        let [x, y, iris] = self.eye().filter(|_| self.waves.alive())?;
        let shore = pair::SHORE * iris * smooth(0.0, 0.30, self.born);
        (shore > 4.0).then_some([x, y, Waves::length(iris), shore, SWELL * iris])
    }

    pub fn felt(&self) -> Felt {
        let heart = self.heart();
        let led = self.led(0.35).map(|v| 9.0 * v * smooth(0.8, 1.0, self.way));
        let way = self.way.clamp(0.0, 1.0);
        // Coming home it is looked at until it is there, and then the eye looks straight ahead.
        let on = if self.own {
            0.0
        } else {
            1.0 - self.back * smooth(1.0, 0.25, way)
        };
        let kick = self.eye().filter(|_| self.closing).map_or([0.0; 2], |eye| {
            // Along the way that it had when they touched, a quarter ahead of where it was.
            let (path, left) = self.path(eye);
            let push = KICK * eye[2] * pair::ring(1.0 - self.born).1 * path.eaten(left);
            let [x, y, _] = self.off(eye, push, path.end() - pair::PLUNGE + 0.25 * TAU);
            [x, -y]
        });
        Felt {
            x: self.size[0] / 2.0 + (heart[0] + led[0] - self.size[0] / 2.0) * on + kick[0],
            y: self.size[1] / 2.0 + (heart[1] + led[1] - self.size[1] / 2.0) * on + kick[1],
            away: LABOUR * self.born + (1.0 - LABOUR) * way,
            pull: self.pull,
            back: self.back * (1.0 - way * way),
            own: if self.own { self.born } else { 0.0 },
        }
    }

    fn fall(&self, window: [f64; 4]) -> Fall {
        let heart = self.heart();
        let from = [window[0] - heart[0], window[1] - heart[1]];
        let hover = self.hover();
        let well = Well {
            r_s: self.radius() / self.near(hover),
            hover,
            axis: kerr::axis(self.clock, [0.0; 2])[0],
            eye: self.sight(),
        };
        tide::fall(from, [window[2], window[3]], well)
    }

    /// A window for it: `out` of the hole, `wait` seconds from now, or into it.
    pub fn add(&mut self, key: u64, window: [f64; 4], out: bool, wait: f64) {
        self.remove(key);
        // One that was chosen among the cards is there already, and only has to come.
        let card = self
            .cards
            .take(key, self.size, self.heart(), self.look())
            .filter(|_| out);
        let fall = match card {
            Some(_) => tide::rest([0.0; 4]),
            None => self.fall(window),
        };
        self.ways += 1;
        self.sheets.push(Sheet {
            key,
            from: window,
            now: window,
            time: if out { fall.over } else { 0.0 },
            fall,
            way: self.ways,
            card,
            out,
            wait: if card.is_some() { 0.0 } else { wait },
        });
        self.closing = false;
    }

    /// The windows on the desk, for their light to be bent pixel by pixel.
    pub fn desk(&self) -> impl Iterator<Item = [f64; 4]> {
        let flat = self.sheets.iter().filter(|s| s.flat()).map(Sheet::place);
        self.standing.iter().copied().chain(flat)
    }

    pub fn sheet(&self, key: u64) -> Option<&Sheet> {
        self.sheets.iter().find(|sheet| sheet.key == key)
    }

    pub fn state(&self, key: u64) -> State {
        self.sheet(key).map_or(State::Unknown, Sheet::state)
    }

    pub fn remove(&mut self, key: u64) {
        self.sheets.retain(|sheet| sheet.key != key);
    }

    /// The other way, from wherever it is.
    pub fn turn(&mut self, key: u64, out: bool) -> bool {
        let Some(i) = self.sheets.iter().position(|sheet| sheet.key == key) else {
            return false;
        };
        if self.sheets[i].card.is_some() && !out {
            // It came straight, but it can only fall.
            let from = self.sheets[i].place();
            let fall = self.fall(from);
            self.ways += 1;
            let sheet = &mut self.sheets[i];
            (sheet.fall, sheet.way, sheet.card) = (fall, self.ways, None);
            (sheet.from, sheet.now, sheet.time) = (from, from, 0.0);
        }
        (self.sheets[i].out, self.sheets[i].wait) = (out, 0.0);
        self.closing = false;
        true
    }

    /// The window is there now.
    pub fn follow(&mut self, key: u64, window: [f64; 4]) {
        if let Some(sheet) = self.sheets.iter_mut().find(|sheet| sheet.key == key) {
            sheet.now = window;
        }
    }

    /// Whether something can come out of it.
    fn throws(&self) -> bool {
        self.way >= GRASP
    }

    /// Advances by `dt`; false when the eye has it back.
    pub fn step(&mut self, dt: f64) -> bool {
        self.clock += dt;
        self.beat = (self.beat + dt * (0.9 + 0.8 * self.flare)).fract();
        let (mut eaten, mut rate, mut pulled) = (0.0, 0.0, [0.0; 3]);
        let throws = self.throws();
        let mut moments = (dt * if throws { AHEAD.1 } else { AHEAD.0 }).ceil() as usize;
        for sheet in &mut self.sheets {
            if !sheet.fall.known() {
                moments = sheet.fall.go_on(moments);
                if !sheet.fall.known() {
                    continue;
                }
                self.ways += 1;
                sheet.way = self.ways;
                sheet.time = sheet.time.min(sheet.fall.over);
            }
            let before = sheet.eaten();
            let straight = sheet.card.is_some();
            let grasps = throws;
            if grasps || straight || (sheet.time > 0.0 && sheet.time < sheet.fall.over) {
                let late = (dt - sheet.wait).max(0.0);
                sheet.wait = (sheet.wait - dt).max(0.0);
                let on = match (sheet.out, straight) {
                    (true, true) => -late / LIFT,
                    (true, false) => -late / OUT * sheet.haste(),
                    (false, _) => late / IN * sheet.haste(),
                };
                sheet.time = (sheet.time + on * sheet.fall.over).clamp(0.0, sheet.fall.over);
            }
            if straight {
                continue;
            }
            let after = sheet.eaten();
            eaten += after;
            let tug = sheet.tug();
            for k in 0..3 {
                pulled[k] += if sheet.out { -RECOIL } else { 1.0 } * tug[k];
            }
            // What turns the sheet draws it too, before anything is in.
            let sway = tug.iter().map(|v| v * v).sum::<f64>().sqrt().min(1.0) * 0.6;
            rate += if sheet.out { -1.0 } else { 1.0 }
                * ((after - before).abs() / dt.max(1e-4) * 0.22 + sway);
        }
        if let Some([x, y, _]) = self.eye().filter(|_| self.knot.is_some()) {
            // The sinew holds it back until it snaps, and draws it home.
            let to = [x - self.place[0], y - self.place[1]];
            let far = to[0].hypot(to[1]).max(1.0);
            let taut = TAUT * smooth(0.35, 0.90, self.way) * (1.0 - self.snap).powi(3);
            for k in 0..2 {
                pulled[k] += taut * to[k] / far;
            }
        }
        self.hang(pulled, dt);
        // They come out of a hole that is open.
        let opens = self.cards.open && self.way < 0.10;
        self.cards.step(if opens { 0.0 } else { dt });
        let busy = self.sheets.iter().any(Sheet::holds) || self.cards.holds();
        let toward = |value: &mut f64, to: f64, over: f64| {
            *value += (to - *value) * (1.0 - (-dt / over).exp())
        };
        toward(&mut self.mass, 1.0 + 0.24 * eaten.tanh(), 0.12);
        toward(&mut self.flare, rate.abs().min(1.0), 0.08);
        toward(&mut self.pull, rate.clamp(-1.0, 1.0), 0.08);
        let was = self.at().0;
        if self.closing && busy {
            self.closing = false;
        } else if !self.closing && !busy && self.way > 0.8 && self.rush.abs() < 0.9 {
            // At the height of its way, as whatever is thrown.
            self.closing = true;
            if self.eye().is_some() {
                // First a little away, as whoever is called back.
                self.rush = self.rush.min(-LEAVE.0);
                (self.turns, self.bow[1]) = (pair::TURNS.1, -1.0);
            }
        }
        toward(&mut self.back, f64::from(u8::from(self.closing)), 0.12);
        let bow = self.bow[1];
        toward(&mut self.bow[0], bow, 0.07);
        // In steps too short for the spring to notice them.
        let steps = (dt / 0.002).ceil().max(1.0);
        for _ in 0..steps as usize {
            let dt = dt / steps;
            let more = match self.eye() {
                Some(eye) => self.go_round(eye, dt),
                None => self.go_straight(dt),
            };
            if !more {
                // Whoever is not in its place yet still needs somebody to draw it.
                self.born = 0.0;
                return self.cards.busy()
                    || self.sheets.iter().any(|s| s.state() == State::Falling);
            }
        }
        if let Some(eye) = self.eye() {
            // Two that go around each other shake space, and the one that is left does until it is round.
            let (path, left) = self.path(eye);
            let (turned, round) = pair::ring(1.0 - self.born);
            let strength = path.strain(left).powf(1.3) * round * self.wake();
            let to = (self.place[1] - eye[1]).atan2(self.place[0] - eye[0]);
            let angle = to + self.bow[0].signum() * (left + turned);
            self.waves.send(self.clock, strength, angle);
        }
        // The outer disc is late for whatever the hole does.
        let (at, size) = (self.at().0, self.look().size);
        for k in 0..2 {
            let speed = (at[k] - was[k]) / dt.max(1e-4) / size * [1.0, -1.0][k];
            toward(&mut self.tow[k], (-0.07 * speed).clamp(-3.4, 3.4), 0.07);
        }
        self.tie(dt);
        true
    }

    /// What pulls at it moves it, and it swings back when that is gone.
    fn hang(&mut self, pulled: [f64; 3], dt: f64) {
        let far = YIELD * SHADOW * self.size[0].min(self.size[1]);
        let on = if self.own {
            0.0
        } else {
            smooth(0.3, 0.9, self.way)
        };
        let long = pulled.iter().map(|v| v * v).sum::<f64>().sqrt();
        // Two windows do not pull it twice as far.
        let less = long.tanh() / long.max(1e-6) * far * on;
        let (fast, damp) = HANG;
        let steps = (dt / 0.004).ceil().max(1.0);
        for _ in 0..steps as usize {
            let dt = dt / steps;
            for k in 0..3 {
                let off = pulled[k] * less - self.lean[k];
                self.sway[k] += (fast * fast * off - 2.0 * damp * fast * self.sway[k]) * dt;
                self.lean[k] += self.sway[k] * dt;
            }
        }
    }

    /// The sinew that is drawn out of the pupil with it, snaps, and reaches for it again when it comes home.
    fn tie(&mut self, dt: f64) {
        let ties = self.eye().filter(|_| self.born >= 1.0 && self.way < 0.95);
        let Some([x, y, _]) = ties else {
            self.knot = None;
            self.snap = 0.0;
            return;
        };
        let at = self.at().0;
        let middle = [(x + at[0]) / 2.0, (y + at[1]) / 2.0];
        let [mut knot, mut speed] = self.knot.unwrap_or([middle, [0.0; 2]]);
        let (fast, damp) = WHIP;
        let steps = (dt / 0.004).ceil().max(1.0);
        for _ in 0..steps as usize {
            let dt = dt / steps;
            for k in 0..2 {
                let off = middle[k] - knot[k];
                speed[k] += (fast * fast * off - 2.0 * damp * fast * speed[k]) * dt;
                knot[k] += speed[k] * dt;
            }
        }
        self.knot = Some([knot, speed]);
        let to = if self.closing {
            smooth(CORD.1, 2.2 * CORD.1, self.way)
        } else {
            f64::from(u8::from(self.way > CORD.0))
        };
        let most = dt / SNAP;
        self.snap += (to - self.snap).clamp(-most, most);
    }

    /// The sinew, while there is one to be seen.
    pub fn cord(&self) -> Option<Cord> {
        let (eye, [knot, _]) = (self.eye()?, self.knot?);
        let (path, left) = self.path(eye);
        let there = 1.0 - path.joined(left);
        if self.snap >= 1.0 || there <= 0.01 {
            return None;
        }
        let (bodies, _) = self.bodies();
        let one = bodies.iter().find(|b| b.mate[3] == 0.0)?;
        let great = bodies.iter().find(|b| b.mate[3] > 0.0);
        let from = great.map_or([eye[0], eye[1]], |b| b.look.at);
        let ends = [
            great.map_or(0.6 * PUPIL * eye[2], |b| b.look.size * CAUGHT),
            one.look.size * CAUGHT,
        ];
        let to = one.look.at;
        let long = (to[0] - from[0]).hypot(to[1] - from[1]);
        // As much flesh as there was, however far it is drawn out.
        let thin = (1.1 * eye[2] / long.max(1.0)).clamp(0.35, 1.0);
        Some(Cord {
            from,
            // The curve goes through half of the way to that.
            knot: [0, 1].map(|k| 2.0 * knot[k] - (from[k] + to[k]) / 2.0),
            to,
            thick: 0.60 * ends[1] * thin * there,
            snap: self.snap,
            ends,
        })
    }

    /// Around the pupil: a moment of it. False when the two are one, and that is still.
    fn go_round(&mut self, eye: [f64; 3], dt: f64) -> bool {
        let (path, left) = self.path(eye);
        let end = path.end();
        self.left = left;
        if !self.closing {
            self.born = (self.born + dt / BEAR).min(1.0);
            if self.born < 1.0 {
                self.left = end;
            } else {
                // Out as fast as the orbit has it, and in the end no faster than it can stop.
                let fast = pair::PACE.0 * (self.turns / pair::TURNS.0).sqrt() * path.pace(left);
                let to = -(ARRIVE.0 * left).min(fast);
                // It is thrown softly, and brakes in time.
                let late = ARRIVE.1 * (BRAKE + (1.0 - BRAKE) * smooth(0.3, 1.6, left));
                self.rush += (to - self.rush) * (dt / late).min(1.0);
                self.left = (left + self.rush * dt).min(end);
            }
        } else if self.born >= 1.0 && left < end {
            let to = pair::PACE.1 * path.pace(left);
            self.rush += (to - self.rush) * (dt / LEAVE.1).min(1.0);
            self.left = (left + self.rush * dt).min(end);
        } else {
            (self.rush, self.left) = (0.0, end);
            self.born -= dt / GULP;
        }
        self.way = path.way(self.left);
        !self.closing || self.born > 0.0
    }

    /// Where it stays, or where there is no eye: it opens and closes.
    fn go_straight(&mut self, dt: f64) -> bool {
        if !self.closing {
            self.born = (self.born + dt / WAKE).min(1.0);
            if self.born >= 1.0 {
                let (fast, damp) = OPEN;
                self.rush += (fast * fast * (1.0 - self.way) - 2.0 * damp * fast * self.rush) * dt;
                self.way += self.rush * dt;
            }
        } else if self.way > 0.0 {
            // Slowly at first, and the nearer the faster.
            let (pull, more) = BACK;
            self.rush -= (pull + more * (1.0 - self.way)) * dt;
            self.way = (self.way + self.rush * dt).max(0.0);
        } else {
            self.rush = 0.0;
            self.born -= dt / WAKE;
        }
        !self.closing || self.born > 0.0
    }

    /// The box in which light is bent: by the holes, and by the waves that two of them make.
    pub fn field(&self) -> [f64; 4] {
        let round = |[x, y]: [f64; 2], far: f64| [x - far, y - far, x + far, y + far];
        let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut add = |other: [f64; 4]| {
            for k in 0..2 {
                all[k] = all[k].min(other[k]);
                all[k + 2] = all[k + 2].max(other[k + 2]);
            }
        };
        for Body { look, .. } in &self.bodies().0 {
            add(round(look.at, look.wide * look.size + 1.0));
        }
        if let Some([x, y, _, shore, _]) = self.ripple() {
            add(round([x, y], shore + 1.0));
        }
        if let Some(cord) = self.cord() {
            // The curve stays within its three points.
            for at in [cord.from, cord.knot, cord.to] {
                add(round(at, 4.0 * cord.thick));
            }
        }
        all
    }

    /// The box around everything that is drawn.
    pub fn reach(&self) -> [f64; 4] {
        let mut all = self.field();
        let mut add = |other: [f64; 4]| {
            all = [
                all[0].min(other[0]),
                all[1].min(other[1]),
                all[2].max(other[2]),
                all[3].max(other[3]),
            ];
        };
        let (heart, at) = (self.heart(), self.at().0);
        let slip = [at[0] - heart[0], at[1] - heart[1]];
        for sheet in &self.sheets {
            if sheet.time < sheet.fall.over {
                // What is near the hole goes with it, as in the shader.
                let slip = if sheet.flat() { [0.0; 2] } else { slip };
                add(sheet.reach(heart, slip));
            }
        }
        if self.cards.busy() {
            for card in &self.cards.all {
                let s = self.cards.shown(card, self.size, self.heart(), self.look());
                let wide = s.size[0].max(card.label[0]) / 2.0 + 6.0;
                let high = s.size[1] / 2.0 + card.label[1] + 14.0;
                add([
                    s.at[0] - wide,
                    s.at[1] - high,
                    s.at[0] + wide,
                    s.at[1] + high,
                ]);
            }
        }
        [
            all[0].floor() - 2.0,
            all[1].floor() - 2.0,
            all[2].ceil() + 2.0,
            all[3].ceil() + 2.0,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f64; 2] = [1920.0, 1080.0];
    const IRIS: Option<[f64; 3]> = Some([655.0, 474.0, 292.0]);
    const WINDOW: [f64; 4] = [608.0, 294.0, 703.0, 492.0];

    /// Pixels in a frame: less than the radius of its shadow, so that each picture of it lies on the last one.
    const FAST: f64 = 0.95 * SHADOW * 1080.0;

    fn run(hole: &mut Hole, until: impl Fn(&Hole) -> bool) -> f64 {
        let mut time = 0.0;
        while !until(hole) {
            hole.step(1.0 / 144.0);
            time += 1.0 / 144.0;
            assert!(time < 6.0, "never");
        }
        time
    }

    fn between(hole: &Hole) -> f64 {
        let [x, y] = hole.look().at;
        (x - 655.0).hypot(y - 474.0)
    }

    #[test]
    fn the_pupil_tears_in_two_and_becomes_one_again() {
        let mut hole = Hole::new(SIZE, [1500.0, 300.0], IRIS, false);
        assert!(between(&hole) < 2.0 && hole.look().size < 1.0);
        // The first frame comes before any time has passed.
        assert!(hole.step(0.0) && Hole::new(SIZE, [960.0, 540.0], None, false).step(0.0));
        hole.add(7, WINDOW, false, 0.0);
        run(&mut hole, |hole| hole.born >= 1.0);
        // One hole, larger than the pupil was, that is about to tear.
        let great = |hole: &Hole| {
            let (all, joined) = hole.bodies();
            let one = all.iter().find(|b| b.mate[3] > 0.0).copied();
            (all.len(), joined, one)
        };
        let (many, joined, whole) = great(&hole);
        let whole = whole.unwrap().look.size * CAUGHT;
        assert!(
            many == 2 && joined > 0.9 && whole > 1.2 * PUPIL * 292.0,
            "{joined} {whole}"
        );
        // The eye looks where it is to go before it is there.
        assert!((hole.felt().x - 1500.0).abs() < 1.0 && hole.felt().back < 0.01);
        let time = run(&mut hole, Hole::throws);
        assert!((0.2..0.4).contains(&time), "{time}");
        // There it is the only one, and the pupil is a pupil.
        run(&mut hole, |hole| hole.way > 0.97);
        assert_eq!(great(&hole).0, 1);
        // It is off before the last threads are in, and has them behind it.
        run(&mut hole, |hole| hole.closing);
        assert_eq!(hole.state(7), State::Falling);
        // It falls back, is caught, and goes round and round, the nearer the faster, without a jump.
        let (mut was, mut turned, mut time) = (hole.look().at, 0.0, 0.0);
        let mut swung = 0.0f64;
        let mut speeds = Vec::new();
        let around = |at: [f64; 2]| (at[1] - 474.0).atan2(at[0] - 655.0);
        while hole.born >= 1.0 {
            assert!(hole.step(1.0 / 144.0));
            let at = hole.look().at;
            assert!(
                (at[0] - was[0]).hypot(at[1] - was[1]) < FAST,
                "{was:?} {at:?}"
            );
            // The pupil is on the other side of the middle of their masses.
            if let Some(one) = great(&hole).2.filter(|_| between(&hole) < 280.0) {
                let swing = [one.look.at[0] - 655.0, one.look.at[1] - 474.0];
                assert!(swing[0] * (at[0] - 655.0) + swing[1] * (at[1] - 474.0) <= 0.0);
                swung = swung.max(swing[0].hypot(swing[1]));
            }
            if hole.closing && between(&hole) > 30.0 {
                let turn = around(at) - around(was);
                let turn = turn - std::f64::consts::TAU * (turn / std::f64::consts::TAU).round();
                turned += turn.abs();
                speeds.push(hole.rush);
            }
            (was, time) = (at, time + 1.0 / 144.0);
            assert!(time < 1.6, "it does not come home");
        }
        // One wide pass in front of the pupil and behind it, not a whirl.
        assert!((1.25..1.75).contains(&(turned / TAU)), "{turned}");
        assert!((15.0..60.0).contains(&swung), "{swung}");
        assert!(speeds[speeds.len() - 5] > 1.5 * speeds[speeds.len() / 2]);
        assert_eq!(hole.state(7), State::Eaten);
        // Then there is one, larger than either was. It rings until it is round, and the eye has it.
        let (mut time, mut rings, mut last) = (0.0, Vec::new(), 0.0);
        let one = great(&hole).2.unwrap();
        assert!(one.look.size * CAUGHT > 1.2 * PUPIL * 292.0);
        // It gets a kick, and the eye with it.
        let kicked = |hole: &Hole| (hole.felt().x - 960.0).hypot(hole.felt().y - 540.0);
        assert!((90.0..260.0).contains(&kicked(&hole)), "{}", kicked(&hole));
        while hole.step(1.0 / 144.0) {
            if let Some(body) = great(&hole).2 {
                rings.push(body.quake[0].hypot(body.quake[1]));
                last = body.look.size * CAUGHT;
            }
            time += 1.0 / 144.0;
            assert!(time < 0.6);
        }
        assert!(kicked(&hole) < 5.0, "{}", kicked(&hole));
        assert!(rings[0] > 0.1 && rings[rings.len() / 2] < 0.05 && rings[rings.len() - 1] < 0.01);
        assert!(last < 0.7 * PUPIL * 292.0, "{last}");
        assert!(hole.felt().back > 0.9 && hole.felt().away < 0.05);
    }

    #[test]
    fn it_keeps_nobody_waiting() {
        for (out, place) in [
            (false, [300.0, 300.0]),
            (true, [300.0, 300.0]),
            (true, [1500.0, 850.0]),
        ] {
            let mut hole = Hole::new(SIZE, place, IRIS, false);
            hole.add(7, WINDOW, out, 0.0);
            let still = [State::Falling];
            let done = run(&mut hole, |hole| !still.contains(&hole.state(7)));
            assert!(done < 2.2, "{out} {done}");
            let mut all = done;
            while hole.step(1.0 / 144.0) {
                all += 1.0 / 144.0;
            }
            assert!(all < 3.7, "{out} {all}");
        }
    }

    #[test]
    fn whoever_is_on_the_way_is_not_left_alone() {
        // So slow a one is not there when the hole is home. It is drawn until it is.
        let mut hole = Hole::new(SIZE, [300.0, 300.0], IRIS, false);
        hole.add(7, WINDOW, true, 0.0);
        run(&mut hole, |hole| hole.closing);
        (hole.left, hole.born) = (f64::MAX, 0.01);
        assert!(hole.step(1.0 / 144.0) && hole.state(7) == State::Falling);
        run(&mut hole, |hole| hole.state(7) == State::Landed);
        assert!(!hole.step(1.0 / 144.0) && hole.born == 0.0);
    }

    #[test]
    fn nothing_jumps_from_wherever_it_works() {
        for place in [
            [1500.0, 300.0],
            [1100.0, 840.0],
            [240.0, 900.0],
            [655.0, 80.0],
        ] {
            let mut hole = Hole::new(SIZE, place, IRIS, false);
            let mut was: Option<Vec<Body>> = None;
            let (mut time, mut most) = (0.0, 0.0f64);
            while hole.step(1.0 / 144.0) {
                let (mut now, _) = hole.bodies();
                now.sort_by_key(|b| b.mate[3] == 0.0);
                most = most.max(hole.way);
                for body in &now {
                    let all = [body.look.at[0], body.look.at[1], body.look.size, body.deep];
                    assert!(all.iter().all(|v| v.is_finite()), "{place:?} {body:?}");
                }
                if let Some(was) = was.filter(|was| was.len() == now.len()) {
                    for (a, b) in was.iter().zip(&now) {
                        let far = (a.look.at[0] - b.look.at[0]).hypot(a.look.at[1] - b.look.at[1]);
                        assert!(far < FAST, "{place:?} {time} {far}");
                        assert!((a.look.size - b.look.size).abs() < 9.0, "{place:?} {time}");
                    }
                }
                was = Some(now);
                time += 1.0 / 144.0;
                assert!(time < 3.0, "{place:?}");
            }
            // It swings a little past its place, as whatever is alive and heavy does, and no more.
            assert!((1.02..1.10).contains(&most), "{place:?} {most}");
        }
    }

    #[test]
    fn it_can_be_called_from_its_way_home() {
        // On the parabola, on the circle, and when the two are one.
        for from in [0.6, 4.0, 20.0] {
            let mut hole = Hole::new(SIZE, [1500.0, 300.0], IRIS, false);
            run(&mut hole, |hole| {
                hole.closing && (hole.left > from || hole.born < 0.8)
            });
            hole.add(7, WINDOW, false, 0.0);
            let time = run(&mut hole, |hole| hole.way > 0.95);
            assert!(time < 0.6, "{from} {time}");
            let mut was = hole.look();
            for _ in 0..16 {
                hole.step(1.0 / 144.0);
                let look = hole.look();
                assert!((look.at[0] - was.at[0]).hypot(look.at[1] - was.at[1]) < FAST);
                was = look;
            }
            // The window that it holds draws it aside.
            let off = (hole.look().at[0] - 1500.0).abs();
            assert!(off < 100.0 && !hole.closing, "{from} {off}");
        }
    }

    #[test]
    fn what_it_pulls_pulls_it_and_the_sinew_snaps() {
        let mut hole = Hole::new(SIZE, [1500.0, 300.0], IRIS, false);
        hole.add(7, WINDOW, false, 0.0);
        // While it goes out it hangs on the pupil by a sinew.
        run(&mut hole, |hole| hole.way > 0.5);
        let cord = hole.cord().expect("a sinew");
        assert!(cord.snap == 0.0 && cord.thick > 1.0 && cord.from != cord.to);
        run(&mut hole, |hole| hole.way > 0.95);
        run(&mut hole, |hole| hole.cord().is_none());
        // The window lies on the left: that way it is drawn while it tears at it, and it swings back to its place.
        let mut most = [0.0f64; 3];
        while !hole.closing {
            hole.step(1.0 / 144.0);
            most = [0, 1, 2].map(|k| f64::max(most[k], hole.lean[k].abs()));
        }
        assert!(
            most[0] > 25.0 && most[0] < 1.4 * SHADOW * 1080.0,
            "{most:?}"
        );
        assert!(most.iter().all(|v| v.is_finite()));
        // On its way home it reaches for the pupil again.
        run(&mut hole, |hole| hole.cord().is_some());
        assert!(hole.closing && hole.way > 0.3);
    }

    #[test]
    fn a_large_window_is_in_before_it_leaves() {
        let all = [0.0, 0.0, 1920.0, 1080.0];
        for window in [all, [10.0, 50.0, 940.0, 1000.0], WINDOW] {
            let place = [1500.0, 300.0];
            let mut hole = Hole::new(SIZE, place, IRIS, false);
            hole.add(7, window, false, 0.0);
            run(&mut hole, |hole| hole.closing);
            let sheet = &hole.sheets[0];
            assert!(sheet.time >= sheet.fall.has, "{window:?}");
            // What is left of it is near, and is in long before it is home.
            run(&mut hole, |hole| hole.state(7) == State::Eaten);
            assert!(hole.way > 0.6, "{window:?} {}", hole.way);
        }
    }

    #[test]
    fn for_the_cards_the_pupil_is_the_hole() {
        let mut hole = Hole::new(SIZE, [960.0, 540.0], IRIS, true);
        hole.cards.add(3, [280.0, 180.0], [120.0, 18.0]);
        for _ in 0..200 {
            hole.step(1.0 / 144.0);
            assert_eq!(hole.look().at, [655.0, 474.0]);
        }
        let look = hole.look();
        assert!(look.size * CAUGHT > PUPIL * 292.0, "{look:?}");
        // Looking ahead, and nothing to throw.
        assert_eq!(
            [hole.felt().x, hole.felt().y, hole.felt().own],
            [960.0, 540.0, 1.0]
        );
        // The one that is chosen comes straight from where it was.
        hole.cards.choose(Some(3), true);
        hole.cards.open = false;
        hole.add(3, WINDOW, true, 0.4);
        let sheet = hole.sheet(3).unwrap();
        assert!(sheet.card.is_some() && sheet.place() == sheet.card.unwrap());
        let time = run(&mut hole, |hole| hole.state(3) == State::Landed);
        assert!(time < LIFT + 0.02 && hole.sheet(3).unwrap().place() == WINDOW);
        hole.remove(3);
        let mut time = 0.0;
        while hole.step(1.0 / 144.0) {
            time += 1.0 / 144.0;
            assert!(time < 1.0);
        }
    }

    #[test]
    fn it_is_not_where_the_pupil_is() {
        let iris = [960.0, 540.0, 292.0];
        for window in [
            WINDOW,
            [660.0, 340.0, 600.0, 400.0],
            [100.0, 100.0, 600.0, 400.0],
        ] {
            let at = Hole::choose(SIZE, Some(window), None, Some(iris));
            let [x, y] = Hole::iris(SIZE, iris, at);
            let far = (x - at[0]).hypot(y - at[1]);
            assert!(far > 292.0 + 67.0, "{window:?} {at:?} {far}");
        }
    }

    /// Every place of the pointer, with a window around it.
    fn pointers() -> impl Iterator<Item = ([f64; 2], [f64; 4])> {
        (0..33 * 19).map(|i| {
            let at = [(i % 33) as f64 * 59.9, (i / 33) as f64 * 59.9];
            let corner = [
                (at[0] - 351.0).clamp(0.0, 1217.0),
                (at[1] - 246.0).clamp(0.0, 588.0),
            ];
            (at, [corner[0], corner[1], 703.0, 492.0])
        })
    }

    #[test]
    fn it_opens_across_from_the_pointer() {
        let iris = [960.0, 540.0, 292.0];
        let (mut exact, mut all) = (0, 0);
        for (from, window) in pointers() {
            for (windows, home) in [(Some(window), Some(iris)), (Some(window), None)] {
                let at = Hole::choose(SIZE, windows, Some(from), home);
                let mirror = [1920.0 - from[0], 1080.0 - from[1]];
                let room = 2.4 * SHADOW * 1080.0;
                let held = [
                    mirror[0].clamp(room, 1920.0 - room),
                    mirror[1].clamp(room, 1080.0 - room),
                ];
                all += u32::from(windows.is_some());
                exact += u32::from(windows.is_some() && at == held);
                // On the other side, away from the pointer, whole, and not before the iris.
                let beyond =
                    (at[0] - 960.0) * (960.0 - from[0]) + (at[1] - 540.0) * (540.0 - from[1]);
                assert!(beyond >= 0.0, "{from:?} {at:?}");
                assert!(
                    (at[0] - from[0]).hypot(at[1] - from[1]) > 390.0,
                    "{from:?} {at:?}"
                );
                assert!(at[0] >= room - 1.0 && at[0] <= 1921.0 - room);
                assert!(at[1] >= room - 1.0 && at[1] <= 1081.0 - room);
                if home.is_some() {
                    let [x, y] = Hole::iris(SIZE, iris, at);
                    let far = (x - at[0]).hypot(y - at[1]);
                    assert!(far > 292.0 + 67.0, "{from:?} {at:?} {far}");
                }
            }
        }
        assert!(exact * 2 > all, "{exact} of {all}");
    }

    #[test]
    fn a_window_comes_back_to_where_it_belongs() {
        let mut hole = Hole::new(SIZE, [300.0, 300.0], IRIS, false);
        hole.add(7, WINDOW, true, 0.1);
        run(&mut hole, |hole| hole.sheet(7).unwrap().time < 0.3);
        // It was moved meanwhile, and called back, and sent again.
        hole.follow(7, [500.0, 200.0, 703.0, 492.0]);
        assert!(hole.turn(7, false));
        run(&mut hole, |hole| hole.sheet(7).unwrap().time > 0.5);
        hole.turn(7, true);
        run(&mut hole, |hole| hole.state(7) == State::Landed);
        assert_eq!(hole.sheet(7).unwrap().place(), [500.0, 200.0, 703.0, 492.0]);
        // By then it is one of those that stand there.
        assert_eq!(hole.desk().last(), Some([500.0, 200.0, 703.0, 492.0]));
        let reach = hole.reach();
        assert!(reach[0] <= 500.0 && reach[2] >= 1203.0);
    }

    #[test]
    fn its_place_is_whole_on_the_output() {
        for window in [
            WINDOW,
            [0.0, 0.0, 1920.0, 1080.0],
            [-300.0, 700.0, 640.0, 480.0],
            [1800.0, -50.0, 400.0, 300.0],
        ] {
            for home in [IRIS, None] {
                let [x, y] = Hole::choose(SIZE, Some(window), None, home);
                assert!(
                    (100.0..=1820.0).contains(&x) && (100.0..=980.0).contains(&y),
                    "{window:?} {x} {y}"
                );
            }
        }
    }

    #[test]
    fn a_second_window_keeps_it_open() {
        let mut hole = Hole::new(SIZE, [300.0, 300.0], None, false);
        hole.add(1, WINDOW, false, 0.0);
        run(&mut hole, |hole| hole.state(1) == State::Eaten);
        for _ in 0..40 {
            hole.step(1.0 / 144.0);
        }
        hole.add(2, WINDOW, false, 0.0);
        run(&mut hole, |hole| hole.state(2) == State::Eaten);
    }
}
