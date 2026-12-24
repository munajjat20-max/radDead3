//! Vehicles on the island: parked ones you can drive (third person), and wrecks made from the
//! same shapes. The handling and the run-over sums are in `zs_core::vehicle`.
//!
//! Get in with E (DRIVE on a phone). Drive with WASD or the move stick, Space or BRAKE is the
//! handbrake, drag to look around, E or EXIT to get out once slow.
//!
//! shortcut: no engine or crash sounds (there are no audio files for them), and only the vehicle
//! being driven moves; add both when vehicles get their own sounds and can be knocked about.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use zs_core::math::{forward, right};
use zs_core::{
    Aim, Arena, Class, Controls, Hit, Noise, PlayerBody, SPECS, Spec, Vec2 as Ground, Vehicle, Zone,
};

use crate::player::{BodyModel, Player, PlayerCamera, Stance};
use crate::player_health::PlayerHealthRes;
use crate::shared::{ArenaRes, MAX_STEP_SECONDS, NoiseBus, ZombieConfigRes};
use crate::touch::TouchWalk;
use crate::vehicle_mesh::{self, SKINS, Skin};
use crate::zombies::ZombieBrain;

/// How close to a vehicle's side you must be to get in, in metres.
const REACH: f32 = 1.4;
/// Fastest you can step out, in m/s.
const EXIT_SPEED: f32 = 4.0;
/// Vehicles further than this are not drawn.
const DRAW_RANGE: f32 = 220.0;
/// Farthest a vehicle moves between two collision checks, in metres.
const SUBSTEP: f32 = 0.35;
/// Weight of an average zombie in kg (`Zombie::mass` is relative to it).
const ZOMBIE_KG: f32 = 70.0;
/// One blow per zombie in this many seconds.
const HIT_AGAIN: f32 = 0.6;

#[derive(Component)]
pub struct Drivable {
    pub spec: &'static Spec,
    pub state: Vehicle,
}

#[derive(Component)]
struct Wheel {
    front: bool,
    radius: f32,
    spin: f32,
}

/// What the player is doing with vehicles.
#[derive(Resource, Default)]
pub struct Driving {
    pub car: Option<(Entity, &'static Spec)>,
    /// A vehicle close enough to get into.
    pub near: Option<&'static Spec>,
}

impl Driving {
    /// Inside a body shell that keeps the zombies out (a motorcycle does not).
    pub fn covered(&self) -> bool {
        self.car.is_some_and(|(_, spec)| spec.class != Class::Bike)
    }
}

pub fn on_foot(driving: Res<Driving>) -> bool {
    driving.car.is_none()
}

/// The shared meshes and materials of every model.
#[derive(Resource)]
pub struct VehicleKit {
    /// Per spec: its body pieces.
    bodies: Vec<Vec<(Handle<Mesh>, Skin)>>,
    wheels: Vec<Handle<Mesh>>,
    hub: Handle<Mesh>,
    paint: Vec<Handle<StandardMaterial>>,
    shared: [Handle<StandardMaterial>; 6],
    rust: Handle<StandardMaterial>,
    burnt: Handle<StandardMaterial>,
}

#[derive(Component)]
struct VehicleLine;

pub struct VehiclesPlugin;

impl Plugin for VehiclesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Driving>()
            .add_systems(PreStartup, build_kit)
            .add_systems(Startup, (park, spawn_line))
            .add_systems(
                Update,
                (enter_exit, drive, bump, draw, show_line)
                    .chain()
                    .run_if(crate::settings::playing)
                    .after(crate::player::drive_player)
                    .before(crate::zombies::think_zombies),
            );
    }
}

fn build_kit(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut material = |colour: Color, rough: f32, metal: f32, glow: LinearRgba| {
        materials.add(StandardMaterial {
            base_color: colour,
            perceptual_roughness: rough,
            metallic: metal,
            emissive: glow,
            ..default()
        })
    };
    let none = LinearRgba::BLACK;
    let paint = SPECS
        .iter()
        .map(|s| material(Color::srgb(s.paint[0], s.paint[1], s.paint[2]), 0.35, 0.5, none))
        .collect();
    let shared = SKINS.map(|skin| match skin {
        Skin::Paint => material(Color::WHITE, 0.4, 0.4, none),
        Skin::Glass => material(Color::srgb(0.05, 0.07, 0.09), 0.08, 0.6, none),
        Skin::Trim => material(Color::srgb(0.08, 0.08, 0.085), 0.6, 0.3, none),
        Skin::Tyre => material(Color::srgb(0.025, 0.025, 0.025), 0.95, 0.0, none),
        Skin::Head => material(Color::srgb(0.9, 0.9, 0.8), 0.2, 0.0, LinearRgba::rgb(0.6, 0.55, 0.4)),
        Skin::Tail => material(Color::srgb(0.5, 0.02, 0.02), 0.3, 0.0, LinearRgba::rgb(0.25, 0.0, 0.0)),
    });
    let rust = material(Color::srgb(0.30, 0.15, 0.08), 0.95, 0.1, none);
    let burnt = material(Color::srgb(0.055, 0.045, 0.04), 1.0, 0.1, none);
    let mut bodies = Vec::new();
    let mut wheels = Vec::new();
    for spec in SPECS {
        let parts = vehicle_mesh::body(spec)
            .into_iter()
            .zip(SKINS)
            .filter(|(soup, _)| !soup.is_empty())
            .map(|(soup, skin)| (meshes.add(soup.mesh()), skin))
            .collect();
        bodies.push(parts);
        let wheel = &vehicle_mesh::wheels(spec)[0];
        wheels.push(meshes.add(Cylinder::new(wheel.radius, wheel.width)));
    }
    let hub = meshes.add(Cuboid::new(0.07, 0.262, 0.26));
    commands.insert_resource(VehicleKit { bodies, wheels, hub, paint, shared, rust, burnt });
}

/// The body and wheels of model `index` under `parent`. `wreck` paints it one colour, breaks
/// the glass out and takes a wheel off.
fn assemble(parent: &mut ChildSpawnerCommands, kit: &VehicleKit, index: usize, wreck: Option<(bool, u32)>) {
    let spec = &SPECS[index];
    for (mesh, skin) in &kit.bodies[index] {
        let material = match (wreck, skin) {
            (Some(_), Skin::Glass) => continue,
            (Some((burnt, _)), Skin::Paint | Skin::Head | Skin::Tail) => {
                if burnt { &kit.burnt } else { &kit.rust }
            }
            (None, Skin::Paint) => &kit.paint[index],
            _ => &kit.shared[*skin as usize],
        };
        parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
    }
    for (n, wheel) in vehicle_mesh::wheels(spec).iter().enumerate() {
        if wreck.is_some_and(|(_, seed)| seed as usize % 7 == n) {
            continue;
        }
        parent
            .spawn((
                Wheel { front: wheel.front, radius: wheel.radius, spin: 0.0 },
                Transform::from_xyz(wheel.across, wheel.radius, -wheel.ahead),
                Visibility::default(),
            ))
            .with_children(|hub| {
                let flat = Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2));
                hub.spawn((Mesh3d(kit.wheels[index].clone()), MeshMaterial3d(kit.shared[Skin::Tyre as usize].clone()), flat));
                hub.spawn((Mesh3d(kit.hub.clone()), MeshMaterial3d(kit.shared[Skin::Trim as usize].clone()), flat));
            });
    }
}

/// A wreck standing where the map had a car `length` metres long: one of the cars, vans or
/// pickups, rusted or burnt out, sometimes with a fallen motorcycle beside it.
pub fn spawn_wreck(parent: &mut ChildSpawnerCommands, kit: &VehicleKit, at: Vec3, yaw: f32, length: f32, seed: u32) {
    let fits: Vec<usize> = (0..SPECS.len())
        .filter(|&i| SPECS[i].class != Class::Bike && SPECS[i].length <= length + 1.2)
        .collect();
    let index = fits[seed as usize % fits.len()];
    let scale = (length / SPECS[index].length).clamp(0.8, 1.0);
    // A missing wheel drops that corner a little.
    let lean = ((seed / 7 % 5) as f32 - 2.0) * 0.022;
    let place = Transform::from_translation(at + Vec3::Y * -0.04)
        .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(lean))
        .with_scale(Vec3::splat(scale));
    let burnt = seed % 5 < 2;
    parent
        .spawn((place, Visibility::default()))
        .with_children(|p| assemble(p, kit, index, Some((burnt, seed))));
    if seed % 6 == 0 {
        let bikes: Vec<usize> = (0..SPECS.len()).filter(|&i| SPECS[i].class == Class::Bike).collect();
        let side = Quat::from_rotation_y(yaw) * Vec3::X * 1.7;
        let fallen = Transform::from_translation(at + side + Vec3::Y * 0.12)
            .with_rotation(Quat::from_rotation_y(yaw + 0.8) * Quat::from_rotation_z(1.35));
        parent
            .spawn((fallen, Visibility::default()))
            .with_children(|p| assemble(p, kit, bikes[seed as usize / 6 % bikes.len()], Some((burnt, 6))));
    }
}

/// Whether the whole outline of a vehicle stands on dry, open ground.
fn fits(arena: &Arena, spec: &Spec, state: &Vehicle) -> bool {
    [-0.5, 0.0, 0.5].into_iter().all(|x| {
        [-0.5, -0.25, 0.0, 0.25, 0.5].into_iter().all(|y| {
            let p = state.world(Ground::new(x * spec.width, y * spec.length));
            arena.ground(p) > 1.0 && arena.is_walkable(p, 0.3)
        })
    })
}

/// One of every model in rows in front of the start, and more beside wrecks all over the island.
fn park(mut commands: Commands, arena: Res<ArenaRes>, kit: Res<VehicleKit>) {
    if !crate::map::is_on() {
        return;
    }
    let start = crate::map::start(&arena.0);
    let mut spots: Vec<(usize, Vehicle)> = Vec::new();
    for index in 0..SPECS.len() {
        let (row, column) = (index / 5, index % 5);
        let want = start + Ground::new(column as f32 * 4.0 - 8.0, -10.0 - row as f32 * 9.0);
        let found = (0..200)
            .map(|n| {
                let (ring, k) = (n / 8, n % 8);
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                Vehicle::parked(want + Ground::new(a.cos(), a.sin()) * ring as f32, 0.0)
            })
            .find(|v| {
                fits(&arena.0, &SPECS[index], v)
                    && spots.iter().all(|(_, other)| other.position.distance(v.position) > 3.0)
            });
        if let Some(v) = found {
            spots.push((index, v));
        }
    }
    for (n, (at, yaw)) in crate::map_visuals::car_spots().into_iter().enumerate().step_by(5) {
        let index = n / 5 % SPECS.len();
        let beside = [3.4, -3.4].into_iter().map(|side| Vehicle::parked(at + right(yaw) * side, yaw));
        if let Some(v) = beside.into_iter().find(|v| fits(&arena.0, &SPECS[index], v)) {
            spots.push((index, v));
        }
    }
    for (index, state) in spots {
        let spec = &SPECS[index];
        commands
            .spawn((
                Drivable { spec, state },
                Transform::from_xyz(state.position.x, arena.0.floor_at(state.position), state.position.y),
                Visibility::Hidden,
            ))
            .with_children(|parent| assemble(parent, &kit, index, None));
    }
}

/// Where the driver steps out: left of the door, else right, else behind.
fn step_out(arena: &Arena, spec: &Spec, car: &Vehicle) -> Option<Ground> {
    let side = spec.width / 2.0 + 0.7;
    [Ground::new(-side, 0.0), Ground::new(side, 0.0), Ground::new(0.0, -spec.length / 2.0 - 0.8)]
        .into_iter()
        .map(|local| car.world(local))
        .find(|&p| arena.is_walkable(p, 0.35))
}

fn enter_exit(
    keys: Res<ButtonInput<KeyCode>>,
    arena: Res<ArenaRes>,
    health: Res<PlayerHealthRes>,
    mut driving: ResMut<Driving>,
    mut player: Single<&mut Player>,
    cars: Query<(Entity, &Drivable)>,
    mut body: Query<&mut Visibility, With<BodyModel>>,
    mut camera: Single<&mut Projection, With<PlayerCamera>>,
) {
    let use_key = keys.just_pressed(KeyCode::KeyE);
    let mut show_body = |shown: bool| {
        for mut visibility in &mut body {
            *visibility = if shown { Visibility::Inherited } else { Visibility::Hidden };
        }
    };
    if let Some((entity, spec)) = driving.car {
        driving.near = None;
        let Ok((_, car)) = cars.get(entity) else {
            driving.car = None;
            return;
        };
        let dead = health.0.is_dead();
        if !(dead || use_key && car.state.speed().abs() < EXIT_SPEED) {
            return;
        }
        let Some(out) = step_out(&arena.0, spec, &car.state).or(dead.then_some(car.state.position)) else {
            return;
        };
        player.body = PlayerBody::new(out, car.state.yaw);
        player.pitch = 0.0;
        driving.car = None;
        show_body(true);
        return;
    }
    let you = player.body.position;
    let near = cars.iter().find(|(_, car)| {
        let p = car.state.local(you);
        p.x.abs() < car.spec.width / 2.0 + REACH && p.y.abs() < car.spec.length / 2.0 + REACH
    });
    driving.near = near.map(|(_, car)| car.spec);
    if let Some((entity, car)) = near
        && use_key
        && !health.0.is_dead()
    {
        driving.car = Some((entity, car.spec));
        player.stance = Stance::Stand;
        player.aim = Aim::new();
        if let Projection::Perspective(view) = &mut **camera {
            view.fov = crate::player::FIELD_OF_VIEW_DEGREES.to_radians();
        }
        show_body(false);
    }
}

/// How the camera is swung round the vehicle.
#[derive(Default)]
struct Orbit {
    yaw: f32,
    idle: f32,
}

fn drive(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    walk: Res<TouchWalk>,
    motion: Res<AccumulatedMouseMotion>,
    arena: Res<ArenaRes>,
    driving: Res<Driving>,
    mut noise: ResMut<NoiseBus>,
    mut noise_clock: Local<f32>,
    mut orbit: Local<Orbit>,
    mut cars: Query<(Entity, &mut Drivable)>,
    player: Single<(&mut Player, &mut Transform), Without<PlayerCamera>>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    let Some((entity, spec)) = driving.car else {
        *orbit = Orbit::default();
        return;
    };
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    // Every other vehicle is a wall to this one.
    let others: Vec<(&'static Spec, Vehicle)> = cars
        .iter()
        .filter(|(e, _)| *e != entity)
        .map(|(_, c)| (c.spec, c.state))
        .collect();
    let Ok((_, mut car)) = cars.get_mut(entity) else {
        return;
    };
    let pressed = |key| f32::from(u8::from(keys.pressed(key)));
    let controls = Controls {
        throttle: (pressed(KeyCode::KeyW) - pressed(KeyCode::KeyS) + walk.0.y).clamp(-1.0, 1.0),
        steer: (pressed(KeyCode::KeyA) - pressed(KeyCode::KeyD) - walk.0.x).clamp(-1.0, 1.0),
        handbrake: keys.pressed(KeyCode::Space),
    };
    let steps = (car.state.velocity.length() * dt / SUBSTEP).ceil().max(1.0) as usize;
    let step = dt / steps as f32;
    for _ in 0..steps {
        let before = car.state;
        let nose = forward(car.state.yaw) * (spec.length / 2.0);
        let slope = (arena.0.ground(car.state.position + nose) - arena.0.ground(car.state.position - nose))
            / spec.length;
        car.state.step(controls, spec, slope, step);
        collide(&arena.0, spec, &mut car.state, &others);
        // Water stops it.
        let tip = forward(car.state.yaw) * (spec.length / 2.0 * car.state.speed().signum());
        if arena.0.ground(car.state.position + tip) < 0.2 {
            car.state = Vehicle { velocity: Ground::ZERO, ..before };
        }
    }

    // Engines carry: zombies hear a moving vehicle.
    *noise_clock += dt;
    if *noise_clock > 0.5 && car.state.velocity.length() > 1.0 {
        *noise_clock = 0.0;
        noise.0.push(Noise { position: car.state.position, radius: 25.0 + car.state.velocity.length() });
    }

    let turned = motion.delta.x * 0.004;
    orbit.idle = if turned == 0.0 { orbit.idle + dt } else { 0.0 };
    orbit.yaw -= turned;
    if orbit.idle > 1.5 && car.state.speed().abs() > 2.0 {
        orbit.yaw *= (-2.0 * dt).exp();
    }

    // The player rides along (so the world streams in and zombies look for the car), and the
    // camera follows behind and above.
    let (mut player, mut transform) = player.into_inner();
    let at = car.state.position;
    let floor = arena.0.floor_at(at);
    player.body.position = at;
    player.body.velocity = car.state.velocity;
    player.body.yaw = car.state.yaw;
    transform.translation = Vec3::new(at.x, floor, at.y);
    transform.rotation = Quat::from_rotation_y(car.state.yaw + orbit.yaw);
    let height = spec.height + 1.3;
    let want = spec.length * 0.8 + 3.6 + car.state.velocity.length() * 0.04;
    // Come in close rather than look through a wall.
    let back = at - forward(car.state.yaw + orbit.yaw) * want;
    let distance = arena
        .0
        .first_obstacle(at, back, floor + 1.4, floor + height)
        .map_or(want, |(t, _)| (want * t - 0.3).max(1.0));
    camera.translation = Vec3::new(0.0, height, distance);
    camera.rotation = Quat::from_rotation_x(-((height - 1.0) / want).atan());
}

/// Pushes the vehicle out of walls and other vehicles and takes away the speed into them.
fn collide(arena: &Arena, spec: &Spec, car: &mut Vehicle, others: &[(&'static Spec, Vehicle)]) {
    let radius = spec.width / 2.0;
    let feet = arena.floor_at(car.position);
    let reach = spec.length / 2.0 - radius;
    for ahead in [reach, 0.0, -reach] {
        let centre = car.world(Ground::new(0.0, ahead));
        let mut out = arena.resolve_circle_between(centre, radius, feet, feet + spec.height);
        for (theirs, other) in others {
            if let Some(pushed) = other.push_out(theirs, out, radius) {
                out = pushed;
            }
        }
        let push = out - centre;
        if push.length() < 1e-4 {
            continue;
        }
        car.position = car.position + push;
        let normal = push.normalized_or_zero();
        let into = car.velocity.dot(normal).min(0.0);
        car.velocity = car.velocity - normal * (into * 1.15);
        // A blow off centre turns the car.
        car.yaw += right(car.yaw).dot(normal) * ahead.signum() * -into * 0.012 * ahead.abs().min(1.0);
    }
}

/// Zombies and vehicles: the driven one runs them over, parked ones are simply in the way, and
/// so are they for the player on foot.
fn bump(
    time: Res<Time>,
    config: Res<ZombieConfigRes>,
    driving: Res<Driving>,
    mut cars: Query<(Entity, &mut Drivable)>,
    mut zombies: Query<(Entity, &mut ZombieBrain)>,
    mut player: Single<&mut Player>,
    mut recent: Local<HashMap<Entity, f32>>,
) {
    let dt = time.delta_secs();
    recent.retain(|_, left| {
        *left -= dt;
        *left > 0.0
    });
    let driven = driving.car.map(|(entity, _)| entity);
    for (entity, mut car) in &mut cars {
        let spec = car.spec;
        let near = car.state.position;
        if driven.is_none()
            && let Some(out) = car.state.push_out(spec, player.body.position, 0.3)
        {
            player.body.position = out;
        }
        for (id, mut brain) in &mut zombies {
            let zombie = &mut brain.0;
            if zombie.is_dead() || zombie.position.distance(near) > 5.0 {
                continue;
            }
            let radius = zombie.radius(&config.0);
            if driven == Some(entity) && !recent.contains_key(&id) {
                let mut state = car.state;
                if let Some(blow) =
                    state.run_over(spec, zombie.position, radius, zombie.mass * ZOMBIE_KG, zombie.velocity)
                {
                    recent.insert(id, HIT_AGAIN);
                    car.state = state;
                    if blow.damage > 0.0 {
                        zombie.take_hit(Hit {
                            zone: Zone::Chest,
                            damage: blow.damage,
                            impact: blow.throw_speed.min(8.0),
                            direction: blow.direction,
                            shooter: car.state.position,
                        });
                    }
                    if !zombie.is_down() {
                        zombie.knock_down(blow.direction, blow.throw_speed.clamp(0.6, 4.0));
                    }
                }
            }
            if !zombie.is_down()
                && let Some(out) = car.state.push_out(spec, zombie.position, radius)
            {
                zombie.position = out;
            }
        }
    }
}

/// Puts each vehicle where it is, tilted to the land, and turns its wheels.
fn draw(
    time: Res<Time>,
    arena: Res<ArenaRes>,
    player: Single<&Player>,
    mut cars: Query<(&Drivable, &mut Transform, &mut Visibility, &Children)>,
    mut wheels: Query<(&mut Wheel, &mut Transform), Without<Drivable>>,
) {
    let you = player.body.position;
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    for (car, mut transform, mut visibility, children) in &mut cars {
        let v = car.state;
        let shown = v.position.distance(you) < DRAW_RANGE;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        let nose = forward(v.yaw) * (car.spec.length / 2.0);
        let side = right(v.yaw) * (car.spec.width / 2.0);
        let ground = |p| arena.0.ground(p);
        let pitch = ((ground(v.position + nose) - ground(v.position - nose)) / car.spec.length).atan();
        let mut roll = ((ground(v.position + side) - ground(v.position - side)) / car.spec.width).atan();
        if car.spec.class == Class::Bike {
            // Lean into the turn.
            roll = v.steer * (v.speed().abs() / 20.0).min(1.0) * 0.6;
        }
        transform.translation = Vec3::new(v.position.x, arena.0.floor_at(v.position), v.position.y);
        transform.rotation = Quat::from_rotation_y(v.yaw) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll);
        for &child in children {
            if let Ok((mut wheel, mut turn)) = wheels.get_mut(child) {
                wheel.spin = (wheel.spin - v.speed() * dt / wheel.radius) % std::f32::consts::TAU;
                let steer = if wheel.front { v.steer * car.spec.lock } else { 0.0 };
                turn.rotation = Quat::from_rotation_y(steer) * Quat::from_rotation_x(wheel.spin);
            }
        }
    }
}

fn spawn_line(mut commands: Commands) {
    commands.spawn((
        VehicleLine,
        Text::default(),
        TextFont { font_size: 20.0, ..default() },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            top: Val::Percent(74.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
}

fn show_line(
    driving: Res<Driving>,
    cars: Query<&Drivable>,
    mut line: Single<&mut Text, With<VehicleLine>>,
) {
    let text = match (driving.car, driving.near) {
        (Some((entity, spec)), _) => cars.get(entity).map_or(String::new(), |car| {
            format!("{}   {:.0} km/h", spec.name, car.state.speed().abs() * 3.6)
        }),
        (None, Some(spec)) => format!("{}: E / DRIVE to get in", spec.name),
        _ => String::new(),
    };
    if line.0 != text {
        line.0 = text;
    }
}
