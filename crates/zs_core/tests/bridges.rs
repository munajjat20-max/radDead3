//! Crosses the five river bridges on the real map: a player, a zombie on a route and vehicles,
//! both ways, and tries to get through the railings and the piers.
//!
//! The bridges are found from `map_decks.csv` (`tools/rework_map.py`), and what stands on and
//! under them comes from `tools/bridges.py` through `map_solids.csv`.

use std::path::PathBuf;

use zs_core::math::{forward, right, yaw_toward};
use zs_core::{
    Arena, Controls, Gait, MoveConfig, MoveInput, NavGrid, Noise, PlayerBody, SPECS, Solid, Spec, Stimuli, Vec2, Vehicle, WaterField,
    Wetness, Zombie, ZombieConfig, parse_solids,
};

const SIDE_METRES: f32 = 5000.0;
const ISLAND_HALF: f32 = 3500.0;
const ORIGIN: Vec2 = Vec2::new(1578.0, 2187.0);
const DT: f32 = 1.0 / 60.0;
const DECK: f32 = 2.2;
/// Half the width of the road between the railings.
const HALF: f32 = 4.0;

fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../zs_game/assets/terrain").join(name)
}

fn solids(name: &str) -> Vec<Solid> {
    parse_solids(&std::fs::read_to_string(asset(name)).expect("colliders"))
}

fn island() -> Arena {
    let heights = std::fs::read(asset("terrain_heightfield.bin")).expect("heightfield");
    let field = WaterField::from_f32_le(&heights, SIDE_METRES, 0.0).expect("512 by 512");
    Arena::new(ISLAND_HALF, Vec::new())
        .with_ground(field, ORIGIN)
        .with_solids(solids("map_solids.csv"))
        .with_decks(solids("map_decks.csv"))
}

/// One bridge: its deck pieces in order, and the deck pieces of every other road.
struct Bridge {
    pieces: Vec<Solid>,
    others: Vec<Solid>,
}

impl Bridge {
    fn along(&self, i: usize) -> Vec2 {
        let (s, c) = self.pieces[i].yaw.sin_cos();
        Vec2::new(c, s)
    }

    /// The points a traveller passes: the middle of every piece, and a little way up both banks.
    fn way(&self) -> Vec<Vec2> {
        let (first, last) = (0, self.pieces.len() - 1);
        let mut way = vec![self.pieces[first].centre - self.along(first) * 7.0];
        way.extend(self.pieces.iter().map(|p| p.centre));
        way.push(self.pieces[last].centre + self.along(last) * 7.0);
        way
    }

    /// Whether another road joins at `point`, so there is no railing.
    fn joined(&self, point: Vec2) -> bool {
        self.others.iter().any(|o| {
            let p = o.to_local(point);
            p.x.abs() < o.half.x + 1.5 && p.y.abs() < o.half.y + 1.5
        })
    }

    fn name(&self) -> String {
        let c = self.pieces[self.pieces.len() / 2].centre;
        format!("the bridge at {:.0}, {:.0}", c.x, c.y)
    }
}

fn bridges(arena: &Arena) -> Vec<Bridge> {
    let decks = solids("map_decks.csv");
    let mut runs: Vec<Vec<Solid>> = Vec::new();
    for deck in decks {
        match runs.last_mut() {
            Some(run) if run[run.len() - 1].centre.distance(deck.centre) < 4.6 => run.push(deck),
            _ => runs.push(vec![deck]),
        }
    }
    let wet = |run: &Vec<Solid>| run.iter().any(|d| arena.ground(d.centre) < 0.0);
    let found: Vec<Bridge> = (0..runs.len())
        .filter(|&k| wet(&runs[k]))
        .map(|k| Bridge {
            pieces: runs[k].clone(),
            others: runs.iter().enumerate().filter(|(j, _)| *j != k).flat_map(|(_, r)| r.clone()).collect(),
        })
        .collect();
    assert_eq!(found.len(), 6);
    found
}

fn both_ways(way: Vec<Vec2>) -> [Vec<Vec2>; 2] {
    let back = way.iter().rev().copied().collect();
    [way, back]
}

/// A way across a bridge that a thing `clearance` wide on each side can take, round whatever
/// stands on the deck.
fn route(arena: &Arena, bridge: &Bridge, clearance: f32) -> Vec<Vec2> {
    let mut way = bridge.way();
    let last = way.len() - 1;
    // Wrecks stand on some of the banks: start and stop short of them.
    for (end, deck) in [(0, 1), (last, last - 1)] {
        let (far, near) = (way[end], way[deck]);
        let clear = (0..=8).map(|k| far + (near - far) * (k as f32 / 14.0)).find(|&p| arena.is_walkable(p, clearance));
        way[end] = clear.unwrap_or_else(|| panic!("{}: a bank is shut", bridge.name()));
    }
    let middle = way[way.len() / 2];
    let nav = NavGrid::build_window(arena, middle, 80.0, 0.5, clearance);
    let mut path = vec![way[0]];
    // From one clear piece of deck to the next, so the route cannot take the bank beside the bridge.
    for (i, &goal) in way.iter().enumerate().skip(1) {
        if arena.is_walkable(goal, clearance) || i + 1 == way.len() {
            let from = path[path.len() - 1];
            path.extend(nav.find_path(from, goal).unwrap_or_else(|| panic!("no way over {} at {goal:?}", bridge.name())));
        }
    }
    let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let straight: f32 = way.windows(2).map(|w| w[0].distance(w[1])).sum();
    assert!(length < straight * 1.25, "{}: the route is {length} m for {straight} m of bridge", bridge.name());
    path
}

#[test]
fn a_player_walks_and_runs_over_every_bridge_both_ways() {
    let arena = island();
    let config = MoveConfig::default();
    for bridge in bridges(&arena) {
        for way in both_ways(route(&arena, &bridge, 0.45)) {
            for gait in [Gait::Walk, Gait::Sprint] {
                let mut body = PlayerBody::new(way[0], 0.0);
                body.step(MoveInput::default(), &config, &arena, DT);
                let mut height = body.height();
                for &goal in &way[1..] {
                    let mut frames = 0;
                    while body.position.distance(goal) > 0.4 {
                        body.yaw = yaw_toward(Vec2::ZERO, goal - body.position);
                        body.step(MoveInput { wish: Vec2::new(0.0, 1.0), gait, jump: false }, &config, &arena, DT);
                        assert!(
                            (body.height() - height).abs() < 0.12,
                            "{}: a step from {height} to {} at {:?}",
                            bridge.name(),
                            body.height(),
                            body.position
                        );
                        height = body.height();
                        assert!(height > 1.5, "{}: fell to {height} at {:?}", bridge.name(), body.position);
                        assert_eq!(body.water(&arena, 1.65).wetness, Wetness::Dry, "a bridge is dry");
                        frames += 1;
                        assert!(frames < 60 * 90, "{}: stuck at {:?} on the way to {goal:?}", bridge.name(), body.position);
                    }
                }
            }
        }
    }
}

#[test]
fn the_railings_stop_a_player_a_car_and_a_bullet() {
    let arena = island();
    let config = MoveConfig::default();
    let sedan = SPECS.iter().find(|s| s.name == "Sedan").expect("a sedan");
    for bridge in bridges(&arena) {
        let mut tried = 0;
        for (i, piece) in bridge.pieces.iter().enumerate() {
            let along = bridge.along(i);
            for side in [-1.0, 1.0] {
                let out = Vec2::new(-along.y, along.x) * side;
                if bridge.joined(piece.centre + out * (HALF + 0.4)) {
                    continue;
                }
                // Start near the railing, past anything standing on the deck.
                let start = piece.centre + out * 2.9;
                if arena.is_walkable(start, 0.45) {
                    tried += 1;
                    let mut body = PlayerBody::new(start, yaw_toward(Vec2::ZERO, out + along * 0.4));
                    for _ in 0..180 {
                        body.step(MoveInput { wish: Vec2::new(0.0, 1.0), gait: Gait::Sprint, jump: false }, &config, &arena, DT);
                        // Sliding along the railing to a side road, or round the last pillar, is allowed.
                        let ends = [0, bridge.pieces.len() - 1];
                        if bridge.joined(body.position) || ends.iter().any(|&e| body.position.distance(bridge.pieces[e].centre) < 6.5) {
                            break;
                        }
                        assert!(body.height() > 1.9, "{}: a player went over the side at {:?}", bridge.name(), body.position);
                    }
                }
                let shot = arena.first_shot_obstacle(start, start + out * 6.0, DECK + 0.6, DECK + 0.6);
                assert!(shot.is_some_and(|(t, _)| t * 6.0 < 1.6), "{}: a shot at {start:?} got through: {shot:?}", bridge.name());
            }
            // A car at full gas, slanting into one railing and then the other.
            for side in [-1.0, 1.0] {
                let out = Vec2::new(-along.y, along.x) * side;
                let mut car = Vehicle::parked(piece.centre, yaw_toward(Vec2::ZERO, out + along));
                if i < 3 || i + 5 > bridge.pieces.len() || !arena.is_walkable(car.position, 2.4) {
                    continue;
                }
                for _ in 0..90 {
                    car.drive(Controls { throttle: 1.0, ..Controls::default() }, sedan, &arena, &[], DT);
                    assert!(arena.footing(car.position) > 1.9, "{}: a car went over the side at {:?}", bridge.name(), car.position);
                }
            }
        }
        assert!(tried > bridge.pieces.len(), "{}: only {tried} places tried", bridge.name());
    }
}

fn drive_over(arena: &Arena, bridge: &Bridge, spec: &Spec, way: &[Vec2]) {
    let mut car = Vehicle::parked(way[0], yaw_toward(Vec2::ZERO, way[1] - way[0]));
    let end = way[way.len() - 1];
    let (mut next, mut seconds, mut slow) = (1, 0.0, 0.0);
    // Until it is on the bank, 3 m past the end of the deck: what stands on the road beyond is not the bridge's.
    let last = if bridge.pieces[0].centre.distance(end) < 12.0 { bridge.pieces[0].centre } else { bridge.pieces[bridge.pieces.len() - 1].centre };
    while car.position.distance(end) > 12.0 || car.position.distance(last) < 5.0 {
        while next + 1 < way.len() && car.position.distance(way[next]) < 3.0 {
            next += 1;
        }
        let to = way[next] - car.position;
        let aside = to.normalized_or_zero().dot(right(car.yaw));
        let behind = to.dot(forward(car.yaw)) < 0.0;
        let fast = if aside.abs() > 0.4 { 3.0 } else { 7.0 };
        let throttle = if car.speed() < fast { 1.0 } else { 0.0 };
        assert!(!behind, "{}: a {} missed the way at {:?}", bridge.name(), spec.name, car.position);
        car.drive(Controls { throttle, steer: (-aside * 3.0).clamp(-1.0, 1.0), handbrake: false }, spec, arena, &[], DT);
        assert!(arena.footing(car.position) > 1.5, "{}: a {} left the road at {:?}", bridge.name(), spec.name, car.position);
        seconds += DT;
        slow = if car.speed() < 0.5 && seconds > 1.0 { slow + DT } else { 0.0 };
        assert!(slow < 1.0, "{}: a {} is stuck at {:?}", bridge.name(), spec.name, car.position);
    }
}

#[test]
fn vehicles_drive_over_every_bridge_both_ways() {
    let arena = island();
    for bridge in bridges(&arena) {
        for name in ["Sedan", "Scooter", "Delivery", "Heavy duty"] {
            let spec = SPECS.iter().find(|s| s.name == name).expect("named spec");
            for way in both_ways(route(&arena, &bridge, spec.width / 2.0 + 0.35)) {
                // Points every 4 m, so the car follows the bend and not the corner.
                let mut fine = vec![way[0]];
                for w in way.windows(2) {
                    let n = (w[0].distance(w[1]) / 4.0).ceil().max(1.0);
                    fine.extend((1..=n as usize).map(|k| w[0] + (w[1] - w[0]) * (k as f32 / n)));
                }
                // Parked with its tail clear of the wrecks behind it.
                while !arena.is_walkable(fine[0] - (fine[1] - fine[0]).normalized_or_zero() * (spec.length / 2.0), spec.width / 2.0) {
                    let _ = fine.remove(0);
                }
                drive_over(&arena, &bridge, spec, &fine);
            }
        }
    }
}

#[test]
fn a_zombie_finds_its_way_over_every_bridge_both_ways() {
    let arena = island();
    let config = ZombieConfig { walk_speed: 2.5, ..ZombieConfig::default() };
    for bridge in bridges(&arena) {
        let way = route(&arena, &bridge, 0.45);
        let nav = NavGrid::build_window(&arena, way[way.len() / 2], 80.0, 0.5, 0.45);
        for way in both_ways(way) {
            let goal = way[way.len() - 1];
            let mut zombie = Zombie::new(way[0], yaw_toward(Vec2::ZERO, way[1] - way[0]));
            let call = Noise { position: goal, radius: 400.0 };
            assert!(zombie.lure(&call, &config, &arena), "it goes to look");
            let away = Vec2::new(3000.0, 3000.0);
            let mut seconds = 0.0;
            while zombie.position.distance(goal) > 2.5 {
                // Called again and again, as by a car alarm.
                let noises = if (seconds % 2.0) < DT { std::slice::from_ref(&call) } else { &[] };
                zombie.think(Stimuli { player: away, noises }, &config, &arena, &nav, DT);
                seconds += DT;
                let feet = arena.floor_at(zombie.position);
                assert!(feet > 1.5, "{}: a zombie is down at {feet} at {:?}", bridge.name(), zombie.position);
                assert!(seconds < 240.0, "{}: a zombie is stuck at {:?}, {:?}", bridge.name(), zombie.position, zombie.state);
            }
        }
    }
}

#[test]
fn routes_beside_a_bridge_keep_out_of_deep_water() {
    let arena = island();
    let mut shallows = 0;
    for bridge in bridges(&arena) {
        let way = bridge.way();
        let (middle, end) = (way[way.len() / 2], way[way.len() - 1]);
        let nav = NavGrid::build_window(&arena, middle, 80.0, 0.5, 0.45);
        for i in 0..bridge.pieces.len() {
            let along = bridge.along(i);
            for off in [-14.0, -10.0, -7.0, 7.0, 10.0, 14.0] {
                let from = bridge.pieces[i].centre + Vec2::new(-along.y, along.x) * off;
                let depth = arena.water_depth(from, arena.floor_at(from));
                if !(0.3..0.85).contains(&depth) || !arena.is_walkable(from, 0.45) {
                    continue;
                }
                shallows += 1;
                let path = nav.find_path(from, end).unwrap_or_else(|| panic!("{}: stuck in the shallows at {from:?}", bridge.name()));
                for pair in std::iter::once(&from).chain(&path).zip(&path) {
                    for k in 0..=20 {
                        let p = *pair.0 + (*pair.1 - *pair.0) * (k as f32 / 20.0);
                        let deep = arena.water_depth(p, arena.footing(p));
                        assert!(deep < 1.0, "{}: the route from {from:?} goes through {deep} m of water at {p:?}", bridge.name());
                    }
                }
            }
        }
    }
    assert!(shallows > 10, "only {shallows} places in the shallows tried");
}

#[test]
fn a_player_swims_under_every_bridge_and_the_piers_stand_in_the_way() {
    let arena = island();
    let config = MoveConfig::default();
    for bridge in bridges(&arena) {
        let (mut swum, mut blocked) = (0, 0);
        for i in 1..bridge.pieces.len() - 1 {
            let along = bridge.along(i);
            let out = Vec2::new(-along.y, along.x);
            let middle = bridge.pieces[i].centre;
            // A shot along the river under the deck meets the piers and nothing else.
            for part in [-2.0, 0.0, 2.0] {
                let at = middle + along * part;
                // From the side with water in it.
                let out = if arena.footing(at + out * 7.0) < 0.0 { out } else { out * -1.0 };
                let (from, to) = (at + out * 7.0, at - out * 7.0);
                if arena.ground(at) > 0.0 || arena.footing(from) > 0.0 || arena.first_shot_obstacle(from, to, 0.3, 0.3).is_none() {
                    continue;
                }
                blocked += 1;
                let mut body = PlayerBody::new(from, yaw_toward(from, to));
                for _ in 0..600 {
                    body.step(MoveInput { wish: Vec2::new(0.0, 1.0), gait: Gait::Walk, jump: false }, &config, &arena, DT);
                    assert!((body.position - at).dot(out) > 2.0, "{}: through a pier at {:?}", bridge.name(), body.position);
                }
            }
            let deep = |p: Vec2| arena.ground(p) < -1.4;
            // Right through, or only in under the deck where the river begins there (the two shortest).
            let ends = [middle + out * 7.0, middle - out * 7.0];
            let (from, to) = match ends.map(deep) {
                [true, true] => (ends[0], ends[1]),
                [true, false] => (ends[0], middle),
                _ => (ends[1], middle),
            };
            let clear = [-0.6, 0.0, 0.6].iter().all(|&s| {
                (0..=20).all(|k| {
                    let p = from + (to - from) * (k as f32 / 20.0) + along * s;
                    arena.resolve_circle_between(p, 0.40, -1.60, 0.5).distance(p) < 1e-3
                })
            });
            if !(deep(from) && deep(middle) && deep(to)) || !clear {
                continue;
            }
            for dive in [false, true] {
                let mut body = PlayerBody::new(from, yaw_toward(from, to));
                body.set_body_height(if dive { 1.2 } else { 1.8 });
                for _ in 0..60 {
                    body.step(MoveInput::default(), &config, &arena, DT);
                }
                let mut frames = 0;
                while body.position.distance(to) > 1.0 {
                    body.yaw = yaw_toward(Vec2::ZERO, to - body.position);
                    body.step(MoveInput { wish: Vec2::new(0.0, 1.0), gait: Gait::Walk, jump: false }, &config, &arena, DT);
                    frames += 1;
                    assert!(body.height() < -1.0, "{}: lifted to {} at {:?}", bridge.name(), body.height(), body.position);
                    assert!(frames < 60 * 40, "{}: stuck under the deck at {:?}", bridge.name(), body.position);
                }
            }
            swum += 1;
        }
        assert!(swum >= 1, "{}: nowhere to swim under", bridge.name());
        assert!(blocked >= 1, "{}: no pier in the water", bridge.name());
    }
}

/// A car cannot get to a pier, which stands in the river: cars stop at the shore. What it can hit
/// is the truss, whose posts stand on the railing's line and go on above it.
#[test]
fn the_truss_posts_stop_a_car() {
    let arena = island();
    let posts: Vec<Solid> = solids("map_solids.csv").into_iter().filter(|s| s.half == Vec2::new(0.13, 0.13) && s.base > DECK && s.top() == 8.0).collect();
    assert!(posts.len() > 30, "{} posts", posts.len());
    // Each post alone on one wide deck, so that no railing helps it.
    let deck = Solid { centre: posts[0].centre, half: Vec2::new(300.0, 300.0), yaw: 0.0, base: DECK - 0.4, height: 0.4 };
    let truss = bridges(&arena).into_iter().max_by_key(|b| b.pieces.len()).expect("five");
    for name in ["Sedan", "Heavy duty"] {
        let spec = SPECS.iter().find(|s| s.name == name).expect("named spec");
        for post in &posts {
            let field = Arena::new(ISLAND_HALF, Vec::new()).with_solids(vec![*post, deck]).with_decks(vec![deck]);
            let near = truss.pieces.iter().min_by(|a, b| a.centre.distance(post.centre).total_cmp(&b.centre.distance(post.centre))).expect("pieces");
            // From the road slantwise into the post, as fast as fits, alone and on the real bridge.
            let out = (post.centre - near.centre).normalized_or_zero();
            let along = Vec2::new(-out.y, out.x);
            for way in [along, along * -1.0] {
                let heading = (out + way).normalized_or_zero();
                for (world, back) in [(&field, 12.0), (&arena, 3.4)] {
                    let mut car = Vehicle::parked(post.centre - heading * back, yaw_toward(Vec2::ZERO, heading));
                    let mut fastest = 0.0f32;
                    for _ in 0..240 {
                        car.drive(Controls { throttle: 1.0, ..Controls::default() }, spec, world, &[], DT);
                        fastest = fastest.max(car.speed());
                        let bumper = car.local(post.centre);
                        assert!(
                            bumper.x.abs() > spec.width / 2.0 - 0.3 || bumper.y.abs() > spec.length / 2.0 - 0.3,
                            "a {name} drove {:.1} m/s into the post at {:?}: it is at {bumper:?} in the car",
                            car.speed(),
                            post.centre
                        );
                    }
                    if back > 10.0 {
                        assert!(fastest > 4.0, "a {name} only reached {fastest} m/s");
                    } else {
                        assert!(arena.footing(car.position) > 1.9, "a {name} is off the bridge at {:?}", car.position);
                    }
                }
            }
        }
    }
}
