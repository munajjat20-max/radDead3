//! Whole-brain scenarios in the grey test room, driven only through the public API.

use zs_core::{Arena, NavGrid, Noise, Stimuli, Vec2, Zombie, ZombieConfig, ZombieState};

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
        Self {
            arena,
            nav,
            config: ZombieConfig::default(),
        }
    }

    fn tick(&self, zombie: &mut Zombie, player: Vec2, noises: &[Noise]) {
        zombie.think(
            Stimuli { player, noises },
            &self.config,
            &self.arena,
            &self.nav,
            DT,
        );
        let at = zombie.position;
        assert!(
            self.arena.is_walkable(at, self.config.radius - 0.01),
            "zombie stuck in geometry at {at:?}"
        );
    }

    fn run(&self, zombie: &mut Zombie, player: Vec2, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            self.tick(zombie, player, &[]);
        }
    }
}

#[test]
fn an_unaware_zombie_ignores_a_silent_player_behind_it() {
    // Roaming turns the zombie about, so hold it still to test what it senses.
    let mut room = Room::new();
    room.config.roam_speed = 0.0;
    let mut zombie = Zombie::new(Vec2::new(0.0, 16.0), 0.0);
    room.run(&mut zombie, Vec2::new(0.0, 19.0), 10.0);
    assert_eq!(zombie.state, ZombieState::Idle);
    assert!(zombie.awareness < 1e-3);
}

#[test]
fn footsteps_behind_it_wake_a_zombie_without_it_seeing_anything() {
    let room = Room::new();
    let mut zombie = Zombie::new(Vec2::new(0.0, 16.0), 0.0);
    let player = Vec2::new(0.0, 19.0);
    let footstep = Noise {
        position: player,
        radius: 16.0,
    };
    for _ in 0..6 {
        room.tick(&mut zombie, player, &[footstep]);
    }
    assert_ne!(
        zombie.state,
        ZombieState::Idle,
        "awareness {}",
        zombie.awareness
    );
    assert!(zombie.last_known().is_some());
}

#[test]
fn a_zombie_that_sees_the_player_chases_and_attacks() {
    let room = Room::new();
    let mut zombie = Zombie::new(Vec2::new(0.0, 16.0), 0.0);
    let player = Vec2::new(0.0, 8.0);
    let mut seen = Vec::new();
    for _ in 0..(6.0 / DT) as usize {
        room.tick(&mut zombie, player, &[]);
        if seen.last() != Some(&zombie.state) {
            seen.push(zombie.state);
        }
    }
    assert!(seen.contains(&ZombieState::Chase), "states: {seen:?}");
    assert_eq!(zombie.state, ZombieState::Attack, "states: {seen:?}");
    assert!(zombie.position.distance(player) <= room.config.attack_range + 0.1);
}

#[test]
fn a_noise_behind_the_wall_sends_the_zombie_around_it_then_it_gives_up() {
    let room = Room::new();
    let mut zombie = Zombie::new(Vec2::new(-10.0, -5.0), 0.0);
    let player = Vec2::new(-10.0, 3.0);
    let footstep = Noise {
        position: player,
        radius: 16.0,
    };

    let mut states = Vec::new();
    let mut closest = f32::MAX;
    let mut furthest_east = f32::MIN;
    let mut record = |zombie: &Zombie| {
        if states.last() != Some(&zombie.state) {
            states.push(zombie.state);
        }
        closest = closest.min(zombie.position.distance(player));
        furthest_east = furthest_east.max(zombie.position.x);
    };

    for step in 0..(6.0 / DT) as usize {
        let noises = if step % 20 == 0 {
            vec![footstep]
        } else {
            vec![]
        };
        room.tick(&mut zombie, player, &noises);
        record(&zombie);
    }
    // The player slips away to the far corner, so the zombie only has the noise to go on.
    let far_away = Vec2::new(18.0, 18.0);
    for _ in 0..(90.0 / DT) as usize {
        room.tick(&mut zombie, far_away, &[]);
        record(&zombie);
    }

    assert!(
        states.contains(&ZombieState::Investigate),
        "states: {states:?}"
    );
    assert!(
        furthest_east > 4.0,
        "never went round the wall end, east-most x was {furthest_east}"
    );
    assert!(
        closest < 1.5,
        "never reached the noise, closest was {closest}"
    );
    assert!(states.contains(&ZombieState::Search), "states: {states:?}");
    assert_eq!(zombie.state, ZombieState::Idle, "states: {states:?}");
}

#[test]
fn losing_sight_of_the_player_ends_in_a_search_at_the_last_known_spot() {
    let room = Room::new();
    let mut zombie = Zombie::new(Vec2::new(0.0, 16.0), 0.0);
    room.run(&mut zombie, Vec2::new(0.0, 8.0), 1.5);
    assert_eq!(zombie.state, ZombieState::Chase);
    let last_seen = zombie.last_known().expect("saw the player");

    // The player vanishes behind the divider wall.
    let hidden = Vec2::new(-10.0, -6.0);
    let mut states = vec![zombie.state];
    for _ in 0..(40.0 / DT) as usize {
        room.tick(&mut zombie, hidden, &[]);
        if states.last() != Some(&zombie.state) {
            states.push(zombie.state);
        }
    }
    assert!(states.contains(&ZombieState::Search), "states: {states:?}");
    assert_eq!(zombie.state, ZombieState::Idle, "states: {states:?}");
    assert!(zombie.position.distance(last_seen) < 12.0);
}

#[test]
fn the_brain_is_deterministic() {
    let room = Room::new();
    let player = Vec2::new(-10.0, 3.0);
    let footstep = Noise {
        position: player,
        radius: 16.0,
    };
    let run = || {
        let mut zombie = Zombie::new(Vec2::new(-10.0, -5.0), 0.0);
        for step in 0..600 {
            let noises = if step % 20 == 0 {
                vec![footstep]
            } else {
                vec![]
            };
            room.tick(&mut zombie, player, &noises);
        }
        zombie
    };
    assert_eq!(run(), run());
}

#[test]
fn an_idle_zombie_roams_near_home_standing_still_between_walks() {
    let room = Room::new();
    let home = Vec2::new(0.0, 16.0);
    let mut zombie = Zombie::new(home, 0.0);
    let far_away = Vec2::new(-500.0, -500.0);
    let (mut walking, mut standing, mut farthest) = (0, 0, 0.0_f32);
    for _ in 0..(180.0 / DT) as usize {
        room.tick(&mut zombie, far_away, &[]);
        assert_eq!(zombie.state, ZombieState::Idle);
        farthest = farthest.max(zombie.position.distance(home));
        if zombie.velocity.length() > 0.1 {
            walking += 1;
        } else {
            standing += 1;
        }
    }
    assert!(farthest > 1.0, "never left its spot: {farthest}");
    assert!(
        farthest <= room.config.roam_radius + 1.0,
        "wandered {farthest} m from home"
    );
    assert!(walking > 30, "hardly ever walked: {walking}");
    assert!(standing > walking, "never stood still: {standing} vs {walking}");
}

#[test]
fn roaming_never_beats_a_walking_pace() {
    let room = Room::new();
    let mut zombie = Zombie::new(Vec2::new(0.0, 16.0), 0.0);
    let far_away = Vec2::new(-500.0, -500.0);
    let mut fastest = 0.0_f32;
    for _ in 0..(60.0 / DT) as usize {
        room.tick(&mut zombie, far_away, &[]);
        fastest = fastest.max(zombie.velocity.length());
    }
    assert!(fastest <= room.config.roam_speed + 0.05, "roamed at {fastest} m/s");
}

/// A zombie of every kind walks up to a player who just stands there: each must land its blows, as
/// often as when a blow counted whether or not the hand got there.
#[test]
fn nobody_is_safe_by_standing_still() {
    use zs_core::attack::{Blows, swing_at, swing_damage};
    use zs_core::{Archetype, Rng, Variant};
    let mut room = Room::new();
    // As the game has it (`zs_game/src/lib.rs`).
    room.config.chase_speed = 1.38;
    let player = Vec2::new(0.0, 8.0);
    let mut rng = Rng::new(77);
    // A crawler grabs at the legs instead (`crawl.rs`).
    for kind in Archetype::ALL.into_iter().filter(|&kind| kind != Archetype::Crawler) {
        let (mut dealt, mut due, mut seconds, mut slowest) = (0.0, 0.0, 0.0, 0.0_f32);
        for _ in 0..30 {
            let variant = Variant::roll(kind, &mut rng);
            let mut zombie = Zombie::new(Vec2::new(0.0, 12.0), 0.0).with_build(variant.mass, variant.speed, variant.scale);
            zombie.awareness = 1.0;
            let mut blows = Blows::default();
            let (mut fighting, mut first) = (0.0, None);
            for _ in 0..(40.0 / DT) as usize {
                room.tick(&mut zombie, player, &[]);
                if zombie.state != ZombieState::Attack {
                    continue;
                }
                fighting += DT;
                if blows.land(&variant, zombie.state_time(), zombie.position.distance(player)) {
                    dealt += swing_damage(&variant);
                    first.get_or_insert(fighting);
                }
            }
            let (swings, _) = swing_at(&variant, zombie.state_time());
            due += swings as f32 * swing_damage(&variant);
            seconds += fighting;
            slowest = slowest.max(first.expect("it never lands a blow"));
        }
        println!("{kind:?}: {:.2} health a second, {:.2} if every swing counted; first blow within {slowest:.2} s", dealt / seconds, due / seconds);
        assert!((dealt / due - 1.0).abs() < 0.1, "{kind:?} deals {dealt}, not {due}");
        assert!(slowest < 3.0, "{kind:?} takes {slowest} s to land one");
    }
}

/// The routes keep a zombie out of deep water, and so must the step into its blow.
#[test]
fn a_zombie_on_the_bank_does_not_step_in_after_a_swimmer() {
    // Land falls evenly from 2 m up in the west to 2 m under in the east.
    const SIDE: usize = 41;
    let bytes: Vec<u8> = (0..SIDE * SIDE).flat_map(|i| (2.0 - (i % SIDE) as f32 * 0.1_f32).to_le_bytes()).collect();
    let field = zs_core::WaterField::from_f32_le(&bytes, 40.0, 0.0).expect("square");
    let arena = Arena::new(20.0, Vec::new()).with_ground(field, Vec2::new(20.0, 20.0));
    let config = ZombieConfig::default();
    let nav = NavGrid::build(&arena, 0.5, 0.45);
    let depth = |at: Vec2| arena.water_depth(at, arena.floor_at(at));
    let mut zombie = Zombie::new(Vec2::new(8.6, 0.0), -std::f32::consts::FRAC_PI_2);
    zombie.state = ZombieState::Attack;
    assert!(depth(zombie.position) < 0.9);
    let swimmer = Vec2::new(10.35, 0.0);
    for _ in 0..240 {
        zombie.think(zs_core::Stimuli { player: swimmer, noises: &[] }, &config, &arena, &nav, DT);
    }
    assert!(depth(zombie.position) <= 0.9, "{} m deep", depth(zombie.position));
}
