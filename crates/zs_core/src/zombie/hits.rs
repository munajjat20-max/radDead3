//! What hits do to a zombie: wounds, stagger, falling over and getting up.

use super::*;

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

impl Zombie {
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

    /// A round from a gun of `class` lands on a specific [`BodyPart`].
    pub fn take_part_shot(&mut self, mut hit: Hit, part: BodyPart, class: WeaponClass) -> (HitReport, bool) {
        let armour = armour(self.kind, hit.zone, class);
        if let Some(armour) = armour {
            hit.damage *= armour.damage;
            hit.impact *= armour.impact;
        }
        (self.take_part_hit(hit, part), armour.is_some_and(|a| a.stopped))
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
        if (self.kind == Archetype::Crawler || self.limbs.crawls()) && !self.dead {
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

    /// How much of its speed the zombie keeps, from crippled legs or lost limbs.
    pub fn mobility(&self) -> f32 {
        let worst = self.wounds[Zone::LegLeft.index()].max(self.wounds[Zone::LegRight.index()]);
        (1.0 - (1.0 - CRIPPLED_SPEED) * leg_limp(worst)) * self.limbs.speed_scale()
    }

    /// A round from a gun of `class` lands. Delegates to [`Zombie::take_part_shot`].
    pub fn take_shot(&mut self, hit: Hit, class: WeaponClass) -> (HitReport, bool) {
        let part = match hit.zone {
            Zone::Head => BodyPart::Head,
            Zone::Chest => BodyPart::Chest,
            Zone::Belly => BodyPart::Stomach,
            Zone::ArmLeft => BodyPart::UpperArm(crate::hit::Limb::Left),
            Zone::ArmRight => BodyPart::UpperArm(crate::hit::Limb::Right),
            Zone::LegLeft => BodyPart::Thigh(crate::hit::Limb::Left),
            Zone::LegRight => BodyPart::Thigh(crate::hit::Limb::Right),
        };
        self.take_part_shot(hit, part, class)
    }

    /// A bullet lands on the zombie (maps `hit.zone` to a default [`BodyPart`]).
    pub fn take_hit(&mut self, hit: Hit) -> HitReport {
        let part = match hit.zone {
            Zone::Head => BodyPart::Head,
            Zone::Chest => BodyPart::Chest,
            Zone::Belly => BodyPart::Stomach,
            Zone::ArmLeft => BodyPart::UpperArm(crate::hit::Limb::Left),
            Zone::ArmRight => BodyPart::UpperArm(crate::hit::Limb::Right),
            Zone::LegLeft => BodyPart::Thigh(crate::hit::Limb::Left),
            Zone::LegRight => BodyPart::Thigh(crate::hit::Limb::Right),
        };
        self.take_part_hit(hit, part)
    }

    /// A bullet lands on a specific [`BodyPart`]: applies damage, directional hit spring,
    /// limb severing when damage passes the part's threshold, stagger, and death.
    pub fn take_part_hit(&mut self, hit: Hit, part: BodyPart) -> HitReport {
        let mut report = HitReport::default();
        if self.dead {
            return report;
        }
        let zone = hit.zone;
        report.damage = (hit.damage * zone.damage_multiplier()).max(0.0);
        self.health -= report.damage;
        self.wounds[zone.index()] += report.damage;
        self.part_damage[part.index()] += report.damage;
        let standing = !self.is_down();
        if matches!(self.state, ZombieState::Chase | ZombieState::Attack) {
            self.last_known = Some(hit.shooter);
            self.awareness = ALERT;
        } else {
            self.get_confused(hit.shooter);
        }
        let push = hit.direction.normalized_or_zero();
        self.hit_springs.impulse(part, self.yaw, push, (hit.impact * 0.4).clamp(0.2, 2.0));
        // Task 6: sever limb once part damage (or leg-zone damage across thigh/shin) reaches threshold.
        if let Some(limit) = crate::dismember::threshold(part) {
            let leg_zone_hit = matches!(part, BodyPart::Foot(_) | BodyPart::Shin(_) | BodyPart::Thigh(_))
                && self.wounds[zone.index()] >= crate::dismember::SHIN_LIMIT;
            if (self.part_damage[part.index()] >= limit || leg_zone_hit) && !self.limbs.is_lost(part) {
                let before_crawl = self.limbs.crawls();
                if self.limbs.sever(part) && self.limbs.crawls() && !before_crawl && standing {
                    let speed = (hit.impact * 0.5).clamp(0.8, 3.0);
                    self.scream.cut();
                    self.down_time = Some(0.0);
                    self.lie_for = 1.0;
                    self.fall_dir = push;
                    self.shove = push * (speed * SHOVE_CARRY);
                    self.velocity = Vec2::new(0.0, 0.0);
                    self.path.clear();
                    self.path_goal = None;
                    report.knocked_down = true;
                }
            }
        }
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
    pub(super) fn tick_hits(&mut self, dt: f32) {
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
    pub(super) fn stumble_on(&mut self, config: &ZombieConfig, arena: &Arena, dt: f32) {
        let radius = self.radius(config);
        self.position = arena.resolve_circle(self.position + self.stumble * dt, radius);
        self.stumble = self.stumble * (1.0 - (SHOVE_FRICTION * dt).min(1.0));
    }

    /// Time passes while the zombie is on the floor.
    pub(super) fn lie_on_floor(&mut self, config: &ZombieConfig, arena: &Arena, dt: f32) {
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
}
