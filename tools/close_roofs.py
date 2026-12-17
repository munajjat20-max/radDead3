#!/usr/bin/env python3
"""Closes the gap between the 2.5 m walls and the pitched roofs of the kit houses.

    python tools/close_roofs.py

The R2 houses have flat-topped walls under sloped roofs, which left the gables and the high side
open to the sky. This measures the roof's underside along the four outer walls and adds wall up
to it, in the house's own wall material. Safe to run twice. Run it after `fix_buildings.py`.
"""

from pathlib import Path

import numpy as np

from glb_edit import Glb

ASSETS = Path(__file__).resolve().parent.parent / "crates" / "zs_game" / "assets" / "models"
WALL_TOP = 2.5
INSET, THICK = 0.11, 0.3   # walls stand this far in from the mesh bounds, and are this thick
STEP = 0.25      # column width along the wall
RISE = 0.1       # height of the cells tested for an opening
UV_WIDTH, UV_HEIGHT = 2.5, 3.0   # metres per texture repeat, as restyle_assets.py maps walls
MARK = "gables_closed"
NOT_WALL = ("foundation", "roof", "trim", "Glass")


def hits(tris, origin, direction):
    """Distances along the ray at which it crosses a triangle (either side)."""
    e1, e2 = tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0]
    p = np.cross(direction, e2)
    det = (e1 * p).sum(1)
    ok = np.abs(det) > 1e-9
    det = np.where(ok, det, 1.0)
    t = origin - tris[:, 0]
    u = (t * p).sum(1) / det
    q = np.cross(t, e1)
    v = q @ direction / det
    d = (e2 * q).sum(1) / det
    return d[ok & (u >= -1e-6) & (v >= -1e-6) & (u + v <= 1 + 1e-6) & (d > 0)]


def quad(out, p, n, along):
    """Adds the quad `p` (four corners) facing `n`; `along` is the axis the texture runs on."""
    pos, nrm, uv, tris = out
    base = len(pos)
    for corner in p:
        pos.append(corner)
        nrm.append(n)
        uv.append((corner[along] / UV_WIDTH, -corner[1] / UV_HEIGHT))
    tris += [(base, base + 1, base + 2), (base, base + 2, base + 3)]


def close(glb, name):
    mesh = glb.doc["meshes"][glb.doc["nodes"][glb.node(name)]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        return 0.0
    materials = [m["name"] for m in glb.doc["materials"]]
    every, wall = [], None
    for prim in mesh["primitives"]:
        attrs, tris = glb.primitive_arrays(prim)
        every.append(attrs["POSITION"][tris])
        if wall is None and not any(w in materials[prim["material"]] for w in NOT_WALL):
            wall = prim["material"]
    every = np.concatenate(every).astype(float)
    if wall is None:
        return 0.0
    lo, hi = every.reshape(-1, 3).min(0), every.reshape(-1, 3).max(0)
    hx, hz = min(-lo[0], hi[0]) - INSET, min(-lo[2], hi[2]) - INSET
    # Only walls, boards and panes count as closing a gap; the slope of the roof does not.
    normals = np.cross(every[:, 1] - every[:, 0], every[:, 2] - every[:, 0])
    upright = every[np.abs(normals[:, 1]) <= 0.5 * np.linalg.norm(normals, axis=1)]
    out = ([], [], [], [])
    area = 0.0
    # (axis the wall runs along, fixed axis, outer face position, half length)
    for along, across, face, half in ((0, 2, -hz, hx), (0, 2, hz, hx), (2, 0, -hx, hz), (2, 0, hx, hz)):
        side = np.sign(face)
        inner = face - side * THICK
        outward = np.zeros(3)
        outward[across] = side
        count = int(np.ceil(2 * half / STEP))
        edges = np.linspace(-half, half, count + 1)
        for u0, u1 in zip(edges[:-1], edges[1:]):
            # Look at the middle of the column: the roof above it, then what is open below that.
            point = np.zeros(3)
            point[along], point[across], point[1] = (u0 + u1) / 2 + 0.003, (face + inner) / 2, WALL_TOP + 0.02
            # Take the higher of the two faces: a sloped roof leaves a slit on the outer one.
            found = []
            for at in (face - side * 0.01, inner + side * 0.01):
                point[across] = at
                up = hits(every, point, np.array([0.0, 1.0, 0.0]))
                if len(up):
                    found.append(point[1] + up.min())
            if not found:
                continue
            roof = max(found)
            point[across] = (face + inner) / 2
            runs = []
            for y in np.arange(WALL_TOP, roof - 1e-3, RISE):
                top = min(y + RISE, roof)
                start = point - outward * (THICK + 0.1)
                start[1] = (y + top) / 2
                reached = hits(upright, start, outward)
                if len(reached) and reached.min() < 2 * THICK + 0.1:
                    continue
                if runs and abs(runs[-1][1] - y) < 1e-6:
                    runs[-1][1] = top
                else:
                    runs.append([y, top])
            for y0, y1 in runs:
                area += (u1 - u0) * (y1 - y0)
                for at, facing in ((face, side), (inner, -side)):
                    corners = []
                    for u, y in ((u0, y0), (u1, y0), (u1, y1), (u0, y1)):
                        p = [0.0, y, 0.0]
                        p[along], p[across] = u, at
                        corners.append(tuple(p))
                    normal = [0.0, 0.0, 0.0]
                    normal[across] = facing
                    # Wind the corners so the face points along its normal.
                    turn = np.cross(np.subtract(corners[1], corners[0]), np.subtract(corners[2], corners[0]))
                    if np.dot(turn, normal) < 0:
                        corners.reverse()
                    quad(out, corners, tuple(float(n) for n in normal), along)
    if out[0]:
        prim = {"attributes": {}, "material": wall}
        glb.set_primitive(prim, {"POSITION": np.array(out[0]), "NORMAL": np.array(out[1]),
                                 "TEXCOORD_0": np.array(out[2])}, np.array(out[3]))
        mesh["primitives"].append(prim)
    mesh.setdefault("extras", {})[MARK] = True
    return area


def main():
    for file, prefix in (("map/map_kit.glb", "R2_"), ("props/house_r2.glb", "R2_")):
        glb = Glb(ASSETS / file)
        for node in glb.doc["nodes"]:
            name = node.get("name", "")
            if name.startswith(prefix) and "mesh" in node:
                print(f"{file} {name}: {close(glb, name):.1f} m2 of wall added")
        glb.save(ASSETS / file)


if __name__ == "__main__":
    main()
