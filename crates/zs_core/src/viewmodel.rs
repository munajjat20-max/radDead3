//! Procedural motion for the first-person hands.
//!
//! The hand models have no skeleton, so instead of playing clips we move each
//! hand as a whole: swinging it while walking, pumping it hard while sprinting,
//! lifting it in the air, dipping it on landing and letting it lag behind the
//! camera when turning. All numbers are metres or radians, relative to where
//! the hand rests on screen.

use std::f32::consts::{PI, TAU};

use crate::math::Vec2;

/// Speed (m/s) at which the walk motion reaches full size.
const FULL_STRENGTH_SPEED: f32 = 4.0;
/// Speed (m/s) where the walk starts turning into a sprint.
const SPRINT_START_SPEED: f32 = 3.0;
/// Speed (m/s) where the sprint pose is complete.
const SPRINT_FULL_SPEED: f32 = 4.2;

/// Forward and back swing of a hand, walking then sprinting.
const SWING_WALK: f32 = 0.012;
const SWING_SPRINT: f32 = 0.07;
/// Up and down bounce, walking then sprinting.
const BOUNCE_WALK: f32 = 0.010;
const BOUNCE_SPRINT: f32 = 0.025;
/// Side to side sway, walking then sprinting.
const SWAY_WALK: f32 = 0.008;
const SWAY_SPRINT: f32 = 0.015;
/// Roll of a hand as it swings, walking then sprinting.
const ROLL_WALK: f32 = 0.03;
const ROLL_SPRINT: f32 = 0.10;
/// Extra tilt of a hand against its swing while sprinting.
const PITCH_PUMP_SPRINT: f32 = 0.12;
/// Sprinting holds the hands lower, closer and tipped down.
const SPRINT_DROP: f32 = -0.05;
const SPRINT_PULL: f32 = 0.03;
const SPRINT_TILT: f32 = -0.25;
/// Hands float up and tip back a little in the air.
const AIR_LIFT: f32 = 0.03;
const AIR_TILT: f32 = 0.12;
/// Hands drop and tip down when the feet hit the floor.
const LANDING_DIP: f32 = 0.05;
const LANDING_TILT: f32 = -0.15;
/// How fast the landing dip fades, per second.
const LANDING_FADE: f32 = 8.0;
/// Hand lag in metres per radian per second of turning, and its limit.
const LOOK_LAG_PER_RAD_S: f32 = 0.012;
const LOOK_LAG_MAX: f32 = 0.05;
/// Slow breathing movement when standing still.
const BREATH_RATE: f32 = 1.4;
const BREATH_LIFT: f32 = 0.0025;
const BREATH_TILT: f32 = 0.004;

/// Which hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    /// The hand on the left of the screen.
    Left,
    /// The hand on the right of the screen.
    Right,
}

impl Hand {
    /// Shift in the swing cycle, so the hands move against each other.
    fn phase_offset(self) -> f32 {
        match self {
            Self::Left => PI,
            Self::Right => 0.0,
        }
    }
}

/// How far one hand is moved and turned from its resting place.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HandPose {
    /// Right, in metres.
    pub x: f32,
    /// Up, in metres.
    pub y: f32,
    /// Toward the camera, in metres. Negative is forward.
    pub z: f32,
    /// Fingers up (positive) or down (negative), in radians.
    pub pitch: f32,
    /// Turn left (positive) or right, in radians.
    pub yaw: f32,
    /// Tilt around the forearm, in radians.
    pub roll: f32,
}

/// What the hands need to know each frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwayInput {
    /// Speed across the ground in m/s. Use 0 while in the air.
    pub speed: f32,
    /// Where the feet are in their stride (`PlayerBody::stride_cycle`), in
    /// radians. The hands swing in step with it.
    pub stride_cycle: f32,
    /// True while the feet are on the floor.
    pub grounded: bool,
    /// How much the view turned this frame, in radians: `x` is yaw (positive
    /// turns left), `y` is pitch (positive looks up).
    pub look: Vec2,
}

impl Default for SwayInput {
    fn default() -> Self {
        Self {
            speed: 0.0,
            stride_cycle: 0.0,
            grounded: true,
            look: Vec2::ZERO,
        }
    }
}

/// Moves both hands from the player's movement.
#[derive(Debug, Clone, PartialEq)]
pub struct HandSway {
    phase: f32,
    breath: f32,
    walk_strength: f32,
    sprint_blend: f32,
    air_blend: f32,
    landing_kick: f32,
    was_grounded: bool,
    lag: Vec2,
}

impl Default for HandSway {
    fn default() -> Self {
        Self {
            phase: 0.0,
            breath: 0.0,
            walk_strength: 0.0,
            sprint_blend: 0.0,
            air_blend: 0.0,
            landing_kick: 0.0,
            was_grounded: true,
            lag: Vec2::ZERO,
        }
    }
}

impl HandSway {
    /// Advances the motion by `dt` seconds.
    pub fn update(&mut self, input: SwayInput, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();

        let strength = (input.speed / FULL_STRENGTH_SPEED).clamp(0.0, 1.0);
        self.walk_strength += (strength - self.walk_strength) * ease(10.0);

        let sprint = ((input.speed - SPRINT_START_SPEED)
            / (SPRINT_FULL_SPEED - SPRINT_START_SPEED))
            .clamp(0.0, 1.0);
        self.sprint_blend += (sprint - self.sprint_blend) * ease(8.0);

        let airborne = if input.grounded { 0.0 } else { 1.0 };
        self.air_blend += (airborne - self.air_blend) * ease(12.0);
        if input.grounded && !self.was_grounded {
            self.landing_kick = 1.0;
        }
        self.was_grounded = input.grounded;
        self.landing_kick *= (-LANDING_FADE * dt).exp();

        self.phase = input.stride_cycle;
        self.breath = (self.breath + BREATH_RATE * dt).rem_euclid(TAU);

        // The hands trail behind a turn: turning left pushes them right, looking up drops them.
        let turn_rate = input.look * (1.0 / dt);
        let lag_target = Vec2::new(turn_rate.x, -turn_rate.y) * LOOK_LAG_PER_RAD_S;
        let lag_target = lag_target.clamp_length_max(LOOK_LAG_MAX);
        self.lag = self.lag + (lag_target - self.lag) * ease(14.0);
    }

    /// Where `hand` should be, relative to its resting place.
    pub fn pose(&self, hand: Hand) -> HandPose {
        let strength = self.walk_strength;
        let sprint = self.sprint_blend;
        let blend = |walk: f32, run: f32| walk + (run - walk) * sprint;
        // Each hand swings on its own beat; bounce and sway are shared.
        let beat = self.phase + hand.phase_offset();
        let breath = self.breath.sin();

        HandPose {
            x: blend(SWAY_WALK, SWAY_SPRINT) * strength * self.phase.sin() + self.lag.x,
            y: blend(BOUNCE_WALK, BOUNCE_SPRINT) * strength * -(2.0 * self.phase).cos()
                + breath * BREATH_LIFT
                + self.lag.y
                + sprint * SPRINT_DROP
                + self.air_blend * AIR_LIFT
                - self.landing_kick * LANDING_DIP,
            z: blend(SWING_WALK, SWING_SPRINT) * strength * beat.sin() + sprint * SPRINT_PULL,
            pitch: sprint * (SPRINT_TILT + PITCH_PUMP_SPRINT * strength * beat.sin())
                + breath * BREATH_TILT
                + self.air_blend * AIR_TILT
                + self.landing_kick * LANDING_TILT,
            yaw: 0.0,
            roll: blend(ROLL_WALK, ROLL_SPRINT) * strength * beat.sin(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// Moves the stride clock on as the feet would (one step is pi radians,
    /// 1.5 m walking and 2.2 m sprinting).
    fn advance(input: &mut SwayInput) {
        let stride = if input.speed > 3.4 { 2.2 } else { 1.5 };
        input.stride_cycle += input.speed * DT / stride * PI;
    }

    fn run(sway: &mut HandSway, input: SwayInput, seconds: f32) {
        let mut input = input;
        for _ in 0..(seconds / DT) as usize {
            advance(&mut input);
            sway.update(input, DT);
        }
    }

    fn moving(speed: f32) -> SwayInput {
        SwayInput {
            speed,
            ..SwayInput::default()
        }
    }

    /// Biggest forward/back movement of the right hand over `seconds`, after a warm-up.
    fn swing(speed: f32) -> f32 {
        let mut sway = HandSway::default();
        run(&mut sway, moving(speed), 1.0);
        let mut lowest = f32::MAX;
        let mut highest = f32::MIN;
        let mut input = moving(speed);
        for _ in 0..180 {
            advance(&mut input);
            sway.update(input, DT);
            let z = sway.pose(Hand::Right).z;
            lowest = lowest.min(z);
            highest = highest.max(z);
        }
        highest - lowest
    }

    #[test]
    fn standing_still_keeps_the_hands_close_to_rest() {
        let mut sway = HandSway::default();
        run(&mut sway, SwayInput::default(), 3.0);
        let pose = sway.pose(Hand::Right);
        assert!(pose.x.abs() < 0.01 && pose.y.abs() < 0.01 && pose.z.abs() < 0.01);
        assert!(pose.pitch.abs() < 0.02 && pose.roll.abs() < 0.02);
    }

    #[test]
    fn walking_swings_the_hands() {
        assert!(swing(2.2) > 0.01, "walk swing {}", swing(2.2));
    }

    #[test]
    fn sprinting_swings_the_hands_much_harder_than_walking() {
        let walk = swing(2.2);
        let sprint = swing(4.6);
        assert!(sprint > walk * 3.0, "walk {walk}, sprint {sprint}");
    }

    #[test]
    fn the_two_hands_swing_against_each_other() {
        let mut sway = HandSway::default();
        run(&mut sway, moving(4.6), 1.0);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let mut input = moving(4.6);
        for _ in 0..180 {
            advance(&mut input);
            sway.update(input, DT);
            left.push(sway.pose(Hand::Left).z);
            right.push(sway.pose(Hand::Right).z);
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let (ml, mr) = (mean(&left), mean(&right));
        let together: f32 = left
            .iter()
            .zip(&right)
            .map(|(l, r)| (l - ml) * (r - mr))
            .sum();
        assert!(together < 0.0, "hands move in step: {together}");
    }

    #[test]
    fn sprinting_holds_the_hands_lower_and_tipped_down() {
        let mut sway = HandSway::default();
        run(&mut sway, moving(4.6), 1.5);
        let pose = sway.pose(Hand::Right);
        assert!(pose.y < -0.02, "y {}", pose.y);
        assert!(pose.pitch < 0.0 || sway.pose(Hand::Left).pitch < 0.0);
    }

    #[test]
    fn the_hands_settle_after_stopping() {
        let mut sway = HandSway::default();
        run(&mut sway, moving(4.6), 2.0);
        run(&mut sway, SwayInput::default(), 3.0);
        let pose = sway.pose(Hand::Left);
        assert!(pose.x.abs() < 0.01 && pose.y.abs() < 0.01 && pose.z.abs() < 0.01);
    }

    #[test]
    fn turning_left_drags_the_hands_right_and_looking_up_drops_them() {
        let mut turning = HandSway::default();
        let turn = SwayInput {
            look: Vec2::new(2.0 * DT, 0.0),
            ..SwayInput::default()
        };
        run(&mut turning, turn, 0.3);
        assert!(turning.pose(Hand::Right).x > 0.005);

        let mut looking_up = HandSway::default();
        let up = SwayInput {
            look: Vec2::new(0.0, 2.0 * DT),
            ..SwayInput::default()
        };
        run(&mut looking_up, up, 0.3);
        assert!(looking_up.pose(Hand::Right).y < -0.005);
    }

    #[test]
    fn the_lag_has_a_limit_so_a_fast_flick_does_not_fling_the_hands() {
        let mut sway = HandSway::default();
        let flick = SwayInput {
            look: Vec2::new(50.0 * DT, 0.0),
            ..SwayInput::default()
        };
        run(&mut sway, flick, 0.5);
        assert!(sway.pose(Hand::Right).x <= LOOK_LAG_MAX + 0.01);
    }

    #[test]
    fn hands_lift_in_the_air_then_dip_on_landing_and_recover() {
        let mut sway = HandSway::default();
        let airborne = SwayInput {
            grounded: false,
            ..SwayInput::default()
        };
        run(&mut sway, airborne, 0.4);
        assert!(sway.pose(Hand::Right).y > 0.015, "no lift in the air");

        sway.update(SwayInput::default(), DT);
        assert!(sway.pose(Hand::Right).y < -0.01, "no dip on landing");

        run(&mut sway, SwayInput::default(), 1.5);
        assert!(sway.pose(Hand::Right).y.abs() < 0.01, "did not recover");
    }

    #[test]
    fn starting_on_the_ground_does_not_cause_a_landing_dip() {
        let mut sway = HandSway::default();
        sway.update(SwayInput::default(), DT);
        assert!(sway.pose(Hand::Right).y.abs() < 0.01);
    }
}
