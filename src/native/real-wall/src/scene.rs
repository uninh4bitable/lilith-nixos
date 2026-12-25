//! The two solid objects, shaded per character cell; `eye` prints the third.
//!
//! View space is x right, y down, z into the screen, seen without perspective, with the object at
//! the origin. Lengths are in object units: the ring's centre line and the planet have radius 1.
//! The numbers below were fitted to the reference video cell by cell (docs/REAL_WALL.md).

use std::f32::consts::{FRAC_1_PI, FRAC_PI_2};

use crate::math::{Quat, V3, apply, dot, unit};

/// Cell value: 0 is empty (the stars show), n is `glyphs::RAMP[n - 1]`.
pub type Level = u8;
/// How bright a cell is, `STEPS` to a level: 0 is empty. This is what a shape is made of.
pub type Tone = u8;
pub const STEPS: Tone = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Object {
    Ring,
    Planet,
    Eye,
}

/// How the light falls on a surface: ambient + diffuse, plus a faint rim at the silhouette.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub from: V3,
    pub ambient: f32,
    pub diffuse: f32,
    pub rim: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub light: Light,
    /// Ring: radius of the tube.
    pub tube: f32,
}

pub const RING: Look = Look {
    light: Light {
        from: [-0.609, -0.590, -0.530],
        ambient: 0.129,
        diffuse: 0.843,
        rim: 0.302,
    },
    tube: 0.4,
};

pub const PLANET: Look = Look {
    light: Light {
        from: [-0.804, -0.432, -0.410],
        ambient: 0.1,
        diffuse: 0.857,
        rim: 0.0,
    },
    tube: 0.0,
};

/// The planet's rings, from the inside out; the gaps between them are empty.
const RINGS: [(f32, f32); 4] = [
    (1.442, 1.499),
    (1.541, 1.708),
    (1.767, 1.913),
    (1.947, RINGS_OUTER),
];
pub const RINGS_OUTER: f32 = 1.981;

impl Object {
    /// Farthest point from the centre.
    pub fn reach(self) -> f32 {
        match self {
            Object::Ring => 1.0 + RING.tube,
            Object::Planet => RINGS_OUTER,
            Object::Eye => 0.0,
        }
    }
}

const LEVELS: f32 = crate::glyphs::RAMP.len() as f32;

/// Where the grid sits: cell (0, 0)'s centre and the step between cells, in object units.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    pub x0: f32,
    pub y0: f32,
    pub dx: f32,
    pub dy: f32,
}

/// Cells the CPU does at once.
const BLOCK: usize = 8;

impl Grid {
    /// The first column at or after a position, and the same for rows.
    #[inline(always)]
    fn col(&self, x: f32) -> usize {
        ((((x - self.x0) / self.dx).max(-0.5) + 1.0) as usize).min(self.cols)
    }

    #[inline(always)]
    fn row(&self, y: f32) -> usize {
        ((((y - self.y0) / self.dy).max(-0.5) + 1.0) as usize).min(self.rows)
    }
}

pub fn draw(object: Object, pose: Quat, grid: &Grid, out: &mut [Tone]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        // SAFETY: the CPU has both features, checked just above.
        return unsafe { draw_wide(object, pose, grid, out) };
    }
    draw_cells(object, pose, grid, out);
}

/// The same code, compiled for eight lanes at a time.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn draw_wide(object: Object, pose: Quat, grid: &Grid, out: &mut [Tone]) {
    draw_cells(object, pose, grid, out);
}

#[inline(always)]
fn draw_cells(object: Object, pose: Quat, grid: &Grid, out: &mut [Tone]) {
    let m = pose.to_object();
    match object {
        Object::Ring => ring(&RING, &m, grid, out),
        Object::Planet => planet(&PLANET, &m, grid, out),
        Object::Eye => {}
    }
}

#[inline(always)]
fn shade(light: &Light, normal: V3, view: V3) -> f32 {
    let edge = 1.0 - dot(normal, view).abs().min(1.0);
    light.ambient
        + light.diffuse * dot(normal, light.from).max(0.0)
        + light.rim * edge * edge * edge
}

/// Brightness as a `Tone`; the caller knows there is something.
#[inline(always)]
fn tone(lum: f32) -> u32 {
    const TOP: f32 = LEVELS * STEPS as f32;
    // A whole number added to 2^23 is in the low bits; a cast would check for more.
    let step = (lum * TOP).clamp(0.0, TOP - 1.0).floor();
    (step + 8_388_609.0).to_bits() & 0xff
}

/// Turns tones into characters. A cell keeps the one it has until its tone is `slack` steps past
/// the end of it: on a moving surface many hover there, and would be painted over and over.
pub fn settle(tones: &[Tone], levels: &mut [Level], slack: Tone) {
    for (&tone, level) in tones.iter().zip(levels) {
        let exact = (tone.wrapping_sub(1) >> STEPS.ilog2()) + 1;
        let start = level.wrapping_sub(1).wrapping_mul(STEPS) + 1;
        let keep = (*level != 0)
            & (tone.saturating_add(slack) >= start)
            & (tone < start.saturating_add(STEPS + slack));
        let shown = if keep { *level } else { exact };
        *level = if tone == 0 { 0 } else { shown };
    }
}

#[inline(always)]
fn ring(look: &Look, m: &[V3; 3], g: &Grid, out: &mut [Tone]) {
    let light = Light {
        from: apply(m, unit(look.light.from)),
        ..look.light
    };
    let radius = look.tube + SKIN;
    let mut depth = vec![NOTHING; g.cols * g.rows];
    // The centre line is the unit circle of the object's xy plane.
    let (sin, cos) = (std::f64::consts::TAU / BEADS as f64).sin_cos();
    let mut at = [1.0, 0.0];
    for _ in 0..BEADS {
        let [x, y] = at.map(|v| v as f32);
        let centre = [0, 1, 2].map(|k| m[0][k] * x + m[1][k] * y);
        bead(centre, radius, g, &mut depth);
        at = [at[0] * cos - at[1] * sin, at[0] * sin + at[1] * cos];
    }
    let ray = apply(m, [0.0, 0.0, 1.0]);
    let rows = out.chunks_exact_mut(g.cols).zip(depth.chunks_exact(g.cols));
    for (row, (cells, depth)) in rows.enumerate() {
        let y = g.y0 + g.dy * row as f32;
        // Columns are counted in 32 bits, which the CPU turns into floats eight at a time.
        for (col, (cell, &z)) in (0i32..).zip(cells.iter_mut().zip(depth)) {
            let p = apply(m, [g.x0 + g.dx * col as f32, y, z.min(FAR)]);
            let q = (p[0] * p[0] + p[1] * p[1]).sqrt().max(1e-6);
            let k = (q - 1.0) / q / radius;
            let lum = shade(&light, [p[0] * k, p[1] * k, p[2] / radius], ray);
            *cell = if z < FAR { tone(lum) as Tone } else { 0 };
        }
    }
}

/// Depth of a cell with nothing on it, and one behind everything.
const NOTHING: f32 = f32::MAX;
const FAR: f32 = 10.0;
/// Added to the tube: the outline fitted to the reference takes in what is this close to it.
const SKIN: f32 = 0.004;
/// Balls that make up a tube once around: enough that the dents between them, a four-hundredth of
/// the radius, are far below a pixel.
const BEADS: usize = 64;

/// Adds a ball to the depths. A tube is what a ball sweeps along its centre line, whatever the
/// curve, and a string of balls is much cheaper than looking for the surface along every ray.
#[inline(always)]
fn bead([cx, cy, cz]: V3, radius: f32, g: &Grid, depth: &mut [f32]) {
    let columns = g.col(cx - radius)..g.col(cx + radius);
    for row in g.row(cy - radius)..g.row(cy + radius) {
        let y = g.y0 + g.dy * row as f32 - cy;
        let half = radius * radius - y * y;
        let start = g.x0 + g.dx * columns.start as f32 - cx;
        let line = &mut depth[row * g.cols..][columns.clone()];
        for (i, z) in (0i32..).zip(line) {
            let x = start + g.dx * i as f32;
            let rest = half - x * x;
            let front = cz - rest.max(0.0).sqrt();
            *z = if (rest > 0.0) & (front < *z) {
                front
            } else {
                *z
            };
        }
    }
}

#[inline(always)]
fn planet(look: &Look, m: &[V3; 3], g: &Grid, out: &mut [Tone]) {
    const VIEW: V3 = [0.0, 0.0, 1.0];
    let light = Light {
        from: unit(look.light.from),
        ..look.light
    };
    // The rings lie in the plane through the centre with this axis; seen edge on they vanish.
    let axis = m[2];
    let (tilt, away) = if axis[2].abs() > 1e-4 {
        ([-axis[0] / axis[2], -axis[1] / axis[2]], 0.0)
    } else {
        ([0.0; 2], 1e6)
    };
    for (row, cells) in out.chunks_exact_mut(g.cols).enumerate() {
        let y = g.y0 + g.dy * row as f32;
        let ball = y.abs() < 1.0;
        cells.fill(0);
        let reach = (RINGS_OUTER * RINGS_OUTER - y * y).max(0.0).sqrt();
        let first = g.col(-reach);
        let last = (first + (g.col(reach) - first).next_multiple_of(BLOCK)).min(g.cols);
        for (i, cell) in (first as i32..).zip(&mut cells[first..last]) {
            let x = g.x0 + g.dx * i as f32;
            let flat = x * x + y * y;
            let z = tilt[0] * x + tilt[1] * y + away;
            let (lum, on) = rings((flat + z * z).sqrt(), [x, y, z], light.from);
            *cell = if ball {
                let front = -(1.0 - flat).max(0.0).sqrt();
                let n = [x, y, front];
                let bare = shade(&light, n, VIEW) * ground(apply(m, n));
                let over = on & ((flat >= 1.0) | (z < front));
                let lum = if over { lum } else { bare };
                (tone(lum) * u32::from(over | (flat < 1.0))) as Tone
            } else {
                (tone(lum) * u32::from(on)) as Tone
            };
        }
    }
}

/// Sine to about 0.001: two parabolas per period, corrected. Several per character add up.
#[inline(always)]
fn wave(x: f32) -> f32 {
    let turns = x * (0.5 * FRAC_1_PI);
    let t = turns - (turns + 0.5).floor();
    let y = 16.0 * t * (0.5 - t.abs());
    y * (0.775 + 0.225 * y.abs())
}

/// The planet's surface: a small variation of tone fixed to the ground, so its turning shows.
#[inline(always)]
fn ground([x, y, z]: V3) -> f32 {
    let swirl = 2.0 * wave(5.0 * z + 1.3);
    let blotches = wave(17.0 * x + swirl) * wave(19.0 * y - swirl + FRAC_PI_2);
    1.0 + 0.09 * blotches + 0.05 * wave(31.0 * z + 4.0 * x)
}

/// Brightness of the rings at a distance from the centre, and whether that is not one of their
/// gaps. The fine grooves are narrower than a character, which is what gives the rings their
/// broken texture.
#[inline(always)]
fn rings(radius: f32, p: V3, from: V3) -> (f32, bool) {
    let mut on = false;
    for (inner, outer) in RINGS {
        on |= (radius >= inner) & (radius < outer);
    }
    let lum = (0.564 + 0.26 * wave(radius * 111.6)) * (0.696 + 0.429 * dot(p, from) / radius);
    (lum, on)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_is_a_sine() {
        for i in -4000..4000 {
            let x = i as f32 * 0.05;
            assert!((wave(x) - x.sin()).abs() < 0.0015, "{x}");
        }
    }
}
