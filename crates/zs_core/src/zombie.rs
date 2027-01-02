//! The zombie brain: awareness, states and walking toward a goal.

use std::collections::VecDeque;

mod hits;

pub use hits::{FALL_SECONDS, GET_UP_SECONDS, KNOCKDOWN_AT, REEL_AT};

use crate::arena::Arena;
use crate::attack::step_in_to;
use crate::dismember::Limbs;
use crate::hit::{BodyPart, Hit, HitReport, HitSprings, MAX_REACTIONS, Reaction, STYLES, Zone, leg_limp};
use crate::math::{Vec2, approach_angle, forward, wrap_angle, yaw_toward};
use crate::movement::Noise;
use crate::nav::NavGrid;
use crate::perception::{ALERT, INVESTIGATE, SUSPICIOUS, Senses, can_see_at, heard_strength_at};
use crate::special::{SCREAM_RANGE, SWELL_SECONDS, Scream, armour, blast_zombie};
use crate::variation::{Archetype, Variant};
use crate::weapon::WeaponClass;

/// A waypoint counts as reached inside this distance.
const WAYPOINT_RADIUS: f32 = 0.35;
/// A zombie counts as arrived at its goal inside this distance.
const ARRIVE_RADIUS: f32 = 0.9;
/// Replan when the goal moves further than this from the planned goal.
const REPATH_GOAL_DRIFT: f32 = 1.5;
/// A zombie only walks when it faces its next waypoint within this angle.
const MAX_WALK_TURN_ERROR: f32 = 1.2;
/// Awareness cap when a search starts, so one old noise cannot restart it.
const SEARCH_START_AWARENESS: f32 = 0.45;
/// Seconds a chasing zombie follows a trail it can no longer see before searching.
const LOSE_TRAIL_AFTER: f32 = 8.0;
/// Seconds a zombie stays confused after being shot.
pub const CONFUSED_SECONDS: f32 = 12.0;
/// How far a confused zombie walks toward where a shot came from, in metres.
const SHOT_WALK: f32 = 10.0;
/// Furthest a muzzle flash is noticed, in metres.
pub const FLASH_RANGE: f32 = 15.0;
/// Seconds a zombie that follows another stays confused after each reminder.
const FOLLOW_CONFUSED: f32 = 1.0;
/// How close a follower gets to its leader before it stops to look about, in metres.
const FOLLOW_GAP: f32 = 3.0;
/// Health of an average zombie: a pistol needs about six chest shots or three head shots.
pub const MAX_HEALTH: f32 = 200.0;
/// Nearest an idle zombie wanders to, in metres.
const ROAM_MIN_DISTANCE: f32 = 1.5;
/// Seconds an idle zombie keeps trying to reach a spot before it gives up and stands.
const ROAM_GIVE_UP: f32 = 14.0;
/// Seconds of a pause during which the zombie slowly turns on the spot, looking about.
const ROAM_LOOK_SECONDS: f32 = 2.0;

/// Fastest a crawler comes round, in radians per second: it turns on the spot.
const CRAWL_TURN: f32 = 2.4;

/// Tactical approach role assigned deterministically per zombie so a chasing pack
/// spreads, flanks, and intercepts instead of marching in a single-file parade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChaseRole {
    /// Presses straight toward a personal slot on the melee ring around the player.
    #[default]
    Direct,
    /// Arcs wide to the left before curving inward to pinch the player's flank.
    FlankLeft,
    /// Arcs wide to the right before curving inward to pinch the player's flank.
    FlankRight,
    /// Leads the player's movement velocity to cut off escape routes (favored by Sprinters/Stalkers).
    Intercept,
}

/// What a zombie is doing right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZombieState {
    /// Standing around, unaware.
    #[default]
    Idle,
    /// Heard or saw something faint: stops and turns toward it.
    Suspicious,
    /// Walking to the spot where something was noticed.
    Investigate,
    /// Has seen the player and runs at them.
    Chase,
    /// Arrived at the last known spot and looks around.
    Search,
    /// Close enough to hit the player.
    Attack,
}

/// How a zombie's body is placed, for animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posture {
    /// On its feet.
    Upright,
    /// Going over, not yet on the floor.
    Falling,
    /// Lying on the floor.
    Down,
    /// Pushing itself back up.
    GettingUp,
}

/// Tuning numbers for a zombie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZombieConfig {
    /// Speed while investigating, in m/s.
    pub walk_speed: f32,
    /// Speed while chasing, in m/s.
    pub chase_speed: f32,
    /// Turning speed in radians per second.
    pub turn_rate: f32,
    /// Furthest sight distance in metres.
    pub sight_range: f32,
    /// Half the field of view in radians.
    pub fov_half_angle: f32,
    /// Reach of an attack in metres.
    pub attack_range: f32,
    /// Collision radius in metres.
    pub radius: f32,
    /// Awareness gained per second while the player is in view.
    pub sight_gain: f32,
    /// Awareness gained by one noise heard at full strength.
    pub hearing_gain: f32,
    /// Share of a noise's volume that gets through a wall, from 0 to 1.
    pub wall_hearing_factor: f32,
    /// Awareness lost per second while nothing is sensed.
    pub awareness_decay: f32,
    /// Seconds spent searching before going back to idle.
    pub search_time: f32,
    /// Seconds between route recalculations.
    pub repath_interval: f32,
    /// Speed while roaming about unaware, in m/s.
    pub roam_speed: f32,
    /// How far from its home spot an idle zombie wanders, in metres.
    pub roam_radius: f32,
    /// Shortest and longest time an idle zombie stands still between walks, in seconds.
    pub roam_pause: (f32, f32),
}

impl Default for ZombieConfig {
    fn default() -> Self {
        Self {
            walk_speed: 0.55,
            chase_speed: 3.0,
            turn_rate: 3.5,
            sight_range: 18.0,
            fov_half_angle: 1.0,
            attack_range: 1.3,
            radius: 0.35,
            sight_gain: 0.8,
            hearing_gain: 1.0,
            wall_hearing_factor: 0.5,
            awareness_decay: 0.12,
            search_time: 6.0,
            repath_interval: 0.5,
            roam_speed: 0.3,
            roam_radius: 3.0,
            roam_pause: (6.0, 16.0),
        }
    }
}

impl ZombieConfig {
    /// The numbers the game runs with; the defaults are only for tests of the rules. Zombies move
    /// at the pace of the walk clip (2.3 m/s): roaming at 0.125 of it, investigating at 0.175 and
    /// chasing at 0.6.
    pub fn in_game() -> Self {
        Self { walk_speed: 0.175 * 2.3, roam_speed: 0.125 * 2.3, chase_speed: 0.6 * 2.3, ..Self::default() }
    }

    /// The sight part of the config.
    pub fn senses(&self) -> Senses {
        Senses {
            sight_range: self.sight_range,
            fov_half_angle: self.fov_half_angle,
        }
    }
}

/// What a zombie can perceive during one tick.
#[derive(Debug, Clone, Copy)]
pub struct Stimuli<'a> {
    /// Where the player is. Used only when the zombie can see them.
    pub player: Vec2,
    /// Sounds made since the last tick.
    pub noises: &'a [Noise],
}

/// One zombie's body and mind.
#[derive(Debug, Clone, PartialEq)]
pub struct Zombie {
    /// Position on the ground plane.
    pub position: Vec2,
    /// Height of the zombie's feet in metres (tracks stairs and upper floors).
    pub feet: f32,
    feet_ready: bool,
    /// Facing angle in radians.
    pub yaw: f32,
    /// Current behaviour.
    pub state: ZombieState,
    /// How aware of the player the zombie is, from 0 to 1.
    pub awareness: f32,
    /// Weight relative to an average zombie. Heavier ones hit harder and fall less.
    pub mass: f32,
    /// Multiplies walking and chasing speed.
    pub speed_scale: f32,
    /// Multiplies the collision radius.
    pub size: f32,
    /// How fast the zombie walked during the last tick, in m/s.
    pub velocity: Vec2,
    /// Health left. At zero the zombie is dead and stays on the floor.
    pub health: f32,
    /// Seconds left of reeling after a hit, during which it cannot act.
    reel: f32,
    /// Speed of the backward stumble while reeling.
    stumble: Vec2,
    /// Stagger points built up by recent hits.
    stagger: f32,
    /// Damage each zone has taken, for lasting wounds.
    wounds: [f32; Zone::COUNT],
    /// Damage each of the 17 body parts has taken, for losing limbs.
    part_damage: [f32; BodyPart::COUNT],
    /// Severed limbs and extremities (12-bit mask + bleed-out timer).
    limbs: Limbs,
    /// Per-bone damped angular hit springs (20 bones, zero allocations).
    hit_springs: HitSprings,
    /// Stuck recovery tracking (replan after 1.5 s with < 0.15 m progress).
    stuck_pos: Vec2,
    stuck_time: f32,
    /// Hits on each zone lately, and seconds since the last one.
    zone_hits: [(u32, f32); Zone::COUNT],
    /// Flinches in progress.
    reactions: Vec<Reaction>,
    dead: bool,
    /// Seconds since it started to fall, or `None` while upright.
    down_time: Option<f32>,
    /// Seconds it stays on the floor before getting up.
    lie_for: f32,
    /// Speed left over from the hit that knocked it down.
    shove: Vec2,
    /// Unit vector of the hit that knocked it down.
    fall_dir: Vec2,
    last_known: Option<Vec2>,
    last_known_feet: f32,
    /// Seconds left of being confused: shot, or following a zombie that was.
    confused: f32,
    /// The spot an idle zombie loiters around.
    home: Vec2,
    home_feet: f32,
    /// Where an idle zombie is heading, if it is walking.
    roam_to: Option<Vec2>,
    /// Seconds left standing before the next walk.
    roam_rest: f32,
    /// Turn rate while looking about, in radians per second.
    roam_turn: f32,
    roam_seed: u32,
    path: VecDeque<(Vec2, f32)>,
    path_goal: Option<Vec2>,
    repath_timer: f32,
    /// Whether it may plan a route this tick, and whether it did (see [`Zombie::allow_route`]).
    may_route: bool,
    routed: bool,
    state_time: f32,
    since_seen: f32,
    /// How far this zombie hears compared with an ordinary one (1 is ordinary).
    hearing: f32,
    /// How much of the usual sight range and view width it has (1 is ordinary).
    sight: f32,
    /// What kind it is: some act in their own way.
    kind: Archetype,
    /// Called by a scream: it hurries to the spot instead of shuffling.
    hurry: bool,
    scream: Scream,
    /// Seconds a killed bloater has been swelling, or `None`.
    swelling: Option<f32>,
    /// Tactical chase role (Direct / FlankLeft / FlankRight / Intercept).
    chase_role: ChaseRole,
    /// Persistent left (-1) or right (+1) preference for overtaking & flanking.
    flank_sign: f32,
    /// Persistent lateral corridor bias (-1 .. +1) for A* corner jitter.
    lane_bias: f32,
    /// Personal melee-ring slot angle around the player (0 .. TAU).
    slot_angle: f32,
    /// Sinusoidal chase sway phase & frequency for organic movement imperfection.
    sway_phase: f32,
    sway_freq: f32,
    chase_time: f32,
    /// Pre-computed soft crowd separation + overtake steering vector (set each tick by crowd::compute_steering).
    steer_bias: Vec2,
    /// Pre-sampled O(1) FlowField direction toward the player (set each tick by the game loop).
    flow_hint: Option<Vec2>,
    /// Slightly lagged perception of player position & estimated velocity for natural juke overshoot & interception.
    perceived_player: Option<Vec2>,
    perceived_vel: Vec2,
    react_timer: f32,
    react_interval: f32,
}

fn pick_chase_role(kind: Archetype, roll: f32) -> ChaseRole {
    match kind {
        Archetype::Sprinter | Archetype::Stalker | Archetype::Leaper => {
            if roll < 0.45 {
                ChaseRole::Intercept
            } else if roll < 0.65 {
                ChaseRole::FlankLeft
            } else if roll < 0.85 {
                ChaseRole::FlankRight
            } else {
                ChaseRole::Direct
            }
        }
        Archetype::Spider => {
            if roll < 0.35 {
                ChaseRole::FlankLeft
            } else if roll < 0.70 {
                ChaseRole::FlankRight
            } else if roll < 0.90 {
                ChaseRole::Intercept
            } else {
                ChaseRole::Direct
            }
        }
        Archetype::Brute | Archetype::Hazmat | Archetype::Juggernaut | Archetype::Knuckle => {
            if roll < 0.75 {
                ChaseRole::Direct
            } else if roll < 0.875 {
                ChaseRole::FlankLeft
            } else {
                ChaseRole::FlankRight
            }
        }
        Archetype::Cinder => {
            if roll < 0.55 {
                ChaseRole::Direct
            } else if roll < 0.75 {
                ChaseRole::FlankLeft
            } else if roll < 0.95 {
                ChaseRole::FlankRight
            } else {
                ChaseRole::Intercept
            }
        }
        Archetype::Maw => {
            if roll < 0.45 {
                ChaseRole::Direct
            } else if roll < 0.60 {
                ChaseRole::FlankLeft
            } else if roll < 0.75 {
                ChaseRole::FlankRight
            } else {
                ChaseRole::Intercept
            }
        }
        _ => {
            if roll < 0.42 {
                ChaseRole::Direct
            } else if roll < 0.64 {
                ChaseRole::FlankLeft
            } else if roll < 0.86 {
                ChaseRole::FlankRight
            } else {
                ChaseRole::Intercept
            }
        }
    }
}

fn reaction_interval_for(kind: Archetype, roll: f32) -> f32 {
    let (lo, hi) = match kind {
        Archetype::Sprinter | Archetype::Stalker | Archetype::Spider | Archetype::Leaper => {
            (0.06, 0.13)
        }
        Archetype::Brute
        | Archetype::Hazmat
        | Archetype::Limper
        | Archetype::Juggernaut
        | Archetype::Knuckle => (0.16, 0.28),
        Archetype::Cinder | Archetype::Maw => (0.10, 0.20),
        _ => (0.10, 0.22),
    };
    lo + (hi - lo) * roll
}

fn seed_unit(seed: &mut u32) -> f32 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *seed = x;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

impl Zombie {
    /// An idle, unaware zombie.
    pub fn new(position: Vec2, yaw: f32) -> Self {
        let mut seed = (position.x.to_bits() ^ position.y.to_bits().rotate_left(13) ^ yaw.to_bits().rotate_left(7)) | 1;
        let r_role = seed_unit(&mut seed);
        let r_side = seed_unit(&mut seed);
        let r_lane = seed_unit(&mut seed);
        let r_slot = seed_unit(&mut seed);
        let r_phase = seed_unit(&mut seed);
        let r_freq = seed_unit(&mut seed);
        let r_react = seed_unit(&mut seed);
        let chase_role = pick_chase_role(Archetype::Walker, r_role);
        let flank_sign = match chase_role {
            ChaseRole::FlankLeft => -1.0,
            ChaseRole::FlankRight => 1.0,
            _ => if r_side < 0.5 { -1.0 } else { 1.0 },
        };
        Self {
            position,
            feet: 0.0,
            feet_ready: false,
            yaw,
            state: ZombieState::Idle,
            awareness: 0.0,
            mass: 1.0,
            speed_scale: 1.0,
            size: 1.0,
            velocity: Vec2::new(0.0, 0.0),
            health: MAX_HEALTH,
            reel: 0.0,
            stumble: Vec2::new(0.0, 0.0),
            stagger: 0.0,
            wounds: [0.0; Zone::COUNT],
            part_damage: [0.0; BodyPart::COUNT],
            limbs: Limbs::default(),
            hit_springs: HitSprings::default(),
            stuck_pos: position,
            stuck_time: 0.0,
            zone_hits: [(0, 0.0); Zone::COUNT],
            reactions: Vec::new(),
            dead: false,
            down_time: None,
            lie_for: 0.0,
            shove: Vec2::new(0.0, 0.0),
            fall_dir: Vec2::new(0.0, 0.0),
            last_known: None,
            last_known_feet: 0.0,
            confused: 0.0,
            home: position,
            home_feet: 0.0,
            hearing: 1.0,
            sight: 1.0,
            roam_to: None,
            roam_rest: 1.0 + position.x.abs() % 3.0,
            roam_turn: 0.0,
            roam_seed: seed,
            path: VecDeque::new(),
            path_goal: None,
            repath_timer: 0.0,
            may_route: true,
            routed: false,
            state_time: 0.0,
            since_seen: 0.0,
            kind: Archetype::Walker,
            hurry: false,
            scream: Scream::default(),
            swelling: None,
            chase_role,
            flank_sign,
            lane_bias: (r_lane * 2.0 - 1.0),
            slot_angle: r_slot * std::f32::consts::TAU,
            sway_phase: r_phase * std::f32::consts::TAU,
            sway_freq: 1.25 + r_freq * 1.05,
            chase_time: 0.0,
            steer_bias: Vec2::new(0.0, 0.0),
            flow_hint: None,
            perceived_player: None,
            perceived_vel: Vec2::new(0.0, 0.0),
            react_timer: 0.0,
            react_interval: reaction_interval_for(Archetype::Walker, r_react),
        }
    }

    /// The zombie that `variant` rolled: its kind, build, senses and health.
    pub fn of(variant: &Variant, position: Vec2, yaw: f32) -> Self {
        let kind = variant.archetype;
        let mut zombie = Self::new(position, yaw)
            .with_build(variant.mass, variant.speed, variant.scale)
            .with_senses(kind.hearing(), kind.sight());
        zombie.kind = kind;
        zombie.health = MAX_HEALTH * kind.toughness();
        let r_role = zombie.roam_roll();
        let r_react = zombie.roam_roll();
        zombie.chase_role = pick_chase_role(kind, r_role);
        zombie.flank_sign = match zombie.chase_role {
            ChaseRole::FlankLeft => -1.0,
            ChaseRole::FlankRight => 1.0,
            _ => zombie.flank_sign,
        };
        zombie.react_interval = reaction_interval_for(kind, r_react);
        zombie
    }

    /// Persistent left (`-1.0`) or right (`+1.0`) overtake/flank preference.
    pub fn flank_sign(&self) -> f32 {
        self.flank_sign
    }

    /// This zombie's tactical chase role.
    pub fn chase_role(&self) -> ChaseRole {
        self.chase_role
    }

    /// Feeds the per-tick soft crowd steering vector (separation + overtake side-step).
    pub fn set_crowd_steering(&mut self, steer: Vec2) {
        self.steer_bias = steer;
    }

    /// Feeds the per-tick O(1) FlowField steering direction toward the player.
    pub fn set_flow_hint(&mut self, dir: Option<Vec2>) {
        self.flow_hint = dir;
    }

    /// What kind it is.
    pub fn kind(&self) -> Archetype {
        self.kind
    }

    /// How near the player must be for it to attack, in metres.
    pub fn attack_range(&self, config: &ZombieConfig) -> f32 {
        config.attack_range * self.kind.reach() * self.limbs.reach_scale()
    }

    /// Which limbs have been shot off.
    pub fn limbs(&self) -> &Limbs {
        &self.limbs
    }

    /// Current angular hit spring offsets.
    pub fn hit_springs(&self) -> &HitSprings {
        &self.hit_springs
    }

    /// The screamer's scream.
    pub fn scream(&self) -> &Scream {
        &self.scream
    }

    /// How far a killed bloater has swollen, from 0 to 1. At 1 it bursts: the body goes and
    /// everything near it takes [`Zombie::feel_blast`].
    pub fn swell(&self) -> f32 {
        self.swelling.map_or(0.0, |t| (t / SWELL_SECONDS).min(1.0))
    }

    /// Whether the bloater has swollen as far as it goes.
    pub fn has_burst(&self) -> bool {
        self.swelling.is_some_and(|t| t >= SWELL_SECONDS)
    }

    /// A screamer calls from `at`. Every zombie within [`SCREAM_RANGE`] that is not already after
    /// the player hurries there, walls or not. Returns whether this one does.
    pub fn answer_scream(&mut self, at: Vec2) -> bool {
        if self.dead
            || self.position.distance(at) > SCREAM_RANGE
            || matches!(self.state, ZombieState::Chase | ZombieState::Attack)
        {
            return false;
        }
        self.last_known = Some(at);
        self.awareness = self.awareness.max(INVESTIGATE);
        // One on the floor goes when it is up (`lie_on_floor`).
        self.confused = if self.is_down() { CONFUSED_SECONDS } else { 0.0 };
        if !self.is_down() {
            self.enter(ZombieState::Investigate);
        }
        self.hurry = true;
        true
    }

    /// Places the zombie explicitly at foot height `feet` (for upper floors or stairs).
    #[must_use]
    pub fn at_height(mut self, feet: f32) -> Self {
        self.feet = feet;
        self.home_feet = feet;
        self.feet_ready = true;
        self
    }

    /// The same zombie with its own weight, speed and size.
    #[must_use]
    pub fn with_build(mut self, mass: f32, speed_scale: f32, size: f32) -> Self {
        self.mass = mass;
        self.speed_scale = speed_scale;
        self.size = size;
        self
    }

    /// The same zombie with its own hearing and sight, as multiples of an ordinary zombie's.
    #[must_use]
    pub fn with_senses(mut self, hearing: f32, sight: f32) -> Self {
        self.hearing = hearing.max(0.0);
        self.sight = sight.max(0.0);
        self
    }

    /// The collision radius for this zombie.
    pub fn radius(&self, config: &ZombieConfig) -> f32 {
        config.radius * self.size
    }

    /// Says whether the next [`Zombie::think`] may plan a route. Planning is the dear part of
    /// thinking, and a shot makes a whole crowd want one at once; a zombie that has to wait
    /// follows the route it has and plans as soon as it is let.
    pub fn allow_route(&mut self, allowed: bool) {
        self.may_route = allowed;
        self.routed = false;
    }

    /// Whether the last [`Zombie::think`] planned a route.
    pub fn routed(&self) -> bool {
        self.routed
    }

    /// Whether the zombie is confused: it was shot, or is following one that was.
    pub fn is_confused(&self) -> bool {
        self.confused > 0.0
    }

    /// Sets off toward the direction a shot came from, without knowing exactly where the
    /// shooter is: it walks at most [`SHOT_WALK`] metres that way and then looks about.
    fn get_confused(&mut self, origin: Vec2) {
        let target = if self.position.distance(origin) > SHOT_WALK {
            self.position + (origin - self.position).normalized_or_zero() * SHOT_WALK
        } else {
            origin
        };
        self.last_known = Some(target);
        self.awareness = self.awareness.max(INVESTIGATE);
        self.confused = CONFUSED_SECONDS;
        if !self.is_down() && self.state != ZombieState::Investigate {
            self.enter(ZombieState::Investigate);
        }
    }

    /// Follows another zombie that was shot: walks to where it is now, then looks about near it.
    /// Call every tick while following. A zombie that is already after the player ignores it.
    pub fn follow(&mut self, leader: Vec2) {
        if self.dead || matches!(self.state, ZombieState::Chase | ZombieState::Attack) {
            return;
        }
        self.confused = self.confused.max(FOLLOW_CONFUSED);
        self.awareness = self.awareness.max(INVESTIGATE);
        self.last_known = Some(leader);
        if self.is_down() {
            return;
        }
        let far = self.position.distance(leader) > FOLLOW_GAP + 1.0;
        match self.state {
            ZombieState::Idle | ZombieState::Suspicious => self.enter(ZombieState::Investigate),
            ZombieState::Search if far => self.enter(ZombieState::Investigate),
            _ => {}
        }
    }

    /// A muzzle flash at `flash` on the ground.
    pub fn see_muzzle_flash(&mut self, flash: Vec2, config: &ZombieConfig, arena: &Arena) -> bool {
        self.see_muzzle_flash_at(flash, arena.floor_at(flash), config, arena)
    }

    /// A muzzle flash at `flash` (standing at `flash_feet`). A confused zombie that sees it
    /// within [`FLASH_RANGE`] knows where the shooter is and gives chase. Returns whether it did.
    pub fn see_muzzle_flash_at(
        &mut self,
        flash: Vec2,
        flash_feet: f32,
        config: &ZombieConfig,
        arena: &Arena,
    ) -> bool {
        if self.dead
            || self.confused <= 0.0
            || self.is_down()
            || self.is_reeling()
            || matches!(self.state, ZombieState::Chase | ZombieState::Attack)
        {
            return false;
        }
        let senses = Senses {
            sight_range: FLASH_RANGE,
            fov_half_angle: config.fov_half_angle,
        };
        let eye_feet = if self.feet_ready { self.feet } else { arena.floor_at(self.position) };
        if !can_see_at(&senses, self.position, eye_feet, self.yaw, flash, flash_feet, arena) {
            return false;
        }
        self.last_known = Some(flash);
        self.last_known_feet = flash_feet;
        self.awareness = ALERT;
        self.confused = 0.0;
        self.since_seen = 0.0;
        self.enter(ZombieState::Chase);
        true
    }

    /// A thrown thing landed at `noise`. A zombie that is not after the player, not confused
    /// and not down, and that can hear it, drops what it is doing and goes to the spot.
    /// Returns whether it did.
    pub fn lure(&mut self, noise: &Noise, config: &ZombieConfig, arena: &Arena) -> bool {
        if self.dead
            || self.confused > 0.0
            || self.is_down()
            || self.is_reeling()
            || matches!(self.state, ZombieState::Chase | ZombieState::Attack)
        {
            return false;
        }
        let heard = Noise {
            position: noise.position,
            radius: noise.radius * self.hearing,
        };
        let listener_feet = if self.feet_ready { self.feet } else { arena.floor_at(self.position) };
        if heard_strength_at(&heard, arena.floor_at(noise.position), self.position, listener_feet, arena, config.wall_hearing_factor) <= 0.0 {
            return false;
        }
        self.last_known = Some(noise.position);
        self.awareness = self.awareness.max(INVESTIGATE);
        self.enter(ZombieState::Investigate);
        true
    }

    /// Seconds spent in the current state.
    pub fn state_time(&self) -> f32 {
        self.state_time
    }

    /// The last place the zombie saw or heard something worth following.
    pub fn last_known(&self) -> Option<Vec2> {
        self.last_known
    }

    /// Runs the brain for `dt` seconds, assuming the player stands on the ground.
    pub fn think(
        &mut self,
        stimuli: Stimuli<'_>,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        self.think_at(stimuli, arena.floor_at(stimuli.player), config, arena, nav, dt);
    }

    /// Runs the brain for `dt` seconds with the player standing at `player_feet`.
    pub fn think_at(
        &mut self,
        stimuli: Stimuli<'_>,
        player_feet: f32,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        if !self.feet_ready {
            self.feet = arena.floor_at(self.position);
            self.home_feet = self.feet;
            self.last_known_feet = self.feet;
            self.feet_ready = true;
        }
        self.tick_hits(dt);
        self.hit_springs.tick(dt);
        if !self.dead && self.limbs.tick_bleed(dt) {
            self.dead = true;
            self.health = 0.0;
        }
        self.confused = (self.confused - dt).max(0.0);
        self.scream.tick(dt);
        if let Some(swollen) = &mut self.swelling {
            *swollen += dt;
            self.lie_on_floor(config, arena, dt);
            self.velocity = Vec2::new(0.0, 0.0);
            return;
        }
        if self.is_down() {
            self.lie_on_floor(config, arena, dt);
            self.velocity = Vec2::new(0.0, 0.0);
            return;
        }
        let (before, yaw_before) = (self.position, self.yaw);
        if self.is_reeling() {
            self.stumble_on(config, arena, dt);
            self.settle_feet(arena, self.radius(config), dt);
            self.velocity = (self.position - before) * (1.0 / dt.max(1e-4));
            return;
        }
        let sees = can_see_at(
            &Senses {
                sight_range: config.sight_range * self.sight,
                fov_half_angle: config.fov_half_angle * self.sight.max(0.6),
            },
            self.position,
            self.feet,
            self.yaw,
            stimuli.player,
            player_feet,
            arena,
        );
        let loudest = self.listen(stimuli.noises, config, arena);

        if sees {
            let dy = player_feet - self.feet;
            let dist = (self.position.distance(stimuli.player).powi(2) + dy * dy).sqrt();
            let closeness = 2.0 - dist / config.sight_range;
            self.awareness += config.sight_gain * closeness * dt;
            self.last_known = Some(stimuli.player);
            self.last_known_feet = player_feet;
            self.since_seen = 0.0;
        } else {
            self.since_seen += dt;
            // A confused zombie keeps to its own lead; a shot does not drag it to the shooter.
            if let Some(position) = loudest.filter(|_| self.confused <= 0.0) {
                self.last_known = Some(position);
                self.last_known_feet = arena.floor_at(position);
            }
        }
        if !sees && loudest.is_none() {
            self.awareness -= self.decay_rate(config) * dt;
        }
        self.awareness = self.awareness.clamp(0.0, ALERT);
        self.state_time += dt;

        if sees
            && self.awareness >= ALERT
            && !matches!(self.state, ZombieState::Chase | ZombieState::Attack)
        {
            self.enter(ZombieState::Chase);
        }
        if self.kind == Archetype::Screamer {
            if sees && self.state == ZombieState::Chase {
                self.scream.begin();
            }
            if self.scream.is_on() {
                // Rooted to the spot until it is out of breath.
                self.face(self.last_known.unwrap_or(stimuli.player), config, dt);
                self.velocity = Vec2::new(0.0, 0.0);
                return;
            }
        }
        match self.state {
            ZombieState::Idle => self.idle(config, arena, nav, dt),
            ZombieState::Suspicious => self.suspicious(config, dt),
            ZombieState::Investigate => self.investigate(config, arena, nav, dt),
            ZombieState::Chase => self.chase(stimuli.player, player_feet, sees, config, arena, nav, dt),
            ZombieState::Search => self.search(config, dt),
            ZombieState::Attack => self.attack(stimuli.player, player_feet, sees, config, arena, dt),
        }
        if self.kind == Archetype::Crawler {
            self.drag_round(before, yaw_before, config, arena, dt);
        }
        self.settle_feet(arena, self.radius(config), dt);
        self.velocity = (self.position - before) * (1.0 / dt.max(1e-4));
    }

    fn body_height(&self) -> f32 {
        match self.kind {
            Archetype::Crawler => 0.6,
            Archetype::Spider => 0.95 * self.size,
            _ => 1.85 * self.size,
        }
    }

    fn settle_feet(&mut self, arena: &Arena, radius: f32, dt: f32) {
        let floor = arena.top_under_circle(self.position, radius * 0.5, self.feet);
        if floor >= self.feet - 0.05 && floor <= self.feet + crate::arena::STEP_UP + 0.05 {
            self.feet = floor;
        } else if floor > self.feet {
            self.feet = floor;
        } else {
            self.feet = (self.feet - 9.8 * dt).max(floor);
        }
    }

    /// Keeps a crawler's turn to what its arms can do; crawlers can pivot in place.
    fn drag_round(&mut self, _before: Vec2, yaw_before: f32, _config: &ZombieConfig, _arena: &Arena, dt: f32) {
        let most = CRAWL_TURN * dt;
        let turn = wrap_angle(self.yaw - yaw_before).clamp(-most, most);
        self.yaw = wrap_angle(yaw_before + turn);
    }

    /// Adds the awareness from every audible noise. Returns the position of the loudest one.
    fn listen(&mut self, noises: &[Noise], config: &ZombieConfig, arena: &Arena) -> Option<Vec2> {
        let mut loudest: Option<(f32, Vec2)> = None;
        for noise in noises {
            let heard = Noise {
                position: noise.position,
                radius: noise.radius * self.hearing,
            };
            let strength = heard_strength_at(&heard, arena.floor_at(noise.position), self.position, self.feet, arena, config.wall_hearing_factor);
            if strength <= 0.0 {
                continue;
            }
            self.awareness += config.hearing_gain * strength;
            if loudest.is_none_or(|(best, _)| strength > best) {
                loudest = Some((strength, noise.position));
            }
        }
        loudest.map(|(_, position)| position)
    }

    /// Awareness fades only while the zombie is not busy with a lead.
    fn decay_rate(&self, config: &ZombieConfig) -> f32 {
        match self.state {
            ZombieState::Idle | ZombieState::Suspicious => config.awareness_decay,
            ZombieState::Search => config.awareness_decay * 0.8,
            ZombieState::Investigate | ZombieState::Chase | ZombieState::Attack => 0.0,
        }
    }

    fn enter(&mut self, state: ZombieState) {
        self.state = state;
        self.state_time = 0.0;
        self.hurry = false;
        self.path.clear();
        self.path_goal = None;
        self.repath_timer = 0.0;
        self.roam_to = None;
        if state == ZombieState::Idle {
            // Stand a moment before the first walk, so a crowd does not set off together.
            self.roam_rest = 1.0 + self.roam_roll() * 3.0;
            self.roam_turn = 0.0;
        }
        if state == ZombieState::Search {
            self.awareness = self.awareness.min(SEARCH_START_AWARENESS);
        }
    }

    /// A number from 0 up to 1, from the zombie's own xorshift.
    fn roam_roll(&mut self) -> f32 {
        let mut x = self.roam_seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.roam_seed = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Stands about, now and then looking around and shuffling to a spot near home.
    ///
    /// Idle zombies are not statues: a short walk to a nearby spot, a long pause
    /// with a slow look around, then another walk, always staying near home.
    fn idle(&mut self, config: &ZombieConfig, arena: &Arena, nav: &NavGrid, dt: f32) {
        if self.awareness >= SUSPICIOUS {
            self.enter(ZombieState::Suspicious);
            return;
        }
        if config.roam_speed <= 0.0 {
            return;
        }
        if let Some(target) = self.roam_to {
            self.walk_to(target, self.home_feet, config.roam_speed, config, arena, nav, dt);
            if self.arrived_at(target) || self.state_time > ROAM_GIVE_UP {
                self.stop_roaming(config);
            }
            return;
        }
        self.roam_rest -= dt;
        if self.roam_rest > ROAM_LOOK_SECONDS {
            self.yaw = wrap_angle(self.yaw + self.roam_turn * dt);
        }
        if self.roam_rest <= 0.0 {
            let angle = self.roam_roll() * std::f32::consts::TAU;
            let reach = ROAM_MIN_DISTANCE
                + self.roam_roll() * (config.roam_radius - ROAM_MIN_DISTANCE).max(0.0);
            let target = self.home + Vec2::new(angle.cos(), angle.sin()) * reach;
            self.roam_to = Some(target);
            self.state_time = 0.0;
            self.path.clear();
            self.path_goal = None;
        }
    }

    /// Ends a walk: a fresh pause, and about two times in three a slow look to one side.
    fn stop_roaming(&mut self, config: &ZombieConfig) {
        let (short, long) = config.roam_pause;
        self.roam_to = None;
        self.roam_rest = short + self.roam_roll() * (long - short).max(0.0);
        self.roam_turn = if self.roam_roll() < 0.66 {
            (self.roam_roll() - 0.5) * 1.0
        } else {
            0.0
        };
        self.path.clear();
        self.path_goal = None;
    }

    fn suspicious(&mut self, config: &ZombieConfig, dt: f32) {
        if let Some(target) = self.last_known {
            self.face(target, config, dt);
        }
        if self.awareness >= INVESTIGATE {
            self.enter(ZombieState::Investigate);
        } else if self.awareness < 0.05 {
            self.enter(ZombieState::Idle);
        }
    }

    fn investigate(&mut self, config: &ZombieConfig, arena: &Arena, nav: &NavGrid, dt: f32) {
        let Some(target) = self.last_known else {
            self.enter(ZombieState::Idle);
            return;
        };
        let speed = if self.hurry { config.chase_speed } else { config.walk_speed };
        self.walk_to(target, self.last_known_feet, speed, config, arena, nav, dt);
        if self.arrived_at(target) {
            self.enter(ZombieState::Search);
        }
    }

    fn chase(
        &mut self,
        player: Vec2,
        player_feet: f32,
        sees: bool,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        let Some(raw_target) = self.last_known else {
            self.enter(ZombieState::Idle);
            return;
        };
        self.chase_time += dt;
        let target_feet = if sees { player_feet } else { self.last_known_feet };
        if sees
            && (self.feet - player_feet).abs() < 1.5
            && self.position.distance(player) <= self.attack_range(config)
        {
            self.enter(ZombieState::Attack);
            return;
        }
        // Staggered reaction lag & player velocity estimation so a mob fans out organically
        // when the player jukes sharply instead of pivoting in lockstep.
        self.react_timer -= dt;
        let close_to_player = self.position.distance(raw_target) < 3.5;
        if self.perceived_player.is_none() || close_to_player || self.react_timer <= 0.0 {
            let elapsed = (self.react_interval - self.react_timer).max(dt).max(1e-3);
            if let Some(prev) = self.perceived_player {
                let inst_vel = (raw_target - prev) * (1.0 / elapsed);
                // Smooth velocity estimate and cap to sprint speed to ignore teleports.
                self.perceived_vel =
                    (self.perceived_vel * 0.55 + inst_vel * 0.45).clamp_length_max(9.0);
            }
            self.perceived_player = Some(raw_target);
            self.react_timer = self.react_interval;
        }
        let target = self.perceived_player.unwrap_or(raw_target);

        let depth = if self.limbs.crawls() {
            crate::nav::CRAWL_DEPTH
        } else {
            self.kind.max_water_depth()
        };
        let tactical = self.tactical_chase_goal(target, target_feet, sees, depth, arena, nav);

        // Organic speed surges + short-range adrenaline lunge so a pack stretches & compresses.
        let dist = self.position.distance(raw_target);
        let surge = 1.0 + 0.11 * (self.chase_time * 1.15 + self.sway_phase).sin();
        let lunge = if sees && dist > 1.5 && dist < 4.5 {
            1.14
        } else {
            1.0
        };
        // Leapers bound forward in periodic bursts when closing from mid-range.
        let bound = if self.kind == Archetype::Leaper && sees && (4.0..=11.0).contains(&dist) {
            if (self.chase_time * 1.4 + self.sway_phase).sin() > 0.25 {
                1.45
            } else {
                0.88
            }
        } else {
            1.0
        };
        let chase_speed = config.chase_speed * surge * lunge * bound;

        self.walk_to_inner(tactical, target_feet, chase_speed, true, config, arena, nav, dt);
        if !sees && (self.arrived_at(raw_target) || self.since_seen > LOSE_TRAIL_AFTER) {
            self.enter(ZombieState::Search);
        }
    }

    /// Computes a per-zombie tactical chase goal (encirclement slot, flank arc, velocity-lead
    /// intercept, or Spitter mid-range strafe) validated against walkable ground.
    fn tactical_chase_goal(
        &self,
        target: Vec2,
        target_feet: f32,
        sees: bool,
        depth: f32,
        arena: &Arena,
        nav: &NavGrid,
    ) -> Vec2 {
        let to_target = target - self.position;
        let dist = to_target.length();
        // Inside close melee range or when on a different floor, converge directly on the target.
        if dist < 2.2 || (self.feet - target_feet).abs() > 1.0 {
            return target;
        }
        let dir = to_target * (1.0 / dist);
        let perp = Vec2::new(-dir.y, dir.x);

        let candidate = if self.kind == Archetype::Spitter && sees && dist > 6.5 && dist < 12.0 {
            // Spitters strafe laterally at mid-range instead of marching straight into melee.
            self.position + perp * (self.flank_sign * 3.0) + dir * 0.8
        } else {
            match self.chase_role {
                ChaseRole::Direct => {
                    // Aim for a personal slot on a 0.9 m ring around the player, fading in close.
                    let blend = ((dist - 2.2) / 3.0).clamp(0.0, 1.0);
                    let slot = Vec2::new(self.slot_angle.cos(), self.slot_angle.sin()) * (0.9 * blend);
                    target + slot
                }
                ChaseRole::FlankLeft | ChaseRole::FlankRight => {
                    // Arc wide laterally when > 3 m away, then curve smoothly inward to surround.
                    let sign = if self.chase_role == ChaseRole::FlankLeft { -1.0 } else { 1.0 };
                    let arc = ((dist - 2.5) * 0.45).clamp(0.0, 4.6);
                    target + perp * (sign * arc)
                }
                ChaseRole::Intercept => {
                    // Lead the player's velocity to cut off escape routes.
                    let lead_s = (dist / 7.5).clamp(0.2, 0.95);
                    let lead = self.perceived_vel * lead_s;
                    if lead.dot(lead) > 0.25 {
                        target + lead.clamp_length_max(4.5)
                    } else {
                        // Player is standing still: fall back to a light side-flank slot.
                        let arc = ((dist - 2.4) * 0.24).clamp(0.0, 2.5);
                        target + perp * (self.flank_sign * arc)
                    }
                }
            }
        };

        // Only commit to the tactical offset if it sits on walkable ground and is reachable.
        if nav.line_walkable(target, candidate, depth)
            && arena.water_depth(candidate, arena.floor_at(candidate)) <= depth
        {
            candidate
        } else {
            target
        }
    }

    fn search(&mut self, config: &ZombieConfig, dt: f32) {
        // Sweep left/right while checking around the last known spot.
        let sweep = if (self.state_time / 2.0) as u32 % 2 == 0 {
            1.0
        } else {
            -1.0
        };
        self.yaw = wrap_angle(self.yaw + sweep * 0.9 * dt);
        if self.awareness >= INVESTIGATE {
            self.enter(ZombieState::Investigate);
        } else if self.state_time >= config.search_time {
            self.awareness = 0.0;
            self.last_known = None;
            self.enter(ZombieState::Idle);
        }
    }

    fn attack(&mut self, player: Vec2, player_feet: f32, sees: bool, config: &ZombieConfig, arena: &Arena, dt: f32) {
        self.face(player, config, dt);
        let gap = self.position.distance(player);
        if !sees || (self.feet - player_feet).abs() >= 1.5 || gap > self.attack_range(config) + 0.5 {
            self.enter(ZombieState::Chase);
            return;
        }
        // It steps into its blow: from where it starts to swing, many would fall short.
        let short = gap - step_in_to(self.size);
        if short > 0.0 {
            let most = config.chase_speed * self.speed_scale * self.mobility() * dt;
            let step = (player - self.position).clamp_length_max(short.min(most));
            let to = arena.resolve_circle_between(self.position + step, self.radius(config), self.feet, self.feet + self.body_height());
            // Not after a swimmer: its routes keep it out of deep water, so this must too.
            let to_floor = arena.top_under(to, self.feet);
            if arena.water_depth(to, to_floor) <= self.kind.max_water_depth() {
                self.position = to;
            }
        }
    }

    fn face(&mut self, target: Vec2, config: &ZombieConfig, dt: f32) {
        if self.position.distance(target) > 0.01 {
            self.yaw = approach_angle(
                self.yaw,
                yaw_toward(self.position, target),
                config.turn_rate * dt,
            );
        }
    }

    fn arrived_at(&self, target: Vec2) -> bool {
        let route_finished = self.path_goal.is_some() && self.path.is_empty();
        route_finished || self.position.distance(target) <= ARRIVE_RADIUS
    }

    /// Follows a 3D route to `(target, target_feet)`, replanning on a timer or when the goal moves.
    #[allow(clippy::too_many_arguments)]
    fn walk_to(
        &mut self,
        target: Vec2,
        target_feet: f32,
        speed: f32,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        self.walk_to_inner(target, target_feet, speed, false, config, arena, nav, dt);
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_to_inner(
        &mut self,
        target: Vec2,
        target_feet: f32,
        speed: f32,
        chasing: bool,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        let depth = if self.limbs.crawls() {
            crate::nav::CRAWL_DEPTH
        } else {
            self.kind.max_water_depth()
        };
        let direct_line =
            nav.line_walkable_3d(self.position, self.feet, target, target_feet, depth, arena);
        let on_ground = (self.feet - arena.floor_at(self.position)).abs() < 0.8
            && (target_feet - arena.floor_at(target)).abs() < 0.8;

        // Determine base desired direction:
        // 1. Direct walkable line -> head straight at target (tactical goal).
        // 2. Chasing on ground with an O(1) FlowField vector & not stuck -> follow flow field!
        // 3. Otherwise -> congestion-aware, lane-jittered 3D A* path.
        let (base_dir, max_step_dist) = if direct_line {
            self.path.clear();
            self.path_goal = None;
            let to = target - self.position;
            let d = to.length();
            if d < 1e-4 {
                return;
            }
            (to * (1.0 / d), d)
        } else if chasing && on_ground && self.stuck_time < 0.6 {
            if let Some(flow_dir) = self.flow_hint.filter(|v| v.dot(*v) > 0.25) {
                self.path.clear();
                self.path_goal = None;
                (flow_dir.normalized_or_zero(), f32::INFINITY)
            } else {
                let Some(w) = self.follow_astar_path(target, target_feet, depth, config, arena, nav, dt) else {
                    return;
                };
                let to = w - self.position;
                let d = to.length();
                if d < 1e-4 {
                    return;
                }
                (to * (1.0 / d), d)
            }
        } else {
            let Some(w) = self.follow_astar_path(target, target_feet, depth, config, arena, nav, dt) else {
                return;
            };
            let to = w - self.position;
            let d = to.length();
            if d < 1e-4 {
                return;
            }
            (to * (1.0 / d), d)
        };

        // Blend base path/flow direction with soft crowd steering (separation + overtake)
        // and gentle sinusoidal chase sway, only when the steered probe stays on walkable ground.
        let mut desired = base_dir;
        if self.steer_bias.dot(self.steer_bias) > 1e-4 {
            let steered = (base_dir + self.steer_bias * 0.72).normalized_or_zero();
            let probe = self.position + steered * 0.65;
            if nav.line_walkable(self.position, probe, depth) {
                desired = steered;
            }
        }
        if chasing {
            let dist_to_target = self.position.distance(target);
            if dist_to_target > 3.2 {
                let sway_scale = ((dist_to_target - 3.2) / 5.0).clamp(0.0, 1.0);
                let sway_amp = match self.kind {
                    Archetype::Walker | Archetype::Limper => 0.20,
                    Archetype::Sprinter
                    | Archetype::Stalker
                    | Archetype::Spider
                    | Archetype::Leaper => 0.12,
                    Archetype::Knuckle
                    | Archetype::Juggernaut
                    | Archetype::Cinder
                    | Archetype::Maw => 0.10,
                    _ => 0.10,
                };
                let sway = (self.chase_time * self.sway_freq + self.sway_phase).sin()
                    * sway_amp
                    * sway_scale;
                let perp = Vec2::new(-desired.y, desired.x);
                let swayed = (desired + perp * sway).normalized_or_zero();
                let probe = self.position + swayed * 0.65;
                if nav.line_walkable(self.position, probe, depth) {
                    desired = swayed;
                }
            }
        }

        let wanted_yaw = (-desired.x).atan2(-desired.y);
        self.yaw = approach_angle(self.yaw, wanted_yaw, config.turn_rate * dt);
        let turn_err = wrap_angle(wanted_yaw - self.yaw).abs();
        if turn_err > MAX_WALK_TURN_ERROR {
            return;
        }
        // Move strictly along the facing direction and slow down in sharp turns (no moonwalking).
        let align = turn_err.cos().max(0.0).powi(2);
        let dist = (speed * self.speed_scale * self.mobility() * align * dt).min(max_step_dist);
        let step = forward(self.yaw) * dist;
        let before = self.position;
        self.position = arena.resolve_circle_between(
            self.position + step,
            self.radius(config),
            self.feet,
            self.feet + self.body_height(),
        );
        // Stuck recovery: if barely moving for 1.5 s while trying to walk, force a fresh route.
        if self.position.distance(self.stuck_pos) < 0.15 && dist > 1e-4 {
            self.stuck_time += dt;
            if self.stuck_time >= 1.5 {
                self.path.clear();
                self.repath_timer = 0.0;
                self.stuck_time = 0.0;
                self.stuck_pos = self.position;
            }
        } else if self.position.distance(before) > 0.002 {
            self.stuck_pos = self.position;
            self.stuck_time = 0.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn follow_astar_path(
        &mut self,
        target: Vec2,
        target_feet: f32,
        depth: f32,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) -> Option<Vec2> {
        self.repath_timer -= dt;
        let goal_moved = self
            .path_goal
            .is_none_or(|goal| goal.distance(target) > REPATH_GOAL_DRIFT);
        if self.may_route && (self.repath_timer <= 0.0 || goal_moved) {
            self.routed = true;
            self.path = nav
                .find_path_3d_biased(
                    self.position,
                    self.feet,
                    target,
                    target_feet,
                    depth,
                    self.lane_bias,
                    arena,
                )
                .unwrap_or_default()
                .into();
            self.path_goal = Some(target);
            // Stagger repath intervals per zombie so a mob never replans in lockstep.
            self.repath_timer = config.repath_interval * (0.75 + 0.5 * self.roam_roll());
        }
        while self
            .path
            .front()
            .is_some_and(|&(w, wy)| self.position.distance(w) < WAYPOINT_RADIUS && (self.feet - wy).abs() < 0.7)
        {
            self.path.pop_front();
        }
        self.path.front().map(|&(w, _)| w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zombie_told_to_wait_plans_its_route_as_soon_as_it_may() {
        let arena = Arena::test_room();
        let nav = NavGrid::build(&arena, 0.5, 0.45);
        let config = ZombieConfig::default();
        let mut zombie = Zombie::new(Vec2::new(0.0, 5.0), 0.0);
        let noise = [Noise { position: Vec2::new(0.0, -5.0), radius: 120.0 }];
        let loud = Stimuli { player: Vec2::new(-19.0, -19.0), noises: &noise };
        let quiet = Stimuli { noises: &[], ..loud };
        zombie.allow_route(false);
        zombie.think(loud, &config, &arena, &nav, 0.1);
        zombie.think(loud, &config, &arena, &nav, 0.1);
        for _ in 0..10 {
            zombie.think(quiet, &config, &arena, &nav, 0.1);
        }
        assert_eq!(zombie.state, ZombieState::Investigate);
        assert!(!zombie.routed());
        assert_eq!(zombie.position, Vec2::new(0.0, 5.0), "no route yet");
        zombie.allow_route(true);
        for _ in 0..20 {
            zombie.think(quiet, &config, &arena, &nav, 0.1);
        }
        assert!(zombie.routed());
        assert!(zombie.position.x > 0.3, "on its way");
    }
}
