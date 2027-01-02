//! How a zombie moves when it is not attacking: eight ways to idle, walk and run.
//!
//! The pack has a single walk clip. Each [`Motion`] here is laid over it as joint
//! turns (see [`crate::skeleton`]), and every zombie owns one of eight [`Style`]s
//! per motion, picked from its seed, so a crowd does not shuffle in step.
//!
//! Idle sways on a slow clock in seconds; walking and running follow the stride
//! cycle, in radians, so the arms stay in step with the legs.

use std::f32::consts::{PI, TAU};

use crate::skeleton::{BoneId, Joint, Side, limit, limp_side};
use crate::math::{Vec2, wrap_angle};
use crate::variation::{Archetype, Carriage, Variant};
use crate::walk::{cycles_per_second, stride_share, walk_pose};
use crate::zombie::ZombieState;

/// How many styles each motion has (8 original + 10 added for Walk, Run, and Idle).
pub const STYLES: usize = 18;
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

    fn plus(self, o: Self) -> Self {
        Self {
            lean: self.lean + o.lean,
            lurch: self.lurch + o.lurch,
            twist: self.twist + o.twist,
            head_pitch: self.head_pitch + o.head_pitch,
            head_roll: self.head_roll + o.head_roll,
            head_turn: self.head_turn + o.head_turn,
            arm_up: self.arm_up + o.arm_up,
            arm_asym: self.arm_asym + o.arm_asym,
            arm_out: self.arm_out + o.arm_out,
            elbow: self.elbow + o.elbow,
            arm_swing: self.arm_swing + o.arm_swing,
            hip_roll: self.hip_roll + o.hip_roll,
            knee: self.knee + o.knee,
            tremor: self.tremor + o.tremor,
        }
    }
}

/// What a kind adds to whichever style it moves in, so it can be told by its walk.
fn kind_style(kind: Archetype, motion: Motion) -> Style {
    match (kind, motion) {
        // Heavy: arms held off a thick body, shoulders and hips rolling with every step.
        (Archetype::Brute, Motion::Idle) => Style { arm_out: 0.2, lean: 0.06, ..Style::ZERO },
        (Archetype::Brute, _) => Style { arm_out: 0.25, twist: 0.12, hip_roll: 0.06, lurch: 0.04, ..Style::ZERO },
        // On its toes and pitched forward, even at a walk.
        (Archetype::Sprinter, Motion::Idle) => Style { lean: 0.08, tremor: 0.02, ..Style::ZERO },
        (Archetype::Sprinter, Motion::Walk) => Style { lean: 0.10, head_pitch: -0.10, ..Style::ZERO },
        (Archetype::Sprinter, Motion::Run) => Style { lean: 0.14, head_pitch: -0.15, arm_swing: 0.2, ..Style::ZERO },
        // Heaves itself over the bad leg.
        (Archetype::Limper, Motion::Walk | Motion::Run) => Style { lurch: 0.06, hip_roll: 0.06, arm_asym: 0.2, ..Style::ZERO },
        // Stalker: low predatory crouch-lean.
        (Archetype::Stalker, _) => Style { lean: 0.16, knee: 0.14, arm_up: 0.22, head_pitch: -0.12, ..Style::ZERO },
        // Spitter: hunched twitchy posture.
        (Archetype::Spitter, _) => Style { lean: 0.14, tremor: 0.05, head_roll: 0.18, elbow: 0.35, ..Style::ZERO },
        // Hazmat: stiff heavy biohazard suit stride.
        (Archetype::Hazmat, _) => Style { arm_out: 0.18, hip_roll: 0.05, lean: 0.08, ..Style::ZERO },
        // Spider: low skittering four-point crouch.
        (Archetype::Spider, _) => Style { lean: 0.24, knee: 0.22, arm_up: 0.45, arm_out: 0.35, head_pitch: -0.18, ..Style::ZERO },
        // Knuckle: ape-like forward slump with heavy wide-sweeping arms.
        (Archetype::Knuckle, Motion::Idle) => Style { lean: 0.22, arm_out: 0.28, hip_roll: 0.06, ..Style::ZERO },
        (Archetype::Knuckle, _) => Style { lean: 0.26, arm_up: 0.35, arm_out: 0.30, lurch: 0.08, hip_roll: 0.09, twist: 0.14, ..Style::ZERO },
        // Leaper: coiled knees ready to spring forward.
        (Archetype::Leaper, Motion::Idle) => Style { lean: 0.18, knee: 0.20, head_pitch: -0.14, tremor: 0.03, ..Style::ZERO },
        (Archetype::Leaper, _) => Style { lean: 0.20, knee: 0.18, arm_swing: 0.30, head_pitch: -0.16, ..Style::ZERO },
        // Juggernaut: armored hulking stance with wide shoulders and steady roll.
        (Archetype::Juggernaut, Motion::Idle) => Style { arm_out: 0.28, lean: 0.05, ..Style::ZERO },
        (Archetype::Juggernaut, _) => Style { arm_out: 0.32, twist: 0.10, hip_roll: 0.08, lurch: 0.05, ..Style::ZERO },
        // Cinder: erratic, trembling burn-wracked gait.
        (Archetype::Cinder, _) => Style { tremor: 0.08, lean: 0.14, head_roll: 0.12, arm_asym: 0.22, ..Style::ZERO },
        // Maw: head-forward predator searching with split jaws.
        (Archetype::Maw, _) => Style { lean: 0.16, head_pitch: -0.10, head_turn: 0.22, arm_up: 0.28, tremor: 0.04, ..Style::ZERO },
        _ => Style::ZERO,
    }
}

/// A listener holds its head cocked to one side, then snaps it over to the other: from -1 to 1.
fn cocked(time: f32) -> f32 {
    ((time * 0.75).sin() * 5.0).clamp(-1.0, 1.0)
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
    Style { head_pitch: -0.18, lean: 0.02, head_turn: 0.1, ..Style::ZERO },
    // +10 added idle styles
    Style { lean: 0.16, head_pitch: 0.16, tremor: 0.04, arm_out: 0.18, ..Style::ZERO },
    Style { lean: 0.12, twist: 0.22, head_roll: -0.28, elbow: 0.35, ..Style::ZERO },
    Style { lean: 0.16, arm_asym: 0.45, arm_up: 0.25, hip_roll: 0.06, ..Style::ZERO },
    Style { lean: 0.04, head_turn: 0.42, head_pitch: -0.12, tremor: 0.03, ..Style::ZERO },
    Style { lean: 0.16, elbow: 0.65, arm_up: 0.30, lurch: 0.03, ..Style::ZERO },
    Style { lean: 0.14, hip_roll: 0.12, arm_swing: 0.12, head_roll: 0.22, ..Style::ZERO },
    Style { lean: 0.16, knee: 0.12, arm_out: 0.25, head_pitch: 0.14, ..Style::ZERO },
    Style { lean: 0.08, arm_up: 0.42, tremor: 0.06, twist: 0.10, ..Style::ZERO },
    Style { lean: 0.18, head_pitch: -0.12, elbow: 0.40, hip_roll: 0.04, ..Style::ZERO },
    Style { lean: 0.14, arm_asym: 0.30, head_turn: 0.35, knee: 0.08, ..Style::ZERO },
];

/// Eighteen ways to walk (8 original + 10 added: staggering, stiff-shoulder, creeping,
/// head-low stalk, broken-arm drag, wide swagger, twitching march, heavy stomp, swaying, hunched).
const WALK: [Style; STYLES] = [
    Style { arm_up: 0.6, elbow: 0.2, lean: 0.12, arm_swing: 0.1, ..Style::ZERO },
    Style { lean: 0.16, arm_asym: 0.5, hip_roll: 0.1, knee: 0.1, arm_up: 0.25, ..Style::ZERO },
    Style { arm_up: 1.2, arm_swing: 0.05, lean: 0.08, ..Style::ZERO },
    Style { arm_swing: 0.5, head_pitch: 0.22, lean: 0.1, ..Style::ZERO },
    Style { hip_roll: 0.15, twist: 0.2, head_roll: 0.2, arm_up: 0.3, ..Style::ZERO },
    Style { lean: 0.20, head_pitch: -0.16, arm_up: 0.3, elbow: 0.2, ..Style::ZERO },
    Style { arm_asym: 1.0, arm_up: 0.2, twist: 0.12, lean: 0.12, ..Style::ZERO },
    Style { head_roll: 0.3, head_pitch: 0.15, head_turn: 0.25, arm_up: 0.45, ..Style::ZERO },
    // +10 new walking styles
    Style { lean: 0.16, lurch: 0.08, hip_roll: 0.16, arm_up: 0.35, ..Style::ZERO },
    Style { lean: 0.08, arm_out: 0.28, elbow: 0.40, twist: 0.16, ..Style::ZERO },
    Style { lean: 0.18, knee: 0.16, arm_up: 0.48, head_pitch: -0.12, ..Style::ZERO },
    Style { lean: 0.14, head_pitch: 0.24, arm_swing: 0.35, tremor: 0.04, ..Style::ZERO },
    Style { lean: 0.16, arm_asym: 0.45, elbow: 0.45, hip_roll: 0.14, ..Style::ZERO },
    Style { lean: 0.10, arm_out: 0.36, hip_roll: 0.16, head_roll: -0.22, ..Style::ZERO },
    Style { lean: 0.15, tremor: 0.06, arm_up: 0.55, elbow: 0.30, ..Style::ZERO },
    Style { lean: 0.16, lurch: 0.08, knee: 0.14, arm_swing: 0.22, ..Style::ZERO },
    Style { lean: 0.14, twist: 0.24, head_turn: 0.28, arm_swing: 0.40, ..Style::ZERO },
    Style { lean: 0.18, elbow: 0.55, arm_up: 0.40, head_roll: 0.24, ..Style::ZERO },
];

/// Eighteen ways to run (8 original + 10 added: feral lunge, low predator, frantic flail,
/// crooked charge, head-down bull, wide clawing, twitch-sprint, bounding lurch, asymmetric dash, heavy rush).
const RUN: [Style; STYLES] = [
    Style { lean: 0.22, arm_swing: 0.9, elbow: 0.9, head_pitch: -0.12, ..Style::ZERO },
    Style { arm_up: 0.9, arm_out: 0.5, arm_swing: 0.7, tremor: 0.05, head_roll: 0.2, ..Style::ZERO },
    Style { lean: 0.24, head_pitch: -0.18, arm_up: 0.8, elbow: 0.2, ..Style::ZERO },
    Style { twist: 0.25, hip_roll: 0.1, arm_swing: 0.6, arm_asym: 0.4, lean: 0.18, ..Style::ZERO },
    Style { lurch: 0.11, lean: 0.18, arm_up: 0.2, arm_swing: 0.3, ..Style::ZERO },
    Style { lean: 0.18, arm_up: -0.15, arm_swing: 0.2, head_pitch: -0.12, ..Style::ZERO },
    Style { arm_out: 0.8, arm_up: 0.3, head_roll: 0.25, hip_roll: 0.1, lean: 0.16, ..Style::ZERO },
    Style { hip_roll: 0.25, lean: 0.16, arm_swing: 0.4, knee: 0.15, head_roll: 0.15, ..Style::ZERO },
    // +10 new running styles
    Style { lean: 0.22, arm_up: 0.75, elbow: 0.35, lurch: 0.08, ..Style::ZERO },
    Style { lean: 0.24, knee: 0.18, arm_swing: 0.75, head_pitch: -0.16, ..Style::ZERO },
    Style { lean: 0.16, arm_out: 0.55, arm_swing: 0.75, tremor: 0.06, ..Style::ZERO },
    Style { lean: 0.20, twist: 0.28, head_roll: -0.24, arm_asym: 0.50, ..Style::ZERO },
    Style { lean: 0.22, head_pitch: 0.12, elbow: 0.70, arm_swing: 0.65, ..Style::ZERO },
    Style { lean: 0.18, arm_up: 0.65, arm_out: 0.48, elbow: 0.45, ..Style::ZERO },
    Style { lean: 0.20, tremor: 0.07, arm_swing: 0.72, head_turn: 0.20, ..Style::ZERO },
    Style { lean: 0.18, lurch: 0.11, hip_roll: 0.16, arm_swing: 0.52, ..Style::ZERO },
    Style { lean: 0.20, arm_asym: 0.55, twist: 0.20, knee: 0.12, ..Style::ZERO },
    Style { lean: 0.20, hip_roll: 0.20, arm_out: 0.42, elbow: 0.75, ..Style::ZERO },
];

const UPRIGHT_IDLE: [Style; STYLES] = [
    Style { lean: 0.01, head_pitch: 0.02, hip_roll: 0.03, elbow: 0.14, arm_up: 0.02, ..Style::ZERO },
    Style { lean: 0.0, hip_roll: 0.07, twist: 0.08, arm_swing: 0.06, elbow: 0.10, ..Style::ZERO },
    Style { lean: 0.02, head_turn: 0.45, twist: 0.10, elbow: 0.18, ..Style::ZERO },
    Style { lean: -0.01, tremor: 0.03, elbow: 0.28, arm_up: 0.08, head_roll: 0.08, ..Style::ZERO },
    Style { lean: 0.03, arm_up: 0.14, elbow: 0.24, hip_roll: 0.02, head_pitch: -0.02, ..Style::ZERO },
    Style { lean: 0.01, head_roll: 0.25, head_pitch: -0.03, hip_roll: 0.04, elbow: 0.16, ..Style::ZERO },
    Style { lean: 0.02, arm_up: 0.06, elbow: 0.30, head_pitch: 0.01, ..Style::ZERO },
    Style { lean: -0.02, head_pitch: -0.05, head_turn: 0.18, elbow: 0.12, arm_up: -0.04, ..Style::ZERO },
    // +10 added upright idle styles
    Style { lean: 0.02, head_turn: 0.32, hip_roll: 0.05, elbow: 0.20, ..Style::ZERO },
    Style { lean: 0.0, head_roll: -0.18, arm_up: 0.06, tremor: 0.02, ..Style::ZERO },
    Style { lean: 0.03, twist: 0.12, elbow: 0.26, arm_asym: 0.14, ..Style::ZERO },
    Style { lean: 0.01, head_pitch: 0.08, arm_out: 0.10, elbow: 0.16, ..Style::ZERO },
    Style { lean: -0.01, hip_roll: 0.06, head_turn: 0.24, arm_up: 0.04, ..Style::ZERO },
    Style { lean: 0.02, elbow: 0.34, tremor: 0.03, head_roll: 0.12, ..Style::ZERO },
    Style { lean: 0.01, arm_swing: 0.08, twist: 0.09, head_pitch: -0.04, ..Style::ZERO },
    Style { lean: 0.03, arm_up: 0.12, head_roll: -0.14, hip_roll: 0.04, ..Style::ZERO },
    Style { lean: 0.0, head_turn: 0.38, elbow: 0.22, knee: 0.04, ..Style::ZERO },
    Style { lean: 0.02, arm_out: 0.12, elbow: 0.18, head_pitch: 0.03, ..Style::ZERO },
];

const UPRIGHT_WALK: [Style; STYLES] = [
    Style { lean: 0.02, arm_swing: 0.48, elbow: 0.22, twist: 0.10, hip_roll: 0.05, ..Style::ZERO },
    Style { lean: 0.01, arm_asym: 0.22, hip_roll: 0.09, twist: 0.12, arm_swing: 0.36, knee: 0.05, ..Style::ZERO },
    Style { lean: 0.0, arm_swing: 0.62, elbow: 0.30, twist: 0.14, head_pitch: -0.02, ..Style::ZERO },
    Style { lean: 0.03, arm_swing: 0.42, elbow: 0.18, head_turn: 0.20, hip_roll: 0.06, ..Style::ZERO },
    Style { lean: 0.01, hip_roll: 0.10, twist: 0.18, arm_swing: 0.50, head_roll: 0.10, ..Style::ZERO },
    Style { lean: 0.02, arm_swing: 0.38, elbow: 0.14, head_pitch: 0.02, arm_up: 0.08, ..Style::ZERO },
    Style { lean: 0.0, arm_asym: 0.30, arm_swing: 0.44, twist: 0.14, head_roll: 0.08, ..Style::ZERO },
    Style { lean: 0.02, arm_swing: 0.54, elbow: 0.26, head_turn: 0.16, head_pitch: -0.01, hip_roll: 0.04, ..Style::ZERO },
    // +10 new upright walking styles
    Style { lean: 0.03, arm_swing: 0.58, elbow: 0.32, hip_roll: 0.07, ..Style::ZERO },
    Style { lean: 0.01, arm_swing: 0.34, arm_out: 0.14, twist: 0.15, ..Style::ZERO },
    Style { lean: 0.04, arm_swing: 0.46, knee: 0.08, head_pitch: 0.05, ..Style::ZERO },
    Style { lean: 0.0, arm_swing: 0.52, head_roll: -0.12, twist: 0.16, ..Style::ZERO },
    Style { lean: 0.02, arm_asym: 0.38, elbow: 0.28, hip_roll: 0.08, ..Style::ZERO },
    Style { lean: 0.03, arm_swing: 0.40, head_turn: 0.26, elbow: 0.20, ..Style::ZERO },
    Style { lean: 0.01, arm_swing: 0.64, elbow: 0.34, lurch: 0.04, ..Style::ZERO },
    Style { lean: 0.02, arm_up: 0.14, arm_swing: 0.36, tremor: 0.02, ..Style::ZERO },
    Style { lean: 0.04, hip_roll: 0.11, twist: 0.20, arm_swing: 0.48, ..Style::ZERO },
    Style { lean: 0.01, arm_swing: 0.50, elbow: 0.16, head_roll: 0.14, ..Style::ZERO },
];

const UPRIGHT_RUN: [Style; STYLES] = [
    Style { lean: 0.12, arm_swing: 0.95, elbow: 0.95, twist: 0.16, head_pitch: -0.06, ..Style::ZERO },
    Style { lean: 0.08, arm_swing: 0.78, elbow: 0.70, arm_out: 0.30, twist: 0.18, ..Style::ZERO },
    Style { lean: 0.14, arm_swing: 0.85, elbow: 0.88, twist: 0.14, head_pitch: -0.10, ..Style::ZERO },
    Style { lean: 0.10, arm_swing: 0.90, elbow: 0.80, twist: 0.22, hip_roll: 0.08, arm_asym: 0.18, ..Style::ZERO },
    Style { lean: 0.06, arm_swing: 0.90, elbow: 0.95, twist: 0.16, lurch: 0.06, ..Style::ZERO },
    Style { lean: 0.08, arm_swing: 0.68, elbow: 0.60, head_pitch: -0.05, hip_roll: 0.05, ..Style::ZERO },
    Style { lean: 0.11, arm_swing: 0.74, elbow: 0.72, arm_out: 0.40, hip_roll: 0.09, ..Style::ZERO },
    Style { lean: 0.10, arm_swing: 0.82, elbow: 0.84, twist: 0.15, knee: 0.08, head_roll: 0.08, ..Style::ZERO },
    // +10 new upright running styles
    Style { lean: 0.14, arm_swing: 0.82, elbow: 0.84, twist: 0.20, ..Style::ZERO },
    Style { lean: 0.09, arm_swing: 0.76, arm_out: 0.26, head_pitch: -0.08, ..Style::ZERO },
    Style { lean: 0.13, arm_swing: 0.80, elbow: 0.76, lurch: 0.08, ..Style::ZERO },
    Style { lean: 0.07, arm_swing: 0.74, hip_roll: 0.10, arm_asym: 0.22, ..Style::ZERO },
    Style { lean: 0.15, arm_swing: 0.82, elbow: 0.88, knee: 0.10, ..Style::ZERO },
    Style { lean: 0.11, arm_swing: 0.78, twist: 0.22, head_roll: -0.10, ..Style::ZERO },
    Style { lean: 0.08, arm_swing: 0.70, elbow: 0.66, tremor: 0.03, ..Style::ZERO },
    Style { lean: 0.13, arm_swing: 0.82, arm_out: 0.30, elbow: 0.80, ..Style::ZERO },
    Style { lean: 0.10, arm_swing: 0.78, hip_roll: 0.12, head_turn: 0.12, ..Style::ZERO },
    Style { lean: 0.12, arm_swing: 0.80, elbow: 0.78, lurch: 0.05, ..Style::ZERO },
];

fn table(motion: Motion, carriage: Carriage) -> &'static [Style; STYLES] {
    match (carriage, motion) {
        (Carriage::Hunched, Motion::Idle) => &IDLE,
        (Carriage::Hunched, Motion::Walk) => &WALK,
        (Carriage::Hunched, Motion::Run) => &RUN,
        (Carriage::Upright, Motion::Idle) => &UPRIGHT_IDLE,
        (Carriage::Upright, Motion::Walk) => &UPRIGHT_WALK,
        (Carriage::Upright, Motion::Run) => &UPRIGHT_RUN,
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
    let mut kind = kind_style(variant.archetype, motion);
    if variant.carriage == Carriage::Upright {
        kind.lean *= 0.25;
        kind.lurch *= 0.25;
        kind.head_pitch *= 0.25;
    }
    let s = table(motion, variant.carriage)[style_of(variant, motion)].plus(kind);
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
            if variant.archetype == Archetype::Listener {
                let how = if motion == Motion::Run { 0.4 } else { 1.0 };
                turn[1] += 0.18 * how * cocked(time);
                turn[2] += 0.2 * how * cocked(time);
            }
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
        Joint::Hand => turn[0] = -0.25 * s.arm_swing * side * (phase - 0.4).sin(),
        Joint::Calf => turn[0] = s.knee,
        _ => {}
    }
    limit(bone).scaled(1.4).clamp(turn)
}

/// How fast one motion fades into the next, per second.
const FADE_RATE: f32 = 7.0;
/// How fast the size of the stride follows the speed, per second.
const STRIDE_RATE: f32 = 8.0;
/// How fast the hips go over to where a walk carries them, per second. The pace itself is there within a frame or two.
const CARRY_RATE: f32 = 5.0;
/// How far from the middle of the body the feet stand, in metres: turning on the spot moves
/// them round this circle, so it takes steps.
const FOOT_CIRCLE: f32 = 0.22;
/// Ground speed at which the legs have fully left their standing pose for the stride, in m/s.
const FULL_STRIDE_SPEED: f32 = 0.15;

/// What one zombie's body is doing: where it is in its stride and how much of each motion shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionMix {
    /// The stride in radians, one turn per cycle of the walk.
    pub cycle: f32,
    /// Seconds about, for the slow idle sway.
    time: f32,
    /// How much of each of [`Motion::ALL`] shows; they add up to 1.
    weights: [f32; 3],
    /// How fast the feet move over the ground, eased, in m/s at scale 1.
    pace: f32,
    /// How far the hips have gone over to their walking place, from 0 to 1.
    carried: f32,
    yaw: f32,
    turning: f32,
    /// How fast it turns, left positive, eased a little for the chest and more for the head.
    turn_lag: [f32; 2],
    /// Speed ahead last frame.
    ahead: f32,
    /// How far hips, spine, arms and head are thrown forward by the body stopping or setting
    /// off, and how fast that changes.
    sway: [(f32, f32); 4],
    /// How much it hurries its step to walk out of step with a neighbour ([`out_of_step`]), eased.
    nudge: f32,
}

/// Two strides within this share of a cycle of each other are about to look in step.
const IN_STEP: f32 = 0.1;
/// Zombies further apart than this are not seen side by side, in metres.
const SIDE_BY_SIDE: f32 = 12.0;
/// How much one hurries, or dawdles, to get out of step with one other, and with any number.
const HURRY: (f32, f32) = (0.5, 0.3);

/// How much each of a group of walkers, given where it is, its stride in radians and its
/// [`MotionMix::tempo`], should hurry (above 0) or dawdle to get out of step with those near it.
/// The quicker of two goes on past the other, so no pair hangs together.
pub fn out_of_step(group: &[(Vec2, f32, f32)]) -> Vec<f32> {
    let mut hurry = vec![0.0_f32; group.len()];
    for (i, a) in group.iter().enumerate() {
        for (j, b) in group.iter().enumerate().skip(i + 1) {
            let apart = (a.1 - b.1 + PI).rem_euclid(TAU) - PI;
            if apart.abs() < IN_STEP * TAU && a.0.distance(b.0) < SIDE_BY_SIDE {
                // The nearer in step, the more it matters.
                let much = HURRY.0 * (1.0 - apart.abs() / (IN_STEP * TAU));
                let way = if a.2 > b.2 { much } else { -much };
                hurry[i] += way;
                hurry[j] -= way;
            }
        }
    }
    hurry.into_iter().map(|h| h.clamp(-HURRY.1, HURRY.1)).collect()
}

/// Stiffness (radians per second) of the springs in [`MotionMix::sway`]: the hips answer first
/// and the head settles last.
const SWAY_RATES: [f32; 4] = [11.0, 8.0, 6.0, 4.5];
/// Damping of those springs, where 1 would not swing past.
const SWAY_DAMPING: f32 = 0.45;
/// Radians per second each spring is kicked by, for 1 m/s of change of speed.
const SWAY_KICKS: [f32; 4] = [0.35, 0.55, 1.1, 0.6];

impl MotionMix {
    /// A zombie standing at `yaw`, somewhere of its own in the stride and in the idle sway, so
    /// a crowd that sets off together does not march in step.
    pub fn new(variant: &Variant, yaw: f32) -> Self {
        Self {
            cycle: variant.phase.fract() * TAU,
            time: variant.phase.fract() * 60.0,
            weights: [1.0, 0.0, 0.0],
            pace: 0.0,
            carried: 0.0,
            yaw,
            turning: 0.0,
            turn_lag: [0.0; 2],
            ahead: 0.0,
            sway: [(0.0, 0.0); 4],
            nudge: 0.0,
        }
    }

    /// Moves on by `dt` seconds. `ahead` and `speed` are the ground speed along the way it
    /// faces and in all, in m/s.
    pub fn update(&mut self, variant: &Variant, state: ZombieState, (ahead, speed): (f32, f32), yaw: f32, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        let target = Motion::of(state, speed);
        for (weight, motion) in self.weights.iter_mut().zip(Motion::ALL) {
            let goal = if motion == target { 1.0 } else { 0.0 };
            *weight += (goal - *weight) * ease(FADE_RATE);
        }
        self.time = (self.time + dt) % 3600.0;
        let turning = (wrap_angle(yaw - self.yaw) / dt).clamp(-4.0, 4.0);
        let turn = turning.abs();
        self.yaw = yaw;
        for (lag, rate) in self.turn_lag.iter_mut().zip([7.0, 3.5]) {
            *lag += (turning - *lag) * ease(rate);
        }
        // A heavy body is slower to be thrown and slower to come back.
        let heavy = variant.mass.clamp(0.7, 2.5).powf(0.25);
        let change = (ahead - self.ahead).clamp(-2.5, 2.5);
        self.ahead = ahead;
        for ((at, speed), (rate, kick)) in self.sway.iter_mut().zip(SWAY_RATES.into_iter().zip(SWAY_KICKS)) {
            let rate = rate / heavy;
            *speed -= kick * change / heavy;
            *speed += (-rate * rate * *at - 2.0 * SWAY_DAMPING * rate * *speed) * dt;
            *at += *speed * dt;
        }
        self.turning += (turn.min(4.0) - self.turning) * ease(STRIDE_RATE);
        // A bigger body covers more ground with the same turn of its legs.
        let over_ground = speed.hypot(self.turning * FOOT_CIRCLE) / variant.scale.max(0.1);
        self.pace += (over_ground - self.pace) * ease(STRIDE_RATE);
        let walking = (self.pace / FULL_STRIDE_SPEED).min(1.0);
        self.carried += (walking - self.carried).clamp(-CARRY_RATE * dt, CARRY_RATE * dt);
        // The stride's size is eased, its rate is not: with the size there is now, the planted
        // foot keeps still. Knocked backward, it steps backward.
        let rate = cycles_per_second(self.pace) * over_ground / self.pace.max(1e-3) * self.cadence(variant);
        let way = if ahead < -0.05 { -1.0 } else { 1.0 };
        self.cycle = (self.cycle + way * TAU * rate * dt).rem_euclid(TAU);
    }

    /// Hurries or dawdles by `hurry` from now on, easing into it (see [`out_of_step`]).
    pub fn hurry(&mut self, hurry: f32, dt: f32) {
        self.nudge += (hurry - self.nudge) * (1.0 - (-6.0 * dt).exp());
    }

    /// How much quicker than even this zombie steps, always: some take short quick steps and some
    /// long slow ones, so two that fall in step walk out of it again.
    pub fn tempo(variant: &Variant) -> f32 {
        0.95 + 0.45 * (variant.attack_seed % 1000) as f32 / 1000.0
    }

    /// The same just now: each one's step also quickens and drags in a rhythm of its own.
    fn cadence(&self, variant: &Variant) -> f32 {
        let own = (variant.attack_seed / 1000 % 1000) as f32 / 1000.0;
        // Less so at a run, where a slow step is a longer reach than a leg has.
        let uneven = 0.15 - 0.1 * self.haste();
        // At a run a slow step would be a longer reach than a leg has: only hurrying is left.
        let nudge = self.nudge.max(-HURRY.1 * (1.0 - self.haste()));
        Self::tempo(variant) * (1.0 + nudge) * (1.0 + uneven * (self.time * (0.5 + 0.8 * own) + own * TAU).sin())
    }

    /// How fast it turns, left positive, in radians per second.
    pub fn turn_rate(&self) -> f32 {
        self.turn_lag[0]
    }

    /// How far it is from a shuffle (0) to a run (1).
    pub fn haste(&self) -> f32 {
        ((self.pace - 0.5) / 1.3).clamp(0.0, 1.0)
    }

    /// Seconds about, for slow movements of the body's own.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Where the walk carries the hips, `[left, up, ahead]` in metres at scale 1: over the foot
    /// that bears the weight, and down onto a bad leg.
    pub fn hips(&self, variant: &Variant) -> [f32; 3] {
        let walking = self.carried;
        // The left foot is in the middle of its stand half way through the cycle.
        let over = -self.cycle.cos();
        let wide = match variant.archetype {
            Archetype::Brute | Archetype::Juggernaut | Archetype::Knuckle => 0.055,
            _ => 0.035,
        };
        let bad = if limp_side(variant) == Side::Left { 1.0 } else { -1.0 };
        let sink = 0.045 * variant.limp * (over * bad).max(0.0).powi(2);
        let crouch = 0.02
            + 0.03 * self.haste()
            + if matches!(variant.archetype, Archetype::Brute | Archetype::Juggernaut) {
                0.02
            } else {
                0.0
            };
        [wide * over * walking, -(sink + crouch) * walking, 0.12 * self.sway[0].0]
    }

    /// What stopping, setting off and turning do to `bone`: the hips lead, the arms trail and the
    /// head comes last.
    pub fn thrown(&self, bone: BoneId) -> [f32; 3] {
        match bone.joint {
            Joint::Hips => [self.sway[0].0, 0.0, 0.0],
            Joint::Spine | Joint::Chest => [self.sway[1].0, -0.03 * self.turn_lag[0], 0.0],
            // A hanging arm swings forward with a negative pitch.
            Joint::UpperArm => [-self.sway[2].0, 0.0, -0.05 * self.turn_lag[0]],
            Joint::Neck | Joint::Head => [self.sway[3].0, -0.08 * self.turn_lag[1], 0.0],
            _ => [0.0; 3],
        }
    }

    /// The turn the mixed motions add to `bone` (see [`motion_offset`]).
    pub fn offset(&self, variant: &Variant, bone: BoneId) -> [f32; 3] {
        let mut total = self.thrown(bone);
        for (weight, motion) in self.weights.into_iter().zip(Motion::ALL) {
            if weight > 0.01 {
                let turn = motion_offset(variant, motion, self.cycle, self.time, bone);
                for (sum, add) in total.iter_mut().zip(turn) {
                    *sum += add * weight;
                }
            }
        }
        total
    }

    /// The stride's turn of a leg `bone` and how much of it shows (0 standing still), or `None`
    /// for a bone that is not in a leg.
    pub fn leg(&self, bone: BoneId) -> Option<([f32; 3], f32)> {
        if !matches!(bone.joint, Joint::Thigh | Joint::Calf | Joint::Foot | Joint::Toe) {
            return None;
        }
        let turn = walk_pose(self.cycle / TAU, stride_share(self.pace), bone)?;
        Some((turn, (self.pace / FULL_STRIDE_SPEED).min(1.0)))
    }
}

/// How far a zombie is into its attack, and the clock its swing runs on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackMix {
    /// 0 not attacking, 1 fully swinging.
    pub blend: f32,
    /// The same on an even clock: `blend` eases in and out of it.
    ramp: f32,
    /// Seconds into the attack. It runs on while the attack fades out, so the arms finish the
    /// swing they were in instead of starting another.
    pub seconds: f32,
}

/// Seconds an attack takes to fade in over the walk (less than the wind-up), and out again.
const ATTACK_FADE: (f32, f32) = (0.3, 0.45);

impl AttackMix {
    /// `attacking` is the seconds since the attack began, or `None` when not attacking.
    pub fn update(&mut self, attacking: Option<f32>, dt: f32) {
        let way = if attacking.is_some() { 1.0 } else { -1.0 };
        let fade = if way > 0.0 { ATTACK_FADE.0 } else { ATTACK_FADE.1 };
        self.ramp = (self.ramp + way * dt / fade).clamp(0.0, 1.0);
        self.blend = self.ramp * self.ramp * (3.0 - 2.0 * self.ramp);
        self.seconds = attacking.unwrap_or(self.seconds + dt);
    }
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

    const DT: f32 = 1.0 / 60.0;

    /// Runs a zombie through standing, walking, chasing, stopping dead and turning on the spot,
    /// and hands every frame to `see`.
    fn live(variant: &Variant, mut see: impl FnMut(&MotionMix, f32)) {
        let mut mix = MotionMix::new(variant, 0.0);
        let mut yaw = 0.0;
        for (state, speed, turn, seconds) in [
            (ZombieState::Idle, 0.0, 0.0, 1.0),
            (ZombieState::Idle, 0.6, 0.0, 1.0),
            (ZombieState::Chase, 2.0, 0.5, 1.0),
            // Cut off in the middle of a blend.
            (ZombieState::Investigate, 0.9, 0.0, 0.1),
            (ZombieState::Attack, 0.0, 0.0, 0.8),
            (ZombieState::Idle, 0.0, 1.5, 1.0),
        ] {
            for _ in 0..(seconds / DT) as usize {
                yaw += turn * DT;
                mix.update(variant, state, (speed, speed), yaw, DT);
                see(&mix, speed);
            }
        }
    }

    #[test]
    fn no_joint_jumps_when_a_zombie_changes_what_it_does() {
        let mut rng = Rng::new(4);
        for _ in 0..400 {
            let variant = Variant::roll_any(&mut rng);
            for joint in [Joint::Spine, Joint::Head, Joint::UpperArm, Joint::Forearm, Joint::Thigh, Joint::Calf] {
                for side in [Side::Left, Side::Right, Side::Centre] {
                    let bone = id(joint, side);
                    let mut last: Option<[f32; 3]> = None;
                    live(&variant, |mix, _| {
                        let mut now = mix.offset(&variant, bone);
                        if let Some((leg, on)) = mix.leg(bone) {
                            now = std::array::from_fn(|k| now[k] + leg[k] * on);
                        }
                        if let Some(before) = last {
                            let jump = (0..3).map(|k| (now[k] - before[k]).abs()).fold(0.0, f32::max);
                            // The knee of the quickest sprinter: 0.32 over 3,000 zombies.
                            assert!(jump < 0.33, "{bone:?} jumped {jump} rad in a frame");
                        }
                        last = Some(now);
                    });
                }
            }
        }
    }

    #[test]
    fn the_weights_always_add_up_to_one() {
        live(&walker(), |mix, _| {
            let sum: f32 = mix.weights.iter().sum();
            assert!((sum - 1.0).abs() < 1e-4, "{sum}");
        });
    }

    #[test]
    fn the_planted_foot_keeps_pace_with_the_ground_at_every_size() {
        for scale in [0.85, 1.0, 1.2] {
            for speed in [0.4, 1.0, 2.3] {
                let mut variant = walker();
                variant.scale = scale;
                let mut mix = MotionMix::new(&variant, 0.0);
                let (mut turned, frames) = (0.0, 600);
                for frame in 0..frames + 120 {
                    let before = mix.cycle;
                    mix.update(&variant, ZombieState::Chase, (speed, speed), 0.0, DT);
                    if frame >= 120 {
                        turned += (mix.cycle - before).rem_euclid(TAU);
                    }
                }
                // A zombie with a quicker step takes shorter ones.
                let stride = crate::walk::CYCLE_METRES * stride_share(speed / scale) * scale / MotionMix::tempo(&variant);
                let stepped = turned / TAU * stride;
                let walked = speed * frames as f32 * DT;
                assert!((stepped - walked).abs() < 0.02 * walked, "scale {scale} {speed} m/s: steps {stepped} m, walks {walked} m");
            }
        }
    }

    #[test]
    fn turning_on_the_spot_takes_steps_and_standing_does_not() {
        let variant = walker();
        let steps = |rate: f32| {
            let mut mix = MotionMix::new(&variant, 0.0);
            let start = mix.cycle;
            for frame in 1..=90 {
                mix.update(&variant, ZombieState::Idle, (0.0, 0.0), rate * frame as f32 * DT, DT);
            }
            (mix.cycle - start).rem_euclid(TAU)
        };
        assert!(steps(0.0) < 1e-4);
        assert!(steps(1.5) > 1.0, "{}", steps(1.5));
    }

    #[test]
    fn a_crowd_does_not_start_in_step() {
        let mut rng = Rng::new(9);
        let mut cycles: Vec<f32> = (0..16).map(|_| MotionMix::new(&Variant::roll_any(&mut rng), 0.0).cycle).collect();
        cycles.sort_by(f32::total_cmp);
        assert!(cycles[15] - cycles[0] > 3.0, "bunched: {cycles:?}");
        assert!(cycles.windows(2).filter(|w| w[1] - w[0] < 1e-3).count() < 3);
    }

    #[test]
    fn an_attack_cut_short_finishes_its_swing_as_it_fades() {
        let mut attack = AttackMix::default();
        for frame in 0..60 {
            attack.update(Some(frame as f32 * DT), DT);
        }
        let before = attack;
        attack.update(None, DT);
        assert!(attack.seconds > before.seconds && attack.blend < before.blend && attack.blend > 0.7);
    }
}
