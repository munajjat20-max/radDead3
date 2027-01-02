//! How many zombies there are: how many may live at once, when a far one is let go, and when a
//! new one may appear. The game does the spawning and removing; this decides when.

use crate::arena::Arena;
use crate::math::{Vec2, wrap_angle, yaw_toward};
use crate::rng::Rng;
use crate::variation::Archetype;
use crate::zombie::ZombieState;

/// Minimum spawn distance from player (metres), kill-free radius (metres), kill memory duration (s),
/// and safe-spot (sleeping bag) clear radius (metres).
pub const MIN_SPAWN_DISTANCE: f32 = 20.0;
pub const KILL_CLEAR_RADIUS: f32 = 25.0;
pub const KILL_MEMORY_SECONDS: f32 = 90.0;
pub const SAFE_SPOT_RADIUS: f32 = 10.0;

/// Remembers recent kills so new zombies do not respawn on top of where the player just cleared.
#[derive(Debug, Clone, Default)]
pub struct KillMemory {
    kills: Vec<(Vec2, f32)>,
}

impl KillMemory {
    pub fn record(&mut self, pos: Vec2, now: f32) {
        self.kills.retain(|&(_, t)| now - t <= KILL_MEMORY_SECONDS);
        self.kills.push((pos, now));
    }

    pub fn too_close(&self, pos: Vec2, now: f32) -> bool {
        self.kills
            .iter()
            .any(|&(at, t)| now - t <= KILL_MEMORY_SECONDS && at.distance(pos) < KILL_CLEAR_RADIUS)
    }
}

/// Fair spawn check: never within 20 m, never inside the player's real sight view with a clear line,
/// never within 25 m of a kill from the last 90 s, and never within 10 m of any safe spot.
#[allow(clippy::too_many_arguments)]
pub fn can_spawn_fair(
    pos: Vec2,
    pos_feet: f32,
    player: Vec2,
    player_feet: f32,
    player_yaw: f32,
    fov_half: f32,
    arena: &Arena,
    kills: &KillMemory,
    safe_spots: &[Vec2],
    now: f32,
) -> bool {
    if pos.distance(player) < MIN_SPAWN_DISTANCE {
        return false;
    }
    if kills.too_close(pos, now) {
        return false;
    }
    if safe_spots.iter().any(|&s| s.distance(pos) < SAFE_SPOT_RADIUS) {
        return false;
    }
    let off = wrap_angle(yaw_toward(player, pos) - player_yaw).abs();
    if off <= fov_half && arena.first_obstacle(player, pos, player_feet + 1.6, pos_feet + 1.5).is_none() {
        return false;
    }
    true
}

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

/// Most of one kind alive at once, or `None` for the common kinds.
pub fn most_alive(kind: Archetype) -> Option<usize> {
    match kind {
        Archetype::Screamer | Archetype::Riot | Archetype::Juggernaut | Archetype::Maw => Some(1),
        Archetype::Bloater
        | Archetype::Spider
        | Archetype::Knuckle
        | Archetype::Leaper
        | Archetype::Cinder => Some(2),
        _ => None,
    }
}

/// The kind of the next new zombie, given how many of each kind are `alive`. A kind at its limit
/// is left out and the others share its part in proportion, the same as rolling again.
pub fn next_kind(rng: &mut Rng, alive: impl Fn(Archetype) -> usize) -> Archetype {
    Archetype::roll_among(rng, |kind| most_alive(kind).is_none_or(|most| alive(kind) < most))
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
    fn rare_kinds_never_pass_their_alive_limits_and_the_rest_keep_their_shares() {
        let mut rng = Rng::new(4);
        let mut alive: Vec<Archetype> = Vec::new();
        let count = |alive: &[Archetype], kind| alive.iter().filter(|&&k| k == kind).count();
        let mut most = [0; Archetype::ALL.len()];
        for round in 0..20_000 {
            let new = next_kind(&mut rng, |kind| count(&alive, kind));
            alive.push(new);
            for (seen, kind) in most.iter_mut().zip(Archetype::ALL) {
                *seen = count(&alive, kind).max(*seen);
            }
            // Zombies die now and then, so the rare ones come round again.
            if alive.len() > 48 {
                alive.remove(round % 48);
            }
        }
        for (seen, kind) in most.into_iter().zip(Archetype::ALL) {
            match most_alive(kind) {
                Some(limit) => assert_eq!(seen, limit, "{kind:?}"),
                None => assert!(seen >= 3, "{kind:?} {seen}"),
            }
        }
        // With every rare kind full, check walker share matches remaining non-rare pool.
        let full = |kind| most_alive(kind).unwrap_or(0);
        let non_rare_total: f32 = Archetype::ALL
            .into_iter()
            .filter(|&k| most_alive(k).is_none())
            .map(|k| k.share() as f32)
            .sum();
        let expected_pct = Archetype::Walker.share() as f32 * 100.0 / non_rare_total;
        let walkers = (0..10_000).filter(|_| next_kind(&mut rng, full) == Archetype::Walker).count();
        assert!((walkers as f32 / 100.0 - expected_pct).abs() < 1.5, "{walkers}");
    }

    #[test]
    fn corpses_over_the_cap_are_hurried() {
        let caps = Caps::default();
        assert_eq!(caps.corpses_to_hurry(15), 0);
        assert_eq!(caps.corpses_to_hurry(23), 3);
    }
}
