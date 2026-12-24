//! The vehicles' bodies, built in code: every model of `zs_core::vehicle::SPECS` gets its own
//! shape without a model file.
//!
//! In the mesh the nose points at -z (the game's forward) and `y` 0 is the road.

mod bike;
mod body;
mod shapes;

use bevy::prelude::*;
use zs_core::{Class, Spec};

use shapes::Build;
pub use bike::seating;
pub use shapes::{SLOTS, Slot, Soup};

pub fn wheel_radius(spec: &Spec) -> f32 {
    match (spec.class, spec.name) {
        (_, "Scooter") => 0.24,
        (_, "Dirt bike") => 0.34,
        (Class::Bike, _) => 0.31,
        (_, "SUV") => 0.37,
        (_, "4x4 pickup") => 0.43,
        (_, "Heavy duty") => 0.42,
        (Class::Car, _) => 0.32,
        (Class::Van, _) => 0.35,
        (Class::Pickup, _) => 0.37,
    }
}

/// Everything about one model that is drawn.
pub struct Model {
    /// In [`SLOTS`] order.
    pub body: [Soup; 5],
    /// One wheel about its own middle, its outer side to the right.
    pub wheel: Soup,
    /// A motorcycle's fork, bars and front mudguard, about the front axle.
    pub fork: [Soup; 5],
}

pub fn model(spec: &Spec) -> Model {
    let mut body = Build::default();
    let mut fork = Build::default();
    if spec.class == Class::Bike {
        bike::bike(spec, &mut body, &mut fork);
        fork = fork.about(shapes::at(0.0, wheel_radius(spec), spec.wheelbase / 2.0));
    } else {
        body::body(spec, &mut body);
    }
    Model { body: body.0, wheel: wheel(spec), fork: fork.0 }
}

fn wheel(spec: &Spec) -> Soup {
    let mut b = Build::default();
    let r = wheel_radius(spec);
    if spec.class == Class::Bike {
        bike::wheel(spec, r, &mut b);
    } else {
        body::wheel(spec, r, &mut b);
    }
    let [_, _, detail, _, _] = b.0;
    detail
}

/// The line a motorcycle's fork turns about.
pub fn rake() -> Vec3 {
    Vec3::new(0.0, 0.906, 0.423)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zs_core::SPECS;

    #[test]
    fn every_model_is_whole_and_light_enough() {
        for spec in SPECS {
            let m = model(spec);
            let count = |soups: &[Soup]| soups.iter().map(Soup::triangles).sum::<usize>();
            let wheels = if spec.class == Class::Bike { 2 } else { 4 };
            let total = count(&m.body) + count(&m.fork) + m.wheel.triangles() * wheels;
            println!("{:<13} {total} triangles, {} a wheel", spec.name, m.wheel.triangles());
            assert!((1_200..=4_500).contains(&total), "{}: {total} triangles", spec.name);
            assert!(!m.body[Slot::Head as usize].is_empty() || !m.fork[Slot::Head as usize].is_empty(), "{} has headlamps", spec.name);
            assert!(!m.body[Slot::Tail as usize].is_empty(), "{} has tail lamps", spec.name);
            for (p, n) in m.body.iter().chain(&m.fork).chain([&m.wheel]).flat_map(Soup::corners) {
                assert!(p.is_finite() && (n.length() - 1.0).abs() < 0.01, "{}: a corner at {p} faces {n}", spec.name);
            }
            // A fork is about its axle.
            let axle = Vec3::new(0.0, wheel_radius(spec), -spec.wheelbase / 2.0);
            let body = m.body.iter().flat_map(Soup::corners).map(|(p, _)| p);
            let all: Vec<Vec3> = body.chain(m.fork.iter().flat_map(Soup::corners).map(|(p, _)| p + axle)).collect();
            let reach = |axis: usize| all.iter().map(|p| p[axis].abs()).fold(0.0, f32::max);
            // The game's hit box is the size in the spec: what sticks out is mirrors and bumpers.
            assert!((reach(2) - spec.length / 2.0).abs() < 0.2, "{} is {} m long", spec.name, reach(2) * 2.0);
            assert!((reach(1) - spec.height).abs() < 0.25, "{} is {} m high", spec.name, reach(1));
        }
    }
}
