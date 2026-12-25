//! Pixel stars in two layers at different depths. Nothing here draws: a layer that moved is a
//! list of points, a few bytes per star, instead of a repaint of the whole output.

use crate::ink::Ink;
use crate::plan::{Cells, Clip, Vertex};

/// How much of the canvas motion each layer follows, far to near.
const DEPTH: [f64; 2] = [0.07, 0.2];
/// Stars per million pixels: one-pixel dim ones and two-pixel bright ones.
const DENSITY: [(usize, usize); 2] = [(140, 190), (0, 225)];
/// Pixels a star of the largest size may stick out of the output.
const EDGE: usize = 2;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % below as u64) as usize
    }
}

#[derive(Clone, Copy, Debug)]
struct Star {
    x: i32,
    y: i32,
    size: i32,
    shine: u8,
    colour: [u8; 3],
}

/// Where each layer stands, in whole pixels.
pub type Place = [[i32; 2]; 2];

pub struct Sky {
    /// The field repeats just past the edges of the output, so every star shows once.
    period: [i32; 2],
    edge: i32,
    layers: [Vec<Star>; 2],
    at: [[f64; 2]; 2],
}

impl Sky {
    /// `dot` is the size of a small star in pixels.
    pub fn new(width: usize, height: usize, dot: usize, ink: Ink) -> Sky {
        let edge = EDGE * dot;
        let (w, h) = (width + edge, height + edge);
        let layers = [0, 1].map(|layer: usize| {
            let mut dice = Dice(layer as u64 + 7);
            let (dim, bright) = DENSITY[layer];
            let count = |density: usize| density * width * height / (dot * dot) / 1_000_000;
            let mut some = |count: usize, size: usize, low: usize, span: usize| -> Vec<Star> {
                (0..count)
                    .map(|_| Star {
                        x: dice.roll(w) as i32,
                        y: dice.roll(h) as i32,
                        size: (size * dot) as i32,
                        shine: (low + dice.roll(span)) as u8,
                        colour: [0; 3],
                    })
                    .collect()
            };
            let mut stars = some(count(dim), 1, 88, 8);
            stars.extend(some(count(bright), 2, 190, 61));
            stars
        });
        let mut sky = Sky {
            period: [w as i32, h as i32],
            edge: edge as i32,
            layers,
            at: [[0.0; 2]; 2],
        };
        sky.set_ink(ink);
        sky
    }

    pub fn set_ink(&mut self, ink: Ink) {
        let press = ink.press();
        for star in self.layers.iter_mut().flatten() {
            star.colour = ink.over(ink.at(1, 1), press(star.shine.into()));
        }
    }

    /// The canvas content moved by this many pixels.
    pub fn push(&mut self, by: [f64; 2]) {
        for (at, depth) in self.at.iter_mut().zip(DEPTH) {
            for axis in 0..2 {
                if by[axis].is_finite() {
                    let period = f64::from(self.period[axis]);
                    at[axis] = (at[axis] + by[axis] * depth).rem_euclid(period);
                }
            }
        }
    }

    pub fn place(&self) -> Place {
        self.at.map(|at| at.map(|v| v as i32))
    }

    /// Adds the visible part of a layer at a place: in its colours, or all in one to erase it.
    pub fn scatter(
        &self,
        layer: usize,
        place: &Place,
        only: Option<[u8; 3]>,
        clip: &Clip,
        cells: &Cells,
        out: &mut Vec<Vertex>,
    ) {
        let [dx, dy] = place[layer];
        out.reserve(self.layers[layer].len());
        for star in &self.layers[layer] {
            let wrap = |v: i32, period: i32| if v >= period { v - period } else { v };
            let x = wrap(star.x + dx, self.period[0]) - self.edge;
            let y = wrap(star.y + dy, self.period[1]) - self.edge;
            let (size, colour) = (star.size, only.unwrap_or(star.colour));
            let [r, g, b] = colour;
            if clip.holds(x, y, size, size) && cells.free(x, y, size) {
                out.push(Vertex::new(x, y, [r, g, b, size as u8]));
                continue;
            }
            // Cut by a window, by the edge or by the object: whatever is left of it.
            for y in y..y + size {
                for x in x..x + size {
                    if clip.holds(x, y, 1, 1) && cells.free(x, y, 1) {
                        out.push(Vertex::new(x, y, [r, g, b, 1]));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::WHITE;

    #[test]
    fn the_sky_is_sparse_and_as_dense_on_any_output() {
        for (w, h, dot) in [(1920, 1080, 1), (3840, 2160, 2), (1080, 1920, 1)] {
            let sky = Sky::new(w, h, dot, WHITE);
            let count: usize = sky.layers.iter().map(Vec::len).sum();
            assert!((1100..1200).contains(&count), "{w}x{h}: {count}");
        }
    }

    #[test]
    fn near_stars_move_more_and_places_stay_in_range() {
        let mut sky = Sky::new(1920, 1080, 1, WHITE);
        sky.push([100.0, -100.0]);
        let [far, near] = sky.place();
        assert_eq!((far[0], near[0]), (7, 20));
        for _ in 0..1000 {
            sky.push([-937.0, 1311.0]);
            for at in sky.place() {
                assert!((0..sky.period[0]).contains(&at[0]) && (0..sky.period[1]).contains(&at[1]));
            }
        }
        sky.push([f64::NAN, f64::INFINITY]);
        assert!(sky.at.iter().flatten().all(|v| v.is_finite()));
    }
}
