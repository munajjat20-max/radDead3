#!/usr/bin/env python3
"""The kit's plants: trees, bushes, ferns, grasses and reeds, all low-poly solid shapes sharing one
material, and which species each placed tree of the island is.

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
ICO = np.array([(-1, GOLD, 0), (1, GOLD, 0), (-1, -GOLD, 0), (1, -GOLD, 0), (0, -1, GOLD), (0, 1, GOLD),
                (0, -1, -GOLD), (0, 1, -GOLD), (GOLD, 0, -1), (GOLD, 0, 1), (-GOLD, 0, -1), (-GOLD, 0, 1)]) / 1.902
FACES = np.array([(0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11), (1, 5, 9), (5, 11, 4), (11, 10, 2),
                  (10, 7, 6), (7, 1, 8), (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9), (4, 9, 5), (2, 4, 11),
                  (6, 2, 10), (8, 6, 7), (9, 8, 1)])
BARK, BIRCH_BARK, GREY, CHAR = (0.075, 0.050, 0.032), (0.42, 0.41, 0.37), (0.130, 0.115, 0.095), (0.012, 0.011, 0.011)
PINE, FIR, OAK, BIRCH = (0.022, 0.048, 0.024), (0.018, 0.042, 0.031), (0.052, 0.070, 0.022), (0.104, 0.098, 0.034)
JUNGLE, TROPICAL, SAPLING, PALM = (0.022, 0.066, 0.024), (0.036, 0.078, 0.022), (0.092, 0.118, 0.032), (0.062, 0.104, 0.030)
FERN, GRASS, STRAW, REED = (0.050, 0.088, 0.022), (0.066, 0.094, 0.028), (0.185, 0.145, 0.066), (0.110, 0.112, 0.044)


# shared with the landmark scripts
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


# woods that burnt down, (x, z, radius) in game metres; the ground is charred there (nature_ground.py)
BURNS = [(-760.0, -430.0, 95.0), (1190.0, 1150.0, 110.0), (800.0, 880.0, 70.0), (1830.0, -900.0, 120.0)]


class Plant:
    """One plant for the leaf material (`src/grass/leaves.rs`). Colours are in the corners, so all
    plants share one material and a whole square of forest is one draw. Colour alpha = how many
    metres the wind moves the corner; texture u = 0 bark, 0.5 blade, 1 leafy crown."""

    def __init__(self, seed):
        self.rng = np.random.default_rng(seed)
        self.pos, self.nrm, self.uv, self.col, self.tris = [], [], [], [], []

    def add(self, pos, nrm, colours, sway, kind, tris):
        base = len(self.pos)
        pos, nrm = np.asarray(pos, float), np.asarray(nrm, float)
        self.pos += list(pos)
        self.nrm += list(nrm / np.maximum(np.linalg.norm(nrm, axis=1, keepdims=True), 1e-9))
        self.uv += [(kind, 0.0)] * len(pos)
        self.col += [(*c, w) for c, w in zip(np.broadcast_to(colours, pos.shape), np.broadcast_to(sway, len(pos)))]
        self.tris += list(np.asarray(tris) + base)

    def limb(self, a, b, r0, r1, colour, sides=5, sway=(0.0, 0.0)):
        """A tapered round piece of wood from `a` to `b`, darker at the root."""
        a, b = np.asarray(a, float), np.asarray(b, float)
        along = (b - a) / np.linalg.norm(b - a)
        side = np.cross(along, (0.0, 0.0, 1.0) if abs(along[2]) < 0.9 else (1.0, 0.0, 0.0))
        side /= np.linalg.norm(side)
        other = np.cross(along, side)
        t = np.arange(sides) * 2 * np.pi / sides
        ring = np.cos(t)[:, None] * side + np.sin(t)[:, None] * other
        k = np.arange(sides)
        n = (k + 1) % sides
        tris = np.r_[np.c_[k, k + sides, n], np.c_[n, k + sides, n + sides]]
        shade = np.r_[np.full(sides, 0.7), np.full(sides, 1.0)][:, None]
        self.add(np.r_[a + ring * r0, b + ring * r1], np.r_[ring, ring], np.array(colour) * shade,
                 np.repeat(sway, sides), 0.0, tris)

    def skirt(self, y, drop, radius, colour, points, sway, turn=0.0):
        """One tier of a conifer: a star of drooping boughs, dark in under the next tier."""
        t = np.arange(2 * points) * np.pi / points + turn
        r = np.where(np.arange(2 * points) % 2 == 0, radius, radius * 0.62) * self.rng.uniform(0.86, 1.12, 2 * points)
        low = y - drop * np.where(np.arange(2 * points) % 2 == 0, 1.0, 0.72)
        rim = np.c_[np.cos(t) * r, low, np.sin(t) * r]
        k = np.arange(2 * points)
        shade = np.r_[0.45, np.where(k % 2 == 0, 1.25, 0.75)][:, None]
        self.add(np.r_[[(0, y, 0)], rim], np.r_[[(0, 1, 0)], np.c_[np.cos(t), np.full(2 * points, 0.7), np.sin(t)]],
                 np.array(colour) * shade, np.r_[sway * 0.3, np.full(2 * points, sway)], 1.0,
                 np.c_[np.zeros_like(k), (k + 1) % (2 * points), k] + np.array([0, 1, 1]))

    def clump(self, centre, radii, colour, sway, light=(0.42, 1.25)):
        """A lumpy ball of leaves, lit from above and dark underneath."""
        lumps = self.rng.uniform(0.78, 1.22, (12, 1))
        v = ICO * lumps
        spin = self.rng.uniform(0, 2 * np.pi)
        v = v @ np.array([(np.cos(spin), 0, np.sin(spin)), (0, 1, 0), (-np.sin(spin), 0, np.cos(spin))])
        shade = light[0] + (light[1] - light[0]) * np.clip(v[:, 1:2] * 0.55 + 0.5, 0, 1)
        tint = self.rng.uniform(0.86, 1.14, 3)
        self.add(v * radii + centre, v + (0, 0.35, 0), np.array(colour) * shade * tint, sway, 1.0, FACES)

    def blade(self, root, lean, height, width, colour, sway, parts=2):
        """A leaf of grass, fern or reed that bends over: `parts` pieces, the last a point."""
        root, lean = np.asarray(root, float), np.asarray(lean, float)
        side = np.array((-lean[2], 0.0, lean[0]))
        side = side / max(np.linalg.norm(side), 1e-6) * width / 2
        rows = []
        for i in range(parts):
            f = i / parts
            mid = root + lean * f ** 1.6 + (0, height * (1 - (1 - f) ** 1.5), 0)
            rows += [mid - side * (1 - 0.35 * f), mid + side * (1 - 0.35 * f)]
        rows.append(root + lean + (0, height * (1.0 if parts == 1 else 0.86), 0))
        tris = [t for i in range(parts - 1) for t in ((2 * i, 2 * i + 1, 2 * i + 2), (2 * i + 1, 2 * i + 3, 2 * i + 2))]
        tris.append((2 * parts - 2, 2 * parts - 1, 2 * parts))
        f = np.r_[np.repeat(np.arange(parts) / parts, 2), 1.0]
        self.add(rows, np.tile((0.0, 1.0, 0.0), (len(rows), 1)), np.array(colour) * (0.4 + 0.8 * f)[:, None], sway * f ** 1.5, 0.5, tris)

    def tuft(self, count, height, spread, width, colours, sway, bend=0.35, parts=1):
        for i in range(count):
            a, r = self.rng.uniform(0, 2 * np.pi), spread * np.sqrt(self.rng.uniform())
            tall = height * self.rng.uniform(0.55, 1.0)
            out = np.array((np.cos(a), 0.0, np.sin(a)))
            self.blade(out * r, out * tall * bend * self.rng.uniform(0.5, 1.3), tall, width,
                       np.array(colours[i % len(colours)]) * self.rng.uniform(0.8, 1.2), sway, parts)


def conifer(p, height, radius, tiers, colour, trunk):
    p.limb((0, 0, 0), (0, height * 0.55, 0), trunk, trunk * 0.45, BARK)
    for i in range(tiers):
        f = i / tiers
        p.skirt(height * (0.42 + 0.58 * (i + 1) / tiers), height * 0.30 * (1 - 0.35 * f), radius * (1 - f) ** 0.8, colour, 5 if i < 2 else 4,
                0.05 + 0.13 * f, turn=i * 0.9)


def broadleaf(p, bark, trunk, fork, limbs, clumps, colour):
    """`limbs` = ends of the main boughs from the top of the trunk, `clumps` = (centre, radii)."""
    p.limb((0, 0, 0), (0, 0.9, 0), trunk * 1.7, trunk, bark)
    p.limb((0, 0.9, 0), fork, trunk, trunk * 0.7, bark, sway=(0.0, 0.03))
    for end in limbs:
        p.limb(fork, end, trunk * 0.5, trunk * 0.2, bark, sides=3, sway=(0.03, 0.08))
    for i, (centre, radii) in enumerate(clumps):
        p.clump(centre, radii, colour, 0.12, light=(0.32, 1.25) if i == 0 else (0.42, 1.3))


def snag(p, bark, height):
    """A dead tree: a kinked trunk and broken boughs."""
    lean = p.rng.uniform(-0.5, 0.5, 2)
    top = np.array((lean[0], height * 0.62, lean[1]))
    p.limb((0, 0, 0), top, 0.30, 0.15, bark)
    p.limb(top, top * (1.4, 1.0, -0.6) + (0, height * 0.38, 0), 0.15, 0.03, bark, sides=4, sway=(0, 0.05))
    for k in range(5):
        a, f = k * 2.4 + p.rng.uniform(-0.4, 0.4), 0.45 + 0.11 * k
        root = top * f / 0.98
        n = p.rng.uniform(0.9, 2.0)
        p.limb(root, root + (np.cos(a) * n, n * 0.55, np.sin(a) * n), 0.07, 0.015, bark, sides=3, sway=(0, 0.04))


def palm(p):
    p.limb((0, 0, 0), (0.25, 2.5, 0), 0.26, 0.19, GREY)
    p.limb((0.25, 2.5, 0), (0.70, 5.0, 0), 0.19, 0.16, GREY, sway=(0, 0.05))
    p.limb((0.70, 5.0, 0), (1.25, 7.0, 0), 0.16, 0.13, GREY, sway=(0.05, 0.14))
    top = np.array((1.25, 6.95, 0.0))
    for i in range(11):    # fronds, the old ones hanging and brown
        a = i * 2.4
        out, old = np.array((np.cos(a), 0, np.sin(a))), i >= 8
        side = np.array((-out[2], 0, out[0])) * 0.34
        up, reach = (0.75, 2.9) if not old else (-0.1, 1.7)
        mid, tip = top + out * reach * 0.5 + (0, up, 0), top + out * reach + (0, up - (1.5 if not old else 1.4), 0)
        c = np.array(STRAW if old else PALM)
        ridge = mid + (0, 0.14, 0)
        p.add([top, mid - side, ridge, mid + side, tip], np.tile((0, 1, 0), (5, 1)) + out * 0.3,
              c * np.array([0.5, 0.75, 1.2, 0.75, 1.1])[:, None], (0.14, 0.2, 0.2, 0.2, 0.32), 0.5,
              [(0, 1, 2), (0, 2, 3), (1, 4, 2), (2, 4, 3)])


def fern(p):
    for i in range(8):
        a = i * 2 * np.pi / 8 + p.rng.uniform(-0.2, 0.2)
        n = p.rng.uniform(0.5, 0.8)
        out = np.array((np.cos(a), 0, np.sin(a)))
        side = np.array((-out[2], 0, out[0]))
        mid = out * n * 0.45 + (0, n * 0.95, 0)
        p.add([(0, 0.02, 0), mid - side * 0.13, mid + side * 0.13, out * n * 1.1 + (0, n * 0.72, 0)], np.tile((0, 1, 0), (4, 1)),
              np.array(FERN) * np.array([0.3, 0.9, 0.7, 1.3])[:, None], (0, 0.03, 0.03, 0.06), 0.5, [(0, 1, 2), (1, 3, 2)])


def bush(p):
    for x, y, z, r in ((0, 0.45, 0, 0.62), (0.55, 0.36, -0.3, 0.48), (-0.35, 0.34, -0.45, 0.44)):
        p.clump((x, y, z), (r, r * 0.85, r), (0.040, 0.064, 0.020), 0.04, light=(0.3, 1.25))
    p.tuft(9, 0.95, 0.5, 0.09, [(0.060, 0.080, 0.026)], 0.06, bend=0.5)


def reeds(p):
    p.tuft(20, 1.7, 0.45, 0.045, [REED, REED, STRAW], 0.16, bend=0.16)
    for i in range(4):    # the brown heads
        a, r = p.rng.uniform(0, 2 * np.pi), 0.35 * p.rng.uniform(0.3, 1)
        x, z, h = np.cos(a) * r, np.sin(a) * r, p.rng.uniform(1.35, 1.7)
        p.blade((x, 0, z), (0.001, 0, 0), h, 0.02, REED, 0.14, parts=1)
        p.limb((x, h, z), (x, h + 0.2, z), 0.03, 0.025, (0.060, 0.030, 0.014), sides=3, sway=(0.14, 0.17))


def weeds(p):
    p.tuft(16, 0.5, 0.35, 0.05, [GRASS, FERN], 0.05, parts=1)
    p.tuft(7, 0.85, 0.3, 0.05, [(0.24, 0.22, 0.17), (0.20, 0.13, 0.035)], 0.08, bend=0.15)


# name: (seed, builder)
TREES = {
    "tree_pine": (1, lambda p: conifer(p, 12.0, 2.7, 5, PINE, 0.30)),
    "tree_fir": (2, lambda p: conifer(p, 8.0, 1.9, 4, FIR, 0.22)),
    "tree_oak": (3, lambda p: broadleaf(p, BARK, 0.32, (0.1, 3.0, 0), [(1.5, 4.1, 0.6), (-1.4, 4.3, -0.7)],
                                        [((0, 5.1, 0), (2.1, 1.6, 2.1)), ((1.7, 4.2, 0.8), (1.5, 1.1, 1.5)), ((-1.5, 4.5, -0.9), (1.5, 1.2, 1.5))], OAK)),
    "tree_birch": (4, lambda p: broadleaf(p, BIRCH_BARK, 0.12, (0.15, 4.2, 0.1), [],
                                          [((0.2, 5.6, 0), (1.1, 1.7, 1.1)), ((-0.45, 4.2, 0.4), (0.85, 1.0, 0.85)), ((0.6, 3.6, -0.3), (0.7, 0.7, 0.7))], BIRCH)),
    "tree_dead": (5, lambda p: snag(p, GREY, 7.4)),
    "tree_burnt": (6, lambda p: snag(p, CHAR, 6.6)),
    "tree_tropical": (7, lambda p: broadleaf(p, GREY, 0.28, (0.2, 7.4, 0), [(1.7, 8.6, -1.0), (-1.7, 8.7, 1.0)],
                                             [((0, 9.6, 0), (2.9, 1.2, 2.9)), ((1.9, 8.7, -1.2), (1.8, 0.85, 1.8)), ((-1.9, 8.9, 1.2), (1.7, 0.85, 1.7))], TROPICAL)),
    "tree_jungle": (8, lambda p: broadleaf(p, BARK, 0.26, (0.0, 4.2, 0.2), [(1.5, 4.9, 0.7)],
                                           [((0, 5.9, 0), (2.2, 1.6, 2.2)), ((1.7, 4.8, 0.8), (1.4, 1.1, 1.4)), ((-1.3, 3.8, -0.9), (1.3, 1.1, 1.3))], JUNGLE)),
    "tree_sapling": (9, lambda p: (p.limb((0, 0, 0), (0.05, 1.8, 0), 0.07, 0.03, BARK, sides=3),
                                   p.clump((0, 2.1, 0), (0.7, 0.9, 0.7), SAPLING, 0.12))),
    "tree_palm": (10, palm),
    "Fol_bush": (11, bush),
    "Fol_gl": (12, lambda p: p.tuft(38, 1.05, 0.45, 0.07, [GRASS, GRASS, STRAW], 0.10)),
    "Fol_gm": (13, lambda p: p.tuft(34, 0.7, 0.4, 0.07, [GRASS, GRASS, GRASS, STRAW], 0.06)),
    "Fol_gs": (14, lambda p: p.tuft(22, 0.42, 0.35, 0.06, [GRASS, FERN], 0.04)),
    "Fol_dry": (15, lambda p: p.tuft(34, 0.95, 0.5, 0.06, [STRAW, STRAW, (0.115, 0.095, 0.048)], 0.10)),
    "Fol_fern": (16, fern),
    "Fol_reed": (17, reeds),
    "Fol_weed": (18, weeds),
}
# kinds drawn as far trees (`far_trees.bin`); a palm, sapling or dead tree is not worth one
FAR = {"tree_pine": 0, "tree_fir": 1, "tree_oak": 2, "tree_birch": 3, "tree_tropical": 4, "tree_jungle": 5}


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


def burnt(x, z):
    return any(np.hypot(x - a, z - b) < r for a, b, r in BURNS)


def plant():
    """Gives every placed tree but the dead ones the species of its place."""
    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    water = distance_transform_edt(heights > 0) * CELL
    bends = concept.world(RIVER_PICTURE)
    river = np.concatenate([np.linspace(a, b, 40) for a, b in zip(bends, bends[1:])])
    rows = read_csv(INSTANCES)
    trees = [r for r in rows[1:] if r[0] == "T" and r[1] not in ("tree_dead", "tree_burnt", "tree_palm")]    # resort palms stay
    at = np.array([(float(r[2]), float(r[4])) for r in trees])
    col = np.clip(np.round((at[:, 0] + SPAWN[0]) / CELL).astype(int), 0, GRID - 1)
    line = np.clip(np.round((at[:, 1] + SPAWN[1]) / CELL).astype(int), 0, GRID - 1)
    to_river = cKDTree(river).query(at)[0]
    rolls = np.modf(np.abs(np.sin(at @ (12.9898, 78.233)) * 43758.5453))[0]
    count = Counter()
    for k, row in enumerate(trees):
        row[1] = species(*at[k], heights[line[k], col[k]], water[line[k], col[k]], to_river[k], rolls[k])
        if burnt(*at[k]) and rolls[k] < 0.85:
            row[1] = "tree_burnt"
        count[row[1]] += 1
    save_instances(rows)
    print(dict(count))


def leaf_material(glb):
    """The one material of every plant. The game swaps it for the swaying one by its name."""
    mats = glb.doc["materials"]
    for i, m in enumerate(mats):
        if m.get("name") == "Veg_leaf":
            return i
    mats.append({"name": "Veg_leaf", "doubleSided": True,
                 "pbrMetallicRoughness": {"baseColorFactor": [1.0, 1.0, 1.0, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.95}})
    return len(mats) - 1


def main():
    glb = Glb(KIT)
    leaf = leaf_material(glb)
    names = {n.get("name"): n for n in glb.doc["nodes"]}
    for name, (seed, build) in TREES.items():
        if name not in names:    # a new kind gets a node
            glb.doc["meshes"].append({"name": name, "primitives": []})
            glb.doc["nodes"].append({"name": name, "mesh": len(glb.doc["meshes"]) - 1})
            glb.doc["scenes"][glb.doc.get("scene", 0)]["nodes"].append(len(glb.doc["nodes"]) - 1)
            names[name] = glb.doc["nodes"][-1]
        plant_ = Plant(seed)
        build(plant_)
        pos = np.array(plant_.pos)
        prim = {"attributes": {}, "material": leaf}
        glb.set_primitive(prim, {"POSITION": pos, "NORMAL": np.array(plant_.nrm), "TEXCOORD_0": np.array(plant_.uv),
                                 "COLOR_0": np.array(plant_.col)}, np.array(plant_.tris))
        glb.doc["meshes"][names[name]["mesh"]]["primitives"] = [prim]
        assert np.abs(pos[:, [0, 2]]).max() < 5.0, f"{name} reaches too far from its origin"
        assert len(plant_.tris) <= (120 if name.startswith("tree_") else 90), f"{name} has {len(plant_.tris)} triangles"
        print(f"{name}: {len(plant_.tris)} triangles, {len(pos)} corners")
    compact(glb)
    glb.save(KIT)
    plant()


if __name__ == "__main__":
    main()
