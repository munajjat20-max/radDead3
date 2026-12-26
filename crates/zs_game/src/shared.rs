//! Resources that several systems read.

use std::sync::Arc;

use bevy::prelude::*;
use zs_core::hit::Zone;
use zs_core::{
    Aabb, Arena, CrowdConfig, MoveConfig, NavGrid, Noise, SwayConfig, WeaponKind, ZombieConfig,
};

/// The room's walls and boxes, used for collision and line of sight. Shared, because the worker
/// that builds the route grid reads it too and it is megabytes to copy.
#[derive(Resource)]
pub struct ArenaRes(pub Arc<Arena>);

/// Footprints of the roofed places (buildings, tunnels). Anything fired inside one sounds like a
/// room; everywhere else is the open air. The map fills this in.
#[derive(Resource, Default)]
pub struct Interiors(pub Vec<Aabb>);

impl Interiors {
    /// Whether a point on the ground is under a roof.
    pub fn contains(&self, point: zs_core::Vec2) -> bool {
        self.0.iter().any(|zone| zone.contains(point))
    }
}

/// Walkable-cell grid that zombies plan routes on.
#[derive(Resource)]
pub struct NavRes(pub Arc<NavGrid>);

/// Player movement tuning.
#[derive(Resource, Default)]
pub struct MoveConfigRes(pub MoveConfig);

/// Tuning for the sway of the sights while aiming (`zs_core::sway`).
#[derive(Resource, Default)]
pub struct SwayConfigRes(pub SwayConfig);

/// Where a shot fired now would go: the ray along the gun's own forward, from the eye.
///
/// It follows the sights, not the camera, so where the swaying sight points is where a shot
/// lands. `update_sight_ray` sets it every frame; whatever fires (hit scan, bullets) reads it.
#[derive(Resource, Default)]
pub struct SightRay(pub Option<Ray3d>);

/// Zombie tuning.
#[derive(Resource, Default)]
pub struct ZombieConfigRes(pub ZombieConfig);

/// How zombies push each other and when a hit knocks one down.
#[derive(Resource, Default)]
pub struct CrowdConfigRes(pub CrowdConfig);

/// Whether joint limits and zombie personalities are applied (J toggles it).
#[derive(Resource)]
pub struct JointShaping(pub bool);

impl Default for JointShaping {
    fn default() -> Self {
        Self(true)
    }
}

/// Sounds made this frame. The player pushes, the zombie system drains.
#[derive(Resource, Default)]
pub struct NoiseBus(pub Vec<Noise>);

/// What the player's gun just did, for the sound system to play.
#[derive(Event, Clone, Copy)]
pub enum GunSound {
    /// A round left the gun.
    Shot(WeaponKind),
    /// A reload began.
    Reload(WeaponKind),
    /// The trigger was pulled on an empty gun.
    Dry(WeaponKind),
}

/// A bullet hit a zombie.
#[derive(Event, Clone, Copy)]
pub struct ZombieShot {
    /// Where the bullet entered the body.
    pub at: Vec3,
    pub zone: Zone,
    /// The hit used up the last of its health.
    pub killed: bool,
    /// Which of the ten bodies was hit (the last five are women).
    pub body: usize,
}

/// A bullet hit the floor or a wall.
#[derive(Event, Clone, Copy)]
pub struct SurfaceShot {
    pub at: Vec3,
    pub floor: bool,
}

/// One footstep by the player on dry land, for the sound system to play.
#[derive(Event, Clone, Copy)]
pub struct PlayerStep {
    pub sprint: bool,
    pub quiet: f32,
}

/// Longest frame time the simulation will take in one step, in seconds.
///
/// A long hitch (window drag, first shader compile) would otherwise let the
/// player or a zombie jump through a wall.
pub const MAX_STEP_SECONDS: f32 = 0.05;
