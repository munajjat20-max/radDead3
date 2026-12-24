//! The surfaces the vehicles are put together from: bent sheets, tubes, turned shapes and pods,
//! with smooth normals and the dirt painted into the vertex colours.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;

/// What a surface is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    Paint,
    Glass,
    Trim,
    Tyre,
    Metal,
    Seat,
    Plate,
    Cream,
    Head,
    Tail,
}

/// Which mesh a skin goes into. Everything plain shares one mesh and material, coloured by vertex.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Paint,
    Glass,
    Detail,
    Head,
    Tail,
}

pub const SLOTS: [Slot; 5] = [Slot::Paint, Slot::Glass, Slot::Detail, Slot::Head, Slot::Tail];

impl Skin {
    fn slot(self) -> Slot {
        match self {
            Self::Paint => Slot::Paint,
            Self::Glass => Slot::Glass,
            Self::Head => Slot::Head,
            Self::Tail => Slot::Tail,
            _ => Slot::Detail,
        }
    }

    /// Linear colour at `p`: mud and rust gather low down on everything.
    fn colour(self, p: Vec3) -> [f32; 4] {
        let base = match self {
            Self::Trim => [0.012, 0.012, 0.013],
            Self::Tyre => [0.009, 0.009, 0.009],
            Self::Metal => [0.30, 0.30, 0.31],
            Self::Seat => [0.035, 0.026, 0.02],
            Self::Plate => [0.50, 0.48, 0.38],
            Self::Cream => [0.42, 0.39, 0.32],
            _ => [1.0, 1.0, 1.0],
        };
        if matches!(self, Self::Glass | Self::Head | Self::Tail) {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let low = (1.0 - (p.y - 0.25) / 0.65).clamp(0.0, 1.0);
        let blotch = ((p.x * 7.1 + p.z * 3.3).sin() + (p.y * 5.3 + p.z * 4.7 + 2.0).sin()) * 0.5;
        let clean = 0.94 - 0.55 * low * low - 0.26 * blotch.max(0.0) * (1.0 - low);
        [base[0] * clean, base[1] * (clean - 0.03 * low), base[2] * (clean - 0.08 * low), 1.0]
    }
}

#[derive(Default, Clone)]
pub struct Soup {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Soup {
    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_indices(Indices::U32(self.indices))
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    #[cfg(test)]
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    #[cfg(test)]
    pub fn corners(&self) -> impl Iterator<Item = (Vec3, Vec3)> {
        self.positions.iter().zip(&self.normals).map(|(p, n)| (Vec3::from(*p), Vec3::from(*n)))
    }
}

/// Which side of a sheet shows.
#[derive(Clone, Copy)]
pub enum Face {
    /// The side away from this point.
    From(Vec3),
    /// The side toward it.
    To(Vec3),
    /// As the points were laid.
    AsLaid,
}

/// The meshes under construction, one per [`Slot`].
#[derive(Default, Clone)]
pub struct Build(pub [Soup; 5]);

/// A point `x` to the right, `y` up and `ahead` of the middle (the nose is at -z).
pub fn at(x: f32, y: f32, ahead: f32) -> Vec3 {
    Vec3::new(x, y, -ahead)
}

impl Build {
    fn quad(&mut self, skin: Skin, corners: [Vec3; 4], normals: [Vec3; 4], flip: bool) {
        let soup = &mut self.0[skin.slot() as usize];
        let first = soup.positions.len() as u32;
        for (p, n) in corners.into_iter().zip(normals) {
            soup.positions.push(p.to_array());
            soup.normals.push(n.to_array());
            soup.colours.push(skin.colour(p));
        }
        for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
            // The ends of a pod or a disc come to a point.
            let (p, q, r) = (corners[a], corners[b], corners[c]);
            if (q - p).cross(r - p).length_squared() > 1e-12 {
                let turn = if flip { [a, c, b] } else { [a, b, c] };
                soup.indices.extend(turn.map(|i| first + i as u32));
            }
        }
    }

    /// A smooth sheet through rows of points; `pick` says what each cell is made of, if anything.
    pub fn sheet(&mut self, points: &[Vec<Vec3>], face: Face, pick: impl Fn(usize, usize) -> Option<Skin>) {
        let (rows, columns) = (points.len(), points[0].len());
        let mut normals = vec![vec![Vec3::ZERO; columns]; rows];
        let mut outward = 0.0;
        for i in 0..rows - 1 {
            for j in 0..columns - 1 {
                let [a, b, c, d] = [points[i][j], points[i + 1][j], points[i + 1][j + 1], points[i][j + 1]];
                let n = (c - a).cross(d - b);
                for (k, l) in [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)] {
                    normals[k][l] += n;
                }
                let middle = (a + b + c + d) / 4.0;
                outward += match face {
                    Face::From(p) => n.dot(middle - p),
                    Face::To(p) => n.dot(p - middle),
                    Face::AsLaid => 1.0,
                };
            }
        }
        // Where a row closes on itself or shrinks to a point, its corners share one normal.
        for (row, points) in normals.iter_mut().zip(points) {
            let last = columns - 1;
            if points[0].distance(points[last / 2]) < 1e-4 && points[0].distance(points[last]) < 1e-4 {
                let all = row.iter().sum::<Vec3>();
                row.fill(all);
            } else if points[0].distance(points[last]) < 1e-4 {
                let both = row[0] + row[last];
                (row[0], row[last]) = (both, both);
            }
        }
        let flip = outward < 0.0;
        let sign = if flip { -1.0 } else { 1.0 };
        for i in 0..rows - 1 {
            for j in 0..columns - 1 {
                if let Some(skin) = pick(i, j) {
                    let cell = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                    let normal = |(k, l): (usize, usize)| normals[k][l].normalize_or_zero() * sign;
                    self.quad(skin, cell.map(|(k, l)| points[k][l]), cell.map(normal), flip);
                }
            }
        }
    }

    /// One flat cell, showing the side away from `from`.
    pub fn plate(&mut self, skin: Skin, q: [Vec3; 4], from: Vec3) {
        self.sheet(&[vec![q[0], q[3]], vec![q[1], q[2]]], Face::From(from), |_, _| Some(skin));
    }

    /// A box with its edges cut off by `cut`.
    pub fn chunk(&mut self, skin: Skin, low: Vec3, high: Vec3, cut: f32) {
        let (low, high) = (low.min(high), low.max(high));
        let (middle, half) = ((low + high) / 2.0, (high - low) / 2.0);
        let cut = cut.min(half.min_element() * 0.9);
        let cut = if cut > 0.015 { cut } else { 0.0 };
        // Each side is a flat middle and half of the bevel round it.
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for sign in [-1.0, 1.0] {
                let corner = |a: f32, b: f32, inset: f32| {
                    let mut p = Vec3::ZERO;
                    p[axis] = sign * (half[axis] - (cut - inset) * 0.5);
                    p[u] = a * (half[u] - (cut + inset) * 0.5);
                    p[v] = b * (half[v] - (cut + inset) * 0.5);
                    middle + p
                };
                let around = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)];
                let flat = around.map(|(a, b)| corner(a, b, cut));
                self.plate(skin, [flat[0], flat[1], flat[2], flat[3]], middle);
                // Too fine a bevel to see is only a plain box's worth of triangles.
                if cut > 0.0 {
                    let edge = around.map(|(a, b)| corner(a, b, 0.0));
                    self.sheet(&[edge.to_vec(), flat.to_vec()], Face::From(middle), |_, _| Some(skin));
                }
            }
        }
    }

    /// A round bar along `path`.
    pub fn tube(&mut self, skin: Skin, path: &[Vec3], radius: f32, sides: usize) {
        let rings: Vec<Vec<Vec3>> = (0..path.len())
            .map(|i| {
                let along = (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize_or_zero();
                let a = along.any_orthonormal_vector();
                // The same way round on every ring, so that a bend does not twist it.
                let a = (path[1] - path[0]).cross(if a.y.abs() > 0.99 { Vec3::X } else { Vec3::new(0.31, 0.9, 0.17) }).cross(along).normalize_or(a);
                let b = along.cross(a);
                (0..=sides)
                    .map(|k| {
                        let turn = -(k as f32) / sides as f32 * TAU;
                        path[i] + (a * turn.cos() + b * turn.sin()) * radius
                    })
                    .collect()
            })
            .collect();
        self.sheet(&rings, Face::AsLaid, |_, _| Some(skin));
    }

    /// A shape turned on a lathe: `profile` is (along the axis, radius).
    pub fn turned(&mut self, skin: Skin, centre: Vec3, axis: Vec3, profile: &[(f32, f32)], sides: usize) {
        let middle = profile.iter().map(|p| p.0).sum::<f32>() / profile.len() as f32;
        // A flat disc would have nothing on either side of its own middle.
        self.lathe(skin, centre, axis, profile, sides, Face::From(centre + axis * (middle - 0.05)));
    }

    /// The same seen from inside, as the well of a wheel is.
    pub fn hollow(&mut self, skin: Skin, centre: Vec3, axis: Vec3, profile: &[(f32, f32)], sides: usize) {
        self.lathe(skin, centre, axis, profile, sides, Face::To(centre + axis));
    }

    fn lathe(&mut self, skin: Skin, centre: Vec3, axis: Vec3, profile: &[(f32, f32)], sides: usize, face: Face) {
        let a = axis.any_orthonormal_vector();
        let b = axis.cross(a);
        let rings: Vec<Vec<Vec3>> = profile
            .iter()
            .map(|&(along, radius)| {
                (0..=sides)
                    .map(|k| {
                        let turn = k as f32 / sides as f32 * TAU;
                        centre + axis * along + (a * turn.cos() + b * turn.sin()) * radius
                    })
                    .collect()
            })
            .collect();
        self.sheet(&rings, face, |_, _| Some(skin));
    }

    /// A rounded body through oval sections: (ahead, up, half width, half height), at `x`.
    pub fn pod(&mut self, skin: Skin, x: f32, sections: &[(f32, f32, f32, f32)], sides: usize) {
        let rings: Vec<Vec<Vec3>> = sections
            .iter()
            .map(|&(ahead, up, wide, high)| {
                (0..=sides)
                    .map(|k| {
                        let (sin, cos) = (k as f32 / sides as f32 * TAU).sin_cos();
                        // Fuller than an ellipse.
                        let square = |v: f32| v.signum() * v.abs().powf(0.8);
                        at(x + square(cos) * wide, up + square(sin) * high, ahead)
                    })
                    .collect()
            })
            .collect();
        let n = sections.len() as f32;
        let middle = sections.iter().fold(Vec3::ZERO, |sum, s| sum + at(x, s.1, s.0)) / n;
        self.sheet(&rings, Face::From(middle), |_, _| Some(skin));
    }

    /// A lens or badge bulging `out` of a surface, between a square and an oval.
    pub fn lens(&mut self, skin: Skin, centre: Vec3, right: Vec3, up: Vec3, out: Vec3, square: f32) {
        const SIDES: usize = 12;
        let ring = |size: f32, lift: f32| {
            (0..=SIDES)
                .map(|k| {
                    let (sin, cos) = (k as f32 / SIDES as f32 * TAU).sin_cos();
                    let round = |v: f32| v.signum() * v.abs().powf(square);
                    centre + right * (round(cos) * size) + up * (round(sin) * size) + out * lift
                })
                .collect::<Vec<Vec3>>()
        };
        self.sheet(&[ring(1.0, -0.6), ring(0.94, 0.6), ring(0.0, 1.0)], Face::From(centre - out), |_, _| Some(skin));
    }

    /// A curved strip over a wheel: `from` and `to` are angles from straight ahead, going up.
    pub fn guard(&mut self, skin: Skin, axle: (f32, f32), radius: f32, half: f32, from: f32, to: f32) {
        const STEPS: usize = 9;
        let rows: Vec<Vec<Vec3>> = (0..=STEPS)
            .map(|i| {
                let turn = from + (to - from) * i as f32 / STEPS as f32;
                [(-1.0, -0.035), (-0.8, 0.0), (0.0, 0.015), (0.8, 0.0), (1.0, -0.035)]
                    .map(|(x, lift)| at(x * half, axle.1 + turn.sin() * (radius + lift), axle.0 + turn.cos() * (radius + lift)))
                    .to_vec()
            })
            .collect();
        let hub = at(0.0, axle.1, axle.0);
        self.sheet(&rows, Face::From(hub), |_, _| Some(skin));
        self.sheet(&rows, Face::To(hub), |_, _| Some(Skin::Trim));
    }

    /// Moves everything so that `origin` is at zero.
    pub fn about(mut self, origin: Vec3) -> Self {
        for soup in &mut self.0 {
            for p in &mut soup.positions {
                *p = (Vec3::from(*p) - origin).to_array();
            }
        }
        self
    }
}

/// Points of a half turn, for arches.
pub fn half_turn(steps: usize) -> impl Iterator<Item = f32> {
    (0..=steps).map(move |i| i as f32 / steps as f32 * PI)
}
