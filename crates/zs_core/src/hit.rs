//! Bullet hits on a zombie: where on the body a shot landed, how hard it was, and how the
//! body answers (a bump on the bones near the hit, limbs that stay hurt).
//!
//! The brain keeps the numbers (`Zombie::take_hit`); this module holds the rules that do not
//! need a brain: the body's shape, the zones, damage falloff and the procedural flinch.

use crate::math::{Vec2, forward, right};
use crate::skeleton::{BoneId, Joint, Side};

/// Height of a zombie at scale 1, in metres.
pub const BODY_HEIGHT: f32 = 1.85;
/// Radius of the cylinder a bullet is tested against, in metres.
pub const BODY_RADIUS: f32 = 0.32;
/// Seconds a flinch bump takes to die away.
pub const REACTION_SECONDS: f32 = 1.0;
/// Most flinches kept at once. Older ones are dropped first.
pub const MAX_REACTIONS: usize = 8;

/// Where on the body a bullet landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Head,
    Chest,
    Belly,
    ArmLeft,
    ArmRight,
    LegLeft,
    LegRight,
}

impl Zone {
    /// Number of zones, for arrays indexed by [`Zone::index`].
    pub const COUNT: usize = 7;
    /// Every zone.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Head,
        Self::Chest,
        Self::Belly,
        Self::ArmLeft,
        Self::ArmRight,
        Self::LegLeft,
        Self::LegRight,
    ];

    /// Position in [`Zone::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// How much of a bullet's damage this zone takes.
    pub fn damage_multiplier(self) -> f32 {
        match self {
            Self::Head => 2.5,
            Self::Chest => 1.0,
            Self::Belly => 0.85,
            Self::ArmLeft | Self::ArmRight => 0.5,
            Self::LegLeft | Self::LegRight => 0.6,
        }
    }

    /// How much of a bullet's shove this zone turns into staggering.
    pub fn stagger_multiplier(self) -> f32 {
        match self {
            Self::Head => 1.5,
            Self::Chest => 1.0,
            Self::Belly => 1.1,
            Self::ArmLeft | Self::ArmRight => 0.5,
            Self::LegLeft | Self::LegRight => 0.9,
        }
    }

    /// Which side of the body the zone is on (`Centre` for head and trunk).
    pub fn side(self) -> Side {
        match self {
            Self::ArmLeft | Self::LegLeft => Side::Left,
            Self::ArmRight | Self::LegRight => Side::Right,
            _ => Side::Centre,
        }
    }

    /// An arm zone.
    pub fn is_arm(self) -> bool {
        matches!(self, Self::ArmLeft | Self::ArmRight)
    }

    /// A leg zone.
    pub fn is_leg(self) -> bool {
        matches!(self, Self::LegLeft | Self::LegRight)
    }
}

/// The zone for a point on the body: `height` from the soles up as a share of the body's
/// height, and `lateral` from -1 (the body's right edge) to 1 (its left edge).
pub fn zone_at(height: f32, lateral: f32) -> Zone {
    if height >= 0.84 {
        Zone::Head
    } else if height < 0.47 {
        if lateral >= 0.0 {
            Zone::LegLeft
        } else {
            Zone::LegRight
        }
    } else if lateral.abs() > 0.7 {
        if lateral > 0.0 {
            Zone::ArmLeft
        } else {
            Zone::ArmRight
        }
    } else if height >= 0.64 {
        Zone::Chest
    } else {
        Zone::Belly
    }
}

/// The zone of a world point on a zombie standing at `base` (ground position) facing `yaw`.
pub fn zone_of_point(point: [f32; 3], base: Vec2, yaw: f32, radius: f32, height: f32) -> Zone {
    let h = (point[1] / height.max(1e-3)).clamp(0.0, 1.0);
    let offset = Vec2::new(point[0] - base.x, point[2] - base.y);
    let lateral = (-offset.dot(right(yaw)) / radius.max(1e-3)).clamp(-1.0, 1.0);
    zone_at(h, lateral)
}

/// Where a bullet's path crossed a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentHit {
    /// How far along the segment, from 0 (its start) to 1 (its end).
    pub t: f32,
    /// The world point.
    pub point: [f32; 3],
}

/// The first place the segment `from`..`to` enters a standing body: a vertical cylinder with
/// its base centre at `base` on the floor. `None` if it misses.
pub fn segment_vs_body(
    from: [f32; 3],
    to: [f32; 3],
    base: Vec2,
    radius: f32,
    height: f32,
) -> Option<SegmentHit> {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let f = [from[0] - base.x, from[2] - base.y];
    let a = d[0] * d[0] + d[2] * d[2];
    let c = f[0] * f[0] + f[1] * f[1] - radius * radius;
    let (mut enter, mut exit) = (0.0_f32, 1.0_f32);
    if a < 1e-10 {
        // Straight up or down: inside the circle or never.
        if c > 0.0 {
            return None;
        }
    } else {
        let b = 2.0 * (f[0] * d[0] + f[1] * d[2]);
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return None;
        }
        let root = disc.sqrt();
        enter = enter.max((-b - root) / (2.0 * a));
        exit = exit.min((-b + root) / (2.0 * a));
    }
    if d[1].abs() < 1e-8 {
        if from[1] < 0.0 || from[1] > height {
            return None;
        }
    } else {
        let t0 = (0.0 - from[1]) / d[1];
        let t1 = (height - from[1]) / d[1];
        enter = enter.max(t0.min(t1));
        exit = exit.min(t0.max(t1));
    }
    if enter > exit {
        return None;
    }
    Some(SegmentHit {
        t: enter,
        point: [from[0] + d[0] * enter, from[1] + d[1] * enter, from[2] + d[2] * enter],
    })
}

/// How much of a gun's damage survives `distance` metres: all of it out to `effective_range`,
/// then a straight fall to 40 per cent at three times that, and no further.
pub fn falloff(distance: f32, effective_range: f32) -> f32 {
    let range = effective_range.max(1e-3);
    if distance <= range {
        1.0
    } else {
        (1.0 - 0.6 * ((distance - range) / (2.0 * range))).max(0.4)
    }
}

/// One bullet landing on a zombie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Where it landed.
    pub zone: Zone,
    /// Damage before the zone's multiplier (the gun's damage after distance falloff).
    pub damage: f32,
    /// How hard it shoves, before the zone's multiplier (the gun's impact after falloff).
    pub impact: f32,
    /// Which way the bullet was travelling on the ground, a unit vector.
    pub direction: Vec2,
    /// Where the shooter stood, so the zombie knows where to go.
    pub shooter: Vec2,
}

/// What one hit did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HitReport {
    /// Health taken off.
    pub damage: f32,
    /// The hit used up the last of the health.
    pub killed: bool,
    /// The hit threw the zombie to the floor.
    pub knocked_down: bool,
    /// The hit staggered the zombie: it steps back and cannot act for a moment.
    pub reeled: bool,
}

/// A flinch in progress, played over the animation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reaction {
    /// Where it landed.
    pub zone: Zone,
    /// Which way the bullet travelled on the ground, a unit vector.
    pub direction: Vec2,
    /// Size of the flinch: about 0.3 for a light hit up to 2 for a huge one.
    pub strength: f32,
    /// Seconds since the hit.
    pub age: f32,
    /// How many hits this zone had taken a moment before. A repeat flinches harder.
    pub repeat: u32,
    /// Which of the [`STYLES`] ways of flinching this zone plays.
    pub style: u8,
    /// A random number from -1 to 1 that tilts the flinch to one side or the other.
    pub twist: f32,
}

/// Flinch styles for each zone. Every hit picks one at random, so no two look alike.
pub const STYLES: u8 = 4;

/// Seconds from the hit to the peak of the flinch. It shows from the first frame, and is spread
/// over a few so the body is knocked there and not switched there.
const FLINCH_RISE: f32 = 0.085;

/// The shape of a flinch over time: a fast rise and a softer fall, peaking near 1.
pub fn bump(age: f32) -> f32 {
    if !(0.0..REACTION_SECONDS).contains(&age) {
        return 0.0;
    }
    let rise = (age / FLINCH_RISE).min(1.0);
    rise * (-(age - FLINCH_RISE).max(0.0) * 5.5).exp()
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How far a wounded arm has gone limp, from 0 to 1, given the damage it has taken.
pub fn arm_hang(wound: f32) -> f32 {
    smooth((wound - 40.0) / 80.0)
}

/// How far a wounded leg gives, from 0 to 1, given the damage it has taken.
pub fn leg_limp(wound: f32) -> f32 {
    smooth((wound - 50.0) / 90.0)
}

/// The turn, as `[pitch, yaw, roll]` in radians in the model's own frame, that the live flinches
/// and lasting wounds add to `bone`. Angles follow `zs_core::skeleton`: pitch forward is
/// positive, and a lean toward the body's left is a negative roll.
pub fn reaction_offset(
    yaw: f32,
    reactions: &[Reaction],
    wounds: &[f32; Zone::COUNT],
    bone: BoneId,
) -> [f32; 3] {
    let mut turn = [0.0_f32; 3];
    let ahead = forward(yaw);
    let left = right(yaw) * -1.0;
    for reaction in reactions {
        // The blow runs through the body: the part that is struck goes first, loose arms last.
        let lag = match (reaction.zone, bone.joint) {
            (Zone::Head | Zone::Chest | Zone::Belly, Joint::UpperArm | Joint::Forearm) => 0.045,
            (Zone::Chest | Zone::Belly, Joint::Neck | Joint::Head) => 0.025,
            _ => 0.0,
        };
        let a = bump(reaction.age - lag) * reaction.strength * (1.0 + 0.2 * reaction.repeat.min(3) as f32);
        if a <= 0.0 {
            continue;
        }
        // Positive `along` leans the body forward (shot from behind); `across` is the
        // push toward the body's left.
        let along = reaction.direction.dot(ahead);
        let across = reaction.direction.dot(left);
        let sign = match reaction.zone.side() {
            Side::Left => 1.0,
            Side::Right => -1.0,
            Side::Centre => 0.0,
        };
        let add = response(reaction.zone, bone, (along, across), sign, reaction.style, reaction.twist);
        for (total, extra) in turn.iter_mut().zip(add) {
            *total += extra * a;
        }
    }
    // Lasting wounds.
    for (zone, wound) in Zone::ALL.iter().zip(wounds) {
        let sign = match zone.side() {
            Side::Left => 1.0,
            Side::Right => -1.0,
            Side::Centre => 0.0,
        };
        if zone.is_arm() && bone.side == zone.side() {
            let hang = arm_hang(*wound);
            match bone.joint {
                Joint::UpperArm => turn[0] += 1.1 * hang,
                Joint::Forearm => turn[0] += 0.5 * hang,
                _ => {}
            }
        }
        if zone.is_leg() {
            let limp = leg_limp(*wound);
            match bone.joint {
                Joint::Hips => turn[2] += sign * 0.1 * limp,
                Joint::Calf if bone.side == zone.side() => turn[0] += 0.25 * limp,
                _ => {}
            }
        }
    }
    turn
}

/// How `bone` answers a unit flinch to `zone`: `[pitch, yaw, roll]`.
///
/// `push` is how far the bullet drove the body forward and toward its left. `style` picks one of
/// four ways of flinching for the zone, and `twist` leans it to one side.
fn response(zone: Zone, bone: BoneId, push: (f32, f32), sign: f32, style: u8, twist: f32) -> [f32; 3] {
    let (along, across) = push;
    // A shot from the side turns the body the way it went; one from the front, either way.
    let twist = if across.abs() > 0.35 { -twist.abs() * across.signum() } else { twist };
    let same_side = bone.side == zone.side();
    let j = bone.joint;
    match zone {
        Zone::Head => match (style % STYLES, j) {
            // Snap back or forward with the shot.
            (0, Joint::Head) => [0.9 * along, 0.3 * across, -0.5 * across],
            (0, Joint::Neck) => [0.5 * along, 0.0, -0.3 * across],
            (0, Joint::Spine | Joint::Chest) => [0.25 * along, 0.0, -0.1 * across],
            // Whipped round to the side: the one the shot drove it to, when it came from one.
            (1, Joint::Head) => [0.4 * along, 1.0 * twist, 0.7 * twist],
            (1, Joint::Neck) => [0.15 * along, 0.5 * twist, 0.4 * twist],
            (1, Joint::Spine | Joint::Chest) => [0.0, 0.2 * twist, 0.0],
            // The head is thrown and the shoulders hunch after it.
            (2, Joint::Head) => [0.7 * along, 0.0, 0.3 * twist - 0.4 * across],
            (2, Joint::Neck) => [0.6 * along, 0.0, 0.0],
            (2, Joint::Spine | Joint::Chest) => [0.3 * along, 0.0, 0.2 * twist],
            // Knocked askew, and the back arches.
            (3, Joint::Head) => [0.8 * along, 0.5 * twist, -0.3 * across],
            (3, Joint::Neck) => [0.3 * along, 0.0, 0.0],
            (3, Joint::Spine | Joint::Chest) => [-0.2, 0.0, 0.0],
            _ => [0.0; 3],
        },
        Zone::Chest | Zone::Belly => {
            let belly = zone == Zone::Belly;
            match (style % STYLES, j) {
                // Lurches with the shot (a belly shot always folds forward).
                (0, Joint::Spine | Joint::Chest) if belly => [0.55 + 0.2 * along, 0.0, -0.15 * across],
                (0, Joint::Spine | Joint::Chest) => [0.45 * along, 0.0, -0.25 * across],
                (0, Joint::Hips) => [if belly { 0.2 } else { 0.1 * along }, 0.0, 0.0],
                (0, Joint::Head) => [if belly { 0.3 } else { 0.35 * along }, 0.0, -0.15 * across],
                (0, Joint::Neck) => [0.2 * along, 0.0, 0.0],
                (0, Joint::UpperArm) => [if belly { -0.2 } else { 0.5 * along }, 0.0, -0.2 * across],
                // Twists round on the spot.
                (1, Joint::Spine | Joint::Chest) => [0.15 * along, 0.7 * twist, 0.2 * twist],
                (1, Joint::Head) => [0.0, -0.3 * twist, 0.0],
                (1, Joint::UpperArm) => [0.3 * along, 0.0, 0.2 * twist],
                // Doubles over.
                (2, Joint::Spine) => [0.8, 0.0, 0.0],
                (2, Joint::Chest) => [0.5, 0.0, 0.0],
                (2, Joint::Head) => [0.4, 0.0, 0.0],
                (2, Joint::Hips) => [0.25, 0.0, 0.0],
                (2, Joint::UpperArm) => [-0.3, 0.0, 0.0],
                // Throws the arms up and arches back.
                (3, Joint::Spine | Joint::Chest) => [-0.3, 0.0, 0.1 * twist],
                (3, Joint::Head) => [-0.3, 0.0, 0.0],
                (3, Joint::UpperArm) => [-0.9, 0.0, bone_side_sign(bone) * 0.4],
                (3, Joint::Forearm) => [-0.3, 0.0, 0.0],
                _ => [0.0; 3],
            }
        }
        Zone::ArmLeft | Zone::ArmRight => match (style % STYLES, j) {
            // Flung back by the shot.
            (0, Joint::UpperArm) if same_side => [0.9 * along, 0.0, sign * 0.5],
            (0, Joint::Forearm) if same_side => [-0.6, 0.0, 0.0],
            (0, Joint::Shoulder) if same_side => [0.2 * along, 0.0, 0.0],
            (0, Joint::Spine | Joint::Chest) => [0.0, -sign * 0.2, 0.0],
            (0, Joint::Head) => [0.0, sign * 0.2, 0.0],
            // Swings across the body.
            (1, Joint::UpperArm) if same_side => [-0.3, 0.0, -sign * 0.7],
            (1, Joint::Forearm) if same_side => [-0.5, 0.0, 0.0],
            (1, Joint::Spine | Joint::Chest) => [0.0, sign * 0.3, 0.0],
            // Clutches the arm.
            (2, Joint::UpperArm) if same_side => [0.3 * along, 0.0, sign * 0.2],
            (2, Joint::Forearm) if same_side => [-1.1, 0.0, 0.0],
            (2, Joint::Spine | Joint::Chest) => [0.2, 0.0, -sign * 0.15],
            (2, Joint::Head) => [0.1, 0.0, sign * 0.1],
            // Spun round at the shoulder.
            (3, Joint::UpperArm) if same_side => [0.3, 0.9 * twist, sign * 0.3],
            (3, Joint::Forearm) if same_side => [-0.4, 0.0, 0.0],
            (3, Joint::Spine | Joint::Chest) => [0.0, -sign * 0.35, 0.0],
            _ => [0.0; 3],
        },
        Zone::LegLeft | Zone::LegRight => match (style % STYLES, j) {
            // The knee buckles.
            (0, Joint::Thigh) if same_side => [-0.6, 0.0, 0.0],
            (0, Joint::Calf) if same_side => [0.9, 0.0, 0.0],
            (0, Joint::Hips) => [0.15 * along, 0.0, sign * 0.15],
            (0, Joint::Spine | Joint::Chest) => [0.25, 0.0, 0.0],
            // The knee comes up and the body drops.
            (1, Joint::Thigh) if same_side => [-0.9, 0.0, 0.0],
            (1, Joint::Calf) if same_side => [1.2, 0.0, 0.0],
            (1, Joint::Hips) => [0.1, 0.0, sign * 0.1],
            (1, Joint::Spine | Joint::Chest) => [0.3, 0.0, 0.0],
            // The foot kicks up behind.
            (2, Joint::Thigh) if same_side => [0.3 * along, 0.0, 0.0],
            (2, Joint::Calf) if same_side => [1.4, 0.0, 0.0],
            (2, Joint::Hips) => [0.0, 0.0, sign * 0.25],
            // The hips slew round.
            (3, Joint::Hips) => [0.1, 0.3 * twist, sign * 0.35 + 0.2 * twist],
            (3, Joint::Thigh) if same_side => [-0.3, 0.0, 0.0],
            (3, Joint::Calf) if same_side => [0.5, 0.0, 0.0],
            (3, Joint::Spine | Joint::Chest) => [0.0, 0.0, -sign * 0.2],
            _ => [0.0; 3],
        },
    }
}

fn bone_side_sign(bone: BoneId) -> f32 {
    match bone.side {
        Side::Left => 1.0,
        Side::Right => -1.0,
        Side::Centre => 0.0,
    }
}

/// How the whole body moves when it is hit, on top of the bones.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RootFlinch {
    /// Lean forward (positive) or back about the feet, in radians.
    pub pitch: f32,
    /// Lean to the body's left (negative) or right, in radians.
    pub roll: f32,
    /// How far the body is shoved along the bullet's ground direction, in metres at scale 1.
    pub shove: Vec2,
    /// How far the body sinks, in metres at scale 1.
    pub drop: f32,
}

/// The whole-body flinch for the live reactions of a zombie facing `yaw`.
pub fn root_flinch(yaw: f32, reactions: &[Reaction]) -> RootFlinch {
    let ahead = forward(yaw);
    let left = right(yaw) * -1.0;
    let mut total = RootFlinch::default();
    for reaction in reactions {
        let a = bump(reaction.age) * reaction.strength;
        if a <= 0.0 {
            continue;
        }
        total.pitch += 0.1 * a * reaction.direction.dot(ahead);
        total.roll -= 0.08 * a * reaction.direction.dot(left);
        total.shove = total.shove + reaction.direction * (0.035 * a);
        if reaction.style % STYLES == 2 {
            total.drop += 0.07 * a;
        }
    }
    total
}

/// A section of the body a bullet can hit. Each runs between two bones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Pelvis to lower spine.
    Hips,
    /// Lower spine to upper spine.
    Belly,
    /// Upper spine to the base of the neck.
    Chest,
    /// Base of the neck to the head.
    Neck,
    /// The head.
    Head,
    /// Collar bone to upper arm.
    Shoulder,
    /// Upper arm.
    UpperArm,
    /// Forearm.
    Forearm,
    /// The hand.
    Hand,
    /// Thigh.
    Thigh,
    /// Calf.
    Calf,
    /// Foot.
    Foot,
}

impl Part {
    /// Number of parts.
    pub const COUNT: usize = 12;
    /// Every part, in the order of [`part_radii`].
    pub const ALL: [Self; Self::COUNT] = [
        Self::Hips,
        Self::Belly,
        Self::Chest,
        Self::Neck,
        Self::Head,
        Self::Shoulder,
        Self::UpperArm,
        Self::Forearm,
        Self::Hand,
        Self::Thigh,
        Self::Calf,
        Self::Foot,
    ];

    /// Position in [`Part::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The zone a hit on this part counts as, for a part on `side`.
    pub fn zone(self, side: Side) -> Zone {
        let left = side == Side::Left;
        match self {
            Self::Hips | Self::Belly => Zone::Belly,
            Self::Chest | Self::Shoulder => Zone::Chest,
            Self::Neck | Self::Head => Zone::Head,
            Self::UpperArm | Self::Forearm | Self::Hand => {
                if left { Zone::ArmLeft } else { Zone::ArmRight }
            }
            Self::Thigh | Self::Calf | Self::Foot => {
                if left { Zone::LegLeft } else { Zone::LegRight }
            }
        }
    }
}

/// The seventeen places a hit can be felt, for reactions and lost limbs. Damage still goes by
/// [`Zone`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyPart {
    Head,
    Neck,
    Chest,
    Stomach,
    Pelvis,
    UpperArm(Limb),
    Forearm(Limb),
    Hand(Limb),
    Thigh(Limb),
    Shin(Limb),
    Foot(Limb),
}

/// Which arm or leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Limb {
    Left,
    Right,
}

impl BodyPart {
    /// Total number of distinct body parts.
    pub const COUNT: usize = 17;

    /// All 17 body parts in stable index order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Head,
        Self::Neck,
        Self::Chest,
        Self::Stomach,
        Self::Pelvis,
        Self::UpperArm(Limb::Left),
        Self::UpperArm(Limb::Right),
        Self::Forearm(Limb::Left),
        Self::Forearm(Limb::Right),
        Self::Hand(Limb::Left),
        Self::Hand(Limb::Right),
        Self::Thigh(Limb::Left),
        Self::Thigh(Limb::Right),
        Self::Shin(Limb::Left),
        Self::Shin(Limb::Right),
        Self::Foot(Limb::Left),
        Self::Foot(Limb::Right),
    ];

    /// Index in [`BodyPart::ALL`].
    pub fn index(self) -> usize {
        match self {
            Self::Head => 0,
            Self::Neck => 1,
            Self::Chest => 2,
            Self::Stomach => 3,
            Self::Pelvis => 4,
            Self::UpperArm(Limb::Left) => 5,
            Self::UpperArm(Limb::Right) => 6,
            Self::Forearm(Limb::Left) => 7,
            Self::Forearm(Limb::Right) => 8,
            Self::Hand(Limb::Left) => 9,
            Self::Hand(Limb::Right) => 10,
            Self::Thigh(Limb::Left) => 11,
            Self::Thigh(Limb::Right) => 12,
            Self::Shin(Limb::Left) => 13,
            Self::Shin(Limb::Right) => 14,
            Self::Foot(Limb::Left) => 15,
            Self::Foot(Limb::Right) => 16,
        }
    }

    /// Maps a body part to its damage [`Zone`].
    pub fn zone(self) -> Zone {
        match self {
            Self::Head | Self::Neck => Zone::Head,
            Self::Chest => Zone::Chest,
            Self::Stomach | Self::Pelvis => Zone::Belly,
            Self::UpperArm(Limb::Left) | Self::Forearm(Limb::Left) | Self::Hand(Limb::Left) => Zone::ArmLeft,
            Self::UpperArm(Limb::Right) | Self::Forearm(Limb::Right) | Self::Hand(Limb::Right) => Zone::ArmRight,
            Self::Thigh(Limb::Left) | Self::Shin(Limb::Left) | Self::Foot(Limb::Left) => Zone::LegLeft,
            Self::Thigh(Limb::Right) | Self::Shin(Limb::Right) | Self::Foot(Limb::Right) => Zone::LegRight,
        }
    }

    /// The place that feels a hit on `part` of `side`. The shoulder moves with the upper arm.
    pub fn of(part: Part, side: Side) -> Self {
        let limb = if side == Side::Left { Limb::Left } else { Limb::Right };
        match part {
            Part::Head => Self::Head,
            Part::Neck => Self::Neck,
            Part::Chest => Self::Chest,
            Part::Belly => Self::Stomach,
            Part::Hips => Self::Pelvis,
            Part::Shoulder | Part::UpperArm => Self::UpperArm(limb),
            Part::Forearm => Self::Forearm(limb),
            Part::Hand => Self::Hand(limb),
            Part::Thigh => Self::Thigh(limb),
            Part::Calf => Self::Shin(limb),
            Part::Foot => Self::Foot(limb),
        }
    }

    /// Bone index in `WALKER.bones` (0..20) that corresponds directly to this body part.
    pub fn bone_index(self) -> usize {
        match self {
            Self::Pelvis => 0,
            Self::Stomach => 1,
            Self::Chest => 3,
            Self::Neck => 4,
            Self::Head => 5,
            Self::UpperArm(Limb::Left) => 7,
            Self::Forearm(Limb::Left) => 8,
            Self::Hand(Limb::Left) => 9,
            Self::UpperArm(Limb::Right) => 11,
            Self::Forearm(Limb::Right) => 12,
            Self::Hand(Limb::Right) => 13,
            Self::Thigh(Limb::Left) => 14,
            Self::Shin(Limb::Left) => 15,
            Self::Foot(Limb::Left) => 16,
            Self::Thigh(Limb::Right) => 17,
            Self::Shin(Limb::Right) => 18,
            Self::Foot(Limb::Right) => 19,
        }
    }
}

/// Event emitted when a bullet hits one of the 17 body parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitTaken {
    pub part: BodyPart,
    pub point: [f32; 3],
    pub direction: [f32; 3],
    pub impact: f32,
    pub damage: f32,
}

/// Event emitted when a limb or extremity is shot off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimbLost {
    pub part: BodyPart,
    pub direction: [f32; 3],
    pub impact: f32,
}

/// Event emitted when a zombie is knocked to the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnockedDown {
    pub direction: [f32; 3],
    pub impact: f32,
}

/// Event emitted when a zombie dies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Died {
    pub part: BodyPart,
    pub direction: [f32; 3],
    pub impact: f32,
}

/// Critically damped angular spring per body bone (20 bones x 3 axes, zero heap allocations).
/// A hit pushes the struck bone strongest and attenuates cleanly to adjacent bones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitSprings {
    angle: [[f32; 3]; 20],
    vel: [[f32; 3]; 20],
}

impl Default for HitSprings {
    fn default() -> Self {
        Self {
            angle: [[0.0; 3]; 20],
            vel: [[0.0; 3]; 20],
        }
    }
}

impl HitSprings {
    /// Applies a directional hit impulse to `part`, with gentle falloff into connected bones.
    pub fn impulse(&mut self, part: BodyPart, yaw: f32, direction: Vec2, strength: f32) {
        let dir = direction.normalized_or_zero();
        let ahead = forward(yaw);
        let left = right(yaw) * -1.0;
        let along = dir.dot(ahead);
        let across = dir.dot(left);
        let s = strength.clamp(0.1, 2.5);
        let primary = part.bone_index();
        let kick = [1.0 * s * along.max(0.25) * if along < 0.0 { -1.0 } else { 1.0 }, 0.35 * s * across, -0.5 * s * across];
        for (idx, scale) in self.chain_for(primary, part) {
            for k in 0..3 {
                self.vel[idx][k] += kick[k] * 10.0 * scale;
            }
        }
    }

    fn chain_for(&self, primary: usize, part: BodyPart) -> [(usize, f32); 3] {
        // Hand hits barely move the chest (< 2°).
        match part {
            BodyPart::Hand(Limb::Left) => [(primary, 1.0), (8, 0.35), (3, 0.02)],
            BodyPart::Hand(Limb::Right) => [(primary, 1.0), (12, 0.35), (3, 0.02)],
            BodyPart::Forearm(Limb::Left) => [(primary, 1.0), (7, 0.35), (3, 0.08)],
            BodyPart::Forearm(Limb::Right) => [(primary, 1.0), (11, 0.35), (3, 0.08)],
            BodyPart::UpperArm(Limb::Left) => [(primary, 1.0), (6, 0.35), (3, 0.14)],
            BodyPart::UpperArm(Limb::Right) => [(primary, 1.0), (10, 0.35), (3, 0.14)],
            BodyPart::Head => [(primary, 1.0), (4, 0.35), (3, 0.12)],
            BodyPart::Neck => [(primary, 1.0), (5, 0.35), (3, 0.12)],
            BodyPart::Chest => [(primary, 1.0), (2, 0.35), (4, 0.12)],
            BodyPart::Stomach => [(primary, 1.0), (2, 0.35), (0, 0.12)],
            BodyPart::Pelvis => [(primary, 1.0), (1, 0.35), (14, 0.12)],
            BodyPart::Thigh(Limb::Left) => [(primary, 1.0), (15, 0.35), (0, 0.12)],
            BodyPart::Shin(Limb::Left) => [(primary, 1.0), (14, 0.35), (16, 0.12)],
            BodyPart::Foot(Limb::Left) => [(primary, 1.0), (15, 0.35), (14, 0.08)],
            BodyPart::Thigh(Limb::Right) => [(primary, 1.0), (18, 0.35), (0, 0.12)],
            BodyPart::Shin(Limb::Right) => [(primary, 1.0), (17, 0.35), (19, 0.12)],
            BodyPart::Foot(Limb::Right) => [(primary, 1.0), (18, 0.35), (17, 0.08)],
        }
    }

    /// Advances all bone springs by `dt` seconds and clamps angles to anatomical limits.
    pub fn tick(&mut self, dt: f32) {
        const STIFF: f32 = 85.0;
        const DAMP: f32 = 16.0;
        const MAX_RAD: f32 = 0.85;
        let h = dt.clamp(0.0, 0.05);
        for i in 0..20 {
            for k in 0..3 {
                let acc = -STIFF * self.angle[i][k] - DAMP * self.vel[i][k];
                self.vel[i][k] += acc * h;
                self.angle[i][k] = (self.angle[i][k] + self.vel[i][k] * h).clamp(-MAX_RAD, MAX_RAD);
                if self.angle[i][k].abs() < 1e-4 && self.vel[i][k].abs() < 1e-3 {
                    self.angle[i][k] = 0.0;
                    self.vel[i][k] = 0.0;
                }
            }
        }
    }

    /// Current angular offset `[pitch, yaw, roll]` in radians for bone `index` (0..20).
    pub fn offset(&self, index: usize) -> [f32; 3] {
        if index < 20 { self.angle[index] } else { [0.0; 3] }
    }
}

/// How thick each part of body `body` is, in metres at scale 1, in the order of [`Part::ALL`].
///
/// The walkers' rows are printed by `tools/build_zombies.py`: the radius holding 90 per cent of
/// the skin round each bone, with the thin parts padded so a thumb can still hit them.
/// The rows follow the game's body numbers: `BODY_FILES` in `zombies.rs` (four walkers, two sprinters,
/// two limpers, two listeners, two brutes), then the berserker, crawler, screamer, bloater and riot.
pub fn part_radii(body: usize) -> [f32; Part::COUNT] {
    const RADII: [[f32; Part::COUNT]; 17] = [
    // zombie_walker_male_a
    [0.182, 0.170, 0.149, 0.091, 0.110, 0.078, 0.068, 0.060, 0.070, 0.079, 0.072, 0.104],
    // zombie_walker_male_b
    [0.181, 0.169, 0.152, 0.080, 0.110, 0.087, 0.077, 0.060, 0.070, 0.066, 0.070, 0.091],
    // zombie_walker_female_a
    [0.183, 0.168, 0.162, 0.078, 0.110, 0.077, 0.065, 0.060, 0.070, 0.067, 0.070, 0.099],
    // zombie_walker_female_b
    [0.157, 0.135, 0.145, 0.077, 0.110, 0.068, 0.065, 0.060, 0.070, 0.067, 0.070, 0.087],
    // zombie_sprinter_male
    [0.133, 0.114, 0.134, 0.076, 0.110, 0.050, 0.065, 0.060, 0.070, 0.065, 0.070, 0.101],
    // zombie_sprinter_female
    [0.140, 0.101, 0.136, 0.072, 0.110, 0.050, 0.065, 0.060, 0.070, 0.065, 0.070, 0.088],
    // zombie_limper_male
    [0.208, 0.203, 0.150, 0.089, 0.110, 0.086, 0.080, 0.060, 0.070, 0.089, 0.097, 0.099],
    // zombie_limper_female
    [0.259, 0.205, 0.155, 0.079, 0.110, 0.083, 0.073, 0.071, 0.070, 0.080, 0.092, 0.097],
    // zombie_listener_male
    [0.158, 0.140, 0.141, 0.082, 0.110, 0.050, 0.070, 0.060, 0.070, 0.065, 0.070, 0.077],
    // zombie_listener_female
    [0.186, 0.157, 0.143, 0.080, 0.110, 0.050, 0.076, 0.060, 0.070, 0.085, 0.092, 0.077],
    // zombie_brute_male
    [0.205, 0.207, 0.213, 0.106, 0.110, 0.074, 0.129, 0.121, 0.070, 0.131, 0.115, 0.089],
    // zombie_brute_female
    [0.243, 0.234, 0.220, 0.095, 0.110, 0.116, 0.121, 0.110, 0.070, 0.137, 0.120, 0.084],
    // zombie_berserker
    [0.143, 0.167, 0.176, 0.097, 0.110, 0.133, 0.108, 0.078, 0.070, 0.082, 0.074, 0.070],
    // zombie_crawler
    [0.135, 0.153, 0.176, 0.092, 0.110, 0.094, 0.082, 0.073, 0.070, 0.065, 0.070, 0.070],
    // zombie_screamer
    [0.145, 0.121, 0.125, 0.070, 0.110, 0.050, 0.073, 0.087, 0.070, 0.065, 0.070, 0.073],
    // zombie_bloater: the belly (0.33) is set by hand, do not paste the printed 0.455 back. That wide, its
    // tube round the spine swallows the head, and hardly any shot at the head counts.
    [0.227, 0.330, 0.217, 0.119, 0.110, 0.134, 0.134, 0.112, 0.070, 0.118, 0.109, 0.085],
    // zombie_riot: the hips (0.154) are set by hand, do not paste the printed 0.210 back. That wide, they
    // cover the top of the thighs, and bare legs stop light bullets like armour.
    [0.154, 0.200, 0.192, 0.090, 0.145, 0.050, 0.091, 0.065, 0.070, 0.091, 0.088, 0.081],
    ];
    RADII[body.min(RADII.len() - 1)]
}

/// Where a bullet's path first enters the capsule round the segment `a`..`b`, with radius `radius`.
/// `from`..`to` is the bullet's step. Returns how far along it, from 0 to 1.
pub fn segment_vs_capsule(
    from: [f32; 3],
    to: [f32; 3],
    a: [f32; 3],
    b: [f32; 3],
    radius: f32,
) -> Option<f32> {
    let sub = |p: [f32; 3], q: [f32; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let dot = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let d = sub(to, from);
    let axis = sub(b, a);
    let axis_len2 = dot(axis, axis);
    let mut best: Option<f32> = None;
    let mut keep = |t: f32| {
        if (0.0..=1.0).contains(&t) && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    };
    // The two end caps: spheres.
    for centre in [a, b] {
        let m = sub(from, centre);
        let (qa, qb, qc) = (dot(d, d), 2.0 * dot(m, d), dot(m, m) - radius * radius);
        if qc <= 0.0 {
            keep(0.0);
        } else if qa > 1e-12 {
            let disc = qb * qb - 4.0 * qa * qc;
            if disc >= 0.0 {
                keep((-qb - disc.sqrt()) / (2.0 * qa));
            }
        }
    }
    // The tube between them: an infinite cylinder, kept where it lies between the caps.
    if axis_len2 > 1e-12 {
        let m = sub(from, a);
        let (dd, dm) = (dot(d, axis), dot(m, axis));
        let perp = |v: [f32; 3], s: f32| {
            [
                v[0] - axis[0] * s / axis_len2,
                v[1] - axis[1] * s / axis_len2,
                v[2] - axis[2] * s / axis_len2,
            ]
        };
        let (perp_d, perp_m) = (perp(d, dd), perp(m, dm));
        let (qa, qb, qc) = (
            dot(perp_d, perp_d),
            2.0 * dot(perp_m, perp_d),
            dot(perp_m, perp_m) - radius * radius,
        );
        let along = |t: f32| (dm + t * dd) / axis_len2;
        if qc <= 0.0 {
            if (0.0..=1.0).contains(&along(0.0)) {
                keep(0.0);
            }
        } else if qa > 1e-12 {
            let disc = qb * qb - 4.0 * qa * qc;
            if disc >= 0.0 {
                let t = (-qb - disc.sqrt()) / (2.0 * qa);
                if (0.0..=1.0).contains(&along(t)) {
                    keep(t);
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(joint: Joint, side: Side) -> BoneId {
        BoneId { joint, side }
    }

    const NO_WOUNDS: [f32; Zone::COUNT] = [0.0; Zone::COUNT];

    fn reaction(zone: Zone, direction: Vec2, strength: f32, age: f32) -> Reaction {
        Reaction {
            zone,
            direction,
            strength,
            age,
            repeat: 0,
            style: 0,
            twist: 1.0,
        }
    }

    #[test]
    fn every_part_is_felt_in_one_of_seventeen_places() {
        let places: std::collections::HashSet<_> =
            Part::ALL.iter().flat_map(|&p| [BodyPart::of(p, Side::Left), BodyPart::of(p, Side::Right)]).collect();
        assert_eq!(places.len(), 17);
        assert_eq!(BodyPart::of(Part::Shoulder, Side::Right), BodyPart::UpperArm(Limb::Right));
    }

    #[test]
    fn zones_follow_height_and_side() {
        assert_eq!(zone_at(0.95, 0.0), Zone::Head);
        assert_eq!(zone_at(0.72, 0.1), Zone::Chest);
        assert_eq!(zone_at(0.55, -0.2), Zone::Belly);
        assert_eq!(zone_at(0.7, 0.9), Zone::ArmLeft);
        assert_eq!(zone_at(0.7, -0.9), Zone::ArmRight);
        assert_eq!(zone_at(0.2, 0.3), Zone::LegLeft);
        assert_eq!(zone_at(0.2, -0.3), Zone::LegRight);
    }

    #[test]
    fn a_zone_is_read_off_the_body_facing_the_right_way() {
        // Yaw 0 faces -z. The body's left is -x there (forward -z, up y: left is -x).
        let base = Vec2::new(0.0, 0.0);
        let left_arm = zone_of_point([-0.3, 1.2, 0.0], base, 0.0, BODY_RADIUS, BODY_HEIGHT);
        let right_arm = zone_of_point([0.3, 1.2, 0.0], base, 0.0, BODY_RADIUS, BODY_HEIGHT);
        assert_eq!(left_arm, Zone::ArmLeft);
        assert_eq!(right_arm, Zone::ArmRight);
        // Turned half way round, the sides swap.
        let turned = zone_of_point([-0.3, 1.2, 0.0], base, std::f32::consts::PI, BODY_RADIUS, BODY_HEIGHT);
        assert_eq!(turned, Zone::ArmRight);
        assert_eq!(zone_of_point([0.0, 1.75, 0.0], base, 0.0, BODY_RADIUS, BODY_HEIGHT), Zone::Head);
        assert_eq!(zone_of_point([0.05, 0.3, 0.0], base, 0.0, BODY_RADIUS, BODY_HEIGHT).is_leg(), true);
    }

    #[test]
    fn a_bullet_crossing_the_body_hits_where_it_enters() {
        let base = Vec2::new(0.0, 0.0);
        let hit = segment_vs_body([0.0, 1.4, 5.0], [0.0, 1.4, -5.0], base, 0.3, 1.85).unwrap();
        assert!((hit.t - 0.47).abs() < 1e-3, "{}", hit.t);
        assert!((hit.point[2] - 0.3).abs() < 1e-3);
        // Over the head, wide of the body, and short of it all miss.
        assert!(segment_vs_body([0.0, 2.2, 5.0], [0.0, 2.2, -5.0], base, 0.3, 1.85).is_none());
        assert!(segment_vs_body([1.0, 1.0, 5.0], [1.0, 1.0, -5.0], base, 0.3, 1.85).is_none());
        assert!(segment_vs_body([0.0, 1.0, 5.0], [0.0, 1.0, 1.0], base, 0.3, 1.85).is_none());
        // Coming down on the head from above hits the top.
        let top = segment_vs_body([0.0, 4.0, 0.0], [0.0, -1.0, 0.0], base, 0.3, 1.85).unwrap();
        assert!((top.point[1] - 1.85).abs() < 1e-3);
        // A shot that starts inside hits at once.
        let inside = segment_vs_body([0.0, 1.0, 0.0], [0.0, 1.0, -5.0], base, 0.3, 1.85).unwrap();
        assert_eq!(inside.t, 0.0);
    }

    #[test]
    fn damage_holds_to_the_effective_range_then_thins_to_forty_per_cent() {
        assert_eq!(falloff(5.0, 20.0), 1.0);
        assert_eq!(falloff(20.0, 20.0), 1.0);
        assert!((falloff(40.0, 20.0) - 0.7).abs() < 1e-5);
        assert!((falloff(60.0, 20.0) - 0.4).abs() < 1e-5);
        assert_eq!(falloff(500.0, 20.0), 0.4);
    }

    #[test]
    fn the_head_takes_more_damage_than_the_chest_and_limbs_less() {
        assert!(Zone::Head.damage_multiplier() > Zone::Chest.damage_multiplier());
        assert!(Zone::ArmLeft.damage_multiplier() < Zone::Chest.damage_multiplier());
        assert!(Zone::LegRight.damage_multiplier() < Zone::Chest.damage_multiplier());
        for zone in Zone::ALL {
            assert_eq!(Zone::ALL[zone.index()], zone);
        }
    }

    #[test]
    fn a_flinch_rises_fast_and_is_gone_within_the_time() {
        assert_eq!(bump(0.0), 0.0);
        assert!(bump(0.08) > 0.9, "{}", bump(0.08));
        assert!(bump(0.08) > bump(0.5));
        assert!(bump(0.5) > bump(0.9));
        assert_eq!(bump(REACTION_SECONDS), 0.0);
        assert_eq!(bump(-1.0), 0.0);
        let peak = (0..100).map(|i| bump(i as f32 * 0.01)).fold(0.0, f32::max);
        assert!((0.95..1.05).contains(&peak), "{peak}");
    }

    #[test]
    fn a_head_shot_from_the_front_snaps_the_head_back() {
        // Facing -z; the bullet travels toward +z, so it hit the face.
        let front = Vec2::new(0.0, 1.0);
        let r = [reaction(Zone::Head, front, 1.0, 0.08)];
        let head = reaction_offset(0.0, &r, &NO_WOUNDS, id(Joint::Head, Side::Centre));
        assert!(head[0] < -0.5, "head pitches back: {head:?}");
        // From behind it snaps forward.
        let behind = [reaction(Zone::Head, Vec2::new(0.0, -1.0), 1.0, 0.08)];
        let head = reaction_offset(0.0, &behind, &NO_WOUNDS, id(Joint::Head, Side::Centre));
        assert!(head[0] > 0.5, "{head:?}");
    }

    #[test]
    fn a_belly_shot_folds_the_body_forward_and_a_leg_shot_buckles_the_knee() {
        let r = [reaction(Zone::Belly, Vec2::new(0.0, 1.0), 1.0, 0.08)];
        let spine = reaction_offset(0.0, &r, &NO_WOUNDS, id(Joint::Spine, Side::Centre));
        assert!(spine[0] > 0.3, "{spine:?}");
        let r = [reaction(Zone::LegLeft, Vec2::new(0.0, 1.0), 1.0, 0.08)];
        let hurt = reaction_offset(0.0, &r, &NO_WOUNDS, id(Joint::Calf, Side::Left));
        let other = reaction_offset(0.0, &r, &NO_WOUNDS, id(Joint::Calf, Side::Right));
        assert!(hurt[0] > 0.6, "{hurt:?}");
        assert_eq!(other, [0.0; 3]);
    }

    #[test]
    fn an_arm_shot_flings_only_that_arm() {
        let r = [reaction(Zone::ArmRight, Vec2::new(1.0, 0.0), 1.0, 0.08)];
        let hit = reaction_offset(0.0, &r, &NO_WOUNDS, id(Joint::UpperArm, Side::Right));
        let other = reaction_offset(0.0, &r, &NO_WOUNDS, id(Joint::UpperArm, Side::Left));
        assert!(hit[2].abs() > 0.3, "{hit:?}");
        assert_eq!(other, [0.0; 3]);
    }

    #[test]
    fn a_harder_hit_and_a_repeat_flinch_more() {
        let bone = id(Joint::Spine, Side::Centre);
        let at = |strength: f32, repeat: u32| {
            let mut r = reaction(Zone::Chest, Vec2::new(0.0, 1.0), strength, 0.08);
            r.repeat = repeat;
            reaction_offset(0.0, &[r], &NO_WOUNDS, bone)[0].abs()
        };
        assert!(at(2.0, 0) > at(0.5, 0) * 3.0);
        assert!(at(1.0, 2) > at(1.0, 0));
    }

    #[test]
    fn nothing_moves_without_a_flinch_or_a_wound_and_flinches_fade() {
        for zone in Zone::ALL {
            for joint in [Joint::Head, Joint::Spine, Joint::UpperArm, Joint::Thigh, Joint::Calf, Joint::Hips] {
                let bone = id(joint, Side::Left);
                assert_eq!(reaction_offset(0.7, &[], &NO_WOUNDS, bone), [0.0; 3]);
                let old = [reaction(zone, Vec2::new(0.0, 1.0), 1.0, REACTION_SECONDS + 0.1)];
                assert_eq!(reaction_offset(0.7, &old, &NO_WOUNDS, bone), [0.0; 3]);
            }
        }
    }

    #[test]
    fn a_wounded_arm_hangs_and_a_wounded_leg_limps_for_good() {
        let mut wounds = NO_WOUNDS;
        wounds[Zone::ArmLeft.index()] = 150.0;
        let arm = reaction_offset(0.0, &[], &wounds, id(Joint::UpperArm, Side::Left));
        let other = reaction_offset(0.0, &[], &wounds, id(Joint::UpperArm, Side::Right));
        assert!(arm[0] > 1.0, "{arm:?}");
        assert_eq!(other, [0.0; 3]);
        let mut wounds = NO_WOUNDS;
        wounds[Zone::LegRight.index()] = 180.0;
        let knee = reaction_offset(0.0, &[], &wounds, id(Joint::Calf, Side::Right));
        let hips = reaction_offset(0.0, &[], &wounds, id(Joint::Hips, Side::Centre));
        assert!(knee[0] > 0.2 && hips[2].abs() > 0.05, "{knee:?} {hips:?}");
        assert_eq!(arm_hang(10.0), 0.0);
        assert_eq!(leg_limp(10.0), 0.0);
    }
    fn flinch_with(zone: Zone, style: u8, bone: BoneId) -> [f32; 3] {
        let mut r = reaction(zone, Vec2::new(0.0, 1.0), 1.0, 0.08);
        r.style = style;
        r.twist = 0.8;
        reaction_offset(0.0, &[r], &NO_WOUNDS, bone)
    }

    #[test]
    fn every_zone_has_four_different_flinches() {
        let bones = [
            id(Joint::Head, Side::Centre),
            id(Joint::Spine, Side::Centre),
            id(Joint::UpperArm, Side::Left),
            id(Joint::UpperArm, Side::Right),
            id(Joint::Forearm, Side::Left),
            id(Joint::Forearm, Side::Right),
            id(Joint::Thigh, Side::Left),
            id(Joint::Thigh, Side::Right),
            id(Joint::Calf, Side::Left),
            id(Joint::Calf, Side::Right),
            id(Joint::Hips, Side::Centre),
        ];
        for zone in Zone::ALL {
            let looks: Vec<Vec<[f32; 3]>> = (0..STYLES)
                .map(|style| bones.iter().map(|&bone| flinch_with(zone, style, bone)).collect())
                .collect();
            for a in 0..looks.len() {
                assert!(looks[a].iter().any(|t| t.iter().any(|v| v.abs() > 0.1)), "{zone:?} style {a} does nothing");
                for b in a + 1..looks.len() {
                    assert_ne!(looks[a], looks[b], "{zone:?} styles {a} and {b} look the same");
                }
            }
            for look in &looks {
                for turn in look {
                    assert!(turn.iter().all(|v| v.abs() < 1.6), "{zone:?} turns too far: {turn:?}");
                }
            }
        }
    }

    #[test]
    fn the_twist_tilts_a_flinch_to_the_other_side() {
        let head = id(Joint::Head, Side::Centre);
        let mut a = reaction(Zone::Head, Vec2::new(0.0, 1.0), 1.0, 0.08);
        a.style = 1;
        let mut b = a;
        a.twist = 0.9;
        b.twist = -0.9;
        let left = reaction_offset(0.0, &[a], &NO_WOUNDS, head);
        let right = reaction_offset(0.0, &[b], &NO_WOUNDS, head);
        assert!(left[1] > 0.3 && right[1] < -0.3);
    }

    #[test]
    fn the_whole_body_leans_away_from_the_bullet_and_sinks_when_it_ducks() {
        // Facing -z, a bullet travelling +z hit the front: the body leans back.
        let mut r = reaction(Zone::Chest, Vec2::new(0.0, 1.0), 1.0, 0.08);
        let lean = root_flinch(0.0, &[r]);
        assert!(lean.pitch < -0.05 && lean.shove.y > 0.0 && lean.drop == 0.0, "{lean:?}");
        r.style = 2;
        assert!(root_flinch(0.0, &[r]).drop > 0.03);
        assert_eq!(root_flinch(0.0, &[]), RootFlinch::default());
    }

    #[test]
    fn a_capsule_is_hit_on_its_tube_its_caps_and_not_beside_it() {
        let (a, b) = ([0.0, 0.5, 0.0], [0.0, 1.5, 0.0]);
        // Through the middle of the tube.
        let t = segment_vs_capsule([0.0, 1.0, 5.0], [0.0, 1.0, -5.0], a, b, 0.2).unwrap();
        assert!((t - 0.48).abs() < 1e-3, "{t}");
        // Wide of it.
        assert!(segment_vs_capsule([0.5, 1.0, 5.0], [0.5, 1.0, -5.0], a, b, 0.2).is_none());
        // Over the top cap.
        assert!(segment_vs_capsule([0.0, 1.65, 5.0], [0.0, 1.65, -5.0], a, b, 0.2).is_some());
        assert!(segment_vs_capsule([0.0, 1.75, 5.0], [0.0, 1.75, -5.0], a, b, 0.2).is_none());
        // Falling onto the top.
        let t = segment_vs_capsule([0.0, 3.0, 0.0], [0.0, 0.0, 0.0], a, b, 0.2).unwrap();
        assert!((t - (3.0 - 1.7) / 3.0).abs() < 1e-3, "{t}");
        // Short of it, and starting inside it.
        assert!(segment_vs_capsule([0.0, 1.0, 5.0], [0.0, 1.0, 1.0], a, b, 0.2).is_none());
        assert_eq!(segment_vs_capsule([0.0, 1.0, 0.0], [0.0, 1.0, -5.0], a, b, 0.2), Some(0.0));
        // A point-like capsule is a sphere.
        assert!(segment_vs_capsule([0.0, 0.0, 5.0], [0.0, 0.0, -5.0], [0.0; 3], [0.0; 3], 0.1).is_some());
    }

    #[test]
    fn every_body_has_sensible_part_sizes() {
        for body in 0..=12 {
            let radii = part_radii(body);
            for (part, radius) in Part::ALL.iter().zip(radii) {
                assert!((0.05..0.3).contains(&radius), "body {body} {part:?} {radius}");
            }
            // The trunk is thicker than the limbs, and the head thicker than the neck.
            assert!(radii[Part::Chest.index()] > radii[Part::UpperArm.index()]);
            assert!(radii[Part::Head.index()] > radii[Part::Neck.index()]);
        }
        assert_eq!(part_radii(99), part_radii(16));
    }

    #[test]
    fn parts_map_to_their_zones_and_sides() {
        assert_eq!(Part::Head.zone(Side::Centre), Zone::Head);
        assert_eq!(Part::Neck.zone(Side::Centre), Zone::Head);
        assert_eq!(Part::Hips.zone(Side::Centre), Zone::Belly);
        assert_eq!(Part::Shoulder.zone(Side::Left), Zone::Chest);
        assert_eq!(Part::Forearm.zone(Side::Left), Zone::ArmLeft);
        assert_eq!(Part::Hand.zone(Side::Right), Zone::ArmRight);
        assert_eq!(Part::Calf.zone(Side::Left), Zone::LegLeft);
        assert_eq!(Part::Foot.zone(Side::Right), Zone::LegRight);
        for (i, part) in Part::ALL.iter().enumerate() {
            assert_eq!(part.index(), i);
        }
    }
}
