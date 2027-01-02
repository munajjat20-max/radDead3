//! What sets the special zombies apart: the screamer's scream, the bloater's burst and the riot
//! zombie's armour. The brain (`Zombie`) carries these; the game draws and sounds them.

use crate::hit::Zone;
use crate::variation::Archetype;
use crate::weapon::WeaponClass;

/// Seconds a screamer throws its head back before any sound comes out: the time to kill it.
pub const SCREAM_WIND_UP: f32 = 1.0;
/// Seconds the scream itself lasts.
pub const SCREAM_SECONDS: f32 = 1.8;
/// How far the scream carries, in metres.
pub const SCREAM_RANGE: f32 = 40.0;
/// Seconds before it can scream again, after a whole scream and after one that was cut off.
const SCREAM_AGAIN: f32 = 14.0;
const CUT_AGAIN: f32 = 4.0;

/// A screamer's lungs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Scream {
    /// Seconds since it began to draw breath, or `None` when it is quiet.
    clock: Option<f32>,
    /// Seconds until it may begin again.
    rest: f32,
    /// How many screams have left its mouth.
    calls: u32,
}

impl Scream {
    /// Draws breath, unless it is at it already or still resting.
    pub fn begin(&mut self) {
        if self.clock.is_none() && self.rest <= 0.0 {
            self.clock = Some(0.0);
        }
    }

    /// Cuts it off, breath and sound.
    pub fn cut(&mut self) {
        if self.clock.take().is_some() {
            self.rest = CUT_AGAIN;
        }
    }

    pub(crate) fn tick(&mut self, dt: f32) {
        self.rest = (self.rest - dt).max(0.0);
        let Some(before) = self.clock else {
            return;
        };
        let now = before + dt;
        if before < SCREAM_WIND_UP && now >= SCREAM_WIND_UP {
            self.calls += 1;
        }
        self.clock = Some(now);
        if now >= SCREAM_WIND_UP + SCREAM_SECONDS {
            self.clock = None;
            self.rest = SCREAM_AGAIN;
        }
    }

    /// Winding up or screaming.
    pub fn is_on(&self) -> bool {
        self.clock.is_some()
    }

    /// Whether sound is coming out.
    pub fn is_loud(&self) -> bool {
        self.clock.is_some_and(|t| t >= SCREAM_WIND_UP)
    }

    /// How far through the wind-up it is, from 0 (or quiet) to 1.
    pub fn wind_up(&self) -> f32 {
        self.clock.map_or(0.0, |t| (t / SCREAM_WIND_UP).min(1.0))
    }

    /// How many screams have left its mouth. One more means: call the others now.
    pub fn calls(&self) -> u32 {
        self.calls
    }
}

/// Seconds a killed bloater swells before it bursts.
pub const SWELL_SECONDS: f32 = 0.4;
/// How far a burst reaches, in metres.
pub const BLAST_RANGE: f32 = 3.0;
/// Damage right beside the burst, to the player and to a zombie.
const BLAST_PLAYER: f32 = 65.0;
const BLAST_ZOMBIE: f32 = 230.0;
/// Share of the damage left at the edge of the blast.
const BLAST_EDGE: f32 = 0.2;

/// How strong a burst is `distance` metres away: 1 at its middle, falling to a fifth at
/// [`BLAST_RANGE`], and nothing beyond.
pub fn blast_strength(distance: f32) -> f32 {
    if distance > BLAST_RANGE {
        0.0
    } else {
        1.0 - (1.0 - BLAST_EDGE) * distance.max(0.0) / BLAST_RANGE
    }
}

/// Health a burst takes off the player.
pub fn blast_player(distance: f32) -> f32 {
    BLAST_PLAYER * blast_strength(distance)
}

/// Health a burst takes off a zombie.
pub fn blast_zombie(distance: f32) -> f32 {
    BLAST_ZOMBIE * blast_strength(distance)
}

/// What armour did to a round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Armour {
    /// The round went no further: sparks and a clank, no blood.
    pub stopped: bool,
    /// Share of the damage and of the shove that gets through.
    pub damage: f32,
    pub impact: f32,
}

/// What `kind`'s armour does to a round from a gun of `class` landing on `zone`, or `None` where
/// it wears none.
///
/// Only the riot zombie and juggernaut wear armour.
/// Riot: helmet and vest stop pistol, SMG, and buckshot; rifle loses two fifths; sniper hardly notices.
/// Juggernaut: heavy scrap-plate over chest, belly, and head stops light rounds and shrugs off more
/// rifle and sniper damage than riot gear.
pub fn armour(kind: Archetype, zone: Zone, class: WeaponClass) -> Option<Armour> {
    match kind {
        Archetype::Riot if !zone.is_arm() && !zone.is_leg() => {
            let (stopped, damage, impact) = match class {
                WeaponClass::Pistol | WeaponClass::Smg => (true, 0.0, 0.45),
                WeaponClass::Shotgun => (true, 0.0, 1.0),
                WeaponClass::AssaultRifle => (false, 0.6, 0.8),
                WeaponClass::Sniper => (false, 0.9, 1.0),
            };
            Some(Armour { stopped, damage, impact })
        }
        Archetype::Juggernaut if matches!(zone, Zone::Chest | Zone::Belly | Zone::Head) => {
            let (stopped, damage, impact) = match class {
                WeaponClass::Pistol | WeaponClass::Smg => (true, 0.0, 0.25),
                WeaponClass::Shotgun => (true, 0.0, 0.65),
                WeaponClass::AssaultRifle => (false, 0.45, 0.6),
                WeaponClass::Sniper => (false, 0.8, 0.85),
            };
            Some(Armour { stopped, damage, impact })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scream_is_heard_only_after_a_wind_up_and_then_rests() {
        assert!(SCREAM_WIND_UP >= 0.8);
        let mut scream = Scream::default();
        scream.begin();
        let mut quiet = 0.0;
        while !scream.is_loud() {
            scream.tick(0.02);
            quiet += 0.02;
        }
        assert!(quiet >= SCREAM_WIND_UP - 1e-3 && scream.calls() == 1);
        for _ in 0..200 {
            scream.tick(0.02);
            scream.begin();
        }
        assert_eq!((scream.is_on(), scream.calls()), (false, 1), "resting");
        for _ in 0..800 {
            scream.tick(0.02);
            scream.begin();
        }
        assert_eq!(scream.calls(), 2);
    }

    #[test]
    fn a_scream_cut_in_the_wind_up_never_sounds() {
        let mut scream = Scream::default();
        scream.begin();
        scream.tick(SCREAM_WIND_UP * 0.9);
        scream.cut();
        for _ in 0..100 {
            scream.tick(0.02);
        }
        assert_eq!((scream.calls(), scream.is_loud()), (0, false));
    }

    #[test]
    fn a_burst_falls_off_and_stops_at_three_metres() {
        assert!(blast_player(0.5) > blast_player(2.0) && blast_player(3.0) > 5.0);
        assert_eq!((blast_player(3.01), blast_zombie(3.01)), (0.0, 0.0));
        assert!(blast_player(0.0) < 100.0, "one burst alone does not kill a healthy player");
    }

    #[test]
    fn only_the_riot_zombies_head_and_trunk_are_armoured() {
        for class in [
            WeaponClass::Pistol,
            WeaponClass::Smg,
            WeaponClass::AssaultRifle,
            WeaponClass::Shotgun,
            WeaponClass::Sniper,
        ] {
            for zone in Zone::ALL {
                assert_eq!(armour(Archetype::Walker, zone, class), None);
                let bare = zone.is_arm() || zone.is_leg();
                assert_eq!(armour(Archetype::Riot, zone, class).is_none(), bare, "{zone:?}");
            }
        }
        let vest = |class| armour(Archetype::Riot, Zone::Chest, class).unwrap();
        assert!(vest(WeaponClass::Pistol).stopped && vest(WeaponClass::Smg).stopped);
        assert!(!vest(WeaponClass::AssaultRifle).stopped);
        assert!(vest(WeaponClass::Sniper).damage > vest(WeaponClass::AssaultRifle).damage);
    }
}
