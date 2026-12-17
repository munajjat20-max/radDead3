//! Grid pathfinding so zombies can walk around walls.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::arena::Arena;
use crate::math::Vec2;

const STRAIGHT_COST: u32 = 10;
const DIAGONAL_COST: u32 = 14;
const NEIGHBOURS: [(isize, isize); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];
/// How many rings of cells to search when a start or goal sits in a blocked cell.
const SNAP_RINGS: isize = 6;

/// A grid over the arena where each cell is either free or blocked.
///
/// Cells within `clearance` of an obstacle or the room edge are blocked, so a
/// body that follows a path never scrapes a wall.
#[derive(Debug, Clone, PartialEq)]
pub struct NavGrid {
    cell_size: f32,
    origin: Vec2,
    columns: usize,
    rows: usize,
    blocked: Vec<bool>,
}

impl NavGrid {
    /// Builds a grid over `arena` with square cells of `cell_size` metres.
    pub fn build(arena: &Arena, cell_size: f32, clearance: f32) -> Self {
        let side = (arena.half_extent() * 2.0 / cell_size).ceil() as usize;
        let origin = Vec2::new(-arena.half_extent(), -arena.half_extent());
        let mut grid = Self {
            cell_size,
            origin,
            columns: side,
            rows: side,
            blocked: vec![false; side * side],
        };
        for row in 0..side {
            for column in 0..side {
                let centre = grid.cell_centre(column, row);
                let index = grid.index(column, row);
                grid.blocked[index] = !arena.is_walkable(centre, clearance);
            }
        }
        grid
    }

    /// Builds a grid over only the square of `half` metres either side of `centre`, for a world
    /// too big to cover whole. Points outside it read as the nearest edge cell.
    pub fn build_window(arena: &Arena, centre: Vec2, half: f32, cell_size: f32, clearance: f32) -> Self {
        let side = (half * 2.0 / cell_size).ceil() as usize;
        let mut grid = Self {
            cell_size,
            origin: Vec2::new(centre.x - half, centre.y - half),
            columns: side,
            rows: side,
            blocked: vec![false; side * side],
        };
        for row in 0..side {
            for column in 0..side {
                let index = grid.index(column, row);
                grid.blocked[index] = !arena.is_walkable(grid.cell_centre(column, row), clearance);
            }
        }
        grid
    }

    /// The middle of the grid.
    pub fn centre(&self) -> Vec2 {
        let half = self.columns as f32 * self.cell_size * 0.5;
        Vec2::new(self.origin.x + half, self.origin.y + half)
    }

    /// Whether a body can stand at `point` according to the grid.
    pub fn is_free(&self, point: Vec2) -> bool {
        let (column, row) = self.cell_of(point);
        !self.blocked[self.index(column, row)]
    }

    /// Whether a straight walk from `from` to `to` stays on free cells.
    pub fn line_free(&self, from: Vec2, to: Vec2) -> bool {
        let distance = from.distance(to);
        let samples = (distance / (self.cell_size * 0.5)).ceil().max(1.0) as usize;
        (0..=samples).all(|sample| {
            let t = sample as f32 / samples as f32;
            self.is_free(from + (to - from) * t)
        })
    }

    /// Finds a walkable route from `from` to `to`, or `None` when the goal cannot be reached.
    ///
    /// The route lists the points to walk through, in order, not counting the start.
    /// A start or goal inside a blocked cell is moved to the nearest free cell.
    pub fn find_path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        // A straight walk needs no search (this is also what `smooth` would cut it down to),
        // which matters when dozens of zombies ask at once.
        if self.is_free(from) && self.is_free(to) && self.line_free(from, to) {
            return Some(vec![to]);
        }
        let start = self.nearest_free(self.cell_of(from))?;
        let goal = self.nearest_free(self.cell_of(to))?;
        let start_index = self.index(start.0, start.1);
        let goal_index = self.index(goal.0, goal.1);

        let cells = self.columns * self.rows;
        let mut cost = vec![u32::MAX; cells];
        let mut came_from = vec![usize::MAX; cells];
        let mut closed = vec![false; cells];
        let mut open = BinaryHeap::new();
        cost[start_index] = 0;
        open.push(Reverse((
            self.heuristic(start_index, goal_index),
            start_index,
        )));

        while let Some(Reverse((_, current))) = open.pop() {
            if closed[current] {
                continue;
            }
            closed[current] = true;
            if current == goal_index {
                break;
            }
            let (column, row) = (current % self.columns, current / self.columns);
            for (dx, dy) in NEIGHBOURS {
                let Some((next_column, next_row)) = self.offset(column, row, dx, dy) else {
                    continue;
                };
                let next = self.index(next_column, next_row);
                if self.blocked[next] {
                    continue;
                }
                let diagonal = dx != 0 && dy != 0;
                // Never cut a corner: both cells beside a diagonal step must be free.
                if diagonal
                    && (self.blocked[self.index(next_column, row)]
                        || self.blocked[self.index(column, next_row)])
                {
                    continue;
                }
                let step = if diagonal {
                    DIAGONAL_COST
                } else {
                    STRAIGHT_COST
                };
                let new_cost = cost[current] + step;
                if new_cost < cost[next] {
                    cost[next] = new_cost;
                    came_from[next] = current;
                    open.push(Reverse((new_cost + self.heuristic(next, goal_index), next)));
                }
            }
        }
        if cost[goal_index] == u32::MAX {
            return None;
        }

        let mut route = Vec::new();
        let mut at = goal_index;
        while at != start_index {
            route.push(self.cell_centre(at % self.columns, at / self.columns));
            at = came_from[at];
        }
        route.reverse();
        // Finish exactly on the requested point when it is free, not on a cell centre.
        if self.is_free(to) {
            if let Some(last) = route.last_mut() {
                *last = to;
            } else {
                route.push(to);
            }
        }
        Some(self.smooth(from, &route))
    }

    /// Drops waypoints that a straight walk can skip.
    fn smooth(&self, start: Vec2, route: &[Vec2]) -> Vec<Vec2> {
        let mut smoothed = Vec::new();
        let mut from = start;
        let mut next = 0;
        while next < route.len() {
            let furthest = (next..route.len())
                .rev()
                .find(|&index| self.line_free(from, route[index]))
                .unwrap_or(next);
            smoothed.push(route[furthest]);
            from = route[furthest];
            next = furthest + 1;
        }
        smoothed
    }

    fn heuristic(&self, from: usize, to: usize) -> u32 {
        let dx = (from % self.columns).abs_diff(to % self.columns) as u32;
        let dy = (from / self.columns).abs_diff(to / self.columns) as u32;
        let (long, short) = if dx > dy { (dx, dy) } else { (dy, dx) };
        short * DIAGONAL_COST + (long - short) * STRAIGHT_COST
    }

    fn nearest_free(&self, cell: (usize, usize)) -> Option<(usize, usize)> {
        if !self.blocked[self.index(cell.0, cell.1)] {
            return Some(cell);
        }
        for ring in 1..=SNAP_RINGS {
            let mut best: Option<((usize, usize), isize)> = None;
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs().max(dy.abs()) != ring {
                        continue;
                    }
                    let Some(candidate) = self.offset(cell.0, cell.1, dx, dy) else {
                        continue;
                    };
                    let distance = dx * dx + dy * dy;
                    if !self.blocked[self.index(candidate.0, candidate.1)]
                        && best.is_none_or(|(_, d)| distance < d)
                    {
                        best = Some((candidate, distance));
                    }
                }
            }
            if let Some((found, _)) = best {
                return Some(found);
            }
        }
        None
    }

    fn offset(&self, column: usize, row: usize, dx: isize, dy: isize) -> Option<(usize, usize)> {
        let new_column = column.checked_add_signed(dx)?;
        let new_row = row.checked_add_signed(dy)?;
        (new_column < self.columns && new_row < self.rows).then_some((new_column, new_row))
    }

    fn index(&self, column: usize, row: usize) -> usize {
        row * self.columns + column
    }

    fn cell_of(&self, point: Vec2) -> (usize, usize) {
        let column = ((point.x - self.origin.x) / self.cell_size)
            .floor()
            .clamp(0.0, (self.columns - 1) as f32);
        let row = ((point.y - self.origin.y) / self.cell_size)
            .floor()
            .clamp(0.0, (self.rows - 1) as f32);
        (column as usize, row as usize)
    }

    fn cell_centre(&self, column: usize, row: usize) -> Vec2 {
        Vec2::new(
            self.origin.x + (column as f32 + 0.5) * self.cell_size,
            self.origin.y + (row as f32 + 0.5) * self.cell_size,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> (Arena, NavGrid) {
        let arena = Arena::test_room();
        let nav = NavGrid::build(&arena, 0.5, 0.45);
        (arena, nav)
    }

    #[test]
    fn open_floor_gives_a_short_direct_path() {
        let (_, nav) = grid();
        let path = nav
            .find_path(Vec2::new(0.0, 15.0), Vec2::new(8.0, 15.0))
            .expect("open floor is reachable");
        assert!(
            path.len() <= 2,
            "smoothing should leave a straight line, got {path:?}"
        );
        assert_eq!(*path.last().expect("not empty"), Vec2::new(8.0, 15.0));
    }

    #[test]
    fn path_goes_around_the_east_end_of_the_divider() {
        let (_, nav) = grid();
        let from = Vec2::new(-10.0, 5.0);
        let to = Vec2::new(-10.0, -5.0);
        let path = nav.find_path(from, to).expect("the wall has a gap");
        assert!(
            path.iter().any(|p| p.x > 4.0),
            "must pass east of the wall end, got {path:?}"
        );
        let mut at = from;
        for point in &path {
            assert!(
                nav.line_free(at, *point),
                "segment {at:?} -> {point:?} crosses a blocked cell"
            );
            at = *point;
        }
    }

    #[test]
    fn goal_inside_a_wall_snaps_to_the_nearest_free_cell() {
        let (arena, nav) = grid();
        let path = nav
            .find_path(Vec2::new(0.0, 15.0), Vec2::new(0.0, 0.0))
            .expect("snaps outside the wall");
        let end = *path.last().expect("not empty");
        assert!(arena.is_walkable(end, 0.4), "ended in a wall at {end:?}");
    }

    #[test]
    fn blocked_cells_are_not_free() {
        let (_, nav) = grid();
        assert!(!nav.is_free(Vec2::new(0.0, 0.0)));
        assert!(nav.is_free(Vec2::new(0.0, 15.0)));
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn a_window_grid_covers_its_own_square_and_finds_a_way_round_a_wall() {
        let wall = crate::arena::Obstacle {
            bounds: crate::arena::Aabb::from_corners(Vec2::new(99.0, 95.0), Vec2::new(101.0, 105.0)),
            height: 3.0,
        };
        let arena = Arena::new(500.0, vec![wall]);
        let nav = NavGrid::build_window(&arena, Vec2::new(100.0, 100.0), 20.0, 0.5, 0.45);
        assert!(nav.centre().distance(Vec2::new(100.0, 100.0)) < 1e-3);
        assert!(!nav.is_free(Vec2::new(100.0, 100.0)));
        let path = nav.find_path(Vec2::new(95.0, 100.0), Vec2::new(105.0, 100.0)).expect("a way round");
        assert!(path.iter().any(|p| (p.y - 100.0).abs() > 4.0), "went round the wall");
    }
}
