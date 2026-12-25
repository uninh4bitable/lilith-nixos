//! The step out of the way against its promises: nothing covered, no shorter one.

use spatial::room::{GAP, escape};
use spatial::scene::Place;

fn at(x: i32, y: i32, width: i32, height: i32) -> Place {
    Place {
        window: 1,
        output: 1,
        x,
        y,
        width,
        height,
    }
}

/// Whether the two stay `GAP` apart once `a` made the step.
fn clear(a: &Place, b: &Place, (dx, dy): (i64, i64)) -> bool {
    let apart = |a: i32, a_size: i32, b: i32, b_size: i32, step: i64| {
        let (a, b, gap) = (i64::from(a) + step, i64::from(b), i64::from(GAP));
        a + i64::from(a_size) + gap <= b || b + i64::from(b_size) + gap <= a
    };
    apart(a.x, a.width, b.x, b.width, dx) || apart(a.y, a.height, b.y, b.height, dy)
}

#[test]
fn clears_all_by_the_shortest_step() {
    let mut seed = 7u32;
    let mut roll = |n: i32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as i32 % n
    };
    for _ in 0..200 {
        let mut some = |n: i32, size: i32| -> Vec<Place> {
            (0..n)
                .map(|_| at(roll(60), roll(60), 1 + roll(size), 1 + roll(size)))
                .collect()
        };
        let (group, others) = (some(2, 20), some(5, 25));
        let free = |step| {
            group
                .iter()
                .all(|a| others.iter().all(|b| clear(a, b, step)))
        };
        let (dx, dy) = escape(&group, &others).unwrap();
        assert!(free((dx, dy)));
        let size = dx * dx + dy * dy;
        let reach = dx.abs().max(dy.abs());
        for x in -reach..=reach {
            for y in -reach..=reach {
                assert!(x * x + y * y >= size || !free((x, y)), "{x} {y} is shorter");
            }
        }
    }
}

#[test]
fn another_canvas_is_not_in_the_way() {
    let mut other = at(0, 0, 100, 100);
    other.output = 2;
    assert_eq!(escape(&[at(0, 0, 100, 100)], &[other]), Some((0, 0)));
}
