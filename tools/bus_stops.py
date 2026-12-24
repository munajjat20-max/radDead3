#!/usr/bin/env python3
"""Bus stops at every settlement and along the highways, three designs, some with a bus that broke down.

    python tools/bus_stops.py

Run after bridges.py and before world_variants.py: it keeps clear of everything that stands by the
roads by then. A stop stands on a straight verge beside the road and faces it.
"""
import numpy as np
from scipy.ndimage import distance_transform_edt, gaussian_filter
from scipy.spatial import cKDTree

import concept
from add_blocks import save_instances
from add_civic import gable
from add_services import road_mask
from fix_buildings import KIT, ROUTES, SOLIDS, read_csv, to_world, write_csv
from glb_edit import compact
from grow_island import SPAWN, corners, overlap
from rework_map import PLACES
from world_kit import DARK, METAL, tint
from world_landmarks import BLUE, CONCRETE, RED, SAND, TIMBER
from world_props import bag, bus, made
from world_scenes import Ground

TEAL = tint(52, 88, 96)
RECT = (-2.7, 2.7, -1.0, 0.85)
BUS = (-1.3, 1.3, -5.1, 5.1)
ROADS = ("road_", "pier_road", "airport_road", "resort_road")
APART, HIGHWAY_APART = 110.0, 330.0


def furniture(m, u, v):
    """The pole with its flag and timetable, at (u, v)."""
    m.post("RD_render", u, v, -0.4, 2.9, 0.08, METAL)
    m.both("bus_stop", u + 0.32, 2.55, v, 0.5, 0.66)
    m.box("RD_render", u - 0.24, 1.0, v + 0.03, u + 0.24, 1.7, v + 0.07, DARK)
    m.picture("timetable", u, 1.35, v + 0.08, 0.42, 0.62)
    return u - 0.08, u + 0.08, v - 0.08, v + 0.08, -0.3, 2.2


def bin_(m, u, v):
    m.drum("RD_render", u, v, -0.2, 0.85, 0.24, tint(56, 66, 58), 8, True, 0.27)
    m.picture("papers", u, 0.03, v + 0.2, 1.1, 0.8, "+y")
    return u - 0.24, u + 0.24, v - 0.24, v + 0.24, -0.3, 0.85


def stop_city(m):
    """A steel and glass shelter with a poster case, one pane out."""
    for u in (-1.7, 1.5):
        m.post("RD_render", u, -0.8, -0.4, 2.4, 0.09, TEAL)
        m.post("RD_render", u, 0.45, -0.4, 2.4, 0.09, TEAL)
    m.box("RD_render", -1.95, 2.4, -0.95, 1.75, 2.52, 0.75, TEAL)
    m.box("RD_render", -1.95, 2.52, 0.68, 1.75, 2.78, 0.75, TEAL)
    m.picture("no_bus", -0.1, 2.65, 0.76, 1.9, 0.22)
    m.box("RD_render", -1.7, 0.1, -0.82, 1.5, 0.35, -0.78, METAL)
    for u in (-1.17, 0.97):
        m.quad("Glass", [(u - 0.5, 0.35, -0.8), (u + 0.5, 0.35, -0.8), (u + 0.5, 2.3, -0.8), (u - 0.5, 2.3, -0.8)])
        m.quad("Glass", [(u + 0.5, 0.35, -0.8), (u - 0.5, 0.35, -0.8), (u - 0.5, 2.3, -0.8), (u + 0.5, 2.3, -0.8)])
    m.box("RD_render", 1.46, 0.2, -0.75, 1.54, 2.1, 0.4, DARK)
    m.picture("poster_strain", 1.45, 1.2, -0.17, 0.95, 1.4, "-x")
    m.picture("poster_evac", 1.55, 1.2, -0.17, 0.95, 1.4, "+x")
    m.box("RD_render", -1.4, 0.42, -0.68, 0.9, 0.48, -0.28, TIMBER)
    for u in (-1.2, 0.7):
        m.box("RD_render", u - 0.04, -0.3, -0.64, u + 0.04, 0.42, -0.32, DARK, "-y +y")
    m.box("RD_render", 0.2, 0.48, -0.62, 0.7, 0.8, -0.34, RED, "-y")    # a case left on the bench
    return [(-1.75, 1.55, -0.86, -0.74, -0.3, 2.3), (1.42, 1.58, -0.8, 0.5, -0.3, 2.3), furniture(m, 2.3, 0.4), bin_(m, -2.35, -0.5)]


def stop_pole(m):
    """Just the pole, a bench and a bin."""
    m.box("RD_render", -1.5, 0.42, -0.7, 0.9, 0.5, -0.25, TIMBER)
    m.box("RD_render", -1.5, 0.62, -0.78, 0.9, 0.92, -0.72, TIMBER)
    for u in (-1.2, 0.6):
        m.box("RD_render", u - 0.08, -0.4, -0.76, u + 0.08, 0.42, -0.25, CONCRETE, "-y")
        m.box("RD_render", u - 0.05, 0.42, -0.82, u + 0.05, 0.95, -0.76, CONCRETE, "-y")
    with m.at(-0.6, 0.5, -0.45, 0.5):
        m.box("RD_render", -0.2, 0.0, -0.13, 0.2, 0.3, 0.13, BLUE, "-y")
    return [(-1.5, 0.9, -0.82, -0.25, -0.3, 0.92), furniture(m, 1.7, 0.2), bin_(m, -2.2, -0.45)]


def stop_village(m):
    """A stone and timber shelter under a slate roof, somebody asleep in it for good."""
    stone = tint(136, 128, 112)
    for box in ((-2.0, -0.95, 1.6, -0.75), (-2.0, -0.75, -1.8, 0.45), (1.4, -0.75, 1.6, 0.45)):
        m.box("RD_brick", box[0], -0.4, box[1], box[2], 1.1, box[3], (0.8, 0.76, 0.7), "-y")
        m.box("RD_render", box[0] - 0.03, 1.1, box[1] - 0.03, box[2] + 0.03, 1.18, box[3] + 0.03, stone)
    for u in (-1.9, 1.5):
        for v in (-0.85, 0.36):
            m.post("RD_render", u, v, 1.1, 2.25, 0.13, TIMBER)
    m.box("RD_render", -2.0, 2.2, 0.28, 1.6, 2.36, 0.44, TIMBER)
    m.box("RD_render", -1.85, 1.18, -0.88, 1.45, 2.25, -0.82, tint(82, 62, 44), "-y +y")
    gable(m, 1.9, 0.85, 2.3, 0.75, "RD_roof_shingle", (0.75, 0.8, 0.9), "RD_render", tint(82, 62, 44), 0.2, "u", -0.2, -0.2)
    m.box("RD_render", -1.8, 0.42, -0.75, 1.4, 0.49, -0.3, TIMBER)
    bag(m, -0.6, -0.5, np.pi / 2, SAND, 0.36)
    m.parts["RD_render"][0][-9:] = [p + (0, 0.48, 0) for p in m.parts["RD_render"][0][-9:]]
    m.picture("tag_help", -0.2, 1.75, -0.81, 2.0, 0.5)
    return [(-2.0, 1.6, -0.95, -0.75, -0.3, 2.3), (-2.0, -1.8, -0.75, 0.45, -0.3, 1.2), (1.4, 1.6, -0.75, 0.45, -0.3, 1.2),
            (-1.8, 1.4, -0.75, -0.3, -0.3, 0.49), furniture(m, 2.3, 0.3), bin_(m, -2.4, -0.3)]


STOPS = {"Pr_stop_city": stop_city, "Pr_stop_pole": stop_pole, "Pr_stop_village": stop_village}
BUSES = {"Cv_bus": {}, "Cv_bus_burnt": {"burnt": True}}


class Verges:
    """Every place a stop may stand: beside a straight, level piece of road, clear of what is there."""

    def __init__(self, island):
        self.island = island
        mask = road_mask(ROADS) > 0
        self.off = distance_transform_edt(~mask).astype("f4")
        soft = gaussian_filter(mask.astype("f4"), 4)
        rows, cols = np.nonzero((self.off >= 2.0) & (self.off < 3.0))
        down, across = soft[np.minimum(rows + 1, len(mask) - 1), cols] - soft[rows - 1, cols], soft[rows, np.minimum(cols + 1, len(mask) - 1)] - soft[rows, cols - 1]
        x, z, yaw = cols - SPAWN[0], rows - SPAWN[1], np.arctan2(across, down)
        along = np.arange(-7.0, 7.1, 1.0)
        edge = self.at(*to_world(x[:, None], z[:, None], yaw[:, None], along, 0.0))
        lane = [self.at(*to_world(x[:, None], z[:, None], yaw[:, None], along, v)).max(1) == 0 for v in (4.0, 7.0)]    # a farm lane is too narrow
        gu, gv = (a.ravel() for a in np.meshgrid(np.linspace(*RECT[:2], 5), np.linspace(RECT[2], 3.0, 4)))
        off = self.at(*to_world(x[:, None], z[:, None], yaw[:, None], gu, np.minimum(gv, RECT[3]))).min(1) > 0
        land = island.ground(*to_world(x[:, None], z[:, None], yaw[:, None], gu, gv))
        _, near = island.near_road.query(np.c_[x, z])
        level = np.abs(island.road_at[near, 1] - island.ground(x, z)) < 0.45    # not under a bridge or over the tunnel
        ok = (np.ptp(edge, axis=1) < 1.0) & lane[0] & lane[1] & off & (np.ptp(land, axis=1) < 0.4) & (land.min(1) > 0.9) & level
        self.spots = np.c_[x, z, yaw][ok]
        self.highway = island.highway[near][ok]
        solids = np.array(island.solids, float)
        self.solids, self.tops = solids, solids[:, 5] + solids[:, 6]
        self.solid_tree = cKDTree(solids[:, :2])
        doors = np.array([[float(c) for c in r[1:6]] for r in read_csv(ROUTES)[1:]])
        self.doors = cKDTree(np.c_[to_world(*doors.T)])
        self.yards = [corners(float(r[2]), float(r[4]), float(r[5]), island.extent(r[1]), 6.0) for r in island.rows[1:] if r[1].startswith("Svc_")]

    def at(self, x, z):
        lim = len(self.off) - 1
        return self.off[np.clip(np.round(z + SPAWN[1]).astype(int), 0, lim), np.clip(np.round(x + SPAWN[0]).astype(int), 0, lim)]

    def under(self, quad, x, z, reach):
        """The colliders that touch `quad`."""
        near = self.solid_tree.query_ball_point((x, z), reach + 9.0)
        return [k for k in near if overlap(quad, corners(*self.solids[k, :2], -self.solids[k, 4], (-self.solids[k, 2], self.solids[k, 2], -self.solids[k, 3], self.solids[k, 3])))]

    def floor(self, x, z, yaw, rect):
        """Height to stand a thing at, or None where something is in the way."""
        gu, gv = np.meshgrid(np.linspace(*rect[:2], 5), np.linspace(*rect[2:], 4))
        land = float(self.island.surface(*to_world(x, z, yaw, gu, gv)).max())
        hit = self.under(corners(x, z, yaw, rect, 0.2), x, z, max(map(abs, rect)))
        if any(self.tops[k] > land + 0.35 for k in hit):
            return None
        return max([land, *(self.tops[k] for k in hit)])

    def free(self, x, z, yaw):
        """The stop's height, or None: nobody's front door or yard may be shut in."""
        quad = corners(x, z, yaw, RECT)
        if self.doors.query((x, z))[0] < 4.0 or any(overlap(quad, y) for y in self.yards):
            return None
        return self.floor(x, z, yaw, RECT)


def main():
    island = Ground()
    if any(r[1] in STOPS for r in island.rows[1:]):
        raise SystemExit("bus stops already placed; run the chain from rework_map.py first")
    verges, rng = Verges(island), np.random.default_rng(77)
    stops = []

    def take(order, apart, most, kind, what):
        for k in order:
            x, z, yaw = verges.spots[k]
            if len([s for s in stops if s[4] == what]) >= most:
                break
            if stops and min(np.hypot(s[0] - x, s[2] - z) for s in stops) < apart:
                continue
            y = verges.free(x, z, yaw)
            if y is not None:
                stops.append((x, y, z, yaw, what, kind(len(stops))))

    where = {name: np.asarray(concept.world(p[0]), float) for name, p in PLACES.items()}
    for name, place in where.items():
        far, share = np.hypot(*(verges.spots[:, :2] - place).T), PLACES[name][2]
        order = [k for k in np.argsort(far) if far[k] < 130 + 2.0 * share]
        take(order, APART, max(1, share // 14), (lambda n: ("Pr_stop_city", "Pr_stop_pole")[n % 2]) if share >= 25 else (lambda n: ("Pr_stop_village", "Pr_stop_pole")[n % 4 == 3]), name)
        if not any(s[4] == name for s in stops):
            print(f"no verge for a bus stop at {name}: left out")
    in_towns = len(stops)
    take(rng.permutation(np.nonzero(verges.highway)[0]), HIGHWAY_APART, 60, lambda n: ("Pr_stop_pole", "Pr_stop_village", "Pr_stop_pole", "Pr_stop_city")[n % 4], "highway")

    boxes = {}
    for name, make in STOPS.items():
        m, boxes[name] = made(make)
        m.write(island.kit, name)
        print(f"{name}: {m.triangles()} triangles")
    parked = [r[1] for r in island.rows[1:]]
    for name, how in BUSES.items():
        m, boxes[name] = made(bus, **how)
        if name not in parked:    # the kit has them from add_civic.py
            m.write(island.kit, name)
    broken = 0
    for k, (x, y, z, yaw, _, kind) in enumerate(stops):
        clear_loose(island, corners(x, z, yaw, RECT, 0.3))
        island.put("P", kind, x, y, z, yaw, boxes[kind])
        if k % 4 == 1:    # its driver got no further: a wheel on the verge, the door at the stop
            bx, bz = to_world(x, z, yaw, -6.3, float(verges.at(x, z)) + 1.1)
            turn = yaw + np.pi / 2 - 0.05
            quad = corners(bx, bz, turn, BUS)
            by = verges.floor(bx, bz, turn, BUS)
            if by is not None and verges.doors.query((bx, bz))[0] > 7.5 and not any(overlap(quad, q) for q in verges.yards):
                clear_loose(island, quad)
                name = "Cv_bus_burnt" if broken % 3 == 2 else "Cv_bus"
                island.put("B", name, bx, by, bz, turn, boxes[name])
                broken += 1

    save_instances(island.rows)
    write_csv(SOLIDS, [island.solid_head] + island.solids)
    compact(island.kit)
    island.kit.save(KIT)
    count = {n: sum(s[5] == n for s in stops) for n in STOPS}
    print(f"bus stops: {in_towns} in the settlements, {len(stops) - in_towns} on the highways, {count}, {broken} buses broken down; "
          f"first {[(s[4], round(s[0]), round(s[2])) for s in stops[:4]]}")
    assert len({s[4] for s in stops}) > 0.8 * len(PLACES) and broken >= 4, "too few bus stops"


def clear_loose(island, quad):
    """Takes away small things on `quad`; colliders stay, for a pavement may be one."""
    kept = island.solids
    island.clear(quad, "PDFT")
    island.solids = kept


if __name__ == "__main__":
    main()
