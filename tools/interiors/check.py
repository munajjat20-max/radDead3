#!/usr/bin/env python3
"""Measures the interiors and the prison yard against the "done" limits.

    python tools/interiors/check.py prison|compound|houses|civic [filter] [--json out.json]
    python tools/interiors/check.py before [filter] [--json out.json] [--map path/to/assets]
    python tools/interiors/check.py --self-test

One line per Space and one per Area; exit code 1 when anything fails. `filter` is part of an Area's
node, host or Space name. "empty 6.0 m2 (3.0x2.0 @ -4.0,2.5)" is the largest bare rectangle and its
middle (u, v). `before` measures the buildings of an existing map from its CSV files (coverage only).
"""
import argparse
import importlib
import json
import sys
from pathlib import Path

import numpy as np
from scipy.ndimage import distance_transform_edt, label

sys.path[:0] = [str(Path(__file__).resolve().parents[1])]
from fix_buildings import HEIGHT, RADIUS, STEP, read_csv, to_local, to_world    # noqa: E402

BEFORE = Path(__file__).resolve().parents[3] / "rd3-mapveh" / "crates" / "zs_game" / "assets"
CELL, ROOM, HALL, CIRCLE = 0.05, 9.0, 25.0, 16.0
YARD_U, YARD_V, HOUSE_V, GATE = 105.0, 90.0, -48.0, (0.0, 86.0, 0.0)
PRISON_TRIS = 40_000


# --- boxes and grids ----------------------------------------------------------------------------

def nine(boxes, spot=(0.0, 0.0, 0.0)):
    """Colliders, plain (6 numbers) or turned (9), as rows (u, v, yaw, u0, u1, v0, v1, base, top)
    after setting them down at `spot`."""
    out = np.array([b if len(b) == 9 else (0, 0, 0, *b) for b in boxes], float).reshape(-1, 9)
    u, v = to_world(*spot, out[:, 0], out[:, 1])
    out[:, 0], out[:, 1], out[:, 2] = u, v, out[:, 2] + spot[2]
    return out


def mark_boxes(marks):
    return [(u0, u1, v0, v1, y, y + 0.06) for u0, u1, v0, v1, y in marks]


def extent(b):
    """The upright rectangle round one row."""
    c = [to_world(b[0], b[1], b[2], p, q) for p in b[3:5] for q in b[5:7]]
    (u0, v0), (u1, v1) = np.min(c, 0), np.max(c, 0)
    return u0, u1, v0, v1


def near(boxes, us, vs, r):
    """Which points of the grid lie less than `r` from a box."""
    out = np.zeros((len(us), len(vs)), bool)
    for b in boxes:
        u0, u1, v0, v1 = extent(b)
        i0, i1 = np.searchsorted(us, (u0 - r, u1 + r))
        k0, k1 = np.searchsorted(vs, (v0 - r, v1 + r))
        if i0 < i1 and k0 < k1:
            p, q = to_local(b[0], b[1], b[2], us[i0:i1, None], vs[None, k0:k1])
            du = np.maximum(np.maximum(b[3] - p, p - b[4]), 0)
            dv = np.maximum(np.maximum(b[5] - q, q - b[6]), 0)
            out[i0:i1, k0:k1] |= du * du + dv * dv < r * r
    return out


def band(boxes, low, high):
    return boxes[(boxes[:, 8] > low) & (boxes[:, 7] < high)]


def largest(bare):
    """The largest all-true rectangle: (cells, i0, i1, k0, k1), ends exclusive."""
    best = (0, 0, 0, 0, 0)
    for i0 in range(len(bare)):
        rows = np.ones(bare.shape[1], bool)
        for i1 in range(i0, len(bare)):
            rows = rows & bare[i1]
            if not rows.any():
                break
            edge = np.flatnonzero(np.diff(np.r_[0, rows.astype(np.int8), 0]))
            runs = edge[1::2] - edge[::2]
            n = int(runs.argmax())
            if runs[n] * (i1 - i0 + 1) > best[0]:
                best = (int(runs[n]) * (i1 - i0 + 1), i0, i1 + 1, int(edge[2 * n]), int(edge[2 * n + 1]))
    return best


def coverage(space, boxes, floors=None, ceilings=None):
    """The largest bare rectangle of a Space: (m2, width u, width v, u, v), and its floor area.
    Bare: floor more than 0.5 m from every box. `floors`: where there is any floor to stand on."""
    us, vs = np.arange(space.u0 + 0.25, space.u1, 0.5), np.arange(space.v0 + 0.25, space.v1, 0.5)
    ground = np.ones((len(us), len(vs)), bool)
    for cover in (floors, ceilings):
        if cover is not None:
            ground &= near(cover, us, vs, 1e-6)
    bare = ground & ~near(band(boxes, space.y + 0.05, space.y + 2.0), us, vs, 0.5 + 1e-6)
    n, i0, i1, k0, k1 = largest(bare)
    where = (us[i0] + us[i1 - 1]) / 2, (vs[k0] + vs[k1 - 1]) / 2
    return (n * 0.25, (i1 - i0) * 0.5, (k1 - k0) * 0.5, *(map(float, where) if n else (0.0, 0.0))), float(ground.sum() * 0.25)


# --- walking ------------------------------------------------------------------------------------

class Storey:
    """Where a body of each radius can stand on one floor, and what it reaches from the starts."""

    def __init__(self, boxes, y, room, starts, cell=CELL, floors=None):
        u0, u1, v0, v1 = room
        self.us, self.vs, self.y, self.cell = np.arange(u0, u1 + cell, cell), np.arange(v0, v1 + cell, cell), y, cell
        self.boxes, self.starts = band(boxes, y + STEP, y + HEIGHT), starts
        self.ground = None if floors is None else near(floors, self.us, self.vs, 1e-6)
        self.done = {}

    def at(self, r):
        """(free, reached, labels) for radius `r`; half a cell of tolerance, so a gap of exactly 2 r passes."""
        if r not in self.done:
            free = ~near(self.boxes, self.us, self.vs, r - (0.52 * self.cell if r > RADIUS else 0.0))
            if self.ground is not None:
                free &= self.ground
            parts, _ = label(free)
            ids = {int(parts[c]) for s in self.starts for c in [self.nearest(free, *s[:2])] if c}
            self.done[r] = free, np.isin(parts, list(ids)) if ids else np.zeros_like(free), parts
        return self.done[r]

    def nearest(self, mask, u, v, within=0.6):
        """The cell of `mask` nearest (u, v), or None."""
        i0, i1 = np.searchsorted(self.us, (u - within, u + within))
        k0, k1 = np.searchsorted(self.vs, (v - within, v + within))
        cells = np.argwhere(mask[i0:i1, k0:k1]) + (i0, k0)
        if not len(cells):
            return None
        d = np.hypot(self.us[cells[:, 0]] - u, self.vs[cells[:, 1]] - v)
        n = int(d.argmin())
        return tuple(cells[n]) if d[n] <= within else None

    def sample(self, space, spot):
        """Grid cells under a Space standing at `spot`, as a rectangle of indices."""
        p = np.arange(space.u0 + self.cell / 2, space.u1, self.cell)
        q = np.arange(space.v0 + self.cell / 2, space.v1, self.cell)
        u, v = to_world(*spot, p[:, None], q[None, :])
        i = np.clip(np.rint((u - self.us[0]) / self.cell).astype(int), 0, len(self.us) - 1)
        k = np.clip(np.rint((v - self.vs[0]) / self.cell).astype(int), 0, len(self.vs) - 1)
        return p, q, i, k


def doorways(boxes, y):
    """Openings under a lintel between two walls: rows (u0, u1, v0, v1), square ones only."""
    flat = boxes[np.abs(np.sin(2 * boxes[:, 2])) < 1e-6]
    e = np.array([(*extent(b), b[7] - y, b[8] - y) for b in flat]).reshape(-1, 6)
    walls = e[(e[:, 4] < 0.5) & (e[:, 5] > 1.8)]
    out = []
    for u0, u1, v0, v1, base, _ in e[(e[:, 4] > 1.9) & (e[:, 4] < 2.7)]:
        along = 0 if u1 - u0 > v1 - v0 else 1
        long, thin = max(u1 - u0, v1 - v0), min(u1 - u0, v1 - v0)
        if thin > 0.45 or not 0.7 < long < 4.0:
            continue
        mu, mv = (u0 + u1) / 2, (v0 + v1) / 2
        if ((walls[:, 0] < mu) & (walls[:, 1] > mu) & (walls[:, 2] < mv) & (walls[:, 3] > mv)).any():
            continue
        ends = ((u0, (v0 + v1) / 2), (u1, (v0 + v1) / 2)) if along == 0 else (((u0 + u1) / 2, v0), ((u0 + u1) / 2, v1))
        touch = all(((walls[:, 0] < a + 0.06) & (walls[:, 1] > a - 0.06) & (walls[:, 2] < b + 0.06) & (walls[:, 3] > b - 0.06)).any() for a, b in ends)
        if touch and not any(np.allclose((u0, u1, v0, v1), d, atol=0.05) for d in out):
            out.append((u0, u1, v0, v1))
    return out


def wide_way(storey, space, doors):
    """Every doorway of a corridor or hall is joined to the others by a way 1.2 m wide: "" or what is not."""
    _, _, parts = storey.at(0.6)
    p, q, i, k = storey.sample(space, (0, 0, 0))
    here = parts[i, k]
    if not here.any():
        return "nowhere 1.2 m wide"
    sets = []
    for u0, u1, v0, v1 in doors:
        if u0 < space.u1 + 0.2 and u1 > space.u0 - 0.2 and v0 < space.v1 + 0.2 and v1 > space.v0 - 0.2:
            u, v = np.clip((u0 + u1) / 2, space.u0, space.u1), np.clip((v0 + v1) / 2, space.v0, space.v1)
            sets.append(((u, v), set(here[np.hypot(p[:, None] - u, q[None, :] - v) < 1.05]) - {0}))
    best = max(set(np.unique(here)) - {0}, key=lambda n: (sum(n in s for _, s in sets), (here == n).sum()))
    if space.name.startswith("corridor"):    # and from end to end
        axis, line = (0, p) if len(p) > len(q) else (1, q)
        span = line[(here == best).any(1 - axis)]
        if span[0] > line[0] + 2.0 or span[-1] < line[-1] - 2.0:
            return f"1.2 m wide only from {span[0]:.1f} to {span[-1]:.1f}"
    lost = [f"({u:.1f},{v:.1f})" for (u, v), s in sets if best not in s]
    return "no 1.2 m way to the door at " + " ".join(lost) if lost else ""


def flights(boxes, y):
    """Stairs that start on floor `y`: lists of (u, v, top, (du, dv) uphill, row), foot first."""
    steps = []
    for n, b in enumerate(boxes):
        u0, u1, v0, v1 = extent(b)
        if 0.2 <= min(u1 - u0, v1 - v0) <= 0.4 and max(u1 - u0, v1 - v0) >= 0.8 and y + 0.1 < b[8] < y + 3.4:
            steps.append(((u0 + u1) / 2, (v0 + v1) / 2, b[8], n))
    steps.sort(key=lambda s: s[2])
    out = []
    for s in steps:
        for f in out:
            u, v, top, _ = f[-1]
            if 0.08 < s[2] - top < 0.3 and 0.15 < np.hypot(s[0] - u, s[1] - v) < 0.45:
                f.append(s)
                break
        else:
            if s[2] < y + 0.3:
                out.append([s])
    return [f for f in out if len(f) >= 6]


def stairs(storey, boxes):
    """What blocks each flight that starts on this storey, and how many flights there are."""
    faults, found = [], flights(boxes, storey.y)
    for f in found:
        rest = np.delete(boxes, [s[3] for s in f], 0)
        way = np.array(f[-1][:2]) - f[0][:2]
        way /= np.linalg.norm(way)
        head = (*(np.array(f[-1][:2]) + way * 0.64), f[-1][2] + (f[-1][2] - f[-2][2]))
        for u, v, top in [s[:3] for s in f] + [head]:
            if near(band(rest, top + STEP, top + HEIGHT), np.array([u]), np.array([v]), RADIUS).any():
                faults.append(f"stairs blocked at ({u:.1f},{v:.1f}), {top - storey.y:.1f} m up")
                break
        foot = np.array(f[0][:2]) - way * 0.64
        if storey.nearest(storey.at(RADIUS)[1], *foot, 0.4) is None:
            faults.append(f"the foot of the stairs ({foot[0]:.1f},{foot[1]:.1f}) cannot be reached")
    return faults, len(found)


def walk(storey, space, spot, result):
    """Fills in what of a Space can be reached, and the pockets that cannot."""
    _, _, i, k = storey.sample(space, spot)
    free, seen, _ = storey.at(RADIUS)
    free, seen = free[i, k], seen[i, k]
    result["reach"] = round(float(seen.sum() / max(1, free.sum())), 3)
    parts, n = label(free & ~seen)
    for part in range(1, n + 1):
        cells = np.argwhere(parts == part)
        size = len(cells) * storey.cell ** 2
        if size >= 0.1:
            a, b = cells[len(cells) // 2]
            result["pockets"].append((round(size, 2), round(float(storey.us[i[a, b]]), 2), round(float(storey.vs[k[a, b]]), 2)))
    if not seen.any():
        result["fail"].append("cannot be entered")
        return
    if result["reach"] < 0.85:
        result["fail"].append(f"only {result['reach']:.0%} of the free floor can be reached")
    if not storey.at(0.5)[1][i, k].any():
        result["fail"].append("no way in 1.0 m wide")


# --- furniture ----------------------------------------------------------------------------------

def warnings(area, boxes, walls, doors_of):
    """Furniture through walls, in the air or in a doorway. `boxes`: this Area's own furniture."""
    out = []
    levels = sorted({s.y for s in area.spaces}) or [0.0]
    everything = np.concatenate([boxes, walls])
    ext = np.array([(*extent(b), b[7], b[8]) for b in everything]).reshape(-1, 6)
    lo, hi = ext[:, ::2], ext[:, 1::2]
    upright = np.arange(len(ext)) >= len(boxes)
    upright &= (hi[:, 2] - lo[:, 2] > 1.5) & ((hi - lo)[:, :2].min(1) < 0.5)
    for n in range(len(boxes)):
        a, b = lo[n], hi[n]
        name = f"box ({a[0]:.2f}..{b[0]:.2f}, {a[1]:.2f}..{b[1]:.2f}, y {a[2]:.2f}..{b[2]:.2f})"
        depth = np.minimum(b, hi) - np.maximum(a, lo)
        if (upright & (depth > 0.065).all(1)).any():
            out.append(f"{name} stands in a wall")
        floor = max([y for y in levels if y <= a[2] + 0.1], default=levels[0])
        if a[2] > floor + 0.05:
            over = (depth[:, :2] > 0).all(1)
            over[n] = False
            on = (over & (np.abs(hi[:, 2] - a[2]) < 0.07)).any()
            at_wall = (upright & (depth > -0.12).all(1)).any()
            if not on and not at_wall and b[2] < floor + 2.4:
                out.append(f"{name} hangs in the air")
        for u0, u1, v0, v1 in doors_of(floor):
            grow = (0.3 if u1 - u0 < v1 - v0 else -0.05), (0.3 if u1 - u0 > v1 - v0 else -0.05)
            if a[2] < floor + 2.0 and min(b[0], u1 + grow[0]) - max(a[0], u0 - grow[0]) > 0.01 and min(b[1], v1 + grow[1]) - max(a[1], v0 - grow[1]) > 0.01:
                out.append(f"{name} is in the doorway at ({(u0 + u1) / 2:.1f},{(v0 + v1) / 2:.1f})")
    out += [f"mark {u1 - u0:.1f} x {v1 - v0:.1f} m at ({(u0 + u1) / 2:.1f},{(v0 + v1) / 2:.1f}) is large: is that floor really used?"
            for u0, u1, v0, v1, _ in area.marks if min(u1 - u0, v1 - v0) > 2.0]
    return out


# --- areas --------------------------------------------------------------------------------------

def blank(space):
    return {"space": space.name, "hall": space.hall, "fail": [], "pockets": []}


def cover(space, boxes, floors, out):
    (size, w, d, u, v), out["floor_m2"] = coverage(space, boxes, floors)
    out["empty"] = {"m2": size, "w": w, "d": d, "u": round(u, 2), "v": round(v, 2)}
    limit = HALL if space.hall else ROOM
    if size > limit:
        out["fail"].append(f"bare {size:.1f} m2, the limit is {limit:.0f}")


def totals(area):
    m = area.model
    return {"area": area.node, "host": area.host, "triangles": m.triangles() if m else 0, "materials": len(m.parts) if m else 0,
            "colliders": len(area.solid), "fail": [], "warn": [], "spaces": []}


def floor_boxes(boxes, y):
    return boxes[(np.abs(boxes[:, 8] - y) <= STEP) & (boxes[:, 7] < y)]


def indoor(area, mates):
    """Every measure of one Area inside a building. `mates` share its building (other floors)."""
    out = totals(area)
    if not area.shell:
        out["fail"].append("`shell` is empty")
    if not area.spaces:
        out["fail"].append("no `spaces` to measure")
        return out
    boxes = nine([b for a in mates for b in a.solid] + list(area.shell))
    built = nine([a.solid[n] for a in mates for n in sorted(a.built)] + list(area.shell))
    marks = nine(mark_boxes([m for a in mates for m in a.marks]))
    stair_count = 0
    for y in sorted({s.y for s in area.spaces}):
        here = [s for s in area.spaces if s.y == y]
        starts = [s for s in area.starts if abs(s[2] - y) < 0.5]
        if not starts:
            out["fail"].append(f"no start on the floor at y {y:.2f}")
        ends = [(s.u0, s.v0) for s in here] + [(s.u1, s.v1) for s in here] + [s[:2] for s in starts]
        (u0, v0), (u1, v1) = np.min(ends, 0) - 0.6, np.max(ends, 0) + 0.6
        floors = floor_boxes(boxes, y)
        floors = floors if len(floors) else None
        storey = Storey(boxes, y, (u0, u1, v0, v1), starts, floors=floors)
        doors = doorways(built, y)
        for s in here:
            r = blank(s)
            level = None if floors is None else floors[np.abs(floors[:, 8] - y) <= 0.12]
            cover(s, np.concatenate([boxes, marks]), level, r)
            walk(storey, s, (0, 0, 0), r)
            if (s.hall or s.name.startswith("corridor")) and (fault := wide_way(storey, s, doors)):
                r["fail"].append(fault)
            out["spaces"].append(r)
        faults, n = stairs(storey, boxes)
        out["fail"] += faults
        stair_count += n
    out["stairs"] = stair_count
    own = [b for n, b in enumerate(area.solid) if n not in area.built]
    out["warn"] = warnings(area, nine(own), built, lambda y: doorways(built, y))
    return out


def prison_wall():
    """The wall round the yard as `landmarks.sites` builds it: the gate is the middle 14 m at +v."""
    u, v = YARD_U, YARD_V
    ring = [(-u, u, -v - 0.5, -v + 0.5), (-u - 0.5, -u + 0.5, -v, v), (u - 0.5, u + 0.5, -v, v), (-u, -7.0, v - 0.5, v + 0.5), (7.0, u, v - 0.5, v + 0.5)]
    towers = [(a - 3, a + 3, b - 3, b + 3) for a in (-u, u) for b in (-v, v)]
    return [(*b, -0.5, 5.0) for b in ring] + [(*b, -0.5, 9.0) for b in towers]


def circles(boxes, marks, open_=(), count=10):
    """The largest circles of the yard with nothing in them: [(diameter, u, v)]. `open_` are
    (Space, spot) whose inside may be bare."""
    cell = 0.25
    us, vs = np.arange(-YARD_U, YARD_U + cell, cell), np.arange(-YARD_V, YARD_V + cell, cell)
    things = np.concatenate([band(boxes, 0.1, 2.5), marks])
    d = distance_transform_edt(~near(things, us, vs, 0.71 * cell)) * cell + 0.71 * cell / 2    # the raster grows each thing by half that
    d[0], d[-1], d[:, 0], d[:, -1] = 0, 0, 0, 0
    for s, spot in open_:
        p, q = to_local(*spot, us[:, None], vs[None, :])
        d[(p > s.u0) & (p < s.u1) & (q > s.v0) & (q < s.v1)] = 0
    out = []
    while len(out) < count:
        i, k = np.unravel_index(int(d.argmax()), d.shape)
        r = float(d[i, k])
        if r < 1.0:
            break
        out.append((round(2 * r, 1), round(float(us[i]), 1), round(float(vs[k]), 1)))
        d[np.hypot(us[:, None] - us[i], vs[None, :] - vs[k]) < r] = 0
    return out


def outdoor(areas):
    """The prison yard: open circles over all of it, and every Space of its Areas."""
    from world_landmarks import prison_block
    from world_scenes import riot
    scene = riot()
    fixed = [nine(prison_wall()), nine(prison_block()[1], (0.0, HOUSE_V, 0.0)), nine([(-15.05, 15.05, -6.5, 7.4, 0.0, 3.0)], (0.0, HOUSE_V, 0.0)),
             nine(scene.solid)]
    spots = [(a, tuple(s) + (0.0,) * (3 - len(s))) for a in areas for s in (a.spots or [(0.0, 0.0, 0.0)])]
    boxes = np.concatenate(fixed + [nine(a.solid, s) for a, s in spots])
    marks = np.concatenate([nine(mark_boxes(getattr(scene, "marks", [])))] + [nine(mark_boxes(a.marks), s) for a, s in spots])
    yard = {"area": "yard", "host": "", "triangles": sum(a.model.triangles() for a, _ in spots if a.model) + scene.m.triangles(),
            "materials": len(scene.m.parts) + sum(len(a.model.parts) for a in areas if a.model), "colliders": len(boxes), "fail": [], "warn": [], "spaces": []}
    exercise = [(s, spot) for a, spot in spots for s in a.spaces if s.name.startswith("exercise") or a.node.removeprefix("Pr_").startswith("exercise")]
    for s, spot in exercise:
        things = np.concatenate([band(boxes, 0.1, 2.5), marks])
        p, q = to_local(*spot, things[:, 0], things[:, 1])
        mid = np.array([to_world(b[0], b[1], b[2], (b[3] + b[4]) / 2, (b[5] + b[6]) / 2) for b in things])
        p, q = to_local(*spot, mid[:, 0], mid[:, 1])
        n = int(((p > s.u0) & (p < s.u1) & (q > s.v0) & (q < s.v1)).sum())
        if n < 6:
            yard["fail"].append(f"{s.name} has only {n} fixtures")
    yard["circles"] = circles(boxes, marks, exercise)
    if yard["circles"] and yard["circles"][0][0] > CIRCLE:
        yard["fail"].append(f"{sum(c[0] > CIRCLE for c in yard['circles'])} open circles over {CIRCLE:.0f} m")
    storey = Storey(boxes, 0.0, (-YARD_U, YARD_U, -YARD_V, YARD_V), [GATE], cell=0.1)
    out = [yard]
    for area in areas:
        o = totals(area)
        for spot in [s for a, s in spots if a is area]:
            for s in area.spaces:
                r = blank(s)
                r["spot"] = spot
                if not s.name.startswith("exercise") and (s.u1 - s.u0) * (s.v1 - s.v0) <= 200:    # larger: the circle rule
                    cover(s, nine(list(area.solid) + mark_boxes(area.marks)), None, r)
                if s.y < 0.5:
                    walk(storey, s, spot, r)
                o["spaces"].append(r)
        built = nine([area.solid[n] for n in sorted(area.built)])
        o["warn"] = warnings(area, nine([b for n, b in enumerate(area.solid) if n not in area.built]), built, lambda y, b=built: doorways(b, y))
        out.append(o)
    return out


def run(module, areas):
    if module == "compound":
        return outdoor(areas)
    return [indoor(a, [b for b in areas if b is a or a.host and b.host == a.host and (b.looks == a.looks or not b.looks or not a.looks)]) for a in areas]


# --- the map as it was --------------------------------------------------------------------------

def before(assets=BEFORE, pattern=""):
    """One Area per enterable kind, its colliders read from the map: [(Area, base look's kit node)]."""
    from interiors.common import Area, Space
    rows = read_csv(assets / "terrain" / "map_instances.csv")[1:]
    solids = np.array(read_csv(assets / "terrain" / "map_solids.csv")[1:], float)
    kinds = {}
    for r in rows:
        kind = r[1].split("~")[0]
        if kind.startswith(("R2_", "R3_", "Block", "building ", "house_Mat", "Svc_", "Rs_", "Lm_terminal", "Lm_prison")) and not kind.endswith(("prison_tower", "_trim", "_grounds")) and "beach" not in kind:
            if kind not in kinds or "~" in kinds[kind][1] and "~" not in r[1]:
                kinds[kind] = r
    out = []
    for kind, r in sorted(kinds.items()):
        if pattern.lower() not in kind.lower():
            continue
        x, y, z, yaw = map(float, r[2:6])
        mine = solids[np.hypot(solids[:, 0] - x, solids[:, 1] - z) < 40]
        mine = mine[np.abs(mine[:, 5] - y) < 25]
        u, v = to_local(x, z, yaw, mine[:, 0], mine[:, 1])
        turn = (-mine[:, 4] - yaw + np.pi) % (2 * np.pi) - np.pi
        boxes = np.c_[u, v, turn, -mine[:, 2], mine[:, 2], -mine[:, 3], mine[:, 3], mine[:, 5] - y, mine[:, 5] - y + mine[:, 6]]
        big = np.flatnonzero((mine[:, 2] * mine[:, 3] > 1.0) & (np.abs(np.sin(2 * turn)) < 0.05))
        spaces, plan = [], boxes[big]
        us = vs = np.arange(-39.75, 40, 0.5)
        reach = 34 if kind.startswith(("Svc", "Rs", "Lm")) else 9    # not into the neighbours
        for level in sorted({round(float(b[8]), 1) for b in plan}):
            slabs, over = plan[np.abs(plan[:, 8] - level) <= 0.12], plan[plan[:, 7] > level + 1.8]
            inside = near(slabs, us, vs, 1e-6) & near(over[over[:, 7] < level + 6], us, vs, 1e-6)
            inside[np.abs(us) > reach] = inside[:, np.abs(vs) > reach] = False
            parts, n = label(inside)
            middle = parts[np.hypot(us[:, None], vs[None, :]) < 3]    # what is not joined to the middle is a neighbour
            inside = np.isin(parts, [k for k in set(np.unique(middle)) - {0} if (parts == k).sum() >= 24])
            if inside.any() and not any(abs(s.y - level) < 0.5 for s in spaces):
                i, k = np.flatnonzero(inside.any(1)), np.flatnonzero(inside.any(0))
                y0 = float(max(slabs, key=lambda b: (near([b], us, vs, 1e-6) & inside).sum())[8])    # the slab most of it stands on
                spaces.append(Space(f"floor_{len(spaces)}", us[i[0]] - 0.25, us[i[-1]] + 0.25, vs[k[0]] - 0.25, vs[k[-1]] + 0.25, y0))
        if spaces:
            keep = (np.abs(u) < reach + 1) & (np.abs(v) < reach + 1)
            out.append(Area(kind, None, [tuple(b) for b in boxes[keep]], host=kind, spaces=spaces))
    return out


def run_before(areas):
    out = []
    for a in areas:
        o, boxes = totals(a), nine(a.solid)
        flat = np.array([(e[1] - e[0]) * (e[3] - e[2]) > 1.0 for e in map(extent, boxes)])
        for s in a.spaces:
            r = blank(s)
            slabs = boxes[flat & (np.abs(boxes[:, 8] - s.y) <= 0.12)]
            over = boxes[flat & (boxes[:, 7] > s.y + 1.8) & (boxes[:, 7] < s.y + 6)]
            (size, w, d, u, v), r["floor_m2"] = coverage(s, boxes, slabs, over)
            r["empty"] = {"m2": size, "w": w, "d": d, "u": round(u, 2), "v": round(v, 2)}
            if size > ROOM:
                r["fail"].append(f"bare {size:.1f} m2, the limit is {ROOM:.0f}")
            o["spaces"].append(r)
        out.append(o)
    return out


# --- report -------------------------------------------------------------------------------------

def report(results, pattern="", limit=12):
    bad = 0
    for o in results:
        whole = pattern in (o["area"] + " " + o["host"]).lower()
        shown = [s for s in o["spaces"] if whole or pattern in s["space"].lower()]
        if not whole and not shown:
            continue
        for s in shown:
            bad += bool(s["fail"])
            e = s.get("empty")
            line = f"{'FAIL' if s['fail'] else 'PASS'}   {s['space']:<14}"
            line += f" empty {e['m2']:5.2f} m2 ({e['w']:.1f}x{e['d']:.1f} @ {e['u']:.1f},{e['v']:.1f})" if e else ""
            line += f"  reach {s['reach']:.0%}" if "reach" in s else ""
            line += "  cut off: " + ", ".join(f"{m} m2 @ {u:.1f},{v:.1f}" for m, u, v in s["pockets"][:4]) if s["pockets"] else ""
            print(line + ("  << " + "; ".join(s["fail"]) if s["fail"] else ""))
        failed = bool(o["fail"]) or any(s["fail"] for s in shown)
        bad += bool(o["fail"])
        print(f"{'FAIL' if failed else 'PASS'} {o['area']}: {o['triangles']} triangles, {o['materials']} materials, {o['colliders']} colliders"
              + (f", {o['stairs']} stairs checked" if "stairs" in o else "") + ("  << " + "; ".join(o["fail"]) if o["fail"] else ""))
        for d, u, v in o.get("circles", []):
            print(f"       open circle {d:5.1f} m @ {u:.1f},{v:.1f}{'  << over 16' if d > CIRCLE else ''}")
        for w in o["warn"][:limit]:
            print("     warning:", w)
        if len(o["warn"]) > limit:
            print(f"     ... and {len(o['warn']) - limit} more warnings (all in --json)")
    return bad


def self_test():
    from interiors.common import Area, Space

    def room(solid=(), door=1.2, marks=(), name="room", w=6.0, d=5.0, **kw):
        """A w x d room, its door in the +v wall, 2 m of floor outside."""
        a, h = door / 2, 3.0
        shell = [(-w / 2, w / 2, -d / 2, d / 2 + 2, -0.3, 0.0), (-w / 2 - 0.2, -w / 2, -d / 2, d / 2, -0.3, h), (w / 2, w / 2 + 0.2, -d / 2, d / 2, -0.3, h),
                 (-w / 2, w / 2, -d / 2 - 0.2, -d / 2, -0.3, h), (-w / 2, -a, d / 2, d / 2 + 0.2, -0.3, h), (a, w / 2, d / 2, d / 2 + 0.2, -0.3, h),
                 (-a, a, d / 2, d / 2 + 0.2, 2.2, h)]
        area = Area("Int_test", None, list(solid), host="test", shell=shell, marks=list(marks), starts=[(0, d / 2 + 1, 0.0)],
                    spaces=[Space(name, -w / 2, w / 2, -d / 2, d / 2, 0.0)], **kw)
        return run("houses", [area])[0]

    def fails(o):
        return "; ".join(o["fail"] + o["spaces"][0]["fail"])

    table = (-0.6, 0.6, -0.8, 0.0, 0.0, 0.75)
    good = room([table])
    assert not fails(good) and not good["warn"] and good["spaces"][0]["reach"] > 0.99, good
    assert "bare 20.0 m2" in fails(room()), "a bare 6 x 5 m room has 5 x 4 m bare"
    assert not fails(room(marks=[(-0.2, 0.2, -0.2, 0.2, 0.0)])), "marks count"
    assert "bare" in fails(room([(-0.6, 0.6, -0.8, 0.0, 2.3, 2.6)])), "a lamp under the ceiling does not count"
    assert "cannot be entered" in fails(room([table, (-0.9, 0.9, 2.0, 2.4, 0.0, 1.9)])), "a wardrobe before the door"
    halved = room([table, (-1.0, -0.8, -2.5, 2.5, 0.0, 1.0)])
    assert "of the free floor" in fails(halved) and halved["spaces"][0]["pockets"], "a third of the room fenced off"
    assert "1.0 m wide" in fails(room([table], door=0.9)) and "1.0 m wide" not in fails(room([table], door=1.0)), "door widths"
    pinch = dict(name="corridor_t", w=10.0, d=1.6, marks=[(k, k + 0.2, -0.1, 0.1, 0.0) for k in range(-5, 5)])
    ends = [(4.0, 5.0, -0.8, -0.79, 0.0, 0.01)]
    assert not fails(room(ends, **pinch)), fails(room(ends, **pinch))
    split = room([(1.0, 1.1, -0.8, -0.3, 0.0, 2.8), (2.6, 2.7, -0.8, -0.3, 0, 2.8)], **pinch)
    assert "1.2 m wide only" in fails(split), "a corridor pinched to 1.1 m"
    blocked = room([(-0.9, 0.9, -0.8, -0.3, 0.0, 1.0)], **pinch)
    assert "1.2 m" in fails(blocked), fails(blocked)
    steps = [(-2 + 0.28 * k, -1.72 + 0.28 * k, -2.5, -1.5, 0.0, 0.19 * (k + 1)) for k in range(12)]
    assert room([table, *steps])["stairs"] == 1 and "stairs" not in fails(room([table, *steps]))
    assert "stairs blocked" in fails(room([table, *steps, (0.0, 0.3, -2.0, -1.6, 1.9, 2.4)])), "a box over the steps"
    assert "foot of the stairs" in fails(room([table, *steps, (-2.6, -2.1, -2.5, -1.3, 0.0, 1.9)])), "a locker at their foot"
    text = lambda o: " ".join(o["warn"])
    assert "in a wall" in text(room([table, (-3.15, -2.0, 0, 1, 0, 1)])) and "in the air" in text(room([table, (1, 2, 0, 1, 0.5, 1)]))
    assert "doorway" in text(room([table, (0.4, 0.8, 2.3, 2.5, 0, 0.3)])) and "large" in text(room(marks=[(-2, 2, -2, 2, 0.0)]))
    o = run("houses", [Area("Int_test", None, [], host="test", spaces=[Space("r", 0, 2, 0, 2, 0.0)])])[0]
    assert "`shell` is empty" in fails(o)

    wall = nine(prison_wall())
    bare = circles(wall, nine([]))
    assert 170 < bare[0][0] < 180, bare
    grid = nine([(u, u + 0.3, v, v + 0.3, 0, 1) for u in range(-100, 101, 10) for v in range(-90, 91, 10)])
    assert 13 < circles(np.concatenate([wall, grid]), nine([]))[0][0] < 14.5, "posts every 10 m leave circles of 14 m"
    turned = near(nine([(0, 0, np.pi / 4, -2, 2, -0.1, 0.1, 0, 1)]), np.array([-1.0, 1.0]), np.array([-1.0, 1.0]), 0.05)
    assert turned.tolist() == [[False, True], [True, False]], "a turned box runs as Bevy turns it"
    print("self-test ok: every check passes a good room and fails a bad one")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("module", nargs="?", choices=("prison", "compound", "houses", "civic", "before"))
    p.add_argument("filter", nargs="?", default="")
    p.add_argument("--json", type=Path)
    p.add_argument("--map", type=Path, default=BEFORE, help="the assets folder `before` reads")
    p.add_argument("--self-test", action="store_true")
    a = p.parse_args()
    if a.self_test:
        return self_test()
    if not a.module:
        p.error("say what to check: prison, compound, houses, civic or before")
    pattern = a.filter.lower()
    if a.module == "before":
        results = run_before(before(a.map, pattern))
        pattern = ""
    else:
        areas = importlib.import_module(f"interiors.{a.module}").areas()
        if not areas:
            sys.exit(f"FAIL interiors.{a.module}.areas() is empty")
        results = run(a.module, areas)
    bad = report(results, pattern)
    if a.module == "prison":
        tris = sum(o["triangles"] for o in results)
        over = tris > PRISON_TRIS
        bad += over
        print(f"{'FAIL' if over else 'PASS'} prison interior: {tris} triangles of {PRISON_TRIS}, {sum(o['materials'] for o in results)} materials, {sum(o['colliders'] for o in results)} colliders")
    if a.json:
        a.json.write_text(json.dumps(results, indent=1, default=float))
    print(f"{bad} failed" if bad else "all pass")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
