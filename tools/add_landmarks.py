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
from add_blocks import add_to_kit, block, save_instances, weathered
from add_services import inside, road_mask
from fix_buildings import INSTANCES, INTERIORS, KIT, ROUTES, SOLIDS, TERRAIN, read_csv, solid_row, to_world, write_csv
from glb_edit import Glb, compact
from grow_island import CELL, GRID, SPAWN, corners, overlap, sampler
from make_trees import material, primitive
from rework_map import AIRSTRIP, PLACES, POINTS, reserved_quads

HEIGHTS = TERRAIN / "terrain_heightfield.bin"
COLOURS = {"RD_lm_red": (0.3, 0.04, 0.025), "RD_lm_blue": (0.025, 0.08, 0.2), "RD_lm_green": (0.04, 0.13, 0.06),
           "RD_lm_yellow": (0.5, 0.3, 0.015), "RD_lm_metal": (0.12, 0.13, 0.14), "RD_lm_canvas": (0.07, 0.09, 0.035),
           "RD_lm_sand": (0.24, 0.18, 0.09), "RD_lm_log": (0.09, 0.045, 0.018),
           "RD_lm_hull": (0.45, 0.45, 0.42), "RD_lm_hullship": (0.05, 0.06, 0.075),
           "RD_lm_hangar": (0.12, 0.14, 0.13), "RD_lm_burnt": (0.035, 0.032, 0.03), "RD_lm_terminal": (0.3, 0.3, 0.28)}
WATER = (0.02, 0.07, 0.09, 0.78)
# the kit texture each colour is weathered from (add_blocks.weathered); the rest are rusty metal
BASES = {"RD_lm_terminal": "RD_plaster_cream", "RD_lm_burnt": "RD_foundation", "RD_lm_sand": "RD_plaster_cream", "RD_lm_canvas": "RD_plaster_cream", "RD_lm_log": "RD_wood",
         "RD_lm_hull": "RD_plaster_cream", "RD_rock_grey": "RD_foundation", "RD_rock_dark": "RD_foundation",
         "RD_rock_moss": "RD_plaster_green"}


def box(u, v, w, d, y0, y1):
    """A box centred at (u, v), `w` by `d`."""
    return (u - w / 2, y0, v - d / 2, u + w / 2, y1, v + d / 2)


def hull_of(boxes):
    return [(b[0], b[3], b[2], b[5], b[1], b[4]) for b in boxes]


def containers():
    parts, solids = {}, []
    for i, (u, v, level) in enumerate(((-4.5, -3, 0), (-4.5, -3, 1), (-1.5, -3, 0), (3, -3, 0), (3, -3, 1),
                                       (3, -3, 2), (-3, 4.5, 0), (-3, 4.5, 1), (4.5, 4.5, 0))):
        colour = ("RD_lm_red", "RD_lm_blue", "RD_lm_green", "RD_lm_yellow")[(i * 7) % 4]
        b = box(u, v, 2.4, 6.0, 2.6 * level - 0.1 * (level == 0), 2.6 * level + 2.55)
        parts.setdefault(colour, []).append(b)
        solids += hull_of([(b[0], -0.3 if level == 0 else b[1], b[2], b[3], b[4], b[5])])
    return parts, solids, (-6.5, 6.5, -6.5, 8.0)


def crane():
    legs = [box(u, v, 0.7, 0.7, -0.3, 15.0) for u in (-4, 4) for v in (-3, 3)]
    beams = [box(u, 4.0, 0.7, 22.0, 15.0, 16.0) for u in (-4, 4)]
    top = [box(0, v, 8.7, 0.8, 15.0, 15.9) for v in (-6.5, 3, 14.5)]
    return ({"RD_lm_yellow": legs + beams + top, "RD_lm_metal": [box(0, 9, 2.6, 2.2, 13.6, 15.0),
             box(0, 9, 0.08, 0.08, 6.0, 13.6), box(0, 9, 2.4, 6.0, 3.4, 6.0)]}, hull_of(legs), (-5, 5, -4, 4))


def boat():
    hull = [box(0, 0, 2.6, 6.0, -0.5, 0.55), box(0, 3.5, 1.9, 1.0, -0.4, 0.55), box(0, 4.3, 1.0, 0.6, -0.3, 0.55)]
    cabin = [box(0, -1.2, 1.8, 2.0, 0.55, 2.0)]
    return ({"RD_lm_hull": hull, "RD_lm_blue": cabin, "RD_lm_metal": [box(0, 0.6, 0.1, 0.1, 0.55, 3.4)]},
            hull_of(hull + cabin), (-1.4, 1.4, -3, 4.6))


def dock(length=22.0):
    deck = [box(0, v + 1.0, 3.0, 2.0, -0.2, 0.0) for v in np.arange(-2.0, length, 2.0)]
    posts = [box(u, v, 0.25, 0.25, -3.0, 0.5) for u in (-1.5, 1.5) for v in np.arange(3.0, length, 5.0)]
    return {"RD_wood": deck, "RD_lm_log": posts}, hull_of(deck), (-1.6, 1.6, -2, length)


def quarry_plant():
    tracks = [box(u, 0, 0.7, 4.4, -0.2, 0.8) for u in (-1.3, 1.3)]
    body = [box(0, -0.4, 2.6, 2.8, 0.8, 2.3)]
    arm = [box(0.5, 1.9, 0.5, 2.6, 2.0, 2.5), box(0.5, 3.4, 0.5, 0.5, 0.7, 2.5), box(0.5, 3.7, 1.4, 1.1, 0.1, 0.8)]
    belt = [box(7.0, v, 1.2, 1.6, 0.4 + k * 0.45, 0.65 + k * 0.45) for k, v in enumerate(np.arange(-6, 6, 1.5))]
    stands = [box(7.0, v, 0.2, 0.2, -0.3, 0.4 + k * 0.45) for k, v in enumerate(np.arange(-6, 6, 1.5))]
    hopper = [box(7.0, -7.6, 2.8, 2.4, 1.0, 2.8), box(7.0, -7.6, 1.0, 1.0, -0.3, 1.0)]
    return ({"RD_lm_metal": tracks + stands, "RD_lm_yellow": body + arm, "RD_trim": belt, "RD_lm_red": hopper},
            hull_of(tracks + body + hopper), (-3, 9, -9, 7))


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


def lumber_yard():
    tris, solids = [], []
    for u in (-6.0, 0.0):
        for k, row in enumerate((4, 3, 2)):
            for i in range(row):
                tris += log(u, -4 + (i - (row - 1) / 2) * 0.8, 0.38 + k * 0.68, 5.0, 0.4)
        solids.append((u - 2.5, u + 2.5, -5.6, -2.4, -0.3, 1.9))
    posts = [box(u, v, 0.3, 0.3, -0.3, 3.0) for u in (-8, 0) for v in (2, 7)]
    roof = [box(-4, 4.5, 9.0, 6.0, 3.0, 3.25)]
    return ({"RD_wood": posts + [box(-4, 4.5, 2.5, 1.2, 0.0, 0.9)], "RD_roof_rust": roof},
            solids + hull_of(posts), (-9, 4, -7, 8)), {"RD_lm_log": tris}


def outpost():
    tris, bags, solids = [], [], []
    for u, v in ((-6, -5), (0, -5), (6, -5)):
        a, b, c, d = ((u - 2, 0, v - 2.5), (u + 2, 0, v - 2.5), (u + 2, 0, v + 2.5), (u - 2, 0, v + 2.5))
        e, f = (u, 2.3, v - 2.5), (u, 2.3, v + 2.5)
        tris += [tuple(np.array(p, float) for p in t) for t in ((a, e, f), (a, f, d), (b, c, f), (b, f, e), (a, b, e))]
        solids.append((u - 1.6, u + 1.6, v - 2.5, v + 2.0, -0.3, 1.8))
    for u in np.arange(-10, 10.1, 1.6):
        for v in (-10.0, 9.0):
            if not (v > 0 and abs(u) < 2.5):    # the way in
                bags.append(box(u, v, 1.5, 0.7, -0.3, 1.0))
    bags += [box(u, v, 0.7, 1.5, -0.3, 1.0) for u in (-10.8, 10.8) for v in np.arange(-9, 8.1, 1.6)]
    legs = [box(u, v, 0.25, 0.25, -0.3, 5.0) for u in (6, 9) for v in (4, 7)]
    deck = [box(7.5, 5.5, 3.6, 3.6, 5.0, 5.2), box(7.5, 5.5, 3.8, 3.8, 6.9, 7.1)]
    rail = [box(7.5, v, 3.6, 0.1, 5.2, 6.0) for v in (3.75, 7.25)] + [box(u, 5.5, 0.1, 3.6, 5.2, 6.0) for u in (5.75, 9.25)]
    roofposts = [box(u, v, 0.12, 0.12, 6.0, 6.9) for u in (5.8, 9.2) for v in (3.8, 7.2)]
    return ({"RD_lm_sand": bags, "RD_wood": legs + deck + rail + roofposts},
            solids + hull_of(bags + legs), (-11.5, 11.5, -11, 10)), {"RD_lm_canvas": tris}


def comm_tower():
    legs, braces = [], []
    for k in range(10):
        half = 2.4 - k * 0.19
        y = k * 3.0
        legs += [box(u * half, v * half, 0.22, 0.22, y - 0.3 * (k == 0), y + 3.0) for u in (-1, 1) for v in (-1, 1)]
        braces += [box(0, v * half, 2 * half, 0.1, y + 2.9, y + 3.0) for v in (-1, 1)]
        braces += [box(u * half, 0, 0.1, 2 * half, y + 2.9, y + 3.0) for u in (-1, 1)]
    top = [box(0, 0, 0.12, 0.12, 30.0, 35.0), box(0.9, 0, 0.2, 1.4, 27.0, 28.4), box(-0.9, 0, 0.2, 1.4, 27.0, 28.4)]
    hut = [box(5.0, 0, 3.0, 3.0, -0.3, 2.6)]
    return ({"RD_lm_metal": legs + braces, "RD_lm_red": top, "RD_concrete": hut}, hull_of(legs[:4] + hut),
            (-3, 7, -3, 3))


def pier(length=140.0, half=12.0):
    """A concrete container pier: deck, quay block to the seabed, crane rails, bollards, lamps."""
    deck = [(-half, -0.6, -2.0, half, 0.0, length)]
    block = [(-half + 0.3, -7.0, -2.0, half - 0.3, -0.6, length - 0.3)]
    rails = [(u - 0.15, 0.0, 0.0, u + 0.15, 0.08, length - 1.0) for u in (-9.0, 9.0)]
    posts = [box(u, v, 0.45, 0.45, 0.0, 0.55) for u in (-half + 0.5, half - 0.5) for v in np.arange(6.0, length, 15.0)]
    lamps = [box(-half + 1.0, v, 0.25, 0.25, 0.0, 9.0) for v in np.arange(20.0, length, 40.0)]
    heads = [box(-half + 1.6, v, 1.4, 0.6, 9.0, 9.3) for v in np.arange(20.0, length, 40.0)]
    return ({"RD_concrete": deck + block, "RD_lm_metal": rails + posts + lamps, "RD_lm_yellow": heads},
            hull_of(deck + lamps), (-half, half, -2.0, length))


def sts_crane():
    """A ship-to-shore gantry crane on the pier's rails, its boom out over the ship (+u)."""
    legs = [box(u, v, 1.0, 1.0, 0.0, 30.0) for u in (-9.0, 9.0) for v in (-6.0, 6.0)]
    sills = [box(u, 0.0, 1.2, 13.0, 0.0, 1.2) for u in (-9.0, 9.0)]
    ties = [box(0.0, v, 19.0, 0.8, 20.0, 21.0) for v in (-6.0, 6.0)]
    boom = [box(13.0, v, 66.0, 0.9, 30.0, 31.6) for v in (-2.5, 2.5)]
    house = [box(-15.0, 0.0, 7.0, 7.0, 31.6, 35.0), box(28.0, 0.0, 3.0, 3.2, 27.0, 30.0)]
    cable = [box(28.0, 0.0, 0.08, 0.08, 14.0, 27.0), box(28.0, 0.0, 2.6, 6.0, 12.5, 14.0)]
    return ({"RD_lm_blue": legs + sills + ties + boom, "RD_lm_metal": house + cable}, hull_of(legs), (-10, 10, -7, 7))


def ship(seed=4):
    """A container ship, bow toward +v, its keel 5 m under the water line (instance at sea level)."""
    rng = np.random.default_rng(seed)
    hull = [(-8.0, -5.0, -36.0, 8.0, 4.0, 36.0), (-6.0, -4.5, 36.0, 6.0, 4.0, 40.0), (-3.5, -3.5, 40.0, 3.5, 4.0, 43.0),
            (-7.0, -4.5, -39.0, 7.0, 4.0, -36.0)]
    line = [(-8.06, -1.0, -36.0, 8.06, 0.4, 36.0)]
    house = [(-7.0, 4.0, -37.0, 7.0, 15.0, -29.0), (-9.5, 14.0, -34.0, 9.5, 14.6, -32.0)]
    funnel = [(-1.8, 15.0, -37.0, 1.8, 19.5, -34.0)]
    boxes = {"RD_lm_red": [], "RD_lm_blue": [], "RD_lm_green": [], "RD_lm_yellow": []}
    for v in np.arange(-24.0, 33.0, 6.4):
        for u in (-5.4, -2.7, 0.0, 2.7, 5.4):
            for level in range(rng.integers(1, 4)):
                boxes[rng.choice(list(boxes))].append(box(u, v, 2.5, 6.1, 4.0 + 2.6 * level, 6.55 + 2.6 * level))
    return ({"RD_lm_hullship": hull, "RD_lm_red": line + funnel + boxes.pop("RD_lm_red"), "RD_lm_hull": house, **boxes},
            hull_of([hull[0], (-6.0, -4.5, 36.0, 6.0, 4.0, 43.0), house[0]]), (-8, 8, -39, 43))


def warehouse():
    """A long shed with a wide door in front (+v); walls and roof only, so it can be walked into."""
    w, d, h = 18.0, 9.0, 8.0
    walls = [(-w, 0.0, -d, w, h, -d + 0.4), (-w, 0.0, -d, -w + 0.4, h, d), (w - 0.4, 0.0, -d, w, h, d),
             (-w, 0.0, d - 0.4, -4.0, h, d), (4.0, 0.0, d - 0.4, w, h, d), (-4.0, 5.5, d - 0.4, 4.0, h, d)]
    roof = [(-w - 0.4, h, -d - 0.4, w + 0.4, h + 0.5, d + 0.4)]
    floor = [(-w, -0.3, -d, w, 0.06, d)]
    solids = [(b[0], b[3], b[2], b[5], -0.3, b[4]) for b in walls]
    return {"RD_lm_metal": walls, "RD_roof_rust": roof, "RD_concrete": floor}, solids, (-w, w, -d, d + 6)


def hangar():
    """An aircraft hangar open at the front (+v)."""
    w, d, h = 15.0, 13.0, 10.0
    walls = [(-w, 0.0, -d, w, h, -d + 0.4), (-w, 0.0, -d, -w + 0.4, h, d), (w - 0.4, 0.0, -d, w, h, d),
             (-w, h - 1.6, d - 0.4, w, h, d)]
    roof = [(-w - 0.5, h, -d - 0.5, w + 0.5, h + 0.6, d + 0.5), (-w * 0.6, h + 0.6, -d - 0.3, w * 0.6, h + 1.6, d + 0.3)]
    floor = [(-w, -0.3, -d, w, 0.06, d)]
    solids = [(b[0], b[3], b[2], b[5], -0.3, b[4]) for b in walls[:3]]
    return {"RD_lm_hangar": walls, "RD_roof_rust": roof, "RD_concrete": floor}, solids, (-w, w, -d, d)


def control_tower():
    shaft = [(-2.5, 0.0, -2.5, 2.5, 16.0, 2.5)]
    balcony = [(-4.0, 15.8, -4.0, 4.0, 16.1, 4.0)]
    cab = [(-3.5, 16.1, -3.5, 3.5, 19.5, 3.5)]
    roof = [(-4.0, 19.5, -4.0, 4.0, 20.0, 4.0), (-0.1, 20.0, -0.1, 0.1, 24.0, 0.1)]
    return {"RD_concrete": shaft + balcony, "Glass": cab, "RD_lm_metal": roof}, hull_of(shaft), (-5, 5, -5, 5)


def airliner(burnt=False):
    """A twin-engined airliner, nose toward +v; burnt: broken in three on the ground."""
    if burnt:
        front = [box(0, 6, 3.6, 13, 0.4, 4.0), box(0, 13.5, 2.6, 2.5, 0.7, 3.6)]
        rear = [box(3.5, -12, 3.4, 10, 0.3, 3.7), box(3.5, -16, 0.35, 4, 3.7, 9.0)]
        wing = [box(-11, 2, 14, 4.5, 0.0, 0.5), box(9, -1, 1.6, 3.6, 0.0, 1.4)]
        return {"RD_lm_burnt": front + rear + wing}, hull_of(front[:1] + rear[:1]), (-18, 12, -20, 16)
    hull = [box(0, 0, 3.6, 26, 1.6, 5.2), box(0, 14, 2.8, 2.5, 1.9, 4.9), box(0, 15.7, 1.8, 1.2, 2.3, 4.4),
            box(0, -14.5, 2.6, 3, 2.3, 5.0), box(0, -16.7, 1.4, 1.6, 3.4, 4.8)]
    stripe = [box(u, 0, 0.06, 26, 3.6, 3.95) for u in (-1.83, 1.83)]
    wings = [box(0, 1, 30, 4.5, 2.5, 2.9), box(0, -15.8, 10, 2.4, 4.6, 4.9)]
    fin = [box(0, -15.6, 0.35, 4, 5.0, 10.5)]
    engines = [box(u, 2.6, 1.6, 3.5, 1.2, 2.6) for u in (-6.0, 6.0)]
    gear = [box(0, 11, 0.3, 0.3, 0, 1.7), box(-2.5, 0, 0.4, 0.6, 0, 1.7), box(2.5, 0, 0.4, 0.6, 0, 1.7)]
    return ({"RD_lm_hull": hull + wings, "RD_lm_red": stripe + fin, "RD_lm_metal": engines + gear},
            hull_of(hull[:1] + engines), (-15, 15, -18, 17))


def light_plane():
    hull = [box(0, 0, 1.3, 7.0, 0.6, 2.0), box(0, -4.0, 0.7, 2.0, 1.0, 1.8)]
    glass = [box(0, 1.2, 1.2, 1.5, 2.0, 2.5)]
    wing = [box(0, 0.9, 11.0, 1.6, 2.5, 2.65), box(0, -4.6, 3.4, 0.9, 1.6, 1.75)]
    fin = [box(0, -4.6, 0.15, 1.1, 1.75, 3.2)]
    gear = [box(0, 3.0, 0.15, 0.15, 0.0, 0.6), box(-1.0, 0.4, 0.15, 0.15, 0.0, 0.6), box(1.0, 0.4, 0.15, 0.15, 0.0, 0.6)]
    return ({"RD_lm_hull": hull + wing, "Glass": glass, "RD_lm_blue": fin, "RD_lm_metal": gear},
            hull_of(hull[:1]), (-6, 6, -5.5, 4))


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
        self.heights = np.fromfile(HEIGHTS, "<f4").reshape(GRID, GRID).copy()
        self.ground = sampler(self.heights)
        self.roads = road_mask()
        self.taken = list(reserved_quads())
        self.built = np.array([(float(r[2]), float(r[4])) for r in self.rows[1:] if r[0] in "BC"])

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
        """Removes small things and their colliders standing on `quad`."""
        xz = np.array([(float(r[2]), float(r[4])) for r in self.rows[1:]])
        gone = inside(quad, xz[:, 0], xz[:, 1]) & np.array([r[0] in kinds and not r[1].startswith("Lm_") for r in self.rows[1:]])
        self.rows = [self.rows[0]] + [r for r, g in zip(self.rows[1:], gone) if not g]
        at = np.array([(float(s[0]), float(s[1])) for s in self.solids])
        dead = inside(quad, at[:, 0], at[:, 1])
        self.solids = [s for s, g in zip(self.solids, dead) if not g]

    def plot(self, place, rect, reach=320.0, high=False, by_road=False):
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
                if g.min() < 0.8 or g.max() - g.min() > 1.3 or self.road(wx, wz).any():
                    continue
                quad = corners(x, z, yaw, rect)
                if any(overlap(quad, q) for q in self.taken):
                    continue
                ring = np.arange(24) * np.pi / 12
                if by_road and not self.road(x + np.cos(ring) * (max(rect) + 14), z + np.sin(ring) * (max(rect) + 14)).any():
                    continue
                self.taken.append(quad)
                self.clear(quad)
                return x, float(g.max()) - 0.15, z, yaw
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
    standing_before = {id(r) for r in island.rows}
    at = lambda pixel: np.asarray(concept.world(pixel), float)

    yards = {"Lm_containers": containers(), "Lm_crane": crane(), "Lm_boat": boat(), "Lm_dock": dock(),
             "Lm_quarry": quarry_plant(), "Lm_tower": comm_tower()}
    for name, (parts, _, _) in yards.items():
        island.mesh(name, parts)
    for name, (made, tris) in (("Lm_lumber", lumber_yard()), ("Lm_outpost", outpost())):
        yards[name] = made
        island.mesh(name, made[0], tris)

    def place(name, pixel, cat="B", **how):
        _, solids, rect = yards[name]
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
        island.put("B", "Lm_dock", x, y, z, yaw, yards["Lm_dock"][1])
        for u, v in ((-3.4, 16.0), (3.4, 10.0)):
            bx, bz = to_world(x, z, yaw, u, v)
            if island.ground(bx, bz) < -0.3:
                island.put("P", "Lm_boat", bx, 0.0, bz, yaw, yards["Lm_boat"][1])

    # --- the container port: a pier into the harbour, two gantry cranes, a ship alongside -------
    for name, made in (("Lm_pier", pier()), ("Lm_sts", sts_crane()), ("Lm_ship", ship()), ("Lm_warehouse", warehouse()),
                       ("Lm_hangar", hangar()), ("Lm_atc", control_tower()), ("Lm_plane", airliner()),
                       ("Lm_plane_wreck", airliner(True)), ("Lm_plane_small", light_plane())):
        yards[name] = made
        island.mesh(name, made[0])
    hull = [(u, v) for u in (14.0, 21.0, 28.0) for v in np.arange(30.0, 124.0, 12.0)]
    for pixel in ((110, 585), (105, 570), (112, 600), (150, 655)):    # beside the port town first
        try:
            px, py, pz, pyaw = island.shore(at(pixel), 140.0, half=12.0, wet=hull)
            break
        except SystemExit:
            continue
    else:
        raise SystemExit("no room in the harbour for the pier")
    island.put("B", "Lm_pier", px, py, pz, pyaw, yards["Lm_pier"][1])
    on_pier = lambda u, v: to_world(px, pz, pyaw, u, v)
    for v in (55.0, 95.0):
        cx, cz = on_pier(0.0, v)
        island.put("B", "Lm_sts", cx, py, cz, pyaw, yards["Lm_sts"][1])
    for v in (25.0, 122.0):
        cx, cz = on_pier(-4.0, v)
        island.put("B", "Lm_containers", cx, py, cz, pyaw, yards["Lm_containers"][1])
    sx, sz = on_pier(21.0, 77.0)
    island.put("B", "Lm_ship", sx, 0.0, sz, pyaw, yards["Lm_ship"][1])
    island.taken.append(corners(sx, sz, pyaw, (-9, 9, -40, 44)))
    tx, tz = on_pier(18.0, 140.0)
    if island.ground(tx, tz) < -1.0:
        island.put("P", "Lm_boat", tx, 0.0, tz, pyaw + 0.4, yards["Lm_boat"][1])
    for pixel in ((185, 585), (140, 560), (200, 545)):
        place("Lm_warehouse", pixel, by_road=True)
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
        island.clear(corners(x, z, yaw, yards[name][2]))    # first, or it takes the new colliders too
        island.put(cat, name, x, float(island.ground(x, z)) + 0.05, z, yaw, yards[name][1])

    for k, s in enumerate((length - 380.0, length - 330.0, length - 280.0)):
        airport("Lm_hangar", s, 135.0, north)
    airport("Lm_atc", length - 205.0, 200.0, north)
    airport("Lm_plane", length - 110.0, 150.0, along + 0.4)
    airport("Lm_plane", length - 60.0, 140.0, along - 2.6)
    airport("Lm_plane_small", length - 330.0, 104.0, north)
    airport("Lm_plane_small", length - 280.0, 108.0, north + 0.3)
    airport("Lm_plane_wreck", 90.0, 45.0, along + 0.7)
    rows_before = len(island.rows)
    draw, solid, route = block(2, 16.0, 8.0, door=(-1.5, 1.5), door_top=2.6)
    weathered(island.kit, "RD_lm_terminal", COLOURS["RD_lm_terminal"], "RD_plaster_cream")
    add_to_kit(island.kit, "Lm_terminal", draw, "RD_lm_terminal")
    yards["Lm_terminal"] = (None, solid, (-16, 16, -8, 8))
    airport("Lm_terminal", length - 100.0, 200.0, north)
    tx, ty, tz, tyaw = (float(v) for v in island.rows[rows_before][2:6])
    terminal_route = ["Lm_terminal", f"{tx:.3f}", f"{tz:.3f}", f"{tyaw:.4f}"] + [f"{c:.3f}" for p in route for c in p]
    terminal_room = [f"{tx:.2f}", f"{tz:.2f}", "7.70"]
    for _ in range(14):    # wreckage of the crash and luggage carts on the apron
        x, z = a + d * (90.0 + rng.uniform(-30, 40)) + n * (45.0 + rng.uniform(-20, 20))
        island.put("D", str(rng.choice(["Deb_mix", "Deb_wood", "Deb_tires"])), x, float(island.ground(x, z)), z, rng.uniform(0, 6.3))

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
    write_csv(ROUTES, routes + [terminal_route] + [w for w, _ in resort_walks])
    write_csv(INTERIORS, read_csv(INTERIORS) + [terminal_room] + [r for _, r in resort_walks])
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
