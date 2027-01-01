//! Driving: how a car, motorcycle, van or pickup moves, and what it does to a zombie it hits.
//!
//! The body rides on a spring and damper at every wheel (heave, pitch and roll), and the load on
//! those springs is what the tyres of each axle can grip with. A tyre holds only so much force in
//! all directions together (the friction circle), so a front-heavy car runs wide, too much gas
//! pushes a rear-driven tail out, and a locked rear axle slides. After Marco Monster's *Car
//! Physics for Games*.
//!
//! `pitch` and `roll` are slopes (rise a metre), not angles, like the land under the wheels.
//!
//! shortcut: a vehicle never rolls over (its tilt stops at `MOST_TILT`), add it when wrecks can
//! be made while playing. Road and grass grip alike, change it when the arena knows its roads.

mod contact;

use std::cell::Cell;

use crate::arena::{Arena, STEP_UP};
use crate::math::{Vec2, forward, right};
use crate::solid::Solid;
use contact::{Contact, touch};

const G: f32 = 9.81;
/// Steps a second inside [`Vehicle::drive`], whatever the frame rate.
const STEPS: f32 = 120.0;
/// Farthest a vehicle moves between two collision checks, in metres.
const SUBSTEP: f32 = 0.25;
/// Share of vehicle height underwater at which the engine floods and stalls (50%).
const FLOOD_SUBMERSION: f32 = 0.50;
/// Air density times half, for drag `F = 0.5 * rho * CdA * v^2`.
const HALF_AIR: f32 = 0.6;
/// Rolling resistance as a share of weight.
const ROLLING: f32 = 0.015;

/// How fast the springs swing (radians a second), and how much of that the dampers take.
const SPRING: f32 = 9.5;
const DAMPING: f32 = 0.42;
/// How far a wheel moves up before the bump stop, and down before it hangs, in metres.
const TRAVEL: f32 = 0.12;
const DROOP: f32 = 0.14;
/// How much stiffer the bump stop is than the spring.
const BUMP_STOP: f32 = 20.0;
/// Most a wheel ever pushes, as a multiple of the weight it carries at rest.
const MOST_LOAD: f32 = 12.0;
/// Steepest a wheel climbs a kerb: rise per metre rolled.
const KERB: f32 = 1.2;
const MOST_TILT: f32 = 1.0;
/// How far a motorcycle leans on its stand.
const STAND_LEAN: f32 = 0.14;

/// How fast the steering wheel moves, in full locks a second.
const STEER_RATE: f32 = 3.5;
/// Slip (radians) at which the front and the rear tyres hold most. The front needs more, so a
/// vehicle runs wide before it spins.
const FRONT_SLIP: f32 = 0.15;
const REAR_SLIP: f32 = 0.11;
/// Share of the grip that gas and brake may use: the rest is left to steer with, as with traction
/// control and ABS. Without it full gas on a touch stick spins every strong car.
const TRACTION: f32 = 0.86;
const ANTI_LOCK: f32 = 0.96;
/// Share of the grip a locked, sliding tyre has.
const SLIDING: f32 = 0.75;
/// How much grip an axle loses, in shares, when its load doubles.
const LOAD_LOSS: f32 = 0.18;
/// Grip of the front tyres against the rear ones, so that the front lets go first.
const FRONT_GRIP: f32 = 0.92;
/// How much of a slide the front wheels steer into by themselves.
const CATCH: f32 = 0.8;
/// How far (radians) the handbrake lets the tail out before the front wheels catch it.
const TAIL_OUT: f32 = 0.6;
/// How hard stability control brakes a slide that goes on growing past that.
const STABILITY: f32 = 14.0;
/// Slower than this with no gas it is held still, as by a foot on the brake.
const HOLD_SPEED: f32 = 0.5;

/// Seconds without drive while the gear changes.
const SHIFT: f32 = 0.16;
/// Engine speed at top speed in top gear, as a share of the highest.
const CRUISE_REVS: f32 = 0.9;
/// Pull to spare at top speed in top gear, where a limiter then holds it.
const SPARE: f32 = 1.2;
/// Engine braking with no gas, as a share of the pull.
const ENGINE_BRAKE: f32 = 0.1;

/// How much of the speed into a wall comes back, and the friction along it.
const REBOUND: f32 = 0.18;
const SCRAPE: f32 = 0.35;

/// How long a body and a bumper are in contact, in seconds: turns an impulse into a force.
const CONTACT: f32 = 0.1;
/// How bouncy a zombie is against a bumper.
const BOUNCE: f32 = 0.2;
/// Force (N) a body shrugs off, and newtons per point of zombie health beyond it.
const HURT_FROM: f32 = 1000.0;
const NEWTONS_PER_HEALTH: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Car,
    Bike,
    Van,
    Pickup,
}

/// What one model of vehicle is like. Lengths in metres, mass in kg, forces in newtons.
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub name: &'static str,
    pub class: Class,
    /// Including the driver.
    pub mass: f32,
    /// Most push at the wheels, in first gear.
    pub engine: f32,
    pub brake: f32,
    /// Metres a second, flat out on the level.
    pub top: f32,
    pub wheelbase: f32,
    /// Full steering lock in radians.
    pub lock: f32,
    /// Sideways grip in m/s².
    pub grip: f32,
    pub length: f32,
    pub width: f32,
    pub height: f32,
    /// Share of the weight on the front wheels.
    pub front: f32,
    /// Share of the push that goes to the front wheels: 1 front drive, 0 rear, between: all four.
    pub drive: f32,
    /// Paint colour (sRGB).
    pub paint: [f32; 3],
}

/// `name class mass engine brake top_kmh wheelbase lock grip length width height front drive paint`.
macro_rules! specs {
    ($($name:literal $class:ident $mass:literal $engine:literal $brake:literal $kmh:literal
       $base:literal $lock:literal $grip:literal $l:literal $w:literal $h:literal $front:literal $drive:literal $paint:expr;)*) => {
        &[$(Spec { name: $name, class: Class::$class, mass: $mass, engine: $engine, brake: $brake,
                   top: $kmh / 3.6, wheelbase: $base, lock: $lock, grip: $grip,
                   length: $l, width: $w, height: $h, front: $front, drive: $drive, paint: $paint }),*]
    };
}

/// Every vehicle: five of each class.
pub const SPECS: &[Spec] = specs![
    "Hatchback" Car 1100.0 5200.0 10000.0 140.0 2.45 0.60 9.0 3.7 1.70 1.48 0.62 1.00 [0.62, 0.10, 0.08];
    "Sedan"     Car 1400.0 6600.0 12000.0 160.0 2.70 0.55 9.0 4.5 1.78 1.45 0.58 1.00 [0.10, 0.18, 0.38];
    "Coupe"     Car 1300.0 7800.0 13000.0 185.0 2.55 0.55 10.0 4.3 1.80 1.30 0.54 0.00 [0.75, 0.55, 0.08];
    "SUV"       Car 1900.0 8200.0 15000.0 150.0 2.75 0.55 8.0 4.6 1.92 1.75 0.55 0.40 [0.12, 0.25, 0.16];
    "Sports"    Car 1250.0 10500.0 15000.0 220.0 2.50 0.52 11.5 4.3 1.88 1.18 0.45 0.00 [0.80, 0.80, 0.82];
    "Scooter"   Bike 190.0 900.0 1800.0 85.0 1.30 0.75 7.5 1.8 0.70 1.15 0.46 0.00 [0.45, 0.65, 0.62];
    "Dirt bike" Bike 200.0 1900.0 2200.0 115.0 1.45 0.70 8.5 2.1 0.80 1.20 0.47 0.00 [0.80, 0.35, 0.05];
    "Cafe racer" Bike 260.0 2400.0 3000.0 160.0 1.40 0.62 9.5 2.1 0.75 1.10 0.48 0.00 [0.08, 0.20, 0.12];
    "Cruiser"   Bike 380.0 2900.0 3800.0 150.0 1.70 0.55 8.0 2.4 0.90 1.10 0.45 0.00 [0.05, 0.05, 0.06];
    "Sport bike" Bike 270.0 3600.0 3600.0 230.0 1.42 0.62 11.0 2.1 0.74 1.15 0.50 0.00 [0.70, 0.04, 0.05];
    "Panel van" Van 2300.0 7600.0 18000.0 130.0 3.30 0.55 7.0 5.2 2.00 2.30 0.55 1.00 [0.78, 0.78, 0.75];
    "Minibus"   Van 2500.0 7800.0 19000.0 130.0 3.40 0.55 6.5 5.4 2.02 2.35 0.54 1.00 [0.60, 0.62, 0.20];
    "Camper"    Van 2900.0 7800.0 20000.0 110.0 3.20 0.55 6.0 5.3 2.10 2.65 0.50 0.00 [0.80, 0.74, 0.62];
    "Delivery"  Van 3200.0 9000.0 23000.0 110.0 3.60 0.55 6.0 5.8 2.15 2.70 0.47 0.00 [0.45, 0.25, 0.12];
    "Old van"   Van 1800.0 5600.0 14000.0 115.0 2.60 0.60 7.0 4.4 1.85 2.00 0.50 0.00 [0.18, 0.42, 0.55];
    "Work pickup" Pickup 2000.0 8200.0 16000.0 150.0 3.10 0.55 8.0 5.0 1.90 1.80 0.56 0.00 [0.82, 0.82, 0.80];
    "Old pickup" Pickup 1700.0 6200.0 12000.0 125.0 2.90 0.60 7.5 4.6 1.80 1.75 0.57 0.00 [0.45, 0.16, 0.08];
    "4x4 pickup" Pickup 2300.0 10500.0 19000.0 160.0 3.20 0.52 8.5 5.3 2.00 1.95 0.55 0.45 [0.08, 0.09, 0.10];
    "Small pickup" Pickup 1400.0 5600.0 11000.0 135.0 2.65 0.62 8.0 4.2 1.65 1.60 0.56 0.00 [0.20, 0.36, 0.18];
    "Heavy duty" Pickup 3000.0 12500.0 25000.0 140.0 3.60 0.52 7.0 5.9 2.10 2.05 0.56 0.45 [0.40, 0.05, 0.05];
];

impl Spec {
    /// Height of the middle of the mass.
    fn mass_height(&self) -> f32 {
        self.height * if self.class == Class::Bike { 0.5 } else { 0.36 }
    }

    /// How far the middle of the mass is ahead of the middle of the vehicle.
    fn mass_ahead(&self) -> f32 {
        (self.front - 0.5) * self.wheelbase
    }

    /// Resistance to turning. With this value (close to a real car's) a push at one axle does not
    /// move the other, so each axle can stop its own sliding exactly.
    fn turn_inertia(&self) -> f32 {
        self.mass * self.wheelbase * self.wheelbase * self.front * (1.0 - self.front)
    }

    fn roll_inertia(&self) -> f32 {
        self.mass * (0.35 * self.width).powi(2)
    }

    /// Where a wheel is from the middle, `x` right and `y` ahead: front left, front right, rear
    /// left, rear right. A motorcycle's pairs share one place.
    pub fn wheel(&self, i: usize) -> Vec2 {
        let across = if self.class == Class::Bike { 0.0 } else { self.width / 2.0 - 0.15 };
        let ahead = self.wheelbase / 2.0;
        Vec2::new(if i % 2 == 0 { -across } else { across }, if i < 2 { ahead } else { -ahead })
    }

    fn air_drag(&self, speed: f32) -> f32 {
        HALF_AIR * self.width * self.height * 0.5 * speed * speed
    }

    /// The gear that reaches top speed, as a share of first: the lowest ratio.
    fn tallest(&self) -> f32 {
        let resist = self.air_drag(self.top) + self.mass * G * ROLLING;
        SPARE * resist / (self.engine * torque(CRUISE_REVS))
    }

    fn gears(&self) -> u8 {
        if self.class == Class::Bike { 6 } else { 5 }
    }

    /// How much gear `gear` (from 1) multiplies the pull, 1 in first.
    fn ratio(&self, gear: u8) -> f32 {
        self.tallest().powf(f32::from(gear - 1) / f32::from(self.gears() - 1))
    }

    /// Engine speed in `gear`, as a share of the highest.
    fn revs(&self, gear: u8, speed: f32) -> f32 {
        speed.abs() * CRUISE_REVS / self.top * self.ratio(gear) / self.tallest()
    }

    /// The corners of the body seen from above, the second half mirroring the first.
    fn outline(&self, at: &Vehicle) -> [Vec2; 8] {
        let (w, l) = (self.width / 2.0, self.length / 2.0);
        let cut = self.width * 0.2;
        [(-w + cut, l), (w - cut, l), (w, l - cut), (w, -l + cut), (w - cut, -l), (-w + cut, -l), (-w, -l + cut), (-w, l - cut)]
            .map(|(x, y)| at.world(Vec2::new(x, y)))
    }
}

/// The engine's pull at `revs` (a share of the highest), 1 at its best.
fn torque(revs: f32) -> f32 {
    // The clutch slips below a third.
    let revs = revs.max(0.33);
    if revs > 1.05 { 0.0 } else { 1.0 - 1.2 * (revs - 0.6).powi(2) }
}

/// How much of its grip a tyre uses at `slip` times the slip where it holds most.
fn tyre(slip: f32) -> f32 {
    if slip < 1.0 { slip * (1.5 - 0.5 * slip * slip) } else { 1.0 - 0.05 * (slip - 1.0).min(3.0) }
}

/// Whether a wheel at this `squat` is off the ground (a hair less than all the way down).
fn hangs(squat: f32) -> bool {
    squat < 0.001 - DROOP
}

/// Where a vehicle is and how it is moving.
#[derive(Debug, Clone, Copy, Default)]
pub struct Vehicle {
    pub position: Vec2,
    /// Metres a second over the ground.
    pub velocity: Vec2,
    /// Which way the nose points (see [`forward`]).
    pub yaw: f32,
    /// Where the front wheels point: -1 full right to 1 full left.
    pub steer: f32,
    /// Turning to the left, in radians a second.
    pub spin: f32,
    /// Height of the road under the middle of the mass, as the springs carry it, and its speed.
    height: f32,
    rise: f32,
    /// Rise a metre toward the nose and toward the right side.
    pub pitch: f32,
    pub roll: f32,
    pitch_rate: f32,
    roll_rate: f32,
    /// The ground under each wheel (see [`Spec::wheel`]).
    floor: [f32; 4],
    /// How far each wheel is pushed up into the body, in metres; less than 0 hangs down.
    pub squat: [f32; 4],
    /// How fast the front and the rear tyres roll, in m/s: 0 when locked.
    pub rolling: [f32; 2],
    /// 1 is first, 0 before it has been driven.
    gear: u8,
    /// Seconds left of the gear change.
    shifting: f32,
    /// The brake lights are on.
    pub braking: bool,
    placed: bool,
}

/// The driver's feet and hands.
#[derive(Debug, Clone, Copy, Default)]
pub struct Controls {
    /// 1 full gas; -1 brake, then reverse.
    pub throttle: f32,
    /// 1 full left, -1 full right.
    pub steer: f32,
    pub handbrake: bool,
}

impl Vehicle {
    pub fn parked(position: Vec2, yaw: f32) -> Self {
        Self { position, yaw, ..Self::default() }
    }

    /// Speed along the nose, negative in reverse.
    pub fn speed(&self) -> f32 {
        self.velocity.dot(forward(self.yaw))
    }

    /// Height of the road under the middle of the vehicle, as the springs carry it.
    pub fn height(&self, spec: &Spec) -> f32 {
        self.height - spec.mass_ahead() * self.pitch
    }

    /// Whether it still rolls, slides, turns or rocks: if not, nothing needs to be worked out.
    pub fn is_moving(&self) -> bool {
        self.velocity.length() > 0.03
            || [self.spin, self.rise, self.pitch_rate, self.roll_rate].iter().any(|rate| rate.abs() > 0.02)
    }

    /// Whether every wheel hangs clear of the ground.
    pub fn is_airborne(&self) -> bool {
        self.squat.iter().all(|&s| hangs(s))
    }

    /// Stands it still on the ground where it is.
    pub fn settle(&mut self, spec: &Spec, arena: &Arena) {
        self.floor = std::array::from_fn(|i| arena.floor_at(self.world(spec.wheel(i))));
        (self.pitch, self.roll) = self.ground_slope(spec);
        self.height = self.floor.iter().sum::<f32>() / 4.0 + spec.mass_ahead() * self.pitch;
        self.squat = [0.0; 4];
        (self.rise, self.pitch_rate, self.roll_rate) = (0.0, 0.0, 0.0);
        if spec.class == Class::Bike {
            self.roll = STAND_LEAN;
        }
        self.placed = true;
    }

    /// The rise a metre of the ground under the wheels, ahead and to the right.
    fn ground_slope(&self, spec: &Spec) -> (f32, f32) {
        let [fl, fr, rl, rr] = self.floor;
        let track = 2.0 * spec.wheel(1).x;
        let side = if track > 0.0 { (fr + rr - fl - rl) / (2.0 * track) } else { 0.0 };
        ((fl + fr - rl - rr) / (2.0 * spec.wheelbase), side)
    }

    /// Moves `dt` seconds over the land, shallow water, and bridges of `arena`: up and down
    /// slopes, against walls and the vehicles in `others`, which it shoves.
    ///
    /// Water physics:
    /// - Vehicles can drive into and reverse out of water freely while `<= 50%` submerged, with
    ///   progressive water drag slowing them down.
    /// - Once `> 50%` of the vehicle's height is submerged, the engine floods/stalls and the
    ///   vehicle can no longer move under its own power.
    pub fn drive(&mut self, input: Controls, spec: &Spec, arena: &Arena, others: &[(&'static Spec, Cell<Vehicle>)], dt: f32) {
        if dt <= 0.0 {
            return;
        }
        if !self.placed {
            self.settle(spec, arena);
        }
        let far = self.velocity.length() * dt;
        let steps = (dt * STEPS - 0.01).max(far / SUBSTEP).ceil().max(1.0) as usize;
        let near = arena.solids_round(self.position, (spec.length + spec.width) / 2.0 + far + 1.0);
        for _ in 0..steps {
            let step_dt = dt / steps as f32;
            let depth = arena.water_depth(self.position, self.height);
            let submersion = (depth / spec.height.max(0.5)).max(0.0);
            let flooded = submersion > FLOOD_SUBMERSION;
            // Flooded (>50% submerged): engine stalls (no throttle or reverse power).
            // Shallow (<=50% submerged): full drive & reverse with progressive water resistance.
            let active_input = if flooded {
                Controls {
                    throttle: 0.0,
                    handbrake: input.handbrake,
                    steer: input.steer,
                }
            } else if submersion > 0.02 {
                let power = (1.0 - 0.30 * submersion).clamp(0.65, 1.0);
                Controls {
                    throttle: input.throttle * power,
                    ..input
                }
            } else {
                input
            };
            self.step(active_input, spec, arena, step_dt);
            self.collide(spec, arena, &near, others);
            if depth > 0.02 {
                let drag_rate = if flooded { 6.0 } else { 2.0 * submersion };
                let drag = (-drag_rate * step_dt).exp();
                self.velocity = self.velocity * drag;
                self.spin *= drag;
                if flooded && self.velocity.length() < 0.08 {
                    self.velocity = Vec2::ZERO;
                    self.spin = 0.0;
                }
            }
        }
    }

    /// The lowest ground under the middle of its nose, its tail and its sides.
    fn lowest(&self, spec: &Spec, arena: &Arena) -> f32 {
        let (w, l) = (spec.width / 2.0, spec.length / 2.0);
        [(0.0, l), (0.0, -l), (w, 0.0), (-w, 0.0)]
            .map(|(x, y)| arena.footing(self.world(Vec2::new(x, y))))
            .into_iter()
            .fold(f32::INFINITY, f32::min)
    }

    /// The push of the engine along the nose for this much gas, changing gear as needed.
    fn engine(&mut self, spec: &Spec, throttle: f32, along: f32, dt: f32) -> f32 {
        self.gear = self.gear.max(1);
        self.shifting = (self.shifting - dt).max(0.0);
        if throttle < 0.0 {
            // Reverse, up to a fifth of the top speed.
            self.gear = 1;
            let share = along.min(0.0) / (spec.top * 0.2);
            return spec.engine * 0.5 * throttle * (1.0 - share * share).max(0.0);
        }
        let revs = spec.revs(self.gear, along);
        if self.shifting == 0.0 {
            // Later with more gas. The gap between up and down is wider than one gear.
            if self.gear < spec.gears() && revs > 0.55 + 0.37 * throttle {
                self.gear += 1;
                self.shifting = SHIFT;
            } else if self.gear > 1 && revs < 0.28 + 0.2 * throttle {
                self.gear -= 1;
                self.shifting = SHIFT;
            }
        }
        // A rider changes up with half the gas still on, or the tail would step out in a bend.
        let clutch = if self.shifting == 0.0 { 1.0 } else if spec.class == Class::Bike { 0.5 } else { 0.0 };
        let pull = clutch * spec.engine * spec.ratio(self.gear);
        if throttle > 0.0 { pull * throttle * torque(revs) * (4.0 * (spec.top - along)).clamp(0.0, 1.0) } else { -pull * ENGINE_BRAKE * revs.min(1.0) * along.signum() }
    }

    /// Pushes the ground up against the springs. Returns the load on each axle.
    fn suspend(&mut self, spec: &Spec, arena: &Arena, dt: f32) -> [f32; 2] {
        let climb = (self.velocity.length() * KERB + 0.5) * dt;
        let (mut loads, mut pitching, mut rolling) = ([0.0; 2], 0.0, 0.0);
        for i in 0..4 {
            let at = spec.wheel(i);
            let (x, y) = (at.x, at.y - spec.mass_ahead());
            let body = self.height + x * self.roll + y * self.pitch;
            let was = self.floor[i];
            let floor = arena.floor_at(self.world(at)).min(was + climb).max(body - DROOP);
            self.floor[i] = floor;
            let squat = floor - body;
            self.squat[i] = squat;
            if hangs(squat) {
                continue;
            }
            let closing = (floor - was) / dt - (self.rise + x * self.roll_rate + y * self.pitch_rate);
            let carries = spec.mass * 0.5 * if i < 2 { spec.front } else { 1.0 - spec.front };
            let stop = BUMP_STOP * (squat - TRAVEL).max(0.0);
            let push = G + SPRING * (SPRING * (squat + stop) + 2.0 * DAMPING * closing);
            let push = carries * push.clamp(0.0, MOST_LOAD * G);
            loads[i / 2] += push;
            pitching += push * y;
            rolling += push * x;
        }
        self.rise += ((loads[0] + loads[1]) / spec.mass - G) * dt;
        self.pitch_rate += pitching / spec.turn_inertia() * dt;
        self.roll_rate += rolling / spec.roll_inertia() * dt;
        loads
    }

    fn step(&mut self, input: Controls, spec: &Spec, arena: &Arena, dt: f32) {
        let loads = self.suspend(spec, arena, dt);
        let load = loads[0] + loads[1];
        let (nose, side) = (forward(self.yaw), right(self.yaw));
        let slope = self.ground_slope(spec);
        let slope = nose * slope.0.clamp(-1.0, 1.0) + side * slope.1.clamp(-1.0, 1.0);
        let downhill = slope * -load;
        self.velocity += downhill * (dt / spec.mass);
        let speed = self.velocity.length();
        self.velocity = self.velocity * (1.0 / (1.0 + spec.air_drag(speed) / speed.max(1.0) / spec.mass * dt));

        let throttle = input.throttle.clamp(-1.0, 1.0);
        let along = self.velocity.dot(nose);
        let across = self.velocity.dot(side);
        let slowing = if throttle > 0.0 { along < -0.5 } else { throttle < 0.0 && along > 0.5 };
        let hold = speed < HOLD_SPEED && (throttle == 0.0 || input.handbrake);
        self.braking = slowing || input.handbrake || hold;
        // Neither wheel of a motorcycle comes off the ground (no other class gets near this).
        let lift = 0.8 * load * spec.wheelbase / spec.mass_height();
        let mut push = self.engine(spec, if slowing { 0.0 } else { throttle }, along, dt).min(lift * spec.front);
        let mut brake = if slowing { (spec.brake * throttle.abs()).min(lift * (1.0 - spec.front)) } else { 0.0 };
        if hold {
            push = 0.0;
            brake = spec.mass * G;
        }
        brake += load * ROLLING;

        self.steer_wheels(input, spec, along, across, dt);
        let angle = self.steer * spec.lock;
        let axles = [(spec.front, spec.drive, FRONT_SLIP, FRONT_GRIP), (1.0 - spec.front, 1.0 - spec.drive, REAR_SLIP, 1.0)];
        let (mut force, mut turning) = (Vec2::ZERO, 0.0);
        for (i, (share, driven, best_slip, rubber)) in axles.into_iter().enumerate() {
            let (sin, cos) = if i == 0 { angle.sin_cos() } else { (0.0, 1.0) };
            let ahead = spec.wheel(i * 2).y - spec.mass_ahead();
            let drift = across - self.spin * ahead;
            // The hub's speed along the wheel and across it.
            let (roll, slip) = (along * cos - drift * sin, drift * cos + along * sin);
            // A vehicle with its weight at the back has wider tyres there.
            let made_for = if i == 0 { 0.5 } else { share.max(0.5) };
            let heavier = loads[i] / (spec.mass * G * made_for) - 1.0;
            let grip = rubber * spec.grip / G * loads[i] * (1.0 - LOAD_LOSS * heavier).clamp(0.5, 1.0);
            // The force that would stop the hub within this step: friction never does more.
            let stop_roll = roll.abs() * spec.mass * share / dt;
            let stop_slip = slip.abs() * spec.mass / (sin * sin + cos * cos / share) / dt;
            let push = push * driven;
            let locked = i == 1 && input.handbrake && !hold;
            let (fx, fy) = if locked {
                let slide = grip * SLIDING / roll.hypot(slip).max(0.01);
                (-roll.signum() * (roll.abs() * slide).min(stop_roll), -slip.signum() * (slip.abs() * slide).min(stop_slip))
            } else {
                let pull = push.clamp(-TRACTION * grip, TRACTION * grip);
                let most = grip * tyre(slip.abs().atan2(roll.abs() + 0.3) / best_slip);
                // The rear brakes get only what holding the tail in line leaves them.
                let spare = if i == 0 { grip } else { (grip * grip - most * most).max(0.0).sqrt() };
                let drag = (brake * loads[i] / load.max(1.0)).min(ANTI_LOCK * spare).min(stop_roll);
                let fx = (pull - drag * roll.signum()).clamp(-grip, grip);
                let left = (grip * grip - fx * fx).max(0.0).sqrt();
                (fx, -slip.signum() * most.min(left).min(stop_slip))
            };
            // Tyres given more than they can hold turn faster than the road goes by.
            let spinning = if push.abs() > TRACTION * grip * 1.02 { 1.35 } else { 1.0 };
            self.rolling[i] = if locked { 0.0 } else { roll * spinning };
            let sideways = fy * cos - fx * sin;
            force += nose * (fx * cos + fy * sin) + side * sideways;
            turning -= sideways * ahead;
        }
        self.velocity += force * (dt / spec.mass);
        self.spin += turning / spec.turn_inertia() * dt;
        if hold && self.velocity.length() < 0.05 && self.spin.abs() < 0.05 && slope.length() * G < spec.grip * 0.8 {
            (self.velocity, self.spin) = (Vec2::ZERO, 0.0);
        }

        // What pushes at the ground tips the body, whose mass is higher up.
        let tipping = (force + downhill) * (spec.mass_height() * dt);
        self.pitch_rate += tipping.dot(nose) / spec.turn_inertia();
        self.roll_rate += tipping.dot(side) / spec.roll_inertia();
        self.go(spec, dt);
    }

    fn steer_wheels(&mut self, input: Controls, spec: &Spec, along: f32, across: f32, dt: f32) {
        // Full stick is the tightest turn the tyres hold at this speed, not full lock.
        let tightest = (spec.wheelbase * spec.grip / (along * along).max(1.0)).atan() + FRONT_SLIP;
        let most = (tightest / spec.lock).min(1.0);
        let mut want = input.steer.clamp(-1.0, 1.0) * most;
        let bike = spec.class == Class::Bike;
        let mut caught = false;
        if along.abs().max(across.abs()) > 4.0 && along > -1.0 {
            let drift = (-across).atan2(along);
            let free = if input.handbrake { TAIL_OUT } else { REAR_SLIP };
            let over = drift - drift.clamp(-free, free);
            // The trail of a motorcycle's fork turns the wheel into a slide by itself.
            want += if bike { 1.5 } else { CATCH } * over / spec.lock;
            caught = over != 0.0;
            if over * self.spin < 0.0 {
                self.spin /= 1.0 + STABILITY * if bike { 4.0 } else { 1.0 } * over.abs() * dt;
            }
        }
        // A motorcycle has to lean before it turns.
        let quick = if bike && !caught { most * 0.5 } else { most.max(0.35) };
        let rate = STEER_RATE * quick * dt;
        self.steer += (want.clamp(-1.0, 1.0) - self.steer).clamp(-rate, rate);
    }

    /// Moves everything by its speed.
    fn go(&mut self, spec: &Spec, dt: f32) {
        let mass = Vec2::new(0.0, spec.mass_ahead());
        let middle = self.world(mass) + self.velocity * dt;
        let turned = self.spin * dt;
        self.yaw += turned;
        self.position = middle - forward(self.yaw) * mass.y;
        self.height += self.rise * dt;
        self.pitch += self.pitch_rate * dt;
        if spec.class == Class::Bike {
            // The rider leans it so that weight and cornering balance, and puts a foot down.
            let speed = self.speed();
            let lean = if speed.abs() < HOLD_SPEED { STAND_LEAN } else { (self.spin * speed / G).clamp(-1.0, 1.0) };
            self.roll += (lean - self.roll) * (1.0 - (-7.0 * dt).exp());
            self.roll_rate = 0.0;
        } else {
            self.roll += self.roll_rate * dt;
            // The same tilt seen from the turned body.
            (self.pitch, self.roll) = (self.pitch - self.roll * turned, self.roll + self.pitch * turned);
        }
        for (tilt, rate) in [(&mut self.pitch, &mut self.pitch_rate), (&mut self.roll, &mut self.roll_rate)] {
            if tilt.abs() > MOST_TILT {
                *tilt = tilt.clamp(-MOST_TILT, MOST_TILT);
                *rate = 0.0;
            }
        }
    }

    /// Pushes the vehicle out of walls and other vehicles, with the knock each gives.
    fn collide(&mut self, spec: &Spec, arena: &Arena, near: &[Solid], others: &[(&'static Spec, Cell<Vehicle>)]) {
        let feet = arena.floor_at(self.position);
        let reach = (spec.length + spec.width) / 2.0;
        // A few passes settle corners where two walls push in different directions.
        for _ in 0..3 {
            let mut clear = true;
            for solid in near {
                let Vec2 { x, y } = solid.half;
                if solid.top() <= feet + STEP_UP
                    || solid.base >= feet + spec.height
                    || solid.centre.distance(self.position) > reach + x + y
                {
                    continue;
                }
                let corners = [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| solid.to_world(Vec2::new(x, y)));
                let Some(hit) = touch(&spec.outline(self), &corners) else { continue };
                // On a slope a kerb at the nose is higher than the road under the middle.
                if solid.top() <= arena.ground(hit.point) + STEP_UP {
                    continue;
                }
                clear = false;
                self.position += hit.normal * hit.depth;
                self.knock(spec, hit, None);
            }
            for (theirs, cell) in others {
                let mut other = cell.get();
                if other.position.distance(self.position) > reach + (theirs.length + theirs.width) / 2.0 {
                    continue;
                }
                let Some(hit) = touch(&spec.outline(self), &theirs.outline(&other)) else { continue };
                clear = false;
                if !other.placed {
                    other.settle(theirs, arena);
                }
                let mine = theirs.mass / (spec.mass + theirs.mass);
                self.position += hit.normal * (hit.depth * mine);
                other.position -= hit.normal * (hit.depth * (1.0 - mine));
                self.knock(spec, hit, Some((theirs, &mut other)));
                cell.set(other);
            }
            if clear {
                break;
            }
        }
        let limit = arena.half_extent() - reach;
        self.position = Vec2::new(self.position.x.clamp(-limit, limit), self.position.y.clamp(-limit, limit));
    }

    /// The speed of the body at `point`, and where that is from the middle of the mass.
    fn motion_at(&self, spec: &Spec, point: Vec2) -> (Vec2, Vec2) {
        let arm = point - self.world(Vec2::new(0.0, spec.mass_ahead()));
        (self.velocity + Vec2::new(arm.y, -arm.x) * self.spin, arm)
    }

    /// A blow of `impulse` newton seconds, `arm` from the middle of the mass.
    fn push(&mut self, spec: &Spec, impulse: Vec2, arm: Vec2) {
        self.velocity += impulse * (1.0 / spec.mass);
        self.spin += (impulse.x * arm.y - impulse.y * arm.x) / spec.turn_inertia();
    }

    /// Takes away the speed into what it hit, gives a little back, and scrapes along it.
    fn knock(&mut self, spec: &Spec, hit: Contact, other: Option<(&Spec, &mut Vehicle)>) {
        let (mut speed, arm) = self.motion_at(spec, hit.point);
        let theirs = other.as_ref().map(|(their_spec, them)| (*their_spec, them.motion_at(their_spec, hit.point)));
        if let Some((_, (their_speed, _))) = theirs {
            speed -= their_speed;
        }
        let into = speed.dot(hit.normal);
        if into >= 0.0 {
            return;
        }
        // How easily the point gives way along `way`.
        let gives = |way: Vec2| {
            let ease = |spec: &Spec, arm: Vec2| 1.0 / spec.mass + (way.x * arm.y - way.y * arm.x).powi(2) / spec.turn_inertia();
            ease(spec, arm) + theirs.map_or(0.0, |(their_spec, (_, arm))| ease(their_spec, arm))
        };
        let bounce = if into < -1.0 { REBOUND } else { 0.0 };
        let straight = -into * (1.0 + bounce) / gives(hit.normal);
        let along = speed - hit.normal * into;
        let way = along.normalized_or_zero();
        let scrape = (along.length() / gives(way)).min(SCRAPE * straight);
        let impulse = hit.normal * straight - way * scrape;
        self.push(spec, impulse, arm);
        if let (Some((their_spec, them)), Some((_, (_, arm)))) = (other, theirs) {
            them.push(their_spec, -impulse, arm);
        }
    }

    /// Where a point is in the vehicle's frame: `x` to the right, `y` ahead.
    pub fn local(&self, point: Vec2) -> Vec2 {
        let d = point - self.position;
        Vec2::new(d.dot(right(self.yaw)), d.dot(forward(self.yaw)))
    }

    pub fn world(&self, local: Vec2) -> Vec2 {
        self.position + right(self.yaw) * local.x + forward(self.yaw) * local.y
    }

    /// Pushes a circle standing at `point` out of the body. `None` if it is not touching.
    pub fn push_out(&self, spec: &Spec, point: Vec2, radius: f32) -> Option<Vec2> {
        let p = self.local(point);
        let (hw, hl) = (spec.width / 2.0 + radius, spec.length / 2.0 + radius);
        if p.x.abs() >= hw || p.y.abs() >= hl {
            return None;
        }
        // Out through the nearest face.
        let out = if hw - p.x.abs() < hl - p.y.abs() {
            Vec2::new(hw.copysign(p.x), p.y)
        } else {
            Vec2::new(p.x, hl.copysign(p.y))
        };
        Some(self.world(out))
    }

    /// The hit box meets a zombie of `mass` kg moving at `theirs`. Returns what the blow did and
    /// takes the momentum off the vehicle (`a = F / m`, so a bike slows far more than a van).
    /// `None` if they are not touching or are not closing on each other.
    pub fn run_over(&mut self, spec: &Spec, at: Vec2, radius: f32, mass: f32, theirs: Vec2) -> Option<Blow> {
        let _touching = self.push_out(spec, at, radius)?;
        let relative = self.velocity - theirs;
        let speed = relative.length();
        if speed < 1.0 || relative.dot(at - self.position) <= 0.0 {
            return None;
        }
        let impulse = mass * spec.mass / (mass + spec.mass) * speed * (1.0 + BOUNCE);
        let direction = relative * (1.0 / speed);
        self.velocity = self.velocity - direction * (impulse / spec.mass);
        let force = impulse / CONTACT;
        Some(Blow {
            force,
            damage: ((force - HURT_FROM) / NEWTONS_PER_HEALTH).max(0.0),
            throw_speed: impulse / mass,
            direction,
        })
    }
}

/// What a bumper did to a zombie.
#[derive(Debug, Clone, Copy)]
pub struct Blow {
    /// Newtons.
    pub force: f32,
    /// Health to take off.
    pub damage: f32,
    /// How fast it is flung, in m/s.
    pub throw_speed: f32,
    pub direction: Vec2,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str) -> &'static Spec {
        SPECS.iter().find(|s| s.name == name).expect("named spec")
    }

    fn flat() -> Arena {
        Arena::new(20_000.0, Vec::new())
    }

    fn drive(spec: &Spec, controls: Controls, seconds: f32) -> Vehicle {
        let mut v = Vehicle::default();
        for _ in 0..(seconds * 60.0) as usize {
            v.drive(controls, spec, &flat(), &[], 1.0 / 60.0);
        }
        v
    }

    const GAS: Controls = Controls { throttle: 1.0, steer: 0.0, handbrake: false };

    #[test]
    fn five_of_every_class() {
        for class in [Class::Car, Class::Bike, Class::Van, Class::Pickup] {
            assert_eq!(SPECS.iter().filter(|s| s.class == class).count(), 5, "{class:?}");
        }
    }

    #[test]
    fn faster_models_are_faster_and_none_passes_its_top_speed() {
        assert!(drive(spec("Sports"), GAS, 8.0).speed() > drive(spec("Panel van"), GAS, 8.0).speed() + 8.0);
        for s in SPECS {
            let v = drive(s, GAS, 90.0).speed();
            assert!(v <= s.top && v > s.top * 0.5, "{} reaches {v} of {}", s.name, s.top);
        }
    }

    #[test]
    fn the_brake_stops_then_reverses() {
        let s = spec("Sedan");
        let mut v = drive(s, GAS, 5.0);
        let back = Controls { throttle: -1.0, ..Controls::default() };
        for _ in 0..600 {
            v.drive(back, s, &flat(), &[], 1.0 / 60.0);
        }
        assert!(v.speed() < -1.0 && v.speed() >= -s.top * 0.2 - 0.5, "{}", v.speed());
    }

    #[test]
    fn steering_left_turns_left() {
        let v = drive(spec("Sedan"), Controls { steer: 1.0, ..GAS }, 2.0);
        assert!(v.yaw > 0.3);
    }

    #[test]
    fn speed_and_weight_decide_the_blow() {
        let hit = |name: &str, speed: f32| {
            let s = spec(name);
            let mut v = Vehicle { velocity: forward(0.0) * speed, ..Vehicle::default() };
            let at = forward(0.0) * (s.length / 2.0);
            let blow = v.run_over(s, at, 0.3, 70.0, Vec2::ZERO).expect("touching");
            (blow, speed - v.speed())
        };
        let (slow, _) = hit("Sedan", 3.0);
        let (fast, _) = hit("Sedan", 15.0);
        assert!(slow.damage < crate::zombie::MAX_HEALTH && fast.damage > crate::zombie::MAX_HEALTH);
        assert!(hit("Delivery", 10.0).0.force > hit("Scooter", 10.0).0.force);
        assert!(hit("Scooter", 10.0).1 > hit("Delivery", 10.0).1 * 4.0, "a scooter slows far more");
    }

    #[test]
    fn a_still_car_hurts_nothing() {
        let s = spec("SUV");
        let mut v = Vehicle::default();
        assert!(v.run_over(s, Vec2::new(0.0, -2.0), 0.3, 70.0, Vec2::ZERO).is_none());
    }
}
