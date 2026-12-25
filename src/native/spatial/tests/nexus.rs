//! Nexus: groups through the requests of the control socket.

use spatial::command::{Action, Spatial};
use spatial::scene::{Handle, Place, Scene};

fn place(window: Handle, x: i32) -> Place {
    Place {
        window,
        output: 1,
        x,
        y: 0,
        width: 100,
        height: 50,
    }
}

fn open(s: &mut Spatial, n: i32) -> Scene {
    let places: Vec<Place> = (0..n)
        .map(|i| place(s.chronos.handles.add(), i * 200))
        .collect();
    Scene {
        focus: places[0].window,
        places,
        views: vec![],
    }
}

fn ask(s: &mut Spatial, scene: &Scene, line: &str) -> String {
    s.nexus(line, scene).1
}

#[test]
fn link_merge_unlink_dissolve() {
    let mut s = Spatial::default();
    let now = open(&mut s, 5);
    let w: Vec<Handle> = now.places.iter().map(|p| p.window).collect();
    assert_eq!(
        ask(&mut s, &now, &format!("link {} {}", w[1], w[0])),
        "ok\n"
    );
    assert_eq!(
        ask(&mut s, &now, &format!("link {} {}", w[2], w[3])),
        "ok\n"
    );
    // Joining a window of each joins the groups; the first one stays what it was.
    assert_eq!(
        ask(&mut s, &now, &format!("link {} {}", w[0], w[3])),
        "ok\n"
    );
    assert_eq!(s.nexus.groups().len(), 1);
    let g = &s.nexus.groups()[0];
    assert_eq!((g.id, g.members[0], g.members.len()), (1, w[1], 4));
    // Naming the same again changes nothing.
    let revision = s.nexus.revision();
    assert_eq!(
        ask(&mut s, &now, &format!("link {} {}", w[3], w[2])),
        "ok\n"
    );
    assert_eq!(s.nexus.revision(), revision);
    // A lone window joining a group keeps the group's identity, whichever comes first.
    assert_eq!(
        ask(&mut s, &now, &format!("link {} {}", w[4], w[2])),
        "ok\n"
    );
    assert_eq!(
        (s.nexus.groups()[0].id, s.nexus.groups()[0].members[0]),
        (1, w[1])
    );
    // The leader leaves, the next one leads.
    assert_eq!(ask(&mut s, &now, &format!("unlink {}", w[1])), "ok\n");
    assert_ne!(s.nexus.groups()[0].members[0], w[1]);
    assert_eq!(ask(&mut s, &now, "dissolve 1"), "ok\n");
    assert!(s.nexus.groups().is_empty());
    assert_eq!(ask(&mut s, &now, "dissolve 1"), "err none\n");
}

#[test]
fn a_window_is_never_in_two_groups() {
    let mut s = Spatial::default();
    let now = open(&mut s, 12);
    let mut x = 9u64;
    for _ in 0..5000 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let pick = |n: u32| now.places[(x >> n) as usize % 12].window;
        let line = match (x >> 60) % 4 {
            0 => format!("unlink {}", pick(20)),
            1 => format!("toggle {}", s.nexus.groups().first().map_or(0, |g| g.id)),
            _ => format!("link {} {}", pick(20), pick(40)),
        };
        ask(&mut s, &now, &line);
        for p in &now.places {
            let n = s
                .nexus
                .groups()
                .iter()
                .filter(|g| g.members.contains(&p.window))
                .count();
            assert!(n <= 1);
        }
        assert!(s.nexus.groups().iter().all(|g| g.members.len() > 1));
        s.nexus.take_events();
    }
}

#[test]
fn closing_a_member_keeps_or_ends_the_group() {
    let mut s = Spatial::default();
    let now = open(&mut s, 3);
    let w: Vec<Handle> = now.places.iter().map(|p| p.window).collect();
    ask(&mut s, &now, &format!("link {} {} {}", w[0], w[1], w[2]));
    ask(&mut s, &now, "fold 1");
    s.window_gone(w[0]);
    assert_eq!(s.nexus.groups()[0].members, [w[1], w[2]]);
    assert!(s.nexus.groups()[0].folded);
    s.window_gone(w[1]);
    assert!(s.nexus.groups().is_empty(), "the last one is shown again");
    // A new window in the old slot belongs to nothing.
    let new = s.chronos.handles.add();
    assert!(s.nexus.of(new).is_none());
}

#[test]
fn one_canvas_per_group() {
    let mut s = Spatial::default();
    let mut now = open(&mut s, 3);
    let w: Vec<Handle> = now.places.iter().map(|p| p.window).collect();
    now.places[1].output = 2;
    let reply = ask(&mut s, &now, &format!("link {} {}", w[0], w[1]));
    assert_eq!(reply, "err windows on different outputs\n");
    now.places.pop();
    now.places[1].output = 1;
    assert_eq!(
        ask(&mut s, &now, &format!("link {} {}", w[0], w[1])),
        "ok\n"
    );
    let hidden = now.places.pop().unwrap();
    assert_eq!(
        ask(&mut s, &now, "fold 1"),
        "err bad window\n",
        "one is in fullscreen"
    );
    now.places.push(hidden);
    ask(&mut s, &now, "dissolve 1");
    s.nexus.take_events();
    let reply = ask(&mut s, &now, &format!("link {} {}", w[0], w[2]));
    assert_eq!(reply, "err bad window\n", "alive, but not on the canvas");
    for bad in [
        format!("link {}", w[0]),
        format!("link {} {}", w[0], w[0]),
        "link a b".into(),
        "fold x".into(),
        "name 1 \"x".into(),
        "focus 9".into(),
        "what".into(),
    ] {
        assert!(ask(&mut s, &now, &bad).starts_with("err "), "{bad}");
    }
    assert!(s.nexus.take_events().is_empty());
}

#[test]
fn readers_can_follow_every_change() {
    let mut s = Spatial::default();
    let now = open(&mut s, 2);
    let w: Vec<Handle> = now.places.iter().map(|p| p.window).collect();
    ask(&mut s, &now, &format!("link {} {}", w[0], w[1]));
    ask(&mut s, &now, "name 1 código");
    ask(&mut s, &now, "fold 1");
    ask(&mut s, &now, "fold 1");
    ask(&mut s, &now, "dissolve 1");
    let events = s.nexus.take_events();
    let revisions: Vec<&str> = events.lines().collect();
    assert_eq!(
        revisions.len(),
        4,
        "a request that changes nothing says nothing"
    );
    for (i, line) in revisions.iter().enumerate() {
        assert!(line.contains(&format!("\"revision\":{}", i + 1)), "{line}");
    }
    assert!(events.contains("\"name\":\"código\",\"folded\":true"));
    assert!(events.ends_with("\"removed\":1}\n"));
    assert_eq!(
        ask(&mut s, &now, ""),
        "{\"version\":1,\"revision\":4,\"groups\":[]}\n"
    );
}

#[test]
fn focus_unfolds_and_looks_at_all_of_it() {
    let mut s = Spatial::default();
    let now = open(&mut s, 3);
    let w: Vec<Handle> = now.places.iter().map(|p| p.window).collect();
    ask(&mut s, &now, &format!("link {} {}", w[2], w[0]));
    ask(&mut s, &now, "fold 1");
    let (Action::Look(p), _) = s.nexus("focus 1", &now) else {
        panic!()
    };
    assert_eq!((p.window, p.x, p.width, p.height), (w[2], 0, 500, 50));
    assert!(!s.nexus.groups()[0].folded);
}
