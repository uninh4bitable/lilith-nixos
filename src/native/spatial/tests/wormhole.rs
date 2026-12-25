//! Wormholes: landing, refusal and return.

use spatial::command::{Action, Spatial};
use spatial::scene::{Place, Scene};
use spatial::wormhole::End;

fn end(x: i32, y: i32) -> End {
    End { output: 1, x, y }
}

fn open(n: i32) -> (Spatial, Scene) {
    let mut s = Spatial::default();
    let places = (0..n)
        .map(|i| Place {
            window: s.chronos.handles.add(),
            output: 1,
            x: i * 200,
            y: 0,
            width: 100,
            height: 50,
        })
        .collect();
    let scene = Scene {
        places,
        ..Scene::default()
    };
    (s, scene)
}

fn send(s: &mut Spatial, now: &Scene, line: &str) -> Vec<Place> {
    match s.wormhole(line, now) {
        (Action::Gesture(p), text) => {
            assert_eq!(text, "ok\n");
            p.places
        }
        other => panic!("{line}: {other:?}"),
    }
}

#[test]
fn there_and_back_a_hundred_times() {
    let (mut s, mut now) = open(3);
    let w = now.places[0].window;
    s.wormholes.mark(end(0, 1000)).unwrap();
    assert!(s.wormholes.list().is_empty(), "half a wormhole is none");
    s.wormholes.mark(end(5000, -3000)).unwrap();
    let mut seen = Vec::new();
    for i in 0..100 {
        let plan = send(&mut s, &now, &format!("send 1 {} {w}", (i + 1) % 2));
        assert_eq!(plan.len(), 1);
        now.places[0] = plan[0];
        seen.push((plan[0].x, plan[0].y));
    }
    assert_eq!(seen[0], (4950, -2952));
    assert!(seen.iter().step_by(2).all(|p| *p == seen[0]));
    assert!(seen.iter().skip(1).step_by(2).all(|p| *p == seen[1]));
}

#[test]
fn lands_beside_what_is_there_and_a_group_whole() {
    let (mut s, mut now) = open(4);
    let w: Vec<_> = now.places.iter().map(|p| p.window).collect();
    s.wormholes.mark(end(0, 1000)).unwrap();
    s.wormholes.mark(end(50, 5000)).unwrap();
    (now.places[3].x, now.places[3].y) = (0, 5040);
    s.nexus(&format!("link {} {}", w[0], w[1]), &now);
    let plan = send(&mut s, &now, &format!("send 1 1 {}", w[1]));
    assert_eq!(plan.len(), 2);
    assert_eq!((plan[1].x - plan[0].x, plan[1].y - plan[0].y), (200, 0));
    let there = now.places[3];
    for p in &plan {
        assert!(
            p.x >= there.x + 100
                || p.x + 100 <= there.x
                || p.y >= there.y + 50
                || p.y + 50 <= there.y
        );
    }
}

#[test]
fn refusals() {
    let (mut s, mut now) = open(2);
    let w: Vec<_> = now.places.iter().map(|p| p.window).collect();
    s.wormholes.mark(end(0, 0)).unwrap();
    let other = End {
        output: 2,
        ..end(0, 0)
    };
    assert!(s.wormholes.mark(other).is_err(), "both ends on one canvas");
    s.wormholes.mark(end(9, 9)).unwrap();
    let no = |s: &mut Spatial, now: &Scene, line: &str| {
        let (action, text) = s.wormhole(line, now);
        assert!(
            action == Action::Nothing && text.starts_with("err "),
            "{line}: {text}"
        );
    };
    no(&mut s, &now, &format!("send 2 0 {}", w[0]));
    no(&mut s, &now, &format!("send 1 2 {}", w[0]));
    no(&mut s, &now, "send 1 0 12345");
    // One of the group is in fullscreen, so not in the scene.
    s.nexus(&format!("link {} {}", w[0], w[1]), &now);
    now.places.pop();
    no(&mut s, &now, &format!("send 1 0 {}", w[0]));
    assert_eq!(s.wormhole("close 1", &now).1, "ok\n");
    no(&mut s, &now, &format!("send 1 0 {}", w[0]));
    for i in 0..16 {
        s.wormholes.mark(end(i, i)).unwrap();
    }
    assert!(s.wormholes.mark(end(0, 0)).is_err(), "eight at most");
}
