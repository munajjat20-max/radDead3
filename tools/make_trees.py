#!/usr/bin/env python3
"""The kit's trees. Each mesh had become a whole forest merged into one (kilometres from its
origin), of grey two-triangle slivers, so no placed tree was drawn where it stood. Puts one
low-poly tree with a trunk and a crown on each tree node's origin.

    python tools/make_trees.py
"""
import numpy as np

from glb_edit import Glb, compact
from grow_island import KIT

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


def blob(centre, radius):
    """A squashed icosahedron: a broadleaf crown."""
    v = np.array([(-1, GOLD, 0), (1, GOLD, 0), (-1, -GOLD, 0), (1, -GOLD, 0), (0, -1, GOLD), (0, 1, GOLD),
                  (0, -1, -GOLD), (0, 1, -GOLD), (GOLD, 0, -1), (GOLD, 0, 1), (-GOLD, 0, -1), (-GOLD, 0, 1)])
    v = v / np.linalg.norm(v[0]) * radius + centre
    faces = [(0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11), (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6),
             (7, 1, 8), (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9), (4, 9, 5), (2, 4, 11), (6, 2, 10),
             (8, 6, 7), (9, 8, 1)]
    return [(v[i], v[j], v[k]) for i, j, k in faces]


# name: (bark colour, trunk, crown colour, crown)
TREES = {
    "tree_pine": (BARK, cone(0, 4, 0.28, 0.18, 5), (0.025, 0.09, 0.035),
                  cone(2.5, 7, 2.3) + cone(4.8, 9.3, 1.8) + cone(7, 11.5, 1.2)),
    "tree_fir": (BARK, cone(0, 2.5, 0.2, 0.14, 5), (0.02, 0.075, 0.045), cone(1.2, 5, 1.5) + cone(3.2, 7, 1.0)),
    "tree_oak": (BARK, cone(0, 3.4, 0.35, 0.22, 5), (0.07, 0.15, 0.03),
                 blob((0, 4.6, 0), (2.6, 1.9, 2.6)) + blob((1.1, 3.9, 0.7), (1.4, 1.1, 1.4))),
    "tree_birch": (BIRCH_BARK, cone(0, 4.2, 0.18, 0.1, 5), (0.16, 0.24, 0.05), blob((0, 5.0, 0), (1.3, 1.9, 1.3))),
    "tree_dead": (BARK, cone(0, 7.2, 0.3, 0.06, 5) + cone(3.6, 5.6, 0.1, 0.02, 4, lean=(1.4, 0.3))
                  + cone(4.8, 6.4, 0.08, 0.02, 4, lean=(-1.0, -0.8)), None, []),
}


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
    glb.set_primitive(prim, {"POSITION": pos, "NORMAL": np.repeat(n, 3, axis=0)}, np.arange(len(pos)).reshape(-1, 3))
    return prim


def main():
    glb = Glb(KIT)
    done = 0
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


if __name__ == "__main__":
    main()
