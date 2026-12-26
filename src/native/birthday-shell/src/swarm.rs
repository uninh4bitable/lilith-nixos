//! How the bar hides: it drags itself off to both sides and over the edge of the screen, as a slug
//! does, by waves that run through it. How it comes back: it wells up and draws itself together.
//!
//! It never falls to pieces that would have to be put together again. All there is here is where each
//! place of the one outline (body.rs) has got to: heaps that move apart, and between them the same
//! flesh drawn out into necks, as thin as it is long, until one tears. At 0 nothing is moved at all, so
//! there is no moment at which the bar takes the place of something else.
use crate::flesh::Dice;
use crate::grid::CW;
use std::f32::consts::TAU;

/// Seconds that it takes to go, to come, and to come when it is wanted for a panel.
const GOES: f32 = 1.45;
const COMES: f32 = 1.15;
const HURRIES: f32 = 0.55;
/// It is still whole enough to be read up to here.
pub const READ: f32 = 0.10;

/// Places along it that are worked out for a frame.
const PLACES: usize = 128;
/// The waves that it moves by: how long, how fast, and how far they push, in pixels.
const LONG: f32 = 128.0;
const FAST: f32 = 235.0;
const PUSH: f32 = 6.5;
/// How much higher than it was it gets where it is pushed together: it is heavy, and rather spreads.
const HIGH: f32 = 1.04;
/// A neck this thin tears.
const TEARS: f32 = 0.13;

pub fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

struct Heap {
    /// Its place in the bar, from -1 to 1.
    home: f32,
    /// Where it goes, in pixels, and when.
    away: f32,
    late: f32,
    phase: f32,
}

/// Where a place of the bar has got to, how much is left of its height, and how far down it is.
#[derive(Clone, Copy, Default)]
struct Place {
    x: f32,
    full: f32,
    sunk: f32,
}

pub struct Swarm {
    /// 0: it is whole. 1: nothing of it is left.
    pub gone: f32,
    pub hides: bool,
    /// Which way it crawls: 1 is away.
    heading: f32,
    /// Between which parts of its way it goes under the edge.
    sinks: (f32, f32),
    heaps: Vec<Heap>,
    places: [Place; PLACES + 1],
    /// Half its width, in pixels.
    half: f32,
}

impl Swarm {
    pub fn new() -> Self {
        Self {
            gone: 0.0,
            hides: false,
            heading: 1.0,
            sinks: (0.0, 1.0),
            heaps: vec![],
            places: [Place::default(); PLACES + 1],
            half: 300.0,
        }
    }

    pub fn moves(&self) -> bool {
        self.gone != f32::from(u8::from(self.hides))
    }

    /// Sends it off, or calls it back; in the middle of it it only turns around.
    pub fn hide(&mut self, hides: bool, d: &mut Dice) {
        self.hides = hides;
        if self.gone > 0.0 && self.gone < 1.0 {
            return;
        }
        self.heading = if hides { 1.0 } else { -1.0 };
        self.sinks = (0.52, 1.0);
        // One half each way: it is torn in the middle, and what is behind is dragged along.
        self.heap(4, d, |home, d| {
            let far = home.abs();
            (
                home.signum() * (118.0 + 120.0 * far + d.between(0.0, 40.0)),
                0.20 * (1.0 - far) + d.between(0.0, 0.05),
            )
        });
    }

    /// It is wanted for a panel: it does not come from the sides, but up from under it, in lobes. `first`:
    /// the places in pixels where it is needed at once, or else the middle.
    pub fn well(&mut self, first: &[f32], d: &mut Dice) {
        let half = self.half;
        self.sinks = (0.05, 0.90);
        self.heap(5, d, |home, d| {
            let far = first
                .iter()
                .map(|x| (home - x / half).abs())
                .reduce(f32::min)
                .unwrap_or(home.abs());
            (
                home * half * -0.22,
                // The middle at once: who has pressed a key wants to see it.
                0.38 * (1.0 - far.min(1.0)) + d.between(0.02, 0.09),
            )
        });
    }

    fn heap(&mut self, many: usize, d: &mut Dice, goes: impl Fn(f32, &mut Dice) -> (f32, f32)) {
        self.heaps.clear();
        for n in 0..many {
            let home = (2.0 * n as f32 + 1.0 + d.between(-0.32, 0.32)) / many as f32 - 1.0;
            let (away, late) = goes(home, d);
            self.heaps.push(Heap {
                home,
                away,
                late,
                phase: d.between(0.0, TAU),
            });
        }
    }

    pub fn settle(&mut self) {
        self.gone = f32::from(u8::from(self.hides));
    }

    /// How far it gets to either side, in pixels.
    pub fn reach(&self) -> f32 {
        let far = |h: &Heap| (h.home.signum() * self.half + h.away).abs() + 60.0;
        self.heaps.iter().map(far).fold(0.0, f32::max)
    }

    pub fn step(&mut self, dt: f32, wanted: bool) {
        let to = f32::from(u8::from(self.hides));
        let long = match (self.hides, wanted) {
            (true, _) => GOES,
            (_, true) => HURRIES,
            _ => COMES,
        };
        self.gone += (to - self.gone).clamp(-dt / long, dt / long);
        self.heading += (2.0 * to - 1.0 - self.heading) * (dt * 7.0).min(1.0);
    }

    /// Where all of it is now. `half` and `high` are the size of what it is, in pixels.
    pub fn crawl(&mut self, half: f32, high: f32, time: f32) {
        self.half = half;
        let torn = smooth(0.0, 0.22, self.gone);
        // Of one heap, at a place that is so far from its middle: shift, height, depth.
        let of = |h: &Heap, off: f32| {
            let p = smooth(h.late, h.late + 0.75, self.gone);
            let way = h.away.signum();
            // Its outer end is ahead of the rest of it, on the way: not where it sets out or arrives.
            // So what is still to be seen is always one piece, around the middle.
            let ahead =
                (off * h.home.signum() / 120.0).clamp(-1.0, 1.0) * (5.0 * p * (1.0 - p)).min(1.0);
            // What it is made of runs through it in waves, and each carries it on a little.
            let wave =
                ((off * way * self.heading / LONG - time * FAST / LONG) * TAU + h.phase).sin();
            // It gets flatter and longer the further it is, and its outer end goes over the edge first.
            let melts = smooth(0.15, 0.95, p);
            (
                h.away * p + off * 0.34 * melts + wave * way * self.heading * PUSH * torn,
                1.0 - 0.38 * melts,
                smooth(self.sinks.0, self.sinks.1, p + 0.20 * ahead) * (high + 14.0),
            )
        };
        let step = 2.0 * half / PLACES as f32;
        let (mut i, mut least) = (0, f32::MIN);
        for (n, place) in self.places.iter_mut().enumerate() {
            let x = n as f32 * step - half;
            let u = x / half;
            while i + 2 < self.heaps.len() && u > self.heaps[i + 1].home {
                i += 1;
            }
            let Some([a, b]) = self.heaps.get(i..i + 2) else {
                return;
            };
            // Between two of them it is drawn out, most of all half way.
            let t = smooth(0.18, 0.82, (u - a.home) / (b.home - a.home));
            let (p, q) = (of(a, x - a.home * half), of(b, x - b.home * half));
            // However hard it is pushed together, it does not fold over itself.
            let to = (x + mix(p.0, q.0, t)).max(least);
            least = to + 0.05 * step;
            *place = Place {
                x: to,
                full: mix(p.1, q.1, t),
                sunk: mix(p.2, q.2, t),
            };
        }
        // None of it gets lost: as much longer as it is, so much thinner it is.
        let before = self.places;
        for (n, place) in self.places.iter_mut().enumerate() {
            let (a, b) = (n.saturating_sub(1), (n + 1).min(PLACES));
            let drawn = (before[b].x - before[a].x) / ((b - a) as f32 * step);
            let thin = drawn.max(0.78).powf(-0.85);
            place.full *= mix(1.0, thin * smooth(TEARS, TEARS * 2.4, thin), torn);
        }
    }

    /// Where a place of the bar is now, and how full it is there.
    pub fn at(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let at = ((x / self.half + 1.0) / 2.0 * PLACES as f32).clamp(0.0, PLACES as f32 - 0.01);
        let (n, t) = (at as usize, at.fract());
        let (a, b) = (self.places[n], self.places[n + 1]);
        let full = mix(a.full, b.full, t);
        // What lies beyond its ends goes with them.
        let over = x - x.clamp(-self.half, self.half);
        (
            mix(a.x, b.x, t) + over,
            y * full.min(HIGH) - mix(a.sunk, b.sunk, t),
            full,
        )
    }
}

/// So many characters for so many pixels to either side.
pub fn cells(reach: f32) -> usize {
    2 * (reach / CW as f32).ceil() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One body all the way: no place of it overtakes another or jumps, it is the bar itself at the
    /// one end, and all of it is under the edge at the other.
    #[test]
    fn whole() {
        let mut d = Dice(77);
        for turn in 0..40 {
            let mut s = Swarm::new();
            s.hide(true, &mut d);
            if turn % 2 == 1 {
                s.gone = 1.0;
                s.hide(false, &mut d);
                s.well([&[][..], &[-210.0, 40.0]][turn / 2 % 2], &mut d);
            }
            let mut before: Vec<(f32, f32, f32)> = vec![];
            for n in 0..=400 {
                s.gone = n as f32 / 400.0;
                s.crawl(390.0, 50.0, 3.0 + n as f32 / 260.0);
                let now: Vec<_> = (-390..=390).map(|x| s.at(x as f32, 50.0)).collect();
                for p in now.windows(2) {
                    let (x, y) = (p[1].0 - p[0].0, p[1].1 - p[0].1);
                    assert!(
                        (0.0..14.0).contains(&x) && y.abs() < 7.0,
                        "{turn} {n} {x} {y}"
                    );
                }
                for (a, b) in now.iter().zip(&before) {
                    let far = (a.0 - b.0).hypot(a.1 - b.1);
                    assert!(far < 6.0, "{turn} {n} {far}");
                }
                match n {
                    0 => assert!((-390..=390).zip(&now).all(|(x, p)| {
                        (p.0 - x as f32).abs() < 0.1 && (p.1 - 50.0).abs() < 0.1
                    })),
                    400 => assert!(now.iter().all(|p| p.1 < 0.0)),
                    _ => {}
                }
                before = now;
            }
        }
    }
}
