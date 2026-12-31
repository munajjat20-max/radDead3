//! Weapons: what each gun is, how many rounds are left, firing, reloading and switching.
//!
//! This is rules only. How a gun looks and how it moves on screen lives in
//! [`crate::bodycam`] and in the game crate.

use crate::rng::Rng;

/// Seconds to lower the current weapon when switching.
const LOWER_SECONDS: f32 = 0.18;
/// Seconds to bring the new weapon up.
const RAISE_SECONDS: f32 = 0.28;

/// The kinds of gun. Every gun in a class shares how it is held and carried
/// (one hand or two, the sprint pose, how it is aimed); the gun itself only
/// adds its own numbers (rounds, noise, kick) and its model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponClass {
    /// Held on one hand, raised up at the right while running.
    Pistol,
    /// Compact automatic, two hands, carried close and fairly high.
    Smg,
    /// Full-size automatic rifle, two hands, tucked low across the chest to run.
    AssaultRifle,
    /// Pump-action, two hands, carried across the chest with the muzzle up.
    Shotgun,
    /// Long scoped rifle, two hands, aimed through its scope.
    Sniper,
}

impl WeaponClass {
    /// Whether the left hand is on the gun too when it is ready to fire. (Sprinting drops the
    /// left hand off a pistol: see `animate_hands`.)
    pub fn two_handed(self) -> bool {
        true
    }

    /// True when the gun has a scope: aiming shows its zoomed picture in the lens.
    pub fn scoped(self) -> bool {
        matches!(self, Self::Sniper)
    }

    /// How much of the full sway the class keeps: `SCOPED_SWAY` for a scope that magnifies more than 2x,
    /// 0.3 (70 percent less) for open sights and low-power optics.
    pub fn sway_scale(self) -> f32 {
        match self.scope_fov_degrees() {
            // 2x zoom is half the unzoomed field of view.
            Some(scope) if scope < self.aim_fov_degrees() / 2.0 => SCOPED_SWAY,
            _ => OPEN_SIGHT_SWAY,
        }
    }

    /// How the gun is carried while sprinting.
    pub fn sprint_pose(self) -> SprintPose {
        let (up, left, back, yaw, pitch, roll) = match self {
            // Checked in Blender with the real hand: barrel up (1.05 rad), carried to the right
            // (`left` is negative), so the hand and gun sit around columns F-G of the check grid.
            Self::Pistol => (0.10, -0.07, 0.04, 0.10, 1.05, 0.10),
            // Matched to the TTK sprint video: the rifle drops to the bottom middle of the
            // screen with the optic hump near the centre and the barrel pointing far to the
            // left and a little up. Offsets are from the rifle's ready spot (x 0.32, y -0.19).
            Self::AssaultRifle => (-0.04, 0.23, 0.11, 1.15, 0.18, 0.05),
            // The SMGs rest further in and lower, so they need to move less to land in the
            // same place on screen.
            Self::Smg => (-0.11, 0.02, 0.0, 1.15, 0.18, 0.05),
            Self::Shotgun => (-0.04, 0.24, 0.11, 1.10, 0.20, 0.05),
            Self::Sniper => (-0.08, 0.29, 0.14, 1.15, 0.18, 0.08),
        };
        SprintPose {
            up,
            left,
            back,
            yaw,
            pitch,
            roll,
        }
    }

    /// Vertical field of view with the sights up, in degrees.
    pub fn aim_fov_degrees(self) -> f32 {
        match self {
            Self::Pistol => 66.0,
            Self::Smg => 64.0,
            Self::AssaultRifle => 60.0,
            Self::Shotgun => 62.0,
            Self::Sniper => 50.0,
        }
    }

    /// For a scoped gun, the vertical field of view of the picture inside the
    /// scope's lens, in degrees (the rest of the screen keeps the wider
    /// [`WeaponClass::aim_fov_degrees`]). `None` for guns with open sights.
    pub fn scope_fov_degrees(self) -> Option<f32> {
        match self {
            Self::Sniper => Some(9.0),
            _ => None,
        }
    }

    /// How long it takes to bring the sights up, in seconds.
    pub fn aim_seconds(self) -> f32 {
        match self {
            Self::Pistol => 0.15,
            Self::Smg => 0.20,
            Self::AssaultRifle => 0.24,
            Self::Shotgun => 0.28,
            Self::Sniper => 0.40,
        }
    }
}

/// Share of the sway that guns without a scope bigger than 2x keep.
const OPEN_SIGHT_SWAY: f32 = 0.3;

/// Share of the sway a big scope keeps (40 percent less than the full sway).
const SCOPED_SWAY: f32 = 0.6;

/// The guns in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponKind {
    /// Heavy single-shot pistol.
    M1911,
    /// Lighter pistol with a bigger magazine.
    Glock19,
    /// Fully automatic rifle.
    Ak47,
    /// Lighter, steadier automatic rifle.
    M4,
    /// Pump-action shotgun: slow, loud, heavy kick.
    Shotgun,
    /// Scoped bolt-action rifle: very slow, very loud.
    Awm,
    /// The Marten 9, our own submachine gun: short and fast, with a quick empty reload.
    Marten,
    /// Compact submachine gun: handy and steady.
    Ump9,
}

impl WeaponKind {
    /// How many guns there are.
    pub const COUNT: usize = 8;

    /// Every gun, in the order of the number keys.
    pub const ALL: [Self; Self::COUNT] = [
        Self::M1911,
        Self::Glock19,
        Self::Ak47,
        Self::M4,
        Self::Shotgun,
        Self::Awm,
        Self::Marten,
        Self::Ump9,
    ];

    fn index(self) -> usize {
        match self {
            Self::M1911 => 0,
            Self::Glock19 => 1,
            Self::Ak47 => 2,
            Self::M4 => 3,
            Self::Shotgun => 4,
            Self::Awm => 5,
            Self::Marten => 6,
            Self::Ump9 => 7,
        }
    }

    /// The class this gun belongs to.
    pub fn class(self) -> WeaponClass {
        match self {
            Self::M1911 | Self::Glock19 => WeaponClass::Pistol,
            Self::Ak47 | Self::M4 => WeaponClass::AssaultRifle,
            Self::Shotgun => WeaponClass::Shotgun,
            Self::Awm => WeaponClass::Sniper,
            Self::Marten | Self::Ump9 => WeaponClass::Smg,
        }
    }

    /// The numbers that make this gun what it is. The sprint pose, the aim
    /// zoom and the aim time come from its class.
    #[allow(clippy::too_many_lines)] // a table of numbers, one entry per gun
    pub fn spec(self) -> WeaponSpec {
        let class = self.class();
        let base = WeaponSpec {
            name: "",
            class,
            fire_mode: FireMode::Semi,
            shot_interval: 0.14,
            magazine_size: 7,
            reload_seconds: 1.8,
            noise_radius: 45.0,
            kick: 1.0,
            weight: 1.0,
            sprint: class.sprint_pose(),
            aim_fov_degrees: class.aim_fov_degrees(),
            scope_fov_degrees: class.scope_fov_degrees(),
            aim_seconds: class.aim_seconds(),
            view_climb_degrees: 1.0,
            view_drift_degrees: 0.3,
            damage: 30.0,
            impact: 1.2,
            pellets: 1,
            spread_degrees: 0.4,
            muzzle_speed: 400.0,
            effective_range: 50.0,
        };
        match self {
            Self::M1911 => WeaponSpec {
                name: "M1911",
                kick: 0.9,
                view_drift_degrees: 0.35,
                            damage: 34.0,
                impact: 1.3,
                spread_degrees: 0.35,
                muzzle_speed: 250.0,
                effective_range: 35.0,
                ..base
            },
            Self::Glock19 => WeaponSpec {
                name: "Glock 19",
                shot_interval: 0.10,
                magazine_size: 15,
                reload_seconds: 1.6,
                noise_radius: 40.0,
                kick: 0.7,
                weight: 0.85,
                view_climb_degrees: 0.7,
                            damage: 26.0,
                impact: 1.0,
                spread_degrees: 0.45,
                muzzle_speed: 375.0,
                effective_range: 35.0,
                ..base
            },
            Self::Ak47 => WeaponSpec {
                name: "AK-47",
                fire_mode: FireMode::Auto,
                shot_interval: 0.10,
                magazine_size: 30,
                reload_seconds: 2.5,
                noise_radius: 90.0,
                kick: 0.7,
                weight: 1.5,
                view_climb_degrees: 0.55,
                view_drift_degrees: 0.35,
                            damage: 38.0,
                impact: 1.9,
                spread_degrees: 0.6,
                muzzle_speed: 715.0,
                effective_range: 80.0,
                ..base
            },
            Self::M4 => WeaponSpec {
                name: "M4",
                fire_mode: FireMode::Auto,
                shot_interval: 0.085,
                magazine_size: 30,
                reload_seconds: 2.3,
                noise_radius: 85.0,
                kick: 0.6,
                weight: 1.4,
                view_climb_degrees: 0.5,
                view_drift_degrees: 0.3,
                            damage: 30.0,
                impact: 1.5,
                spread_degrees: 0.45,
                muzzle_speed: 880.0,
                effective_range: 90.0,
                ..base
            },
            Self::Shotgun => WeaponSpec {
                name: "Pump shotgun",
                shot_interval: 0.90,
                magazine_size: 8,
                reload_seconds: 3.2,
                noise_radius: 100.0,
                kick: 2.2,
                weight: 1.7,
                view_climb_degrees: 3.0,
                view_drift_degrees: 0.6,
                            damage: 11.0,
                impact: 0.5,
                pellets: 8,
                spread_degrees: 2.8,
                muzzle_speed: 380.0,
                effective_range: 9.0,
                ..base
            },
            Self::Awm => WeaponSpec {
                name: "AWM sniper",
                shot_interval: 1.5,
                magazine_size: 5,
                reload_seconds: 3.4,
                noise_radius: 120.0,
                kick: 2.6,
                weight: 2.2,
                view_climb_degrees: 3.5,
                view_drift_degrees: 0.3,
                            damage: 160.0,
                impact: 5.0,
                spread_degrees: 0.04,
                muzzle_speed: 930.0,
                effective_range: 400.0,
                ..base
            },
            Self::Marten => WeaponSpec {
                name: "Marten 9",
                fire_mode: FireMode::Auto,
                shot_interval: 0.070,
                magazine_size: 30,
                reload_seconds: 2.4,
                noise_radius: 72.0,
                kick: 0.45,
                weight: 1.2,
                view_climb_degrees: 0.4,
                view_drift_degrees: 0.25,
                            damage: 19.0,
                impact: 0.75,
                spread_degrees: 0.55,
                muzzle_speed: 390.0,
                effective_range: 48.0,
                ..base
            },
            Self::Ump9 => WeaponSpec {
                name: "UMP9",
                fire_mode: FireMode::Auto,
                shot_interval: 0.083,
                magazine_size: 25,
                reload_seconds: 2.2,
                noise_radius: 70.0,
                kick: 0.5,
                weight: 1.1,
                view_climb_degrees: 0.45,
                view_drift_degrees: 0.28,
                            damage: 22.0,
                impact: 0.95,
                spread_degrees: 0.5,
                muzzle_speed: 400.0,
                effective_range: 50.0,
                ..base
            },
        }
    }
}

/// How the trigger works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireMode {
    /// One shot per pull.
    Semi,
    /// Keeps firing while the trigger is held.
    Auto,
}

/// How a gun is carried while its holder sprints (the full pose; the
/// bodycam blends into it). Offsets are from the ready position, in metres
/// (`up`, `left` and `back` toward the player) and radians (`yaw` turns the
/// muzzle left, `pitch` lifts it, `roll` leans it left).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SprintPose {
    pub up: f32,
    pub left: f32,
    pub back: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

impl Default for SprintPose {
    /// A middling carry, used where no gun is in hand.
    fn default() -> Self {
        Self {
            up: 0.10,
            left: 0.21,
            back: 0.18,
            yaw: 0.50,
            pitch: 0.0,
            roll: 0.10,
        }
    }
}

/// Fixed numbers for one gun.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponSpec {
    /// Name shown on screen.
    pub name: &'static str,
    /// The class of gun, which decides how it is held, carried and aimed.
    pub class: WeaponClass,
    /// One shot per pull or automatic.
    pub fire_mode: FireMode,
    /// Shortest time between two shots, in seconds.
    pub shot_interval: f32,
    /// Rounds in a full magazine.
    pub magazine_size: u32,
    /// How long a reload takes, in seconds.
    pub reload_seconds: f32,
    /// Distance in metres at which a shot fades to nothing for zombie ears.
    pub noise_radius: f32,
    /// How hard one shot shoves the gun on screen (see `Bodycam`).
    pub kick: f32,
    /// How heavy the gun feels when the view turns. 1 is the M1911; above 1
    /// the gun trails further behind and swings back more slowly.
    pub weight: f32,
    /// How the gun is carried while sprinting.
    pub sprint: SprintPose,
    /// Vertical field of view with the sights up, in degrees (the hip view is wider).
    pub aim_fov_degrees: f32,
    /// Field of view of the picture in the scope's lens, for scoped guns.
    pub scope_fov_degrees: Option<f32>,
    /// How long it takes to bring the sights up, in seconds.
    pub aim_seconds: f32,
    /// How far each shot lifts the view, in degrees.
    pub view_climb_degrees: f32,
    /// Largest sideways view drift of a shot, in degrees.
    pub view_drift_degrees: f32,
    /// Damage of one projectile at the muzzle, before the hit zone's multiplier. A zombie
    /// has about 100 health.
    pub damage: f32,
    /// How hard one projectile shoves a zombie, in stagger points (see `Zombie::take_hit`).
    pub impact: f32,
    /// Projectiles per shot: 1, except the shotgun's pellets.
    pub pellets: u32,
    /// Half-angle of the cone the projectiles scatter in, in degrees.
    pub spread_degrees: f32,
    /// How fast a projectile leaves the muzzle, in m/s.
    pub muzzle_speed: f32,
    /// Distance in metres out to which a projectile keeps its full damage.
    pub effective_range: f32,
}

/// What the player is holding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// Empty hands.
    Hands,
    /// A gun.
    Gun(WeaponKind),
}

/// A shot that just left a gun.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// Which gun fired.
    pub kind: WeaponKind,
    /// How far the bang carries, in metres.
    pub noise_radius: f32,
    /// How hard the gun is shoved.
    pub kick: f32,
    /// Random sideways twist of the gun, -1 to 1.
    pub twist: f32,
    /// Random roll of the gun, -1 to 1.
    pub roll: f32,
    /// How far the view lifts, in radians.
    pub view_climb: f32,
    /// How far the view drifts sideways, in radians. Positive turns left.
    pub view_drift: f32,
}

/// Everything the player carries: what is in hand, rounds left, trigger state.
#[derive(Debug, Clone, PartialEq)]
pub struct Armory {
    equipped: Held,
    wanted: Option<Held>,
    raise: f32,
    rounds: [u32; WeaponKind::COUNT],
    cooldown: f32,
    reload_left: f32,
    trigger_down: bool,
    rng: Rng,
}

impl Armory {
    /// A fresh set of loaded guns with the M1911 in hand. The same `seed`
    /// gives the same recoil twists.
    pub fn new(seed: u32) -> Self {
        Self {
            equipped: Held::Gun(WeaponKind::M1911),
            wanted: None,
            raise: 1.0,
            rounds: WeaponKind::ALL.map(|kind| kind.spec().magazine_size),
            cooldown: 0.0,
            reload_left: 0.0,
            trigger_down: false,
            rng: Rng::new(seed),
        }
    }

    /// What is in hand right now. During a switch this is still the old one
    /// until it is fully lowered.
    pub fn equipped(&self) -> Held {
        self.equipped
    }

    /// True when the sights can be brought up: a gun is in hand, fully raised
    /// and not being reloaded.
    pub fn can_aim(&self) -> bool {
        matches!(self.equipped, Held::Gun(_))
            && self.wanted.is_none()
            && self.raise >= 0.99
            && !self.is_reloading()
    }

    /// How far up the weapon is: 1 is ready, 0 is fully lowered.
    pub fn raise(&self) -> f32 {
        self.raise
    }

    /// Rounds left in the gun in hand, or 0 for empty hands.
    pub fn rounds(&self) -> u32 {
        match self.equipped {
            Held::Gun(kind) => self.rounds[kind.index()],
            Held::Hands => 0,
        }
    }

    /// Rounds the gun in hand lacks, or 0 for empty hands.
    pub fn missing(&self) -> u32 {
        match self.equipped {
            Held::Gun(kind) => kind.spec().magazine_size - self.rounds(),
            Held::Hands => 0,
        }
    }

    /// Adds up to `rounds` to every gun matching `class`, capped at each magazine's size.
    /// Returns the total rounds added.
    pub fn refill_class(&mut self, class: WeaponClass, rounds: u32) -> u32 {
        let mut added = 0u32;
        for kind in WeaponKind::ALL {
            if kind.spec().class != class {
                continue;
            }
            let max = kind.spec().magazine_size;
            let cur = &mut self.rounds[kind.index()];
            let take = rounds.min(max.saturating_sub(*cur));
            *cur += take;
            added += take;
        }
        added
    }

    /// True while a reload is in progress.
    pub fn is_reloading(&self) -> bool {
        self.reload_left > 0.0
    }

    /// How far through the reload, from 0 (not reloading or just started) to 1.
    pub fn reload_progress(&self) -> f32 {
        match self.equipped {
            Held::Gun(kind) if self.is_reloading() => {
                (1.0 - self.reload_left / kind.spec().reload_seconds).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// Asks to switch to `held`. The current weapon lowers first. Choosing
    /// what is already in hand cancels a switch that has not finished.
    pub fn select(&mut self, held: Held) {
        if held == self.equipped {
            self.wanted = None;
        } else if self.wanted != Some(held) {
            self.wanted = Some(held);
            self.reload_left = 0.0;
        }
    }

    /// Starts a reload. Returns false when there is nothing to reload.
    pub fn start_reload(&mut self) -> bool {
        let Held::Gun(kind) = self.equipped else {
            return false;
        };
        let ready = self.wanted.is_none() && self.raise >= 1.0 && !self.is_reloading();
        if !ready || self.rounds[kind.index()] >= kind.spec().magazine_size {
            return false;
        }
        self.reload_left = kind.spec().reload_seconds;
        true
    }

    /// Advances by `dt` seconds with the trigger held or not. Returns the
    /// shot when one leaves the gun.
    pub fn update(&mut self, trigger: bool, dt: f32) -> Option<Shot> {
        let pulled = trigger && !self.trigger_down;
        self.trigger_down = trigger;
        self.cooldown = (self.cooldown - dt).max(0.0);
        self.move_weapon(dt);

        let Held::Gun(kind) = self.equipped else {
            return None;
        };
        if self.wanted.is_some() || self.raise < 1.0 {
            return None;
        }
        if self.is_reloading() {
            self.reload_left -= dt;
            if self.reload_left <= 0.0 {
                self.reload_left = 0.0;
                self.rounds[kind.index()] = kind.spec().magazine_size;
            }
            return None;
        }

        let spec = kind.spec();
        let wants_shot = match spec.fire_mode {
            FireMode::Semi => pulled,
            FireMode::Auto => trigger,
        };
        let round = &mut self.rounds[kind.index()];
        if !wants_shot || self.cooldown > 0.0 || *round == 0 {
            return None;
        }
        *round -= 1;
        self.cooldown = spec.shot_interval;
        Some(Shot {
            kind,
            noise_radius: spec.noise_radius,
            kick: spec.kick,
            twist: self.rng.signed(),
            roll: self.rng.signed(),
            view_climb: spec.view_climb_degrees.to_radians(),
            view_drift: self.rng.signed() * spec.view_drift_degrees.to_radians(),
        })
    }

    /// Lowers the old weapon, swaps, and raises the new one.
    fn move_weapon(&mut self, dt: f32) {
        if let Some(next) = self.wanted {
            self.raise -= dt / LOWER_SECONDS;
            if self.raise <= 0.0 {
                self.raise = 0.0;
                self.equipped = next;
                self.wanted = None;
                self.reload_left = 0.0;
            }
        } else if self.raise < 1.0 {
            self.raise = (self.raise + dt / RAISE_SECONDS).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(armory: &mut Armory, trigger: bool, seconds: f32) -> Vec<Shot> {
        (0..(seconds / DT) as usize)
            .filter_map(|_| armory.update(trigger, DT))
            .collect()
    }

    fn ready(kind: WeaponKind) -> Armory {
        let mut armory = Armory::new(1);
        armory.select(Held::Gun(kind));
        run(&mut armory, false, 1.0);
        armory
    }

    #[test]
    fn a_new_armory_holds_a_loaded_m1911() {
        let armory = Armory::new(1);
        assert_eq!(armory.equipped(), Held::Gun(WeaponKind::M1911));
        assert_eq!(armory.rounds(), 7);
    }

    #[test]
    fn a_semi_auto_gun_fires_once_per_pull() {
        let mut armory = ready(WeaponKind::Glock19);
        assert_eq!(run(&mut armory, true, 1.0).len(), 1, "held trigger");
        run(&mut armory, false, 0.3);
        assert_eq!(run(&mut armory, true, 0.1).len(), 1, "second pull");
    }

    #[test]
    fn an_automatic_gun_fires_at_its_rate_while_held() {
        let mut armory = ready(WeaponKind::Ak47);
        let shots = run(&mut armory, true, 1.0).len();
        assert!((9..=11).contains(&shots), "{shots} shots in a second");
        assert_eq!(armory.rounds(), 30 - shots as u32);
    }

    #[test]
    fn an_empty_gun_clicks_instead_of_firing() {
        let mut armory = ready(WeaponKind::Ak47);
        run(&mut armory, true, 5.0);
        assert_eq!(armory.rounds(), 0);
        assert!(run(&mut armory, true, 1.0).is_empty());
    }

    #[test]
    fn reloading_refills_the_magazine_after_its_time_and_blocks_fire() {
        let mut armory = ready(WeaponKind::M1911);
        run(&mut armory, true, 0.2);
        assert!(armory.rounds() < 7);
        assert!(armory.start_reload());
        assert!(armory.is_reloading());
        assert!(run(&mut armory, true, 1.0).is_empty(), "fired mid-reload");
        assert!(armory.reload_progress() > 0.4);
        run(&mut armory, false, 1.0);
        assert!(!armory.is_reloading());
        assert_eq!(armory.rounds(), 7);
    }

    #[test]
    fn a_full_magazine_cannot_be_reloaded() {
        let mut armory = ready(WeaponKind::M1911);
        assert!(!armory.start_reload());
    }

    #[test]
    fn switching_lowers_then_swaps_then_raises_and_blocks_fire() {
        let mut armory = ready(WeaponKind::M1911);
        armory.select(Held::Gun(WeaponKind::Ak47));
        assert!(
            run(&mut armory, true, 0.1).is_empty(),
            "fired while lowering"
        );
        assert_eq!(armory.equipped(), Held::Gun(WeaponKind::M1911));
        run(&mut armory, false, 0.15);
        assert_eq!(armory.equipped(), Held::Gun(WeaponKind::Ak47));
        assert!(armory.raise() < 1.0, "should still be rising");
        run(&mut armory, false, 0.5);
        assert!((armory.raise() - 1.0).abs() < f32::EPSILON);
        assert!(!run(&mut armory, true, 0.5).is_empty());
    }

    #[test]
    fn rounds_are_kept_per_gun_across_switches() {
        let mut armory = ready(WeaponKind::M1911);
        run(&mut armory, true, 0.2);
        let left = armory.rounds();
        armory.select(Held::Gun(WeaponKind::Ak47));
        run(&mut armory, false, 1.0);
        assert_eq!(armory.rounds(), 30);
        armory.select(Held::Gun(WeaponKind::M1911));
        run(&mut armory, false, 1.0);
        assert_eq!(armory.rounds(), left);
    }

    #[test]
    fn empty_hands_cannot_shoot_or_reload() {
        let mut armory = ready(WeaponKind::M1911);
        armory.select(Held::Hands);
        run(&mut armory, false, 1.0);
        assert_eq!(armory.equipped(), Held::Hands);
        assert!(run(&mut armory, true, 1.0).is_empty());
        assert!(!armory.start_reload());
    }

    #[test]
    fn each_shot_carries_its_gun_noise_and_the_same_seed_repeats() {
        let mut a = ready(WeaponKind::Ak47);
        let mut b = ready(WeaponKind::Ak47);
        let shots_a = run(&mut a, true, 0.5);
        let shots_b = run(&mut b, true, 0.5);
        assert_eq!(shots_a, shots_b);
        assert!(
            shots_a.iter().all(
                |s| (s.noise_radius - WeaponKind::Ak47.spec().noise_radius).abs() < f32::EPSILON
            )
        );
        assert!(shots_a.iter().any(|s| s.twist > 0.0) && shots_a.iter().any(|s| s.twist < 0.0));
    }

    #[test]
    fn the_rifle_is_the_heaviest_and_the_glock_the_lightest() {
        let weight = |kind: WeaponKind| kind.spec().weight;
        assert!(weight(WeaponKind::Ak47) > weight(WeaponKind::M1911));
        assert!(weight(WeaponKind::M1911) > weight(WeaponKind::Glock19));
    }

    #[test]
    fn pistols_are_raised_up_to_run_and_the_rifle_is_kept_low_against_the_chest() {
        let (pistol, rifle) = (
            WeaponKind::M1911.spec().sprint,
            WeaponKind::Ak47.spec().sprint,
        );
        assert!(pistol.pitch > 0.5, "pistol muzzle points up");
        assert!(pistol.up > rifle.up && pistol.pitch > rifle.pitch);
        assert!(rifle.up < 0.05, "the rifle is barely lifted");
        assert!(rifle.back > pistol.back, "the rifle is pulled in closer");
    }

    #[test]
    fn the_sights_come_up_only_with_a_ready_gun_that_is_not_reloading() {
        let mut armory = Armory::new(1);
        assert!(armory.can_aim());
        assert!(armory.update(true, 0.02).is_some(), "fire a round first");
        armory.update(false, 0.5);
        assert!(armory.start_reload());
        assert!(!armory.can_aim(), "no aiming mid-reload");
        for _ in 0..200 {
            armory.update(false, 0.02);
        }
        assert!(armory.can_aim(), "back after the reload");
        armory.select(Held::Hands);
        assert!(!armory.can_aim(), "being lowered");
        for _ in 0..100 {
            armory.update(false, 0.02);
        }
        assert!(!armory.can_aim(), "empty hands have no sights");
        armory.select(Held::Gun(WeaponKind::Ak47));
        for _ in 0..100 {
            armory.update(false, 0.02);
        }
        assert!(armory.can_aim());
    }

    #[test]
    fn every_gun_gets_its_carry_and_aim_from_its_class() {
        for kind in WeaponKind::ALL {
            let (spec, class) = (kind.spec(), kind.class());
            assert_eq!(spec.class, class, "{}", spec.name);
            assert_eq!(spec.sprint, class.sprint_pose(), "{}", spec.name);
            assert!((spec.aim_fov_degrees - class.aim_fov_degrees()).abs() < f32::EPSILON);
            assert!((spec.aim_seconds - class.aim_seconds()).abs() < f32::EPSILON);
            assert!(!spec.name.is_empty());
        }
    }

    #[test]
    fn every_gun_is_held_on_two_hands_and_only_the_sniper_is_scoped() {
        for kind in WeaponKind::ALL {
            assert!(kind.class().two_handed(), "{kind:?}");
            assert_eq!(kind.class().scoped(), kind == WeaponKind::Awm);
        }
    }

    #[test]
    fn every_class_has_a_gun_and_indexes_are_unique() {
        let classes = [
            WeaponClass::Pistol,
            WeaponClass::Smg,
            WeaponClass::AssaultRifle,
            WeaponClass::Shotgun,
            WeaponClass::Sniper,
        ];
        for class in classes {
            let has_gun = WeaponKind::ALL.iter().any(|kind| kind.class() == class);
            assert!(has_gun, "{class:?} has no gun");
        }
        let mut seen = [false; WeaponKind::COUNT];
        for kind in WeaponKind::ALL {
            assert!(!seen[kind.index()], "{kind:?} index used twice");
            seen[kind.index()] = true;
        }
    }

    #[test]
    fn heavier_classes_are_slower_to_aim_and_the_sniper_zooms_most() {
        let (pistol, ar, shotgun, sniper) = (
            WeaponClass::Pistol,
            WeaponClass::AssaultRifle,
            WeaponClass::Shotgun,
            WeaponClass::Sniper,
        );
        assert!(pistol.aim_seconds() < ar.aim_seconds());
        assert!(ar.aim_seconds() < shotgun.aim_seconds());
        assert!(shotgun.aim_seconds() < sniper.aim_seconds());
        assert!(sniper.scope_fov_degrees().is_some_and(|fov| fov < 15.0));
    }

    #[test]
    fn submachine_guns_fire_automatic_and_faster_than_the_rifles() {
        let ak = WeaponKind::Ak47.spec();
        for kind in [WeaponKind::Marten, WeaponKind::Ump9] {
            let spec = kind.spec();
            assert_eq!(kind.class(), WeaponClass::Smg);
            assert_eq!(spec.fire_mode, FireMode::Auto);
            assert!(spec.shot_interval < ak.shot_interval, "{kind:?}");
            assert!(spec.noise_radius < ak.noise_radius, "{kind:?}");
        }
        assert!(WeaponKind::Marten.spec().magazine_size > WeaponKind::Ump9.spec().magazine_size);
    }

    #[test]
    fn slow_guns_are_slow_and_the_sniper_is_the_heaviest() {
        let spec = |kind: WeaponKind| kind.spec();
        assert!(spec(WeaponKind::Shotgun).shot_interval > 0.5);
        assert!(spec(WeaponKind::Awm).shot_interval > spec(WeaponKind::Shotgun).shot_interval);
        let heaviest = WeaponKind::ALL
            .iter()
            .map(|kind| kind.spec().weight)
            .fold(0.0_f32, f32::max);
        assert!((heaviest - spec(WeaponKind::Awm).weight).abs() < f32::EPSILON);
    }

    #[test]
    fn the_rifle_zooms_further_and_raises_slower_than_the_pistols() {
        let (rifle, pistol) = (WeaponKind::Ak47.spec(), WeaponKind::M1911.spec());
        assert!(rifle.aim_fov_degrees < pistol.aim_fov_degrees);
        assert!(rifle.aim_seconds > pistol.aim_seconds);
    }

    #[test]
    fn the_rifle_is_louder_than_the_pistols() {
        let rifle = WeaponKind::Ak47.spec().noise_radius;
        assert!(rifle > WeaponKind::M1911.spec().noise_radius);
        assert!(rifle > WeaponKind::Glock19.spec().noise_radius);
    }

    #[test]
    fn only_the_scoped_sniper_keeps_more_sway_than_open_sights() {
        for kind in WeaponKind::ALL {
            let scale = kind.spec().class.sway_scale();
            let want = if kind == WeaponKind::Awm { 0.6 } else { 0.3 };
            assert!((scale - want).abs() < 1e-6, "{kind:?} sways at {scale}");
        }
    }
}
