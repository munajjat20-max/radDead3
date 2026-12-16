//! Small 2D vector and angle helpers for the ground plane.
//!
//! The game world is 3D, but movement and zombie senses only care about the
//! ground. A [`Vec2`] `(x, y)` maps to world `(x, z)`.

use std::f32::consts::{PI, TAU};
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

/// A point or direction on the ground plane.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    /// Distance along the world x axis, in metres.
    pub x: f32,
    /// Distance along the world z axis, in metres.
    pub y: f32,
}

impl Vec2 {
    /// The origin.
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    /// Builds a vector from its two parts.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Length of the vector.
    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    /// Dot product with `other`.
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    /// Distance to `other`.
    pub fn distance(self, other: Self) -> f32 {
        (self - other).length()
    }

    /// Unit vector in the same direction, or zero when the length is tiny.
    pub fn normalized_or_zero(self) -> Self {
        let length = self.length();
        if length > 1e-6 {
            self * (1.0 / length)
        } else {
            Self::ZERO
        }
    }

    /// Shortens the vector to at most `max` long, keeping its direction.
    pub fn clamp_length_max(self, max: f32) -> Self {
        let length = self.length();
        if length > max && length > 1e-6 {
            self * (max / length)
        } else {
            self
        }
    }

    /// Moves toward `target` by at most `max_delta`, without overshooting.
    pub fn move_toward(self, target: Self, max_delta: f32) -> Self {
        let step = target - self;
        let length = step.length();
        if length <= max_delta || length < 1e-6 {
            target
        } else {
            self + step * (max_delta / length)
        }
    }
}

impl Add for Vec2 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl SubAssign for Vec2 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Neg for Vec2 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

/// Wraps an angle in radians into `-PI..PI`.
pub fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// Turns `current` toward `target` by at most `max_delta` radians, the short way round.
pub fn approach_angle(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = wrap_angle(target - current);
    if diff.abs() <= max_delta {
        target
    } else {
        current + diff.signum() * max_delta
    }
}

/// Direction a body faces for a given yaw. Yaw 0 faces `-y` (world "north", `-z`),
/// and a positive yaw turns left, matching a right-handed Y-up engine.
pub fn forward(yaw: f32) -> Vec2 {
    Vec2::new(-yaw.sin(), -yaw.cos())
}

/// Direction to the right of a body with the given yaw.
pub fn right(yaw: f32) -> Vec2 {
    Vec2::new(yaw.cos(), -yaw.sin())
}

/// The yaw that makes a body at `from` face `to`.
pub fn yaw_toward(from: Vec2, to: Vec2) -> f32 {
    let delta = to - from;
    (-delta.x).atan2(-delta.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_and_yaw_toward_agree() {
        for yaw in [-3.0, -1.2, 0.0, 0.7, 2.5] {
            let dir = forward(yaw);
            let back = yaw_toward(Vec2::ZERO, dir);
            assert!(
                wrap_angle(back - yaw).abs() < 1e-4,
                "yaw {yaw} came back as {back}"
            );
        }
    }

    #[test]
    fn yaw_zero_faces_negative_y_and_right_is_positive_x() {
        let dir = forward(0.0);
        assert!(
            dir.x.abs() < 1e-6 && (dir.y + 1.0).abs() < 1e-6,
            "forward {dir:?}"
        );
        let side = right(0.0);
        assert!(
            (side.x - 1.0).abs() < 1e-6 && side.y.abs() < 1e-6,
            "right {side:?}"
        );
    }

    #[test]
    fn approach_angle_takes_the_short_way_and_never_overshoots() {
        let turned = approach_angle(3.0, -3.0, 0.1);
        assert!(turned > 3.0, "should keep turning past PI, got {turned}");
        assert!((approach_angle(0.0, 0.05, 0.1) - 0.05).abs() < 1e-6);
    }

    #[test]
    fn move_toward_stops_on_target() {
        let target = Vec2::new(1.0, 0.0);
        assert_eq!(Vec2::ZERO.move_toward(target, 5.0), target);
        let part = Vec2::ZERO.move_toward(target, 0.25);
        assert!((part.x - 0.25).abs() < 1e-6);
    }
}
