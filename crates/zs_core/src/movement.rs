//! First-person movement (walking, sprinting, jumping, swimming), noise and camera bob.

use std::f32::consts::PI;

use crate::arena::Arena;

/// How far the feet follow the land up or down a slope in one step, in metres. Beyond it they fall.
const GROUND_SNAP: f32 = 0.45;
/// How fast a swimmer rises or dives, in m/s, and how fast the water changes that, in m/s².
const SWIM_RISE: f32 = 1.3;
const WATER_GRIP: f32 = 14.0;
/// Highest thing over the water a swimmer hauls out onto, in metres: a jetty, not a bridge.
const HAUL_OUT: f32 = 0.8;
use crate::math::{Vec2, forward, right};
use crate::water::{WaterConfig, WaterEffect, Wetness};

/// How fast the player is moving on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gait {
    /// Quiet and slow.
    #[default]
    Walk,
    /// Fast and loud.
    Sprint,
}

/// A sound that zombies may hear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Noise {
    /// Where the sound happened.
    pub position: Vec2,
    /// Distance in metres at which the sound fades to nothing.
    pub radius: f32,
}

/// Tuning numbers for player movement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveConfig {
    /// Walking speed in m/s.
    pub walk_speed: f32,
    /// Sprinting speed in m/s.
    pub sprint_speed: f32,
    /// How quickly speed builds up when a direction is held, in m/s².
    pub acceleration: f32,
    /// How quickly speed drops when no direction is held, in m/s².
    pub friction: f32,
    /// Collision radius of the body in metres.
    pub radius: f32,
    /// Metres walked between footsteps.
    pub walk_stride: f32,
    /// Metres sprinted between footsteps.
    pub sprint_stride: f32,
    /// Audible distance of a walking footstep in metres.
    pub walk_noise_radius: f32,
    /// Audible distance of a sprinting footstep in metres.
    pub sprint_noise_radius: f32,
    /// Upward speed at take-off in m/s.
    pub jump_speed: f32,
    /// Downward pull in m/s². Together with `jump_speed` this sets the jump height.
    pub gravity: f32,
    /// Share of the ground acceleration that still works in the air (0 to 1).
    pub air_control: f32,
    /// Slowest landing, in m/s, that still makes a noise.
    pub landing_noise_min_speed: f32,
    /// Audible distance of the gentlest noisy landing in metres.
    pub landing_noise_base_radius: f32,
    /// Extra audible distance per m/s of landing speed.
    pub landing_noise_per_speed: f32,
    /// Tallest ledge, in metres, that a jump toward it climbs onto.
    pub max_climb: f32,
    /// How fast the body rises while climbing, in m/s.
    pub climb_speed: f32,
    /// Tallest obstacle, in metres, that is vaulted over rather than climbed onto.
    pub vault_max_height: f32,
    /// Thickest obstacle, in metres, that is vaulted over rather than climbed onto.
    pub vault_max_depth: f32,
    /// Forward speed in m/s while vaulting over.
    pub vault_speed: f32,
    /// How fast a falling body is eased out of a wall, in m/s.
    pub air_push: f32,
    /// Height of the standing body from the soles to the top of the head, in metres. Doorways,
    /// ceilings and stairwells are checked against it (less while crouched or lying down, see
    /// [`PlayerBody::set_body_height`]).
    pub height: f32,
}

impl MoveConfig {
    /// Height in metres reached at the top of a standing jump.
    pub fn jump_height(&self) -> f32 {
        self.jump_speed * self.jump_speed / (2.0 * self.gravity)
    }
}

impl Default for MoveConfig {
    fn default() -> Self {
        Self {
            walk_speed: 2.2,
            sprint_speed: 4.6,
            acceleration: 14.0,
            friction: 16.0,
            radius: 0.35,
            walk_stride: 1.5,
            sprint_stride: 2.2,
            walk_noise_radius: 7.0,
            sprint_noise_radius: 16.0,
            jump_speed: 4.8,
            gravity: 14.4,
            air_control: 0.3,
            landing_noise_min_speed: 2.5,
            landing_noise_base_radius: 6.0,
            landing_noise_per_speed: 1.5,
            max_climb: 1.5,
            climb_speed: 3.0,
            vault_max_height: 1.3,
            vault_max_depth: 1.1,
            vault_speed: 3.0,
            air_push: 3.0,
            // The soldier is 1.80 m to the top of the helmet (see `soldier_data`).
            height: 1.8,
        }
    }
}

/// What the player asked for this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveInput {
    /// Wanted direction in the body's own frame: `x` is right, `y` is forward.
    /// Longer than 1 is shortened, so diagonals are not faster.
    pub wish: Vec2,
    /// Walking or sprinting.
    pub gait: Gait,
    /// Jump key held. Only works on the ground, so holding it keeps hopping.
    pub jump: bool,
}

/// The player's body: where it is on the ground and how high it is off it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerBody {
    /// Position on the ground plane.
    pub position: Vec2,
    /// Current velocity in m/s.
    pub velocity: Vec2,
    /// Facing angle in radians. See [`forward`].
    pub yaw: f32,
    height: f32,
    /// Height of what the feet stand on: the land, or the top of a box.
    floor: f32,
    /// False until the first step, which puts the feet on the land.
    placed: bool,
    /// The top of the ledge being climbed, while climbing.
    climbing: Option<f32>,
    /// How fast the current climb rises, in m/s: quicker when approached at speed.
    climb_rate: f32,
    /// While vaulting over: the direction and the seconds left of the forced run across.
    carry: Option<(Vec2, f32)>,
    vertical_speed: f32,
    /// The feet are under water.
    wet: bool,
    /// How far through the current step the feet are, from 0 to 1.
    step_progress: f32,
    /// False for the first step of a two-step stride, true for the second.
    second_step: bool,
    /// How tall the body is right now (lower while crouched or lying down), or `None` for the
    /// configured standing height.
    body_height: Option<f32>,
}

impl PlayerBody {
    /// A body standing still at `position`, facing `yaw`.
    pub fn new(position: Vec2, yaw: f32) -> Self {
        Self {
            position,
            velocity: Vec2::ZERO,
            yaw,
            height: 0.0,
            floor: 0.0,
            placed: false,
            climbing: None,
            climb_rate: 0.0,
            carry: None,
            vertical_speed: 0.0,
            wet: false,
            step_progress: 0.0,
            second_step: false,
            body_height: None,
        }
    }

    /// Sets how tall the body is (from the soles to the top of the head), for crouching and
    /// lying down. Ceilings and doorways are checked against it, and a swimmer who ducks dives.
    pub fn set_body_height(&mut self, height: f32) {
        self.body_height = Some(height);
    }

    fn tall(&self, config: &MoveConfig) -> f32 {
        self.body_height.unwrap_or(config.height)
    }

    /// Room above the feet before the head meets a ceiling, in metres (infinite outdoors).
    pub fn headroom(&self, arena: &Arena) -> f32 {
        arena.ceiling_above(self.position, self.height) - self.height
    }

    /// How high the feet are above the floor, in metres.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// What the water here does to the body with its eyes `eye_height` metres above its feet.
    pub fn water(&self, arena: &Arena, eye_height: f32) -> WaterEffect {
        WaterConfig::default().effect(arena.water_depth(self.position, self.height), eye_height)
    }

    /// The surface of water too deep to stand in, once the body is in it.
    fn swims_in(&self, arena: &Arena) -> Option<f32> {
        arena
            .water_level(self.position)
            .filter(|level| self.climbing.is_none() && self.height < *level)
            .filter(|level| level - self.floor >= WaterConfig::default().swim_depth)
    }

    /// True while the feet are on the floor.
    pub fn is_grounded(&self) -> bool {
        self.climbing.is_none() && self.height <= self.floor
    }

    /// True while hauling up onto a ledge.
    pub fn is_climbing(&self) -> bool {
        self.climbing.is_some()
    }

    /// Current speed in m/s.
    pub fn speed(&self) -> f32 {
        self.velocity.length()
    }

    /// Where the feet are in their stride, in radians from 0 to 2 pi.
    ///
    /// One turn is two steps. A foot lands at 0 and at pi, which is exactly
    /// when [`PlayerBody::step`] reports a footstep. The camera bob, the gun
    /// and the hands all read this one clock, so they move with the feet.
    /// It stands still when the body stops or leaves the ground.
    pub fn stride_cycle(&self) -> f32 {
        (f32::from(u8::from(self.second_step)) + self.step_progress) * PI
    }

    /// Advances the body by `dt` seconds. Returns a noise when a footstep
    /// completes or a landing is hard enough to be heard.
    pub fn step(
        &mut self,
        input: MoveInput,
        config: &MoveConfig,
        arena: &Arena,
        dt: f32,
    ) -> Option<Noise> {
        if dt <= 0.0 {
            return None;
        }
        if !self.placed {
            // First step: stand on the land here, not at sea level.
            self.placed = true;
            self.floor = arena.footing(self.position);
            self.height = self.height.max(self.floor);
        }
        // Water slows the body down, and lifts it once it is too deep to stand in.
        let water = self.water(arena, f32::INFINITY);
        let config = &water.apply(config);
        let surface = self.swims_in(arena);
        let splashed = !self.wet && surface.is_some() && self.vertical_speed < -config.landing_noise_min_speed;
        self.wet = water.depth > 0.0;
        let hard_going = matches!(water.wetness, Wetness::Deep | Wetness::Swimming);
        let gait = if hard_going { Gait::Walk } else { input.gait };
        if input.jump && (self.is_grounded() || surface.is_some()) {
            // Jumping at a box that is too tall to jump onto climbs it instead.
            let dir = forward(self.yaw);
            let probe = self.position + dir * (config.radius + 0.3);
            // A swimmer reaches up out of the water, with the legs under whatever floats there.
            let (from, reach) =
                surface.map_or((self.height, self.height + config.max_climb), |level| (level - 0.2, level + HAUL_OUT));
            let ledge = arena
                .ledge_at(probe, from, reach)
                // Only a ledge with room to get up onto: not a gap under a ceiling.
                .filter(|&top| arena.ceiling_above(probe, top) - top >= self.tall(config) * 0.6);
            match ledge {
                Some(top) if input.wish.y > 0.0 => {
                    self.climbing = Some(top);
                    let pace = (self.velocity.length() / config.sprint_speed).min(1.0);
                    self.climb_rate = config.climb_speed * (0.6 + 0.4 * pace);
                    // A low, thin obstacle is hopped over; anything else is climbed onto.
                    let depth = arena.span_along(probe, dir, top, config.vault_max_depth + 0.1);
                    let thin = depth <= config.vault_max_depth;
                    self.carry = (top - self.height <= config.vault_max_height && thin).then_some((dir, 1.5));
                }
                _ if surface.is_none() => self.vertical_speed = config.jump_speed,
                _ => {}
            }
        }
        let was_airborne = self.climbing.is_some()
            || surface.is_none() && (!self.is_grounded() || self.vertical_speed > 0.0);

        let wish = input.wish.clamp_length_max(1.0);
        let top_speed = match gait {
            Gait::Walk => config.walk_speed,
            Gait::Sprint => config.sprint_speed,
        };
        let world_wish = right(self.yaw) * wish.x + forward(self.yaw) * wish.y;
        let wanted = world_wish * top_speed;
        let rate = match (wish.length() > 0.0, was_airborne) {
            (true, false) => config.acceleration,
            (true, true) => config.acceleration * config.air_control,
            (false, false) => config.friction,
            // Nothing slows a body that is already in the air.
            (false, true) => 0.0,
        };
        self.velocity = self.velocity.move_toward(wanted, rate * dt);
        if let Some((dir, left)) = self.carry {
            self.velocity = dir * config.vault_speed;
            self.carry = (left > dt).then_some((dir, left - dt));
        }

        // Climbing counts as already being at the top, so the box does not push back.
        let feet = self.height.max(self.climbing.unwrap_or(self.height));
        let desired = self.position + self.velocity * dt;
        let head = feet + self.tall(config);
        let mut moved_to = arena.resolve_circle_between(desired, config.radius, feet, head);
        if !self.is_grounded() && self.climbing.is_none() {
            // Dropping past a wall: ease out of it instead of snapping sideways.
            moved_to = desired + (moved_to - desired).clamp_length_max(config.air_push * dt);
        }
        let travelled = self.position.distance(moved_to);
        // Sliding along a wall keeps its tangential speed; head-on pushes it to zero. Being
        // pushed out of a wall adds no speed, so it can never fling the body away.
        let push = moved_to - desired;
        let normal = push.normalized_or_zero();
        self.velocity -= normal * self.velocity.dot(normal).min(0.0);
        self.position = moved_to;

        if self.climbing.is_none() {
            // Standing on a box until the feet walk off its edge. The feet are taken as half the
            // body's width across, so a stair is stepped onto before the next one is met.
            self.floor = arena.top_under_circle(self.position, config.radius * 0.5, self.height);
            if !was_airborne && surface.is_none() && (self.height - self.floor).abs() <= GROUND_SNAP {
                self.height = self.floor; // a slope or a kerb: stay on the ground
            }
        }
        if self.carry.is_some() && self.climbing.is_none() && self.floor <= arena.footing(self.position) + 1e-3 {
            self.carry = None; // across, and dropping off the far side
        }
        let landed = match surface.filter(|_| self.climbing.is_none()) {
            Some(level) => {
                self.swim(level, self.tall(config) < config.height * 0.9, dt);
                splashed.then_some(-self.vertical_speed)
            }
            None => self.fall(config, dt),
        };
        self.stop_at_ceiling(config, arena);
        if let Some(impact_speed) = landed {
            self.step_progress = 0.0;
            if impact_speed >= config.landing_noise_min_speed {
                return Some(Noise {
                    position: self.position,
                    radius: config.landing_noise_base_radius
                        + impact_speed * config.landing_noise_per_speed,
                });
            }
            return None;
        }
        if !self.is_grounded() && surface.is_none() {
            return None;
        }

        let (stride, radius) = match gait {
            Gait::Walk => (config.walk_stride, config.walk_noise_radius),
            Gait::Sprint => (config.sprint_stride, config.sprint_noise_radius),
        };
        self.step_progress += travelled / stride;
        if self.step_progress >= 1.0 {
            self.step_progress -= 1.0;
            self.second_step = !self.second_step;
            return Some(Noise {
                position: self.position,
                radius,
            });
        }
        None
    }

    /// The head stops at a ceiling: a jump indoors, a stairwell's underside.
    fn stop_at_ceiling(&mut self, config: &MoveConfig, arena: &Arena) {
        let ceiling = arena.ceiling_above(self.position, self.height);
        let tall = self.tall(config);
        if self.height + tall > ceiling {
            self.height = (ceiling - tall).max(self.floor);
            self.vertical_speed = self.vertical_speed.min(0.0);
        }
    }

    /// Floats the body up to where its head is out of the water, or takes it down to the bottom
    /// when it dives.
    fn swim(&mut self, level: f32, dive: bool, dt: f32) {
        let water = WaterConfig::default();
        let floating = water.effect(level - self.floor, 0.0).float_height(&water);
        let target = self.floor + if dive { 0.0 } else { floating };
        let wanted = ((target - self.height) * 4.0).clamp(-SWIM_RISE, SWIM_RISE);
        let most = WATER_GRIP * dt;
        self.vertical_speed += (wanted - self.vertical_speed).clamp(-most, most);
        self.height += self.vertical_speed * dt;
        if self.height <= self.floor {
            self.height = self.floor;
            self.vertical_speed = 0.0;
        }
    }

    /// Applies gravity for one step. Returns the landing speed on the step
    /// that touches the floor.
    fn fall(&mut self, config: &MoveConfig, dt: f32) -> Option<f32> {
        if let Some(top) = self.climbing {
            self.vertical_speed = 0.0;
            self.height += self.climb_rate * dt;
            if self.height >= top {
                self.height = top;
                self.floor = top;
                self.climbing = None;
            }
            return None;
        }
        if self.is_grounded() && self.vertical_speed <= 0.0 {
            return None;
        }
        self.vertical_speed -= config.gravity * dt;
        self.height += self.vertical_speed * dt;
        if self.height > self.floor {
            return None;
        }
        let impact_speed = -self.vertical_speed;
        self.height = self.floor;
        self.vertical_speed = 0.0;
        Some(impact_speed)
    }
}

/// How far the camera is nudged from its resting spot.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BobOffset {
    /// Up and down, in metres.
    pub vertical: f32,
    /// Side to side, in metres.
    pub lateral: f32,
    /// Roll around the view axis, in radians.
    pub roll: f32,
}

/// Walking head bob, the first piece of the bodycam feel.
///
/// The bob follows the feet: the camera is lowest when a foot lands.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeadBob {
    strength: f32,
}

impl HeadBob {
    /// Speed (m/s) at which the bob reaches full strength.
    const FULL_STRENGTH_SPEED: f32 = 4.0;

    /// Advances the bob for a body moving at `speed` m/s whose feet are at
    /// `stride_cycle` (see [`PlayerBody::stride_cycle`]).
    pub fn update(&mut self, stride_cycle: f32, speed: f32, dt: f32) -> BobOffset {
        let wanted = (speed / Self::FULL_STRENGTH_SPEED).clamp(0.0, 1.0);
        // Ease the strength so stopping settles the camera instead of snapping it.
        self.strength += (wanted - self.strength) * (1.0 - (-10.0 * dt).exp());
        BobOffset {
            vertical: -(stride_cycle * 2.0).cos() * 0.035 * self.strength,
            lateral: stride_cycle.sin() * 0.025 * self.strength,
            roll: stride_cycle.sin() * 0.012 * self.strength,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(body: &mut PlayerBody, input: MoveInput, seconds: f32, arena: &Arena) -> Vec<Noise> {
        let config = MoveConfig::default();
        let mut noises = Vec::new();
        for _ in 0..(seconds / DT) as usize {
            noises.extend(body.step(input, &config, arena, DT));
        }
        noises
    }

    fn forward_input(gait: Gait) -> MoveInput {
        MoveInput {
            wish: Vec2::new(0.0, 1.0),
            gait,
            ..MoveInput::default()
        }
    }

    #[test]
    fn walking_forward_moves_toward_negative_y_and_reaches_walk_speed() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(0.0, 15.0), 0.0);
        run(&mut body, forward_input(Gait::Walk), 1.0, &arena);
        assert!(
            body.position.y < 15.0,
            "should have moved north, at {:?}",
            body.position
        );
        assert!(
            (body.speed() - MoveConfig::default().walk_speed).abs() < 0.05,
            "speed {}",
            body.speed()
        );
    }

    #[test]
    fn sprint_is_faster_than_walk() {
        let arena = Arena::test_room();
        let mut walker = PlayerBody::new(Vec2::new(0.0, 18.0), 0.0);
        let mut sprinter = PlayerBody::new(Vec2::new(0.0, 18.0), 0.0);
        run(&mut walker, forward_input(Gait::Walk), 2.0, &arena);
        run(&mut sprinter, forward_input(Gait::Sprint), 2.0, &arena);
        assert!(sprinter.position.y < walker.position.y);
    }

    #[test]
    fn diagonals_are_not_faster_than_straight() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(0.0, 15.0), 0.0);
        let input = MoveInput {
            wish: Vec2::new(1.0, 1.0),
            gait: Gait::Walk,
            ..MoveInput::default()
        };
        run(&mut body, input, 1.0, &arena);
        assert!(
            body.speed() <= MoveConfig::default().walk_speed + 0.05,
            "speed {}",
            body.speed()
        );
    }

    #[test]
    fn releasing_the_keys_brings_the_body_to_a_stop() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(0.0, 15.0), 0.0);
        run(&mut body, forward_input(Gait::Sprint), 1.0, &arena);
        run(&mut body, MoveInput::default(), 1.0, &arena);
        assert!(body.speed() < 0.01, "still moving at {}", body.speed());
    }

    #[test]
    fn walking_into_the_divider_wall_stops_at_its_face() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(-10.0, 5.0), 0.0);
        run(&mut body, forward_input(Gait::Sprint), 4.0, &arena);
        assert!(
            body.position.y >= 0.5 + MoveConfig::default().radius - 1e-3,
            "went through: {:?}",
            body.position
        );
        assert!(body.speed() < 0.1, "still pushing at {}", body.speed());
    }

    #[test]
    fn turning_left_by_a_quarter_makes_forward_point_west() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(0.0, 15.0), std::f32::consts::FRAC_PI_2);
        run(&mut body, forward_input(Gait::Walk), 1.0, &arena);
        assert!(
            body.position.x < -1.0,
            "should head west, at {:?}",
            body.position
        );
    }

    #[test]
    fn footsteps_follow_distance_and_sprinting_is_louder() {
        let arena = Arena::test_room();
        let mut walker = PlayerBody::new(Vec2::new(0.0, 18.0), 0.0);
        let mut sprinter = PlayerBody::new(Vec2::new(5.0, 18.0), 0.0);
        let walk_noises = run(&mut walker, forward_input(Gait::Walk), 3.0, &arena);
        let sprint_noises = run(&mut sprinter, forward_input(Gait::Sprint), 3.0, &arena);
        assert!(!walk_noises.is_empty() && !sprint_noises.is_empty());
        assert!(sprint_noises[0].radius > walk_noises[0].radius);
        let idle = run(
            &mut PlayerBody::new(Vec2::new(0.0, 15.0), 0.0),
            MoveInput::default(),
            3.0,
            &arena,
        );
        assert!(idle.is_empty(), "standing still must be silent");
    }

    #[test]
    fn the_stride_cycle_lands_a_foot_at_each_half_turn_and_stands_still_when_stopped() {
        let arena = Arena::test_room();
        let config = MoveConfig::default();
        let mut body = PlayerBody::new(Vec2::new(0.0, 18.0), 0.0);
        let mut after_each_step = Vec::new();
        for _ in 0..(3.0 / DT) as usize {
            if body
                .step(forward_input(Gait::Sprint), &config, &arena, DT)
                .is_some()
            {
                after_each_step.push(body.stride_cycle());
            }
        }
        assert!(after_each_step.len() >= 3, "{after_each_step:?}");
        for (index, cycle) in after_each_step.iter().enumerate() {
            // The first foot lands at pi, the second at a full turn (0).
            let landing = if index % 2 == 0 { PI } else { 0.0 };
            assert!((cycle - landing).abs() < 0.35, "step {index} at {cycle}");
        }

        run(&mut body, MoveInput::default(), 2.0, &arena);
        let resting = body.stride_cycle();
        run(&mut body, MoveInput::default(), 1.0, &arena);
        assert!((body.stride_cycle() - resting).abs() < f32::EPSILON);
    }

    /// Runs one step and returns the noise, tracking the highest point reached.
    fn step_tracking(
        body: &mut PlayerBody,
        input: MoveInput,
        arena: &Arena,
        peak: &mut f32,
    ) -> Option<Noise> {
        let noise = body.step(input, &MoveConfig::default(), arena, DT);
        *peak = peak.max(body.height());
        noise
    }

    fn jump_input() -> MoveInput {
        MoveInput {
            jump: true,
            ..MoveInput::default()
        }
    }

    #[test]
    fn jumping_at_a_low_box_climbs_onto_it_and_walking_off_drops_back() {
        let arena = Arena::test_room();
        let config = MoveConfig::default();
        // Low cover (-6..-4, 6..8) is 1.2 m tall; the body starts just south of it facing north.
        let mut body = PlayerBody::new(Vec2::new(-5.0, 8.4), 0.0);
        let mut input = forward_input(Gait::Walk);
        input.jump = true;
        for _ in 0..40 {
            body.step(input, &config, &arena, DT);
            input.jump = false;
        }
        assert!(body.is_grounded(), "should be standing on the box");
        assert!(
            (body.height() - 1.2).abs() < 1e-3,
            "height {}",
            body.height()
        );
        for _ in 0..180 {
            body.step(input, &config, &arena, DT);
        }
        assert!(
            body.height().abs() < 1e-3,
            "should have walked off, height {}",
            body.height()
        );
    }

    #[test]
    fn jumping_at_a_thin_low_wall_vaults_over_it_and_lands_beyond() {
        let arena = Arena::test_room();
        let config = MoveConfig::default();
        // Thin low wall (-12..-9, 12..13) is 1 m deep; the body starts south of it facing north.
        let mut body = PlayerBody::new(Vec2::new(-10.5, 13.5), 0.0);
        let mut input = forward_input(Gait::Walk);
        input.jump = true;
        for _ in 0..180 {
            body.step(input, &config, &arena, DT);
            input.jump = false;
        }
        assert!(
            body.position.y < 12.0,
            "should be past the wall, y {}",
            body.position.y
        );
        assert!(
            body.height().abs() < 1e-3,
            "should be on the floor, height {}",
            body.height()
        );
    }

    #[test]
    fn dropping_off_a_box_lands_beside_it_without_being_flung() {
        let arena = Arena::test_room();
        let config = MoveConfig::default();
        let mut body = PlayerBody::new(Vec2::new(-5.0, 8.4), 0.0);
        let mut input = forward_input(Gait::Walk);
        input.jump = true;
        let mut fastest: f32 = 0.0;
        let mut was_up = false;
        let mut landed_at = None;
        for _ in 0..400 {
            body.step(input, &config, &arena, DT);
            input.jump = false;
            fastest = fastest.max(body.velocity.length());
            was_up |= body.height() > 1.0;
            if was_up && landed_at.is_none() && body.height() < 1e-3 {
                landed_at = Some(body.position.y);
            }
        }
        assert!(
            fastest < config.walk_speed + 0.2,
            "was flung at {fastest} m/s"
        );
        assert!(landed_at.is_some(), "should have landed");
    }

    #[test]
    fn a_jump_reaches_its_height_and_comes_back_down() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(0.0, 15.0), 0.0);
        let mut peak = 0.0;
        step_tracking(&mut body, jump_input(), &arena, &mut peak);
        assert!(!body.is_grounded(), "should have left the floor");
        for _ in 0..120 {
            step_tracking(&mut body, MoveInput::default(), &arena, &mut peak);
        }
        let expected = MoveConfig::default().jump_height();
        assert!(
            (peak - expected).abs() < 0.06,
            "peak {peak}, expected about {expected}"
        );
        assert!(body.is_grounded(), "should be back on the floor");
        assert!(body.height().abs() < f32::EPSILON);
    }

    #[test]
    fn holding_jump_never_climbs_higher_than_one_jump() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(0.0, 15.0), 0.0);
        let mut peak = 0.0;
        for _ in 0..240 {
            step_tracking(&mut body, jump_input(), &arena, &mut peak);
        }
        assert!(
            peak <= MoveConfig::default().jump_height() + 0.06,
            "double jumped to {peak}"
        );
    }

    #[test]
    fn a_jump_cannot_clear_low_cover_yet() {
        // Collision ignores height for now, so a jump must stay below the
        // lowest obstacle. Raise this limit only together with real
        // height-aware collision.
        assert!(MoveConfig::default().jump_height() < 1.2);
    }

    #[test]
    fn momentum_carries_through_the_air() {
        let arena = Arena::test_room();
        let config = MoveConfig::default();
        let mut body = PlayerBody::new(Vec2::new(0.0, 18.0), 0.0);
        run(&mut body, forward_input(Gait::Sprint), 1.0, &arena);
        let before = body.speed();
        body.step(jump_input(), &config, &arena, DT);
        for _ in 0..20 {
            body.step(MoveInput::default(), &config, &arena, DT);
        }
        assert!(!body.is_grounded(), "test should still be mid-air");
        assert!(
            body.speed() > before * 0.95,
            "slowed from {before} to {} in the air",
            body.speed()
        );
    }

    #[test]
    fn steering_in_the_air_is_weaker_than_on_the_ground() {
        let arena = Arena::test_room();
        let config = MoveConfig::default();
        let mut grounded = PlayerBody::new(Vec2::new(0.0, 18.0), 0.0);
        let mut airborne = PlayerBody::new(Vec2::new(5.0, 18.0), 0.0);
        airborne.step(jump_input(), &config, &arena, DT);
        let strafe = MoveInput {
            wish: Vec2::new(1.0, 0.0),
            ..MoveInput::default()
        };
        for _ in 0..6 {
            grounded.step(strafe, &config, &arena, DT);
            airborne.step(strafe, &config, &arena, DT);
        }
        assert!(airborne.velocity.x > 0.0, "air control should still work");
        assert!(airborne.velocity.x < grounded.velocity.x * 0.6);
    }

    #[test]
    fn the_air_is_silent_and_the_landing_is_heard() {
        let arena = Arena::test_room();
        let mut body = PlayerBody::new(Vec2::new(0.0, 18.0), 0.0);
        let mut peak = 0.0;
        let input = MoveInput {
            jump: true,
            ..forward_input(Gait::Sprint)
        };
        let mut noises = Vec::new();
        for _ in 0..40 {
            let noise = step_tracking(&mut body, input, &arena, &mut peak);
            if let Some(noise) = noise {
                noises.push((body.is_grounded(), noise));
            }
        }
        assert!(
            noises.iter().all(|(grounded, _)| *grounded),
            "made a noise in mid-air: {noises:?}"
        );
        let config = MoveConfig::default();
        let landing =
            config.landing_noise_base_radius + config.jump_speed * config.landing_noise_per_speed;
        assert!(
            noises.iter().any(|(_, n)| (n.radius - landing).abs() < 1.0),
            "no landing noise near {landing}: {noises:?}"
        );
    }

    #[test]
    fn head_bob_moves_while_walking_and_settles_when_stopped() {
        let mut bob = HeadBob::default();
        let mut peak = 0.0_f32;
        for frame in 0..120 {
            let cycle = frame as f32 * 0.1;
            peak = peak.max(bob.update(cycle, 3.0, DT).vertical.abs());
        }
        assert!(peak > 0.01, "bob too small: {peak}");
        let mut last = BobOffset::default();
        for _ in 0..180 {
            last = bob.update(0.7, 0.0, DT);
        }
        assert!(
            last.vertical.abs() < 1e-3 && last.lateral.abs() < 1e-3,
            "did not settle: {last:?}"
        );
    }
}

#[cfg(test)]
mod slope_tests {
    use super::*;
    use crate::water::WaterField;

    /// 3 by 3 heightfield, 20 m across, rising 1 m per 10 m going east.
    fn hill() -> Arena {
        let heights: Vec<u8> = (0..9)
            .flat_map(|i| ((i % 3) as f32).to_le_bytes())
            .collect();
        let field = WaterField::from_f32_le(&heights, 20.0, 0.0).expect("square grid");
        Arena::new(50.0, vec![]).with_ground(field, Vec2::new(10.0, 10.0))
    }

    #[test]
    fn walking_up_and_down_a_hill_keeps_the_feet_on_the_land() {
        let arena = hill();
        let config = MoveConfig::default();
        // Yaw -pi/2 faces east. Starts at 0 m height on land that is 0.0 m high there.
        let mut body = PlayerBody::new(Vec2::new(-9.0, 0.0), -std::f32::consts::FRAC_PI_2);
        let walk = MoveInput {
            wish: Vec2::new(0.0, 1.0),
            gait: Gait::Walk,
            ..MoveInput::default()
        };
        let mut loud_landings = 0;
        for _ in 0..360 {
            if let Some(noise) = body.step(walk, &config, &arena, 1.0 / 60.0) {
                if noise.radius > config.sprint_noise_radius * 1.5 {
                    loud_landings += 1;
                }
            }
            assert!(body.is_grounded(), "left the ground at {:?}", body.position);
            let land = arena.ground(body.position);
            assert!((body.height() - land).abs() < 1e-3, "{} vs {land}", body.height());
        }
        assert!(body.height() > 0.4, "climbed to {}", body.height());
        assert_eq!(loud_landings, 0, "no landing thuds on a slope");
    }

    #[test]
    fn spawning_inside_a_hill_puts_the_feet_on_it() {
        let arena = hill();
        let mut body = PlayerBody::new(Vec2::new(10.0, 0.0), 0.0);
        body.step(MoveInput::default(), &MoveConfig::default(), &arena, 1.0 / 60.0);
        assert!((body.height() - 2.0).abs() < 1e-3, "height {}", body.height());
    }

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn a_jump_indoors_stops_at_the_ceiling_and_stairs_are_walked_up() {
        use crate::solid::Solid;
        let ceiling = Solid { centre: Vec2::new(0.0, 0.0), half: Vec2::new(5.0, 5.0), yaw: 0.0, base: 2.4, height: 0.2 };
        let arena = Arena::new(50.0, vec![]).with_solids(vec![ceiling]);
        let config = MoveConfig::default();
        let mut body = PlayerBody::new(Vec2::ZERO, 0.0);
        let mut highest = 0.0_f32;
        for frame in 0..60 {
            let input = MoveInput { jump: frame == 1, ..MoveInput::default() };
            body.step(input, &config, &arena, DT);
            highest = highest.max(body.height());
        }
        assert!(highest + config.height <= 2.4 + 1e-4, "head reached {}", highest + config.height);
        assert!((body.headroom(&arena) - 2.4).abs() < 1e-4);

        // Eight 18 cm steps, each 28 cm deep, going north (-y), up to a landing.
        let mut steps: Vec<Solid> = (0..8)
            .map(|k| Solid {
                centre: Vec2::new(0.0, -1.0 - 0.28 * k as f32),
                half: Vec2::new(0.6, 0.14),
                yaw: 0.0,
                base: 0.0,
                height: 0.18 * (k + 1) as f32,
            })
            .collect();
        steps.push(Solid { centre: Vec2::new(0.0, -6.1), half: Vec2::new(2.0, 3.0), yaw: 0.0, base: 0.0, height: 1.44 });
        let arena = Arena::new(50.0, vec![]).with_solids(steps);
        let mut body = PlayerBody::new(Vec2::ZERO, 0.0);
        for _ in 0..120 {
            body.step(MoveInput { wish: Vec2::new(0.0, 1.0), ..MoveInput::default() }, &config, &arena, DT);
        }
        assert!(body.position.y < -3.5, "stuck at {:?}", body.position);
        assert!((body.height() - 1.44).abs() < 1e-3, "on the top step: {}", body.height());
    }
}

#[cfg(test)]
mod water_tests {
    use super::*;
    use crate::solid::Solid;
    use crate::water::WaterField;

    const DT: f32 = 1.0 / 60.0;
    const EYES: f32 = 1.65;

    /// A lake: 2 m high land from y = 10 on, sloping down to `deep` metres of water from y = -10
    /// back. Walking forward at yaw 0 (toward -y) goes in.
    fn lake(deep: f32) -> Arena {
        const SIDE: usize = 81;
        let bytes: Vec<u8> = (0..SIDE * SIDE)
            .flat_map(|i| {
                let y = (i / SIDE) as f32 - 40.0;
                (((y + 10.0) / 20.0).clamp(0.0, 1.0) * (2.0 + deep) - deep).to_le_bytes()
            })
            .collect();
        let field = WaterField::from_f32_le(&bytes, 80.0, 0.0).expect("square");
        Arena::new(40.0, Vec::new()).with_ground(field, Vec2::new(40.0, 40.0))
    }

    fn go(body: &mut PlayerBody, input: MoveInput, seconds: f32, arena: &Arena) {
        body.step(MoveInput::default(), &MoveConfig::default(), arena, DT); // onto the land
        for _ in 0..(seconds / DT) as usize {
            let before = body.height();
            body.step(input, &MoveConfig::default(), arena, DT);
            assert!((body.height() - before).abs() < 0.2, "jumped from {before} to {}", body.height());
        }
    }

    fn ahead(gait: Gait) -> MoveInput {
        MoveInput { wish: Vec2::new(0.0, 1.0), gait, ..MoveInput::default() }
    }

    /// Speed held on a flat bottom `deep` metres down.
    fn speed_at(deep: f32, gait: Gait) -> f32 {
        let mut body = PlayerBody::new(Vec2::new(0.0, -12.0), 0.0);
        go(&mut body, ahead(gait), 2.0, &lake(deep));
        body.speed()
    }

    #[test]
    fn water_slows_from_fifteen_centimetres_and_stops_sprinting_from_eighty() {
        let config = MoveConfig::default();
        assert!((speed_at(0.14, Gait::Walk) - config.walk_speed).abs() < 0.02);
        assert!(speed_at(0.16, Gait::Walk) < config.walk_speed * 0.85);
        assert!(speed_at(0.78, Gait::Sprint) > speed_at(0.78, Gait::Walk) + 0.5, "still sprints");
        assert!((speed_at(0.82, Gait::Sprint) - speed_at(0.82, Gait::Walk)).abs() < 0.02, "no sprint");
        assert!(speed_at(1.4, Gait::Walk) < speed_at(1.2, Gait::Walk) - 0.2, "swimming");
    }

    #[test]
    fn walking_in_swims_with_the_head_out_and_walking_back_climbs_the_bank() {
        let arena = lake(4.0);
        let mut body = PlayerBody::new(Vec2::new(0.0, 8.0), 0.0);
        go(&mut body, ahead(Gait::Walk), 30.0, &arena);
        assert!(body.position.y < -8.0, "swam out, at {:?}", body.position);
        let water = body.water(&arena, EYES);
        assert_eq!(water.wetness, Wetness::Swimming);
        assert!(!water.head_under && water.can_fire);
        assert!((body.height() + 1.35).abs() < 0.03, "floats at {}", body.height());
        body.yaw = PI;
        go(&mut body, ahead(Gait::Walk), 45.0, &arena);
        assert!(body.height() > 1.5 && body.is_grounded(), "out on the bank at {}", body.height());
    }

    #[test]
    fn ducking_dives_to_the_bottom_and_standing_up_surfaces() {
        let arena = lake(3.0);
        let mut body = PlayerBody::new(Vec2::new(0.0, -15.0), 0.0);
        go(&mut body, MoveInput::default(), 3.0, &arena);
        assert!(!body.water(&arena, EYES).head_under);
        body.set_body_height(1.2);
        go(&mut body, MoveInput::default(), 3.0, &arena);
        assert!((body.height() + 3.0).abs() < 0.02, "on the bottom, at {}", body.height());
        assert!(body.water(&arena, 1.1).head_under);
        body.set_body_height(1.8);
        go(&mut body, MoveInput::default(), 3.0, &arena);
        assert!((body.height() + 1.35).abs() < 0.03 && !body.water(&arena, EYES).head_under);
    }

    #[test]
    fn a_bridge_is_dry_and_the_water_under_it_is_swum_without_being_lifted_onto_it() {
        let deck = Solid { centre: Vec2::new(0.0, -20.0), half: Vec2::new(20.0, 4.0), yaw: 0.0, base: 1.8, height: 0.4 };
        let arena = lake(3.0).with_solids(vec![deck]).with_decks(vec![deck]);
        let mut above = PlayerBody::new(Vec2::new(0.0, -20.0), 0.0);
        go(&mut above, MoveInput::default(), 0.5, &arena);
        assert!((above.height() - 2.2).abs() < 1e-4 && above.is_grounded());
        assert_eq!(above.water(&arena, EYES).wetness, Wetness::Dry);
        // Swims under it from side to side, pressing jump all the way.
        let mut below = PlayerBody::new(Vec2::new(0.0, -12.0), 0.0);
        go(&mut below, MoveInput::default(), 3.0, &arena);
        for _ in 0..(20.0 / DT) as usize {
            below.step(MoveInput { jump: true, ..ahead(Gait::Walk) }, &MoveConfig::default(), &arena, DT);
            assert!(below.height() < -1.2, "lifted to {} at {:?}", below.height(), below.position);
        }
        assert!(below.position.y < -25.0, "out the far side, at {:?}", below.position);
    }

    #[test]
    fn a_jump_off_a_bridge_splashes_and_comes_back_up() {
        let deck = Solid { centre: Vec2::new(0.0, -20.0), half: Vec2::new(20.0, 4.0), yaw: 0.0, base: 1.8, height: 0.4 };
        let arena = lake(6.0).with_solids(vec![deck]).with_decks(vec![deck]);
        let mut body = PlayerBody::new(Vec2::new(0.0, -22.0), 0.0);
        let mut deepest = 0.0_f32;
        let mut loudest = 0.0_f32;
        for _ in 0..(6.0 / DT) as usize {
            let noise = body.step(ahead(Gait::Walk), &MoveConfig::default(), &arena, DT);
            loudest = loudest.max(noise.map_or(0.0, |n| n.radius));
            deepest = deepest.min(body.height());
        }
        assert!(deepest < -1.5 && (body.height() + 1.35).abs() < 0.05, "{deepest} then {}", body.height());
        assert!(loudest > 12.0, "heard {loudest} m away");
    }

    #[test]
    fn a_swimmer_hauls_out_onto_a_low_jetty() {
        let jetty = Solid { centre: Vec2::new(0.0, -25.0), half: Vec2::new(5.0, 5.0), yaw: 0.0, base: 0.1, height: 0.4 };
        let arena = lake(3.0).with_solids(vec![jetty]);
        let mut body = PlayerBody::new(Vec2::new(0.0, -16.0), 0.0);
        for _ in 0..(12.0 / DT) as usize {
            body.step(MoveInput { jump: body.height() < 0.4, ..ahead(Gait::Walk) }, &MoveConfig::default(), &arena, DT);
            if body.height() > 0.45 && body.is_grounded() {
                return;
            }
        }
        panic!("still in the water at {:?}, {}", body.position, body.height());
    }
}
