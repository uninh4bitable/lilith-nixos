//! The little linear algebra the scene needs.

pub type V3 = [f32; 3];

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}

/// Orientation of the object: unit quaternion (w, x, y, z), object to view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat(pub [f64; 4]);

impl Quat {
    /// Rotation by `angle` around `axis` (need not be a unit vector).
    pub fn turn(axis: [f64; 3], angle: f64) -> Quat {
        let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        if n < 1e-12 {
            return Quat([1.0, 0.0, 0.0, 0.0]);
        }
        let (s, c) = (angle / 2.0).sin_cos();
        Quat([c, axis[0] / n * s, axis[1] / n * s, axis[2] / n * s])
    }

    /// `self` after `first`, renormalised so that hours of small turns never drift.
    pub fn after(self, first: Quat) -> Quat {
        let ([a, b, c, d], [e, f, g, h]) = (self.0, first.0);
        let q = [
            a * e - b * f - c * g - d * h,
            a * f + b * e + c * h - d * g,
            a * g - b * h + c * e + d * f,
            a * h + b * g - c * f + d * e,
        ];
        let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        Quat(q.map(|v| v / n))
    }

    /// Rows of the inverse rotation: view vectors into object space.
    pub fn to_object(self) -> [V3; 3] {
        let [w, x, y, z] = self.0;
        [
            [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + w * z),
                2.0 * (x * z - w * y),
            ],
            [
                2.0 * (x * y - w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + w * x),
            ],
            [
                2.0 * (x * z + w * y),
                2.0 * (y * z - w * x),
                1.0 - 2.0 * (x * x + y * y),
            ],
        ]
        .map(|r| r.map(|v| v as f32))
    }
}

pub fn apply(m: &[V3; 3], v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}
