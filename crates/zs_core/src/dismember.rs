//! Shooting off limbs and extremities, and the crawl/reach/speed changes that follow.
//!
//! Twelve severable parts sit in a compact `u16` bitmask (all 4,096 combinations pose cleanly
//! with zero heap allocation). Removing an upper segment cascades to its child segments.

use crate::hit::{BodyPart, Limb};

/// Seconds a zombie with all four limbs lost takes to bleed out.
pub const BLEED_OUT_SECONDS: f32 = 20.0;

/// Damage thresholds per severable body part (rebalanced so limbs sever before a 100-HP Walker dies).
pub const HAND_LIMIT: f32 = 22.0;
pub const FOOT_LIMIT: f32 = 25.0;
pub const FOREARM_LIMIT: f32 = 35.0;
pub const SHIN_LIMIT: f32 = 40.0;
pub const UPPER_ARM_LIMIT: f32 = 50.0;
pub const THIGH_LIMIT: f32 = 55.0;

/// The 12 severable parts, indexed 0..12 in the `Limbs` bitmask.
pub const LIMB_PARTS: [BodyPart; 12] = [
    BodyPart::Hand(Limb::Left),
    BodyPart::Hand(Limb::Right),
    BodyPart::Forearm(Limb::Left),
    BodyPart::Forearm(Limb::Right),
    BodyPart::UpperArm(Limb::Left),
    BodyPart::UpperArm(Limb::Right),
    BodyPart::Foot(Limb::Left),
    BodyPart::Foot(Limb::Right),
    BodyPart::Shin(Limb::Left),
    BodyPart::Shin(Limb::Right),
    BodyPart::Thigh(Limb::Left),
    BodyPart::Thigh(Limb::Right),
];

/// High-level movement/animation case derived from which limbs are missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossCase {
    None,
    Hand,
    Arm,
    OneLeg,
    BothLegs,
    BothArms,
    ArmLeg,
    AllGone,
}

/// Damage needed on `part` before it comes off, or `None` for torso/head/neck.
pub fn threshold(part: BodyPart) -> Option<f32> {
    match part {
        BodyPart::Hand(_) => Some(HAND_LIMIT),
        BodyPart::Foot(_) => Some(FOOT_LIMIT),
        BodyPart::Forearm(_) => Some(FOREARM_LIMIT),
        BodyPart::Shin(_) => Some(SHIN_LIMIT),
        BodyPart::UpperArm(_) => Some(UPPER_ARM_LIMIT),
        BodyPart::Thigh(_) => Some(THIGH_LIMIT),
        _ => None,
    }
}

fn bit(part: BodyPart) -> Option<u16> {
    LIMB_PARTS.iter().position(|&p| p == part).map(|i| 1u16 << i)
}

/// Which of the 12 limb parts a zombie has lost, plus bleed-out timer when completely limbless.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Limbs {
    lost: u16,
    bleed_time: f32,
}

impl Limbs {
    /// Constructs a limb state directly from a 12-bit mask (for tests and dev tools).
    pub fn from_mask(lost: u16) -> Self {
        Self { lost: lost & 0x0FFF, bleed_time: 0.0 }
    }

    /// Raw 12-bit mask of lost parts.
    pub fn mask(&self) -> u16 {
        self.lost
    }

    /// Whether `part` (or its parent segment) has been shot off.
    pub fn is_lost(&self, part: BodyPart) -> bool {
        bit(part).is_some_and(|b| self.lost & b != 0)
    }

    /// Removes `part` and every segment below it. Returns true if anything newly came off.
    pub fn sever(&mut self, part: BodyPart) -> bool {
        let before = self.lost;
        let mark = |m: &mut u16, p: BodyPart| {
            if let Some(b) = bit(p) {
                *m |= b;
            }
        };
        match part {
            BodyPart::UpperArm(side) => {
                mark(&mut self.lost, BodyPart::UpperArm(side));
                mark(&mut self.lost, BodyPart::Forearm(side));
                mark(&mut self.lost, BodyPart::Hand(side));
            }
            BodyPart::Forearm(side) => {
                mark(&mut self.lost, BodyPart::Forearm(side));
                mark(&mut self.lost, BodyPart::Hand(side));
            }
            BodyPart::Hand(side) => mark(&mut self.lost, BodyPart::Hand(side)),
            BodyPart::Thigh(side) => {
                mark(&mut self.lost, BodyPart::Thigh(side));
                mark(&mut self.lost, BodyPart::Shin(side));
                mark(&mut self.lost, BodyPart::Foot(side));
            }
            BodyPart::Shin(side) => {
                mark(&mut self.lost, BodyPart::Shin(side));
                mark(&mut self.lost, BodyPart::Foot(side));
            }
            BodyPart::Foot(side) => mark(&mut self.lost, BodyPart::Foot(side)),
            _ => return false,
        }
        self.lost != before
    }

    fn arm_gone(&self, side: Limb) -> bool {
        self.is_lost(BodyPart::Forearm(side)) || self.is_lost(BodyPart::UpperArm(side))
    }

    fn hand_gone(&self, side: Limb) -> bool {
        self.is_lost(BodyPart::Hand(side)) || self.arm_gone(side)
    }

    fn leg_gone(&self, side: Limb) -> bool {
        self.is_lost(BodyPart::Foot(side))
            || self.is_lost(BodyPart::Shin(side))
            || self.is_lost(BodyPart::Thigh(side))
    }

    /// Classifies any of the 4,096 limb combinations into one animation case.
    pub fn loss_case(&self) -> LossCase {
        let arms_out = usize::from(self.arm_gone(Limb::Left)) + usize::from(self.arm_gone(Limb::Right));
        let hands_out = usize::from(self.hand_gone(Limb::Left)) + usize::from(self.hand_gone(Limb::Right));
        let legs_out = usize::from(self.leg_gone(Limb::Left)) + usize::from(self.leg_gone(Limb::Right));
        if legs_out == 2 && (arms_out == 2 || hands_out == 2) {
            LossCase::AllGone
        } else if legs_out == 2 {
            LossCase::BothLegs
        } else if arms_out == 2 || hands_out == 2 {
            if legs_out == 1 { LossCase::ArmLeg } else { LossCase::BothArms }
        } else if legs_out == 1 && arms_out == 1 {
            LossCase::ArmLeg
        } else if legs_out == 1 {
            LossCase::OneLeg
        } else if arms_out == 1 {
            LossCase::Arm
        } else if hands_out == 1 {
            LossCase::Hand
        } else {
            LossCase::None
        }
    }

    /// True once one or both legs are gone (zombie crawls instead of walking upright).
    pub fn crawls(&self) -> bool {
        matches!(self.loss_case(), LossCase::OneLeg | LossCase::BothLegs | LossCase::ArmLeg | LossCase::AllGone)
    }

    /// Movement speed multiplier due to lost limbs.
    pub fn speed_scale(&self) -> f32 {
        match self.loss_case() {
            LossCase::AllGone => 0.0,
            LossCase::BothLegs => 0.35,
            LossCase::ArmLeg => 0.42,
            LossCase::OneLeg => 0.50,
            LossCase::BothArms => 0.90,
            LossCase::Arm | LossCase::Hand | LossCase::None => 1.0,
        }
    }

    /// Attack reach multiplier due to lost limbs.
    pub fn reach_scale(&self) -> f32 {
        match self.loss_case() {
            LossCase::AllGone => 0.45,
            LossCase::BothArms => 0.55,
            LossCase::BothLegs | LossCase::ArmLeg | LossCase::OneLeg => 0.65,
            LossCase::Arm => 0.85,
            LossCase::Hand => 0.92,
            LossCase::None => 1.0,
        }
    }

    /// Advances the bleed-out timer when all limbs are lost. Returns true once it dies.
    pub fn tick_bleed(&mut self, dt: f32) -> bool {
        if self.loss_case() == LossCase::AllGone {
            self.bleed_time += dt.max(0.0);
            self.bleed_time >= BLEED_OUT_SECONDS
        } else {
            false
        }
    }

    /// True when the named Mixamo bone (after `mixamorig:`) should be scaled to zero.
    pub fn is_bone_hidden(&self, bone_name: &str) -> bool {
        let short = bone_name.split(':').next_back().unwrap_or(bone_name);
        let check = |side: Limb, part: &str| match part {
            "Arm" => self.is_lost(BodyPart::UpperArm(side)),
            "ForeArm" => self.is_lost(BodyPart::Forearm(side)),
            "Hand" => self.is_lost(BodyPart::Hand(side)),
            "UpLeg" => self.is_lost(BodyPart::Thigh(side)),
            "Leg" => self.is_lost(BodyPart::Shin(side)),
            "Foot" => self.is_lost(BodyPart::Foot(side)),
            _ => false,
        };
        if let Some(rest) = short.strip_prefix("Left") {
            check(Limb::Left, rest)
        } else if let Some(rest) = short.strip_prefix("Right") {
            check(Limb::Right, rest)
        } else {
            false
        }
    }
}
