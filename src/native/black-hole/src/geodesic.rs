//! Light near a hole that does not turn, after Schwarzschild. Lengths are in its radius r_s.
//!
//! A ray stays in one plane. With u = 1/r and the angle phi around the hole, u'' = 3/2 u^2 - u. The
//! observer is far away, so all rays arrive side by side and one number tells them apart: how far
//! from the middle they would pass if nothing bent them. That makes every path one row of a table,
//! computed once; the GPU only looks up where a ray crosses the disc and where it comes from.

use std::f64::consts::PI;

/// A ray that comes nearer than this is caught: 3/2 sqrt(3) radii, the size of the shadow.
pub const CAUGHT: f64 = 2.598_076_211_353_316;
/// The table reaches this far out, and that far around: every ray crosses the disc three times.
pub const WIDEST: f64 = 14.0;
pub const AROUND: f64 = 3.0 * PI;

pub const ROWS: usize = 256;
pub const STEPS: usize = 256;

/// The row of a ray, 0 to 1. Close to the edge of the shadow everything happens, so there they are
/// close together. `row()` of the shader is the inverse of `impact`.
pub fn impact(row: f64) -> f64 {
    let s = 2.0 * row - 1.0;
    let range = if s < 0.0 { CAUGHT } else { WIDEST - CAUGHT };
    CAUGHT + s.signum() * s * s * range
}

/// How the ray goes: 1/r at `n` equal steps up to `AROUND`, and by how much it was turned. Caught
/// ones stay at 1, and those that got away at 0.
pub fn ray(b: f64, n: usize) -> (Vec<f64>, f64) {
    const FINE: usize = 4;
    let bend = |u: f64| 1.5 * u * u - u;
    let h = AROUND / ((n - 1) * FINE) as f64;
    let (mut u, mut v) = (0.0, 1.0 / b.max(1e-4));
    let (mut path, mut turned) = (Vec::with_capacity(n), f64::INFINITY);
    for i in 0..n {
        path.push(u);
        for k in 0..FINE {
            if turned.is_finite() || u >= 1.0 {
                break;
            }
            // Runge and Kutta.
            let (k1, l1) = (v, bend(u));
            let (k2, l2) = (v + h / 2.0 * l1, bend(u + h / 2.0 * k1));
            let (k3, l3) = (v + h / 2.0 * l2, bend(u + h / 2.0 * k2));
            let (k4, l4) = (v + h * l3, bend(u + h * k3));
            let next = u + h / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
            v += h / 6.0 * (l1 + 2.0 * l2 + 2.0 * l3 + l4);
            if next <= 0.0 {
                // Away again: a ray that nothing bends does so after half a turn.
                turned = h * ((i * FINE + k) as f64 + u / (u - next)) - PI;
                u = 0.0;
            } else {
                u = next.min(1.0);
            }
        }
    }
    (path, turned)
}

/// The table: for each ray a row of (1/r, how far it was turned), as the GPU takes it.
pub fn table() -> Vec<[f32; 2]> {
    let mut all = Vec::with_capacity(ROWS * STEPS);
    for row in 0..ROWS {
        let (path, turned) = ray(impact(row as f64 / (ROWS - 1) as f64), STEPS);
        let turned = turned.min(AROUND) as f32;
        all.extend(path.iter().map(|u| [*u as f32, turned]));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shadow_is_as_large_as_it_has_to_be() {
        assert!(ray(CAUGHT * 0.997, 2000).1.is_infinite());
        assert!(ray(CAUGHT * 1.003, 2000).1.is_finite());
    }

    #[test]
    fn far_out_light_turns_as_einstein_had_it() {
        // 2/b, and the next term of the series, 15 pi / (16 b^2).
        for b in [30.0, 60.0, 200.0] {
            let (_, turned) = ray(b, 4000);
            let know = 2.0 / b + 15.0 * PI / 16.0 / (b * b);
            assert!((turned / know - 1.0).abs() < 0.01, "{b}: {turned} {know}");
        }
    }

    #[test]
    fn the_nearest_point_of_a_path_is_the_known_one() {
        // b^2 = r^3 / (r - 1) where a ray turns around.
        for nearest in [2.0f64, 4.0, 9.0] {
            let b = (nearest.powi(3) / (nearest - 1.0)).sqrt();
            let most = ray(b, 4000).0.into_iter().fold(0.0, f64::max);
            assert!((most * nearest - 1.0).abs() < 1e-3, "{nearest}: {most}");
        }
    }

    #[test]
    fn the_rows_cover_every_ray() {
        assert!(impact(0.0).abs() < 1e-9 && (impact(1.0) - WIDEST).abs() < 1e-9);
        assert!((1..ROWS).all(|i| {
            let at = |i: usize| impact(i as f64 / (ROWS - 1) as f64);
            at(i) > at(i - 1)
        }));
    }
}
