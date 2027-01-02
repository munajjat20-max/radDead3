//! How a zombie attacks: a few swings that each zombie picks between.
//!
//! The pack has no attack clip, so the swings are built from joint turns laid
//! over the body (see [`crate::skeleton`]). Each swing has a wind-up, a quick
//! strike and a slower recovery. A zombie picks its swing from a seeded hash,
//! so the same zombie always fights the same way but a crowd does not move in
//! step, and one zombie changes swing from one attack to the next.

use crate::skeleton::{BoneId, Joint, Side, limit, limp_side};
use crate::variation::{Archetype, Variant};
use crate::zombie_pose::strike_touches;

/// Fraction of a swing spent winding up.
const WIND_UP_END: f32 = 0.35;
/// Fraction of a swing at which the strike lands.
const STRIKE_END: f32 = 0.55;
/// Seconds one swing takes for an average zombie.
pub const SWING_SECONDS: f32 = 1.3;

/// Health a swing from an average zombie takes off the player.
const SWING_DAMAGE: f32 = 14.0;

/// How far each of the three bones of the back straightens for a swing, and the neck and the head
/// lift, in radians.
const STRAIGHTEN: f32 = 0.18;
/// How much less each of those bones straightens in a body that much over the usual size: a brute
/// stoops to you, a short one draws itself up.
const STOOP: f32 = 0.35;
const LOOK_UP: f32 = 0.1;
/// How much lower the arms swing for each time over the usual size, in radians.
const AIM_DOWN: f32 = 2.0;

/// A kind of swing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackStyle {
    /// Both arms reach forward as the body lunges.
    Lunge,
    /// Both arms go up high and slam down.
    Smash,
    /// One arm sweeps across from the side.
    Swipe,
    /// Both arms spread wide, then close in and pull down.
    Grab,
    /// The head darts forward with the arms held out.
    Bite,
    /// The other arm sweeps outward, from across the body.
    Backhand,
    /// Both hands clasped overhead, then brought down together.
    Hammer,
    /// Both arms beat at the target one after the other.
    Flail,
}

impl AttackStyle {
    /// All the swings.
    pub const ALL: [Self; 8] = [
        Self::Lunge,
        Self::Smash,
        Self::Swipe,
        Self::Grab,
        Self::Bite,
        Self::Backhand,
        Self::Hammer,
        Self::Flail,
    ];
}

/// Seconds one swing takes for this zombie. Quicker zombies swing faster.
pub fn swing_seconds(variant: &Variant) -> f32 {
    SWING_SECONDS / variant.speed.clamp(0.7, 1.4)
}

/// Which swing number `time` seconds into an attack is, and how far through it.
pub fn swing_at(variant: &Variant, time: f32) -> (u32, f32) {
    let length = swing_seconds(variant);
    let swings = (time.max(0.0) / length).floor();
    (swings as u32, time.max(0.0) / length - swings)
}

/// How near a zombie of this `scale` comes to throw a blow, centre to centre in metres. It starts to
/// swing at `ZombieConfig::attack_range`, where many swings fall short; from here every one connects.
pub fn step_in_to(scale: f32) -> f32 {
    0.88 * scale
}

/// Fraction of a swing up to which its hands are still out: whoever they touch is struck.
const SPENT: f32 = 0.8;
/// Longest stretch of a swing judged in one look, in seconds: a slow frame must not skip the touch.
const LOOK: f32 = 1.0 / 60.0;

/// The blows of one zombie's attack, one a swing at most: a blow lands when the striking hand (or
/// the teeth) gets to the player, and not at all when it falls short.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Blows {
    seen: f32,
    landed: Option<u32>,
}

impl Blows {
    /// Whether a blow lands by `now`, in seconds since the attack began, on a player whose middle
    /// is `distance` metres from the zombie's. Call it every frame.
    ///
    /// shortcut: the player is taken to be straight ahead and standing; pass where the player is
    /// and how tall if a side step or a crouch should make a swing miss.
    pub fn land(&mut self, variant: &Variant, now: f32, distance: f32) -> bool {
        if now < self.seen {
            *self = Self::default();
        }
        let from = self.seen;
        self.seen = now;
        let looks = ((now - from) / LOOK).ceil().clamp(1.0, 120.0) as u32;
        for look in 1..=looks {
            let (swing, phase) = swing_at(variant, from + (now - from) * look as f32 / looks as f32);
            if self.landed != Some(swing)
                && (WIND_UP_END..=SPENT).contains(&phase)
                && strike_touches(variant, style_for(variant, swing), phase, distance)
            {
                self.landed = Some(swing);
                return true;
            }
        }
        false
    }
}

/// Whether a blow lands between `before` and `after`, both seconds since the attack began, for a
/// caller that does not know how far off the player is: at [`step_in_to`].
pub fn blow_lands(variant: &Variant, before: f32, after: f32) -> bool {
    let (swing, now) = swing_at(variant, after);
    let (last, was) = swing_at(variant, before);
    // Most frames are nowhere near a touch and need not work out when it is.
    let landed = |swing: u32, phase: f32| {
        phase > STRIKE_END || (phase >= WIND_UP_END && phase >= touch_phase(variant, style_for(variant, swing)))
    };
    if swing == last {
        landed(swing, now) && !landed(swing, was)
    } else {
        landed(swing, now) || !landed(last, was)
    }
}

/// How far through a swing the striking hand or teeth touch someone [`step_in_to`] away.
fn touch_phase(variant: &Variant, style: AttackStyle) -> f32 {
    const LOOKS: usize = 24;
    let at = |look: usize| WIND_UP_END + (STRIKE_END - WIND_UP_END) * look as f32 / LOOKS as f32;
    at((0..LOOKS).find(|&look| strike_touches(variant, style, at(look), step_in_to(variant.scale))).unwrap_or(LOOKS))
}

/// Where the body goes in a swing, `[left, up, ahead]` in metres at scale 1: back onto the rear
/// foot to wind up, then over the front one.
pub fn attack_hips(variant: &Variant, time: f32) -> [f32; 3] {
    let (swing, phase) = swing_at(variant, time);
    swing_hips(style_for(variant, swing), phase)
}

pub(crate) fn swing_hips(style: AttackStyle, phase: f32) -> [f32; 3] {
    let (far, dip) = match style {
        AttackStyle::Lunge => (0.3, 0.05),
        // Teeth are nearer the body than hands: it has to throw all of itself at you.
        AttackStyle::Bite => (0.56, -0.02),
        _ => (0.32, 0.05),
    };
    // The hips go first and the arm follows.
    let (back, hit) = (drawn(phase + 0.03), struck((phase + 0.03).min(1.0)));
    [0.0, -0.03 * back - dip * hit, -0.08 * back + far * hit]
}

/// Health one landed swing takes off the player. Heavier zombies hit harder.
pub fn swing_damage(variant: &Variant) -> f32 {
    SWING_DAMAGE * variant.mass.clamp(0.8, 1.6) * variant.archetype.strength()
}

/// The swing a zombie throws as its `swing`-th attack.
pub fn style_for(variant: &Variant, swing: u32) -> AttackStyle {
    let mixed = variant
        .attack_seed
        .wrapping_add(swing.wrapping_mul(0x9E37_79B1))
        .wrapping_mul(0x85EB_CA6B);
    let mut roll = (mixed >> 16) % 20;
    // Shares out of twenty, in the order of `AttackStyle::ALL`.
    let shares: [u32; 8] = match variant.archetype {
        Archetype::Brute => [2, 6, 2, 2, 1, 2, 4, 1],
        Archetype::Sprinter => [6, 1, 2, 2, 5, 2, 0, 2],
        Archetype::Berserker => [4, 3, 2, 2, 3, 1, 3, 2],
        // Rakes and bites; throws its weight; clubs with its forearms.
        Archetype::Screamer => [2, 0, 5, 1, 5, 2, 0, 5],
        Archetype::Bloater => [7, 4, 0, 7, 0, 0, 2, 0],
        Archetype::Riot => [1, 4, 2, 0, 3, 5, 5, 0],
        // A crawler has its own grab (`crate::crawl`).
        Archetype::Walker | Archetype::Limper | Archetype::Listener | Archetype::Crawler => [4, 3, 3, 3, 2, 2, 2, 1],
        Archetype::Stalker => [2, 4, 4, 1, 3, 2, 1, 1],
        Archetype::Spitter => [3, 2, 2, 4, 3, 1, 2, 1],
        Archetype::Hazmat => [3, 2, 2, 2, 1, 3, 4, 3],
        Archetype::Spider => [5, 0, 3, 2, 7, 1, 0, 2],
        Archetype::Knuckle => [1, 6, 3, 2, 0, 2, 6, 0],
        Archetype::Leaper => [7, 1, 2, 3, 5, 1, 0, 1],
        Archetype::Juggernaut => [1, 7, 2, 1, 0, 2, 7, 0],
        Archetype::Cinder => [3, 2, 3, 3, 2, 2, 1, 4],
        Archetype::Maw => [4, 0, 1, 5, 8, 1, 0, 1],
    };
    for (style, share) in AttackStyle::ALL.into_iter().zip(shares) {
        if roll < share {
            return style;
        }
        roll -= share;
    }
    AttackStyle::Flail
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How far the arms are drawn back: 0, rising to 1 at the end of the wind-up,
/// then back to 0 as the strike lands.
fn drawn(phase: f32) -> f32 {
    if phase < WIND_UP_END {
        smooth(phase / WIND_UP_END)
    } else if phase < STRIKE_END {
        1.0 - smooth((phase - WIND_UP_END) / (STRIKE_END - WIND_UP_END))
    } else {
        0.0
    }
}

/// How far the strike has swung through: 0 before it, 1 where it lands, then easing back.
fn struck(phase: f32) -> f32 {
    if phase < WIND_UP_END {
        0.0
    } else if phase < STRIKE_END {
        smooth((phase - WIND_UP_END) / (STRIKE_END - WIND_UP_END))
    } else {
        1.0 - smooth((phase - STRIKE_END) / (1.0 - STRIKE_END))
    }
}

/// The turn, as `[pitch, yaw, roll]` in radians, that the attack adds to a bone
/// `time` seconds after the attack began. Already inside the joint's limit.
pub fn attack_offset(variant: &Variant, time: f32, bone: BoneId) -> [f32; 3] {
    let (swing, phase) = swing_at(variant, time);
    swing_offset(variant, style_for(variant, swing), phase, bone)
}

/// The same for one swing, `phase` of the way through it.
pub(crate) fn swing_offset(variant: &Variant, style: AttackStyle, phase: f32, bone: BoneId) -> [f32; 3] {
    let (back, hit) = (drawn(phase), struck(phase));
    let mut turn = [0.0_f32; 3];
    // +1 for the left side, -1 for the right, so swings can be mirrored.
    let side = match bone.side {
        Side::Left => 1.0,
        Side::Right => -1.0,
        Side::Centre => 0.0,
    };
    match (style, bone.joint) {
        (AttackStyle::Lunge, Joint::UpperArm) => {
            turn[0] = 0.35 * back - 1.55 * hit;
            turn[2] = side * 0.15 * hit;
        }
        // The hands come up to the chest first, so they go for the throat and not the knees.
        (AttackStyle::Lunge, Joint::Forearm) => turn[0] = -1.5 * back,
        // Bent much further than this, the arms would point at the ground.
        (AttackStyle::Lunge, Joint::Spine | Joint::Chest) => turn[0] = -0.12 * back + 0.12 * hit,
                (AttackStyle::Lunge, Joint::Hips) => turn[0] = 0.15 * hit,

        (AttackStyle::Smash, Joint::UpperArm) => {
            turn[0] = -2.4 * back - 1.55 * hit;
            turn[2] = -side * 0.2 * back;
        }
        (AttackStyle::Smash, Joint::Forearm) => turn[0] = -0.7 * back - 0.2 * hit,
        (AttackStyle::Smash, Joint::Spine | Joint::Chest) => {
            let lean_back = if variant.archetype == Archetype::Bloater { -0.06 } else { -0.14 };
            turn[0] = lean_back * back + 0.12 * hit;
        }
        (AttackStyle::Smash, Joint::Neck | Joint::Head) => turn[0] = -0.15 * back,
        (AttackStyle::Smash, Joint::Hips) => turn[0] = 0.18 * hit,

        (AttackStyle::Swipe, Joint::UpperArm) => {
            if bone.side == limp_side(variant) {
                // Raised forward, swept from out wide to across the body.
                turn[0] = -1.4 * (back + hit).min(1.0);
                turn[1] = side * (0.7 * back - 0.9 * hit);
            } else {
                turn[0] = -0.35 * hit;
            }
        }
        (AttackStyle::Swipe, Joint::Forearm) => turn[0] = -0.5 * (back + hit).min(1.0),
        (AttackStyle::Swipe, Joint::Spine | Joint::Chest) => {
            let toward = if limp_side(variant) == Side::Left {
                1.0
            } else {
                -1.0
            };
            turn[1] = toward * (0.3 * back - 0.4 * hit);
            turn[0] = 0.12 * hit;
        }

        (AttackStyle::Grab, Joint::UpperArm) => {
            turn[0] = -0.4 * back - 1.5 * hit;
            turn[2] = side * (0.6 * back - 0.1 * hit);
        }
        (AttackStyle::Grab, Joint::Forearm) => turn[0] = -1.2 * back - 0.2 * hit,
        (AttackStyle::Grab, Joint::Spine | Joint::Chest) => turn[0] = -0.08 * back + 0.12 * hit,

        (AttackStyle::Bite, Joint::UpperArm) => turn[0] = -0.7 * (back + hit).min(1.0),
        (AttackStyle::Bite, Joint::Forearm) => turn[0] = -0.4 * (back + hit).min(1.0),
        (AttackStyle::Bite, Joint::Spine | Joint::Chest) => turn[0] = -0.18 * back - 0.04 * hit,
        // It goes for the neck: the head shoots out level, face first, and does not bow.
        (AttackStyle::Bite, Joint::Neck) => turn[0] = 0.2 * hit,
        (AttackStyle::Bite, Joint::Head) => turn[0] = 0.1 * back - 0.2 * hit,

        (AttackStyle::Backhand, Joint::UpperArm) => {
            if bone.side == limp_side(variant) {
                turn[0] = -0.35 * hit;
            } else {
                turn[0] = -1.4 * (back + hit).min(1.0);
                turn[1] = side * (-0.5 * back + 0.9 * hit);
            }
        }
        (AttackStyle::Backhand, Joint::Forearm) => turn[0] = -0.4 * (back + hit).min(1.0),
        (AttackStyle::Backhand, Joint::Spine | Joint::Chest) => {
            let toward = if limp_side(variant) == Side::Left {
                -1.0
            } else {
                1.0
            };
            turn[1] = toward * (0.3 * back - 0.4 * hit);
        }

        (AttackStyle::Hammer, Joint::UpperArm) => {
            turn[0] = -2.3 * back - 1.5 * hit;
            turn[2] = -side * 0.35 * (back + hit).min(1.0);
        }
        (AttackStyle::Hammer, Joint::Forearm) => turn[0] = -1.0 * back - 0.3 * hit,
        (AttackStyle::Hammer, Joint::Spine | Joint::Chest) => {
            let lean_back = if variant.archetype == Archetype::Bloater { -0.06 } else { -0.15 };
            turn[0] = lean_back * back + 0.12 * hit;
        }
        (AttackStyle::Hammer, Joint::Neck | Joint::Head) => turn[0] = -0.1 * back,
        (AttackStyle::Hammer, Joint::Hips) => turn[0] = 0.2 * hit,

        (AttackStyle::Flail, Joint::UpperArm) => {
            // A little raised in the wind-up; the left hand strikes first, then the right.
            let beat = ((phase - STRIKE_END) * 2.5 * std::f32::consts::TAU).cos();
            turn[0] = -0.3 * back - 1.6 * hit * (0.8 + 0.2 * side * beat);
            turn[2] = side * 0.3 * (back + hit).min(1.0);
        }
        (AttackStyle::Flail, Joint::Forearm) => turn[0] = -1.2 * back - 0.3 * hit,
        (AttackStyle::Flail, Joint::Spine | Joint::Chest) => {
            let beat = ((phase - STRIKE_END) * 2.5 * std::f32::consts::TAU).cos();
            turn[1] = 0.2 * (back + hit).min(1.0) * beat;
        }
        _ => {}
    }
    // It straightens up out of its stoop to strike, and keeps its eyes on you.
    let up = (back + hit).min(1.0);
    let tall = variant.scale - 1.0;
    match bone.joint {
        Joint::Spine | Joint::Chest => turn[0] -= (STRAIGHTEN - STOOP * tall) * up,
        Joint::Neck | Joint::Head => turn[0] -= LOOK_UP * up,
        // A tall one strikes down at you, not over your head.
        Joint::UpperArm => turn[0] += AIM_DOWN * tall.max(0.0) * up,
        _ => {}
    }
    limit(bone).scaled(1.4).clamp(turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn id(joint: Joint, side: Side) -> BoneId {
        BoneId { joint, side }
    }

    fn walker() -> Variant {
        let mut rng = Rng::new(3);
        Variant::roll(Archetype::Walker, &mut rng)
    }

    #[test]
    fn a_swing_starts_and_ends_at_rest() {
        let mut variant = walker();
        for seed in 0..20 {
            variant.attack_seed = seed * 7919;
            for joint in [Joint::UpperArm, Joint::Forearm, Joint::Spine, Joint::Head] {
                for side in [Side::Left, Side::Right] {
                    let start = attack_offset(&variant, 0.0, id(joint, side));
                    assert!(start.iter().all(|a| a.abs() < 1e-3), "{joint:?} {start:?}");
                }
            }
        }
    }

    #[test]
    fn the_swings_are_different_motions() {
        let mut seen = Vec::new();
        let mut variant = walker();
        for seed in 0..200u32 {
            variant.attack_seed = seed.wrapping_mul(2_654_435_761);
            let style = style_for(&variant, 0);
            if !seen.contains(&style) {
                seen.push(style);
            }
        }
        assert_eq!(seen.len(), AttackStyle::ALL.len());
    }

    fn peak_arm(variant: &Variant, style: AttackStyle) -> [f32; 3] {
        let mut best = [0.0_f32; 3];
        let mut shown = *variant;
        for seed in 0..500u32 {
            shown.attack_seed = seed;
            if style_for(&shown, 0) != style {
                continue;
            }
            for step in 0..=100 {
                let time = swing_seconds(&shown) * step as f32 / 100.0;
                let turn = attack_offset(&shown, time, id(Joint::UpperArm, limp_side(&shown)));
                for axis in 0..3 {
                    if turn[axis].abs() > best[axis].abs() {
                        best[axis] = turn[axis];
                    }
                }
            }
            break;
        }
        best
    }

    #[test]
    fn a_smash_raises_the_arm_higher_than_a_lunge_and_a_swipe_sweeps_sideways() {
        let variant = walker();
        let smash = peak_arm(&variant, AttackStyle::Smash);
        let lunge = peak_arm(&variant, AttackStyle::Lunge);
        let swipe = peak_arm(&variant, AttackStyle::Swipe);
        assert!(smash[0] < lunge[0] - 0.8, "smash {smash:?} lunge {lunge:?}");
        assert!(swipe[1].abs() > 0.5, "swipe {swipe:?}");
        assert!(lunge[1].abs() < 0.05, "a lunge does not sweep");
    }

    #[test]
    fn there_are_eight_swings_and_each_one_moves_the_body() {
        assert_eq!(AttackStyle::ALL.len(), 8);
        let variant = walker();
        for style in AttackStyle::ALL {
            let mut shown = variant;
            let seed = (0..2000u32)
                .find(|&seed| {
                    shown.attack_seed = seed;
                    style_for(&shown, 0) == style
                })
                .unwrap_or_else(|| panic!("{style:?} is never picked"));
            shown.attack_seed = seed;
            let mut moved = 0.0_f32;
            for step in 0..=100 {
                let time = swing_seconds(&shown) * step as f32 / 100.0;
                for joint in [Joint::UpperArm, Joint::Head, Joint::Spine] {
                    for side in [Side::Left, Side::Right] {
                        let turn = attack_offset(&shown, time, id(joint, side));
                        moved = moved.max(turn.iter().fold(0.0, |most: f32, a| most.max(a.abs())));
                    }
                }
            }
            assert!(moved > 0.2, "{style:?} barely moves: {moved}");
        }
    }

    #[test]
    fn the_strike_leans_the_body_into_it() {
        let variant = walker();
        // Against its wind-up: it starts from a stoop, and straightens up to swing.
        let mut lean = (f32::MAX, f32::MIN);
        for step in 0..=100 {
            let time = swing_seconds(&variant) * step as f32 / 100.0;
            let turn = attack_offset(&variant, time, id(Joint::Spine, Side::Centre));
            if step < 35 {
                lean.0 = lean.0.min(turn[0]);
            } else {
                lean.1 = lean.1.max(turn[0]);
            }
        }
        assert!(lean.1 - lean.0 > 0.15, "lean {lean:?}");
    }

    #[test]
    fn the_same_zombie_changes_swing_from_one_attack_to_the_next() {
        let variant = walker();
        let styles: Vec<_> = (0..30).map(|swing| style_for(&variant, swing)).collect();
        assert!(styles.windows(2).any(|pair| pair[0] != pair[1]));
        assert_eq!(
            styles,
            (0..30)
                .map(|swing| style_for(&variant, swing))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn brutes_smash_most_and_sprinters_lunge_most() {
        let count = |kind: Archetype, style: AttackStyle| {
            let mut rng = Rng::new(17);
            (0..600)
                .filter(|&i| style_for(&Variant::roll(kind, &mut rng), i) == style)
                .count()
        };
        assert!(
            count(Archetype::Brute, AttackStyle::Smash)
                > count(Archetype::Brute, AttackStyle::Lunge)
        );
        assert!(
            count(Archetype::Sprinter, AttackStyle::Lunge)
                > count(Archetype::Sprinter, AttackStyle::Smash)
        );
    }

    #[test]
    fn faster_zombies_swing_faster() {
        let mut slow = walker();
        let mut quick = walker();
        slow.speed = 0.7;
        quick.speed = 1.4;
        assert!(swing_seconds(&quick) < swing_seconds(&slow));
    }

    #[test]
    fn swings_follow_one_another_without_a_gap() {
        let variant = walker();
        let length = swing_seconds(&variant);
        let (first, _) = swing_at(&variant, length * 0.99);
        let (second, phase) = swing_at(&variant, length * 1.25);
        assert_eq!(first + 1, second);
        assert!((phase - 0.25).abs() < 1e-3);
    }

    #[test]
    fn an_attack_never_asks_a_joint_for_more_than_it_can_give() {
        let mut rng = Rng::new(31);
        let joints = [
            Joint::Hips,
            Joint::Spine,
            Joint::Chest,
            Joint::Neck,
            Joint::Head,
            Joint::UpperArm,
            Joint::Forearm,
        ];
        for _ in 0..100 {
            let variant = Variant::roll_any(&mut rng);
            for step in 0..60 {
                let time = step as f32 * 0.1;
                for joint in joints {
                    for side in [Side::Left, Side::Right, Side::Centre] {
                        let bone = id(joint, side);
                        assert!(
                            limit(bone)
                                .scaled(1.4)
                                .allows(attack_offset(&variant, time, bone))
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_blow_lands_once_per_swing_after_the_wind_up() {
        let variant = walker();
        let length = swing_seconds(&variant);
        let step = 1.0 / 60.0;
        let mut landed = Vec::new();
        let mut time = 0.0;
        while time < length * 3.0 {
            if blow_lands(&variant, time, time + step) {
                landed.push(time + step);
            }
            time += step;
        }
        assert_eq!(landed.len(), 3);
        for (swing, at) in landed.iter().enumerate() {
            let phase = at / length - swing as f32;
            assert!(phase >= WIND_UP_END && phase <= STRIKE_END + 0.05, "{phase}");
        }
    }

    #[test]
    fn nothing_lands_before_the_wind_up_ends() {
        let variant = walker();
        assert!(!blow_lands(&variant, 0.0, swing_seconds(&variant) * 0.3));
    }

    #[test]
    fn heavier_zombies_hit_harder() {
        let mut light = walker();
        let mut heavy = walker();
        light.mass = 0.8;
        heavy.mass = 1.6;
        assert!(swing_damage(&heavy) > swing_damage(&light));
        let mut berserker = heavy;
        berserker.archetype = Archetype::Berserker;
        assert!(swing_damage(&berserker) > swing_damage(&heavy));
    }
}
