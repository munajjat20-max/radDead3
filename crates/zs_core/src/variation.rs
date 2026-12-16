//! What makes one zombie different from the next.
//!
//! The pack has ten bodies and a single walk clip, so most of the variety is
//! rolled here: which body, how big, how heavy, how fast, which way it leans
//! and where in the walk it starts. Every roll comes from a seeded [`Rng`], so
//! a map can recreate the same crowd every time.

use crate::rng::Rng;

/// How many bodies the zombie pack ships with (five men and five women).
pub const BODY_COUNT: usize = 10;

/// The extra body that only the rare [`Archetype::Berserker`] wears. It has its own skeleton
/// and its own clips, and sits after the ten bodies of the pack.
pub const SPECIAL_BODY: usize = BODY_COUNT;

/// Every body there is: the pack's ten and the berserker's.
pub const TOTAL_BODIES: usize = BODY_COUNT + 1;

/// A broad kind of zombie. Each shifts the rolled numbers in its own direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Archetype {
    /// The common shambler.
    #[default]
    Walker,
    /// Big and slow. Hard to knock over and knocks others down.
    Brute,
    /// Light and quick. Falls easily.
    Sprinter,
    /// Hurt and dragging a leg. Slowest of all.
    Limper,
    /// Nearly blind but hears far: a noise draws it from well beyond a walker's earshot.
    Listener,
    /// Rare, lean and furious: faster than a sprinter and hits much harder. Hard to stagger.
    Berserker,
}

impl Archetype {
    /// All kinds, for picking one at random.
    pub const ALL: [Self; 6] = [
        Self::Walker,
        Self::Brute,
        Self::Sprinter,
        Self::Limper,
        Self::Listener,
        Self::Berserker,
    ];

    /// One zombie in this many is a berserker.
    pub const BERSERKER_ONE_IN: u32 = 20;

    /// Picks a kind. Walkers are the most common.
    pub fn roll(rng: &mut Rng) -> Self {
        if rng.next_u32() % Self::BERSERKER_ONE_IN == 0 {
            return Self::Berserker;
        }
        match rng.next_u32() % 10 {
            0..=3 => Self::Walker,
            4 | 5 => Self::Limper,
            6 | 7 => Self::Sprinter,
            8 => Self::Listener,
            _ => Self::Brute,
        }
    }

    /// (mass, speed, scale) multipliers before random spread is added.
    fn base(self) -> (f32, f32, f32) {
        match self {
            Self::Walker => (1.0, 1.0, 1.0),
            Self::Brute => (2.5, 0.8, 1.12),
            Self::Sprinter => (0.8, 1.5, 0.97),
            Self::Limper => (0.9, 0.55, 1.0),
            Self::Listener => (1.0, 0.9, 1.0),
            Self::Berserker => (2.0, 1.6, 1.0),
        }
    }

    /// How much harder than a walker one landed swing hits.
    pub fn strength(self) -> f32 {
        match self {
            Self::Berserker => 1.4,
            _ => 1.0,
        }
    }

    /// How much farther than a walker this kind hears a noise.
    pub fn hearing(self) -> f32 {
        match self {
            Self::Listener => 1.7,
            _ => 1.0,
        }
    }

    /// How much of a walker's sight range and view width this kind has.
    pub fn sight(self) -> f32 {
        match self {
            Self::Listener => 0.45,
            _ => 1.0,
        }
    }
}

/// One zombie's rolled look and feel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variant {
    /// The kind it was rolled as.
    pub archetype: Archetype,
    /// Which of the [`TOTAL_BODIES`] bodies to show.
    pub body: usize,
    /// Height multiplier for the model.
    pub scale: f32,
    /// Weight relative to an average zombie.
    pub mass: f32,
    /// Walking speed multiplier.
    pub speed: f32,
    /// How far the spine leans forward, in radians.
    pub lean: f32,
    /// How far the head tilts to one side, in radians. The sign is the side.
    pub head_tilt: f32,
    /// How high the arms are held, 0 (hanging) to 1 (reaching).
    pub arm_raise: f32,
    /// How badly a leg drags, 0 to 1. Slows that side of the walk.
    pub limp: f32,
    /// Where in the walk clip it starts, 0 to 1, so a crowd does not step in time.
    pub phase: f32,
    /// How much darker or paler the skin tint is, from -1 to 1.
    pub tint: f32,
    /// Decides which attacks this zombie picks and in what order.
    pub attack_seed: u32,
}

impl Variant {
    /// Rolls a zombie of the given kind.
    pub fn roll(archetype: Archetype, rng: &mut Rng) -> Self {
        let (mass, speed, scale) = archetype.base();
        let body = (rng.next_u32() as usize) % BODY_COUNT;
        let body = if archetype == Archetype::Berserker { SPECIAL_BODY } else { body };
        let limp = match archetype {
            Archetype::Limper => 0.6 + unit(rng) * 0.4,
            Archetype::Berserker => 0.0,
            _ => (unit(rng) - 0.75).max(0.0) * 1.2,
        };
        Self {
            archetype,
            body,
            scale: scale * spread(rng, 0.05),
            mass: mass * spread(rng, 0.12),
            speed: speed * spread(rng, 0.12),
            lean: 0.04 + unit(rng) * 0.22,
            head_tilt: rng.signed() * 0.35,
            arm_raise: unit(rng),
            limp,
            phase: unit(rng),
            tint: rng.signed(),
            attack_seed: rng.next_u32(),
        }
    }

    /// Rolls the kind and then the zombie.
    pub fn roll_any(rng: &mut Rng) -> Self {
        let archetype = Archetype::roll(rng);
        Self::roll(archetype, rng)
    }

    /// Walk clip speed for a zombie moving at `speed` m/s.
    ///
    /// The clip was made for `clip_speed` m/s, so playing it at this rate keeps
    /// the feet on the ground instead of gliding. The limp is not slowed here:
    /// a zombie that drags a leg is already slower through its `speed`.
    pub fn playback_speed(&self, speed: f32, clip_speed: f32) -> f32 {
        (speed / clip_speed.max(0.01)).clamp(0.0, 3.0)
    }
}

/// A number from 0 up to (not including) 1.
fn unit(rng: &mut Rng) -> f32 {
    rng.signed() * 0.5 + 0.5
}

/// A multiplier from `1 - amount` up to `1 + amount`.
fn spread(rng: &mut Rng, amount: f32) -> f32 {
    1.0 + rng.signed() * amount
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_rolls_the_same_crowd() {
        let crowd = |seed| {
            let mut rng = Rng::new(seed);
            (0..6)
                .map(|_| Variant::roll_any(&mut rng))
                .collect::<Vec<_>>()
        };
        assert_eq!(crowd(11), crowd(11));
        assert_ne!(crowd(11), crowd(12));
    }

    #[test]
    fn every_roll_stays_inside_its_bounds() {
        let mut rng = Rng::new(5);
        for _ in 0..500 {
            let v = Variant::roll_any(&mut rng);
            assert!(v.body < TOTAL_BODIES);
            assert!((0.0..=1.0).contains(&v.arm_raise));
            assert!((0.0..=1.0).contains(&v.phase));
            assert!((0.0..=1.0).contains(&v.limp));
            assert!((-1.0..=1.0).contains(&v.tint));
            assert!(v.lean > 0.0 && v.lean < 0.3);
            assert!(v.scale > 0.85 && v.scale < 1.25);
            assert!(v.mass > 0.5 && v.speed > 0.4);
        }
    }

    #[test]
    fn a_big_crowd_uses_every_body_and_every_kind() {
        let mut rng = Rng::new(9);
        let mut bodies = [false; TOTAL_BODIES];
        let mut kinds = Vec::new();
        for _ in 0..300 {
            let v = Variant::roll_any(&mut rng);
            bodies[v.body] = true;
            if !kinds.contains(&v.archetype) {
                kinds.push(v.archetype);
            }
        }
        assert!(bodies.iter().all(|&seen| seen), "{bodies:?}");
        assert_eq!(kinds.len(), Archetype::ALL.len());
    }

    #[test]
    fn kinds_differ_the_way_their_names_say() {
        let mean = |kind: Archetype| {
            let mut rng = Rng::new(3);
            let rolls: Vec<_> = (0..200).map(|_| Variant::roll(kind, &mut rng)).collect();
            let n = rolls.len() as f32;
            (
                rolls.iter().map(|v| v.mass).sum::<f32>() / n,
                rolls.iter().map(|v| v.speed).sum::<f32>() / n,
            )
        };
        let (walker_mass, walker_speed) = mean(Archetype::Walker);
        let (brute_mass, brute_speed) = mean(Archetype::Brute);
        let (sprinter_mass, sprinter_speed) = mean(Archetype::Sprinter);
        let (_, limper_speed) = mean(Archetype::Limper);
        assert!(brute_mass > walker_mass * 1.5 && brute_speed < walker_speed);
        assert!(sprinter_mass < walker_mass && sprinter_speed > walker_speed * 1.2);
        assert!(limper_speed < walker_speed * 0.7);
        let (berserker_mass, berserker_speed) = mean(Archetype::Berserker);
        assert!(berserker_speed > sprinter_speed * 1.05 && berserker_mass > walker_mass * 1.5);
    }

    #[test]
    fn berserkers_are_rare_and_wear_their_own_body() {
        let mut rng = Rng::new(77);
        let n = 4000;
        let found: Vec<_> = (0..n)
            .map(|_| Variant::roll_any(&mut rng))
            .filter(|v| v.archetype == Archetype::Berserker)
            .collect();
        let share = found.len() as f32 / n as f32;
        assert!((0.02..0.09).contains(&share), "{share}");
        assert!(found.iter().all(|v| v.body == SPECIAL_BODY && v.limp == 0.0));
        assert!(Archetype::Berserker.strength() > Archetype::Walker.strength());
    }

    #[test]
    fn limpers_always_limp() {
        let mut rng = Rng::new(1);
        for _ in 0..100 {
            assert!(Variant::roll(Archetype::Limper, &mut rng).limp >= 0.6);
        }
    }

    #[test]
    fn walk_clip_speed_follows_ground_speed() {
        let mut rng = Rng::new(2);
        let mut v = Variant::roll(Archetype::Walker, &mut rng);
        v.limp = 0.0;
        assert!((v.playback_speed(1.0, 1.0) - 1.0).abs() < 1e-6);
        assert!((v.playback_speed(2.0, 1.0) - 2.0).abs() < 1e-6);
        assert!(v.playback_speed(0.0, 1.0).abs() < 1e-6);
        v.limp = 1.0;
        assert!(
            (v.playback_speed(1.0, 1.0) - 1.0).abs() < 1e-6,
            "a limp is slow through speed, not the clip"
        );
    }
}
