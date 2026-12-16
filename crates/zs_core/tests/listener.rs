//! The Listener hears from afar and barely sees; a walker is the other way round.

use zs_core::{Arena, NavGrid, Noise, Stimuli, Vec2, Zombie, ZombieConfig, ZombieState};

fn run(zombie: &mut Zombie, noises: &[Noise], player: Vec2, seconds: f32) {
    let arena = Arena::test_room();
    let nav = NavGrid::build(&arena, 0.5, 0.45);
    let config = ZombieConfig::default();
    let mut left = seconds;
    while left > 0.0 {
        zombie.think(Stimuli { player, noises }, &config, &arena, &nav, 1.0 / 60.0);
        left -= 1.0 / 60.0;
    }
}

#[test]
fn a_noise_beyond_a_walkers_earshot_still_reaches_a_listener() {
    let noises = [Noise { position: Vec2::new(0.0, 0.0), radius: 14.0 }];
    let far = Vec2::new(19.0, 19.0);
    let mut walker = Zombie::new(Vec2::new(0.0, 16.0), 0.0);
    let mut listener = Zombie::new(Vec2::new(0.0, 16.0), 0.0).with_senses(1.7, 0.45);
    run(&mut walker, &noises, far, 0.1);
    run(&mut listener, &noises, far, 0.1);
    assert_eq!(walker.awareness, 0.0, "a walker 16 m from a 14 m noise hears nothing");
    assert!(listener.awareness > 0.0, "a listener hears it");
}

#[test]
fn a_listener_does_not_see_a_player_a_walker_would() {
    let player = Vec2::new(0.0, 5.0);
    // 10 m ahead (yaw 0 faces -y). A walker sees 18 m; a listener only 8 m.
    let mut walker = Zombie::new(Vec2::new(0.0, 15.0), 0.0);
    let mut listener = Zombie::new(Vec2::new(0.0, 15.0), 0.0).with_senses(1.7, 0.45);
    run(&mut walker, &[], player, 1.0);
    run(&mut listener, &[], player, 1.0);
    assert!(walker.state != ZombieState::Idle, "the walker saw the player");
    assert_eq!(listener.state, ZombieState::Idle, "the listener did not");
}

#[test]
fn a_thrown_noise_lures_an_unaware_zombie_but_not_a_hunting_one() {
    use zs_core::{Arena as A, ZombieConfig as C};
    let arena = A::test_room();
    let config = C::default();
    let noise = Noise { position: Vec2::new(0.0, 5.0), radius: 20.0 };
    let mut idle = Zombie::new(Vec2::new(0.0, 15.0), 0.0);
    assert!(idle.lure(&noise, &config, &arena));
    assert_eq!(idle.state, ZombieState::Investigate);
    assert_eq!(idle.last_known(), Some(noise.position));
    let mut far = Zombie::new(Vec2::new(0.0, 19.0), 0.0);
    assert!(!far.lure(&Noise { position: Vec2::new(0.0, -10.0), radius: 10.0 }, &config, &arena), "out of earshot");
    let mut hunter = Zombie::new(Vec2::new(0.0, 15.0), 0.0);
    let nav = NavGrid::build(&arena, 0.5, 0.45);
    let stimuli = Stimuli { player: Vec2::new(0.0, 10.0), noises: &[] };
    for _ in 0..300 {
        hunter.think(stimuli, &config, &arena, &nav, 1.0 / 60.0);
    }
    if hunter.state == ZombieState::Chase || hunter.state == ZombieState::Attack {
        assert!(!hunter.lure(&noise, &config, &arena));
    }
}
