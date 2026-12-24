//! The bodycam feel: a loose, lagging gun and a camera that rolls a little.
//!
//! The gun is not glued to the screen. Every effect here is a small spring
//! that is pushed by something the player did (looking, walking, shooting)
//! and settles back to zero on its own. The sum of the springs is a
//! [`BodycamPose`] that the game adds on top of the gun's resting position.

use crate::{Shot, SprintPose, Vec2};

/// Longest step the springs will take in one go, so a lag spike cannot make
/// them explode.
const MAX_STEP: f32 = 1.0 / 30.0;

/// Gun shove straight back per unit of weapon kick, in metres.
const KICK_BACK: f32 = 0.045;
/// Gun muzzle lift per unit of weapon kick, in radians.
const KICK_PITCH: f32 = 0.07;
/// Gun twist and roll per unit of random shot twist, in radians.
const KICK_TWIST: f32 = 0.05;
/// How stiffly the gun is pulled back to the middle of the view (a weight of 1).
const LAG_STIFFNESS: f32 = 95.0;
/// How much the gun's swing is slowed down. Low enough to overshoot and wobble once.
const LAG_DAMPING: f32 = 8.5;
/// Farthest the gun can fall behind the view sideways, in radians (about 9 degrees).
const LAG_LIMIT_YAW: f32 = 0.16;
/// Farthest the gun can fall behind the view up or down, in radians (about 6 degrees).
const LAG_LIMIT_PITCH: f32 = 0.11;
/// How far the gun slides in its place per radian it trails, in metres.
const LAG_SLIDE: f32 = 0.30;
/// How far the gun rolls per radian it trails sideways.
const LAG_ROLL: f32 = 0.8;
/// Camera roll per rad/s of turning, in radians.
const CAMERA_ROLL_PER_RATE: f32 = 0.015;
/// Largest camera roll, in radians.
const CAMERA_ROLL_MAX: f32 = 0.07;
/// Idle gun drift sideways at rest, in radians. Grows with tiredness.
const BREATH_YAW: f32 = 0.004;
/// Idle gun drift up and down at rest, in radians. Grows with tiredness.
const BREATH_PITCH: f32 = 0.003;
/// Extra drift when completely out of breath, as a multiple of the rested drift.
const TIRED_DRIFT: f32 = 3.0;
/// Tiredness gained per second of sprinting.
const TIRED_GAIN: f32 = 0.35;
/// Tiredness lost per second of not sprinting.
const TIRED_LOSS: f32 = 0.2;
/// With the sights up, swaying, trailing and breathing shrink by this share (1 would stop them).
const AIM_STEADY: f32 = 0.75;
/// With the sights up, a shot still shoves the gun, but this share less.
const AIM_KICK_LOSS: f32 = 0.30;
/// Running makes the walking sway and bounce this much bigger (1 = twice as big).
const RUN_BOOST: f32 = 3.0;
/// Running: how far the gun nods with each stride, in radians.
const RUN_NOD: f32 = 0.09;
/// Running: how far the gun rocks side to side with each step, in radians.
const RUN_ROCK: f32 = 0.10;
/// How quickly the gun swings into and out of the sprint carry (a critically damped spring).
const SPRINT_STIFFNESS: f32 = 256.0;
/// How fast the walking sway fades in and out, per second (a jump or a stop does not cut it).
const WALK_EASE: f32 = 14.0;
/// In the air the gun floats up a little, in metres.
const AIR_LIFT: f32 = 0.02;
/// Landing: how much speed the drop spring takes from each second spent in the air, up to the
/// limit, in m/s. A plain jump (0.67 s) dips the gun about 3 cm.
const LANDING_PER_AIR_SECOND: f32 = 1.3;
const LANDING_MAX: f32 = 1.5;
/// Share of the gun's landing dip the eyes take too.
const LANDING_EYE_SHARE: f32 = 0.7;
/// How far the muzzle dips per metre the gun drops on landing, in radians.
const LANDING_NOD: f32 = 1.6;
/// A knock of 1 ([`Bodycam::nudge`]) as a share of a shot's shove.
const NUDGE_SHARE: f32 = 0.6;
/// Walking sway side to side at full walking speed, in metres.
const WALK_SWAY: f32 = 0.006;
/// Walking bounce at full walking speed, in metres.
const WALK_BOUNCE: f32 = 0.005;
/// Walking speed at which the sway is at full strength (matches `MoveConfig::walk_speed`).
const WALK_SPEED: f32 = 2.2;
/// Speed above which the player counts as sprinting for the pose. Halfway
/// between walking (2.2 m/s) and sprinting (4.6 m/s).
const SPRINT_SPEED: f32 = 3.4;

/// A spring that pulls a value to a target and loses energy as it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spring {
    value: f32,
    velocity: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    fn new(stiffness: f32, damping: f32) -> Self {
        Self {
            value: 0.0,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    fn push(&mut self, impulse: f32) {
        self.velocity += impulse;
    }

    fn displace(&mut self, amount: f32) {
        self.value += amount;
    }

    fn tune(&mut self, stiffness: f32, damping: f32) {
        self.stiffness = stiffness;
        self.damping = damping;
    }

    fn step(&mut self, target: f32, dt: f32) {
        let accel = self.stiffness * (target - self.value) - self.damping * self.velocity;
        self.velocity += accel * dt;
        self.value += self.velocity * dt;
    }
}

/// The eyes going down to a crouch, flat on the ground, or back up: speeds up and slows down
/// like a body does, and never passes its goal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyeLevel {
    /// Height above the feet, in metres.
    pub height: f32,
    speed: f32,
}

impl EyeLevel {
    /// How quickly the eyes settle at a new height, per second.
    const RATE: f32 = 15.0;
    /// The pull stops growing past this distance, which limits the speed to about 4 m/s.
    const PULL_REACH: f32 = 0.55;

    pub fn at(height: f32) -> Self {
        Self { height, speed: 0.0 }
    }

    /// Moves toward `goal` and returns the height.
    pub fn update(&mut self, goal: f32, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, MAX_STEP);
        let pull = (goal - self.height).clamp(-Self::PULL_REACH, Self::PULL_REACH);
        self.speed += (pull * Self::RATE - 2.0 * self.speed) * Self::RATE * dt;
        self.height += self.speed * dt;
        self.height
    }
}

/// What the bodycam needs to know each frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodycamInput {
    /// Ground speed in metres per second, 0 when airborne.
    pub speed: f32,
    /// Where the feet are in their stride, in radians (`PlayerBody::stride_cycle`).
    /// The gun bounces in step with it: lowest when a foot lands.
    pub stride_cycle: f32,
    /// True when the player is on the ground.
    pub grounded: bool,
    /// How fast the view is turning: x is yaw (positive left), y is pitch
    /// (positive up), in radians per second.
    pub look: Vec2,
    /// How heavy the gun in hand feels (`WeaponSpec::weight`); 1 for none.
    pub weight: f32,
    /// How the gun in hand is carried while sprinting (`WeaponSpec::sprint`).
    pub sprint_pose: SprintPose,
    /// How far the sights are up, from 0 (hip) to 1 (`Aim::blend`). The gun
    /// sways and trails less the further they are up.
    pub aim: f32,
    /// A shot that left the gun this frame.
    pub shot: Option<Shot>,
    /// Share of the walking sway, trailing and breathing the gun keeps, 1 for all of it
    /// (`WeaponClass::sway_scale`).
    pub sway: f32,
}

/// Where the gun is relative to its resting place, and how the camera leans.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BodycamPose {
    /// Sideways, positive right, in metres.
    pub x: f32,
    /// Up, positive up, in metres.
    pub y: f32,
    /// Forward, positive towards the player (back), in metres.
    pub z: f32,
    /// Muzzle up (positive) or down, in radians.
    pub pitch: f32,
    /// Turn left (positive) or right, in radians.
    pub yaw: f32,
    /// Lean to the left (positive) or right, in radians.
    pub roll: f32,
    /// Extra roll of the camera itself, in radians.
    pub camera_roll: f32,
}

impl std::ops::Add for BodycamPose {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self {
            x: self.x + o.x,
            y: self.y + o.y,
            z: self.z + o.z,
            pitch: self.pitch + o.pitch,
            yaw: self.yaw + o.yaw,
            roll: self.roll + o.roll,
            camera_roll: self.camera_roll + o.camera_roll,
        }
    }
}

impl std::ops::Mul<f32> for BodycamPose {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self {
            x: self.x * k,
            y: self.y * k,
            z: self.z * k,
            pitch: self.pitch * k,
            yaw: self.yaw * k,
            roll: self.roll * k,
            camera_roll: self.camera_roll * k,
        }
    }
}

/// The springs and counters behind the bodycam feel.
#[derive(Debug, Clone, PartialEq)]
pub struct Bodycam {
    kick_back: Spring,
    kick_pitch: Spring,
    twist_yaw: Spring,
    twist_roll: Spring,
    lag_yaw: Spring,
    lag_pitch: Spring,
    camera_roll: Spring,
    sprint: Spring,
    walk: f32,
    drop: Spring,
    /// Seconds off the ground.
    airborne: f32,
    tired: f32,
    clock: f32,
}

impl Default for Bodycam {
    fn default() -> Self {
        Self::new()
    }
}

impl Bodycam {
    /// A bodycam at rest.
    pub fn new() -> Self {
        Self {
            kick_back: Spring::new(180.0, 16.0),
            kick_pitch: Spring::new(150.0, 13.0),
            twist_yaw: Spring::new(120.0, 11.0),
            twist_roll: Spring::new(120.0, 11.0),
            lag_yaw: Spring::new(LAG_STIFFNESS, LAG_DAMPING),
            lag_pitch: Spring::new(LAG_STIFFNESS, LAG_DAMPING),
            camera_roll: Spring::new(40.0, 7.0),
            sprint: Spring::new(SPRINT_STIFFNESS, 2.0 * SPRINT_STIFFNESS.sqrt()),
            walk: 0.0,
            drop: Spring::new(130.0, 15.0),
            airborne: 0.0,
            tired: 0.0,
            clock: 0.0,
        }
    }

    /// How far into the sprint pose the gun is, from 0 (ready) to 1 (tucked).
    /// The game blocks shooting while this is high.
    pub fn sprint_blend(&self) -> f32 {
        self.sprint.value.clamp(0.0, 1.0)
    }

    /// Knocks the gun, as a magazine going home or a sight picture settling does. Positive
    /// lifts the muzzle; 1 is a good share of a pistol shot.
    pub fn nudge(&mut self, size: f32) {
        self.kick_back.push(size * NUDGE_SHARE * KICK_BACK * 14.0);
        self.kick_pitch.push(size * NUDGE_SHARE * KICK_PITCH * 14.0);
    }

    /// How far the eyes sink as the legs take a landing, in metres (0 or less).
    pub fn landing_dip(&self) -> f32 {
        self.drop.value.min(0.0) * LANDING_EYE_SHARE
    }

    /// Moves everything forward by `dt` seconds and returns the new pose.
    pub fn update(&mut self, input: BodycamInput, dt: f32) -> BodycamPose {
        let dt = dt.clamp(0.0, MAX_STEP);

        if let Some(shot) = input.shot {
            // Springs measure the push in speed, so scale to land on the
            // distance and angle we want at the first peak.
            self.kick_back.push(shot.kick * KICK_BACK * 14.0);
            self.kick_pitch.push(shot.kick * KICK_PITCH * 14.0);
            self.twist_yaw.push(shot.twist * KICK_TWIST * 12.0);
            self.twist_roll.push(shot.roll * KICK_TWIST * 12.0);
        }
        self.kick_back.step(0.0, dt);
        self.kick_pitch.step(0.0, dt);
        self.twist_yaw.step(0.0, dt);
        self.twist_roll.step(0.0, dt);

        // The gun tries to keep pointing where it was while the view turns, so
        // relative to the view it slides the other way (turn left: it moves
        // right). A spring then pulls it back to the middle, and because the
        // spring is loose the gun swings a little past the middle before it
        // settles. A heavier gun trails further and returns more slowly.
        let weight = input.weight.max(0.1);
        let stiffness = LAG_STIFFNESS / weight;
        let damping = LAG_DAMPING / weight.sqrt();
        self.lag_yaw.tune(stiffness, damping);
        self.lag_pitch.tune(stiffness, damping);
        self.lag_yaw.displace(-input.look.x * dt);
        self.lag_pitch.displace(-input.look.y * dt);
        self.lag_yaw.step(0.0, dt);
        self.lag_pitch.step(0.0, dt);
        self.keep_gun_in_view();
        let roll_target =
            (input.look.x * CAMERA_ROLL_PER_RATE).clamp(-CAMERA_ROLL_MAX, CAMERA_ROLL_MAX);
        self.camera_roll.step(roll_target, dt);

        let wants_sprint = input.grounded && input.speed >= SPRINT_SPEED;
        self.sprint.step(f32::from(wants_sprint), dt);
        let sprint = self.sprint_blend();

        if input.grounded {
            if self.airborne > 0.0 {
                self.drop.push(-(self.airborne * LANDING_PER_AIR_SECOND).min(LANDING_MAX));
            }
            self.airborne = 0.0;
        } else {
            self.airborne += dt;
        }
        self.drop.step(if input.grounded { 0.0 } else { AIR_LIFT }, dt);

        let sprinting = f32::from(wants_sprint);
        self.tired = (self.tired + (TIRED_GAIN * sprinting - TIRED_LOSS * (1.0 - sprinting)) * dt)
            .clamp(0.0, 1.0);
        self.clock += dt;
        let drift = 1.0 + TIRED_DRIFT * self.tired;
        let breath_yaw = (self.clock * 1.3).sin() * BREATH_YAW * drift;
        let breath_pitch = (self.clock * 0.9 + 1.0).sin() * BREATH_PITCH * drift;

        let walk = if input.grounded { (input.speed / WALK_SPEED).min(1.0) } else { 0.0 };
        self.walk += (walk - self.walk) * (1.0 - (-WALK_EASE * dt).exp());
        let walk_amount = self.walk * (1.0 + RUN_BOOST * sprint);
        let cycle = input.stride_cycle;

        let (lag_yaw, lag_pitch) = (self.lag_yaw.value, self.lag_pitch.value);
        let carry = input.sprint_pose;
        let aim = input.aim.clamp(0.0, 1.0);
        let steady = (1.0 - AIM_STEADY * aim) * input.sway.clamp(0.0, 1.0);
        let kick = 1.0 - AIM_KICK_LOSS * aim;
        BodycamPose {
            x: (cycle.sin() * WALK_SWAY * walk_amount - lag_yaw * LAG_SLIDE) * steady
                - sprint * carry.left,
            y: (-(1.0 + (cycle * 2.0).cos()) / 2.0 * WALK_BOUNCE * walk_amount
                + lag_pitch * LAG_SLIDE)
                * steady
                + sprint * carry.up
                + self.drop.value,
            z: self.kick_back.value * kick + sprint * carry.back,
            pitch: self.kick_pitch.value * kick
                + (lag_pitch + breath_pitch) * steady
                + sprint * carry.pitch
                - (cycle * 2.0).cos() * RUN_NOD * sprint
                + self.drop.value * LANDING_NOD,
            yaw: self.twist_yaw.value * kick + (lag_yaw + breath_yaw) * steady + sprint * carry.yaw,
            roll: self.twist_roll.value * kick
                + lag_yaw * LAG_ROLL * steady
                + sprint * carry.roll
                + cycle.sin() * RUN_ROCK * sprint,
            camera_roll: (self.camera_roll.value * steady).clamp(-CAMERA_ROLL_MAX, CAMERA_ROLL_MAX),
        }
    }

    /// Stops the gun from falling out of view: the trail is limited to an
    /// ellipse, and the part of the swing that pushes outward is dropped.
    fn keep_gun_in_view(&mut self) {
        // Work in units of the limits, where the allowed area is a unit circle.
        let (u, w) = (
            self.lag_yaw.value / LAG_LIMIT_YAW,
            self.lag_pitch.value / LAG_LIMIT_PITCH,
        );
        let size = u.hypot(w);
        if size <= 1.0 {
            return;
        }
        let (nu, nw) = (u / size, w / size);
        self.lag_yaw.value = nu * LAG_LIMIT_YAW;
        self.lag_pitch.value = nw * LAG_LIMIT_PITCH;
        let (vu, vw) = (
            self.lag_yaw.velocity / LAG_LIMIT_YAW,
            self.lag_pitch.velocity / LAG_LIMIT_PITCH,
        );
        let outward = vu * nu + vw * nw;
        if outward > 0.0 {
            self.lag_yaw.velocity = (vu - outward * nu) * LAG_LIMIT_YAW;
            self.lag_pitch.velocity = (vw - outward * nw) * LAG_LIMIT_PITCH;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;
    use crate::{Armory, Held, WeaponKind};

    const DT: f32 = 1.0 / 60.0;

    fn idle() -> BodycamInput {
        BodycamInput {
            speed: 0.0,
            stride_cycle: 0.0,
            grounded: true,
            look: Vec2::new(0.0, 0.0),
            weight: 1.0,
            sprint_pose: SprintPose::default(),
            aim: 0.0,
            shot: None,
            sway: 1.0,
        }
    }

    /// Moves the stride clock on as the feet would (one step is pi radians,
    /// 1.5 m walking and 2.2 m sprinting).
    fn advance(input: &mut BodycamInput) {
        let stride = if input.speed > 3.4 { 2.2 } else { 1.5 };
        input.stride_cycle += input.speed * DT / stride * PI;
    }

    fn settle(cam: &mut Bodycam, input: BodycamInput, seconds: f32) -> BodycamPose {
        let mut input = input;
        let mut pose = BodycamPose::default();
        for _ in 0..(seconds / DT) as usize {
            advance(&mut input);
            pose = cam.update(input, DT);
        }
        pose
    }

    fn a_shot() -> Shot {
        let mut armory = Armory::new(3);
        armory.select(Held::Gun(WeaponKind::Ak47));
        for _ in 0..120 {
            armory.update(false, DT);
        }
        (0..10)
            .find_map(|_| armory.update(true, DT))
            .expect("the rifle should fire")
    }

    #[test]
    fn at_rest_the_gun_only_drifts_a_hair() {
        let mut cam = Bodycam::new();
        let pose = settle(&mut cam, idle(), 1.0);
        assert!(pose.x.abs() < 1e-4 && pose.y.abs() < 1e-4 && pose.z.abs() < 1e-4);
        assert!(pose.yaw.abs() < 0.01 && pose.pitch.abs() < 0.01 && pose.roll.abs() < 1e-3);
        assert!(pose.camera_roll.abs() < 1e-3);
    }

    #[test]
    fn a_shot_shoves_the_gun_back_and_lifts_the_muzzle_then_settles() {
        let mut cam = Bodycam::new();
        let mut shot_frame = idle();
        shot_frame.shot = Some(a_shot());
        let mut peak_back = 0.0_f32;
        let mut peak_pitch = 0.0_f32;
        let mut pose = cam.update(shot_frame, DT);
        for _ in 0..30 {
            peak_back = peak_back.max(pose.z);
            peak_pitch = peak_pitch.max(pose.pitch);
            pose = cam.update(idle(), DT);
        }
        assert!(peak_back > 0.01, "back {peak_back}");
        assert!(peak_pitch > 0.02, "pitch {peak_pitch}");
        let settled = settle(&mut cam, idle(), 2.0);
        assert!(settled.z.abs() < 1e-3 && settled.pitch.abs() < 0.01);
    }

    #[test]
    fn turning_left_makes_the_gun_trail_to_the_right_and_the_camera_lean() {
        let mut cam = Bodycam::new();
        let mut turning = idle();
        turning.look = Vec2::new(3.0, 0.0);
        let pose = settle(&mut cam, turning, 0.5);
        assert!(pose.yaw < -0.02, "gun yaw {}", pose.yaw);
        assert!(pose.camera_roll > 0.01, "camera roll {}", pose.camera_roll);
    }

    /// Turns left at `rate` rad/s for `seconds`, then stops, and returns the
    /// gun's yaw each frame for `total` seconds.
    fn yaw_after_a_turn(weight: f32, rate: f32, seconds: f32, total: f32) -> Vec<f32> {
        let mut cam = Bodycam::new();
        let mut input = idle();
        input.weight = weight;
        let mut yaws = Vec::new();
        for frame in 0..(total / DT) as usize {
            input.look = if (frame as f32 * DT) < seconds {
                Vec2::new(rate, 0.0)
            } else {
                Vec2::new(0.0, 0.0)
            };
            yaws.push(cam.update(input, DT).yaw);
        }
        yaws
    }

    #[test]
    fn the_gun_swings_back_past_the_middle_after_a_quick_turn() {
        let yaws = yaw_after_a_turn(1.0, 3.0, 0.15, 1.5);
        let lowest = yaws.iter().copied().fold(f32::MAX, f32::min);
        let highest_after = yaws.iter().skip(25).copied().fold(f32::MIN, f32::max);
        assert!(lowest < -0.05, "trailed to {lowest}");
        assert!(highest_after > 0.0, "never overshot, peak {highest_after}");
        let last = *yaws.last().expect("frames");
        assert!(last.abs() < 0.01, "still at {last}");
    }

    #[test]
    fn a_heavier_gun_trails_further_than_a_light_one() {
        let trail = |weight: f32| {
            yaw_after_a_turn(weight, 1.0, 0.5, 0.7)
                .iter()
                .copied()
                .fold(f32::MAX, f32::min)
        };
        let (light, heavy) = (trail(0.85), trail(1.5));
        assert!(heavy < light - 0.01, "light {light}, heavy {heavy}");
    }

    #[test]
    fn the_gun_slides_and_rolls_with_its_trail() {
        let mut cam = Bodycam::new();
        let mut turning = idle();
        turning.look = Vec2::new(2.0, 0.0);
        let pose = settle(&mut cam, turning, 0.3);
        assert!(pose.x > 0.005, "slide {}", pose.x);
        assert!(pose.roll < -0.01, "roll {}", pose.roll);
    }

    #[test]
    fn a_tired_player_holds_the_gun_less_steady() {
        let drift = |cam: &mut Bodycam| {
            let mut lo = f32::MAX;
            let mut hi = f32::MIN;
            for _ in 0..(3.0 / DT) as usize {
                let pose = cam.update(idle(), DT);
                lo = lo.min(pose.yaw);
                hi = hi.max(pose.yaw);
            }
            hi - lo
        };
        let mut rested = Bodycam::new();
        settle(&mut rested, idle(), 1.0);
        let mut sprinted = Bodycam::new();
        let mut run = idle();
        run.speed = 4.6;
        settle(&mut sprinted, run, 3.0);
        settle(&mut sprinted, idle(), 0.8);
        assert!(drift(&mut sprinted) > drift(&mut rested) * 1.5);
    }

    #[test]
    fn the_lag_never_exceeds_its_limit() {
        let mut cam = Bodycam::new();
        let mut wild = idle();
        wild.look = Vec2::new(500.0, -500.0);
        let pose = settle(&mut cam, wild, 1.0);
        assert!(pose.yaw.abs() <= LAG_LIMIT_YAW + 0.02, "yaw {}", pose.yaw);
        assert!(
            pose.pitch.abs() <= LAG_LIMIT_PITCH + 0.02,
            "pitch {}",
            pose.pitch
        );
        assert!(pose.camera_roll.abs() <= CAMERA_ROLL_MAX);
    }

    #[test]
    fn sprinting_turns_the_gun_across_the_chest_and_walking_does_not() {
        let mut walking = idle();
        walking.speed = 2.2;
        let mut sprinting = idle();
        sprinting.speed = 4.6;
        let walk = settle(&mut Bodycam::new(), walking, 1.0);
        let sprint = settle(&mut Bodycam::new(), sprinting, 1.0);
        assert!(sprint.yaw > 0.3, "sprint yaw {}", sprint.yaw);
        assert!(walk.yaw.abs() < 0.05, "walk yaw {}", walk.yaw);
    }

    #[test]
    fn sprinting_tucks_the_gun_in_toward_the_chest() {
        let mut sprinting = idle();
        sprinting.speed = 4.6;
        let mut cam = Bodycam::new();
        let pose = settle(&mut cam, sprinting, 1.0);
        assert!(pose.y > 0.05, "raised {}", pose.y);
        assert!(pose.z > 0.12, "pulled back {}", pose.z);
        assert!(pose.x < -0.10, "toward the middle {}", pose.x);
        assert!(pose.yaw > 0.3, "across the chest {}", pose.yaw);
        assert!(cam.sprint_blend() > 0.95);
        let rested = settle(&mut cam, idle(), 1.5);
        assert!(rested.x.abs() < 0.01 && rested.z.abs() < 0.01 && cam.sprint_blend() < 0.05);
    }

    #[test]
    fn running_bounces_the_gun_more_than_walking() {
        let range = |speed: f32| {
            let mut cam = Bodycam::new();
            let mut input = idle();
            input.speed = speed;
            settle(&mut cam, input, 1.0);
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for _ in 0..(1.0 / DT) as usize {
                advance(&mut input);
                let pose = cam.update(input, DT);
                lo = lo.min(pose.roll);
                hi = hi.max(pose.roll);
            }
            hi - lo
        };
        assert!(range(4.6) > range(2.2) * 3.0);
    }

    #[test]
    fn the_gun_is_lowest_when_a_foot_lands_and_highest_between_steps() {
        let height_at = |cycle: f32| {
            let mut input = idle();
            input.speed = 4.6;
            let mut cam = Bodycam::new();
            // Hold the stride clock still so the pose settles at this point of the stride.
            input.stride_cycle = cycle;
            (0..120)
                .map(|_| cam.update(input, DT))
                .last()
                .expect("frames")
                .y
        };
        let (first_foot, between, second_foot) =
            (height_at(0.0), height_at(FRAC_PI_2), height_at(PI));
        assert!(
            first_foot < between - 0.01,
            "landed {first_foot}, between {between}"
        );
        assert!(
            (first_foot - second_foot).abs() < 1e-4,
            "both feet should bounce the same"
        );
    }

    #[test]
    fn being_in_the_air_never_counts_as_sprinting() {
        let mut jumping = idle();
        jumping.speed = 4.6;
        jumping.grounded = false;
        let pose = settle(&mut Bodycam::new(), jumping, 1.0);
        assert!(pose.yaw.abs() < 0.05);
    }

    #[test]
    fn aiming_steadies_the_gun_while_walking_and_turning() {
        let spread = |aim: f32| {
            let mut input = idle();
            input.speed = 2.2;
            input.aim = aim;
            let mut cam = Bodycam::new();
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for step in 0..240 {
                input.look = Vec2::new(if step % 40 < 8 { 1.5 } else { 0.0 }, 0.0);
                advance(&mut input);
                let pose = cam.update(input, DT);
                lo = lo.min(pose.x + pose.yaw);
                hi = hi.max(pose.x + pose.yaw);
            }
            hi - lo
        };
        let (hip, sights) = (spread(0.0), spread(1.0));
        assert!(sights < hip * 0.4, "hip {hip} sights {sights}");
    }

    #[test]
    fn a_shot_still_shoves_the_gun_a_little_less_when_aimed() {
        let kick = |aim: f32| {
            let mut input = idle();
            input.aim = aim;
            input.shot = Some(a_shot());
            let mut cam = Bodycam::new();
            let first = cam.update(input, DT);
            first.pitch
        };
        let (hip, sights) = (kick(0.0), kick(1.0));
        assert!(sights > 0.0 && sights < hip, "hip {hip} sights {sights}");
    }

    #[test]
    fn each_gun_carries_its_own_sprint_pose() {
        let carried = |kind: WeaponKind| {
            let mut input = idle();
            input.speed = 4.6;
            input.sprint_pose = kind.spec().sprint;
            settle(&mut Bodycam::new(), input, 1.0)
        };
        let (pistol, rifle) = (carried(WeaponKind::M1911), carried(WeaponKind::Ak47));
        // The pistol is lifted with its muzzle up; the rifle stays low and close.
        assert!(
            pistol.y > rifle.y + 0.08,
            "pistol {} rifle {}",
            pistol.y,
            rifle.y
        );
        assert!(pistol.pitch > 0.5 && rifle.pitch < 0.2);
        assert!(rifle.z > pistol.z, "the rifle is held in closer");
    }

    #[test]
    fn the_eyes_go_down_and_up_smoothly_and_in_good_time() {
        for (from, to) in [(1.65, 1.1), (1.65, 0.35), (0.35, 1.65)] {
            let mut eyes = EyeLevel::at(from);
            let (mut last_step, mut frames) = (0.0_f32, 0);
            while (eyes.height - to).abs() > 0.01 {
                let before = eyes.height;
                let step = eyes.update(to, DT) - before;
                assert!((step - last_step).abs() < 0.04, "a jerk of {} m", step - last_step);
                assert!((step >= 0.0) == (to > from) || step.abs() < 1e-4, "went the wrong way");
                last_step = step;
                frames += 1;
            }
            assert!((10..45).contains(&frames), "{from} to {to} took {frames} frames");
        }
    }

    #[test]
    fn a_landing_dips_the_gun_and_the_eyes_and_they_come_back() {
        let mut cam = Bodycam::new();
        let mut flying = idle();
        flying.grounded = false;
        assert!(settle(&mut cam, flying, 0.67).y > 0.01, "no lift in the air");
        let (mut last, mut lowest, mut fastest) = (cam.update(idle(), DT).y, 0.0_f32, 0.0_f32);
        for _ in 0..40 {
            let y = cam.update(idle(), DT).y;
            lowest = lowest.min(y);
            fastest = fastest.max((y - last).abs());
            last = y;
        }
        assert!(lowest < -0.015 && lowest > -0.08, "dipped to {lowest}");
        assert!(fastest < 0.02, "{fastest} m in one frame");
        settle(&mut cam, idle(), 1.0);
        assert!(cam.landing_dip() > -1e-3);
    }

    #[test]
    fn a_nudge_lifts_the_muzzle_less_than_a_shot_and_settles() {
        let mut cam = Bodycam::new();
        cam.nudge(0.3);
        let peak = (0..20).map(|_| cam.update(idle(), DT).pitch).fold(0.0, f32::max);
        assert!(peak > 0.004 && peak < 0.03, "peak {peak}");
        assert!(settle(&mut cam, idle(), 1.5).pitch.abs() < 0.005);
    }

    #[test]
    fn a_huge_frame_time_does_not_blow_the_springs_up() {
        let mut cam = Bodycam::new();
        let mut shot_frame = idle();
        shot_frame.shot = Some(a_shot());
        let pose = cam.update(shot_frame, 5.0);
        assert!(pose.z.is_finite() && pose.z.abs() < 1.0);
    }
}
