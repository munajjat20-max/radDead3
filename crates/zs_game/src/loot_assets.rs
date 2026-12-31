//! Procedural, real-world-dimensioned PBR loot pickup meshes and textures.
//!
//! Built following the same pattern as `props.rs` (zero external asset bloat, instant APK fit,
//! flashlight-readable PBR roughness). Dimensions match standard survival/tactical references:
//! - 9mm / 5.56 ammo box: 115 × 65 × 38 mm chamfered cardboard tuck box with stencil label
//! - IFAK medkit pouch: 185 × 100 × 95 mm Cordura case with muted red cross & top pull handle
//! - Israeli bandage packet: 150 × 24 × 100 mm vacuum-sealed foil wrapper with medical band
//! - #303 tin food can: Ø 73 × 111 mm lathe with rolled rims & ribs + paper label band
//! - 500 ml water bottle: Ø 66 × 202 mm tapered PET lathe with 28 mm cap & label band
//! - LR20 D-cell battery: Ø 34.2 × 61.5 mm lathe with positive nub & nickel contacts

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zs_core::Rng;
use zs_core::loot::ItemKind;
use zs_core::throwable;
use zs_core::weapon::WeaponClass;

const SIDES: u32 = 16;

#[derive(Resource)]
pub struct LootAssets {
    ammo_box: (Handle<Mesh>, Handle<StandardMaterial>),
    ammo_stripe: (Handle<Mesh>, Handle<StandardMaterial>),
    medkit_body: (Handle<Mesh>, Handle<StandardMaterial>),
    medkit_cross_h: (Handle<Mesh>, Handle<StandardMaterial>),
    medkit_cross_v: (Handle<Mesh>, Handle<StandardMaterial>),
    medkit_handle: (Handle<Mesh>, Handle<StandardMaterial>),
    bandage_pack: (Handle<Mesh>, Handle<StandardMaterial>),
    bandage_band: (Handle<Mesh>, Handle<StandardMaterial>),
    can_metal: (Handle<Mesh>, Handle<StandardMaterial>),
    can_label: (Handle<Mesh>, Handle<StandardMaterial>),
    water_body: (Handle<Mesh>, Handle<StandardMaterial>),
    water_label: (Handle<Mesh>, Handle<StandardMaterial>),
    water_cap: (Handle<Mesh>, Handle<StandardMaterial>),
    battery_body: (Handle<Mesh>, Handle<StandardMaterial>),
    battery_caps: (Handle<Mesh>, Handle<StandardMaterial>),
    brick: (Handle<Mesh>, Handle<StandardMaterial>),
    glass_bottle: (Handle<Mesh>, Handle<StandardMaterial>),
    bottle_label: (Handle<Mesh>, Handle<StandardMaterial>),
    bottle_cap: (Handle<Mesh>, Handle<StandardMaterial>),
    wpn_receiver: (Handle<Mesh>, Handle<StandardMaterial>),
    wpn_barrel: (Handle<Mesh>, Handle<StandardMaterial>),
    wpn_grip: (Handle<Mesh>, Handle<StandardMaterial>),
    pistol_slide: (Handle<Mesh>, Handle<StandardMaterial>),
    pistol_grip: (Handle<Mesh>, Handle<StandardMaterial>),
}

impl LootAssets {
    /// Returns the base mesh, material, vertical rest offset, and child detail parts for `item`.
    pub fn spawn_loot_entity(
        &self,
        commands: &mut Commands,
        item: ItemKind,
        transform: Transform,
    ) -> Option<Entity> {
        let pair = |(mesh, mat): &(Handle<Mesh>, Handle<StandardMaterial>)| {
            (Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()))
        };
        match item {
            ItemKind::Empty => None,
            ItemKind::Ammo(_) => Some(
                commands
                    .spawn((pair(&self.ammo_box), transform))
                    .with_children(|p| {
                        p.spawn((pair(&self.ammo_stripe), Transform::from_xyz(0.0, 0.002, 0.0)));
                    })
                    .id(),
            ),
            ItemKind::Medkit => Some(
                commands
                    .spawn((pair(&self.medkit_body), transform))
                    .with_children(|p| {
                        p.spawn((
                            pair(&self.medkit_cross_h),
                            Transform::from_xyz(0.0, 0.0485, 0.0),
                        ));
                        p.spawn((
                            pair(&self.medkit_cross_v),
                            Transform::from_xyz(0.0, 0.0485, 0.0),
                        ));
                        p.spawn((
                            pair(&self.medkit_handle),
                            Transform::from_xyz(0.0, 0.0, -0.056),
                        ));
                    })
                    .id(),
            ),
            ItemKind::Bandage => Some(
                commands
                    .spawn((pair(&self.bandage_pack), transform))
                    .with_children(|p| {
                        p.spawn((pair(&self.bandage_band), Transform::IDENTITY));
                    })
                    .id(),
            ),
            ItemKind::CannedFood => Some(
                commands
                    .spawn((pair(&self.can_metal), transform))
                    .with_children(|p| {
                        p.spawn((pair(&self.can_label), Transform::IDENTITY));
                    })
                    .id(),
            ),
            ItemKind::Water => Some(
                commands
                    .spawn((pair(&self.water_body), transform))
                    .with_children(|p| {
                        p.spawn((pair(&self.water_label), Transform::IDENTITY));
                        p.spawn((pair(&self.water_cap), Transform::IDENTITY));
                    })
                    .id(),
            ),
            ItemKind::Battery => Some(
                commands
                    .spawn((pair(&self.battery_body), transform))
                    .with_children(|p| {
                        p.spawn((pair(&self.battery_caps), Transform::IDENTITY));
                    })
                    .id(),
            ),
            ItemKind::Throwable(throwable::Kind::Brick) => {
                Some(commands.spawn((pair(&self.brick), transform)).id())
            }
            ItemKind::Throwable(throwable::Kind::Bottle) => Some(
                commands
                    .spawn((pair(&self.glass_bottle), transform))
                    .with_children(|p| {
                        p.spawn((pair(&self.bottle_label), Transform::IDENTITY));
                        p.spawn((pair(&self.bottle_cap), Transform::IDENTITY));
                    })
                    .id(),
            ),
            ItemKind::Weapon(WeaponClass::Pistol) => Some(
                commands
                    .spawn((pair(&self.pistol_slide), transform))
                    .with_children(|p| {
                        p.spawn((
                            pair(&self.pistol_grip),
                            Transform::from_xyz(-0.045, -0.048, 0.0)
                                .with_rotation(Quat::from_rotation_z(0.24)),
                        ));
                    })
                    .id(),
            ),
            ItemKind::Weapon(_) => Some(
                commands
                    .spawn((pair(&self.wpn_receiver), transform))
                    .with_children(|p| {
                        p.spawn((
                            pair(&self.wpn_barrel),
                            Transform::from_xyz(0.28, 0.008, 0.0),
                        ));
                        p.spawn((
                            pair(&self.wpn_grip),
                            Transform::from_xyz(-0.08, -0.055, 0.0)
                                .with_rotation(Quat::from_rotation_z(0.22)),
                        ));
                    })
                    .id(),
            ),
        }
    }

    /// Vertical rest offset (in metres) so each item sits flush on its surface without sinking.
    pub fn rest_offset(item: ItemKind) -> f32 {
        match item {
            ItemKind::Empty => 0.0,
            ItemKind::Ammo(_) => 0.019,
            ItemKind::Medkit => 0.0475,
            ItemKind::Bandage => 0.012,
            ItemKind::CannedFood => 0.0555,
            ItemKind::Water => 0.101,
            ItemKind::Battery => 0.0308,
            ItemKind::Throwable(throwable::Kind::Brick) => 0.0325,
            ItemKind::Throwable(throwable::Kind::Bottle) => 0.128,
            ItemKind::Weapon(WeaponClass::Pistol) => 0.022,
            ItemKind::Weapon(_) => 0.034,
        }
    }
}

#[derive(Default)]
struct Shape {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Shape {
    fn face(&mut self, corners: &[Vec3], uv_scale: f32) {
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
            let n = normal.abs();
            let uv = if n.x > n.y && n.x > n.z {
                [p.z, p.y]
            } else if n.y > n.z {
                [p.x, p.z]
            } else {
                [p.x, p.y]
            };
            self.uvs.push([uv[0] / uv_scale + 0.5, uv[1] / uv_scale + 0.5]);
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

/// Chamfered box of exact outer size `size` (metres) with edge bevel `chamfer`.
fn chamfer_box(size: Vec3, chamfer: f32) -> Mesh {
    let half = size * 0.5;
    let c = chamfer.min(half.min_element() * 0.45);
    let uv_scale = size.max_element().max(0.05);
    let corner = |sign: Vec3, axis: usize| {
        let mut p = sign * (half - Vec3::splat(c));
        p[axis] = sign[axis] * half[axis];
        p
    };
    let at = |axis: usize, a: f32, b: f32, d: f32| {
        let mut s = Vec3::ZERO;
        s[axis] = a;
        s[(axis + 1) % 3] = b;
        s[(axis + 2) % 3] = d;
        s
    };
    let mut shape = Shape::default();
    let around = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for axis in 0..3 {
        for side in [-1.0, 1.0] {
            shape.face(&around.map(|(b, d)| corner(at(axis, side, b, d), axis)), uv_scale);
        }
        let (second, third) = ((axis + 1) % 3, (axis + 2) % 3);
        for (b, d) in around {
            let (low, high) = (at(axis, -1.0, b, d), at(axis, 1.0, b, d));
            shape.face(
                &[
                    corner(low, second),
                    corner(high, second),
                    corner(high, third),
                    corner(low, third),
                ],
                uv_scale,
            );
        }
    }
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                let s = Vec3::new(x, y, z);
                shape.face(&[corner(s, 0), corner(s, 1), corner(s, 2)], uv_scale);
            }
        }
    }
    shape.mesh()
}

/// Lathe profile around Y axis from `(radius, y)` pairs.
fn lathe(outline: &[(f32, f32)], sides: u32) -> Mesh {
    let mut shape = Shape::default();
    for pair in outline.windows(2) {
        let ((r0, y0), (r1, y1)) = (pair[0], pair[1]);
        let slope = Vec2::new(y1 - y0, r0 - r1).normalize_or(Vec2::Y);
        let first = shape.points.len() as u32;
        for i in 0..=sides {
            let (sin, cos) = (i as f32 / sides as f32 * TAU).sin_cos();
            for (r, y) in [(r0, y0), (r1, y1)] {
                shape.points.push([r * cos, y, r * sin]);
                shape.normals.push([slope.x * cos, slope.y, slope.x * sin]);
                shape.uvs.push([i as f32 / sides as f32, y]);
            }
        }
        for i in 0..sides {
            let a = first + i * 2;
            shape.indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
    }
    shape.mesh()
}

/// Procedural weathered texture: base RGB, stripe RGB, grain seed, and horizontal band.
fn striped_texture(
    base: [f32; 3],
    stripe: [f32; 3],
    band_start: u32,
    band_end: u32,
    seed: u32,
) -> Image {
    const SIZE: u32 = 64;
    let mut rng = Rng::new(seed);
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let in_band = y >= band_start && y < band_end;
            let patch = ((x / 8) * 37 + (y / 8) * 73) % 9;
            let grain = rng.signed() * 0.09 + patch as f32 * 0.01 - 0.04;
            let c = if in_band { stripe } else { base };
            for ch in c {
                data.push((ch * (1.0 + grain)).clamp(0.0, 255.0) as u8);
            }
            data.push(255);
        }
    }
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn tex_mat(
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    img: Image,
    roughness: f32,
    metallic: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color_texture: Some(images.add(img)),
        perceptual_roughness: roughness,
        metallic,
        ..default()
    })
}

fn solid_mat(
    materials: &mut Assets<StandardMaterial>,
    color: Color,
    roughness: f32,
    metallic: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: color,
        perceptual_roughness: roughness,
        metallic,
        ..default()
    })
}

pub fn load_loot_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {

    // Real-world mm profiles converted to metres (Y up).
    let can_profile: &[(f32, f32)] = &[
        (0.0, -0.0555),
        (0.0365, -0.0555),
        (0.0382, -0.052),
        (0.0365, -0.049),
        (0.0365, -0.025),
        (0.0372, -0.022),
        (0.0365, -0.019),
        (0.0365, 0.019),
        (0.0372, 0.022),
        (0.0365, 0.025),
        (0.0365, 0.049),
        (0.0382, 0.052),
        (0.0365, 0.0555),
        (0.0, 0.0555),
    ];
    let water_profile: &[(f32, f32)] = &[
        (0.0, -0.101),
        (0.030, -0.101),
        (0.033, -0.095),
        (0.033, 0.018),
        (0.031, 0.036),
        (0.017, 0.068),
        (0.014, 0.085),
        (0.014, 0.101),
        (0.0, 0.101),
    ];
    let battery_profile: &[(f32, f32)] = &[
        (0.0, -0.0308),
        (0.0168, -0.0308),
        (0.0171, -0.027),
        (0.0171, 0.024),
        (0.0168, 0.027),
        (0.0, 0.027),
    ];
    let battery_caps_profile: &[(f32, f32)] = &[
        (0.0, 0.0265),
        (0.0068, 0.0265),
        (0.0068, 0.0308),
        (0.0, 0.0308),
    ];
    let glass_profile: &[(f32, f32)] = &[
        (0.0, -0.125),
        (0.029, -0.130),
        (0.034, -0.123),
        (0.034, 0.025),
        (0.031, 0.045),
        (0.015, 0.078),
        (0.0125, 0.118),
        (0.0155, 0.128),
        (0.0, 0.128),
    ];

    commands.insert_resource(LootAssets {
        ammo_box: (
            meshes.add(chamfer_box(Vec3::new(0.115, 0.038, 0.065), 0.003)),
            tex_mat(
                &mut materials,
                &mut images,
                striped_texture([112.0, 102.0, 74.0], [198.0, 174.0, 92.0], 24, 34, 0xA110),
                0.78,
                0.05,
            ),
        ),
        ammo_stripe: (
            meshes.add(Cuboid::new(0.116, 0.006, 0.066)),
            solid_mat(&mut materials, Color::srgb(0.68, 0.56, 0.24), 0.32, 0.65),
        ),
        medkit_body: (
            meshes.add(chamfer_box(Vec3::new(0.185, 0.095, 0.100), 0.010)),
            tex_mat(
                &mut materials,
                &mut images,
                striped_texture([82.0, 90.0, 70.0], [64.0, 70.0, 56.0], 28, 36, 0x1FA4),
                0.72,
                0.05,
            ),
        ),
        medkit_cross_h: (
            meshes.add(Cuboid::new(0.052, 0.004, 0.016)),
            solid_mat(&mut materials, Color::srgb(0.76, 0.16, 0.14), 0.42, 0.05),
        ),
        medkit_cross_v: (
            meshes.add(Cuboid::new(0.016, 0.004, 0.052)),
            solid_mat(&mut materials, Color::srgb(0.76, 0.16, 0.14), 0.42, 0.05),
        ),
        medkit_handle: (
            meshes.add(chamfer_box(Vec3::new(0.088, 0.016, 0.018), 0.003)),
            solid_mat(&mut materials, Color::srgb(0.18, 0.19, 0.17), 0.68, 0.1),
        ),
        bandage_pack: (
            meshes.add(chamfer_box(Vec3::new(0.150, 0.024, 0.100), 0.005)),
            tex_mat(
                &mut materials,
                &mut images,
                striped_texture([194.0, 192.0, 186.0], [164.0, 166.0, 160.0], 10, 54, 0xBA4D),
                0.34,
                0.28,
            ),
        ),
        bandage_band: (
            meshes.add(Cuboid::new(0.026, 0.026, 0.102)),
            solid_mat(&mut materials, Color::srgb(0.72, 0.18, 0.16), 0.44, 0.05),
        ),
        can_metal: (
            meshes.add(lathe(can_profile, SIDES)),
            solid_mat(&mut materials, Color::srgb(0.68, 0.69, 0.70), 0.28, 0.85),
        ),
        can_label: (
            meshes.add(lathe(&[(0.0369, -0.042), (0.0369, 0.042)], SIDES)),
            tex_mat(
                &mut materials,
                &mut images,
                striped_texture([158.0, 54.0, 40.0], [214.0, 198.0, 162.0], 20, 44, 0xCA41),
                0.48,
                0.05,
            ),
        ),
        water_body: (
            meshes.add(lathe(water_profile, SIDES)),
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.62, 0.78, 0.88, 0.56),
                perceptual_roughness: 0.10,
                reflectance: 0.85,
                alpha_mode: AlphaMode::Blend,
                ..default()
            }),
        ),
        water_label: (
            meshes.add(lathe(&[(0.0334, -0.035), (0.0334, 0.014)], SIDES)),
            tex_mat(
                &mut materials,
                &mut images,
                striped_texture([58.0, 118.0, 162.0], [210.0, 224.0, 232.0], 22, 42, 0x7A7E),
                0.42,
                0.05,
            ),
        ),
        water_cap: (
            meshes.add(lathe(&[(0.0155, 0.086), (0.0155, 0.106), (0.0, 0.106)], 12)),
            solid_mat(&mut materials, Color::srgb(0.18, 0.42, 0.72), 0.36, 0.05),
        ),
        battery_body: (
            meshes.add(lathe(battery_profile, 14)),
            tex_mat(
                &mut materials,
                &mut images,
                striped_texture([32.0, 34.0, 36.0], [188.0, 128.0, 54.0], 0, 22, 0xD1CE),
                0.38,
                0.35,
            ),
        ),
        battery_caps: (
            meshes.add(lathe(battery_caps_profile, 12)),
            solid_mat(&mut materials, Color::srgb(0.76, 0.77, 0.79), 0.22, 0.90),
        ),
        brick: (
            meshes.add(chamfer_box(Vec3::new(0.215, 0.065, 0.102), 0.006)),
            tex_mat(
                &mut materials,
                &mut images,
                striped_texture([148.0, 72.0, 50.0], [130.0, 62.0, 44.0], 0, 64, 0xB41C),
                0.92,
                0.0,
            ),
        ),
        glass_bottle: (
            meshes.add(lathe(glass_profile, SIDES)),
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.18, 0.44, 0.24, 0.62),
                perceptual_roughness: 0.08,
                reflectance: 0.9,
                alpha_mode: AlphaMode::Blend,
                ..default()
            }),
        ),
        bottle_label: (
            meshes.add(lathe(&[(0.0345, -0.080), (0.0345, -0.006)], SIDES)),
            solid_mat(&mut materials, Color::srgb(0.72, 0.66, 0.50), 0.88, 0.0),
        ),
        bottle_cap: (
            meshes.add(lathe(&[(0.0165, 0.125), (0.0165, 0.140), (0.0, 0.140)], 12)),
            solid_mat(&mut materials, Color::srgb(0.58, 0.56, 0.52), 0.36, 0.82),
        ),
        wpn_receiver: (
            meshes.add(chamfer_box(Vec3::new(0.36, 0.068, 0.048), 0.005)),
            solid_mat(&mut materials, Color::srgb(0.15, 0.16, 0.17), 0.34, 0.78),
        ),
        wpn_barrel: (
            meshes.add(
                Cylinder::new(0.012, 0.30)
                    .mesh()
                    .build()
                    .rotated_by(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            ),
            solid_mat(&mut materials, Color::srgb(0.12, 0.13, 0.14), 0.28, 0.85),
        ),
        wpn_grip: (
            meshes.add(chamfer_box(Vec3::new(0.038, 0.095, 0.032), 0.004)),
            solid_mat(&mut materials, Color::srgb(0.22, 0.17, 0.13), 0.72, 0.05),
        ),
        pistol_slide: (
            meshes.add(chamfer_box(Vec3::new(0.185, 0.038, 0.030), 0.004)),
            solid_mat(&mut materials, Color::srgb(0.16, 0.17, 0.18), 0.30, 0.82),
        ),
        pistol_grip: (
            meshes.add(chamfer_box(Vec3::new(0.034, 0.092, 0.028), 0.004)),
            solid_mat(&mut materials, Color::srgb(0.14, 0.14, 0.15), 0.62, 0.10),
        ),
    });
}
