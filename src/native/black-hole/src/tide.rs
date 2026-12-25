//! What a hole does to a window: a skin of masses and threads that is pulled off the desk and falls into it.
//!
//! The hole floats before the desk, so it pulls the window up as well as over. Every knot of the skin sticks to its place
//! until more tears at it than it can bear: the near edge comes off first, and from there the tear runs through the window
//! while what is not reached yet lies still. What is loose hangs between the desk and the hole on its threads, which
//! give way as they are stretched, and stay as long as they became.
//!
//! Far out it is Newton's gravity, in the form of Paczynski and Wiita, which has a radius at which nothing holds out. Near a hole that
//! spins space itself runs inwards like a river, and round (Hamilton and Lisle 2008): what comes there is carried along, around
//! the hole in the plane of its disc, before it on one side and behind it on the other, and in. Nothing here knows how a
//! window that is swallowed should look.
//!
//! Lengths are pixels, x to the right, y down, z towards us.
//!
//! The way is computed once, a few moments in each frame while the hole is still on its own way, and kept as a list
//! of pictures. Gravity does not know forward from
//! backward: a window that comes out goes the same way with the clock reversed, which is what a white
//! hole is. So it is laid down on the desk from one edge to the other, and is at rest where it arrives, exactly in its place.

/// Knots across and down, and moments kept.
pub const ACROSS: usize = 32;
pub const DOWN: usize = 22;
pub const MOMENTS: usize = 84;
/// With a rim, for a smooth curve through them.
pub const WIDE: usize = ACROSS + 2;
pub const HIGH: usize = DOWN + 2;

/// The pull of the hole, how much more of it there is in the end, and from when on.
const MASS: (f32, f32, f32) = (2.3, 4.6, 0.45);
/// How fast a knot springs back to its place, how far it can be pulled from that before it comes off, and the time in which that
/// becomes nothing: in the end all of it is loose.
const STICK: (f32, f32, f32, f32) = (1500.0, 0.0034, 0.08, 0.60);
/// The river: how hard it takes what is in it along; from how many radii on, and from where on wholly; how fast it goes round, as
/// a share of an orbit, and inwards; and how hard it draws all into the plane of the disc.
const RIVER: f32 = 46.0;
const SHORES: (f32, f32) = (13.0, 5.5);
const ROUND: f32 = 0.92;
const DOWNHILL: f32 = 0.34;
const LEVEL: f32 = 5.0;
/// What is drawn together turns faster, as whoever pulls the arms in: how hard what is loose is wound up around the way that it goes,
/// and from when on.
const WIND: (f32, f32, f32) = (30.0, 0.10, 0.55);
/// The size of a sheet, as a share of its way, from which on it is too large to be swung round as fast.
const LARGE: f32 = 0.55;
/// What sweeps round out there is slowed down by that, and the more the larger it is: nothing is flung about.
const SLOW: (f32, f32) = (2.4, 7.0);
/// Radii within which all that is left has to be for the hole to have it.
const HAS: f32 = 17.0;

const FINE: usize = 6;
const KNOTS: usize = ACROSS * DOWN;

pub struct Fall {
    /// How far every knot is from where it was: moment, row, column, with the rim. Empty as long as nothing moves.
    pub flow: Vec<[f32; 3]>,
    /// The share of the sheet that is in the hole by then.
    pub eaten: Vec<f32>,
    /// The box the sheet is seen in by then, relative to the hole: left, top, right, bottom.
    pub reach: Vec<[f32; 4]>,
    /// How it pulls at the hole by then, as the hole pulls at it: right, down, towards us, 1 at most.
    pub tug: Vec<[f32; 3]>,
    /// The time from which on all of it is gone, and until which nothing of it moves, 0 to 1.
    pub over: f64,
    pub still: f64,
    /// The time from which on the hole has all of it: what is not in yet is near.
    pub has: f64,
    /// What is left to compute.
    work: Option<Box<Work>>,
}

/// Where the hole is, and what it is like.
#[derive(Clone, Copy, Debug)]
pub struct Well {
    /// Its radius r_s, and how far it floats before the desk.
    pub r_s: f64,
    pub hover: f64,
    /// The axis of its spin: right, up, towards us. It turns around that as a right hand has it.
    pub axis: [f64; 3],
    /// From how far away it is seen.
    pub eye: f64,
}

/// A thread: from which knot to which, how long, and how much it holds.
type Thread = (u16, u16, f32, f32);

type Knots = [[f32; 3]; KNOTS];

/// The sheet in the middle of its fall.
struct Work {
    unit: f32,
    r_s: f32,
    hover: f32,
    eye: f32,
    wind: f32,
    axis: [f32; 3],
    home: Knots,
    threads: Vec<Thread>,
    at: Knots,
    speed: Knots,
    force: Knots,
    loose: [bool; KNOTS],
    inside: [bool; KNOTS],
    done: Fall,
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A window that stays in this box: left, top, right, bottom, relative to the hole.
pub fn rest(stays: [f32; 4]) -> Fall {
    Fall {
        flow: Vec::new(),
        eaten: vec![0.0; MOMENTS],
        reach: vec![stays; MOMENTS],
        tug: vec![[0.0; 3]; MOMENTS],
        over: 1.0,
        still: 0.0,
        has: 1.0,
        work: None,
    }
}

/// A window of `size` pixels whose corner is at `from`, relative to where the hole floats. It rests until all of its way is known:
/// `go_on`.
pub fn fall(from: [f64; 2], size: [f64; 2], well: Well) -> Fall {
    // The farthest corner is one unit away, and the whole fall takes one unit of time.
    let far = [
        from[0].abs().max((from[0] + size[0]).abs()),
        from[1].abs().max((from[1] + size[1]).abs()),
    ];
    let unit = far[0].hypot(far[1]).hypot(well.hover).max(1.0);
    let hover = (well.hover / unit) as f32;
    // Mirrored, as y goes down here: so it turns the other way around that.
    let axis = [
        -well.axis[0] as f32,
        well.axis[1] as f32,
        -well.axis[2] as f32,
    ];
    let home: Knots = std::array::from_fn(|i| {
        let part = [
            (i % ACROSS) as f64 / (ACROSS - 1) as f64,
            (i / ACROSS) as f64 / (DOWN - 1) as f64,
        ];
        let [x, y] = [0, 1].map(|k| ((from[k] + size[k] * part[k]) / unit) as f32);
        [x, y, -hover]
    });
    let step = [
        (size[0] / unit) as f32 / (ACROSS - 1) as f32,
        (size[1] / unit) as f32 / (DOWN - 1) as f32,
    ];
    // Along the threads, across the meshes, where they hold less, and from each to the next but one, against creases.
    const TO: [(i32, usize, f32); 6] = [
        (1, 0, 1.0),
        (0, 1, 1.0),
        (1, 1, 0.4),
        (-1, 1, 0.4),
        (2, 0, 0.22),
        (0, 2, 0.22),
    ];
    let mut threads: Vec<Thread> = Vec::with_capacity(TO.len() * KNOTS);
    for y in 0..DOWN {
        for x in 0..ACROSS {
            let i = y * ACROSS + x;
            for (dx, dy, hold) in TO {
                let (x, y) = (x as i32 + dx, y + dy);
                if (0..ACROSS as i32).contains(&x) && y < DOWN {
                    let long = (dx as f32 * step[0]).hypot(dy as f32 * step[1]);
                    threads.push((i as u16, (y * ACROSS + x as usize) as u16, long, hold));
                }
            }
        }
    }
    let stays = [from[0], from[1], from[0] + size[0], from[1] + size[1]].map(|v| v as f32);
    let knots = [[0.0f32; 3]; KNOTS];
    let mut work = Work {
        unit: unit as f32,
        r_s: (well.r_s / unit) as f32,
        hover,
        eye: (well.eye / unit) as f32,
        wind: WIND.0
            * (LARGE * (unit / size[0].hypot(size[1])) as f32)
                .min(1.0)
                .powi(2),
        axis,
        threads,
        at: home,
        home,
        speed: knots,
        force: knots,
        loose: [false; KNOTS],
        inside: [false; KNOTS],
        done: Fall {
            flow: Vec::with_capacity(MOMENTS * WIDE * HIGH),
            eaten: Vec::with_capacity(MOMENTS),
            reach: Vec::with_capacity(MOMENTS),
            tug: Vec::with_capacity(MOMENTS),
            over: 1.0,
            still: 0.0,
            has: 0.0,
            work: None,
        },
    };
    work.keep();
    Fall {
        work: Some(Box::new(work)),
        ..rest(stays)
    }
}

impl Fall {
    /// Whether its way is known.
    pub fn known(&self) -> bool {
        self.work.is_none()
    }

    /// Computes up to so many moments more, and returns how many are left of them. Then its way may be known.
    pub fn go_on(&mut self, mut moments: usize) -> usize {
        let Some(work) = &mut self.work else {
            return moments;
        };
        while moments > 0 && work.done.eaten.len() < MOMENTS {
            work.advance();
            work.keep();
            moments -= 1;
        }
        if work.done.eaten.len() == MOMENTS {
            let mut done = std::mem::replace(&mut work.done, rest([0.0; 4]));
            let last = done.eaten.iter().position(|share| *share >= 1.0);
            done.over = last.unwrap_or(MOMENTS - 1) as f64 / (MOMENTS - 1) as f64;
            let moves = |moment: &[[f32; 3]]| moment.iter().any(|d| dot(*d, *d) > 1.0);
            let first = done.flow.chunks(WIDE * HIGH).position(moves);
            done.still = first.unwrap_or(1).saturating_sub(1) as f64 / (MOMENTS - 1) as f64;
            *self = done;
        }
        moments
    }
}

impl Work {
    /// Goes on by one moment.
    fn advance(&mut self) {
        let Work {
            r_s,
            wind,
            axis,
            home,
            threads,
            at,
            speed,
            force,
            loose,
            inside,
            done,
            ..
        } = self;
        let (r_s, axis) = (*r_s, *axis);
        let (gone, moment) = (2.2 * r_s, done.eaten.len() - 1);
        let dt = 1.0 / ((MOMENTS - 1) * FINE) as f32;
        for fine in 0..FINE {
            let t = ((moment * FINE + fine) as f32 + 0.5) * dt;
            // The hole takes hold slowly, and in the end of everything.
            let mass = MASS.0 * smooth(0.0, 0.14, t) * (1.0 + MASS.1 * smooth(MASS.2, 0.95, t));
            let stiff = 1700.0 * (1.0 - 0.95 * smooth(0.04, 0.50, t));
            let bears = STICK.1 * (1.0 - smooth(STICK.2, STICK.3, t));
            // The later it is, the farther out the river begins.
            let shores = [SHORES.0, SHORES.1].map(|r| r * r_s * (1.0 + 2.2 * smooth(0.6, 0.95, t)));
            // The way that most of what is loose has before it.
            let mut way = [0.0f32; 3];
            for i in (0..KNOTS).filter(|i| loose[*i] && !inside[*i]) {
                for k in 0..3 {
                    way[k] += at[i][k];
                }
            }
            let long = dot(way, way).sqrt().max(1e-4);
            let way = way.map(|v| v / long);
            let light = *wind / WIND.0;
            let wind = *wind * smooth(WIND.1, WIND.2, t) * (1.0 - smooth(0.64, 0.86, t));
            let slow = (SLOW.1 + (SLOW.0 - SLOW.1) * light) * smooth(0.45, 0.75, t);
            for i in 0..KNOTS {
                if inside[i] {
                    // Its way does not depend on what pulls at it.
                    continue;
                }
                let p = at[i];
                let far = dot(p, p).sqrt().max(1e-4);
                let pull = -mass / (far - r_s).max(0.05).powi(2) / far;
                force[i] = p.map(|v| pull * v);
                if !loose[i] {
                    let off = [0, 1, 2].map(|k| p[k] - home[i][k]);
                    loose[i] = dot(off, off) > bears * bears;
                    for k in 0..3 {
                        force[i][k] -= STICK.0 * off[k] + 60.0 * speed[i][k];
                    }
                }
                let near = smooth(shores[0], shores[1], far);
                if loose[i] {
                    let along = dot(way, p);
                    let aside = [0, 1, 2].map(|k| p[k] - way[k] * along);
                    // What sticks out far is too heavy to be swung round.
                    let out = dot(aside, aside).sqrt().max(1e-4);
                    let turn = cross(way, aside).map(|v| v * (0.26 / out).min(1.0));
                    for k in 0..3 {
                        force[i][k] += wind * turn[k] * (1.0 - near);
                    }
                    let falls = dot(speed[i], p) / (far * far);
                    for k in 0..3 {
                        force[i][k] -= slow * (speed[i][k] - falls * p[k]) * (1.0 - near);
                    }
                }
                if near > 0.0 {
                    // In the plane of the disc, and out of it.
                    let high = dot(axis, p);
                    let flat = [0, 1, 2].map(|k| p[k] - axis[k] * high);
                    let wide = dot(flat, flat).sqrt().max(0.3 * r_s);
                    let orbit = (mass.max(MASS.0) / far).sqrt();
                    let round = cross(axis, flat).map(|v| v / wide * orbit * ROUND);
                    for k in 0..3 {
                        let runs = round[k]
                            - (flat[k] / wide * DOWNHILL + axis[k] * high / far * LEVEL * DOWNHILL)
                                * orbit;
                        force[i][k] += (runs - speed[i][k]) * near * RIVER.max(2.0 * orbit / far);
                    }
                }
            }
            let gives = (30.0 * dt).min(1.0);
            for (a, b, long, hold) in threads.iter_mut() {
                let (a, b) = (usize::from(*a), usize::from(*b));
                let (from, to) = (at[a], at[b]);
                let e = [0, 1, 2].map(|k| to[k] - from[k]);
                let is = dot(e, e).sqrt().max(1e-5);
                // Drawn out by more than a little it does not go back.
                if is > *long * 1.10 {
                    *long += (is / 1.10 - *long) * gives;
                }
                let (from, to) = (speed[a], speed[b]);
                let along = [0, 1, 2].map(|k| to[k] - from[k]);
                let tug =
                    stiff * *hold * (is - *long) / is + 6.0 * *hold * dot(along, e) / (is * is);
                let pull = e.map(|v| tug.max(-stiff).min(stiff) * v);
                let own = &mut force[a];
                *own = [0, 1, 2].map(|k| own[k] + pull[k]);
                let own = &mut force[b];
                *own = [0, 1, 2].map(|k| own[k] - pull[k]);
            }
            for i in 0..KNOTS {
                let p = at[i];
                let far = dot(p, p).sqrt().max(1e-4);
                for k in 0..3 {
                    if inside[i] {
                        // Nothing comes back from there.
                        speed[i][k] = -p[k] * 30.0;
                    } else {
                        speed[i][k] += force[i][k] * dt - 0.25 * speed[i][k] * dt;
                    }
                }
                // Nothing is faster than what fell from far away, so nothing flies off for good.
                let fast = dot(speed[i], speed[i]).sqrt().max(1e-6);
                let most = if inside[i] {
                    30.0
                } else {
                    0.4 + (2.0 * mass / (far - r_s).max(0.02)).sqrt()
                };
                let slower = (most / fast).min(1.0);
                let go = speed[i].map(|v| v * slower * dt);
                speed[i] = speed[i].map(|v| v * slower);
                // A step may be longer than the hole is wide.
                let part = (-dot(p, go) / dot(go, go).max(1e-12)).clamp(0.0, 1.0);
                let pass = [0, 1, 2].map(|k| p[k] + go[k] * part);
                inside[i] |= dot(pass, pass).sqrt() < gone;
                at[i] = [0, 1, 2].map(|k| p[k] + go[k]);
            }
        }
    }

    /// Adds the moment as it is.
    fn keep(&mut self) {
        let Work {
            at,
            home,
            inside,
            loose,
            unit,
            r_s,
            hover,
            eye,
            done: out,
            ..
        } = self;
        let unit = *unit;
        let start = out.flow.len();
        out.flow.resize(start + WIDE * HIGH, [0.0; 3]);
        let flow = &mut out.flow[start..];
        let mut reach = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let (mut tug, mut wide) = ([0.0f32; 3], 0.0f32);
        for i in 0..KNOTS {
            flow[(i / ACROSS + 1) * WIDE + i % ACROSS + 1] =
                [0, 1, 2].map(|k| (at[i][k] - home[i][k]) * unit);
            // Nearer is larger.
            let near = *eye / (*eye - at[i][2] - *hover).max(0.2 * *eye);
            for k in 0..2 {
                reach[k] = reach[k].min(at[i][k] * near * unit);
                reach[k + 2] = reach[k + 2].max(at[i][k] * near * unit);
            }
            let far = dot(at[i], at[i]).sqrt().max(1e-4);
            if !inside[i] {
                wide = wide.max(far);
            }
            if loose[i] && !inside[i] {
                for k in 0..3 {
                    tug[k] += at[i][k] / far;
                }
            }
        }
        // The rim goes on as the sheet ends.
        let on = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|k| 2.0 * a[k] - b[k]);
        for y in 1..=DOWN {
            let row = y * WIDE;
            flow[row] = on(flow[row + 1], flow[row + 2]);
            flow[row + WIDE - 1] = on(flow[row + WIDE - 2], flow[row + WIDE - 3]);
        }
        for x in 0..WIDE {
            flow[x] = on(flow[WIDE + x], flow[2 * WIDE + x]);
            let last = (HIGH - 1) * WIDE + x;
            flow[last] = on(flow[last - WIDE], flow[last - 2 * WIDE]);
        }
        out.eaten
            .push(inside.iter().filter(|gone| **gone).count() as f32 / KNOTS as f32);
        out.reach.push(reach);
        if wide > HAS * *r_s {
            out.has = out.eaten.len() as f64 / (MOMENTS - 1) as f64;
        }
        out.tug.push(tug.map(|v| v / (0.45 * KNOTS as f32)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn well(r_s: f64) -> Well {
        Well {
            r_s,
            hover: 15.0 * r_s,
            axis: [0.286, 0.928, 0.238],
            eye: 1152.0,
        }
    }

    fn whole(from: [f64; 2], size: [f64; 2], r_s: f64) -> Fall {
        let mut fall = fall(from, size, well(r_s));
        assert!(!fall.known() && fall.flow.is_empty() && fall.eaten[MOMENTS - 1] == 0.0);
        assert_eq!(fall.go_on(30), 0);
        assert!(!fall.known());
        // One moment is there from the beginning.
        assert_eq!(fall.go_on(100), 100 - (MOMENTS - 31));
        assert!(fall.known());
        fall
    }

    fn moment(fall: &Fall, m: usize) -> &[[f32; 3]] {
        &fall.flow[m * WIDE * HIGH..][..WIDE * HIGH]
    }

    #[test]
    fn nothing_is_left_from_however_far() {
        for (size, r_s) in [
            ([220.0, 160.0], 25.8),
            ([703.0, 492.0], 25.8),
            ([1300.0, 900.0], 25.8),
        ] {
            for i in 0..9 {
                let gap = [
                    f64::from(i % 3) * (1759.0 - size[0]) / 2.0,
                    f64::from(i / 3) * (919.0 - size[1]) / 2.0,
                ];
                let from = [-size[0] - gap[0], -size[1] - gap[1]];
                let fall = whole(from, size, r_s);
                assert_eq!(fall.eaten[MOMENTS - 1], 1.0, "{size:?} from {from:?}");
                let known = (0.55..=0.90).contains(&fall.has) && fall.has <= fall.over;
                assert!(known, "{size:?} from {from:?}: {} {}", fall.has, fall.over);
            }
        }
    }

    /// Windows and where the hole is: beside a terminal, in a full screen, far from a small one.
    const CASES: [([f64; 2], [f64; 2]); 4] = [
        ([90.0, 40.0], [700.0, 490.0]),
        ([-700.0, -400.0], [1920.0, 1080.0]),
        ([900.0, 300.0], [240.0, 160.0]),
        ([-1100.0, -500.0], [900.0, 1000.0]),
    ];

    #[test]
    fn it_starts_as_the_window_and_ends_in_the_hole() {
        for (from, size) in CASES {
            let fall = whole(from, size, 26.0);
            assert!(moment(&fall, 0).iter().all(|d| *d == [0.0; 3]));
            // As long as nothing moves it is one of those that stand there.
            let still = (fall.still * (MOMENTS - 1) as f64).round() as usize;
            let most = |m: usize| {
                let all = moment(&fall, m).iter().map(|d| dot(*d, *d).sqrt());
                all.fold(0.0f32, f32::max)
            };
            assert!(still > 0 && most(still) <= 1.0 && most(still + 1) > 1.0);
            assert_eq!(fall.eaten[0], 0.0);
            assert_eq!(fall.eaten[MOMENTS - 1], 1.0, "{from:?}");
            assert!((0.3..=1.0).contains(&fall.over), "{}", fall.over);
            assert!(fall.eaten.windows(2).all(|w| w[0] <= w[1]));
            assert!(fall.flow.iter().flatten().all(|v| v.is_finite()));
            // It is still mostly there when a third of the time is over: one sees what goes.
            assert!(fall.eaten[MOMENTS / 3] < 0.5, "{from:?}");
            assert!(fall.tug.iter().flatten().all(|v| v.abs() < 2.5));
        }
    }

    #[test]
    fn it_comes_off_from_the_near_edge_on() {
        // The left edge is near. By the time that it is off the desk the right one still lies there.
        let fall = whole([400.0, -200.0], [700.0, 400.0], 26.0);
        let row = |m: usize| &moment(&fall, m)[HIGH / 2 * WIDE..][..WIDE];
        let off = (0..MOMENTS).find(|m| row(*m)[1][2] > 30.0).unwrap();
        assert!(row(off)[ACROSS][2] < 6.0, "{:?}", row(off));
        // It is lifted, not only drawn aside, and drawn out: the near side goes ahead.
        assert!(row(off)[1][0] < -30.0 && row(off)[1][0] < 2.0 * row(off)[ACROSS][0]);
    }

    #[test]
    fn it_goes_around_the_hole_in_depth() {
        let fall = &whole([500.0, -200.0], [500.0, 400.0], 30.0);
        // The disc goes around the hole, before it and behind it. The desk is far behind that.
        let hover = 15.0 * 30.0;
        let near = |m: usize| {
            (0..KNOTS).filter_map(move |i| {
                let d = moment(fall, m)[(i / ACROSS + 1) * WIDE + i % ACROSS + 1];
                let x = 500.0 + 500.0 * (i % ACROSS) as f32 / (ACROSS - 1) as f32 + d[0];
                (x.abs() < 300.0).then_some(d[2] - hover)
            })
        };
        let deep: Vec<f32> = (0..MOMENTS).flat_map(&near).collect();
        assert!(deep.iter().any(|z| *z < -60.0), "never behind");
        assert!(deep.iter().any(|z| *z > 60.0), "never before it");
    }

    #[test]
    fn it_is_wound_up_on_its_way() {
        // Its upper and its lower edge change places, or one of them comes far before the other.
        let fall = whole([773.0, 80.0], [703.0, 492.0], 23.0);
        let turned = (0..MOMENTS).any(|m| {
            let all = moment(&fall, m);
            let (up, low) = (all[WIDE + ACROSS], all[DOWN * WIDE + ACROSS]);
            fall.eaten[m] < 0.6 && (up[2] - low[2]).abs() > 150.0
        });
        assert!(turned);
    }
}
