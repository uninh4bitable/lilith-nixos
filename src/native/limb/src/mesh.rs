//! What of a limb there is to draw: one strip of tubes, in pixels of the output. The rope itself, thin
//! where it is drawn out and thick where something runs through it, and at each end the fingers it
//! holds on with. How it is lit is the shader's (src/tether.h).

use crate::limb::{KNOTS, LINKS_F, Life, Limb, Point, RADIUS, add, ease, norm, sub, unit};

pub const SPANS: usize = 84;
/// Rounds off an end.
const CAP: usize = 4;
pub const FINGERS: usize = 6;
const JOINTS: usize = 9;
/// How far beyond its skin its shadow lies, in dots.
const SHADOW: f32 = 8.0;
pub const BOXES: usize = 8;
const CHUNKS: usize = BOXES - 2;
pub const VERTICES: usize = 2 * (SPANS + 1 + 2 * CAP) + 2 * FINGERS * (2 * JOINTS + 2);

pub const BODY: u8 = 0;
pub const GRIP: u8 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub at: [f32; 2],
    /// Along it, to its tip.
    pub way: [f32; 2],
    /// Along the flesh itself, which goes with it when it is drawn out; and across, 1 at the skin.
    pub along: f32,
    pub side: f32,
    /// How far beyond an end, below 0 at the first.
    pub over: f32,
    pub wide: f32,
    pub strain: f32,
    /// Which limb, which tissue, which part, and which finger (0: none).
    pub tag: [u8; 4],
}

/// From the canvas to the output: zoom and shift. `dot` is how large a dot of the bar's letters is.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub zoom: f64,
    pub shift: Point,
    pub dot: f64,
}

/// left, top, right, bottom.
pub type Reach = [i32; 4];
const NOTHING: Reach = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];

struct Strip<'a> {
    out: &'a mut Vec<Vertex>,
    view: View,
    tag: [u8; 4],
    strain: f32,
    fresh: bool,
}

impl Strip<'_> {
    fn ring(&mut self, p: Point, way: Point, along: f64, over: f64, wide: f64, reach: &mut Reach) {
        let z = self.view.zoom;
        let least = 3.2 * self.view.dot;
        let wide = (wide * z).max(least);
        let at = [p[0] * z + self.view.shift[0], p[1] * z + self.view.shift[1]];
        let shadow = f64::from(SHADOW) * self.view.dot * if self.tag[3] > 0 { 0.45 } else { 1.0 };
        let far = 1.0 + shadow / wide;
        for side in [-far, far] {
            let q = [at[0] - way[1] * side * wide, at[1] + way[0] * side * wide];
            let v = Vertex {
                at: q.map(|v| v as f32),
                way: way.map(|v| v as f32),
                along: (along * z) as f32,
                side: side as f32,
                over: (over * z) as f32,
                wide: wide as f32,
                strain: self.strain,
                tag: self.tag,
            };
            if self.fresh {
                // Two strips in one: the triangles between them have no area.
                if let Some(&last) = self.out.last() {
                    self.out.push(last);
                    self.out.push(v);
                }
                self.fresh = false;
            }
            self.out.push(v);
            for k in 0..2 {
                reach[k] = reach[k].min(q[k].floor() as i32 - 1);
                reach[k + 2] = reach[k + 2].max(q[k].ceil() as i32 + 1);
            }
        }
    }
}

/// A smooth curve through all knots that begins and ends in the first and the last.
fn curve(knots: &[Point; KNOTS], u: f64) -> (Point, Point) {
    let f = u.clamp(0.0, 1.0) * LINKS_F;
    let i = (f.floor() as usize).min(KNOTS - 2);
    let x = f - i as f64;
    let at = |j: isize| -> Point {
        let last = KNOTS as isize - 1;
        if j < 0 {
            add([0.0; 2], sub(add(knots[0], knots[0], 1.0), knots[1]), 1.0)
        } else if j > last {
            sub(
                add(knots[KNOTS - 1], knots[KNOTS - 1], 1.0),
                knots[KNOTS - 2],
            )
        } else {
            knots[j as usize]
        }
    };
    let i = i as isize;
    let p = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    let y = 1.0 - x;
    let w = [
        y * y * y / 6.0,
        (4.0 - 6.0 * x * x + 3.0 * x * x * x) / 6.0,
        (4.0 - 6.0 * y * y + 3.0 * y * y * y) / 6.0,
        x * x * x / 6.0,
    ];
    let d = [
        -0.5 * y * y,
        (3.0 * x * x - 4.0 * x) / 2.0,
        (4.0 * y - 3.0 * y * y) / 2.0,
        0.5 * x * x,
    ];
    let mut out = ([0.0; 2], [0.0; 2]);
    for n in 0..4 {
        out.0 = add(out.0, p[n], w[n]);
        out.1 = add(out.1, p[n], d[n]);
    }
    out
}

fn chance(a: u32, b: u32) -> f64 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    f64::from((h ^ (h >> 13)) >> 8) / 16_777_216.0
}

fn turned(v: Point, a: f64) -> Point {
    let (s, c) = a.sin_cos();
    [c * v[0] - s * v[1], s * v[0] + c * v[1]]
}

fn join(reach: &mut [Reach; BOXES], to: usize, from: usize) {
    let r = reach[from];
    for k in 0..2 {
        reach[to][k] = reach[to][k].min(r[k]);
        reach[to][k + 2] = reach[to][k + 2].max(r[k + 2]);
    }
}

/// Appends the strip of a limb to `out` and says which boxes it is in: its body in pieces, so that a
/// long one across the output is not all of the output, and its two grips.
pub fn mesh(l: &Limb, view: View, own: u8, out: &mut Vec<Vertex>) -> [Reach; BOXES] {
    let mut reach = [NOTHING; BOXES];
    if l.life == Life::Over {
        return reach;
    }
    let way: f64 = l.knots.windows(2).map(|k| norm(sub(k[1], k[0]))).sum();
    // What is drawn out gets thin: its volume stays.
    let thin = (l.length.max(1.0) / way.max(1.0)).sqrt().clamp(0.42, 1.0);
    let strain = l.strain() as f32;
    let grown = ease(0.0, RADIUS * 5.0, l.length);
    let bulk = RADIUS * (0.82 + 0.36 * chance(l.seed, 1)) * thin * (0.35 + 0.65 * grown);
    let hold = [l.grip[0], l.grip[1]];
    let thick = |u: f64| -> f64 {
        let s = u * l.length;
        let root = (-s / (RADIUS * 1.5)).exp();
        let tip = (-(l.length - s) / (RADIUS * 1.2)).exp();
        let mut w = 1.16 - 0.40 * u;
        w += 0.62 * root * hold[0] + 0.42 * tip * hold[1];
        // Rings that never quite stand still, and swellings of its own.
        w += 0.055 * (s / 8.5 - l.creep * 0.8).sin();
        w += 0.10 * (s / 47.0 + chance(l.seed, 2) * 6.0).sin()
            + 0.07 * (s / 21.0 + l.creep * 0.35).sin();
        for b in &l.lumps {
            let at = if b.from == 0 { b.at } else { 1.0 - b.at };
            let o = (u - at) * l.length.max(60.0) / (RADIUS * 1.9);
            w += b.size * 0.95 * (-o * o).exp();
        }
        bulk * w.max(0.3)
    };

    let kind = [0u8, 0, 0, 3][(l.seed >> 4 & 3) as usize];
    // Where it comes out of a window it lies on it, and its fingers grow out of that.
    let palm = |e: usize, s: f64| {
        if hold[e] > 0.5 && s < RADIUS * 1.5 {
            GRIP
        } else {
            BODY
        }
    };
    let mut strip = Strip {
        out,
        view,
        tag: [own, kind, palm(0, 0.0), 0],
        strain,
        fresh: true,
    };
    let along = |u: f64| (1.0 - u) * l.length;
    let first = curve(&l.knots, 0.0);
    let last = curve(&l.knots, 1.0);
    let down = [0.0, 1.0];
    let start = unit(first.1, unit(l.inward[0], down).map(|v| -v));
    let end = unit(last.1, start);
    for c in (1..=CAP).rev() {
        let by = 1.2 * thick(0.0) * c as f64 / CAP as f64;
        strip.ring(
            add(first.0, start, -by),
            start,
            along(0.0) + by,
            -by,
            thick(0.0),
            &mut reach[if hold[0] > 0.5 { CHUNKS } else { 0 }],
        );
    }
    let mut dir = start;
    for i in 0..=SPANS {
        let u = i as f64 / SPANS as f64;
        let (p, d) = curve(&l.knots, u);
        dir = unit(d, dir);
        let chunk = (i * CHUNKS / (SPANS + 1)).min(CHUNKS - 1);
        let s = u * l.length;
        let (near, far) = (palm(0, s), palm(1, l.length - s));
        strip.tag[2] = near.max(far);
        strip.ring(p, dir, along(u), 0.0, thick(u), &mut reach[chunk]);
        for (e, part) in [near, far].into_iter().enumerate() {
            if part == GRIP {
                join(&mut reach, CHUNKS + e, chunk);
            }
        }
        if i > 0 && i * CHUNKS % (SPANS + 1) < CHUNKS {
            // The ring where two pieces meet belongs to both.
            join(&mut reach, chunk.saturating_sub(1), chunk);
        }
    }
    for c in 1..=CAP {
        let by = 1.2 * thick(1.0) * c as f64 / CAP as f64;
        strip.ring(
            add(last.0, end, by),
            end,
            along(1.0) - by,
            by,
            thick(1.0),
            &mut reach[if hold[1] > 0.5 {
                CHUNKS + 1
            } else {
                CHUNKS - 1
            }],
        );
    }

    // The fingers. They lie on the window, along its edge, and shut when it pulls; while it gropes
    // those of the tip are open in front of it.
    let tight = f64::from(strain);
    for e in 0..2 {
        let g = hold[e];
        let ahead = if e == 0 { start.map(|v| -v) } else { end };
        let to = unit(
            add(ahead.map(|v| v * (1.0 - g)), l.inward[e], g),
            l.inward[e],
        );
        let at = if e == 0 { first.0 } else { last.0 };
        let grips = match l.life {
            Life::Torn(kept) => kept == e,
            Life::Lost | Life::Over => false,
            _ => true,
        };
        let size = if grips {
            0.25 + 0.75 * grown
        } else {
            grown * 0.6
        };
        for f in 0..FINGERS {
            let n = (e * FINGERS + f) as u32;
            let (r1, r2, r3) = (
                chance(l.seed, n + 20),
                chance(l.seed, n + 50),
                chance(l.seed, n + 80),
            );
            let fan = (f as f64 / (FINGERS - 1) as f64) * 2.0 - 1.0 + (r1 - 0.5) * 0.22;
            let gape = 0.5 + 0.5 * (l.time * 4.4 + r2).sin();
            let open = 0.42 + 0.34 * gape;
            // Reaching, it bends back in; holding, it lies along the edge.
            let spread = fan * (open * (1.0 - g) + 1.36 * g);
            let bend = -fan * (0.95 - 0.55 * gape) * (1.0 - g) + fan * (0.30 + 0.55 * tight) * g;
            let long = RADIUS
                * (1.7 + 1.1 * r2)
                * size
                * (1.0 - 0.16 * tight * g)
                * (1.0 + 0.35 * (1.0 - g));
            let fat = RADIUS * (0.36 + 0.14 * r3) * size * (1.0 + 0.18 * tight);
            strip.tag = [
                own,
                if r3 > 0.72 { 1 } else { kind },
                if e == 1 && g < 0.5 { BODY } else { GRIP },
                n as u8 + 1,
            ];
            strip.fresh = true;
            let mut p = add(at, to, RADIUS * 0.25 * (1.0 - g));
            let mut d = turned(to, spread);
            let joint = long / (JOINTS - 1) as f64;
            for j in 0..JOINTS {
                let u = j as f64 / (JOINTS - 1) as f64;
                let feel = (l.time * 6.1 + r1 * 6.0 + u * 3.0).sin() * 0.16 * l.awake
                    + (l.creep * 0.7 + r2 * 6.0 + u * 2.0).sin() * 0.035;
                let wide = fat * (1.0 - 0.74 * u.powf(1.4));
                strip.ring(p, d, long * (1.0 - u), 0.0, wide, &mut reach[CHUNKS + e]);
                d = turned(d, bend / (JOINTS - 1) as f64 * 1.6 + feel);
                p = add(p, d, joint);
            }
        }
    }
    reach
}
