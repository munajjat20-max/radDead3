//! Vehicles on the island: parked ones you can drive (third person), and wrecks made from the
//! same shapes. The handling and the run-over sums are in `zs_core::vehicle`.
//!
//! Get in with E (DRIVE on a phone). Drive with WASD or the move stick, Space or BRAKE is the
//! handbrake, drag to look around, E or EXIT to get out once slow.
//!
//! Only the driven vehicle and those still rolling from a shove are worked out; the rest stand.
//!
//! shortcut: no engine or crash sounds (there are no audio files for them), add them when vehicles
//! get their own sounds.

use std::cell::Cell;
use std::collections::HashMap;
use std::f32::consts::PI;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::view::RenderLayers;
use zs_core::fp_rig::{self, FootGoal, Ride};
use zs_core::math::{forward, right, wrap_angle};
use zs_core::{
    Aim, Arena, Class, Controls, Hit, Noise, PlayerBody, SPECS, Spec, Vec2 as Ground, Vehicle, Zone,
};

use crate::player::{BodyModel, HeadMesh, Player, PlayerCamera, SHADOW_ONLY_LAYER, SoldierBones, Stance, body_stand, write_bones};
use crate::player_health::PlayerHealthRes;
use crate::shared::{ArenaRes, MAX_STEP_SECONDS, NoiseBus, ZombieConfigRes};
use crate::touch::TouchWalk;
use crate::vehicle_mesh::{self, SLOTS, Slot};
use crate::zombies::ZombieBrain;

/// How close to a vehicle's side you must be to get in, in metres.
const REACH: f32 = 1.4;
/// Fastest you can step out, in m/s.
const EXIT_SPEED: f32 = 4.0;
/// Vehicles further than this are not drawn.
const DRAW_RANGE: f32 = 220.0;
/// Weight of an average zombie in kg (`Zombie::mass` is relative to it).
const ZOMBIE_KG: f32 = 70.0;
/// A moving vehicle can only meet the ones this near, in metres.
const SHOVE_RANGE: f32 = 25.0;
/// One blow per zombie in this many seconds.
const HIT_AGAIN: f32 = 0.6;

#[derive(Component)]
pub struct Drivable {
    pub spec: &'static Spec,
    pub state: Vehicle,
}

/// A wheel, or the fork of a motorcycle, which steers with its wheel but does not roll.
#[derive(Component)]
struct Wheel {
    /// Its place in `Spec::wheel`.
    index: usize,
    radius: f32,
    spin: f32,
    rolls: bool,
    /// Turned round, so that its outer side is outside.
    turned: bool,
}

/// The mesh of a vehicle's head or tail lamps.
#[derive(Component)]
struct Lamp(Slot);

/// Forward headlight beam attached to a drivable vehicle.
#[derive(Component)]
pub(crate) struct HeadlightBeam;

/// Ambient fill light around a drivable vehicle when headlights are on.
#[derive(Component)]
struct HeadlightFill;

/// Three-step headlight setting cycled with `L` (or touch `LIGHT`) while driving.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HeadlightMode {
    Off = 0,
    #[default]
    Normal = 1,
    High = 2,
}

impl HeadlightMode {
    fn next(self) -> Self {
        match self {
            Self::Off => Self::Normal,
            Self::Normal => Self::High,
            Self::High => Self::Off,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Normal => "LOW",
            Self::High => "HIGH",
        }
    }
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
    models: Vec<ModelMeshes>,
    paint: Vec<Handle<StandardMaterial>>,
    glass: Handle<StandardMaterial>,
    detail: Handle<StandardMaterial>,
    /// Off, normal (low beam), and high beam.
    head: [Handle<StandardMaterial>; 3],
    /// Off, on, and braking.
    tail: [Handle<StandardMaterial>; 3],
    rust: Handle<StandardMaterial>,
    /// The plain parts of a wreck.
    grime: Handle<StandardMaterial>,
    burnt: Handle<StandardMaterial>,
}

struct ModelMeshes {
    body: Vec<(Handle<Mesh>, Slot)>,
    fork: Vec<(Handle<Mesh>, Slot)>,
    wheel: Handle<Mesh>,
}

#[derive(Component)]
struct VehicleLine;

pub struct VehiclesPlugin;

impl Plugin for VehiclesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Driving>()
            .init_resource::<HeadlightMode>()
            .add_systems(PreStartup, build_kit)
            .add_systems(Startup, (park, spawn_line))
            .add_systems(
                Update,
                (enter_exit, toggle_headlights, drive, follow, seat_rider, bump, draw, show_line)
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
        .map(|s| {
            // Faded: years in the rain.
            let [r, g, b] = s.paint.map(|c| (c * 0.8 + s.paint.iter().sum::<f32>() / 3.0 * 0.2) * 0.8);
            material(Color::srgb(r, g, b), 0.5, 0.2, none)
        })
        .collect();
    let glass = material(Color::srgb(0.05, 0.06, 0.07), 0.08, 0.5, none);
    let detail = material(Color::WHITE, 0.6, 0.35, none);
    let head = [none, LinearRgba::rgb(3.0, 2.7, 2.0), LinearRgba::rgb(7.5, 7.0, 5.6)]
        .map(|glow| material(Color::srgb(0.62, 0.62, 0.58), 0.12, 0.3, glow));
    let tail = [0.0, 0.35, 4.0].map(|red| material(Color::srgb(0.34, 0.02, 0.02), 0.2, 0.0, LinearRgba::rgb(red, red * 0.03, 0.0)));
    // With the glass out, the inside of the far side is seen through the windows.
    let mut shell = |colour| {
        materials.add(StandardMaterial {
            base_color: colour,
            perceptual_roughness: 0.96,
            metallic: 0.1,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    };
    let rust = shell(Color::srgb(0.30, 0.16, 0.09));
    let grime = shell(Color::srgb(0.62, 0.52, 0.45));
    let burnt = shell(Color::srgb(0.075, 0.062, 0.055));
    let models = SPECS
        .iter()
        .map(|spec| {
            let model = vehicle_mesh::model(spec);
            let mut add = |soups: [vehicle_mesh::Soup; 5]| {
                soups.into_iter().zip(SLOTS).filter(|(soup, _)| !soup.is_empty()).map(|(soup, slot)| (meshes.add(soup.mesh()), slot)).collect()
            };
            let (body, fork) = (add(model.body), add(model.fork));
            ModelMeshes { body, fork, wheel: meshes.add(model.wheel.mesh()) }
        })
        .collect();
    commands.insert_resource(VehicleKit { models, paint, glass, detail, head, tail, rust, grime, burnt });
}

/// Meshes in their materials under `parent`. A wreck is one colour and its glass is out.
fn dress(parent: &mut ChildSpawnerCommands, kit: &VehicleKit, index: usize, parts: &[(Handle<Mesh>, Slot)], wreck: Option<(bool, u32)>) {
    for (mesh, slot) in parts {
        let material = match (wreck, slot) {
            (Some(_), Slot::Glass) => continue,
            (Some((burnt, _)), Slot::Paint | Slot::Head | Slot::Tail) => {
                if burnt { &kit.burnt } else { &kit.rust }
            }
            (Some(_), Slot::Detail) => &kit.grime,
            (_, Slot::Paint) => &kit.paint[index],
            (_, Slot::Glass) => &kit.glass,
            (_, Slot::Detail) => &kit.detail,
            (_, Slot::Head) => &kit.head[0],
            (_, Slot::Tail) => &kit.tail[0],
        };
        let mut part = parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
        if matches!(slot, Slot::Glass | Slot::Head | Slot::Tail) {
            part.insert(NotShadowCaster);
        }
        if matches!(slot, Slot::Head | Slot::Tail) {
            part.insert(Lamp(*slot));
        }
    }
}

/// The body and wheels of model `index` under `parent`. `wreck` paints it one colour, breaks
/// the glass out and takes a wheel off.
fn assemble(parent: &mut ChildSpawnerCommands, kit: &VehicleKit, index: usize, wreck: Option<(bool, u32)>) {
    let spec = &SPECS[index];
    let model = &kit.models[index];
    let radius = vehicle_mesh::wheel_radius(spec);
    dress(parent, kit, index, &model.body, wreck);
    if wreck.is_none() {
        let nose_z = -spec.length * 0.5 - 0.05;
        let lamp_y = (spec.height * 0.42).max(0.55);
        let xs: &[f32] = if spec.class == Class::Bike {
            &[0.0]
        } else {
            &[-spec.width * 0.34, spec.width * 0.34]
        };
        for &lx in xs {
            parent.spawn((
                HeadlightBeam,
                SpotLight {
                    intensity: 2_800_000.0,
                    range: 36.0,
                    color: Color::srgb(1.0, 0.94, 0.80),
                    shadows_enabled: false,
                    inner_angle: 0.30,
                    outer_angle: 0.62,
                    ..default()
                },
                Transform::from_xyz(lx, lamp_y, nose_z)
                    .with_rotation(Quat::from_rotation_x(-0.14)),
                Visibility::Hidden,
            ));
        }
        // Soft surrounding fill so the area right around the car is lit when beams are on.
        parent.spawn((
            HeadlightFill,
            PointLight {
                intensity: 65_000.0,
                range: 9.0,
                color: Color::srgb(1.0, 0.92, 0.78),
                shadows_enabled: false,
                ..default()
            },
            Transform::from_xyz(0.0, lamp_y + 0.45, nose_z - 1.2),
            Visibility::Hidden,
        ));
    }
    // A motorcycle's pairs of wheels are one each.
    let places: &[usize] = if spec.class == Class::Bike { &[0, 2] } else { &[0, 1, 2, 3] };
    for (n, &place) in places.iter().enumerate() {
        let at = spec.wheel(place);
        let wheel = Wheel { index: place, radius, spin: 0.0, rolls: true, turned: at.x < 0.0 };
        let stand = Transform::from_xyz(at.x, radius, -at.y).with_rotation(wheel.facing(0.0));
        if place == 0 && !model.fork.is_empty() {
            parent
                .spawn((Wheel { rolls: false, ..wheel }, stand, Visibility::default()))
                .with_children(|fork| dress(fork, kit, index, &model.fork, wreck));
        }
        if wreck.is_some_and(|(_, seed)| seed as usize % 7 == n) {
            continue;
        }
        parent.spawn((wheel, stand, Mesh3d(model.wheel.clone()), MeshMaterial3d(if wreck.is_some() { kit.grime.clone() } else { kit.detail.clone() })));
    }
}

impl Wheel {
    /// Which way it is turned with the front wheels `steer` radians to the left.
    fn facing(&self, steer: f32) -> Quat {
        let steer = if self.index < 2 { steer } else { 0.0 };
        let out = Quat::from_rotation_y(if self.turned { PI } else { 0.0 });
        Quat::from_rotation_y(steer) * Quat::from_rotation_x(self.spin) * out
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

/// Minimum spacing between any two drivable vehicles, in metres.
const MIN_VEHICLE_GAP: f32 = 24.0;
/// Radius around the player spawn kept clear of drivable vehicles, in metres.
const SPAWN_CLEAR_RADIUS: f32 = 22.0;
/// Distance band from player spawn for the roadside starter vehicle, in metres.
const STARTER_MIN_DIST: f32 = 24.0;
const STARTER_MAX_DIST: f32 = 65.0;
/// Target cap on drivable vehicles scattered across the island (including the starter).
const MAX_DRIVABLE_VEHICLES: usize = 100;

/// Picks a natural roadside starter vehicle (preferring a sedan, pickup, or van) and scatters
/// drivable vehicles across towns, road shoulders, and parking areas all over the island.
fn park(mut commands: Commands, arena: Res<ArenaRes>, kit: Res<VehicleKit>) {
    if !crate::map::is_on() {
        return;
    }
    let start = crate::map::start(&arena.0);
    let mut car_spots = crate::map_visuals::car_spots();
    let mut spots: Vec<(usize, Vehicle)> = Vec::new();

    // Place one natural roadside starter vehicle on the nearest valid shoulder 24–65 m from spawn.
    let starter_index = SPECS
        .iter()
        .position(|s| s.name == "Sedan")
        .or_else(|| SPECS.iter().position(|s| matches!(s.class, Class::Pickup | Class::Van)))
        .unwrap_or(0);
    let mut nearby: Vec<(Ground, f32)> = car_spots
        .iter()
        .copied()
        .filter(|(at, _)| (STARTER_MIN_DIST..=STARTER_MAX_DIST).contains(&at.distance(start)))
        .collect();
    nearby.sort_by(|(a, _), (b, _)| a.distance(start).total_cmp(&b.distance(start)));
    for (at, yaw) in nearby {
        let beside = [3.4, -3.4].into_iter().map(|side| Vehicle::parked(at + right(yaw) * side, yaw));
        if let Some(v) = beside.into_iter().find(|v| {
            v.position.distance(start) >= SPAWN_CLEAR_RADIUS
                && fits(&arena.0, &SPECS[starter_index], v)
        }) {
            spots.push((starter_index, v));
            break;
        }
    }

    // Deterministically shuffle all map car spots and scatter vehicles round-robin across specs.
    let mut rng = zs_core::Rng::new(0xCA55_EA75);
    for i in (1..car_spots.len()).rev() {
        let j = (rng.next_u32() as usize) % (i + 1);
        car_spots.swap(i, j);
    }
    let mut next_spec = if spots.is_empty() { 0 } else { (starter_index + 1) % SPECS.len() };
    for (at, yaw) in car_spots {
        if spots.len() >= MAX_DRIVABLE_VEHICLES {
            break;
        }
        let spec = &SPECS[next_spec];
        let beside = [3.4, -3.4].into_iter().map(|side| Vehicle::parked(at + right(yaw) * side, yaw));
        if let Some(v) = beside.into_iter().find(|v| {
            v.position.distance(start) >= SPAWN_CLEAR_RADIUS
                && fits(&arena.0, spec, v)
                && spots
                    .iter()
                    .all(|(_, other)| other.position.distance(v.position) >= MIN_VEHICLE_GAP)
        }) {
            spots.push((next_spec, v));
            next_spec = (next_spec + 1) % SPECS.len();
        }
    }

    for (index, mut state) in spots {
        let spec = &SPECS[index];
        state.settle(spec, &arena.0);
        commands
            .spawn((
                Drivable { spec, state },
                stance(spec, &state),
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
    mut body: Query<(&mut Visibility, &mut Transform), With<BodyModel>>,
    mut heads: Query<&mut RenderLayers, With<HeadMesh>>,
    mut camera: Single<&mut Projection, With<PlayerCamera>>,
) {
    let use_key = keys.just_pressed(KeyCode::KeyE);
    // A motorcycle shows its rider, head and all; the others hide the driver.
    let mut show_body = |shown: bool, head: bool| {
        for (mut visibility, mut place) in &mut body {
            *visibility = if shown { Visibility::Inherited } else { Visibility::Hidden };
            *place = body_stand();
        }
        for mut layers in &mut heads {
            *layers = RenderLayers::layer(if head { 0 } else { SHADOW_ONLY_LAYER });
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
        show_body(true, false);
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
        let bike = car.spec.class == Class::Bike;
        show_body(bike, bike);
    }
}

/// Moves the driven vehicle, and those that still roll or slide.
fn drive(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    walk: Res<TouchWalk>,
    arena: Res<ArenaRes>,
    driving: Res<Driving>,
    mut noise: ResMut<NoiseBus>,
    mut noise_clock: Local<f32>,
    mut cars: Query<(Entity, &mut Drivable)>,
    mut ids: Local<Vec<Entity>>,
    mut near: Local<Vec<(&'static Spec, Cell<Vehicle>)>>,
    mut awake: Local<Vec<Ground>>,
) {
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let driven = driving.car.map(|(entity, _)| entity);
    awake.clear();
    awake.extend(cars.iter().filter(|(e, c)| driven == Some(*e) || c.state.is_moving()).map(|(_, c)| c.state.position));
    if awake.is_empty() {
        return;
    }
    ids.clear();
    near.clear();
    for (entity, car) in &cars {
        if awake.iter().any(|at| at.distance(car.state.position) < SHOVE_RANGE) {
            ids.push(entity);
            near.push((car.spec, Cell::new(car.state)));
        }
    }
    let pressed = |key| f32::from(u8::from(keys.pressed(key)));
    let hands = Controls {
        throttle: (pressed(KeyCode::KeyW) - pressed(KeyCode::KeyS) + walk.0.y).clamp(-1.0, 1.0),
        steer: (pressed(KeyCode::KeyA) - pressed(KeyCode::KeyD) - walk.0.x).clamp(-1.0, 1.0),
        handbrake: keys.pressed(KeyCode::Space),
    };
    let nobody = Controls { handbrake: true, ..Controls::default() };
    for &entity in ids.iter() {
        // The one in hand comes off the front and goes back on the end: the rest are the others.
        let (spec, state) = near.remove(0);
        let mut state = state.get();
        let mine = driven == Some(entity);
        if mine || state.is_moving() {
            state.drive(if mine { hands } else { nobody }, spec, &arena.0, &near, dt);
        }
        near.push((spec, Cell::new(state)));
    }
    for (&entity, (_, state)) in ids.iter().zip(near.iter()) {
        if let Ok((_, mut car)) = cars.get_mut(entity) {
            car.state = state.get();
            // Engines carry: zombies hear a moving vehicle.
            if driven == Some(entity) {
                *noise_clock += dt;
                let speed = car.state.velocity.length();
                if *noise_clock > 0.5 && speed > 1.0 {
                    *noise_clock = 0.0;
                    noise.0.push(Noise { position: car.state.position, radius: 25.0 + speed });
                }
            }
        }
    }
}

/// The camera behind the vehicle: it lags a little, so slides, braking and bumps show.
#[derive(Default)]
struct Chase {
    /// How far the player has swung it round, and for how long they have let it be.
    look: f32,
    idle: f32,
    yaw: f32,
    height: f32,
    distance: f32,
    riding: bool,
}

/// The player rides along (so the world streams in and zombies look for the car), and the camera
/// follows behind and above.
fn follow(
    time: Res<Time>,
    motion: Res<AccumulatedMouseMotion>,
    arena: Res<ArenaRes>,
    driving: Res<Driving>,
    cars: Query<&Drivable>,
    mut chase: Local<Chase>,
    player: Single<(&mut Player, &mut Transform), Without<PlayerCamera>>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    let Some((spec, state)) = driving.car.and_then(|(entity, spec)| Some((spec, cars.get(entity).ok()?.state))) else {
        chase.riding = false;
        return;
    };
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let (at, ground, speed) = (state.position, state.height(spec), state.velocity.length());
    let want = spec.length * 0.8 + 2.6 + speed * 0.045;
    if !chase.riding {
        *chase = Chase { yaw: state.yaw, height: ground, distance: want, riding: true, ..default() };
    }
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    let turned = motion.delta.x * 0.004;
    chase.idle = if turned == 0.0 { chase.idle + dt } else { 0.0 };
    chase.look -= turned;
    if chase.idle > 1.5 && speed > 2.0 {
        chase.look -= chase.look * ease(2.0);
    }
    chase.yaw += wrap_angle(state.yaw - chase.yaw) * ease(6.0);
    chase.height += (ground - chase.height) * ease(9.0);
    let yaw = chase.yaw + chase.look;

    let (mut player, mut transform) = player.into_inner();
    player.body.position = at;
    player.body.velocity = state.velocity;
    player.body.yaw = state.yaw;
    transform.translation = Vec3::new(at.x, chase.height, at.y);
    transform.rotation = Quat::from_rotation_y(yaw);
    let height = spec.height + 1.25;
    // Come in close rather than look through a wall: at once, and out again slowly. The middle
    // and both edges of the view are tried.
    let clear = [-0.45, 0.0, 0.45]
        .into_iter()
        .filter_map(|side| {
            let back = at - forward(yaw) * (want + 0.4) + right(yaw) * side;
            arena.0.first_obstacle(at, back, ground + 1.3, chase.height + height)
        })
        .map(|(t, _)| (want + 0.4) * t - 0.4)
        .fold(want, f32::min)
        .max(0.8);
    chase.distance = (chase.distance + (want - chase.distance) * ease(3.0)).min(clear);
    // Over the hill behind, never in it.
    let behind = arena.0.footing(at - forward(yaw) * chase.distance);
    let up = height.max(behind + 0.7 - chase.height);
    camera.translation = Vec3::new(0.0, up, chase.distance);
    camera.rotation = Quat::from_rotation_x(-((up - 1.0) / want).atan());
}

/// How far the hips are above the seat, and the ankles above the soles.
const HIPS_UP: f32 = 0.12;
const ANKLE_UP: f32 = 0.103;
/// How far the ankle is behind the middle of the foot rest, which is under the ball of the foot.
const ANKLE_BACK: f32 = 0.13;
/// How far the toes point outward, in radians: it keeps the knees off the tank.
const TOES_OUT: f32 = 0.26;
/// How far the hands tip down over the bars, in radians.
const HANDS_DOWN: f32 = 0.35;
/// The middle of a held bar from the middle of the right palm: out of it, and toward the fingers.
const BAR_IN_PALM: Vec3 = Vec3::new(-0.028, 0.0, -0.028);

/// The rider of a motorcycle, with the bars turned `steer` radians to the left.
fn riding(spec: &Spec, steer: f32) -> Ride {
    let m3 = |v: Vec3| zs_core::math3::Vec3::new(v.x, v.y, v.z);
    let place = vehicle_mesh::seating(spec);
    let axle = Vec3::new(0.0, vehicle_mesh::wheel_radius(spec), -spec.wheelbase / 2.0);
    let turn = Quat::from_axis_angle(vehicle_mesh::rake(), steer);
    let palms = [0, 1].map(|side| {
        let (grip, along) = place.grips[side];
        let thumb = turn * -along;
        // In hand space the thumb is +y and the fingers point to -z.
        let back = (turn * Vec3::new(0.0, HANDS_DOWN.sin(), HANDS_DOWN.cos())).reject_from(thumb).normalize();
        let hand = Quat::from_mat3(&Mat3::from_cols(thumb.cross(back), thumb, back));
        let bar = if side == 0 { BAR_IN_PALM * Vec3::new(-1.0, 1.0, 1.0) } else { BAR_IN_PALM };
        let palm = axle + turn * (grip - axle) - hand * bar;
        zs_core::math3::Pose::new(zs_core::math3::Quat::from_array(hand.to_array()), m3(palm))
    });
    let feet = [-1.0, 1.0].map(|s| FootGoal {
        ankle: m3(Vec3::new(s * place.apart, place.rest.1 + ANKLE_UP, ANKLE_BACK - place.rest.0)),
        yaw: -s * TOES_OUT,
        weight: 1.0,
    });
    Ride { hips: m3(Vec3::new(0.0, place.seat.1 + HIPS_UP, -place.seat.0)), lean: place.lean + steer.abs() * 0.2, turn: steer * 0.8, palms, feet }
}

/// Sits the soldier on the motorcycle being ridden, hands on the bars as they turn.
fn seat_rider(
    driving: Res<Driving>,
    cars: Query<&Drivable>,
    player: Single<&Transform, (With<Player>, Without<BodyModel>)>,
    body: Single<(&SoldierBones, &mut Transform), With<BodyModel>>,
    mut bones: Query<&mut Transform, (Without<Player>, Without<BodyModel>)>,
) {
    let Some((entity, spec)) = driving.car.filter(|(_, spec)| spec.class == Class::Bike) else {
        return;
    };
    let Ok(car) = cars.get(entity) else {
        return;
    };
    let (skeleton, mut place) = body.into_inner();
    // The player's own frame turns with the camera; the rider's with the machine.
    let machine = stance(spec, &car.state);
    let turn = player.rotation.inverse();
    *place = Transform::from_translation(turn * (machine.translation - player.translation)).with_rotation(turn * machine.rotation) * body_stand();
    let pose = fp_rig::ride(&riding(spec, car.state.steer * spec.lock));
    write_bones(skeleton, &pose, |bone, turn, at| {
        if let Ok(mut transform) = bones.get_mut(bone) {
            transform.rotation = turn;
            if let Some(at) = at {
                transform.translation = at;
            }
        }
    });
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

/// Where the body stands: on its springs, tilted as they carry it.
fn stance(spec: &Spec, v: &Vehicle) -> Transform {
    let turn = Quat::from_rotation_y(v.yaw) * Quat::from_rotation_x(v.pitch.atan()) * Quat::from_rotation_z(v.roll.atan());
    Transform::from_xyz(v.position.x, v.height(spec), v.position.y).with_rotation(turn)
}

/// Cycles vehicle headlights Off -> Normal (LOW) -> High -> Off on `L` / touch `LIGHT` while driving.
fn toggle_headlights(
    mut commands: Commands,
    assets: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    driving: Res<Driving>,
    mut mode: ResMut<HeadlightMode>,
) {
    if driving.car.is_some() && keys.just_pressed(KeyCode::KeyL) {
        *mode = mode.next();
        commands.spawn((
            AudioPlayer::new(assets.load("audio/player/flashlight_click.ogg")),
            PlaybackSettings::DESPAWN,
        ));
    }
}

/// Puts each vehicle where it is, its wheels on the ground, and lights its lamps.
fn draw(
    time: Res<Time>,
    kit: Res<VehicleKit>,
    driving: Res<Driving>,
    mode: Res<HeadlightMode>,
    player: Single<&Player>,
    mut cars: Query<(Entity, &Drivable, &mut Transform, &mut Visibility, &Children)>,
    mut wheels: Query<(&mut Wheel, &mut Transform), Without<Drivable>>,
    mut lamps: Query<(&Lamp, &mut MeshMaterial3d<StandardMaterial>)>,
    mut beams: Query<(&mut SpotLight, &mut Transform, &mut Visibility), (With<HeadlightBeam>, Without<Drivable>, Without<Wheel>, Without<HeadlightFill>)>,
    mut fills: Query<(&mut PointLight, &mut Visibility), (With<HeadlightFill>, Without<Drivable>, Without<Wheel>, Without<HeadlightBeam>)>,
    tree: Query<&Children>,
    mut lit: Local<Option<Entity>>,
) {
    let you = player.body.position;
    let dt = time.delta_secs().min(MAX_STEP_SECONDS);
    let driven = driving.car.map(|(entity, _)| entity);
    for (entity, car, mut transform, mut visibility, children) in &mut cars {
        let v = &car.state;
        let shown = v.position.distance(you) < DRAW_RANGE;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        let mine = driven == Some(entity);
        if !shown || !(transform.set_if_neq(stance(car.spec, v)) || mine || *lit == Some(entity)) {
            continue;
        }
        for &child in children {
            if let Ok((mut wheel, mut place)) = wheels.get_mut(child) {
                if wheel.rolls {
                    wheel.spin = (wheel.spin - v.rolling[wheel.index / 2] * dt / wheel.radius) % std::f32::consts::TAU;
                }
                let steer = v.steer * car.spec.lock;
                place.translation.y = wheel.radius + v.squat[wheel.index].clamp(-0.14, 0.16);
                place.rotation = if car.spec.class == Class::Bike && wheel.index == 0 {
                    // It turns about the fork, which leans back.
                    Quat::from_axis_angle(vehicle_mesh::rake(), steer) * wheel.facing(0.0)
                } else {
                    wheel.facing(steer)
                };
            }
        }
        if mine || *lit == Some(entity) {
            let head_idx = if mine { *mode as usize } else { 0 };
            for child in tree.iter_descendants(entity) {
                if let Ok((lamp, mut material)) = lamps.get_mut(child) {
                    let want = match lamp.0 {
                        Slot::Head => &kit.head[head_idx],
                        _ => &kit.tail[if mine { 1 + usize::from(v.braking) } else { 0 }],
                    };
                    if material.0 != *want {
                        material.0 = want.clone();
                    }
                }
                if let Ok((mut spot, mut tf, mut vis)) = beams.get_mut(child) {
                    match if mine { *mode } else { HeadlightMode::Off } {
                        HeadlightMode::Off => {
                            vis.set_if_neq(Visibility::Hidden);
                        }
                        HeadlightMode::Normal => {
                            spot.intensity = 2_800_000.0;
                            spot.range = 36.0;
                            spot.inner_angle = 0.30;
                            spot.outer_angle = 0.62;
                            tf.rotation = Quat::from_rotation_x(-0.14);
                            vis.set_if_neq(Visibility::Inherited);
                        }
                        HeadlightMode::High => {
                            spot.intensity = 7_500_000.0;
                            spot.range = 75.0;
                            spot.inner_angle = 0.40;
                            spot.outer_angle = 0.78;
                            tf.rotation = Quat::from_rotation_x(-0.04);
                            vis.set_if_neq(Visibility::Inherited);
                        }
                    }
                }
                if let Ok((mut fill, mut vis)) = fills.get_mut(child) {
                    match if mine { *mode } else { HeadlightMode::Off } {
                        HeadlightMode::Off => {
                            vis.set_if_neq(Visibility::Hidden);
                        }
                        HeadlightMode::Normal => {
                            fill.intensity = 65_000.0;
                            fill.range = 9.0;
                            vis.set_if_neq(Visibility::Inherited);
                        }
                        HeadlightMode::High => {
                            fill.intensity = 140_000.0;
                            fill.range = 14.0;
                            vis.set_if_neq(Visibility::Inherited);
                        }
                    }
                }
            }
        }
    }
    *lit = driven;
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
    mode: Res<HeadlightMode>,
    cars: Query<&Drivable>,
    mut line: Single<&mut Text, With<VehicleLine>>,
) {
    let text = match (driving.car, driving.near) {
        (Some((entity, spec)), _) => cars.get(entity).map_or(String::new(), |car| {
            format!(
                "{}   {:.0} km/h   [L] LIGHTS: {}",
                spec.name,
                car.state.speed().abs() * 3.6,
                mode.label()
            )
        }),
        (None, Some(spec)) => format!("{}: E / DRIVE to get in", spec.name),
        _ => String::new(),
    };
    if line.0 != text {
        line.0 = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rider_reaches_the_bars_and_foot_rests_of_every_motorcycle() {
        for spec in SPECS.iter().filter(|s| s.class == Class::Bike) {
            for steer in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                let ride = riding(spec, steer * spec.lock);
                let pose = fp_rig::ride(&ride);
                for side in 0..2 {
                    assert!(pose.hand_miss[side] < 0.01, "{} steered {steer}: hand {side} is {} m off", spec.name, pose.hand_miss[side]);
                    assert!(pose.foot_miss[side] < 0.001, "{} steered {steer}: foot {side} is {} m off", spec.name, pose.foot_miss[side]);
                }
                assert!(pose.eye().y > spec.height, "{}: the rider looks over the bars", spec.name);
            }
        }
    }
}
