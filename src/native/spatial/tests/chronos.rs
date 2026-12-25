//! Chronos against a model that keeps every layout it ever saw.

use spatial::chronos::{Chronos, MAX_BYTES, MAX_OPS, MAX_POINTS, Refusal};
use spatial::command::{Action, Spatial};
use spatial::scene::{Handle, Place, Scene, View};

/// xorshift64*: reproducible without a dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n
    }
}

fn place(window: Handle, x: i32) -> Place {
    Place {
        window,
        output: 1,
        x,
        y: -x,
        width: 300,
        height: 200,
    }
}

fn scene(places: Vec<Place>) -> Scene {
    Scene {
        focus: places.first().map_or(0, |p| p.window),
        places,
        views: vec![View {
            output: 1,
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }],
    }
}

fn open(c: &mut Chronos, n: usize) -> Scene {
    scene(
        (0..n)
            .map(|i| place(c.handles.add(), i as i32 * 400))
            .collect(),
    )
}

fn apply(now: &mut Scene, plan: &spatial::chronos::Plan) {
    for p in &plan.places {
        *now.places
            .iter_mut()
            .find(|q| q.window == p.window)
            .expect("a plan names living windows only") = *p;
    }
}

#[test]
fn a_thousand_moves_undo_to_the_oldest_kept_layout_and_back() {
    let mut c = Chronos::default();
    let mut rng = Rng(0x51_1d);
    let mut now = open(&mut c, 12);
    let mut past = vec![now.places.clone()];
    for _ in 0..1000 {
        c.begin(now.clone());
        for _ in 0..=rng.below(4) {
            let i = rng.below(12);
            now.places[i].x += rng.below(2001) as i32 - 1000;
            now.places[i].width = 100 + rng.below(900) as i32;
        }
        if c.end(&now) {
            past.push(now.places.clone());
        }
        assert!(c.depth().0 <= MAX_OPS && c.bytes() <= MAX_BYTES);
    }
    assert_eq!(c.depth(), (MAX_OPS, 0));
    for back in 1..=MAX_OPS {
        apply(&mut now, &c.undo().unwrap());
        assert_eq!(now.places, past[past.len() - 1 - back]);
    }
    assert_eq!(c.undo(), Err(Refusal::Nothing));
    for back in (0..MAX_OPS).rev() {
        apply(&mut now, &c.redo().unwrap());
        assert_eq!(now.places, past[past.len() - 1 - back]);
    }
    assert_eq!(c.redo(), Err(Refusal::Nothing));
}

/// Any order of moves, closes, opens, undos and redos: plans name the living only, and an undo is
/// always the inverse of the redo after it.
#[test]
fn random_histories_never_name_a_closed_window() {
    for seed in 1..=200 {
        let mut rng = Rng(seed);
        let mut c = Chronos::default();
        let mut now = open(&mut c, 6);
        for _ in 0..200 {
            match rng.below(10) {
                0 if now.places.len() > 1 => {
                    let gone = now.places.remove(rng.below(now.places.len())).window;
                    c.window_gone(gone);
                    assert!(!c.handles.alive(gone));
                }
                1 => {
                    let new = c.handles.add();
                    assert!(now.places.iter().all(|p| p.window != new));
                    now.places.push(place(new, 7));
                }
                2..=4 => {
                    let before = now.places.clone();
                    if let Ok(plan) = c.undo() {
                        apply(&mut now, &plan);
                        let undone = now.places.clone();
                        apply(&mut now, &c.redo().unwrap());
                        apply(&mut now, &c.undo().unwrap());
                        assert_eq!(now.places, undone);
                    } else {
                        assert_eq!(now.places, before);
                    }
                }
                5 => {
                    if let Ok(plan) = c.redo() {
                        apply(&mut now, &plan);
                    }
                }
                _ => {
                    c.begin(now.clone());
                    let i = rng.below(now.places.len());
                    now.places[i].y += 1 + rng.below(50) as i32;
                    assert!(c.end(&now));
                    assert_eq!(c.depth().1, 0, "a new gesture drops what could be redone");
                }
            }
        }
    }
}

#[test]
fn a_reused_slot_is_another_window() {
    let mut c = Chronos::default();
    let mut now = open(&mut c, 2);
    let old = now.places[0].window;
    c.begin(now.clone());
    now.places[0].x = 5;
    now.places[1].x = 6;
    assert!(c.end(&now));
    c.window_gone(old);
    let new = c.handles.add();
    assert_eq!(new & 0xffff, old & 0xffff, "same slot");
    assert_ne!(new, old);
    assert!(new < 1 << 53);
    let plan = c.undo().unwrap();
    assert_eq!(plan.places.len(), 1);
    assert_ne!(plan.places[0].window, new);
    c.window_gone(old);
    assert!(c.handles.alive(new), "a stale handle closes nothing");
}

#[test]
fn closing_the_only_window_of_a_gesture_removes_it() {
    let mut c = Chronos::default();
    let mut now = open(&mut c, 2);
    for i in [0, 1, 0] {
        c.begin(now.clone());
        now.places[i].x += 10;
        assert!(c.end(&now));
    }
    c.undo().unwrap();
    assert_eq!(c.depth(), (2, 1));
    c.window_gone(now.places[0].window);
    assert_eq!(c.depth(), (1, 0));
}

#[test]
fn looking_around_or_a_click_is_no_operation() {
    let mut c = Chronos::default();
    let mut now = open(&mut c, 2);
    c.begin(now.clone());
    now.views[0].zoom = 0.5;
    now.focus = now.places[1].window;
    assert!(!c.end(&now));
    assert_eq!(c.depth(), (0, 0));
    // The camera belongs to a gesture that also moved a window.
    let before = now.clone();
    c.begin(now.clone());
    now.views[0].zoom = 2.0;
    now.places[0].x = 1;
    now.focus = now.places[0].window;
    assert!(c.end(&now));
    let plan = c.undo().unwrap();
    assert!(plan.views_moved);
    assert_eq!((plan.views, plan.focus), (before.views, before.focus));
}

#[test]
fn a_gesture_refuses_the_history_and_swallows_another() {
    let mut c = Chronos::default();
    let mut now = open(&mut c, 2);
    let first = now.clone();
    c.begin(now.clone());
    now.places[0].x = 50;
    c.begin(now.clone());
    now.places[1].x = 60;
    assert_eq!(c.undo(), Err(Refusal::Busy));
    assert!(c.end(&now));
    apply(&mut now, &c.undo().unwrap());
    assert_eq!(now.places, first.places);
}

#[test]
fn proposals_touch_nothing_until_confirmed() {
    let mut s = Spatial::default();
    let mut now = open(&mut s.chronos, 3);
    let a = now.places[0].window;
    let ask = format!("propose {a} -10 20 640 480");
    assert_eq!(s.command(&ask, &now), (Action::Nothing, "ok\n".into()));
    assert!(s.preview().is_none(), "outlines only on request");
    s.command("preview", &now);
    assert_eq!(s.preview().unwrap().places[0].x, -10);
    s.command("cancel", &now);
    assert!(s.preview().is_none());
    assert_eq!(s.command("confirm", &now).1, "err none\n");
    assert_eq!(s.chronos.depth(), (0, 0));

    s.command(&ask, &now);
    assert!(
        s.preview().is_none(),
        "the next proposal is not shown by itself"
    );
    let (Action::Gesture(plan), _) = s.command("confirm", &now) else {
        panic!()
    };
    s.chronos.begin(now.clone());
    apply(&mut now, &plan);
    assert!(s.chronos.end(&now));
    assert_eq!(now.places[0].width, 640);
    assert_eq!(s.chronos.depth(), (1, 0));
}

#[test]
fn bad_requests_are_refused_whole() {
    let mut s = Spatial::default();
    let now = open(&mut s.chronos, 2);
    let (a, b) = (now.places[0].window, now.places[1].window);
    for bad in [
        format!("propose {a} 0 0 10"),
        format!("propose {a} 0 0 0 10"),
        format!("propose {a} 0 0 10 10 {a} 1 1 10 10"),
        format!("propose {a} 0 0 10 10 {} 1 1 10 10", b + (2 << 16)),
        format!("propose {a} 99999999999 0 10 10"),
        "propose 0 0 0 10 10".into(),
        "propose x".into(),
        "point save a\"b".into(),
        "point save".into(),
        "point propose nothing".into(),
        "undo now".into(),
        "nonsense".into(),
    ] {
        let (action, reply) = s.command(&bad, &now);
        assert_eq!(action, Action::Nothing);
        assert!(
            reply.starts_with("err ") && reply.ends_with('\n'),
            "{bad}: {reply}"
        );
        assert!(s.chronos.proposal().is_none(), "{bad}");
    }
}

#[test]
fn points_hold_alternatives_of_the_living() {
    let mut s = Spatial::default();
    let mut now = open(&mut s.chronos, 3);
    s.command("point save wide", &now);
    now.places[2].x = -999;
    s.command("point save left", &now);
    let gone = now.places.remove(0).window;
    s.chronos.window_gone(gone);
    assert_eq!(s.command("point propose wide", &now).1, "ok\n");
    let plan = s.chronos.proposal().unwrap();
    assert_eq!(plan.places.len(), 2);
    assert_eq!((plan.places[1].x, plan.focus), (800, 0));
    for i in 2..MAX_POINTS {
        assert_eq!(s.command(&format!("point save p{i}"), &now).1, "ok\n");
    }
    assert_eq!(
        s.command("point save more", &now).1,
        "err too many points\n"
    );
    assert_eq!(s.command("point save left", &now).1, "ok\n");
    assert_eq!(s.command("point delete left", &now).1, "ok\n");
    assert_eq!(s.command("point save more", &now).1, "ok\n");
    for p in now.places.drain(..) {
        s.chronos.window_gone(p.window);
    }
    assert_eq!(s.chronos.points().count(), 0);
    assert!(s.chronos.proposal().is_none());
}

#[test]
fn two_mebibytes_bound_the_history() {
    let mut c = Chronos::default();
    let mut now = open(&mut c, 2000);
    for _ in 0..40 {
        c.begin(now.clone());
        for p in &mut now.places {
            p.x += 1;
        }
        assert!(c.end(&now));
        assert!(c.bytes() <= MAX_BYTES);
    }
    let kept = c.depth().0;
    assert!((1..40).contains(&kept));
    for _ in 0..kept {
        apply(&mut now, &c.undo().unwrap());
    }
    assert_eq!(now.places[0].x, 40 - kept as i32);
}
