//! The brick and the glass bottle, built here: no model files. A brick with worn edges and a
//! speckled face, and a bottle turned on a lathe with a paper label and a cap.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zs_core::Rng;
use zs_core::throwable::Kind;

/// Length, height and width of the brick, in metres.
const BRICK: Vec3 = Vec3::new(0.215, 0.065, 0.102);
/// How far its edges are worn off.
const CHAMFER: f32 = 0.006;
/// How high the middle of a brick sits when it lies flat.
pub const BRICK_REST: f32 = BRICK.y * 0.5;
/// The bottle's outline from bottom to top, as (radius, height from its middle) in metres.
const BOTTLE: [(f32, f32); 10] = [
    (0.0, -0.125),
    (0.029, -0.130),
    (0.034, -0.123),
    (0.034, 0.025),
    (0.031, 0.045),
    (0.015, 0.078),
    (0.0125, 0.118),
    (0.0155, 0.121),
    (0.0155, 0.128),
    (0.0, 0.128),
];
const SIDES: u32 = 18;

#[derive(Resource)]
pub struct ThrowAssets {
    brick: (Handle<Mesh>, Handle<StandardMaterial>),
    glass: (Handle<Mesh>, Handle<StandardMaterial>),
    label: (Handle<Mesh>, Handle<StandardMaterial>),
    cap: (Handle<Mesh>, Handle<StandardMaterial>),
}

/// The points and normals of a mesh being put together.
#[derive(Default)]
struct Shape {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Shape {
    /// A flat face of a solid round the origin, its corners in order either way round.
    fn face(&mut self, corners: &[Vec3]) {
        let mut corners = corners.to_vec();
        let middle = corners.iter().sum::<Vec3>() / corners.len() as f32;
        let mut normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize();
        if normal.dot(middle) < 0.0 {
            corners.reverse();
            normal = -normal;
        }
        let first = self.points.len() as u32;
        for p in &corners {
            self.points.push(p.to_array());
            self.normals.push(normal.to_array());
            // The texture laid on from whichever side the face looks to.
            let n = normal.abs();
            let uv = if n.x > n.y && n.x > n.z {
                [p.z, p.y]
            } else if n.y > n.z {
                [p.x, p.z]
            } else {
                [p.x, p.y]
            };
            self.uvs.push([uv[0] / BRICK.x + 0.5, uv[1] / BRICK.x + 0.5]);
        }
        for i in 1..corners.len() as u32 - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// A box with its edges and corners cut: 6 sides, 12 edges and 8 corners.
fn brick_shape() -> Shape {
    let half = BRICK * 0.5;
    // The point of the corner `sign` that lies on the side facing along `axis`.
    let corner = |sign: Vec3, axis: usize| {
        let mut p = sign * (half - Vec3::splat(CHAMFER));
        p[axis] = sign[axis] * half[axis];
        p
    };
    let at = |axis: usize, a: f32, b: f32, c: f32| {
        let mut s = Vec3::ZERO;
        s[axis] = a;
        s[(axis + 1) % 3] = b;
        s[(axis + 2) % 3] = c;
        s
    };
    let mut shape = Shape::default();
    let around = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for axis in 0..3 {
        for side in [-1.0, 1.0] {
            shape.face(&around.map(|(b, c)| corner(at(axis, side, b, c), axis)));
        }
        // The four edges that run along this axis.
        let (second, third) = ((axis + 1) % 3, (axis + 2) % 3);
        for (b, c) in around {
            let (low, high) = (at(axis, -1.0, b, c), at(axis, 1.0, b, c));
            shape.face(&[corner(low, second), corner(high, second), corner(high, third), corner(low, third)]);
        }
    }
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                let s = Vec3::new(x, y, z);
                shape.face(&[corner(s, 0), corner(s, 1), corner(s, 2)]);
            }
        }
    }
    shape
}

/// Turns an outline of (radius, height) points round the upright axis. Smooth round, with a
/// crease at each point of the outline.
fn lathe(outline: &[(f32, f32)]) -> Mesh {
    let mut shape = Shape::default();
    for pair in outline.windows(2) {
        let ((r0, y0), (r1, y1)) = (pair[0], pair[1]);
        let slope = Vec2::new(y1 - y0, r0 - r1).normalize();
        let first = shape.points.len() as u32;
        for i in 0..=SIDES {
            let (sin, cos) = (i as f32 / SIDES as f32 * TAU).sin_cos();
            for (r, y) in [(r0, y0), (r1, y1)] {
                shape.points.push([r * cos, y, r * sin]);
                shape.normals.push([slope.x * cos, slope.y, slope.x * sin]);
                shape.uvs.push([i as f32 / SIDES as f32, y]);
            }
        }
        for i in 0..SIDES {
            let a = first + i * 2;
            shape.indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
    }
    shape.mesh()
}

/// Speckled fired clay with a few dark pits.
fn brick_texture() -> Image {
    const SIZE: u32 = 128;
    let mut rng = Rng::new(0xB41C);
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for i in 0..SIZE * SIZE {
        // Broad mottling in 16-pixel patches, fine grain on top, and now and then a pit.
        let patch = ((i % SIZE) / 16 * 37 + (i / SIZE) / 16 * 91) % 11;
        let grain = rng.signed() * 0.14 + patch as f32 * 0.012 - 0.06;
        let pit = if rng.signed() > 0.94 { 0.55 } else { 1.0 };
        for channel in [158.0, 74.0, 52.0] {
            data.push((channel * (1.0 + grain) * pit).clamp(0.0, 255.0) as u8);
        }
        data.push(255);
    }
    Image::new(
        Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

pub fn load_throwables(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let clay = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(brick_texture())),
        perceptual_roughness: 0.95,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgba(0.16, 0.42, 0.22, 0.62),
        perceptual_roughness: 0.06,
        reflectance: 0.9,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let paper = materials.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.66, 0.5),
        perceptual_roughness: 0.9,
        ..default()
    });
    let metal = materials.add(StandardMaterial {
        base_color: Color::srgb(0.6, 0.58, 0.55),
        metallic: 0.8,
        perceptual_roughness: 0.4,
        ..default()
    });
    commands.insert_resource(ThrowAssets {
        brick: (meshes.add(brick_shape().mesh()), clay),
        glass: (meshes.add(lathe(&BOTTLE)), glass),
        label: (meshes.add(lathe(&[(0.0346, -0.08), (0.0346, -0.005)])), paper),
        cap: (meshes.add(lathe(&[(0.0165, 0.126), (0.0165, 0.14), (0.0, 0.14)])), metal),
    });
}

/// A thing as it looks in the hand or in the air.
pub fn spawn_item(commands: &mut Commands, assets: &ThrowAssets, kind: Kind, at: Transform) -> Entity {
    let part = |(mesh, material): &(Handle<Mesh>, Handle<StandardMaterial>)| {
        (Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()))
    };
    match kind {
        Kind::Brick => commands.spawn((part(&assets.brick), at)).id(),
        Kind::Bottle => commands
            .spawn((part(&assets.glass), at))
            .with_children(|bottle| {
                bottle.spawn(part(&assets.label));
                bottle.spawn(part(&assets.cap));
            })
            .id(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_of_the_brick_looks_outward() {
        let shape = brick_shape();
        assert_eq!(shape.indices.len() / 3, 6 * 2 + 12 * 2 + 8);
        for t in shape.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(shape.points[t[i] as usize]));
            assert!((b - a).cross(c - a).dot(a + b + c) > 0.0);
        }
    }
}
