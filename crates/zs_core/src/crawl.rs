//! How a crawler moves: torn off at the waist, it drags itself along by its arms.
//!
//! The brain (`Zombie`) says where the crawler is; this poses the body there. One hand at a time
//! lifts, reaches ahead and plants its fingertips; from then on they stay on that spot of ground
//! while the body is hauled past ([`solve_two_bone`] bends the arm). The chest lurches with each
//! pull, the stump trails behind like a cart, and two strands of gut drag after it.
//!
//! Everything is worked out in the world (y up) and handed over as bone turns and shifts for the
//! zombies' shared skeleton (`tools/build_zombies.py`), whose bones all rest unturned.

use crate::hit::{Reaction, Zone, bump};
use crate::ik::solve_two_bone;
use crate::math::{Vec2, forward, wrap_angle, yaw_toward};
use crate::math3::{Quat, Vec3};
use crate::skeleton::Side;
use crate::sway::Spring;
use crate::variation::Carriage;

// The skeleton's rest offsets, bone to bone, for the left side (`skeleton()` in the script).
const HIPS_TO_SPINE: Vec3 = Vec3::new(0.0, 0.12, -0.005);
const SPINE_TO_SPINE1: Vec3 = Vec3::new(0.0, 0.12, -0.007);
const SPINE1_TO_CHEST: Vec3 = Vec3::new(0.0, 0.12, 0.0);
const CHEST_TO_ARM: Vec3 = Vec3::new(0.185, 0.085, 0.002);
const UPPER_ARM: Vec3 = Vec3::new(0.087, -0.275, -0.018);
const FOREARM: Vec3 = Vec3::new(0.073, -0.265, 0.028);
/// Wrist to the middle finger's knuckles and the end of its claw.
const FINGER: [Vec3; 4] = [
    Vec3::new(0.017, -0.070, 0.005),
    Vec3::new(0.010, -0.043, 0.0086),
    Vec3::new(0.0, -0.035, 0.0168),
    Vec3::new(0.0, -0.058, 0.026),
];
/// How far each finger joint is curled, in radians: a claw that digs in.
const CURL: [f32; 3] = [0.15, 0.40, 0.45];

/// Points in one strand of gut, its root at the stump included, and the strands.
pub const GUT_POINTS: usize = 5;
pub const STRANDS: usize = 2;
/// Length of gut between two points, and how high its middle lies over the floor it rests on.
/// The leg bones that carry the strands are moved to match in the script.
const GUT_LENGTH: f32 = 0.15;
const GUT_REST: f32 = 0.028;
/// Seconds of one step of the guts, and how quickly they are pulled straight, per second.
const GUT_STEP: f32 = 1.0 / 60.0;
const GUT_PULL: f32 = 14.0;
const GRAVITY: f32 = 9.8;

/// Height of the shoulders' bone and of the stump over the floor, crawling (belly-flat / chest-up) and dead.
const CHEST_UP_FLAT: f32 = 0.215;
const CHEST_UP_HIGH: f32 = 0.270;
const CHEST_DEAD: f32 = 0.125;
const STUMP_UP: f32 = 0.095;
/// How many distinct crawling animation styles exist (rolled from `CrawlBody::seed`).
pub const CRAWL_STYLES: usize = 20;

/// Per-crawler style variation: biomechanical shaping for reach, stance, lift arc,
/// torso carriage/rock, cadence, left/right arm dominance, head thrash, pull surge, and elbow flare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrawlStyle {
    pub reach_scale: f32,
    pub width_scale: f32,
    pub lift_scale: f32,
    pub chest_bias: f32,
    /// Torso roll intensity per reach (0.55..1.75).
    pub roll_scale: f32,
    /// Swing duration multiplier (0.75..1.35, clamped safely).
    pub cadence_scale: f32,
    /// Asymmetric left/right reach bias (-0.12..0.12; positive favors left arm).
    pub arm_asym: f32,
    /// Head thrash intensity vs fixed predator stare (0.5..1.9).
    pub head_sway: f32,
    /// Forward lurch punch multiplier on hand plant (0.55..1.45).
    pub surge_scale: f32,
    /// Wide crab-elbow flare vs tucked narrow haul (0.6..1.35).
    pub elbow_flare: f32,
}

/// Twenty distinct crawling styles covering steady hauls, injured asymmetric drags,
/// frantic scrambles, low belly-slithers, high-chest stalks, wide crab hauls, and exhausted drags.
pub const CRAWL_STYLE_TABLE: [CrawlStyle; CRAWL_STYLES] = [
    // 0: Steady haul
    CrawlStyle { reach_scale: 1.00, width_scale: 1.00, lift_scale: 1.00, chest_bias:  0.000, roll_scale: 1.00, cadence_scale: 1.00, arm_asym:  0.00, head_sway: 1.00, surge_scale: 1.00, elbow_flare: 1.00 },
    // 1: Wide-elbow drag
    CrawlStyle { reach_scale: 0.96, width_scale: 1.12, lift_scale: 0.90, chest_bias: -0.008, roll_scale: 1.10, cadence_scale: 1.06, arm_asym:  0.00, head_sway: 0.90, surge_scale: 0.92, elbow_flare: 1.18 },
    // 2: Frantic short scramble
    CrawlStyle { reach_scale: 0.91, width_scale: 0.96, lift_scale: 1.12, chest_bias:  0.010, roll_scale: 1.25, cadence_scale: 0.84, arm_asym:  0.02, head_sway: 1.45, surge_scale: 1.12, elbow_flare: 0.94 },
    // 3: Long lunge-pull
    CrawlStyle { reach_scale: 1.04, width_scale: 0.94, lift_scale: 1.06, chest_bias:  0.007, roll_scale: 0.92, cadence_scale: 1.08, arm_asym:  0.00, head_sway: 0.80, surge_scale: 1.22, elbow_flare: 0.88 },
    // 4: Belly-flat slither
    CrawlStyle { reach_scale: 0.98, width_scale: 1.08, lift_scale: 0.84, chest_bias: -0.012, roll_scale: 0.78, cadence_scale: 1.10, arm_asym: -0.02, head_sway: 0.72, surge_scale: 0.82, elbow_flare: 1.15 },
    // 5: High-chest stalk
    CrawlStyle { reach_scale: 1.02, width_scale: 0.92, lift_scale: 1.08, chest_bias:  0.012, roll_scale: 0.85, cadence_scale: 1.12, arm_asym:  0.00, head_sway: 0.65, surge_scale: 1.05, elbow_flare: 0.85 },
    // 6: Uneven wounded pull
    CrawlStyle { reach_scale: 0.94, width_scale: 1.10, lift_scale: 0.94, chest_bias: -0.006, roll_scale: 1.38, cadence_scale: 1.04, arm_asym:  0.06, head_sway: 1.15, surge_scale: 0.95, elbow_flare: 1.08 },
    // 7: Low-drag
    CrawlStyle { reach_scale: 0.92, width_scale: 1.04, lift_scale: 0.88, chest_bias: -0.010, roll_scale: 0.88, cadence_scale: 1.18, arm_asym: -0.04, head_sway: 0.78, surge_scale: 0.76, elbow_flare: 1.06 },
    // 8: Brisk claw-reach
    CrawlStyle { reach_scale: 1.03, width_scale: 1.05, lift_scale: 1.14, chest_bias:  0.011, roll_scale: 1.18, cadence_scale: 0.88, arm_asym:  0.00, head_sway: 1.30, surge_scale: 1.18, elbow_flare: 1.04 },
    // 9: Heavy lurch
    CrawlStyle { reach_scale: 0.97, width_scale: 1.09, lift_scale: 0.92, chest_bias:  0.004, roll_scale: 1.32, cadence_scale: 1.14, arm_asym:  0.03, head_sway: 0.92, surge_scale: 1.30, elbow_flare: 1.12 },
    // 10: Left-arm dominant injured drag
    CrawlStyle { reach_scale: 0.95, width_scale: 1.06, lift_scale: 0.96, chest_bias: -0.004, roll_scale: 1.58, cadence_scale: 1.08, arm_asym:  0.10, head_sway: 1.18, surge_scale: 1.08, elbow_flare: 1.14 },
    // 11: Right-arm dominant injured drag
    CrawlStyle { reach_scale: 0.95, width_scale: 1.06, lift_scale: 0.96, chest_bias: -0.004, roll_scale: 1.58, cadence_scale: 1.08, arm_asym: -0.10, head_sway: 1.18, surge_scale: 1.08, elbow_flare: 1.14 },
    // 12: Frantic rapid scramble
    CrawlStyle { reach_scale: 0.87, width_scale: 0.98, lift_scale: 1.16, chest_bias:  0.008, roll_scale: 1.42, cadence_scale: 0.78, arm_asym:  0.01, head_sway: 1.72, surge_scale: 1.15, elbow_flare: 0.96 },
    // 13: Low belly-slither ambush
    CrawlStyle { reach_scale: 0.99, width_scale: 1.16, lift_scale: 0.76, chest_bias: -0.024, roll_scale: 0.62, cadence_scale: 1.16, arm_asym:  0.00, head_sway: 0.58, surge_scale: 0.78, elbow_flare: 1.28 },
    // 14: High-chest snarling stalk
    CrawlStyle { reach_scale: 1.03, width_scale: 0.91, lift_scale: 1.10, chest_bias:  0.026, roll_scale: 0.72, cadence_scale: 1.24, arm_asym:  0.00, head_sway: 0.52, surge_scale: 1.12, elbow_flare: 0.82 },
    // 15: Wide crab-elbow haul
    CrawlStyle { reach_scale: 0.96, width_scale: 1.22, lift_scale: 0.98, chest_bias: -0.009, roll_scale: 1.22, cadence_scale: 1.02, arm_asym:  0.00, head_sway: 1.05, surge_scale: 1.32, elbow_flare: 1.32 },
    // 16: Thrashing desperate lunge
    CrawlStyle { reach_scale: 1.05, width_scale: 1.04, lift_scale: 1.28, chest_bias:  0.016, roll_scale: 1.48, cadence_scale: 0.85, arm_asym: -0.03, head_sway: 1.85, surge_scale: 1.40, elbow_flare: 1.08 },
    // 17: Sluggish exhausted drag
    CrawlStyle { reach_scale: 0.90, width_scale: 1.08, lift_scale: 0.74, chest_bias: -0.016, roll_scale: 0.68, cadence_scale: 1.32, arm_asym:  0.02, head_sway: 0.62, surge_scale: 0.60, elbow_flare: 1.12 },
    // 18: Convulsive twitch-pull
    CrawlStyle { reach_scale: 0.88, width_scale: 1.02, lift_scale: 1.18, chest_bias:  0.003, roll_scale: 1.70, cadence_scale: 0.82, arm_asym: -0.09, head_sway: 1.65, surge_scale: 1.26, elbow_flare: 1.02 },
    // 19: Narrow predator reach
    CrawlStyle { reach_scale: 1.07, width_scale: 0.85, lift_scale: 1.04, chest_bias:  0.014, roll_scale: 0.82, cadence_scale: 1.05, arm_asym:  0.00, head_sway: 0.56, surge_scale: 1.10, elbow_flare: 0.65 },
];

/// How far ahead of the shoulder a hand lands, how far behind that it lets go, and how wide.
const REACH_AHEAD: f32 = 0.50;
const LET_GO: f32 = 0.10;
const HAND_OUT: f32 = 0.09;
/// A planted hand is let go before its arm is this straight.
const STRETCH: f32 = 0.965;
/// How high a hand lifts between two holds.
const HAND_LIFT: f32 = 0.09;
/// Below this speed (m/s) the hands rest where they are.
const STILL: f32 = 0.03;

/// Seconds one grab takes, its wind-up, and when the hand closes on the leg.
pub const GRAB_SECONDS: f32 = 1.6;
pub const GRAB_WIND_UP: f32 = 0.45;
pub const GRAB_TOUCH: f32 = 0.65;
/// Seconds into a grab at which the hand lets go of the leg again.
const GRAB_OFF: f32 = 0.95;
/// How near its goal a hand must have come to have hold of the leg, in metres.
const GRIP: f32 = 0.08;
/// How high up the leg it grabs.
pub const LEG_HEIGHT: f32 = 0.16;

/// The bones in [`CrawlPose::turns`], in order, by their names after `mixamorig:`.
pub const BONES: [&str; 12] = [
    "Hips", "Spine", "Spine1", "Spine2", "Neck", "Head", "LeftArm", "LeftForeArm", "LeftHand",
    "RightArm", "RightForeArm", "RightHand",
];
/// The bones that carry each strand of gut, from the stump out. A crawler has no legs to need them.
pub const GUT_BONES: [&str; GUT_POINTS] = ["UpLeg", "Leg", "Foot", "ToeBase", "Toe_End"];

/// What the brain says this frame.
#[derive(Debug, Clone, Copy)]
pub struct CrawlInput<'a> {
    pub position: Vec2,
    pub yaw: f32,
    pub velocity: Vec2,
    /// Seconds into its attack and the spot on the player's leg it goes for.
    pub grab: Option<(f32, Vec3)>,
    pub reactions: &'a [Reaction],
    /// Dead, with the way the last shot pushed.
    pub dead: Option<Vec2>,
    /// Whether it keeps its chest raised (`Upright`) or hugs the floor (`Hunched`).
    pub carriage: Carriage,
}

/// Turns and shifts for the bones, each relative to its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrawlPose {
    /// Where the hips' bone is in the model's own space, at scale 1.
    pub hips: Vec3,
    /// One turn per bone in [`BONES`].
    pub turns: [Quat; 12],
    /// Each strand's bones ([`GUT_BONES`], left strand first): turn and shift.
    pub guts: [[(Quat, Vec3); GUT_POINTS]; STRANDS],
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    /// Fingertips on the ground, bearing the body.
    Planted,
    /// On its way through the air from `from` to its next hold.
    Swing { from: Vec3, turn: Quat, time: f32, lasts: f32 },
    /// Going for a leg, having started at `from`.
    Grab { from: Vec3, turn: Quat },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Hand {
    /// Where the fingertips are meant to be, and how the hand is turned.
    tip: Vec3,
    turn: Quat,
    hold: Hold,
    /// Where the arm really got them.
    real: Vec3,
}

/// The body of one crawler.
#[derive(Debug, Clone, PartialEq)]
pub struct CrawlBody {
    scale: f32,
    seed: u32,
    style: usize,
    /// The way the body lies, from stump to chest.
    lie: Vec2,
    chest: Spring,
    stump: f32,
    /// Forward lurch, roll to its left, and how far the neck is craned back.
    surge: Spring,
    roll: Spring,
    crane: Spring,
    hands: [Hand; 2],
    guts: [[Vec3; GUT_POINTS]; STRANDS],
    /// How fast each point of the guts is falling.
    falls: [[f32; GUT_POINTS]; STRANDS],
    owed: f32,
    age: f32,
    dead_for: f32,
    pose: CrawlPose,
}

fn flat(v: Vec2) -> Vec3 {
    Vec3::new(v.x, 0.0, v.y)
}

fn ground(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// +1 for the left hand (number 0), -1 for the right.
fn sign(hand: usize) -> f32 {
    if hand == 0 { 1.0 } else { -1.0 }
}

fn mirrored(v: Vec3, s: f32) -> Vec3 {
    Vec3::new(v.x * s, v.y, v.z)
}

/// The turn that carries direction `rest` onto `to` and, as near as it can, `rest_side` onto `side`.
fn aim(rest: Vec3, rest_side: Vec3, to: Vec3, side: Vec3) -> Quat {
    let swing = Quat::from_rotation_arc(rest.normalize_or(Vec3::Y), to);
    let now = (swing * rest_side).reject(to).normalize_or(Vec3::X);
    let want = side.reject(to).normalize_or(now);
    let angle = now.cross(want).dot(to).atan2(now.dot(want));
    Quat::from_axis_angle(to, angle) * swing
}

/// How finger joint 1, 2 or 3 of the left (`Side::Left`) or right hand is held.
pub fn finger_turn(side: Side, joint: usize) -> Quat {
    let s = if side == Side::Left { 1.0 } else { -1.0 };
    Quat::from_rotation_z(-s * CURL[joint.clamp(1, 3) - 1])
}

/// The middle fingertip from the wrist, in the hand's own frame.
fn fingertip(s: f32) -> Vec3 {
    let mut turn = Quat::IDENTITY;
    let mut at = mirrored(FINGER[0], s);
    for joint in 0..3 {
        turn = turn * Quat::from_rotation_z(-s * CURL[joint]);
        at += turn * mirrored(FINGER[joint + 1], s);
    }
    at
}

/// A hand laid palm down with its fingers along `ahead`, on ground whose normal is `up`.
fn palm_down(s: f32, ahead: Vec3, up: Vec3) -> Quat {
    let ahead = ahead.reject(up).normalize_or(Vec3::Z);
    // Hanging, the fingers point down and the back of the left hand faces the body's left.
    aim(-Vec3::Y, Vec3::X * s, ahead, up)
}

fn slope(floor: &impl Fn(Vec2) -> f32, at: Vec2) -> Vec3 {
    const D: f32 = 0.06;
    let rise = |d: Vec2| floor(at + d) - floor(at - d);
    let (x, z) = (rise(Vec2::new(D, 0.0)), rise(Vec2::new(0.0, D)));
    // The edge of a step is not a slope.
    if x.abs().max(z.abs()) > 3.0 * D {
        return Vec3::Y;
    }
    Vec3::new(-x, 2.0 * D, -z).normalize_or(Vec3::Y)
}

/// Whether a grab closes between `before` and `after`, both seconds since the attack began.
pub fn grab_lands(before: f32, after: f32) -> bool {
    let turn = |t: f32| ((t - GRAB_TOUCH) / GRAB_SECONDS).floor();
    after >= GRAB_TOUCH && turn(after) > turn(before.max(0.0))
}

/// Where a crawler at `from` takes hold of the leg of a player standing at `player`, on `floor`.
pub fn leg_spot(from: Vec2, player: Vec2, floor: f32) -> Vec3 {
    let near = player + (from - player).normalized_or_zero() * 0.09;
    Vec3::new(near.x, floor + LEG_HEIGHT, near.y)
}

impl CrawlBody {
    /// A crawler lying at `position`. `seed` sets its hands and pace apart from its neighbours'.
    pub fn new(position: Vec2, yaw: f32, scale: f32, seed: u32, floor: &impl Fn(Vec2) -> f32) -> Self {
        let ahead = forward(yaw);
        let left = -crate::math::right(yaw);
        let mix = seed.wrapping_mul(0x9E37_79B1);
        let part = |shift: u32| ((mix >> shift) & 255) as f32 / 255.0;
        let hand = |i: usize| {
            // Anywhere along the pull, the two about half a pull apart.
            let along = LET_GO + (REACH_AHEAD - LET_GO) * (part(8) + 0.5 * i as f32).fract();
            let at = position + ahead * (along * scale) + left * (sign(i) * (0.185 + HAND_OUT) * scale);
            let tip = Vec3::new(at.x, floor(at), at.y);
            Hand { tip, turn: palm_down(sign(i), flat(ahead), slope(floor, at)), hold: Hold::Planted, real: tip }
        };
        let stump = position - ahead * (0.35 * scale);
        let strand = |s: usize| {
            std::array::from_fn(|i| {
                let at = stump - ahead * (GUT_LENGTH * i as f32 * scale) + left * (sign(s) * 0.045 * scale);
                Vec3::new(at.x, floor(at) + GUT_REST * scale, at.y)
            })
        };
        let mut body = Self {
            scale,
            seed: mix,
            style: (seed as usize) % CRAWL_STYLES,
            lie: ahead,
            chest: Spring { position: floor(position) + CHEST_UP_FLAT * scale, velocity: 0.0 },
            stump: floor(stump) + STUMP_UP * scale,
            surge: Spring::default(),
            roll: Spring::default(),
            crane: Spring { position: 1.0, velocity: 0.0 },
            hands: [hand(0), hand(1)],
            guts: [strand(0), strand(1)],
            falls: [[0.0; GUT_POINTS]; STRANDS],
            owed: 0.0,
            age: part(16) * 10.0,
            dead_for: 0.0,
            pose: CrawlPose {
                hips: Vec3::ZERO,
                turns: [Quat::IDENTITY; 12],
                guts: [[(Quat::IDENTITY, Vec3::ZERO); GUT_POINTS]; STRANDS],
            },
        };
        let still = CrawlInput { position, yaw, velocity: Vec2::ZERO, grab: None, reactions: &[], dead: None, carriage: Carriage::Hunched };
        body.step(&still, floor, 0.0);
        body
    }

    /// The bones as of the last [`CrawlBody::step`].
    pub fn pose(&self) -> &CrawlPose {
        &self.pose
    }

    /// The fingertips of the left and right hand, in the world.
    pub fn fingertips(&self) -> [Vec3; 2] {
        self.hands.map(|hand| hand.real)
    }

    /// Whether the left and the right hand bear on the ground.
    pub fn planted(&self) -> [bool; 2] {
        self.hands.map(|hand| hand.hold == Hold::Planted)
    }

    /// The points of the guts, in the world.
    pub fn guts(&self) -> &[[Vec3; GUT_POINTS]; STRANDS] {
        &self.guts
    }

    /// Which style index in [`CRAWL_STYLE_TABLE`] this crawler uses.
    pub fn style_index(&self) -> usize {
        self.style
    }

    /// This crawler's biomechanical style entry.
    pub fn style(&self) -> CrawlStyle {
        CRAWL_STYLE_TABLE[self.style_index()]
    }

    /// Accumulated animation age in seconds, useful for secondary motion such as trailing legs.
    pub fn age(&self) -> f32 {
        self.age
    }

    /// Whether a grabbing hand has hold of `leg`.
    pub fn has_hold_of(&self, leg: Vec3) -> bool {
        self.hands
            .iter()
            .any(|hand| matches!(hand.hold, Hold::Grab { .. }) && hand.real.distance(leg) <= GRIP)
    }

    /// Moves the body along with its brain for `dt` seconds. `floor` gives the height of the floor.
    pub fn step(&mut self, input: &CrawlInput<'_>, floor: &impl Fn(Vec2) -> f32, dt: f32) {
        let k = self.scale;
        self.age += dt;
        let limp = if input.dead.is_some() {
            self.dead_for += dt;
            smooth(self.dead_for / 0.35)
        } else {
            0.0
        };
        let ahead = forward(input.yaw);
        let left = -crate::math::right(input.yaw);
        let flinch = Flinch::of(input.reactions, ahead, left);

        // Rearing back to strike, then lunging at the leg.
        let (mut rear, mut lunge) = (0.0, 0.0);
        if let Some((time, _)) = input.grab.filter(|_| input.dead.is_none()) {
            let t = time.rem_euclid(GRAB_SECONDS);
            rear = smooth(t / GRAB_WIND_UP) * (1.0 - smooth((t - GRAB_WIND_UP) / (GRAB_TOUCH - GRAB_WIND_UP)));
            lunge = smooth((t - GRAB_WIND_UP) / (GRAB_TOUCH - GRAB_WIND_UP)) * (1.0 - smooth((t - GRAB_OFF) / 0.4));
        }
        self.surge.update(0.13 * lunge - 0.05 * rear, 160.0, 15.0, dt);
        let chest_at = input.position + ahead * ((self.surge.position + flinch.along) * k) + left * (flinch.across * k);

        // The stump trails; it swings no further out than a spine bends.
        let trail = 0.35 * k;
        let stump_was = input.position - self.lie * trail;
        let drawn = (chest_at - (stump_was - input.velocity * dt)).normalized_or_zero();
        let bend = wrap_angle(yaw_toward(Vec2::ZERO, drawn) - input.yaw).clamp(-0.6, 0.6);
        self.lie = forward(input.yaw + bend);
        let stump_at = chest_at - self.lie * trail;

        // Heights, eased so a step in the floor does not jolt it. A dead one drops with a bounce.
        let style = self.style();
        let bias = if input.grab.is_some() { 0.0 } else { style.chest_bias };
        let chest_base = (if input.carriage == Carriage::Upright { CHEST_UP_HIGH } else { CHEST_UP_FLAT }
            + bias)
            .max(0.16);
        let up = (chest_base + 0.05 * rear + 0.6 * self.surge.position.max(0.0)) * (1.0 - limp) + CHEST_DEAD * limp;
        let chest_floor = floor(chest_at);
        self.chest.update(chest_floor + (up - flinch.drop) * k, 260.0, 20.0, dt);
        self.chest.position = self.chest.position.max(chest_floor + 0.10 * k);
        let stump_floor = floor(stump_at);
        self.stump += (stump_floor + STUMP_UP * k - self.stump) * (1.0 - (-14.0 * dt).exp());
        self.stump = self.stump.max(stump_floor + 0.07 * k);

        // Rolls off the reaching arm; a dead one slumps the way it was pushed.
        let lean = match input.dead {
            Some(push) => 0.55 * if push.dot(left) + 0.01 * sign((self.seed & 1) as usize) >= 0.0 { 1.0 } else { -1.0 },
            None => (0..2)
                .map(|i| if self.hands[i].hold == Hold::Planted { 0.0 } else { -0.16 * style.roll_scale * sign(i) })
                .sum(),
        };
        self.roll.update(lean, 60.0, 11.0, dt);
        self.crane.update(1.0 - 1.35 * limp, 90.0, 13.0, dt);

        // The trunk, from the stump up.
        let hips = Vec3::new(stump_at.x, self.stump, stump_at.y);
        let rise = ((self.chest.position - self.stump) / (0.36 * k)).clamp(-0.8, 0.8);
        let along = flat(self.lie) * (1.0 - rise * rise).sqrt() + Vec3::Y * rise;
        let roll = Quat::from_axis_angle(along, -(self.roll.position + flinch.roll));
        let trunk = roll * aim(Vec3::Y, Vec3::Z, along, -Vec3::Y);
        let arch = Quat::from_rotation_x(-0.05 * (1.0 - limp));
        let look = ((self.age * 0.9).sin() * 0.16 + (self.age * 2.3).sin() * 0.06) * style.head_sway;
        // Its last twitches.
        let twitch = if limp > 0.0 { (-self.dead_for * 2.2).exp() * (self.dead_for * 23.0).sin() * 0.12 } else { 0.0 };
        let turn_head = look * (1.0 - limp) + (0.7 * limp + twitch) * lean.signum() * limp - bend * 0.5;
        let crane = 0.52 * self.crane.position + flinch.snap + 0.15 * rear;
        let neck = Quat::from_rotation_x(-crane) * Quat::from_rotation_y(turn_head * 0.4);
        let head = Quat::from_rotation_x(-crane) * Quat::from_rotation_y(turn_head * 0.6 + flinch.whip)
            * Quat::from_rotation_z(0.12 * style.head_sway * (self.age * 0.7).cos() * (1.0 - limp));
        let chest_turn = trunk * arch * arch * arch;
        let chest = hips
            + trunk * (HIPS_TO_SPINE * k)
            + trunk * (arch * (SPINE_TO_SPINE1 * k))
            + trunk * (arch * (arch * (SPINE1_TO_CHEST * k)));

        let mut turns = [Quat::IDENTITY; 12];
        for i in 0..2 {
            let s = sign(i);
            let shoulder = chest + chest_turn * (mirrored(CHEST_TO_ARM, s) * k);
            self.move_hand(i, shoulder, input, floor, dt);
            if flinch.arm[i] && self.hands[i].hold == Hold::Planted && input.dead.is_none() {
                self.lift(i, 0.4);
            }
            let hand = &mut self.hands[i];
            let tip = hand.turn * (fingertip(s) * k);
            // The elbow stands out to the side, back and a little up: a way the arm itself never
            // points, or the elbow would flip over. Higher `elbow_flare` spreads wide and low;
            // keep lateral clearance so low-flare styles do not hit the forward-down grab singularity.
            let flare = style.elbow_flare.clamp(0.6, 1.35);
            let pole = flat(left) * (s * 0.8 * flare.max(1.0))
                + Vec3::Y * (0.45 / flare.sqrt())
                - flat(ahead) * (0.8 * flare.min(1.0));
            let mut wrist = hand.tip - tip;
            let (upper, lower) = (UPPER_ARM.length() * k, FOREARM.length() * k);
            // A free arm slows as it straightens; its elbow would snap otherwise.
            if hand.hold != Hold::Planted {
                let (away, near) = (wrist.distance(shoulder), (upper + lower) * 0.93);
                if away > near {
                    let room = (upper + lower) * 0.05;
                    let soft = near + room * (1.0 - (-(away - near) / room).exp());
                    wrist = shoulder.lerp(wrist, soft / away);
                }
            }
            let limb = solve_two_bone(shoulder.to_array(), wrist.to_array(), upper, lower, pole.to_array());
            let (elbow, wrist) = (Vec3::from_array(limb.elbow), Vec3::from_array(limb.wrist));
            hand.real = wrist + tip;
            let line = (wrist - shoulder).normalize_or(flat(ahead));
            let hinge = pole.reject(line).normalize_or(Vec3::Y).cross(line);
            let point = |rest: Vec3, to: Vec3| aim(mirrored(rest, s), -Vec3::X, to.normalize_or(line), hinge);
            let upper_turn = point(UPPER_ARM, elbow - shoulder);
            let lower_turn = point(FOREARM, wrist - elbow);
            turns[6 + 3 * i] = chest_turn.inverse() * upper_turn;
            turns[7 + 3 * i] = upper_turn.inverse() * lower_turn;
            turns[8 + 3 * i] = lower_turn.inverse() * hand.turn;
        }

        self.owed = (self.owed + dt).min(0.2);
        while self.owed >= GUT_STEP {
            self.owed -= GUT_STEP;
            self.drag_guts(stump_at, floor);
        }

        // Into the model's own space: it stands at the brain's spot and faces +z.
        let face = Quat::from_rotation_y(input.yaw + std::f32::consts::PI).inverse();
        let root = Vec3::new(input.position.x, floor(input.position), input.position.y);
        turns[0] = face * trunk;
        turns[1] = arch;
        turns[2] = arch;
        turns[3] = arch;
        turns[4] = neck;
        turns[5] = head;
        self.pose.turns = turns;
        self.pose.hips = face * (hips - root) * (1.0 / k);
        self.pose.guts = std::array::from_fn(|s| {
            let points = &self.guts[s];
            let (mut parent_turn, mut parent) = (trunk, hips);
            std::array::from_fn(|j| {
                let run = j.min(GUT_POINTS - 2);
                let way = (points[run + 1] - points[run]).normalize_or(-along);
                let turn = aim(-Vec3::Y, Vec3::Z, way, -Vec3::Y);
                let shift = parent_turn.inverse() * (points[j] - parent) * (1.0 / k);
                let local = parent_turn.inverse() * turn;
                (parent_turn, parent) = (turn, points[j]);
                (local, shift)
            })
        });
    }

    fn lift(&mut self, i: usize, lasts: f32) {
        let hand = &mut self.hands[i];
        hand.hold = Hold::Swing { from: hand.tip, turn: hand.turn, time: 0.0, lasts };
    }

    /// Plants, lifts, swings or grabs with hand `i`, whose shoulder is at `shoulder`.
    fn move_hand(&mut self, i: usize, shoulder: Vec3, input: &CrawlInput<'_>, floor: &impl Fn(Vec2) -> f32, dt: f32) {
        let (k, s) = (self.scale, sign(i));
        let ahead = forward(input.yaw);
        let out = -crate::math::right(input.yaw) * s;
        let speed = input.velocity.length();
        let other_holds = self.hands[1 - i].hold == Hold::Planted;
        let alive = input.dead.is_none();
        // Each crawler has its own stride, so no two keep time.
        let style = self.style();
        let base_stride = (REACH_AHEAD - 0.07 * (self.seed >> 24) as f32 / 255.0) * style.reach_scale;
        let stride = (base_stride * (1.0 + style.arm_asym * s)).clamp(0.32, 0.56);

        // Its turn to go for the leg?
        let grab = input.grab.filter(|(time, _)| {
            let which = (time.max(0.0) / GRAB_SECONDS) as usize + (self.seed & 1) as usize;
            alive && which % 2 == i && time.rem_euclid(GRAB_SECONDS) < GRAB_OFF
        });
        let hand = &mut self.hands[i];
        match (grab, hand.hold) {
            (Some(_), Hold::Planted | Hold::Swing { .. }) => hand.hold = Hold::Grab { from: hand.tip, turn: hand.turn },
            (None, Hold::Grab { .. }) => {
                hand.hold = Hold::Swing { from: hand.tip, turn: hand.turn, time: 0.0, lasts: 0.4 };
            }
            _ => {}
        }

        if hand.hold == Hold::Planted {
            let wrist = hand.tip - hand.turn * (fingertip(s) * k);
            let straight = shoulder.distance(wrist) / ((UPPER_ARM.length() + FOREARM.length()) * k);
            let from = ground(hand.tip - shoulder);
            let (along, wide) = (from.dot(ahead) / k, from.dot(out) / k);
            let spent = along < LET_GO || !(-0.12..0.34).contains(&wide);
            if straight > STRETCH || (alive && other_holds && spent && speed > STILL) {
                // Quicker hands at a chase, slow and heavy ones when it is only wandering.
                let cadence = style.cadence_scale.clamp(0.75, 1.35);
                self.lift(i, (0.24 / speed.max(0.01) * cadence).clamp(0.28, 1.05));
            }
        }

        let hand = &mut self.hands[i];
        match &mut hand.hold {
            Hold::Planted => {}
            Hold::Swing { from, turn, time, lasts } => {
                *time += dt;
                let u = (*time / *lasts).min(1.0);
                // Dead, the arm only drops where it is.
                let (reach, wide) = if alive { (stride, HAND_OUT * style.width_scale) } else { (0.30, 0.16) };
                let spot = ground(shoulder)
                    + ahead * (reach * k)
                    + out * (wide * k)
                    + input.velocity * (*lasts - *time).max(0.0);
                // No further than the arm will reach from where the shoulder is by then.
                let there = shoulder + flat(input.velocity) * (*lasts - *time).max(0.0);
                let wrist = ground(palm_down(s, flat(ahead), Vec3::Y) * (fingertip(s) * k));
                let (from_shoulder, drop) = (spot - wrist - ground(there), there.y - floor(spot));
                let most = ((UPPER_ARM.length() + FOREARM.length()) * k * 0.93).powi(2) - (drop - 0.03 * k).powi(2);
                let spot = ground(there) + wrist + from_shoulder.clamp_length_max(most.max(0.01).sqrt());
                let land = Vec3::new(spot.x, floor(spot), spot.y);
                let flat_hand = palm_down(s, flat(ahead), slope(floor, spot));
                let mut tip = from.lerp(land, smooth(u));
                tip.y += HAND_LIFT * style.lift_scale * k * (std::f32::consts::PI * u).sin().max(0.0);
                tip.y = tip.y.max(floor(ground(tip)));
                hand.tip = tip;
                hand.turn = turn.slerp(flat_hand, smooth(u));
                if u >= 1.0 {
                    hand.hold = Hold::Planted;
                    if alive && speed > STILL {
                        // The haul: the chest is flung forward, then sinks back before the next.
                        self.surge.velocity += 0.9 * style.surge_scale * (speed / 0.6).clamp(0.4, 1.2);
                    }
                }
            }
            Hold::Grab { from, turn } => {
                let Some((time, leg)) = grab else { return };
                let t = time.rem_euclid(GRAB_SECONDS);
                let cocked = shoulder + flat(ahead) * (0.36 * k) + flat(out) * (0.12 * k) + Vec3::Y * (0.15 * k);
                let raised = palm_down(s, flat(ahead), Vec3::Y * 0.8 - flat(out) * 0.4 + flat(ahead) * 0.3);
                let clutch = palm_down(s, flat(ahead), flat(out) * 0.9 + Vec3::Y * 0.4);
                if t < GRAB_WIND_UP {
                    let u = smooth(t / GRAB_WIND_UP);
                    hand.tip = from.lerp(cocked, u);
                    hand.turn = turn.slerp(raised, u);
                } else {
                    let u = ((t - GRAB_WIND_UP) / (GRAB_TOUCH - GRAB_WIND_UP)).min(1.0);
                    hand.tip = cocked.lerp(leg, u * u * (1.5 - 0.5 * u));
                    hand.turn = raised.slerp(clutch, u);
                    // Hangs on and hauls.
                    let haul = smooth((t - GRAB_TOUCH) / 0.25);
                    hand.tip = hand.tip - flat(ahead) * (0.05 * haul * k) - Vec3::Y * (0.05 * haul * k);
                }
                hand.tip.y = hand.tip.y.max(floor(ground(hand.tip)));
            }
        }
    }

    /// One step of the guts. Each point lies where it is until the one before it has gone further
    /// than the gut is long, then is pulled after it, and drops to whatever floor is under it.
    /// Gut stretches: only the distance over the ground is held, so it lies down over a step.
    fn drag_guts(&mut self, stump: Vec2, floor: &impl Fn(Vec2) -> f32) {
        let k = self.scale;
        let side = crate::math::right(yaw_toward(Vec2::ZERO, self.lie));
        let gives = 1.0 - (-GUT_PULL * GUT_STEP).exp();
        for (s, (strand, falls)) in self.guts.iter_mut().zip(&mut self.falls).enumerate() {
            let root = stump - side * (sign(s) * 0.045 * k);
            strand[0] = Vec3::new(root.x, floor(root) + GUT_REST * k, root.y);
            for i in 1..GUT_POINTS {
                let lead = ground(strand[i - 1]);
                let mut at = ground(strand[i]);
                let gap = at.distance(lead);
                let length = GUT_LENGTH * k;
                if gap > length {
                    at = at + (lead - at) * ((gap - length) / gap * gives);
                }
                falls[i] += GRAVITY * GUT_STEP;
                let rest = floor(at) + GUT_REST * k;
                let mut height = strand[i].y - falls[i] * GUT_STEP;
                if height <= rest {
                    height = rest;
                    falls[i] = 0.0;
                }
                strand[i] = Vec3::new(at.x, height, at.y);
            }
        }
    }
}

/// How the live hits throw a low body about.
#[derive(Default)]
struct Flinch {
    along: f32,
    across: f32,
    drop: f32,
    roll: f32,
    /// The head thrown back, and round.
    snap: f32,
    whip: f32,
    /// The arm that was hit loses its hold.
    arm: [bool; 2],
}

impl Flinch {
    fn of(reactions: &[Reaction], ahead: Vec2, left: Vec2) -> Self {
        let mut total = Self::default();
        for reaction in reactions {
            let a = bump(reaction.age) * reaction.strength.min(1.2);
            let (along, across) = (reaction.direction.dot(ahead), reaction.direction.dot(left));
            total.along += 0.04 * a * along;
            total.across += 0.03 * a * across;
            match reaction.zone {
                Zone::Head => {
                    total.snap += 0.35 * a;
                    total.whip += 0.4 * a * reaction.twist;
                }
                Zone::ArmLeft | Zone::ArmRight => {
                    let hand = usize::from(reaction.zone == Zone::ArmRight);
                    total.arm[hand] |= reaction.age < 0.04;
                    total.drop += 0.05 * a;
                    total.roll += 0.25 * a * sign(hand);
                }
                _ => {
                    total.drop += 0.07 * a;
                    total.roll += 0.3 * a * across;
                }
            }
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const CHASE: f32 = 0.69;

    fn level(_: Vec2) -> f32 {
        0.0
    }

    /// A hillside of about 17 degrees, slanting across the way it crawls.
    fn hill(p: Vec2) -> f32 {
        0.25 * p.y + 0.16 * p.x
    }

    /// A 0.18 m step up across the way it crawls, and down again.
    fn step(p: Vec2) -> f32 {
        if (-4.0..-2.0).contains(&p.y) { 0.18 } else { 0.0 }
    }

    /// Follows the bones the way the game does, and returns where bone `last` of the chain ends up.
    fn through_bones(body: &CrawlBody, input: &CrawlInput<'_>, floor: &impl Fn(Vec2) -> f32, hand: usize) -> Vec3 {
        let pose = body.pose();
        let s = sign(hand);
        let k = body.scale;
        let mut turn = Quat::from_rotation_y(input.yaw + std::f32::consts::PI);
        let root = Vec3::new(input.position.x, floor(input.position), input.position.y);
        let mut at = root + turn * (pose.hips * k);
        turn = turn * pose.turns[0];
        for (offset, local) in [
            (HIPS_TO_SPINE, pose.turns[1]),
            (SPINE_TO_SPINE1, pose.turns[2]),
            (SPINE1_TO_CHEST, pose.turns[3]),
            (mirrored(CHEST_TO_ARM, s), pose.turns[6 + 3 * hand]),
            (mirrored(UPPER_ARM, s), pose.turns[7 + 3 * hand]),
            (mirrored(FOREARM, s), pose.turns[8 + 3 * hand]),
        ] {
            at += turn * (offset * k);
            turn = turn * local;
        }
        let side = if hand == 0 { Side::Left } else { Side::Right };
        for joint in 0..4 {
            at += turn * (mirrored(FINGER[joint], s) * k);
            if joint < 3 {
                turn = turn * finger_turn(side, joint + 1);
            }
        }
        at
    }

    /// Crawls for `seconds` at `speed` while turning at `turning`, handing each frame to `see`.
    fn crawl(
        body: &mut CrawlBody,
        (mut at, mut yaw): (Vec2, f32),
        (speed, turning, seconds): (f32, f32, f32),
        floor: impl Fn(Vec2) -> f32,
        mut see: impl FnMut(&CrawlBody, &CrawlInput<'_>),
    ) -> (Vec2, f32) {
        for _ in 0..(seconds / DT) as usize {
            yaw += turning * DT;
            let velocity = forward(yaw) * speed;
            at = at + velocity * DT;
            let input = CrawlInput { position: at, yaw, velocity, grab: None, reactions: &[], dead: None, carriage: Carriage::Hunched };
            body.step(&input, &floor, DT);
            see(body, &input);
        }
        (at, yaw)
    }

    fn check_hands(name: &str, floor: fn(Vec2) -> f32, speed: f32, turning: f32) {
        let (mut worst_slide, mut worst_gap, mut holds) = (0.0_f32, 0.0_f32, 0);
        for seed in 1..12 {
            let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 0.95 + 0.01 * seed as f32, seed, &floor);
            let mut held: [Option<Vec3>; 2] = [None; 2];
            let _ = crawl(&mut body, (Vec2::ZERO, 0.0), (speed, turning, 12.0), floor, |body, input| {
                for hand in 0..2 {
                    if !body.planted()[hand] {
                        held[hand] = None;
                        continue;
                    }
                    let tip = through_bones(body, input, &floor, hand);
                    assert!(tip.distance(body.fingertips()[hand]) < 1e-3, "the bones say otherwise");
                    let start = *held[hand].get_or_insert_with(|| {
                        holds += 1;
                        tip
                    });
                    worst_slide = worst_slide.max(tip.distance(start));
                    worst_gap = worst_gap.max((tip.y - floor(ground(tip))).abs());
                }
            });
        }
        println!("{name}: {holds} holds, worst slide {:.1} mm, worst gap to the ground {:.1} mm", worst_slide * 1e3, worst_gap * 1e3);
        assert!(holds > 60, "{name}: {holds}");
        assert!(worst_slide <= 0.02, "{name}: slid {worst_slide}");
        assert!(worst_gap <= 0.02, "{name}: {worst_gap} off the ground");
    }

    #[test]
    fn planted_hands_stay_put_on_the_flat_on_a_slope_and_over_a_step() {
        check_hands("flat", level, CHASE, 0.0);
        check_hands("slope", hill, CHASE, 0.0);
        check_hands("step", step, CHASE, 0.0);
        check_hands("turning", level, CHASE, 0.9);
        check_hands("turning on a slope", hill, 0.4, 0.9);
        check_hands("slow", level, 0.2, 0.2);
    }

    #[test]
    fn it_goes_hand_over_hand() {
        for seed in 1..12 {
            let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, seed, &level);
            let mut lifts = Vec::new();
            let mut was = [true; 2];
            let _ = crawl(&mut body, (Vec2::ZERO, 0.0), (CHASE, 0.0, 12.0), level, |body, _| {
                let now = body.planted();
                assert!(now[0] || now[1], "nothing holds it");
                for hand in 0..2 {
                    if was[hand] && !now[hand] {
                        lifts.push(hand);
                    }
                }
                was = now;
            });
            assert!(lifts.len() > 14, "{lifts:?}");
            assert!(lifts.windows(2).skip(1).all(|w| w[0] != w[1]), "{lifts:?}");
        }
    }

    #[test]
    fn the_body_lurches_with_each_pull() {
        let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, 3, &level);
        let (mut least, mut most) = (f32::MAX, f32::MIN);
        let mut frame = 0;
        let _ = crawl(&mut body, (Vec2::ZERO, 0.0), (CHASE, 0.0, 6.0), level, |body, _| {
            frame += 1;
            if frame > 60 {
                least = least.min(body.surge.position);
                most = most.max(body.surge.position);
            }
        });
        println!("lurch {:.1} cm", (most - least) * 100.0);
        assert!((0.02..0.12).contains(&(most - least)), "{least} {most}");
    }

    #[test]
    fn no_two_crawlers_keep_time() {
        let lifts: Vec<Vec<usize>> = (0..10)
            .map(|seed| {
                let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, seed * 7919 + 13, &level);
                let (mut lifts, mut frame, mut was) = (Vec::new(), 0, true);
                let _ = crawl(&mut body, (Vec2::ZERO, 0.0), (CHASE, 0.0, 20.0), level, |body, _| {
                    let now = body.planted()[0];
                    if was && !now {
                        lifts.push(frame);
                    }
                    was = now;
                    frame += 1;
                });
                lifts
            })
            .collect();
        for a in 0..10 {
            for b in 0..a {
                let together = lifts[a].iter().filter(|x| lifts[b].iter().any(|y| x.abs_diff(*y) <= 1)).count();
                assert!(together * 2 < lifts[a].len(), "{a} and {b} lift together {together} of {} times", lifts[a].len());
            }
        }
    }

    /// Farthest any joint turned and any fingertip moved in one frame.
    fn jump(a: &CrawlPose, b: &CrawlPose) -> f32 {
        a.turns.iter().zip(&b.turns).map(|(x, y)| x.angle_to(*y)).fold(0.0, f32::max)
    }

    #[test]
    fn nothing_jumps_from_crawling_to_grabbing_to_being_shot_to_death() {
        for seed in 0..(CRAWL_STYLES as u32) {
            let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, seed, &level);
            let mut last = *body.pose();
            let mut worst = (0.0_f32, "");
            let (at, yaw) = crawl(&mut body, (Vec2::ZERO, 0.0), (CHASE, 0.3, 3.1), level, |body, _| {
                worst = worst_of(worst, jump(&last, body.pose()), "crawling");
                last = *body.pose();
            });
            let player = at + forward(yaw) * 0.65;
            let mut reaction = Reaction {
                zone: Zone::Head,
                direction: -forward(yaw),
                strength: 0.8,
                age: 0.0,
                repeat: 0,
                style: 0,
                twist: 0.5,
            };
            for frame in 0..480 {
                let time = frame as f32 * DT;
                let what = if frame < 170 { "grabbing" } else if frame < 230 { "shot" } else { "dying" };
                let reactions = if what == "shot" {
                    reaction.age += DT;
                    vec![reaction]
                } else {
                    Vec::new()
                };
                let input = CrawlInput {
                    position: at,
                    yaw,
                    velocity: Vec2::ZERO,
                    grab: (what == "grabbing").then(|| (time, leg_spot(at, player, 0.0))),
                    reactions: &reactions,
                    dead: (what == "dying").then_some(-forward(yaw)),
                    carriage: Carriage::Hunched,
                };
                body.step(&input, &level, DT);
                worst = worst_of(worst, jump(&last, body.pose()), what);
                last = *body.pose();
            }
            println!("seed {seed}: most a joint turned in a frame {:.3} rad, {}", worst.0, worst.1);
            assert!(worst.0 <= 0.36, "{worst:?}");
            assert!(body.chest.position < 0.2, "it lies flat in the end");
            // Dead still at the last.
            let dead = Some(-forward(yaw));
            let still = CrawlInput { position: at, yaw, velocity: Vec2::ZERO, grab: None, reactions: &[], dead, carriage: Carriage::Hunched };
            body.step(&still, &level, DT);
            // An angle this small is mostly rounding.
            assert!(jump(&last, body.pose()) < 4e-3, "{}", jump(&last, body.pose()));
        }
    }

    fn worst_of<'a>(a: (f32, &'a str), size: f32, what: &'a str) -> (f32, &'a str) {
        if size > a.0 { (size, what) } else { a }
    }

    #[test]
    fn a_grab_winds_up_and_does_its_harm_when_the_hand_closes() {
        assert!(GRAB_WIND_UP >= 0.3);
        for seed in 1..12 {
            let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, seed, &level);
            let leg = leg_spot(Vec2::ZERO, Vec2::new(0.1, -0.7), 0.0);
            let (mut touched, mut hurt) = (None, None);
            for frame in 1..(GRAB_SECONDS / DT) as usize {
                let (before, time) = ((frame - 1) as f32 * DT, frame as f32 * DT);
                let input = CrawlInput {
                    position: Vec2::ZERO,
                    yaw: 0.0,
                    velocity: Vec2::ZERO,
                    grab: Some((time, leg)),
                    reactions: &[],
                    dead: None,
                    carriage: Carriage::Hunched,
                };
                body.step(&input, &level, DT);
                if body.fingertips().iter().any(|tip| tip.distance(leg) < 0.03) {
                    touched.get_or_insert(time);
                }
                if grab_lands(before, time) {
                    assert!(body.has_hold_of(leg), "seed {seed}: hurt from {:?}", body.fingertips());
                    hurt = Some(time);
                }
            }
            let (touched, hurt) = (touched.expect("never touched"), hurt.expect("never hurt"));
            println!("seed {seed}: touches at {touched:.3} s, hurts at {hurt:.3} s");
            assert!((touched - hurt).abs() <= 0.0334 && touched >= 0.3);
        }
    }

    #[test]
    fn a_grab_misses_a_player_out_of_reach() {
        let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, 5, &level);
        let leg = leg_spot(Vec2::ZERO, Vec2::new(0.0, -1.2), 0.0);
        for frame in 0..60 {
            let grab = Some((frame as f32 * DT, leg));
            let input = CrawlInput { position: Vec2::ZERO, yaw: 0.0, velocity: Vec2::ZERO, grab, reactions: &[], dead: None, carriage: Carriage::Hunched };
            body.step(&input, &level, DT);
            assert!(!body.has_hold_of(leg));
        }
    }

    #[test]
    fn the_guts_lie_on_the_floor_and_follow_a_little_late() {
        for (name, floor) in [("flat", level as fn(Vec2) -> f32), ("slope", hill), ("step", step)] {
            let mut lowest = f32::MAX;
            for seed in 1..6 {
                let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, seed, &floor);
                let mut lag = 0.0_f32;
                // Stops at different places, some of them astride the step.
                let seconds = 2.6 + 0.35 * seed as f32;
                let (at, yaw) = crawl(&mut body, (Vec2::ZERO, 0.0), (CHASE, 0.1, seconds), floor, |body, _| {
                    for strand in body.guts() {
                        for point in strand {
                            lowest = lowest.min(point.y - floor(ground(*point)));
                        }
                        lag = lag.max(ground(strand[1]).distance(ground(strand[0])) - GUT_LENGTH);
                    }
                });
                assert!((0.01..0.10).contains(&lag), "{name}: slack {lag}");
                let _ = crawl(&mut body, (at, yaw), (0.0, 0.0, 1.5), floor, |_, _| {});
                let highest = body.guts().iter().flatten().map(|p| p.y - floor(ground(*p))).fold(0.0, f32::max);
                assert!((0.0..=0.03).contains(&highest), "{name}: {highest} up once settled");
            }
            println!("{name}: lowest while moving {:.1} mm over the floor", lowest * 1e3);
            assert!(lowest >= 0.0, "{name}: {lowest}");
        }
    }

    #[test]
    fn all_twenty_crawl_styles_keep_hands_planted_and_distinct() {
        assert_eq!(CRAWL_STYLES, 20);
        let mut seen = [false; CRAWL_STYLES];
        let mut chest_heights = [0.0_f32; CRAWL_STYLES];
        let mut max_rolls = [0.0_f32; CRAWL_STYLES];
        let mut left_right_gap = [0.0_f32; CRAWL_STYLES];

        for (name, floor) in [("flat", level as fn(Vec2) -> f32), ("slope", hill)] {
            for seed in 0..(CRAWL_STYLES as u32) {
                let mut body = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, seed, &floor);
                let idx = body.style_index();
                seen[idx] = true;
                let mut held: [Option<Vec3>; 2] = [None; 2];
                let (mut worst_slide, mut worst_gap, mut holds) = (0.0_f32, 0.0_f32, 0);
                let (mut sum_chest, mut frames) = (0.0_f32, 0usize);
                let mut peak_roll = 0.0_f32;
                let mut reach_sum = [0.0_f32; 2];
                let mut reach_n = [0usize; 2];
                let mut was = body.planted();
                let _ = crawl(&mut body, (Vec2::ZERO, 0.0), (CHASE, 0.0, 8.0), floor, |body, input| {
                    let now = body.planted();
                    assert!(now[0] || now[1], "{name} style {idx}: neither hand planted");
                    for hand in 0..2 {
                        if !now[hand] {
                            held[hand] = None;
                            was[hand] = false;
                            continue;
                        }
                        let tip = through_bones(body, input, &floor, hand);
                        assert!(
                            tip.distance(body.fingertips()[hand]) < 1e-3,
                            "{name} style {idx}: bone tip mismatch"
                        );
                        if !was[hand] {
                            let along = ground(tip - Vec3::new(input.position.x, 0.0, input.position.y))
                                .dot(forward(input.yaw));
                            reach_sum[hand] += along;
                            reach_n[hand] += 1;
                        }
                        was[hand] = true;
                        let start = *held[hand].get_or_insert_with(|| {
                            holds += 1;
                            tip
                        });
                        worst_slide = worst_slide.max(tip.distance(start));
                        worst_gap = worst_gap.max((tip.y - floor(ground(tip))).abs());
                    }
                    sum_chest += body.chest.position - floor(input.position);
                    peak_roll = peak_roll.max(body.roll.position.abs());
                    frames += 1;
                });
                assert!(holds >= 8, "{name} style {idx}: too few holds ({holds})");
                assert!(worst_slide <= 0.02, "{name} style {idx}: slid {worst_slide}");
                assert!(worst_gap <= 0.02, "{name} style {idx}: gap {worst_gap}");
                if name == "flat" {
                    chest_heights[idx] = sum_chest / frames as f32;
                    max_rolls[idx] = peak_roll;
                    if reach_n[0] > 0 && reach_n[1] > 0 {
                        left_right_gap[idx] = (reach_sum[0] / reach_n[0] as f32) - (reach_sum[1] / reach_n[1] as f32);
                    }
                }
            }
        }

        assert!(seen.iter().all(|&s| s), "every one of the 20 crawl styles must be reachable");
        // High-chest stalk (14) rides noticeably higher than low belly-slither ambush (13).
        assert!(
            chest_heights[14] - chest_heights[13] > 0.04,
            "expected style 14 chest higher than style 13: {} vs {}",
            chest_heights[14],
            chest_heights[13]
        );
        // Convulsive twitch-pull (18) rolls noticeably harder than low belly-slither ambush (13).
        assert!(
            max_rolls[18] > max_rolls[13] * 1.6,
            "expected style 18 roll > 1.6x style 13: {} vs {}",
            max_rolls[18],
            max_rolls[13]
        );
        // Left-arm dominant (10) and right-arm dominant (11) show opposite reach asymmetry.
        assert!(
            left_right_gap[10] > 0.02 && left_right_gap[11] < -0.02,
            "expected opposite arm asymmetry for 10/11: {} vs {}",
            left_right_gap[10],
            left_right_gap[11]
        );
        // Distinct style signatures across the full 20-entry table.
        for a in 0..CRAWL_STYLES {
            for b in (a + 1)..CRAWL_STYLES {
                assert_ne!(CRAWL_STYLE_TABLE[a], CRAWL_STYLE_TABLE[b], "duplicate style {a} and {b}");
            }
        }
    }
}
