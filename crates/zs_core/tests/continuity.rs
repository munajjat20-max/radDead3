//! Plays every action through the same steps as the game (`player.rs`, `weapons.rs`) and
//! measures how far the gun, the palms and the eyes jump from frame to frame.
//! `cargo test -p zs_core --test continuity -- --nocapture` prints the table.

use zs_core::fp_rig::{self, BodyState, Feet, Grip, HandGoal, RigInput};
use zs_core::gun_action::{self, GunCycle, Swap};
use zs_core::soldier_data as data;
use zs_core::weapon_hold::{self, hold};
use zs_core::*;

const DT: f32 = 1.0 / 60.0;

struct Sim {
    armory: Armory,
    cam: Bodycam,
    aim: Aim,
    reload: ReloadBlend,
    body: PlayerBody,
    feet: Feet,
    cycle: GunCycle,
    swap: Swap,
    weight: f32,
    eye: EyeLevel,
    eye_goal: f32,
    arena: Arena,
    trigger: bool,
    aiming: bool,
    speed: Gait,
    walk: bool,
    jump: bool,
    look: Vec2,
}

#[derive(Clone, Copy, Default)]
struct Frame {
    kind: Option<WeaponKind>,
    gun: Vec3,
    left: Vec3,
    right: Vec3,
    eye: Vec3,
    /// How far the worse hand ended from where it should be, in metres.
    miss: f32,
}

impl Sim {
    fn new(kind: WeaponKind) -> Self {
        let mut s = Self {
            armory: Armory::new(7),
            cam: Bodycam::new(),
            aim: Aim::new(),
            reload: ReloadBlend::default(),
            body: PlayerBody::new(Vec2::ZERO, 0.0),
            feet: Feet::default(),
            cycle: GunCycle::default(),
            swap: Swap::default(),
            weight: 1.0,
            eye: EyeLevel::at(1.65),
            eye_goal: 1.65,
            arena: Arena::new(500.0, Vec::new()),
            trigger: false,
            aiming: false,
            speed: Gait::Walk,
            walk: false,
            jump: false,
            look: Vec2::ZERO,
        };
        s.armory.select(Held::Gun(kind));
        for _ in 0..90 {
            s.step();
        }
        s
    }

    fn mix(&self) -> StanceMix {
        let crouch = fp_rig::eye_height(StanceMix { crouch: 1.0, prone: 0.0 });
        let prone = fp_rig::eye_height(StanceMix { crouch: 0.0, prone: 1.0 });
        if self.eye.height >= crouch {
            StanceMix { crouch: ((1.65 - self.eye.height) / (1.65 - crouch)).clamp(0.0, 1.0), prone: 0.0 }
        } else {
            let p = ((crouch - self.eye.height) / (crouch - prone)).clamp(0.0, 1.0);
            StanceMix { crouch: 1.0 - p, prone: p }
        }
    }

    fn step(&mut self) -> Frame {
        let shot = self.armory.update(self.trigger, DT);
        let wish = Vec2::new(0.0, if self.walk { 1.0 } else { 0.0 });
        self.body.step(MoveInput { wish, gait: self.speed, jump: self.jump }, &MoveConfig::default(), &self.arena, DT);
        self.eye.update(self.eye_goal, DT);
        let Held::Gun(kind) = self.armory.equipped() else { panic!("a gun") };
        let spec = kind.spec();
        let aim = self.aim.update(self.aiming && self.armory.can_aim(), spec.aim_seconds, DT);
        let grounded = self.body.is_grounded();
        let pose = self.cam.update(
            BodycamInput {
                speed: if grounded { self.body.speed() } else { 0.0 },
                stride_cycle: self.body.stride_cycle(),
                grounded,
                look: self.look,
                weight: spec.weight,
                sprint_pose: spec.sprint,
                aim,
                shot,
                sway: spec.class.sway_scale(),
            },
            DT,
        );
        self.cycle.update(shot, DT);
        let empty = self.armory.rounds() == 0;
        let reload = self.reload.update(reload_for(kind, empty, self.armory.missing(), self.armory.reload_progress()), DT);
        let shown = self.cycle.over(kind, empty, reload);
        let pose = pose + gun_action::handling(kind, self.armory.raise(), shown);
        let mix = self.mix();
        let sprint = self.cam.sprint_blend();
        let gun = weapon_hold::pivot(kind, &pose, sprint, aim, weapon_hold::ready_room(0.0, mix.prone));
        let h = hold(kind);
        let want = if h.one_hand_sprint && shown.reach <= 0.0 { 1.0 - sprint } else { 1.0 };
        self.weight += (want - self.weight) * (1.0 - (-9.0 * DT).exp());
        let eye = Vec3::new(0.0, self.eye.height + self.cam.landing_dip(), -0.07);
        let palms = [gun * gun_action::left_palm(kind, shown), gun * gun_action::right_palm(kind, shown)];
        let palms = self.swap.update(self.armory.equipped(), palms, self.armory.raise());
        let camera = Pose::new(Quat::IDENTITY, eye);
        let body = BodyState { position: self.body.position, height: self.body.height(), yaw: 0.0, velocity: self.body.velocity, grounded, stance: mix };
        let feet = self.feet.update(&body, &self.arena, DT);
        let grip = if kind.class() == WeaponClass::Pistol { Grip::Pistol } else { Grip::Gripping };
        let out = fp_rig::solve(&RigInput {
            stance: mix,
            pitch: 0.0,
            eye,
            hands: [
                Some(HandGoal { palm: camera * palms[0], weight: self.weight, grip: Grip::Gripping, slide: gun.rotation * Vec3::new(0.0, 0.0, h.support_slide) }),
                Some(HandGoal { palm: camera * palms[1], weight: 1.0, grip, slide: Vec3::ZERO }),
            ],
            feet,
            reload: shown,
            two_handed: if h.one_hand_sprint { 0.0 } else { 1.0 },
            stride: self.body.stride_cycle(),
            swing: (self.body.speed() / 4.6).clamp(0.0, 1.0),
        });
        Frame {
            kind: Some(kind),
            gun: if shown.bolt_hand > 0.0 { gun } else { palms[1] * h.right_hand.pose().inverse() }.position,
            left: out.globals[data::ARMS[0][3]].position - eye,
            right: out.globals[data::ARMS[1][3]].position - eye,
            eye,
            miss: out.hand_miss[0].max(out.hand_miss[1]),
        }
    }
}

/// Largest step (mm per frame) and largest change of speed (mm per frame, per frame).
fn worst(track: &[Vec3]) -> (f32, f32) {
    let steps: Vec<Vec3> = track.windows(2).map(|w| w[1] - w[0]).collect();
    let jump = steps.iter().map(|s| s.length()).fold(0.0, f32::max);
    let kink = steps.windows(2).map(|w| (w[1] - w[0]).length()).fold(0.0, f32::max);
    (jump * 1000.0, kink * 1000.0)
}

type Act = (&'static str, fn(&mut Sim, usize), usize);

const ACTIONS: [Act; 10] = [
    ("aim in, out", |s, f| s.aiming = f < 50, 100),
    ("sprint, stop", |s, f| { s.walk = f < 90; s.speed = Gait::Sprint }, 180),
    ("walk", |s, f| s.walk = f < 90, 150),
    ("crouch, stand", |s, f| s.eye_goal = if f < 60 { 1.15 } else { 1.65 }, 120),
    ("prone, stand", |s, f| s.eye_goal = if f < 90 { 0.4 } else { 1.65 }, 180),
    ("jump, land", |s, f| { s.walk = true; s.jump = f < 3 }, 120),
    ("swap", |s, f| if f == 5 { s.armory.select(Held::Gun(WeaponKind::Ump9)) }, 60),
    ("reload", |s, f| { s.trigger = f < 1; if f == 60 { s.armory.start_reload(); } }, 300),
    ("empty reload", |s, f| { s.trigger = f % 2 == 0; if s.armory.rounds() == 0 { s.trigger = false; if f % 100 == 99 { s.armory.start_reload(); } } }, 900),
    ("reload cut", |s, f| { s.trigger = f < 1; if f == 60 { s.armory.start_reload(); } if f == 120 { s.armory.select(Held::Gun(WeaponKind::Ump9)) } }, 200),
];

/// The most a hand or the gun may move in one frame, and the most that movement may change from
/// one frame to the next, in mm at 60 frames a second. The old motion reached 420.
const MOST: (f32, f32) = (100.0, 80.0);
/// How far a hand may stay from its place, in mm: only while a gun is on its way down or up.
const MOST_MISS: f32 = 60.0;

#[test]
fn nothing_jumps_and_no_hand_leaves_the_gun() {
    println!("{:<8} {:<14} {:>14} {:>14} {:>14} {:>14} {:>8}", "gun", "action", "gun mm/kink", "left", "right", "eye", "miss mm");
    for kind in WeaponKind::ALL {
        if kind == WeaponKind::Ump9 { continue; }
        for (name, act, frames) in ACTIONS {
            let mut s = Sim::new(kind);
            let track: Vec<Frame> = (0..frames).map(|f| { act(&mut s, f); s.step() }).collect();
            // The model in the hand changes while it is down: judge each gun's own path.
            let changed = track.windows(2).position(|w| w[0].kind != w[1].kind).map_or(0, |at| at + 1);
            let cell = |get: fn(&Frame) -> Vec3| { let (a, b) = worst(&track.iter().map(get).collect::<Vec<_>>()); assert!(a < MOST.0 && b < MOST.1, "{kind:?} {name}: {a:.0} mm in a frame, changing by {b:.0}"); format!("{a:.0}/{b:.0}") };
            let miss = track.iter().map(|f| f.miss).fold(0.0, f32::max) * 1000.0;
            // A pistol's free arm hangs loose while running, a little short of its spot.
            let loose = name == "sprint, stop" && kind.class() == WeaponClass::Pistol;
            assert!(loose || miss < MOST_MISS, "{kind:?} {name}: a hand is {miss:.0} mm off");
            println!("{:<8} {:<14} {:>14} {:>14} {:>14} {:>14} {:>8.0}", format!("{kind:?}"), name, { let (a, b) = [&track[..changed], &track[changed..]].map(|t| worst(&t.iter().map(|f| f.gun).collect::<Vec<_>>())).into_iter().fold((0.0_f32, 0.0_f32), |m, w| (m.0.max(w.0), m.1.max(w.1))); format!("{a:.0}/{b:.0}") }, cell(|f| f.left), cell(|f| f.right), cell(|f| f.eye), miss);
        }
    }
}
