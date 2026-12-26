use std::path::PathBuf;

use zs_core::perception::can_see_at;
use zs_core::{
    Aabb, Archetype, Arena, CrowdConfig, NavGrid, Rng, Solid, Stimuli, Variant, Vec2, WaterField,
    Zombie, ZombieConfig, ZombieState, crowd, parse_solids,
};

const DT: f32 = 1.0 / 60.0;

fn two_story_with_stairs() -> Arena {
    let mut solids = Vec::new();
    // Upper floor slab: y=3.0..3.25, covering x=-5..5, z=-5..0
    solids.push(Solid {
        centre: Vec2::new(0.0, -2.5),
        half: Vec2::new(5.0, 2.5),
        yaw: 0.0,
        base: 3.0,
        height: 0.25,
    });
    // Stairs rising from z=5.0 (y=0) up to z=0.0 (y=3.25) along x=0, width 2.0
    let steps = 12;
    for i in 0..steps {
        let top = (i + 1) as f32 * (3.25 / steps as f32);
        let z0 = 5.0 - (i as f32 + 1.0) * (5.0 / steps as f32);
        let z1 = 5.0 - i as f32 * (5.0 / steps as f32);
        solids.push(Solid {
            centre: Vec2::new(0.0, (z0 + z1) * 0.5),
            half: Vec2::new(1.0, (z1 - z0) * 0.5 + 0.05),
            yaw: 0.0,
            base: 0.0,
            height: top,
        });
    }
    Arena::new(20.0, vec![]).with_solids(solids)
}

#[test]
fn ceiling_blocks_sight_attack_and_crowd_pushing() {
    let arena = two_story_with_stairs();
    let senses = ZombieConfig::in_game().senses();
    // Zombie directly underneath the upper floor slab, player directly above it.
    assert!(
        !can_see_at(&senses, Vec2::new(-2.0, -2.5), 0.0, 0.0, Vec2::new(-2.0, -2.5), 3.25, &arena),
        "ceiling must block sight"
    );
    let mut z_low = Zombie::of(&Variant::roll(Archetype::Walker, &mut Rng::new(1)), Vec2::new(-2.0, -2.5), 0.0).at_height(0.0);
    let z_high = Zombie::of(&Variant::roll(Archetype::Walker, &mut Rng::new(2)), Vec2::new(-2.0, -2.5), 0.0).at_height(3.25);
    let mut group = vec![z_low.clone(), z_high];
    let config = ZombieConfig::in_game();
    crowd::step(&mut group, &config, &CrowdConfig::in_game(), &arena);
    assert!(
        group[0].position.distance(group[1].position) < 0.01,
        "zombies on different floors must not push each other through the ceiling"
    );
    let nav = NavGrid::build_window(&arena, Vec2::ZERO, 12.0, 0.5, 0.35);
    z_low.awareness = 1.0;
    z_low.state = ZombieState::Chase;
    z_low.think_at(Stimuli { player: Vec2::new(-2.0, -2.5), noises: &[] }, 3.25, &config, &arena, &nav, DT);
    assert_ne!(z_low.state, ZombieState::Attack, "must not attack through ceiling");
}

#[test]
fn walker_sprinter_and_crawler_climb_stairs_up_and_down() {
    let arena = two_story_with_stairs();
    let nav = NavGrid::build_window(&arena, Vec2::ZERO, 12.0, 0.5, 0.35);
    assert!(nav.upper_cell_count() > 0, "expected sparse upper-floor cells");
    for kind in [Archetype::Walker, Archetype::Sprinter, Archetype::Crawler] {
        let up = nav.find_path_3d(Vec2::new(0.0, 7.0), 0.0, Vec2::new(0.0, -2.5), 3.25, kind.max_water_depth(), &arena);
        assert!(up.is_some(), "{kind:?} should find path up stairs");
        let last = *up.expect("up path").last().expect("non-empty");
        assert!((last.1 - 3.25).abs() < 0.3, "{kind:?} up path ended at y={}", last.1);

        let down = nav.find_path_3d(Vec2::new(0.0, -2.5), 3.25, Vec2::new(0.0, 7.0), 0.0, kind.max_water_depth(), &arena);
        assert!(down.is_some(), "{kind:?} should find path down stairs");
        let last_d = *down.expect("down path").last().expect("non-empty");
        assert!(last_d.1 < 0.3, "{kind:?} down path ended at y={}", last_d.1);
    }
}

#[test]
fn unreachable_roof_routes_to_nearest_reachable_spot() {
    let roof = Solid {
        centre: Vec2::new(0.0, 0.0),
        half: Vec2::new(3.0, 3.0),
        yaw: 0.0,
        base: 3.0,
        height: 0.25,
    };
    let arena = Arena::new(15.0, vec![]).with_solids(vec![roof]);
    let nav = NavGrid::build_window(&arena, Vec2::ZERO, 10.0, 0.5, 0.35);
    let path = nav.find_path_3d(Vec2::new(6.0, 0.0), 0.0, Vec2::new(0.0, 0.0), 3.25, 0.9, &arena);
    assert!(path.is_some(), "should return fallback path toward nearest reachable spot");
    let end = *path.expect("fallback").last().expect("non-empty");
    assert!(end.0.x < 5.5 && end.1 < 0.3, "should move closer on ground floor, got {end:?}");
}

#[test]
fn real_island_stairs_buildings_have_upper_cells() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../zs_game/assets/terrain");
    let heights = std::fs::read(dir.join("terrain_heightfield.bin")).expect("heightfield");
    let field = WaterField::from_f32_le(&heights, 5000.0, 0.0).expect("512x512");
    let solids = std::fs::read_to_string(dir.join("map_solids.csv")).expect("solids");
    let arena = Arena::new(3500.0, Vec::new()).with_ground(field, Vec2::new(1578.0, 2187.0)).with_solids(parse_solids(&solids));
    let routes_csv = std::fs::read_to_string(dir.join("building_routes.csv")).expect("routes");
    let mut found_stairs = 0usize;
    for line in routes_csv.lines().skip(1) {
        let fields: Vec<&str> = line.split(',').collect();
        let nums: Vec<f32> = fields[1..].iter().map(|f| f.parse().expect("num")).collect();
        let pts: Vec<(f32, f32, f32)> = nums[3..].chunks(3).map(|c| (c[0], c[1], c[2])).collect();
        let Some(&(u_top, v_top, f_top)) = pts.iter().find(|p| p.2 > 2.0) else { continue };
        let at = Vec2::new(nums[0], nums[1]);
        let (s, c) = nums[2].sin_cos();
        let to_w = |u: f32, v: f32| Vec2::new(at.x + u * c + v * s, at.y - u * s + v * c);
        let nav = NavGrid::build_window(&arena, at, 20.0, 0.5, 0.35);
        assert!(nav.upper_cell_count() > 0, "{} at {at:?} should have upper cells", fields[0]);
        let start = to_w(pts[0].0, pts[0].1);
        let top = to_w(u_top, v_top);
        let start_y = arena.floor_at(start);
        let top_y = arena.top_under(top, start_y + f_top);
        let p = nav.find_path_3d(start, start_y, top, top_y, 0.9, &arena);
        assert!(p.is_some(), "{} at {at:?}: no 3D path from {start:?}@{start_y:.1} to {top:?}@{top_y:.1}", fields[0]);
        found_stairs += 1;
        if found_stairs >= 3 {
            break;
        }
    }
    assert!(found_stairs > 0, "expected at least one stairs building in building_routes.csv");
    let _ = Aabb::from_corners(Vec2::ZERO, Vec2::ZERO);
}
