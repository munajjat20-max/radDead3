#!/usr/bin/env python3
"""Grows the RadDead island: new towns, villages and hamlets, houses scattered through the
countryside, small hills and dips, and more trees of more shapes.

    python tools/grow_island.py
    python tools/fix_buildings.py
    python tools/rebuild_roads.py

Needs numpy, scipy and Pillow. Run the three in that order after every map export.

The first run keeps the map export's own files in `tools/map_export/original/` (the
heightfield, the splat map and the three CSV files); every run starts from those, so it is
safe to run again. It writes:

* `crates/zs_game/assets/terrain/terrain_heightfield.bin`: hills of 2 to 7 m and dips of
  1.5 to 3.5 m, 25 to 80 m across, kept well away from every building, road, car and prop (so
  nothing that stands on the land moves), and never under water level. Each new settlement
  and each new house stands on land levelled for it.
* `crates/zs_game/assets/terrain/terrain_splat_rgba.bin`: the new towns' ground is half dirt,
  like the old towns'. (The 3-to-1 grass and dirt mix of the open land is in `terrain.wgsl`.)
* `tools/map_export/map_instances.csv`, `map_solids.csv`, `house_interiors.csv`: the export's
  rows, moved with the land where it changed, plus the new buildings (kit houses with their
  furniture sets, shops, apartment blocks, farmhouses), their rooms, and the new trees with a
  trunk collider each. `fix_buildings.py` reads these and gives every new building its
  walls, floors, doors, stairs and roof the same way it does the exported ones.
* `tools/map_export/extra_roads.csv`: the new settlements' streets, and for each settlement
  a road from its main street to the nearest highway, which `rebuild_roads.py` adds to the
  network. New farmhouses get their lanes there like the old ones.
* `tools/shot_tour_new.csv`: the new places, for the screenshot tour (README).
"""

import csv
import shutil
from pathlib import Path

import numpy as np
from scipy.ndimage import distance_transform_edt
from scipy.spatial import cKDTree

from glb_edit import Glb

ROOT = Path(__file__).resolve().parent.parent
TERRAIN = ROOT / "crates" / "zs_game" / "assets" / "terrain"
KIT = ROOT / "crates" / "zs_game" / "assets" / "models" / "map" / "map_kit.glb"
EXPORT = ROOT / "tools" / "map_export"
ORIGINAL = EXPORT / "original"
GRID, SIDE = 512, 5000.0
CELL = SIDE / (GRID - 1)
SPAWN = (1578.0, 2187.0)
STREET = 7.2
SIDEWALK = 3.0
SEED = 20261204

FARMHOUSE = "house_Material_0"
APARTMENTS = ["building 1_building 1 side_0.001", "building 4_building 4 side_0.001", "building 5_building 5.side_0.001"]
HOUSES = ["R2_A_10x5_shed_slab", "R2_B_10x5_flat_slab", "R2_C_10x10_gable_slab", "R2_D_10x10_steep_slab",
          "R2_E_15x10_gable_slab", "R2_F_15x5_shed_slab"]
SHOPS = ["R3_A_10x5_shop_slab", "R3_B_10x10_shop_slab"]
# How high each building's origin stands over the land (measured on the export).
LIFT = {FARMHOUSE: 4.91}
TREES = ["tree_pine", "tree_fir", "tree_oak", "tree_birch", "tree_dead"]
# Trunk collider half-width per unit of scale, and its height (measured on the export).
TRUNK = {"tree_pine": 0.22, "tree_fir": 0.22, "tree_oak": 0.30, "tree_birch": 0.18, "tree_dead": 0.20}
TRUNK_HEIGHT = 6.0

# What each size of settlement is made of: streets (length of the main street, and the
# offsets and lengths of the cross streets along it) and building mix.
PLANS = {
    "town": dict(main=230.0, cross=[(-70.0, 150.0), (55.0, 130.0)], mix={"apt": 0.35, "shop": 0.35, "house": 0.30}, radius=150.0),
    "village": dict(main=160.0, cross=[(10.0, 100.0)], mix={"apt": 0.10, "shop": 0.20, "house": 0.70}, radius=110.0),
    "hamlet": dict(main=100.0, cross=[], mix={"house": 0.8, "shop": 0.2}, radius=75.0),
}
NEW_PLACES = ["town", "town", "town", "village", "village", "village", "village", "hamlet", "hamlet", "hamlet"]
SCATTERED_HOUSES = 55
SCATTERED_FARMS = 6
NEW_TREES = 9000


def read_csv(path):
    with open(path, newline="") as f:
        return list(csv.reader(f))


def write_csv(path, rows):
    with open(path, "w", newline="") as f:
        csv.writer(f, lineterminator="\n").writerows(rows)


def originals():
    ORIGINAL.mkdir(parents=True, exist_ok=True)
    plan = [(TERRAIN / "terrain_heightfield.bin", "terrain_heightfield.bin"),
            (TERRAIN / "terrain_splat_rgba.bin", "terrain_splat_rgba.bin"),
            (EXPORT / "map_instances.csv", "map_instances.csv"),
            (EXPORT / "map_solids.csv", "map_solids.csv"),
            (EXPORT / "house_interiors.csv", "house_interiors.csv")]
    for src, name in plan:
        if not (ORIGINAL / name).exists():
            shutil.copy2(src, ORIGINAL / name)
    return {name: ORIGINAL / name for _, name in plan}


def sampler(H):
    """Height of the drawn terrain (the triangles `terrain.rs` builds) at world (x, z)."""
    def terrain(x, z):
        x, z = np.asarray(x, float), np.asarray(z, float)
        col = np.clip((x + SPAWN[0]) / CELL, 0, GRID - 1 - 1e-6)
        row = np.clip((z + SPAWN[1]) / CELL, 0, GRID - 1 - 1e-6)
        c0, r0 = np.floor(col).astype(int), np.floor(row).astype(int)
        fc, fr = col - c0, row - r0
        a, b = H[r0, c0], H[r0, c0 + 1]
        d, e = H[r0 + 1, c0], H[r0 + 1, c0 + 1]
        first = a + (b - a) * fc + (d - a) * fr
        second = e + (d - e) * (1 - fc) + (b - e) * (1 - fr)
        return np.where(fc + fr <= 1, first, second)
    return terrain


def cell_xz():
    """World (x, z) of every heightfield sample, as two GRID x GRID arrays."""
    idx = np.arange(GRID) * CELL
    return np.meshgrid(idx - SPAWN[0], idx - SPAWN[1])


def to_world(x, z, yaw, u, v):
    """Building-local (u right, v toward the door) to world, as Bevy's `from_rotation_y` turns it."""
    c, s = np.cos(yaw), np.sin(yaw)
    return x + u * c + v * s, z - u * s + v * c


def kit_bounds():
    kit = Glb(KIT)
    out = {}
    for name in [FARMHOUSE] + APARTMENTS + HOUSES + SHOPS:
        node = kit.doc["nodes"][kit.node(name)]
        pts = []
        for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
            attrs, _ = kit.primitive_arrays(prim)
            pts.append(attrs["POSITION"])
        p = np.concatenate(pts)
        out[name] = (p[:, 0].min(), p[:, 0].max(), p[:, 2].min(), p[:, 2].max())
    return out


def corners(x, z, yaw, box, grow=0.0):
    u0, u1, v0, v1 = box
    return np.array([to_world(x, z, yaw, u, v) for u, v in
                     ((u0 - grow, v0 - grow), (u1 + grow, v0 - grow), (u1 + grow, v1 + grow), (u0 - grow, v1 + grow))])


def overlap(a, b):
    """Whether two convex quads (4 x 2) overlap (separating axis test)."""
    for poly in (a, b):
        for i in range(4):
            e = poly[(i + 1) % 4] - poly[i]
            n = np.array([-e[1], e[0]])
            pa, pb = a @ n, b @ n
            if pa.max() <= pb.min() or pb.max() <= pa.min():
                return False
    return True


def segment_hits_quad(p, q, quad, half_width):
    """Whether a road from p to q, `half_width` either side, overlaps the quad."""
    d = q - p
    length = np.linalg.norm(d)
    along = d / length
    side = np.array([-along[1], along[0]])
    road = np.array([p - side * half_width, q - side * half_width, q + side * half_width, p + side * half_width])
    return overlap(road, quad)


def main():
    rng = np.random.default_rng(SEED)
    src = originals()
    H0 = np.fromfile(src["terrain_heightfield.bin"], dtype="<f4").reshape(GRID, GRID).astype(np.float64)
    splat = np.fromfile(src["terrain_splat_rgba.bin"], dtype=np.uint8).reshape(GRID, GRID, 4).copy()
    inst = read_csv(src["map_instances.csv"])
    inst_header, inst_rows = inst[0], inst[1:]
    sol = read_csv(src["map_solids.csv"])
    sol_header, sol_rows = sol[0], sol[1:]
    rooms = read_csv(src["house_interiors.csv"])
    land0 = sampler(H0)
    bounds = kit_bounds()
    report = []

    # Existing roads, from the export (rebuild_roads.py reads the same).
    from rebuild_roads import segments
    old_roads = [(a, b, k) for a, b, k in segments(Glb(EXPORT / "map_roads.glb"))]
    highways = [(a, b) for a, b, k in old_roads if k == "highway"]

    built = np.array([[float(r[2]), float(r[4])] for r in inst_rows if r[0] in ("B", "C", "P")])
    built_tree = cKDTree(built)

    def road_distance(p, roads):
        best = 1e9
        for a, b in roads:
            ab = b - a
            t = np.clip(np.dot(p - a, ab) / np.dot(ab, ab), 0, 1)
            best = min(best, np.linalg.norm(a + ab * t - p))
        return best

    def nearest_on(p, roads):
        best = None
        for a, b in roads:
            ab = b - a
            t = np.clip(np.dot(p - a, ab) / np.dot(ab, ab), 0.05, 0.95)
            q = a + ab * t
            d = np.linalg.norm(q - p)
            if best is None or d < best[0]:
                best = (d, q)
        return best

    all_roads = [(a, b) for a, b, _ in old_roads]

    def dry_line(p, q, low=1.5):
        n = int(np.linalg.norm(q - p) / 4) + 2
        t = np.linspace(0, 1, n)[:, None]
        pts = p[None] + (q - p)[None] * t
        return land0(pts[:, 0], pts[:, 1]).min() > low

    # 1. Where the new settlements go: dry level land far from the old towns and roads, with a
    #    dry way to the nearest highway, as far from each other as can be.
    gx, gz = cell_xz()
    cand = []
    for r in range(20, GRID - 20, 4):
        for c in range(20, GRID - 20, 4):
            p = np.array([gx[r, c], gz[r, c]])
            cand.append(p)
    cand = np.array(cand)
    sites = []
    for kind in NEW_PLACES:
        radius = PLANS[kind]["radius"]
        best = None
        order = rng.permutation(len(cand))
        for i in order[:4000]:
            p = cand[i]
            ring = p[None] + radius * 1.25 * np.array([[np.cos(a), np.sin(a)] for a in np.linspace(0, 2 * np.pi, 16, endpoint=False)])
            if land0(p[0], p[1]) < 3.0 or land0(ring[:, 0], ring[:, 1]).min() < 2.5:
                continue
            if built_tree.query(p)[0] < radius + 260:
                continue
            if road_distance(p, all_roads) < radius + 40:
                continue
            if any(np.linalg.norm(p - s[1]) < radius + PLANS[s[0]]["radius"] + 250 for s in sites):
                continue
            d, q = nearest_on(p, highways)
            if d > 1400 or not dry_line(p, q):
                continue
            # Prefer places far from everything else (spread out over the island).
            score = min([built_tree.query(p)[0]] + [np.linalg.norm(p - s[1]) for s in sites]) - 0.3 * d
            if best is None or score > best[0]:
                best = (score, p)
        if best is None:
            report.append(f"no room left for another {kind}")
            continue
        sites.append((kind, best[1], rng.uniform(0, np.pi)))
    report.append(f"new settlements: {len(sites)} ({', '.join(k for k, _, _ in sites)})")

    # 2. Their streets and buildings.
    new_buildings = []       # (name, x, z, yaw, box)
    quads = []               # footprints (with a margin) of everything placed
    streets = []             # (a, b) on the ground plane
    links = []               # (main street end) for a road to the nearest highway
    pads = []                # (centre, radius, falloff) of land to level
    places = []
    count = {"town": 0, "village": 0, "hamlet": 0}
    for kind, centre, angle in sites:
        plan = PLANS[kind]
        count[kind] += 1
        name = f"new_{kind}_{count[kind]}"
        places.append((name, centre))
        along = np.array([np.cos(angle), np.sin(angle)])
        side = np.array([-along[1], along[0]])
        half = plan["main"] / 2
        mine = [(centre - along * half, centre + along * half)]
        for offset, length in plan["cross"]:
            mid = centre + along * offset
            mine.append((mid - side * length / 2, mid + side * length / 2))
        streets += mine
        # The end of the main street nearer the highway gets the road out.
        ends = [mine[0][0], mine[0][1]]
        d = [nearest_on(e, highways)[0] for e in ends]
        links.append(ends[int(np.argmin(d))])
        pads.append((centre, plan["radius"], 70.0))
        kinds = list(plan["mix"])
        weights = np.array([plan["mix"][k] for k in kinds])
        for a, b in mine:
            direction = (b - a) / np.linalg.norm(b - a)
            normal = np.array([-direction[1], direction[0]])
            length = np.linalg.norm(b - a)
            for s in (1.0, -1.0):
                cursor = 6.0
                while cursor < length - 6.0:
                    group = kinds[rng.choice(len(kinds), p=weights / weights.sum())]
                    pick = {"apt": APARTMENTS, "shop": SHOPS, "house": HOUSES, "farm": [FARMHOUSE]}[group]
                    model = pick[rng.integers(len(pick))]
                    u0, u1, v0, v1 = bounds[model]
                    width = u1 - u0
                    gap = rng.uniform(2.5, 7.0) if group != "house" else rng.uniform(4.0, 12.0)
                    # The door (local +v) faces the street; local +u runs along it.
                    facing = -normal * s
                    yaw = np.arctan2(facing[0], facing[1])
                    u_dir = np.array([np.cos(yaw), -np.sin(yaw)])
                    setback = STREET / 2 + SIDEWALK + v1 + (rng.uniform(1.0, 6.0) if group in ("house", "farm") else 0.0)
                    centre_s = cursor - u0 if np.dot(u_dir, direction) > 0 else cursor + u1
                    origin = a + direction * centre_s + normal * s * setback
                    cursor += width + gap
                    quad = corners(origin[0], origin[1], yaw, bounds[model], 2.0)
                    if any(overlap(quad, q) for q in quads):
                        continue
                    if any(segment_hits_quad(p, q, quad, STREET / 2 + 1.0) for p, q in streets):
                        continue
                    if land0(quad[:, 0], quad[:, 1]).min() < 2.0:
                        continue
                    quads.append(quad)
                    new_buildings.append((model, origin[0], origin[1], yaw))
    report.append(f"buildings in the new settlements: {len(new_buildings)}")

    # 3. Houses and farmhouses out in the country, away from everything.
    scattered = 0
    lane_starts = []
    tries = 0
    while scattered < SCATTERED_HOUSES + SCATTERED_FARMS and tries < 20000:
        tries += 1
        farm = scattered >= SCATTERED_HOUSES
        p = np.array([rng.uniform(-1500, 3300), rng.uniform(-2000, 2700)])
        if land0(p[0], p[1]) < 3.0:
            continue
        if built_tree.query(p)[0] < 90:
            continue
        if any(np.linalg.norm(p - b[1:3]) < 60 for b in new_buildings):
            continue
        dr = road_distance(p, all_roads + streets)
        if dr < 25:
            continue
        model = FARMHOUSE if farm else HOUSES[rng.integers(len(HOUSES))]
        yaw = rng.uniform(-np.pi, np.pi)
        if farm:
            d, q = nearest_on(p, highways)
            if d > 380 or not dry_line(p, q, 1.0):
                continue
            # Facing the highway, so the lane leaves the door toward it.
            to = q - p
            yaw = np.arctan2(to[0], to[1])
        quad = corners(p[0], p[1], yaw, bounds[model], 3.0)
        if land0(quad[:, 0], quad[:, 1]).min() < 2.5:
            continue
        quads.append(quad)
        new_buildings.append((model, p[0], p[1], yaw))
        pads.append((p, max(abs(np.array(bounds[model]))) + 4.0, 22.0))
        scattered += 1
    report.append(f"houses and farmhouses out in the country: {scattered}")

    # 4. The land: level the new places, then hills and dips away from everything.
    H = H0.copy()
    for centre, radius, falloff in pads:
        dist = np.hypot(gx - centre[0], gz - centre[1])
        inside = dist < radius
        target = np.median(H0[inside]) if inside.any() else float(land0(centre[0], centre[1]))
        w = np.clip(1 - (dist - radius) / falloff, 0, 1)
        w = w * w * (3 - 2 * w)
        H = H + (target - H) * w

    # Everything that stands on the land (old and new) and every road keeps its ground.
    keep = np.zeros((GRID, GRID), bool)

    def mark(x, z):
        c = np.clip(np.round((np.asarray(x) + SPAWN[0]) / CELL).astype(int), 0, GRID - 1)
        r = np.clip(np.round((np.asarray(z) + SPAWN[1]) / CELL).astype(int), 0, GRID - 1)
        keep[r, c] = True

    for row in inst_rows:
        if row[0] in ("B", "C", "P", "D"):
            mark(float(row[2]), float(row[4]))
    for _, x, z, _ in new_buildings:
        mark(x, z)
    road_lines = all_roads + streets
    for p in links:
        road_lines.append((p, nearest_on(p, highways)[1]))
    for row in inst_rows:
        if row[0] == "B" and row[1] == FARMHOUSE:
            p = np.array([float(row[2]), float(row[4])])
            road_lines.append((p, nearest_on(p, highways)[1]))
    for model, x, z, yaw in new_buildings:
        if model == FARMHOUSE:
            p = np.array([x, z])
            road_lines.append((p, nearest_on(p, highways)[1]))
    for a, b in road_lines:
        n = int(np.linalg.norm(b - a) / (CELL / 2)) + 2
        t = np.linspace(0, 1, n)[:, None]
        pts = a[None] + (b - a)[None] * t
        mark(pts[:, 0], pts[:, 1])
    clear = distance_transform_edt(~keep) * CELL
    mask = np.clip((clear - 45.0) / 60.0, 0, 1)
    mask = mask * mask * (3 - 2 * mask)
    bumps = np.zeros_like(H)
    land_cells = np.argwhere(H0 > 3.0)
    for i in range(900):
        r, c = land_cells[rng.integers(len(land_cells))]
        x, z = gx[r, c], gz[r, c]
        if i % 3 == 2:
            amp, radius = -rng.uniform(1.5, 3.5), rng.uniform(25, 50)
        else:
            amp, radius = rng.uniform(2.0, 7.0), rng.uniform(30, 80)
        win = int(radius * 2.5 / CELL) + 1
        r0, r1, c0, c1 = max(r - win, 0), min(r + win + 1, GRID), max(c - win, 0), min(c + win + 1, GRID)
        d2 = (gx[r0:r1, c0:c1] - x) ** 2 + (gz[r0:r1, c0:c1] - z) ** 2
        bumps[r0:r1, c0:c1] += amp * np.exp(-d2 / (2 * (radius / 2) ** 2))
    # Where bumps pile up they stay small hills: at most about 7 m up and 3.5 m down.
    bumps = np.where(bumps > 0, 7.5 * np.tanh(bumps / 7.5), 3.5 * np.tanh(bumps / 3.5))
    shaped = H + bumps * mask
    # Never under the sea: land stays at least 1.5 m up, and the shore is left as it was.
    coast = H0 < 2.5
    shaped = np.where(coast, H, np.maximum(shaped, np.minimum(H, 1.5)))
    H = shaped
    land = sampler(H)
    change = H - H0
    report.append(f"land changed: {np.abs(change).max():.1f} m at most; hills up to {bumps.max():.1f} m, "
                  f"dips down to {bumps.min():.1f} m before the keep-clear mask")

    # New towns are dirt underfoot, like the old ones.
    for kind, centre, _ in sites:
        dist = np.hypot(gx - centre[0], gz - centre[1])
        w = np.clip(1 - (dist - PLANS[kind]["radius"] * 0.6) / 30, 0, 1)
        g = splat[..., 1].astype(float)
        # About half dirt at the heart of the town; the patches in terrain.wgsl add the rest.
        dirt = np.maximum(g, w * 130)
        total = splat[..., 0].astype(float) + g
        splat[..., 1] = np.round(dirt).astype(np.uint8)
        splat[..., 0] = np.round(np.clip(total - dirt, 0, 255)).astype(np.uint8)

    # 5. Old rows ride on the land; anything in the way of a new building or street goes.
    quad_centres = np.array([q.mean(0) for q in quads]) if quads else np.zeros((0, 2))
    quad_tree = cKDTree(quad_centres) if len(quads) else None

    def in_the_way(p, margin):
        if quad_tree is not None:
            for k in quad_tree.query_ball_point(p, 25.0):
                q = quads[k]
                ctr = q.mean(0)
                grown = ctr + (q - ctr) * (1 + margin / max(np.linalg.norm(q[0] - ctr), 1))
                if overlap(grown, np.array([p + [-0.3, -0.3], p + [0.3, -0.3], p + [0.3, 0.3], p + [-0.3, 0.3]])):
                    return True
        for a, b in streets:
            ab = b - a
            t = np.clip(np.dot(p - a, ab) / np.dot(ab, ab), 0, 1)
            if np.linalg.norm(a + ab * t - p) < STREET / 2 + margin:
                return True
        return False

    near_new = cKDTree(np.array([s[1] for s in sites])) if sites else None
    removed = []
    out_rows = []
    for row in inst_rows:
        x, z = float(row[2]), float(row[4])
        p = np.array([x, z])
        if row[0] in ("T", "F", "D", "P") and near_new is not None and near_new.query(p)[0] < 260:
            if in_the_way(p, 3.0 if row[0] == "T" else 1.5):
                removed.append(p)
                continue
        if row[0] in ("T", "F", "D", "P") and quad_tree is not None and quad_tree.query(p)[0] < 30 and in_the_way(p, 3.0):
            removed.append(p)
            continue
        dy = float(land(x, z) - land0(x, z))
        if abs(dy) > 1e-3:
            row = row[:3] + [f"{float(row[3]) + dy:.2f}"] + row[4:]
        out_rows.append(row)
    gone = cKDTree(np.array(removed)) if removed else None
    out_solids = []
    for row in sol_rows:
        cx, cz, hx, hz = (float(v) for v in row[:4])
        if gone is not None and hx < 0.6 and hz < 0.6 and gone.query([cx, cz])[0] < 0.6:
            continue
        dy = float(land(cx, cz) - land0(cx, cz))
        if abs(dy) > 1e-3:
            row = row[:5] + [f"{float(row[5]) + dy:.3f}"] + row[6:]
        out_solids.append(row)
    report.append(f"trees, plants, props and debris cleared for the new buildings and streets: {len(removed)}")

    # 6. The new buildings: one row each (and a furniture set for the kit houses that have
    #    one), and the rooms of their kind's first exported house.
    furnished = {r[1][len("Int_"):] for r in inst_rows if r[0] == "B" and r[1].startswith("Int_R")}
    room_pts = np.array([[float(r[0]), float(r[1]), float(r[2])] for r in rooms[1:]])
    room_tree = cKDTree(room_pts[:, :2])
    templates = {}
    for row in inst_rows:
        if row[0] != "B" or row[1] in templates or row[1].startswith("Int_"):
            continue
        x, z, yaw = float(row[2]), float(row[4]), float(row[5])
        u0, u1, v0, v1 = bounds.get(row[1], (-6, 6, -6, 6))
        c, s = np.cos(yaw), np.sin(yaw)
        local = []
        for k in room_tree.query_ball_point([x, z], 14.0):
            dx, dz = room_pts[k, 0] - x, room_pts[k, 1] - z
            u, v = dx * c - dz * s, dx * s + dz * c
            if u0 <= u <= u1 and v0 <= v <= v1:
                local.append((u, v, room_pts[k, 2]))
        templates[row[1]] = local
    new_rooms = 0
    for model, x, z, yaw in new_buildings:
        y = float(land(x, z)) + LIFT.get(model, 0.05)
        out_rows.append(["B", model, f"{x:.2f}", f"{y:.2f}", f"{z:.2f}", f"{yaw:.4f}", "1.0", "1.0", "1.0"])
        kind = model[:-len("_slab")] if model.endswith("_slab") else None
        if kind in furnished:
            out_rows.append(["B", "Int_" + kind, f"{x:.2f}", f"{y + 0.10:.2f}", f"{z:.2f}", f"{yaw:.4f}", "1.0", "1.0", "1.0"])
        if model.startswith(("R2_", "R3_")):
            for u, v, half in templates.get(model, []):
                wx, wz = to_world(x, z, yaw, u, v)
                rooms.append([f"{wx:.2f}", f"{wz:.2f}", f"{half:.2f}"])
                new_rooms += 1
    report.append(f"rooms added for the new kit houses: {new_rooms}")

    # 7. More trees in open ground, in clumps, of every kind and in many shapes.
    occupied = np.array([[float(r[2]), float(r[4])] for r in out_rows if r[0] in ("T", "B", "C", "P")])
    occ_tree = cKDTree(occupied)
    road_mask = np.zeros((GRID, GRID), bool)
    for a, b in all_roads + streets + [(p, nearest_on(p, highways)[1]) for p in links]:
        n = int(np.linalg.norm(b - a) / (CELL / 2)) + 2
        t = np.linspace(0, 1, n)[:, None]
        pts = a[None] + (b - a)[None] * t
        c = np.clip(np.round((pts[:, 0] + SPAWN[0]) / CELL).astype(int), 0, GRID - 1)
        r = np.clip(np.round((pts[:, 1] + SPAWN[1]) / CELL).astype(int), 0, GRID - 1)
        road_mask[r, c] = True
    road_clear = distance_transform_edt(~road_mask) * CELL
    groves = land_cells[rng.choice(len(land_cells), 420, replace=False)]
    planted = []
    attempts = 0
    while len(planted) < NEW_TREES and attempts < NEW_TREES * 6:
        attempts += 1
        r, c = groves[rng.integers(len(groves))]
        spread = rng.uniform(15, 60)
        p = np.array([gx[r, c], gz[r, c]]) + rng.normal(0, spread, 2)
        rr_, cc_ = int(round((p[1] + SPAWN[1]) / CELL)), int(round((p[0] + SPAWN[0]) / CELL))
        if not (0 <= rr_ < GRID and 0 <= cc_ < GRID) or road_clear[rr_, cc_] < 12 or H[rr_, cc_] < 2.5:
            continue
        if occ_tree.query(p)[0] < 6.0:
            continue
        if quad_tree is not None and quad_tree.query(p)[0] < 20:
            continue
        if planted and np.min(np.hypot(*(np.array(planted[-200:]) - p).T)) < 5.0:
            continue
        planted.append(p)
    # Each grove leans to one or two kinds; dead trees stay rare.
    shares = np.array([0.30, 0.22, 0.22, 0.18, 0.08])
    new_trees = 0
    for p in planted:
        kind = TREES[rng.choice(5, p=shares)]
        scale = rng.uniform(0.75, 1.35)
        tall = scale * rng.uniform(0.8, 1.45)
        y = float(land(p[0], p[1]))
        out_rows.append(["T", kind, f"{p[0]:.2f}", f"{y:.2f}", f"{p[1]:.2f}", f"{rng.uniform(-np.pi, np.pi):.4f}",
                         f"{scale:.2f}", f"{tall:.2f}", f"{scale:.2f}"])
        half = TRUNK[kind] * scale
        out_solids.append([f"{p[0]:.3f}", f"{p[1]:.3f}", f"{half:.3f}", f"{half:.3f}", "0.0000", f"{y:.3f}", f"{TRUNK_HEIGHT * tall:.3f}"])
        new_trees += 1
    # The exported trees get shapes of their own too: taller and slimmer, or short and broad.
    reshaped = 0
    trunk_at = cKDTree(np.array([[float(r[0]), float(r[1])] for r in out_solids]))
    trunk_height = {}
    for i, row in enumerate(out_rows):
        if row[0] != "T" or row[6] != row[7]:
            continue
        s = float(row[6])
        tall = s * rng.uniform(0.8, 1.4)
        row[7] = f"{tall:.2f}"
        d, k = trunk_at.query([float(row[2]), float(row[4])])
        if d < 0.05:
            trunk_height[k] = TRUNK_HEIGHT * tall
        reshaped += 1
    for k, h in trunk_height.items():
        out_solids[k][6] = f"{h:.3f}"
    report.append(f"new trees: {new_trees}; exported trees given their own height: {reshaped}")

    # 8. Streets and links for rebuild_roads.py, and the tour.
    extra = [["kind", "x0", "z0", "x1", "z1"]]
    for a, b in streets:
        extra.append(["street", f"{a[0]:.2f}", f"{a[1]:.2f}", f"{b[0]:.2f}", f"{b[1]:.2f}"])
    for p in links:
        extra.append(["link", f"{p[0]:.2f}", f"{p[1]:.2f}", "", ""])
    write_csv(EXPORT / "extra_roads.csv", extra)
    write_csv(ROOT / "tools" / "shot_tour_new.csv", [[n, f"{c[0]:.0f}", f"{c[1]:.0f}"] for n, c in places])

    for name in ("terrain_heightfield.bin", "terrain_splat_rgba.bin"):
        (TERRAIN / name).chmod(0o644)
    H.astype("<f4").tofile(TERRAIN / "terrain_heightfield.bin")
    splat.tofile(TERRAIN / "terrain_splat_rgba.bin")
    write_csv(EXPORT / "map_instances.csv", [inst_header] + out_rows)
    write_csv(EXPORT / "map_solids.csv", [sol_header] + out_solids)
    write_csv(EXPORT / "house_interiors.csv", rooms)
    print("\n".join(report))
    for n, c in places:
        print(f"  {n}: {c[0]:.0f}, {c[1]:.0f}")


if __name__ == "__main__":
    main()
