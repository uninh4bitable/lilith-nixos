//! Where windows go that come out of the hole.
//!
//! They keep the places they had to one another and, if they can, the one they had in the view.

/// Left between them and whatever is there already.
const GAP: f64 = 12.0;
/// Steps across the view to try where nothing is free.
const GRID: usize = 12;

/// x, y, width, height.
type Area = [f64; 4];

fn shared(a: Area, b: Area) -> f64 {
    let [w, h] = [0, 1].map(|k| (a[k] + a[k + 2]).min(b[k] + b[k + 2]) - a[k].max(b[k]));
    w.max(0.0) * h.max(0.0)
}

/// What it costs to cover this much of a window: hiding all of one is worse than a corner of many.
fn price(a: Area, b: Area) -> f64 {
    let area = shared(a, b);
    let part = area / (a[2] * a[3]).min(b[2] * b[3]).max(1.0);
    area * (1.0 + 8.0 * part.powi(3))
}

/// How far to shift all of `block`: into the `view`, and clear of what is `taken` there by the
/// shortest way. Without room for that, to where the least of them is covered.
pub fn settle(view: Area, block: &[Area], taken: &[Area]) -> [f64; 2] {
    let Some(first) = block.first() else {
        return [0.0; 2];
    };
    let [mut low, mut high] = [
        [first[0], first[1]],
        [first[0] + first[2], first[1] + first[3]],
    ];
    for b in block {
        for k in 0..2 {
            low[k] = low[k].min(b[k]);
            high[k] = high[k].max(b[k] + b[k + 2]);
        }
    }
    // The shifts that keep it in the view; one only, to the middle, if it is larger.
    let range = [0, 1].map(|k| {
        let (from, to) = (view[k] - low[k], view[k] + view[k + 2] - high[k]);
        if from <= to {
            [from, to]
        } else {
            [(from + to) / 2.0; 2]
        }
    });
    let kept = range.map(|[from, to]| 0f64.clamp(from, to));
    let covered = |by: [f64; 2], gap: f64| -> f64 {
        let there = block.iter().map(|b| {
            [
                b[0] + by[0] - gap,
                b[1] + by[1] - gap,
                b[2] + 2.0 * gap,
                b[3] + 2.0 * gap,
            ]
        });
        there
            .map(|b| taken.iter().map(|&t| price(b, t)).sum::<f64>())
            .sum()
    };
    // Where it was it may touch its neighbours: then it did so before.
    if covered(kept, -1.0) <= 0.0 {
        return kept;
    }
    // The nearest free place touches something on each axis, or has not moved on it.
    let stops = [0, 1].map(|k| {
        let [from, to] = range[k];
        let mut stops = vec![kept[k]];
        stops.extend((0..=GRID).map(|i| from + (to - from) * i as f64 / GRID as f64));
        for t in taken {
            for b in block {
                stops.push(t[k] - GAP - b[k + 2] - b[k]);
                stops.push(t[k] + t[k + 2] + GAP - b[k]);
            }
        }
        stops.retain(|v| (from..=to).contains(v));
        stops.sort_by(|a, b| (a - kept[k]).abs().total_cmp(&(b - kept[k]).abs()));
        stops.dedup();
        stops
    });
    // Nothing if it is clear, and otherwise what is really covered: at the edge of the view the gap
    // would count for less.
    let cost = |by| {
        if covered(by, GAP - 1.0) <= 0.0 {
            0.0
        } else {
            covered(by, 0.0).max(1.0)
        }
    };
    let mut best = (kept, cost(kept), 0.0);
    for &x in &stops[0] {
        for &y in &stops[1] {
            let far = (x - kept[0]).hypot(y - kept[1]);
            if best.1 <= 0.0 && far >= best.2 {
                break;
            }
            let area = cost([x, y]);
            if area < best.1 - 1.0 || (area <= best.1 && far < best.2) {
                best = ([x, y], area, far);
            }
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Area = [0.0, 0.0, 1920.0, 1080.0];

    #[test]
    fn a_free_place_is_kept() {
        assert_eq!(
            settle(
                VIEW,
                &[[100.0, 100.0, 600.0, 400.0]],
                &[[900.0, 100.0, 600.0, 400.0]]
            ),
            [0.0; 2]
        );
        // Side by side is no reason to move.
        assert_eq!(
            settle(
                VIEW,
                &[[100.0, 100.0, 600.0, 400.0]],
                &[[100.0, 500.0, 600.0, 400.0]]
            ),
            [0.0; 2]
        );
        assert_eq!(settle(VIEW, &[], &[]), [0.0; 2]);
    }

    #[test]
    fn it_comes_into_the_view() {
        assert_eq!(
            settle(VIEW, &[[-300.0, 900.0, 600.0, 400.0]], &[]),
            [300.0, -220.0]
        );
        // Larger than the view: in the middle of it.
        assert_eq!(
            settle(VIEW, &[[0.0, 0.0, 2120.0, 400.0]], &[]),
            [-100.0, 0.0]
        );
    }

    #[test]
    fn it_steps_aside_the_short_way() {
        let taken = [[0.0, 0.0, 800.0, 1080.0]];
        let by = settle(VIEW, &[[700.0, 200.0, 600.0, 400.0]], &taken);
        assert_eq!(by, [112.0, 0.0]);
        // Two that belong together do not come apart.
        let pair = [[300.0, 100.0, 400.0, 300.0], [350.0, 450.0, 400.0, 300.0]];
        let by = settle(VIEW, &pair, &taken);
        assert!(by[0] >= 512.0 - 1e-9 && by[1] == 0.0, "{by:?}");
    }

    #[test]
    fn without_room_it_stays_in_front() {
        assert_eq!(
            settle(VIEW, &[[700.0, 200.0, 600.0, 400.0]], &[VIEW]),
            [0.0; 2]
        );
    }

    #[test]
    fn a_pile_is_spread_out() {
        let one = [608.0, 294.0, 703.0, 492.0];
        let mut there: Vec<Area> = vec![one];
        for _ in 0..9 {
            let by = settle(VIEW, &[one], &there);
            there.push([one[0] + by[0], one[1] + by[1], one[2], one[3]]);
        }
        for (i, &a) in there.iter().enumerate() {
            assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[0] + a[2] <= 1920.0 && a[1] + a[3] <= 1080.0);
            for &b in &there[..i] {
                // Something of every one is to be seen beside any other.
                assert!(shared(a, b) < 0.8 * one[2] * one[3], "{there:?}");
            }
        }
    }
}
