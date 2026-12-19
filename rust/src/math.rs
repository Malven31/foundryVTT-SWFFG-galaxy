//! Minimal vector / matrix math used by the renderers.
//!
//! View space convention used everywhere: `x` points right, `y` points up and
//! `z` points toward the viewer. Image rows grow downward, so renderers flip `y`
//! when converting pixel coordinates.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// A 3D vector of `f32`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    #[inline]
    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    #[inline]
    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    /// Unit vector in the same direction (the zero vector is returned unchanged).
    #[inline]
    pub fn normalize(self) -> Vec3 {
        let l = self.length();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }

    #[inline]
    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    #[inline]
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl AddAssign for Vec3 {
    #[inline]
    fn add_assign(&mut self, o: Vec3) {
        *self = *self + o;
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    #[inline]
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    #[inline]
    fn mul(self, s: f32) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    #[inline]
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

/// Row-major 3x3 matrix, used for rotations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    rows: [Vec3; 3],
}

impl Mat3 {
    pub const IDENTITY: Mat3 = Mat3 {
        rows: [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ],
    };

    /// Rotation of `a` radians around the X axis.
    pub fn rotation_x(a: f32) -> Mat3 {
        let (s, c) = a.sin_cos();
        Mat3 {
            rows: [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, c, -s),
                Vec3::new(0.0, s, c),
            ],
        }
    }

    /// Rotation of `a` radians around the Y axis.
    pub fn rotation_y(a: f32) -> Mat3 {
        let (s, c) = a.sin_cos();
        Mat3 {
            rows: [
                Vec3::new(c, 0.0, s),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(-s, 0.0, c),
            ],
        }
    }

    /// Rotation of `a` radians around the Z axis (counter-clockwise on screen).
    pub fn rotation_z(a: f32) -> Mat3 {
        let (s, c) = a.sin_cos();
        Mat3 {
            rows: [
                Vec3::new(c, -s, 0.0),
                Vec3::new(s, c, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
        }
    }

    #[inline]
    pub fn transform(&self, v: Vec3) -> Vec3 {
        Vec3::new(self.rows[0].dot(v), self.rows[1].dot(v), self.rows[2].dot(v))
    }

    pub fn transpose(&self) -> Mat3 {
        let r = &self.rows;
        Mat3 {
            rows: [
                Vec3::new(r[0].x, r[1].x, r[2].x),
                Vec3::new(r[0].y, r[1].y, r[2].y),
                Vec3::new(r[0].z, r[1].z, r[2].z),
            ],
        }
    }

    /// Matrix product `self * o` (apply `o` first, then `self`).
    pub fn mul_mat(&self, o: &Mat3) -> Mat3 {
        let t = o.transpose();
        Mat3 {
            rows: std::array::from_fn(|i| {
                Vec3::new(
                    self.rows[i].dot(t.rows[0]),
                    self.rows[i].dot(t.rows[1]),
                    self.rows[i].dot(t.rows[2]),
                )
            }),
        }
    }
}

/// An orbit around the star, anchored where it crosses the orbit line: the
/// star lies `radius` to the left of `(x, y)`. In image coordinates (y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitArc {
    pub x: f32,
    pub y: f32,
    /// Distance to the star. Infinite (or not positive) for a straight vertical path.
    pub radius: f32,
    /// Vertical / horizontal axis ratio (1 = circle).
    pub aspect: f32,
}

impl OrbitArc {
    /// Point at arc length `s` from the orbit line (positive = downward),
    /// pushed `dr` away from the star. Exact for circles; for other aspects
    /// `s / radius` is used as the angle.
    #[inline]
    pub fn point(&self, s: f32, dr: f32) -> (f32, f32) {
        if !(self.radius.is_finite() && self.radius > 0.0) {
            return (self.x + dr, self.y + s * self.aspect);
        }
        let angle = (s / self.radius).clamp(-std::f32::consts::PI, std::f32::consts::PI);
        let r = (self.radius + dr).max(0.0);
        let (sin, cos) = angle.sin_cos();
        (self.x - self.radius + r * cos, self.y + self.aspect * r * sin)
    }

    /// Points along the orbit from arc length `s0` to `s1`, at most `step` apart.
    pub fn polyline(&self, s0: f32, s1: f32, step: f32) -> Vec<(f32, f32)> {
        let n = ((s1 - s0).abs() / step.max(1e-3)).ceil().max(1.0) as usize;
        (0..=n).map(|k| self.point(s0 + (s1 - s0) * k as f32 / n as f32, 0.0)).collect()
    }
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Hermite smoothstep. Works with reversed edges (`e0 > e1`) for falling ramps.
#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if e0 == e1 {
        return if x < e0 { 0.0 } else { 1.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn rotation_x_tilts_pole_toward_viewer() {
        let a = 30f32.to_radians();
        let p = Mat3::rotation_x(a).transform(Vec3::new(0.0, 1.0, 0.0));
        assert!(close(p, Vec3::new(0.0, a.cos(), a.sin())));
    }

    #[test]
    fn transpose_inverts_rotation() {
        let m = Mat3::rotation_z(0.7).mul_mat(&Mat3::rotation_x(-0.3));
        let v = Vec3::new(0.3, -0.5, 0.8);
        assert!(close(m.transpose().transform(m.transform(v)), v));
    }

    #[test]
    fn orbit_arcs_curve_toward_the_star() {
        let arc = OrbitArc {
            x: 500.0,
            y: 500.0,
            radius: 400.0,
            aspect: 1.0,
        };
        assert_eq!(arc.point(0.0, 0.0), (500.0, 500.0));
        let (x, y) = arc.point(200.0, 0.0);
        assert!(x < 480.0 && y > 600.0, "({x}, {y})");
        // Stays on the circle around the star.
        assert!(((x - 100.0).hypot(y - 500.0) - 400.0).abs() < 1e-2);
        // Symmetric about the orbit line.
        let (x2, y2) = arc.point(-200.0, 0.0);
        assert!((x2 - x).abs() < 1e-3 && (y2 - (1000.0 - y)).abs() < 1e-3);
        let straight = OrbitArc { radius: f32::INFINITY, ..arc };
        assert_eq!(straight.point(50.0, 3.0), (503.0, 550.0));
    }

    #[test]
    fn smoothstep_edges() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
        // Reversed edges give a falling ramp.
        assert_eq!(smoothstep(1.0, 0.0, 0.0), 1.0);
        assert_eq!(smoothstep(1.0, 0.0, 1.0), 0.0);
    }
}
