//! The player's health, and how recently and from where they were hurt.

use crate::math::Vec2;

/// Health a fresh player starts with.
pub const MAX_HEALTH: f32 = 100.0;
/// Seconds the red flash takes to fade after a hit.
const FLASH_SECONDS: f32 = 0.8;

/// How the heart monitor should look at a given health.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pulse {
    /// Beats per minute.
    pub bpm: f32,
    /// Trace colour, red green blue.
    pub colour: [f32; 3],
    /// How uneven the beats are, 0 (steady) to 1 (failing).
    pub irregular: f32,
}

const GREEN: [f32; 3] = [0.25, 0.95, 0.35];
const YELLOW: [f32; 3] = [0.98, 0.85, 0.15];
const RED: [f32; 3] = [0.95, 0.12, 0.10];

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

/// The monitor for a health `fraction` from 0 to 1: green and calm when full, yellow and
/// quicker at half, red, fast and uneven at a fifth or less. Everything blends in between.
pub fn pulse(fraction: f32) -> Pulse {
    let f = fraction.clamp(0.0, 1.0);
    // 0 at 20% or less, 1 at 50% or more.
    let healthy = ((f - 0.2) / 0.3).clamp(0.0, 1.0);
    // 0 at half health or more, 1 at 20% or less.
    let failing = 1.0 - healthy;
    let bpm = if f >= 0.5 {
        mix(95.0, 60.0, (f - 0.5) / 0.5)
    } else {
        mix(140.0, 95.0, healthy)
    };
    let colour = if f >= 0.5 {
        mix3(YELLOW, GREEN, (f - 0.5) / 0.5)
    } else {
        mix3(RED, YELLOW, healthy)
    };
    Pulse {
        bpm,
        colour,
        irregular: failing * failing * (3.0 - 2.0 * failing),
    }
}

/// How hurt the player is.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerHealth {
    current: f32,
    /// 1 right after a hit, fading to 0.
    flash: f32,
    /// Ground direction from the player to whoever hit them last (not normalised).
    from: Vec2,
}

impl Default for PlayerHealth {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerHealth {
    /// Full health.
    pub fn new() -> Self {
        Self {
            current: MAX_HEALTH,
            flash: 0.0,
            from: Vec2::ZERO,
        }
    }

    /// Hit points left.
    pub fn current(&self) -> f32 {
        self.current
    }

    /// Health as a share of the maximum, 0 to 1.
    pub fn fraction(&self) -> f32 {
        self.current / MAX_HEALTH
    }

    pub fn is_dead(&self) -> bool {
        self.current <= 0.0
    }

    /// Takes `amount` off, from an attacker `from` the player. A dead player takes nothing.
    pub fn take(&mut self, amount: f32, from: Vec2) {
        if self.is_dead() || amount <= 0.0 {
            return;
        }
        self.current = (self.current - amount).max(0.0);
        self.flash = 1.0;
        self.from = from;
    }

    /// Gives health back, up to the maximum.
    pub fn heal(&mut self, amount: f32) {
        if !self.is_dead() {
            self.current = (self.current + amount).min(MAX_HEALTH);
        }
    }

    /// Back to full health.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Fades the flash.
    pub fn tick(&mut self, dt: f32) {
        self.flash = (self.flash - dt / FLASH_SECONDS).max(0.0);
    }

    /// 1 right after a hit, fading to 0.
    pub fn flash(&self) -> f32 {
        self.flash
    }

    /// Direction of the last attacker, from the player.
    pub fn last_attacker(&self) -> Vec2 {
        self.from
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_adds_up_and_stops_at_zero() {
        let mut health = PlayerHealth::new();
        health.take(30.0, Vec2::new(1.0, 0.0));
        assert_eq!(health.current(), 70.0);
        health.take(500.0, Vec2::new(1.0, 0.0));
        assert!(health.is_dead());
        assert_eq!(health.current(), 0.0);
    }

    #[test]
    fn the_dead_cannot_be_hurt_or_healed() {
        let mut health = PlayerHealth::new();
        health.take(MAX_HEALTH, Vec2::ZERO);
        health.heal(50.0);
        assert!(health.is_dead());
        health.reset();
        assert_eq!(health.current(), MAX_HEALTH);
    }

    #[test]
    fn healing_stops_at_the_maximum() {
        let mut health = PlayerHealth::new();
        health.take(10.0, Vec2::ZERO);
        health.heal(50.0);
        assert_eq!(health.current(), MAX_HEALTH);
    }

    #[test]
    fn the_flash_fades_after_a_hit() {
        let mut health = PlayerHealth::new();
        health.take(5.0, Vec2::new(0.0, -1.0));
        assert_eq!(health.flash(), 1.0);
        health.tick(0.4);
        assert!(health.flash() > 0.0 && health.flash() < 1.0);
        health.tick(1.0);
        assert_eq!(health.flash(), 0.0);
        assert_eq!(health.last_attacker(), Vec2::new(0.0, -1.0));
    }

    #[test]
    fn the_monitor_is_calm_green_when_full() {
        let full = pulse(1.0);
        assert_eq!(full.colour, GREEN);
        assert!(full.bpm <= 65.0);
        assert_eq!(full.irregular, 0.0);
    }

    #[test]
    fn the_monitor_is_yellow_and_quicker_at_half() {
        let half = pulse(0.5);
        assert_eq!(half.colour, YELLOW);
        assert!(half.bpm > 85.0 && half.bpm < 105.0);
        assert_eq!(half.irregular, 0.0);
    }

    #[test]
    fn the_monitor_is_red_fast_and_uneven_at_a_fifth_or_less() {
        for f in [0.2, 0.1, 0.0] {
            let low = pulse(f);
            assert_eq!(low.colour, RED);
            assert!(low.bpm >= 135.0);
            assert!(low.irregular > 0.99);
        }
    }

    #[test]
    fn the_heart_only_speeds_up_as_health_falls() {
        let mut last = pulse(1.0).bpm;
        for step in 1..=20 {
            let now = pulse(1.0 - step as f32 / 20.0).bpm;
            assert!(now >= last - 1e-3, "{now} < {last}");
            last = now;
        }
    }
}
