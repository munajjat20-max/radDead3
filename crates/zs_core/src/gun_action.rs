//! What a gun's own parts do, and the hands that work them: the slide, pump or bolt cycling
//! after a shot, the palms on the magazine, the bolt handle and the bolt release, and how the
//! gun tips over while it is reloaded, drawn and put away.
//!
//! [`crate::reload`] says how far through each move a reload is. This module turns that into
//! places on the gun. Points are in gun space (see [`crate::weapon_hold`]), read off the meshes.

use crate::bodycam::BodycamPose;
use crate::math3::{Pose, Quat, Vec3};
use crate::reload::{ReloadMotion, ramp};
use crate::weapon::{Held, Shot, WeaponClass, WeaponKind};
use crate::weapon_hold::hold;

/// How far a magazine that rocks out (the AK's) tips forward on its way, in radians.
const ROCK: f32 = 0.5;
/// How far a hand swings out from the gun on its way to the bolt handle, in metres.
const REACH_ROUND: f32 = 0.035;
/// How far the AWM's bolt handle lifts, in radians.
const BOLT_LIFT: f32 = 1.0;
/// How far the trigger moves back when pulled, in metres.
const TRIGGER_TRAVEL: f32 = 0.004;
/// Seconds the trigger stays back after a shot.
const TRIGGER_SECONDS: f32 = 0.09;

/// How far the slide, bolt or pump of `kind` travels from closed to fully back.
pub fn travel(kind: WeaponKind) -> Vec3 {
    let back = match kind {
        WeaponKind::M1911 => 0.045,
        WeaponKind::Glock19 => 0.040,
        WeaponKind::Ak47 => 0.075,
        WeaponKind::M4 => 0.060,
        WeaponKind::Shotgun | WeaponKind::Awm => 0.085,
        WeaponKind::Marten | WeaponKind::Ump9 => 0.050,
    };
    Vec3::new(0.0, 0.0, back)
}

/// The slide of a pistol stays back on an empty magazine.
fn locks_open(kind: WeaponKind) -> bool {
    kind.class() == WeaponClass::Pistol
}

/// Follows the last shot, to cycle the gun after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GunCycle {
    kind: Option<WeaponKind>,
    since: f32,
}

impl Default for GunCycle {
    fn default() -> Self {
        Self { kind: None, since: f32::MAX }
    }
}

impl GunCycle {
    /// Moves on by `dt` seconds, starting again on a new `shot`.
    pub fn update(&mut self, shot: Option<Shot>, dt: f32) {
        self.since += dt;
        if let Some(shot) = shot {
            *self = Self { kind: Some(shot.kind), since: 0.0 };
        }
    }

    /// Adds the cycling of `kind` to `reload`. `empty` is a gun with no rounds left.
    #[must_use]
    pub fn over(&self, kind: WeaponKind, empty: bool, reload: ReloadMotion) -> ReloadMotion {
        let mut shown = reload;
        if self.kind == Some(kind) {
            let shot = after_shot(kind, self.since);
            shown.bolt = shown.bolt.max(shot.bolt);
            shown.turn = shown.turn.max(shot.turn);
            shown.bolt_hand = shown.bolt_hand.max(shot.bolt_hand);
        }
        // A reload moves the slide itself; `reach` or `pull` says one is under way.
        if empty && locks_open(kind) && reload == ReloadMotion::IDLE {
            shown.bolt = 1.0;
        }
        shown
    }

    /// How far back the trigger is, in metres.
    pub fn trigger(&self, kind: WeaponKind) -> f32 {
        if self.kind == Some(kind) && self.since < TRIGGER_SECONDS { TRIGGER_TRAVEL } else { 0.0 }
    }
}

/// The parts and the right hand `t` seconds after a shot.
fn after_shot(kind: WeaponKind, t: f32) -> ReloadMotion {
    let there_and_back = |out: (f32, f32), home: (f32, f32)| ramp(t, out.0, out.1) - ramp(t, home.0, home.1);
    let mut m = ReloadMotion::IDLE;
    match kind {
        // Worked by hand: every one of these fits inside the gun's `shot_interval`.
        WeaponKind::Shotgun => m.bolt = there_and_back((0.26, 0.42), (0.46, 0.64)),
        WeaponKind::Awm => {
            m.bolt_hand = there_and_back((0.20, 0.44), (1.02, 1.32));
            m.turn = there_and_back((0.44, 0.54), (0.90, 1.00));
            m.bolt = there_and_back((0.54, 0.68), (0.73, 0.89));
        }
        // Back in a frame, held long enough to be seen at 30 frames a second, home again.
        _ => m.bolt = if t < 0.035 { 1.0 } else { 1.0 - ramp(t, 0.035, 0.08) },
    }
    m
}

/// Where the magazine is in gun space when it is `pull` of the way out.
pub fn magazine_pose(kind: WeaponKind, pull: f32) -> Pose {
    let out = hold(kind).magazine.out * pull;
    if kind != WeaponKind::Ak47 {
        return Pose::new(Quat::IDENTITY, out);
    }
    // The AK's hooks at the front: it tips about its front top corner before it drops away.
    let hook = Vec3::new(0.0, 0.02, -0.19);
    let tip = ROCK * (std::f32::consts::PI * pull.clamp(0.0, 1.0)).sin();
    let turn = Quat::from_rotation_x(-tip);
    Pose::new(turn, out + hook - turn * hook)
}

/// Where the left palm works the gun's own control: the bolt release or charging handle.
fn control(kind: WeaponKind, bolt: f32) -> Vec3 {
    match kind {
        WeaponKind::M4 => Vec3::new(-0.045, 0.045, -0.16),
        WeaponKind::Ump9 => Vec3::new(-0.050, 0.095, -0.24) + travel(kind) * bolt,
        WeaponKind::Marten => Vec3::new(-0.070, 0.056, -0.195) + travel(kind) * bolt,
        _ => hold(kind).left_hand.offset,
    }
}

/// How the left palm is turned on the magazine of `kind` and on its control: facing right with
/// the thumb up round a magazine that hangs under the gun, otherwise as it holds the fore-end.
fn grasp(kind: WeaponKind) -> Quat {
    match kind {
        WeaponKind::Ak47 | WeaponKind::M4 | WeaponKind::Ump9 | WeaponKind::Marten | WeaponKind::Awm => Quat::from_euler_yxz(-0.35, 0.35, 0.15),
        _ => hold(kind).left_hand.pose().rotation,
    }
}

/// The magazine relative to the left palm that carries it to and from the pouch.
pub fn magazine_in_palm(kind: WeaponKind) -> Pose {
    let out = ReloadMotion { reach: 1.0, pull: 1.0, ..ReloadMotion::IDLE };
    left_palm(kind, out).inverse() * magazine_pose(kind, 1.0)
}

fn blend(a: Pose, b: Pose, t: f32) -> Pose {
    Pose::new(a.rotation.slerp(b.rotation, t), a.position.lerp(b.position, t))
}

/// The left palm in gun space: on the fore-end (riding the pump), on the magazine or on the
/// gun's control. The trip to the pouch is the body's (`fp_rig`).
pub fn left_palm(kind: WeaponKind, m: ReloadMotion) -> Pose {
    let h = hold(kind);
    let mut fore = h.left_hand.pose();
    if kind == WeaponKind::Shotgun {
        fore.position += travel(kind) * m.bolt;
    }
    if m.reach <= 0.0 {
        return fore;
    }
    let on_magazine = magazine_pose(kind, m.pull) * Pose::new(grasp(kind), h.magazine.hand);
    let on_control = Pose::new(grasp(kind), control(kind, m.bolt));
    blend(fore, blend(on_magazine, on_control, m.control), m.reach)
}

/// The right palm in gun space: on the grip, or on the bolt handle.
pub fn right_palm(kind: WeaponKind, m: ReloadMotion) -> Pose {
    let grip = hold(kind).right_hand.pose();
    if m.bolt_hand <= 0.0 {
        return grip;
    }
    // The knob, and the palm from it: behind and outside, fingers forward round it.
    let knob = match kind {
        WeaponKind::Awm => bolt_pose(kind, m).transform_point(Vec3::new(0.031, 0.013, -0.059)),
        _ => Vec3::new(0.034, 0.055, -0.045) + travel(kind) * m.bolt,
    };
    let palm = Pose::new(Quat::from_euler_yxz(0.45, -0.1, -0.35), knob + Vec3::new(0.022, -0.012, 0.045));
    let mut at = blend(grip, palm, m.bolt_hand);
    at.position.x += REACH_ROUND * 4.0 * m.bolt_hand * (1.0 - m.bolt_hand);
    at
}

/// The slide, pump or bolt relative to where it sits closed, in gun space.
pub fn bolt_pose(kind: WeaponKind, m: ReloadMotion) -> Pose {
    let slid = travel(kind) * m.bolt;
    if kind != WeaponKind::Awm {
        return Pose::new(Quat::IDENTITY, slid);
    }
    // The handle lifts about the bolt's own axis.
    let axis = Vec3::new(-0.0035, 0.0155, 0.0);
    let turn = Quat::from_rotation_z(BOLT_LIFT * m.turn);
    Pose::new(turn, axis - turn * axis + slid)
}

/// How the gun is moved off its place while it is reloaded, drawn or put away: `raise` is
/// `Armory::raise`. Adds to the bodycam's own pose.
pub fn handling(kind: WeaponKind, raise: f32, m: ReloadMotion) -> BodycamPose {
    let class = kind.class();
    // Tipped so the magazine well (or the loading port) turns toward the hand coming up to it.
    let tipped = match (kind, class) {
        (_, WeaponClass::Pistol) => BodycamPose { x: -0.03, y: 0.03, z: 0.03, pitch: 0.30, roll: -0.30, ..BodycamPose::default() },
        (WeaponKind::Shotgun, _) => BodycamPose { x: -0.06, y: 0.02, z: 0.02, pitch: 0.22, roll: -0.50, ..BodycamPose::default() },
        // High enough that the magazine changes in the lower half of the view, not under it.
        _ => BodycamPose { x: -0.08, y: 0.075, z: -0.01, pitch: 0.26, roll: -0.55, ..BodycamPose::default() },
    };
    // Working the bolt by hand rocks the gun a little the other way and dips the muzzle.
    let worked = BodycamPose { pitch: -0.03, roll: 0.10, z: 0.012 * m.bolt, ..BodycamPose::default() };
    // A pistol comes up from the hip, a long gun swings up off its sling.
    let away = if class == WeaponClass::Pistol {
        BodycamPose { x: 0.05, y: -0.35, z: 0.06, pitch: -0.9, ..BodycamPose::default() }
    } else {
        BodycamPose { x: -0.08, y: -0.36, z: 0.10, pitch: -0.75, yaw: 0.10, roll: 0.20, ..BodycamPose::default() }
    };
    tipped * m.tilt + worked * m.bolt_hand + away * (1.0 - ramp(raise, 0.0, 1.0))
}

/// Keeps both palms moving smoothly while one gun is swapped for another: the new gun's holds
/// are somewhere else, so on the way up the hands travel there from where they were.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Swap {
    held: Option<Held>,
    from: Option<[Pose; 2]>,
    shown: [Pose; 2],
}

impl Swap {
    /// The palms (left, right) to show for `held`, whose own places are `palms`; `raise` is
    /// `Armory::raise`.
    pub fn update(&mut self, held: Held, palms: [Pose; 2], raise: f32) -> [Pose; 2] {
        if self.held.is_some_and(|before| before != held) {
            self.from = Some(self.shown);
        }
        self.held = Some(held);
        if raise >= 1.0 {
            self.from = None;
        }
        let up = ramp(raise, 0.0, 1.0);
        self.shown = match self.from {
            Some(from) => std::array::from_fn(|i| blend(from[i], palms[i], up)),
            None => palms,
        };
        self.shown
    }
}

/// How hard the gun is knocked between two frames of a reload: a magazine seated, the bolt
/// hitting either end. 0 for none; feed it to `Bodycam::nudge`.
pub fn knock(before: ReloadMotion, now: ReloadMotion) -> f32 {
    let mut size = 0.0;
    if before.pull > 0.0 && now.pull <= 0.0 && now.reach > 0.5 {
        size += 0.30;
    }
    if before.bolt < 1.0 && now.bolt >= 1.0 {
        size -= 0.15;
    }
    if before.bolt > 0.0 && now.bolt <= 0.0 {
        size += 0.22;
    }
    size
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reload::reload_for;
    use crate::weapon::Armory;

    #[test]
    fn every_gun_is_closed_again_before_it_can_fire_next() {
        for kind in WeaponKind::ALL {
            let end = after_shot(kind, kind.spec().shot_interval);
            let slow = end.bolt > 0.3 || end.bolt_hand > 0.0 || end.turn > 0.0;
            assert!(!slow, "{kind:?}: {end:?}");
            assert_eq!(after_shot(kind, 5.0), ReloadMotion::IDLE);
        }
    }

    #[test]
    fn the_bolt_only_moves_with_the_handle_up_and_the_hand_on_it() {
        for step in 0..300 {
            let m = after_shot(WeaponKind::Awm, step as f32 * 0.005);
            assert!(m.bolt <= 0.0 || m.turn > 0.999, "{m:?}");
            assert!(m.turn <= 0.0 || m.bolt_hand > 0.999, "{m:?}");
        }
    }

    #[test]
    fn an_empty_pistol_locks_open_and_a_rifle_does_not() {
        let cycle = GunCycle::default();
        assert!(cycle.over(WeaponKind::M1911, true, ReloadMotion::IDLE).bolt > 0.99);
        assert_eq!(cycle.over(WeaponKind::M1911, false, ReloadMotion::IDLE), ReloadMotion::IDLE);
        assert_eq!(cycle.over(WeaponKind::Ak47, true, ReloadMotion::IDLE), ReloadMotion::IDLE);
    }

    #[test]
    fn a_shot_cycles_only_the_gun_that_fired() {
        let mut armory = Armory::new(1);
        armory.select(Held::Gun(WeaponKind::Ak47));
        let shot = (0..200).find_map(|_| armory.update(true, 0.02)).expect("fires");
        let mut cycle = GunCycle::default();
        cycle.update(Some(shot), 0.02);
        assert!(cycle.over(WeaponKind::Ak47, false, ReloadMotion::IDLE).bolt > 0.9);
        assert_eq!(cycle.over(WeaponKind::M4, false, ReloadMotion::IDLE), ReloadMotion::IDLE);
    }

    #[test]
    fn the_magazine_is_seated_and_carried_square_and_only_the_ak_tips() {
        for kind in WeaponKind::ALL {
            for (pull, at) in [(0.0, Vec3::ZERO), (1.0, hold(kind).magazine.out)] {
                let pose = magazine_pose(kind, pull);
                assert!(pose.position.distance(at) < 1e-4 && pose.rotation.angle() < 1e-3, "{kind:?} {pull}");
            }
            assert_eq!(magazine_pose(kind, 0.5).rotation.angle() > 0.3, kind == WeaponKind::Ak47);
        }
    }

    #[test]
    fn the_palms_rest_where_the_hold_says() {
        for kind in WeaponKind::ALL {
            assert_eq!(left_palm(kind, ReloadMotion::IDLE), hold(kind).left_hand.pose());
            assert_eq!(right_palm(kind, ReloadMotion::IDLE), hold(kind).right_hand.pose());
        }
    }

    #[test]
    fn a_swap_carries_the_hands_over_without_a_jump() {
        let palms = |x: f32| [Pose::new(Quat::IDENTITY, Vec3::new(x, 0.0, 0.0)); 2];
        let (old, new) = (Held::Gun(WeaponKind::Ak47), Held::Gun(WeaponKind::M1911));
        let mut swap = Swap::default();
        assert_eq!(swap.update(old, palms(0.3), 0.0), palms(0.3));
        assert_eq!(swap.update(new, palms(0.0), 0.0), palms(0.3), "starts where the hands were");
        let half = swap.update(new, palms(0.0), 0.5)[0].position.x;
        assert!((half - 0.15).abs() < 1e-5);
        assert_eq!(swap.update(new, palms(0.0), 1.0), palms(0.0));
        assert_eq!(swap.update(new, palms(0.1), 0.9), palms(0.1), "only a change of gun is bridged");
    }

    #[test]
    fn a_reload_knocks_the_gun_when_the_magazine_seats() {
        let mut last = ReloadMotion::IDLE;
        let mut knocks = 0;
        for step in 0..=300 {
            let now = reload_for(WeaponKind::Ak47, false, 10, step as f32 / 300.0);
            knocks += usize::from(knock(last, now) > 0.0);
            last = now;
        }
        assert_eq!(knocks, 1);
    }
}
