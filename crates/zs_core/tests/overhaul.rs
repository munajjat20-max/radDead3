use zs_core::dismember::{self, BLEED_OUT_SECONDS, HAND_LIMIT, THIGH_LIMIT};
use zs_core::population::{KILL_MEMORY_SECONDS, KillMemory, can_spawn_fair};
use zs_core::{
    Arena, BodyPart, Director, Hit, HitSprings, Limb, Limbs, LossCase, Phase, Ragdoll, Vec2,
    Zombie, ZombieConfig,
};

#[test]
fn task4_hit_springs_move_struck_bone_most_and_stay_within_limits() {
    for part in BodyPart::ALL {
        let mut springs = HitSprings::default();
        springs.impulse(part, 0.0, Vec2::new(0.0, 1.0), 1.0);
        springs.tick(1.0 / 60.0);
        let mag = |b: usize| {
            let v = springs.offset(b);
            (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
        };
        let struck = mag(part.bone_index());
        assert!(struck > 0.01, "{part:?} barely moved: {struck}");
        for b in 0..20 {
            if b != part.bone_index() {
                assert!(struck >= mag(b) - 1e-5, "{part:?}: bone {b} moved more than struck bone");
            }
        }
        if matches!(part, BodyPart::Hand(_)) {
            assert!(mag(3) < 2.0_f32.to_radians(), "hand hit turned chest too far: {}", mag(3).to_degrees());
        }
    }
    let mut s = HitSprings::default();
    for _ in 0..10 {
        s.impulse(BodyPart::Head, 0.0, Vec2::new(0.0, 1.0), 2.5);
        s.tick(0.02);
    }
    assert!(s.offset(BodyPart::Head.bone_index()).iter().all(|a| a.abs() <= 0.851));
}

#[test]
fn task5_ragdoll_settles_above_floor() {
    let mut rag = Ragdoll::new(1.0, [0.0, 1.0], 2.0, 7);
    for _ in 0..240 {
        rag.step_on(1.0 / 60.0, &|_, _| 0.0);
    }
    assert!(rag.is_still(), "ragdoll did not sleep within 4 s");
    for i in 0..15 {
        assert!(rag.point(i)[1] >= 0.0, "point {i} under floor: {:?}", rag.point(i));
    }
}

#[test]
fn task6_all_4096_limb_combinations_and_bleed_out() {
    for mask in 0u16..4096 {
        let l = Limbs::from_mask(mask);
        let _ = l.loss_case();
        let _ = l.speed_scale();
        let _ = l.reach_scale();
        let _ = l.crawls();
    }
    let mut z = Zombie::new(Vec2::ZERO, 0.0);
    z.health = 500.0;
    let hit = |zone, dmg| Hit { zone, damage: dmg, impact: 1.0, direction: Vec2::new(0.0, 1.0), shooter: Vec2::new(0.0, -5.0) };
    let r = z.take_part_hit(hit(BodyPart::Hand(Limb::Left).zone(), HAND_LIMIT * 2.0), BodyPart::Hand(Limb::Left));
    assert!(!r.killed && z.limbs().loss_case() == LossCase::Hand, "case={:?}", z.limbs().loss_case());
    z.take_part_hit(hit(BodyPart::Thigh(Limb::Left).zone(), THIGH_LIMIT * 2.0), BodyPart::Thigh(Limb::Left));
    assert!(z.limbs().crawls() && z.mobility() < 0.6);
    assert!(z.attack_range(&ZombieConfig::in_game()) < ZombieConfig::in_game().attack_range);
    let mut all = Limbs::default();
    for p in [BodyPart::Thigh(Limb::Left), BodyPart::Thigh(Limb::Right), BodyPart::UpperArm(Limb::Left), BodyPart::UpperArm(Limb::Right)] {
        all.sever(p);
    }
    assert_eq!(all.loss_case(), LossCase::AllGone);
    assert!(!all.tick_bleed(BLEED_OUT_SECONDS - 1.0));
    assert!(all.tick_bleed(2.0));
    assert!(dismember::threshold(BodyPart::Head).is_none());
}

#[test]
fn task8_director_phases_and_fair_spawning() {
    let mut dir = Director::default();
    let mut seen = [false; 4];
    for i in 0..800 {
        let fighting = i < 120;
        dir.tick(0.25, fighting);
        let idx = match dir.phase() {
            Phase::BuildUp => 0,
            Phase::Peak => 1,
            Phase::Fade => 2,
            Phase::Relax => 3,
        };
        seen[idx] = true;
    }
    assert!(seen.iter().all(|&s| s), "director missed a phase: {seen:?}");

    let arena = Arena::new(100.0, vec![]);
    let mut kills = KillMemory::default();
    kills.record(Vec2::new(40.0, 0.0), 0.0);
    let safe = [Vec2::new(-40.0, 0.0)];
    assert!(!can_spawn_fair(Vec2::new(10.0, 0.0), 0.0, Vec2::ZERO, 0.0, 0.0, 1.0, &arena, &kills, &safe, 10.0), "too close");
    assert!(!can_spawn_fair(Vec2::new(0.0, -30.0), 0.0, Vec2::ZERO, 0.0, 0.0, 1.0, &arena, &kills, &safe, 10.0), "in view");
    assert!(!can_spawn_fair(Vec2::new(42.0, 0.0), 0.0, Vec2::ZERO, 0.0, 0.0, 1.0, &arena, &kills, &safe, 10.0), "recent kill");
    assert!(!can_spawn_fair(Vec2::new(-42.0, 0.0), 0.0, Vec2::ZERO, 0.0, 0.0, 1.0, &arena, &kills, &safe, 10.0), "safe spot");
    assert!(can_spawn_fair(Vec2::new(0.0, 35.0), 0.0, Vec2::ZERO, 0.0, 0.0, 1.0, &arena, &kills, &safe, KILL_MEMORY_SECONDS + 1.0), "fair behind player");
}
