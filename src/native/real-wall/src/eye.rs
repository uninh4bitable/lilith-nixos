//! The eye: a wet ball that turns behind living lids, with a hole in it that swallows what is near.
//!
//! Lengths are units of a 566 x 350 picture. The pattern of the iris, its blood, the dark ring and
//! the skin were measured in the reference video; the stare is that of a painting. `life` decides
//! what the eye does, this file shows it.
//!
//! Two pictures are made once: the ball seen from ahead, and the skin around the lids at rest. A
//! new zoom copies the skin into the characters, moving lids stretch it over them, and a frame
//! looks the ball up for the characters between the lids and for no other.

use crate::glyphs::{LETTERS, RAMP};
use crate::life::{Life, PARTS};
use crate::plan::Rect;
use crate::scene::{Level, STEPS, Tone};

/// Middle of the picture, and of the ball in it.
const MIDDLE: [f32; 2] = [262.0, 162.0];
pub const CENTRE: [f32; 2] = [259.0, 172.0];
/// Radii: the ball, and as the video has them the pupil when it looks ahead, the iris, and the dark
/// ring around it. Here they are smaller, so the lids leave the whole iris bare.
pub const BALL: f32 = 232.0;
const PUPIL: f32 = 42.0;
const IRIS: f32 = 118.0;
const LIMBUS: f32 = 134.0;
const SMALL: f32 = 0.74;
/// The edges of the lids, from the outer corner to the inner one.
const UPPER: [[f32; 2]; 11] = [
    [50.0, 180.0],
    [64.0, 146.0],
    [90.0, 114.0],
    [130.0, 86.0],
    [184.0, 67.0],
    [250.0, 60.0],
    [314.0, 67.0],
    [366.0, 87.0],
    [410.0, 117.0],
    [444.0, 152.0],
    [468.0, 192.0],
];
const LOWER: [[f32; 2]; 11] = [
    [50.0, 180.0],
    [82.0, 203.0],
    [122.0, 229.0],
    [168.0, 254.0],
    [216.0, 271.0],
    [266.0, 277.0],
    [316.0, 272.0],
    [364.0, 257.0],
    [406.0, 235.0],
    [440.0, 212.0],
    [468.0, 192.0],
];

/// The folds of the skin: the way of the crease under each, how high the skin swells above it,
/// and how bright.
const FOLDS: [(&[[f32; 2]], f32, f32); 9] = [
    // Over the lid, and the bone of the brow.
    (
        &[
            [24.0, 176.0],
            [44.0, 134.0],
            [78.0, 97.0],
            [124.0, 68.0],
            [182.0, 48.0],
            [250.0, 41.0],
            [318.0, 48.0],
            [374.0, 70.0],
            [420.0, 102.0],
            [458.0, 140.0],
            [490.0, 188.0],
        ],
        10.0,
        0.72,
    ),
    (
        &[
            [-20.0, 150.0],
            [26.0, 104.0],
            [80.0, 62.0],
            [150.0, 34.0],
            [250.0, 23.0],
            [350.0, 35.0],
            [420.0, 68.0],
            [470.0, 110.0],
            [510.0, 160.0],
            [540.0, 210.0],
        ],
        30.0,
        0.72,
    ),
    // The rim of the lower lid, that catches the light.
    (
        &[
            [70.0, 213.0],
            [116.0, 242.0],
            [164.0, 267.0],
            [214.0, 285.0],
            [266.0, 291.0],
            [318.0, 286.0],
            [368.0, 270.0],
            [412.0, 246.0],
            [452.0, 218.0],
        ],
        7.0,
        1.0,
    ),
    // The cheek, pushed up by a grin that is not seen.
    (
        &[
            [-20.0, 222.0],
            [30.0, 220.0],
            [72.0, 236.0],
            [118.0, 268.0],
            [170.0, 297.0],
            [226.0, 315.0],
            [290.0, 320.0],
            [350.0, 309.0],
            [410.0, 283.0],
            [460.0, 248.0],
            [510.0, 200.0],
        ],
        15.0,
        0.95,
    ),
    (
        &[
            [-20.0, 256.0],
            [24.0, 246.0],
            [66.0, 260.0],
            [112.0, 296.0],
            [162.0, 330.0],
            [220.0, 350.0],
        ],
        21.0,
        0.85,
    ),
    (
        &[
            [-20.0, 302.0],
            [14.0, 284.0],
            [56.0, 296.0],
            [100.0, 332.0],
            [140.0, 360.0],
        ],
        28.0,
        0.75,
    ),
    // The outer corner.
    (&[[-20.0, 196.0], [16.0, 196.0], [52.0, 190.0]], 13.0, 0.8),
    (&[[-20.0, 160.0], [10.0, 170.0], [40.0, 176.0]], 14.0, 0.7),
    // The other end of the grin.
    (
        &[
            [330.0, 350.0],
            [390.0, 322.0],
            [440.0, 288.0],
            [484.0, 246.0],
            [540.0, 196.0],
        ],
        26.0,
        0.7,
    ),
];

/// Colours a character of the eye is printed in: `Ink::tint` knows them by this order.
pub const TINTS: usize = 5;
const PALE: u8 = 0;
const ROSE: u8 = 1;
const PINK: u8 = 2;
const BLOOD: u8 = 3;
const DUSK: u8 = 4;

/// What comes before the characters of a tint; the first set belongs to the other objects.
const fn base(tint: u8) -> Level {
    RAMP.len() as u8 * (tint + 1)
}
/// What comes before the symbols: every letter in every tint.
const TEXT: Level = base(TINTS as u8);
/// Every character there is, the empty one included.
pub const CHARACTERS: usize = TEXT as usize + LETTERS.len() * TINTS + 1;

/// Texels to a side of the ball's picture, and of the skin's far from the eye, which repeats every
/// 512 by 256 units.
const TEXELS: usize = 384;
const SKIN: [usize; 2] = [256, 256];
/// The picture of the skin around the lids: where it starts, units per texel across, and texels.
const FLESH: [f32; 2] = [-60.0, -40.0];
const GRAIN: f32 = 1.5;
const TILES: [usize; 2] = [428, 432];
/// How far from the edge of a lid the skin moves with it, above the eye and below.
const LOOSE: [f32; 2] = [60.0, 70.0];

/// Texels to a side of the scratches, on the same square as the ball.
const SCARS: usize = 128;
/// Length of the line of chances from which every row takes a part of its own.
const SIEVE: usize = 1024;

/// The stream of light that falls into the pupil: steps around it and inwards, both without end.
const STREAM: [usize; 2] = [256, 64];
/// Texels from the middle of the ball's picture to those that lie in the stream.
const IN_STREAM: usize = (IRIS * SMALL / BALL * TEXELS as f32 / 2.0) as usize + 1;
/// The first of them.
const EDGE: usize = TEXELS / 2 - IN_STREAM;

/// Units around the pointer that it presses in, and how deep.
const FINGER: f32 = 40.0;
const DENT: f32 = 0.55;
const TOP: u32 = RAMP.len() as u32 * STEPS as u32;

/// The cells of the output, in the picture's units: the first one's centre and the step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub cols: usize,
    pub rows: usize,
    pub x0: f32,
    pub y0: f32,
    pub dx: f32,
    pub dy: f32,
    /// Printed in an ink darker than its ground: what is dark gets the ink.
    pub negative: bool,
}

/// Pixels per unit on an output, at zoom 1: it fills the width, and on a tall or a very wide output
/// the lids stay in sight.
pub fn scale(width: f64, height: f64) -> f64 {
    (width / 566.0)
        .max(height / 350.0)
        .min(width / 450.0)
        .min(height / 260.0)
}

impl Page {
    /// `cell` is the size of a character, in units.
    pub fn new(cols: usize, rows: usize, cell: [f64; 2], negative: bool) -> Page {
        let start = |k: usize, n: usize| f64::from(MIDDLE[k]) + cell[k] * (0.5 - n as f64 / 2.0);
        Page {
            cols,
            rows,
            x0: start(0, cols) as f32,
            y0: start(1, rows) as f32,
            dx: cell[0] as f32,
            dy: cell[1] as f32,
            negative,
        }
    }
}

/// What moves, in pixels around the middle of an output, at a scale.
pub fn opening(scale: f64) -> Rect {
    let at = |v: f32, k: usize| f64::from(v - MIDDLE[k]) * scale;
    let ys = |edge: &[[f32; 2]]| edge.iter().map(|p| p[1]).collect::<Vec<_>>();
    // With the skin that the lids move.
    let top = ys(&UPPER).into_iter().fold(f32::MAX, f32::min) - LOOSE[0];
    let bottom = ys(&LOWER).into_iter().fold(0.0, f32::max) + LOOSE[1];
    Rect {
        x1: at(UPPER[0][0], 0).floor() as i32,
        y1: at(top, 1).floor() as i32,
        x2: at(UPPER[UPPER.len() - 1][0], 0).ceil() as i32,
        y2: at(bottom, 1).ceil() as i32,
    }
}

/// The place in the picture that is this many units from its middle.
pub fn place(at: [f64; 2]) -> [f64; 2] {
    [0, 1].map(|k| f64::from(MIDDLE[k]) + at[k])
}

/// The middle of the iris in units from the middle of the picture, and its radius, for an eye that
/// looks `at` there.
pub fn iris(at: [f64; 2]) -> [f64; 3] {
    let ball = f64::from(BALL);
    let on = [at[0].sin() * at[1].cos(), at[1].sin()];
    let [x, y] = [0, 1].map(|k| f64::from(CENTRE[k] - MIDDLE[k]) + ball * on[k]);
    [x, y, f64::from(IRIS * SMALL)]
}

/// How far a place in the picture is from the nearer lid at rest, positive between them.
pub fn depth(at: [f64; 2]) -> f64 {
    let [x, y] = at.map(|v| v as f32);
    let sides = (x - UPPER[0][0]).min(UPPER[UPPER.len() - 1][0] - x);
    if sides < 0.0 {
        return f64::from(sides);
    }
    f64::from((y - edge(&UPPER, x)).min(edge(&LOWER, x) - y))
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Height of a lid's edge at `x`: a Catmull-Rom curve through its points.
fn edge(points: &[[f32; 2]], x: f32) -> f32 {
    let last = points.len() - 1;
    let i = (1..last).find(|&i| x < points[i][0]).unwrap_or(last);
    let ([x0, y0], [x1, y1]) = (points[i - 1], points[i]);
    let slope = |a: usize, b: usize| {
        (points[b][1] - points[a][1]) / (points[b][0] - points[a][0]).max(1.0) * (x1 - x0)
    };
    let (m0, m1) = (
        slope(i.saturating_sub(2), i),
        slope(i - 1, (i + 1).min(last)),
    );
    let t = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * y0
        + (t3 - 2.0 * t2 + t) * m0
        + (3.0 * t2 - 2.0 * t3) * y1
        + (t3 - t2) * m1
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

/// Smooth noise, 0 to 1, that repeats after `wrap` steps, which are powers of two.
fn noise(x: f32, y: f32, wrap: [i32; 2]) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let [a, b] = [x - i, y - j].map(|t| t * t * (3.0 - 2.0 * t));
    let (i, j) = (i as i32, j as i32);
    let at = |i: i32, j: i32| hash(i & (wrap[0] - 1), j & (wrap[1] - 1));
    let row = |j| at(i, j) * (1.0 - a) + at(i + 1, j) * a;
    row(j) * (1.0 - b) + row(j + 1) * b
}

/// Noise at several sizes at once.
fn cloud(x: f32, y: f32, octaves: u32, wrap: [i32; 2]) -> f32 {
    let (mut sum, mut all, mut weight, mut size) = (0.0, 0.0, 1.0, 1);
    for _ in 0..octaves {
        let wrap = wrap.map(|w| w * size);
        sum += weight * noise(x * size as f32, y * size as f32, wrap);
        all += weight;
        weight *= 0.5;
        size *= 2;
    }
    sum / all
}

const FREE: [i32; 2] = [1 << 12; 2];

/// Brightness, 0 to 1, and tint of the ball at a place on it, seen from ahead: units from the
/// middle of the pupil.
fn ball(x: f32, y: f32) -> (f32, u8) {
    let (x, y) = (x / SMALL, y / SMALL);
    let rho = x.hypot(y);
    // A grain finer than a character blends one tint into the next.
    let grain = hash((x * 4.0) as i32 + 9000, (y * 4.0) as i32 + 9000) - 0.5;
    if rho < IRIS {
        let (cos, sin) = (x / rho.max(1.0), y / rho.max(1.0));
        let t = (rho - PUPIL) / (IRIS - PUPIL);
        let bright = smooth(-0.03, 0.02, t) * smooth(1.0, 0.94, t);
        let turn = |deg: f32| {
            let (s, c) = deg.to_radians().sin_cos();
            (cos * c + sin * s).clamp(-1.0, 1.0).acos().to_degrees()
        };
        let lobe = |deg: f32, wide: f32| (-(turn(deg) / wide).powi(2)).exp();
        // The blood around the pupil, with its run to the bottom.
        let rim = cloud(cos * 3.0 + 50.0, sin * 3.0 + 50.0, 3, FREE);
        let run = 0.02
            + 0.30 * rim
            + 0.34 * lobe(74.0, 16.0)
            + 0.09 * lobe(125.0, 35.0)
            + 0.08 * lobe(-35.0, 25.0);
        let spot = |at: [f32; 2], size: [f32; 2], deg: f32| {
            let (s, c) = deg.to_radians().sin_cos();
            let (dx, dy) = (x - at[0], y - at[1]);
            ((dx * c + dy * s) / size[0]).hypot((dy * c - dx * s) / size[1])
        };
        let ragged = cloud(x / 7.0 + 80.0, y / 5.0 + 80.0, 2, FREE) - 0.5;
        let spots = spot([72.0, 20.0], [25.0, 8.0], 16.0)
            .min(spot([-73.0, 3.0], [8.0, 5.0], 20.0))
            .min(spot([-26.0, 76.0], [7.0, 5.0], 0.0))
            .min(spot([24.0, 76.0], [6.0, 16.0], -8.0));
        if t < run + 0.12 * ragged + 0.06 * grain || spots + 0.9 * ragged < 0.85 {
            return (bright * (0.92 + 0.3 * ragged + 0.2 * grain), BLOOD);
        }
        let fibre = noise(cos * 34.0 + 200.0, sin * 34.0 + 200.0 + t * 1.5, FREE);
        let fine = noise(x * 0.9 + 300.0, y * 0.9 + 300.0, FREE);
        let light = 0.40 + 0.46 * fibre + 0.24 * fine - 0.12 * t;
        let warm = cloud(x / 22.0 + 20.0, y / 22.0 + 20.0, 2, FREE) + 0.3 * grain;
        return (bright * light, if warm > 0.78 { ROSE } else { PALE });
    }
    let bright = smooth(LIMBUS - 3.0, LIMBUS + 2.0, rho);
    let blotch = cloud(x / 34.0 + 10.0, y / 26.0 + 40.0, 4, FREE) - 0.5;
    let vein = (cloud(x / 30.0 + 70.0, y / 22.0 + 15.0, 3, FREE) - 0.5).abs();
    // It reddens towards the inner corner.
    let inner = 0.35 + 0.65 * smooth(-0.4, 0.7, x / rho);
    let red = 0.12 + inner * smooth(LIMBUS + 30.0, 280.0, rho) + 1.6 * blotch + 0.45 * grain;
    let tint = match red {
        _ if vein < 0.012 => BLOOD,
        r if r < 0.12 => PALE,
        r if r < 0.38 => ROSE,
        r if r < 0.66 => PINK,
        _ => BLOOD,
    };
    let light = 0.88 - 0.25 * smooth(LIMBUS, 215.0, rho) - 0.6 * blotch.max(0.0);
    (bright * light, tint)
}

/// Brightness of the skin away from the lids, in its texture.
fn skin(x: usize, y: usize) -> f32 {
    let (x, y) = (2.0 * x as f32, y as f32);
    let streaks = cloud(x / 32.0, y / 8.0, 4, [16, 32]);
    let patches = cloud(x / 128.0, y / 32.0, 2, [4, 8]);
    0.75 * smooth(0.47, 0.80, 0.62 * streaks + 0.45 * patches)
}

/// A column of the skin's picture.
struct Column {
    x: f32,
    upper: f32,
    lower: f32,
    /// How far it is from the lids' corners, outside them.
    beyond: f32,
    /// Of each fold: its crease, the inverse of its height, and its light.
    folds: Vec<[f32; 3]>,
    glow: f32,
    texel: usize,
}

impl Column {
    fn new(x: f32) -> Column {
        let (left, right) = (UPPER[0][0], UPPER[UPPER.len() - 1][0]);
        let folds = FOLDS
            .iter()
            .filter(|(way, ..)| (way[0][0]..way[way.len() - 1][0]).contains(&x))
            .map(|&(way, high, light)| {
                let (from, to) = (way[0][0], way[way.len() - 1][0]);
                let ends = smooth(from, from + 40.0, x) * smooth(to, to - 70.0, x);
                let y = edge(way, x);
                let slope = edge(way, x + 1.0) - y;
                let high = high * (0.35 + 0.65 * ends) * slope.hypot(1.0);
                [y, 1.0 / high, light * ends]
            })
            .collect();
        Column {
            x,
            upper: edge(&UPPER, x),
            lower: edge(&LOWER, x),
            beyond: (left - x).max(x - right).max(0.0),
            folds,
            glow: (-((x - 430.0) / 80.0).powi(2)).exp(),
            texel: across_skin(x),
        }
    }

    /// The character of the skin at a height, outside the lids at rest.
    fn flesh(&self, y: f32, far: &[u8], negative: bool) -> Level {
        let (above, below) = (self.upper - y, y - self.lower);
        let away = match self.beyond {
            0.0 => above.max(below),
            beyond => beyond.hypot(above.max(below).max(0.0)),
        };
        let skin = f32::from(far[down_skin(y) + self.texel]) / 255.0;
        let glow = (-((y - 64.0) / 30.0).powi(2)).exp() * self.glow;
        let mut light = skin * smooth(16.0, 62.0, away) * (0.75 + 0.5 * glow);
        let mut tint = DUSK;
        let mut swell = 0.0f32;
        for (k, &[crease, high, bright]) in self.folds.iter().enumerate() {
            // Up from the crease: dark, at once bright, and fading.
            let up = (crease - y) * high;
            if (0.0..1.7).contains(&up) {
                // The strokes of the brush go along the fold.
                let brush = noise(self.x / 30.0, 5.0 * up + 9.0 * k as f32, FREE);
                let part = smooth(0.0, 0.25, up) * (1.0 - smooth(0.35, 1.7, up));
                swell = swell.max(bright * part * (0.45 + 0.8 * brush));
            }
        }
        // It sinks into the dark away from the eye.
        swell *= 1.0 - 0.72 * smooth(24.0, 120.0, away);
        if swell > light {
            light = swell;
            tint = match swell {
                s if s > 0.68 => ROSE,
                s if s > 0.48 => PINK,
                _ => DUSK,
            };
        }
        // The lids themselves: thin skin over the ball, with blood in it, and a wet rim below.
        let ends = smooth(0.0, 60.0, self.x - UPPER[0][0]) * smooth(468.0, 400.0, self.x);
        let vein = (cloud(self.x / 21.0 + 7.0, y / 9.0 + 31.0, 3, FREE) - 0.5).abs();
        let pore = noise(self.x / 5.0, y / 1.7, FREE);
        let lid = smooth(1.0, 4.5, above) * smooth(16.0, 9.0, above) * ends;
        if lid * (0.26 + 0.42 * pore) > light {
            light = lid * (0.26 + 0.42 * pore);
            (light, tint) = if vein < 0.03 {
                (light + 0.25 * lid, BLOOD)
            } else {
                (light, DUSK)
            };
        }
        let rim = smooth(0.0, 1.0, below) * smooth(5.0, 3.0, below) * ends;
        if rim * (0.35 + 0.5 * pore) > light {
            (light, tint) = (
                rim * (0.35 + 0.5 * pore),
                if pore > 0.62 { ROSE } else { BLOOD },
            );
        }
        if negative {
            let shadow = 0.95 * (1.0 - smooth(2.0, 44.0, away));
            if shadow > light {
                (light, tint) = (shadow, PALE);
            }
        }
        let shown = (light.min(1.0) * TOP as f32) as Tone / STEPS;
        if shown == 0 { 0 } else { base(tint) + shown }
    }
}

/// Threads of light, long in the way they fall.
fn stream() -> Vec<u8> {
    (0..STREAM[0] * STREAM[1])
        .map(|i| [i % STREAM[0], i / STREAM[0]].map(|v| v as f32))
        .map(|[around, inwards]| {
            let thread = noise(around / 4.0, inwards / 16.0, [64, 4]);
            let clot = noise(around / 16.0 + 5.0, inwards / 8.0 + 3.0, [16, 8]);
            (255.0 * smooth(0.22, 0.86, 0.62 * thread + 0.38 * clot)) as u8
        })
        .collect()
}

fn course() -> Vec<u16> {
    let side = 2 * IN_STREAM;
    let place = |i: usize| (i as f32 + 0.5 - IN_STREAM as f32) / IN_STREAM as f32;
    (0..side * side)
        .map(|i| (place(i % side), place(i / side)))
        .map(|(x, y)| {
            // The nearer, the faster it seems to go, and the more it is wound around the pupil.
            let near = -(x.hypot(y).clamp(0.2, 1.0)).ln();
            let around = y.atan2(x) / std::f32::consts::TAU + 0.42 * near;
            let around = (around.rem_euclid(1.0) * STREAM[0] as f32) as usize % STREAM[0];
            let inwards = (near * 22.0) as usize % STREAM[1];
            // It falls: what is farther out comes later.
            ((STREAM[1] - 1 - inwards) * STREAM[0] + around) as u16
        })
        .collect()
}

fn across_skin(x: f32) -> usize {
    ((x.floor() as i32 + 64) >> 1) as usize & (SKIN[0] - 1)
}

fn down_skin(y: f32) -> usize {
    (y.floor() as i32 & (SKIN[1] as i32 - 1)) as usize * SKIN[0]
}

/// What the eye has to say, in symbols as small as the characters and in the ink of their place, so
/// that it is read without being seen. It goes around the pupil and falls in; with every beat of
/// the heart one word of it lights up.
const SAYS: &[u8] = b"THE DARK LOOKS BACK";
/// Units from letter to letter.
const PACE: f32 = 5.6;
/// And what the skin says, where it is dense enough to hide it: from here on, one row each.
const WHISPERS: [([f32; 2], &[u8]); 2] = [
    ([416.0, 56.0], b"COME CLOSER"),
    ([418.0, 312.0], b"LET ME IN"),
];

/// Prints the symbol of a letter in place of a character: in its ink, or lit up.
fn whisper(letter: u8, level: &mut Level, bright: bool) {
    let ramp = RAMP.len() as u8;
    let Some(letter) = LETTERS.iter().position(|&l| l == letter) else {
        return;
    };
    // Not where the character is so faint that a symbol would be the only thing there.
    if (ramp..TEXT).contains(&level.wrapping_sub(1)) && (*level - 1) % ramp > 2 {
        let own = (*level - 1) / ramp - 1;
        let tint = match own {
            BLOOD if bright => PALE,
            _ if bright => BLOOD,
            own => own,
        };
        *level = TEXT + 1 + (letter * TINTS) as Level + tint;
    }
}

pub struct Eye {
    /// The ball: brightness, and what comes before the characters of its tint.
    ball: Vec<[u8; 2]>,
    /// Brightness of the skin far away, and the characters of the skin around the lids at rest.
    far: Vec<u8>,
    flesh: Vec<Level>,
    /// The iris in it as it was drawn, row by row: the ball has it with the light that falls.
    iris: Vec<[u8; 2]>,
    /// That light, which place of it each texel of the iris shows, and how far it has fallen.
    stream: Vec<u8>,
    course: Vec<u16>,
    fallen: Option<usize>,
    /// Chances, by character.
    sieve: Vec<f32>,
    scars: Vec<u8>,
    /// Whether there is any, and what is left of a step of their healing.
    scarred: bool,
    healing: f64,
    page: Option<Page>,
    /// The lids as they are shown, and the light under them that the iris pushes up.
    lids: [f32; 2],
    ridge: f32,
    /// By column between the corners: the edges of the lids, at rest and now.
    first: usize,
    rest: Vec<[f32; 2]>,
    upper: Vec<f32>,
    lower: Vec<f32>,
    sides: Vec<f32>,
    /// How the skin hangs on them, a list for each: where it stays, above and below, how much of
    /// the skin at rest a unit there shows, how much of the iris is under the upper one, and the
    /// column in the picture of the skin.
    hang: [Vec<f32>; 5],
    tiles: Vec<u32>,
    /// Columns between the lids, by row.
    spans: Vec<(usize, usize)>,
    /// Memory for a row: texels, what is there, their light, the light that falls in, that on the water, tones
    /// and tints.
    texels: Vec<u32>,
    found: Vec<[u8; 2]>,
    lights: Vec<f32>,
    open: Vec<f32>,
    gloss: Vec<f32>,
    tones: Vec<Tone>,
    bases: Vec<Level>,
}

impl Eye {
    pub fn new() -> Eye {
        let place = |i: usize| (i as f32 + 0.5) / TEXELS as f32 * 2.0 * BALL - BALL;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let ball: Vec<[u8; 2]> = (0..TEXELS * TEXELS)
            .map(|i| (place(i % TEXELS), place(i / TEXELS)))
            .map(|(x, y)| {
                if x.hypot(y) < BALL {
                    ball(x, y)
                } else {
                    (0.0, PALE)
                }
            })
            .map(|(light, tint)| [byte(light), base(tint)])
            .collect();
        Eye {
            iris: (EDGE..EDGE + 2 * IN_STREAM)
                .flat_map(|row| &ball[row * TEXELS + EDGE..][..2 * IN_STREAM])
                .copied()
                .collect(),
            ball,
            far: (0..SKIN[0] * SKIN[1])
                .map(|i| byte(skin(i % SKIN[0], i / SKIN[0])))
                .collect(),
            flesh: Vec::new(),
            stream: stream(),
            course: course(),
            fallen: None,
            sieve: Vec::new(),
            scars: vec![0; SCARS * SCARS],
            scarred: false,
            healing: 0.0,
            page: None,
            lids: [0.0; 2],
            ridge: 0.0,
            first: 0,
            rest: Vec::new(),
            upper: Vec::new(),
            lower: Vec::new(),
            sides: Vec::new(),
            spans: Vec::new(),
            texels: Vec::new(),
            found: Vec::new(),
            lights: Vec::new(),
            hang: Default::default(),
            tiles: Vec::new(),
            open: Vec::new(),
            gloss: Vec::new(),
            tones: Vec::new(),
            bases: Vec::new(),
        }
    }

    /// Makes the picture of the skin.
    fn grow(&mut self, negative: bool) {
        self.flesh.clear();
        self.flesh.resize(TILES[0] * TILES[1], 0);
        for i in 0..TILES[0] {
            let column = Column::new(FLESH[0] + (i as f32 + 0.5) * GRAIN);
            for j in 0..TILES[1] {
                let y = FLESH[1] + j as f32 + 0.5;
                self.flesh[j * TILES[0] + i] = column.flesh(y, &self.far, negative);
            }
        }
    }

    /// Takes the ways of the pointer as scratches, and lets them heal.
    pub fn feel(&mut self, life: &mut Life) {
        self.healing += 255.0 * std::mem::take(&mut life.healed);
        let healed = self.healing.min(255.0) as u8;
        self.healing = if self.scarred {
            self.healing - f64::from(healed)
        } else {
            0.0
        };
        if self.scarred && healed > 0 {
            let mut left = 0;
            for scar in &mut self.scars {
                *scar = scar.saturating_sub(healed);
                left |= *scar;
            }
            self.scarred = left > 0;
        }
        if life.strokes.is_empty() {
            return;
        }
        let ([sa, ca], [sb, cb]) = (sin_cos(life.at[0]), sin_cos(life.at[1]));
        for [from, to] in life.strokes.drain(..) {
            let way = (to[0] - from[0]).hypot(to[1] - from[1]);
            // What is slow only strokes it; and no more than a scratch across the whole ball.
            let deep = (way * 9.0).min(150.0) as f32;
            let steps = (way / 3.0).ceil().clamp(1.0, 160.0) as usize;
            for step in 1..=steps {
                let part = step as f64 / steps as f64;
                let at = [0, 1].map(|k| from[k] + (to[k] - from[k]) * part);
                if depth(at) < 0.0 {
                    continue;
                }
                let [x, y] = [0, 1].map(|k| (at[k] as f32 - CENTRE[k]) / BALL);
                let z = (1.0 - x * x - y * y).max(0.0).sqrt();
                let (u, v) = (x * ca - z * sa, y * cb - (x * sa + z * ca) * sb);
                let [i, j] = [u, v].map(|v| ((v + 1.0) * SCARS as f32 / 2.0) as usize);
                for (dj, di) in (0..9).map(|k| (k / 3, k % 3)) {
                    let at = (j + dj).saturating_sub(1) * SCARS + (i + di).saturating_sub(1);
                    if let Some(scar) = self.scars.get_mut(at) {
                        let soft = [0.4, 1.0, 0.4][di] * [0.4, 1.0, 0.4][dj];
                        *scar = scar.saturating_add((deep * soft) as u8);
                    }
                }
            }
            self.scarred = true;
        }
    }

    /// Prints the eye as it is now.
    pub fn draw(&mut self, page: &Page, life: &Life, slack: Tone, levels: &mut [Level]) {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY: the CPU has both features, checked just above.
            return unsafe { self.draw_wide(page, life, slack, levels) };
        }
        self.draw_cells(page, life, slack, levels);
    }

    /// The same code, compiled for eight lanes at a time.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    fn draw_wide(&mut self, page: &Page, life: &Life, slack: Tone, levels: &mut [Level]) {
        self.draw_cells(page, life, slack, levels);
    }

    #[inline(always)]
    fn draw_cells(&mut self, page: &Page, life: &Life, slack: Tone, levels: &mut [Level]) {
        let lids = life.lids.map(|lid| lid as f32);
        let ridge = CENTRE[0] + BALL * (life.at[0].sin() * life.at[1].cos()) as f32;
        let new = self.page != Some(*page);
        if new {
            if self.flesh.is_empty() || self.page.is_some_and(|p| p.negative != page.negative) {
                self.grow(page.negative);
            }
            self.page = Some(*page);
            self.lay(page, levels);
        }
        // Half a character of the widest gap, or the last bit of the way.
        let off = (lids[0] - self.lids[0])
            .abs()
            .max((lids[1] - self.lids[1]).abs());
        let near = 0.3 * page.dy / 217.0;
        if new
            || off > near
            || (ridge - self.ridge).abs() > 6.0
            || (slack == 0 && (off > 0.0 || ridge != self.ridge))
        {
            (self.lids, self.ridge) = (lids, ridge);
            self.close(page, levels);
        }
        if self.fallen != Some(life.fallen()) {
            self.fallen = Some(life.fallen());
            self.fall(life.fallen());
        }
        if life.slit > 0.0 {
            self.turn::<true>(page, life, slack, levels);
        } else {
            self.turn::<false>(page, life, slack, levels);
        }
        self.say(page, life, levels);
    }

    /// Lets the light on the iris fall this many parts of a step.
    #[inline(always)]
    fn fall(&mut self, parts: usize) {
        // It drifts around as it does.
        let after = |steps: usize| steps * STREAM[0] + steps * 2 / 5;
        let (fallen, next) = (after(parts / PARTS), after(parts / PARTS + 1));
        let part = (parts % PARTS) as u32;
        let side = 2 * IN_STREAM;
        let rows = self
            .iris
            .chunks_exact(side)
            .zip(self.course.chunks_exact(side));
        for (row, (iris, course)) in rows.enumerate() {
            let shown = &mut self.ball[(EDGE + row) * TEXELS + EDGE..][..side];
            for ((shown, &[light, own]), &place) in shown.iter_mut().zip(iris).zip(course) {
                let place = usize::from(place);
                let [thread, coming] = [fallen, next]
                    .map(|to| u32::from(self.stream[(place + to) % (STREAM[0] * STREAM[1])]));
                let thread = (thread * (PARTS as u32 - part) + coming * part) / PARTS as u32;
                // How near the pupil, 0 to about 25.
                let near = STREAM[1] - 1 - place / STREAM[0];
                let light = u32::from(light);
                *shown = if own == base(BLOOD) {
                    [
                        (light * (154 + thread * 148 / 255) / 256).min(255) as u8,
                        own,
                    ]
                } else if light == 0 {
                    [0, own]
                } else {
                    let light = (light * (179 + thread * 97 / 255) / 256).min(255) as u8;
                    // Blood runs down the iris into it, in threads that thicken as they fall.
                    if thread as usize * 10 + 46 * near > 2474 {
                        [light.max(150), base(BLOOD)]
                    } else {
                        [light, own]
                    }
                };
            }
        }
    }

    /// The skin at rest, with its words.
    #[inline(always)]
    fn lay(&mut self, page: &Page, levels: &mut [Level]) {
        let xs = || (0..page.cols).map(|col| page.x0 + page.dx * col as f32);
        let columns: Vec<(usize, usize)> = xs()
            .map(|x| (((x - FLESH[0]) / GRAIN).max(-1.0) as usize, across_skin(x)))
            .collect();
        for (row, levels) in levels.chunks_exact_mut(page.cols).enumerate() {
            let y = page.y0 + page.dy * row as f32;
            let far = &self.far[down_skin(y)..][..SKIN[0]];
            let tile = (y - FLESH[1]).floor();
            let flesh = (0.0..TILES[1] as f32)
                .contains(&tile)
                .then(|| &self.flesh[tile as usize * TILES[0]..][..TILES[0]]);
            for (level, (&(col, texel), x)) in levels.iter_mut().zip(columns.iter().zip(xs())) {
                *level = match flesh.and_then(|flesh| flesh.get(col)) {
                    Some(&level) if x >= FLESH[0] => level,
                    _ => match (u32::from(far[texel]) * 3 / 4 * TOP / 255) as Tone / STEPS {
                        0 => 0,
                        shown => base(DUSK) + shown,
                    },
                };
            }
        }
        for ([x, y], text) in WHISPERS {
            let col = ((x - page.x0) / page.dx).round() as i32;
            let row = ((y - page.y0) / page.dy).round() as i32;
            for (col, &letter) in (col..).zip(text) {
                if (0..page.cols as i32).contains(&col) && (0..page.rows as i32).contains(&row) {
                    whisper(
                        letter,
                        &mut levels[row as usize * page.cols + col as usize],
                        false,
                    );
                }
            }
        }
        let (left, right) = (UPPER[0][0], UPPER[UPPER.len() - 1][0]);
        self.first = xs().take_while(|&x| x <= left).count();
        let within = || xs().filter(|x| (left..right).contains(x) && *x > left);
        self.rest = within()
            .map(|x| [edge(&UPPER, x), edge(&LOWER, x)])
            .collect();
        self.tiles = within().map(|x| ((x - FLESH[0]) / GRAIN) as u32).collect();
        self.sides = within()
            .map(|x| smooth(left, left + 62.0, x) * smooth(right, right - 80.0, x))
            .collect();
        let lists = [&mut self.upper, &mut self.lower, &mut self.open];
        let lists = lists.into_iter().chain([&mut self.gloss, &mut self.lights]);
        for row in lists.chain(&mut self.hang) {
            row.clear();
            row.resize(self.rest.len(), 0.0);
        }
        self.sieve = (0..(SIEVE + page.cols) as i32)
            .map(|i| hash(i, 77))
            .collect();
        self.texels.resize(page.cols, 0);
        self.found.resize(page.cols, [0; 2]);
        self.tones.resize(page.cols, 0);
        self.bases.resize(page.cols, 0);
    }

    /// Moves the lids to where they are now, and stretches the skin that hangs on them.
    #[inline(always)]
    fn close(&mut self, page: &Page, levels: &mut [Level]) {
        let ramp = RAMP.len() as u8;
        let mut ends = [f32::MAX, 0.0f32];
        for (i, &[top, bottom]) in self.rest.iter().enumerate() {
            let x = page.x0 + page.dx * (self.first + i) as f32;
            let gap = bottom - top;
            let upper = top + self.lids[0] * 0.88 * gap;
            let lower = (bottom - self.lids[1] * gap).max(upper);
            (self.upper[i], self.lower[i]) = (upper, lower);
            let still = [top - LOOSE[0], bottom + LOOSE[1]];
            ends = [ends[0].min(still[0]), ends[1].max(still[1])];
            let scale = [LOOSE[0] / (upper - still[0]), LOOSE[1] / (still[1] - lower)];
            let bump = 4.9 * (-((x - self.ridge) / 62.0).powi(2)).exp();
            let hang = [still[0], still[1], scale[0], scale[1], bump];
            for (list, value) in self.hang.iter_mut().zip(hang) {
                list[i] = value;
            }
        }
        let row_of = |y: f32| {
            ((y - page.y0) / page.dy)
                .ceil()
                .clamp(0.0, page.rows as f32) as usize
        };
        self.spans.clear();
        self.spans.resize(page.rows, (0, 0));
        let n = self.rest.len();
        for row in row_of(ends[0])..row_of(ends[1]) {
            let y = page.y0 + page.dy * row as f32;
            let (upper, lower) = (&self.upper[..n], &self.lower[..n]);
            let (texels, lights) = (&mut self.texels[..n], &mut self.lights[..n]);
            let [brow, cheek, over, under, bump] = &self.hang;
            let (brow, cheek, bump) = (&brow[..n], &cheek[..n], &bump[..n]);
            let (over, under, tiles) = (&over[..n], &under[..n], &self.tiles[..n]);
            for i in 0..n {
                let above = y < upper[i];
                let high = brow[i] + (y - brow[i]) * over[i];
                let low = cheek[i] + (y - cheek[i]) * under[i];
                let line = if above { high } else { low } - FLESH[1];
                let line = line.clamp(0.0, (TILES[1] - 1) as f32);
                // SAFETY: just clamped, and not NaN: the lids never reach where the skin stays.
                let line = unsafe { line.to_int_unchecked::<i32>() } as u32;
                let skin = (above & (y >= brow[i])) | ((y >= lower[i]) & (y < cheek[i]));
                let texel = line * TILES[0] as u32 + tiles[i];
                texels[i] = if skin { texel } else { u32::MAX };
                // The iris lifts the lid that lies on it, and the lid shines there.
                let near = ((26.0 - (upper[i] - y)) * (1.0 / 20.0)).clamp(0.0, 1.0);
                let lift = bump[i] * near * near * (3.0 - 2.0 * near);
                lights[i] = if above { lift } else { 0.0 };
            }
            let levels = &mut levels[row * page.cols + self.first..][..n];
            for ((level, &texel), &lift) in levels.iter_mut().zip(&*texels).zip(&*lights) {
                let Some(&skin) = self.flesh.get(texel as usize) else {
                    continue;
                };
                *level = skin;
                if lift >= 1.0 && skin > 0 {
                    let own = (skin - 1) % ramp;
                    *level = skin - own + (own + lift as u8).min(ramp - 1);
                }
            }
            let open = |i: &usize| y >= upper[*i] && y < lower[*i];
            if let Some(from) = (0..n).find(open) {
                self.spans[row] = (from, (0..n).rfind(open).map_or(from, |to| to + 1));
            }
        }
    }

    /// The ball between the lids.
    #[inline(always)]
    fn turn<const SLIT: bool>(
        &mut self,
        page: &Page,
        life: &Life,
        slack: Tone,
        levels: &mut [Level],
    ) {
        let ([sa, ca], [sb, cb]) = (sin_cos(life.at[0]), sin_cos(life.at[1]));
        // Images in the picture of the ball's own right and down, and where it looks.
        let right = [ca, 0.0, -sa];
        let down = [-sa * sb, cb, -ca * sb];
        let ahead = [sa * cb, sb, ca * cb];
        let rim = IRIS * SMALL / BALL;
        let drawn = PUPIL * SMALL / BALL;
        let hole = drawn * life.hole as f32 * (1.0 + 0.045 * life.pulse as f32);
        // The iris stretches between the pupil and its own edge, which stays.
        let stretch = (rim - drawn) / (rim - hole);
        let per = TEXELS as f32 / 2.0;
        let (dx, x0) = (page.dx / BALL, (page.x0 - CENTRE[0]) / BALL);

        // The finger, and which way it lies from the pupil, which bulges towards it.
        let finger = [0, 1].map(|k| (life.touch[k] as f32 - CENTRE[k]) / BALL);
        let press = life.press as f32 * DENT;
        let wide = (BALL / FINGER).powi(2);
        let reach = {
            let [x, y] = finger;
            let z = (1.0 - x * x - y * y).max(0.0).sqrt();
            let (u, v) = (x * ca - z * sa, y * cb - (x * sa + z * ca) * sb);
            let far = u.hypot(v).max(0.03);
            [u / far, v / far].map(|part| part * (far / hole).min(1.0))
        };
        let greed = 0.42 * hole * life.greed as f32;
        // As a slit it is an ellipse, long that way and narrow across.
        let slit = life.slit as f32;
        let (across, along) = (1.0 - 0.80 * slit, 1.0 + 1.5 * slit);
        let thin = 1.0 - (across / along).powi(2);
        let (point, lead) = (life.toward as f32).sin_cos();

        let glow = 1.0 + 0.16 * life.pulse as f32;
        // The wet: a window that does not turn with the ball, but slides over it.
        let lamp = [-0.215 + 0.45 * ahead[0], -0.215 + 0.45 * ahead[1]];

        for (row, &(from, to)) in self.spans.iter().enumerate() {
            if from >= to {
                continue;
            }
            let n = to - from;
            let line = page.y0 + page.dy * row as f32;
            let y0 = (line - CENTRE[1]) / BALL;
            let first = self.first + from;
            let x0 = x0 + dx * first as f32;
            let (texels, open) = (&mut self.texels[..n], &mut self.open[..n]);
            let gloss = &mut self.gloss[..n];
            let (upper, lower) = (&self.upper[from..to], &self.lower[from..to]);
            let sides = &self.sides[from..to];
            for i in 0..n {
                // Counted in 32 bits, which the CPU turns into floats eight at a time.
                let x = x0 + dx * i as i32 as f32;
                // A finger in the wet: what is under it is seen smaller, and lit from one side.
                let (fx, fy) = (x - finger[0], y0 - finger[1]);
                let near = (1.0 - (fx * fx + fy * fy) * wide).max(0.0);
                let dent = press * near * near;
                let slope = (fx + fy) * dent * near * 34.0;
                let (x, y) = (x + fx * dent * 1.6, y0 + fy * dent * 1.6);

                let z = (1.0 - x * x - y * y).max(0.0).sqrt();
                let u = x * right[0] + z * right[2];
                let v = x * down[0] + y * down[1] + z * down[2];
                let rho = (u * u + v * v).sqrt().max(1e-3);
                // The hole bulges towards the finger, and the iris gives way.
                let toward = ((u * reach[0] + v * reach[1]) / rho).max(0.0);
                let mut bulge = greed * toward * toward;
                if SLIT {
                    let long = (u * lead + v * point) / rho;
                    bulge += hole * (across / (1.0 - thin * long * long).sqrt() - 1.0);
                }
                let bulge = bulge * (1.0 - rho / rim).max(0.0);
                let iris = rim + (rho - bulge - rim) * stretch;
                let iris = if iris < drawn { 0.0 } else { iris };
                let part = if rho < rim { iris / rho } else { 1.0 };
                let col = ((u * part + 1.0) * per).clamp(0.0, (TEXELS - 1) as f32);
                let down_to = ((v * part + 1.0) * per).clamp(0.0, (TEXELS - 1) as f32);
                // SAFETY: both were clamped to the texture and are not NaN: no root of less than 0.
                texels[i] = unsafe {
                    down_to.to_int_unchecked::<i32>() as u32 * TEXELS as u32
                        + col.to_int_unchecked::<i32>() as u32
                };

                let high = ((line - upper[i]) * (1.0 / 22.0)).clamp(0.0, 1.0);
                let low = ((lower[i] - line) * (1.0 / 9.0)).clamp(0.0, 1.0);
                let shade = high * high * (3.0 - 2.0 * high) * low * low * (3.0 - 2.0 * low);
                let shade = shade * sides[i];
                open[i] = shade * (1.0 + slope).max(0.1);
                // Bent along the edge of the iris; and nothing shines on the hole.
                let (px, py) = (x - lamp[0], y - lamp[1]);
                let along = (px - py) * 0.707;
                let across = (px + py) * 0.707 - 1.5 * along * along;
                let far = 1.0 - along * along * 110.0 - across * across * 1300.0;
                let wet = if iris > 0.0 { far.max(0.0) } else { 0.0 };
                gloss[i] = wet * shade;
            }

            let tones = &mut self.tones[..n];
            let bases = &mut self.bases[..n];
            let lights = &mut self.lights[..n];
            let found = &mut self.found[..n];
            for (found, &texel) in found.iter_mut().zip(&*texels) {
                *found = self.ball[texel as usize];
            }
            for ((light, tint), &[shown, own]) in lights.iter_mut().zip(&mut *bases).zip(&*found) {
                (*light, *tint) = (f32::from(shown), own);
            }
            if self.scarred {
                let sieve = &self.sieve[row * 389 % SIEVE..][..n];
                for i in 0..n {
                    let (line, col) = (texels[i] as usize / TEXELS, texels[i] as usize % TEXELS);
                    let sore = self.scars[line * SCARS / TEXELS * SCARS + col * SCARS / TEXELS];
                    let sore = f32::from(sore);
                    if lights[i] > 20.0 && sore > 8.0 + 60.0 * sieve[i] {
                        let redder = base(ROSE) + RAMP.len() as u8 * (sore / 44.0) as u8;
                        bases[i] = bases[i].max(redder.min(base(BLOOD)));
                        lights[i] += 0.35 * sore;
                    }
                }
            }
            for i in 0..n {
                let blood = if bases[i] == base(BLOOD) { glow } else { 1.0 };
                let wet = if gloss[i] > 0.3 {
                    190.0 * gloss[i]
                } else {
                    0.0
                };
                let light = ((lights[i] * blood + wet) * open[i]).clamp(0.0, 255.0);
                // SAFETY: just clamped, and not NaN: nothing above is divided by 0.
                tones[i] = unsafe { light.to_int_unchecked::<i32>() } as Tone;
                bases[i] = if gloss[i] > 0.3 { base(PALE) } else { bases[i] };
            }
            if page.negative {
                for (tone, tint) in tones.iter_mut().zip(&mut *bases) {
                    // Blood keeps its own colour where there is light to see it by.
                    let blood = (*tint == base(BLOOD)) & (*tone > 40);
                    let shown = if blood {
                        150
                    } else {
                        255u32.saturating_sub(u32::from(*tone) * 5 / 4)
                    };
                    *tint = if blood { *tint } else { base(PALE) };
                    *tone = shown as Tone;
                }
            }
            for tone in tones.iter_mut() {
                *tone = (u32::from(*tone) * (TOP - 1) / 255) as Tone;
            }
            let start = row * page.cols + first;
            settle(tones, bases, &mut levels[start..start + to - from], slack);
        }
    }

    /// What the eye says, on its way around the pupil and into it.
    fn say(&self, page: &Page, life: &Life, levels: &mut [Level]) {
        let ([sa, ca], [sb, cb]) = (sin_cos(life.at[0]), sin_cos(life.at[1]));
        let hole = PUPIL * SMALL / BALL * life.hole as f32;
        let rim = 0.95 * IRIS * SMALL / BALL;
        // Around in some two minutes, and from the rim to the hole in eight.
        let flow = life.flow as f32;
        let ring = rim - (rim - hole) * (flow / 64.0 + 0.2).fract();
        let mut angle = -2.5 - std::f32::consts::TAU * flow / 16.0;
        let words = 1 + SAYS.iter().filter(|&&letter| letter == b' ').count();
        let lit = life.beat as usize % words;
        let mut word = 0;
        for (i, &letter) in SAYS.iter().enumerate() {
            // The end of it is nearer than the beginning, and goes first.
            let rho = ring - 0.0016 * i as f32;
            angle += PACE / BALL / rho.max(hole);
            word += usize::from(letter == b' ');
            if letter == b' ' || rho < hole {
                continue;
            }
            let (sin, cos) = angle.sin_cos();
            let (u, v, w) = (rho * cos, rho * sin, (1.0 - rho * rho).sqrt());
            let x = u * ca - v * sa * sb + w * sa * cb;
            let y = v * cb + w * sb;
            let col = ((CENTRE[0] + BALL * x - page.x0) / page.dx).round() as i32;
            let row = ((CENTRE[1] + BALL * y - page.y0) / page.dy).round() as i32;
            let (Ok(col), Ok(row)) = (usize::try_from(col), usize::try_from(row)) else {
                continue;
            };
            let Some(&(from, to)) = self.spans.get(row) else {
                continue;
            };
            if from < to && (from + self.first..to + self.first).contains(&col) {
                let level = &mut levels[row * page.cols + col];
                whisper(letter, level, word == lit && life.pulse > 0.45);
            }
        }
    }
}

fn sin_cos(angle: f64) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    [sin as f32, cos as f32]
}

/// `scene::settle` for characters in several tints: one that changes its tint takes its exact tone.
#[inline(always)]
fn settle(tones: &[Tone], bases: &[Level], levels: &mut [Level], slack: Tone) {
    for ((&tone, &base), level) in tones.iter().zip(bases).zip(levels) {
        let exact = tone >> STEPS.ilog2();
        let own = level.wrapping_sub(base + 1);
        let start = own.wrapping_mul(STEPS);
        let keep = (own < RAMP.len() as u8)
            & (tone.saturating_add(slack) >= start)
            & (tone < start.saturating_add(STEPS + slack));
        let shown = base + 1 + if keep { own } else { exact };
        // Less than half of the faintest character is nothing.
        *level = if tone < STEPS / 2 { 0 } else { shown };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(negative: bool) -> Page {
        let scale = scale(1920.0, 1080.0);
        Page::new(320, 120, [6.0 / scale, 9.0 / scale], negative)
    }

    /// Looks at a place `out` half outputs from the middle, for as long as it takes.
    fn seeing(out: [f64; 2]) -> Life {
        let mut life = Life::default();
        life.look(out, [-1000.0; 2]);
        life.arrive();
        life
    }

    fn draw(eye: &mut Eye, life: &mut Life, levels: &mut Vec<Level>) {
        let page = page(false);
        levels.resize(page.cols * page.rows, 0);
        eye.feel(life);
        eye.draw(&page, life, 0, levels);
    }

    /// Characters within some units of a place that are not empty.
    fn ink(levels: &[Level], at: [f32; 2], within: f32) -> usize {
        let page = page(false);
        let near = |i: usize| {
            let x = page.x0 + page.dx * (i % page.cols) as f32 - at[0];
            let y = page.y0 + page.dy * (i / page.cols) as f32 - at[1];
            x.hypot(y) < within
        };
        (0..levels.len())
            .filter(|&i| near(i) && levels[i] > 0)
            .count()
    }

    fn pupil(life: &Life) -> [f32; 2] {
        [
            CENTRE[0] + BALL * (life.at[0].sin() * life.at[1].cos()) as f32,
            CENTRE[1] + BALL * life.at[1].sin() as f32,
        ]
    }

    #[test]
    fn nothing_comes_out_of_the_pupil() {
        for out in [-1.0, 0.0, 1.0]
            .map(|x| [-1.0, 0.0, 1.0].map(|y| [x, y]))
            .concat()
        {
            let (mut eye, mut life, mut levels) = (Eye::new(), seeing(out), Vec::new());
            draw(&mut eye, &mut life, &mut levels);
            let at = pupil(&life);
            // A blink of it is there wherever it looks, and the ring of blood around it.
            assert_eq!(ink(&levels, at, 0.85 * PUPIL * SMALL), 0, "{out:?}");
            assert!(ink(&levels, at, 1.6 * PUPIL * SMALL) > 100, "{out:?}");
        }
    }

    #[test]
    fn the_lids_leave_the_iris_bare_when_it_looks_ahead() {
        for i in 0..64 {
            let (sin, cos) = (i as f32 / 64.0 * std::f32::consts::TAU).sin_cos();
            let x = CENTRE[0] + IRIS * SMALL * cos;
            let y = CENTRE[1] + IRIS * SMALL * sin;
            assert!(depth([x, y].map(f64::from)) > 0.0, "{x} {y}");
        }
    }

    #[test]
    fn closed_lids_hide_the_ball_and_open_ones_leave_no_trace() {
        let (mut eye, mut life, mut open) = (Eye::new(), seeing([0.0; 2]), Vec::new());
        draw(&mut eye, &mut life, &mut open);
        let mut levels = open.clone();
        life.lids = [1.0, 0.12];
        draw(&mut eye, &mut life, &mut levels);
        assert!(eye.spans.iter().all(|&(from, to)| from >= to));
        life.lids = [0.0; 2];
        draw(&mut eye, &mut life, &mut levels);
        assert!(levels == open);
    }

    #[test]
    fn the_pointer_scratches_the_ball_and_it_heals() {
        let (mut eye, mut life, mut calm) = (Eye::new(), seeing([0.0; 2]), Vec::new());
        draw(&mut eye, &mut life, &mut calm);
        let mut levels = calm.clone();
        life.strokes.push([[120.0, 170.0], [150.0, 175.0]]);
        draw(&mut eye, &mut life, &mut levels);
        assert!(eye.scarred && levels != calm);
        for _ in 0..200 {
            life.healed += 0.007;
            eye.feel(&mut life);
        }
        assert!(!eye.scarred && eye.scars.iter().all(|&scar| scar == 0));
        draw(&mut eye, &mut life, &mut levels);
        assert!(levels == calm);
    }

    #[test]
    fn a_finger_beside_the_lids_changes_nothing() {
        let (mut eye, mut life, mut levels) = (Eye::new(), seeing([0.0; 2]), Vec::new());
        life.strokes.push([[20.0, 20.0], [60.0, 24.0]]);
        draw(&mut eye, &mut life, &mut levels);
        assert!(eye.scars.iter().all(|&scar| scar == 0));
    }

    #[test]
    fn it_says_all_of_it_in_symbols_of_one_character() {
        const { assert!(CHARACTERS <= 256) };
        let letters = |text: &[u8]| text.iter().filter(|&&letter| letter != b' ').count();
        for text in WHISPERS.iter().map(|(_, text)| *text).chain([SAYS]) {
            assert!(text.iter().all(|l| *l == b' ' || LETTERS.contains(l)));
        }
        let all = letters(SAYS)
            + WHISPERS
                .iter()
                .map(|(_, text)| letters(text))
                .sum::<usize>();
        let (mut eye, mut life, mut levels) = (Eye::new(), seeing([0.0; 2]), Vec::new());
        draw(&mut eye, &mut life, &mut levels);
        let said = levels.iter().filter(|&&level| level > TEXT).count();
        assert!(said + 2 >= all && said <= all, "{said} of {all}");
        // And lids that pass do not wipe what the skin says.
        life.lids = [1.0, 0.12];
        draw(&mut eye, &mut life, &mut levels);
        let left = levels.iter().filter(|&&level| level > TEXT).count();
        assert_eq!(left, said - eye_letters(&eye, &life));
    }

    /// Letters of the ball that show with open lids.
    fn eye_letters(eye: &Eye, life: &Life) -> usize {
        let mut life = life.clone();
        life.lids = [0.0; 2];
        let mut other = Eye::new();
        let mut levels = Vec::new();
        draw(&mut other, &mut life, &mut levels);
        let mut bare = vec![0; levels.len()];
        other.lay(&eye.page.unwrap(), &mut bare);
        let count = |levels: &[Level]| levels.iter().filter(|&&level| level > TEXT).count();
        count(&levels) - count(&bare)
    }

    #[test]
    fn the_whirl_and_the_words_go_on_without_a_leap() {
        // `life` counts to here and starts over.
        let end = crate::life::ROUND;
        let at = |flow: f64| {
            let (mut eye, mut life, mut levels) = (Eye::new(), seeing([0.0; 2]), Vec::new());
            life.flow = flow;
            draw(&mut eye, &mut life, &mut levels);
            levels
        };
        assert!(at(0.0) == at(end));
    }
}
