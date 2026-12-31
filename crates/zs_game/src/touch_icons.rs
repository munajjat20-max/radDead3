//! Crisp 64×64 procedural white symbol icons for mobile touch controls.
//! Zero external image files, zero license risk, PUBG Mobile / Delta Force inspired clarity.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use zs_core::TouchButton;

const S: usize = 64;

struct Canvas([f32; S * S]);

impl Default for Canvas {
    fn default() -> Self {
        Self([0.0; S * S])
    }
}

impl Canvas {
    fn plot(&mut self, x: f32, y: f32, a: f32) {
        let (ix, iy) = (x.round() as i32, y.round() as i32);
        if (0..S as i32).contains(&ix) && (0..S as i32).contains(&iy) {
            let idx = iy as usize * S + ix as usize;
            self.0[idx] = self.0[idx].max(a.clamp(0.0, 1.0));
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32) {
        for y in 0..S {
            for x in 0..S {
                let d = ((x as f32 - cx).hypot(y as f32 - cy)) - r;
                if d < 1.0 {
                    self.plot(x as f32, y as f32, 1.0 - d.max(0.0));
                }
            }
        }
    }

    fn ring(&mut self, cx: f32, cy: f32, r: f32, w: f32) {
        for y in 0..S {
            for x in 0..S {
                let d = ((x as f32 - cx).hypot(y as f32 - cy) - r).abs() - w * 0.5;
                if d < 1.0 {
                    self.plot(x as f32, y as f32, 1.0 - d.max(0.0));
                }
            }
        }
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        for y in 0..S {
            for x in 0..S {
                let (fx, fy) = (x as f32, y as f32);
                if fx >= x0 && fx <= x1 && fy >= y0 && fy <= y1 {
                    self.plot(fx, fy, 1.0);
                }
            }
        }
    }

    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = (dx * dx + dy * dy).max(1e-4);
        for y in 0..S {
            for x in 0..S {
                let (px, py) = (x as f32, y as f32);
                let t = (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0);
                let d = (px - (x0 + t * dx)).hypot(py - (y0 + t * dy)) - w * 0.5;
                if d < 1.0 {
                    self.plot(px, py, 1.0 - d.max(0.0));
                }
            }
        }
    }

    fn arc(&mut self, cx: f32, cy: f32, r: f32, w: f32, a0: f32, a1: f32) {
        let steps = 96;
        for i in 0..=steps {
            let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
            let (px, py) = (cx + a.cos() * r, cy + a.sin() * r);
            self.disc(px, py, w * 0.5);
        }
    }

    fn into_image(self) -> Image {
        let mut data = Vec::with_capacity(S * S * 4);
        for a in self.0 {
            data.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
        Image::new(
            Extent3d {
                width: S as u32,
                height: S as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    }
}

pub fn make_icon(button: TouchButton) -> Option<Image> {
    let mut c = Canvas::default();
    match button {
        TouchButton::Slot(_) => return None,
        TouchButton::Fire | TouchButton::FireLeft => {
            // Diagonal bullet silhouette (matching PUBG / Delta Force).
            c.line(18.0, 46.0, 38.0, 26.0, 10.0);
            c.line(38.0, 26.0, 48.0, 16.0, 5.0);
            c.disc(48.0, 16.0, 2.2);
            c.line(14.0, 50.0, 20.0, 44.0, 8.0);
        }
        TouchButton::Aim => {
            // Tactical crosshair reticle.
            c.ring(32.0, 32.0, 15.0, 3.2);
            c.line(32.0, 9.0, 32.0, 22.0, 3.2);
            c.line(32.0, 42.0, 32.0, 55.0, 3.2);
            c.line(9.0, 32.0, 22.0, 32.0, 3.2);
            c.line(42.0, 32.0, 55.0, 32.0, 3.2);
            c.disc(32.0, 32.0, 2.5);
        }
        TouchButton::Reload => {
            // Circular arrows icon.
            c.arc(32.0, 32.0, 15.0, 3.6, -2.5, -0.35);
            c.arc(32.0, 32.0, 15.0, 3.6, 0.65, 2.8);
            c.line(47.0, 27.0, 41.0, 21.0, 3.4);
            c.line(47.0, 27.0, 52.0, 21.0, 3.4);
            c.line(17.0, 37.0, 12.0, 43.0, 3.4);
            c.line(17.0, 37.0, 23.0, 43.0, 3.4);
        }
        TouchButton::Jump => {
            // Upward jump chevron + figure head.
            c.line(16.0, 36.0, 32.0, 16.0, 4.5);
            c.line(48.0, 36.0, 32.0, 16.0, 4.5);
            c.line(20.0, 48.0, 44.0, 48.0, 3.5);
        }
        TouchButton::Crouch => {
            // Downward crouch chevron + base line.
            c.line(16.0, 20.0, 32.0, 38.0, 4.5);
            c.line(48.0, 20.0, 32.0, 38.0, 4.5);
            c.line(18.0, 48.0, 46.0, 48.0, 3.5);
        }
        TouchButton::Prone => {
            // Flat prone silhouette bar + head dot.
            c.disc(46.0, 36.0, 5.0);
            c.line(12.0, 40.0, 38.0, 40.0, 5.5);
            c.line(10.0, 48.0, 54.0, 48.0, 3.0);
        }
        TouchButton::Heal => {
            // Medical cross.
            c.rect(26.0, 14.0, 38.0, 50.0);
            c.rect(14.0, 26.0, 50.0, 38.0);
        }
        TouchButton::Brick => {
            // Angled brick block.
            c.rect(14.0, 24.0, 50.0, 42.0);
            c.line(14.0, 24.0, 22.0, 18.0, 3.0);
            c.line(50.0, 24.0, 42.0, 18.0, 3.0);
            c.line(22.0, 18.0, 42.0, 18.0, 3.0);
        }
        TouchButton::Bottle => {
            // Bottle silhouette.
            c.rect(27.0, 12.0, 37.0, 22.0);
            c.line(27.0, 22.0, 21.0, 30.0, 3.5);
            c.line(37.0, 22.0, 43.0, 30.0, 3.5);
            c.rect(21.0, 30.0, 43.0, 52.0);
        }
        TouchButton::Light => {
            // Flashlight body + beam rays.
            c.rect(16.0, 26.0, 36.0, 38.0);
            c.line(36.0, 26.0, 42.0, 20.0, 3.5);
            c.line(36.0, 38.0, 42.0, 44.0, 3.5);
            c.line(42.0, 20.0, 42.0, 44.0, 3.0);
            c.line(46.0, 24.0, 54.0, 19.0, 2.8);
            c.line(46.0, 32.0, 56.0, 32.0, 2.8);
            c.line(46.0, 40.0, 54.0, 45.0, 2.8);
        }
        TouchButton::Laser => {
            // Emitter dot + diagonal laser beam.
            c.disc(20.0, 44.0, 6.0);
            c.line(20.0, 44.0, 50.0, 14.0, 3.0);
            c.disc(50.0, 14.0, 3.0);
        }
        TouchButton::Use => {
            // Steering wheel / interact ring.
            c.ring(32.0, 32.0, 16.0, 3.6);
            c.disc(32.0, 32.0, 3.8);
            c.line(16.0, 32.0, 48.0, 32.0, 3.2);
            c.line(32.0, 32.0, 32.0, 48.0, 3.2);
        }
        TouchButton::SensDown => {
            c.line(18.0, 32.0, 46.0, 32.0, 5.0);
        }
        TouchButton::SensUp => {
            c.line(18.0, 32.0, 46.0, 32.0, 5.0);
            c.line(32.0, 18.0, 32.0, 46.0, 5.0);
        }
    }
    Some(c.into_image())
}
