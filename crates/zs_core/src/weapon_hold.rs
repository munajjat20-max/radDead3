//! How each gun is held: where it sits in front of the eye, where each palm goes on it, and
//! where the left hand goes during a magazine change.
//!
//! These numbers were fitted in Blender against each gun's mesh and the soldier's arms (see
//! `tools/build_soldier_rig.py` for the arms and `tools/prepare_weapons.py` for the guns). The
//! game reads them to place the gun and the hands; they live here so the whole hold can be
//! tested against the soldier's skeleton without an engine.
//!
//! Camera space: metres, x right, y up, -z forward (the camera's own frame). Gun space: the
//! origin at the spot the shooting hand holds, the muzzle toward -z.

use crate::bodycam::BodycamPose;
use crate::math3::{Pose, Quat, Vec3};
use crate::reload::ReloadMotion;
use crate::weapon::WeaponKind;

/// Where a palm (hand space: palm centre at the origin, fingers toward -z, arm toward +z) sits
/// in a gun's own space and how it is turned there (Bevy `EulerRot::YXZ`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Palm centre, in metres.
    pub offset: Vec3,
    /// Turn about the vertical axis (positive turns the fingers left), in radians.
    pub yaw: f32,
    /// Turn that lifts the fingers (and lowers the elbow), in radians.
    pub pitch: f32,
    /// Roll about the forearm, in radians. A left hand under a fore-end has its palm up.
    pub roll: f32,
}

impl Placement {
    pub const fn new(offset: Vec3, yaw: f32, pitch: f32, roll: f32) -> Self {
        Self { offset, yaw, pitch, roll }
    }

    /// The palm's frame in gun space.
    pub fn pose(self) -> Pose {
        Pose::new(Quat::from_euler_yxz(self.yaw, self.pitch, self.roll), self.offset)
    }
}

/// The magazine of a gun, in the gun's own space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagazineHold {
    /// Where the left palm sits on the seated magazine (or on the loading port).
    pub hand: Vec3,
    /// How far the magazine travels, in metres, from seated to fully out.
    pub out: Vec3,
}

/// Where a gun sits on screen and where the hands go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GunHold {
    /// Pivot position relative to the camera at the ready, in metres. The pivot is the spot
    /// the shooting hand holds.
    pub rest: Vec3,
    /// Where the right palm closes round the grip, in gun space.
    pub right_hand: Placement,
    /// Where the left palm holds the gun: the fore-end, or under a pistol's grip.
    pub left_hand: Placement,
    /// Pivot position when looking down the sights, worked out from the model so the rear and
    /// front sight sit on the line straight ahead of the eye (`tools/sight_line.py`).
    pub ads: Vec3,
    /// Pitch the gun needs when aimed so that line is level, in radians.
    pub ads_pitch: f32,
    /// Extra turn of the ready pose, in radians (muzzle in toward the middle, and lifted).
    /// It fades out while sprinting, when the sprint pose sets the angle.
    pub rest_yaw: f32,
    pub rest_pitch: f32,
    /// What the left hand does on a reload.
    pub magazine: MagazineHold,
    /// Where the sprint pose is measured from (see `SprintPose`).
    pub sprint_origin: Vec3,
    /// Only the right hand holds the gun while sprinting (the pistols): the left lets go.
    pub one_hand_sprint: bool,
    /// How far the support palm may ride back along the fore-end (toward the grip, +z in gun
    /// space) when the arm cannot reach its place, in metres. Zero for the pistols.
    pub support_slide: f32,
}

/// The right hand round a pistol's grip: arm coming up from the lower right. Fitted in Blender
/// so the hand touches the M1911 and Glock grips; re-fitted with a 5 mm skin overlap at most on the
/// M1911 and 2 mm on the Glock (the arm model's fingers are baked, so only the palm can move).
const PISTOL_GRIP: Placement = Placement::new(Vec3::new(0.0584, -0.0516, 0.0109), 0.1888, 0.0758, 0.1307);

/// The left hand under and round a pistol's grip, supporting the right hand. Fitted in Blender
/// against the M1911 and the right hand; re-fitted with at most 4 mm of the hand inside the M1911
/// and none inside the Glock.
const PISTOL_SUPPORT: Placement = Placement::new(Vec3::new(-0.0626, -0.0382, -0.0185), -0.4497, 0.1434, 0.2867);

/// The hold of `kind`.
#[allow(clippy::too_many_lines)] // a table of numbers, one entry per gun
pub fn hold(kind: WeaponKind) -> GunHold {
    let magazine = |hand: Vec3, out: Vec3| MagazineHold { hand, out };
    match kind {
        WeaponKind::M1911 => GunHold {
            rest: Vec3::new(0.052, -0.119, -0.236),
            right_hand: PISTOL_GRIP,
            left_hand: PISTOL_SUPPORT,
            ads: Vec3::new(0.0, -0.0718, -0.2167),
            ads_pitch: 0.0091,
            rest_yaw: 0.14,
            rest_pitch: 0.132,
            magazine: magazine(Vec3::new(-0.03, -0.035, 0.0), Vec3::new(0.0, -0.13, 0.0)),
            sprint_origin: Vec3::new(0.052, -0.119, -0.236),
            one_hand_sprint: true,
            support_slide: 0.0,
        },
        WeaponKind::Glock19 => GunHold {
            rest: Vec3::new(0.048, -0.111, -0.263),
            right_hand: PISTOL_GRIP,
            left_hand: PISTOL_SUPPORT,
            ads: Vec3::new(0.0, -0.0715, -0.2354),
            ads_pitch: 0.0033,
            rest_yaw: 0.14,
            rest_pitch: 0.132,
            magazine: magazine(Vec3::new(-0.03, -0.03, -0.005), Vec3::new(0.0, -0.12, 0.0)),
            sprint_origin: Vec3::new(0.048, -0.111, -0.263),
            one_hand_sprint: true,
            support_slide: 0.0,
        },
        WeaponKind::Ak47 => GunHold {
            // Held like the SMGs (the UMP9 is the reference): the left hand sits where theirs
            // does, so the arm comes up from the bottom middle.
            rest: Vec3::new(0.109, -0.130, -0.197),
            right_hand: Placement::new(Vec3::new(0.0391, -0.0887, 0.0647), -0.1754, 0.3311, -0.4521),
            left_hand: Placement::new(Vec3::new(0.0433, 0.0271, -0.1854), -1.0799, 0.1553, 1.3709),
            ads: Vec3::new(0.0, -0.0931, -0.0553),
            ads_pitch: -0.0282,
            rest_yaw: 0.123,
            rest_pitch: 0.141,
            magazine: magazine(Vec3::new(-0.035, -0.06, -0.12), Vec3::new(0.0, -0.17, -0.098)),
            sprint_origin: Vec3::new(0.288, -0.164, -0.221),
            one_hand_sprint: false,
            support_slide: 0.06,
        },
        WeaponKind::M4 => GunHold {
            // Held like the AK: the M4's trigger sits exactly where the AK's does on screen.
            rest: Vec3::new(0.122, -0.145, -0.092),
            right_hand: Placement::new(Vec3::new(0.0345, -0.0649, 0.0293), 0.1375, 0.3982, -0.0764),
            left_hand: Placement::new(Vec3::new(-0.0029, -0.0016, -0.2889), -1.0382, 0.0425, 1.8013),
            ads: Vec3::new(0.0, -0.1345, -0.1107),
            ads_pitch: 0.0056,
            rest_yaw: 0.123,
            rest_pitch: 0.141,
            // The magazine (the `Magazine` node of the model, 44 triangles) spans y -0.124 to
            // 0.015 and z -0.235 to -0.091 in gun space: the palm wraps its middle and it
            // comes straight down out of the well.
            magazine: magazine(Vec3::new(-0.035, -0.06, -0.16), Vec3::new(0.0, -0.15, -0.01)),
            sprint_origin: Vec3::new(0.322, -0.193, -0.22),
            one_hand_sprint: false,
            support_slide: 0.06,
        },
        WeaponKind::Shotgun => GunHold {
            // Held like the SMGs: the pump hand in the same spot.
            rest: Vec3::new(0.156, -0.103, 0.018),
            right_hand: Placement::new(Vec3::new(0.0501, -0.0882, -0.0385), 0.1268, 0.3881, 0.4618),
            left_hand: Placement::new(Vec3::new(0.009, -0.0481, -0.3928), -1.0339, 0.2679, 1.5579),
            ads: Vec3::new(0.0, -0.0388, -0.0996),
            ads_pitch: -0.0111,
            rest_yaw: 0.123,
            rest_pitch: 0.141,
            // No magazine: shells go in through the loading port under the receiver, just in
            // front of the trigger guard, pushed up into the tube.
            magazine: magazine(Vec3::new(-0.02, -0.07, -0.12), Vec3::new(0.0, -0.06, 0.0)),
            sprint_origin: Vec3::new(0.327, -0.191, -0.23),
            one_hand_sprint: false,
            support_slide: 0.06,
        },
        WeaponKind::Awm => GunHold {
            // Held like the SMGs, a little lower and to the right with the muzzle turned out
            // so the long scope stays out of the middle of the screen.
            rest: Vec3::new(0.149, -0.095, -0.0795),
            right_hand: Placement::new(Vec3::new(-0.017, -0.0403, 0.0245), 0.6137, 0.581, 0.1924),
            left_hand: Placement::new(Vec3::new(0.0196, -0.0836, -0.2942), -1.0378, 0.4857, 1.6291),
            // The scope's tube sits 3.5 mm left of the gun's middle, so the gun is moved 3.5 mm
            // right to put the scope's circle in the middle of the screen.
            ads: Vec3::new(0.0035, -0.1079, -0.0812),
            ads_pitch: 0.0,
            rest_yaw: 0.06,
            rest_pitch: 0.10,
            magazine: magazine(Vec3::new(-0.034, -0.09, -0.162), Vec3::new(0.0, -0.12, 0.0)),
            sprint_origin: Vec3::new(0.38, -0.143, -0.27),
            one_hand_sprint: false,
            support_slide: 0.06,
        },
        WeaponKind::P90 => GunHold {
            // A short gun: the muzzle just right of and below the middle of the screen.
            rest: Vec3::new(0.099, -0.093, -0.27),
            right_hand: Placement::new(Vec3::new(-0.0073, -0.0135, -0.01), 0.3732, 0.0901, 0.0172),
            left_hand: Placement::new(Vec3::new(-0.0047, -0.0174, -0.0966), -1.218, 0.2587, 1.7741),
            ads: Vec3::new(0.0, -0.1400, -0.1950),
            ads_pitch: 0.0,
            rest_yaw: 0.123,
            rest_pitch: 0.141,
            // The magazine lies along the top and comes out upward and back.
            magazine: magazine(Vec3::new(-0.04, 0.08, 0.03), Vec3::new(0.0, 0.07, 0.09)),
            sprint_origin: Vec3::new(0.099, -0.093, -0.27),
            one_hand_sprint: false,
            support_slide: 0.03,
        },
        WeaponKind::Ump9 => GunHold {
            rest: Vec3::new(0.127, -0.155, -0.055),
            right_hand: Placement::new(Vec3::new(-0.0105, -0.0222, 0.0191), 0.3432, 0.2128, 0.2048),
            left_hand: Placement::new(Vec3::new(0.0118, 0.027, -0.3391), -1.3947, 0.2632, 1.8434),
            ads: Vec3::new(0.0, -0.1523, -0.1770),
            ads_pitch: -0.0236,
            rest_yaw: 0.123,
            rest_pitch: 0.141,
            magazine: magazine(Vec3::new(-0.032, -0.04, -0.23), Vec3::new(0.0, -0.126, -0.082)),
            sprint_origin: Vec3::new(0.127, -0.155, -0.055),
            one_hand_sprint: false,
            support_slide: 0.06,
        },
    }
}

/// Where the gun (its grip) is in camera space for the bodycam `pose`, how far into the sprint
/// tuck it is (0 to 1) and how far the sights are up (0 to 1), before the sights' own sway.
/// How far the soldier carries every gun at the ready from the `rest` the floating arms used
/// (right, up, toward the camera), in metres. Those rests sat the receiver against the visor;
/// with real arms the gun rides lower and further out, so both hands and the gun read from the
/// eye and the barrel still runs to the middle of the screen. The sights (`ads`) are unchanged.
/// It fades out as the look turns steeply up or down and as the soldier lies down, where the
/// arms could not follow it ([`ready_room`]).
pub const READY_SHIFT: Vec3 = Vec3::new(0.06, -0.07, -0.10);
/// How much of the floating arms' inward turn (`rest_yaw`, `rest_pitch`) the lower carry drops.
const READY_UNTURN: f32 = 0.6;
/// The pistols' carry instead: pushed out at nearly eye level rather than dropped, since a
/// pistol held as low as a rifle sits under the bottom of the screen. Their barrel lift goes
/// (it pointed the slide at the sky) but the inward turn stays, so the slide's side shows.
pub const PISTOL_READY_SHIFT: Vec3 = Vec3::new(0.03, 0.0, -0.12);

/// How much of [`READY_SHIFT`] the body has room for: all of it looking level and not lying
/// down, none looking more than 0.9 rad up or down or lying flat.
#[must_use]
pub fn ready_room(look_pitch: f32, prone: f32) -> f32 {
    let level = (1.0 - look_pitch.abs() / 0.9).clamp(0.0, 1.0);
    level * level * (3.0 - 2.0 * level) * (1.0 - prone.clamp(0.0, 1.0))
}

pub fn pivot(kind: WeaponKind, pose: &BodycamPose, sprinting: f32, aim: f32, ready_room: f32) -> Pose {
    let h = hold(kind);
    let shove = Vec3::new(pose.x, pose.y, pose.z);
    let sprinting = sprinting.clamp(0.0, 1.0);
    let pistol = matches!(kind, WeaponKind::M1911 | WeaponKind::Glock19);
    let (shift, unturn_yaw, unturn_pitch) =
        if pistol { (PISTOL_READY_SHIFT, 0.0, 1.0) } else { (READY_SHIFT, READY_UNTURN, READY_UNTURN) };
    let hip = (h.rest + shift * ready_room).lerp(h.sprint_origin, sprinting);
    let position = (hip + shove).lerp(h.ads + shove, aim);
    // Carried lower, the barrel needs less of the inward turn to run to the middle of the
    // screen; held level it reads as pointing where the eyes look, and not up at the sky.
    let ready = |unturn: f32| (1.0 - sprinting) * (1.0 - unturn * ready_room);
    let hip_turn = Quat::from_euler_yxz(
        pose.yaw + h.rest_yaw * ready(unturn_yaw),
        pose.pitch + h.rest_pitch * ready(unturn_pitch),
        pose.roll,
    );
    let sights_turn = Quat::from_euler_yxz(pose.yaw, pose.pitch + h.ads_pitch, pose.roll);
    Pose::new(hip_turn.slerp(sights_turn, aim), position)
}

/// The left palm's place in gun space at `reload`: on the fore-end (or under a pistol grip),
/// on its way to or from the magazine, or holding it. Off the gun's path (to the chest pouch)
/// the body takes the hand from here.
pub fn left_palm(kind: WeaponKind, reload: ReloadMotion) -> Placement {
    let h = hold(kind);
    if reload.reach <= 0.0 {
        return h.left_hand;
    }
    // The palm keeps its turn and slides to where the magazine is at this moment.
    let held = h.magazine.hand + h.magazine.out * reload.pull;
    Placement::new(h.left_hand.offset.lerp(held, reload.reach), h.left_hand.yaw, h.left_hand.pitch, h.left_hand.roll)
}

/// The magazine's place relative to the left palm while the palm holds it, so it can be
/// carried to and from the pouch: the palm at the bottom of the well with the magazine
/// fully out.
pub fn magazine_in_palm(kind: WeaponKind) -> Pose {
    let h = hold(kind);
    let full = ReloadMotion { reach: 1.0, pull: 1.0, ..ReloadMotion::IDLE };
    left_palm(kind, full).pose().inverse() * Pose::new(Quat::IDENTITY, h.magazine.out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bodycam::{Bodycam, BodycamInput};
    use crate::fp_rig::{self, FootGoal, Grip, HandGoal, RigInput, StanceMix};
    use crate::math::Vec2;
    use crate::weapon::WeaponClass;

    /// The bodycam pose after a few seconds of standing still, walking or sprinting, and aimed.
    fn settled(kind: WeaponKind, speed: f32, aim: f32) -> (BodycamPose, f32) {
        let mut cam = Bodycam::new();
        let spec = kind.spec();
        let mut pose = BodycamPose::default();
        for _ in 0..240 {
            pose = cam.update(
                BodycamInput {
                    speed,
                    stride_cycle: 0.0,
                    grounded: true,
                    look: Vec2::ZERO,
                    raise: 1.0,
                    reload_progress: 0.0,
                    weight: spec.weight,
                    sprint_pose: spec.sprint,
                    aim,
                    shot: None,
                    sway: spec.class.sway_scale(),
                },
                1.0 / 60.0,
            );
        }
        (pose, cam.sprint_blend())
    }

    /// Poses the soldier holding `kind` with the camera at `pitch`, and returns how far each
    /// hand ended from its place on the gun, in metres.
    fn misses(kind: WeaponKind, mix: StanceMix, pitch: f32, speed: f32, aim: f32, reload: ReloadMotion) -> [f32; 2] {
        let (pose, sprint) = settled(kind, speed, aim);
        let eye = Vec3::new(0.0, fp_rig::eye_height(mix), -0.07) + fp_rig::eye_offset(mix, pitch);
        let camera = Pose::new(Quat::from_rotation_x(pitch), eye);
        let gun = camera * pivot(kind, &pose, sprint, aim, ready_room(pitch, mix.prone));
        let h = hold(kind);
        let grip = if kind.class() == WeaponClass::Pistol { Grip::Pistol } else { Grip::Gripping };
        let left_on = !(h.one_hand_sprint && sprint > 0.95);
        let feet = std::array::from_fn(|side| FootGoal {
            ankle: fp_rig::foot_home(mix, side),
            yaw: 0.0,
            weight: 1.0 - mix.prone,
        });
        let out = fp_rig::solve(&RigInput {
            stance: mix,
            pitch,
            eye,
            hands: [
                left_on.then_some(HandGoal { palm: gun * left_palm(kind, reload).pose(), weight: 1.0, grip: Grip::Gripping, slide: gun.rotation * Vec3::new(0.0, 0.0, h.support_slide) }),
                Some(HandGoal { palm: gun * h.right_hand.pose(), weight: 1.0, grip, slide: Vec3::ZERO }),
            ],
            feet,
            reload,
            two_handed: if h.one_hand_sprint { 0.0 } else { 1.0 },
            stride: 0.0,
            swing: 0.0,
        });
        [if left_on { out.hand_miss[0] } else { 0.0 }, out.hand_miss[1]]
    }

    const STAND: StanceMix = StanceMix { crouch: 0.0, prone: 0.0 };
    const CROUCH: StanceMix = StanceMix { crouch: 1.0, prone: 0.0 };
    const PRONE: StanceMix = StanceMix { crouch: 0.0, prone: 1.0 };

    /// The shooting hand reaches the grip in every stance, at every pitch the camera allows,
    /// at the ready, aimed and sprinting: the gun hangs from that hand, so the sights line up
    /// only if it does. The support hand reaches the fore-end everywhere except when aiming
    /// almost straight up while crouched or lying down, where it stops a few centimetres short.
    #[test]
    fn both_hands_reach_every_gun_at_the_ready_aimed_and_sprinting() {
        let mut worst = [(0.0_f32, String::new()), (0.0_f32, String::new())];
        for kind in WeaponKind::ALL {
            for (mix, label) in [(STAND, "stand"), (CROUCH, "crouch"), (PRONE, "prone")] {
                for step in 0..=10 {
                    let pitch = -1.5 + 0.3 * step as f32;
                    for (speed, aim, what) in [(0.0, 0.0, "ready"), (0.0, 1.0, "aimed"), (4.6, 0.0, "sprint")] {
                        if mix != STAND && what == "sprint" {
                            continue;
                        }
                        let m = misses(kind, mix, pitch, speed, aim, ReloadMotion::IDLE);
                        let steep = pitch > 1.1 && mix != STAND;
                        let allowed = [if steep { 0.05 } else { 0.002 }, 0.002];
                        for side in 0..2 {
                            assert!(m[side] < allowed[side], "{kind:?} {label} {what} pitch {pitch}: hand {side} misses by {:.1} mm", m[side] * 1000.0);
                            if m[side] > worst[side].0 {
                                worst[side] = (m[side], format!("{kind:?} {label} {what} pitch {pitch}"));
                            }
                        }
                    }
                }
            }
        }
        assert!(worst[1].0 < 0.002, "right hand: {:?}", worst[1]);
    }

    #[test]
    fn the_left_hand_reaches_the_magazine_through_a_whole_reload() {
        for kind in WeaponKind::ALL {
            for step in 0..=20 {
                let reload = crate::reload::reload_motion(step as f32 / 20.0);
                let m = misses(kind, STAND, 0.0, 0.0, 0.0, reload);
                assert!(m[0] < 0.002 && m[1] < 0.002, "{kind:?} at {step}/20: {m:?}");
            }
        }
    }

    #[test]
    fn the_magazine_in_the_palm_meets_the_magazine_in_the_gun() {
        for kind in WeaponKind::ALL {
            let full = ReloadMotion { reach: 1.0, pull: 1.0, ..ReloadMotion::IDLE };
            let palm = left_palm(kind, full).pose();
            let carried = palm * magazine_in_palm(kind);
            let seated_out = hold(kind).magazine.out;
            assert!(carried.position.distance(seated_out) < 1e-5, "{kind:?}");
            assert!(carried.rotation.angle() < 1e-4, "{kind:?}");
        }
    }
}

