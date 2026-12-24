//! Water: how deep it is, what it does to the player, and how long they can hold their breath.
//!
//! Depth comes from the map's heightfield (`raddead_heightfield_512_f32.bin`): water
//! stands at one level everywhere (sea, rivers, lakes), so depth is `level - ground`.
//! The effect on the player is a changed [`MoveConfig`] that [`crate::PlayerBody::step`] puts on
//! by itself, plus how high they float.
//!
//! Map frame: `Vec2.x` is metres east of the island's west edge and `Vec2.y` is metres
//! south of its north edge. The caller subtracts wherever it put the island in the world.

use crate::math::Vec2;
use crate::movement::MoveConfig;

/// Water depth at each point of the map, from the heightfield.
#[derive(Debug, Clone)]
pub struct WaterField {
    level: f32,
    size: usize,
    cell: f32,
    ground: Vec<f32>,
}

impl WaterField {
    /// Reads a square little-endian `f32` heightfield (row 0 is the north edge) that
    /// spans `extent_m` metres. `level` is the water surface height. `None` if the
    /// bytes are not a square grid of at least 2x2.
    pub fn from_f32_le(bytes: &[u8], extent_m: f32, level: f32) -> Option<Self> {
        if bytes.len() % 4 != 0 {
            return None;
        }
        let count = bytes.len() / 4;
        let size = (count as f64).sqrt().round() as usize;
        if size < 2 || size * size != count {
            return None;
        }
        let ground = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        Some(Self {
            level,
            size,
            cell: extent_m / (size - 1) as f32,
            ground,
        })
    }

    /// Height of the water surface.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Ground height at `p`, smoothed between cells. Outside the map it is the edge value.
    pub fn ground_at(&self, p: Vec2) -> f32 {
        let last = (self.size - 1) as f32;
        let col = (p.x / self.cell).clamp(0.0, last);
        let row = (p.y / self.cell).clamp(0.0, last);
        let (c0, r0) = (col.floor() as usize, row.floor() as usize);
        let (c1, r1) = ((c0 + 1).min(self.size - 1), (r0 + 1).min(self.size - 1));
        let (fc, fr) = (col - c0 as f32, row - r0 as f32);
        let at = |r: usize, c: usize| self.ground[r * self.size + c];
        let top = at(r0, c0) * (1.0 - fc) + at(r0, c1) * fc;
        let bottom = at(r1, c0) * (1.0 - fc) + at(r1, c1) * fc;
        top * (1.0 - fr) + bottom * fr
    }

    /// Metres of water above the ground at `p`. Zero on dry land.
    pub fn depth_at(&self, p: Vec2) -> f32 {
        (self.level - self.ground_at(p)).max(0.0)
    }
}

/// How wet the player is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wetness {
    /// Out of the water.
    Dry,
    /// Ankle to thigh deep: slower and splashy.
    Wading,
    /// Waist to chest deep: hard going, no sprinting.
    Deep,
    /// Out of their depth: swimming.
    Swimming,
}

/// Depth limits and how each wetness changes movement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterConfig {
    /// Depth where wading starts, in metres.
    pub wade_depth: f32,
    /// Depth where it gets hard to walk.
    pub deep_depth: f32,
    /// Depth where the feet leave the bottom.
    pub swim_depth: f32,
    /// How deep the feet hang while swimming at the surface: a little more than `swim_depth`, so
    /// a swimmer stays a swimmer, and less than the eyes are high, so the head stays out.
    pub float_depth: f32,
    /// Speed share while wading, deep and swimming.
    pub speed: [f32; 3],
    /// Footstep and splash loudness share while wading, deep and swimming.
    pub noise: [f32; 3],
    /// Seconds of air before drowning starts.
    pub air_seconds: f32,
    /// Health lost per second once out of air.
    pub drown_damage_per_second: f32,
    /// Deepest water a zombie will walk into, in metres.
    pub zombie_max_depth: f32,
}

impl Default for WaterConfig {
    fn default() -> Self {
        Self {
            wade_depth: 0.15,
            deep_depth: 0.8,
            swim_depth: 1.3,
            float_depth: 1.35,
            speed: [0.8, 0.55, 0.4],
            noise: [1.4, 1.2, 0.8],
            air_seconds: 25.0,
            drown_damage_per_second: 10.0,
            zombie_max_depth: 0.9,
        }
    }
}

/// What the water does to the player at one depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterEffect {
    /// How wet the player is.
    pub wetness: Wetness,
    /// Water depth above the feet, in metres.
    pub depth: f32,
    /// False when the head is under (no shooting).
    pub can_fire: bool,
    /// True when the eyes are under: tint the screen and hold the breath.
    pub head_under: bool,
    speed_scale: f32,
    noise_scale: f32,
}

impl WaterConfig {
    /// Works out the effect of `depth` metres of water above the feet, with the eyes
    /// `eye_height` metres above them.
    pub fn effect(&self, depth: f32, eye_height: f32) -> WaterEffect {
        let (wetness, index) = if depth >= self.swim_depth {
            (Wetness::Swimming, 2)
        } else if depth >= self.deep_depth {
            (Wetness::Deep, 1)
        } else if depth >= self.wade_depth {
            (Wetness::Wading, 0)
        } else {
            // Lying in a puddle covers the eyes too, but nobody drowns in one.
            return WaterEffect {
                wetness: Wetness::Dry,
                depth,
                can_fire: true,
                head_under: false,
                speed_scale: 1.0,
                noise_scale: 1.0,
            };
        };
        let head_under = depth > eye_height;
        WaterEffect {
            wetness,
            depth,
            can_fire: !head_under,
            head_under,
            speed_scale: self.speed[index],
            noise_scale: self.noise[index],
        }
    }

    /// True if a zombie may walk here. Use it as a blocked cell in navigation.
    pub fn zombie_can_enter(&self, depth: f32) -> bool {
        depth <= self.zombie_max_depth
    }
}

impl WaterEffect {
    /// Returns `base` changed for the water: slower, no sprint or jump when deep,
    /// more drag, and louder splashing steps.
    pub fn apply(&self, base: &MoveConfig) -> MoveConfig {
        if self.wetness == Wetness::Dry {
            return *base;
        }
        let s = self.speed_scale;
        let sprints = self.wetness == Wetness::Wading;
        let jumps = self.wetness != Wetness::Swimming;
        MoveConfig {
            walk_speed: base.walk_speed * s,
            sprint_speed: if sprints { base.sprint_speed * s } else { base.walk_speed * s },
            acceleration: base.acceleration * s,
            friction: base.friction * 1.5,
            jump_speed: if jumps { base.jump_speed * 0.6 } else { 0.0 },
            walk_noise_radius: base.walk_noise_radius * self.noise_scale,
            sprint_noise_radius: base.sprint_noise_radius * self.noise_scale,
            landing_noise_base_radius: base.landing_noise_base_radius * self.noise_scale,
            ..*base
        }
    }

    /// How far the feet of a swimmer float above the bottom of water this deep, so the shoulders
    /// stay at the surface. Zero when the feet touch the bottom.
    pub fn float_height(&self, config: &WaterConfig) -> f32 {
        if self.wetness == Wetness::Swimming {
            (self.depth - config.float_depth).max(0.0)
        } else {
            0.0
        }
    }
}

/// The player's breath.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Breath {
    air: f32,
}

impl Breath {
    /// A full breath.
    pub fn new(config: &WaterConfig) -> Self {
        Self { air: config.air_seconds }
    }

    /// Seconds of air left.
    pub fn air(&self) -> f32 {
        self.air
    }

    /// Advances `dt` seconds. Returns the health lost this step (zero while there is air).
    pub fn update(&mut self, head_under: bool, config: &WaterConfig, dt: f32) -> f32 {
        if !head_under {
            // Catching a breath is five times faster than losing one.
            self.air = (self.air + 5.0 * dt).min(config.air_seconds);
            return 0.0;
        }
        self.air = (self.air - dt).max(0.0);
        if self.air > 0.0 { 0.0 } else { config.drown_damage_per_second * dt }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eyes of a standing player, in metres above the feet.
    const EYES: f32 = 1.65;

    /// 3x3 field over 2 m: dry on the west column, 2 m deep on the east column.
    fn slope() -> WaterField {
        let heights = [1.0_f32, 0.0, -2.0, 1.0, 0.0, -2.0, 1.0, 0.0, -2.0];
        let bytes: Vec<u8> = heights.iter().flat_map(|h| h.to_le_bytes()).collect();
        WaterField::from_f32_le(&bytes, 2.0, 0.0).expect("valid grid")
    }

    #[test]
    fn depth_is_zero_on_land_and_grows_into_the_water() {
        let field = slope();
        assert!(field.depth_at(Vec2::new(0.0, 1.0)).abs() < 1e-6);
        assert!((field.depth_at(Vec2::new(2.0, 1.0)) - 2.0).abs() < 1e-6);
        assert!((field.depth_at(Vec2::new(1.5, 1.0)) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn outside_the_map_takes_the_edge_value() {
        let field = slope();
        assert!((field.depth_at(Vec2::new(50.0, -5.0)) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn a_bad_grid_is_refused() {
        assert!(WaterField::from_f32_le(&[0; 7], 1.0, 0.0).is_none());
        assert!(WaterField::from_f32_le(&[0; 12], 1.0, 0.0).is_none());
    }

    #[test]
    fn wetness_follows_depth() {
        let cfg = WaterConfig::default();
        assert_eq!(cfg.effect(0.0, EYES).wetness, Wetness::Dry);
        assert_eq!(cfg.effect(0.4, EYES).wetness, Wetness::Wading);
        assert_eq!(cfg.effect(1.0, EYES).wetness, Wetness::Deep);
        assert_eq!(cfg.effect(2.4, EYES).wetness, Wetness::Swimming);
    }

    #[test]
    fn the_head_is_under_only_when_the_eyes_are() {
        let cfg = WaterConfig::default();
        let surface = cfg.effect(cfg.float_depth, EYES);
        assert!(surface.wetness == Wetness::Swimming && !surface.head_under && surface.can_fire);
        let dive = cfg.effect(2.4, EYES);
        assert!(dive.head_under && !dive.can_fire);
        assert!(cfg.effect(1.2, 1.0).head_under, "ducking in waist-deep water");
        assert!(!cfg.effect(0.1, 0.05).head_under, "lying in a puddle");
    }

    #[test]
    fn dry_land_changes_nothing() {
        let base = MoveConfig::default();
        assert_eq!(WaterConfig::default().effect(0.0, EYES).apply(&base), base);
    }

    #[test]
    fn deeper_water_is_slower_and_swimming_cannot_jump_or_sprint() {
        let cfg = WaterConfig::default();
        let base = MoveConfig::default();
        let wade = cfg.effect(0.4, EYES).apply(&base);
        let deep = cfg.effect(1.0, EYES).apply(&base);
        let swim = cfg.effect(2.4, EYES).apply(&base);
        assert!(wade.walk_speed > deep.walk_speed && deep.walk_speed > swim.walk_speed);
        assert!(wade.sprint_speed > wade.walk_speed, "wading may still sprint");
        assert!((deep.sprint_speed - deep.walk_speed).abs() < 1e-6);
        assert!(deep.jump_speed > 0.0 && swim.jump_speed.abs() < 1e-6);
        assert!(wade.walk_noise_radius > base.walk_noise_radius, "splashing is loud");
    }

    #[test]
    fn swimming_floats_the_feet_off_the_bottom() {
        let cfg = WaterConfig::default();
        assert!(cfg.effect(1.0, EYES).float_height(&cfg).abs() < 1e-6);
        assert!((cfg.effect(2.3, EYES).float_height(&cfg) - 0.95).abs() < 1e-6);
    }

    #[test]
    fn zombies_stay_out_of_deep_water() {
        let cfg = WaterConfig::default();
        assert!(cfg.zombie_can_enter(0.5) && !cfg.zombie_can_enter(1.2));
    }

    #[test]
    fn holding_breath_runs_out_then_hurts_and_recovers_at_the_surface() {
        let cfg = WaterConfig::default();
        let mut breath = Breath::new(&cfg);
        let mut lost = 0.0;
        for _ in 0..(26 * 10) {
            lost += breath.update(true, &cfg, 0.1);
        }
        assert!(breath.air().abs() < 1e-6);
        assert!(lost > 5.0 && lost < 15.0, "about one second of drowning, got {lost}");
        for _ in 0..100 {
            assert!(breath.update(false, &cfg, 0.1).abs() < 1e-6);
        }
        assert!((breath.air() - cfg.air_seconds).abs() < 1e-3);
    }

    /// Run with `RADDEAD_HEIGHTFIELD=<path to raddead_heightfield_512_f32.bin>`.
    #[test]
    #[ignore = "needs the map's heightfield file"]
    fn the_real_map_has_deep_sea_and_dry_inland() {
        let path = std::env::var("RADDEAD_HEIGHTFIELD").expect("set RADDEAD_HEIGHTFIELD");
        let field = WaterField::from_f32_le(&std::fs::read(path).expect("read"), 5000.0, 0.0)
            .expect("512x512 grid");
        assert!(field.depth_at(Vec2::new(0.0, 2500.0)) > 7.0, "west edge is open sea");
        assert!(field.depth_at(Vec2::new(2500.0, 2500.0)).abs() < 1e-3, "centre is land");
    }
}
