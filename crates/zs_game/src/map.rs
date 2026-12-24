//! The island as the game world: land height and every wall, car, block and trunk as a solid.
//!
//! The island is the game. Setting the `RADDEAD_ROOM` environment variable on a desktop brings back
//! the old grey test room (a phone has no environment variables, so it always gets the island).
//! The world origin is the central town, the same point `terrain.rs`
//! uses, so the two line up.

use zs_core::placements::Placements;
use zs_core::{parse_solids, read_solids, Aabb, Arena, NavGrid, Vec2, WaterField};

use crate::shared::Interiors;
use crate::terrain::{HEIGHTFIELD, SPAWN_EAST, SPAWN_SOUTH};

// Packed from `assets/terrain/map_*.csv` by `build.rs`.
static SOLIDS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/map_solids.bin"));
static WINDOWS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/map_windows.bin"));
static BRICK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/map_brick.bin"));
static INSTANCES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/map_instances.bin"));
static HOUSES: &str = include_str!("../assets/terrain/house_interiors.csv");
/// The bridge decks (they are among the solids too).
static DECKS: &str = include_str!("../assets/terrain/map_decks.csv");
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
        .with_solids(read_solids(SOLIDS))
        .with_decks(parse_solids(DECKS))
        .with_windows(read_solids(WINDOWS))
        .with_brick(read_solids(BRICK))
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

/// A free dry spot for a new zombie that the player cannot see appear: 20 to 90 m from `you`
/// and behind a wall, or well behind their back (`facing` is the way they look). Inside a house
/// about two times in five when there is one in reach. `rand` gives numbers from 0 up to 1.
pub fn hidden_spot(
    arena: &Arena,
    nav: &NavGrid,
    rooms: &Interiors,
    you: Vec2,
    facing: Vec2,
    mut rand: impl FnMut() -> f32,
) -> Option<(f32, f32, f32)> {
    let near: Vec<Vec2> = rooms
        .0
        .iter()
        .map(|room| room.center())
        .filter(|c| (20.0..90.0).contains(&c.distance(you)))
        .collect();
    let indoors = !near.is_empty() && rand() < 0.4;
    (0..16).find_map(|_| {
        let at = if indoors {
            let room = near[(rand() * near.len() as f32) as usize % near.len()];
            room + Vec2::new(rand() - 0.5, rand() - 0.5) * 3.0
        } else {
            let angle = rand() * std::f32::consts::TAU;
            you + Vec2::new(angle.cos(), angle.sin()) * (20.0 + 70.0 * rand())
        };
        let away = at - you;
        let unseen = !arena.sight_clear(you, at)
            || (away.length() > 30.0 && away.normalized_or_zero().dot(facing) < -0.3);
        let fine = unseen && arena.ground(at) > DRY_LAND && arena.is_walkable(at, 0.45) && nav.is_free(at);
        // Facing the player, so it starts out looking their way.
        fine.then(|| (at.x, at.y, (you - at).x.atan2(-(you - at).y)))
    })
}

/// Every building on the map and how many people it stands for: a house 1, a block of flats 3,
/// a hospital 8. `zs_core::population::crowd_for` turns the sum near you into a zombie count.
pub fn places() -> Vec<(Vec2, u32)> {
    let map = placements();
    map.all(b'B')
        .map(|b| (Vec2::new(b.at[0], b.at[2]), weight_of(map.names[b.kind])))
        .filter(|(_, weight)| *weight > 0)
        .collect()
}

/// Where everything on the island stands.
pub fn placements() -> Placements {
    Placements::read(INSTANCES).expect("the build script packed the map")
}

fn weight_of(name: &str) -> u32 {
    let starts = |heads: &[&str]| heads.iter().any(|h| name.starts_with(h));
    if starts(&["R2_", "R3_", "house_Material"]) {
        1
    } else if name.starts_with("Block5_A") {
        3
    } else if starts(&["Block3_A", "building ", "Lm_warehouse", "Lm_hangar", "Lm_containers", "Lm_lumber", "Lm_ship"]) {
        2
    } else if name == "Svc_hospital" || name == "Lm_terminal" || name == "Lm_outpost" {
        8
    } else if starts(&["Svc_"]) {
        4
    } else if starts(&["Rs_bung", "Rs_palm_lodge", "Rs_villa", "Rs_seaview_tower"])
        && !name.contains("trim")
        && !name.contains("ground")
    {
        3
    } else {
        0
    }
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
