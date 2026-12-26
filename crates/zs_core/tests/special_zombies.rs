//! The screamer, bloater, riot zombie and crawler against the whole brain.

use zs_core::hit::{Hit, Zone};
use zs_core::special::{SCREAM_RANGE, SWELL_SECONDS};
use zs_core::weapon::WeaponClass;
use zs_core::zombie::MAX_HEALTH;
use zs_core::{Archetype, Arena, CrowdConfig, NavGrid, Rng, Stimuli, Variant, Vec2, Zombie, ZombieConfig, ZombieState, crowd};

const DT: f32 = 1.0 / 60.0;

struct Field {
    arena: Arena,
    nav: NavGrid,
    config: ZombieConfig,
}

impl Field {
    /// Open ground, 100 m across.
    fn new() -> Self {
        let arena = Arena::new(50.0, Vec::new());
        let nav = NavGrid::build(&arena, 0.5, 0.45);
        Self { arena, nav, config: ZombieConfig::default() }
    }

    fn think(&self, zombie: &mut Zombie, player: Vec2) {
        zombie.think(Stimuli { player, noises: &[] }, &self.config, &self.arena, &self.nav, DT);
    }
}

fn make(kind: Archetype, at: Vec2) -> Zombie {
    // Yaw 0 faces -y.
    Zombie::of(&Variant::roll(kind, &mut Rng::new(8)), at, 0.0)
}

fn shot(zone: Zone, damage: f32, impact: f32) -> Hit {
    Hit { zone, damage, impact, direction: Vec2::new(0.0, 1.0), shooter: Vec2::new(0.0, -8.0) }
}

const HERE: Vec2 = Vec2::new(0.0, 0.0);
const PLAYER: Vec2 = Vec2::new(0.0, -8.0);

/// Runs until the screamer starts to wind up. Fails if it never does.
fn wind_up(field: &Field, z: &mut Zombie) {
    for _ in 0..600 {
        field.think(z, PLAYER);
        if z.scream().is_on() {
            return;
        }
    }
    panic!("never screamed");
}

#[test]
fn a_screamer_that_sees_the_player_stands_and_screams_after_a_wind_up() {
    let field = Field::new();
    let mut z = make(Archetype::Screamer, HERE);
    wind_up(&field, &mut z);
    let stood = z.position;
    let mut seconds = 0.0;
    while z.scream().calls() == 0 {
        field.think(&mut z, PLAYER);
        seconds += DT;
        assert_eq!(z.position, stood);
    }
    println!("wind-up {seconds:.2} s");
    assert!((0.8..1.5).contains(&seconds), "{seconds}");
}

#[test]
fn killing_or_staggering_the_screamer_stops_the_scream() {
    let field = Field::new();
    let hits = [("killed", shot(Zone::Head, 500.0, 1.0)), ("reeling", shot(Zone::Chest, 1.0, 1.6)), ("floored", shot(Zone::Chest, 1.0, 9.0))];
    for (what, hit) in hits {
        // In the wind-up: nothing ever leaves its mouth.
        let mut z = make(Archetype::Screamer, HERE);
        wind_up(&field, &mut z);
        z.take_hit(hit);
        for _ in 0..120 {
            field.think(&mut z, PLAYER);
        }
        assert_eq!(z.scream().calls(), 0, "{what}");
        // In mid scream: it goes quiet at once.
        let mut z = make(Archetype::Screamer, HERE);
        wind_up(&field, &mut z);
        while !z.scream().is_loud() {
            field.think(&mut z, PLAYER);
        }
        z.take_hit(hit);
        assert!(!z.scream().is_loud(), "{what}");
    }
}

#[test]
fn every_zombie_within_forty_metres_answers_and_hurries() {
    let field = Field::new();
    let away = Vec2::new(-49.0, 49.0);
    let mut near = make(Archetype::Walker, Vec2::new(SCREAM_RANGE - 1.0, 0.0));
    let mut far = make(Archetype::Listener, Vec2::new(SCREAM_RANGE + 1.0, 0.0));
    let mut fallen = make(Archetype::Walker, Vec2::new(10.0, 10.0));
    fallen.knock_down(Vec2::new(1.0, 0.0), 1.0);
    let mut hunting = make(Archetype::Walker, Vec2::new(5.0, 0.0));
    hunting.state = ZombieState::Chase;
    assert!(near.answer_scream(HERE) && fallen.answer_scream(HERE));
    assert!(!far.answer_scream(HERE) && !hunting.answer_scream(HERE));
    let start = near.position.distance(HERE);
    for _ in 0..600 {
        field.think(&mut near, away);
        field.think(&mut fallen, away);
    }
    let covered = start - near.position.distance(HERE);
    assert!(covered > field.config.walk_speed * 10.0 * 2.0, "it only shuffled {covered} m");
    assert!(fallen.position.distance(HERE) < 5.0, "went once it was up: {:?}", fallen.position);
}

#[test]
fn a_killed_bloater_swells_first_and_its_burst_sets_off_the_next_one_once() {
    let field = Field::new();
    let mut group = vec![
        make(Archetype::Bloater, HERE),
        make(Archetype::Bloater, Vec2::new(2.5, 0.0)),
        make(Archetype::Walker, Vec2::new(1.0, 1.0)),
        make(Archetype::Walker, Vec2::new(0.0, 3.2)),
    ];
    for z in &mut group {
        z.state = ZombieState::Idle;
    }
    let far = Vec2::new(40.0, 40.0);
    group[0].take_hit(shot(Zone::Chest, 900.0, 1.0));
    assert!(group[0].is_dead() && !group[0].has_burst());
    let (mut bursts, mut first) = (0, None);
    for tick in 0..300 {
        for z in &mut group {
            field.think(z, far);
        }
        // As the game does it: one that has burst is taken away.
        while let Some(i) = group.iter().position(Zombie::has_burst) {
            let gone = group.remove(i);
            bursts += 1;
            first.get_or_insert(tick as f32 * DT);
            for z in &mut group {
                z.feel_blast(gone.position, &field.arena);
            }
        }
    }
    assert_eq!(bursts, 2, "each bursts once");
    assert!((first.unwrap() - SWELL_SECONDS).abs() < 0.05);
    assert_eq!(group.len(), 2);
    assert!(group[0].health < MAX_HEALTH * 0.4, "near: {}", group[0].health);
    assert_eq!(group[1].health, MAX_HEALTH, "out of reach of both");
}

#[test]
fn a_wall_shields_from_a_burst() {
    let arena = Arena::test_room();
    // Either side of the divider wall.
    let mut z = make(Archetype::Walker, Vec2::new(-10.0, 1.2));
    z.feel_blast(Vec2::new(-10.0, -1.2), &arena);
    assert_eq!(z.health, MAX_HEALTH);
}

#[test]
fn the_riot_zombies_armour_stops_light_rounds_but_not_its_limbs() {
    let mut z = make(Archetype::Riot, HERE);
    for _ in 0..20 {
        let (report, held) = z.take_shot(shot(Zone::Head, 30.0, 1.2), WeaponClass::Pistol);
        assert!(held && report.damage == 0.0 && !report.killed);
    }
    assert_eq!(z.health, MAX_HEALTH);
    let (report, held) = z.take_shot(shot(Zone::LegLeft, 30.0, 1.2), WeaponClass::Pistol);
    assert!(!held && report.damage > 0.0);

    // One stopped pistol round only makes it flinch.
    let mut z = make(Archetype::Riot, HERE);
    let (report, _) = z.take_shot(shot(Zone::Chest, 30.0, 1.2), WeaponClass::Pistol);
    assert!(!report.reeled && !report.knocked_down && z.reactions().len() == 1);
    // A close charge of buckshot does it no harm but rocks it.
    let mut rocked = false;
    for _ in 0..8 {
        let (report, held) = z.take_shot(shot(Zone::Chest, 11.0, 0.5), WeaponClass::Shotgun);
        assert!(held);
        rocked |= report.reeled || report.knocked_down;
    }
    assert!(rocked && z.health == MAX_HEALTH);
    // The sniper rifle goes through the helmet.
    let (report, held) = z.take_shot(shot(Zone::Head, 160.0, 5.0), WeaponClass::Sniper);
    assert!(!held && report.killed);
}

#[test]
fn a_crawler_is_never_knocked_down_and_got_up() {
    let field = Field::new();
    let mut z = make(Archetype::Crawler, HERE);
    let far = Vec2::new(40.0, 40.0);
    z.knock_down(Vec2::new(1.0, 0.0), 3.0);
    let report = z.take_hit(shot(Zone::Chest, 1.0, 9.0));
    assert!(report.reeled && !report.knocked_down && !z.is_down());
    // A sprinter running over it neither throws it nor trips.
    let mut runner = make(Archetype::Sprinter, z.position + Vec2::new(0.5, 0.0));
    runner.velocity = Vec2::new(-4.0, 0.0);
    let mut group = vec![z.clone(), runner];
    assert_eq!(crowd::step(&mut group, &field.config, &CrowdConfig::default(), &field.arena), 0);
    for _ in 0..120 {
        field.think(&mut z, far);
        assert!(!z.is_down());
    }
    z.take_hit(shot(Zone::Head, 500.0, 1.0));
    assert!(z.is_dead() && z.is_down());
}

#[test]
fn a_crawler_turns_in_an_arc_and_reaches_a_player_behind_it() {
    let field = Field::new();
    let mut z = make(Archetype::Crawler, HERE);
    z.state = ZombieState::Chase;
    z.awareness = 1.0;
    let player = Vec2::new(0.3, 4.0);
    // It heard them: the trail leads there though they are behind.
    assert!(!z.answer_scream(player));
    let noise = [zs_core::Noise { position: player, radius: 30.0 }];
    let (mut turned, mut dragged) = (0.0_f32, 0.0_f32);
    let mut reached = None;
    for tick in 0..1800 {
        let (at, yaw) = (z.position, z.yaw);
        z.think(Stimuli { player, noises: &noise }, &field.config, &field.arena, &field.nav, DT);
        let turn = zs_core::math::wrap_angle(z.yaw - yaw).abs();
        let step = z.position.distance(at);
        // Task 3: crawlers turn on the spot up to CRAWL_TURN (2.4 rad/s) without sliding in a wide arc.
        assert!(turn <= 2.4 * DT + 1e-4, "spun {turn}");
        turned += turn;
        dragged += step;
        if z.state == ZombieState::Attack {
            reached = Some(tick as f32 * DT);
            break;
        }
    }
    println!("turned {turned:.2} rad while dragging {dragged:.2} m, at the player after {reached:?} s");
    assert!(reached.is_some() && turned > 2.0);
    assert!(z.position.distance(player) < 0.8, "short reach");
}
