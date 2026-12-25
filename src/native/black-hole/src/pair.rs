//! Two black holes: the pupil of the eye, and the one that comes out of it and falls back.
//!
//! They go around each other. What falls from far away comes in on a parabola; at the nearest point of it the pupil
//! catches it, and from there the circle shrinks as gravitational waves carry its energy off (Peters 1964): the
//! nearer, the faster, a⁴ falling evenly. When their shadows touch it plunges, they are one, and that one rings
//! like a struck bell until it is round. The way out is the same with time reversed.
//!
//! The way is a curve whose only parameter is the angle that is left to go, so it can be turned around anywhere.

use std::collections::VecDeque;
use std::f64::consts::TAU;

/// How the plane of the orbit is seen: the angle from its axis, far out and in the end.
pub const PLANE: (f64, f64) = (1.17, 0.82);
/// Turns around the pupil between the catch and the touch: on the way out, and on the way home.
pub const TURNS: (f64, f64) = (0.42, 0.80);
/// Radians a second on the circle where it is caught.
pub const PACE: (f64, f64) = (12.0, 9.0);
/// Where it touches, as a share of that circle, and the radians of the plunge from there.
const TOUCH: f64 = 0.55;
pub const PLUNGE: f64 = 3.0;
/// The circle as a share of the radius of the iris, and at most of the way.
const CIRCLE: (f64, f64) = (0.97, 0.62);
/// Radians that the one hole still turns while it rings, and how soon that fades.
const RING: (f64, f64) = (11.0, 4.6);

/// Moments of the waves that are known, and seconds between them; radii of the iris that they go in a second.
pub const WAVES: usize = 32;
const EVERY: f64 = 0.018;
const LIGHT: f64 = 4.0;
/// Radii of the iris that they reach.
pub const SHORE: f64 = 2.25;

/// The way from the pupil to where the hole works. `left` is the angle that lies between that place and the hole: 0
/// there, `end` in the middle of the pupil.
#[derive(Clone, Copy, Debug)]
pub struct Path {
    far: f64,
    near: f64,
    sweep: f64,
    wind: f64,
}

impl Path {
    pub fn new(far: f64, iris: f64, turns: f64) -> Path {
        let far = far.max(1.0);
        let near = (CIRCLE.0 * iris).min(CIRCLE.1 * far);
        Path {
            far,
            near,
            sweep: 2.0 * (near / far).sqrt().acos(),
            wind: turns * TAU,
        }
    }

    /// The share of Peters' time that is over when they touch.
    fn over() -> f64 {
        1.0 - TOUCH.powf(2.5)
    }

    pub fn end(&self) -> f64 {
        self.sweep + self.wind + PLUNGE
    }

    /// The angle at which it is caught.
    pub fn caught(&self) -> f64 {
        self.sweep
    }

    /// How far apart the two are.
    pub fn apart(&self, left: f64) -> f64 {
        let past = left - self.sweep;
        if past <= 0.0 {
            // A parabola around the pupil. Nobody overshoots his place by more than a little.
            return 2.0 * self.near / (1.0 + past.max(-2.4).cos());
        }
        if past <= self.wind {
            return self.near * (1.0 - past / self.wind * Path::over()).powf(0.4);
        }
        let part = ((past - self.wind) / PLUNGE).min(1.0);
        // As steep as it comes.
        let slope = 0.4 * Path::over() * TOUCH.powf(-2.5) * PLUNGE / self.wind;
        let slope = slope.min(1.0);
        self.near * TOUCH * (1.0 - part * (slope + (1.0 - slope) * part))
    }

    /// How fast it goes round there, as a multiple of the speed on the circle that catches it.
    pub fn pace(&self, left: f64) -> f64 {
        let near = self.near / self.apart(left).max(TOUCH * self.near);
        if left <= self.sweep {
            // The same moment all along the parabola: it is √2 too fast for the circle.
            std::f64::consts::SQRT_2 * near * near
        } else {
            // Kepler.
            near.powf(1.5)
        }
    }

    /// 0 where it is caught, and 1 in its place.
    pub fn way(&self, left: f64) -> f64 {
        if left >= self.sweep {
            return 0.0;
        }
        (self.apart(left) - self.near) / (self.far - self.near)
    }

    /// 0 to 1: how far they have become one shadow.
    pub fn joined(&self, left: f64) -> f64 {
        let t = ((0.96 - self.apart(left) / self.near) / 0.26).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// 0 to 1: how far the one has swallowed the other.
    pub fn eaten(&self, left: f64) -> f64 {
        (1.0 - self.apart(left) / (TOUCH * self.near)).clamp(0.0, 1.0)
    }

    /// The strain of the waves they make, 1 where they touch: the mass over the distance.
    pub fn strain(&self, left: f64) -> f64 {
        (TOUCH * self.near / self.apart(left).max(TOUCH * self.near)).powf(1.6)
    }
}

/// The hole that is left when `part` of its ringing, 0 to 1, is over: the angle by which it has turned, and how far
/// it is still out of round.
pub fn ring(part: f64) -> (f64, f64) {
    let part = part.clamp(0.0, 1.0);
    (RING.0 * part, (-RING.1 * part).exp() * (1.0 - part))
}

/// What has been sent out, the newest first: when, and the wave as a stretch along the axes and one along the diagonals.
#[derive(Clone, Debug, Default)]
pub struct Waves {
    sent: VecDeque<[f64; 3]>,
}

impl Waves {
    pub fn send(&mut self, clock: f64, strength: f64, angle: f64) {
        let (sin, cos) = (2.0 * angle).sin_cos();
        self.sent
            .push_front([clock, strength * cos, strength * sin]);
        let old = clock - WAVES as f64 * EVERY;
        while self.sent.len() > 2 && self.sent[self.sent.len() - 2][0] < old {
            self.sent.pop_back();
        }
    }

    /// How they stand on their way out, one for each step of `length` pixels from the middle.
    pub fn stand(&self, clock: f64) -> [[f64; 2]; WAVES] {
        let mut from = 0;
        std::array::from_fn(|i| {
            let at = clock - i as f64 * EVERY;
            while from + 1 < self.sent.len() && self.sent[from + 1][0] > at {
                from += 1;
            }
            match (self.sent.get(from), self.sent.get(from + 1)) {
                (Some(new), Some(old)) if new[0] > old[0] => {
                    let part = ((at - old[0]) / (new[0] - old[0])).clamp(0.0, 1.0);
                    [1, 2].map(|k| old[k] + (new[k] - old[k]) * part)
                }
                _ => [0.0; 2],
            }
        })
    }

    pub fn length(iris: f64) -> f64 {
        LIGHT * iris * EVERY
    }

    /// Whether there is one that can be seen.
    pub fn alive(&self) -> bool {
        self.sent.iter().any(|w| w[1].hypot(w[2]) > 0.02)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_nearer_all_the_way_without_a_jump() {
        for far in [320.0, 430.0, 700.0, 1100.0] {
            for turns in [TURNS.0, TURNS.1] {
                let path = Path::new(far, 292.0, turns);
                assert!((path.apart(0.0) - far).abs() < 1e-6 && path.apart(path.end()) < 1e-9);
                assert!((path.way(0.0) - 1.0).abs() < 1e-9 && path.way(path.end()) == 0.0);
                let mut was = path.apart(0.0);
                for i in 1..=4000 {
                    let now = path.apart(path.end() * f64::from(i) / 4000.0);
                    assert!(now <= was + 1e-9 && was - now < 0.009 * far, "{far} {i}");
                    was = now;
                }
            }
        }
    }

    #[test]
    fn the_circle_shrinks_as_waves_carry_off_its_energy() {
        // At the pace of Kepler the fourth power of the distance falls evenly in time, as Peters has it.
        let path = Path::new(700.0, 292.0, TURNS.1);
        let dt = 1e-4;
        let (mut left, mut fourth) = (path.sweep + 1e-9, Vec::new());
        while left < path.sweep + path.wind {
            fourth.push(path.apart(left).powi(4));
            left += dt * PACE.1 * path.pace(left);
        }
        let n = fourth.len() - 1;
        let all = fourth[0] - fourth[n];
        for i in [n / 4, n / 2, 3 * n / 4] {
            let part = (fourth[0] - fourth[i]) / all;
            assert!((part - i as f64 / n as f64).abs() < 0.01, "{i} {part}");
        }
    }

    #[test]
    fn a_wave_goes_out_at_one_speed() {
        let mut waves = Waves::default();
        for i in 0..154 {
            let clock = f64::from(i) / 144.0;
            waves.send(clock, if (100..104).contains(&i) { 1.0 } else { 0.0 }, 0.0);
        }
        let crest = |clock: f64| {
            let all = waves.stand(clock);
            (0..WAVES).max_by(|a, b| all[*a][0].total_cmp(&all[*b][0]))
        };
        let (one, two) = (crest(1.0).unwrap(), crest(1.0 + 5.0 * EVERY).unwrap());
        assert_eq!(two - one, 5);
        assert!(waves.alive());
    }
}
