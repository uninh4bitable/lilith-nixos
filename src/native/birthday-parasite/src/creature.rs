//! The body plans. All coordinates are native pixels, all rhythms are
//! integer harmonics of the loop, so the last frame flows into the first.
use crate::{flesh::*, gaster::*};
use std::f32::consts::{PI, TAU};

pub const NAMES: &str = include_str!("names.txt");

const fn deg(d: f32) -> f32 {
    d * PI / 180.
}
fn polar(c: P, a: f32, r: f32) -> P {
    (c.0 + r * a.cos(), c.1 + r * a.sin())
}

/// Vital signs shared by the organs of one creature.
#[derive(Clone, Copy)]
struct Pulse {
    t: f32,
    /// Two unequal squeezes per loop, and the slower refills between them.
    jet: f32,
    fill: f32,
}
impl Pulse {
    fn new(t: f32) -> Self {
        Self {
            t,
            jet: beat(t, 0.18, 0.15) + 0.6 * beat(t, 0.63, 0.12),
            fill: beat(t, 0.4, 0.2) + 0.7 * beat(t, 0.86, 0.17),
        }
    }
    /// Matter arriving at `u`; it runs from u = 1 (far) to u = 0 (hotspot).
    fn gulp(&self, u: f32) -> f32 {
        beat(self.t + u * 0.4, 0.5, 0.13) + 0.8 * beat(self.t + u * 0.4, 0.98, 0.11)
    }
    fn charge(&self, u: f32) -> f32 {
        (0.14 + 0.72 * self.gulp(u) + 0.12 * self.fill).clamp(0., 1.)
    }
    fn sway(&self, ph: f32) -> f32 {
        wave(self.t, 1, ph) + 0.35 * wave(self.t, 2, ph * 1.7 + 0.2)
    }
    fn wag(&self, n: i32, ph: f32, a: f32) -> impl Fn(f32) -> f32 + use<> {
        let t = self.t;
        move |u| a * u * wave(t - u * 0.4 / n as f32, n, ph)
    }
    /// One word per loop in the lumen, each letter wiped in from above.
    fn speak(&self, b: &mut Body, c: P, word: &str) {
        let letters = word.as_bytes();
        let x = self.t * letters.len() as f32;
        let k = x as usize;
        let (now, old) = (
            letter(letters[k % letters.len()]),
            letter(letters[(k + letters.len() - 1) % letters.len()]),
        );
        let line = (x.fract() * 24.) as usize;
        b.glyph(
            c,
            std::array::from_fn(|r| if r < line { now[r] } else { old[r] }),
        );
    }
    /// Granules streaming along a path towards the hotspot.
    fn stream(&self, b: &mut Body, path: &[P], count: usize, off: f32) {
        for k in 0..count {
            let u = 1. - (self.t * 2. + k as f32 / count as f32 + off).fract();
            let (x, y) = spline(path, u);
            let side = if k % 2 == 0 { 1.4 } else { -1.4 } * (PI * u).sin();
            b.grain((x + side, y - side), if k % 3 == 0 { BLOOD } else { VEIN });
        }
    }
}

/// The whole animal, stinger at (1, 1).
fn default(t: f32) -> Body {
    let v = Pulse::new(t);
    let (jet, fill) = (v.jet, v.fill);
    let mut b = Body::new(2.4, (0, 0));
    b.wall = 1.4;
    let bend = v.sway(0.12);
    let neck = (4.5 + 0.7 * bend, 4.5 - 0.7 * bend);
    let mid = (
        9.4 + 0.6 * jet + 0.6 * v.sway(0.3),
        9.3 + 0.6 * jet - 0.6 * v.sway(0.3),
    );
    let back = (
        13. + 0.8 * jet + 0.9 * v.sway(0.5),
        12.8 + 0.8 * jet - 0.9 * v.sway(0.5),
    );
    let spine = [(1., 1.), neck, mid, back];
    b.limb(
        &spine,
        &[0.5, 1.45, 4.3 - 1.1 * jet + 0.6 * fill, 2.5 - 0.4 * jet],
        |u| {
            (
                1. + 0.55 * v.gulp(u) * (u * 4.).min(1.) * (1.25 - u),
                v.charge(u),
            )
        },
    );
    let l = 0.5 + 0.5 * v.sway(0.05);
    let r = 0.5 + 0.5 * v.sway(0.52);
    let hip = (5.9 - 1.5 * l, 13.2 + 0.9 * l);
    let brow = (13.6 + 1.2 * r, 6.2 - 1.3 * r);
    b.limb(&[(7.4, 10.4), hip], &[2.2, 0.9 + 1.3 * l], |u| {
        (1., v.charge(0.5 + u * 0.3))
    });
    b.limb(&[(10.4, 7.2), brow], &[2.2, 0.9 + 1.3 * r], |u| {
        (1., v.charge(0.4 + u * 0.3))
    });
    // Ripples run along both edges of the mantle, up to the neck.
    for (edge, off) in [
        ([brow, (9.6, 4.6), neck], 0.),
        ([hip, (4.4, 9.4), neck], 0.27),
    ] {
        for k in 0..2 {
            let u = (t * 3. + off + 0.5 * k as f32).fract();
            let p = spline(&edge, u);
            b.limb(
                &[p, (p.0 + 0.1, p.1 + 0.1)],
                &[1.75 * (PI * u).sin(); 2],
                |_| (1., v.charge(0.6 - 0.6 * u) + 0.25),
            );
        }
    }
    // On each stroke every whip trails along the axis of the stinger. Two of
    // them hanging side by side would read as legs.
    let tip = |u: f32| v.charge(0.9 + u * 0.5);
    b.whip(
        brow,
        deg(-14. + 34. * jet),
        8.4,
        deg(125. - 70. * jet),
        v.wag(1, 0.1, 0.9),
        1.5,
        tip,
    );
    b.whip(
        back,
        deg(24. + 8. * jet),
        9.2,
        deg(-110. + 80. * jet),
        v.wag(1, 0.35, 0.9),
        1.9,
        tip,
    );
    b.whip(
        back,
        deg(54. - 4. * jet),
        10.4,
        deg(118. - 90. * jet),
        v.wag(1, 0.6, 0.9),
        1.9,
        tip,
    );
    b.whip(
        hip,
        deg(70. - 30. * jet),
        7.4,
        deg(-165. + 115. * jet),
        v.wag(1, 0.85, 0.8),
        1.5,
        tip,
    );
    b.pin(1, 1, BONE);
    v.stream(&mut b, &spine, 5, 0.);
    v.speak(&mut b, (mid.0 + 0.8, mid.1 + 0.8), "BIRTH");
    b
}

/// The same species curled up small, two whips holding a character.
fn imp(t: f32, word: &str) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(2., (0, 0));
    b.wall = 1.1;
    let bend = v.sway(0.12);
    let mid = (
        7.4 + 0.5 * v.jet + 0.4 * v.sway(0.3),
        7.3 + 0.5 * v.jet - 0.4 * v.sway(0.3),
    );
    let spine = [
        (1., 1.),
        (3.7 + 0.5 * bend, 3.7 - 0.5 * bend),
        mid,
        (9.6, 9.6),
    ];
    b.limb(
        &spine,
        &[0.5, 1.4, 3.9 - 0.8 * v.jet + 0.5 * v.fill, 2.4],
        |u| {
            (
                1. + 0.5 * v.gulp(u) * (u * 4.).min(1.) * (1.2 - u),
                v.charge(u),
            )
        },
    );
    let tip = |u: f32| v.charge(0.8 + u * 0.5);
    let hold = 12. * v.jet;
    b.whip(
        (9.8, 6.2),
        deg(-8. - hold),
        14.6,
        deg(150. + hold),
        v.wag(1, 0.1, 0.3),
        1.8,
        tip,
    );
    b.whip(
        (6.2, 9.8),
        deg(98. + hold),
        14.6,
        deg(-150. - hold),
        v.wag(1, 0.6, 0.3),
        1.8,
        tip,
    );
    b.pin(1, 1, BONE);
    v.stream(&mut b, &spine, 3, 0.);
    v.speak(&mut b, mid, word);
    b
}
/// Where the wave stands on a held character: twice per loop it runs from its
/// far corner towards the body, and is gone in between.
fn front(t: f32) -> f32 {
    20. - 32. * (t * 2.).fract()
}
fn carry(t: f32, word: &str, rows: &'static [u8], x: i32, y: i32) -> Body {
    let mut b = imp(t, word);
    b.stamp(x, y, rows, front(t));
    b
}

/// One probing finger, the other digits curled over the palm.
fn pointer(t: f32) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(1.3, (0, 0));
    b.wall = 1.2;
    let lift = 0.7 * v.fill - 0.5 * v.jet;
    let finger = [
        (8., 1.),
        (8. + 0.25 * v.sway(0.1), 5.5),
        (8.2 + 0.4 * v.sway(0.2), 10.5),
        (10.2, 14.6 - lift),
    ];
    b.limb(&finger, &[0.7, 1.5, 1.75, 4.1 + 0.4 * v.fill], |u| {
        (
            1. + 0.45 * v.gulp(u) * (u * 5.).min(1.) * (1.2 - u),
            v.charge(u),
        )
    });
    b.limb(
        &[(11., 14.8 - lift), (16.4 + 0.4 * v.sway(0.6), 15.2 - lift)],
        &[4.1, 3.7 - 0.5 * v.jet],
        |u| (1., v.charge(0.6 + 0.3 * u)),
    );
    // Digits flex one after another.
    for k in 0..3 {
        let f = k as f32;
        let flex = beat(t, 0.2 + 0.13 * f, 0.2) + 0.6 * beat(t, 0.7 + 0.1 * f, 0.14);
        let x = 12.6 + 3. * f;
        b.limb(
            &[(x, 13.), (x + 0.2, 10.2 + 0.6 * f + 1.6 * flex)],
            &[1.6, 1.35],
            |u| (1., (v.charge(0.6 + 0.12 * f) + 0.5 * flex * u).min(1.)),
        );
        b.groove(&[(x - 1.5, 9. + 0.6 * f), (x - 1.4, 12.4 + 0.3 * f + flex)]);
    }
    b.pin(8, 1, BONE);
    let tip = |u: f32| v.charge(0.9 + u * 0.4);
    let grip = 40. * v.jet;
    b.whip(
        (6.8, 14.),
        deg(214. + grip),
        6.8,
        deg(-140. + grip),
        v.wag(1, 0.2, 0.5),
        1.6,
        tip,
    );
    b.whip(
        (11., 18.),
        deg(110.),
        6.2,
        deg(110. - 2. * grip),
        v.wag(1, 0.5, 0.8),
        1.8,
        tip,
    );
    b.whip(
        (16., 18.),
        deg(64.),
        7.2,
        deg(-130. + 2. * grip),
        v.wag(1, 0.8, 0.8),
        1.8,
        tip,
    );
    v.stream(&mut b, &finger, 3, 0.);
    v.speak(&mut b, (13., 15.6 - lift), "LINK");
    b
}

/// A talon seen from the side. Reaching and clenched are one animal in two
/// postures, so the grip closes on the same point it reached for.
fn claw(t: f32, shut: bool) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(0.9, (0, 0));
    b.wall = 1.1;
    // A clenched claw tightens in short tugs instead of breathing.
    let tug = beat(t, 0.12, 0.09) + 0.7 * beat(t, 0.34, 0.08) + 0.9 * beat(t, 0.74, 0.1);
    let (squeeze, c) = if shut {
        (tug, (12. + 0.3 * v.sway(0.2), 6.6 + 0.8 * tug))
    } else {
        (0., (12. + 0.5 * v.sway(0.3), 6.4 + 0.6 * v.fill))
    };
    let r = 3.7 + 0.5 * v.fill * f32::from(!shut) - 0.5 * squeeze;
    b.limb(
        &[(c.0 - 1.9, c.1 + 0.2), (c.0 + 1.9, c.1)],
        &[r, r - 0.4],
        |u| (1., (v.charge(0.6 + u * 0.2) + 0.06 * squeeze).min(1.)),
    );
    let e =
        move |f: f32| move |u: f32| (v.charge(0.55 - u * 0.5 + f * 0.2) + 0.06 * squeeze).min(1.);
    for (k, s) in [-1f32, 1.].into_iter().enumerate() {
        let f = k as f32;
        let (out, inn) = ((c.0 + s * 4.2, c.1 + 1.2), (c.0 + s * 1.6, c.1 + 2.6));
        let face = |a: f32| if s > 0. { deg(a) } else { PI - deg(a) };
        if shut {
            // Hooks meet under the hotspot; the tips dig in with every tug.
            b.whip(
                out,
                face(44. + 6. * tug),
                14.2 - tug,
                s * deg(150. + 16. * tug),
                |_| 0.,
                2.,
                e(f),
            );
            b.whip(
                inn,
                face(84.),
                8. - 0.8 * tug,
                s * deg(-46. + 20. * tug),
                v.wag(1, 0.3 + f * 0.4, 0.2),
                1.5,
                e(f + 0.5),
            );
        } else {
            let reach = beat(t, 0.2 + 0.12 * f, 0.2) + 0.6 * beat(t, 0.7 + 0.1 * f, 0.14);
            b.whip(
                out,
                face(12. - 14. * reach),
                13.4 + reach,
                s * deg(128. - 26. * reach),
                v.wag(1, 0.4 * f, 0.25),
                2.,
                e(f),
            );
            b.whip(
                inn,
                face(70. - 10. * reach),
                9.4 + reach,
                s * deg(40. + 24. * v.sway(0.2 + f * 0.4)),
                v.wag(1, 0.2 + 0.4 * f, 0.4),
                1.6,
                e(f + 0.5),
            );
        }
        // The stump trails upwards, never twice the same way.
        b.whip(
            (c.0 + s * 2.2, c.1 - 2.6),
            face(-62.),
            4.6 - 1.4 * squeeze,
            s * deg(80. * v.sway(0.1 + 0.45 * f)),
            v.wag(1, f * 0.5, 0.6),
            1.5,
            |u| v.charge(0.7 + u * 0.3),
        );
    }
    if shut {
        // Rootlets spread over whatever is held and are drawn back in.
        for (k, a) in [200f32, 155., 25., -20.].into_iter().enumerate() {
            let g = beat(t, 0.2 + 0.22 * k as f32, 0.2);
            let p = (12., 17.);
            b.thread(
                &[
                    polar(p, deg(a), 3.),
                    polar(p, deg(a + 8.), 5.5),
                    polar(p, deg(a - 10.), 9.),
                ],
                0.,
                g,
                0.5,
            );
        }
    }
    v.speak(&mut b, c, if shut { "HOLD" } else { "GRAB" });
    b
}

/// A sinew through the text caret. The middle column never moves.
fn text(t: f32) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(1.2, (0, 0));
    let rod = [(12., 3.6), (12., 12.), (12., 20.4)];
    // Two bulges cross each other away from the caret point.
    let lump = |u: f32| beat(t + u * 0.9, 0.6, 0.12) + 0.8 * beat(t - u * 0.9, 0.1, 0.1);
    b.limb(&rod, &[0.62, 0.55, 0.62], |u| {
        let calm = ((u - 0.5).abs() * 5.).min(1.);
        (1. + 1.7 * lump(u) * calm, (0.45 + 0.55 * lump(u)).min(1.))
    });
    for (k, (y, up)) in [(3.8, -1.), (3.8, -1.), (20.2, 1.), (20.2, 1.)]
        .into_iter()
        .enumerate()
    {
        let side = if k % 2 == 0 { -1. } else { 1. };
        let f = k as f32 * 0.23;
        let flex = beat(t, 0.15 + f, 0.18) + 0.6 * beat(t, 0.62 + f, 0.14);
        let a = if side > 0. {
            deg(up * 28.)
        } else {
            PI - deg(up * 28.)
        };
        b.whip(
            (12., y),
            a,
            5.2 + 1.2 * flex,
            side * up * deg(-70. + 130. * flex),
            v.wag(1, f, 0.3),
            1.2,
            |u| (0.35 + 0.65 * beat(t - u * 0.3, 0.3 + f, 0.2)).min(1.),
        );
    }
    for y in 9..=15 {
        let glow = 0.7 * lump((y as f32 - 3.6) / 16.8);
        b.pin(12, y, if y == 12 { BONE } else { letter_ink(glow) });
    }
    b
}

/// Four sinews that point at an exact pixel. Out of each gland three nerves
/// creep to the rim of the grid, feel around and are swallowed again.
fn crosshair(t: f32) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(0.7, (0, 0));
    let c = (12., 12.);
    for k in 0..4 {
        let a = deg(90. * k as f32);
        let f = [0., 0.56, 0.27, 0.8][k];
        // Out slowly and back, never all four together.
        let out = |ph: f32| 0.5 - 0.5 * wave(t - 0.08 * wave(t, 1, f + ph), 1, f + ph + 0.25);
        let full = out(0.02);
        b.thread(&[polar(c, a, 3.), polar(c, a, 6.)], 0., 1., 0.2);
        // The gland is spent while its nerves are out.
        b.limb(
            &[polar(c, a, 5.2), polar(c, a, 6.4)],
            &[0.8, 1.75 - 1.1 * full],
            |_| (1., 0.3),
        );
        for (s, ph, len) in [(0f32, 0., 4.4), (-1., 0.07, 5.6), (1., -0.06, 5.6)] {
            let g = out(ph);
            b.nerve(
                polar(c, a, 6.),
                a + s * deg(46.) + deg(16.) * v.sway(f + ph),
                0.8 + len * g,
                -s * deg(118. - 128. * out(ph + 0.12)),
                v.wag(2, f + 0.3 * s, 0.9),
                if s == 0. { 0.2 } else { 0.5 },
            );
        }
    }
    b.pin(12, 12, BONE);
    b
}
fn cell(t: f32) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(1.8, (0, 0));
    b.wall = 1.;
    for k in 0..4 {
        let f = k as f32 * 0.25;
        let push = beat(t, f + 0.1, 0.22) + 0.5 * beat(t, f + 0.6, 0.15);
        let a = deg(90. * k as f32);
        b.limb(
            &[(12., 12.), polar((12., 12.), a, 6.6 + 1.4 * push)],
            &[2.7, 1.9 + 0.7 * push],
            |u| (1., (0.15 + 0.75 * beat(t - u * 0.12, f + 0.1, 0.2)).min(1.)),
        );
    }
    let step = 0.5 + 0.5 * v.sway(0.) / 1.35;
    b.nucleus((12., 12.), 0.3 + 0.6 * step);
    for k in 0..4 {
        let a = deg(90. * k as f32);
        let r = 3.4 + 3.6 * (t * 2. + 0.25 * k as f32).fract();
        b.grain(polar((12., 12.), a, r), BLOOD);
    }
    b
}

/// The spinner is a hand that points round the clock.
fn spinner(b: &mut Body, t: f32, (x, y): (i32, i32)) {
    b.stamp(x, y, &HANDS[(t * 8.) as usize % 4], front(t));
}

/// The animal chases its own tail round the spinner.
fn wait(t: f32) -> Body {
    let mut b = Body::new(1.4, (0, 0));
    b.wall = 1.1;
    let head = TAU * t;
    let ring: Vec<P> = (0..=20)
        .map(|i| {
            let u = i as f32 / 20.;
            let a = head - u * deg(318.);
            polar((12., 12.), a, 7.7 + 0.5 * wave(t, 3, u * 1.5))
        })
        .collect();
    let gulp = |u: f32| beat(t * 2. + u, 0.5, 0.2);
    b.limb(&ring, &[2.1, 3., 2.5, 1.9, 1.3, 0.5], |u| {
        (
            1. + 0.3 * gulp(u),
            (0.12 + 0.15 * u + 0.6 * gulp(u)).clamp(0., 1.),
        )
    });
    let jaw = 0.5 + 0.5 * wave(t, 4, 0.);
    for s in [-1., 1.] {
        b.whip(
            ring[0],
            head + deg(90. + s * (22. + 26. * jaw)),
            4.6,
            -s * deg(60.),
            |_| 0.,
            1.4,
            |_| 0.9,
        );
    }
    spinner(&mut b, t, (10, 10));
    for k in 0..3 {
        let u = (t * 3. + k as f32 / 3.).fract();
        b.grain(spline(&ring, u * 0.8), LIT);
    }
    b
}

fn progress(t: f32) -> Body {
    let mut b = imp(t, "RUN");
    spinner(&mut b, t, (15, 15));
    b
}

/// A head with two barbs. The point itself is exact.
fn barb(b: &mut Body, p: P, a: f32, len: f32, open: f32, e: f32) {
    for s in [-1., 1.] {
        b.whip(
            p,
            a + s * (PI - deg(47. + open)),
            len,
            s * deg(12.),
            |_| 0.,
            0.95,
            |_| e,
        );
    }
}

fn mover(t: f32, scroll: bool) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(0.9, (0, 0));
    b.wall = 1.;
    let c = (12., 12.);
    let r = 3.1 + 0.4 * v.fill - 0.3 * v.jet;
    b.limb(&[(11.6, 12.), (12.4, 12.)], &[r, r], |_| {
        (1., v.charge(0.4))
    });
    for k in 0..4 {
        // Extension runs round the four arms: the animal kneads the canvas.
        let f = k as f32 * 0.25;
        let push = beat(t, f + 0.12, 0.24) + 0.4 * beat(t, f + 0.62, 0.14);
        let a = deg(90. * k as f32);
        let e = (0.2 + 0.8 * push).min(1.);
        let end = polar(c, a, 10.);
        if !scroll {
            b.limb(
                &[polar(c, a, 2.), polar(c, a, 6.), end],
                &[1.5, 0.75, 0.55],
                |u| (1. + 0.5 * beat(t - u * 0.15, f, 0.14), e),
            );
        }
        barb(&mut b, end, a, 4.9 + 0.5 * push, 12. * push, e);
    }
    let step = 0.5 + 0.5 * v.sway(0.1) / 1.35;
    b.nucleus(c, 0.3 + 0.65 * step);
    b
}

/// Muscle stretched along `a`, barbed at both ends.
fn stretch(t: f32, a: f32) -> Body {
    let mut b = Body::new(0.7, (0, 0));
    b.wall = 1.;
    let c = (12., 12.);
    let pull = beat(t, 0.2, 0.2) + 0.6 * beat(t, 0.7, 0.16);
    let run = |u: f32| beat(t - u * 0.35, 0.32, 0.12) + beat(t + u * 0.35, 1.12, 0.12);
    let far = if (a.sin() * a.cos()).abs() > 0.1 {
        11.4
    } else {
        10.
    };
    let (p, q) = (polar(c, a, -far), polar(c, a, far));
    b.limb(
        &[
            p,
            polar(c, a, -far * 0.6),
            polar(c, a, -far * 0.24),
            polar(c, a, far * 0.24),
            polar(c, a, far * 0.6),
            q,
        ],
        &[0.55, 0.75, 2.7 - 1.1 * pull, 2.7 - 1.1 * pull, 0.75, 0.55],
        |u| (1. + 0.45 * run(u), (0.25 + 0.65 * run(u)).min(1.)),
    );
    for (s, at) in [(-1., 0.06), (1., 0.4)] {
        let bite = beat(t, at + 0.1, 0.16) + 0.6 * beat(t, at + 0.55, 0.12);
        barb(
            &mut b,
            polar(c, a, s * far),
            if s > 0. { a } else { a + PI },
            6.6 - 0.6 * bite,
            12. * bite,
            (0.35 + 0.6 * bite).min(1.),
        );
    }
    // One slack filament leaves the belly and is taken back in.
    let n = a + PI / 2.;
    for (s, at) in [(1., 0.1), (-1., 0.6)] {
        let g = ramp((t + 1. - at).fract(), 0., 0.2) - ramp((t + 1. - at).fract(), 0.3, 0.5);
        let arc = [
            polar(c, a, -4. * s),
            polar(polar(c, a, -1.5 * s), n, s * 4.4 * g),
            polar(polar(c, a, 1.5 * s), n, s * 4.4 * g),
            polar(c, a, 4. * s),
        ];
        if g > 0.4 {
            b.thread(&arc, 0., 1., 0.5);
        }
    }
    b.nucleus(c, 0.35 + 0.55 * pull.min(1.));
    b
}

/// Two muscles pulling a seam apart.
fn split(t: f32) -> Body {
    let mut b = Body::new(0.6, (0, 0));
    for (s, at) in [(-1f32, 0.05), (1., 0.45)] {
        let pull = beat(t, at + 0.12, 0.2) + 0.6 * beat(t, at + 0.6, 0.14);
        let x = 12. + s * (2.6 + 0.5 * pull);
        let lump = |u: f32| beat(t - s * u * 0.5, at + 0.3, 0.16);
        b.limb(
            &[(x, 4.), (x + s * 0.5 * pull, 12.), (x, 20.)],
            &[0.6, 0.9, 0.6],
            |u| (1. + 0.9 * lump(u), (0.35 + 0.6 * lump(u)).min(1.)),
        );
        let a = if s > 0. { 0. } else { PI };
        let end = (12. + s * 10., 12.);
        b.limb(&[(x, 12.), end], &[1.1 + 0.5 * pull, 0.55], |_| {
            (1., (0.3 + 0.6 * pull).min(1.))
        });
        barb(
            &mut b,
            end,
            a,
            4.9 + 0.5 * pull,
            10. * pull,
            (0.35 + 0.6 * pull).min(1.),
        );
    }
    b
}

/// A foot fixed to the border under the hotspot, one arm hauling outwards.
fn haul(t: f32, a: f32) -> Body {
    let mut b = Body::new(0.8, (0, 0));
    b.wall = 1.;
    let c = (12., 12.);
    let pull = beat(t, 0.22, 0.2) + 0.6 * beat(t, 0.72, 0.15);
    let diagonal = (a.sin() * a.cos()).abs() > 0.1;
    let far = if diagonal { 12. } else { 10. };
    let end = polar(c, a, far);
    let run = |u: f32| beat(t - u * 0.3, 0.3, 0.13) + 0.8 * beat(t - u * 0.3, 0.82, 0.11);
    b.limb(
        &[
            polar(c, a, -3. + 0.6 * pull),
            polar(c, a, 1.),
            polar(c, a, far * 0.55),
            end,
        ],
        &[2.3 - 0.5 * pull, 2. - 0.3 * pull, 0.8, 0.55],
        |u| (1. + 0.45 * run(u), (0.25 + 0.65 * run(u)).min(1.)),
    );
    barb(
        &mut b,
        end,
        a,
        6.6 - 0.6 * pull,
        12. * pull,
        (0.4 + 0.6 * run(1.)).min(1.),
    );
    for (s, at) in [(-1., 0.0), (1., 0.35)] {
        let grip = beat(t, at + 0.12, 0.18) + 0.6 * beat(t, at + 0.62, 0.13);
        let along = if diagonal {
            a + s * deg(135.)
        } else {
            a + s * deg(90.)
        };
        b.whip(
            polar(c, a, -1.),
            along,
            9. - 0.8 * grip,
            -s * deg(26. - 60. * grip),
            |_| 0.,
            1.7,
            |u| (0.3 + 0.6 * beat(t - u * 0.2, at + 0.12, 0.18)).min(1.),
        );
    }
    b.nucleus(c, 0.35 + 0.55 * pull.min(1.));
    b
}

fn stalk(t: f32, down: bool) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(0.8, (0, 0));
    b.wall = 1.;
    let c = (12. + 0.4 * v.sway(0.4), 15.4);
    let spine = [(12., 1.), (12. + 0.4 * v.sway(0.2), 8.), c];
    b.limb(
        &spine,
        &[0.55, 0.9, 3.1 + 0.4 * v.fill - 0.5 * v.jet],
        |u| {
            (
                1. + 0.6 * v.gulp(u) * (1.2 - u) * (u * 4.).min(1.),
                v.charge(u),
            )
        },
    );
    barb(
        &mut b,
        (12., 1.),
        deg(-90.),
        7.4 - v.jet,
        10. * v.jet,
        v.charge(0.1),
    );
    for k in 0..3 {
        let f = k as f32 * 0.3;
        b.whip(
            (10. + 2. * k as f32, 17.),
            deg(128. - 38. * k as f32),
            6.,
            deg(-70. + 70. * k as f32),
            v.wag(1, f, 0.8),
            1.6,
            |u| v.charge(0.8 + u * 0.4),
        );
    }
    v.speak(&mut b, c, if down { "DOWN" } else { "UP" });
    b
}

fn ring(b: &mut Body, c: P, r: f32, thick: f32, t: f32, turns: f32) {
    let pts: Vec<P> = (0..=24)
        .map(|i| {
            let u = i as f32 / 24.;
            polar(c, TAU * u, r + 0.35 * wave(t, 1, u * 3.))
        })
        .collect();
    b.limb(&pts, &[thick, thick], |u| {
        let g = beat(t * turns + u, 0.5, 0.2) + 0.8 * beat(t * turns + u, 0.98, 0.16);
        (1. + 0.55 * g, (0.2 + 0.75 * g).min(1.))
    });
}

fn forbidden(t: f32) -> Body {
    let mut b = Body::new(1.3, (0, 0));
    b.wall = 1.1;
    ring(&mut b, (12., 12.), 8.2, 1.75, t, 1.);
    let run = |u: f32| beat(t - u * 0.4, 0.4, 0.13) + 0.8 * beat(t + u * 0.4, 1.2, 0.12);
    b.limb(
        &[(6.4, 6.4), (12., 12.), (17.6, 17.6)],
        &[1.5, 1.35, 1.5],
        |u| (1. + 0.55 * run(u), (0.3 + 0.7 * run(u)).min(1.)),
    );
    // Filaments try to cross the bar and are cut off.
    for (s, at) in [(1f32, 0.05), (-1., 0.55)] {
        let k = (t + 1. - at).fract();
        let arc = [
            (12. + s * 6., 12. - s * 5.4),
            (12. + s * 3.6, 12. - s * 5.),
            (12. + s * 2.2, 12. - s * 2.),
        ];
        b.thread(&arc, ramp(k, 0.3, 0.5), ramp(k, 0., 0.25), 0.4);
    }
    b
}

fn lens(t: f32, grow: bool) -> Body {
    let v = Pulse::new(t);
    let mut b = Body::new(1.5, (0, 0));
    b.wall = 1.;
    ring(&mut b, (10., 10.), 7.2, 1.45, t, 1.);
    b.limb(
        &[
            (15.6, 15.6),
            (18. + 0.5 * v.sway(0.2), 18. - 0.5 * v.sway(0.2)),
            (20.4, 20.4),
        ],
        &[1.6, 2.1 + 0.3 * v.fill, 1.3],
        |u| (1., v.charge(0.4 + u * 0.4)),
    );
    b.whip(
        (20., 20.2),
        deg(10.),
        4.6,
        deg(-120. + 60. * v.jet),
        v.wag(1, 0.2, 0.7),
        1.2,
        |_| 0.4,
    );
    b.whip(
        (20., 20.2),
        deg(84.),
        4.2,
        deg(110. - 60. * v.jet),
        v.wag(1, 0.7, 0.7),
        1.2,
        |_| 0.4,
    );
    const PLUS: &[u8] = &[4, 4, 31, 4, 4];
    const MINUS: &[u8] = &[31];
    if grow {
        b.stamp(8, 8, PLUS, front(t))
    } else {
        b.stamp(8, 10, MINUS, front(t))
    }
    b
}

/// Hotspot and drawing for one canonical name.
pub fn hot(name: &str) -> (usize, usize) {
    match name {
        "default" | "progress" | "help" | "context-menu" | "copy" | "alias" | "dnd-move"
        | "no-drop" => (1, 1),
        "right_ptr" => (22, 1),
        "pointer" => (8, 1),
        "zoom-in" | "zoom-out" => (10, 10),
        "up_arrow" => (12, 1),
        "down_arrow" => (12, 22),
        "pencil" => (1, 22),
        "grab" | "grabbing" => (12, 14),
        _ => (12, 12),
    }
}

/// Loop length in frames.
pub fn frames(name: &str) -> usize {
    match name {
        "default" => 120,
        "pointer" | "grab" | "right_ptr" | "pencil" | "crosshair" => 96,
        "wait" => 48,
        _ => 72,
    }
}

fn body(name: &str, t: f32) -> (Body, Pose) {
    let pose = match name {
        "right_ptr" => Pose::FlipX,
        "pencil" | "down_arrow" => Pose::FlipY,
        "vertical-text" | "row-resize" => Pose::Turn,
        _ => Pose::Plain,
    };
    let mut body = match name {
        "default" | "right_ptr" | "pencil" => default(t),
        "pointer" => pointer(t),
        "grab" => claw(t, false),
        "grabbing" => claw(t, true),
        "text" | "vertical-text" => text(t),
        "crosshair" => crosshair(t),
        "cell" => cell(t),
        "wait" => wait(t),
        "progress" => progress(t),
        "move" => mover(t, false),
        "all-scroll" => mover(t, true),
        "help" => carry(t, "HELP", &[14, 17, 1, 6, 4, 0, 4], 14, 13),
        "context-menu" => carry(t, "MENU", &[31, 17, 31, 17, 31], 14, 14),
        "copy" => carry(t, "COPY", &[4, 4, 31, 4, 4], 14, 14),
        "alias" => carry(t, "LINK", &[15, 3, 5, 9, 16], 14, 14),
        "dnd-move" => carry(t, "MOVE", &[4, 10, 21, 10, 4], 14, 14),
        "no-drop" => carry(t, "NO", &[17, 27, 14, 27, 17], 14, 14),
        "not-allowed" => forbidden(t),
        "zoom-in" => lens(t, true),
        "zoom-out" => lens(t, false),
        "ew-resize" => stretch(t, 0.),
        "ns-resize" => stretch(t, deg(90.)),
        "nesw-resize" => stretch(t, deg(-45.)),
        "nwse-resize" => stretch(t, deg(45.)),
        "col-resize" | "row-resize" => split(t),
        "e-resize" => haul(t, 0.),
        "se-resize" => haul(t, deg(45.)),
        "s-resize" => haul(t, deg(90.)),
        "sw-resize" => haul(t, deg(135.)),
        "w-resize" => haul(t, deg(180.)),
        "nw-resize" => haul(t, deg(-135.)),
        "n-resize" => haul(t, deg(-90.)),
        "ne-resize" => haul(t, deg(-45.)),
        "up_arrow" | "down_arrow" => stalk(t, name == "down_arrow"),
        _ => unreachable!("{name}"),
    };
    body.upright(pose);
    (body, pose)
}

/// The moment of the loop shown when nothing may move. It is frame 0, so a
/// client's still image and the first live frame are the same picture.
fn rest(name: &str) -> f32 {
    match name {
        "default" | "right_ptr" | "pencil" => 0.86,
        _ => 0.,
    }
}

/// The finished loop.
pub fn grow(name: &str) -> Vec<Grid> {
    let n = frames(name);
    let poses: Vec<_> = (0..n)
        .map(|i| body(name, (i as f32 / n as f32 + rest(name)).fract()))
        .collect();
    let mut film: Vec<Grid> = poses.iter().map(|(b, _)| b.render()).collect();
    settle(&mut film, 3);
    for (g, (b, pose)) in film.iter_mut().zip(&poses) {
        cohere(g, 5);
        b.overlay(g);
        *g = pose.lay(*g);
        keyline(g);
    }
    film
}
