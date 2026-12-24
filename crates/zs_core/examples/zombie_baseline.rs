//! Prints how zombies stand, chase, crowd and fall, as tables to compare before and after a change:
//! `cargo run -p zs_core --example zombie_baseline`
use zs_core::zombie_pose::*;
use zs_core::*;
use zs_core::math3::Vec3;
use zs_core::math::{forward, wrap_angle, yaw_toward};
const DT: f32 = 1.0 / 60.0;
fn seg(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    let mut best = f32::MAX;
    for i in 0..=12 { for k in 0..=12 {
        let p = a.lerp(b, i as f32 / 12.0); let q = c.lerp(d, k as f32 / 12.0);
        best = best.min((p - q).length());
    } }
    best
}
fn main() {
    let config = ZombieConfig::in_game();
    let flat = |_: Vec2| 0.0;
    println!("== posture: forward lean hips to head, degrees (mean / share over 25)");
    for kind in Archetype::ALL {
        if kind == Archetype::Crawler { continue; }
        let mut rng = Rng::new(3);
        let mut row = vec![];
        for (state, speed) in [(ZombieState::Idle, 0.0), (ZombieState::Investigate, config.walk_speed), (ZombieState::Chase, config.chase_speed)] {
            let (mut sum, mut over, mut n) = (0.0, 0, 0);
            for _ in 0..100 {
                let v = Variant::roll(kind, &mut rng);
                let mut z = Zombie::of(&v, Vec2::new(0.0, 0.0), 0.0);
                z.state = state;
                let mut f = Figure::new(&v, 0.0);
                for i in 0..90 {
                    z.velocity = forward(0.0) * (speed * v.speed);
                    z.position = z.position + z.velocity * DT;
                    f.update(&Doing::from(&z), &v, &flat, false, DT);
                    if i > 60 && i % 10 == 0 {
                        let g = f.shape().unwrap().globals();
                        let d = g[HEAD].position - g[HIPS].position;
                        let a = d.z.atan2(d.y).to_degrees();
                        sum += a; n += 1; if a > 25.0 { over += 1; }
                    }
                }
            }
            row.push(format!("{:?} {:.0} ({:.0}%)", state, sum / n as f32, 100.0 * over as f32 / n as f32));
        }
        println!("{kind:?}: {}", row.join("  "));
    }
    println!("== chase, open ground, clear line, starting well inside its sight. Share of frames over 10 degrees off");
    println!("   aim: way it moves against way to the player. slide: way it moves against way it faces. turned: seconds until it first faced the player.");
    let arena = Arena::new(60.0, vec![]);
    let nav = NavGrid::build(&arena, 0.5, 0.45);
    let here = Vec2::new(0.0, 0.0);
    for kind in Archetype::ALL {
        for (label, back) in [("front", 0.0_f32), ("side", 1.571), ("behind", 3.1416)] {
            for (how, strafe) in [("still", 0.0_f32), ("strafing", 2.2)] {
                let (mut n, mut aim, mut slide, mut slide_first, mut first, mut lost, mut turned) = (0, 0, 0, 0, 0, 0, 0.0);
                for seed in 0..10 {
                    let v = Variant::roll(kind, &mut Rng::new(seed));
                    let mut z = Zombie::of(&v, here, back);
                    let mut player = Vec2::new(0.0, -(config.sight_range * kind.sight()).min(14.0) * 0.85);
                    z.awareness = 1.0;
                    z.answer_scream(player);
                    z.state = ZombieState::Chase;
                    let mut facing = false;
                    for i in 0..360 {
                        player.x += strafe * DT * if (i / 90) % 2 == 0 { 1.0 } else { -1.0 };
                        z.think(Stimuli { player, noises: &[] }, &config, &arena, &nav, DT);
                        if z.state == ZombieState::Attack || z.position.distance(player) < 1.5 {
                            break;
                        }
                        if z.state != ZombieState::Chase {
                            lost += 1;
                            continue;
                        }
                        let want = yaw_toward(z.position, player);
                        facing |= wrap_angle(want - z.yaw).abs() < 0.17;
                        turned += if facing { 0.0 } else { DT };
                        if z.velocity.length() < 0.1 {
                            continue;
                        }
                        let go = yaw_toward(here, z.velocity);
                        let slid = u32::from(wrap_angle(go - z.yaw).abs() > 0.1745);
                        if facing {
                            n += 1;
                            aim += u32::from(wrap_angle(go - want).abs() > 0.1745);
                            slide += slid;
                        } else {
                            first += 1;
                            slide_first += slid;
                        }
                    }
                }
                let share = |a: u32, b: u32| 100.0 * a as f32 / b.max(1) as f32;
                println!(
                    "{kind:?} {label} {how}: aim {:.0}%  slide {:.0}%  | first turn: turned {:.2} s, slide {:.0}%  | frames {n}, not chasing {lost}",
                    share(aim, n), share(slide, n), turned / 10.0, share(slide_first, first)
                );
            }
        }
    }
    println!("== group of 10 chasing");
    let mut zs: Vec<Zombie> = (0..10).map(|i| { let v = Variant::roll(Archetype::Walker, &mut Rng::new(i)); let mut z = Zombie::of(&v, Vec2::new(i as f32 * 0.9 - 4.5, (i % 3) as f32), 0.0); z.awareness = 1.0; z.answer_scream(Vec2::new(0.0, -20.0)); z.state = ZombieState::Chase; z }).collect();
    let player = Vec2::new(0.0, -20.0);
    let mut downs = 0;
    for _ in 0..1200 {
        for z in &mut zs { z.think(Stimuli { player, noises: &[] }, &config, &arena, &nav, DT); }
        downs += crowd::step(&mut zs, &config, &CrowdConfig::in_game(), &arena);
    }
    let mut angles: Vec<f32> = zs.iter().map(|z| yaw_toward(player, z.position).to_degrees()).collect();
    angles.sort_by(f32::total_cmp);
    println!("after 20 s: knockdowns {downs}, distances {:?}, bearings {:?}", zs.iter().map(|z| (z.position.distance(player) * 10.0).round() / 10.0).collect::<Vec<_>>(), angles.iter().map(|a| a.round()).collect::<Vec<_>>());
    println!("== ragdoll: 100 falls a kind, overlaps between parts that are not joined, after 5 s (rough tube shapes, no hands or feet)");
    let parts: [(&str, usize, usize, f32); 11] = [("torso", 1, 4, 0.13), ("head", 5, 5, 0.10), ("larm", 7, 8, 0.045), ("lfore", 8, 9, 0.04), ("rarm", 11, 12, 0.045), ("rfore", 12, 13, 0.04), ("lthigh", 14, 15, 0.07), ("lcalf", 15, 16, 0.05), ("rthigh", 17, 18, 0.07), ("rcalf", 18, 19, 0.05), ("hips", 0, 1, 0.12)];
    let joined = |a: &str, b: &str| matches!((a, b), ("torso", "head") | ("torso", "larm") | ("torso", "rarm") | ("larm", "lfore") | ("rarm", "rfore") | ("lthigh", "lcalf") | ("rthigh", "rcalf") | ("torso", "hips") | ("lthigh", "hips") | ("rthigh", "hips") | ("lthigh", "rthigh") | ("torso", "lthigh") | ("torso", "rthigh"));
    for kind in Archetype::ALL {
        if kind == Archetype::Crawler || kind == Archetype::Bloater { continue; }
        let (mut bodies, mut deep, mut worst, mut under, mut moving, mut counts) = (0, 0.0_f32, String::new(), 0, 0, std::collections::BTreeMap::new());
        for n in 0..100u32 {
            let mut rng = Rng::new(n + 77);
            let v = Variant::roll(kind, &mut rng);
            let mut z = Zombie::of(&v, Vec2::new(0.0, 0.0), 0.0);
            let running = n % 2 == 0;
            z.state = if running { ZombieState::Chase } else { ZombieState::Idle };
            let mut f = Figure::new(&v, 0.0);
            for _ in 0..(40 + n % 30) { z.velocity = forward(0.0) * if running { config.chase_speed } else { 0.0 }; f.update(&Doing::from(&z), &v, &flat, true, DT); }
            let a = n as f32 * 0.63;
            z.health = 1.0;
            z.take_hit(Hit { zone: Zone::ALL[n as usize % 7], damage: 50.0, impact: 1.0 + (n / 7 % 7) as f32, direction: Vec2::new(a.cos(), a.sin()), shooter: Vec2::new(0.0, -5.0) });
            for _ in 0..300 { z.think(Stimuli { player: Vec2::new(50.0, 50.0), noises: &[] }, &config, &arena, &nav, DT); f.update(&Doing::from(&z), &v, &flat, true, DT); }
            let g = f.shape().unwrap().globals();
            let at = |b: usize| g[b].position;
            let mut any = false;
            for i in 0..parts.len() { for k in i + 1..parts.len() {
                let (p, q) = (parts[i], parts[k]);
                if joined(p.0, q.0) || joined(q.0, p.0) { continue; }
                let d = p.3 + q.3 - seg(at(p.1), at(p.2), at(q.1), at(q.2));
                if d > 0.02 { any = true; *counts.entry(format!("{}-{}", p.0, q.0)).or_insert(0) += 1; if d > deep { deep = d; worst = format!("{}-{}", p.0, q.0); } }
            } }
            bodies += usize::from(any);
            if g.iter().any(|b| b.position.y < 0.0) { under += 1; }
            if !f.fallen().is_some_and(|r| r.is_still()) { moving += 1; }
        }
        let mut c: Vec<_> = counts.into_iter().collect(); c.sort_by_key(|x| -x.1); c.truncate(4);
        println!("{kind:?}: bodies with an overlap over 2 cm {bodies}/100, deepest {:.0} cm {worst}, bone under floor {under}, still moving after 5 s {moving}, most common {c:?}", deep * 100.0);
    }
}
