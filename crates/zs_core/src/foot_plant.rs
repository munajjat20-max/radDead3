//! Keeps a walking zombie's feet where it put them.
//!
//! [`Steps`] decides where each foot is in the world: planted on one spot, or on its way to the
//! next one. It follows the stride (`crate::motion::MotionMix::cycle`), so arms and legs stay
//! together, and takes extra steps when the zombie stops or turns with its feet out of place.
//! [`solve_leg`] then bends a leg so its ankle gets there, and [`hip_drop`] says how far the hips
//! have to sink when a leg is too short for it.

use std::f32::consts::{PI, TAU};

use crate::ik::solve_two_bone;
use crate::math::{Vec2, forward, right, wrap_angle};
use crate::math3::{Quat, Vec3};

/// How far in front of the ankle the ball of the foot is, in metres at scale 1.
pub const BALL_AHEAD: f32 = 0.11;
/// Half the distance between the feet, in metres at scale 1.
const HALF_STANCE: f32 = 0.115;
/// Half the share of the stride one foot is in the air, shuffling and running.
const SWING_HALF: (f32, f32) = (0.19, 0.3);
/// How much longer a dragged leg is on its way than the good one, for a full limp.
const DRAG_SHARE: f32 = 0.3;
/// Furthest ahead of the hip a foot is put down, in metres at scale 1.
const MOST_LEAD: f32 = 0.29;
/// A zombie at rest puts a foot right that is this far out of place (metres at scale 1, radians).
const OUT_OF_PLACE: f32 = 0.07;
const OUT_OF_TURN: f32 = 0.35;
/// A planted foot this far from under its hip steps at once, whatever the stride says.
const LEFT_BEHIND: f32 = 0.35;
/// So does one the body has turned this far from, in radians: any further and the knee would flip over.
const TWISTED: f32 = 1.2;
/// Further than this the zombie was moved, not walked, and the feet start afresh.
const TELEPORT: f32 = 1.2;
/// Seconds a step takes when nothing drives it: putting a foot right, and catching up.
const SETTLE_STEP: f32 = 0.42;
const CATCH_UP_STEP: f32 = 0.24;
/// How fast the spot a foot is put down on may shift, in m/s, on top of the body's own speed.
const LEAD_SPEED: f32 = 0.8;
/// How much faster the end of a step under way may shift, when the zombie stops or turns in it.
const AIM_SPEED: f32 = 1.7;
/// Furthest from under the hips a foot is put down, in metres at scale 1.
const REACH: f32 = 0.42;
/// How fast the way a foot will point when it comes down may turn, in radians per second.
const AIM_TURN: f32 = 6.0;
/// How far through a step the spot it comes down on is settled.
const COMMITTED: f32 = 0.6;
/// A foot is not put down this far from where the body has come to want it, in metres at scale 1.
const SPLITS: f32 = 0.15;
/// Steepest a foot tilts on a hill, in radians. More is the edge of a step, not a slope.
const MOST_TILT: f32 = 0.6;
/// A leg this bad (from 0 to 1) is dragged and not lifted: its foot hardly clears the ground.
const DRAGS: f32 = 0.3;
/// How much of a leg's length is used at most, so the knee never locks.
const LEG_USED: f32 = 0.968;

/// What the feet need to know about the body in one frame.
#[derive(Debug, Clone, Copy)]
pub struct Walking {
    /// Where the zombie stands and faces.
    pub at: Vec2,
    pub yaw: f32,
    /// Ground speed in m/s, and how fast it turns in radians per second (left is positive).
    pub velocity: Vec2,
    pub turning: f32,
    /// The stride, from 0 to 1 (see [`crate::walk`]).
    pub cycle: f32,
    /// Size of the body.
    pub scale: f32,
    /// How far it is from a shuffle (0) to a run (1).
    pub run: f32,
    /// The dragged leg (0 left, 1 right) and how badly it drags, from 0 to 1.
    pub drag: (usize, f32),
    /// How far it puts its left foot forward, in metres at scale 1: braced to strike.
    pub brace: f32,
    /// How far ahead of `at` the hips are, in metres: a strike throws them forward.
    pub lean: f32,
}

/// Where a foot should be this frame, in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    /// The point of the sole under the ankle.
    pub sole: Vec3,
    pub yaw: f32,
    /// Tilt of the foot, toes down positive.
    pub pitch: f32,
    /// It bears weight: it must not slide or leave the ground.
    pub planted: bool,
    /// It is a bad leg being dragged to its next place: its toes scrape the ground on purpose.
    pub dragged: bool,
}

impl Goal {
    /// The turn of the foot in the world, for a model that faces +z.
    pub fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.yaw + PI) * Quat::from_rotation_x(self.pitch)
    }

    /// Where an ankle that sits `height` metres over its sole goes.
    pub fn ankle(&self, height: f32) -> Vec3 {
        self.sole + self.turn() * Vec3::new(0.0, height, 0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Foot {
    /// Where it stands, or stood last.
    sole: Vec3,
    yaw: f32,
    pitch: f32,
    /// How far through a step it is, from 0 to 1, and the least speed of that step per second.
    step: Option<(f32, f32)>,
    /// Where that step will come down.
    aim: Vec2,
    aim_yaw: f32,
    /// It has already taken the step this part of the stride asks for.
    stepped: bool,
}

/// Both feet of one zombie: 0 is the left, 1 the right.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Steps {
    feet: Option<[Foot; 2]>,
    cycle: f32,
    /// How far ahead of its hip a foot is put down now, in metres.
    lead: Vec2,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// +1 for the left foot, -1 for the right.
fn sign(side: usize) -> f32 {
    if side == 0 { 1.0 } else { -1.0 }
}

/// Where a foot belongs under a standing body, `ahead` metres in front of its hip.
fn home(body: &Walking, side: usize, yaw: f32, lead: Vec2) -> Vec2 {
    let out = right(yaw) * (-sign(side) * HALF_STANCE * body.scale);
    // A stride that still carries it ahead is as good as a brace.
    let brace = if side == 0 { body.brace * body.scale } else { 0.0 };
    let ahead = forward(yaw) * (brace - lead.dot(forward(yaw)).max(0.0)).max(0.0);
    body.at + out + ahead + lead
}

/// The ground a foot meets at `at` and its slope along the foot.
fn ground(floor: &dyn Fn(Vec2) -> f32, body: &Walking, body_floor: f32, at: Vec2, yaw: f32) -> (Vec3, f32) {
    let near = |h: f32| h.clamp(body_floor - 0.45, body_floor + 0.45);
    let height = near(floor(at));
    let ahead = BALL_AHEAD * body.scale;
    let rise = near(floor(at + forward(yaw) * ahead)) - height;
    let tilt = -(rise / ahead).atan();
    (Vec3::new(at.x, height, at.y), if tilt.abs() > MOST_TILT { 0.0 } else { tilt })
}

impl Steps {
    /// Forgets where the feet were: they start afresh under the body.
    pub fn lift(&mut self) {
        self.feet = None;
    }

    /// Moves the feet on by `dt` seconds. `floor` gives the height of what is stood on.
    pub fn update(&mut self, body: &Walking, floor: &dyn Fn(Vec2) -> f32, dt: f32) -> [Goal; 2] {
        let body_floor = floor(body.at);
        let fresh = |side: usize| {
            let (sole, pitch) = ground(floor, body, body_floor, home(body, side, body.yaw, Vec2::ZERO), body.yaw);
            Foot { sole, yaw: body.yaw, pitch, step: None, aim: Vec2::new(sole.x, sole.z), aim_yaw: body.yaw, stepped: false }
        };
        let moved = |foot: &Foot| Vec2::new(foot.sole.x, foot.sole.z).distance(body.at) > TELEPORT;
        if self.feet.is_none_or(|feet| feet.iter().any(moved)) {
            self.feet = Some([fresh(0), fresh(1)]);
            self.cycle = body.cycle;
        }
        let gone = (body.cycle - self.cycle + 0.5).rem_euclid(1.0) - 0.5;
        self.cycle = body.cycle;
        let rate = gone.abs() / dt.max(1e-4);
        let still = rate < 0.05;

        // Half the share of the stride each foot is in the air. The bad leg takes its time and the
        // good one hurries, so there is never a moment with both off the ground.
        let half: [f32; 2] = std::array::from_fn(|side| {
            let base = SWING_HALF.0 + (SWING_HALF.1 - SWING_HALF.0) * body.run;
            let (bad, how) = body.drag;
            base * (1.0 + if side == bad { DRAG_SHARE } else { -DRAG_SHARE } * how)
        });
        let Some(feet) = self.feet.as_mut() else {
            unreachable!("set just above");
        };
        // A foot lands as far in front of the hip as it will be behind when it leaves again. The
        // spot may not leap when the zombie stops dead, or a foot nearly there would leap with it.
        let stands_for = (1.0 - half[0] - half[1]) / rate.max(0.2);
        let lead = (body.velocity * (0.5 * stands_for)).clamp_length_max(MOST_LEAD * body.scale);
        let most = (LEAD_SPEED + body.velocity.length()) * dt;
        self.lead = self.lead + (lead - self.lead).clamp_length_max(most);
        let lead = self.lead;
        let place = |side: usize, lead: Vec2, yaw: f32| home(body, side, yaw, lead);
        // How wrong each foot stands, for a body at rest.
        let off: [(f32, f32); 2] = std::array::from_fn(|side| {
            let at = Vec2::new(feet[side].sole.x, feet[side].sole.z);
            (at.distance(place(side, Vec2::ZERO, body.yaw)) / body.scale, wrap_angle(body.yaw - feet[side].yaw).abs())
        });
        for side in 0..2 {
            // Only a runner has both feet off the ground at once. Of two, the one left further behind goes first.
            let other_first = off[1 - side].0 > LEFT_BEHIND.max(off[side].0);
            let wait = (feet[1 - side].step.is_some() || other_first) && body.run < 0.3;
            let from_middle = (body.cycle - 0.5 * side as f32 + 0.5).rem_euclid(1.0) - 0.5;
            let due = from_middle.abs() < half[side];
            // The foot in the air hurries down when the other is needed.
            if let (true, Some((_, least))) = (off[side].0 > 0.8 * LEFT_BEHIND, &mut feet[1 - side].step) {
                *least = least.max(0.8 / CATCH_UP_STEP);
            }
            let foot = &mut feet[side];
            if !due {
                foot.stepped = false;
            }
            if foot.step.is_some() {
                continue;
            }
            let wrong = off[side].0 > OUT_OF_PLACE || off[side].1 > OUT_OF_TURN;
            let worse = off[side].0 + off[side].1 * 0.3 >= off[1 - side].0 + off[1 - side].1 * 0.3;
            if (off[side].0 > LEFT_BEHIND || off[side].1 > TWISTED) && !wait {
                foot.step = Some((0.0, 1.0 / CATCH_UP_STEP));
                foot.stepped = due;
            } else if !still && due && !foot.stepped && !wait {
                foot.step = Some((0.0, 0.0));
                foot.stepped = true;
            } else if still && wrong && worse && !wait {
                foot.step = Some((0.0, 1.0 / SETTLE_STEP));
            }
        }

        std::array::from_fn(|side| {
            let foot = &mut feet[side];
            let Some((before, least)) = foot.step else {
                return Goal { sole: foot.sole, yaw: foot.yaw, pitch: foot.pitch, planted: true, dragged: false };
            };
            let least = if still { least.max(1.0 / SETTLE_STEP) } else { least };
            // A step that had to wait for the other foot hurries to be down in time.
            let share = gone.abs() / (2.0 * half[side]);
            let from_middle = (body.cycle - gone - 0.5 * side as f32 + 0.5).rem_euclid(1.0) - 0.5;
            let left = (half[side] - from_middle * gone.signum()).max(1e-3);
            let hurried = ((1.0 - before) * gone.abs() / left).min(1.25 * share);
            let on_by = share.max(hurried).max(least * dt).max(1e-4);
            let t = (before + on_by).min(1.0);
            let yaw = body.yaw + (body.turning * 0.5 * stands_for).clamp(-0.5, 0.5);
            // It is put down where the body will want it then, so it does not chase the body and
            // skim the ground as it lands. The spot shifts no faster than a foot can follow.
            // (It comes down between two frames: then this is a little less than nothing.)
            let lasts = (1.0 - before - on_by) * dt / on_by;
            let aim = place(side, lead, yaw) + body.velocity * lasts.min(1.0);
            // On its way down it is committed: a body that stops then puts the foot right with a new step.
            // Unless it would do the splits just as it braces to strike.
            let splits = body.brace > 0.0 && foot.aim.distance(aim) > SPLITS * body.scale;
            foot.aim = if before == 0.0 { aim } else if t > COMMITTED && !splits { foot.aim } else { foot.aim + (aim - foot.aim).clamp_length_max(most + AIM_SPEED * dt) };
            // No further than a leg reaches from where the hips will be, or they would have to drop to it.
            // Only the braced left foot reaches further forward, ramping in smoothly as the run slows.
            let reach = REACH + if side == 0 { body.brace * (1.0 - body.run) } else { 0.0 };
            let hips = body.at + forward(body.yaw) * body.lean + body.velocity * lasts.min(1.0);
            foot.aim = hips + (foot.aim - hips).clamp_length_max(reach * body.scale);
            // Counted on from the way it pointed, and never wrapped: past half a turn it would flip to the other side.
            let (from, most_turn) = if before == 0.0 { (foot.yaw, PI) } else { (foot.aim_yaw, AIM_TURN * dt) };
            let yaw = from + wrap_angle(yaw - from).clamp(-most_turn, most_turn);
            foot.aim_yaw = yaw;
            let (target, pitch) = ground(floor, body, body_floor, foot.aim, yaw);
            if t >= 1.0 {
                *foot = Foot { sole: target, yaw, pitch, step: None, ..*foot };
                return Goal { sole: target, yaw, pitch, planted: true, dragged: false };
            }
            foot.step = Some((t, least));
            // Up before it goes and there before it comes down, so it does not skim the ground.
            // (A runner's foot has no time to wait.)
            let on = smooth((t - 0.07 + 0.05 * body.run) / (0.83 + 0.09 * body.run));
            let mut sole = foot.sole.lerp(target, on);
            // A dragged foot scrapes along on its toes; a good one lifts, higher at a run.
            let dragged = if side == body.drag.0 { body.drag.1 } else { 0.0 };
            let up = (PI * t).sin().powf(1.5);
            let lift = (0.05 + 0.07 * body.run) * (1.0 - 0.85 * dragged);
            // Heel first off the ground, toes last down.
            let turn = (TAU * t).sin();
            let roll = turn * turn.abs() * if t < 0.5 { 0.32 + 0.25 * body.run } else { 0.22 } * (1.0 - dragged) + 0.3 * dragged * up;
            sole.y = sole.y.max(floor(Vec2::new(sole.x, sole.z)).min(body_floor + 0.45))
                + (lift * up + BALL_AHEAD * roll.max(0.0).sin()) * body.scale;
            Goal {
                sole,
                yaw: foot.yaw + (yaw - foot.yaw) * on,
                pitch: foot.pitch + (pitch - foot.pitch) * on + roll,
                planted: false,
                dragged: dragged > DRAGS,
            }
        })
    }

    /// Whether each foot is on the ground.
    pub fn planted(&self) -> [bool; 2] {
        self.feet.map_or([false; 2], |feet| feet.map(|foot| foot.step.is_none()))
    }
}

/// The bones of a leg in the rest pose: from hip to knee and from knee to ankle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    pub thigh: Vec3,
    pub shin: Vec3,
}

/// How far a hip at `hip` must sink for its leg to reach `ankle`, in the units of the leg.
pub fn hip_drop(leg: &Leg, hip: Vec3, ankle: Vec3) -> f32 {
    let most = (leg.thigh.length() + leg.shin.length()) * LEG_USED;
    let (x, z) = (hip.x - ankle.x, hip.z - ankle.z);
    let upright = (most * most - x * x - z * z).max(0.0).sqrt();
    (hip.y - ankle.y - upright).max(0.0)
}

/// The turns of thigh and shin that put the ankle on `ankle`, in the frame `hip` and `ankle` are
/// given in. `ahead` is the way the knee bends and `frame` the turn of a body at rest in it.
pub fn solve_leg(leg: &Leg, hip: Vec3, ankle: Vec3, ahead: Vec3, frame: Quat) -> (Quat, Quat) {
    let limb = solve_two_bone(hip.to_array(), ankle.to_array(), leg.thigh.length(), leg.shin.length(), ahead.to_array());
    let (knee, end) = (Vec3::from_array(limb.elbow), Vec3::from_array(limb.wrist));
    let aim = |frame: Quat, rest: Vec3, way: Vec3| {
        let from = (frame * rest).normalize_or(-Vec3::Y);
        (Quat::from_rotation_arc(from, way.normalize_or(from)) * frame).normalize()
    };
    let thigh = aim(frame, leg.thigh, knee - hip);
    (thigh, aim(thigh, leg.shin, end - knee))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const LEG: Leg = Leg { thigh: Vec3::new(0.01, -0.43, 0.016), shin: Vec3::new(0.005, -0.425, -0.034) };

    fn hill(at: Vec2) -> f32 {
        at.x * 0.3 - at.y * 0.1
    }

    fn body(scale: f32) -> Walking {
        Walking { at: Vec2::ZERO, yaw: 0.0, velocity: Vec2::ZERO, turning: 0.0, cycle: 0.0, scale, run: 0.0, drag: (0, 0.0), brace: 0.0, lean: 0.0 }
    }

    /// Walks at `speed`, and stops half way; gives the worst slide of a planted foot, the largest
    /// jump of either foot and how many steps were taken.
    fn walk(speed: f32, scale: f32, limp: f32, turn: f32) -> (f32, f32, usize) {
        let mut steps = Steps::default();
        let mut b = Walking { drag: (1, limp), run: ((speed - 0.5) / 1.5).clamp(0.0, 1.0), ..body(scale) };
        let mut last: Option<[Goal; 2]> = None;
        let mut stood: [Option<Vec3>; 2] = [None; 2];
        let (mut slide, mut jump, mut count) = (0.0_f32, 0.0_f32, 0);
        for frame in 0..600 {
            let v = if frame < 400 { speed } else { 0.0 };
            b.turning = if frame < 400 { turn } else { 0.0 };
            b.yaw += b.turning * DT;
            b.velocity = forward(b.yaw) * v;
            b.at = b.at + b.velocity * DT;
            b.cycle = (b.cycle + crate::walk::cycles_per_second(v / scale) * DT).fract();
            let goals = steps.update(&b, &hill, DT);
            for side in 0..2 {
                let g = goals[side];
                if g.planted {
                    assert!((g.sole.y - hill(Vec2::new(g.sole.x, g.sole.z))).abs() < 1e-3, "off the ground");
                    let first = *stood[side].get_or_insert_with(|| { count += 1; g.sole });
                    slide = slide.max(first.distance(g.sole));
                } else {
                    stood[side] = None;
                }
                if let Some(before) = last {
                    jump = jump.max(before[side].sole.distance(g.sole));
                }
            }
            last = Some(goals);
        }
        (slide, jump, count)
    }

    #[test]
    fn a_planted_foot_never_slides_and_no_foot_jumps() {
        for (speed, scale, limp, turn) in [(0.3, 1.0, 0.0, 0.0), (0.6, 0.85, 0.0, 0.4), (1.4, 1.25, 0.0, -0.5), (2.2, 0.97, 0.0, 0.0), (0.25, 1.0, 1.0, 0.2)] {
            let (slide, jump, count) = walk(speed, scale, limp, turn);
            assert!(slide < 0.02, "{speed} m/s: slides {slide} m");
            // At most a few times the body's own speed, plus a slow foot put right at the end.
            assert!(jump < (speed * 5.0 + 1.2) * DT, "{speed} m/s: a foot moves {jump} m in a frame");
            assert!(count > 6, "{speed} m/s took {count} steps");
        }
    }

    #[test]
    fn a_zombie_that_stops_puts_its_feet_together_and_then_stands_still() {
        let mut steps = Steps::default();
        let mut b = body(1.0);
        let mut at = [Vec3::ZERO; 2];
        for frame in 0..300 {
            let v = if frame < 100 { 0.8 } else { 0.0 };
            b.velocity = Vec2::new(0.0, -v);
            b.at = b.at + b.velocity * DT;
            b.cycle = (b.cycle + crate::walk::cycles_per_second(v) * DT).fract();
            let goals = steps.update(&b, &|_| 0.0, DT);
            if frame == 260 {
                at = goals.map(|g| g.sole);
            }
            if frame > 260 {
                assert_eq!(at, goals.map(|g| g.sole));
                assert!((goals[0].sole.z - b.at.y).abs() < OUT_OF_PLACE + 0.01);
            }
        }
    }

    #[test]
    fn one_foot_is_always_down() {
        for speed in [0.3, 1.0, 2.0] {
            let mut steps = Steps::default();
            let mut b = Walking { drag: (0, 0.9), ..body(1.0) };
            for _ in 0..400 {
                b.velocity = Vec2::new(0.0, -speed);
                b.at = b.at + b.velocity * DT;
                b.cycle = (b.cycle + crate::walk::cycles_per_second(speed) * DT).fract();
                let goals = steps.update(&b, &|_| 0.0, DT);
                assert!(goals.iter().any(|g| g.planted));
            }
        }
    }

    #[test]
    fn the_leg_puts_the_ankle_on_the_spot_with_the_knee_in_front() {
        let hip = Vec3::new(0.1, 0.9, 0.0);
        for ankle in [Vec3::new(0.1, 0.1, 0.0), Vec3::new(0.15, 0.2, 0.3), Vec3::new(0.05, 0.12, -0.3)] {
            let (thigh, shin) = solve_leg(&LEG, hip, ankle, Vec3::Z, Quat::IDENTITY);
            let knee = hip + thigh * LEG.thigh;
            assert!((knee + shin * LEG.shin).distance(ankle) < 1e-3);
            assert!(knee.z > hip.z.min(ankle.z) - 0.02, "knee at {knee:?}");
        }
    }

    #[test]
    fn hips_sink_only_when_the_leg_is_too_short() {
        assert_eq!(hip_drop(&LEG, Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.0, 0.1, 0.0)), 0.0);
        let hip = Vec3::new(0.0, 0.95, 0.0);
        let ankle = Vec3::new(0.0, 0.05, 0.3);
        let drop = hip_drop(&LEG, hip, ankle);
        assert!(drop > 0.05);
        assert_eq!(hip_drop(&LEG, hip - Vec3::Y * (drop + 1e-4), ankle), 0.0);
    }
}
