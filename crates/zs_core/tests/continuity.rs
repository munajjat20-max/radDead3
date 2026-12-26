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

/// The same for the zombies: every kind goes from every movement to every other one, through the
/// same [`zombie_pose::Figure`] the game shows, and no bone may turn or move too far in a frame.
mod zombies {
    use super::DT;
    use std::f32::consts::TAU;
    use zs_core::attack::{AttackStyle, Blows, step_in_to, style_for, swing_at, swing_seconds};
    use zs_core::hit::{Reaction, STYLES};
    use zs_core::math::forward;
    use zs_core::skeleton::{Joint, Side};
    use zs_core::zombie_pose::{BONES, Doing, Figure, HEAD, SHOULDER, THIGH, WALKER, strikers};
    use zs_core::*;

    const FALL: f32 = 0.6;
    const LIE: f32 = 1.2;
    const RISE: f32 = 1.3;

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Act {
        Idle,
        Walk,
        Run,
        Turn,
        Stop,
        Attack,
        Hit(Zone),
        Reel,
        Fall,
        Down,
        GetUp,
        Death,
    }

    fn acts() -> Vec<Act> {
        let mut all = vec![Act::Idle, Act::Walk, Act::Run, Act::Turn, Act::Stop, Act::Attack];
        all.extend(Zone::ALL.map(Act::Hit));
        all.extend([Act::Reel, Act::Fall, Act::Down, Act::GetUp, Act::Death]);
        all
    }

    /// A zombie moved by hand, with the timings of the real brain.
    struct Actor {
        variant: Variant,
        figure: Figure,
        at: Vec2,
        yaw: f32,
        velocity: Vec2,
        state: ZombieState,
        attacking: Option<f32>,
        down: Option<f32>,
        dead: bool,
        reactions: Vec<Reaction>,
        wounds: [f32; Zone::COUNT],
        slope: Vec2,
        rng: Rng,
        /// Seconds a frame takes.
        dt: f32,
    }

    impl Actor {
        fn new(variant: Variant, slope: Vec2) -> Self {
            Self::at_rate(variant, slope, DT)
        }

        fn at_rate(variant: Variant, slope: Vec2, dt: f32) -> Self {
            let mut actor = Self {
                figure: Figure::new(&variant, 0.0),
                variant,
                at: Vec2::ZERO,
                yaw: 0.0,
                velocity: Vec2::ZERO,
                state: ZombieState::Idle,
                attacking: None,
                down: None,
                dead: false,
                reactions: Vec::new(),
                wounds: [0.0; Zone::COUNT],
                slope,
                rng: Rng::new(variant.attack_seed),
                dt,
            };
            for _ in 0..30 {
                actor.step();
            }
            actor
        }

        fn floor(&self, at: Vec2) -> f32 {
            self.slope.dot(at)
        }

        fn posture(&self) -> (Posture, f32) {
            match self.down {
                None => (Posture::Upright, 0.0),
                Some(t) if t < FALL => (Posture::Falling, t / FALL),
                Some(t) if t < FALL + LIE || self.dead => (Posture::Down, (t - FALL) / LIE),
                Some(t) => (Posture::GettingUp, ((t - FALL - LIE) / RISE).min(1.0)),
            }
        }

        fn speed(&self, chase: bool) -> f32 {
            (if chase { 1.38 } else { 0.4025 }) * self.variant.speed
        }

        fn hit(&mut self, zone: Zone, strength: f32) {
            let (style, way) = (self.rng.next_u32() % u32::from(STYLES), self.rng.next_u32() as f32);
            let direction = Vec2::new(way.sin(), way.cos());
            self.reactions.push(Reaction { zone, direction, strength, age: 0.0, repeat: 0, style: style as u8, twist: way.sin() });
        }

        /// Starts `act`, the way the brain does: at once.
        fn start(&mut self, act: Act) {
            self.attacking = None;
            self.state = ZombieState::Idle;
            self.velocity = Vec2::ZERO;
            match act {
                Act::Walk | Act::Hit(_) => self.velocity = forward(self.yaw) * self.speed(false),
                Act::Run => {
                    self.state = ZombieState::Chase;
                    self.velocity = forward(self.yaw) * self.speed(true);
                }
                Act::Attack => {
                    self.state = ZombieState::Attack;
                    self.attacking = Some(0.0);
                }
                Act::Fall | Act::Down | Act::Death if self.down.is_none() => {
                    self.down = Some(0.0);
                    self.reactions.clear();
                }
                _ => {}
            }
            if let Act::Hit(zone) = act {
                self.hit(zone, 1.2);
            }
            if act == Act::Reel {
                self.hit(Zone::Chest, 1.8);
                self.velocity = forward(self.yaw) * -1.2;
            }
            self.dead |= act == Act::Death;
        }

        fn step(&mut self) {
            self.at = self.at + self.velocity * self.dt;
            let (posture, progress) = self.posture();
            let doing = Doing {
                at: self.at,
                yaw: self.yaw,
                velocity: self.velocity,
                state: self.state,
                attacking: self.attacking,
                posture,
                progress,
                fall: (forward(self.yaw + self.variant.phase * TAU), 2.5),
                reactions: &self.reactions,
                wounds: &self.wounds,
                water: 0.0,
                crawling: false,
            };
            let slope = self.slope;
            self.figure.update(&doing, &self.variant, &|at| slope.dot(at), true, self.dt);
            for r in &mut self.reactions {
                r.age += self.dt;
            }
            self.reactions.retain(|r| r.age < 1.0);
            if let Some(t) = &mut self.attacking {
                *t += self.dt;
            }
            if let Some(t) = &mut self.down {
                *t += self.dt;
                if !self.dead && *t >= FALL + LIE + RISE {
                    self.down = None;
                }
            }
        }

        /// Plays `act` for about `seconds`, handing every frame to `see`.
        fn play(&mut self, act: Act, seconds: f32, see: &mut dyn FnMut(&Self)) {
            // It has to get up before it can do anything on its feet.
            while self.down.is_some() && !self.dead && !matches!(act, Act::Fall | Act::Down | Act::GetUp | Act::Death) {
                self.step();
                see(self);
            }
            self.start(act);
            let mut left = seconds;
            if act == Act::Down {
                left = FALL + 0.6;
            }
            if act == Act::GetUp && self.down.is_none() {
                self.down = Some(0.0);
                left = FALL + LIE + 0.6 * RISE;
            } else if act == Act::GetUp {
                left = (FALL + LIE + 0.6 * RISE - self.down.unwrap_or(0.0)).max(0.1);
            }
            while left > 0.0 {
                if act == Act::Turn {
                    self.yaw += 3.0 * self.dt;
                }
                self.step();
                see(self);
                left -= self.dt;
            }
        }
    }

    /// All but the crawler, which has no legs and is tested in `crawl.rs`.
    fn walking_kinds() -> impl Iterator<Item = Archetype> {
        Archetype::ALL.into_iter().filter(|&kind| kind != Archetype::Crawler)
    }

    /// Some of every kind, of every size and style.
    fn cast(each: usize, seed: u32) -> Vec<Variant> {
        let mut rng = Rng::new(seed);
        walking_kinds().flat_map(|kind| (0..each).map(|_| Variant::roll(kind, &mut rng)).collect::<Vec<_>>()).collect()
    }

    /// The largest turn (radians) and move (metres) of any bone from one frame to the next.
    #[derive(Default, Clone, Copy)]
    struct Worst {
        turn: (f32, usize),
        shift: (f32, usize),
    }

    fn jumps(actor: &mut Actor, act: Act, seconds: f32, last: &mut Option<([Quat; BONES], [Vec3; BONES])>) -> Worst {
        let mut worst = Worst::default();
        actor.play(act, seconds, &mut |a| {
            let shape = a.figure.shape().expect("a pose");
            let at = shape.globals().map(|p| p.position * a.variant.scale);
            assert!(at.iter().all(|p| p.is_finite()));
            if let Some((turns, spots)) = last {
                for i in 0..BONES {
                    let (turn, shift) = (turns[i].angle_to(shape.turns[i]), spots[i].distance(at[i]));
                    if turn > worst.turn.0 { worst.turn = (turn, i); }
                    if shift > worst.shift.0 { worst.shift = (shift, i); }
                }
            }
            *last = Some((shape.turns, at));
        });
        worst
    }

    /// The most a joint may turn in one frame of 1/60 s, in radians. The knee of a runner's
    /// swinging leg and the arm of a strike do 15 to 18 rad/s, which is 0.25 to 0.3 a frame, and
    /// an ankle put down in a hurry a little more; a pose that snapped into another would show far
    /// more (the old change to a fall did 1.5 and over).
    const MOST_TURN: f32 = 0.36;
    /// The most a bone may move against the body in that frame, in metres: of its own accord, and
    /// when a bullet strikes or knocks it down. The hand is always the furthest: a
    /// strike or a fall throws it at 13 m/s at most, a hard hit in the middle of a swing at 18.
    const MOST_SHIFT: (f32, f32) = (0.24, 0.32);

    #[test]
    fn no_zombie_jumps_between_any_two_movements() {
        let mut table: Vec<(Act, Act, Worst, Archetype)> = Vec::new();
        for variant in cast(2, 5) {
            for from in acts() {
                for to in acts() {
                    // The dead stay down, and nothing falls that is down already.
                    if from == Act::Death || from == to || (matches!(from, Act::Down | Act::GetUp) && matches!(to, Act::Fall | Act::Down)) {
                        continue;
                    }
                    let mut actor = Actor::new(variant, Vec2::new(0.1, 0.2));
                    let mut last = None;
                    jumps(&mut actor, from, 0.55, &mut last);
                    let worst = jumps(&mut actor, to, 0.8, &mut last);
                    table.push((from, to, worst, variant.archetype));
                }
            }
        }
        for to in acts() {
            let of = |key: fn(&Worst) -> f32| table.iter().filter(|r| r.1 == to).max_by(|a, b| key(&a.2).total_cmp(&key(&b.2))).expect("rows");
            let (t, s) = (of(|w| w.turn.0), of(|w| w.shift.0));
            println!("to {to:?}: turn {:.2} rad ({} from {:?}, {:?}), move {:.0} mm ({} from {:?}, {:?})",
                t.2.turn.0, WALKER.bones[t.2.turn.1].name, t.0, t.3, s.2.shift.0 * 1000.0, WALKER.bones[s.2.shift.1].name, s.0, s.3);
            assert!(t.2.turn.0 < MOST_TURN, "to {to:?} from {:?}", t.0);
            let struck = matches!(to, Act::Hit(_) | Act::Reel | Act::Fall | Act::Down | Act::GetUp | Act::Death);
            assert!(s.2.shift.0 < if struck { MOST_SHIFT.1 } else { MOST_SHIFT.0 }, "to {to:?} from {:?}", s.0);
        }
    }

    /// The worst slide of a standing foot in one step, its worst distance from the ground, both
    /// in metres and measured on the posed leg, the number of steps, and the fastest turn of a leg
    /// joint in radians per second.
    fn feet(variant: Variant, slope: Vec2, dt: f32, acts: &[(Act, f32)]) -> (f32, f32, usize, f32) {
        let mut actor = Actor::at_rate(variant, slope, dt);
        let (mut slide, mut off, mut steps) = (0.0_f32, 0.0_f32, 0);
        let mut stood: [Option<Vec3>; 2] = [None; 2];
        let (mut last, mut fastest) = (None::<[Quat; BONES]>, 0.0_f32);
        for &(act, seconds) in acts {
            actor.play(act, seconds, &mut |a| {
                let shape = a.figure.shape().expect("a pose");
                let bones = shape.globals();
                if let Some(last) = last.replace(shape.turns) {
                    fastest = (THIGH[0]..BONES).map(|i| last[i].angle_to(shape.turns[i]) / dt).fold(fastest, f32::max);
                }
                let goals = a.figure.goals().expect("feet on the ground");
                let place = |p: Vec3| {
                    Quat::from_rotation_y(a.yaw + std::f32::consts::PI) * (p * a.variant.scale) + Vec3::new(a.at.x, a.figure.height().unwrap(), a.at.y)
                };
                for side in 0..2 {
                    if !goals[side].planted {
                        stood[side] = None;
                        continue;
                    }
                    let foot = bones[THIGH[side] + 2];
                    // Under the ankle and under the ball of the foot.
                    let ankle = WALKER.bones[THIGH[side] + 2].at.y;
                    let soles = [Vec3::new(0.0, -ankle, 0.0), Vec3::new(0.0, -ankle, 0.11)].map(|p| place(foot.transform_point(p)));
                    for p in soles {
                        off = off.max((p.y - a.floor(Vec2::new(p.x, p.z))).abs());
                    }
                    let first = *stood[side].get_or_insert_with(|| { steps += 1; soles[0] });
                    let now = first.distance(soles[0]);
                    slide = slide.max(now);
                }
            });
        }
        (slide, off, steps, fastest)
    }

    #[test]
    fn every_kind_stands_on_the_same_bones() {
        let bones = |kind: Archetype| {
            let mut actor = Actor::new(Variant::roll(kind, &mut Rng::new(4)), Vec2::ZERO);
            actor.play(Act::Idle, 0.2, &mut |_| {});
            let at = actor.figure.shape().expect("a pose").globals().map(|p| p.position);
            WALKER.bones.iter().enumerate().skip(1).map(|(i, rest)| at[i].distance(at[rest.parent])).collect::<Vec<_>>()
        };
        let walker = bones(Archetype::Walker);
        for kind in Archetype::ALL {
            for (i, (a, b)) in bones(kind).iter().zip(&walker).enumerate() {
                assert!((a - b).abs() < 1e-4, "{kind:?} {}: {a} against {b}", WALKER.bones[i + 1].name);
            }
        }
    }

    const FEET_ACTS: [(Act, f32); 7] = [(Act::Idle, 0.5), (Act::Walk, 4.0), (Act::Stop, 1.0), (Act::Run, 4.0), (Act::Turn, 1.5), (Act::Attack, 2.0), (Act::Walk, 1.0)];

    /// Many zombies of every kind at one frame rate: no leg turns faster than [`MOST_TURN`] allows
    /// between any two movements on foot, and no planted foot slides or leaves the ground.
    fn many_on_their_feet(rate: f32) {
        let (dt, crowd) = (1.0 / rate, cast(24, 11));
        let mut wrong = Vec::new();
        let on_foot = [Act::Idle, Act::Walk, Act::Run, Act::Turn, Act::Stop, Act::Attack, Act::Reel];
        for to in on_foot {
            let mut most = (0.0_f32, 0, Act::Idle, Archetype::Walker);
            for &variant in &crowd {
                for from in on_foot.into_iter().filter(|&from| from != to) {
                    let mut actor = Actor::at_rate(variant, Vec2::new(0.1, 0.2), dt);
                    let mut last = None;
                    jumps(&mut actor, from, 0.55, &mut last);
                    let (turn, bone) = jumps(&mut actor, to, 0.8, &mut last).turn;
                    if turn > most.0 { most = (turn, bone, from, variant.archetype); }
                }
            }
            println!("{rate} fps, to {to:?}: {:.1} rad/s ({} from {:?}, {:?})", most.0 * rate, WALKER.bones[most.1].name, most.2, most.3);
            if most.0 * rate >= MOST_TURN / DT { wrong.push(format!("to {to:?}: {most:?}")); }
        }
        for slope in [Vec2::ZERO, Vec2::new(0.0, 0.3), Vec2::new(0.0, -0.3), Vec2::new(0.3, 0.1)] {
            for kind in walking_kinds() {
                let worst = crowd.iter().filter(|v| v.archetype == kind).map(|&v| feet(v, slope, dt, &FEET_ACTS)).fold((0.0_f32, 0.0_f32, 0, 0.0_f32), |a, b| (a.0.max(b.0), a.1.max(b.1), a.2 + b.2, a.3.max(b.3)));
                println!("{rate} fps, {kind:?} on {slope:?}: slides {:.1} mm, {:.1} mm off the ground, {} steps, legs turn {:.1} rad/s", worst.0 * 1000.0, worst.1 * 1000.0, worst.2, worst.3);
                if worst.0 >= 0.02 || worst.1 >= 0.02 || worst.3 >= MOST_TURN / DT { wrong.push(format!("{kind:?} on {slope:?}: {worst:?}")); }
            }
        }
        assert!(wrong.is_empty(), "at {rate} fps: {wrong:#?}");
    }

    #[test]
    fn many_stay_on_their_feet_at_30_frames() {
        many_on_their_feet(30.0);
    }

    #[test]
    fn many_stay_on_their_feet_at_60_frames() {
        many_on_their_feet(60.0);
    }

    #[test]
    fn many_stay_on_their_feet_at_120_frames() {
        many_on_their_feet(120.0);
    }

    #[test]
    fn planted_feet_stay_put_on_the_flat_and_on_slopes() {
        for slope in [Vec2::ZERO, Vec2::new(0.0, 0.3), Vec2::new(0.0, -0.3), Vec2::new(0.3, 0.1)] {
            for kind in walking_kinds() {
                let mut worst = (0.0_f32, 0.0_f32, 0);
                for variant in cast(6, 11).into_iter().filter(|v| v.archetype == kind) {
                    let (slide, off, steps, _) = feet(variant, slope, DT, &FEET_ACTS);
                    worst = (worst.0.max(slide), worst.1.max(off), worst.2 + steps);
                }
                println!("{kind:?} on {slope:?}: slides {:.1} mm, {:.1} mm off the ground, {} steps", worst.0 * 1000.0, worst.1 * 1000.0, worst.2);
                assert!(worst.0 < 0.02 && worst.1 < 0.02, "{kind:?} on {slope:?}: {worst:?}");
                assert!(worst.2 > 60, "{kind:?} hardly steps: {}", worst.2);
            }
        }
    }

    /// Whether a striking hand (or the teeth) is on a standing player `distance` metres ahead, or
    /// would be if the player were `more` metres fatter.
    fn on_player(shape: &zombie_pose::Shape, variant: &Variant, style: AttackStyle, distance: f32, more: f32) -> bool {
        strikers(shape, variant, style).iter().any(|p| {
            p.x.hypot(p.z - distance) <= 0.35 + more && p.y >= 0.4 - more && p.y <= 1.9 + more
        })
    }

    /// Every swing of every kind, on a player from pressed close to the furthest an attacker lets
    /// one get: the blow lands when the shown hand (or teeth) is on the player, and never without.
    #[test]
    fn a_blow_lands_when_the_shown_hand_touches_and_not_without() {
        /// A hand that brushes the skin by less than this may count or not.
        const GRAZE: f32 = 0.02;
        const LATE: f32 = 0.033 + 1e-3;
        let distances: Vec<f32> = (0..19).map(|i| 0.7 + 0.05 * i as f32).collect();
        // Kind and swing: how often it landed and missed at each distance.
        let mut seen = std::collections::BTreeMap::<String, Vec<(u32, u32)>>::new();
        let mut wrong = Vec::new();
        let mut worst = 0.0_f32;
        for variant in cast(40, 21) {
            let length = swing_seconds(&variant);
            // Two bodies come no closer than this.
            let closest = 0.35 + 0.35 * variant.scale;
            let mut blows = vec![Blows::default(); distances.len()];
            // For each swing and distance: the first graze and the first touch of the strike, and the blow.
            let mut marks = vec![vec![[None::<f32>; 3]; distances.len()]; 3];
            Actor::new(variant, Vec2::ZERO).play(Act::Attack, 3.0 * length - DT, &mut |a| {
                // `step` has already moved the clock on.
                let time = a.attacking.unwrap() - DT;
                let (swing, phase) = swing_at(&a.variant, time);
                let style = style_for(&a.variant, swing);
                let shape = a.figure.shape().unwrap();
                let Some(marks) = marks.get_mut(swing as usize) else { return };
                for (i, &distance) in distances.iter().enumerate() {
                    // A hand that is raised to strike, or on its way back, is no blow.
                    let out = (0.35..=0.8).contains(&phase);
                    for (k, more) in [GRAZE, -GRAZE].into_iter().enumerate() {
                        if out && on_player(shape, &a.variant, style, distance, more) {
                            marks[i][k].get_or_insert(time);
                        }
                    }
                    if blows[i].land(&a.variant, time, distance) {
                        assert!(marks[i][2].is_none(), "two blows in one swing");
                        marks[i][2] = Some(time);
                    }
                }
            });
            for (swing, marks) in marks.iter().enumerate() {
                let name = format!("{:?} {:?}", variant.archetype, style_for(&variant, swing as u32));
                for (i, &[graze, touch, blow]) in marks.iter().enumerate().filter(|&(i, _)| distances[i] >= closest) {
                    let distance = distances[i];
                    let count = &mut seen.entry(name.clone()).or_insert_with(|| vec![(0_u32, 0_u32); distances.len()])[i];
                    let mut fault = |what: &str| wrong.push(format!("{name} from {distance:.2} m {what}: {graze:?} {touch:?} {blow:?}"));
                    match blow {
                        Some(blow) => {
                            count.0 += 1;
                            // How long after the touch it hurts (below 0: before it).
                            let late = match (graze, touch) {
                                (Some(graze), _) if blow < graze => blow - graze,
                                (_, Some(touch)) => (blow - touch).max(0.0),
                                _ => 0.0,
                            };
                            worst = worst.max(late.abs());
                            if graze.is_none() || late.abs() > LATE { fault("hurts without a touch then"); }
                            if blow - swing as f32 * length < 0.3 { fault("hardly winds up"); }
                        }
                        None => {
                            count.1 += 1;
                            if touch.is_some() { fault("touches and does not hurt"); }
                            if distance < step_in_to(variant.scale) + 0.05 { fault("misses from where it steps in to"); }
                        }
                    }
                }
            }
        }
        println!("share of swings that land from {distances:.2?} m");
        for (name, counts) in &seen {
            println!("{name:<20}{}", counts.iter().map(|(hit, miss)| format!("{:>5}", if hit + miss == 0 { "-".into() } else { (100 * hit / (hit + miss)).to_string() })).collect::<String>());
        }
        println!("{} kinds of swing, worst {:.0} ms", seen.len(), worst * 1000.0);
        assert!(wrong.is_empty(), "{} wrong: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
        for style in AttackStyle::ALL {
            assert!(seen.keys().any(|s| s.ends_with(&format!("{style:?}"))), "{style:?} never thrown");
        }
    }

    /// Where blows end up: a bite goes for the neck or shoulder, and hands for chest to head.
    #[test]
    fn blows_go_for_the_upper_body() {
        let mut wrong = Vec::new();
        for kind in walking_kinds() {
            for style in AttackStyle::ALL {
                let mut ends = (f32::MAX, f32::MIN);
                let mut face = 0.0_f32;
                for mut variant in cast(40, 33).into_iter().filter(|v| v.archetype == kind) {
                    let Some(seed) = (0..400).find(|&seed| { variant.attack_seed = seed; style_for(&variant, 0) == style }) else { continue };
                    variant.attack_seed = seed;
                    if style == AttackStyle::Bite {
                        variant.scale = 1.0;
                    }
                    let mut actor = Actor::new(variant, Vec2::ZERO);
                    actor.play(Act::Attack, swing_seconds(&variant), &mut |a| {
                        let (_, phase) = swing_at(&a.variant, a.attacking.unwrap() - DT);
                        let shape = a.figure.shape().unwrap();
                        if (0.35..=0.58).contains(&phase) && on_player(shape, &a.variant, style, step_in_to(a.variant.scale), 0.0) {
                            let hands = strikers(shape, &a.variant, style);
                            let hand = hands.iter().max_by(|a, b| a.z.total_cmp(&b.z)).unwrap();
                            ends = (ends.0.min(hand.y), ends.1.max(hand.y));
                            if style == AttackStyle::Bite {
                                face = face.max((shape.globals()[HEAD].rotation * Vec3::Z).z.clamp(-1.0, 1.0).acos());
                            }
                        }
                    });
                }
                if ends.0 > ends.1 { continue; }
                println!("{kind:?} {style:?}: {:.2} to {:.2} m high, face {:.0} degrees off", ends.0, ends.1, face.to_degrees());
                let (low, high) = if style == AttackStyle::Bite { (1.2, 1.6) } else { (1.0, 1.9) };
                if ends.0 < low || ends.1 > high || face > 0.6 {
                    wrong.push(format!("{kind:?} {style:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "too low, too high or not facing the player: {wrong:?}");
    }

    /// It runs up, stops where it starts to swing and steps in as the brain does: it stays on its
    /// feet all the while, and its blow comes in as high as from a stand.
    #[test]
    fn stepping_into_a_blow_does_not_bring_it_to_its_knees() {
        let mut wrong = Vec::new();
        for kind in walking_kinds() {
            let (mut lowest, mut bite) = (f32::MAX, (f32::MAX, f32::MIN));
            for variant in cast(40, 51).into_iter().filter(|v| v.archetype == kind) {
                let mut actor = Actor::new(variant, Vec2::ZERO);
                actor.play(Act::Run, 1.0 + variant.phase, &mut |_| {});
                let player = actor.at + forward(actor.yaw) * 1.3;
                let speed = actor.speed(true);
                actor.start(Act::Attack);
                while actor.attacking.unwrap() < 2.0 * swing_seconds(&variant) {
                    let short = (actor.at.distance(player) - step_in_to(variant.scale)).max(0.0);
                    actor.velocity = forward(actor.yaw) * speed.min(short / DT);
                    let (swing, phase) = swing_at(&variant, actor.attacking.unwrap());
                    actor.step();
                    let shape = actor.figure.shape().unwrap();
                    lowest = lowest.min(shape.hips.y / WALKER.bones[0].at.y);
                    let style = style_for(&variant, swing);
                    if style == AttackStyle::Bite && (0.35..0.6).contains(&phase) && on_player(shape, &variant, style, actor.at.distance(player), 0.0) {
                        let teeth = strikers(shape, &variant, style)[0].y / variant.scale;
                        bite = (bite.0.min(teeth), bite.1.max(teeth));
                    }
                }
            }
            println!("{kind:?}: hips no lower than {:.0}% of standing, bites {:.2} to {:.2} m high", lowest * 100.0, bite.0, bite.1);
            // A bite itself is a long low step (71%); a kneeling body is at a half.
            if lowest < 0.68 || bite.0 < 1.2 || bite.1 > 1.62 {
                wrong.push(kind);
            }
        }
        assert!(wrong.is_empty(), "these go down on their knees: {wrong:?}");
    }

    #[test]
    fn a_hit_shows_within_fifty_milliseconds_where_it_landed() {
        for variant in cast(1, 3) {
            for zone in Zone::ALL {
                for style in 0..STYLES {
                    // From the front, from behind and from the left.
                    for way in [Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0)] {
                        let mut calm = Actor::new(variant, Vec2::ZERO);
                        let mut hit = Actor::new(variant, Vec2::ZERO);
                        hit.reactions.push(Reaction { zone, direction: way, strength: 1.0, age: 0.0, repeat: 0, style, twist: 0.7 });
                        let mut most = [0.0_f32; BONES];
                        for _ in 0..3 {
                            calm.step();
                            hit.step();
                        }
                        let (a, b) = (calm.figure.shape().unwrap(), hit.figure.shape().unwrap());
                        for (i, most) in most.iter_mut().enumerate() {
                            *most = a.turns[i].angle_to(b.turns[i]);
                        }
                        let of = |wanted: &dyn Fn(Joint, Side) -> bool| WALKER.bones.iter().zip(most).filter(|(r, _)| wanted(r.id.joint, r.id.side)).map(|(_, m)| m).fold(0.0, f32::max);
                        let there = of(&|joint, side| match zone {
                            Zone::Head => matches!(joint, Joint::Head | Joint::Neck),
                            Zone::Chest | Zone::Belly => matches!(joint, Joint::Spine | Joint::Chest | Joint::Hips | Joint::UpperArm),
                            Zone::ArmLeft | Zone::ArmRight => matches!(joint, Joint::UpperArm | Joint::Forearm) && side == zone.side(),
                            Zone::LegLeft | Zone::LegRight => matches!(joint, Joint::Thigh | Joint::Calf) && side == zone.side(),
                        });
                        assert!(there > 0.09, "{zone:?} style {style} from {way:?}: the struck part turned {there} rad in 50 ms");
                        if zone.is_arm() {
                            let other = of(&|joint, side| matches!(joint, Joint::UpperArm | Joint::Forearm) && side != zone.side());
                            assert!(other < 0.3 * there, "{zone:?}: the other arm moved {other}");
                        }
                        if zone == Zone::Head && way.y != 0.0 {
                            // Shot in the face the head goes back; shot from behind, forward.
                            let crown = |shape: &zombie_pose::Shape| shape.globals()[HEAD].transform_point(Vec3::Y * 0.2).z;
                            let nod = crown(b) - crown(a);
                            assert!(nod * way.y < 0.0, "{:?} {zone:?} style {style} way {way:?}: the head goes the wrong way ({nod})", variant.archetype);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn ten_zombies_walking_together_never_fall_in_step() {
        // Strides within a twentieth of a cycle of each other look in step. Two that walk at one
        // pace must walk through that, not stay in it for long enough to notice.
        const CLOSE: f32 = 0.05;
        const LONGEST: f32 = 2.5;
        let mut longest = 0.0_f32;
        for seed in 0..20 {
        let mut rng = Rng::new(2026 + seed);
        let mut group: Vec<Actor> = (0..10).map(|_| Actor::new(Variant::roll_any(&mut rng), Vec2::ZERO)).collect();
        let mut together = [[0.0_f32; 10]; 10];
        let mut worst = 0.0_f32;
        for a in &mut group {
            a.start(Act::Walk);
            // All at one pace, which is when they could march.
            a.velocity = forward(0.0) * 0.4;
        }
        for _ in 0..1800 {
            let strides: Vec<_> = group.iter().map(|a| (a.at, a.figure.motion.cycle, MotionMix::tempo(&a.variant))).collect();
            for (a, hurry) in group.iter_mut().zip(motion::out_of_step(&strides)) {
                a.figure.motion.hurry(hurry, DT);
            }
            group.iter_mut().for_each(Actor::step);
            for i in 0..10 {
                for j in 0..i {
                    let apart = (group[i].figure.motion.cycle - group[j].figure.motion.cycle) / TAU;
                    let apart = ((apart + 0.5).rem_euclid(1.0) - 0.5).abs();
                    together[i][j] = if apart < CLOSE { together[i][j] + DT } else { 0.0 };
                    worst = worst.max(together[i][j]);
                }
            }
        }
        println!("group {seed}: the longest any two of ten kept step: {worst:.2} s");
        longest = longest.max(worst);
        }
        assert!(longest < LONGEST, "two zombies marched in step for {longest} s");
    }

    #[test]
    fn the_arms_trail_and_the_head_settles_last_when_it_stops() {
        let variant = cast(1, 8)[0];
        let mut actor = Actor::new(variant, Vec2::ZERO);
        actor.play(Act::Run, 2.0, &mut |_| {});
        // How far the stop throws each part forward, and when.
        let mix = actor.figure.motion;
        let peak = |bone: usize, sign: f32| {
            let mut mix = mix;
            let (mut best, mut when) = (f32::MIN, 0);
            for frame in 0..60 {
                mix.update(&variant, ZombieState::Idle, (0.0, 0.0), 0.0, DT);
                let turn = sign * mix.thrown(WALKER.bones[bone].id)[0];
                if turn > best { (best, when) = (turn, frame); }
            }
            (best, when)
        };
        let (hips, arm, head) = (peak(0, 1.0), peak(SHOULDER[0] + 1, -1.0), peak(HEAD, 1.0));
        assert!(hips.0 > 0.01 && arm.0 > 0.05 && head.0 > 0.05, "{hips:?} {arm:?} {head:?}");
        assert!(hips.1 < arm.1 && arm.1 < head.1, "hips {hips:?}, arm {arm:?}, head {head:?}");
    }
}
