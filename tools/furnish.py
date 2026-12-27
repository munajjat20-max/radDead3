"""Furnishes the buildings and the prison yard with what the makers in `tools/interiors/` build.

    python tools/furnish.py

Run after bus_stops.py and before world_variants.py (`build_map.py` does). Every `Area` becomes a kit
node; one with a `host` goes into each building of that kind, the others stand on the prison's ground.
The walks of `building_routes.csv` are laid anew round the furniture and through every room, so
`cargo test -p zs_core --test buildings` really enters them all. The furniture's boxes also go to
`tools/map_export/interior_furniture.json`, in the format of the old `furniture_colliders.json`.
"""
import json

import numpy as np
from scipy import ndimage

import concept
from add_blocks import save_instances
from add_landmarks import Island
from fix_buildings import HEIGHT, INTERIORS, KIT, RADIUS, ROUTES, SOLIDS, STEP, read_csv, solid_row, to_world, write_csv
from glb_edit import compact
from interiors import civic, compound, houses, prison
from rework_map import PRISON

BOXES = SOLIDS.parents[4] / "tools" / "map_export" / "interior_furniture.json"
CELL = 0.1


class Floor:
    """Where a body fits on one storey, and the ways across it."""

    def __init__(self, solid, floor, box):
        self.u0, self.u1, self.v0, self.v1 = box
        self.blocked = np.zeros((int((self.u1 - self.u0) / CELL) + 1, int((self.v1 - self.v0) / CELL) + 1), bool)
        for a0, a1, b0, b1, base, top in solid:
            if top > floor + STEP and base < floor + HEIGHT:
                i0, k0 = self.at(a0, b0, np.ceil)
                i1, k1 = self.at(a1, b1, np.floor)
                self.blocked[max(i0, 0):max(i1 + 1, 0), max(k0, 0):max(k1 + 1, 0)] = True
        self.room = ndimage.distance_transform_edt(~self.blocked) * CELL
        # nothing to stand on (a stairwell) is no way either
        held = np.zeros_like(self.blocked)
        for a0, a1, b0, b1, base, top in solid:
            if abs(top - floor) < 0.1:
                (i0, k0), (i1, k1) = self.at(a0, b0, np.ceil), self.at(a1, b1, np.floor)
                held[max(i0, 0):max(i1 + 1, 0), max(k0, 0):max(k1 + 1, 0)] = True
        if floor > 0.5:
            self.room[~ndimage.binary_erosion(held, iterations=3)] = 0.0

    def at(self, u, v, how=np.round):
        return int(how((u - self.u0) / CELL)), int(how((v - self.v0) / CELL))

    def way(self, start, goal, margin=RADIUS + 0.1):
        """Straight legs from `start` to `goal` (both (u, v)), or None."""
        s, g = self.at(*start), self.at(*goal)
        free = self.room > margin
        for c in (s, g):    # the ends may stand a little close
            free[max(c[0] - 3, 0):c[0] + 4, max(c[1] - 3, 0):c[1] + 4] |= self.room[max(c[0] - 3, 0):c[0] + 4, max(c[1] - 3, 0):c[1] + 4] > RADIUS
        far = np.full(free.shape, -1)
        far[s], edge, n = 0, np.zeros_like(free), 0
        edge[s] = True
        while edge.any() and far[g] < 0:
            n += 1
            edge = ndimage.binary_dilation(edge) & free & (far < 0)
            far[edge] = n
        if far[g] < 0:
            return None
        path = [g]
        while path[-1] != s:
            i, k = path[-1]
            path.append(next((a, b) for a, b in ((i + 1, k), (i - 1, k), (i, k + 1), (i, k - 1))
                             if 0 <= a < far.shape[0] and 0 <= b < far.shape[1] and far[a, b] == far[i, k] - 1))
        path.reverse()

        def clear(a, b):
            t = np.linspace(0, 1, 2 * max(abs(a[0] - b[0]), abs(a[1] - b[1])) + 1)
            return free[np.round(a[0] + (b[0] - a[0]) * t).astype(int), np.round(a[1] + (b[1] - a[1]) * t).astype(int)].all()

        legs, i = [], 0
        while i < len(path) - 1:
            j = next(j for j in range(len(path) - 1, i, -1) if j == i + 1 or clear(path[i], path[j]))
            legs.append((self.u0 + path[j][0] * CELL, self.v0 + path[j][1] * CELL))
            i = j
        return legs

    def stand(self, space):
        """The roomiest spot of a space."""
        (i0, k0), (i1, k1) = self.at(space.u0, space.v0), self.at(space.u1, space.v1)
        part = self.room[i0:i1 + 1, k0:k1 + 1]
        i, k = np.unravel_index(int(part.argmax()), part.shape)
        assert part[i, k] > RADIUS, f"no room to stand in {space.name}"
        return self.u0 + (i0 + i) * CELL, self.v0 + (k0 + k) * CELL


def tour(name, route, solid, spaces):
    """The building's old walk, laid anew: every leg on one floor goes round the furniture, and
    each floor's spaces are visited where the walk first gets there."""
    lo, hi = np.min([s[:4] for s in solid], 0), np.max([s[:4] for s in solid], 0)
    box = (lo[0] - 3, hi[1] + 3, lo[2] - 3, hi[3] + 3)
    floors, out, seen = {}, [route[0], route[1]], set()
    for n, (u, v, f) in enumerate(route[1:], 1):
        grid = floors.setdefault(round(f, 2), None) or floors.__setitem__(round(f, 2), Floor(solid, f, box)) or floors[round(f, 2)]
        last = out[-1]
        if n > 1:
            legs = grid.way(last[:2], (u, v)) if abs(last[2] - f) < 0.05 else [(u, v)]
            assert legs is not None, f"{name}: no way from {last} to {(u, v, f)}"
            out += [(a, b, f) for a, b in legs]
        if round(f, 2) not in seen and any(abs(s.y - f) < 0.02 for s in spaces):
            seen.add(round(f, 2))
            for s in (s for s in spaces if abs(s.y - f) < 0.02):
                legs = grid.way(out[-1][:2], grid.stand(s))
                assert legs is not None, f"{name}: no way into {s.name}"
                out += [(a, b, f) for a, b in legs]
    return out


def furniture(area):
    """(x0, y0, x1, y1, height) from the floor under each piece, y pointing away from the door."""
    floors = sorted({s.y for s in area.spaces} | {0.0})
    out = {}
    for i, (u0, u1, v0, v1, base, top) in enumerate(area.solid):
        level = max((f for f in floors if f <= base + 0.12), default=0.0)
        if i not in area.built and base - level < 0.3:
            key = f"{area.host or area.node}{area.looks}" + (f"@{level:.2f}" if len(floors) > 2 or area.node[-2:-1] == "_" else "")
            out.setdefault(key, []).append([round(c, 3) for c in (u0, -v1, u1, -v0, top - level)])
    return out


def main():
    island = Island()
    if any(r[1].startswith("Int_Lm_prison") for r in island.rows[1:]):
        raise SystemExit("already furnished; run the chain from rework_map.py first")
    areas = [a for maker in (prison, compound, houses, civic) for a in maker.areas()]
    routes, rooms, boxes = read_csv(ROUTES), read_csv(INTERIORS), {}
    for a in areas:
        a.model.write(island.kit, a.node)
        for k, b in furniture(a).items():
            boxes.setdefault(k, []).extend(b)

    hosts = {}
    for a in areas:
        if a.host:
            hosts.setdefault(a.host, {}).setdefault(a.looks, []).append(a)
    where = {}
    for r in routes[1:]:
        where.setdefault(r[0], []).append((float(r[1]), float(r[2]), r))
    walks, count = {}, {}
    for r in [r for r in island.rows[1:] if r[0] == "B" and r[1].split("~")[0] in hosts]:
        host = r[1].split("~")[0]
        x, y, z, yaw = (float(c) for c in r[2:6])
        looks = sorted(hosts[host])
        look = looks[int(abs(x * 7 + z * 13)) % len(looks)]
        mine = hosts[host][look]
        best = min(where.get(host, ()), key=lambda w: (w[0] - x) ** 2 + (w[1] - z) ** 2, default=None)
        walk = best[2] if best and (best[0] - x) ** 2 + (best[1] - z) ** 2 < 0.04 else None
        assert walk, f"no walk into {host} at {x}, {z}"
        old = [tuple(float(c) for c in walk[4 + k:7 + k]) for k in range(0, len(walk) - 4, 3)]
        flip = 0.0
        if mine[0].starts:
            s0 = mine[0].starts[0]
            if np.hypot(old[1][0] + s0[0], old[1][1] + s0[1]) < 0.8 and np.hypot(old[1][0] - s0[0], old[1][1] - s0[1]) > 1.0:
                flip = np.pi
        for a in mine:
            island.put("B", a.node, x, y, z, yaw + flip, a.solid)
        key = host, look, flip, tuple(old)
        if key not in walks:
            old_in = [(-u, -v, f) for u, v, f in old] if flip else old
            legs = tour(host + look, old_in, [*mine[0].shell, *(s for a in mine for s in a.solid)], [s for a in mine for s in a.spaces])
            walks[key] = [(-u, -v, f) for u, v, f in legs] if flip else legs
        walk[4:] = [f"{c:.3f}" for p in walks[key] for c in p]
        count[host] = count.get(host, 0) + 1
    lost = set(hosts) - set(count)
    assert not lost, f"no such building: {lost}"

    centre = np.asarray(concept.world(PRISON[0]), float)
    for a in areas:
        for u, v, yaw in a.spots:
            x, z = centre + (u, v)
            island.put(a.cat, a.node, x, float(island.ground(x, z)), z, yaw, a.solid)
            for p, q, half in a.rooms:
                rx, rz = to_world(x, z, yaw, p, q)
                rooms.append([f"{rx:.2f}", f"{rz:.2f}", f"{half:.2f}"])
            if a.route:
                routes.append([a.node, f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{c:.3f}" for p in a.route for c in p])
    x, z = centre + (0.0, -48.0)
    rooms += [[f"{x + d:.2f}", f"{z:.2f}", "6.20"] for d in (-8.5, 8.5)]    # the cell house is longer than one square

    save_instances(island.rows)
    write_csv(SOLIDS, [island.solid_head] + island.solids)
    write_csv(INTERIORS, rooms)
    write_csv(ROUTES, routes)
    BOXES.write_text(json.dumps({"note": "prefab-local furniture boxes (x0, y0, x1, y1, height) from the floor named after @",
                                 "prefabs": dict(sorted(boxes.items()))}, separators=(",", ":")) + "\n")
    compact(island.kit)
    island.kit.save(KIT)
    print(f"{len(areas)} areas, {sum(a.model.triangles() for a in areas)} triangles; furnished {count}")


if __name__ == "__main__":
    main()
