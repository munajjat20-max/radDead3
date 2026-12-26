use zs_core::crawl::{CrawlBody, CrawlInput};
use zs_core::math::forward;
use zs_core::zombie_pose::{Doing, Figure, HEAD, HIPS};
use zs_core::{Archetype, Carriage, Rng, Variant, Vec2, Zombie, ZombieConfig, ZombieState};

const DT: f32 = 1.0 / 60.0;

#[test]
fn half_of_spawns_are_upright() {
    let mut rng = Rng::new(42);
    let mut upright = 0usize;
    for _ in 0..10_000 {
        if Variant::roll_any(&mut rng).carriage == Carriage::Upright {
            upright += 1;
        }
    }
    let share = upright as f32 / 10_000.0;
    assert!((0.48..=0.52).contains(&share), "upright share {share:.3} outside 0.48..=0.52");
}

#[test]
fn upright_zombies_stand_straight_in_idle_walk_and_run() {
    let config = ZombieConfig::in_game();
    let flat = |_: Vec2| 0.0;
    for kind in Archetype::ALL {
        if kind == Archetype::Crawler {
            continue;
        }
        let mut rng = Rng::new(7);
        for (state, speed, limit) in [
            (ZombieState::Idle, 0.0, 10.0),
            (ZombieState::Investigate, config.walk_speed, 10.0),
            (ZombieState::Chase, config.chase_speed, 18.0),
        ] {
            let (mut sum, mut max_lean, mut n) = (0.0_f32, 0.0_f32, 0u32);
            for _ in 0..24 {
                let mut v = Variant::roll(kind, &mut rng);
                v.carriage = Carriage::Upright;
                let mut z = Zombie::of(&v, Vec2::ZERO, 0.0);
                z.state = state;
                let mut fig = Figure::new(&v, 0.0);
                for i in 0..90 {
                    z.velocity = forward(0.0) * (speed * v.speed);
                    z.position = z.position + z.velocity * DT;
                    fig.update(&Doing::from(&z), &v, &flat, false, DT);
                    if i > 60 && i % 10 == 0 {
                        let g = fig.shape().expect("pose").globals();
                        let d = g[HEAD].position - g[HIPS].position;
                        let lean = d.z.atan2(d.y).to_degrees();
                        sum += lean;
                        max_lean = max_lean.max(lean);
                        n += 1;
                    }
                }
            }
            let mean = sum / n as f32;
            assert!(
                mean <= limit && max_lean <= limit + 2.0,
                "{kind:?} {state:?}: mean lean {mean:.1}°, max {max_lean:.1}° (limit {limit:.1}°)"
            );
        }
    }
}

#[test]
fn upright_crawler_holds_chest_higher_than_flat_crawler() {
    let flat = |_: Vec2| 0.0;
    let mut low = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, 1, &flat);
    let mut high = CrawlBody::new(Vec2::ZERO, 0.0, 1.0, 1, &flat);
    for _ in 0..90 {
        low.step(&CrawlInput { position: Vec2::ZERO, yaw: 0.0, velocity: Vec2::ZERO, grab: None, reactions: &[], dead: None, carriage: Carriage::Hunched }, &flat, DT);
        high.step(&CrawlInput { position: Vec2::ZERO, yaw: 0.0, velocity: Vec2::ZERO, grab: None, reactions: &[], dead: None, carriage: Carriage::Upright }, &flat, DT);
    }
    let chest_y = |b: &CrawlBody| {
        let p = b.pose();
        let mut at = p.hips;
        let mut q = zs_core::Quat::IDENTITY;
        for (i, off) in [
            zs_core::Vec3::new(0.0, 0.12, -0.005),
            zs_core::Vec3::new(0.0, 0.12, -0.007),
            zs_core::Vec3::new(0.0, 0.12, 0.0),
        ]
        .into_iter()
        .enumerate()
        {
            q = q * p.turns[i];
            at += q * off;
        }
        at.y
    };
    let gap = chest_y(&high) - chest_y(&low);
    assert!(gap > 0.05, "expected upright crawler chest >5 cm higher than flat, got {gap:.3} m");
}
