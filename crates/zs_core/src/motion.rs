//! How a zombie moves when it is not attacking: eight ways to idle, walk and run.
//!
//! The pack has a single walk clip. Each [`Motion`] here is laid over it as joint
//! turns (see [`crate::skeleton`]), and every zombie owns one of eight [`Style`]s
//! per motion, picked from its seed, so a crowd does not shuffle in step.
//!
//! Idle sways on a slow clock in seconds; walking and running follow the stride
//! cycle, in radians, so the arms stay in step with the legs.

use std::f32::consts::TAU;

use crate::skeleton::{BoneId, Joint, Side, limit, limp_side};
use crate::variation::Variant;
use crate::zombie::ZombieState;

/// How many styles each motion has.
pub const STYLES: usize = 8;
/// Idle sway speed, in radians per second.
const IDLE_RATE: f32 = TAU * 0.18;
/// Below this ground speed (m/s) a zombie counts as standing still.
const STILL_SPEED: f32 = 0.12;
/// Above this ground speed (m/s) a chasing zombie counts as running.
const RUN_SPEED: f32 = 1.2;

/// A kind of movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Standing about.
    Idle,
    /// Walking: roaming, investigating.
    Walk,
    /// Running at the player.
    Run,
}

impl Motion {
    /// Every motion.
    pub const ALL: [Self; 3] = [Self::Idle, Self::Walk, Self::Run];

    /// The motion a zombie in `state` moving at `speed` m/s is making.
    pub fn of(state: ZombieState, speed: f32) -> Self {
        if speed < STILL_SPEED {
            Self::Idle
        } else if state == ZombieState::Chase && speed >= RUN_SPEED {
            Self::Run
        } else {
            Self::Walk
        }
    }
}

/// The numbers that make one style. Angles are in radians.
#[derive(Debug, Clone, Copy)]
struct Style {
    /// Spine lean forward.
    lean: f32,
    /// Spine lean that comes and goes twice a stride.
    lurch: f32,
    /// Spine twist swing.
    twist: f32,
    /// Head nod down (negative looks up).
    head_pitch: f32,
    /// Head tilt to the side, with the zombie's own tilt on top.
    head_roll: f32,
    /// Head turn swing, left and right.
    head_turn: f32,
    /// Arms raised forward (1 = straight ahead).
    arm_up: f32,
    /// One arm raised further than the other, on the limping side.
    arm_asym: f32,
    /// Arms held away from the body.
    arm_out: f32,
    /// Elbows bent.
    elbow: f32,
    /// Arms swing against each other.
    arm_swing: f32,
    /// Hips rock side to side.
    hip_roll: f32,
    /// Knees bent further, on top of the clip.
    knee: f32,
    /// Trembling of the arms and head.
    tremor: f32,
}

impl Style {
    const ZERO: Self = Self {
        lean: 0.0,
        lurch: 0.0,
        twist: 0.0,
        head_pitch: 0.0,
        head_roll: 0.0,
        head_turn: 0.0,
        arm_up: 0.0,
        arm_asym: 0.0,
        arm_out: 0.0,
        elbow: 0.0,
        arm_swing: 0.0,
        hip_roll: 0.0,
        knee: 0.0,
        tremor: 0.0,
    };
}

/// Eight ways to stand about: slumped, swaying, looking around, twitching, reaching,
/// head lolling, arms hugged in, and staring up.
const IDLE: [Style; STYLES] = [
    Style { lean: 0.25, head_pitch: 0.3, arm_up: 0.12, hip_roll: 0.03, ..Style::ZERO },
    Style { hip_roll: 0.09, twist: 0.1, arm_swing: 0.08, ..Style::ZERO },
    Style { head_turn: 0.6, twist: 0.15, lean: 0.06, ..Style::ZERO },
    Style { tremor: 0.07, elbow: 0.5, arm_up: 0.2, head_roll: 0.05, ..Style::ZERO },
    Style { arm_up: 0.55, elbow: 0.45, lean: 0.1, hip_roll: 0.03, ..Style::ZERO },
    Style { head_roll: 0.45, head_pitch: -0.15, hip_roll: 0.04, lean: 0.08, ..Style::ZERO },
    Style { arm_up: 0.1, elbow: 1.0, lean: 0.15, head_pitch: 0.1, ..Style::ZERO },
    Style { head_pitch: -0.4, lean: -0.1, head_turn: 0.1, ..Style::ZERO },
];

/// Eight ways to walk: a classic shamble, dragging a leg, stiff arms, swinging arms,
/// lurching, hunched, one arm up, and a bobbing head.
const WALK: [Style; STYLES] = [
    Style { arm_up: 0.6, elbow: 0.2, lean: 0.12, arm_swing: 0.1, ..Style::ZERO },
    Style { lean: 0.2, arm_asym: 0.5, hip_roll: 0.1, knee: 0.1, arm_up: 0.25, ..Style::ZERO },
    Style { arm_up: 1.2, arm_swing: 0.05, lean: 0.08, ..Style::ZERO },
    Style { arm_swing: 0.5, head_pitch: 0.25, lean: 0.1, ..Style::ZERO },
    Style { hip_roll: 0.15, twist: 0.2, head_roll: 0.2, arm_up: 0.3, ..Style::ZERO },
    Style { lean: 0.45, head_pitch: -0.4, arm_up: 0.3, elbow: 0.2, ..Style::ZERO },
    Style { arm_asym: 1.0, arm_up: 0.2, twist: 0.12, lean: 0.12, ..Style::ZERO },
    Style { head_roll: 0.3, head_pitch: 0.15, head_turn: 0.25, arm_up: 0.45, ..Style::ZERO },
];

/// Eight ways to run: a lunging sprint, flailing, hunched charge, gallop, lurching,
/// arms swept back, a wide stance, and a hobbling run.
const RUN: [Style; STYLES] = [
    Style { lean: 0.5, arm_swing: 0.9, elbow: 0.9, head_pitch: -0.2, ..Style::ZERO },
    Style { arm_up: 0.9, arm_out: 0.5, arm_swing: 0.7, tremor: 0.05, head_roll: 0.2, ..Style::ZERO },
    Style { lean: 0.6, head_pitch: -0.5, arm_up: 0.8, elbow: 0.2, ..Style::ZERO },
    Style { twist: 0.25, hip_roll: 0.1, arm_swing: 0.6, arm_asym: 0.4, lean: 0.35, ..Style::ZERO },
    Style { lurch: 0.25, lean: 0.35, arm_up: 0.2, arm_swing: 0.3, ..Style::ZERO },
    Style { lean: 0.35, arm_up: -0.5, arm_swing: 0.2, head_pitch: -0.3, ..Style::ZERO },
    Style { arm_out: 0.8, arm_up: 0.3, head_roll: 0.25, hip_roll: 0.1, lean: 0.3, ..Style::ZERO },
    Style { hip_roll: 0.25, lean: 0.3, arm_swing: 0.4, knee: 0.15, head_roll: 0.15, ..Style::ZERO },
];

fn table(motion: Motion) -> &'static [Style; STYLES] {
    match motion {
        Motion::Idle => &IDLE,
        Motion::Walk => &WALK,
        Motion::Run => &RUN,
    }
}

/// Which of the [`STYLES`] this zombie uses for `motion`.
///
/// The same zombie always gets the same style, and its three motions are picked
/// separately, so a zombie that walks stiff-armed does not always idle the same way.
pub fn style_of(variant: &Variant, motion: Motion) -> usize {
    let salt = match motion {
        Motion::Idle => 0x1B87_3593,
        Motion::Walk => 0x85EB_CA6B,
        Motion::Run => 0xC2B2_AE35,
    };
    let mixed = (variant.attack_seed ^ salt).wrapping_mul(0x9E37_79B1);
    ((mixed >> 13) as usize) % STYLES
}

/// The turn, as `[pitch, yaw, roll]` in radians, that `motion` adds to a bone.
///
/// `cycle` is the stride in radians (one stride is a full turn) and `time` the
/// seconds the zombie has been about. Already inside the joint's loosened limit.
pub fn motion_offset(
    variant: &Variant,
    motion: Motion,
    cycle: f32,
    time: f32,
    bone: BoneId,
) -> [f32; 3] {
    let s = table(motion)[style_of(variant, motion)];
    // Idle follows its slow clock, the rest follow the stride.
    let phase = if motion == Motion::Idle {
        time * IDLE_RATE
    } else {
        cycle
    };
    let swing = phase.sin();
    let side = match bone.side {
        Side::Left => 1.0,
        Side::Right => -1.0,
        Side::Centre => 0.0,
    };
    let shake = (time * 23.0 + side * 1.7).sin() * (time * 7.3).cos() * s.tremor;
    let mut turn = [0.0_f32; 3];
    match bone.joint {
        Joint::Spine | Joint::Chest => {
            turn[0] = s.lean * 0.5 + s.lurch * (phase * 2.0).sin();
            turn[1] = s.twist * swing;
        }
        Joint::Neck | Joint::Head => {
            turn[0] = s.head_pitch * 0.5 + s.lean * 0.2 + shake;
            turn[1] = s.head_turn * 0.5 * (phase * 0.5).sin();
            turn[2] = s.head_roll * 0.5 * variant.head_tilt.signum() + shake;
        }
        Joint::Hips => turn[2] = s.hip_roll * swing,
        Joint::UpperArm => {
            let extra = if bone.side == limp_side(variant) {
                s.arm_asym
            } else {
                0.0
            };
            turn[0] = -(s.arm_up + extra) - s.arm_swing * side * swing + shake;
            turn[2] = side * s.arm_out + shake;
        }
        Joint::Forearm => turn[0] = -s.elbow - 0.3 * s.arm_swing * (1.0 + side * swing) + shake,
        Joint::Calf => turn[0] = s.knee,
        _ => {}
    }
    limit(bone).scaled(1.4).clamp(turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use crate::variation::Archetype;

    fn id(joint: Joint, side: Side) -> BoneId {
        BoneId { joint, side }
    }

    fn walker() -> Variant {
        Variant::roll(Archetype::Walker, &mut Rng::new(5))
    }

    const BONES: [Joint; 7] = [
        Joint::Spine,
        Joint::Head,
        Joint::Hips,
        Joint::UpperArm,
        Joint::Forearm,
        Joint::Calf,
        Joint::Neck,
    ];

    #[test]
    fn every_motion_has_eight_styles_and_each_gets_picked() {
        for motion in Motion::ALL {
            let mut seen = [false; STYLES];
            let mut variant = walker();
            for seed in 0..400u32 {
                variant.attack_seed = seed.wrapping_mul(2_654_435_761);
                seen[style_of(&variant, motion)] = true;
            }
            assert!(seen.iter().all(|&s| s), "{motion:?} misses a style: {seen:?}");
        }
    }

    #[test]
    fn a_zombie_keeps_its_style_but_its_motions_are_picked_apart() {
        let variant = walker();
        assert_eq!(
            style_of(&variant, Motion::Walk),
            style_of(&variant, Motion::Walk)
        );
        let mut different = 0;
        let mut v = variant;
        for seed in 0..200u32 {
            v.attack_seed = seed.wrapping_mul(40_503);
            if style_of(&v, Motion::Idle) != style_of(&v, Motion::Walk) {
                different += 1;
            }
        }
        assert!(different > 100, "idle and walk styles move together");
    }

    /// How far a style moves the whole body over a few strides.
    fn travel(variant: &Variant, motion: Motion) -> f32 {
        let mut total = 0.0;
        for step in 0..120 {
            let t = step as f32 * 0.1;
            for joint in BONES {
                for side in [Side::Left, Side::Right, Side::Centre] {
                    let turn = motion_offset(variant, motion, t * 2.5, t, id(joint, side));
                    total += turn.iter().map(|a| a.abs()).sum::<f32>();
                }
            }
        }
        total
    }

    #[test]
    fn the_eight_styles_of_a_motion_are_different_poses() {
        for motion in Motion::ALL {
            let mut shown = walker();
            let mut totals = Vec::new();
            for index in 0..STYLES {
                let seed = (0..5000u32)
                    .find(|&seed| {
                        shown.attack_seed = seed;
                        style_of(&shown, motion) == index
                    })
                    .expect("style is never picked");
                shown.attack_seed = seed;
                totals.push(travel(&shown, motion));
            }
            for (i, a) in totals.iter().enumerate() {
                assert!(*a > 1.0, "{motion:?} style {i} barely moves");
                for b in &totals[i + 1..] {
                    assert!((a - b).abs() > 1e-3, "{motion:?} has two identical styles");
                }
            }
        }
    }

    #[test]
    fn running_leans_further_forward_than_walking_and_idling() {
        let mut variant = walker();
        let mean = |motion: Motion, variant: &Variant| {
            (0..STYLES)
                .map(|style| {
                    let mut v = *variant;
                    v.attack_seed = (0..5000u32)
                        .find(|&seed| {
                            v.attack_seed = seed;
                            style_of(&v, motion) == style
                        })
                        .unwrap_or(0);
                    motion_offset(&v, motion, 0.0, 0.0, id(Joint::Spine, Side::Centre))[0]
                })
                .sum::<f32>()
                / STYLES as f32
        };
        variant.head_tilt = 0.1;
        assert!(mean(Motion::Run, &variant) > mean(Motion::Walk, &variant));
        assert!(mean(Motion::Walk, &variant) > mean(Motion::Idle, &variant));
    }

    #[test]
    fn nothing_asks_a_joint_for_more_than_it_can_give() {
        let mut rng = Rng::new(77);
        for _ in 0..60 {
            let variant = Variant::roll_any(&mut rng);
            for motion in Motion::ALL {
                for step in 0..40 {
                    let t = step as f32 * 0.37;
                    for joint in BONES {
                        for side in [Side::Left, Side::Right, Side::Centre] {
                            let bone = id(joint, side);
                            let turn = motion_offset(&variant, motion, t * 2.0, t, bone);
                            assert!(limit(bone).scaled(1.4).allows(turn));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_motion_follows_the_speed_and_the_state() {
        assert_eq!(Motion::of(ZombieState::Idle, 0.0), Motion::Idle);
        assert_eq!(Motion::of(ZombieState::Idle, 0.6), Motion::Walk);
        assert_eq!(Motion::of(ZombieState::Investigate, 1.0), Motion::Walk);
        assert_eq!(Motion::of(ZombieState::Chase, 2.0), Motion::Run);
        assert_eq!(Motion::of(ZombieState::Chase, 0.0), Motion::Idle);
    }
}
