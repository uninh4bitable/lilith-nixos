//! The outline of a hole that spins (Bardeen 1973). It is not a circle: light that goes around with
//! the spin comes nearer before it is caught than light that goes against it, so the shadow is flat
//! on the side that comes towards us, and pushed over to the other.

use std::f64::consts::PI;

/// Its spin, as a share of the fastest there can be; and how far its axis leans away from the eye.
pub const SPIN: f64 = 0.96;
pub const TILT: f64 = 1.45;

/// Points of the edge in radii r_s: `[x, y]`, x towards the side that approaches.
fn edge(spin: f64, tilt: f64) -> Vec<[f64; 2]> {
    let a = spin;
    // The circular orbits of light, with the spin and against it, and all that wind between them.
    let orbit = |a: f64| 2.0 * (1.0 + (2.0 / 3.0 * a.acos()).cos());
    let (near, far) = (orbit(-a), orbit(a));
    const FINE: usize = 1500;
    (0..=FINE)
        .filter_map(|i| {
            let r = near + (far - near) * i as f64 / FINE as f64;
            let turn = -(r * r * (r - 3.0) + a * a * (r + 1.0)) / (a * (r - 1.0));
            let rest = r.powi(3) * (4.0 * a * a - r * (r - 3.0).powi(2)) / (a * (r - 1.0)).powi(2);
            let up = rest + (a * tilt.cos()).powi(2) - (turn / tilt.tan()).powi(2);
            // Lengths of M; r_s is two of them.
            (up >= 0.0).then(|| [turn / tilt.sin() / 2.0, up.sqrt() / 2.0])
        })
        .collect()
}

/// The radius of the shadow at an angle from the side that approaches, as a polynomial in the cosine of
/// that angle, lowest power first.
pub fn outline(spin: f64, tilt: f64) -> [f64; 4] {
    let mut points: Vec<[f64; 2]> = edge(spin, tilt)
        .iter()
        .map(|[x, y]| [y.atan2(*x), x.hypot(*y)])
        .collect();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let radius = |angle: f64| {
        let i = points
            .partition_point(|p| p[0] < angle)
            .clamp(1, points.len() - 1);
        let ([a, from], [b, to]) = (points[i - 1], points[i]);
        from + (to - from) * ((angle - a) / (b - a).max(1e-9)).clamp(0.0, 1.0)
    };
    const PARTS: usize = 64;
    let part = |k: f64| {
        (0..PARTS)
            .map(|j| (j as f64 + 0.5) * PI / PARTS as f64)
            .map(|angle| radius(angle) * (k * angle).cos())
            .sum::<f64>()
            / PARTS as f64
            * if k > 0.0 { 2.0 } else { 1.0 }
    };
    let [c0, c1, c2, c3] = [0.0, 1.0, 2.0, 3.0].map(part);
    [c0 - c2, c1 - 3.0 * c3, 2.0 * c2, 4.0 * c3]
}

/// How far the outer disc leans out of the plane of the inner one, in radians: never so far that its near side
/// crosses the shadow.
const LEAN: f64 = 0.24;
/// Radii at which the axis of the disc is known: from the first on, in steps of the second, and how many.
pub const WARP: (f64, f64, usize) = (1.5, 0.8, 12);

/// The axis of its spin, and a direction across it: right, up, and towards us. It nods, as a top does, and is knocked over by
/// `tip`, sideways and towards us.
pub fn axis(seconds: f64, tip: [f64; 2]) -> [[f64; 3]; 2] {
    let tilt = TILT + 0.05 * (seconds * 1.1).sin() - tip[1];
    let lean = 0.34 + 0.07 * (seconds * 0.83).cos() + tip[0];
    let spin = [tilt.sin() * lean.sin(), tilt.sin() * lean.cos(), tilt.cos()];
    let flat = spin[0].hypot(spin[2]);
    [spin, [spin[2] / flat, 0.0, -spin[0] / flat]]
}

/// How the disc stands at each of those radii: its axis there.
///
/// A hole that spins drags space along, and that turns the plane of every orbit that does not lie in its equator
/// (Lense and Thirring 1918). Near the hole the disc is forced into that plane, far out it keeps its own (Bardeen
/// and Petterson 1975), so it is neither flat nor still: it is warped, twisted, and goes round like a top.
pub fn warp(seconds: f64, tip: [f64; 2], torn: f64) -> [[f64; 3]; WARP.2] {
    let [spin, one] = axis(seconds, tip);
    let two = [
        spin[1] * one[2] - spin[2] * one[1],
        spin[2] * one[0] - spin[0] * one[2],
        spin[0] * one[1] - spin[1] * one[0],
    ];
    std::array::from_fn(|i| {
        let r = WARP.0 + WARP.1 * i as f64;
        let far = ((r - 2.6) / 6.0).clamp(0.0, 1.0);
        let (off, on) = (LEAN * torn * far * far * (3.0 - 2.0 * far)).sin_cos();
        let (sin, cos) = (0.9 + 0.62 * seconds - 1.25 * (r / 3.0).ln()).sin_cos();
        [0, 1, 2].map(|k| spin[k] * on + (one[k] * cos + two[k] * sin) * off)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geodesic::CAUGHT;

    fn at(shape: [f64; 4], cos: f64) -> f64 {
        shape.iter().rev().fold(0.0, |sum, c| sum * cos + c)
    }

    #[test]
    fn hardly_spinning_it_is_the_circle_of_schwarzschild() {
        let shape = outline(0.001, 1.2);
        for cos in [-1.0, -0.3, 0.4, 1.0] {
            assert!((at(shape, cos) - CAUGHT).abs() < 0.01, "{}", at(shape, cos));
        }
    }

    #[test]
    fn spinning_it_has_the_known_width() {
        // From the side: 2 M and 7 M for the fastest hole (Bardeen).
        let edge = edge(0.9999, PI / 2.0);
        let (near, far) = (edge[0][0], edge[edge.len() - 1][0]);
        assert!(
            (near - 1.0).abs() < 0.03 && (far + 3.5).abs() < 0.01,
            "{near} {far}"
        );
    }

    #[test]
    fn the_polynomial_is_the_outline() {
        let shape = outline(SPIN, TILT);
        for [x, y] in edge(SPIN, TILT) {
            let r = x.hypot(y);
            assert!(
                (at(shape, x / r) / r - 1.0).abs() < 0.04,
                "{x} {y} {}",
                at(shape, x / r)
            );
        }
        assert!(at(shape, 1.0) < 0.75 * at(shape, -1.0));
    }

    #[test]
    fn the_disc_lies_in_the_equator_inside_and_is_warped_outside() {
        let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
        for seconds in [0.0, 1.7, 40.0] {
            let [spin, one] = axis(seconds, [0.0; 2]);
            assert!((dot(spin, spin) - 1.0).abs() < 1e-9 && dot(spin, one).abs() < 1e-9);
            let flat = warp(seconds, [0.0; 2], 0.0);
            assert!(flat.iter().all(|n| (dot(*n, spin) - 1.0).abs() < 1e-9));
            let all = warp(seconds, [0.0; 2], 1.0);
            assert!(all.iter().all(|n| (dot(*n, *n) - 1.0).abs() < 1e-9));
            assert!((dot(all[0], spin) - 1.0).abs() < 1e-9);
            assert!((dot(all[WARP.2 - 1], spin) - LEAN.cos()).abs() < 1e-6);
            // No step that would show as a tear.
            assert!(all.windows(2).all(|two| dot(two[0], two[1]) > 0.98));
        }
    }
}
