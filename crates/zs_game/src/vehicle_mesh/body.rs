//! Cars, vans and pickups: a body lofted along its length with the wheel arches cut out, a cab on
//! top, and the parts that tell one model from the next.

use std::f32::consts::TAU;

use bevy::prelude::*;
use zs_core::{Class, Spec};

use super::shapes::{Build, Face, Skin, at, half_turn};
use super::wheel_radius;

/// The glass house on the body. Lengths are shares of half the vehicle's, 1 at the nose.
struct Cab {
    /// Where the back and the front window stand on the body.
    foot: [f32; 2],
    roof: [f32; 2],
    /// Height of the roof's edge in metres, and how far each side leans in on the way up.
    high: f32,
    tuck: f32,
    /// The panes along each side, across the front and across the back, as shares.
    side: &'static [(f32, f32)],
    front: &'static [(f32, f32)],
    back: &'static [(f32, f32)],
}

struct Shape {
    sill: f32,
    /// The top edge of the body from tail to nose: (share, metres).
    deck: Vec<(f32, f32)>,
    cab: Cab,
    /// How far the body draws in toward the tail and the nose, in metres a side.
    taper: [f32; 2],
    /// How round the shoulder is: 1 on a car, less on a van.
    shoulder: f32,
    bumper: Skin,
    round_lamps: bool,
}

const ONE: &[(f32, f32)] = &[(0.05, 0.95)];
const TWO_DOORS: &[(f32, f32)] = &[(0.10, 0.42), (0.47, 0.93)];
const FOUR_DOORS: &[(f32, f32)] = &[(0.07, 0.20), (0.235, 0.54), (0.585, 0.94)];
const CAB_DOOR: &[(f32, f32)] = &[(0.10, 0.92)];
const CREW: &[(f32, f32)] = &[(0.07, 0.46), (0.52, 0.94)];

fn shape(spec: &Spec) -> Shape {
    let h = spec.height;
    // Heights in the lists are shares of the whole height.
    let deck = |points: &[(f32, f32)]| points.iter().map(|&(u, y)| (u, y * h)).collect::<Vec<_>>();
    let cab = |foot, roof, high: f32, tuck, side, front, back| Cab { foot, roof, high: high * h, tuck, side, front, back };
    let car = |points, cab| Shape { sill: 0.21, deck: deck(points), cab, taper: [0.09, 0.12], shoulder: 1.0, bumper: Skin::Paint, round_lamps: false };
    let van = |points, cab| Shape { sill: 0.27, deck: deck(points), cab, taper: [0.02, 0.10], shoulder: 0.3, bumper: Skin::Trim, round_lamps: false };
    let truck = |points, cab| Shape { sill: 0.34, deck: deck(points), cab, taper: [0.02, 0.08], shoulder: 0.6, bumper: Skin::Metal, round_lamps: false };
    match spec.name {
        "Hatchback" => car(
            &[(-1.0, 0.56), (-0.95, 0.63), (0.42, 0.62), (0.68, 0.585), (0.9, 0.53), (1.0, 0.455)],
            cab([-0.95, 0.42], [-0.74, 0.08], 0.965, 0.13, TWO_DOORS, ONE, ONE),
        ),
        "SUV" => Shape {
            sill: 0.30,
            bumper: Skin::Trim,
            ..car(
                &[(-1.0, 0.52), (-0.96, 0.59), (0.40, 0.59), (0.66, 0.575), (0.92, 0.53), (1.0, 0.45)],
                cab([-0.96, 0.40], [-0.86, 0.12], 0.945, 0.11, FOUR_DOORS, ONE, ONE),
            )
        },
        "Coupe" => Shape {
            bumper: Skin::Metal,
            round_lamps: true,
            ..car(
                &[(-1.0, 0.57), (-0.96, 0.67), (-0.8, 0.665), (0.24, 0.655), (0.6, 0.635), (0.93, 0.59), (1.0, 0.50)],
                cab([-0.80, 0.24], [-0.30, -0.06], 0.965, 0.15, TWO_DOORS, ONE, ONE),
            )
        },
        "Sports" => Shape {
            sill: 0.15,
            ..car(
                &[(-1.0, 0.60), (-0.95, 0.72), (-0.6, 0.72), (0.0, 0.66), (0.34, 0.66), (0.6, 0.655), (0.86, 0.53), (1.0, 0.40)],
                cab([-0.66, 0.38], [-0.20, 0.02], 0.965, 0.19, &[(0.38, 0.92)], ONE, ONE),
            )
        },
        "Panel van" => van(
            &[(-1.0, 0.42), (-0.985, 0.47), (0.62, 0.47), (0.85, 0.42), (0.96, 0.37), (1.0, 0.30)],
            cab([-0.985, 0.64], [-0.965, 0.32], 0.955, 0.10, &[(0.785, 0.95)], ONE, &[(0.10, 0.46), (0.54, 0.90)]),
        ),
        "Minibus" => van(
            &[(-1.0, 0.41), (-0.985, 0.46), (0.66, 0.46), (0.86, 0.41), (0.96, 0.36), (1.0, 0.29)],
            cab(
                [-0.985, 0.68],
                [-0.95, 0.38],
                0.95,
                0.10,
                &[(0.03, 0.19), (0.21, 0.38), (0.40, 0.57), (0.59, 0.76), (0.80, 0.95)],
                ONE,
                ONE,
            ),
        ),
        "Camper" => van(
            &[(-1.0, 0.36), (-0.985, 0.40), (0.62, 0.40), (0.84, 0.36), (0.96, 0.32), (1.0, 0.26)],
            cab([-0.1, 0.64], [-0.1, 0.36], 0.75, 0.08, &[(0.46, 0.93)], ONE, &[]),
        ),
        "Delivery" => van(
            &[(-1.0, 0.36), (-0.985, 0.38), (0.62, 0.40), (0.84, 0.37), (0.96, 0.33), (1.0, 0.27)],
            cab([0.20, 0.70], [0.20, 0.46], 0.78, 0.08, &[(0.14, 0.92)], ONE, &[]),
        ),
        "Old van" => Shape {
            bumper: Skin::Metal,
            round_lamps: true,
            taper: [0.07, 0.12],
            ..van(
                &[(-1.0, 0.42), (-0.97, 0.50), (0.93, 0.50), (0.985, 0.46), (1.0, 0.36)],
                cab(
                    [-0.95, 0.95],
                    [-0.88, 0.76],
                    0.93,
                    0.13,
                    &[(0.04, 0.25), (0.28, 0.50), (0.53, 0.75), (0.79, 0.96)],
                    &[(0.05, 0.48), (0.52, 0.95)],
                    &[(0.18, 0.82)],
                ),
            )
        },
        "Work pickup" => truck(
            &[(-1.0, 0.55), (0.30, 0.56), (0.60, 0.555), (0.92, 0.52), (1.0, 0.44)],
            cab([-0.24, 0.32], [-0.20, 0.08], 0.955, 0.12, CAB_DOOR, ONE, ONE),
        ),
        "Old pickup" => Shape {
            round_lamps: true,
            shoulder: 1.1,
            ..truck(
                &[(-1.0, 0.54), (-0.22, 0.54), (-0.2, 0.57), (0.32, 0.59), (0.62, 0.60), (0.9, 0.575), (1.0, 0.48)],
                cab([-0.20, 0.30], [-0.15, 0.13], 0.955, 0.14, CAB_DOOR, ONE, &[(0.2, 0.8)]),
            )
        },
        "4x4 pickup" => Shape {
            sill: 0.46,
            bumper: Skin::Trim,
            ..truck(
                &[(-1.0, 0.585), (0.36, 0.59), (0.62, 0.59), (0.92, 0.55), (1.0, 0.47)],
                cab([-0.36, 0.38], [-0.32, 0.14], 0.955, 0.12, CREW, ONE, ONE),
            )
        },
        "Small pickup" => Shape {
            sill: 0.30,
            bumper: Skin::Trim,
            ..truck(
                &[(-1.0, 0.56), (0.32, 0.57), (0.62, 0.56), (0.9, 0.52), (1.0, 0.43)],
                cab([-0.24, 0.34], [-0.19, 0.06], 0.955, 0.12, CAB_DOOR, ONE, ONE),
            )
        },
        "Heavy duty" => Shape {
            sill: 0.44,
            ..truck(
                &[(-1.0, 0.56), (0.34, 0.575), (0.60, 0.585), (0.95, 0.565), (1.0, 0.50)],
                cab([-0.34, 0.35], [-0.30, 0.15], 0.955, 0.10, CREW, ONE, ONE),
            )
        },
        // The sedan, and whatever has no shape of its own yet.
        _ => car(
            &[(-1.0, 0.55), (-0.96, 0.655), (-0.66, 0.655), (0.34, 0.63), (0.62, 0.60), (0.9, 0.545), (1.0, 0.46)],
            cab([-0.68, 0.36], [-0.36, 0.05], 0.965, 0.14, FOUR_DOORS, ONE, ONE),
        ),
    }
}

/// How far the side is inside the widest place, by the share of the way from sill to deck.
const SECTION: [(f32, f32); 6] = [(0.0, 0.075), (0.12, 0.022), (0.48, 0.0), (0.80, 0.03), (0.93, 0.062), (1.0, 0.115)];
/// Where the corners across the bonnet and boot are, as shares of its half width.
const ACROSS: [f32; 5] = [-1.0, -0.72, 0.0, 0.72, 1.0];

fn between(points: &[(f32, f32)], at: f32) -> f32 {
    let i = points.partition_point(|p| p.0 < at).clamp(1, points.len() - 1);
    let (a, b) = (points[i - 1], points[i]);
    a.1 + (b.1 - a.1) * ((at - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
}

/// The body of one model: its size, shape, and where its surface is.
struct Body<'a> {
    spec: &'a Spec,
    shape: Shape,
    /// Half its length and width.
    l: f32,
    w: f32,
    arch: f32,
}

impl Body<'_> {
    fn deck(&self, ahead: f32) -> f32 {
        between(&self.shape.deck, ahead / self.l)
    }

    /// Half the width at the widest height.
    fn half(&self, ahead: f32) -> f32 {
        let end = usize::from(ahead > 0.0);
        let far = ((ahead.abs() / self.l - 0.45) / 0.55).max(0.0);
        // Round corners, seen from above.
        let corner = if self.shape.shoulder < 0.5 && end == 0 { 0.06 } else { 0.16 };
        let near = (corner - (self.l - ahead.abs())).clamp(0.0, corner);
        self.w - self.shape.taper[end] * far * far - (corner - (corner * corner - near * near).max(0.0).sqrt())
    }

    /// The side at this height: how far it is from the middle.
    fn side(&self, ahead: f32, up: f32) -> f32 {
        let share = (up - self.shape.sill) / (self.deck(ahead) - self.shape.sill);
        let mut inset = between(&SECTION, share.clamp(0.0, 1.0)) * self.shape.shoulder;
        // The lip round a wheel arch.
        let wheel = self.spec.wheelbase / 2.0 * ahead.signum();
        let from = (ahead - wheel).hypot(up - wheel_radius(self.spec)) - self.arch;
        inset -= 0.022 * (1.0 - (from / 0.10).abs()).max(0.0);
        self.half(ahead) - inset
    }

    /// The lowest edge of the side: the sill, or the arch over a wheel.
    fn bottom(&self, ahead: f32) -> f32 {
        let from = ahead.abs() - self.spec.wheelbase / 2.0;
        if from.abs() > self.arch {
            return self.shape.sill;
        }
        let arch = wheel_radius(self.spec) + (self.arch * self.arch - from * from).max(0.0).sqrt();
        arch.min(self.deck(ahead) - 0.05)
    }

    /// Where along its length the body has a cross-section.
    fn stations(&self) -> Vec<f32> {
        let l = self.l;
        let mut fixed = vec![-l, -l + 0.03, -l + 0.09, -l + 0.17, l - 0.17, l - 0.09, l - 0.03, l];
        for wheel in [-1.0, 1.0].map(|end| end * self.spec.wheelbase / 2.0) {
            fixed.extend(half_turn(7).map(|turn| wheel + turn.cos() * self.arch));
            fixed.extend([wheel - self.arch - 0.002, wheel + self.arch + 0.002]);
        }
        fixed.extend(self.shape.cab.foot.map(|u| u * l));
        let mut all = fixed.clone();
        for &(u, _) in &self.shape.deck {
            if fixed.iter().all(|f| (f - u * l).abs() > 0.05) {
                all.push(u * l);
            }
        }
        all.sort_by(f32::total_cmp);
        let gaps: Vec<f32> = all.windows(2).filter(|w| w[1] - w[0] > 0.55).map(|w| f32::midpoint(w[0], w[1])).collect();
        all.extend(gaps);
        all.sort_by(f32::total_cmp);
        all
    }

    fn crown(&self) -> f32 {
        if self.shape.shoulder < 0.5 { 0.05 } else { 0.035 }
    }

    /// The cross-section at `ahead`, from the left sill over the top to the right one.
    fn section(&self, ahead: f32) -> Vec<Vec3> {
        let (low, deck) = (self.bottom(ahead), self.deck(ahead));
        let sill = self.shape.sill;
        let mut right: Vec<Vec3> = SECTION
            .iter()
            .map(|&(share, _)| {
                let up = low.max(sill) + (deck - low) * share;
                at(self.side(ahead, up), up, ahead)
            })
            .collect();
        let edge = self.side(ahead, deck);
        let top = ACROSS[1..4].iter().map(|&a| at(a * edge, deck + self.crown() * (1.0 - a * a), ahead));
        let mut all: Vec<Vec3> = right.iter().map(|p| Vec3::new(-p.x, p.y, p.z)).collect();
        all.extend(top);
        right.reverse();
        all.extend(right);
        all
    }

    /// Where the open bed of a pickup ends, against the cab.
    fn bed(&self) -> Option<f32> {
        (self.spec.class == Class::Pickup).then_some(self.shape.cab.foot[0] * self.l)
    }

    fn loft(&self, b: &mut Build) {
        let stations = self.stations();
        let rows: Vec<Vec<Vec3>> = stations.iter().map(|&s| self.section(s)).collect();
        let [tail, nose] = self.shape.cab.foot.map(|u| u * self.l);
        let bed = self.bed();
        let middle = at(0.0, self.shape.sill + 0.15, 0.0);
        let on_deck = SECTION.len() - 1..SECTION.len() + ACROSS.len() - 2;
        b.sheet(&rows, Face::From(middle), |i, j| {
            let here = f32::midpoint(stations[i], stations[i + 1]);
            if on_deck.contains(&j) {
                if bed.is_some_and(|end| here < end) {
                    return None;
                }
                if (tail..nose).contains(&here) {
                    // The dark inside of the cab, seen where the glass is gone.
                    return Some(Skin::Seat);
                }
            }
            Some(Skin::Paint)
        });
        for (row, end) in [(&rows[0], -1.0), (&rows[rows.len() - 1], 1.0)] {
            let centre = row.iter().sum::<Vec3>() / row.len() as f32;
            let mut ring = row.clone();
            ring.push(row[0]);
            b.sheet(&[ring.clone(), vec![centre; ring.len()]], Face::From(centre - at(0.0, 0.0, end)), |_, _| Some(Skin::Paint));
        }
        // Inside the arches, and the dark underside that closes them.
        let r = wheel_radius(self.spec);
        for wheel in [-1.0, 1.0].map(|end| end * self.spec.wheelbase / 2.0) {
            for side in [-1.0, 1.0] {
                let liner = |x: f32| {
                    half_turn(7)
                        .map(|turn| {
                            let (ahead, up) = (wheel + turn.cos() * self.arch, r + turn.sin() * self.arch);
                            at(side * (self.side(ahead, up) - x), up.min(self.deck(ahead) - 0.05), ahead)
                        })
                        .collect::<Vec<Vec3>>()
                };
                b.sheet(&[liner(0.0), liner(0.34)], Face::To(at(side * (self.w - 0.2), r, wheel)), |_, _| Some(Skin::Trim));
            }
            b.tube(Skin::Trim, &[at(-self.w + 0.2, r, wheel), at(self.w - 0.2, r, wheel)], 0.05, 6);
        }
        let inner = self.w - 0.33;
        let under = self.shape.sill + 0.03;
        b.chunk(Skin::Trim, at(-inner, under, -self.l + 0.12), at(inner, (r + self.arch).min(self.deck(self.l - 0.12) - 0.03), self.l - 0.12), 0.0);
        let pipe = -self.w * 0.55;
        b.tube(Skin::Metal, &[at(pipe, under - 0.02, -0.2 * self.l), at(pipe, under - 0.02, -self.l - 0.03)], 0.03, 7);
    }

    /// One wall of the cab between four corners (low left, low right, high right, high left), its
    /// panes in glass and the rest in paint.
    fn wall(b: &mut Build, q: [Vec3; 4], bulge: Vec3, panes: &[(f32, f32)], low: f32) {
        let mut across = vec![0.0, 1.0];
        across.extend(panes.iter().flat_map(|p| [p.0, p.1]));
        across.sort_by(f32::total_cmp);
        let gaps: Vec<f32> = across.windows(2).filter(|w| w[1] - w[0] > 0.45).flat_map(|w| [0.25, 0.5, 0.75].map(|t| w[0] + (w[1] - w[0]) * t)).collect();
        across.extend(gaps);
        across.sort_by(f32::total_cmp);
        let up = [0.0, low, 0.5, 0.88, 1.0];
        let rows: Vec<Vec<Vec3>> = across
            .iter()
            .map(|&s| {
                up.iter()
                    .map(|&t| {
                        let (foot, head) = (q[0].lerp(q[1], s), q[3].lerp(q[2], s));
                        foot.lerp(head, t) + bulge * (4.0 * s * (1.0 - s)).sqrt().min(1.0) * (0.75 + t * (1.0 - t))
                    })
                    .collect()
            })
            .collect();
        let middle = (q[0] + q[1] + q[2] + q[3]) / 4.0;
        b.sheet(&rows, Face::From(middle - bulge * 9.0), |i, j| {
            let s = f32::midpoint(across[i], across[i + 1]);
            let pane = panes.iter().any(|p| (p.0..p.1).contains(&s)) && (j == 1 || j == 2);
            Some(if pane { Skin::Glass } else { Skin::Paint })
        });
    }

    /// The four roof corners' half widths, and the cab on them.
    fn cab(&self, b: &mut Build) {
        let c = &self.shape.cab;
        let [tail, nose] = c.foot.map(|u| u * self.l);
        let [back, front] = c.roof.map(|u| u * self.l);
        let foot = |ahead: f32| self.side(ahead, self.deck(ahead)) + 0.012;
        let (ft, fn_) = (foot(tail), foot(nose));
        let (rt, rn) = (ft - c.tuck, fn_ - c.tuck);
        let (yt, yn) = (self.deck(tail) - 0.015, self.deck(nose) - 0.015);
        let low = |s: f32| [at(s * ft, yt, tail), at(s * fn_, yn, nose)];
        let high = |s: f32| [at(s * rt, c.high - 0.02, back), at(s * rn, c.high - 0.02, front)];
        for s in [-1.0, 1.0] {
            let ([a, d], [p, q]) = (low(s), high(s));
            Self::wall(b, [a, d, q, p], Vec3::X * s * 0.022, c.side, 0.07);
        }
        let ([la, ld], [lp, lq]) = (low(-1.0), high(-1.0));
        let ([ra, rd], [rp, rq]) = (low(1.0), high(1.0));
        let flat = self.shape.shoulder < 0.5;
        Self::wall(b, [ld, rd, rq, lq], at(0.0, 0.0, if flat { 0.07 } else { 0.10 }), c.front, 0.05);
        Self::wall(b, [la, ra, rp, lp], at(0.0, 0.0, if flat { -0.012 } else { -0.05 }), c.back, 0.12);
        // The roof: flat in the middle, rolled over at the edges.
        let steps = [0.0, 0.06, 0.2, 0.5, 0.8, 0.94, 1.0];
        let roll = |s: f32| 1.0 - (2.0 * s - 1.0).abs().powi(5);
        let rows: Vec<Vec<Vec3>> = steps
            .iter()
            .map(|&s| {
                steps
                    .iter()
                    .map(|&t| {
                        let (l, r) = (lp.lerp(lq, s), rp.lerp(rq, s));
                        let bow = (4.0 * t * (1.0 - t)).sqrt() * ((s - 0.5) * 2.0).powi(5) * if flat { 0.06 } else { 0.08 };
                        l.lerp(r, t) + Vec3::Y * (0.02 + (self.spec.height - c.high).max(0.03).min(0.09)) * (roll(s) * roll(t)).powf(0.7) + at(0.0, 0.0, bow)
                    })
                    .collect()
            })
            .collect();
        b.sheet(&rows, Face::From(at(0.0, 0.0, (back + front) / 2.0)), |_, _| Some(if self.spec.name == "Old van" { Skin::Cream } else { Skin::Paint }));
        self.inside(b, tail, nose, yn);
        // Mirrors.
        for s in [-1.0, 1.0] {
            let (x, up, ahead) = (s * (fn_ + 0.01), yn + 0.10, nose - 0.20 - 0.14 * (nose - front));
            b.tube(Skin::Trim, &[at(x - s * 0.05, up - 0.06, ahead), at(x + s * 0.09, up, ahead)], 0.014, 5);
            let tall = if flat { 0.13 } else { 0.065 };
            b.lens(if flat { Skin::Trim } else { Skin::Paint }, at(x + s * 0.13, up + tall * 0.4, ahead), Vec3::X * 0.09, Vec3::Y * tall, at(0.0, 0.0, 0.07), 0.6);
            let (glass, high) = (at(x + s * 0.13, up + tall * 0.4, ahead - 0.044), Vec3::Y * tall * 0.8);
            b.plate(Skin::Metal, [glass - high - Vec3::X * 0.07, glass - high + Vec3::X * 0.07, glass + high + Vec3::X * 0.07, glass + high - Vec3::X * 0.07], at(glass.x, glass.y, 99.0));
        }
    }

    /// Dashboard, seats and wheel: seen when the glass is out.
    fn inside(&self, b: &mut Build, tail: f32, nose: f32, belt: f32) {
        let wide = self.w - 0.24;
        let dash = nose - 0.42;
        b.chunk(Skin::Trim, at(-wide, belt - 0.1, dash), at(wide, belt + 0.05, dash + 0.3), 0.05);
        for x in [-0.36, 0.36] {
            let seat = (dash - 0.78).max(tail + 0.22);
            b.chunk(Skin::Seat, at(x - 0.22, belt - 0.1, seat - 0.06), at(x + 0.22, belt + 0.18, seat + 0.06), 0.05);
            b.chunk(Skin::Seat, at(x - 0.11, belt + 0.2, seat - 0.05), at(x + 0.11, belt + 0.32, seat + 0.03), 0.04);
        }
        let hub = at(-0.36, belt + 0.06, dash - 0.12);
        let ring: Vec<Vec3> = (0..=8).map(|k| (k as f32 / 8.0 * TAU).sin_cos()).map(|(s, c)| hub + at(c * 0.17, s * 0.15, s * 0.07)).collect();
        b.tube(Skin::Trim, &ring, 0.014, 3);
    }

    /// A thin dark line on the side: the gap round a door.
    fn seam(&self, b: &mut Build, points: &[(f32, f32)], wide: f32, skin: Skin, off: f32) {
        for pair in points.windows(2) {
            let ((a, ya), (c, yc)) = (pair[0], pair[1]);
            let long = Vec2::new(c - a, yc - ya);
            let across = long.perp().normalize_or_zero() * wide / 2.0;
            // Upright lines follow the curve of the side.
            let step = if long.y.abs() > long.x.abs() { 0.09 } else { 0.35 };
            let steps = (long.length() / step).ceil() as usize;
            for s in [-1.0, 1.0] {
                let p = |t: f32, k: f32| {
                    let (u, y) = (a + long.x * t + across.x * k, ya + long.y * t + across.y * k);
                    at(s * (self.side(u, y) + off), y, u)
                };
                let rows: Vec<Vec<Vec3>> = (0..=steps).map(|i| i as f32 / steps as f32).map(|t| vec![p(t, -1.0), p(t, 1.0)]).collect();
                b.sheet(&rows, Face::From(at(0.0, ya, a)), |_, _| Some(skin));
            }
        }
    }

    fn doors(&self, b: &mut Build) {
        let c = &self.shape.cab;
        let [tail, nose] = c.foot.map(|u| u * self.l);
        let low = self.shape.sill + 0.09;
        let door = |b: &mut Build, from: f32, to: f32| {
            let (ya, yb) = (self.deck(from) - 0.01, self.deck(to) - 0.01);
            let clear = |u: f32| self.bottom(u).max(low) + 0.03;
            self.seam(b, &[(from, ya), (from, clear(from)), (to, clear(to)), (to, yb)], 0.014, Skin::Trim, 0.006);
            // Handle.
            let (u, y) = (from + 0.13, ya - 0.13);
            for s in [-1.0, 1.0] {
                let x = self.side(u, y);
                b.chunk(Skin::Trim, at(s * (x - 0.01), y - 0.014, u - 0.075), at(s * (x + 0.024), y + 0.014, u + 0.075), 0.012);
            }
        };
        let pillar = |share: f32| tail + (nose - tail) * share;
        let front_wheel = self.spec.wheelbase / 2.0 - self.arch - 0.05;
        let ahead = (nose - 0.12).min(front_wheel);
        match self.spec.name {
            "Sedan" | "SUV" => {
                door(b, pillar(0.56), ahead);
                door(b, pillar(0.22).max(-front_wheel + 0.02), pillar(0.55));
            }
            "4x4 pickup" | "Heavy duty" => {
                door(b, pillar(0.49), ahead);
                door(b, tail + 0.06, pillar(0.48));
            }
            _ if self.spec.class == Class::Pickup => door(b, tail + 0.06, ahead),
            _ if self.spec.class == Class::Van => {
                door(b, if self.spec.name == "Delivery" { tail + 0.05 } else { (ahead - 1.0).max(tail) }, ahead);
                if self.spec.name != "Delivery" && self.spec.name != "Camper" {
                    // The sliding door and its rail.
                    door(b, (ahead - 2.05).max(0.03 - front_wheel), ahead - 1.04);
                    let y = self.deck(0.0) - 0.05;
                    self.seam(b, &[(-self.l * 0.86, y), (ahead - 1.3, y)], 0.03, Skin::Trim, 0.004);
                }
            }
            _ => door(b, pillar(0.45), ahead),
        }
        // The gap round the bonnet.
        let l = self.l;
        let mut line: Vec<f32> = self.stations().into_iter().filter(|u| (nose + 0.05..l * 0.95).contains(u)).collect();
        line.dedup_by(|a, b| (*a - *b).abs() < 0.02);
        let top = |share: f32, u: f32| at(share * self.side(u, self.deck(u)), self.deck(u) + self.crown() * (1.0 - share * share) + 0.004, u);
        for s in [-0.72, 0.72] {
            let rows: Vec<Vec<Vec3>> = line.iter().map(|&u| vec![top(s, u) - Vec3::X * 0.006, top(s, u) + Vec3::X * 0.006]).collect();
            if rows.len() > 1 {
                b.sheet(&rows, Face::From(Vec3::ZERO), |_, _| Some(Skin::Trim));
            }
        }
    }

    /// A bar round one end: the bumper.
    fn bumper(&self, b: &mut Build, end: f32, low: f32, high: f32, skin: Skin) {
        let l = self.l;
        let arch = l - self.spec.wheelbase / 2.0 - self.arch - 0.03;
        let mut path: Vec<(f32, f32)> = [arch.min(0.42), 0.22, 0.12, 0.05].iter().map(|d| (self.half(end * (l - d)), l - d)).collect();
        let edge = self.half(end * l);
        path.extend([1.0, 0.6, 0.2].map(|x| (edge * x, l + 0.045 * (1.0 - x * x))));
        let all: Vec<(f32, f32)> = path.iter().copied().chain(path.iter().rev().map(|&(x, u)| (-x, u))).collect();
        let rows: Vec<Vec<Vec3>> = (0..all.len())
            .map(|i| {
                let (a, c) = (all[i.saturating_sub(1)], all[(i + 1).min(all.len() - 1)]);
                let out = Vec2::new(c.1 - a.1, a.0 - c.0).normalize_or_zero() * -1.0;
                let out = if out.dot(Vec2::new(all[i].0, all[i].1)) < 0.0 { -out } else { out };
                [(-0.03, 0.0), (0.035, 0.12), (0.05, 0.5), (0.035, 0.88), (-0.03, 1.0)]
                    .map(|(off, t)| at(all[i].0 + out.x * off, low + (high - low) * t, end * (all[i].1 + out.y * off)))
                    .to_vec()
            })
            .collect();
        b.sheet(&rows, Face::From(at(0.0, (low + high) / 2.0, 0.0)), |_, _| Some(skin));
    }

    /// Lamps, grille, bumpers and number plates.
    fn ends(&self, b: &mut Build) {
        let (l, w) = (self.l, self.w);
        let s = &self.shape;
        let (nose, tail) = (self.deck(l), self.deck(-l));
        let truck = self.spec.class == Class::Pickup;
        let (low, high) = (s.sill + 0.02, s.sill + if truck || s.shoulder < 0.5 { 0.24 } else { 0.27 });
        self.bumper(b, 1.0, low, high, s.bumper);
        self.bumper(b, -1.0, low, high, s.bumper);
        if s.bumper == Skin::Paint {
            // The air intake under the number plate.
            b.chunk(Skin::Trim, at(-w * 0.55, low + 0.02, l), at(w * 0.55, low + 0.10, l + 0.082), 0.02);
        }
        // Between the bumper and the bonnet.
        let (floor, roof) = (high + 0.015, nose + 0.01);
        let (middle, tall) = ((floor + roof) / 2.0, (roof - floor) / 2.0);
        let lamp = if s.round_lamps { tall.min(0.095) } else { 0.15 };
        let across = w - s.taper[1] - if s.round_lamps { 0.27 } else { 0.31 };
        for side in [-1.0, 1.0] {
            let square = if s.round_lamps { 1.0 } else { 0.55 };
            let out = at(side * 0.012, 0.004, 0.022);
            let right = Vec3::new(1.0, 0.0, side * 0.32) * lamp;
            let up = Vec3::Y * if s.round_lamps { lamp } else { tall.min(0.085) };
            let centre = at(side * across, middle, l - 0.012);
            b.lens(Skin::Metal, centre, right * 1.14, up * 1.16, out * 0.7, square);
            b.lens(Skin::Head, centre + out * 0.5, right, up, out, square);
        }
        let grille = across - lamp - 0.05;
        if self.spec.name == "Old van" {
            b.lens(Skin::Metal, at(0.0, middle + 0.06, l + 0.0), Vec3::X * 0.13, Vec3::Y * 0.13, at(0.0, 0.0, 0.03), 1.0);
        } else {
            b.chunk(Skin::Trim, at(-grille, middle - tall * 0.8, l - 0.05), at(grille, middle + tall * 0.8, l + 0.014), 0.02);
            let bars = if truck { 3 } else { 2 };
            for i in 0..bars {
                let y = middle + tall * 1.2 * ((i as f32 + 0.5) / bars as f32 - 0.5);
                b.chunk(Skin::Metal, at(-grille + 0.03, y - 0.008, l), at(grille - 0.03, y + 0.008, l + 0.026), 0.008);
            }
        }
        // Tail lamps: upright on vans and pickups, wide on cars.
        let upright = truck || s.shoulder < 0.5 || self.spec.name == "SUV" || self.spec.name == "Hatchback";
        let (wide, tall) = if s.round_lamps { (0.07, 0.07) } else if upright { (0.055, 0.14) } else { (0.17, 0.06) };
        let y = (tail - tall - 0.05).max(high + tall + 0.02);
        let x = self.half(-l) - s.shoulder * 0.05 - wide - 0.02;
        for side in [-1.0, 1.0] {
            let centre = at(side * x, y, -l + 0.006);
            b.lens(Skin::Trim, centre, Vec3::X * (wide + 0.012), Vec3::Y * (tall + 0.012), at(0.0, 0.0, -0.012), 0.5);
            b.lens(Skin::Tail, centre, Vec3::X * wide, Vec3::Y * tall, at(0.0, 0.0, -0.03), if s.round_lamps { 1.0 } else { 0.5 });
        }
        for (end, y) in [(1.0, (low + high) / 2.0), (-1.0, (y - 0.02).min(high + 0.14))] {
            let ahead = if end > 0.0 { l + 0.09 } else { -l - 0.004 };
            b.chunk(Skin::Plate, at(-0.23, y - 0.055, ahead), at(0.23, y + 0.055, ahead + end * 0.012), 0.006);
            b.chunk(Skin::Trim, at(-0.17, y - 0.022, ahead + end * 0.012), at(0.17, y + 0.022, ahead + end * 0.0135), 0.0);
        }
    }

    /// The open bed of a pickup.
    fn load_bed(&self, b: &mut Build, end: f32) {
        let (l, r) = (self.l, wheel_radius(self.spec));
        let floor = self.shape.sill + 0.28;
        let inner = self.w - 0.13;
        let rail = |ahead: f32| self.deck(ahead);
        b.plate(Skin::Trim, [at(-inner, floor, -l + 0.05), at(inner, floor, -l + 0.05), at(inner, floor, end), at(-inner, floor, end)], Vec3::ZERO);
        for s in [-1.0, 1.0] {
            // Inner skin, the rail on top, and the box over the wheel.
            let (near, far) = (-l + 0.05, end);
            b.plate(
                Skin::Paint,
                [at(s * inner, floor, near), at(s * inner, floor, far), at(s * inner, rail(far), far), at(s * inner, rail(near), near)],
                at(s * 9.0, floor, 0.0),
            );
            b.chunk(Skin::Trim, at(s * (inner - 0.01), rail(near) - 0.012, near), at(s * (self.side(-l * 0.5, rail(-l * 0.5)) + 0.025), rail(far) + 0.022, far), 0.015);
            let wheel = -self.spec.wheelbase / 2.0;
            b.chunk(Skin::Trim, at(s * inner, floor - 0.02, wheel - self.arch), at(s * (inner - 0.22), (r + self.arch + 0.03).min(rail(wheel) - 0.06), wheel + self.arch), 0.06);
        }
        // Tailgate and the wall behind the cab.
        b.chunk(Skin::Paint, at(-inner, floor, -l + 0.01), at(inner, rail(-l), -l + 0.06), 0.012);
        b.plate(Skin::Paint, [at(-inner, floor, end), at(inner, floor, end), at(inner, rail(end) + 0.03, end), at(-inner, rail(end) + 0.03, end)], at(0.0, floor, 9.0));
        for i in 0..4 {
            let x = (i as f32 / 3.0 * 2.0 - 1.0) * (inner - 0.32);
            b.chunk(Skin::Trim, at(x - 0.03, floor, -l + 0.08), at(x + 0.03, floor + 0.018, end - 0.03), 0.0);
        }
    }

    /// The box of a camper or a delivery truck.
    fn coach(&self, b: &mut Build, from: f32, to: f32, low: f32) {
        b.chunk(Skin::Cream, at(-self.w, low, from), at(self.w, self.spec.height, to), 0.07);
    }

    /// What only this model has.
    fn extras(&self, b: &mut Build) {
        let (l, w, h) = (self.l, self.w, self.spec.height);
        let c = &self.shape.cab;
        let roof_x = self.side(0.0, self.deck(0.0)) - c.tuck;
        let [back, front] = c.roof.map(|u| u * l);
        let belt = self.deck(0.0);
        match self.spec.name {
            "Sports" => {
                // Wing, side intakes and twin pipes.
                b.chunk(Skin::Trim, at(-w + 0.12, h * 0.93, -l + 0.02), at(w - 0.12, h * 0.93 + 0.03, -l + 0.26), 0.014);
                for s in [-1.0, 1.0] {
                    b.chunk(Skin::Trim, at(s * (w - 0.34), h * 0.70, -l + 0.08), at(s * (w - 0.31), h * 0.94, -l + 0.2), 0.008);
                    b.lens(Skin::Trim, at(s * (self.side(-0.55, 0.5) - 0.012), 0.52, -0.62), at(0.0, 0.0, 0.17), at(0.0, 0.10, 0.05), Vec3::X * s * 0.02, 0.6);
                    b.turned(Skin::Metal, at(s * 0.32, 0.26, -l - 0.05), at(0.0, 0.0, -1.0), &[(-0.05, 0.05), (0.03, 0.05), (0.03, 0.035), (-0.04, 0.03)], 8);
                }
                self.seam(b, &[(-0.7, 0.2), (0.75, 0.2)], 0.06, Skin::Trim, 0.012);
            }
            "Coupe" => {
                // Two racing stripes, a bonnet scoop.
                for x in [-0.17, 0.17] {
                    let ends = [0.26 * l, 0.6 * l, 0.92 * l];
                    let rows: Vec<Vec<Vec3>> = ends
                        .iter()
                        .map(|&u| [x - 0.1, x + 0.1].map(|x| at(x, self.deck(u) + self.crown() * (1.0 - (x / 0.75).powi(2)) + 0.006, u)).to_vec())
                        .collect();
                    b.sheet(&rows, Face::From(Vec3::ZERO), |_, _| Some(Skin::Trim));
                }
                b.pod(Skin::Paint, 0.0, &[(0.36 * l, belt, 0.02, 0.01), (0.42 * l, belt + 0.01, 0.2, 0.05), (0.56 * l, belt, 0.19, 0.06), (0.561 * l, belt, 0.01, 0.01)], 8);
            }
            "SUV" => {
                for s in [-1.0, 1.0] {
                    let x = s * (roof_x - 0.03);
                    let y = h - 0.01;
                    b.tube(Skin::Trim, &[at(x, y - 0.05, back + 0.1), at(x, y + 0.035, back + 0.2), at(x, y + 0.035, front - 0.25), at(x, y - 0.05, front - 0.12)], 0.018, 5);
                }
                self.cladding(b);
                // The spare wheel on the back.
                let r = 0.30;
                b.turned(Skin::Tyre, at(0.0, 0.88, -l - 0.02), at(0.0, 0.0, -1.0), &[(-0.03, r * 0.8), (0.0, r), (0.10, r), (0.14, r * 0.86), (0.14, r * 0.62)], 14);
                b.turned(Skin::Paint, at(0.0, 0.88, -l - 0.02), at(0.0, 0.0, -1.0), &[(0.13, r * 0.64), (0.15, r * 0.5), (0.15, 0.0)], 14);
            }
            "Hatchback" => b.chunk(Skin::Paint, at(-roof_x + 0.06, c.high - 0.035, back - 0.13), at(roof_x - 0.06, c.high + 0.01, back + 0.10), 0.018),
            "Minibus" => {
                self.seam(b, &[(-l * 0.96, belt - 0.16), (l * 0.8, self.deck(l * 0.8) - 0.10)], 0.10, Skin::Cream, 0.004);
                b.chunk(Skin::Trim, at(-0.45, h - 0.03, back + 0.4), at(0.45, h + 0.07, back + 1.3), 0.05);
            }
            "Panel van" => {
                for s in [-1.0, 1.0] {
                    // Pressed ribs on the blank side.
                    for i in 0..3 {
                        let u = -l * 0.78 + i as f32 * 0.62;
                        let (x, y) = (self.side(u, belt), h * 0.55);
                        b.chunk(Skin::Paint, at(s * (x - 0.06), y, u), at(s * (x + 0.012), y + h * 0.27, u + 0.46), 0.03);
                    }
                }
                self.seam(b, &[(-l * 0.5 + 0.2, self.shape.sill + 0.2), (l * 0.3, self.shape.sill + 0.2)], 0.09, Skin::Trim, 0.012);
                // The gap between the rear doors.
                b.chunk(Skin::Trim, at(-0.006, 0.55, -l - 0.004), at(0.006, h * 0.92, -l + 0.02), 0.0);
            }
            "Camper" => {
                let cab = c.foot[1] * l;
                self.coach(b, -l + 0.01, 0.12 * l, wheel_radius(self.spec) + self.arch + 0.04);
                self.coach_over(b, 0.1 * l, cab - 0.05, h * 0.765);
                for s in [-1.0, 1.0] {
                    for (u, wide, y, tall) in [(-0.62 * l, 0.42, h * 0.62, 0.24), (0.33 * l, 0.22, h * 0.875, 0.12)] {
                        b.lens(Skin::Glass, at(s * (w - 0.004), y, u), at(0.0, 0.0, wide), Vec3::Y * tall, Vec3::X * s * 0.02, 0.35);
                    }
                    for y in [h * 0.44, h * 0.475] {
                        b.chunk(Skin::Paint, at(s * (w - 0.01), y - 0.02, -l + 0.09), at(s * (w + 0.006), y + 0.02, 0.1 * l), 0.0);
                    }
                }
                // Door, awning, roof hatch, ladder.
                b.chunk(Skin::Trim, at(w - 0.02, 0.5, -0.30 * l), at(w + 0.008, h * 0.80, -0.30 * l + 0.62), 0.0);
                b.chunk(Skin::Cream, at(w - 0.02, 0.52, -0.30 * l + 0.02), at(w + 0.014, h * 0.79, -0.30 * l + 0.60), 0.01);
                b.tube(Skin::Cream, &[at(w + 0.03, h - 0.12, -l * 0.9), at(w + 0.03, h - 0.12, 0.08 * l)], 0.05, 7);
                b.chunk(Skin::Trim, at(-0.3, h - 0.02, -0.4 * l), at(0.3, h + 0.09, -0.15 * l), 0.04);
                for x in [0.42, 0.72] {
                    b.tube(Skin::Metal, &[at(x, 0.7, -l - 0.06), at(x, h + 0.02, -l - 0.06), at(x, h + 0.02, -l + 0.25)], 0.014, 5);
                }
                for i in 0..6 {
                    let y = 0.8 + i as f32 * 0.32;
                    b.tube(Skin::Metal, &[at(0.42, y, -l - 0.06), at(0.72, y, -l - 0.06)], 0.012, 4);
                }
            }
            "Delivery" => {
                let end = c.foot[0] * l - 0.04;
                self.coach(b, -l + 0.01, end, belt - 0.12);
                for s in [-1.0, 1.0] {
                    b.chunk(Skin::Paint, at(s * (w - 0.01), h * 0.55, -l + 0.12), at(s * (w + 0.006), h * 0.80, end - 0.12), 0.0);
                    b.chunk(Skin::Metal, at(s * (w - 0.02), belt - 0.12, -l + 0.02), at(s * (w + 0.012), belt - 0.05, end - 0.01), 0.01);
                    b.lens(Skin::Tail, at(s * (w - 0.16), h - 0.10, -l + 0.01), Vec3::X * 0.05, Vec3::Y * 0.02, at(0.0, 0.0, -0.015), 0.5);
                }
                // The roller door.
                let (low, high) = (belt - 0.02, h - 0.22);
                b.chunk(Skin::Trim, at(-w + 0.14, low, -l + 0.02), at(w - 0.14, high, -l + 0.004), 0.0);
                for i in 0..8 {
                    let y = low + (high - low) * i as f32 / 8.0;
                    b.chunk(Skin::Metal, at(-w + 0.17, y + 0.015, -l + 0.02), at(w - 0.17, y + (high - low) / 8.0 - 0.012, -l - 0.004), 0.008);
                }
                b.pod(Skin::Paint, 0.0, &[(end, h * 0.80, 0.8, 0.02), (end, h * 0.86, 0.8, 0.22), (end + 0.35, h * 0.83, 0.78, 0.14), (0.52 * l, h * 0.785, 0.66, 0.02)], 10);
            }
            "Old van" => {
                self.seam(b, &[(-l * 0.93, belt - 0.05), (l * 0.94, belt - 0.05)], 0.035, Skin::Metal, 0.006);
                // The pale upper half, as a roof tray and its rack.
                let (a, z) = (back + 0.4, front - 0.5);
                for x in [-roof_x + 0.12, roof_x - 0.12] {
                    b.tube(Skin::Metal, &[at(x, h - 0.06, a - 0.05), at(x, h + 0.06, a), at(x, h + 0.06, z), at(x, h - 0.06, z + 0.05)], 0.014, 5);
                }
                for i in 0..5 {
                    let u = a + (z - a) * i as f32 / 4.0;
                    b.tube(Skin::Metal, &[at(-roof_x + 0.12, h + 0.06, u), at(roof_x - 0.12, h + 0.06, u)], 0.012, 4);
                }
            }
            "4x4 pickup" => {
                self.cladding(b);
                let y = h - 0.02;
                let bar = c.foot[0] * l - 0.16;
                for s in [-1.0, 1.0] {
                    b.tube(Skin::Trim, &[at(s * (w - 0.18), belt, bar - 0.55), at(s * (w - 0.30), y - 0.06, bar)], 0.03, 6);
                    b.tube(Skin::Trim, &[at(s * (w - 0.18), belt, bar), at(s * (w - 0.27), y - 0.1, bar), at(0.0, y, bar)], 0.035, 6);
                    b.tube(Skin::Trim, &[at(s * (w - 0.02), self.shape.sill - 0.06, -0.62), at(s * (w - 0.02), self.shape.sill - 0.06, 0.95)], 0.04, 6);
                }
                for x in [-0.45, -0.15, 0.15, 0.45] {
                    b.lens(Skin::Trim, at(x, y + 0.03, bar + 0.01), Vec3::X * 0.085, Vec3::Y * 0.085, at(0.0, 0.0, 0.05), 1.0);
                    b.lens(Skin::Head, at(x, y + 0.03, bar + 0.05), Vec3::X * 0.07, Vec3::Y * 0.07, at(0.0, 0.0, 0.02), 1.0);
                }
                // Bull bar and winch.
                let top = self.deck(l) + 0.02;
                b.tube(Skin::Trim, &[at(-0.52, 0.46, l + 0.10), at(-0.46, top, l + 0.13), at(0.46, top, l + 0.13), at(0.52, 0.46, l + 0.10)], 0.028, 6);
            }
            "Heavy duty" => {
                // Exhaust stacks, a tool box and marker lamps.
                let u = c.foot[0] * l - 0.12;
                for s in [-1.0, 1.0] {
                    b.tube(Skin::Metal, &[at(s * (w - 0.24), 0.7, u), at(s * (w - 0.24), h + 0.06, u), at(s * (w - 0.24), h + 0.14, u - 0.06)], 0.05, 8);
                }
                b.chunk(Skin::Metal, at(-w + 0.32, belt - 0.22, u - 0.62), at(w - 0.32, belt + 0.10, u - 0.08), 0.03);
                for x in [-0.3, 0.0, 0.3] {
                    b.lens(Skin::Head, at(x, h - 0.005, front - 0.06), Vec3::X * 0.045, at(0.0, 0.0, 0.03), Vec3::Y * 0.03, 0.6);
                }
            }
            "Work pickup" => {
                // A ladder rack.
                let (a, z) = (-l + 0.2, c.foot[0] * l - 0.12);
                for s in [-1.0, 1.0] {
                    let x = s * (w - 0.1);
                    b.tube(Skin::Trim, &[at(x, belt, a), at(x, h, a), at(x, h, z + 1.1)], 0.022, 5);
                    b.tube(Skin::Trim, &[at(x, belt, z), at(x, h, z)], 0.022, 5);
                }
                for u in [a, (a + z) / 2.0, z, z + 1.1] {
                    b.tube(Skin::Trim, &[at(-w + 0.1, h, u), at(w - 0.1, h, u)], 0.02, 5);
                }
            }
            "Old pickup" => {
                // Running boards, wooden bed sides.
                for s in [-1.0, 1.0] {
                    b.chunk(Skin::Trim, at(s * (w - 0.1), self.shape.sill - 0.03, -0.95), at(s * (w + 0.02), self.shape.sill + 0.02, 0.92), 0.015);
                    for i in 0..3 {
                        let y = belt + 0.05 + i as f32 * 0.13;
                        b.chunk(Skin::Seat, at(s * (w - 0.14), y, -l + 0.06), at(s * (w - 0.11), y + 0.10, c.foot[0] * l - 0.06), 0.008);
                    }
                }
            }
            _ => {}
        }
    }

    /// The part of a camper's box over the cab.
    fn coach_over(&self, b: &mut Build, from: f32, to: f32, low: f32) {
        let (w, h) = (self.w - 0.004, self.spec.height - 0.006);
        let rows: Vec<Vec<Vec3>> = [(from, low, h), (to - 0.35, low, h - 0.01), (to - 0.08, low + 0.02, h - 0.12), (to, low + 0.10, h - 0.28)]
            .iter()
            .map(|&(u, y0, y1)| {
                let x = if u > to - 0.05 { w - 0.10 } else { w };
                [(-1.0, y0), (-1.0, y1 - 0.07), (-0.93, y1), (0.93, y1), (1.0, y1 - 0.07), (1.0, y0), (-1.0, y0)].map(|(s, y)| at(s * x, y, u)).to_vec()
            })
            .collect();
        let middle = at(0.0, (low + h) / 2.0, (from + to) / 2.0);
        b.sheet(&rows, Face::From(middle), |_, _| Some(Skin::Cream));
        let last = &rows[rows.len() - 1];
        b.plate(Skin::Cream, [last[0], last[5], last[4], last[1]], middle);
        b.plate(Skin::Cream, [last[1], last[4], last[3], last[2]], middle);
    }

    /// Black plastic round the arches and along the sills.
    fn cladding(&self, b: &mut Build) {
        let r = wheel_radius(self.spec);
        for wheel in [-1.0, 1.0].map(|end| end * self.spec.wheelbase / 2.0) {
            for s in [-1.0, 1.0] {
                let ring = |out: f32, off: f32| {
                    half_turn(7)
                        .map(|turn| {
                            let (u, y) = (wheel + turn.cos() * (self.arch + out), r + turn.sin() * (self.arch + out));
                            at(s * (self.side(u, y) + off), y, u)
                        })
                        .collect::<Vec<Vec3>>()
                };
                b.sheet(&[ring(-0.012, 0.0), ring(0.0, 0.035), ring(0.075, 0.018), ring(0.08, -0.01)], Face::From(at(0.0, r, wheel)), |_, _| Some(Skin::Trim));
            }
        }
        let long = self.spec.wheelbase / 2.0 - self.arch;
        self.seam(b, &[(-long, self.shape.sill + 0.07), (long, self.shape.sill + 0.07)], 0.13, Skin::Trim, 0.014);
    }
}

pub fn body(spec: &Spec, b: &mut Build) {
    let body = Body { spec, shape: shape(spec), l: spec.length / 2.0, w: spec.width / 2.0, arch: wheel_radius(spec) + if spec.name == "4x4 pickup" { 0.10 } else { 0.06 } };
    body.loft(b);
    body.cab(b);
    body.doors(b);
    body.ends(b);
    if let Some(end) = body.bed() {
        body.load_bed(b, end);
    }
    body.extras(b);
}

/// A wheel about its own middle, its outer side to the right.
pub fn wheel(spec: &Spec, r: f32, b: &mut Build) {
    const SIDES: usize = 16;
    let half = if r > 0.4 { 0.14 } else { 0.105 };
    let rim = r * if spec.name == "4x4 pickup" { 0.56 } else { 0.66 };
    let (o, x) = (Vec3::ZERO, Vec3::X);
    b.turned(
        Skin::Tyre,
        o,
        x,
        &[(-half, r * 0.88), (-half * 0.72, r), (half * 0.72, r), (half, r * 0.9), (half * 0.92, rim)],
        SIDES,
    );
    // The rim's lip, and the dark well behind the spokes.
    let steel = matches!(spec.name, "Panel van" | "Minibus" | "Delivery" | "Work pickup" | "Old pickup" | "Old van" | "Camper");
    b.hollow(Skin::Metal, o, x, &[(half * 0.94, rim * 1.02), (half * 0.55, rim * 0.88)], SIDES);
    let well = if steel { Skin::Metal } else { Skin::Trim };
    b.hollow(well, o, x, &[(half * 0.55, rim * 0.88), (half * 0.15, rim * 0.74), (half * 0.15, 0.0)], SIDES);
    if steel {
        // A pressed steel wheel: a dish with holes round it and a hub cap.
        b.turned(Skin::Metal, o, x, &[(half * 0.17, rim * 0.82), (half * 0.55, rim * 0.42), (half * 0.95, rim * 0.24), (half, 0.0)], 12);
        for k in 0..8 {
            let turn = k as f32 / 8.0 * TAU;
            let out = Vec3::new(0.0, turn.sin(), turn.cos());
            let (hole, long, wide) = (x * half * 0.35 + out * rim * 0.70, out * 0.024 - x * half * 0.05, x.cross(out) * 0.030);
            b.plate(Skin::Tyre, [hole - long - wide, hole + long - wide, hole + long + wide, hole - long + wide], hole - x);
        }
        return;
    }
    let spokes = match spec.name {
        "Sports" => 10,
        "SUV" | "4x4 pickup" => 6,
        "Heavy duty" => 8,
        "Hatchback" => 7,
        _ => 5,
    };
    let wide = if spokes > 7 { 0.018 } else { 0.034 };
    for k in 0..spokes {
        let turn = k as f32 / spokes as f32 * TAU;
        let out = Vec3::new(0.0, turn.sin(), turn.cos());
        let side = x.cross(out);
        // A bar from the hub to the lip, its front face proud of the rest.
        let bar = |along: f32, high: f32, half_wide: f32| {
            let c = out * along;
            vec![c - side * half_wide * 1.35 + x * half * 0.2, c - side * half_wide + x * high, c + side * half_wide + x * high, c + side * half_wide * 1.35 + x * half * 0.2]
        };
        b.sheet(&[bar(rim * 0.12, half * 0.75, wide * 1.2), bar(rim * 0.94, half * 0.72, wide)], Face::From(out * rim * 0.5 - x), |_, _| Some(Skin::Metal));
    }
    b.turned(Skin::Metal, o, x, &[(half * 0.5, rim * 0.26), (half * 0.82, rim * 0.22), (half * 0.9, 0.0)], 10);
}
