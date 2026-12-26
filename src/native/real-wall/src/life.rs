//! What the eye does: it looks at the pointer, feels it pass over its surface, and, where it may,
//! lives on by itself.
//!
//! Lengths are units of the eye's picture, angles are radians. Everything is integrated over time, so it
//! does not depend on the refresh rate, and everything comes to rest: without `breathing` an eye
//! that is left alone needs no frame and no clock.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::eye::{BALL, CENTRE, depth};

/// Radians the eye turns for a pointer at the edge of the output, sideways and up or down.
pub const REACH: [f64; 2] = [0.46, 0.24];
/// Share of the way up or down that is lost at the sides, where the lids close.
const TIGHT: f64 = 0.4;
/// The muscle: how fast it pulls, and how much of the overshoot it swallows.
const PULL: f64 = 27.0;
const DAMP: f64 = 0.76;
/// Radians, and radians per second, below which it has arrived: a third of a character.
const REST: (f64, f64) = (0.0025, 0.03);
/// Share of a push on the canvas that moves the gaze, and seconds until it is back.
const CARRY: f64 = 0.55;
const RETURN: f64 = 0.15;

/// Seconds a lid takes to fall, stays down, and takes to rise.
const BLINK: [f64; 3] = [0.075, 0.035, 0.20];
/// Units per second at which the pointer hurts.
const HARSH: f64 = 700.0;
/// Seconds a scratch takes to heal.
const HEAL: f64 = 1.3;
/// Seconds without the pointer after which it stares ahead, at whoever is there.
const BORED: f64 = 6.0;

/// Where the counts of turns and beats start over: what depends on them has the same there as at 0.
pub const ROUND: f64 = 1024.0;

/// Steps of the light towards the pupil in a turn of the whirl.
const FALL: f64 = 40.0;
/// Parts of such a step that are shown on the way to the next: it flows instead of ticking.
pub const PARTS: usize = 8;

/// Milliseconds between two steps while only slow things go on: in anger, and at peace. The first is a little less than
/// two refreshes at 144 Hz: 72 a second there, never more. The second is half the pace of the shell's bar, so that
/// every frame of the bar takes a step of the eye along; at any other the output is composed for each of them.
const PACE: (u32, u32) = (13, 33);

#[derive(Clone, Debug)]
pub struct Life {
    /// Where it looks: radians right and down.
    pub at: [f64; 2],
    /// Size of the pupil: 1 is the drawn one.
    pub hole: f64,
    /// 0 to 1: how far it has narrowed to a slit, and which way that points: at what it commands.
    pub slit: f64,
    pub toward: f64,
    /// How far each lid is on its way to the other; the upper one opens wider below 0.
    pub lids: [f64; 2],
    /// Turns of the whirl around the pupil.
    pub flow: f64,
    /// The heart: 0 between two beats, 1 at the height of one.
    pub pulse: f64,
    /// Beats so far.
    pub beat: f64,
    /// The pointer, how hard it presses into the surface, and how much the pupil reaches for it.
    pub touch: [f64; 2],
    pub press: f64,
    pub greed: f64,
    /// Ways of the pointer over the surface not yet scratched into it, and how much healed.
    pub strokes: Vec<[[f64; 2]; 2]>,
    pub healed: f64,

    /// The black hole it has made, while there is one.
    lure: Option<Feel>,
    /// Seconds since it has swallowed that again.
    gulp: Option<f64>,
    aim: [f64; 2],
    /// Whether it has ever seen the pointer.
    awake: bool,
    speed: [f64; 2],
    carried: [f64; 2],
    /// Way of the pointer since the last step, and its speed.
    way: f64,
    haste: f64,
    rage: f64,
    /// Seconds until every scratch has healed.
    sore: f64,
    squint: f64,
    /// A blink: seconds since it began, how deep, and how slow.
    blink: Option<[f64; 3]>,
    /// Seconds since the last one, and until the next that nothing causes.
    rested: f64,
    next_blink: f64,
    /// A glance beside what it looks at, and seconds until the next.
    glance: [f64; 2],
    next_glance: f64,
    /// Seconds without the pointer, and how much of the pointer it still minds.
    alone: f64,
    mind: f64,
    chance: u32,
}

/// The black hole that it brings forth, throws, commands and takes back (docs/ABYSS.md).
#[derive(Clone, Copy, Debug, Default)]
pub struct Feel {
    /// Where the eye has to look, in half outputs from the middle, and the angle at which that lies from the pupil.
    pub out: [f64; 2],
    pub toward: f64,
    /// 0 to 1: how far it is born and thrown. At 0 there is none.
    pub away: f64,
    /// How hard it swallows, or below 0 gives back.
    pub pull: f64,
    /// 0 to 1: how far it is on its way home, and how far it is the pupil itself.
    pub back: f64,
    pub own: f64,
}

/// The share of `away` for which it is still in the pupil: as LABOUR of native/black-hole.
const LABOUR: f64 = 0.30;
/// Seconds in which the pupil shudders over what it has swallowed, and after which it blinks.
const GULP: (f64, f64) = (0.95, 0.16);

impl Default for Life {
    fn default() -> Life {
        Life {
            at: [0.0; 2],
            hole: 1.0,
            slit: 0.0,
            toward: 0.0,
            lids: [0.0; 2],
            flow: 0.0,
            pulse: 0.0,
            beat: 0.0,
            touch: [-1000.0; 2],
            press: 0.0,
            greed: 0.0,
            strokes: Vec::new(),
            healed: 0.0,
            lure: None,
            gulp: None,
            aim: [0.0; 2],
            awake: false,
            speed: [0.0; 2],
            carried: [0.0; 2],
            way: 0.0,
            haste: 0.0,
            rage: 0.0,
            sore: 0.0,
            squint: 0.0,
            blink: None,
            rested: 9.0,
            next_blink: 3.0,
            glance: [0.0; 2],
            next_glance: 1.0,
            alone: 0.0,
            mind: 1.0,
            chance: 0x5eed_1e55,
        }
    }
}

fn smooth(from: f64, to: f64, x: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Eases a value to another, `over` seconds to do most of the way; what is left in the end is
/// too little to see.
fn ease(value: &mut f64, to: f64, over: f64, dt: f64) {
    *value += (to - *value) * (1.0 - (-dt / over).exp());
    if (to - *value).abs() < 0.02 {
        *value = to;
    }
}

impl Life {
    /// The pointer is `out` half outputs from the middle, and here in the picture. Beyond the edge
    /// the eye goes no farther. True the first time, when there is nowhere to come from.
    pub fn look(&mut self, out: [f64; 2], here: [f64; 2]) -> bool {
        if !out.iter().chain(&here).all(|v| v.is_finite()) {
            return false;
        }
        let first = !std::mem::replace(&mut self.awake, true);
        self.aim = [0, 1].map(|k| out[k].clamp(-1.0, 1.0) * REACH[k]);
        let way = (here[0] - self.touch[0]).hypot(here[1] - self.touch[1]);
        if way > 0.0 && !first {
            self.way += way;
            self.alone = 0.0;
            if depth(here).max(depth(self.touch)) > 0.0 && self.strokes.len() < 64 {
                self.strokes.push([self.touch, here]);
            }
        }
        self.touch = here;
        first
    }

    /// It has a black hole, until `away` is 0. The eye points and the hole follows; and in the end it has it back.
    pub fn feel(&mut self, lure: Feel) {
        let all = [lure.toward, lure.away, lure.pull, lure.back, lure.own];
        if !lure.out.iter().chain(&all).all(|v| v.is_finite()) {
            return;
        }
        if lure.away > 0.0 {
            if self.lure.is_none() {
                self.toward = lure.toward;
                self.gulp = None;
            }
            self.lure = Some(Feel {
                out: [0, 1].map(|k| lure.out[k].clamp(-1.0, 1.0) * REACH[k]),
                away: lure.away.min(1.0),
                pull: lure.pull.clamp(-1.0, 1.0),
                back: lure.back.clamp(0.0, 1.0),
                own: lure.own.clamp(0.0, 1.0),
                ..lure
            });
        } else if self.lure.take().is_some() {
            self.gulp = Some(0.0);
        }
    }

    /// Something calls, or is too much: the lids twitch.
    pub fn wink(&mut self, deep: f64) {
        self.start_blink(deep.clamp(0.0, 1.0), 0.7);
        self.squint = self.squint.max(0.6 * deep);
    }

    /// How much of its mind is with the hole, and how hard that works. It looks there first, and minds it until it
    /// has it back.
    fn lured(&self) -> (f64, f64) {
        self.lure.map_or((0.0, 0.0), |lure| {
            let soon = if lure.back > 0.0 { 0.01 } else { 0.12 };
            (smooth(0.0, soon, lure.away), lure.pull)
        })
    }

    /// What it does with its body, 0 to 1 each: it opens for the hole that wells up, recoils as that tears off,
    /// opens for it when it comes home, and closes over it.
    fn labour(&self) -> [f64; 4] {
        self.lure.map_or([0.0; 4], |lure| {
            let out = (1.0 - lure.back) * (1.0 - lure.own);
            let off = smooth(LABOUR, LABOUR + 0.10, lure.away);
            let home = smooth(0.05, 0.75, lure.back) * (1.0 - lure.own);
            [
                out * smooth(0.0, 0.9 * LABOUR, lure.away) * (1.0 - off),
                out * off * (1.0 - smooth(0.55, 1.0, lure.away)),
                home,
                home * (1.0 - smooth(0.0, 0.9 * LABOUR, lure.away)),
            ]
        })
    }

    fn target(&self) -> [f64; 2] {
        let lured = self.lured().0;
        let [x, y] = [0, 1].map(|k| {
            let own = self.aim[k] * self.mind + self.glance[k];
            let to = self
                .lure
                .map_or(own, |lure| own + (lure.out[k] - own) * lured)
                + self.carried[k];
            to.clamp(-REACH[k], REACH[k])
        });
        [x, y * (1.0 - TIGHT * x.abs() / REACH[0])]
    }

    /// How much the pointer is on the ball, and how near to the pupil.
    fn felt(&self) -> [f64; 2] {
        let on = smooth(0.0, 12.0, depth(self.touch));
        let [a, b] = self.at;
        let pupil = [a.sin() * b.cos(), b.sin()];
        let far = [0, 1].map(|k| self.touch[k] - f64::from(CENTRE[k]) - f64::from(BALL) * pupil[k]);
        let here = 1.0 - self.lured().0;
        [on, here * on * smooth(92.0, 26.0, far[0].hypot(far[1]))]
    }

    /// Whether something goes on that every refresh should show.
    pub fn moving(&self) -> bool {
        let to = self.target();
        let [on, near] = self.felt();
        self.lure.is_some()
            || self.gulp.is_some()
            || self.slit > 0.0
            || (to[0] - self.at[0]).hypot(to[1] - self.at[1]) > REST.0
            || self.speed[0].hypot(self.speed[1]) > REST.1
            || self.carried.iter().any(|v| v.abs() > REST.0)
            || self.blink.is_some()
            || self.press != on
            || self.greed != near
            || !self.strokes.is_empty()
    }

    /// Milliseconds until the next step that nothing but itself asks for, 0 for never.
    pub fn pace(&self, breathing: bool) -> u32 {
        // Breath alone moves the lids too slowly to hurry for.
        let off = (self.squint - self.scowl(breathing)).abs();
        if self.rage > 0.0 || self.sore > 0.0 || off > if breathing { 0.04 } else { 0.0 } {
            PACE.0
        } else if breathing {
            PACE.1
        } else {
            0
        }
    }

    /// How far the lids close in anger, or against the finger on the ball.
    fn scowl(&self, breathing: bool) -> f64 {
        let breath = if breathing {
            0.05 * (self.beat * 0.9).sin()
        } else {
            0.0
        };
        // It opens wide for all of it, and strains only to give back.
        let (lured, pull) = self.lured();
        let [bears, throws, opens, shuts] = self.labour();
        let own = self.lure.map_or(0.0, |lure| lure.own);
        let strain = -0.45 * lured * pull - 0.50 * bears - 0.75 * throws - 0.65 * opens
            + 0.85 * shuts
            - 0.60 * own;
        (0.18 * self.press + 0.85 * self.rage + breath + strain).min(1.0)
    }

    /// Parts of steps that the light has fallen towards the pupil; between two of them nothing of it moves.
    pub fn fallen(&self) -> usize {
        (self.flow * FALL * PARTS as f64) as usize
    }

    /// The first look: it is there already.
    pub fn arrive(&mut self) {
        self.at = self.target();
        self.speed = [0.0; 2];
        let [on, near] = self.felt();
        (self.press, self.greed) = (on, near);
        self.squint = self.scowl(false);
        self.settle_lids();
        self.hole = self.wide(false);
    }

    fn random(&mut self, from: f64, to: f64) -> f64 {
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 17;
        self.chance ^= self.chance << 5;
        from + (to - from) * f64::from(self.chance >> 8) / 16_777_216.0
    }

    fn start_blink(&mut self, deep: f64, slow: f64) {
        if self.blink.is_none() {
            self.blink = Some([0.0, deep, slow]);
            self.rested = 0.0;
        }
    }

    /// How closed the blink leaves the lids.
    fn shut(&self) -> f64 {
        let Some([age, deep, slow]) = self.blink else {
            return 0.0;
        };
        let [fall, stay, rise] = BLINK.map(|part| part * slow);
        deep * smooth(0.0, fall, age) * (1.0 - smooth(fall + stay, fall + stay + rise, age))
    }

    fn settle_lids(&mut self) {
        // The upper lid rides on the ball: it goes down with the gaze and up with it.
        let look = self.at[1] / REACH[1];
        let shut = self.shut();
        let upper = 0.24 * look.max(0.0) + 0.09 * look.min(0.0) + 0.30 * self.squint;
        let lower = -0.06 * look.max(0.0) - 0.05 * look.min(0.0) + 0.27 * self.squint;
        // Closed they meet at the lower one.
        self.lids = [upper + (1.0 - upper) * shut, lower + (0.12 - lower) * shut];
    }

    fn wide(&self, breathing: bool) -> f64 {
        let away = (self.at[0] / REACH[0])
            .hypot(0.6 * self.at[1] / REACH[1])
            .min(1.0);
        let stare = if breathing {
            0.28 * (1.0 - self.mind)
        } else {
            0.0
        };
        0.92 + 0.14 * away + 0.85 * self.greed + 0.25 * self.rage + stare - 0.35 * self.shut()
    }

    /// Advances by `dt` seconds, in which the canvas turned things by `turn` radians. Returns how
    /// much there is to see of it, in radians of the ball's surface.
    pub fn step(&mut self, dt: f64, turn: [f64; 2], breathing: bool) -> f64 {
        let fallen = self.fallen();
        let was = (self.at, self.hole, self.lids, self.pulse, self.press);
        if breathing {
            self.live(dt);
        } else {
            (self.mind, self.glance) = (1.0, [0.0; 2]);
        }

        // The muscles: a spring that is let go a little early, solved for any length of step.
        let back = (-dt / RETURN).exp();
        for (carried, turn) in self.carried.iter_mut().zip(turn) {
            *carried = (*carried + CARRY * turn) * back;
        }
        let to = self.target();
        let (soft, swing) = (DAMP * PULL, PULL * (1.0 - DAMP * DAMP).sqrt());
        let (fade, (sin, cos)) = ((-soft * dt).exp(), (swing * dt).sin_cos());
        for k in 0..2 {
            let (off, speed) = (self.at[k] - to[k], self.speed[k]);
            let side = (speed + soft * off) / swing;
            self.at[k] = to[k] + fade * (off * cos + side * sin);
            self.speed[k] = fade * (speed * cos - (soft * side + swing * off) * sin);
        }

        // The skin of the ball feels the pointer.
        let way = std::mem::take(&mut self.way);
        ease(&mut self.haste, way / dt.max(1e-4), 0.05, dt);
        let [on, near] = self.felt();
        let free = self.lure.is_none();
        if free && on > 0.3 && self.press < 0.3 && self.haste > HARSH && self.rested > 0.9 {
            // Something flies into it.
            self.start_blink(0.62 + 0.38 * smooth(1.0, 4.0, self.haste / HARSH), 0.8);
        }
        let over = if on > self.press { 0.05 } else { 0.14 };
        ease(&mut self.press, on, over, dt);
        ease(&mut self.greed, near, 0.11, dt);
        let pain = on * (self.haste / HARSH).min(2.0);
        let calm = (0.25 + 1.2 * self.rage) * if breathing { 0.35 } else { 1.0 };
        self.rage = (self.rage + (2.4 * pain - calm) * dt).clamp(0.0, 1.0);
        self.healed += dt / HEAL;
        self.sore = if self.strokes.is_empty() {
            (self.sore - dt).max(0.0)
        } else {
            HEAL
        };
        let scowl = self.scowl(breathing);
        let over = if scowl > self.squint { 0.09 } else { 0.35 };
        ease(&mut self.squint, scowl, over, dt);

        if let Some(age) = &mut self.gulp {
            let was = *age;
            *age += dt;
            let (now, over) = (*age, *age >= GULP.0);
            if over {
                self.gulp = None;
            }
            if was < GULP.1 && now >= GULP.1 {
                self.blink = None;
                self.start_blink(0.9, 1.3);
            }
        }
        self.rested += dt;
        if let Some([age, _, slow]) = &mut self.blink {
            *age += dt;
            if *age >= BLINK.iter().sum::<f64>() * *slow {
                self.blink = None;
            }
        }

        // The heart, and what falls into the pupil.
        let alive = f64::from(u8::from(breathing));
        let (lured, pull) = self.lured();
        let [bears, throws, opens, shuts] = self.labour();
        let own = self.lure.map_or(0.0, |lure| lure.own);
        let work = lured * pull.abs().max(bears).max(opens).max(0.6 * own);
        self.beat = (self.beat + dt * (0.8 * alive + 1.4 * self.rage + 1.8 * work)) % ROUND;
        // What the hole takes and gives back the blood of the iris does too.
        let fall = alive * (0.13 + 0.45 * self.greed)
            + 0.5 * self.rage
            + 1.3 * lured * pull
            + 0.8 * opens
            + 0.5 * own;
        self.flow = (self.flow + dt * fall).rem_euclid(ROUND);
        let beat = self.beat.fract();
        let thump = |at: f64| (-((beat - at) / 0.07).powi(2)).exp();
        self.pulse = (thump(0.14) + 0.55 * thump(0.40)) * (0.6 * alive + self.rage + work).min(1.0);

        if !self.moving() {
            // What is left of a push first: it would stay in the gaze.
            (self.speed, self.carried) = ([0.0; 2], [0.0; 2]);
            self.at = self.target();
        }
        self.settle_lids();
        // To command is to narrow the pupil: to a slit, which points at what has to obey.
        let hold = 0.92 + 0.22 * pull.max(0.0) + 0.16 * work * self.pulse;
        let will = hold * (1.0 + 0.48 * bears) * (1.0 - 0.20 * throws) * (1.0 + 0.34 * own)
            + 0.42 * opens
            - 0.74 * shuts;
        let soon = 1.0 - (-dt / 0.055).exp();
        let slit =
            lured * (1.0 - bears) * (1.0 - throws) * (1.0 - opens) * (0.62 + 0.30 * pull.abs());
        let slit = if own > 0.0 { 0.0 } else { slit };
        self.slit += (slit - self.slit) * soon;
        if let Some(lure) = &self.lure {
            // A slit has no front: never more than a quarter turn.
            let turn = (lure.toward - self.toward + FRAC_PI_2).rem_euclid(PI) - FRAC_PI_2;
            self.toward += turn * soon;
        }
        let over = if lured > 0.0 { 0.045 } else { 0.09 };
        let wide = self.wide(breathing);
        // What it has swallowed goes down, and the pupil shudders after it.
        let shudder = self
            .gulp
            .map_or(0.0, |age| 0.48 * (-3.8 * age).exp() * (14.0 * age).cos());
        let wide = (wide + (will - wide) * lured) * (1.0 - shudder);
        self.hole += (wide - self.hole) * (1.0 - (-dt / over).exp());
        if self.lure.is_none() && self.slit < 0.01 {
            self.slit = 0.0;
        }
        if !self.moving() && self.pace(breathing) == 0 {
            (self.hole, self.pulse) = (self.wide(false), 0.0);
        }

        let lids = (self.lids[0] - was.2[0]).abs() + (self.lids[1] - was.2[1]).abs();
        (self.at[0] - was.0[0]).hypot(self.at[1] - was.0[1])
            + 0.15 * (self.hole - was.1).abs()
            + 0.7 * lids
            + f64::from(u8::from(self.fallen() != fallen))
            + 0.05 * (self.pulse - was.3).abs()
            + 0.1 * (self.press - was.4).abs()
            + self.press * way / f64::from(BALL)
            + if self.sore > 0.0 { 0.05 * dt } else { 0.0 }
    }

    /// What nothing causes: blinks, glances, and boredom.
    fn live(&mut self, dt: f64) {
        self.alone += dt;
        let bored = self.alone > BORED;
        ease(
            &mut self.mind,
            if bored { 0.0 } else { 1.0 },
            if bored { 0.5 } else { 0.06 },
            dt,
        );
        // It never takes its eye off a hole.
        self.next_blink -= dt;
        if self.next_blink < 0.0 && self.lure.is_none() {
            // Seldom, and now and then so slowly that it seems meant.
            let slow = if self.random(0.0, 1.0) < 0.3 {
                2.6
            } else {
                1.0
            };
            self.start_blink(1.0, slow);
            self.next_blink = self.random(4.0, 11.0);
        }
        self.next_glance -= dt;
        if self.next_glance < 0.0 {
            let far = if self.random(0.0, 1.0) < 0.15 {
                0.12
            } else {
                0.022
            };
            self.glance = [self.random(-far, far), self.random(-0.5 * far, 0.5 * far)];
            if far < 0.1 && self.speed == [0.0; 2] {
                // So short a one takes an eye no time.
                self.at = self.target();
            }
            self.next_glance = self.random(0.35, 2.4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AWAY: [f64; 2] = [-500.0; 2];

    /// Steps until it rests, and the seconds that took.
    fn settle(life: &mut Life, period: f64) -> f64 {
        let mut time = 0.0;
        while life.moving() || life.pace(false) > 0 {
            life.step(period, [0.0; 2], false);
            life.strokes.clear();
            time += period;
            assert!(time < 4.0, "never rests");
        }
        time
    }

    #[test]
    fn it_follows_the_pointer_and_stops_on_it() {
        for period in [1.0 / 144.0, 1.0 / 60.0, 1.0 / 15.0] {
            let mut life = Life::default();
            assert!(!life.moving() && life.pace(false) == 0);
            life.look([0.0; 2], AWAY);
            life.arrive();
            life.look([-1.0, 0.5], AWAY);
            assert!(settle(&mut life, period) < 0.6);
            assert_eq!(life.at, [-REACH[0], 0.5 * REACH[1] * (1.0 - TIGHT)]);
            // At rest there is nothing to see and nothing to wait for.
            assert_eq!(life.step(period, [0.0; 2], false), 0.0);
        }
    }

    #[test]
    fn a_pixel_of_the_pointer_is_not_worth_a_frame() {
        let mut life = Life::default();
        life.look([0.0; 2], AWAY);
        life.arrive();
        life.look([1.0 / 960.0, 0.0], [AWAY[0] + 1.0, AWAY[1]]);
        assert!(!life.moving());
        life.look([12.0 / 960.0, 0.0], [AWAY[0] + 4.0, AWAY[1]]);
        assert!(life.moving());
    }

    #[test]
    fn a_push_carries_it_and_lets_it_come_back() {
        let mut life = Life::default();
        life.look([0.2, 0.0], AWAY);
        life.arrive();
        let home = life.at;
        let mut far = home[0];
        life.step(0.007, [0.4, 0.0], false);
        // Not a step more than it asks for: it is home when it says so.
        while life.moving() {
            life.step(0.007, [0.0; 2], false);
            far = far.max(life.at[0]);
        }
        assert!(far > home[0] + 0.05, "{far}");
        assert_eq!(life.at, home);
    }

    #[test]
    fn it_blinks_at_what_flies_into_it_and_calms_down() {
        let mut life = Life::default();
        life.look([-0.9, 0.0], [20.0, 172.0]);
        life.arrive();
        let mut shut = 0.0f64;
        for i in 1..=60 {
            let x = 20.0 + 220.0 * f64::from(i.min(12)) / 12.0;
            life.look([0.0; 2], [x, 172.0]);
            life.step(0.007, [0.0; 2], false);
            life.strokes.clear();
            shut = shut.max(life.lids[0]);
        }
        assert!(shut > 0.6 && life.rage > 0.1, "{shut} {}", life.rage);
        settle(&mut life, 0.007);
        assert_eq!(
            (life.rage, life.sore, life.blink.is_some()),
            (0.0, 0.0, false)
        );
        // The finger is still there: the pupil stays open for it.
        assert!(life.greed == 1.0 && life.hole > 1.5, "{}", life.hole);
    }

    #[test]
    fn it_brings_a_hole_forth_and_swallows_it_again() {
        let mut life = Life::default();
        life.look([0.7, 0.4], AWAY);
        life.arrive();
        let (home, whole) = (life.at, life.hole);
        let lure = |away: f64, pull: f64, back: f64| Feel {
            out: if back > 0.9 { [0.0; 2] } else { [-0.8, -0.2] },
            toward: 0.4,
            away,
            pull,
            back,
            own: 0.0,
        };
        let to = |life: &mut Life, steps: i32, away: [f64; 2], pull: f64, back: f64| {
            for i in 1..=steps {
                let part = f64::from(i) / f64::from(steps);
                life.feel(lure(
                    away[0] + (away[1] - away[0]) * part,
                    pull,
                    back * part,
                ));
                life.step(0.007, [0.0; 2], false);
                assert!(life.moving() && life.hole > 0.3, "{}", life.hole);
            }
        };
        // The pupil opens for what wells up in it, and it looks where that has to go before it is out.
        to(&mut life, 37, [0.0, LABOUR], 0.0, 0.0);
        let open = life.hole;
        assert!(open > 1.15 * whole && life.lids[0] < 0.05, "{open}");
        assert!(life.at[0] < home[0]);
        // It throws, and the pupil snaps shut behind it.
        to(&mut life, 16, [LABOUR, 0.6], 0.0, 0.0);
        assert!(life.hole < 0.9 * open, "{}", life.hole);
        // Then the pupil is a slit that points at the hole, and the blood goes the way of the windows.
        let flow = life.flow;
        to(&mut life, 80, [0.6, 1.0], 1.0, 0.0);
        assert!(life.slit > 0.8 && (life.toward - 0.4).abs() < 1e-6 && life.flow > flow);
        assert!((life.at[0] + 0.8 * REACH[0]).abs() < 0.03 && life.lids[0] < 0.0);
        let flow = life.flow;
        to(&mut life, 80, [1.0, 1.0], -1.0, 0.0);
        assert!(life.flow < flow);
        // It opens for what comes home, round again, and looks straight ahead when that is there.
        to(&mut life, 60, [1.0, LABOUR], 0.0, 1.0);
        assert!(life.hole > 1.2 && life.slit < 0.1, "{}", life.hole);
        // It closes over it, shudders, blinks once, and is as it was.
        for i in (0..34).rev() {
            life.feel(lure(LABOUR * f64::from(i) / 34.0, 0.0, 1.0));
            life.step(0.007, [0.0; 2], false);
        }
        assert!(life.at[0].abs() < 0.12, "{:?}", life.at);
        let (mut shut, mut least, mut most) = (0.0f64, 9.0f64, 0.0f64);
        for _ in 0..90 {
            life.step(0.007, [0.0; 2], false);
            shut = shut.max(life.lids[0]);
            (least, most) = (least.min(life.hole), most.max(life.hole));
        }
        // At rest it is 0.92 wide: it goes in, and swings out over that.
        assert!(
            shut > 0.6 && least < 0.80 && most > 1.0,
            "{shut} {least} {most}"
        );
        settle(&mut life, 0.007);
        assert_eq!((life.at, life.hole, life.slit), (home, whole, 0.0));
    }

    #[test]
    fn as_the_hole_itself_it_stares_ahead_and_never_blinks() {
        let mut life = Life::default();
        life.look([0.7, 0.4], AWAY);
        life.arrive();
        for i in 0..3000 {
            life.feel(Feel {
                out: [0.0; 2],
                toward: 1.0,
                away: (0.02 * f64::from(i)).min(1.0),
                pull: 0.0,
                back: 0.0,
                own: (0.02 * f64::from(i)).min(1.0),
            });
            life.step(0.007, [0.0; 2], true);
            assert!(life.blink.is_none() && life.slit == 0.0);
        }
        assert!(life.at.iter().all(|v| v.abs() < 0.13), "{:?}", life.at);
        assert!(life.hole > 1.1 && life.lids[0] < 0.0);
    }

    #[test]
    fn the_slit_never_turns_the_long_way() {
        let mut life = Life::default();
        life.arrive();
        let at = |toward: f64| Feel {
            toward,
            away: 1.0,
            ..Feel::default()
        };
        life.feel(at(3.0));
        for toward in [-3.0f64, 0.1, 1.5, -1.5] {
            let was = life.toward;
            for _ in 0..200 {
                life.feel(at(toward));
                life.step(0.007, [0.0; 2], false);
            }
            assert!((life.toward - was).abs() <= FRAC_PI_2 + 1e-9);
            // The same line.
            assert!((life.toward - toward).sin().abs() < 1e-3, "{toward}");
        }
    }

    #[test]
    fn a_slow_finger_does_not_anger_it() {
        let mut life = Life::default();
        life.look([-0.9, 0.0], [20.0, 172.0]);
        life.arrive();
        for i in 1..=300 {
            life.look([0.0; 2], [20.0 + f64::from(i) * 0.7, 172.0]);
            life.step(0.007, [0.0; 2], false);
            life.strokes.clear();
            assert!(life.blink.is_none());
        }
        assert!(life.rage < 0.15, "{}", life.rage);
    }

    #[test]
    fn left_alone_it_lives_on_only_where_it_may() {
        let mut life = Life::default();
        life.look([0.8, 0.3], AWAY);
        life.arrive();
        let aside = life.at[0];
        let mut blinks = 0;
        for _ in 0..450 {
            let before = life.blink.is_some();
            life.step(0.066, [0.0; 2], true);
            assert!(life.pace(true) > 0);
            blinks += u32::from(life.blink.is_some() && !before);
        }
        // It is bored by now, and stares ahead.
        assert!((2..10).contains(&blinks), "{blinks}");
        assert!(life.at[0].abs() < 0.13 && aside > 0.3, "{:?}", life.at);
        settle(&mut life, 0.007);
        assert_eq!(life.pace(false), 0);
    }
}
