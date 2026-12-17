#!/usr/bin/env python3
"""The island's services: one hospital, three clinics, two police stations, a fire station and
fuel stations, built with the block generator of `add_blocks.py` and set on a flat road-side
plot near each place of the concept map.

    python tools/add_services.py

Run after add_blocks.py and before make_trees.py and map_windows.py. Whatever stood on a plot
(houses with their rooms, cars, props, trees, colliders) is taken away.
"""
import cv2
import numpy as np

import concept
from add_blocks import GROUND, HALF, WALL, add_to_kit, block, save_instances, weathered
from fix_buildings import (INSTANCES, INTERIORS, KIT, ROUTES, SOLIDS, TERRAIN, read_csv, solid_row, to_local,
                           to_world, write_csv)
from glb_edit import Glb, compact
from grow_island import CELL, GRID, SPAWN, corners, kit_bounds, overlap, sampler
from rework_map import PLACES, reserved_quads

ROADS = TERRAIN.parent / "models" / "map" / "map_roads.glb"
COLOURS = {"RD_svc_white": (0.42, 0.42, 0.38), "RD_svc_red": (0.33, 0.015, 0.012),
           "RD_svc_blue": (0.015, 0.05, 0.22), "RD_svc_green": (0.01, 0.17, 0.05),
           "RD_svc_yellow": (0.55, 0.33, 0.01)}


def cross(hz, y):
    z = hz + 0.01
    return [(-0.18, y, z, 0.18, y + 1.0, z + 0.06), (-0.5, y + 0.32, z, 0.5, y + 0.68, z + 0.06)]


def apron(half, v0, v1):
    return (-half, -0.3, v0, half, 0.03, v1)


def canopy(half, v0, v1, height):
    """A flat roof on four posts: (roof box, post boxes)."""
    posts = [(u, 0.0, v, u + 0.25, height, v + 0.25) for u in (-half + 0.2, half - 0.45) for v in (v0 + 0.2, v1 - 0.45)]
    return (-half, height, v0, half, height + 0.3, v1), posts


def post_solids(boxes):
    return [(b[0], b[3], b[2], b[5], -0.3, b[4]) for b in boxes]


def service(kind):
    """(boxes by slot, materials of the extra slots, wall material, colliders, route, plot, room)."""
    mats, room_at = {}, 0.0
    if kind == "Svc_hospital":
        draw, solid, route = block(3, 8.0, 5.0, door=(-1.2, 1.2), door_top=2.5)
        wall, plot = "RD_svc_white", (-8.5, 8.5, -5.5, 15.0)
        roof, posts = canopy(3.0, 5.0, 8.5, 3.0)    # the ambulance bay
        draw["sign"] = cross(5.0, 6.9)
        draw["road"], draw["band"] = [apron(8.0, 5.0, 14.5)], [roof]
        draw["post"] = posts
        mats = {"sign": "RD_svc_red", "road": "RD_foundation", "band": "RD_svc_red", "post": "RD_trim"}
        solid += post_solids(posts)
        half = (8.0, 5.0)
    elif kind in ("Svc_clinic", "Svc_police"):
        floors = 1 if kind == "Svc_clinic" else 2
        draw, solid, route = block(floors, 5.0, 4.0)
        clinic = kind == "Svc_clinic"
        wall = "RD_svc_white" if clinic else "RD_plaster_cream"
        plot = (-5.5, 5.5, -4.5, 8.0)
        draw["sign"] = cross(4.0, 2.45) if clinic else [(-4.95, 2.45, 4.01, 4.95, 2.9, 4.07), (-1.0, 2.95, 4.01, 1.0, 3.4, 4.09)]
        draw["road"] = [apron(5.0, 4.0, 7.5)]
        mats = {"sign": "RD_svc_green" if clinic else "RD_svc_blue", "road": "RD_foundation"}
        half = (5.0, 4.0)
    elif kind == "Svc_fire":
        draw, solid, route = block(1, 7.0, 5.0, door=(-2.6, 2.6), door_top=2.8)
        wall, plot = "RD_svc_red", (-7.5, 7.5, -5.5, 13.0)
        draw["sign"] = [(-3.0, 2.85, 5.01, 3.0, 3.4, 5.09)] + [(u, 0.0, 5.0, u + 0.2, 2.8, 5.35) for u in (-2.8, 2.6)]
        draw["road"] = [apron(7.0, 5.0, 12.5)]
        draw["tower"] = [(4.6, 3.0, -4.6, 6.8, 9.0, -2.4)]    # the hose tower
        mats = {"sign": "RD_svc_yellow", "road": "RD_foundation", "tower": "RD_svc_red"}
        half = (7.0, 5.0)
    else:    # fuel: a kiosk at the back, two pumps under a canopy
        draw, solid, route = block(1, 3.0, 2.5)
        back = -4.0
        draw = {k: [(b[0], b[1], b[2] + back, b[3], b[4], b[5] + back) for b in v] for k, v in draw.items()}
        solid = [(u0, u1, v0 + back, v1 + back, y0, y1) for u0, u1, v0, v1, y0, y1 in solid]
        route = [(u, v + back, y) for u, v, y in route[:2]] + [(-1.6, route[2][1] + back, route[2][2])]
        wall, plot, room_at = "RD_plaster_cream", (-6.0, 6.0, -7.0, 7.5), back
        roof, posts = canopy(5.0, 0.5, 6.5, 4.0)
        pumps = [(u - 0.3, 0.0, 3.1, u + 0.3, 1.6, 3.9) for u in (-1.8, 1.8)]
        draw["band"], draw["post"], draw["pump"] = [roof], posts, pumps
        draw["road"] = [apron(5.8, -1.4, 7.3)]
        mats = {"band": "RD_svc_yellow", "post": "RD_trim", "pump": "RD_svc_red", "road": "RD_foundation"}
        solid += post_solids(posts) + post_solids(pumps)
        half = (3.0, 2.5)
    return draw, mats, wall, solid, route, plot, (room_at, min(half) - WALL)


def wanted():
    at = lambda name: concept.world(PLACES[name][0])
    return ([("Svc_hospital", concept.world((430, 505))), ("Svc_police", concept.world((478, 540))),
             ("Svc_fire", concept.world((1000, 690))), ("Svc_police", concept.world((955, 722)))]
            + [("Svc_clinic", at(n)) for n in ("Clinic North", "Clinic East", "Clinic South")]
            + [("Svc_fuel", at(n)) for n in ("Fuel North East", "Fuel North West", "Fuel Central", "Fuel South",
                                             "Fuel South East")]
            + [("Svc_fuel", concept.world((290, 575))),     # the port road
               ("Svc_fuel", concept.world((385, 425)))])    # City A's outskirts


def road_mask():
    """1 m raster of everything in map_roads.glb (roads, runway, jetties, prison wall)."""
    glb = Glb(ROADS)
    mask = np.zeros((int(GRID * CELL) + 1,) * 2, np.uint8)
    for mesh in glb.doc["meshes"]:
        for prim in mesh["primitives"]:
            attrs, tris = glb.primitive_arrays(prim)
            p = attrs["POSITION"][:, (0, 2)] + SPAWN
            for tri in tris:
                cv2.fillConvexPoly(mask, np.round(p[tri] * 4).astype(np.int32), 1, 8, 2)
    assert mask.sum() > 10000, "roads not read"
    return mask


def inside(quad, x, z):
    edges = np.roll(quad, -1, 0) - quad
    side = np.array([e[0] * (z - q[1]) - e[1] * (x - q[0]) for q, e in zip(quad, edges)])
    return (side >= 0).all(0) | (side <= 0).all(0)


def main():
    kit = Glb(KIT)
    made = {}
    for kind in ("Svc_hospital", "Svc_clinic", "Svc_police", "Svc_fire", "Svc_fuel"):
        draw, mats, wall, solid, route, plot, room = service(kind)
        for name in [wall, *mats.values()]:
            if name in COLOURS:    # signs and canopies are painted metal, walls rendered and grimy
                weathered(kit, name, COLOURS[name], "RD_plaster_cream" if name in ("RD_svc_white", "RD_svc_red") else "RD_roof_rust")
        add_to_kit(kit, kind, draw, wall, mats)
        made[kind] = (solid, route, plot, room)
    rows = read_csv(INSTANCES)
    if any(r[1].startswith("Svc_") for r in rows[1:]):
        compact(kit)
        kit.save(KIT)
        print("services already placed; meshes rebuilt")
        return

    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    ground = sampler(heights)
    mask = road_mask()
    bounds = kit_bounds()
    bounds.update({n: (-HALF, HALF, -HALF, HALF) for n in ("Block3_A", "Block5_A")})
    homes = [(r[1], float(r[2]), float(r[4]), float(r[5])) for r in rows[1:] if r[0] == "B" and r[1] in bounds]
    home_at = np.array([(h[1], h[2]) for h in homes])
    home_quads = [corners(x, z, yaw, bounds[n]) for n, x, z, yaw in homes]
    taken, placed = list(reserved_quads()), []

    def road_at(x, z):
        return mask[np.clip(np.round(z + SPAWN[1]).astype(int), 0, len(mask) - 1),
                    np.clip(np.round(x + SPAWN[0]).astype(int), 0, len(mask) - 1)]

    for kind, place in wanted():
        u0, u1, v0, v1 = made[kind][2]
        gu, gv = (a.ravel() for a in np.meshgrid(np.arange(u0, u1 + 0.1, 0.8), np.arange(v0, v1 + 0.1, 0.8)))
        # road points round the mark; the plot's front (+v) is turned to each of them
        rows_, cols = np.nonzero(mask[::6, ::6])
        dots = np.stack([cols * 6 - SPAWN[0], rows_ * 6 - SPAWN[1]], 1)
        dots = dots[np.linalg.norm(dots - place, axis=1) < 260]
        tries = []
        for px, pz in dots:
            for yaw in np.arange(32) * np.pi / 16:
                for gap in (2.0, 5.0):
                    x, z = to_world(px, pz, yaw, 0.0, -(v1 + gap))
                    tries.append((np.hypot(x - place[0], z - place[1]), x, z, yaw))
        for score, x, z, yaw in sorted(tries):
            wx, wz = to_world(x, z, yaw, gu, gv)
            if road_at(wx, wz).any():
                continue
            # the road runs along the whole front, so the plot faces it
            fu, fv = np.meshgrid(np.linspace(u0, u1, 5), np.arange(v1, v1 + 11.0, 1.0))
            if not road_at(*to_world(x, z, yaw, fu, fv)).any(0).all():
                continue
            g = ground(wx, wz)
            if g.min() < 0.8 or g.max() - g.min() > 0.9:
                continue
            y = float(g.max())
            door = ground(*to_world(x, z, yaw, np.array([0.0, 0.0]), np.array([made[kind][1][0][1], made[kind][1][0][1] - 1])))
            if y - float(door.min()) > 0.28:
                continue
            quad = corners(x, z, yaw, (u0, u1, v0, v1))
            if any(overlap(quad, q) for q in taken):
                continue
            lost = [k for k in np.nonzero(np.linalg.norm(home_at - (x, z), axis=1) < 30)[0]
                    if overlap(quad, home_quads[k])]
            if any(homes[k][0].startswith("Block") for k in lost):
                continue
            break
        else:
            raise SystemExit(f"no plot for {kind} near {np.round(place)}")
        taken.append(quad)
        placed.append((kind, x, y, z, yaw, quad, [home_quads[k] for k in lost]))

    # clear the plots
    solids, rooms, routes = read_csv(SOLIDS), read_csv(INTERIORS), read_csv(ROUTES)
    numbers = np.array(solids[1:], float)
    quads = [q for p in placed for q in [p[5], *p[6]]]

    def gone(xz):
        xz = np.asarray(xz, float)
        return np.logical_or.reduce([inside(q, xz[:, 0], xz[:, 1]) for q in quads])

    dead_rows = gone([(r[2], r[4]) for r in rows[1:]])
    dead_solids = gone(numbers[:, :2])
    rows = [rows[0]] + [r for r, d in zip(rows[1:], dead_rows) if not d]
    rooms = [rooms[0]] + [r for r, d in zip(rooms[1:], gone([r[:2] for r in rooms[1:]])) if not d]
    routes = [routes[0]] + [r for r, d in zip(routes[1:], gone([r[1:3] for r in routes[1:]])) if not d]
    solids = [solids[0]] + [r for r, d in zip(solids[1:], dead_solids) if not d]

    car = next(r for r in rows[1:] if r[0] == "C" and r[1] == "Car_A")
    car_boxes = numbers[np.hypot(numbers[:, 0] - float(car[2]), numbers[:, 1] - float(car[4])) < 0.6]
    assert len(car_boxes), "no collider on the template car"
    for kind, x, y, z, yaw, quad, _ in placed:
        solid, route, plot, (room_v, half) = made[kind]
        rows.append(["B", kind, f"{x:.3f}", f"{y:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + ["1.000"] * 3)
        solids += [solid_row((x, y, z, yaw), *b) for b in solid]
        rx, rz = to_world(x, z, yaw, 0.0, room_v)
        rooms.append([f"{rx:.2f}", f"{rz:.2f}", f"{half:.2f}"])
        routes.append([kind, f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{c:.3f}" for p in route for c in p])
        # parked cars: the hospital's lot and the police yard
        for u, v in {"Svc_hospital": ((-5.6, 10.5), (5.6, 12.0), (5.6, 6.8)), "Svc_police": ((-3.2, 6.0),)}.get(kind, ()):
            px, pz = to_world(x, z, yaw, u, v)
            py = float(ground(px, pz))
            rows.append(["C", "Car_A", f"{px:.3f}", f"{py:.3f}", f"{pz:.3f}", f"{yaw:.4f}"] + car[6:9])
            for b in car_boxes:
                turn = b[4] + float(car[5]) - yaw
                solids.append([f"{px:.3f}", f"{pz:.3f}", f"{b[2]:.3f}", f"{b[3]:.3f}", f"{turn:.4f}",
                               f"{py + b[5] - float(car[3]):.3f}", f"{b[6]:.3f}"])

    save_instances(rows)
    write_csv(SOLIDS, solids)
    write_csv(INTERIORS, rooms)
    write_csv(ROUTES, routes)
    compact(kit)
    kit.save(KIT)
    names = [r[1] for r in rows[1:]]
    count = {k: names.count(k) for k in made}
    assert count == {"Svc_hospital": 1, "Svc_clinic": 3, "Svc_police": 2, "Svc_fire": 1, "Svc_fuel": 7}, count
    for kind, place in zip((w[0] for w in wanted()), (w[1] for w in wanted())):
        off = min(np.hypot(p[1] - place[0], p[3] - place[1]) for p in placed if p[0] == kind)
        print(f"{kind} {off:.0f} m from its mark")
    print(f"cleared {int(dead_rows.sum())} instances, {sum(len(p[6]) for p in placed)} houses; {count}")


if __name__ == "__main__":
    main()
