//! Tethers: what may be bound, what hangs together, and where a hauled window lands.

use spatial::command::Spatial;
use spatial::scene::{Handle, Place, Scene};
use spatial::tether::{BESIDE, MOST, land};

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

fn id(scene: &Scene, i: usize) -> Handle {
    scene.places[i].window
}

#[test]
fn two_windows_are_bound_once_and_cut() {
    let (mut s, scene) = open(3);
    let link = format!("link {} {}", id(&scene, 0), id(&scene, 1));
    let back = format!("link {} {}", id(&scene, 1), id(&scene, 0));
    assert_eq!(s.tether(&link, &scene).1, "ok\n");
    assert_eq!(s.tether(&back, &scene).1, "ok\n");
    assert_eq!(s.tethers.list().len(), 1);
    assert!(s.tethers.between(id(&scene, 1), id(&scene, 0)).is_some());
    let t = s.tethers.list()[0].id;
    assert_eq!(s.tether(&format!("cut {t}"), &scene).1, "ok\n");
    assert_eq!(s.tether(&format!("cut {t}"), &scene).1, "err none\n");
    assert_eq!(s.tether("", &scene).1, "{\"version\":1,\"tethers\":[]}\n");
}

#[test]
fn not_to_itself_nor_to_another_canvas_nor_without_end() {
    let (mut s, mut scene) = open(MOST as i32 + 2);
    let own = format!("link {0} {0}", id(&scene, 0));
    assert_eq!(s.tether(&own, &scene).1, "err bad window\n");
    scene.places[1].output = 2;
    let away = format!("link {} {}", id(&scene, 0), id(&scene, 1));
    assert!(s.tether(&away, &scene).1.starts_with("err windows on"));
    scene.places[1].output = 1;
    for i in 1..=MOST {
        let line = format!("link {} {}", id(&scene, 0), id(&scene, i));
        assert_eq!(s.tether(&line, &scene).1, "ok\n");
    }
    let more = format!("link {} {}", id(&scene, 0), id(&scene, MOST + 1));
    assert!(s.tether(&more, &scene).1.starts_with("err"));
}

#[test]
fn a_chain_hangs_together_until_a_window_goes() {
    let (mut s, scene) = open(4);
    for i in 0..2 {
        let line = format!("link {} {}", id(&scene, i), id(&scene, i + 1));
        s.tether(&line, &scene);
    }
    assert!(s.tethers.tied(id(&scene, 0), id(&scene, 2)));
    assert!(s.tethers.tied(id(&scene, 2), id(&scene, 0)));
    assert!(!s.tethers.tied(id(&scene, 0), id(&scene, 3)));
    s.window_gone(id(&scene, 1));
    assert!(s.tethers.list().is_empty());
    assert!(!s.tethers.tied(id(&scene, 0), id(&scene, 2)));
}

const VIEW: [f64; 4] = [0.0, 0.0, 1920.0, 1080.0];

#[test]
fn it_lands_on_the_side_it_comes_from() {
    let host = [700.0, 300.0, 500.0, 400.0];
    let right = land(&host, &[5000.0, 350.0, 400.0, 300.0], &VIEW, &[]);
    assert_eq!(right, [1200.0 + BESIDE, 350.0]);
    let left = land(&host, &[-5000.0, 350.0, 400.0, 300.0], &VIEW, &[]);
    assert_eq!(left, [700.0 - BESIDE - 400.0, 350.0]);
}

#[test]
fn it_lands_in_view_and_beside_who_is_there() {
    // No room to the right of the host: the other side, although it comes from there.
    let host = [1300.0, 300.0, 600.0, 400.0];
    let at = land(&host, &[5000.0, 300.0, 500.0, 400.0], &VIEW, &[]);
    assert_eq!(at, [1300.0 - BESIDE - 500.0, 300.0]);
    // Someone was hauled in before it.
    let host = [700.0, 300.0, 400.0, 300.0];
    let first = land(&host, &[5000.0, 300.0, 400.0, 300.0], &VIEW, &[]);
    let taken = [[first[0], first[1], 400.0, 300.0]];
    let second = land(&host, &[5000.0, 300.0, 400.0, 300.0], &VIEW, &taken);
    assert!((second[0] - first[0]).abs() >= 400.0 || (second[1] - first[1]).abs() >= 300.0);
    assert!(second[0] >= 0.0 && second[0] + 400.0 <= 1920.0);
    assert!(second[1] >= 0.0 && second[1] + 300.0 <= 1080.0);
}

#[test]
fn what_is_larger_than_the_view_keeps_its_corner_in_it() {
    let at = land(
        &[100.0, 100.0, 300.0, 300.0],
        &[9000.0, 0.0, 4000.0, 3000.0],
        &VIEW,
        &[],
    );
    assert!(at[0] >= 0.0 && at[0] < 1920.0 && at[1] == 0.0);
}
