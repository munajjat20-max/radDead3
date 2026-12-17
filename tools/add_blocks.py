"""Puts taller blocks of our own on the cities' apartment plots.

    python tools/add_blocks.py

Run after rework_map.py and before map_windows.py. Of every three apartment blocks, one becomes
five storeys, one three, and one stays as it is. Each new block takes the old one's place, turn
and footprint, so roads and neighbours are untouched. Walls, floors, switch-back walk, stairs,
windows (material "Glass", so shots pass) and colliders all come from `block()`.
"""
import hashlib
import io

import numpy as np

from fix_buildings import (APARTMENTS, INSTANCES, INTERIORS, KIT, MAX_RISE, ROUTES, SOLIDS, STAIR_WIDTH,
                           TERRAIN, TREAD, read_csv, solid_row, to_local, to_world, write_csv)
from PIL import Image

from glb_edit import Glb, box_mesh, compact

MARK = TERRAIN.parents[3] / "tools" / "map_export" / "before_rework" / "written.sha1"

HALF = 3.97           # the smallest old block, so no plot is outgrown
WALL = 0.25
STOREY = 3.0
GROUND = 0.06
SLAB = 0.2
DOOR = (-0.6, 0.6)
DOOR_TOP = 2.3
SILL, HEAD, WINDOW = 1.0, 2.3, 1.2
# name: (floors, wall material)
BLOCKS = {"Block3_A": (3, "RD_plaster_green"), "Block5_A": (5, "RD_brick")}


def block(floors, hx=HALF, hz=HALF, door=DOOR, door_top=DOOR_TOP):
    """(boxes to draw by material slot, colliders as (u0, u1, v0, v1, base, top), route)."""
    ox, oz = hx, hz
    ix, iz = hx - WALL, hz - WALL
    level = [GROUND + k * STOREY for k in range(floors)]
    roof = GROUND + floors * STOREY
    draw = {k: [] for k in ("wall", "floor", "trim", "base", "roof", "glass", "furn")}
    solid = []
    risers = int(np.ceil(STOREY / MAX_RISE))
    rise = STOREY / risers
    sx0 = -ix + 1.0
    sx1 = sx0 + (risers - 1) * TREAD
    sz1 = -iz + STAIR_WIDTH
    assert floors == 1 or sx1 < ix - 1.0, "the flight fits"
    assert STOREY - 0.25 > 1.8, "head room under the flight above"

    # floors: the ground one whole and out over the threshold, the others round the stairwell
    draw["floor"].append((-ix, -0.05, -iz, ix, GROUND, iz))
    solid += [(-ix, ix, -iz, iz, -0.3, GROUND), (door[0], door[1], iz, oz, -0.3, GROUND)]
    for f in level[1:]:
        for u0, u1, v0 in ((-ix, ix, sz1 + 0.1), (sx1, ix, -iz), (-ix, sx0, -iz)):
            v1 = iz if v0 > -iz else sz1 + 0.1
            draw["floor"].append((u0, f - SLAB, v0, u1, f, v1))
            solid.append((u0, u1, v0, v1, f - SLAB, f))
    # stairs, one flight above the other, and the railings upstairs
    for k, f in enumerate(level[:-1]):
        for s in range(1, risers):
            u0, u1, top = sx0 + (s - 1) * TREAD, sx0 + s * TREAD, f + s * rise
            under = -0.05 if k == 0 else top - 0.25
            draw["floor"].append((u0, under, -iz, u1, top, sz1))
            solid.append((u0, u1, -iz, sz1, -0.3 if k == 0 else under, top))
    for f in level[1:]:
        rails = [(sx0, sx1, sz1 + 0.04, sz1 + 0.1)]
        if f == level[-1]:
            rails.append((sx0 - 0.06, sx0, -iz, sz1 + 0.1))    # no flight starts here
        for u0, u1, v0, v1 in rails:
            draw["trim"].append((u0, f + 0.9, v0, u1, f + 1.0, v1))
            draw["trim"] += [(u, f, v0, u + 0.05, f + 0.9, v0 + 0.05) for u in np.linspace(u0, u1 - 0.05, 5 if u1 - u0 > 1 else 2)]
            solid.append((u0, u1, v0, v1, f, f + 1.0))

    # walls, storey by storey, with their openings; colliders are whole walls but for the door
    def face(axis, sign, box):
        """A box on one face: along a0..a1, height y0..y1, depth d0..d1 measured outward from the inner face."""
        a0, a1, y0, y1, d0, d1 = box
        inner = iz if axis == 2 else ix
        n0, n1 = sorted((sign * (inner + d0), sign * (inner + d1)))
        span = (a0, a1) if axis == 2 else (max(a0, -iz), min(a1, iz))
        return (span[0], y0, n0, span[1], y1, n1) if axis == 2 else (n0, y0, span[0], n1, y1, span[1])

    for axis, sign in ((2, 1), (2, -1), (0, 1), (0, -1)):
        for k, f in enumerate(level):
            front_ground = axis == 2 and sign == 1 and k == 0
            out = hx if axis == 2 else hz    # half the length of this face
            if front_ground:
                centres = (-(out - 1.67), out - 1.67)
            else:
                centres = np.linspace(-(out - 2.17), out - 2.17, max(2, int(2 * out // 3.5)))
            holes = [(c - WINDOW / 2, c + WINDOW / 2, f + SILL, f + HEAD, True) for c in centres]
            if front_ground:
                holes.append((door[0], door[1], 0.0, door_top, False))
            y0, y1 = (-0.05 if k == 0 else f - GROUND), f - GROUND + STOREY
            edges = sorted({-out, out, *(e for h in holes for e in h[:2])})
            for a0, a1 in zip(edges, edges[1:]):
                hole = next((h for h in holes if h[0] <= a0 and a1 <= h[1]), None)
                spans = [(y0, y1)] if hole is None else [(y0, hole[2]), (hole[3], y1)]
                draw["wall"] += [face(axis, sign, (a0, a1, b, t, 0.0, WALL)) for b, t in spans if t > b]
            for a0, a1, b, t, glazed in holes:
                if glazed:
                    draw["glass"].append(face(axis, sign, (a0, a1, b, t, 0.10, 0.14)))
                    mid, half = (a0 + a1) / 2, (b + t) / 2    # the frame's cross
                    draw["trim"].append(face(axis, sign, (mid - 0.03, mid + 0.03, b, t, 0.09, 0.15)))
                    draw["trim"].append(face(axis, sign, (a0, a1, half - 0.03, half + 0.03, 0.09, 0.15)))
                    draw["trim"].append(face(axis, sign, (a0 - 0.08, a1 + 0.08, b - 0.08, b, WALL - 0.02, WALL + 0.08)))
        # a ledge at every floor and a cap on the parapet, and the parapet itself
        for f in level[1:]:
            draw["base"].append(face(axis, sign, (-out - 0.05, out + 0.05, f - SLAB, f, WALL, WALL + 0.05)))
        draw["wall"].append(face(axis, sign, (-out, out, roof - GROUND, roof + 0.6, 0.0, WALL)))
        draw["trim"].append(face(axis, sign, (-out - 0.05, out + 0.05, roof + 0.6, roof + 0.7, -0.05, WALL + 0.05)))

    top = roof + 0.7
    solid += [(-ox, -ix, -oz, oz, -0.3, top), (ix, ox, -oz, oz, -0.3, top), (-ix, ix, -oz, -iz, -0.3, top),
              (-ix, door[0], iz, oz, -0.3, top), (door[1], ix, iz, oz, -0.3, top),
              (door[0], door[1], iz, oz, door_top, top), (-ix, ix, -iz, iz, roof - SLAB, roof)]
    draw["roof"].append((-ix, roof - SLAB, -iz, ix, roof, iz))

    # furniture in the front right corner of every floor, clear of the door, stairs and walk
    xa, za = max(1.2, door[1] + 0.3), sz1 + 1.2
    if ix - xa > 0.9 and iz - za > 0.9:
        for k, f in enumerate(level):
            table = (xa, f + 0.7, iz - 0.9, min(xa + 1.2, ix - 0.7), f + 0.78, iz - 0.15)
            legs = [(u, f, v, u + 0.07, f + 0.7, v + 0.07) for u in (table[0], table[3] - 0.07) for v in (table[2], table[5] - 0.07)]
            # a shelf on the ground floor, a bed upstairs, both against the right wall
            tall = 1.7 if k == 0 else 0.5
            bulk = (ix - 0.55 if k == 0 else ix - 0.95, f, za, ix - 0.02, f + tall, min(za + 1.9, iz - 1.0))
            draw["furn"] += [table, *legs] + ([bulk] if bulk[5] - bulk[2] > 0.6 else [])
            solid.append((table[0], table[3], table[2], table[5], f, f + 0.78))
            if bulk[5] - bulk[2] > 0.6:
                solid.append((bulk[0], bulk[3], bulk[2], bulk[5], f, f + tall))

    mid_u, mid_v, side = (door[0] + door[1]) / 2, (-iz + sz1) / 2, sz1 + 0.6
    route = [(mid_u, oz + 1.6, 0.0), (mid_u, iz - 0.6, GROUND), (-ix + 0.5, side, GROUND)]
    for k in range(floors - 1):
        route += [(-ix + 0.5, mid_v, level[k]), (sx1 + 0.7, mid_v, level[k + 1]), (sx1 + 0.7, side, level[k + 1])]
        route.append((-ix + 0.5, side, level[k + 1]))
    return draw, solid, route


def weathered(kit, name, colour, base="RD_plaster_cream"):
    """A material of `colour` (linear) that keeps the grime and streaks of the kit's `base` texture:
    the texture tinted so its average comes out as `colour`."""
    mats = kit.doc["materials"]
    source = next(m for m in mats if m.get("name") == base)
    image = kit.doc["images"][kit.doc["textures"][source["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]]
    view = kit.doc["bufferViews"][image["bufferView"]]
    start = view.get("byteOffset", 0)
    pixels = np.asarray(Image.open(io.BytesIO(bytes(kit.bin[start:start + view["byteLength"]]))).convert("RGB"), float) / 255
    mean = (pixels ** 2.2).reshape(-1, 3).mean(0)
    # by brightness, not channel by channel: the texture's own warm and cold stains stay as they are
    factor = np.clip(np.asarray(colour) / max(float(mean @ (0.2126, 0.7152, 0.0722)), 1e-3), 0, 4)
    entry = {**source, "name": name, "doubleSided": True,
             "pbrMetallicRoughness": {**source["pbrMetallicRoughness"], "baseColorFactor": [*map(float, factor), 1.0]}}
    for i, m in enumerate(mats):
        if m.get("name") == name:
            mats[i] = entry
            return i
    mats.append(entry)
    return len(mats) - 1


def save_instances(rows):
    """Writes map_instances.csv, keeping rework_map.py's note that the file is its own output."""
    def digest():
        return hashlib.sha1(INSTANCES.read_bytes().replace(b"\r", b"")).hexdigest()
    marked = MARK.exists() and MARK.read_text() == digest()
    write_csv(INSTANCES, rows)
    if marked:
        MARK.write_text(digest())


def add_to_kit(kit, name, draw, wall, extra={}):
    material = {m.get("name"): n for n, m in enumerate(kit.doc["materials"])}
    slots = {"wall": wall, "floor": "RD_concrete", "trim": "RD_trim", "base": "RD_foundation",
             "roof": "RD_roof_flat", "glass": "Glass", "furn": "RD_wood", **extra}
    prims = []
    for slot, boxes in draw.items():
        if not boxes:
            continue
        pos, nrm, uv, tris = box_mesh(boxes)
        prim = {"attributes": {}, "material": material[slots[slot]]}
        kit.set_primitive(prim, {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": uv}, tris)
        prims.append(prim)
    names = [n.get("name") for n in kit.doc["nodes"]]
    if name in names:
        kit.doc["meshes"][kit.doc["nodes"][names.index(name)]["mesh"]] = {"name": name, "primitives": prims}
        return
    kit.doc["meshes"].append({"name": name, "primitives": prims})
    kit.doc["nodes"].append({"name": name, "mesh": len(kit.doc["meshes"]) - 1})
    kit.doc["scenes"][kit.doc.get("scene", 0)]["nodes"].append(len(kit.doc["nodes"]) - 1)


def main():
    kit = Glb(KIT)
    layouts = {}
    for name, (floors, wall) in BLOCKS.items():
        draw, solid, route = block(floors)
        add_to_kit(kit, name, draw, wall)
        layouts[name] = (solid, route)

    rows = read_csv(INSTANCES)
    if any(r[1] in BLOCKS for r in rows[1:]):
        compact(kit)
        kit.save(KIT)
        print("blocks already placed; meshes rebuilt")
        return
    old = sorted((n for n, r in enumerate(rows) if r[0] == "B" and r[1] in APARTMENTS),
                 key=lambda n: (float(rows[n][2]), float(rows[n][4])))
    swaps = {n: ("Block5_A" if k % 3 == 0 else "Block3_A") for k, n in enumerate(old) if k % 3 < 2}
    solids, rooms, routes = read_csv(SOLIDS), read_csv(INTERIORS), read_csv(ROUTES)
    numbers = np.array(solids[1:], float)
    dead_solids, dead_rows, dead_rooms, dead_routes, new_solids, new_rooms, new_routes = set(), set(), set(), set(), [], [], []
    removed = []
    for n, name in swaps.items():
        x, y, z, yaw = (float(v) for v in rows[n][2:6])
        u, v = to_local(x, z, yaw, numbers[:, 0], numbers[:, 1])
        turn = (numbers[:, 4] + yaw) % (np.pi / 2)
        mine = np.nonzero((np.abs(u) < 4.3) & (v > -4.3) & (v < 4.7) & (numbers[:, 5] > y - 0.4)
                          & (np.minimum(turn, np.pi / 2 - turn) < 0.01))[0]
        removed.append(len(mine))
        dead_solids.update(int(k) for k in mine)
        # the old block's furniture, and its room and route
        dead_rows.update(k for k, r in enumerate(rows) if r[0] == "B" and r[1].startswith("Int_building")
                         and np.hypot(float(r[2]) - x, float(r[4]) - z) < 0.5)
        for k, r in enumerate(rooms[1:], 1):
            if np.hypot(float(r[0]) - x, float(r[1]) - z) < 3.0:
                dead_rooms.add(k)
        for k, r in enumerate(routes[1:], 1):
            if np.hypot(float(r[1]) - x, float(r[2]) - z) < 0.5:
                dead_routes.add(k)
        solid, route = layouts[name]
        inst = (x, y, z, yaw)
        new_solids += [solid_row(inst, *b) for b in solid]
        cx, cz = to_world(x, z, yaw, 0.0, 0.0)
        new_rooms.append([f"{cx:.2f}", f"{cz:.2f}", f"{HALF - WALL:.2f}"])
        new_routes.append([name, f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{c:.3f}" for p in route for c in p])
        rows[n][1] = name
    assert len(dead_routes) == len(swaps), f"{len(dead_routes)} old routes for {len(swaps)} blocks"
    assert min(removed) > 10, f"a block with only {min(removed)} colliders"

    save_instances([r for k, r in enumerate(rows) if k not in dead_rows])
    write_csv(SOLIDS, [solids[0]] + [r for k, r in enumerate(solids[1:]) if k not in dead_solids] + new_solids)
    write_csv(INTERIORS, [r for k, r in enumerate(rooms) if k not in dead_rooms] + new_rooms)
    write_csv(ROUTES, [r for k, r in enumerate(routes) if k not in dead_routes] + new_routes)
    compact(kit)
    kit.save(KIT)
    counts = {b: sum(1 for s in swaps.values() if s == b) for b in BLOCKS}
    print(f"placed {counts}, kept {len(old) - len(swaps)}; old colliders per block {min(removed)}..{max(removed)}")


if __name__ == "__main__":
    main()
