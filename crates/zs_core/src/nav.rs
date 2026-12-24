//! Grid pathfinding so zombies can walk around walls.

use std::cell::RefCell;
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
    /// Which patch of joined-up free ground each cell belongs to (0 for a blocked cell), so a goal
    /// that cannot be reached is known at once instead of after searching the whole grid.
    patch: Vec<u32>,
}

/// What a route search notes down about one cell.
#[derive(Clone, Copy, Default)]
struct Note {
    /// The search that wrote it; notes of older searches count as blank.
    search: u32,
    cost: u32,
    came_from: u32,
    closed: bool,
}

/// The notes of every cell and the number of the last search. Kept between searches, because
/// clearing a quarter of a million cells costs more than most routes take to find.
#[derive(Default)]
struct Notes {
    search: u32,
    cells: Vec<Note>,
}

thread_local! {
    static NOTES: RefCell<Notes> = RefCell::default();
}

impl NavGrid {
    /// Builds a grid over `arena` with square cells of `cell_size` metres.
    pub fn build(arena: &Arena, cell_size: f32, clearance: f32) -> Self {
        Self::build_window(arena, Vec2::new(0.0, 0.0), arena.half_extent(), cell_size, clearance)
    }

    /// Builds a grid over only the square of `half` metres either side of `centre`, for a world
    /// too big to cover whole. Points outside it read as the nearest edge cell.
    pub fn build_window(arena: &Arena, centre: Vec2, half: f32, cell_size: f32, clearance: f32) -> Self {
        let side = (half * 2.0 / cell_size).ceil() as usize;
        let origin = Vec2::new(centre.x - half, centre.y - half);
        Self::fill(origin, side, cell_size, |_, _, at| !arena.is_walkable(at, clearance))
    }

    /// The same grid moved so its middle is within a cell of `centre`. Only the ground that was
    /// not covered before is looked at. `clearance` must be the one the grid was built with.
    #[must_use]
    pub fn moved_to(&self, arena: &Arena, centre: Vec2, clearance: f32) -> Self {
        let shift = (centre - self.centre()) * (1.0 / self.cell_size);
        let (right, down) = (shift.x.round() as isize, shift.y.round() as isize);
        let origin = self.origin + Vec2::new(right as f32, down as f32) * self.cell_size;
        Self::fill(origin, self.columns, self.cell_size, |column, row, at| {
            match self.offset(column, row, right, down) {
                Some((column, row)) => self.blocked[self.index(column, row)],
                None => !arena.is_walkable(at, clearance),
            }
        })
    }

    /// A square grid whose cells are blocked where `blocked(column, row, middle)` says so.
    fn fill(origin: Vec2, side: usize, cell_size: f32, blocked: impl Fn(usize, usize, Vec2) -> bool) -> Self {
        let mut grid = Self {
            cell_size,
            origin,
            columns: side,
            rows: side,
            blocked: Vec::new(),
            patch: Vec::new(),
        };
        grid.blocked = (0..side * side)
            .map(|index| {
                let (column, row) = (index % side, index / side);
                blocked(column, row, grid.cell_centre(column, row))
            })
            .collect();
        grid.patch = grid.patches();
        grid
    }

    /// Numbers the patches of free cells that join side to side. A diagonal step needs both cells
    /// beside it free, so it never joins two patches that the sides do not.
    fn patches(&self) -> Vec<u32> {
        let mut patch = vec![0; self.blocked.len()];
        let mut number = 0;
        let mut todo = Vec::new();
        for first in 0..patch.len() {
            if self.blocked[first] || patch[first] != 0 {
                continue;
            }
            number += 1;
            patch[first] = number;
            todo.push(first);
            while let Some(at) = todo.pop() {
                for (dx, dy) in &NEIGHBOURS[..4] {
                    let Some((column, row)) = self.offset(at % self.columns, at / self.columns, *dx, *dy) else {
                        continue;
                    };
                    let next = self.index(column, row);
                    if !self.blocked[next] && patch[next] == 0 {
                        patch[next] = number;
                        todo.push(next);
                    }
                }
            }
        }
        patch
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
        let free = |sample: usize| {
            let t = sample as f32 / samples as f32;
            self.is_free(from + (to - from) * t)
        };
        // Every fourth step first: a wall in the way is thicker than that, so it shows up sooner.
        (0..=samples).step_by(4).all(free) && (0..=samples).filter(|s| s % 4 != 0).all(free)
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

        if self.patch[start_index] != self.patch[goal_index] {
            return None;
        }
        let mut route = NOTES.with_borrow_mut(|notes| self.search(notes, start_index, goal_index));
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

    /// The cells of the cheapest route, from `goal` back to the one after `start`. The two must be
    /// in the same patch.
    fn search(&self, notes: &mut Notes, start: usize, goal: usize) -> Vec<Vec2> {
        let cells = self.columns * self.rows;
        if notes.cells.len() != cells || notes.search == u32::MAX {
            *notes = Notes { search: 0, cells: vec![Note::default(); cells] };
        }
        notes.search += 1;
        let search = notes.search;
        let blank = Note { search, cost: u32::MAX, came_from: 0, closed: false };
        let mut open = BinaryHeap::new();
        notes.cells[start] = Note { cost: 0, ..blank };
        open.push(Reverse((self.heuristic(start, goal), start as u32)));

        while let Some(Reverse((_, current))) = open.pop() {
            let current = current as usize;
            if notes.cells[current].closed {
                continue;
            }
            notes.cells[current].closed = true;
            if current == goal {
                break;
            }
            let cost = notes.cells[current].cost;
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
                let step = if diagonal { DIAGONAL_COST } else { STRAIGHT_COST };
                let note = &mut notes.cells[next];
                if note.search != search {
                    *note = blank;
                }
                if cost + step < note.cost {
                    note.cost = cost + step;
                    note.came_from = current as u32;
                    open.push(Reverse((cost + step + self.heuristic(next, goal), next as u32)));
                }
            }
        }

        let mut route = Vec::new();
        let mut at = goal;
        while at != start {
            route.push(self.cell_centre(at % self.columns, at / self.columns));
            at = notes.cells[at].came_from as usize;
        }
        route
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
        // Casting cuts toward zero and turns anything negative into 0: floor and clamp in one.
        let column = ((point.x - self.origin.x) / self.cell_size) as usize;
        let row = ((point.y - self.origin.y) / self.cell_size) as usize;
        (column.min(self.columns - 1), row.min(self.rows - 1))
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

    /// A field of scattered blocks, with one spot walled in.
    fn cluttered() -> Arena {
        let block = |x: f32, y: f32, w: f32, h: f32| crate::arena::Obstacle {
            bounds: crate::arena::Aabb::from_corners(Vec2::new(x, y), Vec2::new(x + w, y + h)),
            height: 3.0,
        };
        let mut rng = crate::Rng::new(5);
        let mut blocks: Vec<_> = (0..120)
            .map(|_| block(rng.signed() * 60.0, rng.signed() * 60.0, 1.0 + rng.signed().abs() * 6.0, 1.0))
            .collect();
        blocks.extend([block(-5.0, -5.0, 10.0, 1.0), block(-5.0, 4.0, 10.0, 1.0), block(-5.0, -5.0, 1.0, 10.0), block(4.0, -5.0, 1.0, 10.0)]);
        Arena::new(200.0, blocks)
    }

    #[test]
    fn a_moved_grid_is_the_same_as_one_built_on_the_spot() {
        let arena = cluttered();
        let start = NavGrid::build_window(&arena, Vec2::new(0.0, 0.0), 30.0, 0.5, 0.45);
        for to in [Vec2::new(12.0, -7.5), Vec2::new(-3.1, 0.2), Vec2::new(90.0, 90.0)] {
            let moved = start.moved_to(&arena, to, 0.45);
            assert!(moved.centre().distance(to) < 0.5);
            assert_eq!(moved, NavGrid::build_window(&arena, moved.centre(), 30.0, 0.5, 0.45));
        }
    }

    #[test]
    fn a_walled_in_goal_is_refused_and_every_other_route_is_walkable() {
        let arena = cluttered();
        let nav = NavGrid::build_window(&arena, Vec2::new(0.0, 0.0), 60.0, 0.5, 0.45);
        assert_eq!(nav.find_path(Vec2::new(-20.0, 0.0), Vec2::new(0.0, 0.0)), None);
        let mut rng = crate::Rng::new(11);
        let mut around = 0;
        for _ in 0..200 {
            let mut spot = || Vec2::new(rng.signed(), rng.signed()) * 55.0;
            let (from, to) = (spot(), spot());
            if !nav.is_free(from) || !nav.is_free(to) {
                continue;
            }
            let Some(path) = nav.find_path(from, to) else { continue };
            let mut at = from;
            for point in &path {
                assert!(nav.line_free(at, *point) || at.distance(*point) < 1.0, "{at:?} -> {point:?}");
                at = *point;
            }
            assert_eq!(at, to);
            around += usize::from(path.len() > 1);
        }
        assert!(around > 20, "only {around} routes went round something");
    }
}
