//! Driving: how a car, motorcycle, van or pickup moves, and what it does to a zombie it hits.
//!
//! The model is the usual arcade "bicycle model" (after Marco Monster's *Car Physics for Games*):
//! forces along the car give `a = F / m`, the front wheels set how fast it turns, and the tyres
//! cancel sideways sliding only as hard as their grip allows, so heavy things push wide and a
//! handbrake lets the tail drift.
//!
//! shortcut: no weight transfer, gears or per-wheel suspension; add them if handling feels flat.

use crate::arena::Arena;
use crate::math::{Vec2, forward, right};

const G: f32 = 9.81;
/// Farthest a vehicle moves between two collision checks, in metres.
const SUBSTEP: f32 = 0.35;
/// Land lower than this is water to a driver, in metres: the nose stops there.
const SHORE: f32 = 0.2;
/// Air density times half, for drag `F = 0.5 * rho * CdA * v^2`.
const HALF_AIR: f32 = 0.6;
/// Rolling resistance as a share of weight.
const ROLLING: f32 = 0.015;
/// How fast the steering wheel moves, in full locks a second.
const STEER_RATE: f32 = 3.5;
/// Speed (m/s) at which steering lock is halved, so it is not twitchy when fast.
const STEER_FADE: f32 = 18.0;
/// Share of the grip left with the handbrake on.
const HANDBRAKE_GRIP: f32 = 0.3;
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
    /// Paint colour (sRGB).
    pub paint: [f32; 3],
}

/// `name class mass engine brake top_kmh wheelbase lock grip length width height paint`.
macro_rules! specs {
    ($($name:literal $class:ident $mass:literal $engine:literal $brake:literal $kmh:literal
       $base:literal $lock:literal $grip:literal $l:literal $w:literal $h:literal $paint:expr;)*) => {
        &[$(Spec { name: $name, class: Class::$class, mass: $mass, engine: $engine, brake: $brake,
                   top: $kmh / 3.6, wheelbase: $base, lock: $lock, grip: $grip,
                   length: $l, width: $w, height: $h, paint: $paint }),*]
    };
}

/// Every vehicle: five of each class.
pub const SPECS: &[Spec] = specs![
    "Hatchback" Car 1100.0 5200.0 10000.0 140.0 2.45 0.60 9.0 3.7 1.70 1.48 [0.62, 0.10, 0.08];
    "Sedan"     Car 1400.0 6600.0 12000.0 160.0 2.70 0.55 9.0 4.5 1.78 1.45 [0.10, 0.18, 0.38];
    "Coupe"     Car 1300.0 7800.0 13000.0 185.0 2.55 0.55 10.0 4.3 1.80 1.30 [0.75, 0.55, 0.08];
    "SUV"       Car 1900.0 8200.0 15000.0 150.0 2.75 0.55 8.0 4.6 1.92 1.75 [0.12, 0.25, 0.16];
    "Sports"    Car 1250.0 10500.0 15000.0 220.0 2.50 0.52 11.5 4.3 1.88 1.18 [0.80, 0.80, 0.82];
    "Scooter"   Bike 190.0 900.0 1800.0 85.0 1.30 0.75 7.5 1.8 0.70 1.15 [0.45, 0.65, 0.62];
    "Dirt bike" Bike 200.0 1900.0 2200.0 115.0 1.45 0.70 8.5 2.1 0.80 1.20 [0.80, 0.35, 0.05];
    "Cafe racer" Bike 260.0 2400.0 3000.0 160.0 1.40 0.62 9.5 2.1 0.75 1.10 [0.08, 0.20, 0.12];
    "Cruiser"   Bike 380.0 2900.0 3800.0 150.0 1.70 0.55 8.0 2.4 0.90 1.10 [0.05, 0.05, 0.06];
    "Sport bike" Bike 270.0 3600.0 3600.0 230.0 1.42 0.62 11.0 2.1 0.74 1.15 [0.70, 0.04, 0.05];
    "Panel van" Van 2300.0 7600.0 18000.0 130.0 3.30 0.55 7.0 5.2 2.00 2.30 [0.78, 0.78, 0.75];
    "Minibus"   Van 2500.0 7800.0 19000.0 130.0 3.40 0.55 6.5 5.4 2.02 2.35 [0.60, 0.62, 0.20];
    "Camper"    Van 2900.0 7800.0 20000.0 110.0 3.20 0.55 6.0 5.3 2.10 2.65 [0.80, 0.74, 0.62];
    "Delivery"  Van 3200.0 9000.0 23000.0 110.0 3.60 0.55 6.0 5.8 2.15 2.70 [0.45, 0.25, 0.12];
    "Old van"   Van 1800.0 5600.0 14000.0 115.0 2.60 0.60 7.0 4.4 1.85 2.00 [0.18, 0.42, 0.55];
    "Work pickup" Pickup 2000.0 8200.0 16000.0 150.0 3.10 0.55 8.0 5.0 1.90 1.80 [0.82, 0.82, 0.80];
    "Old pickup" Pickup 1700.0 6200.0 12000.0 125.0 2.90 0.60 7.5 4.6 1.80 1.75 [0.45, 0.16, 0.08];
    "4x4 pickup" Pickup 2300.0 10500.0 19000.0 160.0 3.20 0.52 8.5 5.3 2.00 1.95 [0.08, 0.09, 0.10];
    "Small pickup" Pickup 1400.0 5600.0 11000.0 135.0 2.65 0.62 8.0 4.2 1.65 1.60 [0.20, 0.36, 0.18];
    "Heavy duty" Pickup 3000.0 12500.0 25000.0 140.0 3.60 0.52 7.0 5.9 2.10 2.05 [0.40, 0.05, 0.05];
];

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

    /// Moves `dt` seconds over the land and the bridges of `arena`: up and down slopes, against
    /// walls and the vehicles in `others`, and never into water.
    pub fn drive(&mut self, input: Controls, spec: &Spec, arena: &Arena, others: &[(&'static Spec, Vehicle)], dt: f32) {
        let steps = (self.velocity.length() * dt / SUBSTEP).ceil().max(1.0) as usize;
        let step = dt / steps as f32;
        for _ in 0..steps {
            let before = *self;
            let nose = forward(self.yaw) * (spec.length / 2.0);
            let slope = (arena.footing(self.position + nose) - arena.footing(self.position - nose)) / spec.length;
            self.step(input, spec, slope, step);
            self.collide(arena, spec, others);
            let tip = forward(self.yaw) * (spec.length / 2.0 * self.speed().signum());
            if arena.footing(self.position + tip) < SHORE {
                *self = Vehicle { velocity: Vec2::ZERO, ..before };
            }
        }
    }

    /// Pushes the vehicle out of walls and other vehicles and takes away the speed into them.
    fn collide(&mut self, arena: &Arena, spec: &Spec, others: &[(&'static Spec, Vehicle)]) {
        let radius = spec.width / 2.0;
        let feet = arena.floor_at(self.position);
        let reach = spec.length / 2.0 - radius;
        for ahead in [reach, 0.0, -reach] {
            let centre = self.world(Vec2::new(0.0, ahead));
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
            self.position = self.position + push;
            let normal = push.normalized_or_zero();
            let into = self.velocity.dot(normal).min(0.0);
            self.velocity = self.velocity - normal * (into * 1.15);
            // A blow off centre turns the car.
            self.yaw += right(self.yaw).dot(normal) * ahead.signum() * -into * 0.012 * ahead.abs().min(1.0);
        }
    }

    /// Moves `dt` seconds. `slope` is the rise per metre ahead of the nose.
    pub fn step(&mut self, input: Controls, spec: &Spec, slope: f32, dt: f32) {
        let (nose, side) = (forward(self.yaw), right(self.yaw));
        let mut along = self.velocity.dot(nose);
        let mut across = self.velocity.dot(side);
        let throttle = input.throttle.clamp(-1.0, 1.0);

        // Engine: pulls less the nearer it is to top speed.
        let mut push = 0.0;
        let mut brake = 0.0;
        if throttle > 0.0 {
            if along < -0.5 {
                brake = spec.brake * throttle;
            } else {
                push = spec.engine * throttle * (1.0 - (along / spec.top).powi(2)).max(0.0);
            }
        } else if throttle < 0.0 {
            if along > 0.5 {
                brake = spec.brake * -throttle;
            } else if along > -spec.top * 0.2 {
                push = spec.engine * 0.5 * throttle;
            }
        }
        if input.handbrake {
            brake = brake.max(spec.brake * 0.5);
        }
        let weight = spec.mass * G;
        push -= weight * slope.clamp(-0.6, 0.6);
        along += push / spec.mass * dt;
        // Everything that only ever slows: brakes, tyres rolling, air. Never past standstill.
        let drag = HALF_AIR * spec.width * spec.height * 0.5 * along * along;
        let slow = (brake + weight * ROLLING + drag) / spec.mass * dt;
        along -= along.clamp(-slow, slow);

        self.steer += (input.steer.clamp(-1.0, 1.0) - self.steer).clamp(-STEER_RATE * dt, STEER_RATE * dt);
        let lock = spec.lock * self.steer / (1.0 + (along / STEER_FADE).powi(2));
        let grip = spec.grip * if input.handbrake { HANDBRAKE_GRIP } else { 1.0 };
        let mut turn = along / spec.wheelbase * lock.tan();
        // The tyres can only hold so much cornering: faster than that and it runs wide.
        let most = spec.grip * if input.handbrake { 1.5 } else { 1.0 } / along.abs().max(1.0);
        turn = turn.clamp(-most, most);

        let velocity = nose * along + side * across;
        self.yaw += turn * dt;
        let (nose, side) = (forward(self.yaw), right(self.yaw));
        along = velocity.dot(nose);
        across = velocity.dot(side);
        across -= across.clamp(-grip * dt, grip * dt);
        self.velocity = nose * along + side * across;
        self.position = self.position + self.velocity * dt;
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

    fn drive(spec: &Spec, controls: Controls, seconds: f32) -> Vehicle {
        let mut v = Vehicle::default();
        for _ in 0..(seconds * 60.0) as usize {
            v.step(controls, spec, 0.0, 1.0 / 60.0);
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
            v.step(back, s, 0.0, 1.0 / 60.0);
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
