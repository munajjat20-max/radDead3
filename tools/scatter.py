#!/usr/bin/env python3
"""Rocks and debris over the whole island, where they would be.

    python tools/scatter.py

Run after add_landmarks.py and before make_trees.py.

Rocks (new meshes, a stone tone or two and moss on the faces that look up):
* outcrops on the mountains and steep slopes, in clusters, big stones among small,
* rocky shore on the headlands, where the coast is steep,
* a few along the rivers,
* lone mossy boulders in the woods and on the open grass.

Debris (the kit's Deb_ meshes, cars and props):
* rubble against town buildings,
* wrecked cars jammed on the highways, with tyres, planks and barrels round them,
* barricades where the highways enter towns,
* tyres and planks thrown on the verges, junk by the farms and at the port.
"""
import numpy as np
from scipy.spatial import cKDTree

from add_blocks import save_instances
from add_landmarks import COLOURS, Island
from add_services import inside
from fix_buildings import INSTANCES, KIT, SOLIDS, read_csv, solid_row, to_world, write_csv
from glb_edit import Glb, compact
from grow_island import CELL, FARMHOUSE, GRID, SPAWN

ROCK_COLOURS = {"RD_rock_grey": (0.1, 0.098, 0.092), "RD_rock_dark": (0.062, 0.06, 0.057),
                "RD_rock_moss": (0.062, 0.07, 0.044)}
# name: (radius, flatten, how tall, category); the shape comes from the seed
ROCKS = {"Lm_rock_s": (0.55, 0.7, 1.0, "D"), "Lm_rock_m": (1.3, 0.65, 1.0, "P"), "Lm_rock_l": (2.7, 0.6, 1.0, "P"),
         "Lm_rock_slab": (3.2, 0.28, 1.0, "P"), "Lm_rock_spire": (1.3, 1.0, 2.6, "P")}
RUBBLE = ["Deb_brick", "Deb_mix", "Deb_stone", "Deb_brick", "Deb_mix"]
JUNK = ["Deb_tires", "Deb_wood", "Deb_mix"]
CARS = ["Car_A", "Car_B", "Car_A_burnt", "Car_B_rust", "Car_A_rust", "Car_B_burnt"]


def icosphere(splits):
    """Unit sphere: vertices and triangles of an icosahedron split `splits` times."""
    t = (1 + 5 ** 0.5) / 2
    v = [(-1, t, 0), (1, t, 0), (-1, -t, 0), (1, -t, 0), (0, -1, t), (0, 1, t), (0, -1, -t), (0, 1, -t),
         (t, 0, -1), (t, 0, 1), (-t, 0, -1), (-t, 0, 1)]
    v = [np.array(p, float) / np.linalg.norm(p) for p in v]
    faces = [(0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11), (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6),
             (7, 1, 8), (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9), (4, 9, 5), (2, 4, 11), (6, 2, 10),
             (8, 6, 7), (9, 8, 1)]
    for _ in range(splits):
        mid, out = {}, []
        def half(a, b):
            if (a, b) not in mid:
                p = v[a] + v[b]
                v.append(p / np.linalg.norm(p))
                mid[(a, b)] = mid[(b, a)] = len(v) - 1
            return mid[(a, b)]
        for a, b, c in faces:
            ab, bc, ca = half(a, b), half(b, c), half(c, a)
            out += [(a, ab, ca), (b, bc, ab), (c, ca, bc), (ab, bc, ca)]
        faces = out
    return np.array(v), faces


def rock_mesh(radius, flatten, tall, seed):
    """Faces of a lumpy, flattened twice-split icosahedron, by colour: moss on top, two stone tones."""
    rng = np.random.default_rng(seed)
    v, faces = icosphere(2)
    lumps = 1 + 0.22 * rng.standard_normal(len(v)) + 0.12 * np.sin(v @ rng.normal(size=3) * 3)
    v = v * lumps[:, None]
    v = v * (radius, radius * flatten * tall, radius * rng.uniform(0.75, 1.0))
    v[:, 1] = np.maximum(v[:, 1], -radius * 0.35) + radius * flatten * tall * 0.45
    out = {name: [] for name in ROCK_COLOURS}
    for f in faces:
        tri = v[list(f)]
        n = np.cross(tri[1] - tri[0], tri[2] - tri[0])
        n /= np.linalg.norm(n) + 1e-9
        if n[1] > 0.72 and rng.random() < 0.8:
            out["RD_rock_moss"].append(tuple(tri))
        else:
            out["RD_rock_grey" if rng.random() < 0.65 else "RD_rock_dark"].append(tuple(tri))
    return out


def car_variants(kit):
    """Burnt and rusted copies of the two cars: the same mesh, its materials tinted."""
    mats = kit.doc["materials"]
    for base in ("Car_A", "Car_B"):
        node = kit.doc["nodes"][kit.node(base)]
        for look, tint in (("burnt", (0.16, 0.14, 0.13)), ("rust", (0.72, 0.42, 0.26))):
            name = f"{base}_{look}"
            prims = []
            for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
                source = mats[prim["material"]]
                copy = f"{source['name']}_{look}"
                index = next((i for i, m in enumerate(mats) if m.get("name") == copy), None)
                if index is None:
                    mats.append({**source, "name": copy,
                                 "pbrMetallicRoughness": {**source["pbrMetallicRoughness"], "baseColorFactor": [*tint, 1.0]}})
                    index = len(mats) - 1
                prims.append({**prim, "material": index})
            names = [n.get("name") for n in kit.doc["nodes"]]
            if name in names:
                kit.doc["meshes"][kit.doc["nodes"][names.index(name)]["mesh"]]["primitives"] = prims
            else:
                kit.doc["meshes"].append({"name": name, "primitives": prims})
                kit.doc["nodes"].append({"name": name, "mesh": len(kit.doc["meshes"]) - 1})
                kit.doc["scenes"][kit.doc.get("scene", 0)]["nodes"].append(len(kit.doc["nodes"]) - 1)


def main():
    island = Island()
    if any(r[1].startswith("Lm_rock") or r[1].startswith("Car_A_") for r in island.rows[1:]):
        raise SystemExit("already scattered; run rework_map.py and the steps after it first")
    rng = np.random.default_rng(20261218)
    for seed, (name, (radius, flatten, tall, _)) in enumerate(ROCKS.items()):
        for colour in ROCK_COLOURS:
            COLOURS[colour] = ROCK_COLOURS[colour]
        island.mesh(name, triangles={c: t for c, t in rock_mesh(radius, flatten, tall, 70 + seed).items() if t})
    car_variants(island.kit)

    ground = island.ground
    rows = island.rows
    homes = np.array([(float(r[2]), float(r[4])) for r in rows[1:] if r[0] == "B"])
    home_tree = cKDTree(homes)
    tree_at = np.array([(float(r[2]), float(r[4])) for r in rows[1:] if r[0] == "T"])
    tree_tree = cKDTree(tree_at)
    car_row = {n: next(r for r in rows[1:] if r[1] == n) for n in ("Car_A", "Car_B")}
    numbers = np.array([[float(v) for v in s] for s in island.solids])
    car_boxes = {n: numbers[np.hypot(numbers[:, 0] - float(r[2]), numbers[:, 1] - float(r[4])) < 0.6] for n, r in car_row.items()}
    count = {}

    def slope(x, z, e=4.0):
        return np.hypot(ground(x + e, z) - ground(x - e, z), ground(x, z + e) - ground(x, z - e)) / (2 * e)

    def clear(x, z, gap):
        """Dry, off the roads, away from houses and from what is reserved (runway, prison, plots)."""
        ring = np.arange(8) * np.pi / 4
        return (float(ground(x, z)) > 0.6 and not island.road(x + np.cos(ring) * gap, z + np.sin(ring) * gap).any()
                and not island.road(x, z) and home_tree.query((x, z))[0] > gap + 10
                and not any(inside(q, x, z) for q in island.taken))

    def put(cat, name, x, z, yaw, scale=(1.0, 1.0, 1.0), sink=0.0, solids=()):
        y = float(ground(x, z)) - sink
        rows.append([cat, name, f"{x:.3f}", f"{y:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{s:.3f}" for s in scale])
        island.solids += [solid_row((x, y, z, yaw), *s) for s in solids]
        count[name] = count.get(name, 0) + 1

    def rock(name, x, z):
        radius, flatten, tall, cat = ROCKS[name]
        s = rng.uniform(0.7, 1.35)
        scale = (s * rng.uniform(0.85, 1.15), s * rng.uniform(0.75, 1.3), s * rng.uniform(0.85, 1.15))
        sink = radius * s * (0.15 + 1.2 * min(float(slope(x, z)), 0.8))
        half = radius * s * 0.62
        top = radius * flatten * tall * s * scale[1] / s * 1.4
        solids = [(-half, half, -half, half, -0.5, top)] if radius * s > 0.9 else []
        put(cat, name, x, z, rng.uniform(0, 2 * np.pi), scale, sink, solids)

    # most cars left in the towns have rusted, some burnt out
    for r in rows[1:]:
        if r[0] == "C" and r[1] in car_row:
            roll = rng.random()
            r[1] = f"{r[1]}_burnt" if roll < 0.18 else f"{r[1]}_rust" if roll < 0.6 else r[1]

    # --- rocks ----------------------------------------------------------------------------------
    box = np.c_[rng.uniform(-1550, 2850, 200000), rng.uniform(-1750, 2050, 200000)]
    h = ground(box[:, 0], box[:, 1])
    s = slope(box[:, 0], box[:, 1])
    seeds = []

    def outcrop(x, z, n, big):
        for _ in range(n):
            a, d = rng.uniform(0, 2 * np.pi), rng.uniform(0, 9.0)
            px, pz = x + np.cos(a) * d, z + np.sin(a) * d
            if clear(px, pz, 3.0):
                pick = rng.choice(list(ROCKS), p=big)
                rock(pick, px, pz)

    # mountains and steep slopes: clusters of every size, slabs and spires among them
    for k in np.nonzero((s > 0.42) | (h > 75))[0][:2600:6]:
        x, z = box[k]
        if all(np.hypot(x - a, z - b) > 45 for a, b in seeds[-60:]) and clear(x, z, 4.0):
            seeds.append((x, z))
            outcrop(x, z, rng.integers(3, 9), (0.4, 0.3, 0.14, 0.08, 0.08))
    mountain = len(seeds)
    # headlands: where the coast is steep, the sea is rimmed with stones
    for k in np.nonzero((h > 0.6) & (h < 5.0) & (s > 0.16))[0][:900:3]:
        x, z = box[k]
        sea = ground(x + np.cos(np.arange(8) * np.pi / 4) * 18, z + np.sin(np.arange(8) * np.pi / 4) * 18).min() < -0.5
        if sea and all(np.hypot(x - a, z - b) > 35 for a, b in seeds[-40:]) and clear(x, z, 3.0):
            seeds.append((x, z))
            outcrop(x, z, rng.integers(3, 7), (0.45, 0.35, 0.12, 0.08, 0.0))
    coast = len(seeds) - mountain
    # lone boulders in the woods and on the grass, mossy and half sunk
    lone = 0
    for k in rng.permutation(len(box))[:12000]:
        x, z = box[k]
        woods = tree_tree.query((x, z))[0] < 8
        if (woods or rng.random() < 0.25) and clear(x, z, 3.0) and h[k] < 75:
            rock(rng.choice(["Lm_rock_s", "Lm_rock_m", "Lm_rock_l"], p=(0.5, 0.38, 0.12)), x, z)
            lone += 1
            if lone == 900:
                break

    # --- debris ---------------------------------------------------------------------------------
    # rubble against the town buildings
    rubble = 0
    for r in [r for r in rows[1:] if r[0] == "B" and not r[1].startswith(("Lm_", "Svc_fuel"))]:
        if rng.random() < 0.72:
            x, z, yaw = float(r[2]), float(r[4]), float(r[5])
            for _ in range(rng.integers(2, 5)):
                side, along = rng.choice([-1, 1]), rng.uniform(-4, 4)
                u, v = (side * rng.uniform(5.0, 7.5), along) if rng.random() < 0.5 else (along, side * rng.uniform(5.0, 7.5))
                px, pz = to_world(x, z, yaw, u, v)
                if float(ground(px, pz)) > 0.6 and not any(inside(q, px, pz) for q in island.taken[:3]):
                    put("D", rng.choice(RUBBLE), px, pz, rng.uniform(0, 2 * np.pi), (rng.uniform(0.8, 1.4),) * 3, 0.05)
                    rubble += 1

    # the highways, from their own meshes: points on them and which way they run
    roads = Glb(KIT.parent / "map_roads.glb")
    hw = []
    for node in roads.doc["nodes"]:
        if node.get("name", "").startswith("road_hw"):
            for prim in roads.doc["meshes"][node["mesh"]]["primitives"]:
                hw.append(roads.primitive_arrays(prim)[0]["POSITION"][:, (0, 2)])
    hw = np.concatenate(hw)
    hw_tree = cKDTree(hw)

    def along_road(p):
        near = hw[hw_tree.query_ball_point(p, 7.0)]
        d = np.linalg.svd(near - near.mean(0))[2][0] if len(near) > 3 else np.array([1.0, 0.0])
        return near.mean(0), d

    town = lambda p: home_tree.query(p)[0] < 45
    # pile-ups: two to four wrecks across a lane, junk round them
    wrecks = 0
    spots = hw[rng.permutation(len(hw))]
    used = []
    for p in spots:
        if wrecks >= 95 or town(p) or float(ground(*p)) < 1.0 or any(np.hypot(*(p - q)) < 165 for q in used):
            continue
        c, d = along_road(p)
        used.append(p)
        wrecks += 1
        side = np.array([-d[1], d[0]])
        heading = np.arctan2(d[0], d[1])
        for k in range(rng.integers(2, 5)):
            q = c + d * (k * 5.5 + rng.uniform(-1, 1)) + side * rng.choice([-1.8, 1.8]) + rng.uniform(-0.6, 0.6, 2)
            name = rng.choice(CARS)
            yaw = heading + rng.choice([0, np.pi]) + rng.uniform(-0.6, 0.6)
            base = car_row[name[:5]]
            solids = [(-b[2], b[2], -b[3], b[3], b[5] - float(base[3]), b[5] - float(base[3]) + b[6]) for b in car_boxes[name[:5]]]
            put("C", name, q[0], q[1], yaw, sink=-0.02, solids=solids)
        for _ in range(rng.integers(4, 9)):
            q = c + d * rng.uniform(-6, 22) + side * rng.uniform(-6, 6)
            put("D", rng.choice(JUNK + ["Deb_mix"]), q[0], q[1], rng.uniform(0, 2 * np.pi), (rng.uniform(0.8, 1.3),) * 3, 0.03)
        if rng.random() < 0.6:
            q = c + side * rng.choice([-5.5, 5.5])
            put("P", "Tpl_barrel", q[0], q[1], rng.uniform(0, 6.3))

    # barricades where highways reach a town: barriers across, a gap to drive through
    barricades = 0
    towns_at = homes[rng.permutation(len(homes))]
    done = []
    for p in hw[rng.permutation(len(hw))]:
        dist = home_tree.query(p)[0]
        if not (45 < dist < 60) or any(np.hypot(*(p - q)) < 95 for q in done) or barricades >= 110:
            continue
        c, d = along_road(p)
        done.append(p)
        barricades += 1
        side = np.array([-d[1], d[0]])
        heading = np.arctan2(d[0], d[1]) + np.pi / 2
        gap = rng.choice([-1, 1])
        for k in (-1, 0, 1):
            if k == gap:
                continue
            q = c + side * k * 2.9
            put("P", "Tpl_barrier", q[0], q[1], heading + rng.uniform(-0.15, 0.15), solids=[(-1.4, 1.4, -0.4, 0.4, -0.3, 0.9)])
        for _ in range(rng.integers(3, 7)):
            q = c + side * rng.choice([-1, 1]) * rng.uniform(5.0, 7.0) + d * rng.uniform(-3, 3)
            put("P", rng.choice(["Tpl_barrel", "Tpl_boxes", "Tpl_barrel"]), q[0], q[1], rng.uniform(0, 6.3))

    # tyres and planks on the verges
    verge = 0
    for p in hw[rng.permutation(len(hw))][:9000]:
        if town(p) or rng.random() > 0.24:
            continue
        c, d = along_road(p)
        q = c + np.array([-d[1], d[0]]) * rng.choice([-1, 1]) * rng.uniform(5.5, 8.0)
        if float(ground(*q)) > 0.6 and not island.road(*q):
            put("D", rng.choice(JUNK), q[0], q[1], rng.uniform(0, 6.3), (rng.uniform(0.8, 1.3),) * 3, 0.03)
            verge += 1

    # junk by the farms and round the port's containers and cranes
    yards = 0
    for r in [r for r in rows[1:] if r[1] in (FARMHOUSE, "Lm_containers", "Lm_crane", "Lm_lumber", "Lm_quarry", "Svc_substation", "Svc_waterworks", "Lm_warehouse", "Lm_hangar")]:
        x, z = float(r[2]), float(r[4])
        for _ in range(rng.integers(5, 10)):
            a, dd = rng.uniform(0, 2 * np.pi), rng.uniform(8, 18)
            px, pz = x + np.cos(a) * dd, z + np.sin(a) * dd
            if float(ground(px, pz)) > 0.6 and not island.road(px, pz):
                put("D", rng.choice(["Deb_wood", "Deb_tires", "Deb_mix"]), px, pz, rng.uniform(0, 6.3), (rng.uniform(0.8, 1.2),) * 3, 0.03)
                yards += 1

    save_instances(rows)
    write_csv(SOLIDS, [island.solid_head] + island.solids)
    compact(island.kit)
    island.kit.save(KIT)
    rocks = {k: v for k, v in sorted(count.items()) if k.startswith("Lm_rock")}
    print(f"rocks {sum(rocks.values())} ({mountain} outcrops, {coast} shores, {lone} lone): {rocks}")
    print(f"debris: rubble {rubble}, {wrecks} pile-ups, {barricades} barricades, verge {verge}, yards {yards}; "
          f"cars {sum(v for k, v in count.items() if k.startswith('Car_'))}")
    assert sum(rocks.values()) > 1500 and wrecks > 20 and barricades > 20 and rubble > 200, "too little scattered"


if __name__ == "__main__":
    main()
