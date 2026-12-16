//! Two-bone limb solver (shoulder, elbow, wrist) used to put the player's
//! hands on the weapon.
//!
//! Positions are plain `[f32; 3]` in whatever space the caller uses; the solver
//! only cares about distances, so it works in world or camera space alike.

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

fn normalize(a: V3) -> Option<V3> {
    let len = length(a);
    (len > 1e-6).then(|| scale(a, 1.0 / len))
}

/// Joint positions that put the wrist on a target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limb {
    /// Elbow position.
    pub elbow: V3,
    /// Wrist position. Equals the target unless it was out of reach.
    pub wrist: V3,
    /// How far the target was along the fully stretched arm; above 1.0 means
    /// the wrist stopped short of it.
    pub reach: f32,
}

/// Solves a shoulder/elbow/wrist chain.
///
/// `upper` and `lower` are the bone lengths. `pole` is the direction the elbow
/// should bend towards; it is made perpendicular to the shoulder-to-target line,
/// and a pole parallel to that line falls back to straight down (`-y`).
#[must_use]
pub fn solve_two_bone(shoulder: V3, target: V3, upper: f32, lower: f32, pole: V3) -> Limb {
    let to_target = sub(target, shoulder);
    let raw = length(to_target);
    let max = upper + lower;
    let min = (upper - lower).abs();
    let dist = raw.clamp(min.max(1e-4) + 1e-4, max - 1e-4);
    let dir = normalize(to_target).unwrap_or([0.0, 0.0, -1.0]);

    let along = (upper * upper - lower * lower + dist * dist) / (2.0 * dist);
    let height = (upper * upper - along * along).max(0.0).sqrt();

    let sideways = sub(pole, scale(dir, dot(pole, dir)));
    let bend = normalize(sideways)
        .or_else(|| normalize(sub([0.0, -1.0, 0.0], scale(dir, -dir[1]))))
        .unwrap_or([0.0, 0.0, 1.0]);

    Limb {
        elbow: add(add(shoulder, scale(dir, along)), scale(bend, height)),
        wrist: add(shoulder, scale(dir, dist)),
        reach: raw / max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist(a: V3, b: V3) -> f32 {
        length(sub(a, b))
    }

    #[test]
    fn bone_lengths_are_preserved() {
        let shoulder = [0.0, 0.0, 0.0];
        let limb = solve_two_bone(shoulder, [0.3, 0.1, -0.4], 0.3, 0.28, [0.0, -1.0, 0.0]);
        assert!((dist(shoulder, limb.elbow) - 0.3).abs() < 1e-4);
        assert!((dist(limb.elbow, limb.wrist) - 0.28).abs() < 1e-4);
    }

    #[test]
    fn reachable_target_is_hit_exactly() {
        let target = [0.2, -0.1, -0.35];
        let limb = solve_two_bone([0.0; 3], target, 0.3, 0.28, [0.0, -1.0, 0.0]);
        assert!(dist(limb.wrist, target) < 1e-4);
        assert!(limb.reach < 1.0);
    }

    #[test]
    fn far_target_stops_short_with_straight_arm() {
        let limb = solve_two_bone([0.0; 3], [0.0, 0.0, -2.0], 0.3, 0.3, [0.0, -1.0, 0.0]);
        assert!(limb.reach > 1.0);
        assert!((dist([0.0; 3], limb.wrist) - 0.6).abs() < 1e-2);
    }

    #[test]
    fn elbow_bends_towards_the_pole() {
        let limb = solve_two_bone([0.0; 3], [0.0, 0.0, -0.4], 0.3, 0.3, [0.0, -1.0, 0.0]);
        assert!(limb.elbow[1] < -0.05);
        let up = solve_two_bone([0.0; 3], [0.0, 0.0, -0.4], 0.3, 0.3, [0.0, 1.0, 0.0]);
        assert!(up.elbow[1] > 0.05);
    }

    #[test]
    fn pole_along_the_arm_does_not_produce_nan() {
        let limb = solve_two_bone([0.0; 3], [0.0, 0.0, -0.4], 0.3, 0.3, [0.0, 0.0, -1.0]);
        assert!(limb.elbow.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn target_on_the_shoulder_is_finite() {
        let limb = solve_two_bone([0.0; 3], [0.0; 3], 0.3, 0.3, [0.0, -1.0, 0.0]);
        assert!(
            limb.elbow
                .iter()
                .chain(limb.wrist.iter())
                .all(|v| v.is_finite())
        );
    }
}
