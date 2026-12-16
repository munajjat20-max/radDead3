//! The magazine change: where the left hand is, how far the magazine is out of the gun, and
//! which magazine (the spent one or a fresh one) the hand is holding.
//!
//! The reload timer itself lives in `weapon::Armory`. This module turns its progress (0 to 1)
//! into the numbers the game uses to move the hand and the magazine together, so a magazine
//! never moves without the hand holding it. One reload goes:
//!
//! 1. the hand leaves the fore-end for the magazine (`reach` 0 to 1),
//! 2. pulls it out of the well (`pull` 0 to 1),
//! 3. lets the spent magazine drop (`dropped`),
//! 4. goes to the chest pouch (`pouch` 0 to 1) and takes a fresh one (`fresh`),
//! 5. brings it back under the well (`pouch` 1 to 0),
//! 6. seats it (`pull` 1 to 0) and returns to the fore-end (`reach` 1 to 0).
//!
//! At progress 0 and 1 everything is at rest. A reload cut short does not snap the hand back:
//! [`ReloadBlend`] eases what is shown back to rest.

/// Progress at which the hand has reached the magazine.
const REACH_END: f32 = 0.10;
/// Progress at which the magazine is fully out.
const PULL_END: f32 = 0.26;
/// Progress at which the spent magazine is let go.
const DROP_AT: f32 = 0.28;
/// The hand travels to the pouch, takes a magazine, and comes back under the well.
const POUCH_OUT: (f32, f32) = (0.30, 0.44);
const GRAB_AT: f32 = 0.46;
const POUCH_BACK: (f32, f32) = (0.48, 0.62);
/// The fresh magazine goes in.
const PUSH: (f32, f32) = (0.64, 0.78);
/// The hand goes back to the fore-end.
const RETURN: (f32, f32) = (0.80, 0.94);
/// A shell-by-shell reload (the pump shotgun): the hand leaves the pump for the loading port,
/// then fetches this many shells one at a time from the pouch and thumbs each in.
const SHELL_TRIPS: usize = 4;
/// The hand goes from the pump to the port, and back to the pump at the end.
const SHELL_REACH_END: f32 = 0.08;
const SHELL_RETURN: (f32, f32) = (0.92, 0.99);
/// How fast what is shown eases back to rest after a reload is cut short, per second.
const SETTLE_RATE: f32 = 7.0;
/// A change bigger than this in one update is a jump (a cancel), not part of the motion.
const JUMP: f32 = 0.2;

/// Where the left hand and the magazine are at one moment of a reload.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReloadMotion {
    /// 0 with the hand on the fore-end, 1 with the hand on the magazine (or the magazine well).
    pub reach: f32,
    /// 0 with the magazine seated in the gun, 1 with it fully out.
    pub pull: f32,
    /// 0 with the hand at the gun, 1 with it at the chest pouch.
    pub pouch: f32,
    /// The spent magazine has been let go (it falls away, the gun has none).
    pub dropped: bool,
    /// The hand holds the fresh magazine (from the pouch until it is seated).
    pub fresh: bool,
}

impl ReloadMotion {
    /// Hand on the fore-end, magazine in the gun.
    pub const IDLE: Self = Self {
        reach: 0.0,
        pull: 0.0,
        pouch: 0.0,
        dropped: false,
        fresh: false,
    };

    /// Whether a magazine is to be drawn on the gun or in the hand.
    pub fn magazine_shown(&self) -> bool {
        !self.dropped || self.fresh
    }

    /// Whether the magazine moves with the hand off the gun's own path (to and from the pouch).
    pub fn carried_off_gun(&self) -> bool {
        self.fresh && self.pouch > 0.0
    }
}

/// Smooth 0 to 1 ramp between `from` and `to` (flat at both ends).
fn ramp(value: f32, from: f32, to: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The hand and magazine at `progress` through a reload (0 to 1; anything else is rest).
#[must_use]
pub fn reload_motion(progress: f32) -> ReloadMotion {
    if !(progress > 0.0 && progress < 1.0) {
        return ReloadMotion::IDLE;
    }
    let reach = ramp(progress, 0.0, REACH_END) - ramp(progress, RETURN.0, RETURN.1);
    let pull = ramp(progress, REACH_END, PULL_END) - ramp(progress, PUSH.0, PUSH.1);
    let pouch = ramp(progress, POUCH_OUT.0, POUCH_OUT.1) - ramp(progress, POUCH_BACK.0, POUCH_BACK.1);
    ReloadMotion {
        reach: reach.clamp(0.0, 1.0),
        pull: pull.clamp(0.0, 1.0),
        pouch: pouch.clamp(0.0, 1.0),
        dropped: (DROP_AT..PUSH.1).contains(&progress),
        fresh: (GRAB_AT..PUSH.1).contains(&progress),
    }
}

/// The hand and the shell at `progress` through a shell-by-shell reload (0 to 1; anything else
/// is rest). `pull` 1 is a shell held under the port, 0 is pushed in; `fresh` is a shell in
/// the hand; `dropped` stays set for the whole reload (there is no magazine to drop or show).
#[must_use]
pub fn shell_motion(progress: f32) -> ReloadMotion {
    if !(progress > 0.0 && progress < 1.0) {
        return ReloadMotion::IDLE;
    }
    let reach = ramp(progress, 0.0, SHELL_REACH_END) - ramp(progress, SHELL_RETURN.0, SHELL_RETURN.1);
    let trip = (SHELL_RETURN.0 - SHELL_REACH_END) / SHELL_TRIPS as f32;
    let (mut pouch, mut pull, mut fresh) = (0.0, 0.0, false);
    for k in 0..SHELL_TRIPS {
        let start = SHELL_REACH_END + trip * k as f32;
        let at = |part: f32| start + trip * part;
        pouch += ramp(progress, at(0.0), at(0.3)) - ramp(progress, at(0.4), at(0.7));
        // Taken from the pouch at 0.35 of the trip, pushed in from 0.75.
        let held = (at(0.35)..at(0.95)).contains(&progress);
        if held {
            pull += 1.0 - ramp(progress, at(0.75), at(0.95));
        }
        fresh |= held;
    }
    ReloadMotion {
        reach: reach.clamp(0.0, 1.0),
        pull: pull.clamp(0.0, 1.0),
        pouch: pouch.clamp(0.0, 1.0),
        dropped: true,
        fresh,
    }
}

/// What is shown of a reload: follows [`reload_motion`] while the reload runs, and eases back
/// to rest instead of jumping when it is cut short (a weapon switch, sprinting off).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReloadBlend {
    shown: ReloadMotion,
    settling: bool,
}

impl Default for ReloadBlend {
    fn default() -> Self {
        Self {
            shown: ReloadMotion::IDLE,
            settling: false,
        }
    }
}

impl ReloadBlend {
    /// Moves toward the motion at `progress` and returns what to show. `shells` picks the
    /// shell-by-shell reload instead of a magazine change.
    pub fn update(&mut self, progress: f32, shells: bool, dt: f32) -> ReloadMotion {
        let wanted = if shells { shell_motion(progress) } else { reload_motion(progress) };
        let jump = (wanted.reach - self.shown.reach).abs() > JUMP
            || (wanted.pull - self.shown.pull).abs() > JUMP
            || (wanted.pouch - self.shown.pouch).abs() > JUMP;
        if jump && wanted == ReloadMotion::IDLE {
            self.settling = true;
        }
        if !self.settling || wanted != ReloadMotion::IDLE {
            self.settling = false;
            self.shown = wanted;
            return self.shown;
        }
        let keep = (-SETTLE_RATE * dt.max(0.0)).exp();
        self.shown.reach *= keep;
        self.shown.pull *= keep;
        self.shown.pouch *= keep;
        // A magazine in hand goes back in with the hand; one that was dropped is gone, and
        // the gun gets a magazine back as the hand returns (the reload did not finish, so the
        // rounds are what `Armory` says).
        if self.shown.reach < 0.02 && self.shown.pull < 0.02 && self.shown.pouch < 0.02 {
            self.shown = ReloadMotion::IDLE;
            self.settling = false;
        }
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_and_the_end_leave_the_hand_on_the_fore_end_and_the_magazine_in() {
        assert_eq!(reload_motion(0.0), ReloadMotion::IDLE);
        assert_eq!(reload_motion(1.0), ReloadMotion::IDLE);
        assert_eq!(reload_motion(-0.5), ReloadMotion::IDLE);
        assert_eq!(reload_motion(3.0), ReloadMotion::IDLE);
        assert_eq!(reload_motion(0.97), ReloadMotion::IDLE);
    }

    #[test]
    fn the_hand_is_on_the_magazine_whenever_the_magazine_is_out_of_the_gun() {
        for step in 0..=200 {
            let motion = reload_motion(step as f32 / 200.0);
            assert!(
                motion.reach >= motion.pull - 1e-6,
                "step {step}: the magazine is out ({}) without the hand ({})",
                motion.pull,
                motion.reach
            );
            // The hand only goes to the pouch with the magazine fully out of the gun.
            if motion.pouch > 0.0 {
                assert!(motion.pull > 0.999 && motion.reach > 0.999, "step {step}");
            }
        }
    }

    #[test]
    fn the_spent_magazine_drops_before_the_pouch_and_a_fresh_one_comes_back() {
        let out = reload_motion(0.27);
        assert!(!out.dropped && out.magazine_shown() && out.pull > 0.99);
        let empty = reload_motion(0.35);
        assert!(empty.dropped && !empty.fresh && !empty.magazine_shown());
        let fetched = reload_motion(0.55);
        assert!(fetched.fresh && fetched.magazine_shown() && fetched.carried_off_gun());
        let seating = reload_motion(0.7);
        assert!(seating.fresh && !seating.carried_off_gun() && seating.pull < 1.0);
        let seated = reload_motion(0.86);
        assert!(!seated.dropped && seated.pull.abs() < 1e-6 && seated.reach > 0.0);
    }

    #[test]
    fn the_motion_is_continuous() {
        let mut last = reload_motion(0.0);
        for step in 1..=1000 {
            let now = reload_motion(step as f32 / 1000.0);
            for (a, b) in [(last.reach, now.reach), (last.pull, now.pull), (last.pouch, now.pouch)] {
                assert!((a - b).abs() < 0.03, "jump at step {step}: {a} -> {b}");
            }
            last = now;
        }
    }

    #[test]
    fn the_numbers_stay_between_zero_and_one() {
        for step in 0..=1000 {
            let motion = reload_motion(step as f32 / 1000.0);
            for v in [motion.reach, motion.pull, motion.pouch] {
                assert!((0.0..=1.0).contains(&v));
            }
        }
    }

    #[test]
    fn a_cut_short_reload_eases_back_instead_of_snapping() {
        let mut blend = ReloadBlend::default();
        let dt = 1.0 / 60.0;
        for step in 0..=30 {
            blend.update(step as f32 / 100.0, false, dt);
        }
        let mid = blend.update(0.3, false, dt);
        assert!(mid.pull > 0.9);
        // Cancelled: the armory reports no reload.
        let first = blend.update(0.0, false, dt);
        assert!(first.pull > 0.8 && first.reach > 0.8, "snapped back: {first:?}");
        let mut previous = first;
        let mut frames = 0;
        while blend.update(0.0, false, dt) != ReloadMotion::IDLE {
            let now = blend.update(0.0, false, 0.0);
            assert!(now.reach <= previous.reach + 1e-6);
            previous = now;
            frames += 1;
            assert!(frames < 120, "never settled");
        }
        assert!(frames > 10, "settled in {frames} frames, which is a snap");
    }

    #[test]
    fn a_running_reload_is_followed_exactly() {
        let mut blend = ReloadBlend::default();
        for step in 0..=100 {
            let p = step as f32 / 100.0;
            assert_eq!(blend.update(p, false, 1.0 / 60.0), reload_motion(p));
        }
    }

    #[test]
    fn the_shotgun_is_fed_one_shell_per_trip_to_the_pouch() {
        assert_eq!(shell_motion(0.0), ReloadMotion::IDLE);
        assert_eq!(shell_motion(1.0), ReloadMotion::IDLE);
        let (mut trips, mut pushes, mut was_pouch, mut was_fresh) = (0, 0, false, false);
        for step in 1..1000 {
            let m = shell_motion(step as f32 / 1000.0);
            // A shell is only ever where the hand is: held, or pushed in from the hand.
            assert!(m.fresh || m.pull < 1e-3, "a shell without a hand at {step}: {m:?}");
            let at_pouch = m.pouch > 0.99;
            trips += usize::from(at_pouch && !was_pouch);
            pushes += usize::from(was_fresh && !m.fresh);
            was_pouch = at_pouch;
            was_fresh = m.fresh;
        }
        assert_eq!((trips, pushes), (SHELL_TRIPS, SHELL_TRIPS));
    }
}
