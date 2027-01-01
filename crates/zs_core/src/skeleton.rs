//! Points of articulation: which bones are which joints and how far each may turn.
//!
//! Both rigs in the game (the Mixamo soldier and the 3ds Max biped zombies)
//! are mapped onto one list of [`Joint`]s. Each joint has a [`JointLimit`]
//! that says how far it may turn away from its rest pose.
//!
//! Limits are measured in the character's own frame, not in each bone's local
//! axes, because the two rigs disagree about local axes and the zombie rest
//! pose is not axis-aligned. With the character facing +z and standing on +y:
//!
//! * **pitch** turns about the left-right axis (x). A bone that points up leans
//!   toward the front; a bone that points down swings toward the back.
//! * **yaw** turns about the vertical axis (y). Positive turns toward the
//!   character's left, which is twist for a leg or an arm hanging down.
//! * **roll** turns about the front-back axis (z). Positive moves a hanging
//!   limb toward the character's left.
//!
//! Limits are written for the left side. [`limit`] mirrors them for the right.
//! The turn is applied in the order pitch, yaw, roll (Euler `XYZ`). Yaw sits in
//! the middle, so its range must stay under 90 degrees.

use crate::variation::{Archetype, Variant};

/// The widest a yaw range may ever be, in radians (85 degrees).
pub const MAX_YAW: f32 = 1.4835;

/// A part of the body that can turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Joint {
    /// The pelvis. Moving it moves everything.
    Hips,
    /// The lower and middle spine.
    Spine,
    /// The upper spine.
    Chest,
    /// Between the chest and the head.
    Neck,
    /// The skull.
    Head,
    /// The jaw.
    Jaw,
    /// The collar bone.
    Shoulder,
    /// The upper arm: a ball joint.
    UpperArm,
    /// The elbow: a hinge.
    Forearm,
    /// The wrist.
    Hand,
    /// Any finger or thumb bone.
    Finger,
    /// The thigh: a ball joint.
    Thigh,
    /// The knee: a hinge.
    Calf,
    /// The ankle.
    Foot,
    /// The toes.
    Toe,
}

/// Which side of the body a joint is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// On the middle line.
    Centre,
    /// The character's left (+x when facing +z).
    Left,
    /// The character's right.
    Right,
}

/// A bone's place in the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoneId {
    /// What it is.
    pub joint: Joint,
    /// Which side it is on.
    pub side: Side,
}

/// Works out what a bone is from its name in the glTF file.
///
/// Understands the Mixamo names (`mixamorig:LeftUpLeg_05`) and the biped names
/// (`bip L Thigh005_0224`). Tips and helper bones such as `HeadTop_End` or
/// `bip HeadNub005` return `None`, so they keep whatever the animation gives.
pub fn bone_of(name: &str) -> Option<BoneId> {
    if let Some(rest) = name.strip_prefix("mixamorig:") {
        mixamo(strip_copy_suffix(rest))
    } else if let Some(rest) = name.strip_prefix("bip ") {
        biped(strip_digits(strip_copy_suffix(rest)))
    } else {
        None
    }
}

/// Removes the `_123` counters the glTF exporters append, however many there are.
fn strip_copy_suffix(mut name: &str) -> &str {
    while let Some(at) = name.rfind('_') {
        let tail = &name[at + 1..];
        if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            name = &name[..at];
        } else {
            break;
        }
    }
    name
}

fn strip_digits(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

fn mixamo(name: &str) -> Option<BoneId> {
    use Joint::{
        Calf, Chest, Finger, Foot, Forearm, Hand, Head, Hips, Jaw, Neck, Shoulder, Spine, Thigh,
        Toe, UpperArm,
    };
    if name.contains("_End") || name.contains("_end") || name.contains("Top_") {
        return None;
    }
    let (side, part) = if let Some(part) = name.strip_prefix("Left") {
        (Side::Left, part)
    } else if let Some(part) = name.strip_prefix("Right") {
        (Side::Right, part)
    } else {
        (Side::Centre, name)
    };
    let joint = match part {
        "Hips" => Hips,
        "Spine" | "Spine1" => Spine,
        "Spine2" => Chest,
        "Neck" | "Neck1" => Neck,
        "Head" => Head,
        "Jaw" => Jaw,
        "Shoulder" => Shoulder,
        "Arm" => UpperArm,
        "ForeArm" => Forearm,
        "Hand" => Hand,
        "UpLeg" => Thigh,
        "Leg" => Calf,
        "Foot" => Foot,
        "ToeBase" => Toe,
        _ if part.starts_with("Hand") && side != Side::Centre => Finger,
        _ => return None,
    };
    Some(BoneId { joint, side })
}

fn biped(name: &str) -> Option<BoneId> {
    use Joint::{
        Calf, Finger, Foot, Forearm, Hand, Head, Hips, Jaw, Neck, Shoulder, Spine, Thigh, Toe,
        UpperArm,
    };
    if name.ends_with("Nub") || name.contains("Footsteps") {
        return None;
    }
    let (side, part) = if let Some(part) = name.strip_prefix("L ") {
        (Side::Left, part)
    } else if let Some(part) = name.strip_prefix("R ") {
        (Side::Right, part)
    } else {
        (Side::Centre, name)
    };
    let joint = match part {
        "Pelvis" => Hips,
        // The biped has two spine bones with the same name. Both count as spine.
        "Spine" => Spine,
        "Neck" => Neck,
        "Head" => Head,
        "jaw" => Jaw,
        "Clavicle" => Shoulder,
        "UpperArm" => UpperArm,
        "Forearm" => Forearm,
        "Hand" => Hand,
        "Thigh" => Thigh,
        "Calf" => Calf,
        "Foot" => Foot,
        "Toe" => Toe,
        _ if part.starts_with("Finger") && side != Side::Centre => Finger,
        _ => return None,
    };
    Some(BoneId { joint, side })
}

/// An allowed span of angles in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    /// Smallest allowed angle.
    pub min: f32,
    /// Largest allowed angle.
    pub max: f32,
}

impl Range {
    fn degrees(min: f32, max: f32) -> Self {
        Self {
            min: min.to_radians(),
            max: max.to_radians(),
        }
    }

    fn flipped(self) -> Self {
        Self {
            min: -self.max,
            max: -self.min,
        }
    }

    /// The nearest allowed angle.
    pub fn clamp(self, angle: f32) -> f32 {
        angle.clamp(self.min, self.max)
    }

    /// Whether `angle` is allowed, give or take a hair of rounding.
    pub fn contains(self, angle: f32) -> bool {
        angle >= self.min - 1e-4 && angle <= self.max + 1e-4
    }
}

/// How far a joint may turn from its rest pose, per axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointLimit {
    /// About the left-right axis.
    pub pitch: Range,
    /// About the vertical axis.
    pub yaw: Range,
    /// About the front-back axis.
    pub roll: Range,
}

impl JointLimit {
    fn degrees(pitch: (f32, f32), yaw: (f32, f32), roll: (f32, f32)) -> Self {
        Self {
            pitch: Range::degrees(pitch.0, pitch.1),
            yaw: Range::degrees(yaw.0, yaw.1),
            roll: Range::degrees(roll.0, roll.1),
        }
    }

    /// The same limit for the other side of the body.
    #[must_use]
    pub fn mirrored(self) -> Self {
        Self {
            pitch: self.pitch,
            yaw: self.yaw.flipped(),
            roll: self.roll.flipped(),
        }
    }

    /// Every range scaled about zero. Under 1 stiffens the joint, over 1 loosens it.
    ///
    /// Yaw never opens past [`MAX_YAW`], because the turn order breaks down at 90 degrees.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        let scale = |range: Range| Range {
            min: range.min * factor,
            max: range.max * factor,
        };
        let mut yaw = scale(self.yaw);
        yaw.min = yaw.min.max(-MAX_YAW);
        yaw.max = yaw.max.min(MAX_YAW);
        Self {
            pitch: scale(self.pitch),
            yaw,
            roll: scale(self.roll),
        }
    }

    /// Pulls a `[pitch, yaw, roll]` turn back inside the limit.
    pub fn clamp(&self, angles: [f32; 3]) -> [f32; 3] {
        [
            self.pitch.clamp(angles[0]),
            self.yaw.clamp(angles[1]),
            self.roll.clamp(angles[2]),
        ]
    }

    /// Whether a `[pitch, yaw, roll]` turn is allowed.
    pub fn allows(&self, angles: [f32; 3]) -> bool {
        self.pitch.contains(angles[0])
            && self.yaw.contains(angles[1])
            && self.roll.contains(angles[2])
    }
}

/// How far a bone may turn. `bone.joint` picks the row; the right side is mirrored.
pub fn limit(bone: BoneId) -> JointLimit {
    let left = match bone.joint {
        Joint::Hips => JointLimit::degrees((-45.0, 45.0), (-45.0, 45.0), (-30.0, 30.0)),
        Joint::Spine => JointLimit::degrees((-20.0, 35.0), (-25.0, 25.0), (-20.0, 20.0)),
        Joint::Chest => JointLimit::degrees((-15.0, 25.0), (-25.0, 25.0), (-15.0, 15.0)),
        Joint::Neck => JointLimit::degrees((-30.0, 40.0), (-55.0, 55.0), (-30.0, 30.0)),
        Joint::Head => JointLimit::degrees((-35.0, 45.0), (-50.0, 50.0), (-30.0, 30.0)),
        Joint::Jaw => JointLimit::degrees((-10.0, 35.0), (-5.0, 5.0), (-5.0, 5.0)),
        Joint::Shoulder => JointLimit::degrees((-15.0, 15.0), (-15.0, 15.0), (-10.0, 20.0)),
        // Arm hanging down: forward is negative pitch, out to the side is positive roll.
        Joint::UpperArm => JointLimit::degrees((-180.0, 60.0), (-85.0, 85.0), (-30.0, 150.0)),
        // The elbow only folds forward and a little twist.
        Joint::Forearm => JointLimit::degrees((-150.0, 5.0), (-80.0, 80.0), (-8.0, 8.0)),
        Joint::Hand => JointLimit::degrees((-70.0, 70.0), (-35.0, 35.0), (-40.0, 40.0)),
        Joint::Finger => JointLimit::degrees((-100.0, 100.0), (-12.0, 12.0), (-12.0, 12.0)),
        // Leg hanging down: forward is negative pitch.
        Joint::Thigh => JointLimit::degrees((-120.0, 25.0), (-30.0, 45.0), (-25.0, 45.0)),
        // The knee only folds backward.
        Joint::Calf => JointLimit::degrees((-5.0, 150.0), (-10.0, 10.0), (-5.0, 5.0)),
        Joint::Foot => JointLimit::degrees((-30.0, 50.0), (-20.0, 20.0), (-20.0, 20.0)),
        Joint::Toe => JointLimit::degrees((-60.0, 20.0), (-5.0, 5.0), (-5.0, 5.0)),
    };
    if bone.side == Side::Right {
        left.mirrored()
    } else {
        left
    }
}

/// Which side a limping zombie favours: the sign of its head tilt picks it.
/// Both limper bodies have a swollen left leg, so a limper always drags that one.
pub fn limp_side(variant: &Variant) -> Side {
    if variant.archetype == Archetype::Limper || variant.head_tilt >= 0.0 {
        Side::Left
    } else {
        Side::Right
    }
}

/// The turn, as `[pitch, yaw, roll]` in radians, that a zombie's personality adds
/// on top of whatever the walk clip does to this bone.
///
/// The result is already inside the joint's limit.
pub fn personality_offset(variant: &Variant, bone: BoneId) -> [f32; 3] {
    let mut turn = [0.0_f32; 3];
    if variant.carriage == crate::variation::Carriage::Upright {
        match bone.joint {
            Joint::Spine | Joint::Chest => turn[0] = variant.lean * 0.08,
            Joint::Neck | Joint::Head => {
                turn[2] = variant.head_tilt * 0.4;
                turn[0] = 0.0;
            }
            Joint::UpperArm => turn[0] = -(variant.arm_raise - 0.5) * 0.25,
            Joint::Forearm => turn[0] = -variant.arm_raise * 0.2,
            Joint::Hips if variant.limp > 0.0 => {
                let toward = if limp_side(variant) == Side::Left { 1.0 } else { -1.0 };
                turn[2] = toward * variant.limp * 0.12;
            }
            _ => {}
        }
        return limit(bone).clamp(turn);
    }
    match bone.joint {
        Joint::Spine | Joint::Chest => turn[0] = variant.lean * 0.28,
        Joint::Neck | Joint::Head => {
            // Roll toward the shoulder, and the head hangs forward with the lean.
            turn[2] = variant.head_tilt * 0.5;
            turn[0] = variant.lean * 0.20;
        }
        // Hanging arm: raising it forward is negative pitch.
        Joint::UpperArm => turn[0] = -(variant.arm_raise - 0.5) * 0.9,
        Joint::Forearm => turn[0] = -variant.arm_raise * 0.5,
        Joint::Hips if variant.limp > 0.0 => {
            let toward = if limp_side(variant) == Side::Left {
                1.0
            } else {
                -1.0
            };
            turn[2] = toward * variant.limp * 0.12;
        }
        _ => {}
    }
    limit(bone).clamp(turn)
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn id(joint: Joint, side: Side) -> BoneId {
        BoneId { joint, side }
    }

    #[test]
    fn mixamo_names_map_to_joints() {
        assert_eq!(
            bone_of("mixamorig:Hips_01"),
            Some(id(Joint::Hips, Side::Centre))
        );
        assert_eq!(
            bone_of("mixamorig:LeftUpLeg_66"),
            Some(id(Joint::Thigh, Side::Left))
        );
        assert_eq!(
            bone_of("mixamorig:RightLeg"),
            Some(id(Joint::Calf, Side::Right))
        );
        assert_eq!(
            bone_of("mixamorig:LeftForeArm_12"),
            Some(id(Joint::Forearm, Side::Left))
        );
        assert_eq!(
            bone_of("mixamorig:Spine1_3"),
            Some(id(Joint::Spine, Side::Centre))
        );
        assert_eq!(
            bone_of("mixamorig:Spine2_4"),
            Some(id(Joint::Chest, Side::Centre))
        );
        assert_eq!(
            bone_of("mixamorig:LeftHandIndex2_30"),
            Some(id(Joint::Finger, Side::Left))
        );
        assert_eq!(
            bone_of("mixamorig:LeftToeBase_60"),
            Some(id(Joint::Toe, Side::Left))
        );
        // Our own zombies (`tools/build_zombies.py`) add a jaw.
        assert_eq!(bone_of("mixamorig:Jaw"), Some(id(Joint::Jaw, Side::Centre)));
        assert_eq!(bone_of("mixamorig:HeadTop_End"), None);
    }

    #[test]
    fn mixamo_tips_and_roots_are_left_alone() {
        for name in [
            "mixamorig:HeadTop_End_9",
            "mixamorig:LeftHandIndex4_end_33",
            "mixamorig:LeftToe_End_61",
            "_rootJoint",
            "Armature",
        ] {
            assert_eq!(bone_of(name), None, "{name}");
        }
    }

    #[test]
    fn biped_names_map_to_joints() {
        assert_eq!(
            bone_of("bip Pelvis005_0196"),
            Some(id(Joint::Hips, Side::Centre))
        );
        assert_eq!(
            bone_of("bip L Thigh005_0224"),
            Some(id(Joint::Thigh, Side::Left))
        );
        assert_eq!(
            bone_of("bip R Calf001_076"),
            Some(id(Joint::Calf, Side::Right))
        );
        assert_eq!(
            bone_of("bip Spine011_0198"),
            Some(id(Joint::Spine, Side::Centre))
        );
        assert_eq!(
            bone_of("bip L Clavicle005_0205"),
            Some(id(Joint::Shoulder, Side::Left))
        );
        assert_eq!(
            bone_of("bip L Finger028_0209"),
            Some(id(Joint::Finger, Side::Left))
        );
        assert_eq!(
            bone_of("bip jaw005_0203"),
            Some(id(Joint::Jaw, Side::Centre))
        );
        // The female models carry a second copy of the neck bone.
        assert_eq!(
            bone_of("bip Neck001_045_0"),
            Some(id(Joint::Neck, Side::Centre))
        );
    }

    #[test]
    fn biped_helper_bones_are_left_alone() {
        for name in [
            "bip HeadNub005_0202",
            "bip jawNub005_0204",
            "bip L Finger0Nub005_0211",
            "bip L Toe0Nub005_0228",
            "bip Footsteps005",
            "bip005_0195",
        ] {
            assert_eq!(bone_of(name), None, "{name}");
        }
    }

    #[test]
    fn both_rigs_name_the_same_joint_the_same_way() {
        let pairs = [
            ("mixamorig:LeftArm", "bip L UpperArm001"),
            ("mixamorig:RightForeArm", "bip R Forearm001"),
            ("mixamorig:LeftLeg", "bip L Calf001"),
            ("mixamorig:Head", "bip Head001"),
        ];
        for (mixamo, biped) in pairs {
            assert_eq!(bone_of(mixamo), bone_of(biped), "{mixamo} vs {biped}");
            assert!(bone_of(mixamo).is_some());
        }
    }

    #[test]
    fn the_knee_and_elbow_only_bend_one_way() {
        let knee = limit(id(Joint::Calf, Side::Left));
        assert!(knee.allows([1.5, 0.0, 0.0]));
        assert!(
            !knee.allows([-0.5, 0.0, 0.0]),
            "knee must not bend backwards"
        );
        let elbow = limit(id(Joint::Forearm, Side::Right));
        assert!(elbow.allows([-2.0, 0.0, 0.0]));
        assert!(
            !elbow.allows([0.5, 0.0, 0.0]),
            "elbow must not bend backwards"
        );
    }

    #[test]
    fn the_right_side_is_the_mirror_of_the_left() {
        let left = limit(id(Joint::Thigh, Side::Left));
        let right = limit(id(Joint::Thigh, Side::Right));
        assert_eq!(left.pitch, right.pitch);
        assert_eq!(left.roll.max, -right.roll.min);
        assert_eq!(left.roll.min, -right.roll.max);
        assert_eq!(left.yaw.max, -right.yaw.min);
    }

    #[test]
    fn a_leg_opens_outward_but_barely_crosses_the_other_one() {
        let left = limit(id(Joint::Thigh, Side::Left));
        assert!(left.allows([0.0, 0.0, 0.6]), "left leg out to the left");
        assert!(!left.allows([0.0, 0.0, -0.9]), "left leg across the body");
        let right = limit(id(Joint::Thigh, Side::Right));
        assert!(right.allows([0.0, 0.0, -0.6]), "right leg out to the right");
        assert!(!right.allows([0.0, 0.0, 0.9]));
    }

    #[test]
    fn clamping_brings_every_axis_back_inside() {
        let neck = limit(id(Joint::Neck, Side::Centre));
        let clamped = neck.clamp([3.0, -3.0, 3.0]);
        assert!(neck.allows(clamped));
        assert!((clamped[1] - neck.yaw.min).abs() < 1e-6);
        // Something already inside is untouched.
        assert_eq!(neck.clamp([0.1, 0.2, -0.1]), [0.1, 0.2, -0.1]);
    }

    #[test]
    fn the_head_cannot_spin_all_the_way_round() {
        let head = limit(id(Joint::Head, Side::Centre));
        assert!(head.yaw.max < core::f32::consts::FRAC_PI_2);
        assert!(!head.allows([0.0, core::f32::consts::PI, 0.0]));
    }

    #[test]
    fn no_yaw_range_reaches_the_gimbal_lock_at_ninety_degrees() {
        let joints = [
            Joint::Hips,
            Joint::Spine,
            Joint::Chest,
            Joint::Neck,
            Joint::Head,
            Joint::Jaw,
            Joint::Shoulder,
            Joint::UpperArm,
            Joint::Forearm,
            Joint::Hand,
            Joint::Finger,
            Joint::Thigh,
            Joint::Calf,
            Joint::Foot,
            Joint::Toe,
        ];
        for joint in joints {
            for side in [Side::Left, Side::Right, Side::Centre] {
                let l = limit(id(joint, side));
                assert!(l.yaw.max < core::f32::consts::FRAC_PI_2, "{joint:?}");
                assert!(l.yaw.min > -core::f32::consts::FRAC_PI_2, "{joint:?}");
            }
        }
    }

    #[test]
    fn loosening_a_joint_never_opens_yaw_past_the_gimbal_limit() {
        let arm = limit(id(Joint::UpperArm, Side::Left)).scaled(2.0);
        assert!(arm.yaw.max <= MAX_YAW && arm.yaw.min >= -MAX_YAW);
        assert!(arm.pitch.min < limit(id(Joint::UpperArm, Side::Left)).pitch.min);
    }

    #[test]
    fn a_stiff_joint_has_a_smaller_range_and_a_loose_one_a_bigger_range() {
        let base = limit(id(Joint::Neck, Side::Centre));
        assert!(base.scaled(0.5).yaw.max < base.yaw.max);
        assert!(base.scaled(1.2).yaw.max > base.yaw.max);
    }

    #[test]
    fn personality_never_asks_a_joint_for_more_than_it_can_give() {
        let mut rng = Rng::new(21);
        let joints = [
            Joint::Hips,
            Joint::Spine,
            Joint::Chest,
            Joint::Neck,
            Joint::Head,
            Joint::UpperArm,
            Joint::Forearm,
        ];
        for _ in 0..200 {
            let variant = Variant::roll_any(&mut rng);
            for joint in joints {
                for side in [Side::Left, Side::Right, Side::Centre] {
                    let bone = id(joint, side);
                    assert!(limit(bone).allows(personality_offset(&variant, bone)));
                }
            }
        }
    }

    #[test]
    fn leaning_zombies_bend_the_spine_and_limpers_tilt_the_hips_toward_the_bad_leg() {
        let mut rng = Rng::new(4);
        let mut variant = Variant::roll(Archetype::Limper, &mut rng);
        variant.lean = 0.2;
        let spine = personality_offset(&variant, id(Joint::Spine, Side::Centre));
        assert!(spine[0] > 0.0);
        variant.head_tilt = 0.3;
        let hips = personality_offset(&variant, id(Joint::Hips, Side::Centre));
        assert!(hips[2] > 0.0);
        variant.archetype = Archetype::Walker;
        variant.head_tilt = -0.3;
        let hips = personality_offset(&variant, id(Joint::Hips, Side::Centre));
        assert!(hips[2] < 0.0);
        variant.limp = 0.0;
        assert_eq!(
            personality_offset(&variant, id(Joint::Hips, Side::Centre)),
            [0.0; 3]
        );
    }

    #[test]
    fn limpers_always_drag_the_left_leg_and_other_kinds_either_one() {
        let mut rng = Rng::new(21);
        for archetype in Archetype::ALL {
            let sides: Vec<Side> = (0..200)
                .map(|_| limp_side(&Variant::roll(archetype, &mut rng)))
                .collect();
            assert!(sides.contains(&Side::Left), "{archetype:?}");
            assert_eq!(
                sides.contains(&Side::Right),
                archetype != Archetype::Limper,
                "{archetype:?}"
            );
        }
    }

    #[test]
    fn raising_the_arms_swings_them_forward() {
        let mut rng = Rng::new(8);
        let mut variant = Variant::roll(Archetype::Walker, &mut rng);
        variant.arm_raise = 1.0;
        let high = personality_offset(&variant, id(Joint::UpperArm, Side::Left))[0];
        variant.arm_raise = 0.0;
        let low = personality_offset(&variant, id(Joint::UpperArm, Side::Left))[0];
        assert!(high < low);
    }
}
