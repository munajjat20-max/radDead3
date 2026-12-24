//! Turned boxes standing on the ground (house walls, cars, tree trunks) and a grid to find them fast.

use crate::arena::Aabb;
use crate::math::Vec2;

/// Side of one grid cell in metres. A body or a short ray only ever looks at a few cells.
const CELL: f32 = 8.0;
/// Room for rounding when a solid is filed: thousands of metres from the middle of the map a
/// float is only good to a fraction of a millimetre.
const SLACK: f32 = 0.01;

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

    /// The smallest upright rectangle round the turned box, and a hair more.
    fn upright_bounds(&self) -> Aabb {
        let (sin, cos) = self.yaw.sin_cos();
        let reach = Vec2::new(
            self.half.x * cos.abs() + self.half.y * sin.abs() + SLACK,
            self.half.x * sin.abs() + self.half.y * cos.abs() + SLACK,
        );
        Aabb { min: self.centre - reach, max: self.centre + reach }
    }

    /// Size of one box in the form [`read_solids`] reads.
    pub const BYTES: usize = 28;

    pub fn to_le_bytes(&self) -> [u8; Self::BYTES] {
        let v = [self.centre.x, self.centre.y, self.half.x, self.half.y, self.yaw, self.base, self.height];
        let mut bytes = [0; Self::BYTES];
        for (place, value) in bytes.chunks_exact_mut(4).zip(v) {
            place.copy_from_slice(&value.to_le_bytes());
        }
        bytes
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

/// Reads boxes that `Solid::to_le_bytes` wrote, one after the other. The game's build script turns
/// the map's CSV files into this, so the phone does not parse megabytes of text at every start.
pub fn read_solids(bytes: &[u8]) -> Vec<Solid> {
    bytes
        .chunks_exact(Solid::BYTES)
        .map(|row| {
            let v: [f32; 7] =
                std::array::from_fn(|i| f32::from_le_bytes([row[i * 4], row[i * 4 + 1], row[i * 4 + 2], row[i * 4 + 3]]));
            Solid {
                centre: Vec2::new(v[0], v[1]),
                half: Vec2::new(v[2], v[3]),
                yaw: v[4],
                base: v[5],
                height: v[6],
            }
        })
        .collect()
}

/// One solid as a grid cell lists it.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// The upright rectangle round the turned box, so most solids are ruled out without a turn.
    bounds: Aabb,
    index: u32,
}

/// Solids filed by the grid cells they touch.
///
/// The cells are a plain row-by-row table over the land the solids cover; `starts` says where
/// each cell's entries begin in `entries` (and the next cell's start is where they end).
#[derive(Debug, Clone, Default)]
pub struct SolidGrid {
    first: (i32, i32),
    columns: i32,
    rows: i32,
    starts: Vec<u32>,
    entries: Vec<Entry>,
}

fn cell_of(value: f32) -> i32 {
    (value / CELL).floor() as i32
}

/// Whether two upright rectangles touch.
fn touch(a: &Aabb, b: &Aabb) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

/// The solids a [`SolidGrid`] query found, in the order they were added.
pub enum Found<'a> {
    /// The query fell inside one cell: its list is read in place.
    Cell(std::slice::Iter<'a, Entry>, Aabb),
    Gathered(std::vec::IntoIter<u32>),
}

impl Iterator for Found<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        match self {
            Self::Cell(entries, area) => entries.find(|e| touch(&e.bounds, area)).map(|e| e.index as usize),
            Self::Gathered(indices) => indices.next().map(|i| i as usize),
        }
    }
}

impl SolidGrid {
    pub fn build(solids: &[Solid]) -> Self {
        let bounds: Vec<Aabb> = solids.iter().map(Solid::upright_bounds).collect();
        let Some(all) = bounds.iter().copied().reduce(|a, b| Aabb {
            min: Vec2::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
            max: Vec2::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
        }) else {
            return Self::default();
        };
        let first = (cell_of(all.min.x), cell_of(all.min.y));
        let mut grid = Self {
            first,
            columns: cell_of(all.max.x) - first.0 + 1,
            rows: cell_of(all.max.y) - first.1 + 1,
            ..Self::default()
        };
        // Count each cell's entries, turn the counts into starts, then file them.
        grid.starts = vec![0; (grid.columns * grid.rows) as usize + 1];
        for b in &bounds {
            for cell in grid.cells(b) {
                grid.starts[cell + 1] += 1;
            }
        }
        for cell in 1..grid.starts.len() {
            grid.starts[cell] += grid.starts[cell - 1];
        }
        let mut next = grid.starts.clone();
        let blank = Entry { bounds: all, index: 0 };
        grid.entries = vec![blank; grid.starts[grid.starts.len() - 1] as usize];
        for (index, &bounds) in bounds.iter().enumerate() {
            for cell in grid.cells(&bounds) {
                grid.entries[next[cell] as usize] = Entry { bounds, index: index as u32 };
                next[cell] += 1;
            }
        }
        grid
    }

    /// The cells a rectangle touches, by their place in `starts`.
    fn cells(&self, area: &Aabb) -> impl Iterator<Item = usize> + use<> {
        let columns = self.columns;
        let x0 = (cell_of(area.min.x) - self.first.0).max(0);
        let x1 = (cell_of(area.max.x) - self.first.0).min(columns - 1);
        let y0 = (cell_of(area.min.y) - self.first.1).max(0);
        let y1 = (cell_of(area.max.y) - self.first.1).min(self.rows - 1);
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (y * columns + x) as usize))
    }

    fn entries(&self, cell: usize) -> &[Entry] {
        &self.entries[self.starts[cell] as usize..self.starts[cell + 1] as usize]
    }

    /// Indices of the solids that may touch the rectangle `min`..`max` (possibly a few extra),
    /// lowest first.
    pub fn candidates(&self, min: Vec2, max: Vec2) -> Found<'_> {
        let area = Aabb { min, max };
        let mut cells = self.cells(&area);
        let (one, more) = (cells.next(), cells.next());
        let (Some(one), Some(two)) = (one, more) else {
            let entries = one.map_or(&[][..], |cell| self.entries(cell));
            return Found::Cell(entries.iter(), area);
        };
        gathered(
            [one, two]
                .into_iter()
                .chain(cells)
                .flat_map(|cell| self.entries(cell))
                .filter(|e| touch(&e.bounds, &area)),
        )
    }

    /// Indices of the solids that may touch the segment from `a` to `b`, lowest first. Only the
    /// cells the segment passes through are looked at, not the whole rectangle round it.
    pub fn along(&self, a: Vec2, b: Vec2) -> Found<'_> {
        let (left, right) = if a.x <= b.x { (a, b) } else { (b, a) };
        let low = cell_of(left.x).max(self.first.0);
        let high = cell_of(right.x).min(self.first.0 + self.columns - 1);
        let height_at = move |x: f32| {
            let t = ((x - left.x) / (right.x - left.x)).clamp(0.0, 1.0);
            left.y + (right.y - left.y) * t
        };
        gathered(
            (low..=high)
                .flat_map(move |x| {
                    // The stretch of the segment inside this column of cells (all of it when the
                    // segment stays in one column, however steep).
                    let (y0, y1) = if cell_of(left.x) == cell_of(right.x) {
                        (left.y, right.y)
                    } else {
                        (height_at(x as f32 * CELL), height_at((x + 1) as f32 * CELL))
                    };
                    let middle = (x as f32 + 0.5) * CELL;
                    self.cells(&Aabb {
                        min: Vec2::new(middle, y0.min(y1) - SLACK),
                        max: Vec2::new(middle, y0.max(y1) + SLACK),
                    })
                })
                .flat_map(|cell| self.entries(cell))
                .filter(|e| e.bounds.intersects_segment(a, b)),
        )
    }
}

/// Every index once, lowest first (a solid is listed in each cell it touches).
fn gathered<'a>(entries: impl Iterator<Item = &'a Entry>) -> Found<'a> {
    let mut found: Vec<u32> = entries.map(|e| e.index).collect();
    found.sort_unstable();
    found.dedup();
    Found::Gathered(found.into_iter())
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
        assert_eq!(found.collect::<Vec<_>>(), vec![0]);
    }

    #[test]
    fn solids_survive_the_trip_through_bytes() {
        let solids = [wall(), Solid { yaw: -0.3, ..wall() }];
        let bytes: Vec<u8> = solids.iter().flat_map(Solid::to_le_bytes).collect();
        assert_eq!(read_solids(&bytes), solids);
    }

    /// On the real map, every query finds exactly the solids that looking at all of them finds.
    #[test]
    fn the_grid_misses_nothing_on_the_island() {
        let solids = parse_solids(include_str!("../../zs_game/assets/terrain/map_solids.csv"));
        assert!(solids.len() > 50_000);
        let grid = SolidGrid::build(&solids);
        let mut rng = crate::Rng::new(7);
        let mut hits = 0;
        for n in 0..240 {
            // Start next to something, so the queries are not all out at sea.
            let near = solids[rng.next_u32() as usize % solids.len()].centre;
            let a = near + Vec2::new(rng.signed(), rng.signed()) * 3.0;
            let reach = if n % 2 == 0 { 3.0 } else { 90.0 };
            let mut b = a + Vec2::new(rng.signed(), rng.signed()) * reach;
            match n % 10 {
                1 => b.x = a.x,
                3 => b.y = a.y,
                5 => b.x = a.x + 0.001,
                _ => {}
            }
            let on_the_way = |i: &usize| solids[*i].segment_entry(a, b).is_some();
            let want: Vec<usize> = (0..solids.len()).filter(on_the_way).collect();
            assert_eq!(grid.along(a, b).filter(on_the_way).collect::<Vec<_>>(), want, "ray {a:?} {b:?}");
            hits += want.len();

            let clearance = 0.5 + rng.signed().abs();
            let close = |i: &usize| solids[*i].local_bounds(clearance).contains(solids[*i].to_local(a));
            // As far as the corner of the grown box reaches.
            let r = Vec2::new(clearance, clearance) * std::f32::consts::SQRT_2;
            let want: Vec<usize> = (0..solids.len()).filter(close).collect();
            assert_eq!(grid.candidates(a - r, a + r).filter(close).collect::<Vec<_>>(), want, "spot {a:?}");
            hits += want.len();
        }
        assert!(hits > 200, "the queries met only {hits} solids");
    }
}
