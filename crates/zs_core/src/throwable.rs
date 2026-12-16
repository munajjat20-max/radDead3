//! Things the player throws to pull zombies away: a brick or a bottle.
//!
//! A throw flies in an arc, stops at a wall that is taller than it is, and makes one noise where
//! it lands. Zombies hear that noise like any other (`Zombie::think`).

use crate::arena::Arena;
use crate::math::{Vec2, forward};
use crate::movement::Noise;

const GRAVITY: f32 = 9.8;
/// How far inside the room's outer wall a throw comes to rest, in metres.
const EDGE_MARGIN: f32 = 0.15;

/// How high the ground is at `at`: the top of the obstacle under it, or the floor.
pub fn surface_height(arena: &Arena, at: Vec2, height: f32) -> f32 {
    arena.surface_below(at, height)
}

/// What is thrown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        let to = self.position + self.velocity * dt;
        let rise_to = self.height + (self.rise - GRAVITY * dt) * dt;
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
        self.rise -= GRAVITY * dt;
        self.height += self.rise * dt;
        // What it comes down on: the floor or whatever is below it, not a roof above it.
        let floor = surface_height(arena, self.position, self.height + self.rise.abs() * dt + 0.05);
        (self.height <= floor).then(|| {
            self.height = floor;
            Noise {
                position: self.position,
                radius: self.kind.noise_radius(),
            }
        })
    }
}

/// How a throwing arm moves, from the start of the wind-up (0) to the hand back at rest (1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThrowPose {
    /// How far the hand is moved from where it rests, as (right, up, forward) in metres.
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

/// The arm at `progress` (0 to 1): drawn back and up, flung forward, then brought back.
pub fn throw_pose(progress: f32) -> ThrowPose {
    let p = progress.clamp(0.0, 1.0);
    // (progress, right, up, forward, tilt) the arm passes through.
    const KEYS: [(f32, f32, f32, f32, f32); 5] = [
        (0.0, 0.0, 0.0, 0.0, 0.0),
        (0.38, 0.06, 0.14, 0.12, 0.9),
        (0.5, 0.0, 0.02, -0.12, -0.2),
        (0.62, -0.03, -0.06, -0.3, -0.6),
        (1.0, 0.0, 0.0, 0.0, 0.0),
    ];
    let mut pose = [0.0; 4];
    for pair in KEYS.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if p <= to.0 {
            let t = ((p - from.0) / (to.0 - from.0)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            pose = [
                from.1 + (to.1 - from.1) * t,
                from.2 + (to.2 - from.2) * t,
                from.3 + (to.3 - from.3) * t,
                from.4 + (to.4 - from.4) * t,
            ];
            break;
        }
    }
    ThrowPose {
        offset: [pose[0], pose[1], pose[2]],
        tilt: pose[3],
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
        assert_eq!(throw_pose(1.0).tilt, 0.0);
    }

    #[test]
    fn it_cannot_leave_the_room() {
        let arena = Arena::new(10.0, vec![]);
        let throw = Thrown::new(Kind::Bottle, Vec2::new(0.0, 9.0), 1.6, 0.0, 0.2);
        let (landed, _) = fly(throw, &arena);
        assert!(landed.position.y >= -10.0 && landed.position.y <= 10.0);
    }
}
