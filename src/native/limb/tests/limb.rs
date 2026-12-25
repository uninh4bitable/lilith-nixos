//! How a limb behaves: it gets there, hangs, gives way, comes to rest and lets go.

use limb::limb::{Around, Hand, KNOTS, Life, Limb, between, middle, norm, sub};
use limb::mesh::{BOXES, SPANS, VERTICES, Vertex, View, mesh};

const A: [f64; 4] = [100.0, 200.0, 600.0, 400.0];
const B: [f64; 4] = [1200.0, 260.0, 500.0, 400.0];
const FRAME: f64 = 1.0 / 60.0;

fn around() -> Around {
    Around {
        windows: [A, B],
        inset: [6.0; 2],
        goal: middle(&B),
        limit: 700.0,
        ..Around::default()
    }
}

fn bound() -> Limb {
    let mut l = Limb::new(7, &A, 6.0, middle(&B));
    for _ in 0..40 {
        l.step(FRAME, &around());
    }
    l.bind(&B);
    l
}

/// Frames until it is at rest.
fn rest(l: &mut Limb, a: &Around) -> usize {
    (1..2000)
        .find(|_| !l.step(FRAME, a))
        .expect("never at rest")
}

fn tame(l: &Limb) {
    for k in l.knots {
        assert!(k[0].is_finite() && k[1].is_finite() && k[0].abs() < 1e5 && k[1].abs() < 1e5);
    }
}

#[test]
fn it_reaches_what_it_is_shown_and_quickly() {
    let mut l = Limb::new(3, &A, 6.0, middle(&B));
    let goal = middle(&B);
    let frames = (1..200).find(|_| {
        l.step(FRAME, &around());
        norm(sub(l.ends()[1], goal)) < 45.0
    });
    assert!(frames.expect("never there") < 30, "{frames:?}");
}

#[test]
fn it_holds_both_windows_at_the_edge() {
    let mut l = bound();
    rest(&mut l, &around());
    let (at, _) = between(&around().windows, [6.0; 2]);
    for e in 0..2 {
        assert!(
            norm(sub(l.ends()[e], at[e])) < 1.5,
            "{:?} {:?}",
            l.ends()[e],
            at[e]
        );
        assert!(l.grip[e] > 0.95);
    }
}

#[test]
fn it_comes_to_rest_and_hangs() {
    let mut l = bound();
    let frames = rest(&mut l, &around());
    assert!(frames < 420, "{frames} frames");
    let ends = l.ends();
    let mid = l.knots[KNOTS / 2];
    assert!(
        mid[1] > (ends[0][1] + ends[1][1]) / 2.0 + 15.0,
        "no weight: {mid:?} {ends:?}"
    );
    assert!(l.strain() < 0.05);
    let before = l.knots;
    assert!(!l.step(FRAME, &around()));
    assert_eq!(l.knots, before, "at rest nothing moves");
}

#[test]
fn a_window_that_moves_wakes_it_and_drags_a_curve() {
    let mut l = bound();
    let mut a = around();
    rest(&mut l, &a);
    a.windows[1][1] += 40.0;
    assert!(l.step(FRAME, &a));
    for _ in 0..10 {
        a.windows[1][1] += 40.0;
        l.step(FRAME, &a);
    }
    let (e, q) = (l.ends(), l.knots[KNOTS * 3 / 4]);
    let straight = e[0][1] + (e[1][1] - e[0][1]) * 0.75;
    assert!(
        q[1] < straight - 8.0,
        "it does not trail: {} {straight}",
        q[1]
    );
    rest(&mut l, &a);
    tame(&l);
}

#[test]
fn drawn_beyond_its_limit_it_is_thin_and_straight() {
    let mut l = bound();
    let mut a = around();
    a.limit = 300.0;
    for _ in 0..180 {
        l.step(FRAME, &a);
    }
    assert!(l.strain() > 0.5, "{}", l.strain());
    let e = l.ends();
    let mid = l.knots[KNOTS / 2];
    assert!((mid[1] - (e[0][1] + e[1][1]) / 2.0).abs() < 16.0);
}

#[test]
fn the_pointer_stirs_it_only_when_it_is_near_and_moves() {
    let mut l = bound();
    let mut a = around();
    rest(&mut l, &a);
    let at = l.knots[KNOTS / 2];
    a.hand = Some(Hand {
        at,
        speed: [0.0; 2],
    });
    assert!(!l.step(FRAME, &a), "a pointer that lies there");
    a.hand = Some(Hand {
        at: [at[0], at[1] + 400.0],
        speed: [900.0, 0.0],
    });
    assert!(!l.step(FRAME, &a), "a pointer elsewhere");
    a.hand = Some(Hand {
        at,
        speed: [0.0, -900.0],
    });
    for _ in 0..6 {
        assert!(l.step(FRAME, &a));
    }
    assert!(
        l.knots[KNOTS / 2][1] < at[1] - 3.0,
        "it is not dragged along"
    );
}

#[test]
fn it_lets_go_and_is_gone_soon() {
    for end in 0..2 {
        let mut l = bound();
        rest(&mut l, &around());
        l.release(end);
        assert_eq!(l.life, Life::Torn(1 - end));
        let frames = (1..200)
            .find(|_| !l.step(FRAME, &around()))
            .expect("it stays");
        assert!(
            l.life == Life::Over && (12..80).contains(&frames),
            "{frames}"
        );
    }
    let mut l = bound();
    l.release(0);
    l.release(1);
    assert_eq!(l.life, Life::Lost);
    assert!((1..200).any(|_| !l.step(FRAME, &around())) && l.life == Life::Over);
}

#[test]
fn it_follows_its_windows_into_a_hole() {
    let mut l = bound();
    rest(&mut l, &around());
    l.release(0);
    l.release(1);
    let a = Around {
        sink: true,
        goal: [900.0, 900.0],
        ..around()
    };
    let mut near = f64::INFINITY;
    let frames = (1..200).find(|_| {
        let on = l.step(FRAME, &a);
        tame(&l);
        near = near.min(norm(sub(l.knots[KNOTS / 2], a.goal)));
        !on
    });
    assert!(
        near < 60.0 && (10..90).contains(&frames.expect("it stays")),
        "{near} {frames:?}"
    );
}

#[test]
fn a_lump_runs_from_one_end_to_the_other() {
    let mut l = bound();
    rest(&mut l, &around());
    for _ in 0..3 {
        l.lump(1, 1.0);
    }
    assert_eq!(l.lumps.len(), 3);
    assert!(l.lumps[0].at > l.lumps[1].at && l.lumps[1].at > l.lumps[2].at);
    assert!(l.step(FRAME, &around()));
    rest(&mut l, &around());
    assert!(l.lumps.is_empty());
}

#[test]
fn nothing_makes_it_burst() {
    let mut l = bound();
    let mut a = around();
    for n in 0..1200u32 {
        let r = |k: u32| f64::from((n.wrapping_mul(2_654_435_761) >> (k * 5)) % 1000) / 1000.0;
        a.windows[0][0] = r(0) * 9000.0 - 4000.0;
        a.windows[1][1] = r(1) * 9000.0 - 4000.0;
        a.windows[1][2] = 1.0 + r(2) * 3000.0;
        a.limit = 24.0 + r(3) * 900.0;
        a.hand = Some(Hand {
            at: l.knots[9],
            speed: [r(1) * 9e4, -r(2) * 9e4],
        });
        a.drift = [r(3) * 4000.0, 0.0];
        l.step(r(4) * 0.4, &a);
        tame(&l);
    }
    a = around();
    rest(&mut l, &a);
}

#[test]
fn settled_is_where_it_would_come_to_rest() {
    let mut l = bound();
    rest(&mut l, &around());
    let mut s = bound();
    s.settle(&around());
    for (p, q) in l.knots.iter().zip(&s.knots) {
        assert!(norm(sub(*p, *q)) < 14.0, "{p:?} {q:?}");
    }
    assert!(!s.step(FRAME, &around()), "it is not at rest");
}

#[test]
fn the_mesh_is_whole_and_within_its_boxes() {
    let mut l = bound();
    let mut out: Vec<Vertex> = Vec::new();
    for zoom in [1.0, 0.3] {
        for _ in 0..30 {
            l.step(FRAME, &around());
            out.clear();
            let view = View {
                zoom,
                shift: [13.0, -40.0],
                dot: 1.0,
            };
            let boxes = mesh(&l, view, 2, &mut out);
            assert_eq!(out.len(), VERTICES, "limb.h says LB_VERTICES");
            assert_eq!((boxes.len(), VERTICES), (BOXES, 426));
            for v in &out {
                assert!(v.wide >= 3.2 && v.wide < 60.0 && v.at[0].is_finite());
                let [x, y] = v.at.map(|v| v as i32);
                assert!(
                    boxes
                        .iter()
                        .any(|b| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]),
                    "outside: {v:?}"
                );
            }
            // Its triangles overlap from ring to ring: no hole along it.
            let rings = &out[..2 * SPANS];
            for q in rings.chunks_exact(2).collect::<Vec<_>>().windows(2) {
                let gap =
                    |k: usize| (q[1][k].at[0] - q[0][k].at[0]).hypot(q[1][k].at[1] - q[0][k].at[1]);
                assert!(gap(0) < 90.0 && gap(1) < 90.0);
            }
        }
    }
}
