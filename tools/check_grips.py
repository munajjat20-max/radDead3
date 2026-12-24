#!/usr/bin/env python3
"""Measures how every gun is held: how deep each finger sinks into it and how far it floats off.

    cargo run -q -p zs_core --example dump_holds > holds.json
    python tools/check_grips.py holds.json [Ak47 M4 ...]

The poses come out of the game's own solver, so this measures what the game draws. For every
gun and pose it prints, in millimetres, the deepest point of each finger and palm inside the
gun and the gap between it and the gun; how far each wrist is bent; and where the tops
of the rear and front sight land on a 1280 x 720 screen, from its middle.

Needs numpy and scipy.
"""

import json
import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from scipy.ndimage import distance_transform_edt, map_coordinates
from scipy.spatial.transform import Rotation

import build_soldier_rig as rig
from glb_edit import Glb
from sight_line import GUNS as SIGHTS

MODELS = rig.MODELS
FILES = {"M1911": "m1911", "Glock19": "g19", "Ak47": "ak47", "M4": "m4", "Shotgun": "shotgun", "Awm": "awm", "Marten": "marten", "Ump9": "ump9"}
PARTS = ("palm", "thumb", "index", "middle", "ring", "pinky")
DRIVEN = rig.SPINE + rig.ARM["L"] + rig.FINGERS["L"] + rig.ARM["R"] + rig.FINGERS["R"] + rig.LEG["L"] + rig.LEG["R"]


def matrix(pose):
    """4x4 matrix of `[x, y, z, qx, qy, qz, qw]`."""
    m = np.eye(4)
    m[:3, :3] = Rotation.from_quat(pose[3:7]).as_matrix()
    m[:3, 3] = pose[:3]
    return m


def move(m, points):
    return points @ m[:3, :3].T + m[:3, 3]


def triangles_of(path):
    """Every triangle of a model, in its own space: (n, 3, 3)."""
    glb = Glb(path)
    worlds, _ = rig.node_worlds(glb.doc)
    out = []
    for i, node in enumerate(glb.doc["nodes"]):
        for prim in glb.doc["meshes"][node["mesh"]]["primitives"] if "mesh" in node else []:
            arrays, tris = glb.primitive_arrays(prim)
            out.append(move(worlds[i], arrays["POSITION"])[tris])
    return np.concatenate(out)


def gun_triangles(kind, magazine=True):
    stem = MODELS / f"wpn_{FILES[kind]}.glb"
    mag = stem.with_name(stem.stem + "_mag.glb")
    parts = [triangles_of(stem)] + ([triangles_of(mag)] if magazine and mag.exists() else [])
    return np.concatenate(parts)


# --- the soldier ----------------------------------------------------------------------------

def driven_ancestor(name):
    while name not in DRIVEN:
        name = rig.parent_joint(name)
        if name is None:  # above the hips
            return 0
    return DRIVEN.index(name)


ANCESTOR = np.array([driven_ancestor(n) for n in rig.JOINTS])
BIND_INVERSE = np.stack([np.linalg.inv(rig.BIND[n]) for n in DRIVEN])


def part_of(name):
    """(side, part) a joint's skin belongs to; part `arm` above the wrist, side "" for the body."""
    for side, long in (("L", "Left"), ("R", "Right")):
        if long not in name or any(k in name for k in ("Leg", "Foot", "Toe")):
            continue
        for finger in ("Thumb", "Index", "Middle", "Ring", "Pinky"):
            if finger in name:
                return side, finger.lower()
        return side, "palm" if "Hand" in name else "arm"
    return "", "head" if "Head" in name or "Neck" in name else "body"


class Soldier:
    """The whole skinned body as one triangle list, each vertex tagged with what it is part of."""

    def __init__(self):
        verts, joints, weights, tris, base = [], [], [], [], 0
        for i, (body, j, w, _, _) in enumerate(rig.MESHES):
            prim = rig.DOC["meshes"][i]["primitives"][0]
            verts.append(body)
            joints.append(j)
            weights.append(w / w.sum(1, keepdims=True))
            tris.append(rig.accessor(rig.DOC, rig.BIN, prim["indices"]).reshape(-1, 3) + base)
            base += len(body)
        self.bind = np.c_[np.concatenate(verts), np.ones(base)]
        self.joints, self.weights, self.tris = map(np.concatenate, (joints, weights, tris))
        tags = [part_of(n) for n in rig.JOINTS]
        top = self.joints[np.arange(base), self.weights.argmax(1)]
        self.side = np.array([tags[k][0] for k in top])
        self.part = np.array([tags[k][1] for k in top])

    def pose(self, bones):
        """Vertices in body space for the driven bones' (52, 4, 4) matrices."""
        mats = (bones @ BIND_INVERSE)[ANCESTOR]
        out = np.zeros((len(self.bind), 3))
        for c in range(4):
            out += self.weights[:, c:c + 1] * np.einsum("nij,nj->ni", mats[self.joints[:, c]], self.bind)[:, :3]
        return out

    def hand_faces(self, side, part):
        mine = (self.side == side) & (self.part == part)
        return self.tris[mine[self.tris].sum(1) >= 2]


# --- solids ---------------------------------------------------------------------------------

def scatter(tris, spacing):
    """Points all over a triangle list, no further apart than about `spacing`, and their normals."""
    normals = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    size = np.linalg.norm(normals, axis=1)
    points, facing = [], []
    for t, n, s in zip(tris[size > 1e-12], normals[size > 1e-12], size[size > 1e-12]):
        steps = int(np.ceil(max(np.linalg.norm(t[1] - t[0]), np.linalg.norm(t[2] - t[0]), np.linalg.norm(t[2] - t[1])) / spacing)) + 1
        i, j = np.meshgrid(np.arange(steps + 1), np.arange(steps + 1))
        keep = i + j <= steps
        u, v = i[keep] / steps, j[keep] / steps
        points.append(t[0] + u[:, None] * (t[1] - t[0]) + v[:, None] * (t[2] - t[0]))
        facing.append(np.repeat(n[None] / s, keep.sum(), 0))
    return np.concatenate(points), np.concatenate(facing)


def filled(tris, low, step, shape):
    """Which cells of a grid are inside a closed (or nearly closed) triangle list.

    Counts signed crossings along each axis and takes the majority, so a small hole in the
    mesh cannot flood a whole row of cells.
    """
    votes = np.zeros(shape, np.uint8)
    for axis in range(3):
        u, v = [k for k in range(3) if k != axis]
        cross = np.zeros([shape[u], shape[v], shape[axis] + 1], np.int16)
        t = (tris - low) / step - 0.5 + np.array([0.0131, 0.0173, 0.0117])  # off the mesh's own planes
        for a, b, c in t:
            lo = np.maximum(np.ceil(np.minimum(np.minimum(a, b), c)[[u, v]]).astype(int), 0)
            hi = np.minimum(np.floor(np.maximum(np.maximum(a, b), c)[[u, v]]).astype(int), [shape[u] - 1, shape[v] - 1])
            area = (b[u] - a[u]) * (c[v] - a[v]) - (b[v] - a[v]) * (c[u] - a[u])
            if (lo > hi).any() or abs(area) < 1e-9:
                continue
            i, j = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1), indexing="ij")
            wb = ((i - a[u]) * (c[v] - a[v]) - (j - a[v]) * (c[u] - a[u])) / area
            wc = ((b[u] - a[u]) * (j - a[v]) - (b[v] - a[v]) * (i - a[u])) / area
            hit = (wb >= 0) & (wc >= 0) & (wb + wc <= 1)
            at = a[axis] + wb * (b[axis] - a[axis]) + wc * (c[axis] - a[axis])
            k = np.clip(np.ceil(at[hit]).astype(int), 0, shape[axis])
            np.add.at(cross, (i[hit], j[hit], k), 1 if area > 0 else -1)
        votes += np.moveaxis(np.cumsum(cross[..., :-1], axis=2) != 0, 2, axis)
    return votes >= 2


class Solid:
    """Signed distance to a triangle list, in metres, on a grid over its box `low` to `high`.

    Negative inside, measured to the outside of the whole shape (not to a face buried where
    two parts overlap). Good to about half a `step`.
    """

    def __init__(self, tris, low, high, step=0.001):
        self.low, self.step = np.asarray(low, float), step
        shape = np.ceil((np.asarray(high, float) - self.low) / step).astype(int)
        inside = filled(tris, self.low, step, shape)
        away = distance_transform_edt(~inside).astype(np.float32) - distance_transform_edt(inside).astype(np.float32)
        self.grid = (away - 0.5 * np.sign(away)) * step

    def distance(self, points):
        return map_coordinates(self.grid, ((points - self.low) / self.step - 0.5).T, order=1, mode="nearest")


SOLDIER = Soldier()


def hand_points(verts, side, part):
    """The skin of one finger or palm, sampled every 2 mm or so."""
    return scatter(verts[SOLDIER.hand_faces(side, part)], 0.002)[0]


def bend(side, wrist_turn, along):
    """(flexion, sideways) of a wrist in degrees; 0, 0 is straight, as in the bind pose.

    `wrist_turn` is the hand bone's rotation and `along` the forearm's direction.
    """
    bind_fore, bind_hand = (rig.BIND[rig.ARM[side][k]] for k in (2, 3))
    straight = bind_hand[:3, 3] - bind_fore[:3, 3]
    now = bind_hand[:3, :3] @ wrist_turn.T @ along
    a, b = straight / np.linalg.norm(straight), now / np.linalg.norm(now)
    axis = np.cross(b, a)
    size = np.linalg.norm(axis)
    turn = axis / max(size, 1e-9) * np.degrees(np.arctan2(size, a @ b))
    # In the bind pose the arms are out, palms down: flexion is about z, sideways about y.
    out = 1.0 if side == "R" else -1.0
    return -out * turn[2], out * turn[1]


def wrist_angles(bones, side):
    fore, hand = (bones[DRIVEN.index(rig.ARM[side][k])] for k in (2, 3))
    return bend(side, hand[:3, :3], hand[:3, 3] - fore[:3, 3])


def screen(row, point):
    """Pixel of a gun-space point on a 1280 x 720 screen."""
    camera, gun = matrix(row["camera"]), matrix(row["at"])
    x, y, z = move(np.linalg.inv(camera) @ gun, np.asarray(point, float)[None])[0]
    focal = 360.0 / np.tan(np.radians(row["fov"]) / 2)
    return 640 + focal * x / -z, 360 - focal * y / -z


@lru_cache(None)
def gun_solid(kind):
    """The gun and its magazine where the hands can touch them."""
    return Solid(gun_triangles(kind), (-0.10, -0.20, -0.52), (0.10, 0.13, 0.12))


def measure(row):
    """{(side, part): (deepest mm inside, gap mm)} for one gun in one pose."""
    bones = np.stack([matrix(b) for b in row["bones"]])
    to_gun = np.linalg.inv(matrix(row["at"]))
    verts = move(to_gun, SOLDIER.pose(bones))
    out = {}
    for side in "RL":
        for part in PARTS + ("arm",):
            d = gun_solid(row["gun"]).distance(hand_points(verts, side, part)) * 1000
            out[side, part] = (max(0.0, -d.min()), max(0.0, d.min()))
    return out, verts, bones


def report(rows, kinds):
    for row in rows:
        if kinds and row["gun"] not in kinds:
            continue
        if row["pose"] not in ("aimed", "ready", "magazine"):
            continue
        out, _, bones = measure(row)
        wrists = [wrist_angles(bones, s) for s in "RL"]
        line = f"{row['gun']:8}{row['pose']:9}"
        for side, wrist in zip("RL", wrists):
            line += f" {side}:" + " ".join(f"{p[:2]} {out[side, p][0]:.0f}/{out[side, p][1]:.0f}" for p in PARTS + ("arm",))
            line += f" wrist {wrist[0]:+.0f},{wrist[1]:+.0f}"
        if row["pose"] == "aimed":
            rear, front = (np.subtract(screen(row, p), (640, 360)) for p in SIGHTS[row["gun"]][:2])
            line += f" sights off {rear[0]:+.1f},{rear[1]:+.1f} and {front[0]:+.1f},{front[1]:+.1f} px"
        print(line)


def main(args):
    if not args:
        raise SystemExit(__doc__)
    kinds = [a for a in args[1:] if a in FILES]
    rows = json.loads(Path(args[0]).read_text())
    report(rows, kinds)


if __name__ == "__main__":
    main(sys.argv[1:])
