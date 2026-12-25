//! Tissue on the native 24 px grid. A creature is a set of limbs (chains of
//! soft discs) round a lumen, with one pixel filaments and glyphs. Every pixel is one
//! ink or empty: nothing is filtered, scaled or blended.
use std::f32::consts::TAU;

pub const N: usize = 24;
pub type P = (f32, f32);
pub type Grid = [u8; N * N];

/// Inks, in the order of `ink::palette`.
pub const EDGE: u8 = 1;
pub const TAR: u8 = 2;
pub const ROOT: u8 = 3;
pub const VEIN: u8 = 4;
pub const BLOOD: u8 = 5;
pub const LIT: u8 = 6;
pub const GLINT: u8 = 7;
pub const BONE: u8 = 8;

/// Periodic over the loop for any integer `n`.
pub fn wave(t: f32, n: i32, phase: f32) -> f32 {
    (TAU * (n as f32 * t + phase)).sin()
}
/// A single soft contraction centred on `at`, `w` wide on each side.
pub fn beat(t: f32, at: f32, w: f32) -> f32 {
    let d = ((t - at + 0.5).rem_euclid(1.) - 0.5) / w;
    if d.abs() < 1. {
        (1. - d * d).powi(2)
    } else {
        0.
    }
}
/// Eased 0..1 ramp between `a` and `b`.
pub fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let x = ((t - a) / (b - a)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

#[derive(Clone, Copy)]
struct Cell {
    x: f32,
    y: f32,
    r: f32,
    /// How charged the tissue is, 0..1. Drives light and glyph density.
    e: f32,
}

#[derive(Default)]
pub struct Body {
    limbs: Vec<Vec<Cell>>,
    threads: Vec<(Vec<P>, f32, f32, f32)>,
    stamps: Vec<(i32, i32, &'static [u8], f32)>,
    pins: Vec<(i32, i32, u8)>,
    grooves: Vec<Vec<P>>,
    /// Viscosity: how far two limbs reach for each other before they fuse.
    pub glue: f32,
    pub lattice: (i32, i32),
    /// Wall thickness around the lumen. Zero keeps the tissue solid.
    pub wall: f32,
    nuclei: Vec<(i32, i32, Glyph)>,
    /// Granules carried by the plasma: (centre, visible ink).
    grains: Vec<(i32, i32, u8)>,
}

pub fn spline(p: &[P], u: f32) -> P {
    let n = p.len() - 1;
    let x = u.clamp(0., 1.) * n as f32;
    let i = (x as usize).min(n - 1);
    let f = x - i as f32;
    let at = |k: isize| p[(i as isize + k).clamp(0, n as isize) as usize];
    let (a, b, c, d) = (at(-1), at(0), at(1), at(2));
    let q = |a: f32, b: f32, c: f32, d: f32| {
        b + 0.5 * f * (c - a + f * (2. * a - 5. * b + 4. * c - d + f * (3. * (b - c) + d - a)))
    };
    (q(a.0, b.0, c.0, d.0), q(a.1, b.1, c.1, d.1))
}
fn level(r: &[f32], u: f32) -> f32 {
    let x = u * (r.len() - 1) as f32;
    let i = (x as usize).min(r.len() - 2);
    let f = x - i as f32;
    r[i] + (r[i + 1] - r[i]) * f * f * (3. - 2. * f)
}

impl Body {
    pub fn new(glue: f32, lattice: (i32, i32)) -> Self {
        Self {
            glue,
            lattice,
            ..Self::default()
        }
    }
    /// A tapered muscle. `tone(u)` returns (swelling factor, charge).
    pub fn limb(&mut self, path: &[P], radii: &[f32], tone: impl Fn(f32) -> (f32, f32)) {
        let n = path.len() * 10;
        let cells = (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32;
                let (x, y) = spline(path, u);
                let (k, e) = tone(u);
                Cell {
                    x,
                    y,
                    r: level(radii, u) * k,
                    e,
                }
            })
            .collect();
        self.limbs.push(cells);
    }
    /// A naked nerve, one pixel wide: the heading bends by `curl` along its
    /// length while a wave runs from the root to the tip.
    pub fn nerve(
        &mut self,
        root: P,
        heading: f32,
        len: f32,
        curl: f32,
        wag: impl Fn(f32) -> f32,
        e: f32,
    ) -> &[P] {
        const STEPS: usize = 14;
        let mut path = vec![root];
        let (mut x, mut y) = root;
        for i in 1..=STEPS {
            let u = i as f32 / STEPS as f32;
            let a = heading + curl * u * u + wag(u);
            x += a.cos() * len / STEPS as f32;
            y += a.sin() * len / STEPS as f32;
            path.push((x, y));
        }
        self.threads.push((path, 0., 1., e));
        &self.threads.last().unwrap().0
    }
    /// A nerve sheathed in muscle, `w` thick at the root.
    #[allow(clippy::too_many_arguments)]
    pub fn whip(
        &mut self,
        root: P,
        heading: f32,
        len: f32,
        curl: f32,
        wag: impl Fn(f32) -> f32,
        w: f32,
        e: impl Fn(f32) -> f32,
    ) {
        let path = self.nerve(root, heading, len, curl, wag, e(0.8));
        let last = path.len() as f32 - 1.;
        let cells = path
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                let u = i as f32 / last;
                Cell {
                    x,
                    y,
                    r: w * (1. - u).powf(0.8),
                    e: e(u),
                }
            })
            .collect();
        self.limbs.push(cells);
    }
    /// One pixel of slime from u = a to u = b along the path.
    pub fn thread(&mut self, path: &[P], a: f32, b: f32, e: f32) {
        if b - a > 0.04 {
            self.threads.push((path.to_vec(), a, b, e));
        }
    }
    /// A 1 bit glyph, rows top to bottom, most significant used bit first.
    /// The wave crosses it along the diagonal, `front` pixels from its corner.
    pub fn stamp(&mut self, x: i32, y: i32, rows: &'static [u8], front: f32) {
        self.stamps.push((x, y, rows, front));
    }
    /// A 5x5 character centred on `c`, visible in the lumen.
    pub fn glyph(&mut self, c: P, rows: Glyph) {
        self.nuclei
            .push((c.0.round() as i32, c.1.round() as i32, rows));
    }
    /// The same where only 3x3 fit: a dingbat of growing weight.
    pub fn nucleus(&mut self, c: P, step: f32) {
        let step = (step.clamp(0., 0.999) * RAMP.len() as f32) as usize;
        let [a, b, d] = RAMP[step];
        self.glyph(c, [0, a << 1, b << 1, d << 1, 0]);
    }
    /// Counter the pose, so that characters stay upright in a turned body.
    pub fn upright(&mut self, pose: Pose) {
        for (_, _, rows) in &mut self.nuclei {
            let old = *rows;
            *rows = match pose {
                Pose::Plain => old,
                Pose::FlipX => old.map(|r| r.reverse_bits() >> 3),
                Pose::FlipY => std::array::from_fn(|y| old[4 - y]),
                Pose::Turn => std::array::from_fn(|y| {
                    (0..5).fold(0, |row, x| row << 1 | (old[x] >> (4 - y) & 1))
                }),
            };
        }
    }
    /// A dark fold pressed into the skin.
    pub fn groove(&mut self, path: &[P]) {
        self.grooves.push(path.to_vec());
    }
    pub fn grain(&mut self, c: P, ink: u8) {
        self.grains
            .push((c.0.round() as i32, c.1.round() as i32, ink));
    }
    pub fn pin(&mut self, x: i32, y: i32, ink: u8) {
        self.pins.push((x, y, ink));
    }

    fn field(&self, x: f32, y: f32) -> (f32, f32) {
        let (mut d, mut e) = (99f32, 0f32);
        for limb in &self.limbs {
            let (mut dl, mut el) = (99f32, 0f32);
            for c in limb {
                let v = (x - c.x).hypot(y - c.y) - c.r;
                if v < dl {
                    (dl, el) = (v, c.e);
                }
            }
            let h = (0.5 + 0.5 * (d - dl) / self.glue).clamp(0., 1.);
            d = d + (dl - d) * h - self.glue * h * (1. - h);
            e += (el - e) * h;
        }
        (d, e)
    }

    pub fn render(&self) -> Grid {
        let mut out = [0u8; N * N];
        let mut lumen = [false; N * N];
        let mut dist = [99f32; N * N];
        let mut charge = [0f32; N * N];
        let mut flesh = [false; N * N];
        for i in 0..N * N {
            let (x, y) = ((i % N) as f32, (i / N) as f32);
            (dist[i], charge[i]) = self.field(x, y);
            flesh[i] = dist[i] < 0.;
        }
        // Drop single pixel spurs and close single pixel pits.
        let near = |g: &[bool; N * N], i: usize| {
            let (x, y) = (i % N, i / N);
            [(1, 0), (0, 1), (-1i32, 0), (0, -1i32)]
                .iter()
                .filter(|(dx, dy)| {
                    let (x, y) = (x as i32 + dx, y as i32 + dy);
                    (0..N as i32).contains(&x)
                        && (0..N as i32).contains(&y)
                        && g[y as usize * N + x as usize]
                })
                .count()
        };
        let old = flesh;
        for (i, cell) in flesh.iter_mut().enumerate() {
            match near(&old, i) {
                0 => *cell = false,
                4 => *cell = true,
                _ => (),
            }
        }
        for i in 0..N * N {
            if !flesh[i] {
                continue;
            }
            let (x, y) = (i % N, i / N);
            let inside = |dx: i32, dy: i32| {
                let (x, y) = (x as i32 + dx, y as i32 + dy);
                (0..N as i32).contains(&x)
                    && (0..N as i32).contains(&y)
                    && flesh[y as usize * N + x as usize]
            };
            let e = charge[i];
            let deep = |x: i32, y: i32| {
                [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .all(|(dx, dy)| inside(x + dx, y + dy))
            };
            let rim = !deep(0, 0);
            lumen[i] = !rim;
            out[i] = if rim {
                // Wet light from the upper left, plus the passing wave.
                let light = [
                    (1, 1, -1.),
                    (1, 0, -1.),
                    (0, 1, -1.),
                    (-1, -1, 1.),
                    (-1, 0, 1.),
                    (0, -1, 1.),
                ]
                .iter()
                .map(|&(dx, dy, w)| if inside(dx, dy) { 0. } else { w })
                .sum::<f32>()
                    / 3.;
                // The darkest ink needs flesh behind it: a thin limb would seem cut.
                let thick = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dx, dy)| deep(dx, dy) && deep(2 * dx, 2 * dy));
                let e = e - light * 0.07;
                sheen(if thick { e } else { e.min(WAVE[3]) })
            } else if self.wall > 0. {
                let depth = -dist[i];
                let skin = self.wall * (0.45 + 1.15 * e);
                if depth < skin * 0.62 + 0.5 {
                    [VEIN, VEIN, VEIN, GLINT, ROOT][sunk(e)]
                } else if depth < skin + 0.5 {
                    if (x + y) & 1 == 0 && sunk(e) < 3 {
                        VEIN
                    } else {
                        ROOT
                    }
                } else {
                    TAR
                }
            } else {
                self.print(x as i32, y as i32)
            };
        }
        for &(x, y, ink) in &self.grains {
            put(&mut out, (x, y), ink, |old| (TAR..=ROOT).contains(&old));
        }
        for (cx, cy, rows) in &self.nuclei {
            let on = |x: i32, y: i32| {
                (0..5).contains(&x) && (0..5).contains(&y) && rows[y as usize] & (16 >> x) != 0
            };
            for i in 0..49 {
                let (x, y) = (i % 7 - 1, i / 7 - 1);
                let at = (cx + x - 2, cy + y - 2);
                if !(0..N as i32).contains(&at.0)
                    || !(0..N as i32).contains(&at.1)
                    || !lumen[at.1 as usize * N + at.0 as usize]
                {
                    continue;
                }
                // A black counter round every stroke keeps it legible.
                if on(x, y) {
                    let ink = letter_ink(charge[at.1 as usize * N + at.0 as usize]);
                    put(&mut out, at, ink, |_| true);
                } else if on(x - 1, y) || on(x + 1, y) || on(x, y - 1) || on(x, y + 1) {
                    put(&mut out, at, TAR, |_| true);
                }
            }
        }
        for path in &self.grooves {
            for k in 0..=24 {
                let p = spline(path, k as f32 / 24.);
                put(
                    &mut out,
                    (p.0.round() as i32, p.1.round() as i32),
                    EDGE,
                    |old| old != 0,
                );
            }
        }
        for (path, a, b, e) in &self.threads {
            // A lone nerve stops short of the darkest ink as well.
            let ink = sheen(e.min(WAVE[3]));
            let n = 48;
            let mut last = (-9, -9);
            for k in 0..=n {
                let u = a + (b - a) * k as f32 / n as f32;
                let p = spline(path, u);
                let q = (p.0.round() as i32, p.1.round() as i32);
                if q == last {
                    continue;
                }
                last = q;
                put(&mut out, q, ink, |old| old <= EDGE);
            }
        }
        // Leave a pixel all round for the keyline.
        for (i, cell) in out.iter_mut().enumerate() {
            if *cell > EDGE && (i % N == 0 || i % N == N - 1 || i / N == 0 || i / N == N - 1) {
                *cell = 0;
            }
        }
        out
    }

    /// Characters and the exact pixels under the hotspot. Drawn after
    /// `settle`, so neither is ever delayed.
    pub fn overlay(&self, out: &mut Grid) {
        for &(x, y, rows, front) in &self.stamps {
            stamp(out, x, y, rows, front);
        }
        for &(x, y, ink) in &self.pins {
            put(out, (x, y), ink, |_| true);
        }
    }

    /// The interior is a character display: 3x3 cells on a 4 px pitch, each
    /// showing one step of the density ramp for the charge under its centre.
    fn print(&self, x: i32, y: i32) -> u8 {
        let (gx, gy) = (x - self.lattice.0, y - self.lattice.1);
        let (cx, cy) = (gx.div_euclid(4), gy.div_euclid(4));
        let (fx, fy) = (gx.rem_euclid(4), gy.rem_euclid(4));
        let mid = (
            (cx * 4 + 1 + self.lattice.0) as f32,
            (cy * 4 + 1 + self.lattice.1) as f32,
        );
        let (_, e) = self.field(mid.0, mid.1);
        let step = (e * RAMP.len() as f32).clamp(0., RAMP.len() as f32 - 1.) as usize;
        let on = fx < 3 && fy < 3 && RAMP[step][fy as usize] & (4 >> fx) != 0;
        match (on, e) {
            (true, e) if e > 0.4 => LIT,
            (true, _) => BLOOD,
            (false, e) if e > 0.6 && (x + y) & 1 == 0 => ROOT,
            _ => TAR,
        }
    }
}

/// The wave through the whole animal: the colour of the theme sinks step by
/// step until it is almost black, and rises again.
const WAVE: [f32; 4] = [0.27, 0.34, 0.41, 0.5];
fn sunk(e: f32) -> usize {
    WAVE.iter().filter(|&&at| e > at).count()
}
fn sheen(e: f32) -> u8 {
    [LIT, BLOOD, VEIN, GLINT, ROOT][sunk(e)]
}
/// Characters take the same wave, but stay bright enough to be read.
pub fn letter_ink(e: f32) -> u8 {
    [BONE, LIT, BLOOD, VEIN, VEIN][sunk(e)]
}

/// Five rows, the leftmost pixel in bit 4.
pub type Glyph = [u8; 5];

/// Dingbats at 3x3, light to dense: dot, lozenge, cross, saltire, star,
/// raised hand, box, skull.
const RAMP: [[u8; 3]; 8] = [
    [0, 2, 0],
    [2, 5, 2],
    [2, 7, 2],
    [5, 2, 5],
    [2, 7, 5],
    [5, 7, 2],
    [7, 5, 7],
    [7, 7, 5],
];

fn put(g: &mut Grid, (x, y): (i32, i32), ink: u8, over: impl Fn(u8) -> bool) {
    if (0..N as i32).contains(&x) && (0..N as i32).contains(&y) {
        let p = &mut g[y as usize * N + x as usize];
        if over(*p) {
            *p = ink;
        }
    }
}
fn stamp(g: &mut Grid, x: i32, y: i32, rows: &[u8], front: f32) {
    let w = 8 - rows.iter().max().unwrap().leading_zeros() as i32;
    for plate in [true, false] {
        for (j, bits) in rows.iter().enumerate() {
            for i in 0..w {
                if bits & (1 << (w - 1 - i)) == 0 {
                    continue;
                }
                let (x, y) = (x + i, y + j as i32);
                if plate {
                    for (dx, dy) in [
                        (1, 0),
                        (-1, 0),
                        (0, 1),
                        (0, -1),
                        (1, 1),
                        (-1, 1),
                        (1, -1),
                        (-1, -1),
                    ] {
                        put(g, (x + dx, y + dy), EDGE, |_| true);
                    }
                } else {
                    let away = ((i + j as i32) as f32 - front).abs();
                    put(g, (x, y), letter_ink(0.7 - away * 0.09), |_| true);
                }
            }
        }
    }
}
pub fn keyline(g: &mut Grid) {
    let old = *g;
    for i in 0..N * N {
        if old[i] != 0 {
            continue;
        }
        let (x, y) = (i % N, i / N);
        if (x > 0 && old[i - 1] > EDGE)
            || (x < N - 1 && old[i + 1] > EDGE)
            || (y > 0 && old[i - N] > EDGE)
            || (y < N - 1 && old[i + N] > EDGE)
        {
            g[i] = EDGE;
        }
    }
}

/// How a body plan is laid on the grid.
#[derive(Clone, Copy)]
pub enum Pose {
    Plain,
    FlipX,
    FlipY,
    Turn,
}
impl Pose {
    pub fn lay(self, g: Grid) -> Grid {
        match self {
            Self::Plain => g,
            Self::FlipX => flip_x(g),
            Self::FlipY => flip_y(g),
            Self::Turn => turn(g),
        }
    }
}
fn flip_x(g: Grid) -> Grid {
    std::array::from_fn(|i| g[i / N * N + N - 1 - i % N])
}
fn flip_y(g: Grid) -> Grid {
    std::array::from_fn(|i| g[(N - 1 - i / N) * N + i % N])
}
fn turn(g: Grid) -> Grid {
    std::array::from_fn(|i| g[i % N * N + i / N])
}

/// Remove drops of fewer than `min` pixels that touch nothing.
pub fn cohere(g: &mut Grid, min: usize) {
    let mut seen = [false; N * N];
    for start in 0..N * N {
        if seen[start] || g[start] <= EDGE {
            continue;
        }
        let (mut blob, mut head) = (vec![start], 0);
        seen[start] = true;
        while head < blob.len() {
            let (x, y) = (blob[head] % N, blob[head] / N);
            head += 1;
            for j in y.saturating_sub(1)..=(y + 1).min(N - 1) {
                for i in x.saturating_sub(1)..=(x + 1).min(N - 1) {
                    let k = j * N + i;
                    if !seen[k] && g[k] > EDGE {
                        seen[k] = true;
                        blob.push(k);
                    }
                }
            }
        }
        if blob.len() < min {
            blob.iter().for_each(|&k| g[k] = 0);
        }
    }
}

/// Tissue has inertia: a pixel that would hold an ink for fewer than `hold`
/// frames keeps its previous one. Removes shimmer without blurring motion.
pub fn settle(frames: &mut [Grid], hold: usize) {
    let n = frames.len();
    if n < hold * 3 {
        return;
    }
    for i in 0..N * N {
        for _ in 0..12 {
            let v: Vec<u8> = frames.iter().map(|f| f[i]).collect();
            let Some(first) = (0..n).find(|&k| v[k] != v[(k + n - 1) % n]) else {
                break;
            };
            let (mut k, mut calm) = (0, true);
            while k < n {
                let ink = v[(first + k) % n];
                let mut len = 1;
                while k + len < n && v[(first + k + len) % n] == ink {
                    len += 1;
                }
                if len < hold {
                    let before = frames[(first + k + n - 1) % n][i];
                    for j in 0..len {
                        frames[(first + k + j) % n][i] = before;
                    }
                    calm = false;
                }
                k += len;
            }
            if calm {
                break;
            }
        }
    }
}
