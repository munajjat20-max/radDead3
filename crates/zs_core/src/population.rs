//! How many zombies there are: how many may live at once, when a far one is let go, and when a
//! new one may appear. The game does the spawning and removing; this decides when.

use crate::zombie::ZombieState;

/// Limits on the zombies and corpses in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caps {
    /// Most zombies alive at once.
    pub max_alive: usize,
    /// Most corpses lying about; the oldest ones start sinking early.
    pub max_corpses: usize,
    /// A zombie this far from the player, and not after them, is removed (metres).
    pub despawn_distance: f32,
    /// A new zombie only appears at least this far from the player (metres).
    pub respawn_distance: f32,
    /// Seconds between new zombies while there are too few.
    pub respawn_delay: f32,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            max_alive: 10,
            max_corpses: 20,
            despawn_distance: 70.0,
            respawn_distance: 25.0,
            respawn_delay: 12.0,
        }
    }
}

impl Caps {
    /// A zombie far away, unseen and not hunting the player can be removed.
    pub fn should_remove(&self, distance: f32, state: ZombieState, in_sight: bool) -> bool {
        distance > self.despawn_distance
            // Far enough and it goes even in plain view: it is a speck by then.
            && (!in_sight || distance > self.despawn_distance * 1.5)
            && !matches!(state, ZombieState::Chase | ZombieState::Attack)
    }

    /// A new zombie may only appear out of the player's sight and far enough away.
    pub fn can_spawn_at(&self, distance: f32, in_sight: bool) -> bool {
        distance >= self.respawn_distance && !in_sight
    }

    /// How many corpses over the cap should start sinking now.
    pub fn corpses_to_hurry(&self, corpses: usize) -> usize {
        corpses.saturating_sub(self.max_corpses)
    }
}

/// How many zombies a place holds, from the weight of the buildings around it (a house counts 1,
/// a tower block 3, a hospital 8): a handful in the wilds, a village's dozen or two, a city's
/// forty and more, never above `most`.
pub fn crowd_for(building_weight: u32, most: usize) -> usize {
    (4 + building_weight as usize * 3 / 4).min(most)
}

/// Counts down to the next new zombie.
#[derive(Debug, Clone, Copy, Default)]
pub struct Refill {
    waited: f32,
}

impl Refill {
    /// True when one more zombie is due: there are fewer than the cap and the delay has passed.
    pub fn tick(&mut self, dt: f32, alive: usize, caps: &Caps) -> bool {
        if alive >= caps.max_alive {
            self.waited = 0.0;
            return false;
        }
        self.waited += dt;
        if self.waited >= caps.respawn_delay {
            self.waited = 0.0;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_far_unseen_idle_zombies_are_removed() {
        let caps = Caps::default();
        assert!(caps.should_remove(100.0, ZombieState::Idle, false));
        assert!(!caps.should_remove(30.0, ZombieState::Idle, false), "near");
        assert!(!caps.should_remove(100.0, ZombieState::Idle, true), "seen");
        assert!(!caps.should_remove(100.0, ZombieState::Chase, false), "hunting");
    }

    #[test]
    fn new_zombies_appear_far_away_and_out_of_sight() {
        let caps = Caps::default();
        assert!(caps.can_spawn_at(40.0, false));
        assert!(!caps.can_spawn_at(10.0, false));
        assert!(!caps.can_spawn_at(40.0, true));
    }

    #[test]
    fn the_refill_waits_its_delay_and_stops_at_the_cap() {
        let caps = Caps { max_alive: 3, respawn_delay: 2.0, ..Caps::default() };
        let mut refill = Refill::default();
        assert!(!refill.tick(1.0, 2, &caps));
        assert!(refill.tick(1.0, 2, &caps));
        assert!(!refill.tick(5.0, 3, &caps), "full");
        assert!(!refill.tick(1.0, 2, &caps), "the wait starts over");
    }

    #[test]
    fn busier_places_hold_more() {
        assert_eq!(crowd_for(0, 60), 4);
        assert!((10..=25).contains(&crowd_for(18, 60)), "village");
        assert!(!Caps::default().should_remove(100.0, ZombieState::Idle, true));
        assert!(Caps::default().should_remove(200.0, ZombieState::Idle, true));
        assert!(crowd_for(52, 60) > 40, "city");
        assert_eq!(crowd_for(500, 60), 60);
    }

    #[test]
    fn corpses_over_the_cap_are_hurried() {
        let caps = Caps::default();
        assert_eq!(caps.corpses_to_hurry(15), 0);
        assert_eq!(caps.corpses_to_hurry(23), 3);
    }
}
