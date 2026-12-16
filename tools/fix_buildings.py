#!/usr/bin/env python3
"""Makes every building on the RadDead island enterable and usable.

    python tools/fix_buildings.py

Needs numpy and scipy. Works on the files the map export writes into the repo:

    crates/zs_game/assets/models/map/map_kit.glb
    crates/zs_game/assets/terrain/map_instances.csv
    crates/zs_game/assets/terrain/map_solids.csv
    crates/zs_game/assets/terrain/house_interiors.csv

and rewrites them in place, so run it again after every map export. It is safe to run twice:
the first run keeps the three CSV files as the export wrote them in `tools/map_export/` (outside
the game's assets, so they are not packed into the APK) and every run starts from those; the
mesh changes check whether they were already made.

What it fixes:

* Kit houses (`R2_*`, `R3_*`): their walls already have one collider each with a 1 m doorway.
  They get a floor (the boards are 10 cm above the land the feet stood on), a lintel over the
  doorway, a roof, and a collider for every piece of furniture. The furniture sets
  (`Int_R2_*`) were placed at random spots, some 1.5 km from any house; each is put back
  inside one house of its own kind, standing on the floor.
* Apartment blocks (`building 1/4/5`): each was one solid 8.4 m box around an empty shell.
  The front door is cut open in the mesh, and each block gets walls, a ground floor, an upper
  floor with a stairwell, a staircase, a railing and a roof, drawn by a new
  `Int_building *` kit mesh and matched by colliders.
* Farmhouses (`house_Material_0`): the mesh was Z-up, so it lay on its side. It is stood up,
  a front door and a door between its two rooms are cut, and it gets walls, floors, lintels
  and a roof instead of two solid blocks.

Every doorway, ceiling and stair is sized for the player's collider (`MoveConfig` in
`crates/zs_core/src/movement.rs`): 0.35 m radius, 1.8 m tall, 0.35 m step. The checks in
`crates/zs_core/tests/buildings.rs` walk the real player body through every building type.
Writes `crates/zs_game/assets/terrain/building_routes.csv` for those checks.
"""

import csv
import shutil
from collections import defaultdict
from pathlib import Path

import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.spatial import cKDTree

from glb_edit import Glb, box_mesh, compact, cut_rectangle

ROOT = Path(__file__).resolve().parent.parent
TERRAIN = ROOT / "crates" / "zs_game" / "assets" / "terrain"
KIT = ROOT / "crates" / "zs_game" / "assets" / "models" / "map" / "map_kit.glb"
INSTANCES = TERRAIN / "map_instances.csv"
SOLIDS = TERRAIN / "map_solids.csv"
INTERIORS = TERRAIN / "house_interiors.csv"
ROUTES = TERRAIN / "building_routes.csv"

# The player's collider (crates/zs_core/src/movement.rs and arena.rs).
RADIUS = 0.35
HEIGHT = 1.8
STEP = 0.35
# Stairs: a comfortable 18 to 19 cm rise and 28 cm tread, 1 m wide.
TREAD = 0.28
MAX_RISE = 0.19
STAIR_WIDTH = 1.0
DOOR_WIDTH_MIN = 2 * RADIUS + 0.2

CONCRETE = "concrete"
APARTMENTS = {
    # name: door (x from, x to, recess back z) on the +z face, door top, ground floor top, upper
    # floor (underside, top), whether the mesh already has the upper floor plate, roof
    # underside. Measured from the meshes (see `measure_apartment`).
    "building 1_building 1 side_0.001": dict(door=(-0.6, 0.6, 3.40), door_top=2.30, ground=0.06, upper=(3.00, 3.20), plate=False, roof=6.12),
    "building 4_building 4 side_0.001": dict(door=(0.4, 1.6, 3.60), door_top=2.50, ground=0.46, upper=(2.90, 3.05), plate=True, roof=5.59),
    "building 5_building 5.side_0.001": dict(door=(0.6, 1.6, 3.35), door_top=2.30, ground=0.06, upper=(3.00, 3.20), plate=False, roof=5.76),
}
FARMHOUSE = "house_Material_0"
# The farmhouse, once stood up (file +z is up, -y is forward): floor at -4.88 below its origin.
FARM_FLOOR = -4.88
FARM_ROOMS = {"main": (-3.9, 4.9, -3.85, 3.8), "annex": (-9.2, -3.9, -3.4, 3.3)}
FARM_FRONT_DOOR = (0.18, 1.26)    # the door panel on the main room's +z wall, x from and to
FARM_INNER_DOOR = (-0.45, 0.65)    # on the wall between the rooms (x = -3.9), z from and to
FARM_DOOR_HEIGHT = 2.08
FARM_WALL_TOP = 2.55               # eaves, above the floor


def read_csv(path):
    with open(path, newline="") as f:
        return list(csv.reader(f))


def write_csv(path, rows):
    with open(path, "w", newline="") as f:
        csv.writer(f, lineterminator="\n").writerows(rows)


def to_world(x, z, yaw, u, v):
    """House-local (u right, v back) to world, as Bevy's `Quat::from_rotation_y(yaw)` turns it."""
    c, s = np.cos(yaw), np.sin(yaw)
    return x + u * c + v * s, z - u * s + v * c


def to_local(x, z, yaw, wx, wz):
    c, s = np.cos(yaw), np.sin(yaw)
    dx, dz = wx - x, wz - z
    return dx * c - dz * s, dx * s + dz * c


def solid_row(inst, u0, u1, v0, v1, base, top):
    """A collider for the local box u0..u1, v0..v1 from `base` to `top` above the house's base."""
    x, y, z, yaw = inst
    cx, cz = to_world(x, z, yaw, (u0 + u1) / 2, (v0 + v1) / 2)
    return [f"{cx:.3f}", f"{cz:.3f}", f"{abs(u1 - u0) / 2:.3f}", f"{abs(v1 - v0) / 2:.3f}",
            f"{-yaw:.4f}", f"{y + base:.3f}", f"{top - base:.3f}"]


# --- kit meshes -----------------------------------------------------------------------------

def mesh_triangles(kit, name):
    node = kit.doc["nodes"][kit.node(name)]
    out = []
    for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
        attrs, tris = kit.primitive_arrays(prim)
        out.append(attrs["POSITION"][tris])
    return np.concatenate(out)


def ray_up(tris, points, start):
    """Height of the first downward-facing surface above each (x, z) point, from `start` up."""
    a, b, c = tris[:, 0], tris[:, 1], tris[:, 2]
    n = np.cross(b - a, c - a)
    down = n[:, 1] < -1e-9
    a, b, c, n = a[down], b[down], c[down], n[down]
    out = []
    for px, pz in points:
        # Barycentric test in x, z.
        v0, v1 = c - a, b - a
        v2 = np.stack([np.full(len(a), px), np.zeros(len(a)), np.full(len(a), pz)], 1) - a
        d00 = v0[:, 0] * v0[:, 0] + v0[:, 2] * v0[:, 2]
        d01 = v0[:, 0] * v1[:, 0] + v0[:, 2] * v1[:, 2]
        d11 = v1[:, 0] * v1[:, 0] + v1[:, 2] * v1[:, 2]
        d20 = v2[:, 0] * v0[:, 0] + v2[:, 2] * v0[:, 2]
        d21 = v2[:, 0] * v1[:, 0] + v2[:, 2] * v1[:, 2]
        den = d00 * d11 - d01 * d01
        with np.errstate(divide="ignore", invalid="ignore"):
            s = (d11 * d20 - d01 * d21) / den
            t = (d00 * d21 - d01 * d20) / den
        inside = (s >= -1e-6) & (t >= -1e-6) & (s + t <= 1 + 1e-6) & (np.abs(den) > 1e-12)
        y = a[:, 1] + s * v0[:, 1] + t * v1[:, 1]
        hits = y[inside & (y > start)]
        out.append(hits.min() if len(hits) else np.inf)
    return np.array(out)


def furniture_items(kit, name):
    """The furniture of an interior mesh as boxes (x0, y0, z0, x1, y1, z1): connected pieces,
    merged where they touch, so a table and its legs are one item."""
    tris = mesh_triangles(kit, name)
    verts = tris.reshape(-1, 3)
    pairs = cKDTree(verts).query_pairs(0.005, output_type="ndarray")
    owner = np.repeat(np.arange(len(tris)), 3)
    rows = np.r_[owner[pairs[:, 0]], np.arange(len(tris))]
    cols = np.r_[owner[pairs[:, 1]], np.arange(len(tris))]
    count, label = connected_components(coo_matrix((np.ones(len(rows)), (rows, cols)), shape=(len(tris),) * 2), directed=False)
    boxes = [np.r_[tris[label == k].reshape(-1, 3).min(0), tris[label == k].reshape(-1, 3).max(0)] for k in range(count)]
    merged = True
    while merged:
        merged = False
        for i in range(len(boxes)):
            for j in range(i + 1, len(boxes)):
                a, b = boxes[i], boxes[j]
                if all(a[k] <= b[k + 3] + 0.02 and b[k] <= a[k + 3] + 0.02 for k in range(3)):
                    boxes[i] = np.r_[np.minimum(a[:3], b[:3]), np.maximum(a[3:], b[3:])]
                    boxes.pop(j)
                    merged = True
                    break
            if merged:
                break
    return boxes


def stand_farmhouse_up(kit):
    """The farmhouse mesh is Z-up: turn its vertices so +z becomes +y (file -y forward)."""
    node = kit.doc["nodes"][kit.node(FARMHOUSE)]
    turn = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0]], float)
    for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
        attrs, tris = kit.primitive_arrays(prim)
        if abs(attrs["POSITION"][:, 1].min() - FARM_FLOOR) < 0.05:
            return False  # already stood up by an earlier run: the floor is the lowest y
        attrs["POSITION"] = attrs["POSITION"] @ turn.T
        attrs["NORMAL"] = attrs["NORMAL"] @ turn.T
        kit.set_primitive(prim, attrs, tris)
    return True


def cut_door(kit, name, axes, low, high, plane_axis, plane_from, plane_to):
    """Cuts a doorway out of the walls of `name`: every surface facing along `plane_axis` with
    its middle between `plane_from` and `plane_to` loses the rectangle `low..high`."""
    node = kit.doc["nodes"][kit.node(name)]
    removed = 0.0
    for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
        attrs, tris = kit.primitive_arrays(prim)

        def facing(pos):
            n = np.cross(pos[1] - pos[0], pos[2] - pos[0])
            length = np.linalg.norm(n)
            if length < 1e-12:
                return False
            mid = pos[:, plane_axis].mean()
            return abs(n[plane_axis]) / length > 0.7 and plane_from <= mid <= plane_to

        attrs, tris, area = cut_rectangle(attrs, tris, axes, low, high, facing)
        if area > 0:
            kit.set_primitive(prim, attrs, tris)
            removed += area
    return removed


def add_mesh(kit, name, boxes, material):
    """Adds a node `name` drawing `boxes` with `material`, replacing an earlier one."""
    pos, nrm, uv, tris = box_mesh(boxes)
    prim = {"attributes": {}, "material": material}
    kit.set_primitive(prim, {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": uv}, tris)
    names = [n.get("name") for n in kit.doc["nodes"]]
    if name in names:
        kit.doc["meshes"][kit.doc["nodes"][names.index(name)]["mesh"]] = {"name": name, "primitives": [prim]}
        return
    kit.doc["meshes"].append({"name": name, "primitives": [prim]})
    kit.doc["nodes"].append({"name": name, "mesh": len(kit.doc["meshes"]) - 1})
    kit.doc["scenes"][kit.doc.get("scene", 0)]["nodes"].append(len(kit.doc["nodes"]) - 1)


# --- apartment interiors --------------------------------------------------------------------

def apartment_layout(kit, name, spec):
    """Walls, floors, stairs, railing and roof of one apartment block, in its own frame.

    Returns (boxes to draw, colliders as (u0, u1, v0, v1, base, top), rooms, route).
    """
    tris = mesh_triangles(kit, name)
    verts = tris.reshape(-1, 3)
    outer = verts.min(0), verts.max(0)
    mid = verts[(verts[:, 1] > 1.0) & (verts[:, 1] < 2.5)]
    # The inside face of each facade, from the geometry at window height.
    ix0 = -min(-p for p in mid[(mid[:, 0] < -2.5) & (np.abs(mid[:, 2]) < 2.5)][:, 0])
    ix1 = min(mid[(mid[:, 0] > 2.5) & (np.abs(mid[:, 2]) < 2.5)][:, 0])
    iz0 = -min(-p for p in mid[(mid[:, 2] < -2.5) & (np.abs(mid[:, 0]) < 2.5)][:, 2])
    iz1 = min(mid[(mid[:, 2] > 2.5) & (np.abs(mid[:, 0]) < 2.5)][:, 2])
    ox0, oz0, ox1, oz1 = outer[0][0], outer[0][2], outer[1][0], outer[1][2]
    top = outer[1][1]
    ground = spec["ground"]
    under, upper = spec["upper"]
    roof = spec["roof"]
    d0, d1, _ = spec["door"]
    door_top = spec["door_top"]
    # Stairs along the back wall, climbing toward +x, away from the door.
    rise_total = upper - ground
    risers = int(np.ceil(rise_total / MAX_RISE))
    rise = rise_total / risers
    run = (risers - 1) * TREAD
    # A metre of floor before the first step, to walk round onto it.
    sx0 = ix0 + 1.0
    sx1 = sx0 + run
    if sx1 > ix1 - 1.0:
        raise SystemExit(f"{name}: a {run:.2f} m flight does not fit")
    sz0, sz1 = iz0, iz0 + STAIR_WIDTH
    draw, colliders = [], []
    if not spec["plate"]:
        draw.append((ix0, -0.05, iz0, ix1, ground, iz1))
        # The upper floor, minus the stairwell over the whole flight.
        draw += [
            (ix0, under, sz1 + 0.1, ix1, upper, iz1),
            (sx1, under, iz0, ix1, upper, sz1 + 0.1),
            (ix0, under, iz0, sx0, upper, sz1 + 0.1),
        ]
    else:
        # The mesh has its own floors; the stairwell is cut out of its upper plate (in main),
        # and the hole's sides are closed.
        draw += [
            (sx0, under, sz1 + 0.08, sx1, upper, sz1 + 0.1),
            (sx0 - 0.02, under, iz0, sx0, upper, sz1 + 0.1),
            (sx1, under, iz0, sx1 + 0.02, upper, sz1 + 0.1),
        ]
    for k in range(1, risers):
        draw.append((sx0 + (k - 1) * TREAD, ground, sz0, sx0 + k * TREAD, ground + k * rise, sz1))
        colliders.append((sx0 + (k - 1) * TREAD, sx0 + k * TREAD, sz0, sz1, -0.3, ground + k * rise))
    # Railing along the open side of the stairwell upstairs, and its newel at the low end.
    rail = (sx0, upper, sz1 + 0.04, sx1, upper + 1.0, sz1 + 0.1)
    draw.append(rail)
    colliders.append((sx0, sx1, sz1 + 0.04, sz1 + 0.1, upper, upper + 1.0))
    # A step up to a raised ground floor, outside the door.
    if ground > STEP:
        stoop = ground / 2
        draw.append((d0 - 0.2, -0.05, oz1, d1 + 0.2, stoop, oz1 + 0.45))
        colliders.append((d0 - 0.2, d1 + 0.2, oz1, oz1 + 0.45, -0.3, stoop))
    # Floors, the ground one reaching out over the threshold.
    colliders.append((ix0, ix1, iz0, iz1, -0.3, ground))
    colliders.append((d0, d1, iz1, oz1, -0.3, ground))
    colliders += [
        (ix0, ix1, sz1 + 0.1, iz1, under, upper),
        (sx1, ix1, iz0, sz1 + 0.1, under, upper),
        (ix0, sx0, iz0, sz1 + 0.1, under, upper),
    ]
    # Walls, the front one with the doorway and a lintel, and the roof.
    colliders += [
        (ox0, ix0, oz0, oz1, -0.3, top),
        (ix1, ox1, oz0, oz1, -0.3, top),
        (ix0, ix1, oz0, iz0, -0.3, top),
        (ix0, d0, iz1, oz1, -0.3, top),
        (d1, ix1, iz1, oz1, -0.3, top),
        (d0, d1, iz1, oz1, door_top, top),
        (ix0, ix1, iz0, iz1, roof, top),
    ]
    rooms = [((ix0 + ix1) / 2, (iz0 + iz1) / 2, min(ix1 - ix0, iz1 - iz0) / 2)]
    door_mid = (d0 + d1) / 2
    mid_z = (sz0 + sz1) / 2
    route = [
        (door_mid, oz1 + 1.6, 0.0),
        (door_mid, iz1 - 0.6, ground),
        (ix0 + 0.5, sz1 + 0.6, ground),
        (ix0 + 0.5, mid_z, ground),
        (sx1 + 0.7, mid_z, upper),
        ((ix0 + ix1) / 2 + 0.5, (sz1 + iz1) / 2 + 0.5, upper),
    ]
    return draw, colliders, rooms, route, (ix0, ix1, iz0, iz1), (sx0, sx1, sz0, sz1)


def farmhouse_layout():
    """Walls with two doorways, floors, lintels and roof of the stood-up farmhouse."""
    f = FARM_FLOOR
    (mx0, mx1, mz0, mz1), (ax0, ax1, az0, az1) = FARM_ROOMS["main"], FARM_ROOMS["annex"]
    t = 0.12
    top = f + FARM_WALL_TOP
    dz0, dz1 = FARM_INNER_DOOR
    fx0, fx1 = FARM_FRONT_DOOR
    d_top = f + FARM_DOOR_HEIGHT
    colliders = [
        # Floors (the boards are flush with the land: a thin slab under them).
        (mx0, mx1, mz0, mz1, f - 0.3, f + 0.02),
        (ax0, ax1, az0, az1, f - 0.3, f + 0.02),
        # Main room: back, right, front (with the door), and the shared wall (with the door).
        (mx0, mx1, mz0 - t, mz0, f - 0.3, top),
        (mx1, mx1 + t, mz0 - t, mz1 + t, f - 0.3, top),
        (mx0, fx0, mz1, mz1 + t, f - 0.3, top),
        (fx1, mx1, mz1, mz1 + t, f - 0.3, top),
        (fx0, fx1, mz1, mz1 + t, d_top, top),
        (mx0 - t / 2, mx0 + t / 2, mz0, dz0, f - 0.3, top),
        (mx0 - t / 2, mx0 + t / 2, dz1, mz1, f - 0.3, top),
        (mx0 - t / 2, mx0 + t / 2, dz0, dz1, d_top, top),
        # Annex: back, left, front.
        (ax0, ax1, az0 - t, az0, f - 0.3, top),
        (ax0 - t, ax0, az0 - t, az1 + t, f - 0.3, top),
        (ax0, ax1, az1, az1 + t, f - 0.3, top),
        # Roofs over both rooms.
        (mx0, mx1, mz0, mz1, top, f + 7.2),
        (ax0, ax1, az0, az1, top, f + 4.4),
    ]
    rooms = [((mx0 + mx1) / 2, (mz0 + mz1) / 2, min(mx1 - mx0, mz1 - mz0) / 2),
             ((ax0 + ax1) / 2, (az0 + az1) / 2, min(ax1 - ax0, az1 - az0) / 2)]
    route = [
        ((fx0 + fx1) / 2, mz1 + 1.6, f),
        ((fx0 + fx1) / 2, mz1 - 0.8, f),
        (mx0 + 0.8, (dz0 + dz1) / 2, f),
        ((ax0 + ax1) / 2, (dz0 + dz1) / 2, f),
    ]
    return colliders, rooms, route


# --- checks ---------------------------------------------------------------------------------

def free_grid(colliders, room, floor, cell=0.1, margin=RADIUS):
    """Where a body of `RADIUS` (plus `margin - RADIUS` to spare) standing on `floor` fits,
    on a grid over `room` (u0, u1, v0, v1) and 2 m around it, with the colliders as the game
    resolves them (`Arena::resolve_circle_between`)."""
    u0, u1, v0, v1 = room
    us = np.arange(u0 - 2.0, u1 + 2.0, cell)
    vs = np.arange(v0 - 2.0, v1 + 2.0, cell)
    free = np.ones((len(us), len(vs)), bool)
    for (a0, a1, b0, b1, base, top) in colliders:
        if top <= floor + STEP or base >= floor + HEIGHT:
            continue
        uu = (us[:, None] > a0 - margin) & (us[:, None] < a1 + margin)
        vv = (vs[None, :] > b0 - margin) & (vs[None, :] < b1 + margin)
        free &= ~(uu & vv)
    return us, vs, free


def flood(free, start):
    """Every cell reachable from `start`, and the step each was reached from."""
    seen = np.zeros_like(free)
    came = {}
    if not free[start]:
        return seen, came
    queue = [start]
    seen[start] = True
    head = 0
    while head < len(queue):
        i, k = queue[head]
        head += 1
        for di, dk in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            a, b = i + di, k + dk
            if 0 <= a < free.shape[0] and 0 <= b < free.shape[1] and free[a, b] and not seen[a, b]:
                seen[a, b] = True
                came[(a, b)] = (i, k)
                queue.append((a, b))
    return seen, came


def reachable_share(colliders, room, door_point, floor, cell=0.1):
    """How much of `room` a body of `RADIUS` standing on `floor` can reach from `door_point`."""
    us, vs, free = free_grid(colliders, room, floor, cell)
    u0, u1, v0, v1 = room
    start = (int(np.argmin(np.abs(us - door_point[0]))), int(np.argmin(np.abs(vs - door_point[1]))))
    seen, _ = flood(free, start)
    inside = (us[:, None] > u0 + RADIUS) & (us[:, None] < u1 - RADIUS) & (vs[None, :] > v0 + RADIUS) & (vs[None, :] < v1 - RADIUS)
    open_inside = inside & free
    return (seen & open_inside).sum() / max(1, open_inside.sum())


def walk_route(colliders, room, start, floor, cell=0.1):
    """Straight legs from `start` (inside the door) to the open spot nearest the middle of
    `room`, round the furniture, with a margin so a body walking them never brushes anything."""
    us, vs, free = free_grid(colliders, room, floor, cell, margin=RADIUS + 0.12)
    s = (int(np.argmin(np.abs(us - start[0]))), int(np.argmin(np.abs(vs - start[1]))))
    seen, came = flood(free, s)
    middle = ((room[0] + room[1]) / 2, (room[2] + room[3]) / 2)
    cells = np.argwhere(seen)
    if not len(cells):
        raise SystemExit(f"nothing reachable from {start}")
    d = (us[cells[:, 0]] - middle[0]) ** 2 + (vs[cells[:, 1]] - middle[1]) ** 2
    goal = tuple(cells[int(np.argmin(d))])
    path = [goal]
    while path[-1] != s:
        path.append(came[path[-1]])
    path.reverse()

    def clear(a, b):
        n = int(max(abs(a[0] - b[0]), abs(a[1] - b[1]))) + 1
        return all(free[int(round(a[0] + (b[0] - a[0]) * t / n)), int(round(a[1] + (b[1] - a[1]) * t / n))] for t in range(n + 1))

    legs = [path[0]]
    i = 0
    while i < len(path) - 1:
        j = len(path) - 1
        while j > i + 1 and not clear(path[i], path[j]):
            j -= 1
        legs.append(path[j])
        i = j
    return [(us[a], vs[b]) for a, b in legs[1:]]


# --- main -----------------------------------------------------------------------------------

EXPORT = ROOT / "tools" / "map_export"


def originals():
    """The CSV files as the map export wrote them. A fixed instances file has `Int_building`
    rows, which the export never writes: if they are there, this tool already ran and the
    export's files are the copies kept in `tools/map_export/`; if not, the map was exported
    again and its files are kept there for the next run."""
    EXPORT.mkdir(exist_ok=True)
    fixed = "Int_building" in INSTANCES.read_text()
    kept = []
    for path in (INSTANCES, SOLIDS, INTERIORS):
        copy = EXPORT / path.name
        if not fixed:
            shutil.copy2(path, copy)
        elif not copy.exists():
            raise SystemExit(f"{path.name} was already fixed and {copy} is missing: export the map again")
        kept.append(copy)
    return kept


def main():
    inst_src, solid_src, room_src = originals()
    kit = Glb(KIT)
    already = any(n.get("name", "").startswith("Int_building") for n in kit.doc["nodes"])
    instances = read_csv(inst_src)
    header, rows = instances[0], instances[1:]
    solids = read_csv(solid_src)
    solid_header, solid_rows = solids[0], solids[1:]
    rooms_csv = read_csv(room_src)
    report = []

    def inst_of(row):
        return float(row[2]), float(row[3]), float(row[4]), float(row[5])

    # 1. Furniture back in the houses: one set per house of its kind, in map order.
    houses = defaultdict(list)
    for i, row in enumerate(rows):
        if row[0] == "B" and row[1].startswith(("R2_", "R3_")) and row[1].endswith("_slab"):
            houses[row[1][:-len("_slab")]].append(i)
    moved = 0
    furniture_sets = defaultdict(list)
    for i, row in enumerate(rows):
        if row[0] == "B" and row[1].startswith("Int_R"):
            furniture_sets[row[1][len("Int_"):]].append(i)
    for kind, sets in furniture_sets.items():
        homes = houses.get(kind, [])
        if len(sets) != len(homes):
            raise SystemExit(f"{len(sets)} furniture sets for {len(homes)} {kind} houses")
        for s, h in zip(sets, homes):
            x, y, z, yaw = inst_of(rows[h])
            old = inst_of(rows[s])
            if np.hypot(old[0] - x, old[2] - z) > 0.01:
                moved += 1
            # On the boards, 10 cm above the house's base.
            rows[s][2:6] = [f"{x:.2f}", f"{y + 0.10:.2f}", f"{z:.2f}", f"{yaw:.4f}"]
    report.append(f"furniture sets put back in their houses: {moved}")

    # 2. Kit houses: floor, lintel, roof and furniture colliders next to the walls they have.
    tree = cKDTree(np.array([[float(r[0]), float(r[1])] for r in solid_rows]))
    drop = set()
    new_solids = []
    routes = []
    kinds_done = {}
    templates = {}
    missing_walls = 0
    # Houses whose export has their walls go first, so a house without can copy its kind's.
    def has_walls(h):
        x, y, z, _ = inst_of(rows[h])
        _, _, _, yaw = inst_of(rows[h])
        square = 0
        for k in tree.query_ball_point([x, z], 6.0):
            turn = (float(solid_rows[k][4]) + yaw) % (np.pi / 2)
            if abs(float(solid_rows[k][5]) - y) < 0.05 and min(turn, np.pi / 2 - turn) < 0.02:
                square += 1
        return square >= 4
    for kind in houses:
        houses[kind].sort(key=lambda h: not has_walls(h))
    for kind, homes in houses.items():
        mesh = kind + "_slab"
        tris = mesh_triangles(kit, mesh)
        has_set = any(n.get("name") == "Int_" + kind for n in kit.doc["nodes"])
        items = furniture_items(kit, "Int_" + kind) if has_set else []
        foot = np.abs(tris.reshape(-1, 3)).max(0)
        for n, h in enumerate(homes):
            x, y, z, yaw = inst_of(rows[h])
            walls, mine = [], []
            for k in tree.query_ball_point([x, z], 12.0):
                cx, cz, hx, hz, syaw, base, height = map(float, solid_rows[k])
                if abs(base - y) > 0.1 or min(hx, hz) > 0.3:
                    continue
                u, v = to_local(x, z, yaw, cx, cz)
                if abs(u) > foot[0] + 0.3 or abs(v) > foot[2] + 0.3:
                    continue
                mine.append(k)
                # A wall square to the house: its turn is the house's, or a quarter more.
                turn = (syaw + yaw) % np.pi
                if min(turn, np.pi - turn) < 0.02:
                    pass
                elif abs(turn - np.pi / 2) < 0.02:
                    hx, hz = hz, hx
                else:
                    continue
                walls.append((u - hx, u + hx, v - hz, v + hz, height))
            if len(walls) >= 4 and len(walls) == len(mine) and kind not in templates:
                templates[kind] = walls
            if len(walls) < 4 or len(walls) != len(mine):
                # The export left this house without walls, or with walls turned away from its
                # mesh: drop those and give it its kind's walls, square to what is drawn.
                if kind not in templates:
                    raise SystemExit(f"{mesh} at {x:.1f},{z:.1f}: no walls and no other {kind} to copy")
                drop.update(mine)
                walls = templates[kind]
                new_solids += [solid_row((x, y, z, yaw), w[0], w[1], w[2], w[3], 0.0, w[4]) for w in walls]
                missing_walls += 1
            wall_top = max(w[4] for w in walls)
            sides = [w for w in walls if w[1] - w[0] < 0.6]       # thin in u: run along v
            ends = [w for w in walls if w[3] - w[2] < 0.6]        # thin in v: run along u
            inner = (max(w[1] for w in sides if w[0] + w[1] < 0), min(w[0] for w in sides if w[0] + w[1] > 0),
                     max(w[3] for w in ends if w[2] + w[3] < 0), min(w[2] for w in ends if w[2] + w[3] > 0))
            # The doorway: the widest gap between the pieces of a split long wall.
            front = sorted([w for w in ends if w[2] + w[3] > 0], key=lambda w: w[0])
            back = sorted([w for w in ends if w[2] + w[3] < 0], key=lambda w: w[0])
            split = front if len(front) > 1 else back
            gap = max(((split[i][1], split[i + 1][0]) for i in range(len(split) - 1)), key=lambda g: g[1] - g[0])
            door_v = (split[0][2], split[0][3])
            if gap[1] - gap[0] < DOOR_WIDTH_MIN:
                raise SystemExit(f"{mesh}: doorway {gap[1] - gap[0]:.2f} m is narrower than {DOOR_WIDTH_MIN} m")
            door_mid = (gap[0] + gap[1]) / 2
            head = ray_up(tris, [(door_mid, (door_v[0] + door_v[1]) / 2)], 0.3)[0]
            head = min(head, wall_top)
            samples = [(u, v) for u in np.linspace(inner[0] + 0.3, inner[1] - 0.3, 7) for v in np.linspace(inner[2] + 0.3, inner[3] - 0.3, 5)]
            ceiling = ray_up(tris, samples, 1.0)
            ceiling = ceiling[np.isfinite(ceiling)].min()
            peak = tris[:, :, 1].max()
            inst = (x, y, z, yaw)
            # The boards (over the threshold too), the lintel and the roof.
            box = [
                (inner[0], inner[1], inner[2], inner[3], -0.3, 0.10),
                (gap[0], gap[1], min(door_v[0], inner[2]), max(door_v[1], inner[3]), -0.3, 0.10),
                (inner[0], inner[1], inner[2], inner[3], ceiling, max(peak, ceiling + 0.2)),
            ]
            if head < wall_top - 0.05:
                box.append((gap[0], gap[1], door_v[0], door_v[1], head, wall_top))
            for (fx0, fy0, fz0, fx1, fy1, fz1) in items:
                if fy1 - fy0 <= STEP - 0.05:
                    continue
                # The set stands 10 cm up, on the boards.
                box.append((fx0, fx1, fz0, fz1, 0.10, 0.10 + fy1))
            new_solids += [solid_row(inst, *b) for b in box]
            if kind not in kinds_done:
                share = reachable_share([(w[0], w[1], w[2], w[3], 0.0, w[4]) for w in walls] + box,
                                        inner, (door_mid, door_v[1] + 0.8 if split is front else door_v[0] - 0.8), 0.10)
                kinds_done[kind] = (share, gap[1] - gap[0], head, ceiling)
            out = 1.6 if split is front else -1.6
            inside = (door_mid, (door_v[0] + door_v[1]) / 2 - out * 0.6)
            legs = walk_route([(w[0], w[1], w[2], w[3], 0.0, w[4]) for w in walls] + box, inner, inside, 0.10)
            route = [(door_mid, (door_v[0] + door_v[1]) / 2 + out, 0.0), (inside[0], inside[1], 0.10)]
            route += [(u, v, 0.10) for u, v in legs]
            routes.append([mesh, f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{c:.3f}" for p in route for c in p])
    report.append(f"kit houses with no wall colliders, or walls turned away from the mesh: {missing_walls}")
    for kind, (share, width, head, ceiling) in sorted(kinds_done.items()):
        report.append(f"{kind}: doorway {width:.2f} m wide, {head:.2f} m high, ceiling {ceiling:.2f} m, "
                      f"{share * 100:.0f}% of the floor reachable from the door")
        if share < 0.9:
            raise SystemExit(f"{kind}: furniture blocks too much of the room ({share * 100:.0f}% reachable)")

    # 3. Apartment blocks: drop the one-box colliders, cut the door, add the inside.
    material = next(i for i, m in enumerate(kit.doc["materials"]) if m.get("name") == CONCRETE)
    layouts = {}
    for name, spec in APARTMENTS.items():
        d0, d1, back = spec["door"]
        tris = mesh_triangles(kit, name)
        front = tris.reshape(-1, 3)[:, 2].max()
        cut = 0.0 if already else cut_door(kit, name, (0, 1), (d0, spec["ground"]), (d1, spec["door_top"]), 2, back - 0.1, front + 0.1)
        layout = apartment_layout(kit, name, spec)
        draw, colliders, rooms, route, inner, stairs = layout
        if spec["plate"] and not already:
            sx0, sx1, sz0, sz1 = stairs
            under, upper = spec["upper"]
            node = kit.doc["nodes"][kit.node(name)]
            for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
                attrs, ptris = kit.primitive_arrays(prim)

                def plate(pos, under=under, upper=upper):
                    n = np.cross(pos[1] - pos[0], pos[2] - pos[0])
                    length = np.linalg.norm(n)
                    return length > 1e-12 and abs(n[1]) / length > 0.9 and under - 0.05 <= pos[:, 1].mean() <= upper + 0.05

                attrs, ptris, area = cut_rectangle(attrs, ptris, (0, 2), (sx0, sz0), (sx1, sz1 + 0.1), plate)
                if area > 0:
                    kit.set_primitive(prim, attrs, ptris)
        add_mesh(kit, "Int_" + name, draw, material)
        layouts[name] = layout
        first = reachable_share(colliders, inner, ((d0 + d1) / 2, inner[3] - 0.5), spec["ground"])
        rise = (spec["upper"][1] - spec["ground"]) / np.ceil((spec["upper"][1] - spec["ground"]) / MAX_RISE)
        report.append(f"{name.split('_')[0]}: door {d1 - d0:.2f} x {spec['door_top'] - spec['ground']:.2f} m "
                      f"({cut:.2f} m2 of wall cut), stairs {rise * 100:.1f} cm rise x {TREAD * 100:.0f} cm tread, "
                      f"upstairs headroom {spec['roof'] - spec['upper'][1]:.2f} m, "
                      f"{first * 100:.0f}% of the ground floor reachable")
        if not already and cut < 1.0:
            raise SystemExit(f"{name}: the door cut removed almost nothing; check the door position")

    # 4. The farmhouse: stand it up and cut its doors.
    stood = stand_farmhouse_up(kit)
    f = FARM_FLOOR
    cut_front = 0.0 if already else cut_door(kit, FARMHOUSE, (0, 1), (FARM_FRONT_DOOR[0], f), (FARM_FRONT_DOOR[1], f + FARM_DOOR_HEIGHT),
                         2, FARM_ROOMS["main"][3] - 0.2, FARM_ROOMS["main"][3] + 0.2)
    cut_inner = 0.0 if already else cut_door(kit, FARMHOUSE, (2, 1), (FARM_INNER_DOOR[0], f), (FARM_INNER_DOOR[1], f + FARM_DOOR_HEIGHT),
                         0, FARM_ROOMS["main"][0] - 0.2, FARM_ROOMS["main"][0] + 0.2)
    farm_colliders, farm_rooms, farm_route = farmhouse_layout()
    report.append(f"farmhouse: {'stood up, ' if stood else ''}front door cut ({cut_front:.2f} m2), "
                  f"inner door cut ({cut_inner:.2f} m2)")
    if not already and min(cut_front, cut_inner) < 1.0:
        raise SystemExit("farmhouse: a door cut removed almost nothing; check the door positions")

    # Colliders and rooms for every apartment and farmhouse, replacing their old blocks.
    replaced = 0
    for row in rows:
        if row[0] != "B" or row[1] not in APARTMENTS and row[1] != FARMHOUSE:
            continue
        x, y, z, yaw = inst_of(row)
        for k in tree.query_ball_point([x, z], 12.0):
            cx, cz = float(solid_rows[k][0]), float(solid_rows[k][1])
            u, v = to_local(x, z, yaw, cx, cz)
            hx, hz = float(solid_rows[k][2]), float(solid_rows[k][3])
            if hx > 2.5 and hz > 2.5 or row[1] == FARMHOUSE and hx > 2.0:
                drop.add(k)
                replaced += 1
        inst = (x, y, z, yaw)
        if row[1] == FARMHOUSE:
            # The mesh's origin is 4.88 m above its floor; the floor is on the land.
            colliders, rooms, route = farm_colliders, farm_rooms, farm_route
        else:
            _, colliders, rooms, route, _, _ = layouts[row[1]]
        new_solids += [solid_row(inst, *c) for c in colliders]
        for (u, v, half) in rooms:
            wx, wz = to_world(x, z, yaw, u, v)
            rooms_csv.append([f"{wx:.2f}", f"{wz:.2f}", f"{half:.2f}"])
        routes.append([row[1], f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"]
                      + [f"{c:.3f}" for p in route for c in p])
        if row[1] not in APARTMENTS:
            continue
        # The inside is drawn by its own kit mesh, at the same place.
        rows.append(["B", "Int_" + row[1]] + row[2:])
    report.append(f"one-box colliders replaced: {replaced}")

    kept = [r for i, r in enumerate(solid_rows) if i not in drop]
    write_csv(SOLIDS, [solid_header] + kept + new_solids)
    write_csv(INSTANCES, [header] + rows)
    write_csv(INTERIORS, rooms_csv)
    write_csv(ROUTES, [["building", "x", "z", "yaw", "route (u, v, floor) ..."]] + routes)
    compact(kit)
    kit.save(KIT)
    print("\n".join(report))
    print(f"wrote {KIT.relative_to(ROOT)}, {SOLIDS.name}, {INSTANCES.name}, {INTERIORS.name}, {ROUTES.name}")


if __name__ == "__main__":
    main()
