//! Room: the shortest step that gets windows out of the way of others.

use crate::scene::Place;

/// Between windows that were kept apart, in canvas units.
pub const GAP: i32 = 12;
/// A canvas coordinate further out than this is not a place to put a window.
const EDGE: i64 = 1 << 28;

/// How far a window may not be from another along one axis: strictly between the two.
fn forbidden(a: i32, a_size: i32, b: i32, b_size: i32) -> (i64, i64) {
    let (a, b, gap) = (i64::from(a), i64::from(b), i64::from(GAP));
    (
        b - gap - i64::from(a_size) - a,
        b + i64::from(b_size) + gap - a,
    )
}

fn same_canvas(a: &Place, b: &Place) -> bool {
    a.output == b.output
}

/// The step of least size out of `spans`, each forbidden strictly inside; forward if both ways
/// are equal.
fn least(spans: &mut [(i64, i64)]) -> i64 {
    spans.sort_unstable();
    let (mut back, mut forward) = (0, 0);
    for &(low, high) in spans.iter() {
        if low < forward && forward < high {
            forward = high;
        }
    }
    spans.sort_unstable_by_key(|s| std::cmp::Reverse(s.1));
    for &(low, high) in spans.iter() {
        if low < back && back < high {
            back = low;
        }
    }
    if -back < forward { back } else { forward }
}

/// The shortest step of `places`, moved as one, that clears every obstacle by `GAP`. For a given
/// horizontal step the vertical one is exact, and the best horizontal step touches an edge.
pub fn escape(places: &[Place], obstacles: &[Place]) -> Option<(i64, i64)> {
    let mut pairs = Vec::new();
    for a in places {
        for b in obstacles {
            if same_canvas(a, b) {
                pairs.push((
                    forbidden(a.x, a.width, b.x, b.width),
                    forbidden(a.y, a.height, b.y, b.height),
                ));
            }
        }
    }
    let mut steps: Vec<i64> = pairs.iter().flat_map(|(x, _)| [x.0, x.1]).collect();
    steps.push(0);
    steps.sort_unstable_by(|a, b| a.abs().cmp(&b.abs()).then(b.cmp(a)));
    steps.dedup();
    let mut best: Option<(i64, i64, i64)> = None;
    let mut spans = Vec::with_capacity(pairs.len());
    for dx in steps {
        if best.is_some_and(|(size, ..)| dx * dx >= size) {
            break;
        }
        spans.clear();
        spans.extend(
            pairs
                .iter()
                .filter(|(x, _)| x.0 < dx && dx < x.1)
                .map(|(_, y)| *y),
        );
        let dy = least(&mut spans);
        let size = dx * dx + dy * dy;
        if best.is_none_or(|(least, ..)| size < least) {
            best = Some((size, dx, dy));
        }
    }
    best.map(|(_, dx, dy)| (dx, dy)).filter(|(dx, dy)| {
        places
            .iter()
            .all(|p| (i64::from(p.x) + dx).abs() < EDGE && (i64::from(p.y) + dy).abs() < EDGE)
    })
}
