//! Prints every gun held in every still pose as JSON, for `tools/check_grips.py`: the bones the
//! game's own solver gives, where the gun hangs from the right hand, and the camera.
//!
//! `cargo run -q -p zs_core --example dump_holds > holds.json`

use zs_core::fp_rig::{self, FootGoal, HandGoal, RigInput, StanceMix};
use zs_core::weapon_hold::{hold, left_palm, pivot, ready_room};
use zs_core::{Bodycam, BodycamInput, Grip, Pose, Quat, ReloadMotion, Vec2, Vec3, WeaponKind};

const STAND: StanceMix = StanceMix { crouch: 0.0, prone: 0.0 };
const CROUCH: StanceMix = StanceMix { crouch: 1.0, prone: 0.0 };
const PRONE: StanceMix = StanceMix { crouch: 0.0, prone: 1.0 };
const SPRINT_SPEED: f32 = 4.6;

fn json(pose: Pose) -> String {
    format!("{:?}", [pose.position.to_array().as_slice(), pose.rotation.to_array().as_slice()].concat())
}

fn dump(kind: WeaponKind, name: &str, stance: StanceMix, speed: f32, aim: f32, reload: ReloadMotion) -> String {
    let spec = kind.spec();
    let mut cam = Bodycam::new();
    let input = BodycamInput {
        speed,
        stride_cycle: 0.0,
        grounded: true,
        look: Vec2::ZERO,
        weight: spec.weight,
        sprint_pose: spec.sprint,
        aim,
        shot: None,
        sway: 0.0, // no breathing, so the still pose is exact
    };
    let pose = (0..240).map(|_| cam.update(input, 1.0 / 60.0)).last().unwrap_or_default();
    let sprint = cam.sprint_blend();
    let eye = Vec3::new(0.0, fp_rig::eye_height(stance), -0.07);
    let camera = Pose::new(Quat::IDENTITY, eye);
    let gun = camera * pivot(kind, &pose, sprint, aim, ready_room(0.0, stance.prone));
    let h = hold(kind);
    let left_grip = if reload.reach > 0.0 { Grip::Gripping } else { Grip::Gun(kind) };
    let left_weight = if h.one_hand_sprint { 1.0 - sprint } else { 1.0 };
    let out = fp_rig::solve(&RigInput {
        stance,
        pitch: 0.0,
        eye,
        hands: [
            Some(HandGoal {
                palm: gun * left_palm(kind, reload).pose(),
                weight: left_weight,
                grip: left_grip,
                slide: gun.rotation * Vec3::new(0.0, 0.0, h.support_slide),
            }),
            Some(HandGoal { palm: gun * h.right_hand.pose(), weight: 1.0, grip: Grip::Gun(kind), slide: Vec3::ZERO }),
        ],
        feet: std::array::from_fn(|side| FootGoal { ankle: fp_rig::foot_home(stance, side), yaw: 0.0, weight: 1.0 - stance.prone }),
        reload,
        two_handed: if h.one_hand_sprint { 0.0 } else { 1.0 },
        stride: 0.0,
        swing: 0.0,
    });
    // What is drawn: the gun hangs from the right hand bone.
    let drawn = out.globals[zs_core::soldier_data::ARMS[1][3]] * fp_rig::gun_in_hand(h.right_hand.pose(), Grip::Gun(kind));
    let bones: Vec<String> = out.globals.iter().map(|&bone| json(bone)).collect();
    format!(
        "{{\"gun\":\"{kind:?}\",\"pose\":\"{name}\",\"fov\":{:?},\"miss\":{:?},\"camera\":{},\"at\":{},\"bones\":[{}]}}",
        if aim > 0.5 { spec.aim_fov_degrees } else { 80.0 },
        out.hand_miss,
        json(camera),
        json(drawn),
        bones.join(",")
    )
}

fn main() {
    let on_magazine = ReloadMotion { reach: 1.0, ..ReloadMotion::IDLE };
    let rows: Vec<String> = WeaponKind::ALL
        .into_iter()
        .flat_map(|kind| {
            [
                dump(kind, "ready", STAND, 0.0, 0.0, ReloadMotion::IDLE),
                dump(kind, "aimed", STAND, 0.0, 1.0, ReloadMotion::IDLE),
                dump(kind, "sprint", STAND, SPRINT_SPEED, 0.0, ReloadMotion::IDLE),
                dump(kind, "crouch", CROUCH, 0.0, 0.0, ReloadMotion::IDLE),
                dump(kind, "crouch_aimed", CROUCH, 0.0, 1.0, ReloadMotion::IDLE),
                dump(kind, "prone", PRONE, 0.0, 0.0, ReloadMotion::IDLE),
                dump(kind, "prone_aimed", PRONE, 0.0, 1.0, ReloadMotion::IDLE),
                dump(kind, "magazine", STAND, 0.0, 0.0, on_magazine),
            ]
        })
        .collect();
    println!("[{}]", rows.join(",\n"));
}
