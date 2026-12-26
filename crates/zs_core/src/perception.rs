//! What a zombie can see and hear.

use crate::arena::Arena;
use crate::math::{Vec2, wrap_angle, yaw_toward};
use crate::movement::Noise;

/// Awareness at which a zombie turns toward a disturbance.
pub const SUSPICIOUS: f32 = 0.3;
/// Awareness at which a zombie walks over to check.
pub const INVESTIGATE: f32 = 0.6;
/// Full awareness. A zombie that also sees its target gives chase.
pub const ALERT: f32 = 1.0;

/// How far and how wide a zombie sees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Senses {
    /// Furthest distance a zombie can see in metres.
    pub sight_range: f32,
    /// Half the width of the view cone, in radians.
    pub fov_half_angle: f32,
}

/// Whether a zombie at `eye` (standing at `eye_feet`), facing `yaw`, can see `target`
/// (standing at `target_feet`), blocked by walls and ceilings.
pub fn can_see_at(
    senses: &Senses,
    eye: Vec2,
    eye_feet: f32,
    yaw: f32,
    target: Vec2,
    target_feet: f32,
    arena: &Arena,
) -> bool {
    let dy = target_feet - eye_feet;
    let dist_3d = (eye.distance(target).powi(2) + dy * dy).sqrt();
    if dist_3d > senses.sight_range {
        return false;
    }
    let off_axis = wrap_angle(yaw_toward(eye, target) - yaw).abs();
    if off_axis > senses.fov_half_angle {
        return false;
    }
    arena.first_obstacle(eye, target, eye_feet + 1.5, target_feet + 1.5).is_none()
}

/// Whether a zombie at `eye`, facing `yaw`, can see `target` on the ground.
pub fn can_see(senses: &Senses, eye: Vec2, yaw: f32, target: Vec2, arena: &Arena) -> bool {
    can_see_at(
        senses,
        eye,
        arena.floor_at(eye),
        yaw,
        target,
        arena.floor_at(target),
        arena,
    )
}

/// How loud `noise` (at `noise_feet`) is to a listener at `listener` (`listener_feet`),
/// from 0 (silent) to 1 (right beside it), muffled by walls or ceilings between them.
pub fn heard_strength_at(
    noise: &Noise,
    noise_feet: f32,
    listener: Vec2,
    listener_feet: f32,
    arena: &Arena,
    wall_factor: f32,
) -> f32 {
    if noise.radius <= 0.0 {
        return 0.0;
    }
    let dy = noise_feet - listener_feet;
    let distance = (noise.position.distance(listener).powi(2) + dy * dy).sqrt();
    if distance >= noise.radius {
        return 0.0;
    }
    let strength = 1.0 - distance / noise.radius;
    if arena.first_obstacle(noise.position, listener, noise_feet + 1.0, listener_feet + 1.0).is_none() {
        strength
    } else {
        strength * wall_factor
    }
}

/// How loud `noise` is to a listener on the ground, from 0 to 1.
pub fn heard_strength(noise: &Noise, listener: Vec2, arena: &Arena, wall_factor: f32) -> f32 {
    heard_strength_at(
        noise,
        arena.floor_at(noise.position),
        listener,
        arena.floor_at(listener),
        arena,
        wall_factor,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SENSES: Senses = Senses {
        sight_range: 18.0,
        fov_half_angle: 1.0,
    };

    #[test]
    fn sees_straight_ahead_but_not_behind_or_out_of_range() {
        let arena = Arena::test_room();
        let eye = Vec2::new(0.0, 15.0);
        // Yaw 0 faces -y.
        assert!(can_see(&SENSES, eye, 0.0, Vec2::new(0.0, 8.0), &arena));
        assert!(
            !can_see(&SENSES, eye, 0.0, Vec2::new(0.0, 19.0), &arena),
            "behind"
        );
        assert!(
            !can_see(&SENSES, eye, 0.0, Vec2::new(-30.0, 15.0), &arena),
            "far away"
        );
    }

    #[test]
    fn a_tall_wall_hides_a_target_in_front() {
        let arena = Arena::test_room();
        let eye = Vec2::new(-10.0, 5.0);
        let target = Vec2::new(-10.0, -5.0);
        assert!(!can_see(&SENSES, eye, 0.0, target, &arena));
    }

    #[test]
    fn low_cover_does_not_hide_a_target() {
        let arena = Arena::test_room();
        // Facing west (yaw PI/2) across the 1.2 m cover box at x -6..-4.
        let sees = can_see(
            &SENSES,
            Vec2::new(-1.0, 7.0),
            std::f32::consts::FRAC_PI_2,
            Vec2::new(-8.0, 7.0),
            &arena,
        );
        assert!(sees);
    }

    #[test]
    fn noise_fades_with_distance_and_is_muffled_by_walls() {
        let arena = Arena::test_room();
        let noise = Noise {
            position: Vec2::new(0.0, 15.0),
            radius: 10.0,
        };
        let near = heard_strength(&noise, Vec2::new(0.0, 12.0), &arena, 0.5);
        let far = heard_strength(&noise, Vec2::new(0.0, 7.0), &arena, 0.5);
        assert!(near > far && far > 0.0, "near {near}, far {far}");
        assert!(
            heard_strength(&noise, Vec2::new(0.0, 4.0), &arena, 0.5).abs() < 1e-6,
            "out of radius"
        );

        let outside = Noise {
            position: Vec2::new(-10.0, 3.0),
            radius: 10.0,
        };
        let open = heard_strength(&outside, Vec2::new(-10.0, 6.0), &arena, 0.5);
        let walled = heard_strength(&outside, Vec2::new(-10.0, -3.0), &arena, 0.5);
        assert!(
            walled < open,
            "wall should muffle: open {open}, walled {walled}"
        );
    }
}
