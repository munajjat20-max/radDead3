//! The whole body of a zombie, frame by frame: every bone from what the zombie is doing.
//!
//! All bodies share one skeleton whose bones rest unturned (`tools/build_zombies.py`),
//! so a pose here is a place for the hips and a turn for each of [`BONES`] bones. [`Figure`] puts
//! together the shamble, the zombie's own bearing, its movements ([`crate::motion`]), its swings
//! ([`crate::attack`]), its flinches ([`crate::hit`]) and its falls ([`crate::ragdoll`]), and
//! stands the feet on the ground ([`crate::foot_plant`]). The game only copies the result onto the
//! model, so what the tests measure is what is shown.
//!
//! The model's frame: +x is the zombie's left, +y up, +z ahead, in metres at scale 1.

use std::f32::consts::{PI, TAU};

use crate::attack::{AttackStyle, attack_hips, style_for, swing_at, swing_hips, swing_offset};
use crate::foot_plant::{Goal, Leg, Steps, Walking, hip_drop, solve_leg};
use crate::hit::{Reaction, Zone, bump, leg_limp, reaction_offset, root_flinch};
use crate::math::{Vec2, forward};
use crate::math3::{Pose, Quat, Vec3};
use crate::motion::{AttackMix, MotionMix};
use crate::ragdoll::{POINTS, Ragdoll};
use crate::skeleton::{BoneId, Joint, Side, limit, limp_side, personality_offset};
use crate::variation::{Carriage, Variant};
use crate::zombie::{Posture, Zombie, ZombieState};

/// How many bones are posed. Fingers and jaw keep the clip's.
pub const BONES: usize = 20;

/// One bone: its name in the file (after `mixamorig:`), its parent, where it rests, what it is.
#[derive(Debug, PartialEq)]
pub struct BoneRest {
    pub name: &'static str,
    pub parent: usize,
    pub at: Vec3,
    pub id: BoneId,
}

const fn bone(name: &'static str, parent: usize, at: [f32; 3], joint: Joint, side: Side) -> BoneRest {
    BoneRest { name, parent, at: Vec3::from_array(at), id: BoneId { joint, side } }
}

pub const HIPS: usize = 0;
const CHEST: usize = 3;
pub const NECK: usize = 4;
pub const HEAD: usize = 5;
/// The first bone of each arm and leg (left, right); the rest of the limb follows it.
pub const SHOULDER: [usize; 2] = [6, 10];
pub const THIGH: [usize; 2] = [14, 17];

/// A skeleton at rest, and the parts of it that strike.
#[derive(Debug, PartialEq)]
pub struct Build {
    /// Parents before children (the hips are their own parent).
    pub bones: [BoneRest; BONES],
    /// The ends of the fingers from the hand, and the teeth from the head.
    fingers: [Vec3; 2],
    teeth: Vec3,
}

/// The skeleton every body shares.
#[rustfmt::skip]
pub static WALKER: Build = Build {
    bones: [
        bone("Hips", 0, [0.0, 1.0, 0.0], Joint::Hips, Side::Centre),
        bone("Spine", 0, [0.0, 1.12, -0.005], Joint::Spine, Side::Centre),
        bone("Spine1", 1, [0.0, 1.24, -0.012], Joint::Spine, Side::Centre),
        bone("Spine2", 2, [0.0, 1.36, -0.012], Joint::Chest, Side::Centre),
        bone("Neck", 3, [0.0, 1.5, -0.005], Joint::Neck, Side::Centre),
        bone("Head", 4, [0.0, 1.6, 0.012], Joint::Head, Side::Centre),
        bone("LeftShoulder", 3, [0.05, 1.46, -0.01], Joint::Shoulder, Side::Left),
        bone("LeftArm", 6, [0.185, 1.445, -0.01], Joint::UpperArm, Side::Left),
        bone("LeftForeArm", 7, [0.272, 1.17, -0.028], Joint::Forearm, Side::Left),
        bone("LeftHand", 8, [0.345, 0.905, 0.0], Joint::Hand, Side::Left),
        bone("RightShoulder", 3, [-0.05, 1.46, -0.01], Joint::Shoulder, Side::Right),
        bone("RightArm", 10, [-0.185, 1.445, -0.01], Joint::UpperArm, Side::Right),
        bone("RightForeArm", 11, [-0.272, 1.17, -0.028], Joint::Forearm, Side::Right),
        bone("RightHand", 12, [-0.345, 0.905, 0.0], Joint::Hand, Side::Right),
        bone("LeftUpLeg", 0, [0.095, 0.95, 0.0], Joint::Thigh, Side::Left),
        bone("LeftLeg", 14, [0.105, 0.52, 0.016], Joint::Calf, Side::Left),
        bone("LeftFoot", 15, [0.11, 0.095, -0.018], Joint::Foot, Side::Left),
        bone("RightUpLeg", 0, [-0.095, 0.95, 0.0], Joint::Thigh, Side::Right),
        bone("RightLeg", 17, [-0.105, 0.52, 0.016], Joint::Calf, Side::Right),
        bone("RightFoot", 18, [-0.11, 0.095, -0.018], Joint::Foot, Side::Right),
    ],
    fingers: [Vec3::new(0.02, -0.115, 0.01), Vec3::new(-0.02, -0.115, 0.01)],
    teeth: Vec3::new(0.0, 0.02, 0.118),
};

/// The clip sits the hips this much lower than they rest.
const CLIP_SINK: f32 = 0.028;
/// Joints of the dead are looser than a person's, by this factor.
const LOOSENESS: f32 = 1.4;
/// Fastest a joint turns, in radians per second: an arm, the head, any joint of a body that is
/// getting up, a leg in the air, and each bone of the trunk (four that bend together). A swing or
/// a hard hit comes near these; nothing a body does is quicker.
const MOST_SPEED: [f32; 5] = [16.0, 9.0, 7.0, 18.0, 6.0];
/// How fast the shamble plays, and its length in seconds.
const SHAMBLE_RATE: f32 = 0.6;
const SHAMBLE_SECONDS: f32 = 5.83;
/// Seconds one pose takes to melt into another that does not follow from it.
const CARRY_SECONDS: f32 = 0.3;
/// Fastest the body rises or sinks to a new floor height, in m/s: up a step, not up it at once.
const CLIMB_SPEED: f32 = 1.3;
/// Most the hips sink so that both feet reach the ground, in metres at scale 1.
const MOST_DROP: f32 = 0.45;
/// How far apart an attacker plants its feet, front to back, in metres at scale 1.
const ATTACK_BRACE: f32 = 0.3;

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn euler([pitch, yaw, roll]: [f32; 3]) -> Quat {
    Quat::from_rotation_x(pitch) * Quat::from_rotation_y(yaw) * Quat::from_rotation_z(roll)
}

/// What a zombie is doing this frame: all a body needs to know of its brain.
#[derive(Debug, Clone, Copy)]
pub struct Doing<'a> {
    pub at: Vec2,
    pub yaw: f32,
    pub velocity: Vec2,
    pub state: ZombieState,
    /// Seconds since its attack began, or `None` when it is not attacking.
    pub attacking: Option<f32>,
    pub posture: Posture,
    /// How far through that posture it is, from 0 to 1.
    pub progress: f32,
    /// Where the hit that felled it came from, and how hard it was in m/s.
    pub fall: (Vec2, f32),
    pub reactions: &'a [Reaction],
    pub wounds: &'a [f32; Zone::COUNT],
    /// Metres of water over the floor it stands or lies on.
    pub water: f32,
    /// True once one or both legs have been severed and the zombie drags itself along the ground.
    pub crawling: bool,
}

/// Holds a flinch, or a pile of them, to what the joint can take, without a hard stop.
fn give(joint: Joint, hurt: [f32; 3]) -> [f32; 3] {
    let most = match joint {
        // Three bones of the back bend together.
        Joint::Spine | Joint::Chest => 0.22,
        Joint::Hips => 0.25,
        Joint::Neck | Joint::Head => 0.55,
        _ => 0.6,
    };
    hurt.map(|a| most * (a / most).tanh())
}

impl<'a> From<&'a Zombie> for Doing<'a> {
    fn from(zombie: &'a Zombie) -> Self {
        Self {
            at: zombie.position,
            yaw: zombie.yaw,
            velocity: zombie.velocity,
            state: zombie.state,
            attacking: (zombie.state == ZombieState::Attack && !zombie.is_down()).then(|| zombie.state_time()),
            posture: zombie.posture(),
            progress: zombie.posture_progress().clamp(0.0, 1.0),
            fall: (zombie.fall_direction(), zombie.shove_speed()),
            reactions: zombie.reactions(),
            wounds: zombie.wounds(),
            // The brain does not know: whoever has the map fills it in.
            water: 0.0,
            crawling: zombie.limbs().crawls(),
        }
    }
}

/// A pose: where the hips are in the model's frame and the turn of each bone from its rest,
/// relative to its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub hips: Vec3,
    pub turns: [Quat; BONES],
}

impl Shape {
    /// Every bone's place and turn in the model's frame.
    pub fn globals(&self) -> [Pose; BONES] {
        let mut out = [Pose::new(self.turns[HIPS], self.hips); BONES];
        let bones = &WALKER.bones;
        for (i, rest) in bones.iter().enumerate().skip(1) {
            let above = out[rest.parent];
            out[i] = above * Pose::new(self.turns[i], rest.at - bones[rest.parent].at);
        }
        out
    }

    fn hips_pose(&self) -> Pose {
        Pose::new(self.turns[HIPS], self.hips)
    }

    fn blend(&self, other: &Self, t: f32) -> Self {
        Self {
            hips: self.hips.lerp(other.hips, t),
            turns: std::array::from_fn(|i| self.turns[i].slerp(other.turns[i], t)),
        }
    }

    /// Where the fifteen points of a [`Ragdoll`] are on this body, in metres. The limbs keep the
    /// ragdoll's own proportions, so it bends the way this body does from its first frame.
    fn points(&self, scale: f32) -> [[f32; 3]; POINTS] {
        let bones = self.globals();
        let rest = Ragdoll::rest_points().map(Vec3::from_array);
        let on = |bone: usize, point: usize| bones[bone].transform_point(rest[point] - WALKER.bones[bone].at);
        let mut out = [Vec3::ZERO; POINTS];
        out[0] = on(HIPS, 0);
        out[1] = on(CHEST, 1);
        out[2] = on(HEAD, 2);
        for side in 0..2 {
            let (arm, leg) = (SHOULDER[side] + 1, THIGH[side]);
            out[3 + side] = on(CHEST, 3 + side);
            out[9 + side] = on(HIPS, 9 + side);
            for (from, first) in [(3 + side, arm), (9 + side, leg)] {
                out[from + 2] = out[from] + bones[first].rotation * (rest[from + 2] - rest[from]);
                out[from + 4] = out[from + 2] + bones[first + 1].rotation * (rest[from + 4] - rest[from + 2]);
            }
        }
        out.map(|p| (p * scale).to_array())
    }
}

/// The slow shamble every walker does under everything else: the pack's one clip, as numbers
/// (`tools/build_zombies.py` bakes the same curves).
fn shamble(time: f32, bone: usize, carriage: Carriage) -> [f32; 3] {
    let t = (time * SHAMBLE_RATE).rem_euclid(SHAMBLE_SECONDS);
    let p = TAU * t / SHAMBLE_SECONDS;
    let id = WALKER.bones[bone].id;
    let (sign, lag) = if id.side == Side::Right { (-1.0, 2.2) } else { (1.0, 0.0) };
    let (breathe, sway) = ((2.0 * p).sin(), (p + lag).sin());
    let jerk = || {
        let at = |when: f32, wide: f32| (-((t - when) / wide).powi(2)).exp();
        at(2.1, 0.09) - at(4.6, 0.07)
    };
    let degrees = if carriage == Carriage::Upright {
        match bone {
            1 => [-2.0 + 1.0 * breathe, 0.0, 1.5 * p.sin()],
            2 => [-1.5, 2.0 * p.sin(), 0.0],
            _ => match id.joint {
                Joint::Hips => [6.0, 3.0 * p.sin(), 0.0],
                Joint::Chest => [-1.0 - 1.0 * breathe, 0.0, 0.0],
                Joint::Neck => [0.5, -3.0 * jerk(), 2.0 * p.sin()],
                Joint::Head => [-2.0 + 2.0 * jerk(), 8.0 * jerk() + 3.0 * p.sin(), 3.0 * jerk()],
                Joint::Shoulder => [0.0, -3.0 * sign, 2.0 * sign],
                Joint::UpperArm => [-14.0 - 3.0 * sway, 0.0, -4.0 * sign],
                Joint::Forearm => [-14.0 - 4.0 * sway, -5.0 * sign, 0.0],
                Joint::Hand => [5.0 + 4.0 * sway, 0.0, 0.0],
                Joint::Thigh => [-13.0, 0.0, 2.0 * sign],
                Joint::Calf => [19.0, 0.0, 0.0],
                Joint::Foot => [-12.0, 8.0 * sign, 0.0],
                _ => [0.0; 3],
            },
        }
    } else {
        match bone {
            1 => [11.0 + 1.5 * breathe, 0.0, 2.0 * p.sin()],
            2 => [9.0, 3.0 * p.sin(), 0.0],
            _ => match id.joint {
                Joint::Hips => [6.0, 3.0 * p.sin(), 0.0],
                Joint::Chest => [9.0 - 2.0 * breathe, 0.0, 0.0],
                Joint::Neck => [10.0, -6.0 * jerk(), 5.0 + 3.0 * p.sin()],
                Joint::Head => [-24.0 + 3.0 * jerk(), 16.0 * jerk() + 4.0 * p.sin(), 9.0 + 7.0 * jerk()],
                Joint::Shoulder => [0.0, -7.0 * sign, 4.0 * sign],
                Joint::UpperArm => [-31.0 - 4.0 * sway - if sign < 0.0 { 9.0 } else { 0.0 }, 0.0, -6.0 * sign],
                Joint::Forearm => [-27.0 - 7.0 * sway, -12.0 * sign, 0.0],
                Joint::Hand => [12.0 + 9.0 * sway, 0.0, 0.0],
                Joint::Thigh => [-13.0, 0.0, 2.0 * sign],
                Joint::Calf => [19.0, 0.0, 0.0],
                Joint::Foot => [-12.0, 8.0 * sign, 0.0],
                _ => [0.0; 3],
            },
        }
    };
    degrees.map(f32::to_radians)
}

/// The pose of a zombie standing still, `phase` of the way through a swing.
fn strike(variant: &Variant, style: AttackStyle, phase: f32) -> Shape {
    let turns = std::array::from_fn(|i| {
        if i >= THIGH[0] {
            return Quat::IDENTITY;
        }
        let id = WALKER.bones[i].id;
        let (clip, own, swing) = (
            shamble(0.0, i, Carriage::Hunched),
            personality_offset(&Variant { carriage: Carriage::Hunched, ..*variant }, id),
            swing_offset(variant, style, phase, id),
        );
        let add = limit(id).scaled(LOOSENESS).clamp(std::array::from_fn(|k| own[k] + swing[k]));
        euler(std::array::from_fn(|k| clip[k] + add[k]))
    });
    let hips = WALKER.bones[HIPS].at - Vec3::Y * CLIP_SINK + Vec3::from_array(swing_hips(style, phase));
    Shape { hips, turns }
}

/// Whether the striking part is on a player `distance` metres ahead, `phase` of the way through a swing.
pub fn strike_touches(variant: &Variant, style: AttackStyle, phase: f32, distance: f32) -> bool {
    touches(&strike(variant, style, phase), variant, style, distance)
}

/// The player's radius, and the heights between which a blow counts, in metres: from the thighs to
/// the crown and a hand's breadth over it.
const TARGET_RADIUS: f32 = 0.35;
const TARGET_BODY: (f32, f32) = (0.4, 1.9);

/// The parts a swing of `style` strikes with, in metres: the teeth, the hand that sweeps, or both hands.
pub fn strikers(shape: &Shape, variant: &Variant, style: AttackStyle) -> [Vec3; 2] {
    let bones = shape.globals();
    let hand = |side: usize| bones[SHOULDER[side] + 3].transform_point(WALKER.fingers[side]);
    let limp = usize::from(limp_side(variant) == Side::Right);
    let parts = match style {
        AttackStyle::Bite => [bones[HEAD].transform_point(WALKER.teeth); 2],
        AttackStyle::Swipe => [hand(limp); 2],
        AttackStyle::Backhand => [hand(1 - limp); 2],
        _ => [hand(0), hand(1)],
    };
    parts.map(|p| p * variant.scale)
}

/// Whether one of them is on (or in) a player whose middle is `distance` metres straight ahead.
pub fn touches(shape: &Shape, variant: &Variant, style: AttackStyle, distance: f32) -> bool {
    strikers(shape, variant, style).iter().any(|p| {
        p.x.hypot(p.z - distance) <= TARGET_RADIUS && (TARGET_BODY.0..=TARGET_BODY.1).contains(&p.y)
    })
}

/// What is left of an old pose while a new one takes over.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Carry {
    hips: Vec3,
    turns: [Quat; BONES],
    age: f32,
}

/// One zombie's body. Call [`Figure::update`] once a frame and show [`Figure::shape`].
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub motion: MotionMix,
    pub attack: AttackMix,
    steps: Steps,
    /// Where the feet were sent this frame.
    goals: Option<[Goal; 2]>,
    fallen: Option<Ragdoll>,
    /// It has begun to get up out of `fallen`.
    rising: bool,
    /// The tilt of the ground under a fallen body.
    tilt: Quat,
    /// The height it stands at, easing over steps.
    height: Option<f32>,
    /// How far the hips have sunk for the feet to reach, in metres at scale 1.
    drop: f32,
    /// How much the feet are held to the ground (0 far away, where nobody sees them slide).
    plant: f32,
    shown: Option<Shape>,
    /// The pose a frame earlier and the length of that frame, for the speed it falls with.
    before: Option<(Shape, f32)>,
    carry: Option<Carry>,
    /// The turns of a loose body's limbs against its trunk: arms then legs, upper then lower.
    limbs: Option<[[Quat; 2]; 4]>,
    /// Crawling rig used once one or both legs are severed.
    crawl: Option<crate::crawl::CrawlBody>,
}

impl Figure {
    pub fn new(variant: &Variant, yaw: f32) -> Self {
        Self {
            motion: MotionMix::new(variant, yaw),
            attack: AttackMix::default(),
            steps: Steps::default(),
            goals: None,
            fallen: None,
            rising: false,
            tilt: Quat::IDENTITY,
            height: None,
            drop: 0.0,
            plant: 1.0,
            shown: None,
            before: None,
            carry: None,
            limbs: None,
            crawl: None,
        }
    }

    /// The pose to show, or `None` when it has not been worked out.
    pub fn shape(&self) -> Option<&Shape> {
        self.shown.as_ref()
    }

    /// The height of the ground the pose stands on, which lags a moment behind the real one.
    pub fn height(&self) -> Option<f32> {
        self.height
    }

    /// The loose body, while it is down or getting up.
    pub fn fallen(&self) -> Option<&Ragdoll> {
        self.fallen.as_ref()
    }

    /// Where its feet were sent this frame, while they are held to the ground.
    pub fn goals(&self) -> Option<&[Goal; 2]> {
        self.goals.as_ref().filter(|_| self.plant > 0.99)
    }

    /// Lets time pass for a zombie nobody can see: it goes on moving, falling and settling, but
    /// no pose is worked out.
    pub fn update_unseen(&mut self, doing: &Doing, variant: &Variant, dt: f32) {
        self.live(doing, variant, dt);
        self.steps.lift();
        (self.goals, self.shown, self.before, self.carry, self.height) = (None, None, None, None, None);
        self.fall(doing, variant, dt);
    }

    /// Moves on by `dt` seconds. `floor` gives the height of what is stood on, and `near` says
    /// whether it is close enough for its feet to matter.
    pub fn update(&mut self, doing: &Doing, variant: &Variant, floor: &dyn Fn(Vec2) -> f32, near: bool, dt: f32) {
        if dt <= 0.0 && self.shown.is_some() {
            return;
        }
        let swung = self.attack.seconds;
        self.live(doing, variant, dt);
        let ground = floor(doing.at);
        let height = self.height.map_or(ground, |h| h + (ground - h).clamp(-CLIMB_SPEED * dt, CLIMB_SPEED * dt));
        self.height = Some(height);
        let plant = if near { 1.0 } else { 0.0 };
        self.plant = if self.shown.is_none() { plant } else { self.plant + (plant - self.plant).clamp(-4.0 * dt, 4.0 * dt) };

        let was_loose = self.fallen.is_some() && !self.rising;
        // A new attack before the last swing has faded starts from wherever that one was.
        let mut cut = self.attack.seconds < swung && self.attack.blend > 0.05;
        self.fall(doing, variant, dt);
        let mut shape = match &self.fallen {
            None if doing.crawling => {
                self.tilt = Quat::IDENTITY;
                self.steps.lift();
                self.goals = None;
                self.drop = 0.0;
                self.crawling(doing, variant, floor, dt)
            }
            None => {
                self.tilt = Quat::IDENTITY;
                let mut shape = self.standing(doing, variant);
                let planted = [self.plant; 2];
                self.stand_on_feet(&mut shape, doing, variant, floor, height, planted, dt);
                shape
            }
            Some(sim) if !self.rising => {
                let lean = slope(floor, doing);
                self.tilt = self.tilt.slerp(lean, 1.0 - (-5.0 * dt).exp());
                let mut lying = loose(sim, None, variant, self.tilt);
                let before = self.limbs.or_else(|| self.shown.as_ref().map(limbs_of));
                self.limbs = Some(roll_on(&mut lying, before));
                self.steps.lift();
                self.goals = None;
                self.drop = 0.0;
                lying
            }
            Some(sim) if doing.crawling => {
                let rise = smooth((doing.progress - 0.5) / 0.5);
                let upright = self.tilt.slerp(Quat::IDENTITY, smooth(doing.progress / 0.5));
                let getting_up = loose(sim, Some(doing.progress), variant, upright);
                let crawling = self.crawling(doing, variant, floor, dt);
                self.steps.lift();
                self.goals = None;
                self.drop = 0.0;
                getting_up.blend(&crawling, rise)
            }
            Some(sim) => {
                // It gathers itself, crouches over its feet and stands up into whatever it does next.
                let rise = smooth((doing.progress - 0.5) / 0.5);
                let upright = self.tilt.slerp(Quat::IDENTITY, smooth(doing.progress / 0.5));
                let getting_up = loose(sim, Some(doing.progress), variant, upright);
                let mut shape = getting_up.blend(&self.standing(doing, variant), rise);
                let planted = [self.plant * smooth((doing.progress - 0.3) / 0.3); 2];
                self.stand_on_feet(&mut shape, doing, variant, floor, height, planted, dt);
                shape
            }
        };
        let loose_now = self.fallen.is_some() && !self.rising;
        cut = (cut && self.fallen.is_none()) || (loose_now && !was_loose);
        if !loose_now {
            self.limbs = None;
        }
        if let (true, Some(last)) = (cut, &self.shown) {
            // It goes on from the pose it was in: what does not follow from it melts away.
            self.carry = Some(Carry {
                hips: last.hips - shape.hips,
                turns: std::array::from_fn(|i| last.turns[i] * shape.turns[i].inverse()),
                age: 0.0,
            });
        }
        if let Some(carry) = &mut self.carry {
            carry.age += dt;
            let left = 1.0 - smooth(carry.age / CARRY_SECONDS);
            shape.hips += carry.hips * left;
            for (turn, old) in shape.turns.iter_mut().zip(&carry.turns) {
                *turn = (Quat::IDENTITY.slerp(*old, left) * *turn).normalize();
            }
            if left <= 0.0 {
                self.carry = None;
            }
        }
        if let Some(last) = &self.shown {
            for ((turn, last), rest) in shape.turns.iter_mut().zip(&last.turns).zip(&WALKER.bones) {
                let foot = usize::from(rest.id.side == Side::Right);
                let kind = match rest.id.joint {
                    Joint::Thigh | Joint::Calf | Joint::Foot => match self.goals {
                        // This leg is where its foot needs it.
                        Some(goals) if goals[foot].planted && !self.rising => continue,
                        _ if self.rising => 2,
                        _ => 3,
                    },
                    _ if self.rising => 2,
                    Joint::UpperArm | Joint::Forearm | Joint::Hand => 0,
                    Joint::Hips | Joint::Spine | Joint::Chest => 4,
                    _ => 1,
                };
                let most = MOST_SPEED[kind] * dt;
                let angle = last.angle_to(*turn);
                if angle > most {
                    *turn = last.slerp(*turn, most / angle);
                }
            }
        }
        self.before = self.shown.map(|shape| (shape, dt));
        self.shown = Some(shape);
    }

    fn crawling(&mut self, doing: &Doing, variant: &Variant, floor: &dyn Fn(Vec2) -> f32, dt: f32) -> Shape {
        let ground = |p: Vec2| floor(p);
        let crawl = self.crawl.get_or_insert_with(|| {
            crate::crawl::CrawlBody::new(
                doing.at,
                doing.yaw,
                variant.scale,
                variant.attack_seed ^ 0x5A3C_91E7,
                &ground,
            )
        });
        let grab = doing.attacking.map(|t| {
            let target_at = doing.at + forward(doing.yaw) * 0.65;
            (t, crate::crawl::leg_spot(doing.at, target_at, floor(target_at)))
        });
        crawl.step(
            &crate::crawl::CrawlInput {
                position: doing.at,
                yaw: doing.yaw,
                velocity: doing.velocity,
                grab,
                reactions: doing.reactions,
                dead: None,
                carriage: variant.carriage,
            },
            &ground,
            dt,
        );
        let pose = crawl.pose();
        let mut turns = [Quat::IDENTITY; BONES];
        turns[..6].copy_from_slice(&pose.turns[..6]);
        turns[7..10].copy_from_slice(&pose.turns[6..9]);
        turns[11..14].copy_from_slice(&pose.turns[9..12]);

        // Pose trailing legs naturally behind the hips, keeping them aligned with the floor
        // horizon and swaying gently in time with the crawl pulls.
        let trunk_back = pose.turns[0] * -Vec3::Y;
        let horizon = (-trunk_back.y).clamp(-0.6, 0.7).asin();
        let style = crawl.style();
        let age = crawl.age();
        let moving = (doing.velocity.length() / 0.65).clamp(0.15, 1.2);
        let pace = 2.6 / style.cadence_scale.clamp(0.75, 1.35);
        let wave = (age * pace).sin();
        let wave_off = (age * pace + 1.3).sin();
        let sway = (age * pace * 0.5).sin();
        for side in 0..2 {
            let s = if side == 0 { 1.0_f32 } else { -1.0_f32 };
            let leg_wave = if side == 0 { wave } else { -wave_off };
            let hip_pitch = horizon - 0.08 + 0.07 * moving * leg_wave
                + 0.04 * s * (style.roll_scale - 1.0).clamp(-0.4, 0.7);
            let hip_twist = s * 0.08 * leg_wave * moving;
            let hip_splay = s * (0.06 + 0.05 * style.width_scale) + 0.06 * moving * sway;
            let knee_bend = (0.20 + 0.11 * moving * (0.5 + 0.5 * leg_wave)).clamp(0.06, 0.42);
            let foot_drag = 0.72 + 0.12 * moving * (-leg_wave);
            turns[THIGH[side]] = euler([hip_pitch, hip_twist, hip_splay]);
            turns[THIGH[side] + 1] = Quat::from_rotation_x(knee_bend);
            turns[THIGH[side] + 2] = Quat::from_rotation_x(foot_drag);
        }

        Shape { hips: pose.hips, turns }
    }

    fn live(&mut self, doing: &Doing, variant: &Variant, dt: f32) {
        let ahead = doing.velocity.dot(forward(doing.yaw));
        self.motion.update(variant, doing.state, (ahead, doing.velocity.length()), doing.yaw, dt);
        self.attack.update(doing.attacking, dt);
    }

    /// Starts, runs and ends the loose body.
    fn fall(&mut self, doing: &Doing, variant: &Variant, dt: f32) {
        match doing.posture {
            Posture::Upright => {
                self.fallen = None;
                self.rising = false;
            }
            Posture::Falling | Posture::Down => {
                if self.fallen.is_none() || self.rising {
                    self.fallen = Some(self.loosen(doing, variant));
                    self.rising = false;
                }
                if let Some(sim) = self.fallen.as_mut().filter(|sim| !sim.is_still()) {
                    sim.set_water(doing.water);
                    sim.step(dt);
                }
            }
            Posture::GettingUp => self.rising = self.fallen.is_some(),
        }
    }

    /// A loose body in the pose and at the speed this one has now, shoved the way it was hit.
    fn loosen(&self, doing: &Doing, variant: &Variant) -> Ragdoll {
        let (away, speed) = doing.fall;
        let push = Quat::from_rotation_y(-doing.yaw - PI) * Vec3::new(away.x, 0.0, away.y);
        let (push, speed) = ([push.x, push.z], speed.max(1.0));
        let seed = variant.scale.to_bits() ^ doing.yaw.to_bits();
        let Some(shown) = &self.shown else {
            return Ragdoll::new(variant.scale, push, speed, seed);
        };
        let points = shown.points(variant.scale);
        let moving = match &self.before {
            Some((before, dt)) if *dt > 0.0 => {
                let last = before.points(variant.scale);
                std::array::from_fn(|i| std::array::from_fn(|k| ((points[i][k] - last[i][k]) / dt).clamp(-4.0, 4.0)))
            }
            _ => [[0.0; 3]; POINTS],
        };
        Ragdoll::from_pose(variant.scale, points, moving, push, speed, seed)
    }

    /// The pose of a body on its feet, before the feet are put on the ground.
    fn standing(&self, doing: &Doing, variant: &Variant) -> Shape {
        let (on, off) = (self.attack.blend, 1.0 - self.attack.blend);
        let (swing, phase) = swing_at(variant, self.attack.seconds);
        let style = style_for(variant, swing);
        // A leg that is planted is solved from the foot; only a far one takes the stride's turns.
        let solved = self.plant > 0.999;
        let turns = std::array::from_fn(|i| {
            if i >= THIGH[0] && solved {
                return Quat::IDENTITY;
            }
            let id = WALKER.bones[i].id;
            let mut turn = shamble(self.motion.time(), i, variant.carriage);
            // A blow is authored on the hunched lunge: blend smoothly toward it as the swing comes in.
            for (now, still) in turn.iter_mut().zip(shamble(0.0, i, Carriage::Hunched)) {
                *now += (still - *now) * on;
            }
            if let Some((walk, much)) = self.motion.leg(id) {
                for (now, walk) in turn.iter_mut().zip(walk) {
                    *now += (walk - *now) * much * off;
                }
            }
            let own_now = personality_offset(variant, id);
            let own_attack = personality_offset(&Variant { carriage: Carriage::Hunched, ..*variant }, id);
            let mut add: [f32; 3] = std::array::from_fn(|k| own_now[k] + (own_attack[k] - own_now[k]) * on);
            for (total, extra) in add.iter_mut().zip(self.motion.offset(variant, id)) {
                *total += extra * off;
            }
            if on > 0.001 {
                for (total, extra) in add.iter_mut().zip(swing_offset(variant, style, phase, id)) {
                    *total += extra * on;
                }
            }
            let add = limit(id).scaled(LOOSENESS).clamp(add);
            let hurt = reaction_offset(doing.yaw, doing.reactions, doing.wounds, id);
            let hurt = give(id.joint, hurt);
            euler(std::array::from_fn(|k| turn[k] + add[k] + hurt[k]))
        });
        let mut hips = WALKER.bones[HIPS].at - Vec3::Y * CLIP_SINK
            + Vec3::from_array(self.motion.hips(variant)) * off
            + Vec3::from_array(attack_hips(variant, self.attack.seconds)) * on;
        // A bullet knocks the whole body about its feet, and a leg shot buckles that knee.
        let flinch = root_flinch(doing.yaw, doing.reactions);
        let shove = Quat::from_rotation_y(-doing.yaw - PI) * Vec3::new(flinch.shove.x, 0.0, flinch.shove.y);
        let buckle: f32 = doing.reactions.iter().filter(|r| r.zone.is_leg()).map(|r| 0.08 * bump(r.age) * r.strength).sum();
        let knocked = Quat::from_rotation_x(flinch.pitch) * Quat::from_rotation_z(flinch.roll);
        hips = knocked * hips + shove - Vec3::Y * (flinch.drop + buckle).min(0.22);
        let mut shape = Shape { hips, turns };
        shape.turns[HIPS] = knocked * shape.turns[HIPS];
        shape
    }

    /// Moves the feet on and bends the legs so they reach them, as much as `planted` says for
    /// each. The hips sink when a foot is out of reach.
    #[allow(clippy::too_many_arguments)]
    fn stand_on_feet(
        &mut self,
        shape: &mut Shape,
        doing: &Doing,
        variant: &Variant,
        floor: &dyn Fn(Vec2) -> f32,
        height: f32,
        planted: [f32; 2],
        dt: f32,
    ) {
        if planted[0] <= 0.0 {
            self.steps.lift();
            self.goals = None;
            self.drop = 0.0;
            return;
        }
        let mut goals = self.steps.update(&Walking { lean: shape.hips.z * variant.scale, ..self.walking(doing, variant) }, floor, dt);
        let to_model = Quat::from_rotation_y(-doing.yaw - PI);
        let body = Vec3::new(doing.at.x, height, doing.at.y);
        let rest = &WALKER.bones;
        let ankles = goals.map(|goal| to_model * (goal.ankle(rest[THIGH[0] + 2].at.y * variant.scale) - body) * (1.0 / variant.scale));
        let legs = THIGH.map(|i| Leg { thigh: rest[i + 1].at - rest[i].at, shin: rest[i + 2].at - rest[i + 1].at });
        let socket = |shape: &Shape, side: usize| shape.hips_pose().transform_point(rest[THIGH[side]].at - rest[HIPS].at);
        let needed = (0..2).map(|side| hip_drop(&legs[side], socket(shape, side), ankles[side])).fold(0.0, f32::max).min(MOST_DROP);
        self.drop = (self.drop + (needed - self.drop) * (1.0 - (-8.0 * dt).exp())).max(needed);
        shape.hips.y -= self.drop * planted[0];

        let frame = shape.turns[HIPS].twist_about(Vec3::Y);
        for side in 0..2 {
            let foot = to_model * goals[side].turn();
            let ahead = (foot * Vec3::Z + Vec3::Z).normalize_or(Vec3::Z);
            let (thigh, shin) = solve_leg(&legs[side], socket(shape, side), ankles[side], ahead, frame);
            // The struck leg jerks off the ground and comes back down where it stood.
            let zone = if side == 0 { Zone::LegLeft } else { Zone::LegRight };
            let kick: f32 = doing.reactions.iter().filter(|r| r.zone == zone).map(|r| bump(r.age) * r.strength).sum();
            let turns = [shape.turns[HIPS].inverse() * thigh, thigh.inverse() * shin, shin.inverse() * foot];
            for (k, turn) in turns.into_iter().enumerate() {
                let i = THIGH[side] + k;
                let turn = if kick > 0.0 {
                    let hurt = reaction_offset(doing.yaw, doing.reactions, &[0.0; Zone::COUNT], rest[i].id);
                    turn * euler(give(rest[i].id.joint, hurt).map(|a| 0.6 * a))
                } else {
                    turn
                };
                shape.turns[i] = shape.turns[i].slerp(turn, planted[side]).normalize();
            }
        }
        for ((goal, zone), held) in goals.iter_mut().zip([Zone::LegLeft, Zone::LegRight]).zip(planted) {
            // The feet of one getting up are still being gathered under it.
            goal.planted &= held > 0.99;
            goal.planted &= !doing.reactions.iter().any(|r| r.zone == zone && bump(r.age) > 0.0);
        }
        self.goals = Some(goals);
    }

    /// What the feet need to know.
    fn walking(&self, doing: &Doing, variant: &Variant) -> Walking {
        let own = (if limp_side(variant) == Side::Left { 0 } else { 1 }, variant.limp);
        let hurt = |side: usize, zone: Zone| (side, leg_limp(doing.wounds[zone.index()]));
        let drag = [own, hurt(0, Zone::LegLeft), hurt(1, Zone::LegRight)]
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or(own);
        Walking {
            at: doing.at,
            yaw: doing.yaw,
            velocity: doing.velocity,
            turning: self.motion.turn_rate(),
            cycle: self.motion.cycle / TAU,
            scale: variant.scale,
            run: self.motion.haste(),
            drag,
            // Stepping in, the stride already puts a foot ahead: both would be the splits.
            brace: if doing.attacking.is_some() { ATTACK_BRACE * (1.0 - 2.0 * doing.velocity.length()).max(0.0) } else { 0.0 },
            lean: 0.0,
        }
    }
}

/// The pose of a loose body, lying (`rising` is `None`) or that far through getting up.
fn loose(sim: &Ragdoll, rising: Option<f32>, variant: &Variant, tilt: Quat) -> Shape {
    let scale = variant.scale;
    let (turn, shift) = match rising {
        Some(progress) => sim.get_up_root(progress, scale),
        None => sim.root(scale),
    };
    let turn = Quat::from_array(turn);
    let hips = (turn * WALKER.bones[HIPS].at * scale + Vec3::from_array(shift)) * (1.0 / scale);
    // Face down, the toes point back instead of digging into the ground.
    let prone = (-(turn * Vec3::Z).y).max(0.0);
    let turns = std::array::from_fn(|i| {
        let id = WALKER.bones[i].id;
        let delta = match rising {
            Some(progress) => sim.get_up(progress, id),
            None => sim.joint_delta(id),
        };
        match (id.joint, delta) {
            (Joint::Hips, _) => (tilt * turn).normalize(),
            (_, Some(q)) => Quat::from_array(q),
            (Joint::Foot, _) => Quat::from_rotation_x(0.3 + 0.7 * prone),
            _ => Quat::IDENTITY,
        }
    });
    Shape { hips: tilt * hips, turns }
}

/// The turns of a pose's limbs against its trunk (see [`Figure::limbs`]).
fn limbs_of(shape: &Shape) -> [[Quat; 2]; 4] {
    let bones = shape.globals();
    let of = |trunk: usize, first: usize| [first, first + 1].map(|i| bones[trunk].rotation.inverse() * bones[i].rotation);
    [of(CHEST, SHOULDER[0] + 1), of(CHEST, SHOULDER[1] + 1), of(HIPS, THIGH[0]), of(HIPS, THIGH[1])]
}

/// Points the limbs of a loose body where the ragdoll has them by turning them on from `before`.
/// The ragdoll knows only which way a limb points; measured from the rest pose each frame, a limb
/// passing overhead would spin half round its own length.
fn roll_on(shape: &mut Shape, before: Option<[[Quat; 2]; 4]>) -> [[Quat; 2]; 4] {
    let mut now = limbs_of(shape);
    let rest = &WALKER.bones;
    let Some(before) = before else {
        return now;
    };
    for (limb, first) in [SHOULDER[0] + 1, SHOULDER[1] + 1, THIGH[0], THIGH[1]].into_iter().enumerate() {
        for k in 0..2 {
            let along = (rest[first + k + 1].at - rest[first + k].at).normalize_or(-Vec3::Y);
            let turn = Quat::from_rotation_arc(before[limb][k] * along, now[limb][k] * along);
            now[limb][k] = (turn * before[limb][k]).normalize();
        }
        shape.turns[first] = now[limb][0];
        shape.turns[first + 1] = (now[limb][0].inverse() * now[limb][1]).normalize();
    }
    now
}

/// The lie of the land under a body, as a tilt in the model's frame. The edge of a step is no slope.
fn slope(floor: &dyn Fn(Vec2) -> f32, doing: &Doing) -> Quat {
    const REACH: f32 = 0.5;
    let rise = |way: Vec2| (floor(doing.at + way * REACH) - floor(doing.at - way * REACH)) / (2.0 * REACH);
    let ahead = forward(doing.yaw);
    let left = crate::math::right(doing.yaw) * -1.0;
    let (z, x) = (rise(ahead), rise(left));
    if z.abs().max(x.abs()) > 0.6 {
        return Quat::IDENTITY;
    }
    Quat::from_rotation_arc(Vec3::Y, Vec3::new(-x, 1.0, -z).normalize_or(Vec3::Y))
}
