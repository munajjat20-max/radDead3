//! Zombies sharing the floor: no overlapping, and heavy fast ones knock others over.
//!
//! Each tick the game hands over every zombie as a [`Body`]. [`resolve`] pushes
//! overlapping bodies apart (the lighter one gives way more) and reports any
//! hit hard enough to knock someone down.
//!
//! "Force behind it" is momentum along the line between the two bodies. The
//! attacker's momentum minus the target's own momentum coming back at it is
//! shared between both masses, and that is the speed the target is shoved
//! with. Two walkers meeting head on cancel out; a sprinter hitting a
//! standing walker does not.

use std::collections::HashMap;

use crate::arena::Arena;
use crate::math::{Vec2, forward};
use crate::variation::Archetype;
use crate::zombie::{Zombie, ZombieConfig, ZombieState};

/// Spatial hash cell width for O(N) neighbor queries.
const HASH_CELL: f32 = 2.5;
/// Soft personal-space radius: zombies steer away from neighbors inside this distance.
const SOFT_SEPARATION_RADIUS: f32 = 2.0;
/// Forward look-ahead distance for overtaking slower zombies instead of tailgating.
const OVERTAKE_RADIUS: f32 = 2.5;

fn hash_cell(p: Vec2) -> (i32, i32) {
    (
        (p.x / HASH_CELL).floor() as i32,
        (p.y / HASH_CELL).floor() as i32,
    )
}

fn build_spatial_grid(positions: &[Vec2]) -> HashMap<(i32, i32), Vec<usize>> {
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::with_capacity(positions.len());
    for (i, &p) in positions.iter().enumerate() {
        grid.entry(hash_cell(p)).or_default().push(i);
    }
    grid
}

/// Computes per-zombie soft crowd steering vectors (separation + overtake side-stepping)
/// in O(N) via a 2D spatial hash grid.
///
/// Feed each returned vector into [`Zombie::set_crowd_steering`] before `think_at` so zombies
/// fan out shoulder-to-shoulder and swerve around slower walkers instead of forming a parade.
pub fn compute_steering(zombies: &[Zombie], _config: &ZombieConfig) -> Vec<Vec2> {
    let n = zombies.len();
    let mut out = vec![Vec2::new(0.0, 0.0); n];
    if n < 2 {
        return out;
    }
    let positions: Vec<Vec2> = zombies.iter().map(|z| z.position).collect();
    let grid = build_spatial_grid(&positions);

    for (i, z) in zombies.iter().enumerate() {
        if z.is_dead() || z.is_down() || z.kind() == Archetype::Crawler {
            continue;
        }
        // Only apply active crowd steering while moving toward something.
        if !matches!(z.state, ZombieState::Chase | ZombieState::Investigate) {
            continue;
        }
        let fwd = forward(z.yaw);
        // Perpendicular left/right direction chosen by this zombie's persistent flank preference.
        let side = Vec2::new(-fwd.y, fwd.x) * z.flank_sign();
        // Heavy brutes/hazmats/juggernauts/knuckles resist soft separation and bulldoze down the center;
        // spiders stay nimble and yield to flow around crowds.
        let sep_weight = match z.kind() {
            Archetype::Brute | Archetype::Hazmat => 0.25,
            Archetype::Juggernaut | Archetype::Knuckle => 0.20,
            Archetype::Spider => 1.0,
            _ => 1.0,
        };
        let (cx, cy) = hash_cell(z.position);
        let mut sep = Vec2::new(0.0, 0.0);
        let mut overtake = Vec2::new(0.0, 0.0);
        let my_speed = z.speed_scale;

        for dy in -1..=1 {
            for dx in -1..=1 {
                let Some(bucket) = grid.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &j in bucket {
                    if i == j {
                        continue;
                    }
                    let other = &zombies[j];
                    if other.is_dead() || other.is_down() || (z.feet - other.feet).abs() > 1.5 {
                        continue;
                    }
                    let diff = z.position - other.position;
                    let dist = diff.length();
                    if dist < 1e-4 {
                        // Exact overlap: nudge sideways along our flank sign.
                        sep += side * 0.8;
                        continue;
                    }
                    // 1. Soft separation: push apart before collision circles touch.
                    if dist < SOFT_SEPARATION_RADIUS {
                        let t = 1.0 - dist / SOFT_SEPARATION_RADIUS;
                        sep += diff * (t * t * 1.35 / dist);
                    }
                    // 2. Overtake side-step: if a slower or blocking zombie is right in front of us,
                    //    swerve laterally around it instead of queueing behind its back.
                    if dist < OVERTAKE_RADIUS {
                        let to_other = -diff * (1.0 / dist);
                        let ahead = fwd.dot(to_other);
                        if ahead > 0.65 {
                            let other_slow = other.speed_scale < my_speed - 0.04
                                || other.velocity.length() < 0.45
                                || other.state == ZombieState::Attack;
                            let urgency = if other_slow { 1.0 } else { 0.45 };
                            let prox = 1.0 - dist / OVERTAKE_RADIUS;
                            // Prefer swerving away from whichever side the blocker is slightly offset to.
                            let cross = fwd.x * to_other.y - fwd.y * to_other.x;
                            let swerve_sign = if cross.abs() > 0.12 {
                                -cross.signum()
                            } else {
                                z.flank_sign()
                            };
                            let tangent = Vec2::new(-fwd.y, fwd.x) * swerve_sign;
                            overtake += tangent * (prox * urgency * 0.95);
                        }
                    }
                }
            }
        }
        let combined = sep * sep_weight + overtake;
        out[i] = combined.clamp_length_max(1.15);
    }
    out
}

/// Tuning for crowd contact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrowdConfig {
    /// Speed in m/s the shove must give the target before it falls.
    pub knock_speed: f32,
    /// How many separation passes run per tick. More passes settle tight piles.
    pub passes: usize,
}

impl CrowdConfig {
    /// The numbers the game runs with. A hit has to give the other zombie almost a metre per
    /// second to knock it down: a sprinter or a brute does, an ordinary zombie does not.
    pub fn in_game() -> Self {
        Self { knock_speed: 0.95, ..Self::default() }
    }
}

impl Default for CrowdConfig {
    fn default() -> Self {
        Self {
            knock_speed: 0.6,
            passes: 3,
        }
    }
}

/// One zombie as the crowd sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    /// Where its centre is on the ground.
    pub position: Vec2,
    /// How fast it is walking, in m/s.
    pub velocity: Vec2,
    /// Collision radius in metres.
    pub radius: f32,
    /// Weight relative to an average zombie (1.0).
    pub mass: f32,
    /// A body on the floor is pushed around but cannot knock anyone over.
    pub down: bool,
    /// Height of the body's feet in metres, so zombies on different floors do not push through ceilings.
    pub feet: f32,
}

/// One body knocking another over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Knockdown {
    /// Index of the body that fell.
    pub victim: usize,
    /// Index of the body that hit it.
    pub attacker: usize,
    /// Direction the victim is thrown, a unit vector.
    pub direction: Vec2,
    /// Speed in m/s the victim is shoved with.
    pub speed: f32,
}

/// Pushes overlapping bodies apart in place and returns the knockdowns.
///
/// A victim is reported at most once per call, by its hardest hit.
/// Uses a 2D spatial hash grid for large crowds (O(N)) and a direct scan for tiny groups.
pub fn resolve(bodies: &mut [Body], config: &CrowdConfig) -> Vec<Knockdown> {
    let mut hits: Vec<Knockdown> = Vec::new();
    let n = bodies.len();
    if n < 2 {
        return hits;
    }
    let passes = config.passes.max(1);
    if n <= 24 {
        for pass in 0..passes {
            for a in 0..n {
                for b in (a + 1)..n {
                    let Some(normal) = overlap_normal(&bodies[a], &bodies[b], a, b) else {
                        continue;
                    };
                    if pass == 0 {
                        judge(bodies, a, b, normal, config, &mut hits);
                    }
                    separate(bodies, a, b, normal);
                }
            }
        }
        return hits;
    }

    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::with_capacity(n);
    for pass in 0..passes {
        grid.clear();
        for (i, b) in bodies.iter().enumerate() {
            grid.entry(hash_cell(b.position)).or_default().push(i);
        }
        for a in 0..n {
            let (cx, cy) = hash_cell(bodies[a].position);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let Some(bucket) = grid.get(&(cx + dx, cy + dy)) else {
                        continue;
                    };
                    for &b in bucket {
                        if b <= a {
                            continue;
                        }
                        let Some(normal) = overlap_normal(&bodies[a], &bodies[b], a, b) else {
                            continue;
                        };
                        if pass == 0 {
                            judge(bodies, a, b, normal, config, &mut hits);
                        }
                        separate(bodies, a, b, normal);
                    }
                }
            }
        }
    }
    hits
}

/// Unit vector from `a` to `b` when they overlap, `None` when they do not.
fn overlap_normal(a: &Body, b: &Body, index_a: usize, index_b: usize) -> Option<Vec2> {
    if (a.feet - b.feet).abs() > 1.5 {
        return None;
    }
    let apart = b.position - a.position;
    let distance = apart.length();
    if distance >= a.radius + b.radius {
        return None;
    }
    if distance > 1e-4 {
        return Some(apart * (1.0 / distance));
    }
    // Exactly on top of each other: split along an axis picked by index so it is repeatable.
    let angle = (index_a * 7 + index_b * 13) as f32;
    Some(Vec2::new(angle.cos(), angle.sin()))
}

/// Decides whether the contact between `a` and `b` knocks one of them over.
fn judge(
    bodies: &[Body],
    a: usize,
    b: usize,
    normal: Vec2,
    config: &CrowdConfig,
    hits: &mut Vec<Knockdown>,
) {
    let (body_a, body_b) = (&bodies[a], &bodies[b]);
    // Momentum each body carries toward the other.
    let push_a = body_a.mass * body_a.velocity.dot(normal).max(0.0);
    let push_b = body_b.mass * (-body_b.velocity.dot(normal)).max(0.0);
    let advantage = push_a - push_b;
    let (attacker, victim, direction) = if advantage >= 0.0 {
        (a, b, normal)
    } else {
        (b, a, -normal)
    };
    if bodies[attacker].down || bodies[victim].down {
        return;
    }
    let speed = advantage.abs() / (body_a.mass + body_b.mass);
    if speed < config.knock_speed {
        return;
    }
    let hit = Knockdown {
        victim,
        attacker,
        direction,
        speed,
    };
    match hits.iter_mut().find(|known| known.victim == victim) {
        Some(known) if known.speed >= speed => {}
        Some(known) => *known = hit,
        None => hits.push(hit),
    }
}

/// Moves two overlapping bodies apart; the lighter one travels further.
fn separate(bodies: &mut [Body], a: usize, b: usize, normal: Vec2) {
    let depth =
        bodies[a].radius + bodies[b].radius - (bodies[b].position - bodies[a].position).length();
    if depth <= 0.0 {
        return;
    }
    let (mass_a, mass_b) = (bodies[a].mass, bodies[b].mass);
    let total = mass_a + mass_b;
    bodies[a].position -= normal * (depth * mass_b / total);
    bodies[b].position += normal * (depth * mass_a / total);
}

/// Keeps a group of zombies from overlapping and knocks over whoever is hit hard enough.
///
/// Call it once per tick after every brain has moved. Positions stay out of
/// walls. Returns how many zombies fell this tick.
pub fn step(
    zombies: &mut [Zombie],
    zombie_config: &ZombieConfig,
    crowd_config: &CrowdConfig,
    arena: &Arena,
) -> usize {
    let mut bodies: Vec<Body> = zombies
        .iter()
        .map(|zombie| Body {
            position: zombie.position,
            velocity: zombie.velocity,
            radius: zombie.radius(zombie_config),
            mass: zombie.mass,
            // A crawler is on the floor for good: nobody trips over it and it trips nobody.
            down: zombie.is_down() || zombie.kind() == Archetype::Crawler,
            feet: zombie.feet,
        })
        .collect();
    let hits = resolve(&mut bodies, crowd_config);
    for (zombie, body) in zombies.iter_mut().zip(&bodies) {
        let h = if zombie.kind() == Archetype::Crawler { 0.6 } else { 1.85 * zombie.size };
        zombie.position = arena.resolve_circle_between(body.position, body.radius, zombie.feet, zombie.feet + h);
        let floor = arena.top_under_circle(zombie.position, body.radius * 0.5, zombie.feet);
        if floor <= zombie.feet + crate::arena::STEP_UP && floor >= zombie.feet - 0.5 {
            zombie.feet = floor;
        }
    }
    for hit in &hits {
        zombies[hit.victim].knock_down(hit.direction, hit.speed);
    }
    hits.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(x: f32, y: f32) -> Body {
        Body {
            position: Vec2::new(x, y),
            velocity: Vec2::new(0.0, 0.0),
            radius: 0.35,
            mass: 1.0,
            down: false,
            feet: 0.0,
        }
    }

    #[test]
    fn overlapping_bodies_end_up_touching_but_not_inside_each_other() {
        let mut bodies = [body(0.0, 0.0), body(0.3, 0.0)];
        resolve(&mut bodies, &CrowdConfig::default());
        let gap = bodies[0].position.distance(bodies[1].position);
        assert!(gap >= 0.7 - 1e-3, "gap {gap}");
    }

    #[test]
    fn bodies_already_apart_are_left_alone() {
        let mut bodies = [body(0.0, 0.0), body(2.0, 0.0)];
        let before = bodies;
        let hits = resolve(&mut bodies, &CrowdConfig::default());
        assert_eq!(bodies, before);
        assert!(hits.is_empty());
    }

    #[test]
    fn a_heavier_body_gives_way_less() {
        let mut bodies = [body(0.0, 0.0), body(0.4, 0.0)];
        bodies[0].mass = 3.0;
        resolve(&mut bodies, &CrowdConfig::default());
        let moved_heavy = bodies[0].position.distance(Vec2::new(0.0, 0.0));
        let moved_light = bodies[1].position.distance(Vec2::new(0.4, 0.0));
        assert!(
            moved_light > moved_heavy * 2.5,
            "{moved_heavy} {moved_light}"
        );
    }

    #[test]
    fn two_bodies_on_the_same_spot_still_separate() {
        let mut bodies = [body(1.0, 1.0), body(1.0, 1.0)];
        resolve(&mut bodies, &CrowdConfig::default());
        assert!(bodies[0].position.distance(bodies[1].position) >= 0.7 - 1e-3);
    }

    #[test]
    fn a_fast_zombie_knocks_over_a_standing_one() {
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0)];
        bodies[0].velocity = Vec2::new(3.0, 0.0);
        let hits = resolve(&mut bodies, &CrowdConfig::default());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].victim, 1);
        assert_eq!(hits[0].attacker, 0);
        assert!(hits[0].direction.x > 0.99);
        assert!((hits[0].speed - 1.5).abs() < 1e-3);
    }

    #[test]
    fn a_slow_bump_does_not_knock_anyone_over() {
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0)];
        bodies[0].velocity = Vec2::new(1.1, 0.0);
        assert!(resolve(&mut bodies, &CrowdConfig::default()).is_empty());
    }

    #[test]
    fn walkers_meeting_head_on_cancel_out() {
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0)];
        bodies[0].velocity = Vec2::new(3.0, 0.0);
        bodies[1].velocity = Vec2::new(-3.0, 0.0);
        assert!(resolve(&mut bodies, &CrowdConfig::default()).is_empty());
    }

    #[test]
    fn a_faster_zombie_overtaking_a_slower_one_knocks_it_down() {
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0)];
        bodies[0].velocity = Vec2::new(3.0, 0.0);
        bodies[1].velocity = Vec2::new(0.8, 0.0);
        let hits = resolve(&mut bodies, &CrowdConfig::default());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].victim, 1);
    }

    #[test]
    fn the_slower_one_wins_when_it_has_the_momentum() {
        // A heavy brute walking into a light sprinter standing still.
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0)];
        bodies[0].mass = 0.5;
        bodies[1].mass = 2.0;
        bodies[1].velocity = Vec2::new(-1.5, 0.0);
        let hits = resolve(&mut bodies, &CrowdConfig::default());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].victim, 0);
        assert!(hits[0].direction.x < -0.99);
    }

    #[test]
    fn a_heavy_target_resists_a_hit_that_would_floor_a_light_one() {
        let mut light = [body(0.0, 0.0), body(0.6, 0.0)];
        light[0].velocity = Vec2::new(2.0, 0.0);
        let mut heavy = light;
        heavy[1].mass = 4.0;
        assert_eq!(resolve(&mut light, &CrowdConfig::default()).len(), 1);
        assert!(resolve(&mut heavy, &CrowdConfig::default()).is_empty());
    }

    #[test]
    fn a_zombie_on_the_floor_neither_falls_again_nor_trips_others() {
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0)];
        bodies[0].velocity = Vec2::new(3.0, 0.0);
        bodies[1].down = true;
        assert!(resolve(&mut bodies, &CrowdConfig::default()).is_empty());
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0)];
        bodies[0].velocity = Vec2::new(3.0, 0.0);
        bodies[0].down = true;
        assert!(resolve(&mut bodies, &CrowdConfig::default()).is_empty());
    }

    #[test]
    fn a_victim_hit_by_two_is_reported_once_by_the_harder_hit() {
        let mut bodies = [body(0.0, 0.0), body(0.6, 0.0), body(1.2, 0.0)];
        bodies[0].velocity = Vec2::new(2.0, 0.0);
        bodies[2].velocity = Vec2::new(-3.0, 0.0);
        let hits = resolve(&mut bodies, &CrowdConfig::default());
        let on_middle: Vec<_> = hits.iter().filter(|hit| hit.victim == 1).collect();
        assert_eq!(on_middle.len(), 1);
        assert_eq!(on_middle[0].attacker, 2);
    }

    #[test]
    fn a_crowd_in_a_pile_spreads_out_without_overlap() {
        let mut bodies: Vec<Body> = (0..12)
            .map(|i| body((i % 4) as f32 * 0.2, (i / 4) as f32 * 0.2))
            .collect();
        let config = CrowdConfig {
            passes: 12,
            ..CrowdConfig::default()
        };
        for _ in 0..20 {
            resolve(&mut bodies, &config);
        }
        for (i, a) in bodies.iter().enumerate() {
            for b in &bodies[i + 1..] {
                assert!(a.position.distance(b.position) > 0.7 - 0.02);
            }
        }
    }

    mod with_zombies {
        use super::*;
        use crate::nav::NavGrid;
        use crate::zombie::{Posture, Stimuli, ZombieState};

        const DT: f32 = 1.0 / 30.0;

        fn room() -> (Arena, NavGrid, ZombieConfig) {
            let arena = Arena::test_room();
            let nav = NavGrid::build(&arena, 0.5, 0.45);
            (arena, nav, ZombieConfig::default())
        }

        fn idle_tick(zombie: &mut Zombie, arena: &Arena, nav: &NavGrid, config: &ZombieConfig) {
            let far = Vec2::new(1000.0, 1000.0);
            zombie.think(
                Stimuli {
                    player: far,
                    noises: &[],
                },
                config,
                arena,
                nav,
                DT,
            );
        }

        #[test]
        fn a_sprinter_runs_a_walker_over_and_the_walker_gets_up_again() {
            let (arena, nav, config) = room();
            let mut crowd = [
                Zombie::new(Vec2::new(-10.0, 5.0), 0.0).with_build(0.7, 1.35, 1.0),
                Zombie::new(Vec2::new(-9.5, 5.0), 0.0),
            ];
            crowd[0].velocity = Vec2::new(4.0, 0.0);
            let fallen = step(&mut crowd, &config, &CrowdConfig::default(), &arena);
            assert_eq!(fallen, 1);
            assert!(crowd[1].is_down());
            assert_eq!(crowd[1].posture(), Posture::Falling);
            assert!(!crowd[0].is_down());

            let mut seen = vec![crowd[1].posture()];
            for _ in 0..300 {
                idle_tick(&mut crowd[1], &arena, &nav, &config);
                if seen.last() != Some(&crowd[1].posture()) {
                    seen.push(crowd[1].posture());
                }
            }
            assert_eq!(
                seen,
                [
                    Posture::Falling,
                    Posture::Down,
                    Posture::GettingUp,
                    Posture::Upright
                ]
            );
        }

        #[test]
        fn a_knocked_down_zombie_slides_the_way_it_was_hit_then_stops() {
            let (arena, nav, config) = room();
            let mut z = Zombie::new(Vec2::new(-10.0, 5.0), 0.0);
            z.knock_down(Vec2::new(1.0, 0.0), 1.5);
            for _ in 0..60 {
                idle_tick(&mut z, &arena, &nav, &config);
            }
            let slid = z.position.x;
            assert!(slid > -10.0 + 0.1 && slid < -10.0 + 1.0, "slid {slid}");
            assert!((z.position.y - 5.0).abs() < 1e-4, "y {}", z.position.y);
            for _ in 0..30 {
                idle_tick(&mut z, &arena, &nav, &config);
            }
            assert!((z.position.x - slid).abs() < 0.05, "still sliding");
        }

        #[test]
        fn a_harder_hit_keeps_a_zombie_down_longer() {
            let time_down = |speed: f32| {
                let (arena, nav, config) = room();
                let mut z = Zombie::new(Vec2::new(-10.0, 5.0), 0.0);
                z.knock_down(Vec2::new(1.0, 0.0), speed);
                let mut ticks = 0;
                while z.is_down() && ticks < 1000 {
                    idle_tick(&mut z, &arena, &nav, &config);
                    ticks += 1;
                }
                ticks
            };
            assert!(time_down(2.5) > time_down(0.7) + 20);
        }

        #[test]
        fn a_zombie_that_is_already_down_cannot_be_knocked_down_again() {
            let mut z = Zombie::new(Vec2::new(-10.0, 5.0), 0.0);
            z.knock_down(Vec2::new(1.0, 0.0), 1.0);
            let before = z.clone();
            z.knock_down(Vec2::new(0.0, 1.0), 3.0);
            assert_eq!(z, before);
        }

        #[test]
        fn a_zombie_that_knew_where_the_player_was_chases_after_getting_up() {
            let (arena, nav, config) = room();
            let player = Vec2::new(-15.0, -8.0);
            let mut z = Zombie::new(Vec2::new(-15.0, -3.0), 0.0);
            for _ in 0..90 {
                z.think(
                    Stimuli {
                        player,
                        noises: &[],
                    },
                    &config,
                    &arena,
                    &nav,
                    DT,
                );
            }
            assert!(matches!(z.state, ZombieState::Chase | ZombieState::Attack));
            z.knock_down(Vec2::new(1.0, 0.0), 1.0);
            while z.is_down() {
                z.think(
                    Stimuli {
                        player,
                        noises: &[],
                    },
                    &config,
                    &arena,
                    &nav,
                    DT,
                );
            }
            assert!(
                matches!(z.state, ZombieState::Chase | ZombieState::Attack),
                "{:?}",
                z.state
            );
        }

        #[test]
        fn a_walking_crowd_never_stands_inside_each_other() {
            let (arena, nav, config) = room();
            let player = Vec2::new(-15.0, -8.0);
            let mut crowd: Vec<Zombie> = (0..6)
                .map(|i| {
                    Zombie::new(
                        Vec2::new(-15.0 + (i % 3) as f32 * 0.3, -2.0 + (i / 3) as f32 * 0.3),
                        0.0,
                    )
                })
                .collect();
            let crowd_config = CrowdConfig {
                passes: 6,
                ..CrowdConfig::default()
            };
            for _ in 0..600 {
                for z in &mut crowd {
                    z.think(
                        Stimuli {
                            player,
                            noises: &[],
                        },
                        &config,
                        &arena,
                        &nav,
                        DT,
                    );
                }
                step(&mut crowd, &config, &crowd_config, &arena);
            }
            let min_gap = config.radius * 2.0 - 0.06;
            for (i, a) in crowd.iter().enumerate() {
                for b in &crowd[i + 1..] {
                    assert!(
                        a.position.distance(b.position) > min_gap,
                        "{:?} {:?}",
                        a.position,
                        b.position
                    );
                }
            }
        }

        #[test]
        fn large_crowd_spatial_hash_resolves_without_overlap() {
            let mut bodies: Vec<Body> = (0..40)
                .map(|i| body((i % 8) as f32 * 0.22, (i / 8) as f32 * 0.22))
                .collect();
            let config = CrowdConfig {
                passes: 12,
                ..CrowdConfig::default()
            };
            for _ in 0..25 {
                resolve(&mut bodies, &config);
            }
            for (i, a) in bodies.iter().enumerate() {
                for b in &bodies[i + 1..] {
                    assert!(a.position.distance(b.position) > 0.7 - 0.03);
                }
            }
        }

        #[test]
        fn chasing_column_fans_out_instead_of_marching_single_file() {
            let arena = Arena::new(30.0, Vec::new());
            let nav = NavGrid::build(&arena, 0.5, 0.45);
            let config = ZombieConfig {
                sight_range: 26.0,
                ..ZombieConfig::default()
            };
            let crowd_config = CrowdConfig::default();
            let player = Vec2::new(0.0, -8.0);
            // Start 8 zombies in a neat single-file parade along x = 0 facing the player.
            let mut crowd: Vec<Zombie> = (0..8)
                .map(|i| {
                    let mut z = Zombie::new(Vec2::new(0.0, 2.0 + i as f32 * 1.1), 0.0);
                    z.awareness = 1.0;
                    z
                })
                .collect();
            let mut max_spread = 0.0_f32;
            for _ in 0..100 {
                let steers = compute_steering(&crowd, &config);
                for (z, steer) in crowd.iter_mut().zip(steers) {
                    z.set_crowd_steering(steer);
                    z.think(
                        Stimuli {
                            player,
                            noises: &[],
                        },
                        &config,
                        &arena,
                        &nav,
                        DT,
                    );
                }
                step(&mut crowd, &config, &crowd_config, &arena);
                let min_x = crowd.iter().map(|z| z.position.x).fold(f32::INFINITY, f32::min);
                let max_x = crowd.iter().map(|z| z.position.x).fold(f32::NEG_INFINITY, f32::max);
                max_spread = max_spread.max(max_x - min_x);
            }
            assert!(
                max_spread > 2.5,
                "single-file column should fan out laterally while chasing, got max_spread={max_spread:.2} m"
            );
        }
    }
}
