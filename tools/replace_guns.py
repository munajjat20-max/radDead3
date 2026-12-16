#!/usr/bin/env python3
"""Rebuilds the AK-47, M1911, Glock 19, P90 and UMP9 so that no Sketchfab Standard model is needed.

    python tools/replace_guns.py polygonal_modern_weapons_collection_1.glb [out_dir]

The AK, 1911 and P90 are cut out of "Polygonal Modern Weapons Collection 1" by Aligned Games
(CC BY 4.0, the same source as the M4, shotgun and AWM). The collection has no Glock and no UMP,
so those two are our own shapes, painted from the collection's palette.

Gun space: origin at the shooting-hand grip, muzzle toward -z, y up, metres. Each magazine is
its own file with the same origin. Sight tops are listed in `tools/sight_line.py`.
"""

import sys
from pathlib import Path

import numpy as np

from glb_edit import Glb

OUT = Path(__file__).resolve().parent.parent / "crates/zs_game/assets/models"

# name: (box holding the whole gun, box holding only the magazine) as (x0, x1, y0, y1) in the
# collection's own space, where its muzzles point toward -x; then metres per unit and the offset.
CUTS = {
    "wpn_ak47": ((-2712, -2430, -665, -565), (-2608, -2560, -662, -590), 0.00319, (-0.002, 1.928, 8.116)),
    "wpn_m1911": ((668, 736, 1162, 1208), (710, 735, 1164, 1195), 0.00362, (0.0, -4.290, -2.610)),
    "wpn_p90": ((-2178, -2020, 745, 805), (-2140, -2055, 779, 790), 0.00334, (-0.001, -2.533, 7.072)),
}

# Palette spots (u, v) in the collection's texture.
METAL, DARK, POLY = (0.03, 0.75), (0.03, 0.97), (0.03, 0.86)


def world_matrix(doc, index):
    parents = {c: i for i, n in enumerate(doc["nodes"]) for c in n.get("children", [])}
    total = np.eye(4)
    while index is not None:
        total = np.array(doc["nodes"][index].get("matrix", np.eye(4).flatten())).reshape(4, 4).T @ total
        index = parents.get(index)
    return total


def load_collection(path):
    """Every triangle of the collection: positions, normals, uvs, and the loose part it is in."""
    glb = Glb(path)
    pos, nor, uv = [], [], []
    for i, node in enumerate(glb.doc["nodes"]):
        if "mesh" not in node:
            continue
        m = world_matrix(glb.doc, i)
        for prim in glb.doc["meshes"][node["mesh"]]["primitives"]:
            a, tris = glb.primitive_arrays(prim)
            pos.append((a["POSITION"] @ m[:3, :3].T + m[:3, 3])[tris])
            n = a["NORMAL"] @ np.linalg.inv(m[:3, :3])
            nor.append((n / np.linalg.norm(n, axis=1, keepdims=True))[tris])
            uv.append(a["TEXCOORD_0"][tris])
    pos, nor, uv = map(np.concatenate, (pos, nor, uv))
    # Triangles that share a corner are one part.
    _, corner = np.unique(pos.reshape(-1, 3).round(2), axis=0, return_inverse=True)
    corner = corner.reshape(-1, 3)
    parent = list(range(corner.max() + 1))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for a, b, c in corner:
        parent[root(b)] = root(a)
        parent[root(c)] = root(a)
    part = np.array([root(c[0]) for c in corner])
    view = glb.doc["bufferViews"][glb.doc["images"][0]["bufferView"]]
    start = view.get("byteOffset", 0)
    return pos, nor, uv, part, bytes(glb.bin[start:start + view["byteLength"]])


def inside(pos, part, box):
    """Triangles of the parts that lie wholly in `box`."""
    x0, x1, y0, y1 = box
    ok = ((pos[..., 0] >= x0) & (pos[..., 0] <= x1) & (pos[..., 1] >= y0) & (pos[..., 1] <= y1)).all(1)
    return ~np.isin(part, part[~ok]) & (np.abs(pos[..., 2]).max(1) < 20)


def cut(pos, nor, uv, part, name):
    """(gun, magazine) triangles of a collection gun, turned into gun space."""
    box, mag_box, scale, offset = CUTS[name]
    whole, mag = inside(pos, part, box), inside(pos, part, mag_box)
    if not mag.any() or not (whole & ~mag).any():
        raise SystemExit(f"{name}: boxes picked nothing; is this the right collection file?")
    turn = np.array([[0, 0, -1], [0, 1, 0], [1, 0, 0]])  # muzzle -x -> -z
    out = []
    for mask in (whole & ~mag, mag):
        out.append([pos[mask] @ turn.T * scale + offset, nor[mask] @ turn.T, uv[mask]])
    return out


def prism(profile, half_width, colour, x=0.0):
    """A flat-shaded slab: the convex (z, y) `profile` given `half_width` either side of `x`."""
    n = len(profile)
    a = [(x - half_width, y, z) for z, y in profile]
    b = [(x + half_width, y, z) for z, y in profile]
    tris = [(a[0], a[i], a[i + 1]) for i in range(1, n - 1)] + [(b[0], b[i + 1], b[i]) for i in range(1, n - 1)]
    for i in range(n):
        j = (i + 1) % n
        tris += [(a[i], b[i], b[j]), (a[i], b[j], a[j])]
    pos = np.array(tris, dtype=float)
    centre = np.array(a + b).mean(0)
    normal = np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0])
    flip = (normal * (pos.mean(1) - centre)).sum(1) < 0
    pos[flip] = pos[flip][:, [0, 2, 1]]
    normal[flip] *= -1
    normal /= np.linalg.norm(normal, axis=1, keepdims=True)
    return [pos, np.repeat(normal[:, None], 3, 1), np.tile(np.array(colour, dtype=float), (len(pos), 3, 1))]


def box(z0, z1, y0, y1, half_width, colour, x=0.0):
    return prism([(z0, y0), (z1, y0), (z1, y1), (z0, y1)], half_width, colour, x)


def join(*shapes):
    return [np.concatenate([s[i] for s in shapes]) for i in range(3)]


def glock():
    gun = join(
        prism([(-0.148, 0.039), (0.035, 0.039), (0.035, 0.068), (-0.144, 0.068), (-0.148, 0.063)], 0.012, METAL),  # slide
        box(-0.1495, -0.147, 0.047, 0.056, 0.0045, DARK),                                                # bore
        box(-0.138, 0.028, 0.022, 0.039, 0.0108, POLY),                                                  # frame
        prism([(-0.022, 0.026), (0.012, 0.026), (0.033, -0.052), (-0.002, -0.057)], 0.0112, POLY),       # grip
        prism([(0.008, 0.022), (0.034, 0.032), (0.028, 0.040), (0.006, 0.036)], 0.0095, POLY),           # beavertail
        box(-0.050, -0.045, 0.000, 0.024, 0.004, POLY),                                                 # guard front
        box(-0.050, -0.012, -0.001, 0.004, 0.004, POLY),                                                # guard base
        prism([(-0.033, 0.024), (-0.027, 0.024), (-0.024, 0.008), (-0.029, 0.008)], 0.002, DARK),        # trigger
        *[box(z, z + 0.003, 0.043, 0.065, 0.0123, DARK) for z in (0.008, 0.015, 0.022)],                 # serrations
        box(0.0112, 0.0192, 0.068, 0.0716, 0.0022, DARK, x=-0.0045),                                    # rear notch
        box(0.0112, 0.0192, 0.068, 0.0716, 0.0022, DARK, x=0.0045),
        box(-0.1390, -0.1320, 0.068, 0.0711, 0.0016, DARK),                                             # front post
    )
    mag = join(
        prism([(-0.016, 0.020), (0.008, 0.020), (0.025, -0.052), (-0.001, -0.054)], 0.0072, DARK),
        prism([(-0.004, -0.0550), (0.034, -0.0505), (0.035, -0.0590), (-0.004, -0.0630)], 0.0118, DARK),  # floorplate
    )
    return gun, mag


def ump():
    gun = join(
        box(-0.285, 0.070, 0.048, 0.112, 0.017, POLY),                                                   # receiver
        box(-0.385, -0.285, 0.040, 0.106, 0.019, POLY),                                                  # handguard
        box(-0.372, -0.292, 0.032, 0.040, 0.014, DARK),                                                  # lower rail
        box(-0.414, -0.385, 0.066, 0.088, 0.010, METAL),                                                 # barrel
        box(-0.300, 0.040, 0.112, 0.121, 0.008, METAL),                                                  # top rail
        *[box(z, z + 0.008, 0.121, 0.125, 0.009, DARK) for z in np.arange(-0.290, 0.020, 0.022)],
        *[box(z, z + 0.014, 0.062, 0.090, 0.0196, DARK) for z in (-0.368, -0.338, -0.308)],              # vents
        box(-0.130, -0.075, 0.078, 0.100, 0.0176, DARK),                                                 # ejection port
        prism([(-0.232, 0.050), (-0.160, 0.050), (-0.166, 0.020), (-0.226, 0.020)], 0.0135, POLY),       # magazine well
        prism([(-0.055, 0.050), (-0.012, 0.050), (0.018, -0.050), (-0.026, -0.065)], 0.0130, POLY),       # grip
        box(-0.128, -0.120, 0.006, 0.050, 0.004, POLY),                                                  # trigger guard
        box(-0.128, -0.040, 0.004, 0.011, 0.004, POLY),
        prism([(-0.088, 0.050), (-0.080, 0.050), (-0.076, 0.020), (-0.082, 0.020)], 0.003, DARK),        # trigger
        box(0.070, 0.270, 0.088, 0.110, 0.011, POLY),                                                    # stock, top bar
        prism([(0.070, 0.050), (0.070, 0.068), (0.255, 0.014), (0.255, -0.004)], 0.008, POLY),           # stock, brace
        box(0.255, 0.276, -0.010, 0.110, 0.015, DARK),                                                   # butt plate
        box(-0.033, -0.025, 0.121, 0.153, 0.0022, DARK, x=-0.0050),                                      # rear notch
        box(-0.033, -0.025, 0.121, 0.153, 0.0022, DARK, x=0.0050),
        box(-0.362, -0.342, 0.106, 0.130, 0.006, DARK),                                                  # front sight base
        box(-0.355, -0.347, 0.130, 0.1606, 0.0018, DARK),                                                # front post
    )
    mag = join(
        prism([(-0.215, 0.051), (-0.168, 0.051), (-0.190, -0.040), (-0.237, -0.040)], 0.0100, DARK),
        prism([(-0.237, -0.040), (-0.190, -0.040), (-0.236, -0.119), (-0.280, -0.111)], 0.0100, DARK),
        prism([(-0.280, -0.111), (-0.236, -0.119), (-0.240, -0.126), (-0.284, -0.118)], 0.0112, METAL),  # floorplate
    )
    return gun, mag


def write(path, name, shape, png):
    pos, nor, uv = shape
    glb = Glb.__new__(Glb)
    glb.bin = bytearray(png)
    glb.doc = {
        "asset": {"version": "2.0", "generator": "RadDead tools/replace_guns.py"},
        "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": name, "mesh": 0}],
        "buffers": [{"byteLength": 0}], "accessors": [],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": len(png)}],
        "images": [{"mimeType": "image/png", "bufferView": 0}],
        "samplers": [{"magFilter": 9728, "minFilter": 9728}],
        "textures": [{"source": 0, "sampler": 0}],
        "materials": [{"name": "RD_gun", "pbrMetallicRoughness": {
            "baseColorTexture": {"index": 0}, "metallicFactor": 0.15, "roughnessFactor": 0.65}}],
    }
    prim = {"attributes": {}, "material": 0}
    glb.set_primitive(prim, {"POSITION": pos.reshape(-1, 3), "NORMAL": nor.reshape(-1, 3), "TEXCOORD_0": uv.reshape(-1, 2)},
                      np.arange(pos.shape[0] * 3))
    glb.doc["meshes"] = [{"name": name, "primitives": [prim]}]
    glb.save(path)


def main(args):
    if not args:
        raise SystemExit(__doc__)
    out = Path(args[1]) if len(args) > 1 else OUT
    pos, nor, uv, part, png = load_collection(args[0])
    guns = {name: cut(pos, nor, uv, part, name) for name in CUTS}
    guns["wpn_g19"], guns["wpn_ump9"] = glock(), ump()
    for name, (gun, mag) in guns.items():
        for stem, shape in ((name, gun), (f"{name}_mag", mag)):
            write(out / f"{stem}.glb", stem, shape, png)
            lo, hi = shape[0].reshape(-1, 3).min(0), shape[0].reshape(-1, 3).max(0)
            assert np.abs([lo, hi]).max() < 0.6, f"{stem}: not gun sized {lo} {hi}"
            print(f"{stem}: {len(shape[0])} triangles, {np.round(lo, 3)} to {np.round(hi, 3)}")


if __name__ == "__main__":
    main(sys.argv[1:])
