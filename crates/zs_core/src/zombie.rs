//! The zombie brain: awareness, states and walking toward a goal.

use std::collections::VecDeque;

use crate::arena::Arena;
use crate::attack::step_in_to;
use crate::hit::{Hit, HitReport, MAX_REACTIONS, Reaction, STYLES, Zone, leg_limp};
use crate::math::{Vec2, approach_angle, forward, wrap_angle, yaw_toward};
use crate::movement::Noise;
use crate::nav::NavGrid;
use crate::perception::{ALERT, INVESTIGATE, SUSPICIOUS, Senses, can_see, heard_strength};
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
/// Seconds a falling zombie takes to reach the floor.
pub const FALL_SECONDS: f32 = 0.6;
/// Seconds a zombie takes to climb back to its feet.
pub const GET_UP_SECONDS: f32 = 1.4;
/// Shortest and longest time spent lying on the floor, in seconds.
const MIN_LIE_SECONDS: f32 = 1.2;
const MAX_LIE_SECONDS: f32 = 4.0;
/// Extra seconds on the floor for each m/s of the shove that felled it.
const LIE_PER_SHOVE: f32 = 0.8;
/// How far a shove carries a falling zombie, per m/s of shove.
const SHOVE_CARRY: f32 = 1.6;
/// How quickly a shove dies away, per second.
const SHOVE_FRICTION: f32 = 6.0;
/// Health of an average zombie: a pistol needs about six chest shots or three head shots.
pub const MAX_HEALTH: f32 = 200.0;
/// Stagger points a zombie sheds each second.
const STAGGER_DECAY: f32 = 2.0;
/// Most stagger points a zombie holds.
const STAGGER_CAP: f32 = 8.0;
/// Stagger at which a hit makes the zombie reel back.
pub const REEL_AT: f32 = 1.5;
/// Stagger at which a hit throws the zombie to the floor.
pub const KNOCKDOWN_AT: f32 = 4.0;
/// Seconds after which a zone forgets it was hit, for the repeat flinch.
const REPEAT_WINDOW: f32 = 1.5;
/// Share of its speed a zombie keeps with a fully crippled leg.
const CRIPPLED_SPEED: f32 = 0.4;
/// Nearest an idle zombie wanders to, in metres.
const ROAM_MIN_DISTANCE: f32 = 1.5;
/// Seconds an idle zombie keeps trying to reach a spot before it gives up and stands.
const ROAM_GIVE_UP: f32 = 14.0;
/// Seconds of a pause during which the zombie slowly turns on the spot, looking about.
const ROAM_LOOK_SECONDS: f32 = 2.0;

/// Fastest a crawler comes round, in radians per second, and the metres it has to drag itself for
/// each radian: it turns in an arc, never on the spot.
const CRAWL_TURN: f32 = 1.2;
const CRAWL_TURN_METRES: f32 = 0.3;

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
    /// Seconds left of being confused: shot, or following a zombie that was.
    confused: f32,
    /// The spot an idle zombie loiters around.
    home: Vec2,
    /// Where an idle zombie is heading, if it is walking.
    roam_to: Option<Vec2>,
    /// Seconds left standing before the next walk.
    roam_rest: f32,
    /// Turn rate while looking about, in radians per second.
    roam_turn: f32,
    roam_seed: u32,
    path: VecDeque<Vec2>,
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
}

impl Zombie {
    /// An idle, unaware zombie.
    pub fn new(position: Vec2, yaw: f32) -> Self {
        Self {
            position,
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
            zone_hits: [(0, 0.0); Zone::COUNT],
            reactions: Vec::new(),
            dead: false,
            down_time: None,
            lie_for: 0.0,
            shove: Vec2::new(0.0, 0.0),
            fall_dir: Vec2::new(0.0, 0.0),
            last_known: None,
            confused: 0.0,
            home: position,
            hearing: 1.0,
            sight: 1.0,
            roam_to: None,
            roam_rest: 1.0 + position.x.abs() % 3.0,
            roam_turn: 0.0,
            roam_seed: (position.x.to_bits() ^ position.y.to_bits().rotate_left(13)) | 1,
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
        zombie
    }

    /// What kind it is.
    pub fn kind(&self) -> Archetype {
        self.kind
    }

    /// How near the player must be for it to attack, in metres.
    pub fn attack_range(&self, config: &ZombieConfig) -> f32 {
        config.attack_range * self.kind.reach()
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

    /// A bloater bursts at `at`. Hurts and throws a zombie in reach that no wall shields, and
    /// sets off another bloater, which swells and bursts in its turn.
    pub fn feel_blast(&mut self, at: Vec2, arena: &Arena) -> HitReport {
        let damage = blast_zombie(self.position.distance(at));
        if damage <= 0.0 || !arena.sight_clear(at, self.position) {
            return HitReport::default();
        }
        let damage = if self.kind == Archetype::Bloater { MAX_HEALTH * 2.0 } else { damage };
        self.take_hit(Hit {
            zone: Zone::Chest,
            damage,
            impact: damage / 25.0,
            direction: (self.position - at).normalized_or_zero(),
            shooter: at,
        })
    }

    /// A round from a gun of `class` lands. Like [`Zombie::take_hit`], but armour has its say
    /// first; the second value is true when the armour stopped the round.
    pub fn take_shot(&mut self, mut hit: Hit, class: WeaponClass) -> (HitReport, bool) {
        let armour = armour(self.kind, hit.zone, class);
        if let Some(armour) = armour {
            hit.damage *= armour.damage;
            hit.impact *= armour.impact;
        }
        (self.take_hit(hit), armour.is_some_and(|a| a.stopped))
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

    /// Where the body is: up, going over, down or getting up.
    pub fn posture(&self) -> Posture {
        match self.down_time {
            None => Posture::Upright,
            Some(t) if t < FALL_SECONDS => Posture::Falling,
            Some(t) if t < FALL_SECONDS + self.lie_for => Posture::Down,
            Some(_) => Posture::GettingUp,
        }
    }

    /// How far through the current posture the body is, from 0 to 1.
    pub fn posture_progress(&self) -> f32 {
        let Some(t) = self.down_time else {
            return 0.0;
        };
        match self.posture() {
            Posture::Upright => 0.0,
            Posture::Falling => t / FALL_SECONDS,
            Posture::Down => (t - FALL_SECONDS) / self.lie_for.max(1e-3),
            Posture::GettingUp => ((t - FALL_SECONDS - self.lie_for) / GET_UP_SECONDS).min(1.0),
        }
    }

    /// True from the first moment of a fall until the zombie is standing again.
    pub fn is_down(&self) -> bool {
        self.down_time.is_some()
    }

    /// The direction of the hit that threw the zombie down, as a unit vector.
    ///
    /// Zero when it has never fallen. The body falls forward when this points
    /// the way it faces and backward when it points the other way.
    pub fn fall_direction(&self) -> Vec2 {
        self.fall_dir
    }

    /// How hard the hit that threw the zombie down was, in m/s (it fades as the body slides).
    pub fn shove_speed(&self) -> f32 {
        self.shove.length() / SHOVE_CARRY
    }

    /// The collision radius for this zombie.
    pub fn radius(&self, config: &ZombieConfig) -> f32 {
        config.radius * self.size
    }

    /// Throws the zombie to the floor.
    ///
    /// `direction` is where it is shoved and `speed` how hard, in m/s. A harder
    /// shove carries it further and keeps it down longer. Does nothing to a
    /// zombie that is already down.
    pub fn knock_down(&mut self, direction: Vec2, speed: f32) {
        self.scream.cut();
        if self.is_down() || self.swelling.is_some() {
            return;
        }
        if self.kind == Archetype::Crawler && !self.dead {
            // Already on the floor, with no legs to get up on: it is shoved along instead.
            self.reel = self.reel.max(0.4);
            self.stumble = direction.normalized_or_zero() * speed;
            return;
        }
        self.down_time = Some(0.0);
        self.lie_for =
            (MIN_LIE_SECONDS + speed * LIE_PER_SHOVE).clamp(MIN_LIE_SECONDS, MAX_LIE_SECONDS);
        self.fall_dir = direction.normalized_or_zero();
        self.shove = self.fall_dir * (speed * SHOVE_CARRY);
        self.velocity = Vec2::new(0.0, 0.0);
        self.path.clear();
        self.path_goal = None;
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

    /// Whether the zombie has died. A dead zombie never gets up.
    pub fn is_dead(&self) -> bool {
        self.dead
    }

    /// Whether a hit has the zombie stumbling back, unable to act.
    pub fn is_reeling(&self) -> bool {
        self.reel > 0.0
    }

    /// Stagger points built up by recent hits.
    pub fn stagger(&self) -> f32 {
        self.stagger
    }

    /// Damage each zone has taken, indexed by [`Zone::index`].
    pub fn wounds(&self) -> &[f32; Zone::COUNT] {
        &self.wounds
    }

    /// The flinches in progress.
    pub fn reactions(&self) -> &[Reaction] {
        &self.reactions
    }

    /// How much of its speed the zombie keeps, from 0.4 (a crippled leg) up to 1.
    pub fn mobility(&self) -> f32 {
        let worst = self.wounds[Zone::LegLeft.index()].max(self.wounds[Zone::LegRight.index()]);
        1.0 - (1.0 - CRIPPLED_SPEED) * leg_limp(worst)
    }

    /// A bullet lands on the zombie.
    ///
    /// Takes health by the zone's multiplier, builds stagger by the gun's impact (a heavy zombie
    /// shrugs more off), reels or floors the zombie once the stagger passes a threshold, plays a
    /// flinch over the animation, and turns the zombie toward the shooter. The last of its health
    /// leaves it dead on the floor.
    pub fn take_hit(&mut self, hit: Hit) -> HitReport {
        let mut report = HitReport::default();
        if self.dead {
            return report;
        }
        let zone = hit.zone;
        report.damage = (hit.damage * zone.damage_multiplier()).max(0.0);
        self.health -= report.damage;
        self.wounds[zone.index()] += report.damage;
        let standing = !self.is_down();
        if matches!(self.state, ZombieState::Chase | ZombieState::Attack) {
            self.last_known = Some(hit.shooter);
            self.awareness = ALERT;
        } else {
            self.get_confused(hit.shooter);
        }
        let push = hit.direction.normalized_or_zero();
        if self.health <= 0.0 {
            self.health = 0.0;
            self.dead = true;
            report.killed = true;
            self.reel = 0.0;
            self.reactions.clear();
            self.scream.cut();
            if self.kind == Archetype::Bloater {
                self.swelling = Some(0.0);
                self.enter(ZombieState::Idle);
            } else if standing {
                self.knock_down(push, (hit.impact * 0.5).clamp(0.6, 4.0));
                report.knocked_down = true;
            }
            return report;
        }
        if !standing {
            return report;
        }
        let (count, _) = self.zone_hits[zone.index()];
        self.zone_hits[zone.index()] = (count + 1, 0.0);
        let points = hit.impact * zone.stagger_multiplier() / self.mass.max(0.3);
        self.stagger = (self.stagger + points).min(STAGGER_CAP);
        if self.stagger >= KNOCKDOWN_AT && self.kind != Archetype::Crawler {
            self.stagger = 0.0;
            self.knock_down(push, (points * 0.7).clamp(0.6, 4.0));
            report.knocked_down = true;
            return report;
        }
        if self.stagger >= REEL_AT {
            self.reel = (0.3 + 0.12 * self.stagger).min(0.9);
            self.stumble = push * (0.6 + 0.4 * self.stagger);
            report.reeled = true;
            self.scream.cut();
        }
        if self.reactions.len() >= MAX_REACTIONS {
            self.reactions.remove(0);
        }
        let style = (self.roam_roll() * f32::from(STYLES)) as u8 % STYLES;
        let twist = self.roam_roll() * 2.0 - 1.0;
        self.reactions.push(Reaction {
            zone,
            direction: push,
            strength: (0.25 + 0.3 * points).min(2.0),
            age: 0.0,
            repeat: count,
            style,
            twist,
        });
        report
    }

    /// Lets the stagger drain, the reel run out and the flinches age.
    fn tick_hits(&mut self, dt: f32) {
        self.stagger = (self.stagger - STAGGER_DECAY * dt).max(0.0);
        self.reel = (self.reel - dt).max(0.0);
        for reaction in &mut self.reactions {
            reaction.age += dt;
        }
        self.reactions
            .retain(|reaction| reaction.age < crate::hit::REACTION_SECONDS);
        for (count, age) in &mut self.zone_hits {
            *age += dt;
            if *age > REPEAT_WINDOW {
                *count = 0;
            }
        }
    }

    /// Stumbles back while reeling.
    fn stumble_on(&mut self, config: &ZombieConfig, arena: &Arena, dt: f32) {
        let radius = self.radius(config);
        self.position = arena.resolve_circle(self.position + self.stumble * dt, radius);
        self.stumble = self.stumble * (1.0 - (SHOVE_FRICTION * dt).min(1.0));
    }

    /// Time passes while the zombie is on the floor.
    fn lie_on_floor(&mut self, config: &ZombieConfig, arena: &Arena, dt: f32) {
        let Some(t) = self.down_time else {
            return;
        };
        let radius = self.radius(config);
        self.position = arena.resolve_circle(self.position + self.shove * dt, radius);
        self.shove = self.shove * (1.0 - (SHOVE_FRICTION * dt).min(1.0));
        let t = t + dt;
        if self.dead {
            self.down_time = Some(t.min(FALL_SECONDS + self.lie_for - 1e-3));
        } else if t >= FALL_SECONDS + self.lie_for + GET_UP_SECONDS {
            self.down_time = None;
            self.shove = Vec2::new(0.0, 0.0);
            let called = self.hurry;
            // A zombie that knows where the player was goes after them; the rest wander off.
            let next = if self.confused > 0.0 {
                ZombieState::Investigate
            } else if self.last_known.is_some() {
                ZombieState::Chase
            } else {
                ZombieState::Idle
            };
            self.enter(next);
            self.hurry = called;
        } else {
            self.down_time = Some(t);
        }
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

    /// A muzzle flash at `flash`. A confused zombie that sees it within [`FLASH_RANGE`] knows
    /// where the shooter is and gives chase. Returns whether it did.
    pub fn see_muzzle_flash(&mut self, flash: Vec2, config: &ZombieConfig, arena: &Arena) -> bool {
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
        if !can_see(&senses, self.position, self.yaw, flash, arena) {
            return false;
        }
        self.last_known = Some(flash);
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
        if heard_strength(&heard, self.position, arena, config.wall_hearing_factor) <= 0.0 {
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

    /// Runs the brain for `dt` seconds.
    pub fn think(
        &mut self,
        stimuli: Stimuli<'_>,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        self.tick_hits(dt);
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
            self.velocity = (self.position - before) * (1.0 / dt.max(1e-4));
            return;
        }
        let sees = can_see(
            &Senses {
                sight_range: config.sight_range * self.sight,
                fov_half_angle: config.fov_half_angle * self.sight.max(0.6),
            },
            self.position,
            self.yaw,
            stimuli.player,
            arena,
        );
        let loudest = self.listen(stimuli.noises, config, arena);

        if sees {
            let closeness = 2.0 - self.position.distance(stimuli.player) / config.sight_range;
            self.awareness += config.sight_gain * closeness * dt;
            self.last_known = Some(stimuli.player);
            self.since_seen = 0.0;
        } else {
            self.since_seen += dt;
            // A confused zombie keeps to its own lead; a shot does not drag it to the shooter.
            if let Some(position) = loudest.filter(|_| self.confused <= 0.0) {
                self.last_known = Some(position);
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
            ZombieState::Chase => self.chase(stimuli.player, sees, config, arena, nav, dt),
            ZombieState::Search => self.search(config, dt),
            ZombieState::Attack => self.attack(stimuli.player, sees, config, arena, dt),
        }
        if self.kind == Archetype::Crawler {
            self.drag_round(before, yaw_before, config, arena, dt);
        }
        self.velocity = (self.position - before) * (1.0 / dt.max(1e-4));
    }

    /// Keeps a crawler's turn to what its arms can do: slow, and only while it drags itself along.
    fn drag_round(&mut self, before: Vec2, yaw_before: f32, config: &ZombieConfig, arena: &Arena, dt: f32) {
        let most = CRAWL_TURN * dt;
        let turn = wrap_angle(self.yaw - yaw_before).clamp(-most, most);
        self.yaw = wrap_angle(yaw_before + turn);
        let short = turn.abs() * CRAWL_TURN_METRES - self.position.distance(before);
        if short > 0.0 {
            let on = self.position + forward(self.yaw) * short;
            self.position = arena.resolve_circle(on, self.radius(config));
        }
    }

    /// Adds the awareness from every audible noise. Returns the position of the loudest one.
    fn listen(&mut self, noises: &[Noise], config: &ZombieConfig, arena: &Arena) -> Option<Vec2> {
        let mut loudest: Option<(f32, Vec2)> = None;
        for noise in noises {
            let heard = Noise {
                position: noise.position,
                radius: noise.radius * self.hearing,
            };
            let strength = heard_strength(&heard, self.position, arena, config.wall_hearing_factor);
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
            self.walk_to(target, config.roam_speed, config, arena, nav, dt);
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
        self.walk_to(target, speed, config, arena, nav, dt);
        if self.arrived_at(target) {
            self.enter(ZombieState::Search);
        }
    }

    fn chase(
        &mut self,
        player: Vec2,
        sees: bool,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        let Some(target) = self.last_known else {
            self.enter(ZombieState::Idle);
            return;
        };
        if sees && self.position.distance(player) <= self.attack_range(config) {
            self.enter(ZombieState::Attack);
            return;
        }
        self.walk_to(target, config.chase_speed, config, arena, nav, dt);
        if !sees && (self.arrived_at(target) || self.since_seen > LOSE_TRAIL_AFTER) {
            self.enter(ZombieState::Search);
        }
    }

    fn search(&mut self, config: &ZombieConfig, dt: f32) {
        // Sweep left for two seconds, then right, like looking around a corner.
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

    fn attack(&mut self, player: Vec2, sees: bool, config: &ZombieConfig, arena: &Arena, dt: f32) {
        self.face(player, config, dt);
        let gap = self.position.distance(player);
        if !sees || gap > self.attack_range(config) + 0.5 {
            self.enter(ZombieState::Chase);
            return;
        }
        // It steps into its blow: from where it starts to swing, many would fall short.
        let short = gap - step_in_to(self.size);
        if short > 0.0 {
            let most = config.chase_speed * self.speed_scale * self.mobility() * dt;
            let step = (player - self.position).clamp_length_max(short.min(most));
            let to = arena.resolve_circle(self.position + step, self.radius(config));
            // Not after a swimmer: its routes keep it out of deep water, so this must too.
            if arena.water_depth(to, arena.floor_at(to)) <= self.kind.max_water_depth() {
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

    /// Follows a route to `target`, replanning on a timer or when the goal moves.
    fn walk_to(
        &mut self,
        target: Vec2,
        speed: f32,
        config: &ZombieConfig,
        arena: &Arena,
        nav: &NavGrid,
        dt: f32,
    ) {
        self.repath_timer -= dt;
        let goal_moved = self
            .path_goal
            .is_none_or(|goal| goal.distance(target) > REPATH_GOAL_DRIFT);
        if self.may_route && (self.repath_timer <= 0.0 || goal_moved) {
            self.routed = true;
            self.path = nav
                .find_path_within(self.position, target, self.kind.max_water_depth())
                .unwrap_or_default()
                .into();
            self.path_goal = Some(target);
            self.repath_timer = config.repath_interval;
        }
        while self
            .path
            .front()
            .is_some_and(|&next| self.position.distance(next) < WAYPOINT_RADIUS)
        {
            self.path.pop_front();
        }
        let Some(&next) = self.path.front() else {
            return;
        };
        let wanted_yaw = yaw_toward(self.position, next);
        self.yaw = approach_angle(self.yaw, wanted_yaw, config.turn_rate * dt);
        if wrap_angle(wanted_yaw - self.yaw).abs() > MAX_WALK_TURN_ERROR {
            return;
        }
        let step = (next - self.position).clamp_length_max(speed * self.speed_scale * self.mobility() * dt);
        self.position = arena.resolve_circle(self.position + step, self.radius(config));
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
        let mut zombie = Zombie::new(Vec2::new(0.0, 15.0), 0.0);
        let noise = [Noise { position: Vec2::new(8.0, 15.0), radius: 60.0 }];
        let loud = Stimuli { player: Vec2::new(-19.0, -19.0), noises: &noise };
        let quiet = Stimuli { noises: &[], ..loud };
        zombie.allow_route(false);
        zombie.think(loud, &config, &arena, &nav, 0.1);
        for _ in 0..10 {
            zombie.think(quiet, &config, &arena, &nav, 0.1);
        }
        assert_eq!(zombie.state, ZombieState::Investigate);
        assert!(!zombie.routed());
        assert_eq!(zombie.position, Vec2::new(0.0, 15.0), "no route yet");
        zombie.allow_route(true);
        for _ in 0..20 {
            zombie.think(quiet, &config, &arena, &nav, 0.1);
        }
        assert!(zombie.routed());
        assert!(zombie.position.x > 0.3, "on its way");
    }
}
