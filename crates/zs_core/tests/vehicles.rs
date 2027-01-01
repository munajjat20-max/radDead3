//! How the vehicles handle: the springs, the tyres, the engine and the crashes of `zs_core::vehicle`.

use std::cell::Cell;

use zs_core::math::{forward, right};
use zs_core::{Arena, Class, Controls, Rng, SPECS, Solid, Spec, Vec2, Vehicle, WaterField};

const DT: f32 = 1.0 / 60.0;
const GAS: Controls = Controls { throttle: 1.0, steer: 0.0, handbrake: false };
const BRAKE: Controls = Controls { throttle: -1.0, ..GAS };
const FREE: Controls = Controls { throttle: 0.0, ..GAS };
const HANDBRAKE: Controls = Controls { handbrake: true, ..FREE };

fn spec(name: &str) -> &'static Spec {
    SPECS.iter().find(|s| s.name == name).expect("named spec")
}

fn flat() -> Arena {
    Arena::new(20_000.0, Vec::new())
}

/// Land whose height is `height(x)`, 400 m square with a point every metre.
fn land(height: impl Fn(f32) -> f32) -> Arena {
    let bytes: Vec<u8> = (0..401 * 401).flat_map(|i| height((i % 401) as f32 - 200.0).to_le_bytes()).collect();
    let field = WaterField::from_f32_le(&bytes, 400.0, -100.0).expect("square grid");
    Arena::new(200.0, Vec::new()).with_ground(field, Vec2::new(200.0, 200.0))
}

/// Facing +x.
const EAST: f32 = -std::f32::consts::FRAC_PI_2;

fn run(car: &mut Vehicle, input: Controls, spec: &Spec, arena: &Arena, seconds: f32) {
    for _ in 0..(seconds / DT).round() as usize {
        car.drive(input, spec, arena, &[], DT);
    }
}

fn moving(speed: f32) -> Vehicle {
    let mut car = Vehicle::default();
    car.velocity = forward(0.0) * speed;
    car
}

#[test]
fn it_stands_still_at_rest_and_on_a_slope() {
    let hill = land(|x| 20.0 + x * 0.25);
    for s in SPECS {
        for (arena, yaw) in [(&flat(), 0.0), (&hill, EAST), (&hill, -EAST), (&hill, 0.0), (&hill, 0.7)] {
            for input in [FREE, HANDBRAKE] {
                let mut car = Vehicle::parked(Vec2::ZERO, yaw);
                run(&mut car, input, s, arena, 5.0);
                let at = car;
                run(&mut car, input, s, arena, 20.0);
                assert!(at.position.length() < 0.02 && car.position == at.position && car.yaw == at.yaw, "{} at yaw {yaw}: {car:?}", s.name);
                assert!(!car.is_moving() && car.squat.iter().all(|q| q.abs() < 0.01), "{} rocks at yaw {yaw}: {car:?}", s.name);
            }
        }
    }
}

#[test]
fn it_dives_under_braking_squats_under_power_and_rolls_out_of_a_corner() {
    for s in SPECS {
        let mut car = Vehicle::default();
        run(&mut car, GAS, s, &flat(), 0.6);
        assert!(car.pitch > 0.003, "{}: the nose lifts, got {}", s.name, car.pitch);
        let mut car = moving(20.0);
        run(&mut car, BRAKE, s, &flat(), 0.6);
        assert!(car.pitch < -0.006 && car.squat[0] > 0.0 && car.squat[2] < 0.0, "{}: the nose dives, got {car:?}", s.name);
        let mut car = moving(12.0);
        run(&mut car, Controls { steer: 1.0, throttle: 0.2, ..FREE }, s, &flat(), 1.0);
        assert!(car.yaw > 0.2, "{}: turns left, got {}", s.name, car.yaw);
        if s.class == Class::Bike {
            assert!(car.roll > 0.3, "{}: leans into the turn, got {}", s.name, car.roll);
        } else {
            assert!((-0.2..-0.02).contains(&car.roll), "{}: leans out of the turn, got {}", s.name, car.roll);
        }
    }
}

/// Seconds to `kmh` at full gas, or infinity.
fn seconds_to(s: &Spec, kmh: f32) -> f32 {
    let (arena, mut car) = (flat(), Vehicle::default());
    (1..=60 * 60).find(|_| { car.drive(GAS, s, &arena, &[], DT); car.speed() * 3.6 >= kmh }).map_or(f32::INFINITY, |n| n as f32 * DT)
}

#[test]
fn it_gathers_speed_and_stops_like_the_real_thing() {
    for s in SPECS {
        let mut car = Vehicle::default();
        run(&mut car, GAS, s, &flat(), 120.0);
        let top = car.speed();
        let (sprint, arena) = (seconds_to(s, 100.0), flat());
        let mut car = moving(100.0 / 3.6);
        while car.speed() > 0.1 {
            car.drive(BRAKE, s, &arena, &[], DT);
        }
        let stop = car.position.length();
        println!("{:<13} 0-60 {:>5.1} s  0-100 {sprint:>5.1} s  top {:>5.1} of {:>5.1} km/h  100-0 {stop:>5.1} m", s.name, seconds_to(s, 60.0), top * 3.6, s.top * 3.6);
        assert!(top <= s.top && top > s.top * 0.94, "{}: top speed {top}", s.name);
        let (quickest, slowest, longest) = match s.class {
            Class::Car => (3.5, 16.0, 55.0),
            Class::Bike => (3.0, 25.0, 62.0),
            Class::Van => (9.0, 45.0, 75.0),
            Class::Pickup => (6.0, 20.0, 65.0),
        };
        // The scooter tops out at 85.
        assert!(s.name == "Scooter" || (quickest..slowest).contains(&sprint), "{}: 0 to 100 in {sprint} s", s.name);
        assert!((32.0..longest).contains(&stop), "{}: 100 to 0 in {stop} m", s.name);
    }
}

#[test]
fn it_holds_a_corner_and_only_the_handbrake_slides_the_tail() {
    // The angle between where the rear wheels point and where they go, at its largest.
    let slide = |s: &Spec, input: Controls| {
        let (arena, mut car, mut most) = (flat(), moving(16.0), 0.0f32);
        for _ in 0..90 {
            car.drive(input, s, &arena, &[], DT);
            if car.velocity.length() > 3.0 {
                most = most.max((car.velocity.dot(right(car.yaw)) + car.spin * s.wheelbase / 2.0).atan2(car.speed()).abs());
            }
        }
        (most, car.yaw)
    };
    for s in SPECS {
        let (corner, turned) = slide(s, Controls { throttle: 0.3, steer: 1.0, handbrake: false });
        let (tail_out, _) = slide(s, Controls { steer: 1.0, ..HANDBRAKE });
        println!("{:<13} corner {:>4.1} deg, handbrake {:>5.1} deg", s.name, corner.to_degrees(), tail_out.to_degrees());
        assert!(corner < 0.25 && turned > 0.35, "{}: slides {corner} and turns {turned}", s.name);
        assert!(tail_out > corner + 0.2, "{}: the handbrake slides it {tail_out}, a corner {corner}", s.name);
    }
}

#[test]
fn power_pushes_the_tail_of_a_rear_driven_car_wide() {
    let tail = |name: &str| {
        let (s, mut car) = (spec(name), moving(9.0));
        run(&mut car, Controls { steer: 1.0, ..GAS }, s, &flat(), 1.0);
        let slip = |ahead: f32| (car.velocity.dot(right(car.yaw)) - car.spin * ahead).atan2(car.speed());
        // How much more the rear slides than the front wheels do past where they are steered.
        slip(-s.wheelbase / 2.0) - (slip(s.wheelbase / 2.0) + car.steer * s.lock)
    };
    assert!(tail("Sports") > tail("Hatchback") + 0.03, "rear {} front {}", tail("Sports"), tail("Hatchback"));
}

#[test]
fn braking_hard_out_of_a_flick_keeps_the_tail_behind() {
    let mut wild = Vec::new();
    for s in SPECS {
        for start in [12.0, 18.0, 24.0] {
            let mut car = moving(start);
            let mut worst = 0.0f32;
            for n in 0..420 {
                let (throttle, steer) = match n {
                    0..120 => (1.0, 1.0),
                    120..240 => (1.0, -1.0),
                    _ => (-1.0, 0.0),
                };
                car.drive(Controls { throttle, steer, handbrake: false }, s, &flat(), &[], DT);
                if n >= 240 && car.speed() > 4.0 {
                    worst = worst.max(car.velocity.dot(right(car.yaw)).atan2(car.speed()).abs());
                }
            }
            if worst > 0.45 {
                wild.push(format!("{} from {start} m/s: {:.0} degrees", s.name, worst.to_degrees()));
            }
        }
    }
    assert!(wild.is_empty(), "the tail came round: {wild:#?}");
}

#[test]
fn it_is_stable_flat_out() {
    for s in SPECS {
        let mut car = moving(s.top * 0.95);
        for n in 0..600 {
            // Jerks on the stick, then hands off.
            let steer = if n < 240 { if n / 30 % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 };
            car.drive(Controls { steer, ..GAS }, s, &flat(), &[], DT);
        }
        let drift = car.velocity.dot(right(car.yaw)).abs();
        assert!(drift < 0.1 && car.spin.abs() < 0.01 && car.speed() > s.top * 0.5, "{}: {car:?}", s.name);
    }
}

#[test]
fn the_frame_rate_changes_nothing() {
    let bumpy = land(|x| 10.0 + (x * 0.11).sin() * 0.6);
    for s in SPECS {
        let after = |fps: usize| {
            let mut car = Vehicle::parked(Vec2::new(-60.0, 0.0), EAST);
            for frame in 0..fps * 6 {
                let t = frame / (fps / 4);
                let input = Controls { throttle: if t < 18 { 0.7 } else { -0.8 }, steer: if (8..13).contains(&t) { 0.5 } else { 0.0 }, handbrake: false };
                car.drive(input, s, &bumpy, &[], 1.0 / fps as f32);
            }
            car
        };
        let want = after(60);
        for fps in [20, 32, 48, 120] {
            let got = after(fps);
            let off = got.position.distance(want.position);
            assert!(off < 1.0 && (got.yaw - want.yaw).abs() < 0.03, "{} at {fps} fps is {off} m off", s.name);
        }
    }
}

fn wall(centre: Vec2, half: Vec2) -> Arena {
    Arena::new(500.0, Vec::new()).with_solids(vec![Solid { centre, half, yaw: 0.0, base: 0.0, height: 3.0 }])
}

#[test]
fn a_wall_stops_it_head_on() {
    let arena = wall(Vec2::new(0.0, -40.0), Vec2::new(30.0, 0.1));
    for s in SPECS {
        for (speed, dt) in [(5.0, DT), (20.0, DT), (s.top, 0.05)] {
            let mut car = moving(speed);
            let mut back = 0.0f32;
            for _ in 0..(6.0 / dt) as usize {
                car.drive(GAS, s, &arena, &[], dt);
                back = back.min(car.speed());
                let nose = car.world(Vec2::new(0.0, s.length / 2.0));
                assert!(nose.y > -40.0 && car.height(s).abs() < 0.3, "{} is in the wall at {speed} m/s: {car:?}", s.name);
            }
            assert!(car.velocity.length() < 0.5 && car.yaw.abs() < 0.2, "{} ends still and straight: {car:?}", s.name);
            assert!(back < -0.1, "{} bounces back a little, got {back}", s.name);
        }
    }
}

#[test]
fn a_thin_post_stops_it_and_a_hit_off_centre_spins_it() {
    for s in SPECS {
        for off in [-0.35, -0.2, 0.0, 0.2, 0.35] {
            let post = Vec2::new(off * s.width, -20.0);
            let arena = wall(post, Vec2::new(0.06, 0.06));
            for speed in [15.0, s.top] {
                let mut car = moving(speed);
                let mut spin = 0.0f32;
                for _ in 0..180 {
                    car.drive(FREE, s, &arena, &[], DT);
                    spin = if car.spin.abs() > spin.abs() { car.spin } else { spin };
                    let p = car.local(post);
                    assert!(p.x.abs() > s.width / 2.0 - 0.3 || p.y.abs() > s.length / 2.0 - 0.3, "{} swallowed the post: {p:?}", s.name);
                }
                assert!(car.position.y > -20.0 || off != 0.0, "{} went through the post: {car:?}", s.name);
                // Held back on its right, it turns to the right (nearer the corner it may glance off).
                assert!(off.abs() != 0.2 || spin * off < -0.02, "{} hit at {off} of its width spins {spin}", s.name);
            }
        }
    }
}

#[test]
fn a_shove_goes_by_weight_and_dies_out() {
    let shoved = |mine: &'static Spec, theirs: &'static Spec| {
        let arena = flat();
        let gap = (mine.length + theirs.length) / 2.0 + 0.5;
        let others = [(theirs, Cell::new(Vehicle::parked(Vec2::new(0.0, -gap), 0.0)))];
        let mut car = moving(10.0);
        let mut fastest = 0.0f32;
        for _ in 0..60 * 8 {
            car.drive(if fastest > 0.0 { HANDBRAKE } else { FREE }, mine, &arena, &others, DT);
            let mut other = others[0].1.get();
            other.drive(HANDBRAKE, theirs, &arena, &[], DT);
            fastest = fastest.max(other.velocity.length());
            others[0].1.set(other);
            assert!(other.local(car.position).y.abs() > gap - 0.7, "{} is inside {}", mine.name, theirs.name);
        }
        let other = others[0].1.get();
        assert!(!other.is_moving(), "{} stops again: {other:?}", theirs.name);
        (fastest, other.position.y.abs() - gap)
    };
    let (fast, far) = shoved(spec("Heavy duty"), spec("Hatchback"));
    let (slow, near) = shoved(spec("Hatchback"), spec("Heavy duty"));
    assert!(fast > slow * 2.0 && far > near * 2.0, "heavy into light {fast} m/s, {far} m; light into heavy {slow} m/s, {near} m");
    assert!((0.5..20.0).contains(&far), "{far}");
}

#[test]
fn it_flies_off_a_crest_and_lands_on_its_wheels() {
    // Up 3 m over 20 m, then a drop back to the level.
    let ramp = land(|x| 10.0 + if (0.0..20.0).contains(&x) { x * 0.15 } else { 0.0 });
    for s in SPECS {
        let mut car = Vehicle::parked(Vec2::new(-15.0, 0.0), EAST);
        car.velocity = Vec2::new(20.0, 0.0);
        let (mut flew, mut lowest) = (0, f32::INFINITY);
        for _ in 0..60 * 5 {
            car.drive(FREE, s, &ramp, &[], DT);
            flew += usize::from(car.is_airborne());
            lowest = lowest.min(car.height(s) - 10.0);
            assert!(car.pitch.abs() < 0.8 && car.roll.abs() < 0.5, "{} tumbles: {car:?}", s.name);
        }
        assert!(flew > 15, "{} was in the air for {flew} frames", s.name);
        assert!(lowest > -0.5, "{} sank {lowest} m on landing", s.name);
        run(&mut car, BRAKE, s, &ramp, 1.0);
        run(&mut car, HANDBRAKE, s, &ramp, 10.0);
        assert!(!car.is_moving() && (car.height(s) - 10.0).abs() < 0.02 && car.pitch.abs() < 0.01, "{} settles: {car:?}", s.name);
    }
}

#[test]
fn a_kerb_is_climbed_and_water_allows_shallow_driving_but_stalls_over_half_submerged() {
    let kerb = Solid { centre: Vec2::new(0.0, -20.0), half: Vec2::new(30.0, 10.0), yaw: 0.0, base: 0.0, height: 0.15 };
    let arena = Arena::new(500.0, Vec::new()).with_solids(vec![kerb]);
    // Gentle beach sloping into sea (sea level = 0.0 m): x = 30 is water edge, x = 34 is 0.4 m deep, x = 50 is 2.0 m deep.
    let bytes: Vec<u8> = (0..401 * 401)
        .flat_map(|i| (3.0 - (((i % 401) as f32 - 200.0).max(0.0) * 0.1)).to_le_bytes())
        .collect();
    let field = WaterField::from_f32_le(&bytes, 400.0, 0.0).expect("square grid");
    let beach = Arena::new(200.0, Vec::new()).with_ground(field, Vec2::new(200.0, 200.0));
    for s in SPECS {
        let mut car = moving(8.0);
        run(&mut car, Controls { throttle: 0.2, ..GAS }, s, &arena, 2.0);
        assert!(car.position.y < -12.0 && (car.height(s) - 0.15).abs() < 0.06, "{} on the pavement: {car:?}", s.name);

        // 1. Shallow water (<= 50% submerged): car can enter AND reverse back onto dry land!
        let mut shallow = Vehicle::parked(Vec2::new(33.0, 0.0), EAST);
        run(&mut shallow, BRAKE, s, &beach, 8.0);
        assert!(
            shallow.position.x < 30.5,
            "{} should reverse out of shallow water (<=50% submerged), stayed at x={:.2}",
            s.name,
            shallow.position.x
        );

        // 2. Deep water (> 50% submerged): engine floods and car stalls to a stop.
        let mut deep = Vehicle::parked(Vec2::new(50.0, 0.0), EAST);
        run(&mut deep, GAS, s, &beach, 4.0);
        assert!(
            !deep.is_moving(),
            "{} should stall when >50% submerged, speed={:.2}",
            s.name,
            deep.speed()
        );
    }
}

#[test]
fn nothing_makes_it_fly_off_or_lose_its_numbers() {
    let mut rng = Rng::new(11);
    let bumpy = land(|x| 10.0 + (x * 0.4).sin() * 1.5);
    let mut solids = Vec::new();
    for _ in 0..150 {
        let centre = Vec2::new(rng.signed(), rng.signed()) * 80.0;
        if centre.length() > 8.0 {
            solids.push(Solid { centre, half: Vec2::new(0.2 + rng.signed().abs() * 3.0, 0.2), yaw: rng.signed() * 3.0, base: 5.0, height: 9.0 });
        }
    }
    let arena = bumpy.with_solids(solids);
    for s in SPECS {
        let mut car = Vehicle::parked(Vec2::ZERO, 0.0);
        let mut input = GAS;
        for n in 0..60 * 40 {
            if n % 40 == 0 {
                input = Controls { throttle: rng.signed(), steer: rng.signed() * 1.5, handbrake: rng.signed() > 0.7 };
            }
            car.drive(input, s, &arena, &[], if n % 7 == 0 { 0.05 } else { DT });
            let over = car.height(s) - arena.ground(car.position);
            assert!(over.is_finite() && over.abs() < 8.0 && car.velocity.length() < s.top * 1.3 && car.spin.abs() < 25.0, "{}: {car:?}", s.name);
        }
    }
}
