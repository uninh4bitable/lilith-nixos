//! How a push on the canvas becomes a turn of the object.
//!
//! The push passes through two leaky stores. `grip` empties in a few frames and turns the surface
//! along with the hand; `spin` keeps a share of the push, larger for fast gestures, and is the
//! inertia left after release. Both are integrated exactly, so the result does not depend on the
//! refresh rate or on how the push was split into events.

use crate::life::Life;
use crate::math::Quat;

/// Seconds for the grip to follow the hand; also softens the 120 px jumps of the keyboard.
const GRIP: f64 = 0.030;
/// Seconds for the inertia to fade, measured in the reference.
const FADE: f64 = 0.19;
/// Radians per pixel handed over directly: a little less than the surface needs to stick.
const FOLLOW: f64 = 0.0034;
/// Radians per pixel stored as inertia, for a slow and for a fast gesture.
const PUSH: (f64, f64) = (0.0008, 0.0036);
/// Pixels per second at which a gesture counts as fast.
const FAST: f64 = 1600.0;
const TOP_SPEED: f64 = 9.0;
/// Radians per second and pixels below which the object is at rest.
const REST: (f64, f64) = (0.03, 0.05);
/// Free spin: a tumble whose axis slowly turns, like the terminal doughnut.
const TUMBLE: f64 = 0.6;
const PRECESS: f64 = 0.3;

/// Milliseconds between two steps of the free spin: about 36 a second, whatever the refresh rate.
const SPIN: u32 = 28;

/// Turn, in radians, and relative zoom too small to see: about a pixel at the surface.
const UNSEEN: f64 = 0.004;
/// Seconds that a picture of the eye stays at least.
const DWELL: f64 = 0.009;
/// Seconds for the scale to follow the canvas zoom.
const SETTLE: f64 = 0.07;
/// Longest step taken at once, so a late frame never becomes a leap; the slowest pace fits.
const LONGEST: f64 = 0.08;

#[derive(Clone, Debug)]
pub struct Motion {
    pub pose: Quat,
    pub zoom: f64,
    pub free: bool,
    /// Only the eye has one.
    pub life: Option<Life>,
    /// Turn and zoom not yet drawn.
    unseen: f64,
    /// Seconds since it was drawn.
    since: f64,
    grip: [f64; 2],
    spin: [f64; 2],
    phase: f64,
    target: f64,
    last: Option<u64>,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            pose: Quat::turn([-0.549, 0.618, 0.0], 0.826),
            zoom: 1.0,
            free: false,
            life: None,
            unseen: 0.0,
            since: 1.0,
            grip: [0.0; 2],
            spin: [0.0; 2],
            phase: 0.0,
            target: 1.0,
            last: None,
        }
    }
}

impl Motion {
    /// The canvas moved by this many reference pixels (1080 to the short side) on screen.
    pub fn push(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.grip[0] += dx;
            self.grip[1] += dy;
        }
    }

    /// The canvas zoom changed; the object eases to it, or takes it `at_once`.
    pub fn aim_zoom(&mut self, zoom: f64, at_once: bool) {
        if zoom.is_finite() && zoom > 0.0 {
            self.target = zoom;
            if at_once {
                self.zoom = zoom;
            }
        }
    }

    /// Stops where it is and forgets the clock, so a later step continues without a jump.
    pub fn halt(&mut self) {
        self.grip = [0.0; 2];
        self.spin = [0.0; 2];
        self.last = None;
    }

    /// Whether the object has changed enough since the last call that returned true to be drawn
    /// again; coming to rest always draws what is left.
    pub fn worth_drawing(&mut self) -> bool {
        // An eye goes from character to character: on a fast output every other refresh is enough.
        if self.life.is_some() && self.since < DWELL && self.moving() {
            return false;
        }
        let last = !self.moving() && self.pace() == 0;
        let worth = self.unseen > UNSEEN || (self.unseen > 0.0 && last);
        if worth {
            (self.unseen, self.since) = (0.0, 0.0);
        }
        worth
    }

    /// Milliseconds until the next step while nothing moves that every refresh should show, 0 for
    /// never.
    pub fn pace(&self) -> u32 {
        match &self.life {
            Some(life) => life.pace(self.free),
            None if self.free => SPIN,
            None => 0,
        }
    }

    pub fn moving(&self) -> bool {
        self.grip.iter().any(|v| v.abs() > REST.1)
            || self.spin[0].hypot(self.spin[1]) > REST.0
            || (self.target / self.zoom - 1.0).abs() > 0.0005
            || self.life.as_ref().is_some_and(Life::moving)
    }

    /// Advances to `now`; `period` is one refresh, used for the first step after a rest.
    /// Returns whether the object is still moving by itself (free spin not counted).
    pub fn step(&mut self, now: u64, period: u64) -> bool {
        let dt = match self.last {
            Some(last) => now.saturating_sub(last),
            None => period,
        };
        let dt = (dt as f64 / 1e9).min(LONGEST);
        self.last = Some(now);
        self.since += dt;

        let held = (-dt / GRIP).exp();
        let kept = (-dt / FADE).exp();
        let mut turn = [0.0; 2];
        let speed = self.grip[0].hypot(self.grip[1]) / GRIP;
        let share = PUSH.0 + (PUSH.1 - PUSH.0) * (speed / FAST).min(1.0);
        for (axis, turn) in turn.iter_mut().enumerate() {
            let passed = self.grip[axis] * (1.0 - held);
            self.grip[axis] -= passed;
            *turn = passed * FOLLOW + self.spin[axis] * FADE * (1.0 - kept);
            self.spin[axis] = self.spin[axis] * kept + passed * share / FADE;
        }
        let fast = self.spin[0].hypot(self.spin[1]);
        if fast > TOP_SPEED {
            self.spin = self.spin.map(|v| v * TOP_SPEED / fast);
        }
        // Content moving right carries the near side to the right, and down likewise.
        let angle = turn[0].hypot(turn[1]);
        self.pose = Quat::turn([turn[1], -turn[0], 0.0], angle).after(self.pose);
        self.unseen += angle;
        if let Some(life) = &mut self.life {
            self.unseen += life.step(dt, turn, self.free);
        } else if self.free {
            let (sin, cos) = self.phase.sin_cos();
            self.pose = Quat::turn([cos, sin, 0.0], TUMBLE * dt).after(self.pose);
            self.unseen += TUMBLE * dt;
            self.phase = (self.phase + PRECESS * dt) % std::f64::consts::TAU;
        }
        let eased = (self.target - self.zoom) * (1.0 - (-dt / SETTLE).exp());
        self.zoom += eased;
        self.unseen += (eased / self.zoom).abs();

        let moving = self.moving();
        if !moving {
            self.grip = [0.0; 2];
            self.spin = [0.0; 2];
            self.zoom = self.target;
            if self.pace() == 0 {
                self.last = None;
            }
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ144: u64 = 6_944_444;

    /// Angle between two poses.
    fn apart(a: Quat, b: Quat) -> f64 {
        let d: f64 = a.0.iter().zip(b.0).map(|(x, y)| x * y).sum();
        2.0 * d.abs().min(1.0).acos()
    }

    /// Pushes `dx` pixels over `ms`, then coasts; returns the motion, the turn at release and the
    /// frames until rest.
    fn gesture(dx: f64, ms: u64, period: u64) -> (Motion, f64, usize) {
        let mut m = Motion::default();
        let start = m.pose;
        let (mut now, frames) = (0, (ms * 1_000_000 / period).max(1));
        for _ in 0..frames {
            m.push(dx / frames as f64, 0.0);
            now += period;
            m.step(now, period);
        }
        let release = apart(start, m.pose);
        let mut coast = 0;
        while m.step(now + period, period) {
            now += period;
            coast += 1;
            assert!(coast < 2000, "never comes to rest");
        }
        (m, release, coast)
    }

    #[test]
    fn nothing_moves_without_a_push() {
        let mut m = Motion::default();
        let pose = m.pose;
        assert!(!m.moving());
        assert!(!m.step(1, HZ144));
        assert_eq!(pose, m.pose);
    }

    #[test]
    fn follows_the_hand_then_coasts_briefly_and_stays() {
        let (mut m, release, coast) = gesture(300.0, 400, HZ144);
        assert!((0.9..1.6).contains(&release), "{release}");
        let seconds = coast as f64 / 144.0;
        assert!((0.3..1.3).contains(&seconds), "{seconds}");
        let pose = m.pose;
        assert!(!m.step(10_000_000_000, HZ144));
        assert_eq!(pose, m.pose);
    }

    #[test]
    fn a_faster_gesture_gives_more_impulse() {
        let turned = |ms| apart(Motion::default().pose, gesture(150.0, ms, HZ144).0.pose);
        assert!(turned(80) > turned(600) * 1.2);
    }

    #[test]
    fn the_refresh_rate_does_not_matter() {
        let fast = gesture(240.0, 300, HZ144).0.pose;
        let slow = gesture(240.0, 300, 16_666_667).0.pose;
        assert!(apart(fast, slow) < 0.12, "{}", apart(fast, slow));
    }

    #[test]
    fn a_keyboard_step_is_spread_over_frames() {
        let mut m = Motion::default();
        let start = m.pose;
        m.push(120.0, 0.0);
        m.step(HZ144, HZ144);
        assert!(apart(start, m.pose) < 0.12);
        assert!(m.moving());
    }

    #[test]
    fn a_reversed_push_turns_it_back() {
        let mut m = Motion::default();
        let mut now = 0;
        let mut run = |m: &mut Motion, dx: f64| {
            for _ in 0..30 {
                m.push(dx, 0.0);
                now += HZ144;
                m.step(now, HZ144);
            }
            m.spin[0]
        };
        assert!(run(&mut m, 8.0) > 0.0);
        assert!(run(&mut m, -8.0) < 0.0);
    }

    #[test]
    fn both_axes_turn_the_near_side_with_the_content() {
        for (dx, dy) in [(40.0, 0.0), (0.0, 40.0), (-25.0, 30.0)] {
            let mut m = Motion {
                pose: Quat([1.0, 0.0, 0.0, 0.0]),
                ..Motion::default()
            };
            m.push(dx, dy);
            m.step(HZ144, HZ144);
            // The point facing the viewer, (0, 0, -1), after the turn.
            let r = m.pose.to_object();
            let near = [-r[2][0] as f64, -r[2][1] as f64];
            assert!(near[0] * dx >= 0.0 && near[1] * dy >= 0.0, "{near:?}");
            assert!((near[0] * dy - near[1] * dx).abs() < 1e-3, "{near:?}");
        }
    }

    #[test]
    fn a_pause_resumes_without_a_jump() {
        let mut m = Motion {
            free: true,
            ..Motion::default()
        };
        m.step(HZ144, HZ144);
        m.push(500.0, 0.0);
        m.halt();
        let pose = m.pose;
        m.step(60_000_000_000, HZ144);
        assert!(apart(pose, m.pose) < 0.01);
    }

    #[test]
    fn zoom_settles_exactly() {
        let mut m = Motion::default();
        m.aim_zoom(0.4, false);
        let mut now = 0;
        while m.step(now, HZ144) {
            now += HZ144;
        }
        assert_eq!(m.zoom, 0.4);
        assert!(m.worth_drawing());
        assert!(!m.worth_drawing());
        assert!((100_000_000..900_000_000).contains(&now), "{now}");
    }
}
