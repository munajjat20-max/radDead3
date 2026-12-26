//! Grid pathfinding so zombies can walk around walls.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::arena::{Arena, STEP_UP};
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

/// Deepest water a zombie walks into, in metres, and the deepest for one that crawls.
pub const WADE_DEPTH: f32 = 0.9;
pub const CRAWL_DEPTH: f32 = 0.3;

/// What a cell is.
const FREE: u8 = 0;
/// Too deep to crawl through, not to wade.
const WADE: u8 = 1;
const BLOCKED: u8 = 2;

/// A walkable surface above the ground grid (stair treads, landings, upper floors).
#[derive(Debug, Clone, Copy, PartialEq)]
struct UpperCell {
    col: usize,
    row: usize,
    y: f32,
    kind: u8,
}

/// A grid over the arena where each cell is free, under water or blocked.
///
/// Cells within `clearance` of an obstacle or the room edge are blocked, so a
/// body that follows a path never scrapes a wall. Sparse upper-floor cells are
/// kept in `extra` for stairs and upper storeys.
#[derive(Debug, Clone, PartialEq)]
pub struct NavGrid {
    cell_size: f32,
    origin: Vec2,
    columns: usize,
    rows: usize,
    cells: Vec<u8>,
    /// For crawlers and for walkers: which patch of joined-up free ground each cell belongs to (0 for a blocked cell), so a goal
    /// that cannot be reached is known at once instead of after searching the whole grid.
    patch: [Vec<u32>; 2],
    /// Walkable upper-floor/stair cells above the base ground layer.
    extra: Vec<UpperCell>,
    /// Maps base cell index -> indices into `extra`.
    upper_at: HashMap<usize, Vec<usize>>,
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
        let mut grid = Self::fill(origin, side, cell_size, |_, _, at| Self::look(arena, at, clearance));
        grid.build_upper_floors(arena, clearance);
        grid
    }

    /// The same grid moved so its middle is within a cell of `centre`. Only the ground that was
    /// not covered before is looked at. `clearance` must be the one the grid was built with.
    #[must_use]
    pub fn moved_to(&self, arena: &Arena, centre: Vec2, clearance: f32) -> Self {
        let shift = (centre - self.centre()) * (1.0 / self.cell_size);
        let (right, down) = (shift.x.round() as isize, shift.y.round() as isize);
        let origin = self.origin + Vec2::new(right as f32, down as f32) * self.cell_size;
        let mut grid = Self::fill(origin, self.columns, self.cell_size, |column, row, at| {
            match self.offset(column, row, right, down) {
                Some((column, row)) => self.cells[self.index(column, row)],
                None => Self::look(arena, at, clearance),
            }
        });
        grid.build_upper_floors(arena, clearance);
        grid
    }

    fn look(arena: &Arena, at: Vec2, clearance: f32) -> u8 {
        match arena.standing_depth(at, clearance) {
            Some(depth) if depth <= CRAWL_DEPTH => FREE,
            Some(depth) if depth <= WADE_DEPTH => WADE,
            _ => BLOCKED,
        }
    }

    /// A square grid whose cells are what `cell(column, row, middle)` says.
    fn fill(origin: Vec2, side: usize, cell_size: f32, cell: impl Fn(usize, usize, Vec2) -> u8) -> Self {
        let mut grid = Self {
            cell_size,
            origin,
            columns: side,
            rows: side,
            cells: Vec::new(),
            patch: [Vec::new(), Vec::new()],
            extra: Vec::new(),
            upper_at: HashMap::new(),
        };
        grid.cells = (0..side * side)
            .map(|index| {
                let (column, row) = (index % side, index / side);
                cell(column, row, grid.cell_centre(column, row))
            })
            .collect();
        grid.patch[usize::from(WADE)] = grid.patches(WADE);
        // Away from the water the two are the same.
        grid.patch[usize::from(FREE)] =
            if grid.cells.contains(&WADE) { grid.patches(FREE) } else { grid.patch[usize::from(WADE)].clone() };
        grid
    }

    /// Numbers the patches of cells open to `most` that join side to side. A diagonal step needs both cells
    /// beside it free, so it never joins two patches that the sides do not.
    fn patches(&self, most: u8) -> Vec<u32> {
        fn root(joined: &[u32], mut number: u32) -> u32 {
            while joined[number as usize] != number {
                number = joined[number as usize];
            }
            number
        }
        let mut patch = vec![0; self.cells.len()];
        // Which lower number each number turned out to be the same patch as (itself if none).
        let mut joined = vec![0];
        for at in 0..patch.len() {
            if self.cells[at] > most {
                continue;
            }
            let left = if at % self.columns > 0 { patch[at - 1] } else { 0 };
            let up = if at >= self.columns { patch[at - self.columns] } else { 0 };
            patch[at] = match (left, up) {
                (0, 0) => {
                    joined.push(joined.len() as u32);
                    joined.len() as u32 - 1
                }
                (0, one) | (one, 0) => one,
                (left, up) if left == up => up,
                (left, up) => {
                    let (a, b) = (root(&joined, left), root(&joined, up));
                    joined[a.max(b) as usize] = a.min(b);
                    a.min(b)
                }
            };
        }
        // A number only ever points at a lower one, so one pass upwards settles them all.
        for number in 1..joined.len() {
            joined[number] = joined[joined[number] as usize];
        }
        for number in &mut patch {
            *number = joined[*number as usize];
        }
        patch
    }

    /// The middle of the grid.
    pub fn centre(&self) -> Vec2 {
        let half = self.columns as f32 * self.cell_size * 0.5;
        Vec2::new(self.origin.x + half, self.origin.y + half)
    }

    /// Whether a body can stand at `point` according to the grid, wading if it must.
    pub fn is_free(&self, point: Vec2) -> bool {
        self.is_open(point, WADE)
    }

    fn is_open(&self, point: Vec2, most: u8) -> bool {
        let (column, row) = self.cell_of(point);
        self.cells[self.index(column, row)] <= most
    }

    /// Whether a straight walk from `from` to `to` stays on free cells.
    pub fn line_free(&self, from: Vec2, to: Vec2) -> bool {
        self.line_open(from, to, WADE)
    }

    /// Whether a straight walk from `from` to `to` stays within water no deeper than `max_depth`.
    pub fn line_walkable(&self, from: Vec2, to: Vec2, max_depth: f32) -> bool {
        let most = if max_depth >= WADE_DEPTH { WADE } else { FREE };
        self.is_open(from, most) && self.is_open(to, most) && self.line_open(from, to, most)
    }

    /// Whether any sparse upper-floor/stair cells were found inside this window.
    pub fn upper_cell_count(&self) -> usize {
        self.extra.len()
    }

    /// Scans `arena.solids()` overlapping this window to add sparse walkable upper-floor and stair cells.
    fn build_upper_floors(&mut self, arena: &Arena, clearance: f32) {
        self.extra.clear();
        self.upper_at.clear();
        let half_w = self.columns as f32 * self.cell_size;
        let max_x = self.origin.x + half_w;
        let max_y = self.origin.y + half_w;
        let body_h = 1.85;
        let probe = clearance.min(0.28);
        for solid in arena.solids() {
            let (sy, cy) = solid.yaw.sin_cos();
            let ex = solid.half.x * cy.abs() + solid.half.y * sy.abs();
            let ey = solid.half.x * sy.abs() + solid.half.y * cy.abs();
            let (bmin_x, bmax_x) = (solid.centre.x - ex, solid.centre.x + ex);
            let (bmin_y, bmax_y) = (solid.centre.y - ey, solid.centre.y + ey);
            if bmax_x < self.origin.x || bmin_x > max_x || bmax_y < self.origin.y || bmin_y > max_y {
                continue;
            }
            let h = solid.top();
            // Skip tiny boxes/curbs below stair step height; stairs and upper floors start higher.
            let c0 = (((bmin_x - self.origin.x) / self.cell_size).floor() as isize).max(0) as usize;
            let c1 = (((bmax_x - self.origin.x) / self.cell_size).floor() as isize).min(self.columns as isize - 1).max(0) as usize;
            let r0 = (((bmin_y - self.origin.y) / self.cell_size).floor() as isize).max(0) as usize;
            let r1 = (((bmax_y - self.origin.y) / self.cell_size).floor() as isize).min(self.rows as isize - 1).max(0) as usize;
            if c0 > c1 || r0 > r1 {
                continue;
            }
            for row in r0..=r1 {
                for col in c0..=c1 {
                    let at = self.cell_centre(col, row);
                    if !solid.contains(at) {
                        continue;
                    }
                    let idx = self.index(col, row);
                    let base_y = arena.floor_at(at);
                    if h <= arena.ground(at) + 0.15 {
                        continue;
                    }
                    if h <= base_y + STEP_UP && self.cells[idx] <= WADE {
                        continue;
                    }
                    if arena.ceiling_above(at, h + 0.2) < h + body_h {
                        continue;
                    }
                    if arena.resolve_circle_between(at, probe, h, h + body_h).distance(at) > 0.08 {
                        continue;
                    }
                    let list = self.upper_at.entry(idx).or_default();
                    if list.iter().any(|&ei| (self.extra[ei].y - h).abs() < 0.25) {
                        continue;
                    }
                    let depth = arena.water_depth(at, h);
                    let kind = if depth <= CRAWL_DEPTH { FREE } else if depth <= WADE_DEPTH { WADE } else { BLOCKED };
                    if kind == BLOCKED {
                        continue;
                    }
                    let ei = self.extra.len();
                    self.extra.push(UpperCell { col, row, y: h, kind });
                    list.push(ei);
                }
            }
        }
    }

    /// True if a body can step cleanly between two adjacent positions/heights without climbing > STEP_UP
    /// or hitting a wall between them.
    fn can_step_3d(arena: &Arena, from: Vec2, from_y: f32, to: Vec2, to_y: f32) -> bool {
        let mut y = from_y;
        const STEPS: usize = 3;
        for s in 1..=STEPS {
            let t = s as f32 / STEPS as f32;
            let p = from + (to - from) * t;
            let next_y = arena.top_under(p, y);
            if next_y > y + STEP_UP {
                return false;
            }
            if arena.resolve_circle_between(p, 0.22, next_y, next_y + 1.8).distance(p) > 0.12 {
                return false;
            }
            y = next_y;
        }
        (y - to_y).abs() <= STEP_UP + 0.15
    }

    /// Whether a straight 3D walk stays at roughly the same floor without hitting walls or drops > STEP_UP.
    pub fn line_walkable_3d(
        &self,
        from: Vec2,
        from_feet: f32,
        to: Vec2,
        to_feet: f32,
        max_depth: f32,
        arena: &Arena,
    ) -> bool {
        if (from_feet - to_feet).abs() > STEP_UP * 2.0 {
            return false;
        }
        if (from_feet - arena.floor_at(from)).abs() < 0.6 && (to_feet - arena.floor_at(to)).abs() < 0.6 {
            return self.line_walkable(from, to, max_depth)
                && arena.first_obstacle(from, to, from_feet + 0.6, to_feet + 0.6).is_none();
        }
        if arena.first_obstacle(from, to, from_feet + 0.6, to_feet + 0.6).is_some() {
            return false;
        }
        let dist = from.distance(to);
        let samples = (dist / self.cell_size).ceil().max(1.0) as usize;
        let mut y = from_feet;
        for s in 1..=samples {
            let t = s as f32 / samples as f32;
            let p = from + (to - from) * t;
            let next_y = arena.top_under(p, y);
            if next_y > y + STEP_UP || next_y < y - 0.8 {
                return false;
            }
            if arena.water_depth(p, next_y) > max_depth {
                return false;
            }
            if arena.resolve_circle_between(p, 0.28, next_y, next_y + 1.8).distance(p) > 0.12 {
                return false;
            }
            y = next_y;
        }
        (y - to_feet).abs() <= STEP_UP * 2.0
    }

    /// Nearest 3D node (base cell index or `base_len + extra_idx`) to `(at, y)`.
    fn nearest_node_3d(&self, at: Vec2, y: f32, most: u8, arena: &Arena) -> Option<usize> {
        let base_len = self.cells.len();
        let (c0, r0) = self.cell_of(at);
        let mut best: Option<(f32, usize)> = None;
        for ring in 0..=SNAP_RINGS {
            let mut found_ring = false;
            for dr in -ring..=ring {
                for dc in -ring..=ring {
                    if dc.abs() != ring && dr.abs() != ring {
                        continue;
                    }
                    let Some((c, r)) = self.offset(c0, r0, dc, dr) else { continue };
                    let idx = self.index(c, r);
                    let pos = self.cell_centre(c, r);
                    let horiz = pos.distance(at);
                    if self.cells[idx] <= most {
                        let by = arena.floor_at(pos);
                        let score = horiz + (by - y).abs() * 2.5;
                        if best.is_none_or(|(b, _)| score < b) {
                            best = Some((score, idx));
                            found_ring = true;
                        }
                    }
                    if let Some(list) = self.upper_at.get(&idx) {
                        for &ei in list {
                            let uc = self.extra[ei];
                            if uc.kind <= most {
                                let score = horiz + (uc.y - y).abs() * 2.5;
                                if best.is_none_or(|(b, _)| score < b) {
                                    best = Some((score, base_len + ei));
                                    found_ring = true;
                                }
                            }
                        }
                    }
                }
            }
            if found_ring && ring >= 1 && best.is_some_and(|(s, _)| s < 1.2) {
                break;
            }
        }
        best.map(|(_, n)| n)
    }

    fn node_info(&self, node: usize, arena: &Arena) -> (usize, usize, Vec2, f32) {
        let base_len = self.cells.len();
        if node < base_len {
            let (c, r) = (node % self.columns, node / self.columns);
            let p = self.cell_centre(c, r);
            (c, r, p, arena.floor_at(p))
        } else {
            let uc = self.extra[node - base_len];
            (uc.col, uc.row, self.cell_centre(uc.col, uc.row), uc.y)
        }
    }

    /// 3D pathfinding over the flat ground grid plus sparse upper-floor/stair cells.
    /// If the exact goal is unreachable (e.g. a roof with no stairs), returns a path to the
    /// closest reachable point in 3D instead of leaving the zombie looping.
    pub fn find_path_3d(
        &self,
        from: Vec2,
        from_feet: f32,
        to: Vec2,
        to_feet: f32,
        max_depth: f32,
        arena: &Arena,
    ) -> Option<Vec<(Vec2, f32)>> {
        if self.line_walkable_3d(from, from_feet, to, to_feet, max_depth, arena) {
            return Some(vec![(to, to_feet)]);
        }
        let most = if max_depth >= WADE_DEPTH { WADE } else { FREE };
        if (from_feet - arena.floor_at(from)).abs() < 0.8 && (to_feet - arena.floor_at(to)).abs() < 0.8 {
            return self.find_path_within(from, to, max_depth).map(|v| {
                v.into_iter().map(|p| (p, arena.floor_at(p))).collect()
            });
        }
        let start = self.nearest_node_3d(from, from_feet, most, arena)?;
        let goal = self.nearest_node_3d(to, to_feet, most, arena)?;
        if start == goal {
            return Some(vec![(to, to_feet)]);
        }
        let base_len = self.cells.len();
        let (_, _, goal_pos, goal_y) = self.node_info(goal, arena);
        let heur = |pos: Vec2, y: f32| -> u32 {
            let d = pos.distance(goal_pos) + (y - goal_y).abs();
            (d / self.cell_size * STRAIGHT_COST as f32) as u32
        };

        let mut g_cost: HashMap<usize, u32> = HashMap::new();
        let mut came_from: HashMap<usize, usize> = HashMap::new();
        let mut open = BinaryHeap::new();
        g_cost.insert(start, 0);
        let (_, _, start_pos, start_y) = self.node_info(start, arena);
        open.push(Reverse((heur(start_pos, start_y), 0u32, start)));
        let mut best_fallback = (start_pos.distance(goal_pos) + (start_y - goal_y).abs() * 2.0, start);
        let mut expanded = 0usize;
        const MAX_EXPAND: usize = 2000;
        let mut found_goal = false;

        while let Some(Reverse((_, cost, current))) = open.pop() {
            if cost > *g_cost.get(&current).unwrap_or(&u32::MAX) {
                continue;
            }
            expanded += 1;
            if current == goal {
                found_goal = true;
                break;
            }
            if expanded > MAX_EXPAND {
                break;
            }
            let (col, row, cur_pos, cur_y) = self.node_info(current, arena);
            let dist_to_goal = cur_pos.distance(goal_pos) + (cur_y - goal_y).abs() * 2.0;
            if dist_to_goal < best_fallback.0 {
                best_fallback = (dist_to_goal, current);
            }
            for (dx, dy) in NEIGHBOURS {
                let Some((nc, nr)) = self.offset(col, row, dx, dy) else { continue };
                let nidx = self.index(nc, nr);
                let npos = self.cell_centre(nc, nr);
                let diag = dx != 0 && dy != 0;
                let step_base = if diag { DIAGONAL_COST } else { STRAIGHT_COST };

                // Check base ground layer neighbor
                if self.cells[nidx] <= most {
                    let ny = arena.floor_at(npos);
                    let dy_abs = (ny - cur_y).abs();
                    if dy_abs <= STEP_UP + 0.35
                        && ((current < base_len && dy_abs <= STEP_UP)
                            || Self::can_step_3d(arena, cur_pos, cur_y, npos, ny))
                    {
                        let next_cost = cost + step_base + ((ny - cur_y).abs() * 12.0) as u32;
                        if next_cost < *g_cost.get(&nidx).unwrap_or(&u32::MAX) {
                            g_cost.insert(nidx, next_cost);
                            came_from.insert(nidx, current);
                            open.push(Reverse((next_cost + heur(npos, ny), next_cost, nidx)));
                        }
                    }
                }
                // Check any sparse upper-floor neighbors in that column/row
                if let Some(list) = self.upper_at.get(&nidx) {
                    for &ei in list {
                        let uc = self.extra[ei];
                        if uc.kind > most {
                            continue;
                        }
                        if (uc.y - cur_y).abs() <= STEP_UP + 0.35
                            && Self::can_step_3d(arena, cur_pos, cur_y, npos, uc.y)
                        {
                            let node = base_len + ei;
                            let next_cost = cost + step_base + ((uc.y - cur_y).abs() * 12.0) as u32;
                            if next_cost < *g_cost.get(&node).unwrap_or(&u32::MAX) {
                                g_cost.insert(node, next_cost);
                                came_from.insert(node, current);
                                open.push(Reverse((next_cost + heur(npos, uc.y), next_cost, node)));
                            }
                        }
                    }
                }
            }
        }

        let end = if found_goal { goal } else { best_fallback.1 };
        if end == start {
            return None;
        }
        let mut route = Vec::new();
        let mut at = end;
        while at != start {
            let (_, _, p, y) = self.node_info(at, arena);
            route.push((p, y));
            at = *came_from.get(&at)?;
        }
        route.reverse();
        if found_goal {
            if let Some(last) = route.last_mut() {
                *last = (to, to_feet);
            }
        }
        Some(route)
    }

    fn line_open(&self, from: Vec2, to: Vec2, most: u8) -> bool {
        let distance = from.distance(to);
        let samples = (distance / (self.cell_size * 0.5)).ceil().max(1.0) as usize;
        let free = |sample: usize| {
            let t = sample as f32 / samples as f32;
            self.is_open(from + (to - from) * t, most)
        };
        // Every fourth step first: a wall in the way is thicker than that, so it shows up sooner.
        (0..=samples).step_by(4).all(free) && (0..=samples).filter(|s| s % 4 != 0).all(free)
    }

    /// Finds a walkable route from `from` to `to`, or `None` when the goal cannot be reached.
    ///
    /// The route lists the points to walk through, in order, not counting the start.
    /// A start or goal inside a blocked cell is moved to the nearest free cell.
    /// It wades through water up to [`WADE_DEPTH`].
    pub fn find_path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        self.find_path_within(from, to, WADE_DEPTH)
    }

    /// [`NavGrid::find_path`] through water no deeper than `max_depth` metres.
    ///
    /// shortcut: the grid only tells [`CRAWL_DEPTH`] from [`WADE_DEPTH`], so any `max_depth` below
    /// the second counts as the first; add a cell kind when a zombie needs a depth of its own.
    pub fn find_path_within(&self, from: Vec2, to: Vec2, max_depth: f32) -> Option<Vec<Vec2>> {
        let most = if max_depth >= WADE_DEPTH { WADE } else { FREE };
        // A straight walk needs no search (this is also what `smooth` would cut it down to),
        // which matters when dozens of zombies ask at once.
        if self.is_open(from, most) && self.is_open(to, most) && self.line_open(from, to, most) {
            return Some(vec![to]);
        }
        let start = self.nearest_open(self.cell_of(from), most)?;
        let goal = self.nearest_open(self.cell_of(to), most)?;
        let start_index = self.index(start.0, start.1);
        let goal_index = self.index(goal.0, goal.1);

        let patch = &self.patch[usize::from(most)];
        if patch[start_index] != patch[goal_index] {
            return None;
        }
        let mut route = NOTES.with_borrow_mut(|notes| self.search(notes, start_index, goal_index, most));
        route.reverse();
        // Finish exactly on the requested point when it is free, not on a cell centre.
        if self.is_open(to, most) {
            if let Some(last) = route.last_mut() {
                *last = to;
            } else {
                route.push(to);
            }
        }
        Some(self.smooth(from, &route, most))
    }

    /// The cells of the cheapest route, from `goal` back to the one after `start`. The two must be
    /// in the same patch.
    fn search(&self, notes: &mut Notes, start: usize, goal: usize, most: u8) -> Vec<Vec2> {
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
                if self.cells[next] > most {
                    continue;
                }
                let diagonal = dx != 0 && dy != 0;
                // Never cut a corner: both cells beside a diagonal step must be free.
                if diagonal
                    && (self.cells[self.index(next_column, row)] > most
                        || self.cells[self.index(column, next_row)] > most)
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
    fn smooth(&self, start: Vec2, route: &[Vec2], most: u8) -> Vec<Vec2> {
        let mut smoothed = Vec::new();
        let mut from = start;
        let mut next = 0;
        while next < route.len() {
            let furthest = (next..route.len())
                .rev()
                .find(|&index| self.line_open(from, route[index], most))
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

    fn nearest_open(&self, cell: (usize, usize), most: u8) -> Option<(usize, usize)> {
        if self.cells[self.index(cell.0, cell.1)] <= most {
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
                    if self.cells[self.index(candidate.0, candidate.1)] <= most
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

    /// A river along x = 0, `deep` metres in the middle and 2 m high banks from x = 10, on a 160 m map.
    fn river(deep: f32) -> Arena {
        const SIDE: usize = 65;
        let bytes: Vec<u8> = (0..SIDE * SIDE)
            .flat_map(|i| {
                let x = (i % SIDE) as f32 * 2.5 - 80.0;
                (x.abs() / 10.0 * (2.0 + deep) - deep).min(2.0).to_le_bytes()
            })
            .collect();
        let field = crate::WaterField::from_f32_le(&bytes, 160.0, 0.0).expect("square");
        Arena::new(80.0, Vec::new()).with_ground(field, Vec2::new(80.0, 80.0))
    }

    fn deepest_on(arena: &Arena, from: Vec2, path: &[Vec2]) -> f32 {
        let (mut at, mut deepest) = (from, 0.0_f32);
        for &to in path {
            for k in 0..=100 {
                let p = at + (to - at) * (k as f32 / 100.0);
                deepest = deepest.max(arena.water_depth(p, arena.floor_at(p)));
            }
            at = to;
        }
        deepest
    }

    #[test]
    fn zombies_wade_a_shallow_river_and_not_a_deep_one() {
        let (west, east) = (Vec2::new(-15.0, 0.0), Vec2::new(15.0, 0.0));
        let ford = river(0.7);
        let nav = NavGrid::build(&ford, 0.5, 0.45);
        assert!(nav.find_path(west, east).is_some(), "wades 0.7 m");
        assert_eq!(nav.find_path_within(west, east, CRAWL_DEPTH), None, "too deep to crawl");
        let deep = NavGrid::build(&river(2.0), 0.5, 0.45);
        assert_eq!(deep.find_path(west, east), None);
        assert!(deep.find_path(Vec2::new(-3.0, 0.0), west).is_some(), "one that ended up in the deep walks out");
    }

    #[test]
    fn zombies_take_the_bridge_and_never_the_water_beside_it() {
        // 8 m wide at y = 20, 2.2 m up, with railings along both edges.
        let deck = crate::Solid { centre: Vec2::new(0.0, 20.0), half: Vec2::new(12.0, 4.0), yaw: 0.0, base: 1.8, height: 0.4 };
        let rail = |y: f32| crate::Solid { centre: Vec2::new(0.0, y), half: Vec2::new(12.0, 0.15), yaw: 0.0, base: 1.2, height: 2.1 };
        let arena = river(2.0).with_solids(vec![deck, rail(16.0), rail(24.0)]).with_decks(vec![deck]);
        let nav = NavGrid::build(&arena, 0.5, 0.45);
        let (west, east) = (Vec2::new(-15.0, 0.0), Vec2::new(15.0, 0.0));
        for depth in [WADE_DEPTH, CRAWL_DEPTH] {
            let path = nav.find_path_within(west, east, depth).expect("over the bridge");
            assert!(deepest_on(&arena, west, &path) <= depth + 0.15, "{path:?}");
            assert!(path.iter().any(|p| p.y > 16.0), "{path:?}");
        }
        assert!((arena.floor_at(Vec2::new(0.0, 20.0)) - 2.2).abs() < 1e-5);
        assert!(arena.water_depth(Vec2::new(0.0, 20.0), 2.2).abs() < 1e-6, "dry on the deck");
        assert!((arena.water_depth(Vec2::new(0.0, 20.0), -2.0) - 2.0).abs() < 1e-5, "not under it");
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
