//! The vehicles' bodies, built in code: side outlines pushed out across the width, so every
//! model of `zs_core::vehicle::SPECS` gets its own shape without a model file.
//!
//! In the mesh the nose points at -z (the game's forward) and `y` 0 is the road.

use bevy::prelude::*;
use bevy::render::mesh::PrimitiveTopology;
use bevy::render::render_asset::RenderAssetUsages;
use zs_core::{Class, Spec};

/// Which material a piece of body takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    Paint,
    Glass,
    Trim,
    Tyre,
    Head,
    Tail,
}

pub const SKINS: [Skin; 6] = [Skin::Paint, Skin::Glass, Skin::Trim, Skin::Tyre, Skin::Head, Skin::Tail];

#[derive(Default)]
pub struct Soup {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
}

impl Soup {
    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, out: Vec3) {
        let mut n = (b - a).cross(c - a).normalize_or_zero();
        let (mut b, mut c) = (b, c);
        if n.dot(out) < 0.0 {
            std::mem::swap(&mut b, &mut c);
            n = -n;
        }
        for p in [a, b, c] {
            self.positions.push(p.to_array());
            self.normals.push(n.to_array());
            self.uvs.push([p.x + p.z, p.y]);
        }
    }

    fn face(&mut self, q: [Vec3; 4], out: Vec3) {
        self.tri(q[0], q[1], q[2], out);
        self.tri(q[0], q[2], q[3], out);
    }

    /// A convex side outline of `(ahead, up)` points, `left` to `right` wide.
    fn prism(&mut self, outline: &[(f32, f32)], left: f32, right: f32) {
        let at = |x: f32, (ahead, up): (f32, f32)| Vec3::new(x, up, -ahead);
        let middle = outline.iter().fold(Vec3::ZERO, |sum, &p| sum + at(0.0, p)) / outline.len() as f32;
        let middle = middle + Vec3::X * (left + right) / 2.0;
        for (i, &a) in outline.iter().enumerate() {
            let b = outline[(i + 1) % outline.len()];
            let quad = [at(left, a), at(right, a), at(right, b), at(left, b)];
            let centre = (quad[0] + quad[1] + quad[2] + quad[3]) / 4.0;
            self.face(quad, centre - middle);
        }
        for (x, out) in [(left, Vec3::NEG_X), (right, Vec3::X)] {
            for pair in outline[1..].windows(2) {
                self.tri(at(x, outline[0]), at(x, pair[0]), at(x, pair[1]), out);
            }
        }
    }

    /// A box from `back` to `front` along the car and `bottom` to `top`.
    fn block(&mut self, back: f32, front: f32, bottom: f32, top: f32, left: f32, right: f32) {
        self.prism(&[(back, bottom), (front, bottom), (front, top), (back, top)], left, right);
    }

    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}

/// Where one wheel sits: `(across, ahead)` from the middle, and whether it steers.
pub struct Wheel {
    pub across: f32,
    pub ahead: f32,
    pub radius: f32,
    pub width: f32,
    pub front: bool,
}

pub fn wheels(spec: &Spec) -> Vec<Wheel> {
    let radius = match spec.class {
        Class::Car => 0.33,
        Class::Bike => 0.30,
        Class::Van => 0.36,
        Class::Pickup => 0.40,
    };
    let half = spec.wheelbase / 2.0;
    if spec.class == Class::Bike {
        return [(half, true), (-half, false)]
            .map(|(ahead, front)| Wheel { across: 0.0, ahead, radius, width: 0.13, front })
            .into();
    }
    let across = spec.width / 2.0 - 0.12;
    [(-across, half, true), (across, half, true), (-across, -half, false), (across, -half, false)]
        .map(|(across, ahead, front)| Wheel { across, ahead, radius, width: 0.24, front })
        .into()
}

/// The body without its wheels, one `Soup` per skin in [`SKINS`] order.
pub fn body(spec: &Spec) -> [Soup; 6] {
    let mut soups: [Soup; 6] = Default::default();
    match spec.class {
        Class::Car => car(spec, &mut soups),
        Class::Bike => bike(spec, &mut soups),
        Class::Van => van(spec, &mut soups),
        Class::Pickup => pickup(spec, &mut soups),
    }
    if spec.class != Class::Bike {
        lamps(spec, &mut soups);
    }
    soups
}

fn lamps(spec: &Spec, s: &mut [Soup; 6]) {
    let (l, w) = (spec.length / 2.0, spec.width / 2.0);
    let y = spec.height * 0.36;
    for side in [-1.0, 1.0] {
        let (a, b) = (side * (w - 0.42), side * (w - 0.14));
        s[Skin::Head as usize].block(l - 0.04, l + 0.02, y, y + 0.13, a.min(b), a.max(b));
        s[Skin::Tail as usize].block(-l - 0.02, -l + 0.04, y + 0.04, y + 0.17, a.min(b), a.max(b));
    }
    // Bumpers.
    s[Skin::Trim as usize].block(l - 0.08, l + 0.05, 0.32, 0.50, -w + 0.05, w - 0.05);
    s[Skin::Trim as usize].block(-l - 0.05, -l + 0.08, 0.32, 0.50, -w + 0.05, w - 0.05);
}

/// A cab: dark glass all round, a painted roof on top and painted pillars at the corners.
fn cabin(s: &mut [Soup; 6], sill: [f32; 2], roof: [f32; 2], low: f32, high: f32, half: f32) {
    s[Skin::Glass as usize].prism(
        &[(sill[0], low), (sill[1], low), (roof[1], high - 0.07), (roof[0], high - 0.07)],
        -half,
        half,
    );
    s[Skin::Paint as usize].block(roof[0] - 0.03, roof[1] + 0.03, high - 0.07, high, -half - 0.02, half + 0.02);
    let middle = (sill[0] + sill[1]) / 2.0;
    for x in [-half - 0.02, half - 0.05] {
        s[Skin::Paint as usize].block(middle - 0.06, middle + 0.06, low, high - 0.06, x, x + 0.07);
        for (foot, head) in [(sill[0], roof[0]), (sill[1], roof[1])] {
            let lean = if foot > middle { -0.09 } else { 0.09 };
            s[Skin::Paint as usize].prism(
                &[(foot, low), (foot + lean, low), (head + lean, high - 0.06), (head, high - 0.06)],
                x,
                x + 0.07,
            );
        }
    }
}

fn car(spec: &Spec, s: &mut [Soup; 6]) {
    let (l, w, h) = (spec.length / 2.0, spec.width / 2.0, spec.height);
    let belt = h * 0.60;
    s[Skin::Paint as usize].prism(
        &[(-l, 0.30), (l, 0.30), (l, belt * 0.72), (l * 0.45, belt), (-l * 0.85, belt), (-l, belt * 0.85)],
        -w,
        w,
    );
    // Where the cab starts and ends along the car, as shares of half its length.
    let (tail, nose, roof_tail, roof_nose) = match spec.name {
        "Hatchback" => (-0.97, 0.38, -0.86, 0.12),
        "SUV" => (-0.97, 0.36, -0.90, 0.14),
        "Coupe" => (-0.66, 0.26, -0.34, -0.04),
        "Sports" => (-0.60, 0.30, -0.26, 0.00),
        _ => (-0.64, 0.36, -0.42, 0.10),
    };
    cabin(s, [tail * l, nose * l], [roof_tail * l, roof_nose * l], belt, h, w - 0.14);
    if spec.name == "Sports" || spec.name == "Coupe" {
        s[Skin::Paint as usize].block(-l, -l + 0.22, belt + 0.10, belt + 0.14, -w + 0.1, w - 0.1);
        for x in [-w + 0.25, w - 0.31] {
            s[Skin::Trim as usize].block(-l + 0.06, -l + 0.16, belt * 0.9, belt + 0.1, x, x + 0.06);
        }
    }
}

fn van(spec: &Spec, s: &mut [Soup; 6]) {
    let (l, w, h) = (spec.length / 2.0, spec.width / 2.0, spec.height);
    let belt = h * 0.52;
    let front = l - if spec.name == "Old van" { 0.25 } else { 0.95 };
    s[Skin::Paint as usize].prism(&[(-l, 0.36), (l, 0.36), (l, belt * 0.78), (front, belt), (-l, belt)], -w, w);
    let cab = front - 1.25;
    cabin(s, [cab, front], [cab, front - 0.55], belt, h * 0.93, w - 0.05);
    match spec.name {
        "Minibus" | "Old van" => cabin(s, [-l + 0.05, cab], [-l + 0.12, cab], belt, h * 0.93, w - 0.05),
        "Camper" => {
            s[Skin::Paint as usize].block(-l, cab, belt, h * 0.86, -w, w);
            s[Skin::Paint as usize].block(-l, front - 0.2, h * 0.86, h, -w, w);
            s[Skin::Glass as usize].block(-l * 0.55, -l * 0.1, h * 0.62, h * 0.76, -w - 0.01, w + 0.01);
        }
        _ => s[Skin::Paint as usize].block(-l, cab, belt, h, -w, w),
    }
    if spec.name == "Delivery" {
        s[Skin::Trim as usize].block(-l - 0.01, cab - 0.3, h * 0.64, h * 0.70, -w - 0.015, w + 0.015);
    }
}

fn pickup(spec: &Spec, s: &mut [Soup; 6]) {
    let (l, w, h) = (spec.length / 2.0, spec.width / 2.0, spec.height);
    let belt = h * 0.60;
    let front = l - 1.25;
    let cab = front - if spec.name == "4x4 pickup" || spec.name == "Heavy duty" { 1.9 } else { 1.35 };
    s[Skin::Paint as usize].prism(&[(cab, 0.42), (l, 0.42), (l, belt * 0.85), (front, belt), (cab, belt)], -w, w);
    cabin(s, [cab, front], [cab + 0.05, front - 0.4], belt, h, w - 0.08);
    // The open bed: floor, two sides and the tailgate.
    s[Skin::Trim as usize].block(-l, cab, 0.45, 0.62, -w + 0.05, w - 0.05);
    for x in [-w, w - 0.08] {
        s[Skin::Paint as usize].block(-l, cab, 0.45, belt * 0.95, x, x + 0.08);
    }
    s[Skin::Paint as usize].block(-l, -l + 0.08, 0.45, belt * 0.9, -w, w);
    if spec.name == "4x4 pickup" {
        s[Skin::Trim as usize].block(cab - 0.14, cab - 0.06, belt, h, -w + 0.15, -w + 0.23);
        s[Skin::Trim as usize].block(cab - 0.14, cab - 0.06, belt, h, w - 0.23, w - 0.15);
        s[Skin::Trim as usize].block(cab - 0.14, cab - 0.06, h - 0.08, h, -w + 0.15, w - 0.15);
    }
}

fn bike(spec: &Spec, s: &mut [Soup; 6]) {
    let half = spec.wheelbase / 2.0;
    let seat = spec.height * 0.68;
    // Engine, tank and seat.
    s[Skin::Trim as usize].block(-half * 0.55, half * 0.45, 0.26, seat - 0.24, -0.14, 0.14);
    s[Skin::Paint as usize].prism(
        &[(-0.05, seat - 0.24), (half * 0.62, seat - 0.2), (half * 0.45, seat + 0.1), (0.0, seat + 0.05)],
        -0.16,
        0.16,
    );
    s[Skin::Tyre as usize].block(-half * 0.75, 0.02, seat - 0.08, seat + 0.03, -0.13, 0.13);
    s[Skin::Paint as usize].prism(
        &[(-half - 0.18, seat - 0.02), (-half * 0.6, seat - 0.18), (-half * 0.6, seat + 0.02)],
        -0.11,
        0.11,
    );
    // Forks, bars and lamps.
    for x in [-0.12, 0.08] {
        s[Skin::Trim as usize].prism(
            &[(half - 0.03, 0.3), (half + 0.04, 0.3), (half - 0.22, seat + 0.2), (half - 0.29, seat + 0.2)],
            x,
            x + 0.04,
        );
    }
    let bar = spec.width / 2.0;
    s[Skin::Trim as usize].block(half - 0.31, half - 0.25, seat + 0.18, seat + 0.23, -bar, bar);
    s[Skin::Head as usize].block(half - 0.18, half - 0.08, seat - 0.02, seat + 0.14, -0.09, 0.09);
    s[Skin::Tail as usize].block(-half - 0.2, -half - 0.16, seat - 0.06, seat, -0.07, 0.07);
    if spec.name == "Scooter" {
        s[Skin::Paint as usize].block(half * 0.5, half * 0.66, 0.3, seat + 0.05, -0.22, 0.22);
        s[Skin::Paint as usize].block(-half * 0.9, 0.0, 0.32, seat - 0.08, -0.2, 0.2);
    }
    if spec.name == "Sport bike" {
        s[Skin::Paint as usize].prism(
            &[(0.1, 0.3), (half * 0.7, 0.45), (half * 0.85, seat + 0.12), (0.15, seat - 0.15)],
            -0.2,
            0.2,
        );
    }
}
