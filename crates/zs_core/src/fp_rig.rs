//! The player's whole soldier body: stance, aim, feet on the ground and hands on the gun.
//!
//! Everything here works in body space: the player's own frame, in metres, feet at y = 0,
//! x to the right and -z forward (the soldier file is turned and scaled into it, see
//! [`crate::soldier_data`]). The game gives the rig where the eyes must be, where each
//! hand must hold, and where the feet are planted, and gets back a rotation for every bone
//! and where the hips go. Nothing is animated from clips: the stances are the Blender poses
//! fitted by `tools/build_soldier_rig.py`, the arms and legs are two-bone IK and the
//! fingers are the grips fitted against every gun.

use std::f32::consts::PI;

use crate::arena::Arena;
use crate::ik::solve_two_bone;
use crate::math::Vec2;
use crate::math3::{Pose, Quat, Vec3};
use crate::reload::ReloadMotion;
use crate::weapon::WeaponKind;
use crate::weapon_hold;
use crate::soldier_data::{self as data, HandCalibration, StancePose};

/// How many bones the rig drives.
pub const BONE_COUNT: usize = data::BONE_COUNT;

/// Share of the look up or down that each of the three spine bones takes. The neck and head
/// take the rest, so the chest leans a little and the head does most of the looking.
const SPINE_SHARE: f32 = 0.11;
/// Looking up, the back arches more (a real body leans back to aim high).
const SPINE_SHARE_UP: f32 = 0.17;
/// Share of what is left after the spine that the neck takes; the head takes the rest.
const NECK_SHARE: f32 = 0.45;
/// How far a collar bone may swing to bring a shoulder toward a hand that is out of reach.
const MAX_COLLAR_TURN: f32 = 0.7;
/// Arms and legs never quite straighten, so the elbow and knee keep a direction to bend in.
const MAX_REACH: f32 = 0.995;
/// The knees keep at least this much bend when standing (share of the full leg length).
const LEG_REACH: f32 = 0.985;
/// The most the hips sink to let the feet reach the ground, in metres. The arms hang from them,
/// so a deeper dip pulls the hands off the gun; past it the trailing heel lifts instead.
const MAX_HIP_DROP: f32 = 0.06;
/// Share of its missing reach that a trailing foot makes the hips sink.
const TRAILING_DROP: f32 = 0.4;
/// How far a trailing foot rolls up onto its toes, in radians.
const MAX_HEEL_LIFT: f32 = 1.1;
/// How far a two-handed hold turns the chest to bring the left shoulder forward (a bladed rifle
/// stance), in radians: at least the first, and up to the second when the support hand needs it.
const BLADE: (f32, f32) = (0.15, 1.2);
/// The most of the blade the spine itself takes; past it the hips turn too (the legs twist
/// at the hip joints, the feet stay where they are).
const SPINE_BLADE: f32 = 0.8;

/// Which way the fingers are closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    /// Loose and half open (empty hands, a hand off the gun).
    Relaxed,
    /// Round a long gun's grip or fore-end.
    Gripping,
    /// The shooting hand round a pistol grip.
    Pistol,
    /// Fitted to this gun: the shooting hand on its grip, the support hand in its place.
    Gun(WeaponKind),
}

impl Grip {
    /// The fitted hand for `side` (0 left, 1 right).
    pub fn calibration(self, side: usize) -> &'static HandCalibration {
        match (self, side) {
            (Self::Relaxed, 0) => &data::RELAXED_LEFT,
            (Self::Relaxed, _) => &data::RELAXED_RIGHT,
            (Self::Gripping, 0) => &data::GRIPPING_LEFT,
            (Self::Gripping, _) => &data::GRIPPING_RIGHT,
            (Self::Pistol, 0) => &data::PISTOL_LEFT,
            (Self::Pistol, _) => &data::PISTOL_RIGHT,
            (Self::Gun(kind), _) => weapon_hold::hand(kind, side),
        }
    }
}

/// Where the hand bone sits in hand space (the frame of `HandPlacement` in the game).
pub fn hand_in_palm(grip: Grip, side: usize) -> Pose {
    let c = grip.calibration(side);
    Pose::new(Quat::from_array(c.rotation), Vec3::from_array(c.position))
}

/// Where a gun sits relative to the right hand bone when the right palm is at `placement`
/// in the gun's own space. This is the socket the gun hangs from.
pub fn gun_in_hand(placement: Pose, grip: Grip) -> Pose {
    (placement * hand_in_palm(grip, 1)).inverse()
}

/// How much of each stance the body is in. Standing is what is left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StanceMix {
    /// 0 standing up to 1 fully crouched.
    pub crouch: f32,
    /// 0 up to 1 lying flat.
    pub prone: f32,
}

/// One hand's goal: where the palm should be (hand space put into body space) and how much
/// the arm follows it (0 lets the arm hang, 1 puts the hand exactly there).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandGoal {
    pub palm: Pose,
    pub weight: f32,
    pub grip: Grip,
    /// How far, and which way, the palm may ride back along the gun when the arm cannot reach
    /// its place (a support hand sliding back on the fore-end), in body space. Zero for none.
    pub slide: Vec3,
}

/// One foot's goal: where the ankle should be in body space and how far the foot is turned
/// away from the body (radians, positive turns its toes left). `weight` 0 leaves the leg in
/// the stance pose (in the air, or prone).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FootGoal {
    pub ankle: Vec3,
    pub yaw: f32,
    pub weight: f32,
}

/// What the game asks of the body this frame.
#[derive(Debug, Clone, Copy)]
pub struct RigInput {
    pub stance: StanceMix,
    /// Camera pitch in radians, up positive.
    pub pitch: f32,
    /// Where the eyes must be, in body space: the camera's position.
    pub eye: Vec3,
    /// Left then right.
    pub hands: [Option<HandGoal>; 2],
    /// Left then right.
    pub feet: [FootGoal; 2],
    /// The magazine change, which takes the left hand to the chest pouch.
    pub reload: ReloadMotion,
    /// A long gun is held in both hands: the chest turns a little toward the support side.
    pub two_handed: f32,
    /// Walking clock in radians, for the arms that hang free.
    pub stride: f32,
    /// How much the hanging arms swing (0 standing still, 1 at a sprint).
    pub swing: f32,
}

/// The posed skeleton.
#[derive(Debug, Clone)]
pub struct RigOutput {
    /// Every bone's rotation relative to its parent; for the hips, its rotation in body space.
    pub locals: [Quat; BONE_COUNT],
    /// Every bone in body space.
    pub globals: [Pose; BONE_COUNT],
    /// How far each hand bone ended from where it was asked to be, in metres (0 when reached).
    pub hand_miss: [f32; 2],
    /// How far each ankle ended from its goal, in metres.
    pub foot_miss: [f32; 2],
}

impl RigOutput {
    /// The hips in body space.
    pub fn hips(&self) -> Pose {
        self.globals[data::HIPS]
    }

    /// Where the eyes are.
    pub fn eye(&self) -> Vec3 {
        self.globals[data::HEAD].transform_point(Vec3::from_array(data::EYE_IN_HEAD))
    }
}

/// The joint offset of `bone` from its parent.
fn offset(bone: usize) -> Vec3 {
    Vec3::from_array(data::BONES[bone].offset)
}

fn bind_locals() -> [Quat; BONE_COUNT] {
    std::array::from_fn(|i| Quat::from_array(data::BONES[i].rotation))
}

/// Forward kinematics: every bone in body space from the hips and the local rotations.
fn forward(locals: &[Quat; BONE_COUNT], hips: Pose) -> [Pose; BONE_COUNT] {
    let mut globals = [Pose::IDENTITY; BONE_COUNT];
    for (i, bone) in data::BONES.iter().enumerate() {
        globals[i] = match bone.parent {
            None => hips,
            Some(p) => globals[p] * Pose::new(locals[i], offset(i)),
        };
    }
    globals
}

/// Recomputes the bones below `from` (and `from` itself) after its local rotation changed.
fn forward_from(locals: &[Quat; BONE_COUNT], globals: &mut [Pose; BONE_COUNT], from: usize) {
    // Bones are listed parents first, so every descendant of `from` comes after it.
    let mut moved = [false; BONE_COUNT];
    moved[from] = true;
    for i in from..BONE_COUNT {
        let Some(p) = data::BONES[i].parent else {
            continue;
        };
        if i == from || moved[p] {
            moved[i] = true;
            globals[i] = globals[p] * Pose::new(locals[i], offset(i));
        }
    }
}

/// Turns `bone` by `turn` about its own joint, given in body space.
fn turn_in_body(locals: &mut [Quat; BONE_COUNT], globals: &[Pose; BONE_COUNT], bone: usize, turn: Quat) {
    let parent = data::BONES[bone].parent.map_or(Quat::IDENTITY, |p| globals[p].rotation);
    locals[bone] = (parent.inverse() * turn * parent * locals[bone]).normalize();
}

/// Sets `bone`'s body-space rotation.
fn set_global(locals: &mut [Quat; BONE_COUNT], globals: &[Pose; BONE_COUNT], bone: usize, rotation: Quat) {
    let parent = data::BONES[bone].parent.map_or(Quat::IDENTITY, |p| globals[p].rotation);
    locals[bone] = (parent.inverse() * rotation).normalize();
}

/// The stance pose for `mix`: hips and the spine, collar and leg rotations, blended.
fn stance_pose(mix: StanceMix) -> ([Quat; BONE_COUNT], Pose) {
    fn pose_of(p: &StancePose) -> (Vec3, Quat) {
        (Vec3::from_array(p.hips_position), Quat::from_array(p.hips_rotation))
    }
    let crouch = mix.crouch.clamp(0.0, 1.0);
    let prone = mix.prone.clamp(0.0, 1.0);
    let mut locals = bind_locals();
    for (k, &bone) in data::STANCE_BONES.iter().enumerate() {
        let stand = Quat::from_array(data::STAND.locals[k]);
        let low = Quat::from_array(data::CROUCH.locals[k]);
        let flat = Quat::from_array(data::PRONE.locals[k]);
        locals[bone] = stand.slerp(low, crouch).slerp(flat, prone);
    }
    let (sp, sr) = pose_of(&data::STAND);
    let (cp, cr) = pose_of(&data::CROUCH);
    let (pp, pr) = pose_of(&data::PRONE);
    let hips = Pose::new(sr.slerp(cr, crouch).slerp(pr, prone), sp.lerp(cp, crouch).lerp(pp, prone));
    locals[data::HIPS] = hips.rotation;
    (locals, hips)
}

/// Bends the spine, neck and head to look up (`pitch` > 0) or down, and blades the chest.
fn aim_spine(locals: &mut [Quat; BONE_COUNT], hips: Pose, mix: StanceMix, pitch: f32, blade: f32) -> [Pose; BONE_COUNT] {
    let lying = mix.prone.clamp(0.0, 1.0);
    let share = if pitch > 0.0 { SPINE_SHARE_UP } else { SPINE_SHARE } * (1.0 - lying);
    let hips_turn = (blade - SPINE_BLADE).max(0.0);
    let spine_turn = blade - hips_turn;
    locals[data::HIPS] = (Quat::from_rotation_y(-hips_turn) * locals[data::HIPS]).normalize();
    let hips = Pose::new(locals[data::HIPS], hips.position);
    let mut globals = forward(locals, hips);
    for &bone in &data::SPINE {
        // A turn to the right (negative about y) brings the left shoulder forward.
        let turn = Quat::from_rotation_x(pitch * share) * Quat::from_rotation_y(-spine_turn / 3.0);
        turn_in_body(locals, &globals, bone, turn);
        forward_from(locals, &mut globals, bone);
    }
    let rest = pitch * (1.0 - 3.0 * share);
    // The head turns back against the chest's blade so the eyes keep looking ahead.
    let neck = Quat::from_rotation_x(rest * NECK_SHARE) * Quat::from_rotation_y(blade * 0.5);
    turn_in_body(locals, &globals, data::NECK, neck);
    forward_from(locals, &mut globals, data::NECK);
    let head = Quat::from_rotation_x(rest * (1.0 - NECK_SHARE)) * Quat::from_rotation_y(blade * 0.5);
    turn_in_body(locals, &globals, data::HEAD, head);
    forward_from(locals, &mut globals, data::HEAD);
    globals
}

/// Where the eyes are for `mix` and `pitch` with the hips where the stance pose has them.
fn eye_at(mix: StanceMix, pitch: f32) -> Vec3 {
    let (mut locals, hips) = stance_pose(mix);
    let globals = aim_spine(&mut locals, hips, mix, pitch, 0.0);
    globals[data::HEAD].transform_point(Vec3::from_array(data::EYE_IN_HEAD))
}

/// How far looking up or down moves the eyes from where they are looking level, in body
/// space. The head turns about the neck, so looking down brings the eyes forward and down
/// like a real head; the camera adds this so it stays inside the head.
pub fn eye_offset(mix: StanceMix, pitch: f32) -> Vec3 {
    eye_at(mix, pitch) - eye_at(mix, 0.0)
}

/// Eye height of each stance when the feet are on level ground, in metres.
pub fn eye_height(mix: StanceMix) -> f32 {
    eye_at(mix, 0.0).y
}

/// The frame of the palm (hand space) that lets an arm hang at the soldier's side.
fn hanging_palm(side: usize, stride: f32, swing: f32) -> Pose {
    let sign = if side == 0 { -1.0 } else { 1.0 };
    // Hand space x (out of a right palm's back) to body x, fingers (-z) down, thumb (+y) ahead.
    let basis = Quat::from_rotation_x(PI * 0.5);
    let phase = stride + if side == 0 { PI } else { 0.0 };
    let reach = 0.16 * swing * phase.sin();
    let palm = Vec3::new(sign * 0.235, 0.84 + 0.02 * swing * phase.cos().abs(), -0.01 - reach);
    Pose::new(Quat::from_rotation_x(-0.5 * reach) * basis, palm)
}

/// Builds a rotation whose local `axis` points along `dir` and local `side` lies along
/// `toward` as far as it can.
fn aim_frame(axis: Vec3, side: Vec3, dir: Vec3, toward: Vec3) -> Quat {
    let first = Quat::from_rotation_arc(axis, dir);
    let now = (first * side).reject(dir);
    let want = toward.reject(dir);
    match (now.try_normalize(), want.try_normalize()) {
        (Some(a), Some(b)) => {
            let angle = a.cross(b).dot(dir).atan2(a.dot(b));
            (Quat::from_axis_angle(dir, angle) * first).normalize()
        }
        _ => first,
    }
}

/// Brings a shoulder toward an out-of-reach `target` by swinging its collar bone.
fn reach_with_collar(locals: &mut [Quat; BONE_COUNT], globals: &mut [Pose; BONE_COUNT], side: usize, target: Vec3) {
    let [collar, upper, fore, hand] = data::ARMS[side];
    let span = (offset(fore).length() + offset(hand).length()) * MAX_REACH;
    let shoulder = globals[upper].position;
    let pivot = globals[collar].position;
    if shoulder.distance(target) <= span {
        return;
    }
    let arm = shoulder - pivot;
    let Some(axis) = arm.cross(target - pivot).try_normalize() else {
        return;
    };
    let miss = |angle: f32| (pivot + Quat::from_axis_angle(axis, angle) * arm).distance(target) - span;
    let mut low = 0.0;
    // Swung past the line to the target, the shoulder would move away from it again.
    let toward = target - pivot;
    let mut high = arm.cross(toward).length().atan2(arm.dot(toward)).min(MAX_COLLAR_TURN);
    if miss(high) > 0.0 {
        low = high;
    } else {
        for _ in 0..16 {
            let mid = 0.5 * (low + high);
            if miss(mid) > 0.0 {
                low = mid;
            } else {
                high = mid;
            }
        }
        low = high;
    }
    turn_in_body(locals, globals, collar, Quat::from_axis_angle(axis, low));
    forward_from(locals, globals, collar);
}

/// Two-bone IK for one arm: puts the hand bone at `goal` (body space) with its rotation.
/// Returns how far the hand bone ended from the goal.
fn solve_arm(locals: &mut [Quat; BONE_COUNT], globals: &mut [Pose; BONE_COUNT], side: usize, goal: Pose) -> f32 {
    let [_, upper, fore, hand] = data::ARMS[side];
    reach_with_collar(locals, globals, side, goal.position);
    let sign = if side == 0 { -1.0 } else { 1.0 };
    // Elbows hang down, a little out and a little back.
    let pole = Vec3::new(sign * 0.55, -1.0, 0.3).normalize_or(-Vec3::Y);
    let shoulder = globals[upper].position;
    let (l1, l2) = (offset(fore).length(), offset(hand).length());
    let limb = solve_two_bone(shoulder.to_array(), goal.position.to_array(), l1, l2, pole.to_array());
    let elbow = Vec3::from_array(limb.elbow);
    let wrist = Vec3::from_array(limb.wrist);
    // The elbow's hinge: at right angles to the plane of the arm.
    let hinge = (elbow - shoulder).cross(wrist - elbow).try_normalize().unwrap_or_else(|| {
        (elbow - shoulder).cross(pole).normalize_or(Vec3::X)
    });
    // In the bind pose each arm bone's axis is local y and its hinge is local z (the bind
    // elbow bends about it); keep both, so the arm does not twist round its own length.
    let along = |bone: usize| offset(bone).normalize_or(Vec3::Y);
    let upper_rot = aim_frame(along(fore), Vec3::Z, (elbow - shoulder).normalize_or(-Vec3::Y), hinge);
    set_global(locals, globals, upper, upper_rot);
    forward_from(locals, globals, upper);
    let fore_rot = aim_frame(along(hand), Vec3::Z, (wrist - elbow).normalize_or(-Vec3::Y), hinge);
    set_global(locals, globals, fore, fore_rot);
    forward_from(locals, globals, fore);
    // Half the wrist's twist goes into the forearm, as a real forearm turns.
    let twist_axis = along(hand);
    let wanted_local = globals[fore].rotation.inverse() * goal.rotation;
    let twist = wanted_local.twist_about(twist_axis);
    let half = Quat::IDENTITY.slerp(twist, 0.5);
    locals[fore] = (locals[fore] * half).normalize();
    forward_from(locals, globals, fore);
    set_global(locals, globals, hand, goal.rotation);
    forward_from(locals, globals, hand);
    globals[hand].position.distance(goal.position)
}

/// A trailing foot too far behind for the leg rolls up onto its toes: returns the ankle's new
/// place and how far the foot is tipped. The toes stay where they are planted.
fn lift_heel(hip: Vec3, ankle: Vec3, toe: Vec3, span: f32) -> (Vec3, f32) {
    let ankle_at = |tip: f32| toe + Quat::from_rotation_x(-tip) * (ankle - toe);
    if ankle.z <= hip.z || hip.distance(ankle) <= span {
        return (ankle, 0.0);
    }
    let (mut low, mut high) = (0.0, MAX_HEEL_LIFT);
    if hip.distance(ankle_at(high)) > span {
        low = high;
    }
    for _ in 0..10 {
        let mid = 0.5 * (low + high);
        if hip.distance(ankle_at(mid)) > span {
            low = mid;
        } else {
            high = mid;
        }
    }
    (ankle_at(high), high)
}

/// Two-bone IK for one leg: puts the ankle at `goal.ankle` with the foot flat and turned, or up
/// on its toes when it trails out of reach.
fn solve_leg(locals: &mut [Quat; BONE_COUNT], globals: &mut [Pose; BONE_COUNT], side: usize, goal: FootGoal, flat: Quat) -> f32 {
    let [thigh, shin, foot, toe] = data::LEGS[side];
    let hip = globals[thigh].position;
    let (l1, l2) = (offset(shin).length(), offset(foot).length());
    let level = Quat::from_rotation_y(goal.yaw) * flat;
    let toe_at = goal.ankle + level * offset(toe);
    let toe_turn = globals[foot].rotation.inverse() * globals[toe].rotation;
    let (lifted, tip) = lift_heel(hip, goal.ankle, toe_at, (l1 + l2) * LEG_REACH);
    let goal = FootGoal { ankle: lifted, ..goal };
    let sign = if side == 0 { -1.0 } else { 1.0 };
    // Knees point the way the foot does, a little out.
    let toes = Quat::from_rotation_y(goal.yaw) * Vec3::new(sign * 0.15, 0.0, -1.0);
    let limb = solve_two_bone(hip.to_array(), goal.ankle.to_array(), l1, l2, toes.to_array());
    let knee = Vec3::from_array(limb.elbow);
    let ankle = Vec3::from_array(limb.wrist);
    let hinge = (knee - hip).cross(ankle - knee).try_normalize().unwrap_or_else(|| (knee - hip).cross(toes).normalize_or(Vec3::X));
    let along = |bone: usize| offset(bone).normalize_or(Vec3::Y);
    // The bind knee bends about the leg bones' local x.
    let thigh_rot = aim_frame(along(shin), Vec3::X, (knee - hip).normalize_or(-Vec3::Y), hinge);
    set_global(locals, globals, thigh, thigh_rot);
    forward_from(locals, globals, thigh);
    let shin_rot = aim_frame(along(foot), Vec3::X, (ankle - knee).normalize_or(-Vec3::Y), hinge);
    set_global(locals, globals, shin, shin_rot);
    forward_from(locals, globals, shin);
    set_global(locals, globals, foot, Quat::from_rotation_x(-tip) * level);
    forward_from(locals, globals, foot);
    // The toes stay flat on the ground while the heel is up.
    set_global(locals, globals, toe, level * toe_turn);
    forward_from(locals, globals, toe);
    globals[foot].position.distance(goal.ankle)
}

/// The stance, spine and chest for `blade`, with the body moved so the eyes are at `input.eye`
/// and the hips low enough for the feet to reach their goals.
fn upper_body(input: &RigInput, blade: f32) -> ([Quat; BONE_COUNT], [Pose; BONE_COUNT], Pose, [Quat; 2]) {
    let mix = input.stance;
    let lying = mix.prone.clamp(0.0, 1.0);
    let (mut locals, mut hips) = stance_pose(mix);
    // The feet keep the stance pose's turn of the foot when they are put down.
    let stance_globals = forward(&locals, hips);
    let flat_feet = [stance_globals[data::LEGS[0][2]].rotation, stance_globals[data::LEGS[1][2]].rotation];
    let mut globals = aim_spine(&mut locals, hips, mix, input.pitch, blade);
    hips.rotation = locals[data::HIPS];

    // Move the whole body so the eyes are where the camera is.
    let eye = globals[data::HEAD].transform_point(Vec3::from_array(data::EYE_IN_HEAD));
    hips.position += input.eye - eye;
    // Standing legs cannot stretch: lower the hips until both ankles are in reach with a bend.
    let standing = 1.0 - lying;
    let mut drop = 0.0_f32;
    for side in 0..2 {
        let goal = input.feet[side];
        if goal.weight <= 0.0 || standing <= 0.0 {
            continue;
        }
        let [thigh, shin, foot, _] = data::LEGS[side];
        let hip = hips.transform_point(globals[data::HIPS].inverse().transform_point(globals[thigh].position));
        let span = (offset(shin).length() + offset(foot).length()) * LEG_REACH;
        let to = goal.ankle - hip;
        if to.length() > span {
            // Measured along the leg: straight down it runs away as the foot gets far. A foot
            // behind lifts its heel (`lift_heel`) and asks for less.
            let share = if to.z > 0.0 { TRAILING_DROP } else { 1.0 };
            drop = drop.max((to.length() - span) * share * goal.weight * standing);
        }
    }
    // Eases into the limit, so the hips never stop dead at it.
    hips.position.y -= MAX_HIP_DROP * (1.0 - (-drop / MAX_HIP_DROP).exp());
    locals[data::HIPS] = hips.rotation;
    globals = forward(&locals, hips);
    (locals, globals, hips, flat_feet)
}

/// An arm this little short of its goal, in metres, reaches it. The collar bone's search ends
/// exactly at zero, and without this the rounding picked a new chest turn from frame to frame.
const REACH_SLACK: f32 = 2e-4;

/// How far `goal` (a hand bone pose) is beyond the reach of arm `side`, after the collar bone
/// has done what it can, in metres (negative when in reach).
fn arm_shortfall(locals: &[Quat; BONE_COUNT], globals: &[Pose; BONE_COUNT], side: usize, goal: Vec3) -> f32 {
    let (mut locals, mut globals) = (*locals, *globals);
    reach_with_collar(&mut locals, &mut globals, side, goal);
    let [_, upper, fore, hand] = data::ARMS[side];
    let span = (offset(fore).length() + offset(hand).length()) * MAX_REACH;
    globals[upper].position.distance(goal) - span - REACH_SLACK
}

/// The hand bone poses the arms are asked for, before the reload's trip to the pouch.
fn hand_targets(input: &RigInput) -> [(Pose, f32, Grip, Vec3); 2] {
    std::array::from_fn(|side| {
        let free = hanging_palm(side, input.stride, input.swing);
        let (palm, weight, grip, slide) = match input.hands[side] {
            Some(goal) => (goal.palm, goal.weight.clamp(0.0, 1.0), goal.grip, goal.slide),
            None => (free, 0.0, Grip::Relaxed, Vec3::ZERO),
        };
        let palm = if weight >= 1.0 { palm } else { lerp_pose(free, palm, weight) };
        (palm, weight, grip, slide * weight)
    })
}

/// Where the hand bone sits in the palm's frame while the hand is `weight` of the way from
/// hanging loose to holding with `grip`.
fn hand_on(weight: f32, grip: Grip, side: usize) -> Pose {
    lerp_pose(hand_in_palm(Grip::Relaxed, side), hand_in_palm(grip, side), weight)
}

/// Slides a palm that is out of reach back along its `slide` until the arm reaches it.
fn slide_into_reach(locals: &[Quat; BONE_COUNT], globals: &[Pose; BONE_COUNT], side: usize, palm: Pose, hand: Pose, slide: Vec3) -> Pose {
    let wrist = |t: f32| (Pose::new(palm.rotation, palm.position + slide * t) * hand).position;
    if slide.length() < 1e-5 || arm_shortfall(locals, globals, side, wrist(0.0)) <= 0.0 {
        return palm;
    }
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    if arm_shortfall(locals, globals, side, wrist(1.0)) > 0.0 {
        low = 1.0;
    } else {
        for _ in 0..14 {
            let mid = 0.5 * (low + high);
            if arm_shortfall(locals, globals, side, wrist(mid)) > 0.0 {
                low = mid;
            } else {
                high = mid;
            }
        }
        low = high;
    }
    Pose::new(palm.rotation, palm.position + slide * low)
}

/// How far to blade the chest: as little as the stance needs, more until the support hand can
/// reach the gun.
fn choose_blade(input: &RigInput, targets: &[(Pose, f32, Grip, Vec3); 2]) -> f32 {
    let two = input.two_handed.clamp(0.0, 1.0);
    if two <= 0.0 {
        return 0.0;
    }
    let (palm, weight, grip, _) = targets[0];
    let wrist = (palm * hand_on(weight, grip, 0)).position;
    let short = |blade: f32| {
        let (locals, globals, _, _) = upper_body(input, blade);
        arm_shortfall(&locals, &globals, 0, wrist)
    };
    let (mut low, mut high) = (BLADE.0, BLADE.1);
    if short(low) <= 0.0 {
        return low * two;
    }
    if short(high) > 0.0 {
        return high * two;
    }
    // To a thousandth of a radian; every try poses the whole upper body.
    for _ in 0..10 {
        let mid = 0.5 * (low + high);
        if short(mid) > 0.0 {
            low = mid;
        } else {
            high = mid;
        }
    }
    high * two
}

/// Poses the whole body.
pub fn solve(input: &RigInput) -> RigOutput {
    let targets = hand_targets(input);
    let blade = choose_blade(input, &targets);
    let (mut locals, mut globals, hips, flat_feet) = upper_body(input, blade);
    let mut foot_miss = [0.0; 2];
    for side in 0..2 {
        let goal = input.feet[side];
        if goal.weight <= 0.0 {
            continue;
        }
        let before = locals;
        foot_miss[side] = solve_leg(&mut locals, &mut globals, side, goal, flat_feet[side]);
        blend_chain(&mut locals, &before, &data::LEGS[side], goal.weight);
        globals = forward(&locals, hips);
    }

    let mut hand_miss = [0.0; 2];
    for side in 0..2 {
        let (palm, weight, grip, slide) = targets[side];
        let hand = hand_on(weight, grip, side);
        let mut palm = slide_into_reach(&locals, &globals, side, palm, hand, slide);
        if side == 0 {
            palm = toward_pouch(&globals, palm, input.reload);
        }
        let target = palm * hand;
        hand_miss[side] = solve_arm(&mut locals, &mut globals, side, target);
        let relaxed = Grip::Relaxed.calibration(side);
        let held = grip.calibration(side);
        for (k, &bone) in data::FINGERS[side].iter().enumerate() {
            let open = Quat::from_array(relaxed.fingers[k]);
            locals[bone] = open.slerp(Quat::from_array(held.fingers[k]), weight);
        }
        globals = forward(&locals, hips);
    }

    RigOutput {
        locals,
        globals,
        hand_miss,
        foot_miss,
    }
}

/// How the soldier sits on a motorcycle, in its frame: y 0 is the road and -z the way it points.
#[derive(Debug, Clone, Copy)]
pub struct Ride {
    pub hips: Vec3,
    /// How far the back leans forward, in radians. The head stays level.
    pub lean: f32,
    /// How far the chest turns left with the bars, in radians.
    pub turn: f32,
    /// Where the palms hold the bars, left then right.
    pub palms: [Pose; 2],
    /// Left then right.
    pub feet: [FootGoal; 2],
}

/// How far the fingers close from loose to a gun's grip to go round a handlebar, which is thicker.
const ON_BARS: f32 = 0.2;

/// Poses the soldier sitting with both hands on the bars and both feet on their rests.
pub fn ride(input: &Ride) -> RigOutput {
    let mut locals = bind_locals();
    let flat_feet = data::LEGS.map(|leg| Quat::from_array(data::BONES[leg[2]].bind_rotation));
    // The hips tip half of the lean and the back bends the rest.
    let hips = Pose::new((Quat::from_rotation_x(-input.lean * 0.5) * locals[data::HIPS]).normalize(), input.hips);
    locals[data::HIPS] = hips.rotation;
    let mut globals = forward(&locals, hips);
    for bone in data::SPINE {
        let turn = Quat::from_rotation_y(input.turn / 3.0) * Quat::from_rotation_x(-input.lean / 6.0);
        turn_in_body(&mut locals, &globals, bone, turn);
        forward_from(&locals, &mut globals, bone);
    }
    for bone in [data::NECK, data::HEAD] {
        turn_in_body(&mut locals, &globals, bone, Quat::from_rotation_x(input.lean * 0.5));
        forward_from(&locals, &mut globals, bone);
    }
    let (mut foot_miss, mut hand_miss) = ([0.0; 2], [0.0; 2]);
    for side in 0..2 {
        foot_miss[side] = solve_leg(&mut locals, &mut globals, side, input.feet[side], flat_feet[side]);
        hand_miss[side] = solve_arm(&mut locals, &mut globals, side, input.palms[side] * hand_in_palm(Grip::Gripping, side));
        let (open, held) = (Grip::Relaxed.calibration(side), Grip::Gripping.calibration(side));
        for (k, &bone) in data::FINGERS[side].iter().enumerate() {
            locals[bone] = Quat::from_array(open.fingers[k]).slerp(Quat::from_array(held.fingers[k]), ON_BARS);
        }
    }
    globals = forward(&locals, hips);
    RigOutput { locals, globals, hand_miss, foot_miss }
}

/// Slerps the local rotations of `chain` back toward `before` by `1 - weight`.
fn blend_chain(locals: &mut [Quat; BONE_COUNT], before: &[Quat; BONE_COUNT], chain: &[usize], weight: f32) {
    if weight >= 1.0 {
        return;
    }
    for &bone in chain {
        locals[bone] = before[bone].slerp(locals[bone], weight.max(0.0));
    }
}

fn lerp_pose(a: Pose, b: Pose, t: f32) -> Pose {
    Pose::new(a.rotation.slerp(b.rotation, t), a.position.lerp(b.position, t))
}

/// The left palm's goal during the part of a reload when it fetches a magazine from the chest.
fn toward_pouch(globals: &[Pose; BONE_COUNT], palm: Pose, reload: ReloadMotion) -> Pose {
    if reload.pouch <= 0.0 {
        return palm;
    }
    let chest = globals[data::SPINE[2]];
    let at = chest.transform_point(Vec3::from_array(data::POUCH_IN_CHEST));
    // Palm toward the chest, fingers down into the pouch, thumb forward.
    let rotation = chest.rotation * Quat::from_rotation_y(PI * 0.5) * Quat::from_rotation_x(PI * 0.5);
    let t = reload.pouch * reload.pouch * (3.0 - 2.0 * reload.pouch);
    // The two holds are nearly half a turn apart, where a straight blend can flip from one way
    // round to the other. Going through a hand held out thumb up keeps it turning one way.
    let between = Quat::from_rotation_y(-0.6);
    let turned = palm.rotation.slerp(between, t).slerp(between.slerp(rotation, t), t);
    Pose::new(turned, palm.position.lerp(at, t))
}

/// Where a foot rests under the body in a stance, in body space: (ankle, turn of the foot).
pub fn foot_home(mix: StanceMix, side: usize) -> Vec3 {
    let (locals, hips) = stance_pose(mix);
    let globals = forward(&locals, hips);
    let ankle = globals[data::LEGS[side][2]].position;
    // Measured from the soles: the stance's feet stand on y = 0.
    Vec3::new(ankle.x, ankle.y - sole_height(&globals), ankle.z)
}

/// How far the lowest toe of a posed body is above y = 0 (the soles' level).
fn sole_height(globals: &[Pose; BONE_COUNT]) -> f32 {
    let toes = [globals[data::LEGS[0][3]].position.y, globals[data::LEGS[1][3]].position.y];
    toes[0].min(toes[1]) + data::SOLE
}

// --- the feet's own stepping -----------------------------------------------------------------

/// One foot on the ground or in the air.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Foot {
    /// Where it is planted, on the ground plane in world space.
    at: Vec2,
    /// World height of the ground it stands on.
    ground: f32,
    /// Its turn in world space.
    yaw: f32,
    /// While stepping: where it left from and how far through the step it is (0 to 1).
    step: Option<(Vec2, f32, f32, f32)>,
}

/// Steps the feet so they stay planted on the ground while the body walks, turns and stops.
#[derive(Debug, Clone, Default)]
pub struct Feet {
    feet: Option<[Foot; 2]>,
    /// Which foot stepped last, so they take turns.
    last: usize,
}

/// What the feet need to know about the body each frame.
#[derive(Debug, Clone, Copy)]
pub struct BodyState {
    /// Where the collider is on the ground plane and how high its feet are, world space.
    pub position: Vec2,
    pub height: f32,
    pub yaw: f32,
    pub velocity: Vec2,
    pub grounded: bool,
    pub stance: StanceMix,
}

/// Seconds a step takes, walking and at a sprint.
const STEP_SECONDS: (f32, f32) = (0.34, 0.22);
/// How high the foot lifts in a step, in metres.
const STEP_LIFT: f32 = 0.09;
/// A planted foot steps when it is this far from where it should be, in metres, or turned this
/// far from the body, in radians.
const STEP_DISTANCE: f32 = 0.16;
const STEP_TURN: f32 = 0.45;
/// How far ahead of the body a stepping foot aims, in seconds of travel: half the time it then
/// stays planted, so it lands as far in front of the hips as it leaves behind them.
const LEAD_SECONDS: f32 = 0.18;
/// A foot left further behind than this, in metres, hurries the step the other is taking, by
/// this much per metre (setting off, one foot has to wait for the other).
const HURRY_FROM: f32 = 0.38;
const HURRY: f32 = 5.0;
/// Running, the second foot leaves once the first is this far through its step.
const RUN_OVERLAP: f32 = 0.7;
/// Steepest the ground under a foot may be found above or below the body, in metres.
const FOOT_REACH: f32 = 0.45;

fn to_world(state: &BodyState, local: Vec3) -> Vec2 {
    let turned = Quat::from_rotation_y(state.yaw) * local;
    state.position + Vec2::new(turned.x, turned.z)
}

fn ground_under(arena: &Arena, at: Vec2, state: &BodyState) -> f32 {
    arena
        .top_under(at, state.height + FOOT_REACH)
        .clamp(state.height - FOOT_REACH, state.height + FOOT_REACH)
}

fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

impl Feet {
    /// Moves the feet by `dt` seconds and returns their goals for [`solve`].
    pub fn update(&mut self, state: &BodyState, arena: &Arena, dt: f32) -> [FootGoal; 2] {
        let homes = [foot_home(state.stance, 0), foot_home(state.stance, 1)];
        let speed = state.velocity.length();
        let lead = state.velocity * LEAD_SECONDS;
        let home_world = [to_world(state, homes[0]) + lead, to_world(state, homes[1]) + lead];
        let feet = self.feet.get_or_insert_with(|| {
            std::array::from_fn(|i| Foot {
                at: home_world[i] - lead,
                ground: state.height,
                yaw: state.yaw,
                step: None,
            })
        });
        let lying = state.stance.prone.clamp(0.0, 1.0);
        let follow = !state.grounded || lying > 0.5;
        let sprint = ((speed - 2.2) / 2.4).clamp(0.0, 1.0);
        let duration = STEP_SECONDS.0 + (STEP_SECONDS.1 - STEP_SECONDS.0) * sprint;

        for (i, foot) in feet.iter_mut().enumerate() {
            if follow || foot.at.distance(home_world[i]) > 1.5 {
                // In the air or lying down the legs go with the body; far off (a teleport or a
                // fall), start again under the body.
                *foot = Foot {
                    at: home_world[i] - lead,
                    ground: ground_under(arena, home_world[i] - lead, state),
                    yaw: state.yaw,
                    step: None,
                };
            }
        }
        if !follow {
            // Finish steps in progress, faster when the planted foot is being left behind.
            let left_behind = feet
                .iter()
                .filter(|f| f.step.is_none())
                .map(|f| f.at.distance(state.position))
                .fold(0.0, f32::max);
            let duration = duration / (1.0 + HURRY * (left_behind - HURRY_FROM).max(0.0));
            for (i, foot) in feet.iter_mut().enumerate() {
                if let Some((from, from_ground, from_yaw, t)) = foot.step {
                    let t = (t + dt / duration).min(1.0);
                    let target = home_world[i];
                    let eased = t * t * (3.0 - 2.0 * t);
                    foot.at = from + (target - from) * eased;
                    let ground = ground_under(arena, target, state);
                    foot.ground = from_ground + (ground - from_ground) * eased;
                    foot.yaw = from_yaw + wrap(state.yaw - from_yaw) * eased;
                    foot.step = (t < 1.0).then_some((from, from_ground, from_yaw, t));
                }
            }
            // Start a new step: one foot at a time, taking turns, the one furthest off first.
            let overlap = 1.0 - (1.0 - RUN_OVERLAP) * sprint;
            if feet.iter().all(|f| f.step.is_none_or(|(_, _, _, t)| t > overlap)) {
                let error = |i: usize, f: &Foot| f.at.distance(home_world[i] - lead);
                let off: [f32; 2] = std::array::from_fn(|i| error(i, &feet[i]));
                let turned: [f32; 2] = std::array::from_fn(|i| wrap(state.yaw - feet[i].yaw).abs());
                let wants: [bool; 2] = std::array::from_fn(|i| feet[i].step.is_none() && (off[i] > STEP_DISTANCE || turned[i] > STEP_TURN || (speed > 0.3 && off[i] > 0.05)));
                let pick = match wants {
                    [true, true] => 1 - self.last,
                    [true, false] => 0,
                    [false, true] => 1,
                    [false, false] => usize::MAX,
                };
                if pick < 2 {
                    let f = &mut feet[pick];
                    f.step = Some((f.at, f.ground, f.yaw, 0.0));
                    self.last = pick;
                }
            }
        }

        std::array::from_fn(|i| {
            let foot = feet[i];
            let lift = foot.step.map_or(0.0, |(_, _, _, t)| (PI * t).sin() * STEP_LIFT * (0.6 + 0.4 * speed.min(4.0) / 4.0));
            let delta = foot.at - state.position;
            let local = Quat::from_rotation_y(-state.yaw) * Vec3::new(delta.x, 0.0, delta.y);
            FootGoal {
                ankle: Vec3::new(local.x, homes[i].y + foot.ground - state.height + lift, local.z),
                yaw: wrap(foot.yaw - state.yaw),
                weight: if state.grounded { 1.0 - lying } else { 0.0 },
            }
        })
    }

    /// Whether either foot is in the middle of a step.
    pub fn stepping(&self) -> bool {
        self.feet.is_some_and(|f| f.iter().any(|x| x.step.is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAND: StanceMix = StanceMix { crouch: 0.0, prone: 0.0 };

    fn level_feet(mix: StanceMix) -> [FootGoal; 2] {
        std::array::from_fn(|side| FootGoal {
            ankle: foot_home(mix, side),
            yaw: 0.0,
            weight: 1.0 - mix.prone,
        })
    }

    fn input(mix: StanceMix, pitch: f32) -> RigInput {
        RigInput {
            stance: mix,
            pitch,
            eye: Vec3::new(0.0, eye_height(mix), 0.0) + eye_offset(mix, pitch) + Vec3::new(0.0, 0.0, eye_at(mix, 0.0).z),
            hands: [None, None],
            feet: level_feet(mix),
            reload: ReloadMotion::IDLE,
            two_handed: 0.0,
            stride: 0.0,
            swing: 0.0,
        }
    }

    #[test]
    fn the_bind_pose_rebuilds_the_files_joints() {
        let globals = forward(&bind_locals(), Pose::new(Quat::from_array(data::BONES[0].bind_rotation), Vec3::from_array(data::BONES[0].bind_position)));
        for (i, bone) in data::BONES.iter().enumerate() {
            let want = Vec3::from_array(bone.bind_position);
            assert!(globals[i].position.distance(want) < 1e-4, "{} at {:?}, file says {want:?}", bone.name, globals[i].position);
            let angle = globals[i].rotation.angle_to(Quat::from_array(bone.bind_rotation));
            assert!(angle < 2e-3, "{} off by {angle} rad", bone.name);
        }
    }

    #[test]
    fn standing_eyes_are_at_the_cameras_height() {
        let eye = eye_at(STAND, 0.0);
        assert!((eye.y - 1.645).abs() < 0.01, "eye at {eye:?}");
        assert!(eye.z < -0.03 && eye.z > -0.12, "the eyes are in front of the neck: {eye:?}");
    }

    #[test]
    fn stances_go_lower_and_looking_down_brings_the_eyes_forward() {
        let crouch = eye_height(StanceMix { crouch: 1.0, prone: 0.0 });
        let prone = eye_height(StanceMix { crouch: 0.0, prone: 1.0 });
        assert!(crouch < 1.35 && crouch > 0.95, "crouch eye {crouch}");
        assert!(prone < 0.6 && prone > 0.2, "prone eye {prone}");
        let down = eye_offset(STAND, -1.4);
        assert!(down.z < -0.05 && down.y < -0.05, "{down:?}");
        assert!(eye_offset(STAND, 0.0).length() < 1e-5);
    }

    #[test]
    fn the_soles_rest_on_the_floor_with_the_feet_at_home() {
        for mix in [STAND, StanceMix { crouch: 1.0, prone: 0.0 }] {
            let out = solve(&input(mix, 0.0));
            assert!(sole_height(&out.globals).abs() < 0.02, "soles at {} in {mix:?}", sole_height(&out.globals));
            for side in 0..2 {
                assert!(out.foot_miss[side] < 0.01, "foot {side} missed by {}", out.foot_miss[side]);
            }
            assert!(out.eye().distance(input(mix, 0.0).eye) < 0.02, "eye {:?}", out.eye());
        }
    }

    #[test]
    fn hands_reach_a_goal_in_front_of_the_chest_with_the_fitted_grip() {
        let mut inp = input(STAND, 0.0);
        let eye = inp.eye;
        let right = Pose::new(Quat::from_euler_yxz(0.2, 0.1, 0.0), eye + Vec3::new(0.12, -0.25, -0.25));
        let left = Pose::new(Quat::from_euler_yxz(-1.1, 0.3, 1.6), eye + Vec3::new(0.0, -0.2, -0.45));
        inp.hands = [
            Some(HandGoal { palm: left, weight: 1.0, grip: Grip::Gripping, slide: Vec3::ZERO }),
            Some(HandGoal { palm: right, weight: 1.0, grip: Grip::Gripping, slide: Vec3::ZERO }),
        ];
        inp.two_handed = 1.0;
        let out = solve(&inp);
        for side in 0..2 {
            assert!(out.hand_miss[side] < 1e-3, "hand {side} missed by {}", out.hand_miss[side]);
        }
        let hand = out.globals[data::ARMS[1][3]];
        let want = right * hand_in_palm(Grip::Gripping, 1);
        assert!(hand.rotation.angle_to(want.rotation) < 1e-3);
        for g in &out.globals {
            assert!(g.position.is_finite() && g.rotation.is_finite());
        }
    }

    #[test]
    fn the_gun_socket_puts_the_gun_back_where_the_palm_was_placed() {
        let placement = Pose::new(Quat::from_euler_yxz(-0.0854, 0.4211, -0.3621), Vec3::new(0.0291, -0.0816, 0.0732));
        let pivot = Pose::new(Quat::from_euler_yxz(0.12, 0.14, 0.0), Vec3::new(0.11, 1.5, -0.2));
        let hand = pivot * placement * hand_in_palm(Grip::Gripping, 1);
        let gun = hand * gun_in_hand(placement, Grip::Gripping);
        assert!(gun.position.distance(pivot.position) < 1e-5);
        assert!(gun.rotation.angle_to(pivot.rotation) < 1e-4);
    }

    #[test]
    fn elbows_bend_down_and_out() {
        let mut inp = input(STAND, 0.0);
        let right = Pose::new(Quat::IDENTITY, inp.eye + Vec3::new(0.15, -0.3, -0.3));
        inp.hands[1] = Some(HandGoal { palm: right, weight: 1.0, grip: Grip::Pistol, slide: Vec3::ZERO });
        let out = solve(&inp);
        let shoulder = out.globals[data::ARMS[1][1]].position;
        let elbow = out.globals[data::ARMS[1][2]].position;
        let wrist = out.globals[data::ARMS[1][3]].position;
        let mid = shoulder.lerp(wrist, 0.5);
        assert!(elbow.y < mid.y, "elbow {elbow:?} above the line {mid:?}");
    }

    #[test]
    fn a_free_arm_hangs_at_the_side() {
        let out = solve(&input(STAND, 0.0));
        for side in 0..2 {
            let hand = out.globals[data::ARMS[side][3]].position;
            assert!(hand.y < 1.0 && hand.y > 0.7, "hand {side} at {hand:?}");
            assert!(hand.x.abs() > 0.15, "hand {side} at {hand:?}");
        }
    }

    #[test]
    fn the_reload_takes_the_left_hand_to_the_chest() {
        let mut inp = input(STAND, 0.0);
        let left = Pose::new(Quat::IDENTITY, inp.eye + Vec3::new(-0.05, -0.25, -0.4));
        inp.hands[0] = Some(HandGoal { palm: left, weight: 1.0, grip: Grip::Gripping, slide: Vec3::ZERO });
        inp.reload = ReloadMotion { reach: 0.0, pull: 0.0, pouch: 1.0, ..ReloadMotion::IDLE };
        let out = solve(&inp);
        let chest = out.globals[data::SPINE[2]].transform_point(Vec3::from_array(data::POUCH_IN_CHEST));
        let palm = out.globals[data::ARMS[0][3]] * hand_in_palm(Grip::Relaxed, 0).inverse();
        assert!(palm.position.distance(chest) < 0.03, "palm {:?} pouch {chest:?}", palm.position);
    }

    #[test]
    fn walking_keeps_the_body_under_the_eyes_and_a_still_chest_does_not_twitch() {
        let arena = Arena::new(500.0, Vec::new());
        for speed in [2.2, 4.6] {
            let mut feet = Feet::default();
            let mut state = BodyState { position: Vec2::ZERO, height: 0.0, yaw: 0.0, velocity: Vec2::ZERO, grounded: true, stance: STAND };
            let mut last: Option<f32> = None;
            for frame in 0..240 {
                state.velocity = if (10..150).contains(&frame) { Vec2::new(0.0, -speed) } else { Vec2::ZERO };
                state.position += state.velocity * (1.0 / 60.0);
                let mut inp = input(STAND, 0.0);
                inp.feet = feet.update(&state, &arena, 1.0 / 60.0);
                let out = solve(&inp);
                let sunk = out.eye().distance(inp.eye);
                assert!(sunk < 0.075, "{speed} m/s, frame {frame}: the body sank {sunk} m from the eyes");
                let hips = out.hips().position.y;
                assert!(last.is_none_or(|y| (y - hips).abs() < 0.02), "{speed} m/s, frame {frame}: the hips jumped from {last:?} to {hips}, feet {:?}", inp.feet.map(|f| f.ankle));
                last = Some(hips);
            }
        }
    }

    #[test]
    fn a_hand_moved_a_hair_moves_the_chest_a_hair() {
        let mut inp = input(STAND, 0.0);
        inp.two_handed = 1.0;
        let mut last: Option<Quat> = None;
        for step in 0..400 {
            let palm = Pose::new(Quat::from_euler_yxz(-1.1, 0.2, 1.4), inp.eye + Vec3::new(0.0, -0.34, -0.40 - step as f32 * 5e-4));
            inp.hands[0] = Some(HandGoal { palm, weight: 1.0, grip: Grip::Gripping, slide: Vec3::ZERO });
            let chest = solve(&inp).globals[data::SPINE[2]].rotation;
            if let Some(before) = last {
                assert!(before.angle_to(chest) < 0.03, "step {step}: the chest twitched {} rad", before.angle_to(chest));
            }
            last = Some(chest);
        }
    }

    fn walk(feet: &mut Feet, arena: &Arena, velocity: Vec2, yaw_rate: f32, seconds: f32) -> (Vec2, f32, f32) {
        let mut state = BodyState {
            position: Vec2::ZERO,
            height: 0.0,
            yaw: 0.0,
            velocity,
            grounded: true,
            stance: STAND,
        };
        let dt = 1.0 / 60.0;
        let mut worst_slide = 0.0_f32;
        let mut planted_at: [Option<Vec2>; 2] = [None, None];
        let mut steps = 0;
        for _ in 0..(seconds / dt) as usize {
            state.position += velocity * dt;
            state.yaw += yaw_rate * dt;
            let was = feet.feet.map(|f| f.map(|x| x.step.is_some()));
            let goals = feet.update(&state, arena, dt);
            let now = feet.feet.expect("feet placed");
            for i in 0..2 {
                assert!(goals[i].ankle.is_finite());
                if now[i].step.is_none() {
                    if let Some(at) = planted_at[i] {
                        worst_slide = worst_slide.max(at.distance(now[i].at));
                    }
                    planted_at[i] = Some(now[i].at);
                } else {
                    planted_at[i] = None;
                }
                if was.is_some_and(|w| !w[i]) && now[i].step.is_some() {
                    steps += 1;
                }
            }
        }
        (state.position, worst_slide, steps as f32)
    }

    #[test]
    fn walking_feet_stay_planted_and_take_turns() {
        let arena = Arena::new(50.0, Vec::new());
        let mut feet = Feet::default();
        let (_, slide, steps) = walk(&mut feet, &arena, Vec2::new(0.0, -2.2), 0.0, 4.0);
        assert!(slide < 1e-4, "a planted foot slid {slide} m");
        // 8.8 m at about 0.6 to 0.9 m a step.
        assert!(steps > 8.0 && steps < 20.0, "{steps} steps");
    }

    #[test]
    fn turning_on_the_spot_steps_the_feet_round() {
        let arena = Arena::new(50.0, Vec::new());
        let mut feet = Feet::default();
        let (_, slide, steps) = walk(&mut feet, &arena, Vec2::ZERO, 1.5, 3.0);
        assert!(slide < 1e-4);
        assert!(steps >= 4.0, "{steps} steps for 4.5 radians");
    }

    #[test]
    fn standing_still_does_not_step() {
        let arena = Arena::new(50.0, Vec::new());
        let mut feet = Feet::default();
        let (_, _, steps) = walk(&mut feet, &arena, Vec2::ZERO, 0.0, 2.0);
        assert!(steps < 1.0);
    }
}

