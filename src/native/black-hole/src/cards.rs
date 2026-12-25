//! Stored windows on their orbits around the hole that is the pupil, to pick one from.
//!
//! The orbits lie in depth: before the hole a card is near and large, behind it far and small, and there the hole
//! bends its light. They go around as Kepler has it, the inner ones faster; only slowly, and they wait
//! under the pointer, so that one can be hit.

use std::f64::consts::TAU;

use crate::hole::Look;

/// How many share an orbit before there is a second one.
const CROWD: usize = 9;
/// The orbits: half axes in shares of the output's sides, and how deep they are, as a share of the first.
const ORBITS: [[f64; 3]; 3] = [
    [0.372, 0.262, 0.62],
    [0.215, 0.150, 0.62],
    [0.395, 0.285, 0.62],
];
/// From how far away all this is seen, in widths of the output.
pub const EYE: f64 = 0.92;
/// Radians a second out there.
const SPEED: f64 = 0.14;
/// Seconds until one is out, or in again; and how far around the hole that takes it.
const RISE: f64 = 0.95;
/// They come one after the other: how much of that time the last one is late. Each flies a little too far, and floats.
const QUEUE: f64 = 0.42;
const OVER: f64 = 0.34;
const FLOAT: [f64; 3] = [2.6, 5.0, 26.0];
const WOUND: f64 = 3.6;
/// How far a card turns with its orbit, in radians.
const YAW: f64 = 0.52;
/// The share of the bending of light that a card gets: with all of it nobody could read one behind the hole.
pub const BENT: f64 = 0.40;

#[derive(Clone, Debug)]
pub struct Card {
    pub key: u64,
    /// Pixels of the picture, and of the text below it.
    pub size: [f64; 2],
    pub label: [f64; 2],
    /// 0 to 1: how much it is the chosen one.
    pub chosen: f64,
    orbit: usize,
    angle: f64,
    /// 0 to 1: how much later than the first one it comes.
    late: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// The middle as it is seen, and the size of the picture there.
    pub at: [f64; 2],
    pub size: [f64; 2],
    /// The middle in space: pixels from the hole, right, down and towards us; the size, and how far it is turned.
    pub space: [f64; 3],
    pub card: [f64; 2],
    pub yaw: f64,
    /// -1 behind the hole, 1 before it.
    pub depth: f64,
    /// 0 to 1: how much of it is there.
    pub there: f64,
}

/// Where a point in space is seen, from a hole of radius `r_s`: nearer is larger, and light that passes the hole on
/// its way here is bent. As `seen` of the shader in `gl`.
pub fn seen(space: [f64; 3], eye: f64, r_s: f64) -> [f64; 2] {
    let near = eye / (eye - space[2]).max(0.2 * eye);
    let [x, y] = [space[0] * near, space[1] * near];
    let off = x.hypot(y).max(1e-3);
    let ring = 2.0 * r_s * (-space[2]).max(0.0) * BENT;
    let out = 0.5 * (off + (off * off + 4.0 * ring).sqrt()) / off;
    [x * out, y * out]
}

#[derive(Clone, Debug, Default)]
pub struct Cards {
    pub all: Vec<Card>,
    pub open: bool,
    /// How far they are out of the hole.
    out: f64,
    clock: f64,
    /// 1 while they go around as they should, 0 while they wait.
    pace: f64,
    pub pick: Option<u64>,
    held: bool,
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Cards {
    pub fn add(&mut self, key: u64, size: [f64; 2], label: [f64; 2]) {
        self.all.push(Card {
            key,
            size,
            label,
            chosen: 0.0,
            orbit: 0,
            angle: 0.0,
            late: 0.0,
        });
        (self.open, self.pace) = (true, 1.0);
        // Spread evenly, with more of them on the outer orbit.
        let n = self.all.len();
        let outer = if n <= CROWD {
            n
        } else {
            n - (n * 3 / 8).min(CROWD)
        };
        for (i, card) in self.all.iter_mut().enumerate() {
            let (orbit, at, of) = if i < outer {
                (0, i, outer)
            } else {
                (1, i - outer, n - outer)
            };
            card.orbit = if n <= CROWD && orbit == 0 {
                0
            } else {
                [2, 1][orbit]
            };
            card.late = i as f64 / (n.max(2) - 1) as f64;
            // The first one is in front.
            card.angle = TAU * (0.25 + at as f64 / of as f64);
        }
    }

    pub fn busy(&self) -> bool {
        self.open || self.out > 0.0
    }

    /// Whether the hole has to stay for them. The last half of their way in it is closing already.
    pub fn holds(&self) -> bool {
        self.open || self.out > 0.70
    }

    pub fn step(&mut self, dt: f64) {
        self.out = (self.out + if self.open { dt } else { -1.4 * dt } / RISE).clamp(0.0, 1.0);
        self.clock += dt;
        let pace = if self.held { 0.0 } else { 1.0 };
        self.pace += (pace - self.pace) * (1.0 - (-dt / 0.18).exp());
        for card in &mut self.all {
            // Against the clock, as the disc does: in front from the left to the right.
            let turn = dt * self.pace * SPEED * [1.0, 2.1, 0.92][card.orbit];
            card.angle = (card.angle - turn).rem_euclid(TAU);
            let to = f64::from(u8::from(self.pick == Some(card.key)));
            card.chosen += (to - card.chosen) * (1.0 - (-dt / 0.07).exp());
        }
        if !self.busy() {
            self.all.clear();
            self.pick = None;
        }
    }

    /// Where a card is on an output of `size`, on its way around a hole at `heart` that looks like this.
    pub fn shown(&self, card: &Card, size: [f64; 2], heart: [f64; 2], look: Look) -> Shown {
        let part = self.part(card);
        let out = smooth(part);
        // It spirals out of the hole, and the inner turns are the fast ones.
        let angle = card.angle + WOUND * (1.0 - out).powi(2);
        let (sin, cos) = angle.sin_cos();
        let [a, b, deep] = ORBITS[card.orbit];
        // As whoever is thrown: too far, and back.
        let far = out + OVER * (part * TAU / 2.0).sin() * smooth(2.0 * part - 1.0);
        let eye = EYE * size[0];
        // The gas that carries it is never still.
        let turn = self.clock * 0.9 + TAU * card.late;
        let calm = out * (1.0 - card.chosen);
        let float = [(0.71 * turn).sin(), (1.3 * turn).cos(), (turn + 1.0).sin()];
        let float = [0, 1, 2].map(|k| FLOAT[k] * float[k] * calm);
        let space = [
            a * size[0] * cos * far + float[0],
            b * size[1] * sin * far + float[1],
            deep * a * size[0] * sin * far + float[2],
        ];
        let crowd = (self.all.len() as f64 / 8.0).max(1.0).powf(0.33);
        let grown = (1.0 + 0.28 * card.chosen) / crowd * out.powf(0.7);
        let shape = card.size.map(|v| v * grown);
        let near = eye / (eye - space[2]);
        let shown = shape.map(|v| v * near);
        // All of it stays on the output, with its text.
        let room = [
            shown[0].max(card.label[0]) / 2.0 + 8.0,
            shown[1] / 2.0 + 8.0,
        ];
        let low = room[1] + card.label[1] + 10.0;
        let to = seen(space, eye, look.size);
        let at = [
            (heart[0] + to[0]).min(size[0] - room[0]).max(room[0]),
            (heart[1] + to[1]).min(size[1] - low).max(room[1]),
        ];
        Shown {
            at,
            size: shown,
            space,
            card: shape,
            yaw: -YAW * cos * (1.0 - card.chosen),
            depth: sin,
            there: smooth(out * 2.5),
        }
    }

    /// How far this one is out of the hole. Those that came last go first.
    fn part(&self, card: &Card) -> f64 {
        (self.out * (1.0 + QUEUE) - QUEUE * card.late).clamp(0.0, 1.0)
    }

    /// The box of a card that is there and shall come out of the circle, which goes on without it.
    pub fn take(
        &mut self,
        key: u64,
        size: [f64; 2],
        heart: [f64; 2],
        look: Look,
    ) -> Option<[f64; 4]> {
        let i = self.all.iter().position(|card| card.key == key)?;
        let s = self.shown(&self.all[i], size, heart, look);
        (self.part(&self.all[i]) > 0.35).then(|| {
            self.all.remove(i);
            let [w, h] = s.size;
            [s.at[0] - w / 2.0, s.at[1] - h / 2.0, w, h]
        })
    }

    /// From the back to the front.
    pub fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.all.len()).collect();
        let rank = |i: &usize| {
            let card = &self.all[*i];
            let wound = WOUND * (1.0 - smooth(self.part(card))).powi(2);
            (card.angle + wound).sin() + 4.0 * card.chosen
        };
        order.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
        order
    }

    /// The card under a point.
    pub fn hit(&self, point: [f64; 2], size: [f64; 2], heart: [f64; 2], look: Look) -> Option<u64> {
        self.order()
            .into_iter()
            .rev()
            .map(|i| &self.all[i])
            .find(|card| {
                let s = self.shown(card, size, heart, look);
                (point[0] - s.at[0]).abs() <= s.size[0] / 2.0
                    && (point[1] - s.at[1]).abs() <= s.size[1] / 2.0 + 14.0
            })
            .map(|card| card.key)
    }

    /// The pointer or a key chose this one; `held` keeps all of them where they are.
    pub fn choose(&mut self, key: Option<u64>, held: bool) {
        self.pick = key.filter(|key| self.all.iter().any(|card| card.key == *key));
        self.held = held && self.pick.is_some();
    }

    /// The next one to the right (1) or left (-1) of the chosen one, as they stand around.
    pub fn next(&self, step: i32) -> Option<u64> {
        let mut order: Vec<&Card> = self.all.iter().collect();
        // Clockwise from the left, the outer orbit first.
        let turn = |card: &Card| (card.angle - TAU / 2.0).rem_euclid(TAU);
        order.sort_by(|a, b| {
            (a.orbit == 1)
                .cmp(&(b.orbit == 1))
                .then(turn(a).total_cmp(&turn(b)))
        });
        let n = order.len() as i32;
        let at = order.iter().position(|card| self.pick == Some(card.key));
        let to = match at {
            Some(at) => (at as i32 + step).rem_euclid(n.max(1)),
            None => {
                // The one in front.
                return self
                    .all
                    .iter()
                    .max_by(|a, b| a.angle.sin().total_cmp(&b.angle.sin()))
                    .map(|c| c.key);
            }
        };
        order.get(to as usize).map(|card| card.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hole::Hole;

    const SIZE: [f64; 2] = [1920.0, 1080.0];
    const HOLE: [f64; 2] = [960.0, 540.0];

    fn look() -> Look {
        let mut hole = Hole::new(SIZE, HOLE, Some([HOLE[0], HOLE[1], 292.0]), true);
        hole.cards.open = true;
        assert!((0..200).all(|_| hole.step(0.01)));
        hole.look()
    }

    fn circle(n: u64) -> Cards {
        let mut cards = Cards::default();
        for key in 1..=n {
            cards.add(key, [280.0, 175.0], [160.0, 18.0]);
        }
        for _ in 0..120 {
            cards.step(0.01);
        }
        cards
    }

    #[test]
    fn every_card_can_be_hit_and_is_on_the_output() {
        for n in [1, 5, 8, 24] {
            let (cards, look) = (circle(n), look());
            for card in &cards.all {
                let s = cards.shown(card, SIZE, HOLE, look);
                assert!(
                    (0..2)
                        .all(|k| s.at[k] - s.size[k] / 2.0 > 0.0
                            && s.at[k] + s.size[k] / 2.0 < SIZE[k]),
                    "{n} {s:?}"
                );
                // Somewhere on it, if another one covers its middle.
                let seen = (0..81).any(|i| {
                    let part = [i % 9, i / 9].map(|v| f64::from(v) / 9.0 - 0.45);
                    let point = [0, 1].map(|k| s.at[k] + part[k] * s.size[k]);
                    cards.hit(point, SIZE, HOLE, look) == Some(card.key)
                });
                assert!(seen, "{n}: {}", card.key);
            }
        }
    }

    #[test]
    fn the_arrows_reach_all_of_them() {
        let mut cards = circle(14);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..14 {
            cards.choose(cards.next(1), true);
            seen.insert(cards.pick);
        }
        assert_eq!(seen.len(), 14);
    }

    #[test]
    fn they_come_one_after_the_other_and_never_leave_the_output() {
        let mut cards = Cards::default();
        for key in 1..=6 {
            cards.add(key, [280.0, 175.0], [160.0, 18.0]);
        }
        let look = look();
        let mut apart = 0.0f64;
        let mut was: Option<Vec<[f64; 2]>> = None;
        for _ in 0..200 {
            cards.step(0.01);
            let parts: Vec<f64> = cards.all.iter().map(|c| cards.part(c)).collect();
            apart = apart.max(parts[0] - parts[5]);
            assert!(parts.windows(2).all(|p| p[0] >= p[1]), "{parts:?}");
            let now: Vec<_> = cards
                .all
                .iter()
                .map(|c| cards.shown(c, SIZE, HOLE, look).at)
                .collect();
            for at in &now {
                assert!((0..2).all(|k| at[k] > 0.0 && at[k] < SIZE[k]), "{at:?}");
            }
            if let Some(was) = was {
                for (a, b) in was.iter().zip(&now) {
                    assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 60.0, "{a:?} {b:?}");
                }
            }
            was = Some(now);
        }
        assert!(apart > 0.3, "{apart}");
    }

    #[test]
    fn they_wait_for_the_pointer_and_fall_back_in() {
        let mut cards = circle(6);
        cards.choose(Some(3), true);
        (0..100).for_each(|_| cards.step(0.02));
        let still = cards.all[2].angle;
        cards.step(0.02);
        assert!((cards.all[2].angle - still).abs() < 1e-5);
        cards.open = false;
        (0..100).for_each(|_| cards.step(0.02));
        assert!(!cards.busy() && cards.all.is_empty());
    }
}
