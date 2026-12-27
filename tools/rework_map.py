#!/usr/bin/env python3
"""Moves the island onto the layout of the concept map (`concept.py`): mountains, towns, roads,
the tunnel through the north-east range, the runway and the prison yard.

    python tools/rework_map.py && python tools/add_blocks.py && python tools/add_services.py
    python tools/add_landmarks.py && python tools/make_trees.py && python tools/map_windows.py
    python tools/make_grass_mask.py

Run after grow_island.py, fix_buildings.py and rebuild_roads.py. Nothing is remade: every
building, car, prop, tree and plant of the current map is moved, with its colliders, rooms
and door route. The new land is `tools/map_export/concept_heightfield.bin`
(`concept_land.py`). The first run keeps the
files it read in `tools/map_export/before_rework/`, and later runs start from those.
"""
import hashlib
import heapq
import shutil
from collections import defaultdict

import cv2
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.spatial import cKDTree

import concept
import landmarks
import rebuild_roads as rr
import road_lines
from glb_edit import Glb, compact
from grow_island import (APARTMENTS, FARMHOUSE, LIFT, ROOT, SPAWN, STREET, TERRAIN, CELL, GRID, cell_xz,
                         corners, kit_bounds, overlap, read_csv, sampler, segment_hits_quad, to_world, write_csv)

EXPORT = ROOT / "tools" / "map_export"
BEFORE = EXPORT / "before_rework"
FILES = ["map_instances.csv", "map_solids.csv", "house_interiors.csv", "building_routes.csv", "terrain_heightfield.bin"]
MARK = BEFORE / "written.sha1"
KIT = TERRAIN.parent / "models" / "map" / "map_kit.glb"
HIGHWAY, LANE = rr.HIGHWAY, rr.LANE
DECK = 2.2           # bridge deck height over the river (water is at 0)
ROW = 48.0           # spacing of parallel streets
SEED = 20261217
# The settlements of the concept map: picture pixel of the centre, street direction in degrees
# (0 = east, positive = south) and share of the buildings (0: none of the shared ones).
PLACES = {"City A": ((450, 522), -8, 96), "City B": ((978, 705), 28, 72), "Port": ((165, 562), -8, 30),
          "North Ridge": ((158, 180), 30, 16), "Clinic North": ((345, 195), -20, 8), "Highland": ((655, 205), 25, 18),
          "Fuel North East": ((775, 145), -35, 6), "Tunnel West": ((808, 350), -20, 14), "Tunnel East": ((1102, 490), 75, 8),
          "Clinic East": ((1105, 570), -60, 12), "Fuel North West": ((322, 350), 45, 6), "Fuel Central": ((668, 540), 70, 6),
          "Junction South": ((310, 700), -55, 8), "West Farms": ((150, 785), 15, 7), "Southwest Village": ((268, 862), -35, 14),
          "Fuel South": ((425, 1035), 20, 7), "South Mid": ((585, 965), -10, 7), "Clinic South": ((915, 895), -30, 10),
          "Fuel South East": ((1085, 862), 40, 5), "Airstrip Village": ((735, 615), 80, 6),
          # in the empty land between the concept map's own
          "Riverside": ((485, 680), -10, 40), "North Moor": ((567, 405), 15, 14), "South Point": ((414, 1138), -65, 14),
          "Highcliff": ((930, 165), -15, 12), "East Farms": ((1100, 737), 80, 8), "West Cove": ((153, 904), 60, 8),
          "Eastmoor": ((790, 484), 70, 6)}
NEW = 7    # how many of them, the last ones, are new: checked to stand dry and level
# Every settlement is this many times the size the first concept rework gave it; the extra
# buildings are copies of the island's own (`copies`).
GROWTH = 3.0
COPIES = 2
MORE_HOUSES = 2    # more copies of the houses only: the tall blocks all go to the two cities, which are full
# Highways: from one place to another (None: whichever road is already there), along the traced points.
ROADS = [
    ("North Ridge", "Clinic North", [(175, 235), (300, 232)]),
    ("Clinic North", "Highland", [(450, 195), (520, 212), (600, 195)]),
    ("Highland", "Fuel North East", [(720, 170)]),
    ("North Ridge", "City A", [(175, 235), (265, 300), (320, 350), (385, 420)]),
    ("Highland", "City B", [(665, 300), (690, 380), (705, 430), (700, 470), (670, 510), (720, 550), (730, 590),
                            (750, 650), (772, 678), (850, 695)]),
    ("Port", "City A", [(290, 575)]),
    ("City A", None, [(560, 515), (660, 500), (700, 472)]),
    ("City A", "Southwest Village", [(385, 615), (390, 640), (355, 690), (345, 750)]),
    ("West Farms", "Southwest Village", [(175, 790), (240, 840)]),
    ("Southwest Village", "Fuel South", [(330, 900), (345, 975), (385, 1015)]),
    ("Fuel South", "South Mid", [(480, 1000)]),
    ("South Mid", "Clinic South", [(680, 985), (770, 975), (850, 940)]),
    ("Clinic South", "City B", [(975, 860), (1025, 815)]),
    ("City B", "Clinic East", [(1050, 630), (1075, 600)]),
    ("Clinic East", "Tunnel East", [(1100, 530)]),
    ("Fuel South East", None, [(1055, 830)]),
    ("Tunnel West", None, [(750, 365), (700, 385)]),
    ("Prison", None, [(480, 940), (505, 970)]),
    ("Quarry", None, [(765, 940)]),
    ("Airstrip", None, [(768, 705), (770, 680)]),
    # links the concept map shows that the first network lacked
    ("City A", "Clinic North", [(420, 400), (352, 365), (338, 300), (360, 240), (400, 218)]),
    ("Port", "West Farms", [(150, 650), (140, 720), (160, 770)]),
    ("Prison", None, [(420, 800), (378, 735)]),
    ("Prison", "Quarry", [(540, 905), (640, 900), (720, 895)]),
    ("Fuel Central", None, [(662, 505)]),
    ("Fuel North West", None, [(318, 348)]),
    ("Junction South", None, [(357, 690)]),
    ("Airstrip Village", None, [(748, 645)]),
    # to the new places, each on a way through; only Highcliff is the end of a road
    ("Riverside", None, [(430, 690), (392, 695)]),
    ("Riverside", "Fuel Central", [(560, 655), (620, 590)]),
    ("Riverside", "Airstrip Village", [(560, 655), (650, 640), (700, 622)]),
    ("Riverside", None, [(470, 750), (425, 790)]),
    ("North Moor", None, [(500, 425), (425, 400)]),
    ("North Moor", None, [(640, 405), (695, 400)]),
    ("Eastmoor", "Tunnel West", [(805, 420)]),
    ("Eastmoor", None, [(790, 560), (765, 650)]),
    ("Eastmoor", None, [(740, 480), (705, 470)]),
    ("Clinic East", "East Farms", [(1075, 640), (1090, 690)]),
    ("East Farms", "Fuel South East", [(1095, 800)]),
    ("Fuel North East", "Highcliff", [(850, 152)]),
    ("Fuel North East", "Tunnel West", [(765, 230), (785, 300)]),
    ("Fuel South", "South Point", [(415, 1090)]),
    ("South Point", "South Mid", [(470, 1110), (540, 1060), (575, 1010)]),
    ("West Farms", "West Cove", [(140, 845)]),
    ("West Cove", "Southwest Village", [(210, 895)]),
]
# Places with no houses that roads lead to.
POINTS = {"Prison": (462, 905), "Quarry": (765, 895), "Airstrip": (742, 722)}
AIRSTRIP = ((600, 708), (712, 680))        # the two ends of the runway
HELIPAD = (735, 672)
AIRPORT_DEPTH = 235.0    # metres south of the runway's middle kept flat and clear for the airport
PRISON = ((410, 862), 105.0, 90.0)         # centre, half width and half depth in metres
QUARRY = ((765, 885), 170.0)
TUNNEL_HEIGHT = 6.0
# Where resorts.py finds its three quiet shores (metres): no house of the countryside comes near, or
# the resort would move to another coast.
RESORTS = ((3040, 563), (2307, -1942), (-71, -1658))


def inputs():
    BEFORE.mkdir(parents=True, exist_ok=True)
    current = hashlib.sha1((TERRAIN / "map_instances.csv").read_bytes().replace(b"\r", b"")).hexdigest()
    # a finished map (it has services) is never an input, even when a merge has broken the mark
    finished = ",Svc_" in (TERRAIN / "map_instances.csv").read_text()
    if not finished and (not MARK.exists() or MARK.read_text() != current):
        for name in FILES:
            shutil.copy2(TERRAIN / name, BEFORE / name)
    # The later steps drop what the finished map does not use, so the kit starts over too: put new
    # or changed kit models in the copy in `before_rework/`, not in the finished one.
    shutil.copy2(BEFORE / KIT.name, KIT)
    return {name: BEFORE / name for name in FILES}


class Town:
    def __init__(self, name, centre, axis):
        self.name, self.c, self.a = name, np.array(centre, float), np.array(axis, float)
        self.b = np.array([-self.a[1], self.a[0]])
        self.buildings = []

    def at(self, s, o):
        return self.c + self.a * s + self.b * o

    def grid(self, rows, length):
        """Streets as (offset rows, their half length, cross street positions, their span)."""
        offs = [ROW * ((k + 1) // 2) * (1 if k % 2 else -1) for k in range(rows)]
        half = length / 2
        cross = [0.0] + [s * d for d in (110.0, 220.0, 330.0) if d < half - 30 for s in (1, -1)]
        lo, hi = min(offs), max(offs)
        if rows == 1:
            lo, hi = -45.0, 45.0
        return offs, half, sorted(cross), (lo, hi)

    def streets(self):
        offs, half, cross, (lo, hi) = self.g
        out = [(self.at(-half, o), self.at(half, o)) for o in offs]
        out += [(self.at(s, lo), self.at(s, hi)) for s in cross]
        return out

    def entries(self):
        """Where highways may come in: each end of the main street and of the centre cross street."""
        s0, s1, o0, o1 = self.local_extent()
        return [(self.at(s0, 0), -self.a), (self.at(s1, 0), self.a), (self.at(0, o0), -self.b), (self.at(0, o1), self.b)]

    def local_extent(self):
        offs, half, _, (lo, hi) = self.g
        return -half, half, min(lo, min(offs)), max(hi, max(offs))

    def outside(self, x, z):
        """Distance from the rectangle of the town's streets (0 inside)."""
        s0, s1, o0, o1 = self.local_extent()
        s = (x - self.c[0]) * self.a[0] + (z - self.c[1]) * self.a[1]
        o = (x - self.c[0]) * self.b[0] + (z - self.c[1]) * self.b[1]
        return np.hypot(np.maximum(np.maximum(s0 - s, s - s1), 0), np.maximum(np.maximum(o0 - o, o - o1), 0))


def lay_out(town, names, bounds, land):
    """Puts every building of `names` along the town's streets, on the smallest grid that holds them."""
    sizes = sorted(((r * ROW + 30) * l, r, l) for r in range(1, 10) for l in range(100, 741, 40))
    order = sorted(names, key=lambda n: n[0] not in APARTMENTS)
    for _, rows, length in sizes:
        if length < rows * ROW * 0.6 or (rows == 1 and length > 300):    # a town, not one endless street
            continue
        town.g = town.grid(rows, length)
        streets = town.streets()
        streets.sort(key=lambda s: np.linalg.norm((s[0] + s[1]) / 2 - town.c))
        waiting, placed, quads = list(order), [], []
        ways = [(end, end + away * 60.0) for end, away in town.entries()]
        for a, b in streets:
            length_ = np.linalg.norm(b - a)
            d = (b - a) / length_
            n = np.array([-d[1], d[0]])
            for side in (1.0, -1.0):
                cursor = 4.0
                while waiting and cursor < length_ - 4.0:
                    model = waiting[0][0]
                    u0, u1, v0, v1 = bounds[model]
                    face = -n * side
                    yaw = np.arctan2(face[0], face[1])
                    u_dir = np.array([np.cos(yaw), -np.sin(yaw)])
                    s = cursor - u0 if np.dot(u_dir, d) > 0 else cursor + u1
                    p = a + d * s + n * side * (STREET / 2 + 3.0 + v1)
                    quad = corners(p[0], p[1], yaw, bounds[model], 1.5)
                    pts = np.vstack([quad, quad.mean(0)])
                    if (any(overlap(quad, q) for q in quads)
                            or any(segment_hits_quad(x, y, quad, STREET / 2 + 0.5) for x, y in streets)
                            or any(segment_hits_quad(x, y, quad, rr.HIGHWAY / 2 + 1.0) for x, y in ways)
                            or land(pts[:, 0], pts[:, 1]).min() < 1.8):
                        cursor += 3.0
                        continue
                    quads.append(quad)
                    placed.append((waiting.pop(0), p, yaw, quad))
                    cursor += (u1 - u0) + 3.5
        if not waiting:
            return placed
    raise SystemExit(f"{town.name}: no grid holds {len(names)} buildings")


def reserved_quads():
    """Ground kept free of houses and plants: the runway and the prison yard."""
    a, b = (concept.world(p) for p in AIRSTRIP)
    d = (b - a) / np.linalg.norm(b - a)
    n = np.array([-d[1], d[0]])    # points south: the airport's buildings lie that side
    c, hw, hd = concept.world(PRISON[0]), PRISON[1], PRISON[2]
    return [np.array([a - d * 20 - n * 30, b + d * 20 - n * 30, b + d * 20 + n * AIRPORT_DEPTH, a - d * 20 + n * AIRPORT_DEPTH]),
            c + np.array([[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]]),
            concept.world(HELIPAD) + np.array([[-14, -14], [14, -14], [14, 14], [-14, 14]])]


def box_distance(quad, x, z):
    """Distance from a rectangle given by four corners (0 inside)."""
    c = quad.mean(0)
    u, v = (quad[1] - quad[0]) / 2, (quad[3] - quad[0]) / 2
    hu, hv = np.linalg.norm(u), np.linalg.norm(v)
    s = ((x - c[0]) * u[0] + (z - c[1]) * u[1]) / hu
    t = ((x - c[0]) * v[0] + (z - c[1]) * v[1]) / hv
    return np.hypot(np.maximum(np.abs(s) - hu, 0), np.maximum(np.abs(t) - hv, 0))


def copies(rows, solids, rooms, routes, bounds):
    """The town buildings `COPIES` more times, each copy with its own furniture, walls, room and
    door route, parked far off the map (20 km east per copy) so the layout below takes each one
    for a house of its own and moves it into a town like any other."""
    town = [r for r in rows if r[0] == "B" and r[1] != FARMHOUSE and r[1] in bounds]
    at = np.array([[float(r[2]), float(r[4])] for r in rows])
    near_solid = cKDTree(solids[:, :2])
    room_xy = np.array([[float(r[0]), float(r[1])] for r in rooms[1:]])
    new_rows, new_solids, new_rooms, new_routes = [], [], [], []
    for r in town:
        x, z, yaw = float(r[2]), float(r[4]), float(r[5])
        u0, u1, v0, v1 = bounds[r[1]]
        c, s_ = np.cos(yaw), np.sin(yaw)
        def own(px, pz):
            dx, dz = px - x, pz - z
            u, v = dx * c - dz * s_, dx * s_ + dz * c
            return (u0 - 0.5 <= u) & (u <= u1 + 0.5) & (v0 - 0.5 <= v) & (v <= v1 + 0.5)
        mine = [k for k in near_solid.query_ball_point([x, z], 15.0) if own(*solids[k, :2])]
        furniture = [q for q in rows if q[1].startswith("Int_") and abs(float(q[2]) - x) < 0.05 and abs(float(q[4]) - z) < 0.05]
        room = [k for k in np.nonzero(own(room_xy[:, 0], room_xy[:, 1]))[0]] if len(room_xy) else []
        route = [q for q in routes[1:] if abs(float(q[1]) - x) < 0.05 and abs(float(q[2]) - z) < 0.05]
        for n in range(1, COPIES + 1 + MORE_HOUSES * (r[1] not in APARTMENTS)):
            dx = 20000.0 * n
            for q in [r] + furniture:
                new_rows.append([q[0], q[1], f"{float(q[2]) + dx:.3f}"] + q[3:])
            for k in mine:
                moved = solids[k].copy()
                moved[0] += dx
                new_solids.append(moved)
            for k in room:
                new_rooms.append([f"{room_xy[k, 0] + dx:.2f}", f"{room_xy[k, 1]:.2f}"] + rooms[k + 1][2:])
            for q in route:
                new_routes.append([q[0], f"{float(q[1]) + dx:.3f}"] + q[2:])
    print(f"copies: {len(town)} buildings x {COPIES} and the houses x {MORE_HOUSES}, {len(new_solids)} walls, {len(new_rooms)} rooms, {len(new_routes)} routes")
    return (rows + new_rows, np.vstack([solids, np.array(new_solids)]), rooms + new_rooms, routes + new_routes)


def main():
    rng = np.random.default_rng(SEED)
    src = inputs()
    old_h = np.fromfile(src["terrain_heightfield.bin"], "<f4").reshape(GRID, GRID).astype(float)
    old_land = sampler(old_h)
    H = np.fromfile(EXPORT / "concept_heightfield.bin", "<f4").reshape(GRID, GRID).astype(float)
    natural = sampler(H.copy())
    inst = read_csv(src["map_instances.csv"])
    header, rows = inst[0], inst[1:]
    sol = read_csv(src["map_solids.csv"])
    sol_header, solids = sol[0], np.array(sol[1:], float)
    rooms = read_csv(src["house_interiors.csv"])
    routes = read_csv(src["building_routes.csv"])
    bounds = kit_bounds()
    rows, solids, rooms, routes = copies(rows, solids, rooms, routes, bounds)
    pos = np.array([[float(r[2]), float(r[4])] for r in rows])
    gx, gz = cell_xz()

    # --- which buildings belong together ------------------------------------------------------
    main_ix = [i for i, r in enumerate(rows) if r[0] == "B" and not r[1].startswith("Int_")]
    P = pos[main_ix]
    pairs = cKDTree(P).query_pairs(60.0, output_type="ndarray")
    _, label = connected_components(coo_matrix((np.ones(len(pairs)), (pairs[:, 0], pairs[:, 1])), (len(P),) * 2), directed=False)
    groups = defaultdict(list)
    for k, l in enumerate(label):
        groups[l].append((rows[main_ix[k]][1], main_ix[k]))
    groups = sorted(groups.values(), key=len, reverse=True)

    # --- where the settlements are ------------------------------------------------------------
    towns = []
    for name, (p, angle, _) in PLACES.items():
        angle = np.radians(angle)
        towns.append(Town(name, concept.world(p), (np.cos(angle), np.sin(angle))))

    # Every place takes its share of the houses (farmhouses stay in the country), the tall
    # blocks in the two cities; what is left over stands in the countryside.
    pool = sorted((b for g in groups for b in g), key=lambda b: (b[0] == FARMHOUSE, b[0] not in APARTMENTS, rng.random()))
    urban = [b for b in pool if b[0] != FARMHOUSE]
    country = [b for b in pool if b[0] == FARMHOUSE]
    tall = [b for b in urban if b[0] in APARTMENTS]
    low = [b for b in urban if b[0] not in APARTMENTS]
    rng.shuffle(low)
    share = []
    for name, (_, _, count) in PLACES.items():
        count = int(round(count * GROWTH))
        take = []
        if name.startswith("City"):
            take, tall = tall[:len(tall) if name == "City B" else (len(tall) + 1) // 2], tall[(len(tall) + 1) // 2:]
        more = count - len(take)
        take, low = take + low[:more], low[more:]
        share.append(take)
    country += tall + low
    placed = {}                      # instance index -> (x, z, yaw)
    quads = []
    reserved = reserved_quads()
    for town, names in zip(towns, share):
        town.buildings = names
        for (_, i), p, yaw, quad in lay_out(town, names, bounds, natural):
            placed[i] = (p[0], p[1], yaw)
            quads.append(quad)

    # --- level the towns ----------------------------------------------------------------------
    flat = np.zeros((GRID, GRID), bool)

    def level(dist, falloff, low=2.6):
        nonlocal H
        inside = (dist <= 0) & (H > 1.5)
        target = max(low, float(np.median(H[inside])))
        w = np.clip(1 - dist / falloff, 0, 1)
        w = np.where(H > 0.5, w * w * (3 - 2 * w), 0)
        w = np.where(flat, 0, w)
        H = H + (target - H) * w
        flat[dist <= 0] = True

    for t in towns:
        level(t.outside(gx, gz) - 24.0, 90.0)
    for q in reserved:
        level(box_distance(q, gx, gz) - 8.0, 60.0, 2.6)

    # --- the tunnel: its floor runs straight between the ground at its two ends ----------------
    ty = concept.TUNNEL_Y
    mouth_w, mouth_e = concept.world((concept.TUNNEL_WEST, ty)), concept.world((concept.TUNNEL_EAST, ty))
    row = int((mouth_w[1] + SPAWN[1]) // CELL)
    z_axis = (row + 0.5) * CELL - SPAWN[1]
    col_w, col_e = (int(round((m[0] + SPAWN[0]) / CELL)) for m in (mouth_w, mouth_e))
    zw, ze = (max(3.0, float(H[row:row + 2, c - 1:c + 2].mean())) for c in (col_w, col_e))
    ze = float(np.clip(ze, zw - 0.06 * (col_e - col_w) * CELL, zw + 0.06 * (col_e - col_w) * CELL))
    cols = np.arange(col_w, col_e + 1)
    floor = np.interp(cols, [col_w, col_e], [zw, ze])
    natural_strip = H[row:row + 2][:, cols].copy()
    shoulders = H[row - 1:row + 3][:, cols].copy()
    covered = cols[natural_strip.min(0) >= floor + TUNNEL_HEIGHT + 1.0]
    assert len(covered) > 10, "no mountain over the tunnel"
    covered = np.arange(covered[0], covered[-1] + 1)

    # --- highways: least-cost paths between the towns' street ends ----------------------------
    M, c2 = 256, 5000.0 / 256
    idx = ((np.arange(M) + 0.5) * c2)
    mx, mz = np.meshgrid(idx - SPAWN[0], idx - SPAWN[1])
    hs = sampler(H)(mx, mz)
    blocked = np.zeros((M, M), bool)
    for t in towns:
        blocked |= t.outside(mx, mz) < 26.0
    for q in reserved:
        blocked |= box_distance(q, mx, mz) < 6.0
    blocked |= (np.abs(mz - z_axis) < 45.0) & (mx > (covered[0] - 2) * CELL - SPAWN[0]) & (mx < (covered[-1] + 2) * CELL - SPAWN[0])
    ground = sampler(H)

    def cell(p):
        return (int((p[1] + SPAWN[1]) // c2), int((p[0] + SPAWN[0]) // c2))

    def point(c):
        return np.array([(c[1] + 0.5) * c2 - SPAWN[0], (c[0] + 0.5) * c2 - SPAWN[1]])

    def gates(t):
        out = {}
        for end, away in t.entries():
            for step in range(32, 130, 8):
                c = cell(end + away * step)
                if 0 <= c[0] < M and 0 <= c[1] < M and not blocked[c] and hs[c] > 1.0:
                    out[c] = (end, end + away * min(step, 40))
                    break
        return out

    onroad = set()
    nodes, edges = {}, {}            # key -> point, (key, key) -> (width, material)

    def key(p):
        k = (round(float(p[0]) * 2), round(float(p[1]) * 2))
        nodes.setdefault(k, np.array(p, float))
        return k

    def edge(p, q, width, material):
        a, b = key(p), key(q)
        if a != b and (b, a) not in edges:
            edges.setdefault((a, b), (width, material))

    def route(starts, goals, trace):
        q = [(0.0, c, None) for c in starts]
        best, prev = {c: 0.0 for c in starts}, {}
        while q:
            cost, u, _ = heapq.heappop(q)
            if u in goals:
                path = [u]
                while path[-1] in prev:
                    path.append(prev[path[-1]])
                return path[::-1]
            if cost > best[u]:
                continue
            for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)):
                v = (u[0] + dy, u[1] + dx)
                if not (0 <= v[0] < M and 0 <= v[1] < M) or (blocked[v] and v not in goals) or hs[v] < -3 and dy and dx:
                    continue
                L = c2 * np.hypot(dy, dx)
                k = 1 + (abs(hs[v] - hs[u]) / L / 0.05) ** 2
                if hs[v] < 1.0:
                    k = 9.0
                k *= 1 + min(float(trace[v]) / 70.0, 4.0) ** 2
                if v in onroad and u in onroad:
                    k *= 0.45
                if cost + L * k < best.get(v, 9e18):
                    best[v], prev[v] = cost + L * k, u
                    heapq.heappush(q, (cost + L * k, v, None))
        raise SystemExit("no road found")

    def lay_road(path, ga, gb):
        for u, v in zip(path, path[1:]):
            edge(point(u), point(v), HIGHWAY, 0)
        onroad.update(path)
        for gate, c in ((ga, path[0]), (gb, path[-1])):
            if gate is not None:
                end, out = gate[c]
                edge(end, out, HIGHWAY, 0)
                edge(out, point(c), HIGHWAY, 0)

    by_name = {t.name: t for t in towns}

    def near_trace(points):
        line = np.full((M, M), 255, np.uint8)
        es = (concept.east_south(points) / c2 - 0.5).round().astype(np.int32)
        cv2.polylines(line, [es], False, 0, 1)
        return cv2.distanceTransform(line, cv2.DIST_L2, 5) * c2

    def open_cell(p):
        r0, c0 = cell(p)
        free_ = np.argwhere(~blocked & (hs > 1.0))
        return tuple(int(v) for v in free_[np.argmin(((free_ - (r0, c0)) ** 2).sum(1))])

    def ends_of(name, px):
        """The cells a road may start from at `name`, and how to walk into the town from them."""
        if name in by_name:
            g = gates(by_name[name])
            assert g, f"no way into {name}"
            return list(g), g
        return [open_cell(concept.world(POINTS[name]))], None

    for a, b, via in ROADS:
        first = PLACES[a][0] if a in PLACES else POINTS[a]
        last = via[-1] if b is None else (PLACES[b][0] if b in PLACES else POINTS[b])
        trace = near_trace([first, *via, last])
        starts, ga = ends_of(a, first)
        if b is None:
            # join the road near the end of the trace, not the first road met (often its own town's)
            target = concept.world(last)
            pool = list(set(onroad) - set(starts))
            far = np.array([np.linalg.norm(point(c) - target) for c in pool])
            goals = {c for c, d in zip(pool, far) if d < far.min() + 90.0}
            lay_road(route(starts, goals, trace), ga, None)
        else:
            goals, gb = ends_of(b, last)
            lay_road(route(starts, set(goals), trace), ga, gb)

    # The tunnel road: village, west mouth, east mouth, village.
    mouth_points = [np.array([col_w * CELL - SPAWN[0], z_axis]), np.array([col_e * CELL - SPAWN[0], z_axis])]
    for name, mouth, side in (("Tunnel West", mouth_points[0], -1.0), ("Tunnel East", mouth_points[1], 1.0)):
        approach = mouth + (side * 40.0, 0.0)
        goal = open_cell(approach)
        g = gates(by_name[name])
        lay_road(route(list(g), {goal}, near_trace([PLACES[name][0], PLACES[name][0]])), g, None)
        edge(point(goal), approach, HIGHWAY, 0)
        edge(approach, mouth, HIGHWAY, 0)
    for f, f2 in zip(np.linspace(0, 1, 40), np.linspace(0, 1, 40)[1:]):
        edge(mouth_points[0] + (mouth_points[1] - mouth_points[0]) * f, mouth_points[0] + (mouth_points[1] - mouth_points[0]) * f2,
             HIGHWAY, 0)

    for t in towns:
        offs, half, cross, (lo, hi) = t.g
        for o in offs:
            stops = sorted({-half, half, *[s for s in cross if lo <= o <= hi]})
            for s, s2 in zip(stops, stops[1:]):
                edge(t.at(s, o), t.at(s2, o), STREET, 1)
        for s in cross:
            stops = sorted({lo, hi, 0.0, *offs})
            for o, o2 in zip(stops, stops[1:]):
                edge(t.at(s, o), t.at(s, o2), STREET, 1)

    # --- countryside houses and farms, with the farms' lanes ----------------------------------
    road_pts = []

    def sample_edges():
        out = []
        for (a, b), (w, m) in edges.items():
            p, q = nodes[a], nodes[b]
            for f in np.linspace(0, 1, int(np.linalg.norm(q - p) / 4) + 2):
                out.append(p + (q - p) * f)
        return np.array(out)

    road_tree = cKDTree(sample_edges())
    highway_nodes = sorted({k for e, (w, m) in edges.items() if m == 0 for k in e})
    hw = np.array([nodes[k] for k in highway_nodes])
    lane_pts = [np.array([1e9, 1e9])]
    farm_lanes = []
    centres = [q.mean(0) for q in quads]
    country.sort(key=lambda b: b[0] != FARMHOUSE)
    for model, i in country:
        for _ in range(60000):
            p = np.array([rng.uniform(-1500, 3300), rng.uniform(-2000, 2700)])
            if (natural(p[0], p[1]) < 3.0 or min(t.outside(p[0], p[1]) for t in towns) < 70
                    or min(box_distance(q, p[0], p[1]) for q in reserved) < 30 or abs(p[1] - z_axis) < 60
                    or min(np.hypot(*(p - q)) for q in RESORTS) < 330):
                continue
            if np.min(np.linalg.norm(np.array(centres) - p, axis=1)) < 55 or road_tree.query(p)[0] < 22:
                continue
            if np.min(np.linalg.norm(np.array(lane_pts) - p, axis=1)) < 20:
                continue
            yaw = rng.uniform(-np.pi, np.pi)
            lane = None
            if model == FARMHOUSE:
                k = int(np.argmin(np.linalg.norm(hw - p, axis=1)))
                if np.linalg.norm(hw[k] - p) > 450:
                    continue
                to = hw[k] - p
                yaw = np.arctan2(to[0], to[1])
                path = rr.farm_lane_start(p[0], p[1], yaw)
                path += rr.farm_lane_around(p[0], p[1], yaw, path[-1], hw[k]) + [hw[k]]
                line = np.vstack([a + (b - a) * np.linspace(0, 1, 40)[:, None] for a, b in zip(path, path[1:])])
                if natural(line[:, 0], line[:, 1]).min() < 2.0 or min(t.outside(line[:, 0], line[:, 1]).min() for t in towns) < 5:
                    continue
                if any(segment_hits_quad(a, b, q, LANE / 2 + 0.5) for a, b in zip(path, path[1:]) for q in quads):
                    continue
                lane = path
            quad = corners(p[0], p[1], yaw, bounds[model], 3.0)
            if natural(quad[:, 0], quad[:, 1]).min() < 2.5 or np.ptp(natural(quad[:, 0], quad[:, 1])) > 4:
                continue
            placed[i] = (p[0], p[1], yaw)
            quads.append(quad)
            centres.append(quad.mean(0))
            level(np.hypot(gx - p[0], gz - p[1]) - max(abs(np.array(bounds[model]))) - 7.0, 24.0)
            if lane:
                farm_lanes.append(lane)
                lane_pts += list(np.vstack([a + (b - a) * np.linspace(0, 1, 20)[:, None] for a, b in zip(lane, lane[1:])]))
            break
        else:
            raise SystemExit(f"no room for a {model}")
    for lane in farm_lanes:
        for a, b in zip(lane, lane[1:]):
            edge(a, b, LANE, 1)

    # --- join the edges into chains, smooth them, give them an easy grade ----------------------
    near = defaultdict(list)
    for (a, b), style in edges.items():
        near[a].append((b, style))
        near[b].append((a, style))
    ends = {k for k, v in near.items() if len(v) != 2 or v[0][1] != v[1][1]}
    done, chains = set(), []
    for start in list(ends) + list(near):
        for nxt, style in near[start]:
            if frozenset((start, nxt)) in done:
                continue
            chain = [start, nxt]
            done.add(frozenset(chain))
            while chain[-1] not in ends and chain[-1] != start:
                a, b = near[chain[-1]]
                step = a[0] if a[0] != chain[-2] else b[0]
                done.add(frozenset((chain[-1], step)))
                chain.append(step)
            chains.append((chain, style))
    def resample(pts, step):
        d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(pts, axis=0), axis=1))]
        t = np.linspace(0, d[-1], max(2, int(np.ceil(d[-1] / step)) + 1))
        return np.c_[np.interp(t, d, pts[:, 0]), np.interp(t, d, pts[:, 1])], t

    lines = []
    for chain, (w, m) in chains:
        pts = np.array([nodes[k] for k in chain])
        if m == 0:
            # Take the grid's stair steps out of the path, leaving the ways into towns straight.
            fixed = np.min([t.outside(pts[:, 0], pts[:, 1]) for t in towns], axis=0) < 45.0
            fixed |= np.abs(pts[:, 1] - z_axis) < 0.5
            for _ in range(12):
                smooth = (pts[:-2] + 2 * pts[1:-1] + pts[2:]) / 4
                pts[1:-1] = np.where(fixed[1:-1, None], pts[1:-1], smooth)
            for _ in range(3):
                q = np.empty((2 * len(pts) - 2, 2))
                q[0::2] = pts[:-1] * 0.75 + pts[1:] * 0.25
                q[1::2] = pts[:-1] * 0.25 + pts[1:] * 0.75
                pts = np.vstack([pts[:1], q, pts[-1:]])
        lines.append((chain, pts, w, m))

    base = H.copy()
    base[row:row + 2, col_w:col_e + 1] = floor
    ground = sampler(base)
    weight, total, count = (np.zeros((GRID, GRID)) for _ in range(3))
    worst_grade = 0.0
    for chain, pts, w, m in lines:
        p, t = resample(pts, 4.0)
        y = np.maximum(ground(p[:, 0], p[:, 1]), DECK)
        y0, y1 = y[0], y[-1]
        for _ in range(70):
            y[1:-1] = (y[:-2] + y[1:-1] + y[2:]) / 3
        y = np.clip(y, np.maximum(y0 - 0.10 * t, y1 - 0.10 * (t[-1] - t)), np.minimum(y0 + 0.10 * t, y1 + 0.10 * (t[-1] - t)))
        max_grade = 0.09
        for _ in range(3):
            for i in range(1, len(y)):
                dt = t[i] - t[i - 1]
                y[i] = min(max(y[i], y[i - 1] - max_grade * dt), y[i - 1] + max_grade * dt)
            for i in range(len(y) - 2, -1, -1):
                dt = t[i + 1] - t[i]
                y[i] = min(max(y[i], y[i + 1] - max_grade * dt), y[i + 1] + max_grade * dt)
        y = np.maximum(y, DECK)
        worst_grade = max(worst_grade, float(np.max(np.abs(np.diff(y)) / np.diff(t))))
        for q, h in zip(p, y):
            r0, c0 = int((q[1] + SPAWN[1]) / CELL), int((q[0] + SPAWN[0]) / CELL)
            sl = (slice(max(r0 - 3, 0), r0 + 5), slice(max(c0 - 3, 0), c0 + 5))
            d = np.hypot(gx[sl] - q[0], gz[sl] - q[1])
            k = np.clip((26.0 - d) / 14.0, 0, 1) ** 2
            weight[sl] = np.maximum(weight[sl], k)
            total[sl] += k ** 4 * h
            count[sl] += k ** 4
    stamp = (count > 0) & (base > 0.5) & ~flat
    stamp[row - 1:row + 3, covered[0] - 1:covered[-1] + 2] = False
    H = np.where(stamp, base + (total / np.maximum(count, 1e-12) - base) * weight, base)
    H[row:row + 2, col_w:col_e + 1] = floor
    # What is drawn over the covered stretch: the mountain as it was.
    cover = [(r, c, float(natural_strip[r - row, c - col_w])) for r in (row, row + 1) for c in covered]
    land = sampler(H)

    # --- the road mesh and the bridge decks ----------------------------------------------------
    rr.HEIGHTS = H.astype("<f4")
    drape = rr.surface
    ring = [(np.cos(a) * r, np.sin(a) * r) for r in (0.8, 1.5) for a in np.arange(8) * np.pi / 4]

    def road_surface(x, z):
        """The land or the deck. Where the flat deck meets a bank, the crest between two road points
        (2 m apart) would stand out of the road, so there the highest land within 1.5 m counts."""
        x, z = np.asarray(x, float), np.asarray(z, float)
        y = drape(x, z)
        round_it = np.array([rr.terrain(x + dx, z + dz) for dx, dz in ring])
        return np.maximum(np.where(round_it.min(0) < DECK, np.maximum(y, round_it.max(0) + rr.LIFT), y), DECK + rr.LIFT)

    rr.surface = road_surface
    # Each junction with a short stub along every road as it leaves, after smoothing.
    net = rr.Network()
    ids = {}
    arms = defaultdict(list)         # junction -> (next node of the road, way it leaves), lanes left out

    def junction(k):
        if k not in ids:
            ids[k] = len(net.nodes)
            net.nodes.append(nodes[k])
        return ids[k]

    for chain, pts, w, m in lines:
        p, t = resample(pts, 1.0)
        for k, nxt, line, along in ((chain[0], chain[1], p, t), (chain[-1], chain[-2], p[::-1], t[-1] - t[::-1])):
            if len(near[k]) > 2:
                out = min(24.0, along[-1])
                stub = len(net.nodes)    # before junction(k), which may add the junction's own node
                net.nodes.append(np.array([np.interp(out, along, line[:, 0]), np.interp(out, along, line[:, 1])]))
                net.edge(junction(k), stub, w, m)
                if w != LANE:
                    way = net.nodes[stub] - nodes[k]
                    arms[k].append((nxt, way / np.linalg.norm(way)))
    radius = {k: rr.junction_radius(net, n) for k, n in ids.items()}
    # Where three roads meet the side road stops, where four meet all do; larger towns have crossings.
    marks = {}
    for k, ways in arms.items():
        if len(ways) >= 3:
            town = min(towns, key=lambda t: t.outside(*nodes[k]))
            sign = "zebra" if town.outside(*nodes[k]) < 1 and len(town.buildings) >= 36 else "stop"
            stops = ways if len(ways) > 3 else [ways[road_lines.side_arm([d for _, d in ways])]]
            marks.update({(k, nxt): sign for nxt, _ in stops})
    glb = Glb(rr.ROADS)
    painted = road_lines.material(glb)
    parts, decks, samples = [], [], []
    for chain, pts, w, m in lines:
        p, t = resample(pts, 1.9)
        ra, rb = radius.get(chain[0], 0.0), radius.get(chain[-1], 0.0)
        if t[-1] - rb - ra < 0.5:
            continue
        cuts = np.r_[ra, t[(t > ra + 0.3) & (t < t[-1] - rb - 0.3)], t[-1] - rb]
        cuts, signs = road_lines.with_mouths(cuts, (marks.get((chain[0], chain[1])), marks.get((chain[-1], chain[-2]))))
        inner = np.c_[np.interp(cuts, t, p[:, 0]), np.interp(cuts, t, p[:, 1])]
        d = np.gradient(inner, axis=0)
        d /= np.linalg.norm(d, axis=1, keepdims=True)
        side = np.c_[-d[:, 1], d[:, 0]]
        across = max(2, int(np.ceil(w / 2.0)))
        grid = inner[:, None] + side[:, None] * (w * (np.arange(across + 1) / across - 0.5))[None, :, None]
        tris = []
        for i in range(len(inner) - 1):
            for k in range(across):
                a = i * (across + 1) + k
                tris += [(a, a + across + 1, a + 1), (a + 1, a + across + 1, a + across + 2)]
        if w == LANE:    # plain asphalt, 4 m a tile
            uv = np.array([(k / across * w / 4, v / 4) for v in cuts for k in range(across + 1)])
            parts.append((grid.reshape(-1, 2), np.array(tris), ("st", 0), uv))
        else:
            for i0, i1, uv in road_lines.sections(cuts, inner, signs, m == 0, across):
                parts.append((grid[i0:i1 + 1].reshape(-1, 2), np.array(tris[:(i1 - i0) * across * 2]), ("st" if m else "hw", painted), uv))
        samples += [(q, dd, w, m, land(q[0], q[1]) < 1.9) for q, dd in zip(inner, d)]
    parts += [rr.junction_patch(net, n, radius[k], ("hw", 0)) for k, n in ids.items() if radius[k] > 0]
    clear = road_lines.check(parts, rr.surface, rr.terrain)
    def feet(x, z):
        """The ground bodies stand on: bilinear (`water.rs`), which dips below the drawn triangles."""
        col, row = (x + SPAWN[0]) / CELL, (z + SPAWN[1]) / CELL
        c, r = col.astype(int), row.astype(int)
        fc, fr = col - c, row - r
        return (H[r, c] * (1 - fc) + H[r, c + 1] * fc) * (1 - fr) + (H[r + 1, c] * (1 - fc) + H[r + 1, c + 1] * fc) * fr

    for pts, w, m in [(p, w, m) for _, p, w, m in lines]:
        p, _ = resample(pts, 4.0)
        for a, b in zip(p, p[1:]):
            mid, d = (a + b) / 2, b - a
            if feet(np.r_[a[0], mid[0], b[0]], np.r_[a[1], mid[1], b[1]]).min() < 2.15:    # start on the bank, so the deck is no step
                decks.append([mid[0], mid[1], np.linalg.norm(d) / 2 + 0.3, w / 2, np.arctan2(d[1], d[0]), DECK - 0.4, 0.4])
    for a, b, w in [(nodes[a], nodes[b], w) for (a, b), (w, m) in edges.items() if w == LANE]:
        samples += [(a + (b - a) * f, (b - a) / np.linalg.norm(b - a), w, 2, False) for f in np.linspace(0, 1, int(np.linalg.norm(b - a) / 2) + 2)]

    # --- move buildings with their colliders, rooms and door routes ---------------------------
    old_solid_tree = cKDTree(solids[:, :2])
    new_solids = solids.copy()
    taken = np.zeros(len(solids), bool)
    spot = {i: (pos[i], float(rows[i][5])) for i in placed}
    moves = []                        # old x, z, yaw, box -> new x, z, yaw, rise
    for i, (x, z, yaw) in placed.items():
        model = rows[i][1]
        ox, oz = pos[i]
        oyaw, oy = float(rows[i][5]), float(rows[i][3])
        ny = float(land(x, z)) + LIFT.get(model, 0.05)
        moves.append((ox, oz, oyaw, bounds[model], x, z, yaw, ny - oy))

    def local(ox, oz, oyaw, wx, wz):
        c, s = np.cos(oyaw), np.sin(oyaw)
        dx, dz = wx - ox, wz - oz
        return dx * c - dz * s, dx * s + dz * c

    room_xy = np.array([[float(r[0]), float(r[1])] for r in rooms[1:]])
    room_taken = np.zeros(len(room_xy), bool)
    new_rooms = [r[:] for r in rooms]
    car_ix = [i for i, r in enumerate(rows) if r[0] == "C"]
    tree_ix = [i for i, r in enumerate(rows) if r[0] == "T"]
    for i in car_ix + tree_ix:
        tol = 1.0 if rows[i][0] == "C" else 0.05
        for k in old_solid_tree.query_ball_point(pos[i], tol):
            taken[k] = True
    owner = [k for k in range(len(solids)) if taken[k]]
    for ox, oz, oyaw, (u0, u1, v0, v1), x, z, yaw, rise in moves:
        for k in old_solid_tree.query_ball_point([ox, oz], 15.0):
            u, v = local(ox, oz, oyaw, solids[k, 0], solids[k, 1])
            if not taken[k] and u0 - 0.5 <= u <= u1 + 0.5 and v0 - 0.5 <= v <= v1 + 0.5:
                taken[k] = True
                new_solids[k, :2] = to_world(x, z, yaw, u, v)
                new_solids[k, 4] = solids[k, 4] - (yaw - oyaw)
                new_solids[k, 5] = solids[k, 5] + rise
        u, v = local(ox, oz, oyaw, room_xy[:, 0], room_xy[:, 1]) if len(room_xy) else (np.array([]),) * 2
        for k in np.nonzero(~room_taken & (u > u0) & (u < u1) & (v > v0) & (v < v1))[0]:
            room_taken[k] = True
            wx, wz = to_world(x, z, yaw, u[k], v[k])
            new_rooms[k + 1][0:2] = [f"{wx:.2f}", f"{wz:.2f}"]
    # A few rooms and thin walls of the current map stand beside their house, not in it. Rooms
    # follow the nearest house; the walls would be invisible obstacles, so they are dropped.
    stray = ~taken
    if stray.sum() > 20 or (~room_taken).sum() > 20:
        raise SystemExit(f"{(~room_taken).sum()} rooms and {stray.sum()} colliders belong to nothing")
    anchor = cKDTree(np.array([[m[0], m[1]] for m in moves]))
    for k in np.nonzero(~room_taken)[0]:
        ox, oz, oyaw, _, x, z, yaw, _ = moves[anchor.query(room_xy[k])[1]]
        wx, wz = to_world(x, z, yaw, *local(ox, oz, oyaw, *room_xy[k]))
        new_rooms[k + 1][0:2] = [f"{wx:.2f}", f"{wz:.2f}"]
    by_old = cKDTree(np.array([[m[0], m[1]] for m in moves]))

    out = [r[:] for r in rows]
    for i, r in enumerate(rows):
        if r[0] != "B":
            continue
        d, k = by_old.query(pos[i])
        if d > 0.05:
            raise SystemExit(f"{r[1]} at {pos[i]} has no building")
        _, _, _, _, x, z, yaw, rise = moves[k]
        out[i] = r[:2] + [f"{x:.2f}", f"{float(r[3]) + rise:.2f}", f"{z:.2f}", f"{yaw:.4f}"] + r[6:]
    new_routes = [routes[0]]
    for r in routes[1:]:
        d, k = by_old.query([float(r[1]), float(r[2])])
        if d > 0.05:
            raise SystemExit(f"route of {r[0]} has no building")
        _, _, _, _, x, z, yaw, _ = moves[k]
        new_routes.append([r[0], f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + r[4:])

    # --- cars, props and debris ----------------------------------------------------------------
    def raised(i):
        """How high the piece stood over the old land."""
        return float(np.clip(float(rows[i][3]) - old_land(pos[i, 0], pos[i, 1]), -0.3, 6.0))

    taken_quads = [q for q in quads]
    quad_tree = cKDTree(np.array([q.mean(0) for q in taken_quads]))
    used = [np.array([1e9, 1e9])]
    road_xy = cKDTree(np.array([s[0] for s in samples]))

    def free(p, gap, in_house=3.0):
        for k in quad_tree.query_ball_point(p, 18.0):
            q = taken_quads[k]
            box = p + np.array([[-in_house, -in_house], [in_house, -in_house], [in_house, in_house], [-in_house, in_house]]) / 2
            if overlap(q, box):
                return False
        return np.min(np.linalg.norm(np.array(used) - p, axis=1)) >= gap and land(p[0], p[1]) > 2.0

    def off_road(p, margin):
        k = road_xy.query(p)[1]
        return np.linalg.norm(samples[k][0] - p) > samples[k][2] / 2 + margin

    town_roads = [s for s in samples if s[3] == 1]
    highway_roads = [s for s in samples if s[3] == 0 and not s[4] and abs(s[0][1] - z_axis) > 40]

    def by_road(pool, lateral, gap, size):
        for _ in range(20000):
            q, d, w, m, wet = pool[rng.integers(len(pool))]
            n = np.array([-d[1], d[0]]) * rng.choice([-1, 1])
            p = q + n * (lateral if lateral is not None else w / 2 + 1.6)
            if free(p, gap, size) and (lateral is not None or off_road(p, 0.8)):
                return p, d, -n
        raise SystemExit("no room beside the roads")

    poles = 0
    for i, r in enumerate(rows):
        name = r[1]
        if r[0] not in "CPD":
            continue
        yaw = float(rng.uniform(-np.pi, np.pi))
        if r[0] == "C":
            p, d, _ = by_road(town_roads if rng.random() < 0.7 else highway_roads, float(rng.uniform(1.6, 2.2)), 7.0, 4.0)
        elif name == "Tpl_pole_span":
            # Power lines run span after span beside the highways.
            while True:
                q, d, w, m, wet = highway_roads[(poles * 8) % len(highway_roads)]
                poles += 1
                p = q + np.array([-d[1], d[0]]) * (w / 2 + 2.5)
                if free(p, 9.0, 1.5) and off_road(p, 1.5):
                    break
            yaw = float(np.arctan2(d[0], d[1]))
        elif name.startswith(("Tpl_lamp", "Tpl_bench", "Tpl_bin", "Tpl_cafe")):
            p, d, face = by_road(town_roads, None, 4.0, 1.5)
            along = name == "Tpl_bench"
            yaw = float(np.arctan2(d[0], d[1]) if along else np.arctan2(face[0], face[1]))
        elif name == "Tpl_barrier":
            p, d, _ = by_road(highway_roads + town_roads, 2.9, 4.0, 3.0)
            yaw = float(np.arctan2(-d[1], d[0]))
        else:
            for _ in range(20000):
                q = taken_quads[rng.integers(len(taken_quads))]
                p = q.mean(0) + rng.uniform(-14, 14, 2)
                if free(p, 2.5, 2.0) and off_road(p, 1.2):
                    break
            else:
                raise SystemExit("no room behind the houses")
        used.append(p)
        y = max(float(land(p[0], p[1])), 0) + raised(i)
        solid_near = old_solid_tree.query_ball_point(pos[i], 1.0) if r[0] == "C" else []
        if solid_near:
            k = solid_near[0]
            sx = solids[k]
            long_axis = sx[4] + (np.pi / 2 if sx[3] > sx[2] else 0.0)
            dyaw = long_axis - float(np.arctan2(d[1], d[0]))
            yaw = float(r[5]) + dyaw
            u, v = local(pos[i, 0], pos[i, 1], float(r[5]), sx[0], sx[1])
            new_solids[k, :2] = to_world(p[0], p[1], yaw, u, v)
            new_solids[k, 4] = sx[4] - dyaw
            new_solids[k, 5] = sx[5] + y - float(r[3])
        out[i] = r[:2] + [f"{p[0]:.2f}", f"{y:.2f}", f"{p[1]:.2f}", f"{yaw:.4f}"] + r[6:]

    # --- trees and plants stay where they can, and move where they cannot -----------------------
    res = 1.0
    span = int(5000 / res)
    covered_map = np.zeros((span, span), np.uint8)    # 2: building, 1: road

    def paint(p, radius_, value):
        r0, c0 = int((p[1] + SPAWN[1]) / res), int((p[0] + SPAWN[0]) / res)
        n = int(radius_ / res)
        yy, xx = np.ogrid[-n:n + 1, -n:n + 1]
        sl = (slice(max(r0 - n, 0), min(r0 + n + 1, span)), slice(max(c0 - n, 0), min(c0 + n + 1, span)))
        disc = (yy * yy + xx * xx <= n * n)[:sl[0].stop - sl[0].start, :sl[1].stop - sl[1].start]
        covered_map[sl] = np.maximum(covered_map[sl], disc * value)

    for q, d, w, m, wet in samples:
        paint(q, w / 2 + 1.0, 1)
    for q in quads:
        c = q.mean(0)
        paint(c, np.linalg.norm(q[0] - c) + 1.0, 2)

    for c in range(col_w, col_e + 1):
        for dz in (-CELL, 0.0, CELL):
            paint(np.array([c * CELL - SPAWN[0], z_axis + dz]), 9.0, 1)
    for q in reserved:
        cv2.fillPoly(covered_map, [(q + SPAWN).astype(np.int32)], 2)

    def fits(p, low, road_gap):
        r0, c0 = int((p[1] + SPAWN[1]) / res), int((p[0] + SPAWN[0]) / res)
        if not (0 <= r0 < span and 0 <= c0 < span) or land(p[0], p[1]) < low:
            return False
        n = int(road_gap / res)
        return not covered_map[max(r0 - n, 0):r0 + n + 1, max(c0 - n, 0):c0 + n + 1].any()

    dry = np.argwhere(H > 3.0)
    shifted = 0
    for i, r in enumerate(rows):
        if r[0] not in "TF":
            continue
        low, gap = (2.5, 3.0) if r[0] == "T" else (1.6, 0.5)
        p = pos[i].copy()
        while not fits(p, low, gap):
            a, b = dry[rng.integers(len(dry))]
            p = np.array([gx[a, b], gz[a, b]]) + rng.uniform(-CELL / 2, CELL / 2, 2)
            shifted += 1
        y = float(land(p[0], p[1])) + raised(i)
        out[i] = r[:2] + [f"{p[0]:.2f}", f"{y:.2f}", f"{p[1]:.2f}"] + r[5:]
        if r[0] == "T":
            for k in old_solid_tree.query_ball_point(pos[i], 0.05):
                new_solids[k, :2] = p
                new_solids[k, 5] = solids[k, 5] + y - float(r[3])

    # --- ground colour: grass nearly everywhere; dirt only where people dug, drove or farmed -----
    # (towns, farm fields, the quarry, the prison yard, river mud); bare rock on cliffs; sand at
    # the sea. About 7% of the land ends up brown with the shader's few stray patches (terrain.wgsl).
    drawn = H.copy()
    for r, c, h in cover:
        drawn[r, c] = h
    gy_, gx_ = np.gradient(drawn, CELL)
    slope = np.hypot(gx_, gy_)
    rock = np.clip((slope - 0.55) / 0.3, 0, 1) * 235
    dirt = np.clip((slope - 0.4) / 0.3, 0, 1) * 70 * (rock < 1)
    for t in towns:
        dirt = np.maximum(dirt, 150 * np.clip(1 - (t.outside(gx, gz) - 4) / 26, 0, 1))
    q = concept.world(QUARRY[0])
    dirt = np.maximum(dirt, 220 * np.clip(1.4 - np.hypot(gx - q[0], gz - q[1]) / QUARRY[1] * 1.4, 0, 1))
    c_, hw, hd = concept.world(PRISON[0]), PRISON[1], PRISON[2]
    yard = np.maximum(np.abs(gx - c_[0]) - hw, 0) + np.maximum(np.abs(gz - c_[1]) - hd, 0)
    dirt = np.maximum(dirt, 150 * np.clip(1 - yard / 12, 0, 1))
    field_rng = np.random.default_rng(SEED + 7)
    fields = []
    for r in out:
        if r[1] == FARMHOUSE:    # ploughed fields beside each farm
            fx, fz, fyaw = float(r[2]), float(r[4]), float(r[5])
            fields += [to_world(fx, fz, fyaw, side * 50.0, back) + (fyaw,) for side in (-1.0, 1.0) for back in (10.0, 85.0)
                       if field_rng.random() < 0.7]
    for t in towns:
        if PLACES[t.name][2] <= 18:    # villages have their farmland round them, as on Erangel
            for _ in range(5):
                a = field_rng.uniform(0, 2 * np.pi)
                d = field_rng.uniform(110, 220)
                fields.append((t.c[0] + np.cos(a) * d, t.c[1] + np.sin(a) * d, field_rng.uniform(0, np.pi)))
    for cx, cz, fyaw in fields:
            if True:
                u = (gx - cx) * np.cos(fyaw) - (gz - cz) * np.sin(fyaw)
                v = (gx - cx) * np.sin(fyaw) + (gz - cz) * np.cos(fyaw)
                edge = np.maximum(np.abs(u) - 26, np.abs(v) - 36)
                flat_ = slope < 0.2
                dirt = np.maximum(dirt, 200 * np.clip(-edge / 6, 0, 1) * (drawn > 1.5) * flat_)
    wet = (drawn < 0.3).astype(np.uint8)
    inland = cv2.connectedComponents(wet)[1]
    sea_label = inland[0, 0]
    # the river runs into the harbour, so it is the water along the concept's river line
    line = np.zeros((GRID, GRID), np.uint8)
    cv2.polylines(line, [np.round((concept.world(concept.RIVER) + SPAWN) / CELL).astype(np.int32)], False, 1, 1)
    near_line = cv2.distanceTransform(1 - line, cv2.DIST_L2, 5) * CELL < 60
    river = (near_line & (wet > 0)).astype(np.uint8)
    assert river.sum() > 50, "no river found"
    to_river = cv2.distanceTransform(1 - river, cv2.DIST_L2, 5) * CELL
    dirt = np.maximum(dirt, 110 * np.clip(1 - (to_river - CELL) / 12, 0, 1) * (river == 0))
    to_sea = cv2.distanceTransform((inland != sea_label).astype(np.uint8), cv2.DIST_L2, 5) * CELL
    sand = np.clip((3.0 - drawn) / 1.5, 0, 1) * 243 * np.clip((60 - to_sea) / 20, 0, 1) * (to_river > 25)
    dirt *= 1 - sand / 243
    rock *= 1 - sand / 243
    splat = np.zeros((GRID, GRID, 4), np.uint8)
    splat[..., 3] = np.round(sand)
    splat[..., 2] = np.round(np.minimum(rock, 255 - sand))
    splat[..., 1] = np.round(np.minimum(dirt, 255.0 - splat[..., 2] - splat[..., 3]))
    splat[..., 0] = 255 - splat[..., 1] - splat[..., 2] - splat[..., 3]

    # --- check, then write ----------------------------------------------------------------------
    small = [corners(x, z, yaw, bounds[rows[i][1]]) for i, (x, z, yaw) in placed.items()]
    tree_small = cKDTree(np.array([q.mean(0) for q in small]))
    clashes = sum(overlap(small[a], small[b]) for a, b in tree_small.query_pairs(30.0))
    under = sum(land(q[:, 0], q[:, 1]).min() < 1.0 for q in small)
    assert len(placed) == len(main_ix), "every building placed"
    centre_tree = cKDTree(np.array([q.mean(0) for q in small]))
    through = sum(segment_hits_quad(a, b, small[k], w / 2)
                  for _, pts, w, _ in lines for a, b in zip(pts, pts[1:])
                  if np.linalg.norm(b - a) > 1e-6
                  for k in centre_tree.query_ball_point((a + b) / 2, np.linalg.norm(b - a) / 2 + 14.0)
                  if not (w == LANE and rows[list(placed)[k]][1] == FARMHOUSE))
    assert not through, f"{through} road pieces run through buildings"
    assert not clashes, f"{clashes} buildings overlap"
    assert not under, f"{under} buildings in the water"
    assert len(out) == len(rows) and np.isfinite(new_solids).all()
    middles = {t.name: key(t.c) for t in towns}
    reached, todo = {middles["City A"]}, [middles["City A"]]
    while todo:
        fresh = {k for k, _ in near[todo.pop()]} - reached
        reached |= fresh
        todo += fresh
    assert set(near) == reached and set(middles.values()) <= reached, "a road or a town is cut off from the others"
    for t in towns[-NEW:]:
        under_it = natural(gx, gz)[t.outside(gx, gz) <= 0]
        assert under_it.min() > 1.8 and np.ptp(under_it) < 12, f"{t.name} stands on {under_it.min():.1f} to {under_it.max():.1f} m"
    assert clear > 0, f"the land stands {-clear:.2f} m out of a painted road"

    (TERRAIN / "terrain_heightfield.bin").chmod(0o644)
    (TERRAIN / "terrain_splat_rgba.bin").chmod(0o644)
    H.astype("<f4").tofile(TERRAIN / "terrain_heightfield.bin")
    splat.tofile(TERRAIN / "terrain_splat_rgba.bin")
    write_csv(TERRAIN / "map_instances.csv", [header] + out)
    write_csv(TERRAIN / "house_interiors.csv", new_rooms)
    write_csv(TERRAIN / "building_routes.csv", new_routes)
    # The decks over the river, piece after piece along each road: what `bridges.py` builds under
    # and beside, and what the game takes for the ground there.
    write_csv(TERRAIN / "map_decks.csv", [sol_header] + [solid_text(s) for s in decks])
    rr.write(glb, parts)
    decks += landmarks.tunnel(glb, row, z_axis, cols, floor, covered, natural_strip, shoulders)
    decks += landmarks.sites(glb, sampler(H), [concept.world(p) for p in AIRSTRIP], concept.world(HELIPAD),
                             concept.world(PRISON[0]), PRISON[1], PRISON[2])
    holes = [(r, c) for c in (covered[0] - 1, covered[-1]) for r in (row - 1, row, row + 1)]
    write_csv(TERRAIN / "tunnel_cover.csv", [["row", "col", "height"]]
              + [[r, c, f"{h:.2f}"] for r, c, h in cover] + [[r, c, "hole"] for r, c in holes])
    write_csv(TERRAIN / "map_solids.csv", [sol_header]
              + [solid_text(s) for s in list(new_solids[~stray]) + decks])
    compact(glb)
    glb.save(rr.ROADS)
    MARK.write_text(hashlib.sha1((TERRAIN / "map_instances.csv").read_bytes().replace(b"\r", b"")).hexdigest())
    print(f"tunnel {(covered[-1] - covered[0]) * CELL:.0f} m, floor {zw:.1f} to {ze:.1f}, row {row}")
    print(f"{len(towns)} settlements, {len(placed)} buildings ({len(country)} in the country), {len(farm_lanes)} farm lanes")
    print(f"{len(decks)} bridge deck pieces, steepest road {worst_grade:.0%}, highest land {H.max():.0f} m, "
          f"{shifted} tree and plant moves, {len(parts)} road pieces, {stray.sum()} stray walls dropped")
    for t in towns:
        print(f"  {t.name}: {len(t.buildings)} buildings at {t.c[0]:.0f}, {t.c[1]:.0f}")


def solid_text(s):
    return [f"{v:.3f}" if j != 4 else f"{v:.4f}" for j, v in enumerate(s)]


if __name__ == "__main__":
    main()
