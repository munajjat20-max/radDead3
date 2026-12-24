//! Motorcycles: frame, engine, tank, seat and tail, and the fork that turns with the bars.

use std::f32::consts::TAU;

use bevy::prelude::*;
use zs_core::Spec;

use super::shapes::{Build, Face, Skin, at};
use super::{rake, wheel_radius};

/// Points along the machine as (ahead, up).
type Spot = (f32, f32);

fn both(b: &mut Build, skin: Skin, x: f32, path: &[Spot], radius: f32, sides: usize) {
    for s in [-1.0, 1.0] {
        let path: Vec<Vec3> = path.iter().map(|&(u, y)| at(s * x, y, u)).collect();
        b.tube(skin, &path, radius, sides);
    }
}

pub fn bike(spec: &Spec, b: &mut Build, fork: &mut Build) {
    let r = wheel_radius(spec);
    let half = spec.wheelbase / 2.0;
    let k = spec.height;
    // The steering head lies on the fork's line, up and back from the front axle.
    let up_fork = |up: f32| (half - (up - r) * rake().z / rake().y, up);
    let head = up_fork(k * 0.80);
    let rear = (-half, r);
    match spec.name {
        "Scooter" => scooter(spec, b, head, rear),
        "Dirt bike" => dirt(spec, b, head, rear),
        "Cafe racer" => cafe(spec, b, head, rear),
        "Cruiser" => cruiser(spec, b, head, rear),
        _ => sport(spec, b, head, rear),
    }
    front(spec, fork, up_fork);
}

/// Where the fork ends at the top.
fn fork_top(spec: &Spec) -> Spot {
    let up = spec.height * if spec.name == "Sport bike" { 0.80 } else { 0.88 };
    (spec.wheelbase / 2.0 - (up - wheel_radius(spec)) * rake().z / rake().y, up)
}

/// The bend and the outer end of one handlebar, swept up and back (`s` is -1 on the left).
fn handlebar(spec: &Spec, s: f32) -> [Vec3; 2] {
    let (bar, top) = (spec.width / 2.0 - 0.02, fork_top(spec));
    let (rise, sweep) = match spec.name {
        "Cruiser" => (0.16, -0.36),
        "Dirt bike" => (0.09, -0.08),
        "Scooter" => (0.05, -0.10),
        "Sport bike" => (-0.01, -0.10),
        _ => (-0.02, -0.12),
    };
    [at(s * bar * 0.55, top.1 + rise * 1.1, top.0 + sweep * 0.25), at(s * bar, top.1 + rise, top.0 + sweep)]
}

/// How the rider sits on a motorcycle, along the machine as (ahead, up).
pub struct Seating {
    /// The top of the seat under the rider.
    pub seat: Spot,
    /// How far the back leans forward, in radians.
    pub lean: f32,
    /// The top of the foot rests.
    pub rest: Spot,
    /// The middle of the feet to each side.
    pub apart: f32,
    /// The middle of each hand's hold on the bars and the way outward along it, left then right.
    pub grips: [(Vec3, Vec3); 2],
}

pub fn seating(spec: &Spec) -> Seating {
    let k = spec.height;
    let (seat, lean, rest, apart) = match spec.name {
        "Scooter" => ((-0.24, k * 0.61 + 0.05), 0.12, (0.18, 0.28), 0.10),
        "Dirt bike" => ((-0.14, k * 0.76 + 0.075), 0.42, (-0.10, 0.413), 0.23),
        "Cafe racer" => ((-0.26, k * 0.70 + 0.04), 0.72, (-0.14, 0.353), 0.23),
        "Cruiser" => ((-0.25, k * 0.60 + 0.04), 0.40, (0.32, 0.333), 0.26),
        _ => ((-0.20, k * 0.71 + 0.05), 1.00, (-0.16, 0.393), 0.23),
    };
    let grips = [-1.0, 1.0].map(|s| {
        let [bend, end] = handlebar(spec, s);
        let along = (end - bend).normalize();
        (end - along * 0.055, along)
    });
    Seating { seat, lean, rest, apart, grips }
}

/// The fork, front mudguard, headlamp, bars and mirrors.
fn front(spec: &Spec, b: &mut Build, up_fork: impl Fn(f32) -> Spot) {
    let (r, k, half) = (wheel_radius(spec), spec.height, spec.wheelbase / 2.0);
    let axle = (half, r);
    let bar = spec.width / 2.0 - 0.02;
    let name = spec.name;
    let top = fork_top(spec);
    let mid = up_fork(k * 0.60);
    // Bright inner legs, dark sliders, and the two yokes.
    both(b, Skin::Metal, 0.085, &[mid, top], 0.021, 7);
    both(b, Skin::Trim, 0.085, &[(axle.0 + 0.01, axle.1 - 0.03), mid], 0.03, 7);
    for y in [k * 0.70, top.1 - 0.02] {
        let (u, y) = up_fork(y);
        b.chunk(Skin::Trim, at(-0.12, y - 0.018, u - 0.05), at(0.12, y + 0.018, u + 0.04), 0.012);
    }
    b.tube(Skin::Metal, &[at(-0.11, axle.1, axle.0), at(0.11, axle.1, axle.0)], 0.014, 6);
    let guard = if name == "Dirt bike" { r + 0.17 } else { r + 0.035 };
    let (from, to) = match name {
        "Dirt bike" => (0.85, 2.05),
        "Cruiser" | "Scooter" => (0.35, 2.7),
        _ => (0.9, 2.5),
    };
    b.guard(Skin::Paint, axle, guard, if name == "Cruiser" { 0.085 } else { 0.065 }, from, to);
    for s in [-1.0, 1.0] {
        let [bend, grip] = handlebar(spec, s);
        b.tube(Skin::Metal, &[at(0.0, top.1 + 0.01, top.0), at(s * bar * 0.2, top.1 + 0.02, top.0), bend, grip], 0.013, 6);
        let along = (grip - bend).normalize();
        b.tube(Skin::Tyre, &[grip - along * 0.12, grip + along * 0.01], 0.016, 7);
        // Levers and mirrors.
        b.tube(Skin::Trim, &[grip - along * 0.13 + at(0.0, 0.0, 0.03), grip + at(0.0, -0.01, 0.06)], 0.007, 4);
        if name != "Dirt bike" {
            let stem = bend + at(s * 0.05, 0.16, 0.02);
            b.tube(Skin::Trim, &[bend, stem], 0.007, 4);
            b.lens(Skin::Trim, stem, Vec3::X * 0.055, Vec3::Y * 0.036, at(0.0, 0.0, 0.03), 0.8);
        }
    }
    let lamp = up_fork(k * 0.74);
    match name {
        "Sport bike" => {}
        "Dirt bike" => {
            // Number board with a small lamp in it.
            b.chunk(Skin::Paint, at(-0.11, lamp.1 - 0.12, lamp.0 + 0.06), at(0.11, lamp.1 + 0.13, lamp.0 + 0.10), 0.03);
            b.lens(Skin::Head, at(0.0, lamp.1 - 0.02, lamp.0 + 0.10), Vec3::X * 0.065, Vec3::Y * 0.05, at(0.0, 0.0, 0.03), 0.7);
        }
        _ => {
            let size = if name == "Cruiser" { 0.10 } else { 0.085 };
            b.turned(Skin::Metal, at(0.0, lamp.1, lamp.0 + 0.10), at(0.0, 0.0, 1.0), &[(-0.10, 0.0), (-0.07, size * 0.6), (0.02, size), (0.05, size)], 12);
            b.lens(Skin::Head, at(0.0, lamp.1, lamp.0 + 0.145), Vec3::X * size * 0.93, Vec3::Y * size * 0.93, at(0.0, 0.0, 0.025), 1.0);
            b.turned(Skin::Trim, at(0.0, top.1 + 0.05, top.0 + 0.05), Vec3::new(0.0, 0.7, 0.7), &[(-0.03, 0.045), (0.02, 0.045), (0.02, 0.0)], 9);
        }
    }
}

/// The parts at the back that every machine has.
fn back(spec: &Spec, b: &mut Build, tail: Spot, rear: Spot, pivot: Spot) {
    let r = wheel_radius(spec);
    both(b, Skin::Trim, 0.105, &[pivot, rear], 0.022, 6);
    b.tube(Skin::Metal, &[at(-0.13, rear.1, rear.0), at(0.13, rear.1, rear.0)], 0.014, 6);
    // The chain on the left.
    b.tube(Skin::Metal, &[at(-0.09, pivot.1 + 0.05, pivot.0 + 0.04), at(-0.09, rear.1 + 0.07, rear.0)], 0.009, 4);
    b.tube(Skin::Metal, &[at(-0.09, pivot.1 - 0.04, pivot.0 + 0.04), at(-0.09, rear.1 - 0.07, rear.0)], 0.009, 4);
    b.lens(Skin::Tail, at(0.0, tail.1, tail.0 - 0.01), Vec3::X * 0.06, Vec3::Y * 0.028, at(0.0, 0.0, -0.03), 0.6);
    let plate = (tail.0 - 0.02, (tail.1 - 0.17).max(r + 0.12));
    b.chunk(Skin::Plate, at(-0.09, plate.1 - 0.06, plate.0), at(0.09, plate.1 + 0.06, plate.0 - 0.01), 0.004);
    b.tube(Skin::Trim, &[at(0.0, tail.1, tail.0 + 0.05), at(0.0, plate.1, plate.0 + 0.004)], 0.012, 4);
    // The stand and the foot rests.
    b.tube(Skin::Metal, &[at(-0.10, pivot.1 - 0.05, pivot.0 + 0.1), at(-0.21, 0.02, pivot.0 - 0.06)], 0.011, 5);
    if spec.name != "Scooter" {
        let Seating { rest, apart, .. } = seating(spec);
        let end = apart + 0.05;
        b.tube(Skin::Trim, &[at(-end, rest.1 - 0.013, rest.0), at(end, rest.1 - 0.013, rest.0)], 0.013, 5);
    }
}

/// An engine: the case, and finned cylinders leaning `lean` radians forward of upright.
fn engine(b: &mut Build, at_: Spot, size: f32, cylinders: &[f32]) {
    let (u, y) = at_;
    b.pod(Skin::Trim, 0.0, &[(u - 0.21 * size, y, 0.03, 0.05), (u - 0.17 * size, y, 0.12, 0.11 * size), (u + 0.12 * size, y - 0.01, 0.13, 0.12 * size), (u + 0.17 * size, y, 0.04, 0.06)], 10);
    for s in [-1.0, 1.0] {
        b.turned(Skin::Metal, at(s * 0.12, y, u - 0.03), Vec3::X * s, &[(0.0, 0.10 * size), (0.035, 0.085 * size), (0.045, 0.0)], 12);
    }
    for &lean in cylinders {
        let up = at(0.0, lean.cos(), lean.sin());
        let foot = at(0.0, y + 0.06 * size, u + 0.02 * lean.signum());
        // Every fin is a step out and back in.
        let fins: Vec<(f32, f32)> = (0..4).flat_map(|i| [(i as f32 * 0.045, 0.062), (i as f32 * 0.045 + 0.006, 0.092), (i as f32 * 0.045 + 0.022, 0.092)]).map(|(a, r)| (a * size + 0.03, r * size)).collect();
        b.turned(Skin::Metal, foot, up, &fins, 8);
        b.turned(Skin::Trim, foot, up, &[(0.20 * size, 0.085 * size), (0.25 * size, 0.08 * size), (0.27 * size, 0.0)], 8);
    }
}

fn exhaust(b: &mut Build, x: f32, path: &[Spot], can: [Spot; 2], fat: f32) {
    let pipe: Vec<Vec3> = path.iter().enumerate().map(|(i, &(u, y))| at(if i == 0 { x * 0.4 } else { x }, y, u)).collect();
    b.tube(Skin::Metal, &pipe, 0.02, 7);
    let [a, c] = can.map(|(u, y)| at(x, y, u));
    let long = a.distance(c);
    b.turned(Skin::Metal, a, (c - a) / long, &[(-0.03, 0.02), (0.02, fat), (long - 0.02, fat), (long, fat * 0.7), (long - 0.02, 0.0)], 9);
}

fn scooter(spec: &Spec, b: &mut Build, head: Spot, rear: Spot) {
    let (r, k, half) = (wheel_radius(spec), spec.height, spec.wheelbase / 2.0);
    let seat = k * 0.61;
    // Leg shield, step-through floor and the round rear body.
    let shield: Vec<Vec<Vec3>> = [(head.0 + 0.02, head.1 + 0.02, 0.10), (head.0 + 0.06, head.1 - 0.12, 0.17), (head.0 + 0.03, 0.52, 0.20), (head.0 - 0.07, 0.34, 0.19), (head.0 - 0.18, 0.27, 0.17)]
        .iter()
        .map(|&(u, y, w)| [-1.0f32, -0.6, 0.0, 0.6, 1.0].map(|x| at(x * w, y, u - 0.07 * x * x)).to_vec())
        .collect();
    b.sheet(&shield, Face::From(at(0.0, 0.5, 0.0)), |_, _| Some(Skin::Paint));
    b.sheet(&shield, Face::To(at(0.0, 0.5, 0.0)), |_, _| Some(Skin::Trim));
    b.tube(Skin::Trim, &[at(0.0, head.1, head.0), at(0.0, 0.4, head.0 - 0.02), at(0.0, 0.28, head.0 - 0.14)], 0.045, 7);
    b.chunk(Skin::Trim, at(-0.17, 0.22, -0.12), at(0.17, 0.28, head.0 - 0.10), 0.02);
    b.pod(Skin::Paint, 0.0, &[(0.0, 0.42, 0.05, 0.08), (-0.05, 0.46, 0.13, 0.17), (-half * 0.6, 0.52, 0.18, 0.17), (-half - 0.10, 0.60, 0.14, 0.10), (-half - 0.25, 0.64, 0.05, 0.04)], 12);
    b.pod(Skin::Seat, 0.0, &[(0.02, seat - 0.03, 0.04, 0.02), (-0.02, seat, 0.11, 0.05), (-0.25, seat - 0.01, 0.14, 0.05), (-0.42, seat + 0.03, 0.13, 0.055), (-half - 0.08, seat + 0.03, 0.10, 0.05), (-half - 0.13, seat + 0.02, 0.03, 0.02)], 10);
    // Engine and fan case on the rear wheel, a shock, a carrier.
    b.pod(Skin::Trim, 0.13, &[(0.02, 0.27, 0.02, 0.03), (-0.06, 0.27, 0.06, 0.09), (-half, r + 0.02, 0.06, 0.10), (-half - 0.10, r + 0.02, 0.02, 0.04)], 8);
    b.tube(Skin::Metal, &[at(-0.12, r + 0.03, rear.0), at(-0.13, 0.52, rear.0 + 0.04)], 0.028, 7);
    exhaust(b, 0.20, &[(-0.1, 0.22), (-0.2, 0.2)], [(-0.3, 0.22), (-half - 0.22, 0.27)], 0.045);
    b.tube(Skin::Metal, &[at(-0.10, seat, -half - 0.08), at(-0.09, seat + 0.05, -half - 0.27), at(0.09, seat + 0.05, -half - 0.27), at(0.10, seat, -half - 0.08)], 0.011, 5);
    b.guard(Skin::Trim, rear, r + 0.03, 0.06, 1.3, 2.9);
    back(spec, b, (-half - 0.24, 0.62), rear, (-0.08, 0.27));
}

/// The bent tubes of an ordinary frame.
fn frame(b: &mut Build, skin: Skin, head: Spot, tail: Spot, pivot: Spot) {
    both(b, skin, 0.07, &[(head.0 - 0.02, head.1 - 0.05), (0.05, tail.1 - 0.10), tail], 0.019, 6);
    both(b, skin, 0.09, &[(head.0 - 0.01, head.1 - 0.10), (head.0 - 0.12, 0.30), (head.0 - 0.24, 0.20), (pivot.0, 0.20), pivot, (pivot.0 - 0.06, tail.1 - 0.09)], 0.019, 6);
}

fn dirt(spec: &Spec, b: &mut Build, head: Spot, rear: Spot) {
    let (k, half) = (spec.height, spec.wheelbase / 2.0);
    let seat = k * 0.76;
    let pivot = (-0.12, 0.42);
    frame(b, Skin::Metal, head, (-half + 0.02, seat - 0.02), pivot);
    engine(b, (0.06, 0.42), 1.0, &[0.12]);
    // Slim tank with wide shrouds, one long flat seat, a high tail.
    b.pod(Skin::Paint, 0.0, &[(head.0 - 0.04, seat + 0.02, 0.05, 0.06), (head.0 - 0.10, seat, 0.11, 0.10), (0.08, seat - 0.03, 0.10, 0.09), (-0.05, seat - 0.05, 0.05, 0.04)], 10);
    for s in [-1.0, 1.0] {
        let (u, y) = (head.0 - 0.02, seat - 0.02);
        let shroud = [at(s * 0.11, y + 0.07, u - 0.24), at(s * 0.17, y + 0.05, u + 0.06), at(s * 0.16, y - 0.26, u - 0.02), at(s * 0.11, y - 0.16, u - 0.22)];
        b.plate(Skin::Paint, shroud, at(0.0, y, u));
        b.plate(Skin::Trim, shroud, at(s * 9.0, y, u));
        b.plate(Skin::Plate, [at(s * 0.115, seat - 0.06, -0.20), at(s * 0.12, seat - 0.06, -0.48), at(s * 0.12, seat - 0.24, -0.42), at(s * 0.12, seat - 0.24, -0.24)], at(0.0, seat, -0.3));
    }
    b.pod(Skin::Seat, 0.0, &[(0.16, seat + 0.06, 0.04, 0.02), (0.08, seat + 0.05, 0.075, 0.045), (-0.35, seat + 0.03, 0.085, 0.045), (-half + 0.02, seat + 0.06, 0.07, 0.03), (-half - 0.04, seat + 0.06, 0.02, 0.01)], 9);
    b.pod(Skin::Paint, 0.0, &[(-half + 0.14, seat, 0.05, 0.02), (-half - 0.05, seat + 0.03, 0.08, 0.02), (-half - 0.32, seat + 0.08, 0.05, 0.012), (-half - 0.34, seat + 0.08, 0.01, 0.005)], 8);
    b.tube(Skin::Metal, &[at(0.0, 0.45, pivot.0 - 0.08), at(0.0, seat - 0.08, -0.20)], 0.035, 8);
    exhaust(b, 0.12, &[(0.16, 0.62), (0.26, 0.50), (0.12, 0.46), (-0.2, 0.60)], [(-0.25, 0.64), (-half - 0.05, 0.76)], 0.05);
    back(spec, b, (-half - 0.28, seat + 0.05), rear, pivot);
}

fn cafe(spec: &Spec, b: &mut Build, head: Spot, rear: Spot) {
    let (k, half, r) = (spec.height, spec.wheelbase / 2.0, wheel_radius(spec));
    let seat = k * 0.70;
    let pivot = (-0.16, 0.36);
    frame(b, Skin::Trim, head, (-half - 0.02, seat - 0.03), pivot);
    engine(b, (0.05, 0.36), 1.1, &[0.22]);
    // A long tank, a thin seat that ends in a hump.
    b.pod(Skin::Paint, 0.0, &[(head.0 - 0.03, seat + 0.04, 0.05, 0.06), (head.0 - 0.09, seat + 0.05, 0.13, 0.11), (0.10, seat + 0.04, 0.14, 0.11), (-0.08, seat, 0.09, 0.06), (-0.13, seat - 0.01, 0.04, 0.03)], 12);
    b.pod(Skin::Seat, 0.0, &[(-0.07, seat, 0.05, 0.02), (-0.13, seat, 0.10, 0.04), (-0.48, seat, 0.11, 0.04), (-0.52, seat, 0.05, 0.02)], 9);
    b.pod(Skin::Paint, 0.0, &[(-0.42, seat + 0.02, 0.05, 0.04), (-0.48, seat + 0.04, 0.11, 0.07), (-half - 0.10, seat + 0.04, 0.10, 0.06), (-half - 0.22, seat + 0.03, 0.03, 0.025)], 10);
    both(b, Skin::Metal, 0.12, &[(rear.0 + 0.02, r + 0.05), (rear.0 + 0.12, seat - 0.05)], 0.026, 7);
    for s in [-1.0, 1.0] {
        exhaust(b, s * 0.15, &[(0.15, 0.56), (0.32, 0.42), (0.22, 0.22), (-0.15, 0.22)], [(-0.2, 0.22), (-half - 0.2, 0.30)], 0.042);
    }
    b.guard(Skin::Metal, rear, r + 0.03, 0.065, 1.0, 2.7);
    back(spec, b, (-half - 0.20, seat + 0.02), rear, pivot);
}

fn cruiser(spec: &Spec, b: &mut Build, head: Spot, rear: Spot) {
    let (k, half, r) = (spec.height, spec.wheelbase / 2.0, wheel_radius(spec));
    let seat = k * 0.60;
    let pivot = (-0.30, 0.32);
    frame(b, Skin::Trim, head, (-half + 0.05, seat - 0.06), pivot);
    engine(b, (0.0, 0.34), 1.35, &[-0.4, 0.4]);
    // A teardrop tank, a low stepped seat, deep mudguards and saddle bags.
    b.pod(Skin::Paint, 0.0, &[(head.0 - 0.02, k * 0.74, 0.06, 0.06), (head.0 - 0.10, k * 0.74, 0.16, 0.11), (0.12, k * 0.69, 0.15, 0.10), (-0.08, k * 0.63, 0.07, 0.05), (-0.14, k * 0.61, 0.02, 0.02)], 12);
    b.pod(Skin::Seat, 0.0, &[(-0.05, seat, 0.05, 0.02), (-0.12, seat - 0.01, 0.13, 0.05), (-0.36, seat - 0.02, 0.17, 0.055), (-0.46, seat + 0.06, 0.15, 0.08), (-half + 0.02, seat + 0.11, 0.11, 0.045), (-half - 0.05, seat + 0.11, 0.03, 0.015)], 10);
    b.guard(Skin::Paint, rear, r + 0.05, 0.11, 0.7, 3.0);
    for s in [-1.0, 1.0] {
        b.chunk(Skin::Seat, at(s * 0.15, 0.36, -half - 0.24), at(s * 0.31, 0.64, -half + 0.22), 0.05);
        b.chunk(Skin::Metal, at(s * 0.30, 0.50, -half - 0.03), at(s * 0.318, 0.55, -half + 0.03), 0.004);
        exhaust(b, 0.19, &[(0.10 * s, 0.56), (0.20 + 0.06 * s, 0.40 - 0.04 * s), (0.05, 0.25 - 0.06 * s)], [(-0.05, 0.25 - 0.06 * s), (-half - 0.35, 0.25 - 0.06 * s)], 0.04);
    }
    // Sissy bar.
    b.tube(Skin::Metal, &[at(-0.10, seat, -half - 0.02), at(-0.09, seat + 0.36, -half - 0.12), at(0.09, seat + 0.36, -half - 0.12), at(0.10, seat, -half - 0.02)], 0.012, 5);
    back(spec, b, (-half - 0.36, 0.58), rear, pivot);
}

fn sport(spec: &Spec, b: &mut Build, head: Spot, rear: Spot) {
    let (k, half, r) = (spec.height, spec.wheelbase / 2.0, wheel_radius(spec));
    let seat = k * 0.71;
    let pivot = (-0.18, 0.40);
    frame(b, Skin::Trim, head, (-half + 0.02, seat), pivot);
    engine(b, (0.08, 0.38), 1.15, &[]);
    b.pod(Skin::Paint, 0.0, &[(head.0 - 0.04, seat + 0.06, 0.06, 0.05), (head.0 - 0.12, seat + 0.08, 0.16, 0.11), (0.06, seat + 0.05, 0.15, 0.11), (-0.09, seat - 0.02, 0.07, 0.06), (-0.14, seat - 0.03, 0.03, 0.03)], 12);
    // The fairing: a shell on each side from the nose down round the engine.
    let u = head.0;
    for s in [-1.0, 1.0] {
        let shell: Vec<Vec<Vec3>> = [
            [(u + 0.30, 0.80, 0.03), (u + 0.18, 0.90, 0.10), (u - 0.02, 0.95, 0.15)],
            [(u + 0.31, 0.74, 0.05), (u + 0.14, 0.76, 0.17), (u - 0.18, 0.80, 0.19)],
            [(u + 0.22, 0.66, 0.08), (u + 0.04, 0.62, 0.20), (u - 0.36, 0.62, 0.20)],
            [(u - 0.02, 0.46, 0.13), (u - 0.12, 0.43, 0.20), (u - 0.55, 0.42, 0.19)],
            [(u - 0.10, 0.26, 0.09), (u - 0.20, 0.22, 0.17), (u - 0.66, 0.25, 0.17)],
        ]
        .iter()
        .map(|row| row.iter().map(|&(u, y, x)| at(s * x, y * k / 1.15, u)).collect())
        .collect();
        b.sheet(&shell, Face::From(at(0.0, 0.6, u - 0.2)), |_, _| Some(Skin::Paint));
        b.sheet(&shell, Face::To(at(0.0, 0.6, u - 0.2)), |_, _| Some(Skin::Trim));
        b.lens(Skin::Head, at(s * 0.075, 0.775 * k / 1.15, u + 0.27), Vec3::new(0.055, 0.0, s * 0.035), Vec3::new(s * 0.012, 0.024, 0.0), at(s * 0.01, 0.0, 0.03), 0.8);
    }
    let y = k / 1.15;
    b.plate(Skin::Paint, [at(-0.05, 0.74 * y, u + 0.31), at(0.05, 0.74 * y, u + 0.31), at(0.03, 0.80 * y, u + 0.30), at(-0.03, 0.80 * y, u + 0.30)], Vec3::ZERO);
    let screen: Vec<Vec<Vec3>> = [(u + 0.295, 0.80, 0.035), (u + 0.18, 0.93, 0.11), (u + 0.02, 1.03, 0.12)]
        .iter()
        .map(|&(u, up, w)| [-1.0f32, -0.5, 0.0, 0.5, 1.0].map(|x| at(x * w, up * y + 0.02 * (1.0 - x * x), u - 0.07 * x * x)).to_vec())
        .collect();
    b.sheet(&screen, Face::From(at(0.0, 0.7, u - 0.2)), |_, _| Some(Skin::Glass));
    b.pod(Skin::Seat, 0.0, &[(-0.08, seat - 0.02, 0.05, 0.02), (-0.15, seat, 0.12, 0.04), (-0.38, seat + 0.03, 0.12, 0.035), (-0.42, seat + 0.03, 0.05, 0.02)], 9);
    b.pod(Skin::Paint, 0.0, &[(-0.30, seat - 0.02, 0.06, 0.04), (-0.42, seat + 0.06, 0.11, 0.07), (-half - 0.05, seat + 0.13, 0.08, 0.045), (-half - 0.26, seat + 0.18, 0.03, 0.02)], 10);
    exhaust(b, 0.14, &[(0.2, 0.42), (0.26, 0.24), (0.0, 0.2), (-0.25, 0.28)], [(-0.3, 0.32), (-half - 0.02, 0.56)], 0.055);
    b.guard(Skin::Trim, rear, r + 0.03, 0.08, 1.2, 2.4);
    back(spec, b, (-half - 0.25, seat + 0.15), rear, pivot);
}

pub fn wheel(spec: &Spec, r: f32, b: &mut Build) {
    const SIDES: usize = 18;
    let (o, x) = (Vec3::ZERO, Vec3::X);
    let half = match spec.name {
        "Cruiser" => 0.075,
        "Dirt bike" => 0.05,
        _ => 0.06,
    };
    let rim = r * 0.74;
    b.turned(Skin::Tyre, o, x, &[(-half * 0.6, rim), (-half, r * 0.88), (0.0, r), (half, r * 0.88), (half * 0.6, rim)], SIDES);
    b.hollow(Skin::Metal, o, x, &[(half * 0.6, rim), (0.0, rim * 0.9), (-half * 0.6, rim)], SIDES);
    b.turned(Skin::Trim, o, x, &[(-0.06, 0.0), (-0.06, 0.035), (0.06, 0.035), (0.06, 0.0)], 10);
    // Brake disc.
    for side in [-1.0, 1.0] {
        b.turned(Skin::Metal, x * 0.05 * side, x * side, &[(0.0, r * 0.42), (0.002, r * 0.30)], 14);
    }
    let wires = matches!(spec.name, "Dirt bike" | "Cafe racer" | "Cruiser");
    let count = if wires { 20 } else { 6 };
    for k in 0..count {
        let turn = k as f32 / count as f32 * TAU;
        let out = |turn: f32| Vec3::new(0.0, turn.sin(), turn.cos());
        let (foot, wide) = if wires { (x * 0.04 * if k % 2 == 0 { 1.0 } else { -1.0 }, 0.004) } else { (Vec3::ZERO, 0.016) };
        // Wires cross each other a little, as laced ones do.
        let from = out(turn + if wires { 0.7 * if k % 4 < 2 { 1.0 } else { -1.0 } } else { 0.0 }) * 0.03 + foot;
        b.tube(Skin::Metal, &[from, out(turn) * rim * 0.95], wide, if wires { 3 } else { 5 });
    }
}
