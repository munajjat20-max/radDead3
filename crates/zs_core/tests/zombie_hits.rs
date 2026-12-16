//! Bullets against the whole brain: stagger, falls, repeat hits, wounds and death.

use zs_core::hit::{Hit, Zone};
use zs_core::zombie::{KNOCKDOWN_AT, MAX_HEALTH, REEL_AT};
use zs_core::{Arena, NavGrid, Posture, Stimuli, Vec2, Zombie, ZombieConfig, ZombieState};

const DT: f32 = 1.0 / 30.0;

struct Room {
    arena: Arena,
    nav: NavGrid,
    config: ZombieConfig,
}

impl Room {
    fn new() -> Self {
        let arena = Arena::test_room();
        let nav = NavGrid::build(&arena, 0.5, 0.45);
        let mut config = ZombieConfig::default();
        config.roam_speed = 0.0;
        Self { arena, nav, config }
    }

    fn run(&self, zombie: &mut Zombie, player: Vec2, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            zombie.think(Stimuli { player, noises: &[] }, &self.config, &self.arena, &self.nav, DT);
        }
    }
}

fn shot(zone: Zone, damage: f32, impact: f32) -> Hit {
    Hit {
        zone,
        damage,
        impact,
        direction: Vec2::new(0.0, 1.0),
        shooter: Vec2::new(0.0, -8.0),
    }
}

fn zombie() -> Zombie {
    Zombie::new(Vec2::new(0.0, 0.0), 0.0)
}

#[test]
fn a_light_hit_only_flinches_and_a_heavy_one_floors() {
    let mut z = zombie();
    let r = z.take_hit(shot(Zone::Chest, 17.0, 0.6));
    assert!(!r.reeled && !r.knocked_down && !r.killed);
    assert_eq!(z.reactions().len(), 1);
    assert!((z.health - (MAX_HEALTH - 17.0)).abs() < 1e-4);

    let mut z = zombie();
    let r = z.take_hit(shot(Zone::Chest, 38.0, 1.9));
    assert!(r.reeled && !r.knocked_down && z.is_reeling());

    let mut z = zombie();
    let r = z.take_hit(shot(Zone::Chest, 60.0, 5.0));
    assert!(r.knocked_down && z.is_down());
    assert!(5.0 >= KNOCKDOWN_AT && 1.9 >= REEL_AT);
}

#[test]
fn quick_hits_add_up_and_slow_ones_do_not() {
    // Two pistol hits in a row reel it; the same two ten seconds apart do not.
    let mut z = zombie();
    z.take_hit(shot(Zone::Chest, 20.0, 1.0));
    let r = z.take_hit(shot(Zone::Chest, 20.0, 1.0));
    assert!(r.reeled);

    let room = Room::new();
    let mut z = zombie();
    z.take_hit(shot(Zone::Chest, 20.0, 1.0));
    room.run(&mut z, Vec2::new(0.0, -20.0), 10.0);
    assert_eq!(z.stagger(), 0.0);
    let r = z.take_hit(shot(Zone::Chest, 20.0, 1.0));
    assert!(!r.reeled);
}

#[test]
fn a_shotgun_blast_up_close_floors_but_one_pellet_does_not() {
    let mut z = zombie();
    for _ in 0..7 {
        z.take_hit(shot(Zone::Chest, 11.0, 0.5));
    }
    let r = z.take_hit(shot(Zone::Chest, 11.0, 0.5));
    assert!(r.knocked_down, "eight pellets throw it down");
    let mut z = zombie();
    assert!(!z.take_hit(shot(Zone::Chest, 11.0, 0.5)).knocked_down);
}

#[test]
fn a_heavy_zombie_shrugs_off_what_floors_a_light_one() {
    let mut light = zombie().with_build(0.7, 1.0, 1.0);
    let mut heavy = zombie().with_build(1.6, 1.0, 1.0);
    assert!(light.take_hit(shot(Zone::Chest, 30.0, 3.2)).knocked_down);
    assert!(!heavy.take_hit(shot(Zone::Chest, 30.0, 3.2)).knocked_down);
}

#[test]
fn zones_scale_damage() {
    let mut head = zombie();
    let mut arm = zombie();
    head.take_hit(shot(Zone::Head, 30.0, 1.0));
    arm.take_hit(shot(Zone::ArmLeft, 30.0, 1.0));
    assert!((head.health - (MAX_HEALTH - 75.0)).abs() < 1e-3);
    assert!((arm.health - (MAX_HEALTH - 15.0)).abs() < 1e-3);
}

#[test]
fn a_repeat_hit_in_the_same_place_flinches_harder() {
    let mut z = zombie();
    z.take_hit(shot(Zone::Belly, 10.0, 0.4));
    z.take_hit(shot(Zone::Belly, 10.0, 0.4));
    let flinches = z.reactions();
    assert_eq!(flinches[0].repeat, 0);
    assert_eq!(flinches[1].repeat, 1);
    // A different place starts a fresh count.
    z.take_hit(shot(Zone::LegLeft, 10.0, 0.4));
    assert_eq!(z.reactions()[2].repeat, 0);
}

#[test]
fn a_reeling_zombie_stumbles_back_and_cannot_act_then_resumes() {
    let room = Room::new();
    let mut z = zombie();
    let player = Vec2::new(0.0, -6.0);
    z.take_hit(shot(Zone::Chest, 38.0, 1.9));
    assert!(z.is_reeling());
    let start = z.position;
    room.run(&mut z, player, 0.3);
    assert!(z.position.y > start.y + 0.1, "pushed the way the bullet went");
    room.run(&mut z, player, 1.2);
    assert!(!z.is_reeling());
    assert_ne!(z.state, ZombieState::Idle, "it heads for where the shot came from");
}

#[test]
fn a_hit_sends_an_unaware_zombie_toward_the_shooter_confused() {
    let mut z = zombie();
    assert_eq!(z.state, ZombieState::Idle);
    z.take_hit(shot(Zone::ArmRight, 10.0, 0.3));
    assert_eq!(z.state, ZombieState::Investigate);
    assert!(z.is_confused());
    assert_eq!(z.last_known(), Some(Vec2::new(0.0, -8.0)));
}

#[test]
fn a_shot_leg_slows_the_zombie_for_good() {
    let fresh = zombie();
    assert_eq!(fresh.mobility(), 1.0);
    let mut z = zombie();
    z.take_hit(shot(Zone::LegRight, 300.0, 0.1)); // 180 damage to the leg
    assert!(!z.is_dead() && z.mobility() < 0.7, "{}", z.mobility());
}

#[test]
fn death_is_permanent() {
    let room = Room::new();
    let mut z = zombie();
    let r = z.take_hit(shot(Zone::Head, 160.0, 5.0));
    assert!(r.killed && z.is_dead() && z.is_down());
    assert_eq!(z.health, 0.0);
    room.run(&mut z, Vec2::new(0.0, -6.0), 20.0);
    assert_eq!(z.posture(), Posture::Down);
    assert!(z.is_dead());
    // More bullets do nothing.
    let r = z.take_hit(shot(Zone::Chest, 50.0, 2.0));
    assert_eq!(r.damage, 0.0);
}

#[test]
fn a_shot_zombie_that_dies_while_getting_up_lies_back_down() {
    let room = Room::new();
    let mut z = zombie();
    z.take_hit(shot(Zone::Chest, 60.0, 5.0));
    room.run(&mut z, Vec2::new(0.0, -6.0), 3.0);
    assert!(z.is_down());
    let r = z.take_hit(shot(Zone::Head, 100.0, 2.0));
    assert!(r.killed);
    room.run(&mut z, Vec2::new(0.0, -6.0), 10.0);
    assert!(z.is_down() && z.is_dead());
}

#[test]
fn flinches_fade_out_by_themselves() {
    let room = Room::new();
    let mut z = zombie();
    z.take_hit(shot(Zone::Chest, 10.0, 0.4));
    assert!(!z.reactions().is_empty());
    room.run(&mut z, Vec2::new(0.0, -20.0), 2.0);
    assert!(z.reactions().is_empty());
}

#[test]
fn hits_flinch_in_different_ways() {
    let mut z = zombie();
    let mut styles = std::collections::HashSet::new();
    let mut twists = Vec::new();
    for _ in 0..40 {
        // A tough zombie, so it lives through the lot.
        z.health = MAX_HEALTH;
        z.take_hit(shot(Zone::Chest, 1.0, 0.1));
        let last = *z.reactions().last().unwrap();
        styles.insert(last.style);
        twists.push(last.twist);
    }
    assert_eq!(styles.len(), 4, "{styles:?}");
    assert!(twists.iter().any(|t| *t > 0.3) && twists.iter().any(|t| *t < -0.3));
}
