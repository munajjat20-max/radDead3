//! The shared walk cycle (see [`crate::walk_table`]), played at any speed and stride size.

use crate::skeleton::BoneId;
use crate::walk_table::{SAMPLES, TRACKS, Track};

/// Metres the planted foot travels in one full cycle of the table at full stride.
pub const CYCLE_METRES: f32 = 1.88;
/// Share of the full stride the zombies use at most: the table is a long step, and walking
/// zombies take smaller ones.
pub const STRIDE_SHARE: f32 = 0.6;

/// Share of the stride a zombie takes when it barely moves: a shuffle, not a lunge.
const SHUFFLE_SHARE: f32 = 0.18;
/// How much the stride share grows for each m/s of walking speed.
const SHARE_PER_MS: f32 = 0.39;

/// The share of the full stride used at `speed` m/s: short shuffling steps when slow,
/// growing to [`STRIDE_SHARE`] at about 1.1 m/s and above. Without this a slow zombie
/// swings its legs as wide as a fast one and takes seconds over each step.
pub fn stride_share(speed: f32) -> f32 {
    (SHUFFLE_SHARE + SHARE_PER_MS * speed.max(0.0)).min(STRIDE_SHARE)
}

/// How fast the cycle runs, in cycles per second, for a zombie moving at `speed` m/s so
/// its planted foot keeps still on the ground.
pub fn cycles_per_second(speed: f32) -> f32 {
    speed.max(0.0) / (CYCLE_METRES * stride_share(speed))
}

fn track(bone: BoneId) -> Option<&'static Track> {
    TRACKS
        .iter()
        .find(|(joint, side, _)| *joint == bone.joint && *side == bone.side)
        .map(|(_, _, track)| track)
}

/// The turn of `bone` away from rest at `phase` (0 to 1 is one cycle, wrapping), as XYZ
/// Euler angles. `stride` scales the swing about the cycle's average: 0 is the average
/// stance, 1 is the full cycle. `None` for bones the cycle does not move.
pub fn walk_pose(phase: f32, stride: f32, bone: BoneId) -> Option<[f32; 3]> {
    let track = track(bone)?;
    let at = phase.rem_euclid(1.0) * SAMPLES as f32;
    let (a, b) = (at.floor() as usize % SAMPLES, (at.floor() as usize + 1) % SAMPLES);
    let t = at.fract();
    let mut mean = [0.0; 3];
    for sample in track {
        for (m, v) in mean.iter_mut().zip(sample) {
            *m += v / SAMPLES as f32;
        }
    }
    let mut out = [0.0; 3];
    for k in 0..3 {
        let now = track[a][k] + (track[b][k] - track[a][k]) * t;
        out[k] = mean[k] + (now - mean[k]) * stride;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::{Joint, Side};

    const THIGH_L: BoneId = BoneId {
        joint: Joint::Thigh,
        side: Side::Left,
    };

    #[test]
    fn the_cycle_wraps_without_a_jump() {
        for (joint, side, _) in TRACKS {
            let bone = BoneId { joint: *joint, side: *side };
            let end = walk_pose(0.9999, 1.0, bone).unwrap();
            let start = walk_pose(0.0, 1.0, bone).unwrap();
            for k in 0..3 {
                assert!((end[k] - start[k]).abs() < 0.1, "{joint:?} {side:?} axis {k}");
            }
        }
    }

    #[test]
    fn the_legs_swing_a_lot_at_full_stride_and_not_at_all_at_zero() {
        let swing = |stride: f32| {
            let angles: Vec<f32> = (0..SAMPLES)
                .map(|i| walk_pose(i as f32 / SAMPLES as f32, stride, THIGH_L).unwrap()[0])
                .collect();
            angles.iter().cloned().fold(f32::MIN, f32::max)
                - angles.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(swing(1.0) > 1.0, "thigh swings over 57 degrees: {}", swing(1.0));
        assert!(swing(0.0) < 1e-4);
        assert!((swing(0.5) - swing(1.0) / 2.0).abs() < 0.01);
    }

    #[test]
    fn the_feet_move_in_opposite_halves_of_the_cycle() {
        let right = BoneId { joint: Joint::Thigh, side: Side::Right };
        let l = walk_pose(0.25, 1.0, THIGH_L).unwrap()[0];
        let r = walk_pose(0.25, 1.0, right).unwrap()[0];
        let l2 = walk_pose(0.75, 1.0, THIGH_L).unwrap()[0];
        assert!((l - l2).abs() > 0.5, "left thigh moves between the halves");
        assert!((l - r).abs() > 0.2, "the legs are not in step");
    }

    #[test]
    fn a_faster_zombie_steps_faster() {
        assert!(cycles_per_second(1.4) > cycles_per_second(0.6) * 1.4);
        assert!(cycles_per_second(0.6) > cycles_per_second(0.3));
        assert_eq!(cycles_per_second(0.0), 0.0);
    }

    #[test]
    fn a_slow_zombie_shuffles_with_short_steps_and_never_stands_on_one_leg() {
        assert!(stride_share(0.3) < stride_share(1.1));
        assert!((stride_share(1.1) - STRIDE_SHARE).abs() < 1e-6);
        assert!((stride_share(3.0) - STRIDE_SHARE).abs() < 1e-6);
        // The planted foot still keeps still: ground speed = cycles x metres x share.
        for speed in [0.15, 0.3, 0.55, 1.1, 3.0] {
            let slide = cycles_per_second(speed) * CYCLE_METRES * stride_share(speed);
            assert!((slide - speed).abs() < 1e-4, "feet glide at {speed}: {slide}");
        }
        // A step (half a cycle) never takes longer than about a second and a half.
        assert!(0.5 / cycles_per_second(0.3) < 1.5);
    }

    #[test]
    fn the_hips_and_head_are_in_the_table_but_fingers_are_not() {
        assert!(walk_pose(0.0, 1.0, BoneId { joint: Joint::Hips, side: Side::Centre }).is_some());
        assert!(walk_pose(0.0, 1.0, BoneId { joint: Joint::Finger, side: Side::Left }).is_none());
    }
}
