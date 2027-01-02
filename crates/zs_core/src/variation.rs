//! What makes one zombie different from the next.
//!
//! Each kind has its own bodies and there is a single walk clip, so most of the
//! variety is rolled here: which body, how big, how heavy, how fast, which way it leans
//! and where in the walk it starts. Every roll comes from a seeded [`Rng`], so
//! a map can recreate the same crowd every time.

use std::ops::Range;

use crate::rng::Rng;

/// Every body there is. The numbers are handed out in [`Archetype::bodies`].
pub const TOTAL_BODIES: usize = 37;

/// The bodies only one of the special kinds wears.
pub const BERSERKER_BODY: usize = 22;
pub const CRAWLER_BODY: usize = 23;
pub const CRAWLER_ONELEG_BODY: usize = 24;
pub const SCREAMER_BODY: usize = 25;
pub const BLOATER_BODY: usize = 26;
pub const RIOT_BODY: usize = 27;
pub const STALKER_BODY: usize = 28;
pub const SPITTER_BODY: usize = 29;
pub const HAZMAT_BODY: usize = 30;
pub const SPIDER_BODY: usize = 31;
pub const KNUCKLE_BODY: usize = 32;
pub const LEAPER_BODY: usize = 33;
pub const JUGGERNAUT_BODY: usize = 34;
pub const CINDER_BODY: usize = 35;
pub const MAW_BODY: usize = 36;

/// Share of spawned zombies that stand and move upright instead of hunched.
pub const UPRIGHT_SHARE: f32 = 0.5;

/// How a zombie carries its spine and head, using the same body model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Carriage {
    /// Bent forward in the classic zombie shamble.
    #[default]
    Hunched,
    /// Standing straighter with looser, counter-swinging arms.
    Upright,
}

/// Whether `body` is a woman: the second half of each common kind's bodies, and the screamer.
pub fn is_female(body: usize) -> bool {
    matches!(
        body,
        4 | 5 | 6 | 7 | 10 | 11 | 14 | 15 | 18 | 21 | SCREAMER_BODY | SPITTER_BODY | LEAPER_BODY
    )
}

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
    /// Rare, tall and furious: faster than a sprinter and hits much harder. Hard to stagger.
    Berserker,
    /// Torn off at the waist: pulls itself along by its arms and grabs at the legs
    /// (see [`crate::crawl`]).
    Crawler,
    /// Gaunt and weak, but its scream calls the others (see [`crate::special::Scream`]).
    Screamer,
    /// Swollen and slow. Bursts when it is killed and hurts everything near.
    Bloater,
    /// In a police helmet and vest that stop light rounds (see [`crate::special::armour`]).
    Riot,
    /// Pale, lean, near-silent ambusher: fast and low-profile, fragile when caught.
    Stalker,
    /// Acid-soaked gaunt infected: slower, corrosive close/mid hazard.
    Spitter,
    /// Torn yellow biohazard suit & respirator: tougher torso and gas resistance.
    Hazmat,
    /// Four-legged spider crawler: nimble, low-profile flanker.
    Spider,
    /// Giant-hand knuckle walker with intact legs: heavy, wide-sweeping bruiser.
    Knuckle,
    /// Spring-legged pouncer: fast bounding surges to close distance.
    Leaper,
    /// Scrap-armored industrial tank: heavily plated head and torso.
    Juggernaut,
    /// Charred ember-fissured infected: aggressive and volatile.
    Cinder,
    /// Unhinged split-jaw tendril horror: long reach and vicious bite.
    Maw,
}

impl Archetype {
    /// All kinds, for picking one at random.
    pub const ALL: [Self; 19] = [
        Self::Walker,
        Self::Brute,
        Self::Sprinter,
        Self::Limper,
        Self::Listener,
        Self::Berserker,
        Self::Crawler,
        Self::Screamer,
        Self::Bloater,
        Self::Riot,
        Self::Stalker,
        Self::Spitter,
        Self::Hazmat,
        Self::Spider,
        Self::Knuckle,
        Self::Leaper,
        Self::Juggernaut,
        Self::Cinder,
        Self::Maw,
    ];

    /// How many of every hundred zombies are this kind.
    pub fn share(self) -> u32 {
        match self {
            Self::Walker => 26,
            Self::Sprinter => 12,
            Self::Limper => 11,
            Self::Crawler => 9,
            Self::Listener | Self::Brute => 7,
            Self::Berserker => 3,
            Self::Screamer
            | Self::Bloater
            | Self::Riot
            | Self::Stalker
            | Self::Spitter
            | Self::Hazmat => 2,
            Self::Spider | Self::Knuckle => 3,
            Self::Leaper | Self::Juggernaut | Self::Cinder => 2,
            Self::Maw => 1,
        }
    }

    /// Picks a kind by its share.
    pub fn roll(rng: &mut Rng) -> Self {
        Self::roll_among(rng, |_| true)
    }

    /// Picks among the kinds that are `allowed`, in proportion to their shares.
    pub fn roll_among(rng: &mut Rng, allowed: impl Fn(Self) -> bool) -> Self {
        let kinds = || Self::ALL.into_iter().filter(|&kind| allowed(kind));
        let total: u32 = kinds().map(Self::share).sum();
        let mut roll = rng.next_u32() % total.max(1);
        for kind in kinds() {
            if roll < kind.share() {
                return kind;
            }
            roll -= kind.share();
        }
        Self::Walker
    }

    /// The bodies this kind wears, and no other: men first, then women.
    pub fn bodies(self) -> Range<usize> {
        match self {
            Self::Walker => 0..8,
            Self::Sprinter => 8..12,
            Self::Limper => 12..16,
            Self::Listener => 16..19,
            Self::Brute => 19..22,
            Self::Berserker => BERSERKER_BODY..BERSERKER_BODY + 1,
            Self::Crawler => CRAWLER_BODY..CRAWLER_ONELEG_BODY + 1,
            Self::Screamer => SCREAMER_BODY..SCREAMER_BODY + 1,
            Self::Bloater => BLOATER_BODY..BLOATER_BODY + 1,
            Self::Riot => RIOT_BODY..RIOT_BODY + 1,
            Self::Stalker => STALKER_BODY..STALKER_BODY + 1,
            Self::Spitter => SPITTER_BODY..SPITTER_BODY + 1,
            Self::Hazmat => HAZMAT_BODY..HAZMAT_BODY + 1,
            Self::Spider => SPIDER_BODY..SPIDER_BODY + 1,
            Self::Knuckle => KNUCKLE_BODY..KNUCKLE_BODY + 1,
            Self::Leaper => LEAPER_BODY..LEAPER_BODY + 1,
            Self::Juggernaut => JUGGERNAUT_BODY..JUGGERNAUT_BODY + 1,
            Self::Cinder => CINDER_BODY..CINDER_BODY + 1,
            Self::Maw => MAW_BODY..MAW_BODY + 1,
        }
    }

    /// Deepest water it goes into, in metres.
    pub fn max_water_depth(self) -> f32 {
        match self {
            Self::Crawler => 0.3,
            Self::Spider => 0.35,
            _ => 0.9,
        }
    }

    /// Its health compared with a walker's.
    pub fn toughness(self) -> f32 {
        match self {
            Self::Crawler => 0.6,
            Self::Screamer | Self::Spitter => 0.45,
            Self::Stalker | Self::Spider => 0.70,
            Self::Leaper => 0.75,
            Self::Cinder => 0.95,
            Self::Maw => 1.15,
            Self::Hazmat | Self::Knuckle => 1.35,
            Self::Juggernaut => 2.10,
            _ => 1.0,
        }
    }

    /// How far it reaches compared with a walker: a crawler only has its arms.
    pub fn reach(self) -> f32 {
        match self {
            Self::Crawler => 0.55,
            Self::Spider => 0.75,
            Self::Knuckle | Self::Leaper => 1.15,
            Self::Maw => 1.30,
            _ => 1.0,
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
            Self::Berserker => (2.0, 1.6, 1.12),
            Self::Crawler => (0.7, 0.5, 1.0),
            Self::Screamer => (0.7, 0.95, 1.0),
            Self::Bloater => (1.9, 0.6, 1.08),
            Self::Riot => (1.6, 0.85, 1.04),
            Self::Stalker => (0.72, 1.45, 0.96),
            Self::Spitter => (0.85, 0.82, 0.98),
            Self::Hazmat => (1.45, 0.88, 1.03),
            Self::Spider => (0.65, 1.35, 0.96),
            Self::Knuckle => (1.85, 0.92, 1.06),
            Self::Leaper => (0.80, 1.48, 0.97),
            Self::Juggernaut => (2.80, 0.72, 1.12),
            Self::Cinder => (0.95, 1.18, 1.00),
            Self::Maw => (1.15, 0.96, 1.05),
        }
    }

    /// How much harder than a walker one landed swing hits.
    pub fn strength(self) -> f32 {
        match self {
            Self::Berserker => 1.4,
            Self::Spitter => 1.25,
            Self::Stalker => 1.15,
            Self::Spider => 0.85,
            Self::Knuckle => 1.55,
            Self::Leaper => 1.10,
            Self::Juggernaut => 1.60,
            Self::Cinder => 1.30,
            Self::Maw => 1.35,
            Self::Crawler | Self::Screamer => 0.6,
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
    /// Whether this zombie moves hunched or upright.
    pub carriage: Carriage,
}

impl Variant {
    /// Rolls a zombie of the given kind.
    pub fn roll(archetype: Archetype, rng: &mut Rng) -> Self {
        let (mass, speed, scale) = archetype.base();
        let bodies = archetype.bodies();
        let body = bodies.start + (rng.next_u32() as usize) % bodies.len();
        let limp = match archetype {
            Archetype::Limper => 0.6 + unit(rng) * 0.4,
            Archetype::Berserker
            | Archetype::Crawler
            | Archetype::Riot
            | Archetype::Spider
            | Archetype::Knuckle
            | Archetype::Juggernaut => 0.0,
            _ => (unit(rng) - 0.75).max(0.0) * 1.2,
        };
        let scale = scale * spread(rng, 0.05);
        let mass = mass * spread(rng, 0.12);
        let speed = speed * spread(rng, 0.12);
        let lean = 0.04 + unit(rng) * 0.22;
        let head_tilt = rng.signed() * 0.35;
        let arm_raise = unit(rng);
        let phase = unit(rng);
        let tint = rng.signed();
        let attack_seed = rng.next_u32();
        let carriage = if (attack_seed as f64 / (u32::MAX as f64 + 1.0)) < UPRIGHT_SHARE as f64 {
            Carriage::Upright
        } else {
            Carriage::Hunched
        };
        Self {
            archetype,
            body,
            scale,
            mass,
            speed,
            lean,
            head_tilt,
            arm_raise,
            limp,
            phase,
            tint,
            attack_seed,
            carriage,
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
        // Enough for the rarest: one in a hundred is a maw zombie.
        for _ in 0..8000 {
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
    fn every_kind_has_its_own_bodies_men_and_women() {
        let mut taken = [None; TOTAL_BODIES];
        for kind in Archetype::ALL {
            let mut rng = Rng::new(4);
            let mut worn = std::collections::BTreeSet::new();
            for _ in 0..200 {
                worn.insert(Variant::roll(kind, &mut rng).body);
            }
            for &body in &worn {
                assert_eq!(taken[body].replace(kind), None, "{kind:?} shares body {body}");
            }
            let women = worn.iter().filter(|&&body| is_female(body)).count();
            match kind {
                Archetype::Walker => assert_eq!((worn.len(), women), (8, 4)),
                Archetype::Sprinter | Archetype::Limper => assert_eq!((worn.len(), women), (4, 2), "{kind:?}"),
                Archetype::Listener | Archetype::Brute => assert_eq!((worn.len(), women), (3, 1), "{kind:?}"),
                Archetype::Crawler => assert_eq!(worn.len(), 2, "{kind:?}"),
                _ => assert_eq!(worn.len(), 1, "{kind:?}"),
            }
        }
        assert!(taken.iter().all(Option::is_some), "{taken:?}");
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
        assert!(found.iter().all(|v| v.body == BERSERKER_BODY && v.limp == 0.0));
        assert!(Archetype::Berserker.strength() > Archetype::Walker.strength());
    }

    #[test]
    fn the_berserker_towers_over_all_but_the_brutes() {
        // What a body measures from sole to crown at scale 1 (`tools/build_zombies.py`).
        const BODY: f32 = 1.80;
        let size = |kind: Archetype| {
            let mut rng = Rng::new(8);
            (0..400).map(|_| Variant::roll(kind, &mut rng).scale).sum::<f32>() / 400.0
        };
        let berserker = size(Archetype::Berserker);
        assert!((2.00..=2.05).contains(&(berserker * BODY)), "{} m", berserker * BODY);
        for kind in Archetype::ALL {
            match kind {
                Archetype::Berserker => {}
                Archetype::Brute | Archetype::Juggernaut => {
                    assert!((size(kind) - berserker).abs() < 0.02, "{}", size(kind))
                }
                _ => assert!(size(kind) < berserker - 0.02, "{kind:?} {}", size(kind)),
            }
        }
    }

    #[test]
    fn ten_thousand_spawns_match_the_shares() {
        let mut rng = Rng::new(20261224);
        let mut found = [0_u32; Archetype::ALL.len()];
        for _ in 0..10_000 {
            let kind = Variant::roll_any(&mut rng).archetype;
            found[Archetype::ALL.iter().position(|&k| k == kind).unwrap()] += 1;
        }
        assert_eq!(Archetype::ALL.into_iter().map(Archetype::share).sum::<u32>(), 100);
        for (kind, count) in Archetype::ALL.into_iter().zip(found) {
            let percent = count as f32 / 100.0;
            println!("{kind:?}: {percent}% of 10,000, wanted {}%", kind.share());
            assert!((percent - kind.share() as f32).abs() <= 1.0, "{kind:?} {percent}");
        }
    }

    #[test]
    fn only_a_crawler_minds_shallow_water() {
        for kind in Archetype::ALL {
            let deepest = match kind {
                Archetype::Crawler => 0.3,
                Archetype::Spider => 0.35,
                _ => 0.9,
            };
            assert_eq!(kind.max_water_depth(), deepest);
        }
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
