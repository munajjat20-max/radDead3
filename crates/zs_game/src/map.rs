//! The island as the game world: land height and every wall, car, block and trunk as a solid.
//!
//! The island is the game. Setting the `RADDEAD_ROOM` environment variable on a desktop brings back
//! the old grey test room (a phone has no environment variables, so it always gets the island).
//! The world origin is the central town, the same point `terrain.rs`
//! uses, so the two line up.

use zs_core::{parse_solids, Aabb, Arena, NavGrid, Vec2, WaterField};

use crate::shared::Interiors;
use crate::terrain::{HEIGHTFIELD, SPAWN_EAST, SPAWN_SOUTH};

static SOLIDS: &str = include_str!("../assets/terrain/map_solids.csv");
static WINDOWS: &str = include_str!("../assets/terrain/map_windows.csv");
static BRICK: &str = include_str!("../assets/terrain/map_brick.csv");
static HOUSES: &str = include_str!("../assets/terrain/house_interiors.csv");
const SIDE_METRES: f32 = 5000.0;
/// Reaches past every shore of the island from the town.
const ISLAND_HALF: f32 = 3500.0;
/// Half the side of the square of ground zombies can plan routes on, around the player.
pub const NAV_HALF: f32 = 128.0;
/// Land below this is shore, sand awash or sea: nothing spawns there.
const DRY_LAND: f32 = 1.0;

pub fn is_on() -> bool {
    std::env::var_os("RADDEAD_ROOM").is_none()
}

/// The island: hills and every solid.
pub fn island() -> Arena {
    let field = WaterField::from_f32_le(HEIGHTFIELD, SIDE_METRES, 0.0).expect("heightfield is 512 by 512");
    Arena::new(ISLAND_HALF, Vec::new())
        .with_ground(field, Vec2::new(SPAWN_EAST, SPAWN_SOUTH))
        .with_solids(parse_solids(SOLIDS))
        .with_windows(parse_solids(WINDOWS))
        .with_brick(parse_solids(BRICK))
}

/// Route-finding grid on the ground around `at`.
pub fn nav(arena: &Arena, at: Vec2, cell: f32, clearance: f32) -> NavGrid {
    NavGrid::build_window(arena, at, NAV_HALF, cell, clearance)
}

/// Where the player starts: the free dry spot nearest the town square.
pub fn start(arena: &Arena) -> Vec2 {
    let want = Vec2::new(0.0, 0.0);
    (0..400)
        .flat_map(|ring| (0..8).map(move |k| (ring, k)))
        .map(|(ring, k)| {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            want + Vec2::new(a.cos(), a.sin()) * (ring as f32 * 0.5)
        })
        .find(|&p| arena.ground(p) > DRY_LAND && arena.is_walkable(p, 0.6))
        .unwrap_or(want)
}

/// Rooms of the houses, as squares inside each footprint.
pub fn interiors() -> Interiors {
    let zones = HOUSES
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut v = line.split(',').filter_map(|s| s.trim().parse::<f32>().ok());
            Some((v.next()?, v.next()?, v.next()?))
        })
        .map(|(x, y, h)| Aabb::from_corners(Vec2::new(x - h, y - h), Vec2::new(x + h, y + h)))
        .collect();
    Interiors(zones)
}

/// A free dry spot 45 to 75 m from `you`, out of their sight and on the route grid, for a
/// new zombie. `rand` gives numbers from 0 up to 1. Tries a dozen places.
pub fn ring_spot(arena: &Arena, nav: &NavGrid, you: Vec2, mut rand: impl FnMut() -> f32) -> Option<(f32, f32, f32)> {
    (0..12).find_map(|_| {
        let angle = rand() * std::f32::consts::TAU;
        let at = you + Vec2::new(angle.cos(), angle.sin()) * (45.0 + 30.0 * rand());
        let fine = arena.ground(at) > DRY_LAND
            && arena.is_walkable(at, 0.6)
            && nav.is_free(at)
            && !arena.sight_clear(you, at);
        // Facing the player, so it starts out looking their way.
        fine.then(|| (at.x, at.y, (you - at).x.atan2(-(you - at).y)))
    })
}

/// How much sea there is around `at`: 0 inland up to 1 on a beach. Looks at rings 40 to 240 m out.
pub fn sea_near(arena: &Arena, at: Vec2) -> f32 {
    let mut wet = 0.0;
    let mut total = 0.0;
    for (radius, weight) in [(40.0, 3.0), (90.0, 2.0), (160.0, 1.0), (240.0, 0.5)] {
        for k in 0..12 {
            let a = k as f32 * std::f32::consts::TAU / 12.0;
            let p = at + Vec2::new(a.cos(), a.sin()) * radius;
            total += weight;
            if arena.ground(p) < 0.0 {
                wet += weight;
            }
        }
    }
    (wet / total * 2.5_f32).min(1.0)
}
