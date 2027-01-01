//! The flat test room: bounds, box obstacles, collision and line of sight.

use crate::math::Vec2;
use crate::solid::{Solid, SolidGrid};
use crate::water::WaterField;

/// Obstacles at least this tall block line of sight. Lower cover blocks movement only.
pub const SIGHT_BLOCK_HEIGHT: f32 = 1.5;

/// An axis-aligned rectangle on the ground plane.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    /// Corner with the smallest x and y.
    pub min: Vec2,
    /// Corner with the largest x and y.
    pub max: Vec2,
}

impl Aabb {
    /// Builds a rectangle from two opposite corners given in any order.
    pub fn from_corners(a: Vec2, b: Vec2) -> Self {
        Self {
            min: Vec2::new(a.x.min(b.x), a.y.min(b.y)),
            max: Vec2::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    /// Centre of the rectangle.
    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Width (x) and depth (y) of the rectangle.
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    /// The same rectangle grown by `amount` on every side.
    pub fn expanded(&self, amount: f32) -> Self {
        Self {
            min: Vec2::new(self.min.x - amount, self.min.y - amount),
            max: Vec2::new(self.max.x + amount, self.max.y + amount),
        }
    }

    /// Whether `point` lies inside or on the edge.
    pub fn contains(&self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    /// The point of the rectangle nearest to `point`.
    pub fn closest_point(&self, point: Vec2) -> Vec2 {
        Vec2::new(
            point.x.clamp(self.min.x, self.max.x),
            point.y.clamp(self.min.y, self.max.y),
        )
    }

    /// Whether the segment from `a` to `b` touches the rectangle.
    pub fn intersects_segment(&self, a: Vec2, b: Vec2) -> bool {
        self.segment_entry(a, b).is_some()
    }

    /// How far along the segment from `a` (0) to `b` (1) it first touches the rectangle.
    pub fn segment_entry(&self, a: Vec2, b: Vec2) -> Option<f32> {
        let delta = b - a;
        let mut t_enter = 0.0_f32;
        let mut t_exit = 1.0_f32;
        let axes = [
            (a.x, delta.x, self.min.x, self.max.x),
            (a.y, delta.y, self.min.y, self.max.y),
        ];
        for (origin, direction, low, high) in axes {
            if direction.abs() < 1e-8 {
                if origin < low || origin > high {
                    return None;
                }
            } else {
                let inverse = 1.0 / direction;
                let mut t1 = (low - origin) * inverse;
                let mut t2 = (high - origin) * inverse;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                t_enter = t_enter.max(t1);
                t_exit = t_exit.min(t2);
                if t_enter > t_exit {
                    return None;
                }
            }
        }
        Some(t_enter)
    }
}

/// How much taller than the feet an obstacle can be and still be stepped onto, in metres: a
/// stair, a kerb, a door threshold. Taller is a wall to walk into or a ledge to climb.
pub const STEP_UP: f32 = 0.35;
/// How tall a body standing on the ground is taken to be when nothing else is known (zombies,
/// route finding), in metres. A box starting higher than this above the ground is overhead
/// (a roof, an upper floor, a lintel) and is walked under, not into.
pub const BODY_HEIGHT: f32 = 1.85;

/// A box in the room: footprint plus height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    /// Footprint on the ground.
    pub bounds: Aabb,
    /// Height above the floor, in metres.
    pub height: f32,
}

impl Obstacle {
    /// Whether this obstacle hides things behind it.
    pub fn blocks_sight(&self) -> bool {
        self.height >= SIGHT_BLOCK_HEIGHT
    }
}

/// The height of the land, read from a heightfield.
#[derive(Debug, Clone)]
struct Ground {
    field: WaterField,
    /// Where the arena's centre is on the heightfield: metres east of its west edge and south of
    /// its north edge.
    origin: Vec2,
}

/// A square floor with box obstacles, and optionally hills and turned boxes (the island map).
///
/// `obstacles` stand on a floor at height 0: they are for the flat test room. On the map the
/// obstacles are empty and everything standing on the land is a [`Solid`].
#[derive(Debug, Clone)]
pub struct Arena {
    half_extent: f32,
    obstacles: Vec<Obstacle>,
    ground: Option<Ground>,
    solids: Vec<Solid>,
    grid: SolidGrid,
    /// Holes in the solids that shots pass through.
    windows: Vec<Solid>,
    window_grid: SolidGrid,
    /// Bridge decks (they are among the solids too): over them the deck is the ground.
    decks: Vec<Solid>,
    deck_grid: SolidGrid,
    /// Where the walls are brick, so a shot into one throws chips.
    brick: Vec<Solid>,
    brick_grid: SolidGrid,
}

impl Arena {
    /// Builds an arena that spans `-half_extent..half_extent` on both axes.
    pub fn new(half_extent: f32, obstacles: Vec<Obstacle>) -> Self {
        Self {
            half_extent,
            obstacles,
            ground: None,
            solids: Vec::new(),
            grid: SolidGrid::default(),
            windows: Vec::new(),
            window_grid: SolidGrid::default(),
            decks: Vec::new(),
            deck_grid: SolidGrid::default(),
            brick: Vec::new(),
            brick_grid: SolidGrid::default(),
        }
    }

    /// Puts the arena on hills. `origin` is where the arena's centre is on the heightfield.
    pub fn with_ground(mut self, field: WaterField, origin: Vec2) -> Self {
        self.ground = Some(Ground { field, origin });
        self
    }

    /// Adds turned boxes: walls, cars, tree trunks.
    pub fn with_solids(mut self, solids: Vec<Solid>) -> Self {
        self.grid = SolidGrid::build(&solids);
        self.solids = solids;
        self
    }

    /// Appends extra turned boxes (such as streamed buildings/wrecks) and rebuilds the spatial grid.
    pub fn extend_solids(&mut self, extra: impl IntoIterator<Item = Solid>) {
        self.solids.extend(extra);
        self.grid = SolidGrid::build(&self.solids);
    }

    /// Adds windows: a shot meeting a solid inside one of these boxes goes on through. Bodies,
    /// thrown things and eyes are not affected.
    pub fn with_windows(mut self, windows: Vec<Solid>) -> Self {
        self.window_grid = SolidGrid::build(&windows);
        self.windows = windows;
        self
    }

    /// Says which places are bridge decks. A body whose height nobody keeps (a zombie, a car, a
    /// route) is on the deck there, never in the river under it. The decks hold nobody up by
    /// themselves: they must be among the solids as well.
    pub fn with_decks(mut self, decks: Vec<Solid>) -> Self {
        self.deck_grid = SolidGrid::build(&decks);
        self.decks = decks;
        self
    }

    /// Adds the footprints of the brick buildings.
    pub fn with_brick(mut self, brick: Vec<Solid>) -> Self {
        self.brick_grid = SolidGrid::build(&brick);
        self.brick = brick;
        self
    }

    /// Whether a wall hit at `point`, `height` up, is brick.
    pub fn is_brick(&self, point: Vec2, height: f32) -> bool {
        self.brick_grid
            .candidates(point, point)
            .map(|i| &self.brick[i])
            .any(|b| (b.base..b.top()).contains(&height) && b.contains(point))
    }

    fn in_window(&self, point: Vec2, height: f32) -> bool {
        self.window_grid
            .candidates(point, point)
            .map(|i| &self.windows[i])
            .any(|w| (w.base..w.top()).contains(&height) && w.contains(point))
    }

    /// How far along a shot from `from` to `to` (0 to 1) it goes through the glass of a window:
    /// the middle of a window box, across its thin side.
    pub fn pane_crossing(&self, from: Vec2, to: Vec2, rise_from: f32, rise_to: f32) -> Option<f32> {
        let min = Vec2::new(from.x.min(to.x), from.y.min(to.y));
        let max = Vec2::new(from.x.max(to.x), from.y.max(to.y));
        self.window_grid
            .candidates(min, max)
            .filter_map(|i| {
                let w = &self.windows[i];
                let (a, b) = (w.to_local(from), w.to_local(to));
                let thin_x = w.half.x <= w.half.y;
                let (a_thin, b_thin) = if thin_x { (a.x, b.x) } else { (a.y, b.y) };
                if a_thin * b_thin >= 0.0 {
                    return None;
                }
                let t = a_thin / (a_thin - b_thin);
                let at = a + (b - a) * t;
                let (along, half) = if thin_x { (at.y, w.half.y) } else { (at.x, w.half.x) };
                let height = rise_from + (rise_to - rise_from) * t;
                (along.abs() <= half && (w.base..w.top()).contains(&height)).then_some(t)
            })
            .min_by(f32::total_cmp)
    }

    /// The turned boxes.
    pub fn solids(&self) -> &[Solid] {
        &self.solids
    }

    /// Height of the bare land at `point`, or 0 on the flat test room.
    pub fn ground(&self, point: Vec2) -> f32 {
        self.ground
            .as_ref()
            .map_or(0.0, |g| g.field.ground_at(point + g.origin))
    }

    /// The ground of a body whose height nobody keeps: the land at `point`, or the bridge deck
    /// over it.
    pub fn footing(&self, point: Vec2) -> f32 {
        self.deck_grid
            .candidates(point, point)
            .map(|i| &self.decks[i])
            .filter(|d| d.contains(point))
            .map(Solid::top)
            .fold(self.ground(point), f32::max)
    }

    /// Height of the water surface at `point`, or `None` where the land is dry.
    pub fn water_level(&self, point: Vec2) -> Option<f32> {
        let level = self.ground.as_ref()?.field.level();
        (self.ground(point) < level).then_some(level)
    }

    /// Metres of water above feet `feet` metres up at `at`: 0 on dry land and on a bridge.
    pub fn water_depth(&self, at: Vec2, feet: f32) -> f32 {
        match &self.ground {
            // Feet over the surface need no look at the land: this runs for every cell of a route grid.
            Some(ground) if feet < ground.field.level() => self.water_level(at).map_or(0.0, |level| level - feet),
            _ => 0.0,
        }
    }

    /// How far along a flight from `from` at `rise_from` to `to` at `rise_to` (0 to 1) it goes
    /// through the surface of the water from above.
    pub fn water_entry(&self, from: Vec2, to: Vec2, rise_from: f32, rise_to: f32) -> Option<f32> {
        let level = self.ground.as_ref()?.field.level();
        if rise_from <= level || rise_to > level {
            return None;
        }
        let t = (rise_from - level) / (rise_from - rise_to);
        self.water_level(from + (to - from) * t).map(|_| t)
    }

    /// The highest thing under `point`: land, obstacle or solid, at any height.
    pub fn surface_at(&self, point: Vec2) -> f32 {
        self.surface_below(point, f32::INFINITY)
    }

    /// The highest top under `point` that is no higher than `height`: what something falling
    /// from `height` lands on (a floor under a roof, not the roof).
    pub fn surface_below(&self, point: Vec2, height: f32) -> f32 {
        let boxes = self
            .obstacles
            .iter()
            .filter(|o| o.height <= height && o.bounds.contains(point))
            .map(|o| o.height);
        let solids = self
            .solids_near(point, 0.0)
            .filter(|s| s.top() <= height && s.contains(point))
            .map(Solid::top);
        boxes.chain(solids).fold(self.ground(point), f32::max)
    }

    /// The lowest underside of anything over `point` that starts above `feet` (a ceiling, an
    /// upper floor, a lintel), or infinity under open sky.
    pub fn ceiling_above(&self, point: Vec2, feet: f32) -> f32 {
        self.solids_near(point, 0.0)
            .filter(|s| s.base > feet + STEP_UP && s.contains(point))
            .map(|s| s.base)
            .fold(f32::INFINITY, f32::min)
    }

    /// The floor a body on the ground stands on at `point`: the land or a bridge deck, or a
    /// floor, step or threshold built on it.
    pub fn floor_at(&self, point: Vec2) -> f32 {
        self.top_under(point, self.footing(point))
    }

    fn solids_near(&self, point: Vec2, reach: f32) -> impl Iterator<Item = &Solid> {
        let r = Vec2::new(reach, reach);
        self.grid
            .candidates(point - r, point + r)
            .map(|i| &self.solids[i])
    }

    /// Everything that stands within about `reach` of `point`, the test room's boxes too.
    pub fn solids_round(&self, point: Vec2, reach: f32) -> Vec<Solid> {
        let boxes = self.obstacles.iter().map(|o| Solid {
            centre: o.bounds.center(),
            half: o.bounds.size() * 0.5,
            yaw: 0.0,
            base: 0.0,
            height: o.height,
        });
        boxes.chain(self.solids_near(point, reach).copied()).collect()
    }

    fn solids_along(&self, a: Vec2, b: Vec2) -> impl Iterator<Item = &Solid> {
        self.grid.along(a, b).map(|i| &self.solids[i])
    }

    /// The grey test room used while the movement and zombie brains are tuned.
    ///
    /// A long divider wall with a gap at the east end, a narrow corridor in the
    /// north east, three low cover boxes and one pillar, on a 40 by 40 m floor.
    pub fn test_room() -> Self {
        let wall = |min_x: f32, min_y: f32, max_x: f32, max_y: f32, height: f32| Obstacle {
            bounds: Aabb::from_corners(Vec2::new(min_x, min_y), Vec2::new(max_x, max_y)),
            height,
        };
        Self::new(
            20.0,
            vec![
                // Divider wall: forces anything north of it to walk around the east end.
                wall(-20.0, -0.5, 4.0, 0.5, 3.0),
                // Corridor, 2.5 m wide.
                wall(8.0, -14.0, 8.5, -4.0, 3.0),
                wall(11.0, -14.0, 11.5, -4.0, 3.0),
                // Low cover: blocks walking but not sight.
                wall(-6.0, 6.0, -4.0, 8.0, 1.2),
                wall(2.0, 10.0, 3.5, 11.5, 1.2),
                wall(-12.0, 12.0, -9.0, 13.0, 1.2),
                // Pillar.
                wall(14.0, 8.0, 15.0, 9.0, 3.0),
            ],
        )
    }

    /// Half the side length of the square floor.
    pub fn half_extent(&self) -> f32 {
        self.half_extent
    }

    /// All obstacles in the room.
    pub fn obstacles(&self) -> &[Obstacle] {
        &self.obstacles
    }

    /// Whether a body of the given `clearance` can stand on the ground at `point`. Floors and
    /// steps low enough to step onto and anything overhead do not count against it.
    pub fn is_walkable(&self, point: Vec2, clearance: f32) -> bool {
        self.standing_depth(point, clearance).is_some()
    }

    /// How deep the water is for a body standing at `point`, or `None` where one of the given
    /// `clearance` cannot stand (see [`Arena::is_walkable`]).
    pub fn standing_depth(&self, point: Vec2, clearance: f32) -> Option<f32> {
        let limit = self.half_extent - clearance;
        if point.x.abs() > limit || point.y.abs() > limit {
            return None;
        }
        let feet = self.footing(point);
        let fits = self
            .obstacles
            .iter()
            .filter(|o| o.height > feet + STEP_UP)
            .all(|obstacle| !obstacle.bounds.expanded(clearance).contains(point))
            && self
                // The corner of a turned box grown by `clearance` reaches this much further.
                .solids_near(point, clearance * std::f32::consts::SQRT_2)
                .filter(|s| blocks_body(s, feet, feet + BODY_HEIGHT))
                .all(|s| !s.local_bounds(clearance).contains(s.to_local(point)));
        fits.then(|| self.water_depth(point, feet))
    }

    /// Pushes a circle of `radius` standing on the ground out of every obstacle and back
    /// inside the walls. Floors and steps are stood on and anything overhead is walked under.
    pub fn resolve_circle(&self, position: Vec2, radius: f32) -> Vec2 {
        let feet = self.floor_at(position);
        self.resolve_circle_between(position, radius, feet, feet + BODY_HEIGHT)
    }

    /// Like [`Arena::resolve_circle`] for a body whose feet are `feet` metres up: obstacles
    /// that low are stood on, not walked into.
    pub fn resolve_circle_above(&self, position: Vec2, radius: f32, feet: f32) -> Vec2 {
        self.resolve_circle_between(position, radius, feet, f32::INFINITY)
    }

    /// Like [`Arena::resolve_circle_above`] for a body whose head is `head` metres up: a box
    /// that starts above the head (a ceiling, an upper floor) does not push it.
    pub fn resolve_circle_between(&self, position: Vec2, radius: f32, feet: f32, head: f32) -> Vec2 {
        let mut resolved = position;
        // A few passes settle corners where two obstacles push in different directions.
        for _ in 0..4 {
            for obstacle in &self.obstacles {
                if obstacle.height <= feet + STEP_UP {
                    continue;
                }
                resolved = push_out(&obstacle.bounds, resolved, radius);
            }
            for solid in self.solids_near(resolved, radius + 1.0) {
                if !blocks_body(solid, feet, head) {
                    continue;
                }
                let local = solid.to_local(resolved);
                let pushed = push_out(&solid.local_bounds(0.0), local, radius);
                if pushed != local {
                    resolved = solid.to_world(pushed);
                }
            }
        }
        let limit = (self.half_extent - radius).max(0.0);
        Vec2::new(
            resolved.x.clamp(-limit, limit),
            resolved.y.clamp(-limit, limit),
        )
    }

    /// The top of the highest obstacle under `point` that feet `feet` metres up can stand on,
    /// or the land (0 on the flat room) if there is none.
    pub fn top_under(&self, point: Vec2, feet: f32) -> f32 {
        let boxes = self
            .obstacles
            .iter()
            .filter(|o| o.height <= feet + STEP_UP && o.bounds.contains(point))
            .map(|o| o.height);
        let solids = self
            .solids_near(point, 0.0)
            .filter(|s| s.top() <= feet + STEP_UP && s.contains(point))
            .map(Solid::top);
        boxes.chain(solids).fold(self.ground(point), f32::max)
    }

    /// Like [`Arena::top_under`] for a round foot of `radius` at `point`: the highest top the
    /// foot touches that the feet can step onto. A body walking up stairs is carried onto each
    /// step as its foot reaches it, before the body's edge meets the step after.
    pub fn top_under_circle(&self, point: Vec2, radius: f32, feet: f32) -> f32 {
        let boxes = self
            .obstacles
            .iter()
            .filter(|o| o.height <= feet + STEP_UP && o.bounds.closest_point(point).distance(point) <= radius)
            .map(|o| o.height);
        let solids = self
            .solids_near(point, radius)
            .filter(|s| {
                s.top() <= feet + STEP_UP && s.local_bounds(0.0).closest_point(s.to_local(point)).distance(s.to_local(point)) <= radius
            })
            .map(Solid::top);
        boxes.chain(solids).fold(self.ground(point), f32::max)
    }

    /// The top of an obstacle at `point` that is above feet `feet` metres up but no higher than
    /// `max_height`: a ledge to climb onto.
    /// How far, in metres, an obstacle at least `top` high continues from `from` along `dir`
    /// (up to `max`). Tells a thin wall, which is vaulted over, from a deep box, which is climbed.
    pub fn span_along(&self, from: Vec2, dir: Vec2, top: f32, max: f32) -> f32 {
        let mut along = 0.0;
        while along < max {
            let at = from + dir * along;
            let blocked = self
                .obstacles
                .iter()
                .any(|o| o.height >= top - 1e-3 && o.bounds.contains(at))
                || self
                    .solids_near(at, 0.0)
                    .any(|s| s.top() >= top - 1e-3 && s.contains(at));
            if !blocked {
                break;
            }
            along += 0.05;
        }
        along
    }

    pub fn ledge_at(&self, point: Vec2, feet: f32, max_height: f32) -> Option<f32> {
        let boxes = self
            .obstacles
            .iter()
            .filter(|o| {
                o.height > feet + STEP_UP && o.height <= max_height && o.bounds.contains(point)
            })
            .map(|o| o.height);
        // A box hanging overhead (its underside above the feet) is not a ledge to climb.
        let solids = self
            .solids_near(point, 0.0)
            .filter(|s| s.base <= feet + STEP_UP && s.top() > feet + STEP_UP && s.top() <= max_height && s.contains(point))
            .map(Solid::top);
        boxes.chain(solids).reduce(f32::max)
    }

    /// The first obstacle a thing flying from `from` at height `rise_from` to `to` at height
    /// `rise_to` runs into: how far along it (0 to 1) and the obstacle's top. A box it passes
    /// over or under where it enters (a low wall, a roof overhead) does not stop it.
    pub fn first_obstacle(&self, from: Vec2, to: Vec2, rise_from: f32, rise_to: f32) -> Option<(f32, f32)> {
        self.first_hit(from, to, rise_from, rise_to, false)
    }

    /// [`Arena::first_obstacle`] for a bullet: it also passes through windows.
    pub fn first_shot_obstacle(&self, from: Vec2, to: Vec2, rise_from: f32, rise_to: f32) -> Option<(f32, f32)> {
        self.first_hit(from, to, rise_from, rise_to, true)
    }

    fn first_hit(&self, from: Vec2, to: Vec2, rise_from: f32, rise_to: f32, shot: bool) -> Option<(f32, f32)> {
        let height = |t: f32| rise_from + (rise_to - rise_from) * t;
        let boxes = self.obstacles.iter().filter_map(|obstacle| {
            obstacle
                .bounds
                .segment_entry(from, to)
                .filter(|&t| height(t) < obstacle.height)
                .map(|t| (t, obstacle.height))
        });
        let solids = self.solids_along(from, to).filter_map(|s| {
            s.segment_entry(from, to)
                .filter(|&t| (s.base..s.top()).contains(&height(t)))
                .filter(|&t| !(shot && self.in_window(from + (to - from) * t, height(t))))
                .map(|t| (t, s.top()))
        });
        boxes.chain(solids).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Whether nothing stands between `from` and `to` at eye height: walls block, low cover,
    /// floors and roofs overhead do not.
    pub fn sight_clear(&self, from: Vec2, to: Vec2) -> bool {
        self.obstacles
            .iter()
            .filter(|obstacle| obstacle.blocks_sight())
            .all(|obstacle| !obstacle.bounds.intersects_segment(from, to))
            && self
                .solids_along(from, to)
                .filter(|s| {
                    let eye = self.footing(s.centre) + SIGHT_BLOCK_HEIGHT;
                    s.base <= eye && s.top() >= eye
                })
                .all(|s| s.segment_entry(from, to).is_none())
    }
}

/// Whether a solid stands in the way of a body from `feet` to `head`: taller than a step above
/// the feet, and starting below the head.
fn blocks_body(solid: &Solid, feet: f32, head: f32) -> bool {
    solid.top() > feet + STEP_UP && solid.base < head
}

fn push_out(bounds: &Aabb, position: Vec2, radius: f32) -> Vec2 {
    let closest = bounds.closest_point(position);
    let offset = position - closest;
    let distance = offset.length();
    if distance >= radius {
        return position;
    }
    if distance > 1e-5 {
        return closest + offset * (radius / distance);
    }
    // The centre is inside the box: leave through the nearest face.
    let to_left = position.x - bounds.min.x;
    let to_right = bounds.max.x - position.x;
    let to_top = position.y - bounds.min.y;
    let to_bottom = bounds.max.y - position.y;
    if to_left <= to_right && to_left <= to_top && to_left <= to_bottom {
        Vec2::new(bounds.min.x - radius, position.y)
    } else if to_right <= to_top && to_right <= to_bottom {
        Vec2::new(bounds.max.x + radius, position.y)
    } else if to_top <= to_bottom {
        Vec2::new(position.x, bounds.min.y - radius)
    } else {
        Vec2::new(position.x, bounds.max.y + radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brick_is_only_brick_inside_its_box() {
        let brick = crate::solid::parse_solids("cx,cz,hx,hz,yaw,base,height\n0,0,2,2,0,1,3\n");
        let arena = Arena::new(10.0, vec![]).with_brick(brick);
        assert!(arena.is_brick(Vec2::new(1.0, 1.0), 2.0));
        assert!(!arena.is_brick(Vec2::new(3.0, 1.0), 2.0), "beside it");
        assert!(!arena.is_brick(Vec2::new(1.0, 1.0), 5.0), "over it");
    }

    #[test]
    fn segment_hits_and_misses_a_box() {
        let boxed = Aabb::from_corners(Vec2::new(-1.0, -1.0), Vec2::new(1.0, 1.0));
        assert!(boxed.intersects_segment(Vec2::new(-3.0, 0.0), Vec2::new(3.0, 0.0)));
        assert!(!boxed.intersects_segment(Vec2::new(-3.0, 2.0), Vec2::new(3.0, 2.0)));
        assert!(
            !boxed.intersects_segment(Vec2::new(-3.0, 0.0), Vec2::new(-2.0, 0.0)),
            "stops short"
        );
        assert!(
            boxed.intersects_segment(Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.5)),
            "starts inside"
        );
    }

    #[test]
    fn circle_is_pushed_out_of_a_wall_and_back_inside_the_room() {
        let arena = Arena::test_room();
        let pushed = arena.resolve_circle(Vec2::new(0.0, 0.2), 0.4);
        assert!(
            !arena.obstacles()[0].bounds.expanded(0.39).contains(pushed),
            "still in the wall: {pushed:?}"
        );
        let clamped = arena.resolve_circle(Vec2::new(30.0, -30.0), 0.4);
        assert!(
            (clamped.x - 19.6).abs() < 1e-4 && (clamped.y + 19.6).abs() < 1e-4,
            "got {clamped:?}"
        );
    }

    #[test]
    fn tall_walls_block_sight_but_low_cover_does_not() {
        let arena = Arena::test_room();
        assert!(
            !arena.sight_clear(Vec2::new(-10.0, 5.0), Vec2::new(-10.0, -5.0)),
            "divider wall"
        );
        assert!(
            arena.sight_clear(Vec2::new(-8.0, 7.0), Vec2::new(-2.0, 7.0)),
            "low cover at 1.2 m"
        );
        assert!(
            arena.sight_clear(Vec2::new(0.0, 15.0), Vec2::new(0.0, 5.0)),
            "open floor"
        );
    }

    #[test]
    fn walkable_respects_clearance() {
        let arena = Arena::test_room();
        assert!(arena.is_walkable(Vec2::new(0.0, 15.0), 0.45));
        assert!(
            !arena.is_walkable(Vec2::new(0.0, 0.9), 0.45),
            "too close to the divider"
        );
        assert!(
            !arena.is_walkable(Vec2::new(19.8, 0.0), 0.45),
            "too close to the edge"
        );
    }
}

#[cfg(test)]
mod map_tests {
    use super::*;

    /// A 3 by 3 heightfield 20 m across rising 1 m per 10 m going east.
    fn hill() -> WaterField {
        let heights: Vec<u8> = (0..9)
            .flat_map(|i| ((i % 3) as f32).to_le_bytes())
            .collect();
        WaterField::from_f32_le(&heights, 20.0, 0.0).expect("square grid")
    }

    fn wall() -> Solid {
        // 4 m long, 0.4 m thick, turned so it runs along y, 3 m tall standing on 5 m ground.
        Solid {
            centre: Vec2::new(10.0, 0.0),
            half: Vec2::new(2.0, 0.2),
            yaw: std::f32::consts::FRAC_PI_2,
            base: 5.0,
            height: 3.0,
        }
    }

    #[test]
    fn ground_follows_the_heightfield_from_the_arena_centre() {
        let arena = Arena::new(50.0, vec![]).with_ground(hill(), Vec2::new(10.0, 10.0));
        assert!(arena.ground(Vec2::new(-10.0, 0.0)).abs() < 1e-5, "west edge");
        assert!((arena.ground(Vec2::new(0.0, 0.0)) - 1.0).abs() < 1e-5, "middle");
        assert!((arena.ground(Vec2::new(10.0, 0.0)) - 2.0).abs() < 1e-5, "east edge");
    }

    /// Level land 5 m up, where `wall` stands.
    fn plateau() -> WaterField {
        let heights: Vec<u8> = (0..9).flat_map(|_| 5.0_f32.to_le_bytes()).collect();
        WaterField::from_f32_le(&heights, 100.0, 0.0).expect("square grid")
    }

    #[test]
    fn a_turned_wall_blocks_walking_sight_and_shots() {
        let arena = Arena::new(50.0, vec![]).with_ground(plateau(), Vec2::new(50.0, 50.0)).with_solids(vec![wall()]);
        let pushed = arena.resolve_circle_above(Vec2::new(9.9, 0.0), 0.4, 5.0);
        assert!(pushed.x < 9.5, "pushed out west of the wall, got {pushed:?}");
        assert!(!arena.sight_clear(Vec2::new(5.0, 0.0), Vec2::new(15.0, 0.0)));
        let (t, top) = arena
            .first_obstacle(Vec2::new(5.0, 0.0), Vec2::new(15.0, 0.0), 6.5, 6.5)
            .expect("hits the wall");
        assert!((t - 0.48).abs() < 1e-4 && (top - 8.0).abs() < 1e-5, "{t} {top}");
        assert!(arena.is_walkable(Vec2::new(5.0, 0.0), 0.4));
        assert!(!arena.is_walkable(Vec2::new(10.0, 1.0), 0.4));
    }

    #[test]
    fn standing_height_is_the_land_unless_a_box_is_low_enough() {
        let low = Solid { height: 0.5, ..wall() };
        let arena = Arena::new(50.0, vec![])
            .with_ground(hill(), Vec2::new(10.0, 10.0))
            .with_solids(vec![low]);
        // Ground there is 2 m; the box top is 5.5, too high to step onto from the land.
        assert!((arena.top_under(Vec2::new(10.0, 0.0), 2.0) - 2.0).abs() < 1e-5);
        assert!((arena.top_under(Vec2::new(10.0, 0.0), 5.5) - 5.5).abs() < 1e-5);
        assert!((arena.surface_at(Vec2::new(10.0, 0.0)) - 5.5).abs() < 1e-5);
    }

    /// A house: two walls with a 1 m doorway between them, a floor 10 cm up, an upper floor
    /// from 3 m and a roof, all on flat ground.
    fn house() -> Arena {
        let wall = |cx: f32, hx: f32| Solid { centre: Vec2::new(cx, 0.0), half: Vec2::new(hx, 0.1), yaw: 0.0, base: 0.0, height: 6.5 };
        Arena::new(50.0, vec![]).with_solids(vec![
            wall(-2.75, 2.25),
            wall(2.75, 2.25),
            Solid { centre: Vec2::new(0.0, -3.0), half: Vec2::new(5.0, 2.9), yaw: 0.0, base: 0.0, height: 0.1 },
            Solid { centre: Vec2::new(0.0, -3.0), half: Vec2::new(5.0, 2.9), yaw: 0.0, base: 3.0, height: 0.2 },
            Solid { centre: Vec2::new(0.0, -3.0), half: Vec2::new(5.0, 2.9), yaw: 0.0, base: 6.3, height: 0.3 },
        ])
    }

    #[test]
    fn a_body_walks_through_a_doorway_onto_a_floor_under_a_ceiling() {
        let arena = house();
        let radius = 0.35;
        // Walk from outside (+y) through the 1 m doorway into the room.
        let mut at = Vec2::new(0.0, 2.0);
        let mut feet = arena.floor_at(at);
        for _ in 0..200 {
            let next = arena.resolve_circle_between(at + Vec2::new(0.0, -0.02), radius, feet, feet + 1.8);
            at = next;
            feet = arena.top_under(at, feet);
        }
        assert!(at.y < -1.5, "stuck at {at:?}");
        assert!((feet - 0.1).abs() < 1e-5, "standing on the floor, not the land: {feet}");
        assert!((arena.ceiling_above(at, feet) - 3.0).abs() < 1e-5);
        assert!(arena.is_walkable(Vec2::new(0.0, -3.0), 0.45), "the room is open ground for route finding");
        assert!(!arena.is_walkable(Vec2::new(-2.0, 0.0), 0.45), "the wall is not");
        assert!((arena.floor_at(Vec2::new(0.0, -3.0)) - 0.1).abs() < 1e-5);
    }

    #[test]
    fn shots_pass_through_windows_but_thrown_things_and_walls_do_not() {
        let solid = |hx, hy, base, height| Solid { centre: Vec2::new(0.0, 0.0), half: Vec2::new(hx, hy), yaw: 0.0, base, height };
        let arena = Arena::new(50.0, vec![])
            .with_solids(vec![solid(5.0, 0.15, 0.0, 3.0)])
            .with_windows(vec![solid(0.5, 0.35, 1.0, 1.0)]);
        let cross = |x: f32, height: f32| (Vec2::new(x, -2.0), Vec2::new(x, 2.0), height, height);
        let (a, b, h, k) = cross(0.0, 1.5);
        assert!(arena.first_shot_obstacle(a, b, h, k).is_none(), "through the window");
        assert!(arena.first_obstacle(a, b, h, k).is_some(), "thrown things still hit the pane");
        assert!(!arena.sight_clear(a, b), "sight is unchanged");
        let pane = arena.pane_crossing(a, b, h, k).expect("breaks the glass");
        assert!((pane - 0.5).abs() < 1e-4, "got {pane}");
        assert!(arena.pane_crossing(a, b, 0.5, 0.5).is_none(), "under the sill");
        for (x, height) in [(2.0, 1.5), (0.0, 0.5), (0.0, 2.5)] {
            let (a, b, h, k) = cross(x, height);
            assert!(arena.first_shot_obstacle(a, b, h, k).is_some(), "wall at x {x}, height {height}");
        }
    }

    #[test]
    fn shots_and_eyes_pass_under_roofs_and_stop_at_walls() {
        let arena = house();
        // From inside the room out through the doorway: clear. Through the wall: blocked.
        assert!(arena.sight_clear(Vec2::new(0.0, -3.0), Vec2::new(0.0, 8.0)));
        assert!(!arena.sight_clear(Vec2::new(-3.0, -3.0), Vec2::new(-3.0, 8.0)));
        assert!(arena.first_obstacle(Vec2::new(0.0, -3.0), Vec2::new(0.0, 8.0), 1.5, 1.5).is_none());
        let (_, top) = arena.first_obstacle(Vec2::new(-3.0, -3.0), Vec2::new(-3.0, 8.0), 1.5, 1.5).expect("wall");
        assert!((top - 6.5).abs() < 1e-5);
        // A shot high over the house from outside meets the roof.
        assert!(arena.first_obstacle(Vec2::new(0.0, -20.0), Vec2::new(0.0, 0.0), 6.4, 6.4).is_some());
        // Something dropped upstairs lands on the upper floor; outside, on the land.
        assert!((arena.surface_below(Vec2::new(0.0, -3.0), 4.0) - 3.2).abs() < 1e-5);
        assert!((arena.surface_below(Vec2::new(0.0, 5.0), 4.0)).abs() < 1e-5);
    }

    #[test]
    fn a_shot_enters_the_water_where_there_is_some() {
        // Land rising from 1 m deep in the west to 1 m high in the east.
        let heights: Vec<u8> = (0..9).flat_map(|i| ((i % 3) as f32 - 1.0).to_le_bytes()).collect();
        let field = WaterField::from_f32_le(&heights, 20.0, 0.0).expect("square grid");
        let arena = Arena::new(10.0, vec![]).with_ground(field, Vec2::new(10.0, 10.0));
        let (west, east) = (Vec2::new(-9.0, 0.0), Vec2::new(-5.0, 0.0));
        assert_eq!(arena.water_entry(west, east, 1.0, -1.0), Some(0.5));
        assert_eq!(arena.water_entry(west, east, -0.2, -1.0), None, "already under");
        assert_eq!(arena.water_entry(Vec2::new(5.0, 0.0), Vec2::new(6.0, 0.0), 1.0, -1.0), None, "over land");
    }

    #[test]
    fn a_step_is_stepped_onto_and_a_wall_is_not() {
        let step = Solid { centre: Vec2::new(0.0, 0.0), half: Vec2::new(1.0, 1.0), yaw: 0.0, base: 0.0, height: 0.18 };
        let arena = Arena::new(50.0, vec![]).with_solids(vec![step]);
        let pushed = arena.resolve_circle_between(Vec2::new(0.0, 1.2), 0.35, 0.0, 1.8);
        assert!((pushed.y - 1.2).abs() < 1e-6, "a 18 cm step does not push: {pushed:?}");
        assert!((arena.top_under(Vec2::new(0.0, 0.5), 0.0) - 0.18).abs() < 1e-6);
        let high = Solid { height: 0.5, ..step };
        let arena = Arena::new(50.0, vec![]).with_solids(vec![high]);
        let pushed = arena.resolve_circle_between(Vec2::new(0.0, 1.2), 0.35, 0.0, 1.8);
        assert!(pushed.y > 1.34, "a 50 cm box does: {pushed:?}");
    }
}
