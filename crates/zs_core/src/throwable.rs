//! Things the player throws to pull zombies away: a brick or a bottle.
//!
//! A throw flies in an arc, stops at a wall that is taller than it is, and makes one noise where
//! it lands. Zombies hear that noise like any other (`Zombie::think`).

use crate::arena::Arena;
use crate::math::{Vec2, forward};
use crate::movement::Noise;

const GRAVITY: f32 = 9.8;
/// Under water a thing keeps this much of its weight, and loses speed this fast, per second: a
/// brick sinks at about 1.2 m/s.
const WATER_WEIGHT: f32 = 0.6;
const WATER_DRAG: f32 = 5.0;
/// How far a thing that ended up under water is heard, in metres: a splash, no crash.
const SPLASH_NOISE: f32 = 10.0;
/// How far inside the room's outer wall a throw comes to rest, in metres.
const EDGE_MARGIN: f32 = 0.15;

/// How high the ground is at `at`: the top of the obstacle under it, or the floor.
pub fn surface_height(arena: &Arena, at: Vec2, height: f32) -> f32 {
    arena.surface_below(at, height)
}

/// What is thrown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A dull thud, heard fairly near.
    Brick,
    /// Glass breaking, heard from far.
    Bottle,
}

impl Kind {
    /// Speed it leaves the hand, in m/s.
    pub fn speed(self) -> f32 {
        match self {
            Self::Brick => 12.0,
            Self::Bottle => 14.0,
        }
    }

    /// How far the landing is heard, in metres.
    pub fn noise_radius(self) -> f32 {
        match self {
            Self::Brick => 18.0,
            Self::Bottle => 32.0,
        }
    }
}

/// A throw in the air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thrown {
    pub kind: Kind,
    /// Where it is on the ground.
    pub position: Vec2,
    /// How high above the floor, in metres.
    pub height: f32,
    velocity: Vec2,
    rise: f32,
}

impl Thrown {
    /// Thrown from `from` at `height`, looking along `yaw` and tilted up by `pitch` (radians).
    pub fn new(kind: Kind, from: Vec2, height: f32, yaw: f32, pitch: f32) -> Self {
        let speed = kind.speed();
        Self {
            kind,
            position: from,
            height,
            velocity: forward(yaw) * (speed * pitch.cos()),
            rise: speed * pitch.sin(),
        }
    }

    /// Flies one step. Returns the noise it makes on the step it lands, on the floor or on top
    /// of whatever it came down on.
    pub fn step(&mut self, dt: f32, arena: &Arena) -> Option<Noise> {
        let mut gravity = GRAVITY;
        if self.is_under_water(arena) {
            let keep = (-WATER_DRAG * dt).exp();
            self.velocity = self.velocity * keep;
            self.rise *= keep;
            gravity *= WATER_WEIGHT;
        }
        let to = self.position + self.velocity * dt;
        let rise_to = self.height + (self.rise - gravity * dt) * dt;
        match arena.first_obstacle(self.position, to, self.height, rise_to) {
            // Into a wall: stops dead and drops.
            Some((t, _)) => {
                self.position = self.position + (to - self.position) * (t * 0.98);
                self.velocity = Vec2::new(0.0, 0.0);
            }
            _ => self.position = to,
        }
        let limit = arena.half_extent() - EDGE_MARGIN;
        self.position = Vec2::new(
            self.position.x.clamp(-limit, limit),
            self.position.y.clamp(-limit, limit),
        );
        self.rise -= gravity * dt;
        self.height += self.rise * dt;
        // What it comes down on: the floor or whatever is below it, not a roof above it.
        let floor = surface_height(arena, self.position, self.height + self.rise.abs() * dt + 0.05);
        (self.height <= floor).then(|| {
            self.height = floor;
            Noise {
                position: self.position,
                radius: if self.is_under_water(arena) { SPLASH_NOISE } else { self.kind.noise_radius() },
            }
        })
    }

    /// Whether it is below the surface of the sea or a river.
    pub fn is_under_water(&self, arena: &Arena) -> bool {
        arena.water_depth(self.position, self.height) > 0.05
    }
}

/// How a throwing arm moves, from the start of the wind-up (0) to the hand back at rest (1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThrowPose {
    /// How far the hand is moved from where it rests, as (right, up, toward the camera) in metres.
    pub offset: [f32; 3],
    /// How far the hand is tilted back (positive) or forward (negative), in radians.
    pub tilt: f32,
    /// The thing has left the hand.
    pub released: bool,
}

/// Seconds a whole throw takes, from wind-up to the hand coming back.
pub const THROW_SECONDS: f32 = 0.75;
/// The moment in the throw, from 0 to 1, when the thing leaves the hand.
pub const RELEASE_AT: f32 = 0.5;

/// From here on in the throw the hand is below the view, and comes back up with the next thing.
pub const RELOADED_AT: f32 = 0.80;

/// (progress, right, up, toward the camera, tilt) the arm passes through in a throw.
const KEYS: [[f32; 5]; 6] = [
    [0.0, 0.0, 0.0, 0.0, 0.0],
    [0.34, 0.06, 0.14, 0.12, 0.9],
    [RELEASE_AT, 0.0, 0.05, -0.12, -0.2],
    [0.62, -0.05, -0.10, -0.30, -0.6],
    [RELOADED_AT, -0.02, -0.38, -0.05, -0.3],
    [1.0, 0.0, 0.0, 0.0, 0.0],
];

/// The arm at `progress` (0 to 1): drawn back and up, flung forward, dropped out of view, then
/// brought back.
pub fn throw_pose(progress: f32) -> ThrowPose {
    let p = progress.clamp(0.0, 1.0);
    let last = KEYS.len() - 1;
    let i = KEYS.windows(2).position(|pair| p <= pair[1][0]).unwrap_or(last - 1);
    let (from, to) = (KEYS[i], KEYS[i + 1]);
    let span = to[0] - from[0];
    let t = (p - from[0]) / span;
    // The speed at each key follows its neighbours, so the arm swings through the release
    // instead of stopping at every key; it is at rest at both ends.
    let speed = |key: usize, k: usize| {
        if key == 0 || key == last {
            0.0
        } else {
            (KEYS[key + 1][k] - KEYS[key - 1][k]) / (KEYS[key + 1][0] - KEYS[key - 1][0])
        }
    };
    let (t2, t3) = (t * t, t * t * t);
    let at = |k: usize| {
        from[k] * (2.0 * t3 - 3.0 * t2 + 1.0)
            + speed(i, k) * span * (t3 - 2.0 * t2 + t)
            + to[k] * (3.0 * t2 - 2.0 * t3)
            + speed(i + 1, k) * span * (t3 - t2)
    };
    ThrowPose {
        offset: [at(1), at(2), at(3)],
        tilt: at(4),
        released: p >= RELEASE_AT,
    }
}

impl Thrown {
    /// Where this throw would go: its path every `step` seconds until it lands (at most
    /// `limit` points), as ground position and height. The last point is the landing.
    pub fn preview(mut self, arena: &Arena, step: f32, limit: usize) -> Vec<(Vec2, f32)> {
        let mut points = vec![(self.position, self.height)];
        while points.len() < limit {
            let landed = self.step(step, arena).is_some();
            points.push((self.position, self.height));
            if landed {
                break;
            }
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{Aabb, Obstacle};

    fn fly(mut thrown: Thrown, arena: &Arena) -> (Thrown, Noise) {
        for _ in 0..600 {
            if let Some(noise) = thrown.step(1.0 / 60.0, arena) {
                return (thrown, noise);
            }
        }
        panic!("never landed");
    }

    #[test]
    fn a_throw_lands_ahead_and_makes_its_noise_there() {
        let arena = Arena::new(50.0, vec![]);
        // Yaw 0 faces -y.
        let throw = Thrown::new(Kind::Bottle, Vec2::new(0.0, 0.0), 1.6, 0.0, 0.3);
        let (_, noise) = fly(throw, &arena);
        assert!(noise.position.y < -8.0 && noise.position.x.abs() < 0.01, "{noise:?}");
        assert_eq!(noise.radius, Kind::Bottle.noise_radius());
    }

    #[test]
    fn a_bottle_is_heard_farther_than_a_brick() {
        assert!(Kind::Bottle.noise_radius() > Kind::Brick.noise_radius());
    }

    #[test]
    fn a_tall_wall_stops_it_and_low_cover_does_not() {
        let wall = |height| {
            Arena::new(
                50.0,
                vec![Obstacle {
                    bounds: Aabb::from_corners(Vec2::new(-5.0, -6.0), Vec2::new(5.0, -5.0)),
                    height,
                }],
            )
        };
        let throw = Thrown::new(Kind::Brick, Vec2::new(0.0, 0.0), 1.6, 0.0, 0.3);
        let (_, stopped) = fly(throw, &wall(3.0));
        assert!(stopped.position.y > -5.1, "got {:?}", stopped.position);
        let (_, over) = fly(throw, &wall(0.5));
        assert!(over.position.y < -6.0, "got {:?}", over.position);
    }

    #[test]
    fn it_comes_to_rest_on_top_of_low_cover_not_inside_it() {
        let arena = Arena::new(
            50.0,
            vec![Obstacle {
                bounds: Aabb::from_corners(Vec2::new(-5.0, -30.0), Vec2::new(5.0, -5.0)),
                height: 1.2,
            }],
        );
        let throw = Thrown::new(Kind::Brick, Vec2::new(0.0, 0.0), 2.4, 0.0, 0.2);
        let (landed, _) = fly(throw, &arena);
        assert!(landed.position.y < -5.0, "got {:?}", landed.position);
        assert_eq!(landed.height, 1.2, "it should sit on the cover");
    }

    #[test]
    fn the_preview_ends_where_the_throw_lands() {
        let arena = Arena::new(50.0, vec![]);
        let throw = Thrown::new(Kind::Bottle, Vec2::new(0.0, 0.0), 1.6, 0.0, 0.3);
        let points = throw.preview(&arena, 0.05, 200);
        assert_eq!(points[0].0, Vec2::new(0.0, 0.0));
        let (end, height) = *points.last().unwrap();
        assert_eq!(height, 0.0);
        let (landed, _) = fly(throw, &arena);
        assert!(end.distance(landed.position) < 1.0, "{end:?} vs {:?}", landed.position);
    }

    #[test]
    fn the_arm_draws_back_then_releases_then_returns() {
        assert_eq!(throw_pose(0.0).offset, [0.0, 0.0, 0.0]);
        assert!(!throw_pose(0.3).released && throw_pose(0.3).tilt > 0.3, "winding up");
        assert!(throw_pose(RELEASE_AT).released);
        assert!(throw_pose(0.62).offset[2] < -0.2, "flung forward");
        assert!(throw_pose(1.0).tilt.abs() < 1e-5);
        assert!(throw_pose(RELOADED_AT).offset[1] < -0.3, "out of view for the next one");
        // Fast at the release, and no jumps at 60 frames a second.
        let frame = 1.0 / 60.0 / THROW_SECONDS;
        let step = |p: f32| {
            let (a, b) = (throw_pose(p).offset, throw_pose(p + frame).offset);
            (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f32>().sqrt()
        };
        assert!(step(RELEASE_AT) > 0.02, "the arm stops at the release: {}", step(RELEASE_AT));
        let worst = (0..44).map(|f| step(f as f32 * frame)).fold(0.0, f32::max);
        assert!(worst < 0.07, "{worst} m in a frame");
    }

    #[test]
    fn it_sinks_slowly_in_water_and_is_hardly_heard() {
        let bed: Vec<u8> = (0..9).flat_map(|_| (-2.0_f32).to_le_bytes()).collect();
        let field = crate::water::WaterField::from_f32_le(&bed, 100.0, 0.0).expect("square grid");
        let lake = Arena::new(50.0, vec![]).with_ground(field, Vec2::new(50.0, 50.0));
        let mut throw = Thrown::new(Kind::Bottle, Vec2::new(0.0, 0.0), 1.6, 0.0, 0.3);
        let (mut under, mut fastest) = (0.0, 0.0_f32);
        let noise = loop {
            let before = throw.height;
            if let Some(noise) = throw.step(1.0 / 60.0, &lake) {
                break noise;
            }
            if throw.is_under_water(&lake) {
                under += 1.0 / 60.0;
                if under > 0.6 {
                    fastest = fastest.max((before - throw.height) * 60.0);
                }
            }
            assert!(under < 5.0, "it floats");
        };
        assert_eq!(throw.height, -2.0, "on the bed");
        assert!(under > 0.5 && fastest < 3.0, "{under} s going down, {fastest} m/s at the end");
        assert!(noise.radius < Kind::Brick.noise_radius());
    }

    #[test]
    fn it_cannot_leave_the_room() {
        let arena = Arena::new(10.0, vec![]);
        let throw = Thrown::new(Kind::Bottle, Vec2::new(0.0, 9.0), 1.6, 0.0, 0.2);
        let (landed, _) = fly(throw, &arena);
        assert!(landed.position.y >= -10.0 && landed.position.y <= 10.0);
    }
}
