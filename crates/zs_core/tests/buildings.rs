//! Walks the player's real body into every building on the island.
//!
//! Loads the island exactly as the game does (`zs_game/src/map.rs`): the heightfield, every
//! collider in `map_solids.csv`. For each building, `building_routes.csv` (written by
//! `tools/fix_buildings.py`) gives a walk: from outside the door, through it, round the
//! furniture to the middle of the room, and in the apartment blocks up the stairs to the upper
//! floor. The body steps along it with the game's movement code and must arrive at every
//! point, standing on the floor it should be on, without ever being stuck.

use std::path::PathBuf;

use zs_core::{Arena, MoveConfig, MoveInput, PlayerBody, Vec2, WaterField, parse_solids};

const SIDE_METRES: f32 = 5000.0;
const ISLAND_HALF: f32 = 3500.0;
/// Where the world origin is on the heightfield (`terrain.rs`: `SPAWN_EAST`, `SPAWN_SOUTH`).
const ORIGIN: Vec2 = Vec2::new(1578.0, 2187.0);
const DT: f32 = 1.0 / 60.0;

fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../zs_game/assets/terrain").join(name)
}

fn island() -> Arena {
    let heights = std::fs::read(asset("terrain_heightfield.bin")).expect("heightfield");
    let field = WaterField::from_f32_le(&heights, SIDE_METRES, 0.0).expect("512 by 512");
    let solids = std::fs::read_to_string(asset("map_solids.csv")).expect("solids");
    Arena::new(ISLAND_HALF, Vec::new()).with_ground(field, ORIGIN).with_solids(parse_solids(&solids))
}

/// One building's walk: its place and turn, and points (u, v, floor above its base) in its own
/// frame, as Bevy's `Quat::from_rotation_y(yaw)` turns it.
struct Route {
    name: String,
    at: Vec2,
    yaw: f32,
    points: Vec<(f32, f32, f32)>,
}

fn routes() -> Vec<Route> {
    let text = std::fs::read_to_string(asset("building_routes.csv")).expect("routes");
    text.lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<&str> = line.split(',').collect();
            let numbers: Vec<f32> = fields[1..].iter().map(|f| f.parse().expect("number")).collect();
            Route {
                name: fields[0].to_string(),
                at: Vec2::new(numbers[0], numbers[1]),
                yaw: numbers[2],
                points: numbers[3..].chunks(3).map(|c| (c[0], c[1], c[2])).collect(),
            }
        })
        .collect()
}

fn to_world(route: &Route, u: f32, v: f32) -> Vec2 {
    let (s, c) = route.yaw.sin_cos();
    Vec2::new(route.at.x + u * c + v * s, route.at.y - u * s + v * c)
}

/// The base height of a building: the height its route's first floor is measured from. The
/// colliders were made relative to it, so the floor under the doorway gives it back.
fn walk(arena: &Arena, route: &Route) -> Result<(), String> {
    let config = MoveConfig::default();
    let (u, v, _) = route.points[0];
    let start = to_world(route, u, v);
    let mut body = PlayerBody::new(start, 0.0);
    // Find the base from the first step: the body lands on the land outside the door.
    body.step(MoveInput::default(), &config, arena, DT);
    let outside = body.height();
    let mut base = None;
    for (leg, &(u, v, floor)) in route.points.iter().enumerate().skip(1) {
        let goal = to_world(route, u, v);
        let mut frames = 0;
        let mut last_progress = (body.position.distance(goal), 0);
        while body.position.distance(goal) > 0.2 {
            let to = goal - body.position;
            // Face the next point (yaw 0 faces -z and positive turns left).
            body.yaw = (-to.x).atan2(-to.y);
            let wish = Vec2::new(0.0, (to.length() / 0.6).min(1.0));
            body.step(MoveInput { wish, ..MoveInput::default() }, &config, arena, DT);
            frames += 1;
            let d = body.position.distance(goal);
            if d < last_progress.0 - 0.05 {
                last_progress = (d, frames);
            }
            if frames - last_progress.1 > 120 {
                return Err(format!(
                    "{} at {:?}: stuck on leg {leg} at {:?}, {d:.2} m from {:?}, feet at {:.2}",
                    route.name, route.at, body.position, goal, body.height()
                ));
            }
        }
        // Let the body settle on its feet.
        for _ in 0..10 {
            body.step(MoveInput::default(), &config, arena, DT);
        }
        let base = *base.get_or_insert(if leg == 1 { body.height() - floor } else { outside });
        let want = base + floor;
        if (body.height() - want).abs() > 0.06 {
            return Err(format!(
                "{} at {:?}: leg {leg} ends with the feet at {:.2}, the floor there is {want:.2}",
                route.name, route.at, body.height()
            ));
        }
    }
    Ok(())
}

#[test]
fn the_player_walks_into_every_building_and_up_every_staircase() {
    let arena = island();
    let routes = routes();
    assert!(routes.len() > 100, "{} routes", routes.len());
    let failures: Vec<String> = routes.iter().filter_map(|r| walk(&arena, r).err()).collect();
    assert!(failures.is_empty(), "{} of {} buildings failed:\n{}", failures.len(), routes.len(), failures.join("\n"));
}

#[test]
fn every_building_floor_is_open_ground_for_the_zombies_too() {
    // The room points are walkable for a zombie's route grid (it stands on the ground floor).
    let arena = island();
    for route in routes() {
        let (u, v, floor) = route.points[1];
        // A raised ground floor (building 4's is 46 cm up, reached by a stoop) is a step too high
        // for a zombie, which only walks on the ground and what is a step above it.
        if floor > zs_core::arena::STEP_UP {
            continue;
        }
        let at = to_world(&route, u, v);
        assert!(arena.is_walkable(at, 0.35), "{} at {:?}: the room inside the door is blocked", route.name, route.at);
    }
}

/// Every placed thing: its kit model and where it stands.
fn instances() -> Vec<(String, Vec2)> {
    let text = std::fs::read_to_string(asset("map_instances.csv")).expect("instances");
    text.lines()
        .skip(1)
        .map(|line| {
            let f: Vec<&str> = line.split(',').collect();
            (f[1].to_string(), Vec2::new(f[2].parse().expect("x"), f[4].parse().expect("z")))
        })
        .collect()
}

#[test]
fn the_island_has_its_public_buildings_and_every_one_can_be_entered() {
    let (instances, routes) = (instances(), routes());
    let count = |name: &str| instances.iter().filter(|(n, _)| n == name).count();
    assert_eq!(count("Svc_hospital"), 1);
    assert_eq!(count("Svc_clinic"), 3);
    assert!(count("Svc_police") >= 3 && count("Svc_police_post") >= 1, "both kinds of police station");
    assert!(count("Svc_fire") >= 2 && count("Svc_fire_post") >= 1, "both kinds of fire station");
    for kind in ["bus_station", "school", "town_hall", "post_office", "library", "supermarket", "substation", "waterworks", "fuel"] {
        assert!(count(&format!("Svc_{kind}")) >= 1, "no {kind}");
    }
    for (name, at) in instances.iter().filter(|(n, _)| n.starts_with("Svc_")) {
        // The walk above takes each of these routes.
        let route = routes.iter().find(|r| r.name == *name && r.at.distance(*at) < 0.1);
        let route = route.unwrap_or_else(|| panic!("no way into {name} at {at:?}"));
        if ["Svc_hospital", "Svc_school", "Svc_town_hall"].contains(&name.as_str()) {
            assert!(route.points.iter().any(|p| p.2 > 2.5), "{name} at {at:?}: its stairs are not climbed");
        }
    }
}

#[test]
fn every_settlement_has_a_bus_stop_with_room_to_stand_at_it() {
    let arena = island();
    let instances = instances();
    let stops: Vec<Vec2> = instances.iter().filter(|(n, _)| n.starts_with("Pr_stop_")).map(|(_, at)| *at).collect();
    assert!(stops.len() >= 40, "{} bus stops", stops.len());
    // A settlement is wherever a dozen buildings one can enter stand close together.
    let homes: Vec<Vec2> = routes().iter().map(|r| r.at).collect();
    for home in &homes {
        if homes.iter().filter(|h| h.distance(*home) < 100.0).count() > 12 {
            let near = stops.iter().map(|s| s.distance(*home)).fold(f32::MAX, f32::min);
            assert!(near < 300.0, "the nearest bus stop to the house at {home:?} is {near:.0} m away");
        }
    }
    // A stop faces the road, so there is room to stand in front of it.
    let mut shut = Vec::new();
    for (name, at) in instances.iter().filter(|(n, _)| n.starts_with("Pr_stop_")) {
        let open = (0..16).filter(|k| arena.is_walkable(*at + zs_core::math::forward(*k as f32 * std::f32::consts::TAU / 16.0) * 2.0, 0.35)).count();
        if open < 6 {
            shut.push(format!("{name} at {at:?}: {open} of 16 ways open"));
        }
    }
    assert!(shut.is_empty(), "{}", shut.join("\n"));
}
