#!/usr/bin/env python3
"""Two lush forests in groves of one kind of wood each, with burnt spots, glades, fallen logs and
mossy stones, and an undergrowth that changes from the edge (bushes, saplings) through the glades
(tall and dry grass, weeds) to the dark core (ferns). Then reeds along the rivers and lakes.

    python tools/forests.py

Run after make_trees.py (which picks the species of the island's other trees) and before
map_windows.py. Each tree gets a trunk collider like the island's others.
"""
import numpy as np
from scipy.spatial import cKDTree

import concept
from add_blocks import save_instances
from add_services import inside, road_mask
from fix_buildings import INSTANCES, SOLIDS, TERRAIN, read_csv, write_csv
from grow_island import CELL, GRID, SPAWN, sampler
from make_trees import burnt
from rework_map import reserved_quads

# name: (concept map pixel of the middle, radius in metres)
FORESTS = {"Northwood": ((250, 415), 430.0), "Southern Woods": ((640, 800), 470.0)}
# groves: broad woods, wet jungle, and dark conifers
GROVES = (
    (("tree_oak", 0.55), ("tree_birch", 0.27), ("tree_sapling", 0.12), ("tree_dead", 0.03), ("tree_pine", 0.03)),
    (("tree_jungle", 0.5), ("tree_tropical", 0.34), ("tree_sapling", 0.12), ("tree_dead", 0.04)),
    (("tree_pine", 0.62), ("tree_fir", 0.26), ("tree_birch", 0.07), ("tree_dead", 0.05)),
)
HIGH = (("tree_pine", 0.45), ("tree_fir", 0.3), ("tree_oak", 0.15), ("tree_dead", 0.05), ("tree_sapling", 0.05))
TRUNK = {"tree_oak": 0.32, "tree_jungle": 0.3, "tree_tropical": 0.3, "tree_birch": 0.18, "tree_pine": 0.26,
         "tree_fir": 0.22, "tree_sapling": 0.08, "tree_dead": 0.22, "tree_burnt": 0.22}
EDGE = (("Fol_bush", 0.5), ("Fol_gl", 0.2), ("Fol_weed", 0.15), ("Fol_fern", 0.15))
GLADE = (("Fol_gl", 0.32), ("Fol_dry", 0.28), ("Fol_weed", 0.22), ("Fol_gm", 0.13), ("Fol_bush", 0.05))
CORE = (("Fol_fern", 0.6), ("Fol_gs", 0.17), ("Fol_bush", 0.15), ("Fol_gm", 0.08))
TREE_GAP, BUSH_GAP = 6.5, 4.5


def noise(x, z, scale, seed):
    """Smooth value noise in 0..1 (a sum of three rotated sine waves)."""
    rng = np.random.default_rng(seed)
    out = 0.0
    for _ in range(3):
        a, p = rng.uniform(0, np.pi), rng.uniform(0, 2 * np.pi)
        out = out + np.sin((x * np.cos(a) + z * np.sin(a)) / scale + p)
    return (out / 3 + 1) / 2


def pick(mix, roll):
    for name, share in mix:
        roll -= share
        if roll < 0:
            return name
    return mix[-1][0]


def main():
    rows = read_csv(INSTANCES)
    solids = read_csv(SOLIDS)
    rng = np.random.default_rng(20261219)
    ground = sampler(np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID))
    roads = road_mask()
    lim = len(roads) - 1
    near_road = lambda x, z: roads[np.clip(np.round(z + SPAWN[1]).astype(int), 0, lim), np.clip(np.round(x + SPAWN[0]).astype(int), 0, lim)]
    built = cKDTree(np.array([(float(r[2]), float(r[4])) for r in rows[1:] if r[0] in "BC"]))
    standing = cKDTree(np.array([(float(s[0]), float(s[1])) for s in solids[1:]]))
    kept_off = reserved_quads()
    count = {}

    for forest, (pixel, radius) in FORESTS.items():
        cx, cz = concept.world(pixel)
        # trees on a jittered grid inside a ragged edge, glades left open
        gx, gz = np.meshgrid(np.arange(-radius, radius, TREE_GAP), np.arange(-radius, radius, TREE_GAP))
        x = cx + gx.ravel() + rng.uniform(-2.2, 2.2, gx.size)
        z = cz + gz.ravel() + rng.uniform(-2.2, 2.2, gx.size)
        edge = radius * (0.7 + 0.3 * noise(x, z, 90.0, 1))
        r = np.hypot(x - cx, z - cz)
        keep = (r < edge) & (noise(x, z, 45.0, 2) > 0.22) & (rng.random(x.size) < np.clip((edge - r) / 60, 0.35, 1))
        x, z = x[keep], z[keep]
        h = ground(x, z)
        slope = np.hypot(ground(x + 3, z) - ground(x - 3, z), ground(x, z + 3) - ground(x, z - 3)) / 6
        ok = (h > 1.2) & (slope < 0.8)
        ok &= built.query(np.c_[x, z])[0] > 14
        ok &= standing.query(np.c_[x, z])[0] > 2.5
        for dx, dz in ((0, 0), (3.5, 0), (-3.5, 0), (0, 3.5), (0, -3.5)):
            ok &= near_road(x + dx, z + dz) == 0
        for q in kept_off:
            ok &= ~inside(q, x, z)
        trees = 0
        for px, pz, py in zip(x[ok], z[ok], h[ok]):
            grove = noise(px, pz, 70.0, 5)
            name = pick(HIGH if py > 50 else GROVES[0 if grove < 0.48 else 1 if grove < 0.68 else 2], rng.random())
            if burnt(px, pz):
                if rng.random() < 0.35:
                    continue
                name = "tree_burnt"
            s = rng.uniform(0.85, 1.35)
            tall = s * rng.uniform(0.9, 1.25)
            rows.append(["T", name, f"{px:.2f}", f"{py:.2f}", f"{pz:.2f}", f"{rng.uniform(0, 6.283):.4f}",
                         f"{s:.2f}", f"{tall:.2f}", f"{s:.2f}"])
            half = TRUNK[name] * s
            solids.append([f"{px:.2f}", f"{pz:.2f}", f"{half:.2f}", f"{half:.2f}", "0.0", f"{py:.2f}", f"{4.0 * tall:.2f}"])
            trees += 1
        # undergrowth: bushes and tall grass, denser in the shade
        gx, gz = np.meshgrid(np.arange(-radius, radius, BUSH_GAP), np.arange(-radius, radius, BUSH_GAP))
        x = cx + gx.ravel() + rng.uniform(-1.8, 1.8, gx.size)
        z = cz + gz.ravel() + rng.uniform(-1.8, 1.8, gx.size)
        inward = radius * (0.7 + 0.3 * noise(x, z, 90.0, 1)) - np.hypot(x - cx, z - cz)
        glade = noise(x, z, 45.0, 2) <= 0.25
        ok = (inward > 0) & (rng.random(x.size) < np.where(glade, 0.85, np.where(inward < 45, 0.8, 0.62)))
        ok &= ~np.array([burnt(*q) for q in zip(x, z)]) | (rng.random(x.size) < 0.12)
        h = ground(x, z)
        ok &= (h > 1.2) & (near_road(x, z) == 0) & (built.query(np.c_[x, z])[0] > 10)
        for q in kept_off:
            ok &= ~inside(q, x, z)
        bushes = 0
        for px, pz, py, deep, open_ in zip(x[ok], z[ok], h[ok], inward[ok], glade[ok]):
            s = rng.uniform(0.9, 1.6)
            rows.append(["F", pick(GLADE if open_ else EDGE if deep < 45 else CORE, rng.random()), f"{px:.2f}", f"{py:.2f}", f"{pz:.2f}",
                         f"{rng.uniform(0, 6.283):.4f}", f"{s:.2f}", f"{s:.2f}", f"{s:.2f}"])
            bushes += 1
        # fallen logs and mossy stones on the forest floor
        extras = 0
        for _ in range(int(radius * radius / 9000)):
            a, d = rng.uniform(0, 2 * np.pi), radius * 0.8 * np.sqrt(rng.random())
            px, pz = cx + np.cos(a) * d, cz + np.sin(a) * d
            if ground(px, pz) > 1.2 and not near_road(px, pz) and built.query((px, pz))[0] > 14:
                name = "Lm_log" if rng.random() < 0.6 else "Lm_rock_m"
                rows.append(["D" if name == "Lm_log" else "P", name, f"{px:.2f}", f"{float(ground(px, pz)) - 0.1:.2f}",
                             f"{pz:.2f}", f"{rng.uniform(0, 6.283):.4f}", "1.000", "1.000", "1.000"])
                extras += 1
        count[forest] = (trees, bushes, extras)

    # reeds in clumps where the rivers and lakes meet soft ground, not on the open beaches
    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    sand = np.fromfile(TERRAIN / "terrain_splat_rgba.bin", np.uint8).reshape(GRID, GRID, 4)[..., 3]
    lines, cols = np.nonzero((heights < 0.0) & (sand < 128))
    x, z = (np.repeat(cols, 24) * CELL - SPAWN[0], np.repeat(lines, 24) * CELL - SPAWN[1])
    x, z = x + rng.uniform(-9, 9, x.size), z + rng.uniform(-9, 9, z.size)
    h = ground(x, z)
    ok = (h > -0.45) & (h < 0.35) & (noise(x, z, 9.0, 6) > 0.45) & (near_road(x, z) == 0) & (built.query(np.c_[x, z])[0] > 9)
    for px, pz, py in zip(x[ok], z[ok], h[ok]):
        s = rng.uniform(0.8, 1.3)
        rows.append(["F", "Fol_reed", f"{px:.2f}", f"{py - 0.05:.2f}", f"{pz:.2f}", f"{rng.uniform(0, 6.283):.4f}", f"{s:.2f}", f"{s:.2f}", f"{s:.2f}"])
    assert ok.sum() > 300, "hardly any reeds"
    print(f"{ok.sum()} clumps of reeds")

    save_instances(rows)
    write_csv(SOLIDS, solids)
    for forest, (trees, bushes, extras) in count.items():
        print(f"{forest}: {trees} trees, {bushes} bushes and tall grass, {extras} logs and stones")
    assert all(t > 2500 and b > 4000 for t, b, _ in count.values()), "a forest came out thin"


if __name__ == "__main__":
    main()
