#!/usr/bin/env python3
"""The kit's trees. Each mesh had become a whole forest merged into one (kilometres from its
origin), of grey two-triangle slivers, so no placed tree was drawn where it stood. Puts one
low-poly tree with a trunk and a crown on each tree node's origin.

    python tools/make_trees.py
"""
from collections import Counter

import numpy as np
from scipy.ndimage import distance_transform_edt
from scipy.spatial import cKDTree

import concept
from add_blocks import save_instances
from concept import RIVER as RIVER_PICTURE
from fix_buildings import INSTANCES, TERRAIN, read_csv
from glb_edit import Glb, compact
from grow_island import CELL, GRID, KIT, SPAWN

GOLD = (1 + 5 ** 0.5) / 2
BARK, BIRCH_BARK = (0.09, 0.055, 0.03), (0.55, 0.55, 0.50)


def cone(y0, y1, r0, r1=0.0, sides=6, at=(0.0, 0.0), lean=(0.0, 0.0)):
    """Flat-shaded triangles of a cone or tapered prism from `y0` to `y1`."""
    a = np.linspace(0, 2 * np.pi, sides + 1)
    ring = np.c_[np.cos(a), np.sin(a)]
    low = np.array([(at[0] + r0 * c, y0, at[1] + r0 * s) for c, s in ring])
    high = np.array([(at[0] + lean[0] + r1 * c, y1, at[1] + lean[1] + r1 * s) for c, s in ring])
    out = []
    for i in range(sides):
        out.append((low[i], high[i], low[i + 1]))
        if r1 > 0:
            out.append((low[i + 1], high[i], high[i + 1]))
    return out


def blob(centre, radius, seed=0):
    """A lumpy icosahedron: one clump of a broadleaf crown."""
    v = np.array([(-1, GOLD, 0), (1, GOLD, 0), (-1, -GOLD, 0), (1, -GOLD, 0), (0, -1, GOLD), (0, 1, GOLD),
                  (0, -1, -GOLD), (0, 1, -GOLD), (GOLD, 0, -1), (GOLD, 0, 1), (-GOLD, 0, -1), (-GOLD, 0, 1)])
    lumps = np.random.default_rng(seed).uniform(0.75, 1.2, (12, 1))
    v = v / np.linalg.norm(v[0]) * lumps * radius + centre
    faces = [(0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11), (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6),
             (7, 1, 8), (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9), (4, 9, 5), (2, 4, 11), (6, 2, 10),
             (8, 6, 7), (9, 8, 1)]
    return [(v[i], v[j], v[k]) for i, j, k in faces]


def fronds(top, count, reach):
    """A palm's crown: leaves that rise, then droop."""
    out = []
    for i in range(count):
        a = 2 * np.pi * i / count
        d, side = np.array([np.cos(a), 0, np.sin(a)]), np.array([-np.sin(a), 0, np.cos(a)]) * 0.45
        mid, tip = top + d * reach * 0.55 + (0, 0.5, 0), top + d * reach + (0, -0.7 - 0.3 * (i % 2), 0)
        out += [(top, mid - side, mid + side), (mid - side, tip, mid + side)]
    return out


# name: (bark colour, trunk, crown colour, crown)
TREES = {
    "tree_pine": (BARK, cone(0, 4, 0.34, 0.18, 5), (0.025, 0.09, 0.035),
                  cone(2.5, 6.6, 2.4, sides=7) + cone(4.4, 8.6, 1.9, at=(0.15, -0.1)) + cone(6.4, 10.2, 1.4)
                  + cone(8.4, 11.8, 0.9)),
    "tree_fir": (BARK, cone(0, 2.5, 0.26, 0.14, 5), (0.02, 0.075, 0.045),
                 cone(1.2, 4.2, 1.6, sides=7) + cone(2.8, 5.8, 1.25, at=(-0.1, 0.1)) + cone(4.4, 7.6, 0.85)),
    "tree_oak": (BARK, cone(0, 1.0, 0.55, 0.32, 5) + cone(1.0, 3.6, 0.32, 0.22, 5), (0.07, 0.15, 0.03),
                 blob((0, 4.8, 0), (2.3, 1.7, 2.3), 1) + blob((1.5, 3.9, 0.7), (1.5, 1.1, 1.5), 2)
                 + blob((-1.3, 4.2, -0.8), (1.5, 1.2, 1.5), 3)),
    "tree_birch": (BIRCH_BARK, cone(0, 4.4, 0.18, 0.09, 5), (0.16, 0.24, 0.05),
                   blob((0.2, 5.3, 0), (1.2, 1.5, 1.2), 4) + blob((-0.4, 4.0, 0.3), (0.9, 1.0, 0.9), 5)),
    "tree_dead": (BARK, cone(0, 7.2, 0.3, 0.06, 5) + cone(3.6, 5.6, 0.1, 0.02, 4, lean=(1.4, 0.3))
                  + cone(4.8, 6.4, 0.08, 0.02, 4, lean=(-1.0, -0.8)), None, []),
    "tree_tropical": (BARK, cone(0, 1.2, 0.6, 0.3, 5) + cone(1.2, 8.5, 0.3, 0.18, 5), (0.04, 0.13, 0.03),
                      blob((0, 9.4, 0), (3.2, 1.3, 3.2), 6) + blob((1.6, 8.4, -1.0), (1.8, 0.9, 1.8), 7)
                      + blob((-1.7, 8.7, 1.1), (1.7, 0.9, 1.7), 8)),
    "tree_jungle": (BARK, cone(0, 4.6, 0.4, 0.22, 5) + cone(2.4, 4.4, 0.16, 0.08, 4, lean=(1.3, 0.6)),
                    (0.025, 0.1, 0.035),
                    blob((0, 5.6, 0), (2.4, 1.5, 2.4), 9) + blob((1.6, 4.4, 0.8), (1.5, 1.2, 1.5), 10)
                    + blob((-1.2, 3.4, -0.9), (1.4, 1.1, 1.4), 11)),
    "tree_sapling": (BARK, cone(0, 1.8, 0.1, 0.05, 4), (0.11, 0.2, 0.04), blob((0, 2.3, 0), (0.9, 0.9, 0.9), 12)),
    "tree_palm": (BARK, cone(0, 2.5, 0.28, 0.2, 5, lean=(0.25, 0)) + cone(2.5, 5, 0.2, 0.17, 5, at=(0.25, 0), lean=(0.45, 0))
                  + cone(5, 7, 0.17, 0.13, 5, at=(0.7, 0), lean=(0.55, 0)), (0.06, 0.17, 0.04),
                  fronds(np.array([1.25, 7.0, 0.0]), 8, 2.8)),
}


def species(x, z, height, to_water, to_river, roll):
    """Which tree grows here; `roll` is 0..1 and fixed by the place."""
    if height > 45:
        mix = (("tree_pine", 0.65), ("tree_fir", 0.35))
    elif to_river < 220:
        mix = (("tree_jungle", 0.5), ("tree_tropical", 0.35), ("tree_sapling", 0.15))
    elif to_water < 90 and height < 6:
        mix = (("tree_palm", 0.7), ("tree_sapling", 0.3))
    else:
        mix = (("tree_oak", 0.4), ("tree_birch", 0.25), ("tree_tropical", 0.1), ("tree_sapling", 0.15), ("tree_pine", 0.1))
    for name, share in mix:
        roll -= share
        if roll < 0:
            break
    return name


def plant():
    """Gives every placed tree but the dead ones the species of its place."""
    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    water = distance_transform_edt(heights > 0) * CELL
    bends = concept.world(RIVER_PICTURE)
    river = np.concatenate([np.linspace(a, b, 40) for a, b in zip(bends, bends[1:])])
    rows = read_csv(INSTANCES)
    trees = [r for r in rows[1:] if r[0] == "T" and r[1] not in ("tree_dead", "tree_palm")]    # resort palms stay
    at = np.array([(float(r[2]), float(r[4])) for r in trees])
    col = np.clip(np.round((at[:, 0] + SPAWN[0]) / CELL).astype(int), 0, GRID - 1)
    line = np.clip(np.round((at[:, 1] + SPAWN[1]) / CELL).astype(int), 0, GRID - 1)
    to_river = cKDTree(river).query(at)[0]
    rolls = np.modf(np.abs(np.sin(at @ (12.9898, 78.233)) * 43758.5453))[0]
    count = Counter()
    for k, row in enumerate(trees):
        row[1] = species(*at[k], heights[line[k], col[k]], water[line[k], col[k]], to_river[k], rolls[k])
        count[row[1]] += 1
    save_instances(rows)
    print(dict(count))


def material(glb, name, colour):
    mats = glb.doc["materials"]
    for i, m in enumerate(mats):
        if m.get("name") == name:
            break
    else:
        mats.append({"name": name})
        i = len(mats) - 1
    mats[i] = {"name": name, "doubleSided": True,
               "pbrMetallicRoughness": {"baseColorFactor": [*colour, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.95}}
    return i


def primitive(glb, tris, mat):
    pos = np.array(tris, float).reshape(-1, 3)
    n = np.cross(pos[1::3] - pos[0::3], pos[2::3] - pos[0::3])
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9)
    prim = {"attributes": {}, "material": mat}
    # planar texture coordinates, so a textured (weathered) material can sit on these too
    uv = np.c_[pos[:, 0] + pos[:, 2], pos[:, 1]] * 0.5
    glb.set_primitive(prim, {"POSITION": pos, "NORMAL": np.repeat(n, 3, axis=0), "TEXCOORD_0": uv}, np.arange(len(pos)).reshape(-1, 3))
    return prim


def main():
    glb = Glb(KIT)
    done = 0
    names = [n.get("name") for n in glb.doc["nodes"]]
    for name in TREES:    # a new species gets an empty node, filled below
        if name not in names:
            glb.doc["meshes"].append({"name": name, "primitives": []})
            glb.doc["nodes"].append({"name": name, "mesh": len(glb.doc["meshes"]) - 1})
            glb.doc["scenes"][glb.doc.get("scene", 0)]["nodes"].append(len(glb.doc["nodes"]) - 1)
    for node in glb.doc["nodes"]:
        name = node.get("name", "")
        if name not in TREES:
            continue
        bark, trunk, leaf, crown = TREES[name]
        kind = name.removeprefix("tree_")
        prims = [primitive(glb, trunk, material(glb, f"Bark_{kind}", bark))]
        if crown:
            prims.append(primitive(glb, crown, material(glb, f"Veg_{kind}", leaf)))
        glb.doc["meshes"][node["mesh"]]["primitives"] = prims
        span = max(np.abs(np.array(trunk + crown)[..., [0, 2]]).max(), 0)
        assert span < 5.0, f"{name} reaches {span:.1f} m from its origin"
        print(f"{name}: {len(trunk) + len(crown)} triangles")
        done += 1
    assert done == len(TREES), "a tree node is missing from the kit"
    compact(glb)
    glb.save(KIT)
    plant()


if __name__ == "__main__":
    main()
