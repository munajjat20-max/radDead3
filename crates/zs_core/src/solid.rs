//! Turned boxes standing on the ground (house walls, cars, tree trunks) and a grid to find them fast.

use std::collections::HashMap;

use crate::arena::Aabb;
use crate::math::Vec2;

/// Side of one grid cell in metres. A body or a short ray only ever looks at a few cells.
const CELL: f32 = 32.0;

/// A box turned by `yaw` about its centre, `height` tall, resting on the ground at `base`.
///
/// `yaw` turns the box's own x axis: it points along `(cos yaw, sin yaw)` on the ground plane.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Solid {
    pub centre: Vec2,
    /// Half the size along the box's own x and y.
    pub half: Vec2,
    pub yaw: f32,
    /// Height of the bottom above sea level, in metres.
    pub base: f32,
    pub height: f32,
}

impl Solid {
    /// Height of the top above sea level.
    pub fn top(&self) -> f32 {
        self.base + self.height
    }

    /// A point on the ground plane in the box's own frame, with the centre at the origin.
    pub fn to_local(&self, point: Vec2) -> Vec2 {
        let (sin, cos) = self.yaw.sin_cos();
        let d = point - self.centre;
        Vec2::new(d.x * cos + d.y * sin, -d.x * sin + d.y * cos)
    }

    /// The inverse of [`Solid::to_local`].
    pub fn to_world(&self, local: Vec2) -> Vec2 {
        let (sin, cos) = self.yaw.sin_cos();
        Vec2::new(
            local.x * cos - local.y * sin + self.centre.x,
            local.x * sin + local.y * cos + self.centre.y,
        )
    }

    /// The box in its own frame, grown by `margin` on every side.
    pub fn local_bounds(&self, margin: f32) -> Aabb {
        Aabb {
            min: Vec2::new(-self.half.x - margin, -self.half.y - margin),
            max: Vec2::new(self.half.x + margin, self.half.y + margin),
        }
    }

    pub fn contains(&self, point: Vec2) -> bool {
        self.local_bounds(0.0).contains(self.to_local(point))
    }

    /// How far along the segment `a`..`b` (0 to 1) it first touches the box.
    pub fn segment_entry(&self, a: Vec2, b: Vec2) -> Option<f32> {
        self.local_bounds(0.0)
            .segment_entry(self.to_local(a), self.to_local(b))
    }

    /// Radius of a circle around the centre that holds the whole box.
    fn reach(&self) -> f32 {
        self.half.length()
    }
}

/// Reads boxes from text, one per line: `centre_x,centre_y,half_x,half_y,yaw,base,height`.
/// Blank lines and a header line starting with a letter are skipped.
pub fn parse_solids(text: &str) -> Vec<Solid> {
    text.lines()
        .filter_map(|line| {
            let v: Vec<f32> = line
                .split(',')
                .map(|field| field.trim().parse().ok())
                .collect::<Option<_>>()?;
            let [cx, cy, hx, hy, yaw, base, height] = v[..] else {
                return None;
            };
            Some(Solid {
                centre: Vec2::new(cx, cy),
                half: Vec2::new(hx, hy),
                yaw,
                base,
                height,
            })
        })
        .collect()
}

/// Solids filed by the grid cells they touch.
#[derive(Debug, Clone, Default)]
pub struct SolidGrid {
    cells: HashMap<(i32, i32), Vec<u32>>,
}

fn cell_of(value: f32) -> i32 {
    (value / CELL).floor() as i32
}

impl SolidGrid {
    pub fn build(solids: &[Solid]) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (index, solid) in solids.iter().enumerate() {
            let reach = solid.reach();
            for x in cell_of(solid.centre.x - reach)..=cell_of(solid.centre.x + reach) {
                for y in cell_of(solid.centre.y - reach)..=cell_of(solid.centre.y + reach) {
                    cells.entry((x, y)).or_default().push(index as u32);
                }
            }
        }
        Self { cells }
    }

    /// Indices of the solids that may touch the rectangle `min`..`max` (possibly a few extra).
    pub fn candidates(&self, min: Vec2, max: Vec2) -> Vec<usize> {
        let mut found = Vec::new();
        for x in cell_of(min.x)..=cell_of(max.x) {
            for y in cell_of(min.y)..=cell_of(max.y) {
                if let Some(list) = self.cells.get(&(x, y)) {
                    found.extend(list.iter().map(|&i| i as usize));
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall() -> Solid {
        // A 4 m by 0.4 m wall turned a quarter circle, so it runs along y.
        Solid {
            centre: Vec2::new(10.0, 5.0),
            half: Vec2::new(2.0, 0.2),
            yaw: std::f32::consts::FRAC_PI_2,
            base: 3.0,
            height: 2.5,
        }
    }

    #[test]
    fn local_frame_round_trips_and_follows_the_turn() {
        let s = wall();
        let p = Vec2::new(10.1, 6.5);
        let back = s.to_world(s.to_local(p));
        assert!(back.distance(p) < 1e-4, "got {back:?}");
        assert!(s.contains(Vec2::new(10.0, 6.9)), "inside the long side");
        assert!(!s.contains(Vec2::new(11.9, 5.0)), "outside along x");
        assert!((s.top() - 5.5).abs() < 1e-6);
    }

    #[test]
    fn a_ray_enters_the_turned_wall_where_expected() {
        let s = wall();
        let t = s
            .segment_entry(Vec2::new(8.0, 5.0), Vec2::new(12.0, 5.0))
            .expect("crosses the wall");
        assert!((t - 0.45).abs() < 1e-4, "entry at x = 9.8, got {t}");
    }

    #[test]
    fn parser_reads_rows_and_skips_headers() {
        let text = "cx,cy,hx,hy,yaw,base,height\n1,2,0.5,0.25,0.1,6,3\n\nbad,row\n";
        let solids = parse_solids(text);
        assert_eq!(solids.len(), 1);
        assert!((solids[0].height - 3.0).abs() < 1e-6);
        assert_eq!(solids[0].half, Vec2::new(0.5, 0.25));
    }

    #[test]
    fn grid_finds_near_solids_and_not_far_ones() {
        let near = wall();
        let far = Solid {
            centre: Vec2::new(500.0, 500.0),
            ..wall()
        };
        let grid = SolidGrid::build(&[near, far]);
        let found = grid.candidates(Vec2::new(5.0, 0.0), Vec2::new(15.0, 10.0));
        assert_eq!(found, vec![0]);
    }
}
