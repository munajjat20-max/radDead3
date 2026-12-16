//! A zombie shot from afar is confused, not aggroed; others follow it; a flash within 15 m turns it.

use zs_core::hit::{Hit, Zone};
use zs_core::{Arena, NavGrid, Stimuli, Vec2, Zombie, ZombieConfig, ZombieState};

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

fn shot_from(shooter: Vec2) -> Hit {
    Hit {
        zone: Zone::Chest,
        damage: 20.0,
        impact: 0.4,
        direction: Vec2::new(0.0, 1.0),
        shooter,
    }
}

// The shooter stands 30 m south; the zombie faces north, away from them.
fn setup() -> (Room, Zombie, Vec2) {
    let room = Room::new();
    let zombie = Zombie::new(Vec2::new(12.0, -15.0), std::f32::consts::PI);
    (room, zombie, Vec2::new(12.0, 15.0))
}

#[test]
fn a_zombie_shot_from_afar_is_confused_and_not_chasing() {
    let (room, mut zombie, shooter) = setup();
    zombie.take_hit(shot_from(shooter));
    assert!(zombie.is_confused());
    assert_eq!(zombie.state, ZombieState::Investigate);
    room.run(&mut zombie, shooter, 2.0);
    assert_ne!(zombie.state, ZombieState::Chase);
}

#[test]
fn it_walks_toward_the_shot_but_only_part_of_the_way() {
    let (room, mut zombie, shooter) = setup();
    let start = zombie.position;
    zombie.take_hit(shot_from(shooter));
    room.run(&mut zombie, shooter, 40.0);
    assert!(zombie.position.y > start.y + 2.0, "it should have moved south toward the shot");
    assert!(zombie.position.distance(shooter) > 5.0, "it does not walk all the way to the shooter");
}

#[test]
fn a_muzzle_flash_within_fifteen_metres_sets_a_confused_zombie_after_the_player() {
    let room = Room::new();
    let mut zombie = Zombie::new(Vec2::new(12.0, 0.0), 0.0);
    // Facing north (-z) with the player 10 m north.
    let player = Vec2::new(12.0, -10.0);
    zombie.take_hit(shot_from(Vec2::new(12.0, 18.0)));
    assert!(zombie.see_muzzle_flash(player, &room.config, &room.arena));
    assert_eq!(zombie.state, ZombieState::Chase);
}

#[test]
fn a_flash_beyond_fifteen_metres_or_behind_it_is_not_noticed() {
    let room = Room::new();
    let mut far = Zombie::new(Vec2::new(12.0, 0.0), 0.0);
    far.take_hit(shot_from(Vec2::new(12.0, 18.0)));
    assert!(!far.see_muzzle_flash(Vec2::new(12.0, -17.0), &room.config, &room.arena));

    let mut behind = Zombie::new(Vec2::new(12.0, 0.0), 0.0);
    behind.take_hit(shot_from(Vec2::new(12.0, 18.0)));
    assert!(!behind.see_muzzle_flash(Vec2::new(12.0, 10.0), &room.config, &room.arena));
}

#[test]
fn a_calm_zombie_does_not_react_to_a_flash() {
    let room = Room::new();
    let mut zombie = Zombie::new(Vec2::new(12.0, 0.0), 0.0);
    assert!(!zombie.see_muzzle_flash(Vec2::new(12.0, -5.0), &room.config, &room.arena));
    assert_eq!(zombie.state, ZombieState::Idle);
}

#[test]
fn a_follower_walks_to_the_leader_and_stays_unaggroed() {
    let room = Room::new();
    let mut follower = Zombie::new(Vec2::new(12.0, -10.0), 0.0);
    let leader = Vec2::new(12.0, -2.0);
    let player = Vec2::new(12.0, 18.0);
    for _ in 0..(30.0 / DT) as usize {
        follower.follow(leader);
        follower.think(Stimuli { player, noises: &[] }, &room.config, &room.arena, &room.nav, DT);
    }
    assert!(follower.position.distance(leader) < 4.0);
    assert_ne!(follower.state, ZombieState::Chase);
    assert!(follower.is_confused());
}

#[test]
fn confusion_wears_off() {
    let (room, mut zombie, shooter) = setup();
    zombie.take_hit(shot_from(shooter));
    room.run(&mut zombie, shooter, 20.0);
    assert!(!zombie.is_confused());
}

#[test]
fn a_zombie_already_chasing_stays_on_the_player() {
    let (room, mut zombie, shooter) = setup();
    zombie.take_hit(shot_from(shooter));
    zombie.see_muzzle_flash(Vec2::new(12.0, -12.0), &room.config, &room.arena);
    let mut chaser = Zombie::new(Vec2::new(12.0, 0.0), 0.0);
    chaser.take_hit(shot_from(Vec2::new(12.0, 10.0)));
    chaser.see_muzzle_flash(Vec2::new(12.0, -5.0), &room.config, &room.arena);
    assert_eq!(chaser.state, ZombieState::Chase);
    chaser.follow(Vec2::new(0.0, 0.0));
    assert_eq!(chaser.state, ZombieState::Chase);
}
