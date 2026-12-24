#!/usr/bin/env python3
"""Landmarks and dressing of the island: container yards, cranes, fishing docks and boats, the
quarry's plant, a lumber yard, a military outpost, a comm tower, boulders, fallen logs, ponds,
a mountain lake and its waterfall.

    python tools/add_landmarks.py

Run after add_services.py and before make_trees.py. It digs into the heightfield, so it runs
once on a freshly reworked map (rework_map.py puts the heightfield back).
"""
import numpy as np

import concept
import resorts
import world_landmarks
from add_blocks import add_to_kit, save_instances, weathered
from add_services import inside, road_mask
from fix_buildings import INSTANCES, INTERIORS, KIT, ROUTES, SOLIDS, TERRAIN, read_csv, solid_row, to_world, write_csv
from glb_edit import Glb, compact
from grow_island import CELL, GRID, SPAWN, corners, overlap, sampler
from make_trees import material, primitive
from rework_map import AIRSTRIP, POINTS, PRISON, reserved_quads

HEIGHTS = TERRAIN / "terrain_heightfield.bin"
COLOURS = {"RD_lm_log": (0.09, 0.045, 0.018)}    # scatter.py adds the rocks'
WATER = (0.02, 0.07, 0.09, 0.78)
# the kit texture each colour is weathered from (add_blocks.weathered); the rest are rusty metal
BASES = {"RD_lm_log": "RD_wood", "RD_rock_grey": "RD_foundation", "RD_rock_dark": "RD_foundation", "RD_rock_moss": "RD_foundation"}


def log(u, v, y, length, radius, along_u=True):
    """A lying hexagonal log as triangles."""
    a = np.linspace(0, 2 * np.pi, 7)
    ring = np.c_[np.cos(a), np.sin(a)] * radius
    out = []
    ends = (-length / 2, length / 2)
    point = (lambda s, c: (u + s, y + c[1], v + c[0])) if along_u else (lambda s, c: (u - c[0], y + c[1], v + s))
    for i in range(6):
        p, q = ring[i], ring[i + 1]
        a0, b0 = (np.array(point(ends[0], c)) for c in (p, q))
        a1, b1 = (np.array(point(ends[1], c)) for c in (p, q))
        out += [(a0, b0, a1), (b0, b1, a1), (np.array(point(ends[0], (0, 0))), b0, a0),
                (np.array(point(ends[1], (0, 0))), a1, b1)]
    return out


def link_road(island, glb, start, name):
    """A road from `start` to the nearest point of the main network that a straight line reaches
    over dry land, drawn into the road file; what stood in its way is cleared. Returns its length."""
    import cv2
    from landmarks import strip
    count, label = cv2.connectedComponents(cv2.dilate(island.roads, np.ones((5, 5), np.uint8)))
    main = 1 + np.argmax(np.bincount(label.ravel())[1:])
    rows_, cols_ = np.nonzero((label[::3, ::3] == main) & (island.roads[::3, ::3] > 0))
    pts = np.c_[cols_ * 3 - SPAWN[0], rows_ * 3 - SPAWN[1]]
    order = np.argsort(np.hypot(*(pts - start).T))
    for k in order[:4000]:
        end = pts[k]
        t = np.linspace(0, 1, max(2, int(np.hypot(*(end - start)) / 2)))
        line = start + (end - start) * t[:, None]
        if (island.ground(line[:, 0], line[:, 1]) > 0.3).all():
            break
    else:
        raise SystemExit(f"no dry way from {name} to a road")
    end = end + (end - start) / max(np.hypot(*(end - start)), 1e-6) * 3.0    # into the road, no seam
    strip(glb, name, "asphalt", island.ground, np.asarray(start, float), end, 7.0, 0.15)
    d = (end - start) / np.hypot(*(end - start))
    nrm = np.array([-d[1], d[0]]) * 5.0
    island.clear(np.array([start - nrm, end - nrm, end + nrm, start + nrm]), "PDFT")
    return float(np.hypot(*(end - start)))


def smooth(t):
    t = np.clip(t, 0, 1)
    return t * t * (3 - 2 * t)


class Island:
    def __init__(self):
        self.kit = Glb(KIT)
        self.rows = read_csv(INSTANCES)
        solids = read_csv(SOLIDS)
        self.solid_head, self.solids = solids[0], solids[1:]
        self.decks = {tuple(r) for r in read_csv(TERRAIN / "map_decks.csv")[1:]}
        self.heights = np.fromfile(HEIGHTS, "<f4").reshape(GRID, GRID).copy()
        self.ground = sampler(self.heights)
        self.roads = road_mask()
        self.taken = list(reserved_quads())
        # the public buildings' whole plots: wider than the middles in `built` tell
        self.taken += [corners(float(r[2]), float(r[4]), float(r[5]), self.extent(r[1])) for r in self.rows[1:] if r[1].startswith("Svc_")]
        self.built = np.array([(float(r[2]), float(r[4])) for r in self.rows[1:] if r[0] in "BC"])

    def extent(self, name):
        """(u0, u1, v0, v1) of a kit model."""
        node = self.kit.doc["nodes"][self.kit.node(name)]
        pos = np.concatenate([self.kit.primitive_arrays(p)[0]["POSITION"] for p in self.kit.doc["meshes"][node["mesh"]]["primitives"]])
        return pos[:, 0].min(), pos[:, 0].max(), pos[:, 2].min(), pos[:, 2].max()

    def road(self, x, z):
        lim = len(self.roads) - 1
        return self.roads[np.clip(np.round(z + SPAWN[1]).astype(int), 0, lim),
                          np.clip(np.round(x + SPAWN[0]).astype(int), 0, lim)]

    def mesh(self, name, boxes=None, triangles=None):
        for colour in [*(boxes or {}), *(triangles or {})]:
            if colour in COLOURS:
                weathered(self.kit, colour, COLOURS[colour], BASES.get(colour, "RD_roof_rust"))
        add_to_kit(self.kit, name, boxes or {}, "RD_concrete", {c: c for c in (boxes or {})})
        node = self.kit.doc["nodes"][self.kit.node(name)]
        for colour, tris in (triangles or {}).items():
            index = [m.get("name") for m in self.kit.doc["materials"]].index(colour)
            self.kit.doc["meshes"][node["mesh"]]["primitives"].append(primitive(self.kit, tris, index))

    def put(self, cat, name, x, y, z, yaw, solids=()):
        self.rows.append([cat, name, f"{x:.3f}", f"{y:.3f}", f"{z:.3f}", f"{yaw:.4f}", "1.000", "1.000", "1.000"])
        self.solids += [solid_row((x, y, z, yaw), *s) for s in solids]

    def clear(self, quad, kinds="PDFT"):
        """Removes small things and their colliders standing on `quad`, but not a bridge under them."""
        xz = np.array([(float(r[2]), float(r[4])) for r in self.rows[1:]])
        gone = inside(quad, xz[:, 0], xz[:, 1]) & np.array([r[0] in kinds and not r[1].startswith("Lm_") for r in self.rows[1:]])
        self.rows = [self.rows[0]] + [r for r, g in zip(self.rows[1:], gone) if not g]
        at = np.array([(float(s[0]), float(s[1])) for s in self.solids])
        dead = inside(quad, at[:, 0], at[:, 1])
        self.solids = [s for s, g in zip(self.solids, dead) if not g or tuple(s) in self.decks]

    def plot(self, place, rect, reach=320.0, high=False, by_road=False, rough=1.3, lift=-0.15):
        """A flat, dry, empty, road-free spot for `rect` near `place`: (x, y, z, yaw)."""
        u0, u1, v0, v1 = rect
        gu, gv = (a.ravel() for a in np.meshgrid(np.arange(u0, u1 + 0.1, 1.0), np.arange(v0, v1 + 0.1, 1.0)))
        offsets = np.array([(i, j) for i in np.arange(-reach, reach + 1, 8.0) for j in np.arange(-reach, reach + 1, 8.0)])
        points = place + offsets
        far = np.linalg.norm(offsets, axis=1)
        key = -self.ground(points[:, 0], points[:, 1]) if high else far
        for k in np.argsort(key, kind="stable"):
            x, z = points[k]
            if far[k] > reach or np.min(np.hypot(*(self.built - (x, z)).T)) < max(u1 - u0, v1 - v0) / 2 + 8:
                continue
            for yaw in (0.0, np.pi / 2, np.pi / 4, -np.pi / 4):
                wx, wz = to_world(x, z, yaw, gu, gv)
                g = self.ground(wx, wz)
                if g.min() < 0.8 or g.max() - g.min() > rough or self.road(wx, wz).any():
                    continue
                quad = corners(x, z, yaw, rect)
                if any(overlap(quad, q) for q in self.taken):
                    continue
                ring = np.arange(24) * np.pi / 12
                if by_road and not self.road(x + np.cos(ring) * (max(rect) + 14), z + np.sin(ring) * (max(rect) + 14)).any():
                    continue
                self.taken.append(quad)
                self.clear(quad)
                return x, float(g.max()) + lift, z, yaw
        raise SystemExit(f"no plot near {np.round(place)}")

    def shore(self, place, length, half=7.0, wet=()):
        """(x, y, z, yaw) of a jetty's root: on the coast near `place`, running out over water.
        `wet` are more (u, v) points of the jetty's frame that must be deep water (a moored ship)."""
        best = None
        for yaw in np.arange(32) * np.pi / 16:
            d = np.arange(0.0, 700.0, 2.0)
            x, z = to_world(place[0], place[1], yaw, 0.0, d)
            g = self.ground(x, z)
            for k in np.nonzero((g[:-1] >= 0.15) & (g[1:] < 0.15))[0]:
                along = np.arange(3.0, length + 8.0, 2.0)
                side = [to_world(x[k], z[k], yaw, u, along) for u in (-half, 0.0, half)]
                if any((self.ground(*q)[max(2, int(half)):] > -0.3).any() or self.road(*q).any() for q in side):
                    continue
                if len(wet) and (self.ground(*to_world(x[k], z[k], yaw, *np.array(wet).T)) > -1.5).any():
                    continue
                quad = corners(x[k], z[k], yaw, (-half, half, -3, length))
                if any(overlap(quad, q) for q in self.taken):
                    continue
                if best is None or d[k] < best[0]:
                    best = (d[k], x[k], z[k], yaw, quad)
                break
        if best is None:
            raise SystemExit(f"no shore near {np.round(place)}")
        _, x, z, yaw, quad = best
        self.taken.append(quad)
        self.clear(quad)
        return float(x), max(float(self.ground(x, z)) + 0.1, 0.35), float(z), float(yaw)

    def basin(self, x, z, radius, level):
        """Presses the heightfield down (or flat) to `level` in the middle, easing out at `radius`."""
        col, row = np.meshgrid(np.arange(GRID) * CELL - SPAWN[0], np.arange(GRID) * CELL - SPAWN[1])
        d = np.hypot(col - x, row - z)
        mix = smooth((d - radius * 0.55) / (radius * 0.6))
        near = d < radius * 1.15
        self.heights[near] = (level * (1 - mix) + self.heights * mix)[near]


def main():
    island = Island()
    if any(r[1].startswith("Lm_") for r in island.rows[1:]):
        raise SystemExit("landmarks already placed; run rework_map.py and the steps after it first")
    rng = np.random.default_rng(1217)
    # The rows are kept, not only their ids: a cleared row would free its id for a new one.
    standing_before = {id(r): r for r in island.rows}
    at = lambda pixel: np.asarray(concept.world(pixel), float)

    yards = {}
    for name, make in world_landmarks.MAKERS.items():
        m, solids, rect = make()
        m.write(island.kit, name)
        yards[name] = (solids, rect)

    def place(name, pixel, cat="B", **how):
        solids, rect = yards[name]
        x, y, z, yaw = island.plot(at(pixel), rect, **how)
        island.put(cat, name, x, y, z, yaw, solids)

    for pixel in ((165, 562), (175, 548), (150, 575)):
        place("Lm_containers", pixel, by_road=True)
    for pixel in ((140, 600), (135, 590)):
        place("Lm_crane", pixel)
    for dx in (-60, 0, 60):
        place("Lm_quarry", (POINTS["Quarry"][0] + dx / 4, POINTS["Quarry"][1]), "P")
    place("Lm_lumber", (720, 905), "P", by_road=True)    # the concept's "Lumber Yard (Quarry)"
    place("Lm_lumber", (560, 215), "P", by_road=True)
    place("Lm_outpost", (770, 640), by_road=True)
    place("Lm_tower", (640, 790), high=True, reach=260.0)

    # jetties: two at the port, one at each fishing place, boats moored beside them
    for pixel in ((110, 660), (120, 690), (268, 880), (585, 1010), (150, 330)):
        x, y, z, yaw = island.shore(at(pixel), 22.0)
        island.put("B", "Lm_dock", x, y, z, yaw, yards["Lm_dock"][0])
        for u, v in ((-3.4, 16.0), (3.4, 10.0)):
            bx, bz = to_world(x, z, yaw, u, v)
            if island.ground(bx, bz) < -0.3:
                island.put("P", "Lm_boat", bx, 0.0, bz, yaw, yards["Lm_boat"][0])

    # --- the container port: a pier into the harbour, two gantry cranes, a ship alongside -------
    hull = [(u, v) for u in (14.0, 21.0, 28.0) for v in np.arange(30.0, 124.0, 12.0)]
    for pixel in ((110, 585), (105, 570), (112, 600), (150, 655)):    # beside the port town first
        try:
            px, py, pz, pyaw = island.shore(at(pixel), 140.0, half=12.0, wet=hull)
            break
        except SystemExit:
            continue
    else:
        raise SystemExit("no room in the harbour for the pier")
    island.put("B", "Lm_pier", px, py, pz, pyaw, yards["Lm_pier"][0])
    on_pier = lambda u, v: to_world(px, pz, pyaw, u, v)
    for v in (55.0, 95.0):
        cx, cz = on_pier(0.0, v)
        island.put("B", "Lm_sts", cx, py, cz, pyaw, yards["Lm_sts"][0])
    for v in (25.0, 122.0):
        cx, cz = on_pier(-4.0, v)
        island.put("B", "Lm_containers", cx, py, cz, pyaw, yards["Lm_containers"][0])
    sx, sz = on_pier(21.0, 77.0)
    island.put("B", "Lm_ship", sx, 0.0, sz, pyaw, yards["Lm_ship"][0])
    island.taken.append(corners(sx, sz, pyaw, (-9, 9, -40, 44)))
    tx, tz = on_pier(18.0, 140.0)
    if island.ground(tx, tz) < -1.0:
        island.put("P", "Lm_boat", tx, 0.0, tz, pyaw + 0.4, yards["Lm_boat"][0])
    for pixel in ((185, 585), (140, 560), (200, 545)):
        place("Lm_warehouse", pixel, by_road=True, rough=0.4, lift=0.0)
    for pixel in ((160, 590), (195, 600), (130, 580)):
        place("Lm_containers", pixel, by_road=True)

    # --- the airport, south of the runway (the frame of landmarks.airport) ----------------------
    a, b = (np.asarray(concept.world(p), float) for p in AIRSTRIP)
    d = (b - a) / np.linalg.norm(b - a)
    n = np.array([-d[1], d[0]])
    length = float(np.linalg.norm(b - a))
    north = np.arctan2(-n[0], -n[1])    # yaw that turns a building's front (+v) toward the runway
    along = np.arctan2(d[0], d[1])

    def airport(name, s, o, yaw, cat="B"):
        x, z = a + d * s + n * o
        island.clear(corners(x, z, yaw, yards[name][1]))    # first, or it takes the new colliders too
        island.put(cat, name, x, float(island.ground(x, z)) + 0.05, z, yaw, yards[name][0])

    for k, s in enumerate((length - 380.0, length - 330.0, length - 280.0)):
        airport("Lm_hangar", s, 135.0, north)
    airport("Lm_atc", length - 205.0, 200.0, north)
    airport("Lm_plane", length - 110.0, 150.0, along + 0.4)
    airport("Lm_plane", length - 60.0, 140.0, along - 2.6)
    airport("Lm_plane_small", length - 330.0, 104.0, north)
    airport("Lm_plane_small", length - 280.0, 108.0, north + 0.3)
    airport("Lm_plane_wreck", 90.0, 45.0, along + 0.7)
    rows_before = len(island.rows)
    m, solid, route = world_landmarks.terminal()
    m.write(island.kit, "Lm_terminal")
    yards["Lm_terminal"] = (solid, (-16, 16, -8, 8))
    airport("Lm_terminal", length - 100.0, 200.0, north)
    tx, ty, tz, tyaw = (float(v) for v in island.rows[rows_before][2:6])
    terminal_route = ["Lm_terminal", f"{tx:.3f}", f"{tz:.3f}", f"{tyaw:.4f}"] + [f"{c:.3f}" for p in route for c in p]
    terminal_room = [f"{tx:.2f}", f"{tz:.2f}", "7.70"]
    for _ in range(14):    # wreckage of the crash and luggage carts on the apron
        x, z = a + d * (90.0 + rng.uniform(-30, 40)) + n * (45.0 + rng.uniform(-20, 20))
        island.put("D", str(rng.choice(["Deb_mix", "Deb_wood", "Deb_tires"])), x, float(island.ground(x, z)), z, rng.uniform(0, 6.3))

    # the prison: its cell house at the back of the yard, facing the gate, and the towers' cabins
    centre, half_w, half_d = concept.world(PRISON[0]), PRISON[1], PRISON[2]
    m, solid, route = world_landmarks.prison_block()
    m.write(island.kit, "Lm_prison")
    x, z = centre + (0.0, -48.0)
    island.clear(corners(x, z, 0.0, (-17, 17, -8, 12)))
    y = float(island.ground(*np.meshgrid(np.linspace(x - 15, x + 15, 7), np.linspace(z - 6, z + 8, 5))).max())
    island.put("B", "Lm_prison", x, y, z, 0.0, solid)
    prison_route = ["Lm_prison", f"{x:.3f}", f"{z:.3f}", "0.0000"] + [f"{c:.3f}" for p in route for c in p]
    prison_room = [f"{x:.2f}", f"{z:.2f}", "6.20"]
    for k, (sx_, sz_) in enumerate(((1, 1), (1, -1), (-1, -1), (-1, 1))):
        x, z = centre + (sx_ * half_w, sz_ * half_d)
        island.put("B", "Lm_prison_tower", x, float(island.ground(x, z)) + 9.0, z, k * np.pi / 2)

    # three beach resorts on the longest quiet shores (resorts.py)
    resort_walks, resort_starts = resorts.build(island, rng)

    # roads from the pier, the apron and the resorts to the network
    roads_glb = Glb(KIT.parent / "map_roads.glb")
    links = [link_road(island, roads_glb, np.array(to_world(px, pz, pyaw, 0.0, -1.5)), "pier_road"),
             link_road(island, roads_glb, a + d * (length - 16.0) + n * 140.0, "airport_road")]
    links += [link_road(island, roads_glb, start, f"resort_road_{k}") for k, (start, _) in enumerate(resort_starts)]
    compact(roads_glb)
    roads_glb.save(KIT.parent / "map_roads.glb")
    print(f"pier road {links[0]:.0f} m, airport road {links[1]:.0f} m, resort roads " + ", ".join(
        f"{name} {length_:.0f} m at {start[0]:.0f},{start[1]:.0f}" for (start, name), length_ in zip(resort_starts, links[2:])))

    # ponds and a forest lake in low ground away from towns and roads
    ponds = []
    spots = rng.uniform(-1500, 2700, (20000, 2))
    spots[:, 1] = rng.uniform(-1600, 1900, len(spots))
    turn = np.linspace(0, 2 * np.pi, 16)
    for x, z in spots:
        radius = 70.0 if not ponds else 34.0
        ring = np.array([(x + np.cos(a) * r, z + np.sin(a) * r) for r in (0, radius * 0.6, radius, radius * 1.5) for a in turn])
        g = island.ground(ring[:, 0], ring[:, 1])
        if g.min() < 1.3 or g.max() > 9 or g.max() - g.min() > 3.5:
            continue
        if (np.hypot(*(island.built - (x, z)).T) < radius * 1.6 + 30).any() or island.road(ring[:, 0], ring[:, 1]).any():
            continue
        if any(np.hypot(x - a, z - b) < 350 for a, b, _ in ponds) or any(
                overlap(corners(x, z, 0.0, (-radius, radius, -radius, radius)), q) for q in island.taken):
            continue
        ponds.append((x, z, radius))
        if len(ponds) == 7:
            break
    for x, z, radius in ponds:
        island.basin(x, z, radius, -1.6)
        island.clear(corners(x, z, 0.0, (-radius * 1.2, radius * 1.2, -radius * 1.2, radius * 1.2)))
        island.taken.append(corners(x, z, 0.0, (-radius, radius, -radius, radius)))

    # the mountain lake: a shallow flat of water high up, and the stream that falls from it
    col, row = np.meshgrid(np.arange(GRID) * CELL - SPAWN[0], np.arange(GRID) * CELL - SPAWN[1])
    gy, gx = np.gradient(island.heights, CELL)
    slope = np.hypot(gx, gy)
    order = np.argsort(np.where((island.heights > 45) & (island.heights < 110), slope, 1e9), axis=None, kind="stable")
    for flat in order:
        r, c = divmod(int(flat), GRID)
        x, z = col[r, c], row[r, c]
        ring = island.ground(x + np.cos(turn) * 20, z + np.sin(turn) * 20)
        if np.hypot(*(island.built - (x, z)).T).min() > 80 and not island.road(x + np.cos(turn) * 35, z + np.sin(turn) * 35).any():
            break
    level = float(island.heights[r, c])
    island.basin(x, z, 30.0, level)
    island.clear(corners(x, z, 0.0, (-24, 24, -24, 24)))
    ring = [np.array((np.cos(a) * 17.0, 0.0, np.sin(a) * 17.0)) for a in np.linspace(0, 2 * np.pi, 25)]
    water = material(island.kit, "RD_water", WATER[:3])
    island.kit.doc["materials"][water].update(alphaMode="BLEND")
    island.kit.doc["materials"][water]["pbrMetallicRoughness"].update(baseColorFactor=list(WATER), roughnessFactor=0.15)
    disc = [(ring[0] * 0, ring[i + 1], ring[i]) for i in range(24)]
    # the fall: down the steepest way from the lake's lowest rim
    drop = int(np.argmin(island.ground(x + np.cos(turn) * 24, z + np.sin(turn) * 24)))
    path = [np.array((x + np.cos(turn[drop]) * 16, z + np.sin(turn[drop]) * 16))]
    way = np.linspace(0, 2 * np.pi, 33)[:-1]
    for _ in range(36):
        nxt = path[-1] + np.c_[np.cos(way), np.sin(way)] * 4.0
        h = island.ground(nxt[:, 0], nxt[:, 1])
        k = int(np.argmin(h))
        if h[k] >= island.ground(*path[-1]) - 0.05:
            break
        path.append(nxt[k])
    stream = []
    for a, b in zip(path, path[1:]):
        side = np.array((-(b - a)[1], (b - a)[0])) / np.linalg.norm(b - a) * 1.6
        q = [np.array((p[0] - x, float(island.ground(*p)) - level + 0.25, p[1] - z))
             for p in (a - side, a + side, b + side, b - side)]
        stream += [(q[0], q[1], q[2]), (q[0], q[2], q[3])]
    island.kit.doc["meshes"].append({"name": "Lm_tarn", "primitives": [primitive(island.kit, disc + stream, water)]})
    island.kit.doc["nodes"].append({"name": "Lm_tarn", "mesh": len(island.kit.doc["meshes"]) - 1})
    island.kit.doc["scenes"][island.kit.doc.get("scene", 0)]["nodes"].append(len(island.kit.doc["nodes"]) - 1)
    island.put("B", "Lm_tarn", x, level + 0.2, z, 0.0)
    island.taken.append(corners(x, z, 0.0, (-24, 24, -24, 24)))

    # logs under the trees (boulders: scatter.py)
    island.mesh("Lm_log", triangles={"RD_lm_log": log(0, 0, 0.28, 4.0, 0.3)})
    built = island.built
    def free(x, z, gap):
        g = float(island.ground(x, z))
        ring = np.arange(8) * np.pi / 4
        return (g > 0.8 and not island.road(x + np.cos(ring) * gap, z + np.sin(ring) * gap).any()
                and np.hypot(*(built - (x, z)).T).min() > 12 and not any(inside(q, x, z) for q in island.taken))
    trees = [(float(r[2]), float(r[4])) for r in island.rows[1:] if r[0] == "T"]
    logs = 0
    for k in rng.permutation(len(trees)):
        x, z = np.add(trees[k], rng.uniform(-4, 4, 2))
        if free(x, z, 3.0):
            yaw = rng.uniform(0, 6.283)
            ex, ez = to_world(x, z, yaw, np.array((-2.0, 2.0)), np.zeros(2))
            if np.ptp(island.ground(ex, ez)) < 0.35:
                island.put("D", "Lm_log", x, float(island.ground(x, z)) - 0.05, z, yaw, [(-2.0, 2.0, -0.28, 0.28, -0.3, 0.55)])
                logs += 1
                if logs == 450:
                    break

    # what stood where the land was pressed now stands on the new ground
    before = sampler(np.fromfile(HEIGHTS, "<f4").reshape(GRID, GRID))
    island.heights.astype("<f4").tofile(HEIGHTS)
    for r in island.rows[1:]:
        if r[1].startswith("Lm_") or id(r) not in standing_before:    # new things already stand on the new land
            continue
        x, z = float(r[2]), float(r[4])
        change = float(island.ground(x, z) - before(x, z))
        if abs(change) > 0.02:
            r[3] = f"{float(r[3]) + change:.3f}"

    routes = read_csv(ROUTES)
    write_csv(ROUTES, routes + [terminal_route, prison_route] + [w for w, _ in resort_walks])
    write_csv(INTERIORS, read_csv(INTERIORS) + [terminal_room, prison_room] + [r for _, r in resort_walks])
    save_instances(island.rows)
    write_csv(SOLIDS, [island.solid_head] + island.solids)
    compact(island.kit)
    island.kit.save(KIT)
    names = [r[1] for r in island.rows[1:]]
    count = {n: names.count(n) for n in sorted(set(names)) if n.startswith("Lm_")}
    print(count, f"ponds {len(ponds)}, lake height {level:.0f}")
    assert len(ponds) >= 4 and count["Lm_tower"] == 1 and count["Lm_dock"] == 5, "landmarks missing"
    assert count["Lm_pier"] == 1 and count["Lm_ship"] == 1 and count["Lm_sts"] == 2 and count["Lm_hangar"] == 3 \
        and count["Lm_terminal"] == 1 and count["Lm_atc"] == 1 and count["Lm_plane"] == 2, "port or airport missing"


if __name__ == "__main__":
    main()
