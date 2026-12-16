//! Sight sway while aiming down the sights.
//!
//! The sights move apart from the camera. Moving the mouse while aiming slides the sights
//! across the screen and the camera stays still, until the sights are a set share of the way
//! from the middle toward either edge; from there on the camera turns with the mouse and the
//! sights stay at that line. A little drift, strafe lag and shot kick can push them too.
//!
//! All lateral positions here are percentages of the half-width of the screen with the middle
//! at 0: -100 is the left edge, +100 the right edge, so 20 is a fifth of the way from the
//! middle to the right edge (a tenth of the whole screen width). The same percentages work at
//! any resolution or aspect ratio; [`Viewport`] converts them to angles for the current zoom.
//! Vertical numbers are percentages of the half-height, up positive.

use std::f32::consts::TAU;

/// The longest single spring step, in seconds. Longer frames are split so the spring stays stable.
const MAX_SPRING_STEP: f32 = 1.0 / 120.0;
/// The longest frame the sway accepts, in seconds.
const MAX_FRAME: f32 = 0.1;

/// Every tunable number of the sway. See [`SwayConfig::default`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwayConfig {
    /// Where the middle is, as a percentage. Always 0 unless the sight is meant to rest off-centre.
    pub origin_percent: f32,
    /// How far from the middle (percent of the half-width, either side) the sights may sway
    /// before the camera starts to follow.
    pub camera_follow_threshold_percent: f32,
    /// The same line above the middle, as a share of the half-height. It is nearer than the
    /// others because the sights run out of room sooner looking up.
    pub camera_follow_threshold_up_percent: f32,
    /// The fastest the camera follows, in percent of the half-width per second.
    pub camera_follow_speed: f32,
    /// How hard the camera follows: per second, the share of the excess past the threshold it
    /// closes. Higher is a tighter chase.
    pub camera_follow_strength: f32,
    /// How far the idle drift sweeps left and right at the start, in percent of the half-width.
    pub idle_horizontal_amplitude_percent: f32,
    /// How far the idle drift sweeps up and down, in percent of the half-height.
    pub idle_vertical_amplitude_percent: f32,
    /// Idle drift speed in cycles per second.
    pub idle_frequency: f32,
    /// Seconds of continuous aiming with only light sway.
    pub fatigue_start_seconds: f32,
    /// Seconds after that over which the sway grows to its largest.
    pub fatigue_ramp_duration: f32,
    /// The idle drift's size at full fatigue, as a multiple of its starting size.
    pub max_fatigue_multiplier: f32,
    /// How far strafing pushes the sights, in percent of the half-width per m/s (they lag behind).
    pub strafe_sway_factor_percent: f32,
    /// How far turning pushes the sights, in percent of the half-width per rad/s (they lag behind).
    pub turn_lag_factor_percent: f32,
    /// Spring stiffness (per second squared).
    pub spring_stiffness: f32,
    /// Spring damping (per second). Under 2 * sqrt(stiffness) the sights overshoot a little.
    pub spring_damping: f32,
    /// The sights never leave this share of the half-width, either side.
    pub max_horizontal_clamp_percent: f32,
    /// The sights never leave this share of the half-height, either side.
    pub max_vertical_clamp_percent: f32,
}

impl Default for SwayConfig {
    fn default() -> Self {
        Self {
            origin_percent: 0.0,
            camera_follow_threshold_percent: 10.0,
            camera_follow_threshold_up_percent: 10.0,
            camera_follow_speed: 160.0,
            camera_follow_strength: 4.0,
            idle_horizontal_amplitude_percent: 2.0,
            idle_vertical_amplitude_percent: 0.6,
            idle_frequency: 0.35,
            fatigue_start_seconds: 1.5,
            fatigue_ramp_duration: 6.0,
            max_fatigue_multiplier: 2.4,
            strafe_sway_factor_percent: 1.5,
            turn_lag_factor_percent: 0.0,
            spring_stiffness: 90.0,
            spring_damping: 11.0,
            max_horizontal_clamp_percent: 45.0,
            max_vertical_clamp_percent: 15.0,
        }
    }
}

impl SwayConfig {
    /// The same sway with its idle drift and strafe lag multiplied by `scale` (1 = unchanged).
    #[must_use]
    pub fn scaled(self, scale: f32) -> Self {
        Self {
            idle_horizontal_amplitude_percent: self.idle_horizontal_amplitude_percent * scale,
            idle_vertical_amplitude_percent: self.idle_vertical_amplitude_percent * scale,
            strafe_sway_factor_percent: self.strafe_sway_factor_percent * scale,
            turn_lag_factor_percent: self.turn_lag_factor_percent * scale,
            ..self
        }
    }
}

/// How the screen maps percentages to angles: the tangent of half the horizontal field of view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    tan_half_horizontal: f32,
    tan_half_vertical: f32,
}

impl Viewport {
    /// From the vertical field of view in radians and width over height.
    #[must_use]
    pub fn new(vertical_fov: f32, aspect: f32) -> Self {
        let tan_half_vertical = (vertical_fov * 0.5).tan();
        Self {
            tan_half_horizontal: tan_half_vertical * aspect.max(0.1),
            tan_half_vertical,
        }
    }

    /// The turn, in radians, that moves something dead ahead by `percent` of the half-width.
    #[must_use]
    pub fn yaw_of_percent(&self, percent: f32) -> f32 {
        (percent * 0.01 * self.tan_half_horizontal).atan()
    }

    /// The share of the half-width that a turn of `radians` covers.
    #[must_use]
    pub fn percent_of_yaw(&self, radians: f32) -> f32 {
        radians.tan() / self.tan_half_horizontal * 100.0
    }

    /// The share of the half-height that a tilt of `radians` covers.
    #[must_use]
    pub fn percent_of_pitch(&self, radians: f32) -> f32 {
        radians.tan() / self.tan_half_vertical * 100.0
    }

    /// Like [`Viewport::yaw_of_percent`], for the half-height.
    #[must_use]
    pub fn pitch_of_percent(&self, percent: f32) -> f32 {
        (percent * 0.01 * self.tan_half_vertical).atan()
    }
}

/// A damped spring that chases a target. Position and velocity are in percent and percent/s.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spring {
    pub position: f32,
    pub velocity: f32,
}

impl Spring {
    /// Moves toward `target`. Long steps are split, so the result hardly depends on the frame rate.
    pub fn update(&mut self, target: f32, stiffness: f32, damping: f32, dt: f32) {
        let mut left = dt.max(0.0);
        while left > 0.0 {
            let step = left.min(MAX_SPRING_STEP);
            let acceleration = stiffness * (target - self.position) - damping * self.velocity;
            self.velocity += acceleration * step;
            self.position += self.velocity * step;
            left -= step;
        }
    }
}

/// What the player is doing this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SightInput {
    /// How far the sights are up, 0 to 1 (`Aim::blend`). Below a small value the sway is off.
    pub aim: f32,
    /// Sideways speed in m/s, right positive.
    pub strafe_speed: f32,
    /// How fast the view is turning, in rad/s, left positive (like yaw).
    pub turn_rate: f32,
}

/// What the sway asks of the game this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SightOutput {
    /// Where the sights are sideways: percent of the half-width from the middle, right positive.
    pub lateral_percent: f32,
    /// Where the sights are up and down: percent of the half-height, up positive.
    pub vertical_percent: f32,
    /// How much further to turn the camera this frame, in radians, left positive (like yaw).
    pub camera_yaw: f32,
}

/// The sway of the sights.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeaponSway {
    /// Where the mouse has put the sights, in percent of the half-width, right positive. It stays
    /// where it is until the mouse moves it again, and is reset when the sights come down.
    steer: f32,
    /// The same up and down, in percent of the half-height, up positive.
    steer_y: f32,
    x: Spring,
    y: Spring,
    clock: f32,
    aiming_seconds: f32,
}

impl WeaponSway {
    /// A sway at rest.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Knocks the sights: a sideways and an up kick in percent per second, right and up positive.
    pub fn apply_recoil_impulse(&mut self, lateral_kick: f32, vertical_kick: f32) {
        self.x.velocity += lateral_kick;
        self.y.velocity += vertical_kick;
    }

    /// Where the sights are now, without moving anything.
    #[must_use]
    pub fn lateral_percent(&self) -> f32 {
        self.steer + self.x.position
    }

    /// Where the sights are up and down now, without moving anything.
    #[must_use]
    pub fn vertical_percent(&self) -> f32 {
        self.steer_y + self.y.position
    }

    /// Moves the sights with the mouse: `turn` is the turn the mouse asked for, in radians, left
    /// positive (like yaw), and `tilt` the same up and down, up positive. While the sights stay
    /// inside the lines on every side only the sights move and `(0, 0)` is returned. What does
    /// not fit is the camera's: the return value is how far to turn and tilt the camera instead
    /// (yaw left positive, pitch up positive), and the sights stay on the line.
    pub fn steer(
        &mut self,
        turn: f32,
        tilt: f32,
        config: &SwayConfig,
        viewport: &Viewport,
    ) -> (f32, f32) {
        let limit = config.camera_follow_threshold_percent;
        let wanted = self.lateral_percent() + viewport.percent_of_yaw(-turn);
        let (low, high) = (config.origin_percent - limit, config.origin_percent + limit);
        let overflow = wanted - wanted.clamp(low, high);
        self.steer = wanted - overflow - self.x.position;

        let wanted_y = self.vertical_percent() + viewport.percent_of_pitch(tilt);
        let up = config.camera_follow_threshold_up_percent;
        let overflow_y = wanted_y - wanted_y.clamp(-limit, up);
        self.steer_y = wanted_y - overflow_y - self.y.position;

        // Sights pushed off to the right turn the camera right, which is a negative yaw; sights
        // pushed up tilt the camera up.
        (
            -viewport.yaw_of_percent(overflow),
            viewport.pitch_of_percent(overflow_y),
        )
    }

    /// The idle drift's size: 1 for the first 1.5 s of aiming, then growing to the maximum.
    fn fatigue(&self, config: &SwayConfig) -> f32 {
        let over = (self.aiming_seconds - config.fatigue_start_seconds).max(0.0);
        let t = (over / config.fatigue_ramp_duration.max(0.01)).min(1.0);
        1.0 + (config.max_fatigue_multiplier - 1.0) * t
    }

    /// Advances the sway by `dt` seconds (at most 0.1 s is used).
    pub fn update(
        &mut self,
        input: SightInput,
        config: &SwayConfig,
        viewport: &Viewport,
        dt: f32,
    ) -> SightOutput {
        let dt = dt.clamp(0.0, MAX_FRAME);
        let aiming = input.aim > 0.02;
        if aiming {
            self.aiming_seconds += dt;
            self.clock += dt;
        } else {
            self.aiming_seconds = 0.0;
            self.steer = 0.0;
            self.steer_y = 0.0;
        }

        // Where the sights would sit if nothing pushed them: the idle drift, plus the lag from
        // strafing (they trail the body) and from turning (they trail the view).
        let (mut target_x, mut target_y) = (config.origin_percent, 0.0);
        if aiming {
            let fatigue = self.fatigue(config);
            let t = self.clock * config.idle_frequency;
            target_x += config.idle_horizontal_amplitude_percent
                * fatigue
                * (0.55 * (TAU * t).sin()
                    + 0.25 * (TAU * t * 0.37 + 1.3).sin()
                    + 0.45 * noise(t * 1.7));
            target_y += config.idle_vertical_amplitude_percent
                * fatigue
                * (0.5 * (TAU * t * 0.8 + 0.6).sin() + 0.5 * noise(t * 1.3 + 40.0));
            target_x -= input.strafe_speed * config.strafe_sway_factor_percent;
            // Turning left leaves the sights behind to the right.
            target_x += input.turn_rate * config.turn_lag_factor_percent;
        }
        let limit_x = config.max_horizontal_clamp_percent;
        let limit_y = config.max_vertical_clamp_percent;
        target_x = target_x.clamp(-limit_x, limit_x);
        target_y = target_y.clamp(-limit_y, limit_y);

        self.x
            .update(target_x, config.spring_stiffness, config.spring_damping, dt);
        self.y
            .update(target_y, config.spring_stiffness, config.spring_damping, dt);
        // A kick must not push the sights out of view either.
        for (spring, limit) in [(&mut self.x, limit_x), (&mut self.y, limit_y)] {
            if spring.position.abs() > limit {
                spring.position = spring.position.clamp(-limit, limit);
                spring.velocity = 0.0;
            }
        }

        // Camera follow: only the part past the threshold counts, and the camera turns toward
        // the sights. Turning the camera by some angle brings the sights that much nearer the
        // middle (they stay pointed where they were), so the offset shrinks by the same amount.
        let from_middle = self.lateral_percent() - config.origin_percent;
        let excess = from_middle.abs() - config.camera_follow_threshold_percent;
        let mut camera_yaw = 0.0;
        if excess > 0.0 && aiming {
            let rate = (excess * config.camera_follow_strength).min(config.camera_follow_speed);
            let turn_right = viewport.yaw_of_percent(rate * dt).copysign(from_middle);
            let moved = viewport.percent_of_yaw(turn_right.abs()).min(excess);
            self.steer -= moved.copysign(from_middle);
            camera_yaw = -turn_right.abs().copysign(from_middle);
        }

        SightOutput {
            lateral_percent: self.lateral_percent(),
            vertical_percent: self.vertical_percent(),
            camera_yaw,
        }
    }
}

/// Smooth 1D gradient noise from -1 to 1, the same for the same input.
fn noise(x: f32) -> f32 {
    let cell = x.floor();
    let along = x - cell;
    let gradient = |lattice: f32| -> f32 {
        let mut hash = (lattice as i32 as u32).wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
        hash ^= hash >> 15;
        hash = hash.wrapping_mul(0x2C1B_3C6D);
        hash ^= hash >> 12;
        (hash & 0xFFFF) as f32 / 32767.5 - 1.0
    };
    let fade = along * along * along * (along * (along * 6.0 - 15.0) + 10.0);
    let from_left = gradient(cell) * along;
    let from_right = gradient(cell + 1.0) * (along - 1.0);
    ((from_left + (from_right - from_left) * fade) * 2.0).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn view() -> Viewport {
        Viewport::new(60f32.to_radians(), 16.0 / 9.0)
    }

    fn aiming() -> SightInput {
        SightInput {
            aim: 1.0,
            ..SightInput::default()
        }
    }

    fn run(
        sway: &mut WeaponSway,
        input: SightInput,
        config: &SwayConfig,
        seconds: f32,
    ) -> Vec<SightOutput> {
        let steps = (seconds / DT) as usize;
        (0..steps)
            .map(|_| sway.update(input, config, &view(), DT))
            .collect()
    }

    #[test]
    fn percent_and_angle_convert_both_ways() {
        let v = view();
        for percent in [-80.0, -20.0, 0.0, 5.0, 45.0, 100.0] {
            assert!((v.percent_of_yaw(v.yaw_of_percent(percent)) - percent).abs() < 1e-3);
        }
        // 100 percent is the half horizontal field of view.
        let half = (60f32.to_radians() * 0.5).tan() * 16.0 / 9.0;
        assert!((v.yaw_of_percent(100.0) - half.atan()).abs() < 1e-5);
    }

    #[test]
    fn a_spring_settles_on_its_target() {
        let mut spring = Spring {
            position: 30.0,
            velocity: 0.0,
        };
        for _ in 0..300 {
            spring.update(0.0, 90.0, 11.0, DT);
        }
        assert!(spring.position.abs() < 0.01 && spring.velocity.abs() < 0.01);
    }

    #[test]
    fn the_spring_does_not_depend_much_on_the_frame_rate() {
        let mut slow = Spring::default();
        let mut fast = Spring::default();
        for _ in 0..30 {
            slow.update(10.0, 90.0, 11.0, 1.0 / 30.0);
        }
        for _ in 0..240 {
            fast.update(10.0, 90.0, 11.0, 1.0 / 240.0);
        }
        assert!((slow.position - fast.position).abs() < 0.05);
    }

    #[test]
    fn nothing_sways_with_the_sights_down() {
        let mut sway = WeaponSway::new();
        let config = SwayConfig::default();
        let input = SightInput {
            aim: 0.0,
            strafe_speed: 3.0,
            turn_rate: 2.0,
        };
        for out in run(&mut sway, input, &config, 2.0) {
            assert!(out.lateral_percent.abs() < 1e-3 && out.camera_yaw.abs() < 1e-9);
        }
    }

    #[test]
    fn the_idle_drift_sweeps_both_ways_and_stays_inside_the_clamp() {
        let mut sway = WeaponSway::new();
        let config = SwayConfig::default();
        let outs = run(&mut sway, aiming(), &config, 20.0);
        let lo = outs
            .iter()
            .map(|o| o.lateral_percent)
            .fold(f32::MAX, f32::min);
        let hi = outs
            .iter()
            .map(|o| o.lateral_percent)
            .fold(f32::MIN, f32::max);
        assert!(lo < -2.0 && hi > 2.0, "range {lo} to {hi}");
        let limit = config.max_horizontal_clamp_percent;
        assert!(outs.iter().all(|o| o.lateral_percent.abs() <= limit + 1e-3));
        assert!(
            outs.iter()
                .all(|o| o.vertical_percent.abs() <= config.max_vertical_clamp_percent + 1e-3)
        );
    }

    #[test]
    fn the_drift_is_wider_sideways_than_up_and_down() {
        let mut sway = WeaponSway::new();
        let config = SwayConfig::default();
        let outs = run(&mut sway, aiming(), &config, 30.0);
        let wide =
            |f: fn(&SightOutput) -> f32| outs.iter().map(f).fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!(wide(|o| o.lateral_percent) > 2.0 * wide(|o| o.vertical_percent));
    }

    #[test]
    fn holding_the_sights_up_makes_the_drift_grow_after_the_first_second_and_a_half() {
        let config = SwayConfig::default();
        assert!((WeaponSway::new().fatigue(&config) - 1.0).abs() < 1e-6);
        let mut sway = WeaponSway::new();
        run(&mut sway, aiming(), &config, 1.4);
        assert!((sway.fatigue(&config) - 1.0).abs() < 1e-6);
        run(&mut sway, aiming(), &config, 3.0);
        assert!(sway.fatigue(&config) > 1.2);
        run(&mut sway, aiming(), &config, 20.0);
        assert!((sway.fatigue(&config) - config.max_fatigue_multiplier).abs() < 1e-3);
        // Lowering the sights rests the arms.
        sway.update(SightInput::default(), &config, &view(), DT);
        assert!((sway.fatigue(&config) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn strafing_right_leaves_the_sights_to_the_left_and_turning_left_leaves_them_to_the_right() {
        let config = SwayConfig {
            idle_horizontal_amplitude_percent: 0.0,
            idle_vertical_amplitude_percent: 0.0,
            strafe_sway_factor_percent: 3.0,
            turn_lag_factor_percent: 1.4,
            ..SwayConfig::default()
        };
        let mut strafing = WeaponSway::new();
        let input = SightInput {
            strafe_speed: 3.0,
            ..aiming()
        };
        let out = *run(&mut strafing, input, &config, 1.0).last().unwrap();
        assert!(out.lateral_percent < -5.0, "{}", out.lateral_percent);
        let mut turning = WeaponSway::new();
        let input = SightInput {
            turn_rate: 2.0,
            ..aiming()
        };
        let out = *run(&mut turning, input, &config, 1.0).last().unwrap();
        assert!(out.lateral_percent > 1.0, "{}", out.lateral_percent);
    }

    #[test]
    fn a_shot_knocks_the_sights_sideways_and_they_come_back() {
        let config = SwayConfig {
            idle_horizontal_amplitude_percent: 0.0,
            idle_vertical_amplitude_percent: 0.0,
            ..SwayConfig::default()
        };
        let mut sway = WeaponSway::new();
        run(&mut sway, aiming(), &config, 0.5);
        sway.apply_recoil_impulse(120.0, 40.0);
        let outs = run(&mut sway, aiming(), &config, 2.0);
        let peak = outs
            .iter()
            .map(|o| o.lateral_percent)
            .fold(0.0_f32, f32::max);
        assert!(peak > 3.0, "peak {peak}");
        assert!(outs.last().unwrap().lateral_percent.abs() < 0.05);
    }

    #[test]
    fn the_camera_stays_still_inside_the_threshold() {
        let config = SwayConfig {
            idle_horizontal_amplitude_percent: 0.0,
            idle_vertical_amplitude_percent: 0.0,
            ..SwayConfig::default()
        };
        // Strafing hard enough to move the sights about 15 percent, short of the 20 percent line.
        let mut sway = WeaponSway::new();
        let input = SightInput {
            strafe_speed: -5.0,
            ..aiming()
        };
        for out in run(&mut sway, input, &config, 2.0) {
            assert!(out.lateral_percent.abs() < config.camera_follow_threshold_percent);
            assert!(out.camera_yaw.abs() < 1e-9);
        }
    }

    #[test]
    fn past_the_threshold_the_camera_turns_toward_the_sights_on_both_sides() {
        let config = SwayConfig {
            idle_horizontal_amplitude_percent: 0.0,
            idle_vertical_amplitude_percent: 0.0,
            strafe_sway_factor_percent: 3.0,
            ..SwayConfig::default()
        };
        for side in [1.0_f32, -1.0] {
            let mut sway = WeaponSway::new();
            let input = SightInput {
                strafe_speed: -12.0 * side,
                ..aiming()
            };
            let outs = run(&mut sway, input, &config, 1.5);
            let turned: f32 = outs.iter().map(|o| o.camera_yaw).sum();
            // Sights to the right (side 1) turn the camera right, which is negative yaw.
            assert!(turned * side < -0.01, "side {side}: turned {turned}");
            // The camera follow keeps the sights from running away to the clamp.
            let worst = outs
                .iter()
                .map(|o| o.lateral_percent.abs())
                .fold(0.0, f32::max);
            assert!(worst < config.max_horizontal_clamp_percent);
        }
    }

    #[test]
    fn the_camera_follow_is_proportional_to_the_excess() {
        let config = SwayConfig::default();
        let step = |kick: f32| {
            let mut sway = WeaponSway::new();
            sway.x.position = kick;
            sway.update(aiming(), &config, &view(), DT).camera_yaw.abs()
        };
        assert!(step(config.camera_follow_threshold_percent - 1.0) < 1e-9);
        assert!(step(30.0) > 0.0);
        assert!(step(40.0) > step(30.0));
    }

    #[test]
    fn the_sights_are_the_same_in_every_aspect_ratio_in_percent_but_not_in_angle() {
        let wide = Viewport::new(60f32.to_radians(), 21.0 / 9.0);
        let narrow = Viewport::new(60f32.to_radians(), 4.0 / 3.0);
        assert!(wide.yaw_of_percent(20.0) > narrow.yaw_of_percent(20.0));
        // 20 percent lands at the same share of the screen in both.
        assert!((wide.percent_of_yaw(wide.yaw_of_percent(20.0)) - 20.0).abs() < 1e-3);
        assert!((narrow.percent_of_yaw(narrow.yaw_of_percent(20.0)) - 20.0).abs() < 1e-3);
    }

    fn quiet() -> SwayConfig {
        SwayConfig {
            idle_horizontal_amplitude_percent: 0.0,
            idle_vertical_amplitude_percent: 0.0,
            ..SwayConfig::default()
        }
    }

    /// The turn that moves the sights by `percent` of the half-width (right positive).
    fn mouse(percent: f32) -> f32 {
        -view().yaw_of_percent(percent)
    }

    #[test]
    fn the_mouse_slides_the_sights_and_leaves_the_camera_alone_inside_the_threshold() {
        let config = quiet();
        let mut sway = WeaponSway::new();
        sway.update(aiming(), &config, &view(), DT);
        for percent in [3.0, 3.0, 3.0] {
            let camera = sway.steer(mouse(percent), 0.0, &config, &view()).0;
            assert!(camera.abs() < 1e-9);
        }
        assert!((sway.lateral_percent() - 9.0).abs() < 0.01);
        // And back the other way, through the middle to the left.
        for _ in 0..4 {
            assert!(sway.steer(mouse(-4.0), 0.0, &config, &view()).0.abs() < 1e-9);
        }
        assert!((sway.lateral_percent() + 7.0).abs() < 0.01);
    }

    #[test]
    fn the_sights_stay_where_the_mouse_left_them() {
        let config = quiet();
        let mut sway = WeaponSway::new();
        sway.update(aiming(), &config, &view(), DT);
        sway.steer(mouse(8.0), 0.0, &config, &view());
        for out in run(&mut sway, aiming(), &config, 2.0) {
            assert!((out.lateral_percent - 8.0).abs() < 0.01);
        }
    }

    #[test]
    fn past_the_threshold_the_camera_turns_with_the_mouse_and_the_sights_stay_on_the_line() {
        let config = quiet();
        let limit = config.camera_follow_threshold_percent;
        for side in [1.0_f32, -1.0] {
            let mut sway = WeaponSway::new();
            sway.update(aiming(), &config, &view(), DT);
            let mut camera = 0.0;
            for _ in 0..10 {
                camera += sway.steer(mouse(5.0 * side), 0.0, &config, &view()).0;
            }
            // 50 percent of mouse travel: 10 for the sights, 40 for the camera.
            assert!((sway.lateral_percent() - limit * side).abs() < 0.01);
            let expected = -view().yaw_of_percent((50.0 - limit) * side);
            assert!((camera - expected).abs() < 0.05, "side {side}: {camera}");
            // Right pushes the camera right (negative yaw); left pushes it left.
            assert!(camera * side < 0.0);
        }
    }

    #[test]
    fn coming_back_from_the_line_moves_the_sights_first_and_the_camera_not_at_all() {
        let config = quiet();
        let mut sway = WeaponSway::new();
        sway.update(aiming(), &config, &view(), DT);
        for _ in 0..8 {
            sway.steer(mouse(5.0), 0.0, &config, &view());
        }
        let camera = sway.steer(mouse(-5.0), 0.0, &config, &view()).0;
        assert!(camera.abs() < 1e-9);
        assert!((sway.lateral_percent() - 5.0).abs() < 0.01);
    }

    /// The tilt that moves the sights up by `percent` of the half-height.
    fn tilt(percent: f32) -> f32 {
        view().pitch_of_percent(percent)
    }

    #[test]
    fn up_and_down_work_the_same_with_lines_at_10_above_and_below() {
        let config = quiet();
        assert!((config.camera_follow_threshold_up_percent - 10.0).abs() < 1e-6);
        assert!((config.camera_follow_threshold_percent - 10.0).abs() < 1e-6);
        // Inside the lines the camera does not tilt.
        let mut sway = WeaponSway::new();
        sway.update(aiming(), &config, &view(), DT);
        let camera = sway.steer(0.0, tilt(8.0), &config, &view());
        assert!(camera.1.abs() < 1e-9 && (sway.vertical_percent() - 8.0).abs() < 0.01);
        let camera = sway.steer(0.0, tilt(-18.0), &config, &view());
        assert!(camera.1.abs() < 1e-9 && (sway.vertical_percent() + 10.0).abs() < 0.01);
        // Past them the camera takes the rest, up and down.
        for (mouse_tilt, line, sign) in [(30.0_f32, 10.0_f32, 1.0_f32), (-40.0, -10.0, -1.0)] {
            let mut sway = WeaponSway::new();
            sway.update(aiming(), &config, &view(), DT);
            let camera = sway.steer(0.0, tilt(mouse_tilt), &config, &view());
            assert!((sway.vertical_percent() - line).abs() < 0.01);
            let expected = tilt(mouse_tilt - line);
            assert!(
                (camera.1 - expected).abs() < 0.02,
                "{mouse_tilt}: {}",
                camera.1
            );
            assert!(camera.1 * sign > 0.0);
        }
    }

    #[test]
    fn lowering_the_sights_also_resets_the_height() {
        let config = quiet();
        let mut sway = WeaponSway::new();
        sway.update(aiming(), &config, &view(), DT);
        sway.steer(0.0, tilt(8.0), &config, &view());
        sway.update(SightInput::default(), &config, &view(), DT);
        assert!(sway.vertical_percent().abs() < 1e-3);
    }

    #[test]
    fn lowering_the_sights_puts_them_back_in_the_middle() {
        let config = quiet();
        let mut sway = WeaponSway::new();
        sway.update(aiming(), &config, &view(), DT);
        sway.steer(mouse(15.0), 0.0, &config, &view());
        sway.update(SightInput::default(), &config, &view(), DT);
        assert!(sway.lateral_percent().abs() < 1e-3);
    }

    #[test]
    fn the_noise_is_smooth_bounded_and_repeatable() {
        let mut last = noise(0.0);
        for step in 1..2000 {
            let x = step as f32 * 0.01;
            let value = noise(x);
            assert!((-1.0..=1.0).contains(&value));
            assert!((value - last).abs() < 0.2, "jump at {x}");
            assert_eq!(value.to_bits(), noise(x).to_bits());
            last = value;
        }
    }

    #[test]
    fn scaled_config_sways_by_the_scale() {
        let base = SwayConfig::default();
        let calm = base.scaled(0.3);
        assert!((calm.idle_horizontal_amplitude_percent - 0.6).abs() < 1e-6);
        assert!((calm.strafe_sway_factor_percent - 0.45).abs() < 1e-6);
        assert_eq!(calm.spring_stiffness, base.spring_stiffness);
    }
}
