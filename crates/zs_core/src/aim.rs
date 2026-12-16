//! Aiming down the sights: how far the sights are up and what that changes.
//!
//! This file holds the numbers and the timing. Where the sights sit on each
//! gun model lives in `zs_game` (`GunLook::ads`), because it comes from the
//! model.

/// Walking speed while the sights are fully up, as a share of normal.
const AIMED_WALK_SCALE: f32 = 0.55;

/// How far the sights are up, from 0 (hip) to 1 (looking down the sights).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Aim {
    /// Straight-line progress from 0 to 1; [`Aim::blend`] eases it.
    progress: f32,
    wants: bool,
}

impl Aim {
    /// Starts at the hip.
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves the sights up while `wants` is true and down while it is false.
    /// `seconds` is how long a full raise takes; 0 or less snaps. Returns [`Aim::blend`].
    pub fn update(&mut self, wants: bool, seconds: f32, dt: f32) -> f32 {
        self.wants = wants;
        let step = if seconds > 0.0 {
            dt.max(0.0) / seconds
        } else {
            1.0
        };
        let goal = if wants { 1.0 } else { 0.0 };
        self.progress = if self.progress < goal {
            (self.progress + step).min(goal)
        } else {
            (self.progress - step).max(goal)
        };
        self.blend()
    }

    /// How far the sights are up, eased so the move starts and ends gently.
    pub fn blend(&self) -> f32 {
        let t = self.progress.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// True while the player is holding the aim control and can aim. Sprinting
    /// is not allowed while this is true.
    pub fn wants(&self) -> bool {
        self.wants
    }

    /// Multiplier for walking speed: 1 at the hip, less with the sights up.
    pub fn walk_scale(&self) -> f32 {
        1.0 - (1.0 - AIMED_WALK_SCALE) * self.blend()
    }

    /// The vertical field of view in degrees, zoomed in as the sights come up.
    pub fn fov_degrees(&self, hip: f32, aimed: f32) -> f32 {
        hip + (aimed - hip) * self.blend()
    }

    /// Multiplier for mouse turning. Zooming in makes the same mouse movement
    /// sweep more of the screen, so turning is slowed in proportion: the
    /// pointer then covers the same distance on screen at either zoom.
    pub fn look_scale(&self, hip_fov: f32, aimed_fov: f32) -> f32 {
        let ratio = (aimed_fov.to_radians() / 2.0).tan() / (hip_fov.to_radians() / 2.0).tan();
        1.0 + (ratio - 1.0) * self.blend()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn hold(aim: &mut Aim, wants: bool, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            aim.update(wants, 0.2, DT);
        }
    }

    #[test]
    fn starts_at_the_hip() {
        let aim = Aim::new();
        assert!(aim.blend().abs() < f32::EPSILON && !aim.wants());
    }

    #[test]
    fn the_sights_come_up_in_the_given_time_and_stay_there() {
        let mut aim = Aim::new();
        hold(&mut aim, true, 0.1);
        let half = aim.blend();
        assert!(half > 0.1 && half < 0.9, "partway {half}");
        hold(&mut aim, true, 0.2);
        assert!((aim.blend() - 1.0).abs() < 1e-6);
        hold(&mut aim, true, 2.0);
        assert!((aim.blend() - 1.0).abs() < 1e-6, "never overshoots");
        assert!(aim.wants());
    }

    #[test]
    fn letting_go_lowers_the_sights_again() {
        let mut aim = Aim::new();
        hold(&mut aim, true, 0.5);
        hold(&mut aim, false, 0.5);
        assert!(aim.blend().abs() < 1e-6 && !aim.wants());
    }

    #[test]
    fn the_move_is_smooth_and_never_goes_backwards() {
        let mut aim = Aim::new();
        let mut last = 0.0;
        for _ in 0..30 {
            let now = aim.update(true, 0.25, DT);
            assert!(now >= last && now - last < 0.2, "step {last} -> {now}");
            last = now;
        }
    }

    #[test]
    fn a_zero_time_snaps_and_a_huge_step_is_safe() {
        let mut aim = Aim::new();
        assert!((aim.update(true, 0.0, DT) - 1.0).abs() < 1e-6);
        assert!(aim.update(false, 0.2, 100.0).abs() < 1e-6);
        assert!(aim.update(true, 0.2, f32::INFINITY) <= 1.0);
    }

    #[test]
    fn aiming_slows_walking_and_zooms_in_and_slows_the_mouse() {
        let mut aim = Aim::new();
        assert!((aim.walk_scale() - 1.0).abs() < 1e-6);
        assert!((aim.fov_degrees(80.0, 60.0) - 80.0).abs() < 1e-4);
        assert!((aim.look_scale(80.0, 60.0) - 1.0).abs() < 1e-6);
        hold(&mut aim, true, 1.0);
        assert!((aim.walk_scale() - 0.55).abs() < 1e-6);
        assert!((aim.fov_degrees(80.0, 60.0) - 60.0).abs() < 1e-4);
        let scale = aim.look_scale(80.0, 60.0);
        assert!(scale < 0.8 && scale > 0.6, "mouse scale {scale}");
    }
}
