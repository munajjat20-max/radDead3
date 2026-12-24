//! The reload of every gun, as what the hands and the parts are doing at each moment.
//!
//! The reload timer itself lives in `weapon::Armory`. This module turns its progress (0 to 1)
//! into the numbers the game uses to move the hands, the magazine and the bolt together, so a
//! part never moves without what moves it. [`crate::gun_action`] turns them into places.
//!
//! A magazine change: the left hand goes to the magazine (`reach`), pulls it (`pull`), drops
//! it (`dropped`), fetches another from the chest pouch (`pouch`, `fresh`), seats it and goes
//! back. An empty gun is then charged in its own way ([`Finish`]). The pistols drop the
//! magazine by themselves while the hand is already on its way to the pouch. The shotgun is
//! fed a shell at a time ([`shell_motion`]).
//!
//! The magazine comes out, goes in and seats at the same moments for every gun: the recorded
//! reload sounds are cut to them. At progress 0 and 1 everything is at rest, and a reload cut
//! short eases back ([`ReloadBlend`]).

use crate::weapon::{WeaponClass, WeaponKind};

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
/// A pistol's magazine falls out of the grip as the hand leaves for the pouch.
const PISTOL_FALL: (f32, f32) = (0.05, 0.13);
const PISTOL_POUCH_OUT: (f32, f32) = (0.08, 0.40);
/// Fewest and most trips to the pouch in a shell-by-shell reload.
const SHELL_TRIPS: (u32, u32) = (3, 4);
/// The hand goes from the pump to the port, and back to the pump at the end.
const SHELL_REACH_END: f32 = 0.08;
const SHELL_RETURN: (f32, f32) = (0.92, 0.99);
/// On an empty shotgun the hand is back sooner, to pump a shell into the chamber.
const SHELL_RETURN_EMPTY: (f32, f32) = (0.80, 0.87);
const SHELL_PUMP: ((f32, f32), (f32, f32)) = ((0.88, 0.925), (0.935, 0.985));
/// The gun tips over for the reload and comes level again, as shares of it.
const TILT_IN: (f32, f32) = (0.0, 0.16);
const TILT_OUT: (f32, f32) = (0.78, 0.98);
/// Seconds what is shown takes to ease back to rest after a reload is cut short: done before
/// the gun is down and the next one comes up.
const SETTLE_SECONDS: f32 = 0.17;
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
    /// 0 with the reaching left hand at the magazine, 1 at the gun's own control.
    pub control: f32,
    /// 0 with the right hand on the grip, 1 on the bolt handle.
    pub bolt_hand: f32,
    /// The slide, bolt or pump: 0 closed, 1 fully back.
    pub bolt: f32,
    /// A bolt handle: 0 down, 1 lifted.
    pub turn: f32,
    /// How far the gun is tipped over to be reloaded.
    pub tilt: f32,
}

impl ReloadMotion {
    /// Hand on the fore-end, magazine in the gun.
    pub const IDLE: Self = Self {
        reach: 0.0,
        pull: 0.0,
        pouch: 0.0,
        dropped: false,
        fresh: false,
        control: 0.0,
        bolt_hand: 0.0,
        bolt: 0.0,
        turn: 0.0,
        tilt: 0.0,
    };

    /// Whether a magazine is to be drawn on the gun or in the hand.
    pub fn magazine_shown(&self) -> bool {
        !self.dropped || self.fresh
    }

    /// Every number scaled by `keep`.
    fn faded(self, keep: f32) -> Self {
        Self {
            reach: self.reach * keep,
            pull: self.pull * keep,
            pouch: self.pouch * keep,
            control: self.control,
            bolt_hand: self.bolt_hand * keep,
            bolt: self.bolt * keep,
            turn: self.turn * keep,
            tilt: self.tilt * keep,
            ..self
        }
    }

    /// Whether the magazine moves with the hand off the gun's own path (to and from the pouch).
    pub fn carried_off_gun(&self) -> bool {
        self.fresh && self.pouch > 0.0
    }
}

/// Smooth 0 to 1 ramp between `from` and `to` (flat at both ends).
pub(crate) fn ramp(value: f32, from: f32, to: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How an empty gun is made ready once the fresh magazine is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finish {
    /// The slide, held back, goes home as the hand returns (the pistols).
    SlideRelease,
    /// The left hand slaps the bolt release (M4) or the locked handle (UMP9).
    Release,
    /// The left hand draws the handle back and lets it go (Marten 9).
    Draw,
    /// The right hand draws the handle back and lets it go (AK).
    RightDraw,
    /// The right hand works the bolt: up, back, forward, down (AWM).
    Bolt,
}

fn finish(kind: WeaponKind) -> Finish {
    match kind {
        WeaponKind::M1911 | WeaponKind::Glock19 => Finish::SlideRelease,
        WeaponKind::M4 | WeaponKind::Ump9 => Finish::Release,
        WeaponKind::Marten | WeaponKind::Shotgun => Finish::Draw,
        WeaponKind::Ak47 => Finish::RightDraw,
        WeaponKind::Awm => Finish::Bolt,
    }
}

/// The reload of `kind` at `progress` (0 to 1; anything else is rest). `empty` is a gun that
/// had no rounds left, which also has to be charged; `missing` is how many rounds it lacks.
#[must_use]
pub fn reload_for(kind: WeaponKind, empty: bool, missing: u32, progress: f32) -> ReloadMotion {
    if !(progress > 0.0 && progress < 1.0) {
        return ReloadMotion::IDLE;
    }
    let p = progress;
    let span = |(from, to): (f32, f32)| ramp(p, from, to);
    let tilt = span(TILT_IN) - span(TILT_OUT);
    if kind == WeaponKind::Shotgun {
        return ReloadMotion { tilt, ..shell_motion(p, missing, empty) };
    }
    let mut m = reload_motion(p);
    m.tilt = tilt;
    if kind.class() == WeaponClass::Pistol {
        // Falls faster and faster; the hand does not wait for it.
        let fallen = ((p - PISTOL_FALL.0) / (PISTOL_FALL.1 - PISTOL_FALL.0)).clamp(0.0, 1.0);
        m.pull = fallen * fallen - span(PUSH);
        m.dropped = (PISTOL_FALL.1..PUSH.1).contains(&p);
        m.reach = span(PISTOL_POUCH_OUT) - span(RETURN);
        m.pouch = span(PISTOL_POUCH_OUT) - span(POUCH_BACK);
    }
    if !empty {
        return m;
    }
    match finish(kind) {
        Finish::SlideRelease => m.bolt = 1.0 - span((0.90, 0.92)),
        Finish::Release => {
            m.bolt = 1.0 - span((0.85, 0.87));
            m.control = span((0.785, 0.845));
            m.reach = span((0.0, REACH_END)) - span((0.87, 0.985));
        }
        Finish::Draw => {
            m.control = span((0.785, 0.845));
            m.bolt = span((0.85, 0.89)) - span((0.90, 0.92));
            m.reach = span((0.0, REACH_END)) - span((0.90, 0.99));
        }
        Finish::RightDraw => {
            m.bolt_hand = span((0.79, 0.86)) - span((0.92, 0.995));
            m.bolt = span((0.86, 0.90)) - span((0.91, 0.93));
        }
        Finish::Bolt => {
            m.bolt_hand = span((0.77, 0.83)) - span((0.94, 0.998));
            m.turn = span((0.83, 0.85)) - span((0.92, 0.94));
            m.bolt = span((0.85, 0.88)) - span((0.89, 0.92));
        }
    }
    m
}

/// The left hand and magazine of a plain magazine change at `progress` (0 to 1; anything else
/// is rest).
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
        ..ReloadMotion::IDLE
    }
}

/// The hand and the shell at `progress` through a shell-by-shell reload (0 to 1; anything else
/// is rest) of a gun lacking `missing` shells. `pull` 1 is a shell held under the port, 0 is
/// pushed in; `fresh` is a shell in the hand; `dropped` stays set for the whole reload (there
/// is no magazine to drop or show). An `empty` gun is pumped at the end.
#[must_use]
pub fn shell_motion(progress: f32, missing: u32, empty: bool) -> ReloadMotion {
    if !(progress > 0.0 && progress < 1.0) {
        return ReloadMotion::IDLE;
    }
    let trips = missing.clamp(SHELL_TRIPS.0, SHELL_TRIPS.1);
    let home = if empty { SHELL_RETURN_EMPTY } else { SHELL_RETURN };
    let reach = ramp(progress, 0.0, SHELL_REACH_END) - ramp(progress, home.0, home.1);
    let trip = (home.0 - SHELL_REACH_END) / trips as f32;
    let (mut pouch, mut pull, mut fresh) = (0.0, 0.0, false);
    for k in 0..trips {
        let start = SHELL_REACH_END + trip * k as f32;
        let at = |part: f32| start + trip * part;
        pouch += ramp(progress, at(0.0), at(0.38)) - ramp(progress, at(0.42), at(0.78));
        // The hand opens below the port on its way out, so it does not jump down to fetch.
        pull += ramp(progress, at(0.0), at(0.38)) - ramp(progress, at(0.80), at(0.96));
        // Taken from the pouch at 0.4 of the trip, pushed in from 0.8.
        fresh |= (at(0.40)..at(0.96)).contains(&progress);
    }
    let (back, forward) = SHELL_PUMP;
    let bolt = if empty { ramp(progress, back.0, back.1) - ramp(progress, forward.0, forward.1) } else { 0.0 };
    ReloadMotion {
        reach: reach.clamp(0.0, 1.0),
        pull: pull.clamp(0.0, 1.0),
        pouch: pouch.clamp(0.0, 1.0),
        dropped: true,
        fresh,
        bolt,
        ..ReloadMotion::IDLE
    }
}

/// What is shown of a reload: follows it while it runs, and eases back to rest instead of
/// jumping when it is cut short (a weapon switch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReloadBlend {
    shown: ReloadMotion,
    /// Seconds since a reload was cut short.
    settling: Option<f32>,
    cut: ReloadMotion,
}

impl Default for ReloadBlend {
    fn default() -> Self {
        Self {
            shown: ReloadMotion::IDLE,
            settling: None,
            cut: ReloadMotion::IDLE,
        }
    }
}

impl ReloadBlend {
    /// Takes the motion `wanted` now (see [`reload_for`]) and returns what to show.
    pub fn update(&mut self, wanted: ReloadMotion, dt: f32) -> ReloadMotion {
        let was = self.shown;
        let jump = [wanted.reach - was.reach, wanted.pull - was.pull, wanted.pouch - was.pouch, wanted.tilt - was.tilt]
            .iter()
            .any(|change| change.abs() > JUMP);
        if wanted != ReloadMotion::IDLE {
            self.settling = None;
        } else if jump && self.settling.is_none() {
            self.settling = Some(0.0);
            self.cut = was;
        }
        self.shown = match self.settling {
            None => wanted,
            Some(seconds) => {
                let seconds = seconds + dt.max(0.0);
                self.settling = (seconds < SETTLE_SECONDS).then_some(seconds);
                if self.settling.is_some() {
                    // A dropped magazine stays gone until the hand is back.
                    self.cut.faded(1.0 - ramp(seconds, 0.0, SETTLE_SECONDS))
                } else {
                    ReloadMotion::IDLE
                }
            }
        };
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
    fn the_plain_magazine_change_is_continuous() {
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
            blend.update(reload_motion(step as f32 / 100.0), dt);
        }
        let mid = blend.update(reload_motion(0.3), dt);
        assert!(mid.pull > 0.9);
        // Cancelled: the armory reports no reload.
        let first = blend.update(ReloadMotion::IDLE, dt);
        assert!(first.pull > 0.8 && first.reach > 0.8, "snapped back: {first:?}");
        let mut previous = first;
        let mut frames = 0;
        while blend.update(ReloadMotion::IDLE, dt) != ReloadMotion::IDLE {
            let now = blend.update(ReloadMotion::IDLE, 0.0);
            assert!(now.reach <= previous.reach + 1e-6);
            previous = now;
            frames += 1;
            assert!(frames < 120, "never settled");
        }
        assert!(frames > 5, "settled in {frames} frames, which is a snap");
    }

    #[test]
    fn a_running_reload_is_followed_exactly() {
        let mut blend = ReloadBlend::default();
        for step in 0..=100 {
            let p = step as f32 / 100.0;
            assert_eq!(blend.update(reload_motion(p), 1.0 / 60.0), reload_motion(p));
        }
    }

    #[test]
    fn the_shotgun_is_fed_one_shell_per_trip_to_the_pouch() {
        for (missing, trips_wanted) in [(1, 3), (4, 4), (8, 4)] {
            let empty = missing == 8;
            let at = |step: i32| shell_motion(step as f32 / 1000.0, missing, empty);
            assert_eq!((at(0), at(1000)), (ReloadMotion::IDLE, ReloadMotion::IDLE));
            let (mut trips, mut pushes, mut was_pouch, mut was_fresh) = (0, 0, false, false);
            for step in 1..1000 {
                let m = at(step);
                let at_pouch = m.pouch > 0.99;
                trips += u32::from(at_pouch && !was_pouch);
                pushes += u32::from(was_fresh && !m.fresh);
                was_pouch = at_pouch;
                was_fresh = m.fresh;
            }
            assert_eq!((trips, pushes), (trips_wanted, trips_wanted));
            assert_eq!((1..1000).any(|s| at(s).bolt > 0.99), empty, "pumped only when empty");
        }
    }

    const KINDS: [WeaponKind; WeaponKind::COUNT] = WeaponKind::ALL;

    #[test]
    fn every_guns_reload_is_continuous_and_ends_at_rest() {
        for kind in KINDS {
            // Sampled at 60 frames a second, as it is shown.
            let frames = (kind.spec().reload_seconds * 60.0) as usize;
            for empty in [false, true] {
                let mut last = reload_for(kind, empty, 8, 1e-4);
                for frame in 1..=frames {
                    let now = reload_for(kind, empty, 8, frame as f32 / frames as f32);
                    for (name, a, b, most) in [
                        ("reach", last.reach, now.reach, 0.21),
                        ("pull", last.pull, now.pull, 0.3),
                        ("pouch", last.pouch, now.pouch, 0.21),
                        ("control", last.control, now.control, 0.25),
                        ("bolt_hand", last.bolt_hand, now.bolt_hand, 0.21),
                        ("tilt", last.tilt, now.tilt, 0.1),
                    ] {
                        // `control` only matters while the hand is off the fore-end.
                        let matters = name != "control" || now.reach > 0.01;
                        assert!(!matters || (a - b).abs() < most, "{kind:?} {name} {a} -> {b} at frame {frame}");
                        assert!((-1e-5..=1.0 + 1e-5).contains(&b), "{kind:?} {name} {b}");
                    }
                    last = now;
                }
                assert_eq!(last, ReloadMotion::IDLE);
            }
        }
    }

    #[test]
    fn only_an_empty_gun_is_charged() {
        for kind in KINDS {
            let charged = |empty| (0..500).any(|s| {
                let m = reload_for(kind, empty, 3, s as f32 / 500.0);
                m.bolt > 0.9
            });
            assert!(charged(true) && !charged(false), "{kind:?}");
        }
    }

    #[test]
    fn a_bolt_moves_only_with_a_hand_on_it() {
        for kind in [WeaponKind::Awm, WeaponKind::Ak47] {
            for step in 0..1000 {
                let m = reload_for(kind, true, 5, step as f32 / 1000.0);
                // Let go, the AK's flies home by itself.
                let held = m.bolt_hand > 0.98 || kind == WeaponKind::Ak47 && step > 910;
                assert!(m.bolt <= 0.0 || held, "{kind:?} {step}: {m:?}");
            }
        }
    }
}
