//! A zombie that has been knocked over, as a loose body that falls and flops.
//!
//! Fifteen points (pelvis, chest, head, shoulders, elbows, hands, hips, knees, feet)
//! joined by rods, pulled down by gravity and stopped by the floor. Elbows and knees
//! only fold the way a person's do. Nothing holds the body up, so it collapses.
//!
//! The simulation lives in the model's own frame: x is the zombie's left, y is up,
//! z is forward (the same frame as [`crate::skeleton`]), and the floor is y = 0.
//! [`Ragdoll::root`] says where to put the whole model and [`Ragdoll::joint_delta`]
//! how far each bone has turned away from its rest pose, relative to its parent, as a
//! quaternion `[x, y, z, w]` in that frame.

use crate::skeleton::{BoneId, Joint, Side};

/// How many points the body has.
pub const POINTS: usize = 15;

const PELVIS: usize = 0;
const CHEST: usize = 1;
const HEAD: usize = 2;
const SHOULDER: [usize; 2] = [3, 4];
const ELBOW: [usize; 2] = [5, 6];
const HAND: [usize; 2] = [7, 8];
const HIP: [usize; 2] = [9, 10];
const KNEE: [usize; 2] = [11, 12];
const FOOT: [usize; 2] = [13, 14];

/// Where each point stands, for a zombie 1.8 m tall. Left is +x. Knees and elbows start
/// slightly bent the way they fold, so the body buckles there instead of falling like a plank.
const REST: [[f32; 3]; POINTS] = [
    [0.0, 1.0, 0.0],
    [0.0, 1.4, 0.0],
    [0.0, 1.68, 0.0],
    [0.2, 1.45, 0.0],
    [-0.2, 1.45, 0.0],
    [0.24, 1.15, -0.04],
    [-0.24, 1.15, -0.02],
    [0.25, 0.9, 0.0],
    [-0.25, 0.9, 0.0],
    [0.1, 0.95, 0.0],
    [-0.1, 0.95, 0.0],
    [0.1, 0.52, 0.04],
    [-0.1, 0.52, 0.025],
    [0.1, 0.08, 0.0],
    [-0.1, 0.08, 0.0],
];

/// Rods that keep their length: the bones, and braces that keep the torso stiff.
const RODS: [(usize, usize); 25] = [
    (PELVIS, CHEST),
    (CHEST, HEAD),
    (CHEST, SHOULDER[0]),
    (CHEST, SHOULDER[1]),
    (SHOULDER[0], ELBOW[0]),
    (SHOULDER[1], ELBOW[1]),
    (ELBOW[0], HAND[0]),
    (ELBOW[1], HAND[1]),
    (PELVIS, HIP[0]),
    (PELVIS, HIP[1]),
    (HIP[0], KNEE[0]),
    (HIP[1], KNEE[1]),
    (KNEE[0], FOOT[0]),
    (KNEE[1], FOOT[1]),
    (SHOULDER[0], SHOULDER[1]),
    (HIP[0], HIP[1]),
    (PELVIS, SHOULDER[0]),
    (PELVIS, SHOULDER[1]),
    (CHEST, HIP[0]),
    (CHEST, HIP[1]),
    (SHOULDER[0], HIP[1]),
    (SHOULDER[1], HIP[0]),
    (HEAD, SHOULDER[0]),
    (HEAD, SHOULDER[1]),
    (HEAD, PELVIS),
];

/// Seconds a falling body takes to go from the pose it was in to its own loose proportions.
const UNFOLD_SECONDS: f32 = 0.35;

/// Pairs that may not come closer than this share of their standing distance:
/// a folded limb still has thickness.
const MIN_SHARE: f32 = 0.3;
const MIN_PAIRS: [(usize, usize); 4] = [
    (HIP[0], FOOT[0]),
    (HIP[1], FOOT[1]),
    (SHOULDER[0], HAND[0]),
    (SHOULDER[1], HAND[1]),
];

const GRAVITY: f32 = -9.8;
/// Longest single physics step, in seconds.
const SUBSTEP: f32 = 1.0 / 120.0;
/// Share of the speed kept each substep.
const DAMPING: f32 = 0.998;
/// A body in water: how much of its weight is left, and how hard the water slows it, per second.
const WATER_WEIGHT: f32 = 0.25;
const WATER_DRAG: f32 = 4.0;
/// Inverse mass per point (torso/pelvis heavier so limbs swing naturally around the core).
const INV_MASS: [f32; POINTS] = [
    0.45, // pelvis
    0.50, // chest
    0.95, // head
    0.75, 0.75, // shoulders
    1.15, 1.15, // elbows
    1.40, 1.40, // hands
    0.65, 0.65, // hips
    1.05, 1.05, // knees
    1.30, 1.30, // feet
];
/// Non-adjacent point pairs pushed apart to avoid overlapping limbs.
const REPEL_PAIRS: [(usize, usize); 14] = [
    (HAND[0], PELVIS), (HAND[1], PELVIS),
    (HAND[0], CHEST), (HAND[1], CHEST),
    (HAND[0], HEAD), (HAND[1], HEAD),
    (ELBOW[0], PELVIS), (ELBOW[1], PELVIS),
    (ELBOW[0], HIP[0]), (ELBOW[1], HIP[1]),
    (KNEE[0], KNEE[1]), (FOOT[0], FOOT[1]),
    (HAND[0], HAND[1]), (KNEE[0], FOOT[1]),
];
/// Share of the sideways slide kept each substep while on the floor.
const FLOOR_FRICTION: f32 = 0.88;
/// How high each point's centre must ride above the floor, in metres for a 1.0 body: the
/// thickness of the flesh around it. The points are on the bones, so a point on the
/// floor would sink the back of the torso, the head or the hips into the ground; the
/// model's torso is about 0.3 m front to back. Measured on the ten zombie models.
const RADIUS: [f32; POINTS] = [
    0.17, // pelvis
    0.16, // chest
    0.13, // head
    0.09, 0.09, // shoulders
    0.06, 0.06, // elbows
    0.05, 0.05, // hands
    0.10, 0.10, // hips
    0.08, 0.08, // knees
    0.07, 0.07, // feet
];
/// The points on the stiff torso, which the model's root has to keep above the floor.
const TORSO: [usize; 7] = [PELVIS, CHEST, HEAD, SHOULDER[0], SHOULDER[1], HIP[0], HIP[1]];
const ITERATIONS: usize = 8;
/// Below this speed (m/s) for every point, the body counts as still.
const STILL_SPEED: f32 = 0.06;

#[derive(Debug, Clone, Copy, PartialEq)]
struct V3([f32; 3]);

impl V3 {
    fn add(self, o: Self) -> Self {
        Self([self.0[0] + o.0[0], self.0[1] + o.0[1], self.0[2] + o.0[2]])
    }
    fn sub(self, o: Self) -> Self {
        Self([self.0[0] - o.0[0], self.0[1] - o.0[1], self.0[2] - o.0[2]])
    }
    fn mul(self, k: f32) -> Self {
        Self([self.0[0] * k, self.0[1] * k, self.0[2] * k])
    }
    fn dot(self, o: Self) -> f32 {
        self.0[0] * o.0[0] + self.0[1] * o.0[1] + self.0[2] * o.0[2]
    }
    fn cross(self, o: Self) -> Self {
        let (a, b) = (self.0, o.0);
        Self([
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ])
    }
    fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn lerp(self, o: Self, t: f32) -> Self {
        self.add(o.sub(self).mul(t))
    }
    fn unit(self) -> Self {
        let len = self.length();
        if len < 1e-6 {
            Self([0.0, 1.0, 0.0])
        } else {
            self.mul(1.0 / len)
        }
    }
}

/// A rotation as `[x, y, z, w]`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Q([f32; 4]);

impl Q {
    const IDENTITY: Self = Self([0.0, 0.0, 0.0, 1.0]);

    fn mul(self, o: Self) -> Self {
        let [ax, ay, az, aw] = self.0;
        let [bx, by, bz, bw] = o.0;
        Self([
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ])
    }

    fn conj(self) -> Self {
        let [x, y, z, w] = self.0;
        Self([-x, -y, -z, w])
    }

    fn normalized(self) -> Self {
        let n = self.0.iter().map(|a| a * a).sum::<f32>().sqrt();
        if n < 1e-9 {
            Self::IDENTITY
        } else {
            Self(self.0.map(|a| a / n))
        }
    }

    /// The shortest turn that takes unit vector `a` onto unit vector `b`.
    fn arc(a: V3, b: V3) -> Self {
        let d = a.dot(b);
        if d < -0.9999 {
            // Opposite: turn half a circle about any axis across `a`.
            let across = if a.0[0].abs() < 0.9 {
                V3([1.0, 0.0, 0.0])
            } else {
                V3([0.0, 1.0, 0.0])
            };
            let axis = a.cross(across).unit();
            return Self([axis.0[0], axis.0[1], axis.0[2], 0.0]);
        }
        let c = a.cross(b);
        Self([c.0[0], c.0[1], c.0[2], 1.0 + d]).normalized()
    }

    /// The turn that carries x, y, z to the three unit vectors given.
    fn from_basis(x: V3, y: V3, z: V3) -> Self {
        let (m00, m10, m20) = (x.0[0], x.0[1], x.0[2]);
        let (m01, m11, m21) = (y.0[0], y.0[1], y.0[2]);
        let (m02, m12, m22) = (z.0[0], z.0[1], z.0[2]);
        let trace = m00 + m11 + m22;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
        } else if m00 > m11 && m00 > m22 {
            let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
            [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
        } else if m11 > m22 {
            let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
            [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
        } else {
            let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
            [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
        };
        Self(q).normalized()
    }

    fn rotate(self, v: V3) -> V3 {
        let [x, y, z, _] = self.0;
        let u = V3([x, y, z]);
        let w = self.0[3];
        // v + 2w(u x v) + 2 u x (u x v)
        let t = u.cross(v).mul(2.0);
        v.add(t.mul(w)).add(u.cross(t))
    }

    /// The turn `t` of the way from `self` to `o`, by the shorter route.
    fn nlerp(self, o: Self, t: f32) -> Self {
        let sign = if self.0.iter().zip(o.0).map(|(a, b)| a * b).sum::<f32>() < 0.0 {
            -1.0
        } else {
            1.0
        };
        let mut q = [0.0; 4];
        for (k, out) in q.iter_mut().enumerate() {
            *out = self.0[k] * (1.0 - t) + o.0[k] * sign * t;
        }
        Self(q).normalized()
    }

    /// Half the turn: the middle of the way from no turn to this one.
    fn half(self) -> Self {
        let [x, y, z, w] = self.0;
        Self([x, y, z, w + 1.0]).normalized()
    }
}

/// A loose zombie body.
#[derive(Debug, Clone, PartialEq)]
pub struct Ragdoll {
    pos: [V3; POINTS],
    prev: [V3; POINTS],
    lengths: [f32; RODS.len()],
    /// How long the rods were in the pose it fell from: a hunched back is shorter than a straight
    /// one. They ease to `lengths` over [`UNFOLD_SECONDS`].
    from_lengths: [f32; RODS.len()],
    min_lengths: [f32; MIN_PAIRS.len()],
    /// How high each point's centre rides above the floor, for this body's size.
    radii: [f32; POINTS],
    still_for: f32,
    age: f32,
    water: f32,
}

impl Ragdoll {
    /// A standing body of the given height scale, knocked toward `direction` (the
    /// ground vector `[x, z]` in the model's frame, any length) at `speed` m/s.
    ///
    /// The shove goes mostly into the upper body, so the zombie tips over rather
    /// than sliding away; the root slide is the brain's job.
    pub fn new(scale: f32, direction: [f32; 2], speed: f32, seed: u32) -> Self {
        Self::from_pose(scale, REST.map(|rest| rest.map(|k| k * scale)), [[0.0; 3]; POINTS], direction, speed, seed)
    }

    /// A body that goes over from the pose it is in: `points` are where its joints are (in the
    /// order of the constants above: pelvis, chest, head, then left and right shoulders, elbows,
    /// hands, hips, knees and feet) and `moving` how fast each moves, in m/s. The shove is that of
    /// [`Ragdoll::new`].
    pub fn from_pose(
        scale: f32,
        points: [[f32; 3]; POINTS],
        moving: [[f32; 3]; POINTS],
        direction: [f32; 2],
        speed: f32,
        seed: u32,
    ) -> Self {
        let pos = points.map(V3);
        let len = direction[0].hypot(direction[1]);
        let dir = if len < 1e-6 {
            V3([0.0; 3])
        } else {
            V3([direction[0] / len, 0.0, direction[1] / len])
        };
        let mut prev = pos;
        let mut state = seed | 1;
        let mut noise = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        };
        for (i, p) in prev.iter_mut().enumerate() {
            // Higher points are thrown further: that is what tips the body.
            let height = (REST[i][1] / 1.7).clamp(0.0, 1.0);
            let mut kick = dir.mul(speed * (0.2 + 1.3 * height * height));
            // Hands, feet and head also get a random flick, so the limbs flail.
            if [HEAD, HAND[0], HAND[1], FOOT[0], FOOT[1], ELBOW[0], ELBOW[1], KNEE[0], KNEE[1]]
                .contains(&i)
            {
                let flick = V3([noise(), noise() * 0.6, noise()]).mul(speed * 1.6);
                kick = kick.add(flick);
            }
            *p = p.sub(kick.add(V3(moving[i])).mul(SUBSTEP));
        }
        let mut from_lengths = [0.0; RODS.len()];
        for (length, &(a, b)) in from_lengths.iter_mut().zip(&RODS) {
            *length = pos[a].sub(pos[b]).length();
        }
        let mut lengths = [0.0; RODS.len()];
        for (length, &(a, b)) in lengths.iter_mut().zip(&RODS) {
            *length = V3(REST[a]).sub(V3(REST[b])).length() * scale;
        }
        let mut min_lengths = [0.0; MIN_PAIRS.len()];
        for (min, &(a, b)) in min_lengths.iter_mut().zip(&MIN_PAIRS) {
            *min = V3(REST[a]).sub(V3(REST[b])).length() * scale * MIN_SHARE;
        }
        Self {
            pos,
            prev,
            lengths,
            from_lengths,
            min_lengths,
            radii: RADIUS.map(|r| r * scale),
            still_for: 0.0,
            age: 0.0,
            water: 0.0,
        }
    }

    /// How deep the water is over the floor the body lies on, in metres: the part of the body
    /// under it moves slowly and sinks.
    pub fn set_water(&mut self, depth: f32) {
        self.water = depth;
    }

    /// Where the points are on a standing body at scale 1.
    pub fn rest_points() -> [[f32; 3]; POINTS] {
        REST
    }

    /// True once every point has stopped moving for a moment.
    pub fn is_still(&self) -> bool {
        self.still_for > 0.25
    }

    /// Seconds simulated so far.
    pub fn age(&self) -> f32 {
        self.age
    }

    /// Where a point is, in the model's frame.
    pub fn point(&self, index: usize) -> [f32; 3] {
        self.pos[index].0
    }

    /// Lets `dt` seconds pass on a flat floor (`y = 0`).
    pub fn step(&mut self, dt: f32) {
        self.step_on(dt, &|_, _| 0.0);
    }

    /// Lets `dt` seconds pass over an arbitrary floor height function `floor(x, z)`.
    pub fn step_on(&mut self, dt: f32, floor: &dyn Fn(f32, f32) -> f32) {
        let clamped = dt.clamp(0.0, 0.1);
        if self.is_still() {
            self.age += clamped;
            return;
        }
        let mut left = clamped;
        while left > 1e-6 {
            let h = left.min(SUBSTEP);
            left -= h;
            self.substep(h, floor);
        }
        self.age += clamped;
    }

    fn substep(&mut self, h: f32, floor: &dyn Fn(f32, f32) -> f32) {
        let mut fastest = 0.0_f32;
        for i in 0..POINTS {
            let velocity = self.pos[i].sub(self.prev[i]);
            fastest = fastest.max(velocity.length() / h);
            self.prev[i] = self.pos[i];
            let wet = self.pos[i].0[1] < self.water;
            let (mut keep, weight) = if wet { (DAMPING - WATER_DRAG * h, WATER_WEIGHT) } else { (DAMPING, 1.0) };
            // Late-fall settling drag prevents tiny constraint micro-jitter from keeping corpses awake past 4 s.
            if self.age > 1.8 {
                keep *= 0.96;
            }
            let mut next = self.pos[i].add(velocity.mul(keep));
            next.0[1] += GRAVITY * weight * h * h;
            self.pos[i] = next;
        }
        self.still_for = if fastest < STILL_SPEED {
            self.still_for + h
        } else {
            0.0
        };
        for _ in 0..ITERATIONS {
            self.solve_rods();
            self.solve_repel();
            self.solve_joints();
            self.solve_floor(floor);
        }
    }

    fn solve_rods(&mut self) {
        let unfolded = smooth(self.age / UNFOLD_SECONDS);
        for (&(a, b), (&length, &from)) in RODS.iter().zip(self.lengths.iter().zip(&self.from_lengths)) {
            let length = from + (length - from) * unfolded;
            let delta = self.pos[b].sub(self.pos[a]);
            let dist = delta.length().max(1e-6);
            let wa = INV_MASS[a];
            let wb = INV_MASS[b];
            let inv_sum = 1.0 / (wa + wb);
            let err = (dist - length) / dist;
            self.pos[a] = self.pos[a].add(delta.mul(err * wa * inv_sum));
            self.pos[b] = self.pos[b].sub(delta.mul(err * wb * inv_sum));
        }
        for (&(a, b), &min) in MIN_PAIRS.iter().zip(&self.min_lengths) {
            let delta = self.pos[b].sub(self.pos[a]);
            let dist = delta.length().max(1e-6);
            if dist < min {
                let push = delta.mul(0.5 * (dist - min) / dist);
                self.pos[a] = self.pos[a].add(push);
                self.pos[b] = self.pos[b].sub(push);
            }
        }
    }

    fn solve_repel(&mut self) {
        for &(a, b) in &REPEL_PAIRS {
            let min = (self.radii[a] + self.radii[b]) * 0.85;
            let delta = self.pos[b].sub(self.pos[a]);
            let dist = delta.length().max(1e-6);
            if dist < min {
                let wa = INV_MASS[a];
                let wb = INV_MASS[b];
                let inv_sum = 1.0 / (wa + wb);
                let corr = delta.mul((min - dist) / dist);
                self.pos[a] = self.pos[a].sub(corr.mul(wa * inv_sum));
                self.pos[b] = self.pos[b].add(corr.mul(wb * inv_sum));
            }
        }
    }

    /// The way the torso faces, as `(left, up, forward)` unit vectors.
    fn torso(&self) -> (V3, V3, V3) {
        let up = self.pos[CHEST].sub(self.pos[PELVIS]).unit();
        let across = self.pos[SHOULDER[0]].sub(self.pos[SHOULDER[1]]);
        let forward = across.cross(up).unit();
        let left = up.cross(forward).unit();
        (left, up, forward)
    }

    /// Knees fold backward and elbows fold forward, and no other way.
    fn solve_joints(&mut self) {
        let (_, _, forward) = self.torso();
        for side in 0..2 {
            // Knee must stay in front of the line from hip to foot.
            let (hip, knee, foot) = (HIP[side], KNEE[side], FOOT[side]);
            let middle = self.pos[hip].add(self.pos[foot]).mul(0.5);
            let behind = self.pos[knee].sub(middle).dot(forward);
            if behind < 0.0 {
                let fix = forward.mul(-behind);
                self.pos[knee] = self.pos[knee].add(fix.mul(0.5));
                self.pos[hip] = self.pos[hip].sub(fix.mul(0.25));
                self.pos[foot] = self.pos[foot].sub(fix.mul(0.25));
            }
            // Elbow must stay behind the line from shoulder to hand.
            let (shoulder, elbow, hand) = (SHOULDER[side], ELBOW[side], HAND[side]);
            let middle = self.pos[shoulder].add(self.pos[hand]).mul(0.5);
            let ahead = self.pos[elbow].sub(middle).dot(forward);
            if ahead > 0.0 {
                let fix = forward.mul(-ahead);
                self.pos[elbow] = self.pos[elbow].add(fix.mul(0.5));
                self.pos[shoulder] = self.pos[shoulder].sub(fix.mul(0.25));
                self.pos[hand] = self.pos[hand].sub(fix.mul(0.25));
            }
        }
    }

    fn solve_floor(&mut self, floor: &dyn Fn(f32, f32) -> f32) {
        for i in 0..POINTS {
            let ride = floor(self.pos[i].0[0], self.pos[i].0[2]) + self.radii[i];
            if self.pos[i].0[1] < ride {
                self.pos[i].0[1] = ride;
                // Drag the slide: pull the previous point toward this one on the floor.
                let moved = self.pos[i].sub(self.prev[i]);
                self.prev[i].0[0] = self.pos[i].0[0] - moved.0[0] * FLOOR_FRICTION;
                self.prev[i].0[2] = self.pos[i].0[2] - moved.0[2] * FLOOR_FRICTION;
                self.prev[i].0[1] = self.pos[i].0[1];
            }
        }
    }

    /// The turn and shift that take the standing model to where the torso is now.
    ///
    /// Returns the rotation `[x, y, z, w]` and the translation: a model point `p`
    /// goes to `rotation * p + translation`, and the model's pelvis lands on the
    /// simulated pelvis. `scale` is the same scale the body was made with.
    pub fn root(&self, scale: f32) -> ([f32; 4], [f32; 3]) {
        let (left, up, forward) = self.torso();
        let rotation = Q::from_basis(left, up, forward);
        let rest_pelvis = V3(REST[PELVIS]).mul(scale);
        let shift = self.pos[PELVIS].sub(rotation.rotate(rest_pelvis));
        (rotation.0, self.keep_above_floor(rotation, shift, scale).0)
    }

    /// Lifts `shift` just enough that no part of the stiff torso, thickness included,
    /// goes below the floor once the model is turned by `turn` and moved by `shift`.
    fn keep_above_floor(&self, turn: Q, shift: V3, scale: f32) -> V3 {
        let lowest = TORSO
            .iter()
            .map(|&i| turn.rotate(V3(REST[i]).mul(scale)).0[1] + shift.0[1] - self.radii[i])
            .fold(f32::MAX, f32::min);
        if lowest < 0.0 {
            shift.add(V3([0.0, -lowest, 0.0]))
        } else {
            shift
        }
    }

    /// Direction of the segment from point `a` to point `b`, in the torso's frame.
    fn direction(&self, a: usize, b: usize) -> V3 {
        let (left, up, forward) = self.torso();
        let v = self.pos[b].sub(self.pos[a]);
        V3([v.dot(left), v.dot(up), v.dot(forward)]).unit()
    }

    /// Where every limb segment points now, in the torso's frame.
    fn limbs(&self) -> Limbs {
        let both = |a: [usize; 2], b: [usize; 2]| {
            [self.direction(a[0], b[0]), self.direction(a[1], b[1])]
        };
        Limbs {
            head: self.direction(CHEST, HEAD),
            arm: both(SHOULDER, ELBOW),
            forearm: both(ELBOW, HAND),
            thigh: both(HIP, KNEE),
            calf: both(KNEE, FOOT),
        }
    }

    /// How far a bone has turned from its rest pose, relative to its parent bone, as
    /// `[x, y, z, w]` in the model's frame. `None` for bones the body does not move
    /// (the torso is stiff; hands, feet, fingers and toes follow their parents).
    pub fn joint_delta(&self, bone: BoneId) -> Option<[f32; 4]> {
        self.limbs().delta(bone).map(|q| q.0)
    }

    /// The turn and shift of the whole model while the body gets up, `progress` from 0
    /// (as it lies) to 1 (standing). It waits a moment while the limbs gather, then sits or
    /// pushes itself up into a crouch over its feet, and stands up out of that. Same form as
    /// [`Ragdoll::root`].
    pub fn get_up_root(&self, progress: f32, scale: f32) -> ([f32; 4], [f32; 3]) {
        let (lying, shift) = self.root(scale);
        let pelvis = |turn: Q, shift: V3| turn.rotate(V3(REST[PELVIS]).mul(scale)).add(shift);
        let gather = smooth((progress - GATHER_SHARE) / (CROUCH_AT - GATHER_SHARE));
        let rise = smooth((progress - CROUCH_AT) / (1.0 - CROUCH_AT));
        let (s, c) = (CROUCH_LEAN * 0.5).sin_cos();
        let turn = Q(lying).nlerp(Q([s, 0.0, 0.0, c]), gather).nlerp(Q::IDENTITY, rise);
        let hips = pelvis(Q(lying), V3(shift))
            .lerp(V3([0.0, CROUCH_HEIGHT, CROUCH_BACK]).mul(scale), gather)
            .lerp(V3(REST[PELVIS]).mul(scale), rise);
        let shift = hips.sub(turn.rotate(V3(REST[PELVIS]).mul(scale)));
        // Turning and moving at different rates can dip the torso into the floor midway.
        (turn.0, self.keep_above_floor(turn, shift, scale).0)
    }

    /// Like [`Ragdoll::joint_delta`] while getting up: the limbs go from where they
    /// lie, to a tucked pose with the arms pushing on the floor, to standing.
    pub fn get_up(&self, progress: f32, bone: BoneId) -> Option<[f32; 4]> {
        let lying = self.limbs();
        let limbs = if progress < PUSH_AT {
            lying.lerp(&Limbs::tucked(), smooth(progress / PUSH_AT))
        } else {
            Limbs::tucked().lerp(&Limbs::standing(), smooth((progress - PUSH_AT) / (1.0 - PUSH_AT)))
        };
        limbs.delta(bone).map(|q| q.0)
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Share of the get-up spent gathering the limbs before the body starts to rise.
const GATHER_SHARE: f32 = 0.12;
/// Moment in the get-up when it crouches over its feet, how high its hips are then and how far
/// behind its feet (metres at scale 1), and how far it leans forward to keep its balance.
const CROUCH_AT: f32 = 0.58;
const CROUCH_HEIGHT: f32 = 0.45;
const CROUCH_BACK: f32 = -0.12;
const CROUCH_LEAN: f32 = 0.75;
/// Moment in the get-up when the limbs are fully tucked and pushing.
const PUSH_AT: f32 = 0.5;

/// Where each limb segment points, in the torso's frame. Index 0 is the left side.
#[derive(Debug, Clone, Copy)]
struct Limbs {
    head: V3,
    arm: [V3; 2],
    forearm: [V3; 2],
    thigh: [V3; 2],
    calf: [V3; 2],
}

impl Limbs {
    fn rest_dir(a: usize, b: usize) -> V3 {
        V3(REST[b]).sub(V3(REST[a])).unit()
    }

    fn standing() -> Self {
        Self {
            head: Self::rest_dir(CHEST, HEAD),
            arm: [
                Self::rest_dir(SHOULDER[0], ELBOW[0]),
                Self::rest_dir(SHOULDER[1], ELBOW[1]),
            ],
            forearm: [
                Self::rest_dir(ELBOW[0], HAND[0]),
                Self::rest_dir(ELBOW[1], HAND[1]),
            ],
            thigh: [
                Self::rest_dir(HIP[0], KNEE[0]),
                Self::rest_dir(HIP[1], KNEE[1]),
            ],
            calf: [
                Self::rest_dir(KNEE[0], FOOT[0]),
                Self::rest_dir(KNEE[1], FOOT[1]),
            ],
        }
    }

    /// Knees up, arms down and forward to push on the floor, head up.
    fn tucked() -> Self {
        let pair = |x: f32, y: f32, z: f32| [V3([x, y, z]).unit(), V3([-x, y, z]).unit()];
        Self {
            head: V3([0.0, 0.95, 0.3]).unit(),
            arm: pair(0.5, -0.5, 0.7),
            forearm: pair(0.2, -1.0, 0.1),
            thigh: pair(0.2, -0.4, 0.9),
            calf: pair(0.1, -0.95, -0.3),
        }
    }

    fn lerp(&self, other: &Self, t: f32) -> Self {
        let pair = |a: [V3; 2], b: [V3; 2]| {
            [a[0].lerp(b[0], t).unit(), a[1].lerp(b[1], t).unit()]
        };
        Self {
            head: self.head.lerp(other.head, t).unit(),
            arm: pair(self.arm, other.arm),
            forearm: pair(self.forearm, other.forearm),
            thigh: pair(self.thigh, other.thigh),
            calf: pair(self.calf, other.calf),
        }
    }

    /// The turn of one bone away from rest, relative to its parent.
    fn delta(&self, bone: BoneId) -> Option<Q> {
        let rest = Self::standing();
        let s = match bone.side {
            Side::Right => 1,
            Side::Left | Side::Centre => 0,
        };
        let swing = |rest: V3, now: V3| Q::arc(rest, now);
        let q = match (bone.joint, bone.side) {
            (Joint::Neck | Joint::Head, _) => swing(rest.head, self.head).half(),
            (Joint::UpperArm, Side::Left | Side::Right) => swing(rest.arm[s], self.arm[s]),
            (Joint::Forearm, Side::Left | Side::Right) => {
                swing(rest.arm[s], self.arm[s]).conj().mul(swing(rest.forearm[s], self.forearm[s]))
            }
            (Joint::Thigh, Side::Left | Side::Right) => swing(rest.thigh[s], self.thigh[s]),
            (Joint::Calf, Side::Left | Side::Right) => {
                swing(rest.thigh[s], self.thigh[s]).conj().mul(swing(rest.calf[s], self.calf[s]))
            }
            _ => return None,
        };
        Some(q.normalized())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(ragdoll: &mut Ragdoll) {
        for _ in 0..(6 * 60) {
            ragdoll.step(1.0 / 60.0);
        }
    }

    fn near(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn a_standing_body_has_no_turn_in_any_joint() {
        let ragdoll = Ragdoll::new(1.0, [0.0, 0.0], 0.0, 7);
        let (rotation, shift) = ragdoll.root(1.0);
        assert!(near(rotation[3].abs(), 1.0, 1e-4), "{rotation:?}");
        assert!(shift.iter().all(|a| a.abs() < 1e-4), "{shift:?}");
        for joint in [
            Joint::Head,
            Joint::UpperArm,
            Joint::Forearm,
            Joint::Thigh,
            Joint::Calf,
        ] {
            for side in [Side::Left, Side::Right] {
                let q = ragdoll.joint_delta(BoneId { joint, side }).unwrap();
                assert!(near(q[3].abs(), 1.0, 1e-3), "{joint:?} {q:?}");
            }
        }
    }

    #[test]
    fn the_body_falls_to_the_floor_and_stays_there() {
        let mut ragdoll = Ragdoll::new(1.0, [0.0, 1.0], 2.0, 7);
        settle(&mut ragdoll);
        assert!(ragdoll.is_still(), "still moving after six seconds");
        for i in 0..POINTS {
            let y = ragdoll.point(i)[1];
            assert!(y >= RADIUS[i] - 1e-3, "point {i} is under the floor: {y}");
            assert!(y < 0.8, "point {i} is still standing at {y}");
        }
    }

    #[test]
    fn a_body_in_water_goes_down_slowly_and_still_reaches_the_bottom() {
        let fall = |water: f32| {
            let mut ragdoll = Ragdoll::new(1.0, [0.0, 1.0], 2.0, 7);
            ragdoll.set_water(water);
            let mut seconds = 0.0;
            while ragdoll.point(HEAD)[1] > 0.4 {
                ragdoll.step(1.0 / 60.0);
                seconds += 1.0 / 60.0;
                assert!(seconds < 10.0, "floats with its head at {}", ragdoll.point(HEAD)[1]);
            }
            seconds
        };
        assert!(fall(2.0) > fall(0.0) * 1.5, "{} s in water, {} s on land", fall(2.0), fall(0.0));
    }

    #[test]
    fn the_torso_never_sinks_into_the_floor_however_it_falls() {
        // Every direction, strength and size: the thick parts stay above the floor,
        // both lying still and on the way down, and while getting up.
        for (n, &(dir, speed, scale)) in [
            ([0.0, 1.0], 1.5, 1.0),
            ([0.0, -1.0], 1.5, 0.95),
            ([1.0, 0.3], 3.0, 1.05),
            ([-1.0, -0.3], 4.0, 1.1),
            ([0.2, -1.0], 0.5, 0.92),
        ]
        .iter()
        .enumerate()
        {
            let mut ragdoll = Ragdoll::new(scale, dir, speed, 11 + n as u32);
            for frame in 0..(7 * 60) {
                ragdoll.step(1.0 / 60.0);
                let (turn, shift) = ragdoll.root(scale);
                for &i in &TORSO {
                    let p = Q(turn).rotate(V3(REST[i]).mul(scale)).0[1] + shift[1];
                    assert!(
                        p >= RADIUS[i] * scale - 1e-3,
                        "case {n} frame {frame}: point {i} at {p}, needs {}",
                        RADIUS[i] * scale
                    );
                }
            }
            for step in 0..=20 {
                let (turn, shift) = ragdoll.get_up_root(step as f32 / 20.0, scale);
                for &i in &TORSO {
                    let p = Q(turn).rotate(V3(REST[i]).mul(scale)).0[1] + shift[1];
                    assert!(p >= RADIUS[i] * scale - 1e-3, "case {n} getting up {step}: point {i} at {p}");
                }
            }
        }
    }

    #[test]
    fn a_shove_pushes_the_head_the_way_it_was_thrown() {
        let mut ragdoll = Ragdoll::new(1.0, [1.0, 0.0], 3.0, 7);
        for _ in 0..30 {
            ragdoll.step(1.0 / 60.0);
        }
        assert!(
            ragdoll.point(HEAD)[0] > ragdoll.point(PELVIS)[0] + 0.03,
            "head {:?} pelvis {:?}",
            ragdoll.point(HEAD),
            ragdoll.point(PELVIS)
        );
    }

    #[test]
    fn the_rods_keep_their_length_while_it_tumbles() {
        let mut ragdoll = Ragdoll::new(1.1, [-1.0, 1.0], 4.0, 7);
        for _ in 0..180 {
            ragdoll.step(1.0 / 60.0);
            for (&(a, b), &length) in RODS.iter().zip(&ragdoll.lengths) {
                let now = ragdoll.pos[a].sub(ragdoll.pos[b]).length();
                assert!(
                    near(now, length, 0.08 * length.max(0.2)),
                    "rod {a}-{b} is {now}, should be {length}"
                );
            }
        }
    }

    #[test]
    fn knees_and_elbows_do_not_bend_the_wrong_way() {
        let mut ragdoll = Ragdoll::new(1.0, [0.3, 1.0], 3.0, 7);
        for _ in 0..240 {
            ragdoll.step(1.0 / 60.0);
        }
        let (_, _, forward) = ragdoll.torso();
        for side in 0..2 {
            let middle = ragdoll.pos[HIP[side]].add(ragdoll.pos[FOOT[side]]).mul(0.5);
            assert!(
                ragdoll.pos[KNEE[side]].sub(middle).dot(forward) > -0.06,
                "knee {side} hyperextended"
            );
            let middle = ragdoll.pos[SHOULDER[side]]
                .add(ragdoll.pos[HAND[side]])
                .mul(0.5);
            assert!(
                ragdoll.pos[ELBOW[side]].sub(middle).dot(forward) < 0.06,
                "elbow {side} hyperextended"
            );
        }
    }

    #[test]
    fn the_torso_ends_up_lying_down() {
        let mut ragdoll = Ragdoll::new(1.0, [0.0, 1.0], 3.5, 7);
        settle(&mut ragdoll);
        let (_, up, _) = ragdoll.torso();
        assert!(up.0[1].abs() < 0.6, "torso still upright: {:?}", up.0);
    }

    #[test]
    fn the_root_follows_the_pelvis_and_the_limbs_have_moved() {
        let mut ragdoll = Ragdoll::new(1.0, [0.0, 1.0], 3.0, 7);
        for _ in 0..90 {
            ragdoll.step(1.0 / 60.0);
        }
        let (rotation, shift) = ragdoll.root(1.0);
        let landed = Q(rotation).rotate(V3(REST[PELVIS])).add(V3(shift));
        for k in 0..3 {
            assert!(near(landed.0[k], ragdoll.point(PELVIS)[k], 1e-3));
        }
        let moved = [Joint::UpperArm, Joint::Thigh, Joint::Calf, Joint::Forearm]
            .into_iter()
            .filter_map(|joint| {
                ragdoll.joint_delta(BoneId {
                    joint,
                    side: Side::Left,
                })
            })
            .any(|q| q[3].abs() < 0.995);
        assert!(moved, "no limb turned away from its rest pose");
    }

    #[test]
    fn quaternions_turn_vectors_the_right_way() {
        let a = V3([0.0, 1.0, 0.0]);
        let b = V3([0.0, 0.0, 1.0]);
        let r = Q::arc(a, b).rotate(a);
        assert!(near(r.0[2], 1.0, 1e-5) && near(r.0[1], 0.0, 1e-5));
        let opposite = Q::arc(a, V3([0.0, -1.0, 0.0])).rotate(a);
        assert!(near(opposite.0[1], -1.0, 1e-4));
        let basis = Q::from_basis(V3([0.0, 1.0, 0.0]), V3([-1.0, 0.0, 0.0]), V3([0.0, 0.0, 1.0]));
        let x = basis.rotate(V3([1.0, 0.0, 0.0]));
        assert!(near(x.0[1], 1.0, 1e-5), "{:?}", x.0);
        let back = Q::arc(a, b).conj().mul(Q::arc(a, b));
        assert!(near(back.0[3], 1.0, 1e-5));
    }
}
