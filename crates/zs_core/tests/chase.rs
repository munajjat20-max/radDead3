use zs_core::math::{wrap_angle, yaw_toward};
use zs_core::{
    Aabb, Archetype, Arena, NavGrid, Obstacle, Rng, Stimuli, Variant, Vec2, Zombie, ZombieConfig,
    ZombieState,
};

const DT: f32 = 1.0 / 60.0;
const TEN_DEG: f32 = 0.174_533;

#[test]
fn every_kind_chases_straight_without_moonwalking() {
    let config = ZombieConfig::in_game();
    let arena = Arena::new(60.0, vec![]);
    let nav = NavGrid::build(&arena, 0.5, 0.45);
    let here = Vec2::ZERO;
    for kind in Archetype::ALL {
        for (label, start_yaw) in [("front", 0.0_f32), ("side", 1.571), ("behind", 3.1416)] {
            for (how, strafe) in [("still", 0.0_f32), ("strafing", 2.2)] {
                let (mut n, mut aim_bad, mut slide_bad) = (0u32, 0u32, 0u32);
                for seed in 0..4 {
                    let v = Variant::roll(kind, &mut Rng::new(seed));
                    let mut z = Zombie::of(&v, here, start_yaw);
                    let mut player = Vec2::new(0.0, -(config.sight_range * kind.sight()).min(14.0) * 0.85);
                    z.awareness = 1.0;
                    z.answer_scream(player);
                    z.state = ZombieState::Chase;
                    let mut facing = false;
                    for i in 0..300 {
                        player.x += strafe * DT * if (i / 90) % 2 == 0 { 1.0 } else { -1.0 };
                        z.think(Stimuli { player, noises: &[] }, &config, &arena, &nav, DT);
                        if z.state == ZombieState::Attack || z.position.distance(player) < 1.5 {
                            break;
                        }
                        if z.state != ZombieState::Chase {
                            continue;
                        }
                        let want = yaw_toward(z.position, player);
                        facing |= wrap_angle(want - z.yaw).abs() < TEN_DEG;
                        if z.velocity.length() < 0.05 || !facing {
                            continue;
                        }
                        let go = yaw_toward(here, z.velocity);
                        n += 1;
                        aim_bad += u32::from(wrap_angle(go - want).abs() > TEN_DEG);
                        slide_bad += u32::from(wrap_angle(go - z.yaw).abs() > TEN_DEG);
                    }
                }
                if n > 0 {
                    let aim_ok = 100.0 * (n - aim_bad) as f32 / n as f32;
                    let slide_ok = 100.0 * (n - slide_bad) as f32 / n as f32;
                    assert!(
                        aim_ok >= 95.0 && slide_ok >= 95.0,
                        "{kind:?} {label} {how}: aim_ok {aim_ok:.1}%, slide_ok {slide_ok:.1}% over {n} frames"
                    );
                }
            }
        }
    }
}

#[test]
fn routes_around_wall_then_runs_straight_once_clear() {
    let config = ZombieConfig::in_game();
    let wall = Obstacle { bounds: Aabb::from_corners(Vec2::new(-3.0, -0.5), Vec2::new(3.0, 0.5)), height: 3.0 };
    let arena = Arena::new(20.0, vec![wall]);
    let nav = NavGrid::build(&arena, 0.5, 0.45);
    let mut z = Zombie::of(&Variant::roll(Archetype::Walker, &mut Rng::new(1)), Vec2::new(0.0, 5.0), 0.0);
    let player = Vec2::new(0.0, -5.0);
    z.awareness = 1.0;
    z.answer_scream(player);
    z.state = ZombieState::Chase;
    for _ in 0..900 {
        z.think(Stimuli { player, noises: &[] }, &config, &arena, &nav, DT);
        if z.position.distance(player) <= z.attack_range(&config) + 0.1 {
            break;
        }
    }
    assert!(
        z.position.distance(player) < 2.0,
        "did not round wall to reach player: {:?}",
        z.position
    );
}
