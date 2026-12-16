//! Small 3D vector, quaternion and rigid-transform helpers for the player's skeleton.
//!
//! The rest of the core is flat ([`crate::Vec2`]); the full-body rig needs real 3D maths, and
//! the core has no engine dependency, so this is the minimum it uses. Conventions match Bevy's
//! (`glam`): right-handed, y up, quaternions `[x, y, z, w]` and rotating vectors on the left.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// A point or direction in 3D, in metres.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    pub const X: Self = Self::new(1.0, 0.0, 0.0);
    pub const Y: Self = Self::new(0.0, 1.0, 0.0);
    pub const Z: Self = Self::new(0.0, 0.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub const fn from_array(a: [f32; 3]) -> Self {
        Self::new(a[0], a[1], a[2])
    }

    pub fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn distance(self, o: Self) -> f32 {
        (self - o).length()
    }

    /// Unit vector in the same direction, or `None` when the vector is tiny.
    pub fn try_normalize(self) -> Option<Self> {
        let length = self.length();
        (length > 1e-6).then(|| self * (1.0 / length))
    }

    /// Unit vector in the same direction, or `fallback` when the vector is tiny.
    pub fn normalize_or(self, fallback: Self) -> Self {
        self.try_normalize().unwrap_or(fallback)
    }

    pub fn lerp(self, o: Self, t: f32) -> Self {
        self + (o - self) * t
    }

    /// The part of the vector at right angles to the unit vector `axis`.
    pub fn reject(self, axis: Self) -> Self {
        self - axis * self.dot(axis)
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// A rotation, as a unit quaternion.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self::from_array([0.0, 0.0, 0.0, 1.0]);

    pub const fn from_array(a: [f32; 4]) -> Self {
        Self {
            x: a[0],
            y: a[1],
            z: a[2],
            w: a[3],
        }
    }

    pub fn to_array(self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }

    /// Turn of `angle` radians about the unit vector `axis` (counter-clockwise looking down it).
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        let (s, c) = (angle * 0.5).sin_cos();
        Self::from_array([axis.x * s, axis.y * s, axis.z * s, c])
    }

    pub fn from_rotation_x(angle: f32) -> Self {
        Self::from_axis_angle(Vec3::X, angle)
    }

    pub fn from_rotation_y(angle: f32) -> Self {
        Self::from_axis_angle(Vec3::Y, angle)
    }

    pub fn from_rotation_z(angle: f32) -> Self {
        Self::from_axis_angle(Vec3::Z, angle)
    }

    /// Bevy's `EulerRot::YXZ`: yaw about y, then pitch about x, then roll about z.
    pub fn from_euler_yxz(yaw: f32, pitch: f32, roll: f32) -> Self {
        Self::from_rotation_y(yaw) * Self::from_rotation_x(pitch) * Self::from_rotation_z(roll)
    }

    /// The shortest turn that carries the unit vector `from` onto the unit vector `to`.
    pub fn from_rotation_arc(from: Vec3, to: Vec3) -> Self {
        let dot = from.dot(to);
        if dot < -0.999_999 {
            // Opposite: any axis at right angles will do.
            let axis = Vec3::X.cross(from).try_normalize().unwrap_or_else(|| Vec3::Y.cross(from).normalize_or(Vec3::Z));
            return Self::from_axis_angle(axis, std::f32::consts::PI);
        }
        let c = from.cross(to);
        Self::from_array([c.x, c.y, c.z, 1.0 + dot]).normalize()
    }

    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }

    pub fn normalize(self) -> Self {
        let length = self.dot(self).sqrt();
        if length < 1e-9 {
            return Self::IDENTITY;
        }
        let s = 1.0 / length;
        Self::from_array([self.x * s, self.y * s, self.z * s, self.w * s])
    }

    /// The inverse of a unit quaternion.
    pub fn inverse(self) -> Self {
        Self::from_array([-self.x, -self.y, -self.z, self.w])
    }

    /// Spherical interpolation along the shorter way round.
    pub fn slerp(self, end: Self, t: f32) -> Self {
        let mut end = end;
        let mut dot = self.dot(end);
        if dot < 0.0 {
            end = Self::from_array([-end.x, -end.y, -end.z, -end.w]);
            dot = -dot;
        }
        if dot > 0.9995 {
            return Self::from_array([
                self.x + (end.x - self.x) * t,
                self.y + (end.y - self.y) * t,
                self.z + (end.z - self.z) * t,
                self.w + (end.w - self.w) * t,
            ])
            .normalize();
        }
        let theta = dot.clamp(-1.0, 1.0).acos();
        let sin = theta.sin();
        let a = ((1.0 - t) * theta).sin() / sin;
        let b = (t * theta).sin() / sin;
        Self::from_array([
            self.x * a + end.x * b,
            self.y * a + end.y * b,
            self.z * a + end.z * b,
            self.w * a + end.w * b,
        ])
    }

    /// Angle of the turn, in radians from 0 to pi.
    pub fn angle(self) -> f32 {
        2.0 * self.w.abs().clamp(0.0, 1.0).acos()
    }

    /// The angle between two rotations, in radians.
    pub fn angle_to(self, o: Self) -> f32 {
        (self.inverse() * o).angle()
    }

    /// The part of this turn about the unit vector `axis` (swing-twist split).
    pub fn twist_about(self, axis: Vec3) -> Self {
        let v = Vec3::new(self.x, self.y, self.z);
        let p = axis * v.dot(axis);
        let twist = Self::from_array([p.x, p.y, p.z, self.w]);
        if twist.dot(twist) < 1e-12 {
            Self::IDENTITY
        } else {
            twist.normalize()
        }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }
}

impl Mul for Quat {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Self::from_array([
            self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
            self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
        ])
    }
}

impl Mul<Vec3> for Quat {
    type Output = Vec3;
    fn mul(self, v: Vec3) -> Vec3 {
        let u = Vec3::new(self.x, self.y, self.z);
        let t = u.cross(v) * 2.0;
        v + t * self.w + u.cross(t)
    }
}

/// A rigid transform: turn, then move.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pose {
    pub rotation: Quat,
    pub position: Vec3,
}

impl Pose {
    pub const IDENTITY: Self = Self {
        rotation: Quat::IDENTITY,
        position: Vec3::ZERO,
    };

    pub const fn new(rotation: Quat, position: Vec3) -> Self {
        Self { rotation, position }
    }

    pub fn transform_point(self, p: Vec3) -> Vec3 {
        self.rotation * p + self.position
    }

    pub fn inverse(self) -> Self {
        let rotation = self.rotation.inverse();
        Self::new(rotation, -(rotation * self.position))
    }
}

impl Mul for Pose {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Self::new(
            (self.rotation * o.rotation).normalize(),
            self.transform_point(o.position),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-5
    }

    #[test]
    fn a_quarter_turn_about_y_takes_forward_to_left() {
        // Bevy: rotation_y(+90 degrees) turns -z (forward) to -x (left).
        let q = Quat::from_rotation_y(FRAC_PI_2);
        assert!(close(q * Vec3::new(0.0, 0.0, -1.0), Vec3::new(-1.0, 0.0, 0.0)));
    }

    #[test]
    fn positive_pitch_lifts_forward() {
        let q = Quat::from_rotation_x(FRAC_PI_2);
        assert!(close(q * Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 1.0, 0.0)));
    }

    #[test]
    fn rotation_arc_carries_one_vector_onto_the_other() {
        for (a, b) in [
            (Vec3::X, Vec3::Y),
            (Vec3::new(0.3, -0.2, 0.9).normalize_or(Vec3::Z), Vec3::new(-0.5, 0.1, 0.2).normalize_or(Vec3::Z)),
            (Vec3::Z, -Vec3::Z),
        ] {
            assert!(close(Quat::from_rotation_arc(a, b) * a, b), "{a:?} -> {b:?}");
        }
    }

    #[test]
    fn pose_inverse_undoes_the_pose() {
        let p = Pose::new(Quat::from_euler_yxz(0.4, -0.3, 1.1), Vec3::new(1.0, 2.0, -3.0));
        let x = Vec3::new(0.2, -0.7, 0.5);
        assert!(close((p.inverse() * p).transform_point(x), x));
        assert!(close(p.inverse().transform_point(p.transform_point(x)), x));
    }

    #[test]
    fn slerp_ends_at_its_ends_and_stays_unit() {
        let a = Quat::from_rotation_z(0.2);
        let b = Quat::from_euler_yxz(1.0, 0.5, -0.3);
        assert!(a.slerp(b, 0.0).angle_to(a) < 1e-3);
        assert!(a.slerp(b, 1.0).angle_to(b) < 1e-3);
        let m = a.slerp(b, 0.37);
        assert!((m.dot(m) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn twist_is_the_turn_about_the_axis() {
        let q = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.3);
        let twist = q.twist_about(Vec3::Y);
        assert!((twist.angle() - 0.7).abs() < 0.05);
    }
}
