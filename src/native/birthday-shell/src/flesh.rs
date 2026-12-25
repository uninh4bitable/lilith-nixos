//! What flesh looks like: which character is as bright as it is, and what a picture and a gauge are
//! made of. And the dead city behind the lock: that is laid once, and then only lit. Each cell knows
//! how far across its tube it lies, how far along, and which way across points. (The bar and its
//! panels are body.rs: there it is laid anew for every frame.)
use crate::grid::*;
use std::f32::consts::TAU;

pub struct Dice(pub u32);
impl Dice {
    pub fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.roll()
    }
}

pub fn hash(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ h >> 13
}

#[derive(Clone, Copy, Default)]
struct Meat {
    /// 0: none.
    tube: u8,
    kind: u8,
    /// Across the tube, -127 to 127.
    across: i8,
    /// Which way `across` points, 256 to a turn.
    way: u8,
    /// Along it, in bulges, 32 to one.
    along: u16,
    grain: u8,
    /// When it grows, 0 first.
    order: u8,
}

/// The characters of each shade, by how many dots they have. Which one of them is up to the place on
/// the tube, so they travel with what the tube swallows.
const LETTERS: [[u8; 64]; SHADES as usize] = {
    let sets: [&[u8]; SHADES as usize] = [
        b" ",
        b".:",
        b"-~^",
        b"!\"',",
        b"()<>{}",
        b"+irvx",
        b"=?YfJLc1",
        b"aknotuwsz",
        b"CTV%Xhpqy",
        b"3PSU269Ab",
        b"58GHNQWZ",
        b"#@B0MDR",
    ];
    // Over and over, so that no place on the flesh has to be divided.
    let mut all = [[0; 64]; SHADES as usize];
    let mut i = 0;
    while i < 64 * sets.len() {
        let set = sets[i / 64];
        all[i / 64][i % 64] = set[i % 64 % set.len()] - b' ';
        i += 1;
    }
    all
};

/// One of the characters of that shade.
fn sign(shade: u8, place: u32) -> u8 {
    LETTERS[shade as usize][place as usize & 63]
}

struct Drip {
    x: i32,
    top: f32,
    y: f32,
    long: f32,
    speed: f32,
    wait: f32,
}

pub struct Flesh {
    w: usize,
    h: usize,
    meat: Vec<Meat>,
    inside: Vec<bool>,
    /// Where the words go: nothing grows in the oval that fits in there.
    words: [i32; 4],
    /// What stands behind it all, and what is there before it grows and after it has rotted.
    back: Vec<Cell>,
    void: Cell,
    /// How much it hurts just now: it goes through the flesh as light.
    pub pain: f32,
    drips: Vec<Drip>,
    dice: Dice,
    turn: [(f32, f32); 256],
}

/// Wet flesh that faces this way, `y` downwards: a broad light from the upper left, and a second,
/// tighter one that slides over it.
pub fn relief(x: f32, y: f32, z: f32) -> f32 {
    let lit = (-0.38 * x - 0.70 * y + 0.60 * z).max(0.0);
    let wet = (-0.22 * x - 0.44 * y + 0.87 * z).max(0.0).powi(30);
    0.10 + 0.62 * lit + 0.50 * wet
}

/// The character that is as bright as that. Which one of them is up to the place on the flesh.
pub fn letter(kind: u8, light: f32, place: u32) -> Cell {
    let grain = ((place >> 16 & 255) as f32 / 255.0 - 0.5) * 0.05;
    let shade = ((light + grain) * f32::from(SHADES)).clamp(0.0, f32::from(SHADES) - 1.0) as u8;
    Cell {
        glyph: sign(shade, place),
        part: 0,
        ink: FLESH + kind * SHADES + shade,
        ground: UNDER + kind * SHADES + shade,
        ..Cell::default()
    }
}

struct Tube {
    kind: u8,
    r: f32,
    bulge: f32,
}

impl Flesh {
    /// A whole screen of it: a dead city that it has grown over, with a hole in the middle for the
    /// words.
    pub fn world(w: usize, h: usize, words: [i32; 4], seed: u32) -> Self {
        let mut f = Flesh {
            w,
            h,
            meat: vec![Meat::default(); w * h],
            inside: vec![true; w * h],
            words,
            back: vec![],
            void: Cell {
                ground: GROUND,
                ..Cell::default()
            },
            pain: 0.0,
            drips: vec![],
            dice: Dice(seed | 1),
            turn: std::array::from_fn(|i| (i as f32 / 256.0 * TAU).sin_cos()),
        };
        let (pw, ph) = ((w * CW) as f32, (h * CH) as f32);
        for (i, meat) in f.meat.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let rise = 1.0 - y as f32 / h as f32;
            let side = (x as f32 / w as f32 * 2.0 - 1.0).abs();
            meat.grain = (hash(x as u32, y as u32) >> 9) as u8;
            meat.order = ((rise * 0.85 + (1.0 - side) * 0.15) * 215.0) as u8
                + (hash(y as u32, x as u32) % 40) as u8;
        }
        f.back = f.ruins();
        let mut id = 1u8;
        // It climbs: from the ground, up along what still stands.
        for n in 0..18 {
            let side = if n % 2 == 0 { -1.0 } else { 1.0 };
            let out = f.dice.between(0.52, 1.02);
            let r = f.dice.between(9.0, 27.0);
            let (mut x, mut y) = (pw * (0.5 + side * out * 0.5), ph - 40.0);
            let top = ph * f.dice.between(0.02, 0.62);
            let (a, b, fold) = (
                f.dice.between(0.0, TAU),
                f.dice.between(0.0, TAU),
                f.dice.between(90.0, 210.0),
            );
            let mut path = vec![];
            let mut heading = -TAU / 4.0;
            while y > top && path.len() < 2400 {
                let u = path.len() as f32 * 1.5;
                heading = -TAU / 4.0
                    + 1.25 * (u / fold * TAU + a).sin()
                    + 0.55 * (u / fold * 2.3 + b).sin();
                x += heading.cos() * 1.5;
                y += heading.sin() * 1.5;
                path.push((x, y));
            }
            let _ = heading;
            f.lay(
                id,
                &Tube {
                    kind: [3, 0, 2, 1, 0, 3][n % 6],
                    r,
                    bulge: r * 1.5,
                },
                &path,
            );
            id = id.wrapping_add(1).max(1);
        }
        // It hangs, from one side to the other of what is not there any more.
        for n in 0..12 {
            let side = if n % 2 == 0 { 0.0 } else { pw };
            let away = |f: &mut Self, a: f32, b: f32| (side - f.dice.between(a, b) * pw).abs();
            let (x0, x1) = (away(&mut f, -0.02, 0.10), away(&mut f, 0.14, 0.36));
            let (y0, y1) = (
                f.dice.between(-20.0, ph * 0.4),
                f.dice.between(-30.0, ph * 0.12),
            );
            let sag = f.dice.between(30.0, 230.0);
            let steps = ((x1 - x0).abs() / 1.0) as usize + (sag as usize);
            let path: Vec<_> = (0..=steps)
                .map(|i| {
                    let u = i as f32 / steps as f32;
                    (
                        x0 + (x1 - x0) * u,
                        y0 + (y1 - y0) * u + 4.0 * sag * u * (1.0 - u),
                    )
                })
                .collect();
            let r = if n % 3 == 0 {
                f.dice.between(10.0, 17.0)
            } else {
                5.5
            };
            f.lay(
                id,
                &Tube {
                    kind: [1, 3, 1, 0][n % 4],
                    r,
                    bulge: if r > 6.0 { r * 1.5 } else { 60.0 },
                },
                &path,
            );
            id = id.wrapping_add(1).max(1);
        }
        // And it lies on the ground, the nearest lowest and thickest.
        for n in 0..5 {
            let r = [19.0, 26.0, 34.0, 44.0, 58.0][n];
            let base = ph - [205.0, 160.0, 112.0, 62.0, 4.0][n];
            let fold = r * f.dice.between(3.4, 4.2);
            let phase = f.dice.between(0.0, TAU);
            let path: Vec<_> = (0..((pw + 160.0) / 1.2) as usize)
                .map(|i| {
                    let x = i as f32 * 1.2 - 80.0;
                    let a = x / fold * TAU + phase;
                    let side = ((x / pw - 0.5).abs() * 2.0).powi(3);
                    (
                        x + (2.0 * a).sin() * fold * 0.17,
                        base - side * 90.0 + a.sin() * r * 1.05,
                    )
                })
                .collect();
            f.lay(
                id,
                &Tube {
                    kind: [3, 2, 0, 1, 0][n],
                    r,
                    bulge: r * 1.5,
                },
                &path,
            );
            id = id.wrapping_add(1).max(1);
        }
        for _ in 0..16 {
            let x = f.dice.between(0.0, pw);
            let side = ((x / pw - 0.5).abs() * 2.0).powi(2);
            let y = ph - f.dice.between(30.0, 190.0 + 340.0 * side);
            for _ in 0..f.dice.between(3.0, 9.0) as usize {
                let r = f.dice.between(6.0, 21.0);
                let (dx, dy) = (f.dice.between(-34.0, 34.0), f.dice.between(-28.0, 28.0));
                let kind = if f.dice.roll() < 0.6 { 2 } else { 1 };
                f.lay(
                    id,
                    &Tube {
                        kind,
                        r,
                        bulge: 1e5,
                    },
                    &[(x + dx, y + dy)],
                );
            }
            id = id.wrapping_add(1).max(1);
        }
        for _ in 0..w / 7 {
            let drip = f.drip(true);
            f.drips.push(drip);
        }
        f
    }

    /// What is left of the houses: two rows of them, against a sky with nothing in it.
    fn ruins(&mut self) -> Vec<Cell> {
        let (w, h) = (self.w as i32, self.h as i32);
        let mut back = vec![
            Cell {
                ground: GROUND,
                ..Cell::default()
            };
            self.w * self.h
        ];
        for row in 0..2 {
            let mut x = -(self.dice.between(0.0, 20.0) as i32);
            while x < w {
                let wide = self.dice.between(13.0, 34.0) as i32;
                let side = ((x + wide / 2) as f32 / w as f32 * 2.0 - 1.0).abs();
                let tall = (h as f32
                    * (0.18 + 0.52 * side.powf(1.4))
                    * self.dice.between(0.65, 1.15)
                    * [1.1, 0.8][row]) as i32;
                let bite = self.dice.between(0.0, wide as f32) as i32;
                for col in x.max(0)..(x + wide).min(w) {
                    // The top has fallen in, most of all around one place.
                    let gone = 9 - ((col - x - bite).abs()).min(9)
                        + (hash(col as u32, row as u32 + 9) % 3) as i32;
                    let top = h - tall + gone;
                    for y in top.max(0)..h {
                        let (u, v) = (col - x, y - (h - tall));
                        let window = u % 5 > 1 && u < wide - 2 && v % 5 > 2;
                        let lit = window && hash((u / 5 + x) as u32, (v / 5) as u32) % 61 == 0;
                        let edge = u == 0 || u == wide - 1 || y == top;
                        let grain = hash(col as u32, y as u32) % 7;
                        let shade = if lit {
                            9
                        } else if window {
                            0
                        } else if edge {
                            5 + row as u8
                        } else {
                            3 + row as u8 + u8::from(grain == 0)
                        };
                        let glyph = if edge && u == 0 {
                            b'|' - b' '
                        } else {
                            sign(shade, grain)
                        };
                        let kind = if lit { 0 } else { 3 };
                        back[(y * w + col) as usize] = Cell {
                            glyph,
                            part: 0,
                            ink: FLESH + kind * SHADES + shade,
                            ground: GROUND,
                            ..Cell::default()
                        };
                    }
                }
                x += wide + self.dice.between(0.0, 6.0) as i32;
            }
        }
        for (i, cell) in back.iter_mut().enumerate() {
            if self.wordy(i as i32 % w, i as i32 / w) {
                *cell = Cell {
                    ground: GROUND,
                    ..Cell::default()
                };
            }
        }
        back
    }

    pub fn fits(&self, w: usize, h: usize) -> bool {
        (self.w, self.h) == (w, h)
    }

    fn wordy(&self, x: i32, y: i32) -> bool {
        let [left, top, right, foot] = self.words;
        if left >= right {
            return false;
        }
        let (dx, dy) = (
            (2 * x - left - right) as f32 / (right - left) as f32,
            (2 * y - top - foot) as f32 / (foot - top) as f32,
        );
        // A torn edge, not a drawn one.
        dx.powi(4) + dy.powi(4) < 0.93 + 0.07 * (dy * 23.0 + dx * 31.0).sin()
    }

    fn drip(&mut self, early: bool) -> Drip {
        // They hang from the underside of the upper rim.
        let x = self.dice.between(3.0, self.w as f32 - 3.0) as i32;
        let mut top = 0;
        for y in 0..self.h * 2 / 3 {
            if self.meat[y * self.w + x as usize].tube != 0 {
                top = y;
            } else if top > 0 && y > top + 2 {
                break;
            }
        }
        let wait = self.dice.between(if early { 0.0 } else { 0.4 }, 5.0);
        Drip {
            x,
            top: top as f32,
            y: top as f32,
            long: self.dice.between(2.0, 7.0),
            speed: self.dice.between(0.6, 1.8),
            wait,
        }
    }

    fn lay(&mut self, id: u8, tube: &Tube, path: &[(f32, f32)]) {
        let mut near = vec![f32::MAX; self.w * self.h];
        let mut run = 0.0;
        let length = path.len() as f32 * 1.5;
        for (i, &(x, y)) in path.iter().enumerate() {
            let (bx, by) = if i > 0 { path[i - 1] } else { (x, y) };
            run += (x - bx).hypot(y - by);
            // It thins towards both ends.
            let end = (i as f32 * 1.5).min(length - i as f32 * 1.5);
            let r = if path.len() == 1 {
                tube.r
            } else {
                tube.r * (0.3 + 0.7 * (end / (tube.r * 2.0)).min(1.0).sqrt())
            };
            let heading = (y - by).atan2(x - bx);
            let (cols, rows) = ((r / CW as f32) as i32 + 1, (r / CH as f32) as i32 + 1);
            let (cx, cy) = ((x / CW as f32) as i32, (y / CH as f32) as i32);
            for row in (cy - rows).max(0)..=(cy + rows).min(self.h as i32 - 1) {
                for col in (cx - cols).max(0)..=(cx + cols).min(self.w as i32 - 1) {
                    let (dx, dy) = (
                        (col as f32 + 0.5) * CW as f32 - x,
                        (row as f32 + 0.5) * CH as f32 - y,
                    );
                    let d = dx.hypot(dy);
                    let at = row as usize * self.w + col as usize;
                    if d >= r || d >= near[at] || self.wordy(col, row) {
                        continue;
                    }
                    near[at] = d;
                    let side = if path.len() == 1 || dy * heading.cos() - dx * heading.sin() >= 0.0
                    {
                        1.0
                    } else {
                        -1.0
                    };
                    let way = if side > 0.0 {
                        dy.atan2(dx)
                    } else {
                        (-dy).atan2(-dx)
                    };
                    let meat = &mut self.meat[at];
                    *meat = Meat {
                        tube: id,
                        kind: tube.kind,
                        across: (side * d / r * 127.0) as i8,
                        way: (way.rem_euclid(TAU) / TAU * 256.0) as u8,
                        along: (run / tube.bulge * 32.0) as u16,
                        ..*meat
                    };
                }
            }
        }
    }

    /// How far along its tube a place is just now, where on the bulge, and how thick it is there.
    fn gut(&self, meat: &Meat, time: f32) -> (f32, f32, f32) {
        let id = u32::from(meat.tube);
        let flow = time * (0.16 + 0.04 * (id % 4) as f32) * if id % 2 == 0 { 1.0 } else { -1.0 };
        let along = f32::from(meat.along) / 32.0 - flow;
        // Every bulge is round, and a crease parts it from the next.
        let bulge = along.rem_euclid(1.0) * 2.0 - 1.0;
        let (swell, _) =
            self.turn[((along * 0.31 + time * 0.23).rem_euclid(1.0) * 256.0) as usize & 255];
        let girth = (1.0 - bulge.powi(4) * 0.34) * (0.93 + 0.07 * swell);
        (along, bulge, girth)
    }

    /// Lights it at `time`. `grown` and `rotted` go from 0 to 1 as the panel opens and closes.
    pub fn light(&mut self, grid: &mut Grid, time: f32, grown: f32, rotted: f32) {
        let throb = 0.05 * (-((time % 1.3 - 0.12) / 0.09).powi(2)).exp() + 0.4 * self.pain;
        let front = grown * 290.0;
        let step = (time * 9.0) as u32;
        for (i, meat) in self.meat.iter().enumerate() {
            let order = f32::from(meat.order);
            let bare = Cell {
                ground: if self.inside[i] { GROUND } else { CLEAR },
                ..Cell::default()
            };
            if order > front {
                grid.cells[i] = self.void;
                continue;
            }
            // It comes apart from the top, a character at a time.
            if rotted > 0.0 && 255.0 - order + f32::from(meat.grain) * 0.35 < rotted * 345.0 {
                grid.cells[i] = self.void;
                continue;
            }
            if meat.tube == 0 {
                grid.cells[i] = self.back.get(i).copied().unwrap_or(bare);
                continue;
            }
            let (along, bulge, girth) = self.gut(meat, time);
            let across = f32::from(meat.across) / 127.0 / girth;
            let light = if across.abs() >= 1.0 {
                0.0
            } else {
                let up = (1.0 - across * across).sqrt();
                let (ny, nx) = self.turn[meat.way as usize];
                let lean = bulge.powi(3) * 1.1;
                let long = (1.0 + lean * lean).sqrt();
                let (x, y, z) = (
                    (nx * across - ny * lean) / long,
                    (ny * across + nx * lean) / long,
                    up / long,
                );
                relief(x, y, z) + throb
            };
            let grain = f32::from(meat.grain) / 255.0 - 0.5;
            let mut shade = ((light + grain * 0.05) * f32::from(SHADES))
                .clamp(0.0, f32::from(SHADES) - 1.0) as u8;
            let mut dirt = 0;
            if rotted > 0.0 {
                shade = (f32::from(shade) * (1.0 - rotted * 0.8)) as u8;
            }
            // What has only just grown is raw and has not settled on a letter.
            if front - order < 34.0 && grown < 1.0 {
                shade = shade.max(SHADES - 4);
                dirt = step;
            }
            let place = place(meat, along, dirt);
            grid.cells[i] = Cell {
                glyph: sign(shade, place),
                part: 0,
                ink: FLESH + meat.kind * SHADES + shade,
                ground: UNDER + meat.kind * SHADES + shade,
                ..Cell::default()
            };
        }
        if rotted > 0.0 || grown < 1.0 {
            return;
        }
        self.drops(|x, y, cell| grid.put(x, y, cell));
    }

    /// What drips from it, where nothing is in the way.
    pub fn drops(&self, mut put: impl FnMut(i32, i32, Cell)) {
        for drip in &self.drips {
            if drip.wait > 0.0 {
                continue;
            }
            let from = (drip.y - drip.long).max(drip.top) as i32;
            for y in from..=drip.y as i32 {
                let Some(i) = (y >= 0 && (y as usize) < self.h)
                    .then(|| y as usize * self.w + drip.x as usize)
                else {
                    continue;
                };
                if self.meat[i].tube == 0 && self.inside[i] && !self.wordy(drip.x, y) {
                    let tip = y == drip.y as i32;
                    let c = if tip {
                        if drip.y.fract() < 0.5 { 'o' } else { '0' }
                    } else if y == from {
                        '\''
                    } else if (y + drip.x) % 3 == 0 {
                        ':'
                    } else {
                        '|'
                    };
                    put(
                        drip.x,
                        y,
                        Cell {
                            glyph: glyph(c),
                            part: 0,
                            ink: FLESH + if tip { 8 } else { 5 },
                            ground: GROUND,
                            ..Cell::default()
                        },
                    );
                }
            }
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.pain *= (-dt * 5.0).exp();
        for n in 0..self.drips.len() {
            let drip = &mut self.drips[n];
            if drip.wait > 0.0 {
                drip.wait -= dt;
                continue;
            }
            // Thick: it hangs, lets go, and falls faster and faster.
            drip.speed += dt * if drip.y - drip.top > 4.0 { 9.0 } else { 0.5 };
            drip.y += drip.speed * dt;
            let (x, y) = (drip.x as usize, drip.y as usize);
            let landed = y + 1 >= self.h
                || (drip.y > drip.top + 6.0
                    && self.meat[(y + 1).min(self.h - 1) * self.w + x].tube != 0);
            if landed {
                self.drips[n] = self.drip(false);
            }
        }
    }
}

/// Which letter a place on a tube has: it travels with what the tube swallows.
fn place(meat: &Meat, along: f32, dirt: u32) -> u32 {
    hash(
        u32::from(meat.tube) * 64 + ((along * 5.0).floor() as i32 as u32 & 63),
        (i32::from(meat.across) / 40 + 4) as u32 + dirt * 977,
    )
}

/// A part of a picture, from black to white, as a letter that is as bright.
pub fn told(v: u8, place: u32) -> Cell {
    let shade = (u32::from(v) * u32::from(SHADES) / 256) as u8;
    Cell {
        glyph: sign(shade, hash(place, 7)),
        part: 0,
        ink: FLESH + shade,
        ground: if shade == 0 { GROUND } else { UNDER + shade },
        ..Cell::default()
    }
}

/// A gauge: a length of gut that is full up to `value`.
pub fn gut(grid: &mut Grid, x: i32, y: i32, w: i32, value: f32, time: f32, kind: u8) {
    let full = value.clamp(0.0, 1.0) * w as f32;
    for col in 0..w {
        for row in 0..2 {
            let lit = (col as f32) < full;
            let wave = (col as f32 / 7.0 * TAU - time * 3.2).sin();
            let shade = if !lit {
                0
            } else if row == 0 {
                (8.6 + 2.8 * wave) as u8
            } else {
                (5.6 + 2.2 * wave) as u8
            };
            let place = hash(
                ((col as f32 - time * 3.6).floor() as i32) as u32,
                row as u32,
            );
            let glyph = if lit {
                sign(shade, place)
            } else if row == 1 {
                b'.' - b' '
            } else {
                0
            };
            let (ink, ground) = (
                FLESH + kind * SHADES + shade.max(3),
                if lit {
                    UNDER + kind * SHADES + shade
                } else {
                    GROUND
                },
            );
            grid.put(
                x + col,
                y + row,
                Cell {
                    glyph,
                    part: 0,
                    ink,
                    ground,
                    ..Cell::default()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `WORLD=FILE.ppm cargo test world`: the lock screen, to look at.
    #[test]
    fn world() {
        let Ok(path) = std::env::var("WORLD") else {
            return;
        };
        let inks = crate::theme::palette(
            &serde_json::json!({"appearance": {"theme": std::env::var("THEME").unwrap_or("rofacale".into())}}),
        );
        let (w, h) = (320usize, 120usize);
        let mut flesh = Flesh::world(w, h, [80, 26, 240, 86], 77);
        let mut grid = Grid::new(w, h);
        flesh.light(&mut grid, 3.0, 1.0, 0.0);
        let start = std::time::Instant::now();
        for i in 0..100 {
            flesh.light(&mut grid, 3.0 + i as f32 * 0.07, 1.0, 0.0);
        }
        println!("{:?} a frame", start.elapsed() / 100);
        let mut pixels = vec![0u32; w * h * CW * CH];
        for (i, cell) in grid.cells.iter().enumerate() {
            paint(
                &mut pixels,
                w * CW,
                (i % w, i / w),
                *cell,
                &inks,
                &Picture::default(),
            );
        }
        let mut out = format!("P6 {} {} 255\n", w * CW, h * CH).into_bytes();
        out.extend(
            pixels
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]),
        );
        std::fs::write(path, out).unwrap();
    }
}
